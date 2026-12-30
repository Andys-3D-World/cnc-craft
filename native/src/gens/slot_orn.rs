//! 3D-STECKANHÄNGER – Felder, Vorgaben und Grenzen wie src-ui/slot.rs + gens4.rs (so_def, so_load, so_place),
//! Rechnung `slot_ornament()` aus core/src/ornament.rs, Themen aus core/src/themes.rs.
//! Aufs Bett wie so_place: Teil A und B nebeneinander (6 mm Abstand) in die Bettmitte, beide auf der Höhe von Teil A
//! mittig; je Teil eine Gruppe (Schnitt + Zierlinien als Ritzlinien).
use super::boxkit::{area_lines, hint};
use super::build3d::{front, side, strokes};
use super::platelist::panels;
use super::orn::{multi, score_lines};
use super::{check, num, pick, take_bool, Ctx, Generator, Layout, Out, Part, XY};
use crate::jsmath::to_fixed;
use crate::nameconnect::bounds;
use crate::ornament::{slot_ornament, SlotOptions};
use crate::themes::{self, Key};
use eframe::egui;
use serde_json::{json, Value};

/// SLOT_SHAPES aus slotOrnament.ts (src-ui/slot.rs)
pub const SLOT_SHAPES: [&str; 40] = [
    "snowflake", "tree", "star", "ball", "bell", "heart", "egg", "bunny", "pumpkin", "ghost", "bat", "flower", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom",
    "clover", "drop", "cloud", "apple", "shield", "house", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
    "whale",
];
const HANGERS: [&str; 2] = ["hole", "ring"];

/// Formen eines Themas, die sich stecken lassen (sonst alle) – shapesOf() im Fenster
fn shapes_of(theme: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(theme, Key::Shapes).into_iter().filter(|s| SLOT_SHAPES.contains(s)).collect();
    if l.is_empty() { SLOT_SHAPES.to_vec() } else { l }
}
fn decos_of(theme: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(theme, Key::Decos));
    l
}

pub struct SlotOrnament {
    pub theme: String,
    pub o: SlotOptions,
}

/// so_def der App
fn defaults() -> (String, SlotOptions) {
    (
        "christmas".into(),
        SlotOptions {
            shape: "snowflake".into(),
            size: 90.0,
            points: 6.0,
            t: 3.0,
            clear: 0.1,
            hanger: "hole".into(),
            hole_d: 3.0,
            deco: "stars".into(),
            border: true,
        },
    )
}

impl Default for SlotOrnament {
    fn default() -> Self {
        let (theme, o) = defaults();
        SlotOrnament { theme, o }
    }
}

fn ok_of(r: &Value) -> bool {
    let n = |p: &str| r[p]["cut"].as_array().map(|a| a.len()).unwrap_or(0);
    n("a") == 1 && n("b") == 1
}

/// beide Teile aufs Bett wie so_place (mm, schon an ihrer Stelle)
pub fn placed(r: &Value, bed: XY, label: &str) -> Vec<Part> {
    let (ca, cb) = (multi(&r["a"]["cut"]), multi(&r["b"]["cut"]));
    let (a, b) = (bounds(&ca), bounds(&cb));
    let gap = 6.0;
    let total = a.x1 - a.x0 + gap + (b.x1 - b.x0);
    let x0 = bed[0] / 2.0 - total / 2.0;
    let dy = bed[1] / 2.0 - (a.y0 + a.y1) / 2.0;
    let put = |m: &crate::polyclip::Multi, lines: &Value, dx: f64| {
        let mut ls = area_lines(m, [dx, dy]);
        ls.extend(score_lines(lines, [dx, dy]));
        Part { lines: ls, label: label.to_string() }
    };
    vec![put(&ca, &r["a"]["lines"], x0 - a.x0), put(&cb, &r["b"]["lines"], x0 + (a.x1 - a.x0) + gap - b.x0)]
}

