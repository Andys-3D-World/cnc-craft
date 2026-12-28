//! LINEAL / ZEICHENDREIECK / WINKELMESSER / ZIFFERBLATT / DREHKNOPF – Felder und Vorgaben wie src-ui/scale.rs + gens1.rs (scale_def, scale_load,
//! scale_place), Rechnung `scale()` aus core/src/generators.rs. Die Zahlen setzt die Einzellinien-Schrift
//! (singleline.rs, dieselbe Rechnung wie traceSingleLine der App).
use super::{num, pick, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::generators::{scale, ScaleOptions};
use crate::jsmath::to_fixed;
use crate::singleline::{trace, TextParams, Traced};
use eframe::egui;
use serde_json::{json, Value};
use std::collections::HashMap;

const KINDS: [&str; 7] = ["ruler", "set45", "set60", "protractor", "disc", "clock", "dial"];
/// Durchmesser und Loch, mit denen Zifferblatt, Drehknopf und Winkelscheibe beginnen
const ROUND: [(&str, f64, f64); 3] = [("clock", 200.0, 8.0), ("dial", 60.0, 7.0), ("disc", 120.0, 6.0)];
const NUMERALS: [&str; 3] = ["arabic", "roman", "none"];

pub struct Scale {
    o: ScaleOptions,
}

/// Vorgaben wie scale_def
fn defaults() -> ScaleOptions {
    ScaleOptions {
        kind: "ruler".into(),
        unit: "mm".into(),
        length: 150.0,
        width: 25.0,
        hole_d: 6.0,
        radius: 60.0,
        diameter: 200.0,
        numerals: "arabic".into(),
        center_hole: 8.0,
        text_h: 3.0,
        steps: 10.0,
        to: 10.0,
    }
}

impl Default for Scale {
    fn default() -> Self {
        Scale { o: defaults() }
    }
}

/// größte Länge je Einheit (read() im Fenster)
fn max_len(unit: &str) -> f64 {
    if unit == "inch" {
        120.0
    } else {
        3000.0
    }
}

impl Generator for Scale {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie scale.rs der App: Striche dunkel
        use super::look::*;
        Look::of(Paint::wood().lines(INK, INK))
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Last
    }
    fn key(&self) -> &'static str {
        "scale"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_scale"
    }
    fn title_key(&self) -> &'static str {
        "scale.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("scale.desc")
    }
    fn place_key(&self) -> &'static str {
        "scale.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        if let Some(u) = s.get("unit").and_then(|u| u.as_str()).filter(|u| *u == "mm" || *u == "inch") {
            o.unit = u.to_string();
        }
        // scale_load: Zahlen >= 0, danach die Grenzen des Fensters
        take_num_clamped(&s, "length", &mut o.length, 1.0, max_len(&o.unit), false);
        take_num_clamped(&s, "width", &mut o.width, 8.0, 300.0, false);
        take_num_clamped(&s, "holeD", &mut o.hole_d, 0.0, 50.0, false);
        take_num_clamped(&s, "radius", &mut o.radius, 20.0, 1000.0, false);
        take_num_clamped(&s, "diameter", &mut o.diameter, 16.0, 2000.0, false);
        take_num_clamped(&s, "centerHole", &mut o.center_hole, 0.0, 100.0, false);
        take_num_clamped(&s, "textH", &mut o.text_h, 1.0, 200.0, false);
        take_num_clamped(&s, "steps", &mut o.steps, 2.0, 20.0, false);
        take_num_clamped(&s, "to", &mut o.to, 1.0, 10000.0, false);
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "numerals", &mut o.numerals, &NUMERALS);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "kind": o.kind, "unit": o.unit, "length": o.length, "width": o.width, "holeD": o.hole_d, "radius": o.radius,
            "diameter": o.diameter, "numerals": o.numerals, "centerHole": o.center_hole, "textH": o.text_h, "steps": o.steps, "to": o.to,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        if pick(ui, tx, "sc-kind", tx.t("scale.kind"), &mut o.kind, &KINDS, "scale.kind.") {
            // ein Knopf ist kleiner als eine Uhr: unveränderte Start-Maße wechseln mit
            if let (Some(new), true) = (ROUND.iter().find(|r| r.0 == o.kind), ROUND.iter().any(|r| (r.1, r.2) == (o.diameter, o.center_hole))) {
                (o.diameter, o.center_hole) = (new.1, new.2);
            }
        }
        super::form::card(ui, c.tx, "size");
        match o.kind.as_str() {
            "ruler" | "set45" | "set60" => {
                ui.label(tx.t("scale.unit"));
                crate::controls::combo("sc-unit")
                    .selected_text(if o.unit == "inch" { tx.t("scale.inch") } else { "mm / cm".into() })
                    .width(super::form::COL)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut o.unit, "mm".to_string(), "mm / cm");
                        ui.selectable_value(&mut o.unit, "inch".to_string(), tx.t("scale.inch"));
                    });
                ui.end_row();
                let max = max_len(&o.unit);
                o.length = o.length.clamp(1.0, max);
                num(ui, tx.t("scale.length"), &mut o.length, 1.0, max, 1.0, if o.unit == "inch" { "in" } else { "mm" });
                if o.kind == "ruler" {
                    num(ui, tx.t("scale.width"), &mut o.width, 8.0, 300.0, 1.0, "mm");
                    num(ui, tx.t("scale.holeD"), &mut o.hole_d, 0.0, 50.0, 0.5, "mm");
                }
            }
            "protractor" => {
                num(ui, tx.t("scale.radius"), &mut o.radius, 20.0, 1000.0, 1.0, "mm");
            }
            "dial" | "disc" => {
                num(ui, tx.t("scale.diameter"), &mut o.diameter, 16.0, 2000.0, 1.0, "mm");
                num(ui, tx.t("scale.shaft"), &mut o.center_hole, 0.0, 100.0, 0.5, "mm");
                if o.kind == "dial" {
                    num(ui, tx.t("scale.steps"), &mut o.steps, 2.0, 20.0, 1.0, "");
                    o.steps = o.steps.round();
                    num(ui, tx.t("scale.to"), &mut o.to, 1.0, 10000.0, 1.0, "");
                }
            }
            _ => {
                num(ui, tx.t("scale.diameter"), &mut o.diameter, 40.0, 2000.0, 1.0, "mm");
                pick(ui, tx, "sc-num", tx.t("scale.numerals"), &mut o.numerals, &NUMERALS, "scale.numerals.");
                num(ui, tx.t("scale.centerHole"), &mut o.center_hole, 0.0, 100.0, 0.5, "mm");
            }
        }
        super::form::card(ui, c.tx, "text");
        num(ui, tx.t("scale.textH"), &mut o.text_h, 1.0, 200.0, 0.5, "mm");
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let r = scale(o);
        let name = tx.t(&format!("scale.kind.{}", o.kind));
        // Mitte des Umrisses auf die Bettmitte (scale_place)
        let b = r.outline.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        let d: XY = [c.bed[0] / 2.0 - (b[0] + b[2]) / 2.0, c.bed[1] / 2.0 - (b[1] + b[3]) / 2.0];

        // erst die Striche, dann die Zahlen, dann Löcher, zuletzt der Umriss; Striche und Zahlen sind Ritzlinien
        let mut lines: Vec<Line> = r.ticks.iter().map(|t| Line::open(t.clone(), "engrave")).collect();
        // Zahlen: jede Zeichenfolge einmal nachzeichnen, dann je Stelle verschieben und drehen
        let mut cache: HashMap<String, Traced> = HashMap::new();
        for l in &r.labels {
            let key = format!("{}|{}", l.text, l.h);
            let tr = cache.entry(key).or_insert_with(|| {
                trace(&TextParams { text: l.text.clone(), height_mm: l.h, italic: false, align: "left".into(), line_spacing: 170.0, letter_spacing: 0.0, width_mm: 0.0 })
            });
            let (sn, cs) = l.angle.sin_cos();
            let (cw, ch) = (tr.width / 2.0, tr.height / 2.0);
            for (i, lp) in tr.loops.iter().enumerate() {
                let pts: Vec<XY> = lp
                    .iter()
                    .map(|q| {
                        let (x, y) = (q[0] - cw, q[1] - ch);
                        [l.x + x * cs - y * sn, l.y + x * sn + y * cs]
                    })
                    .collect();
                if pts.len() >= 2 {
                    lines.push(Line { pts, closed: tr.closed.get(i).copied().unwrap_or(false), mode: "engrave" });
                }
            }
        }
        lines.extend(r.holes.iter().map(|h| Line::closed(h.clone(), "inside")));
        lines.push(Line::closed(r.outline.clone(), "outside"));
        Out {
            parts: vec![Part { lines, label: name.clone() }],
            layout: Layout::Offset(d),
            info: std::iter::once(tx.tv("scale.info", &[("w", to_fixed(r.w, 1)), ("h", to_fixed(r.h, 1)), ("n", r.ticks.len().to_string())]))
                .chain(o.kind.starts_with("set").then(|| tx.t("scale.setHint")))
                .chain((o.kind == "dial").then(|| tx.t("scale.dialHint")))
                .collect(),
            warn: r.warnings.iter().map(|k| tx.t(k)).collect(),
            done: tx.tv("scale.done", &[("what", name), ("w", to_fixed(r.w, 1)), ("h", to_fixed(r.h, 1))]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn every_kind_is_one_part_with_an_outline() {
        let tx = Texts::new("de");
        for kind in KINDS {
            let mut g = Scale::default();
            let d = ROUND.iter().find(|r| r.0 == kind).map_or((200.0, 8.0), |r| (r.1, r.2));
            g.load(&json!({ "kind": kind, "diameter": d.0, "centerHole": d.1 }).to_string());
            let o = g.build(&ctx(&tx));
            assert!(o.parts.len() == 1 && o.warn.is_empty(), "{kind} {:?}", o.warn);
            assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1, "{kind}");
            // gespeichert und wieder geladen ist es dasselbe
            let mut again = Scale::default();
            again.load(&g.save());
            assert_eq!(again.o, g.o, "{kind}");
        }
    }
    #[test]
    fn ruler_has_ticks_numbers_a_hole_and_an_outline_in_the_bed_middle() {
        let tx = Texts::new("en");
        let o = Scale::default().build(&ctx(&tx));
        let lines = &o.parts[0].lines;
        assert_eq!(lines.last().map(|l| (l.mode, l.closed)), Some(("outside", true)));
        let holes = lines.iter().filter(|l| l.mode == "inside").count();
        assert_eq!(holes, 1);
        // Striche: ein Strich je mm (151) und Zahlen als Ritzlinien
        let marks = lines.iter().filter(|l| l.mode == "engrave").count();
        assert!(marks > 151, "{marks}");
        // Umriss 169 × 25 (Lineal 150 mm + Lochende): Mitte auf (200 | 150)
        let Layout::Offset(d) = o.layout else { panic!() };
        let b = lines.last().unwrap().pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        assert!(((b[0] + b[2]) / 2.0 + d[0] - 200.0).abs() < 1e-9 && ((b[1] + b[3]) / 2.0 + d[1] - 150.0).abs() < 1e-9);
        assert!(o.done.contains("169.0") && o.done.contains("25.0"), "{}", o.done);
    }

    #[test]
    fn clock_and_protractor_build_and_inch_length_is_limited() {
        let tx = Texts::new("en");
        let mut g = Scale::default();
        for k in ["protractor", "clock"] {
            g.o.kind = k.into();
            assert!(g.build(&ctx(&tx)).ok(), "{k}");
        }
        g.load(r#"{"unit":"inch","length":5000,"kind":"ruler"}"#);
        assert_eq!((g.o.unit.as_str(), g.o.length), ("inch", 120.0));
    }
}
