//! MANDALA – Felder und Vorgaben wie src-ui/mandala.rs + gens1.rs (mand_def, mand_load, mand_insert), Rechnung
//! `mandala()` aus core/src/generators.rs. Das fertige Mandala kommt links unten aufs Bett (10 mm Rand).
use super::{check, num, pick, random_seed, take_bool, take_enum, take_num_clamped, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::contours::ALL;
use crate::generators::{mandala, MandalaOptions};
use crate::jsmath::to_fixed;
use crate::mandalashape;
use crate::motifs::bounds;
use eframe::egui;
use serde_json::{json, Value};

const EDGES: [&str; 5] = ["round", "wavy", "petals", "zigzag", "lace"];
const CENTERS: [&str; 5] = ["hole", "flower", "none", "star", "dots"];
const STYLES: [&str; 11] = ["mixed", "petal", "drop", "circle", "diamond", "arch", "spike", "onion", "hourglass", "capsule", "fan"];

pub struct Mandala {
    d: f64,
    n: f64,
    rings: f64,
    web: f64,
    edge: String,
    center: String,
    seed: f64,
    engrave: bool,
    motif: String,
    /// „round“ oder ein Umriss aus contours.rs; dann ist `d` sein größeres Maß
    form: String,
}

impl Default for Mandala {
    /// Vorgaben wie mand_def
    fn default() -> Self {
        Mandala { d: 150.0, n: 12.0, rings: 4.0, web: 2.0, edge: "petals".into(), center: "flower".into(), seed: 1.0, engrave: false, motif: "mixed".into(), form: "round".into() }
    }
}

impl Generator for Mandala {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        super::look::Look::panel(false)
    }
    fn key(&self) -> &'static str {
        "mandala"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_mandala"
    }
    fn title_key(&self) -> &'static str {
        "mand.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mand.desc")
    }
    fn place_key(&self) -> &'static str {
        "mand.create"
    }
    fn reset(&mut self) {
        *self = Mandala::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // mand_load: Zahlen > 0, danach die Grenzen von read() im Fenster
        take_num_clamped(&s, "d", &mut self.d, 20.0, 2000.0, true);
        take_num_clamped(&s, "n", &mut self.n, 3.0, 36.0, true);
        self.n = self.n.round();
        take_num_clamped(&s, "rings", &mut self.rings, 1.0, 8.0, true);
        self.rings = self.rings.round();
        take_num_clamped(&s, "web", &mut self.web, 0.3, 20.0, true);
        take_num_clamped(&s, "seed", &mut self.seed, 0.0, f64::MAX, true);
        take_enum(&s, "edge", &mut self.edge, &EDGES);
        take_enum(&s, "center", &mut self.center, &CENTERS);
        take_enum(&s, "motif", &mut self.motif, &STYLES);
        take_enum(&s, "form", &mut self.form, &super::forms(&["round"], &ALL));
        take_bool(&s, "engrave", &mut self.engrave);
    }
    fn save(&self) -> String {
        json!({
            "d": self.d, "n": self.n, "rings": self.rings, "web": self.web, "edge": self.edge, "center": self.center, "seed": self.seed,
            "engrave": self.engrave, "motif": self.motif, "form": self.form,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "md-form", tx.t("part.shape"), &mut self.form, &super::forms(&["round"], &ALL), "mand.form.");
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t(if self.form == "round" { "mand.d" } else { "mand.big" }), &mut self.d, 20.0, 2000.0, 5.0, "mm");
        num(ui, tx.t("mand.n"), &mut self.n, 3.0, 36.0, 1.0, "");
        num(ui, tx.t("mand.rings"), &mut self.rings, 1.0, 8.0, 1.0, "");
        self.n = self.n.round();
        self.rings = self.rings.round();
        num(ui, tx.t("mand.web"), &mut self.web, 0.3, 20.0, 0.1, "mm");
        super::form::card(ui, c.tx, "pattern");
        pick(ui, tx, "md-motif", tx.t("mand.motif"), &mut self.motif, &STYLES, "mand.motif.");
        if self.form == "round" {
            pick(ui, tx, "md-edge", tx.t("mand.edge"), &mut self.edge, &EDGES, "mand.edge.");
        }
        pick(ui, tx, "md-center", tx.t("mand.center"), &mut self.center, &CENTERS, "mand.center.");
        check(ui, tx.t("mand.engrave"), &mut self.engrave);
        ui.label("");
        if ui.button(tx.t("mand.dice")).clicked() {
            self.seed = random_seed();
        }
        ui.end_row();
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        // Herz, Stern und Co.: ein größeres rundes Mandala, von dem nur bleibt, was in der Form liegt
        let shape = mandalashape::frame(&self.form, self.d, self.web);
        let r = mandala(&MandalaOptions {
            d: shape.as_ref().map_or(self.d, |s| s.1),
            n: self.n,
            rings: self.rings,
            web: self.web,
            edge: self.edge.clone(),
            center: self.center.clone(),
            seed: self.seed,
            motif: Some(self.motif.clone()),
        });
        let line = |pts: &[crate::generators::Pt]| -> Vec<XY> { pts.iter().map(|q| [q.x, q.y]).collect() };
        // erst der Umriss (außen), dann die Muster (innen; beim Gravieren auf der Linie)
        let hole_mode = if self.engrave { "on-line" } else { "inside" };
        if let Some((ring, _)) = shape {
            let holes = mandalashape::holes(&ring, &r.holes.iter().map(|h| line(h)).collect::<Vec<_>>(), 2.0 * self.web);
            let b = bounds(&ring);
            let (w, h, n) = (b[2] - b[0], b[3] - b[1], holes.len().to_string());
            let mut lines = vec![Line::closed(ring, "outside")];
            lines.extend(holes.into_iter().map(|h| Line::closed(h, hole_mode)));
            let mut warn = vec![];
            if lines.len() < 6 {
                warn.push(tx.t("mand.warnForm"));
            }
            if w + 20.0 > c.bed[0] || h + 20.0 > c.bed[1] {
                warn.push(tx.t("fam.warn.bed"));
            }
            let size = [("n", n.clone()), ("w", to_fixed(w, 0)), ("h", to_fixed(h, 0)), ("s", self.seed.to_string())];
            return Out {
                parts: vec![Part { lines, label: tx.t("mand.title") }],
                layout: Layout::Offset([10.0 - b[0], 10.0 - b[1]]),
                info: vec![tx.tv("mand.infoForm", &size), tx.t("mand.hint")],
                warn,
                done: tx.tv("mand.done", &[("n", n)]),
            };
        }
        let mut lines = vec![Line::closed(line(&r.outer), "outside")];
        lines.extend(r.holes.iter().map(|h| Line::closed(line(h), hole_mode)));
        let mut warn = Vec::new();
        if self.d + 20.0 > c.bed[0].min(c.bed[1]) {
            warn.push(tx.tv("mand.bigger", &[("d", self.d.to_string())]));
        }
        let rr = self.d / 2.0;
        Out {
            parts: vec![Part { lines, label: tx.t("mand.title") }],
            // Mitte bei (10 + r | 10 + r): links unten mit 10 mm Rand
            layout: Layout::Offset([10.0 + rr, 10.0 + rr]),
            info: vec![
                tx.t("mand.info").replace("{n}", &r.holes.len().to_string()).replace("{d}", &self.d.to_string()).replace("{s}", &self.seed.to_string()),
                tx.t("mand.hint"),
            ],
            warn,
            done: tx.tv("mand.done", &[("n", r.holes.len().to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn default_mandala_has_an_outer_ring_and_holes_and_sits_in_the_corner() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        let mut g = Mandala::default();
        let o = g.build(&c);
        let lines = &o.parts[0].lines;
        assert_eq!(lines[0].mode, "outside");
        assert!(lines.len() > 12 && lines[1..].iter().all(|l| l.mode == "inside"));
        assert_eq!(o.layout, Layout::Offset([85.0, 85.0]));
        // Außenring bleibt im Durchmesser 150 (Rand wellig nach innen)
        let r = lines[0].pts.iter().map(|q| q[0].hypot(q[1])).fold(0.0, f64::max);
        assert!(r <= 75.0 + 1e-9 && r > 70.0, "{r}");
        assert!(o.warn.is_empty());
        g.engrave = true;
        g.d = 400.0;
        let o = g.build(&c);
        assert!(o.parts[0].lines[1..].iter().all(|l| l.mode == "on-line") && o.warn.len() == 1);
        // gleiche Zufallszahl = gleiches Muster
        assert_eq!(g.build(&c).parts, o.parts);
    }

    /// jede Form: Umriss und viele Muster, links unten mit 10 mm Rand, gleiche Zahl = gleiches Bild
    #[test]
    fn hearts_and_cats_are_filled_too() {
        let tx = Texts::new("de");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        for form in ALL {
            let mut g = Mandala::default();
            g.load(&format!(r#"{{"form":"{form}","d":200}}"#));
            let o = g.build(&c);
            assert!(o.warn.is_empty() && o.parts[0].lines.len() > 30, "{form}: {} {:?}", o.parts[0].lines.len(), o.warn);
            let Layout::Offset(d) = o.layout else { panic!() };
            let b = bounds(&o.parts[0].lines[0].pts);
            assert!((b[0] + d[0] - 10.0).abs() < 1e-9 && (b[1] + d[1] - 10.0).abs() < 1e-9);
            let mut h = Mandala::default();
            h.load(&g.save());
            assert_eq!((h.save(), h.build(&c).parts), (g.save(), o.parts));
        }
        let mut g = Mandala::default();
        g.load(r#"{"form":"leaf","d":20,"web":3}"#);
        assert_eq!(g.build(&c).warn, vec![tx.t("mand.warnForm")]);
        g.load(r#"{"form":"egg","d":500}"#);
        assert!(g.build(&c).warn.contains(&tx.t("fam.warn.bed")));
    }

    #[test]
    fn saved_values_are_checked() {
        let mut g = Mandala::default();
        g.load(r#"{"d":9999,"n":2,"rings":4.4,"motif":"fan","edge":"x","engrave":true}"#);
        assert_eq!((g.d, g.n, g.rings, g.motif.as_str(), g.edge.as_str(), g.engrave), (2000.0, 3.0, 4.0, "fan", "petals", true));
    }
}
