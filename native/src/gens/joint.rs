//! HOLZVERBINDUNG (Fingerzinken, Schwalbenschwanz, Zapfen, Kreuz, Puzzle, Schlüssel) – Felder und Vorgaben wie src-ui/joint.rs + gens1.rs
//! (joint_def, joint_load, joint_place), Rechnung `joint()` aus core/src/joints.rs und jointsmore.rs.
use super::{num, pick, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::jsmath::to_fixed;
use crate::joints::{joint, JointOptions};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 6] = ["finger", "tenon", "cross", "dovetail", "puzzle", "key"];
const RELIEFS: [&str; 3] = ["dogbone", "tbone", "none"];

pub struct Joint {
    o: JointOptions,
    /// zuletzt übernommener Fräser-Ø des Werkzeug-Felds (nie aus den gespeicherten Werten); außen `None` = noch keiner
    bit: Option<Option<f64>>,
}

/// Vorgaben wie joint_def; der Fräser kommt sonst von der Maschine (0 ohne Werkzeug)
fn defaults() -> JointOptions {
    JointOptions {
        kind: "finger".into(),
        width: 100.0,
        thickness: 12.0,
        count: 5.0,
        length_a: 80.0,
        length_b: 80.0,
        tool: 0.0,
        clearance: 0.1,
        relief: "dogbone".into(),
        angle: 10.0,
        depth: 15.0,
    }
}

impl Default for Joint {
    fn default() -> Self {
        Joint { o: defaults(), bit: None }
    }
}

