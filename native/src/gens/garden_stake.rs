//! GARTENSTECKER – Fenster zu den Rechnungen aus core/src/stake.rs und stakemore.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::flatkit::span;
use crate::jsmath::to_fixed;
use crate::kit::{Piece, Place};
use crate::stake::{stake, Opts, Stake, SHAPES};
use crate::stakemore::{self, crossed, signpost, FIGURES};
use eframe::egui;
use serde_json::{json, Value};

/// Schild und Figur: stake.rs; Wegweiser und Figur über Kreuz: stakemore.rs
const KINDS: [&str; 4] = ["label", "figure", "signs", "cross"];

pub struct GardenStake {
    pub o: Opts,
    kind: String,
    /// Namen mit Komma, je Name ein Schild
    names: String,
    theme: String,
    /// Höhe der Schrift, Materialstärke, Zahl der Figuren
    h: f64,
    t: f64,
    n: usize,
    /// Wegweiser und Kreuzfigur: frei über der Erde; Abstand der Pfeile, Schraubenlöcher, Umriss, Spiel im Schlitz
    pole: f64,
    gap: f64,
    screw: f64,
    form: String,
    play: f64,
    words: Words,
}
impl Default for GardenStake {
    fn default() -> Self {
        GardenStake {
            o: Opts { shape: "plate".into(), margin: 7.0, radius: 6.0, spike: 100.0, sw: 10.0, two: false, motif: vec![], size: 34.0, only: false, open: false, link: 2.0, tool: 0.0 },
            kind: "label".into(),
            names: String::new(),
            theme: "spring".into(),
            h: 13.0,
            t: 3.0,
            n: 3,
            pole: 500.0,
            gap: 12.0,
            screw: 4.0,
            form: "tree".into(),
            play: 0.15,
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl GardenStake {
    /// Vorgaben einer Bauart; Schild und Figur teilen sich ihre Maße
    fn start(&mut self) {
        let d = GardenStake::default();
        (self.o, self.h, self.t, self.n, self.pole) = match self.kind.as_str() {
            "signs" => (Opts { margin: 10.0, spike: 250.0, sw: 45.0, link: 3.0, ..d.o }, 32.0, 8.0, d.n, 500.0),
            "cross" => (Opts { spike: 120.0, sw: 14.0, size: 120.0, ..d.o }, d.h, 4.0, 1, 150.0),
            _ => (d.o, d.h, d.t, d.n, d.pole),
        };
    }
    fn crosses(&self) -> bool {
        self.kind == "cross"
    }
    /// Wegweiser oder Figur über Kreuz
    fn more(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Result<stakemore::Made, String> {
        let o = &self.o;
        if self.crosses() {
            let form = crate::contours::contour(&self.form, 1.0).ok_or("shape")?;
            let mut m = crossed(&stakemore::Cross { form, size: o.size, pole: self.pole, spike: o.spike, sw: o.sw, t: self.t, play: self.play, tool })?;
            for p in &mut m.pieces {
                let at = p.at[0];
                p.at = (0..self.n).map(|i| Place { o: [at.o[0] + i as f64 * (m.size[0] + 20.0), at.o[1], at.o[2]], ..at }).collect();
            }
            return Ok(m);
        }
        let areas: Vec<_> = self.list(c).iter().map(|s| self.words.area_wide(c.tx, s, [self.h, 0.0], warn)).collect();
        let size = areas.iter().filter(|a| !a.is_empty()).map(span).fold([10.0_f64, self.h], |m, b| [m[0].max(b[2] - b[0]), m[1].max(b[3] - b[1])]);
        signpost(&stakemore::Post { sw: o.sw, pole: self.pole, spike: o.spike, margin: o.margin, gap: self.gap, screw: self.screw, open: o.open, link: o.link, t: self.t, tool }, &areas, size[0], size[1])
    }
    fn list(&self, c: &Ctx) -> Vec<String> {
        let cut = |s: &str| -> Vec<String> { s.split(super::COMMAS).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).take(40).collect() };
        let own = cut(&self.names);
        if own.is_empty() { cut(&c.tx.t(if self.kind == "signs" { "gst.places" } else { "gst.herbs" })) } else { own }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Vec<Stake> {
        let shapes: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let motif = |i: usize| if shapes.is_empty() { vec![] } else { shapes[i % shapes.len()].clone() };
        if self.kind == "figure" {
            return (0..self.n).filter_map(|i| stake(&Opts { tool, only: true, motif: motif(i), ..self.o.clone() }, &vec![], 0.0, 0.0).ok()).collect();
        }
        // alle Schilder gleich groß: so breit wie der längste Name, so hoch wie der höchste
        let areas: Vec<_> = self.list(c).iter().map(|s| self.words.area_wide(c.tx, s, [self.h, 0.0], warn)).collect();
        let size = areas.iter().filter(|a| !a.is_empty()).map(span).fold([10.0_f64, self.h], |m, b| [m[0].max(b[2] - b[0]), m[1].max(b[3] - b[1])]);
        areas.iter().enumerate().filter_map(|(i, a)| stake(&Opts { tool, only: false, motif: motif(i), ..self.o.clone() }, a, size[0], size[1]).ok()).collect()
    }
    fn pieces(list: &[Stake]) -> Vec<Piece> {
        let mut x = 0.0;
        list.iter()
            .map(|s| {
                let b = span(&s.area);
                let mut p = Piece::new("stake", s.area.clone(), vec![Place::front([x - b[0], 0.0, -b[1]])]);
                p.marks = s.marks.clone();
                x += b[2] - b[0] + 15.0;
                p
            })
            .collect()
    }
}

impl Generator for GardenStake {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "gardenStake"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_garden_stake"
    }
    fn title_key(&self) -> &'static str {
        "gst.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("gst.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.start();
        take_enum(&s, "form", &mut self.form, &FIGURES);
        for (k, v, lo, hi) in [("pole", &mut self.pole, 20.0, 2000.0), ("gap", &mut self.gap, 0.0, 200.0), ("screw", &mut self.screw, 0.0, 10.0), ("play", &mut self.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_enum(&s, "theme", &mut self.theme, &super::wall_clock::WREATH);
        take_text(&s, "names", &mut self.names, 400);
        take_num(&s, "h", &mut self.h, 4.0, 200.0);
        take_num(&s, "t", &mut self.t, 1.0, 20.0);
        take_count(&s, "n", &mut self.n, 1, 20);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        for (k, v, lo, hi) in [("margin", &mut o.margin, 3.0, 80.0), ("radius", &mut o.radius, 0.0, 80.0), ("spike", &mut o.spike, 30.0, 800.0), ("sw", &mut o.sw, 4.0, 60.0), ("size", &mut o.size, 10.0, 600.0), ("link", &mut o.link, 1.0, 20.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "two", &mut o.two);
        take_bool(&s, "open", &mut o.open);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "theme": self.theme, "names": self.names, "h": self.h, "t": self.t, "n": self.n, "shape": o.shape, "margin": o.margin, "radius": o.radius, "spike": o.spike, "sw": o.sw,
            "size": o.size, "link": o.link, "two": o.two, "open": o.open, "form": self.form, "pole": self.pole, "gap": self.gap, "screw": self.screw, "play": self.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "layout");
        let old = self.kind.clone();
        pick(ui, tx, "gst-kind", tx.t("lmp.kind"), &mut self.kind, &KINDS, "gst.kind.");
        let extra = |k: &str| k == "signs" || k == "cross";
        if self.kind != old && (extra(&old) || extra(&self.kind)) {
            self.start();
        }
        if extra(&self.kind) {
            self.more_fields(ui, c);
            return;
        }
        let label = self.kind == "label";
        if label {
            super::form::card(ui, tx, "text");
            super::text(ui, tx.t("gst.names"), &mut self.names, 400);
            hint(ui, tx.t("gst.namesHint"));
            num(ui, tx.t("gst.h"), &mut self.h, 4.0, 200.0, 0.5, "mm");
            self.words.font_fields(ui, tx, "gst");
            check(ui, tx.t("gst.open"), &mut self.o.open);
            if self.o.open {
                num(ui, tx.t("osg.link"), &mut self.o.link, 1.0, 20.0, 0.5, "mm");
            }
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "gst-shape", tx.t("gst.shape"), &mut self.o.shape, &SHAPES, "gst.shape.");
            num(ui, tx.t("gst.margin"), &mut self.o.margin, 3.0, 80.0, 0.5, "mm");
            if ["plate", "arrow"].contains(&self.o.shape.as_str()) {
                num(ui, tx.t("part.radius"), &mut self.o.radius, 0.0, 80.0, 0.5, "mm");
            }
        }
        super::form::card(ui, tx, "deco");
        if label {
            pick(ui, tx, "gst-theme", tx.t("gst.top"), &mut self.theme, &super::wall_clock::WREATH, "box.pat.");
        } else {
            pick(ui, tx, "gst-theme", tx.t("cst.theme"), &mut self.theme, &super::wall_clock::WREATH[1..], "box.pat.");
            count(ui, tx.t("gst.n"), &mut self.n, 1, 20);
        }
        if self.theme != "none" {
            num(ui, tx.t("gst.size"), &mut self.o.size, 10.0, 600.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "mount");
        num(ui, tx.t("gst.spike"), &mut self.o.spike, 30.0, 800.0, 5.0, "mm");
        num(ui, tx.t("gst.sw"), &mut self.o.sw, 4.0, 60.0, 0.5, "mm");
        if label {
            check(ui, tx.t("gst.two"), &mut self.o.two);
        }
        num(ui, tx.t("box.t"), &mut self.t, 1.0, 20.0, 0.1, "mm");
        hint(ui, tx.t("gst.wet"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.25, elev: 0.15, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if self.kind == "signs" || self.crosses() {
            return Some((view(&self.more(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.t));
        }
        Some((view(&Self::pieces(&self.made(c, 0.0, &mut vec![]))), self.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if self.kind == "signs" || self.crosses() {
            return self.build_more(c, tool);
        }
        let made = self.made(c, tool, &mut warn);
        if made.is_empty() || (self.kind == "figure" && self.theme == "none") {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        }
        let (o, f, min) = (&self.o, |v: f64| to_fixed(v, 1), least(c.mode));
        let loose: usize = made.iter().map(|s| s.loose).sum();
        if loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", loose.to_string())]));
        }
        // die Spitze ist mit Absicht dünn: nur Stellen über ihr zählen
        let thin = made.iter().filter_map(|s| s.thin.map(|t| (t, span(&s.area)[1] + o.spike * 0.62))).filter(|(t, y)| t.1[1] > *y).map(|(t, _)| t.0).fold(f64::MAX, f64::min);
        if thin < min - 0.05 && o.open && self.kind == "label" {
            warn.push(tx.tv("lstn.warnThin", &[("w", f(thin)), ("min", f(min))]));
        }
        if o.spike > 16.0 * o.sw {
            warn.push(tx.tv("gst.warnSpike", &[("v", to_fixed(o.spike / 16.0, 0))]));
        }
        let size = made.iter().fold([0.0_f64; 2], |m, s| [m[0].max(s.size[0]), m[1].max(s.size[1])]);
        let l = laid(tx, &Self::pieces(&made), c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("gst.info", &[("n", n.clone()), ("w", to_fixed(size[0], 0)), ("h", to_fixed(size[1], 0))])];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("gst.done", &[("n", n)]), parts: l.parts }
    }
}

impl GardenStake {
    fn more_fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, cross) = (c.tx, self.crosses());
        let o = &mut self.o;
        if cross {
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "gst-cross", tx.t("cst.shape"), &mut self.form, &FIGURES, "form.");
            num(ui, tx.t("gst.size"), &mut o.size, 10.0, 600.0, 1.0, "mm");
            count(ui, tx.t("gst.n"), &mut self.n, 1, 20);
        } else {
            super::form::card(ui, tx, "text");
            super::text(ui, tx.t("gst.arrows"), &mut self.names, 400);
            hint(ui, tx.t("gst.arrowsHint"));
            num(ui, tx.t("gst.h"), &mut self.h, 4.0, 200.0, 0.5, "mm");
            self.words.font_fields(ui, tx, "gst");
            check(ui, tx.t("gst.open"), &mut o.open);
            if o.open {
                num(ui, tx.t("osg.link"), &mut o.link, 1.0, 20.0, 0.5, "mm");
            }
            super::form::card(ui, tx, "size");
            num(ui, tx.t("gst.margin"), &mut o.margin, 3.0, 80.0, 0.5, "mm");
            num(ui, tx.t("gst.gap"), &mut self.gap, 0.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "mount");
        num(ui, tx.t(if cross { "gst.over" } else { "gst.under" }), &mut self.pole, 20.0, 2000.0, 5.0, "mm");
        num(ui, tx.t("gst.deep"), &mut o.spike, 30.0, 800.0, 5.0, "mm");
        num(ui, tx.t(if cross { "gst.sw" } else { "gst.post" }), &mut o.sw, 4.0, 60.0, 0.5, "mm");
        if !cross {
            num(ui, tx.t("crk.screw"), &mut self.screw, 0.0, 10.0, 0.5, "mm");
        }
        num(ui, tx.t("box.t"), &mut self.t, 1.0, 20.0, 0.1, "mm");
        if cross {
            num(ui, tx.t("ds.play"), &mut self.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
        hint(ui, tx.t("gst.wet"));
    }
    fn build_more(&self, c: &Ctx, tool: f64) -> Out {
        let (tx, mut warn, cross) = (c.tx, vec![], self.crosses());
        let Ok(m) = self.more(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t(if cross { "gst.warnCross" } else { "osg.warnCalc" })], ..Out::default() };
        };
        let f = |v: f64| to_fixed(v, 0);
        if m.loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", m.loose.to_string())]));
        }
        if !cross && self.o.open && self.o.link < least(c.mode) - 0.05 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(least(c.mode), 1))]));
        }
        if cross && tool > self.t + self.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(self.t + self.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("gst.infoMore", &[("n", n.clone()), ("w", f(m.size[0])), ("h", f(m.size[1]))]), tx.t(if cross { "gst.buildCross" } else { "gst.buildSigns" })];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("gst.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn signposts_and_crossed_figures() {
        let tx = Texts::new("de");
        let sets = FIGURES.iter().map(|f| (format!(r#"{{"kind":"cross","form":"{f}","n":2}}"#), 4)).chain([
            (r#"{"kind":"signs"}"#.to_string(), 4),
            (r#"{"kind":"signs","names":"Garten","screw":0}"#.to_string(), 2),
            (r#"{"kind":"signs","names":"Oma, Opa, Bad, Boot, Obst","open":true,"h":40}"#.to_string(), 6),
        ]);
        for (i, (set, n)) in sets.enumerate() {
            for (mode, tool) in [("laser", None), ("mill", Some(2.0))] {
                let c = Ctx { tx: &tx, bed: [1500.0, 1500.0], mode, tool_d: tool };
                let mut g = GardenStake::default();
                g.load(&set);
                let m = g.more(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, g.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (n, 0), "{i} {set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), n, "{set}");
                let mut h = GardenStake::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        let mut g = GardenStake::default();
        g.load(r#"{"kind":"cross","size":15,"t":6}"#);
        assert_eq!(g.build(&c).warn, vec![tx.t("gst.warnCross")]);
    }
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_stake_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in super::super::wall_clock::WREATH.iter().enumerate() {
            for shape in SHAPES {
                for kind in ["label", "figure"] {
                    if kind == "figure" && *theme == "none" {
                        continue;
                    }
                    let (mode, tool) = if i % 2 == 0 { ("plasma", None) } else { ("mill", Some(2.0)) };
                    let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                    let mut g = GardenStake::default();
                    g.load(&format!(r#"{{"kind":"{kind}","shape":"{shape}","theme":"{theme}","names":"Bohne, Möhren; Äpfel","two":{},"open":{},"h":30,"size":70}}"#, i % 3 == 0, i % 4 < 2));
                    let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]);
                    let name = format!("{kind} {shape} {theme}");
                    super::super::build3d::check_kit(&name, &GardenStake::pieces(&m), g.t);
                    assert_eq!((m.len(), g.build(&c).parts.len()), (3, 3), "{name}");
                    assert!(m.iter().all(|s| s.loose == 0), "{name}");
                }
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode: "laser", tool_d: None };
        assert!(GardenStake::default().build(&c).warn.is_empty(), "{:?}", GardenStake::default().build(&c).warn);
        for (set, key) in [(r#"{"open":true,"link":1}"#, "lstn.warnThin"), (r#"{"spike":300}"#, "gst.warnSpike")] {
            let mut g = GardenStake::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