impl Generator for SlotOrnament {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie slot.rs der App: Linien dunkel
        use super::look::*;
        Look::of(Paint::wood().lines(BURN, BURN))
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "slotorn"
    }
    fn key(&self) -> &'static str {
        "slotOrnament"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_slotornament"
    }
    fn title_key(&self) -> &'static str {
        "so.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("so.desc")
    }
    fn place_key(&self) -> &'static str {
        "so.create"
    }
    fn reset(&mut self) {
        *self = SlotOrnament::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // so_load: immer von den Vorgaben aus
        *self = SlotOrnament::default();
        if let Some(th) = s.get("theme").and_then(|x| x.as_str()).filter(|x| themes::is_theme(x)) {
            self.theme = th.to_string();
        }
        let o = &mut self.o;
        // so_load: Zahlen ≥ 0, dann die Grenzen von read() (Zacken gerundet)
        let nn = |k: &str| s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0);
        if let Some(v) = nn("size") {
            o.size = v.clamp(20.0, 1000.0);
        }
        if let Some(v) = nn("points") {
            o.points = v.clamp(5.0, 12.0).round();
        }
        if let Some(v) = nn("t") {
            o.t = v.clamp(0.5, 20.0);
        }
        if let Some(v) = nn("clear") {
            o.clear = v.clamp(0.0, 2.0);
        }
        if let Some(v) = nn("holeD") {
            o.hole_d = v.clamp(1.0, 20.0);
        }
        take_bool(&s, "border", &mut o.border);
        if let Some(h) = s.get("hanger").and_then(|x| x.as_str()).filter(|x| HANGERS.contains(x)) {
            o.hanger = h.to_string();
        }
        // Form und Verzierung: nur was zum Thema passt (applyTheme beim Öffnen), sonst der erste Eintrag
        let st = |k: &str, cur: &str| s.get(k).and_then(|x| x.as_str()).unwrap_or(cur).to_string();
        o.shape = themes::keep(&shapes_of(&self.theme), &st("shape", &o.shape));
        o.deco = themes::keep(&decos_of(&self.theme), &st("deco", &o.deco));
    }
    fn save(&self) -> String {
        // wie „Erstellen“ im Fenster: die Werte der Rechnung, dazu das Thema
        let mut v = serde_json::to_value(&self.o).unwrap_or(Value::Null);
        if let Some(m) = v.as_object_mut() {
            m.insert("theme".into(), Value::String(self.theme.clone()));
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "shape");
        let before = self.theme.clone();
        pick(ui, tx, "so-theme", tx.t("deco.theme"), &mut self.theme, &themes::THEMES, "deco.theme.");
        let o = &mut self.o;
        if self.theme != before {
            o.shape = themes::keep(&shapes_of(&self.theme), &o.shape);
            o.deco = themes::keep(&decos_of(&self.theme), &o.deco);
        }
        pick(ui, tx, "so-shape", tx.t("orn.shape"), &mut o.shape, &shapes_of(&self.theme), "orn.shape.");
        if o.shape == "star" && num(ui, tx.t("orn.points"), &mut o.points, 5.0, 12.0, 1.0, "") {
            o.points = o.points.round();
        }
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("so.size"), &mut o.size, 20.0, 1000.0, 1.0, "mm");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, 20.0, 0.1, "mm");
        num(ui, tx.t("so.clear"), &mut o.clear, 0.0, 2.0, 0.05, "mm");
        super::form::card(ui, c.tx, "hang");
        pick(ui, tx, "so-hang", tx.t("orn.hanger"), &mut o.hanger, &HANGERS, "orn.hang.");
        num(ui, tx.t("orn.holeD"), &mut o.hole_d, 1.0, 20.0, 0.5, "mm");
        super::form::card(ui, c.tx, "deco");
        pick(ui, tx, "so-deco", tx.t("orn.deco"), &mut o.deco, &decos_of(&self.theme), "orn.deco.");
        check(ui, tx.t("orn.border"), &mut o.border);
        hint(ui, tx.t("so.hint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        let t = self.o.t;
        let Some(r) = slot_ornament(&self.o).ok().filter(ok_of) else { return Some((json!([]), t)) };
        // beide über Kreuz um die Mitte
        let part = |name: &str, k: &str, at: Value| {
            let lines: Vec<crate::nameconnect::ScoreLine> = serde_json::from_value(r[k]["lines"].clone()).unwrap_or_default();
            panels(name, &multi(&r[k]["cut"]), &at, None, &strokes(&lines, 0.4))
        };
        let mut out = part("slotA", "a", front([0.0, t / 2.0, 0.0]));
        out.extend(part("slotB", "b", side([-t / 2.0, 0.0, 0.0])));
        Some((Value::Array(out), t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let Ok(r) = slot_ornament(&self.o) else { return Out::default() };
        let f = |k: &str, n: usize| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), n);
        let info = vec![tx.tv("so.info", &[("w", f("w", 1)), ("h", f("h", 1)), ("s", f("slotW", 2))])];
        if !ok_of(&r) {
            return Out { info, ..Default::default() };
        }
        Out { parts: placed(&r, c.bed, &tx.t("so.title")), layout: Layout::Offset([0.0, 0.0]), info, warn: Vec::new(), done: tx.t("so.done") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::Line;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }

    /// Zwilling: Vorgaben wie so_def, Rechnung wie die App, Lage wie so_place – Punkt für Punkt
    #[test]
    fn twin_defaults_match_the_app_point_for_point() {
        let tx = Texts::new("en");
        let g = SlotOrnament::default();
        let out = g.build(&ctx(&tx));
        let want = slot_ornament(&SlotOptions {
            shape: "snowflake".into(), size: 90.0, points: 6.0, t: 3.0, clear: 0.1, hanger: "hole".into(), hole_d: 3.0, deco: "stars".into(), border: true,
        })
        .unwrap();
        let (ca, cb) = (multi(&want["a"]["cut"]), multi(&want["b"]["cut"]));
        let (a, b) = (bounds(&ca), bounds(&cb));
        let x0 = 200.0 - (a.x1 - a.x0 + 6.0 + (b.x1 - b.x0)) / 2.0;
        let dy = 150.0 - (a.y0 + a.y1) / 2.0;
        let expect = |m: &crate::polyclip::Multi, ls: &Value, dx: f64| -> Vec<Line> {
            let mut out = Vec::new();
            for p in m {
                for (i, rg) in p.iter().enumerate() {
                    let mut pts: Vec<XY> = rg.iter().map(|q| [q[0] + dx, q[1] + dy]).collect();
                    if pts.first() == pts.last() {
                        pts.pop();
                    }
                    out.push(Line::closed(pts, if i == 0 { "outside" } else { "inside" }));
                }
            }
            for l in ls.as_array().unwrap() {
                let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap().iter().map(|q| [q[0] + dx, q[1] + dy]).collect();
                out.push(Line { pts, closed: l["closed"].as_bool().unwrap(), mode: "engrave" });
            }
            out
        };
        assert_eq!(out.parts.len(), 2);
        assert_eq!(out.parts[0].lines, expect(&ca, &want["a"]["lines"], x0 - a.x0));
        assert_eq!(out.parts[1].lines, expect(&cb, &want["b"]["lines"], x0 + (a.x1 - a.x0) + 6.0 - b.x0));
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "engrave"), "Rand an");
        assert_eq!((out.done, out.parts[1].label.clone()), (tx.t("so.done"), tx.t("so.title")));
    }

    /// jede Form steht über Kreuz: zwei Teile um dieselbe Mitte
    #[test]
    fn every_shape_stands_crossed() {
        let tx = Texts::new("en");
        for shape in SLOT_SHAPES {
            let mut g = SlotOrnament::default();
            g.o.shape = shape.into();
            let (v, t) = g.panels3d(&ctx(&tx)).unwrap();
            let v = v.as_array().unwrap();
            assert_eq!(v.len(), 2, "{shape}");
            assert_eq!((v[0]["at"]["o"][1].as_f64(), v[1]["at"]["o"][0].as_f64()), (Some(t / 2.0), Some(-t / 2.0)));
            assert!(!v[0]["marks"].as_array().unwrap().is_empty(), "{shape}");
        }
    }

    #[test]
    fn load_clamps_and_keeps_theme_lists() {
        let mut g = SlotOrnament::default();
        g.load(r#"{"theme":"easter","shape":"snowflake","deco":"eggs","size":-5,"points":9.5,"clear":7,"hanger":"none","holeD":0.2}"#);
        // Schneeflocke gibt es zu Ostern nicht → erste steckbare Form des Themas
        assert_eq!((g.theme.as_str(), g.o.shape.as_str(), g.o.deco.as_str()), ("easter", "egg", "eggs"));
        assert_eq!((g.o.size, g.o.points, g.o.clear, g.o.hanger.as_str(), g.o.hole_d), (90.0, 10.0, 2.0, "hole", 1.0));
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((s["theme"].as_str(), s["holeD"].as_f64()), (Some("easter"), Some(1.0)));
        let mut h = SlotOrnament::default();
        h.load(&g.save());
        assert_eq!((h.theme.clone(), h.o.clone()), (g.theme.clone(), g.o.clone()));
        let mut keys: Vec<String> = ["so.title", "so.desc", "so.create", "deco.theme", "orn.shape", "orn.points", "so.size", "box.t", "so.clear", "orn.hanger", "orn.holeD", "orn.deco",
            "orn.border", "so.info", "so.hint", "so.done"].map(String::from).to_vec();
        keys.extend(HANGERS.iter().map(|k| format!("orn.hang.{k}")));
        for th in themes::THEMES {
            keys.push(format!("deco.theme.{th}"));
            keys.extend(shapes_of(th).iter().map(|s| crate::gens::orn::shape_key(s)));
            keys.extend(decos_of(th).iter().map(|s| format!("orn.deco.{s}")));
        }
        keys.sort();
        keys.dedup();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
