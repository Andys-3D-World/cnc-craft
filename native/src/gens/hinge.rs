//! FLEX-SCHARNIER – Felder und Vorgaben wie src-ui/hinge.rs + gens1.rs (hinge_def, hinge_load, hinge_place),
//! Rechnung `living_hinge()` und `suggest_for_thickness()` aus core/src/generators.rs.
use super::{check, num, pick, take_bool, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part};
use crate::generators::{living_hinge, suggest_for_thickness, HingeOptions};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const PATTERNS: [&str; 6] = ["lines", "wave", "zigzag", "slots", "diamond", "lens"];

pub struct Hinge {
    o: HingeOptions,
}

/// Vorgaben wie DEF in hingeGen.ts
fn defaults() -> HingeOptions {
    HingeOptions {
        pattern: "lines".into(),
        width: 200.0,
        height: 100.0,
        panel: true,
        length: 60.0,
        spacing: 1.8,
        cut: 18.0,
        bridge: 3.0,
        amplitude: 0.9,
        slot_width: 0.8,
        thickness: 3.0,
    }
}

impl Default for Hinge {
    fn default() -> Self {
        Hinge { o: defaults() }
    }
}

impl Generator for Hinge {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie hinge.rs der App: Schlitze dunkel
        use super::look::*;
        Look::of(Paint::wood().lines(INK, INK))
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "hinge"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_hinge"
    }
    fn title_key(&self) -> &'static str {
        "hinge.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("hinge.desc")
    }
    fn place_key(&self) -> &'static str {
        "hinge.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // hinge_load: Zahlen > 0, danach die Grenzen des Fensters
        take_num_clamped(&s, "width", &mut o.width, 10.0, 3000.0, true);
        take_num_clamped(&s, "height", &mut o.height, 10.0, 3000.0, true);
        take_num_clamped(&s, "length", &mut o.length, 2.0, 3000.0, true);
        take_num_clamped(&s, "spacing", &mut o.spacing, 0.3, 50.0, true);
        take_num_clamped(&s, "cut", &mut o.cut, 2.0, 1000.0, true);
        take_num_clamped(&s, "bridge", &mut o.bridge, 0.3, 100.0, true);
        take_num_clamped(&s, "amplitude", &mut o.amplitude, 0.1, 20.0, true);
        take_num_clamped(&s, "slotWidth", &mut o.slot_width, 0.1, 20.0, true);
        take_num_clamped(&s, "thickness", &mut o.thickness, 0.3, 50.0, true);
        take_bool(&s, "panel", &mut o.panel);
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({
            "pattern": o.pattern, "width": o.width, "height": o.height, "panel": o.panel, "length": o.length, "spacing": o.spacing,
            "cut": o.cut, "bridge": o.bridge, "amplitude": o.amplitude, "slotWidth": o.slot_width, "thickness": o.thickness,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "pattern");
        pick(ui, tx, "hg-pat", tx.t("hinge.pattern"), &mut o.pattern, &PATTERNS, "hinge.pattern.");
        check(ui, tx.t("hinge.panel"), &mut o.panel);
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("hinge.width"), &mut o.width, 10.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("hinge.height"), &mut o.height, 10.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("hinge.length"), &mut o.length, 2.0, 3000.0, 1.0, "mm");
        num(ui, tx.t("hinge.thickness"), &mut o.thickness, 0.3, 50.0, 0.1, "mm");
        // Vorschlag aus der Materialdicke (Abstand, Schnittlänge, Steg, Welle, Schlitzbreite)
        ui.label("");
        if ui.button(tx.t("hinge.suggest")).clicked() {
            let s = suggest_for_thickness(o.thickness);
            let v = |k: &str, d: f64| s[k].as_f64().unwrap_or(d);
            o.spacing = v("spacing", o.spacing);
            o.cut = v("cut", o.cut);
            o.bridge = v("bridge", o.bridge);
            o.amplitude = v("amplitude", o.amplitude);
            o.slot_width = v("slotWidth", o.slot_width);
        }
        ui.end_row();
        super::form::card(ui, c.tx, "cuts");
        num(ui, tx.t("hinge.spacing"), &mut o.spacing, 0.3, 50.0, 0.1, "mm");
        num(ui, tx.t("hinge.cut"), &mut o.cut, 2.0, 1000.0, 0.5, "mm");
        num(ui, tx.t("hinge.bridge"), &mut o.bridge, 0.3, 100.0, 0.1, "mm");
        if matches!(o.pattern.as_str(), "wave" | "zigzag") {
            num(ui, tx.t(if o.pattern == "wave" { "hinge.amplitude" } else { "hinge.zigzag" }), &mut o.amplitude, 0.1, 20.0, 0.1, "mm");
        }
        if matches!(o.pattern.as_str(), "slots" | "diamond" | "lens") {
            num(ui, tx.t(if o.pattern == "slots" { "hinge.slotWidth" } else { "hinge.wide" }), &mut o.slot_width, 0.1, 20.0, 0.05, "mm");
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let r = living_hinge(o);
        // erst die Schnitte (geschlossen = innen, offen = auf der Linie), dann der Umriss der Platte (hinge_place)
        let mut lines: Vec<Line> = r.lines.iter().map(|l| if l.closed { Line::closed(l.pts.clone(), "inside") } else { Line::open(l.pts.clone(), "on-line") }).collect();
        if let Some(ol) = &r.outline {
            lines.push(Line::closed(ol.clone(), "outside"));
        }
        let mut warn: Vec<String> = r.warnings.iter().map(|k| tx.t(k)).collect();
        if c.mode == "mill" {
            warn.push(tx.t("hinge.millNote"));
            if let Some(d) = c.tool_d.filter(|d| d.is_finite() && o.spacing - *d < 1.0) {
                warn.push(tx.tv("hinge.warnTool", &[("tool", to_fixed(d, 2)), ("s", to_fixed(o.spacing, 1))]));
            }
        }
        let n = r.lines.len();
        Out {
            parts: if r.lines.is_empty() { Vec::new() } else { vec![Part { lines, label: tx.t("hinge.title") }] },
            // Platte (0,0)…(Breite, Höhe) in die Bettmitte
            layout: Layout::Offset([c.bed[0] / 2.0 - o.width / 2.0, c.bed[1] / 2.0 - o.height / 2.0]),
            info: vec![
                tx.tv("hinge.info", &[("n", r.columns.to_string()), ("cuts", n.to_string()), ("len", to_fixed(r.cut_length / 1000.0, 2))]),
                tx.tv("hinge.bend", &[("r90", to_fixed(r.radius90, 1)), ("r180", to_fixed(r.radius180, 1))]),
            ],
            warn,
            done: tx.tv("hinge.done", &[("n", n.to_string()), ("w", to_fixed(o.width, 1)), ("h", to_fixed(o.height, 1))]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn defaults_make_a_panel_with_cut_columns() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        let g = Hinge::default();
        let o = g.build(&c);
        // 60 mm Länge / 1,8 mm Abstand = 33 Streifen, 34 Schnitt-Spalten
        assert!(o.info[0].starts_with("34 rows"), "{:?}", o.info);
        let lines = &o.parts[0].lines;
        assert_eq!(lines.last().map(|l| l.mode), Some("outside"));
        assert!(lines[..lines.len() - 1].iter().all(|l| l.mode == "on-line" && !l.closed));
        // Platte 200 × 100 in der Mitte von 400 × 300 → Verschiebung 100 | 100
        assert_eq!(o.layout, Layout::Offset([100.0, 100.0]));
        let bounds = lines.last().map(|l| l.pts.iter().fold([f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[1])]));
        assert_eq!(bounds, Some([0.0, 100.0]));
        assert!(o.done.contains("200.0") && o.done.contains("100.0"), "{}", o.done);
    }

    #[test]
    fn slots_are_closed_and_without_panel_there_is_no_outline() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "mill", tool_d: Some(1.5) };
        let mut g = Hinge::default();
        g.o.pattern = "slots".into();
        g.o.panel = false;
        let o = g.build(&c);
        assert!(o.parts[0].lines.iter().all(|l| l.closed && l.mode == "inside"));
        // Fräse: Hinweis + Fräser (1,5) zu dick für Abstand 1,8
        assert_eq!(o.warn.len(), 2, "{:?}", o.warn);
    }

    #[test]
    fn every_pattern_cuts_with_the_suggested_values() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [400.0, 300.0], mode: "laser", tool_d: None };
        for p in PATTERNS {
            let mut g = Hinge::default();
            g.load(&json!({ "pattern": p }).to_string());
            let o = g.build(&c);
            assert!(o.warn.is_empty() && o.info[0].starts_with("34 rows"), "{p} {:?} {:?}", o.info, o.warn);
            let closed = matches!(p, "slots" | "diamond" | "lens");
            let l = &o.parts[0].lines;
            assert!(l[..l.len() - 1].iter().all(|l| l.closed == closed), "{p}");
        }
    }
    #[test]
    fn saved_values_are_checked_and_suggest_follows_the_thickness() {
        let mut g = Hinge::default();
        g.load(r#"{"width":-5,"height":99999,"pattern":"nope","panel":false,"cut":30}"#);
        assert_eq!((g.o.width, g.o.height, g.o.cut, g.o.panel, g.o.pattern.as_str()), (200.0, 3000.0, 30.0, false, "lines"));
        let s = suggest_for_thickness(4.0);
        assert_eq!(s["spacing"].as_f64(), Some(2.4));
    }
}