/// Umriss-Box der Außenringe einer Fläche
fn bbox(m: &Value) -> Option<[f64; 4]> {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for poly in m.as_array().into_iter().flatten() {
        for q in poly[0].as_array().into_iter().flatten() {
            let (x, y) = (q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN));
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b[0].is_finite().then_some(b)
}

/// Fläche → Linien: Außenring „outside“, Löcher „inside“ (toShapes), um (dx, dy) verschoben
fn lines_of(m: &Value, d: XY) -> Vec<Line> {
    let mut out = Vec::new();
    for poly in m.as_array().into_iter().flatten() {
        for (i, ring) in poly.as_array().into_iter().flatten().enumerate() {
            let pts: Vec<XY> = ring.as_array().into_iter().flatten().map(|q| [q[0].as_f64().unwrap_or(f64::NAN) + d[0], q[1].as_f64().unwrap_or(f64::NAN) + d[1]]).collect();
            out.push(Line::closed(pts, if i == 0 { "outside" } else { "inside" }));
        }
    }
    out
}

impl Generator for Joint {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie joint.rs der App: Teil A Holz, Teil B blau
        use super::look::*;
        Look::wood().with_parts(vec![Paint::wood(), Paint::wood().fill(BLUE, BLUE_EDGE)])
    }
    fn key(&self) -> &'static str {
        "joint"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_joint"
    }
    fn title_key(&self) -> &'static str {
        "joint.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("joint.desc")
    }
    fn place_key(&self) -> &'static str {
        "joint.place"
    }
    fn reset(&mut self) {
        let tool = self.o.tool;
        self.o = defaults();
        self.o.tool = tool;
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // joint_load: Zahlen >= 0, danach die Grenzen des Fensters; „tool“ kommt nie aus den gespeicherten Werten
        take_num_clamped(&s, "width", &mut o.width, 10.0, 3000.0, false);
        take_num_clamped(&s, "thickness", &mut o.thickness, 1.0, 200.0, false);
        take_num_clamped(&s, "count", &mut o.count, 1.0, 101.0, false);
        o.count = o.count.round();
        take_num_clamped(&s, "lengthA", &mut o.length_a, 5.0, 3000.0, false);
        take_num_clamped(&s, "lengthB", &mut o.length_b, 5.0, 3000.0, false);
        take_num_clamped(&s, "clearance", &mut o.clearance, 0.0, 5.0, false);
        take_num_clamped(&s, "angle", &mut o.angle, 3.0, 30.0, false);
        take_num_clamped(&s, "depth", &mut o.depth, 2.0, 500.0, false);
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "relief", &mut o.relief, &RELIEFS);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "kind": o.kind, "width": o.width, "thickness": o.thickness, "count": o.count, "lengthA": o.length_a, "lengthB": o.length_b,
            "tool": o.tool, "clearance": o.clearance, "relief": o.relief, "angle": o.angle, "depth": o.depth,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        // beim ersten Mal und nach jedem Wechsel des Werkzeugs; ein selbst eingetragener Wert bleibt sonst stehen
        if self.bit != Some(c.tool_d) {
            self.bit = Some(c.tool_d);
            self.o.tool = c.tool_d.filter(|d| *d > 0.0).unwrap_or(0.0);
        }
        let o = &mut self.o;
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "jt-kind", tx.t("joint.kind"), &mut o.kind, &KINDS, "joint.kind.");
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("joint.width"), &mut o.width, 10.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("joint.thickness"), &mut o.thickness, 1.0, 200.0, 0.5, "mm");
        num(ui, tx.t(if matches!(o.kind.as_str(), "finger" | "dovetail") { "joint.count" } else { "joint.number" }), &mut o.count, 1.0, 101.0, 1.0, "");
        o.count = o.count.round();
        num(ui, tx.t("joint.lengthA"), &mut o.length_a, 5.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("joint.lengthB"), &mut o.length_b, 5.0, 3000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("joint.tool"), &mut o.tool, 0.0, 50.0, 0.1, "mm");
        num(ui, tx.t("joint.clearance"), &mut o.clearance, 0.0, 5.0, 0.05, "mm");
        if matches!(o.kind.as_str(), "finger" | "tenon" | "cross") {
            pick(ui, tx, "jt-rel", tx.t("joint.relief"), &mut o.relief, &RELIEFS, "joint.relief.");
        } else {
            if o.kind != "puzzle" {
                num(ui, tx.t("joint.angle"), &mut o.angle, 3.0, 30.0, 0.5, "°");
            }
            num(ui, tx.t(if o.kind == "dovetail" { "joint.depth" } else { "joint.deep" }), &mut o.depth, 2.0, 500.0, 0.5, "mm");
        }
    }
    /// der Fräser aus dem Werkzeug-Feld (Platz in den Innenecken)
    fn tool_hints(&self) -> bool {
        true
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let mut o = self.o.clone();
        // ohne Fenster (Beispiele, KI-Zugriff) war `fields` nie dran: der Fräser kommt trotzdem vom Bett
        if self.bit.is_none() {
            o.tool = c.tool_d.filter(|d| *d > 0.0).unwrap_or(o.tool);
        }
        let o = &o;
        let name = tx.t(&format!("joint.kind.{}", o.kind));
        let done = tx.tv("joint.done", &[("what", name.clone())]);
        let more = crate::jointsmore::KINDS.contains(&o.kind.as_str());
        let r = if more {
            crate::jointsmore::joint(o).map(|m| json!({ "a": m.a, "b": m.b, "key": m.key, "segments": m.n, "bones": m.bones, "warnings": m.warnings }))
        } else {
            joint(o)
        };
        let Ok(r) = r else { return Out { done, ..Default::default() } };
        let (a, b) = (bbox(&r["a"]), bbox(&r["b"]));
        let (Some(ba), Some(bb)) = (a, b) else { return Out { done, ..Default::default() } };
        // Teil A links, Teil B rechts mit 10 mm Abstand, zusammen in der Bettmitte (joint_place)
        let gap = 10.0;
        let shift_b = ba[2] + gap - bb[0];
        let total = ba[2] - ba[0] + gap + bb[2] - bb[0];
        let dx = c.bed[0] / 2.0 - total / 2.0 - ba[0];
        let dy = c.bed[1] / 2.0 - (ba[1].min(bb[1]) + ba[3].max(bb[3])) / 2.0;
        let label = |tag: &str| format!("{name} {tag}").chars().take(40).collect::<String>();
        let mut parts = vec![
            Part { lines: lines_of(&r["a"], [dx, dy]), label: label("A") },
            Part { lines: lines_of(&r["b"], [dx + shift_b, dy]), label: label("B") },
        ];
        let segs = r["segments"].as_f64().unwrap_or(f64::NAN);
        // Schlüssel in Reihen unter den Brettern
        if let Some(k) = bbox(&r["key"]) {
            let (kw, kh) = (k[2] - k[0] + gap, k[3] - k[1] + gap);
            let per = ((total + gap) / kw).floor().max(1.0) as usize;
            for i in 0..segs as usize {
                let at = [dx + ba[0] - k[0] + (i % per) as f64 * kw, dy + ba[1].min(bb[1]) - k[3] - gap - (i / per) as f64 * kh];
                parts.push(Part { lines: lines_of(&r["key"], at), label: tx.tv("joint.keyName", &[("n", (i + 1).to_string())]) });
            }
        }
        let info = if more {
            tx.tv(&format!("joint.info.{}", o.kind), &[("n", segs.to_string())])
        } else if o.kind == "finger" {
            tx.tv("joint.infoFinger", &[("n", segs.to_string()), ("s", to_fixed(o.width / segs, 2)), ("b", r["bones"].as_f64().unwrap_or(f64::NAN).to_string())])
        } else {
            tx.tv("joint.infoDove", &[("n", segs.to_string())])
        };
        let how = tx.t(&if more { format!("joint.how.{}", o.kind) } else { if o.kind == "finger" { "joint.howFinger" } else { "joint.howDove" }.to_string() });
        let warn = r["warnings"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(|k| tx.t(k))).collect();
        Out { parts, layout: Layout::Offset([0.0, 0.0]), info: vec![info, how], warn, done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "mill", tool_d: Some(3.0) }
    }

    #[test]
    fn finger_joint_makes_two_parts_side_by_side_around_the_bed_middle() {
        let tx = Texts::new("en");
        let o = Joint::default().build(&ctx(&tx));
        assert_eq!(o.parts.len(), 2);
        assert!(o.parts[0].label.ends_with(" A") && o.parts[1].label.ends_with(" B"));
        let x_of = |p: &Part| p.lines.iter().filter(|l| l.mode == "outside").flat_map(|l| l.pts.iter().map(|q| q[0])).fold([f64::MAX, f64::MIN], |b, x| [b[0].min(x), b[1].max(x)]);
        let (xa, xb) = (x_of(&o.parts[0]), x_of(&o.parts[1]));
        // 10 mm Lücke, alles um die Bettmitte (200) zentriert
        assert!((xb[0] - xa[1] - 10.0).abs() < 1e-6, "{xa:?} {xb:?}");
        assert!(((xa[0] + xb[1]) / 2.0 - 200.0).abs() < 1e-6);
        assert!(o.parts.iter().all(|p| p.lines.iter().all(|l| l.closed && l.pts.len() >= 3)));
        assert_eq!(o.layout, Layout::Offset([0.0, 0.0]));
        assert_eq!(o.info.len(), 2);
    }

    /// die weiteren Arten: zwei Bretter, bei `key` dazu so viele Schlüssel wie Plätze, und nichts liegt übereinander
    #[test]
    fn more_joints_make_all_their_parts() {
        let tx = Texts::new("de");
        for (kind, n) in [("tenon", 2), ("cross", 2), ("puzzle", 2), ("key", 6)] {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode, tool_d: tool };
                let mut g = Joint::default();
                g.load(&json!({ "kind": kind, "count": 4 }).to_string());
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len(), o.info.len()), (n, 0, 2), "{kind} {mode} {:?}", o.warn);
                let boxes: Vec<[f64; 4]> = o.parts.iter().map(|p| p.lines.iter().flat_map(|l| &l.pts).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
                for (i, a) in boxes.iter().enumerate() {
                    for b in &boxes[i + 1..] {
                        assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "{kind} {a:?} {b:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn dovetail_and_checked_values() {
        let tx = Texts::new("en");
        let mut g = Joint::default();
        g.load(r#"{"kind":"dovetail","count":7.4,"width":1,"relief":"x","tool":9}"#);
        assert_eq!((g.o.kind.as_str(), g.o.count, g.o.width, g.o.relief.as_str(), g.o.tool), ("dovetail", 7.0, 10.0, "dogbone", 0.0));
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.info[0].contains("7"), "{:?}", o.info);
    }
}
