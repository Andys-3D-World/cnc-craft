//! PFLANZENSTÄNDER – Fenster zu den Rechnungen aus core/src/plantstand.rs und plantmore.rs
use super::boxkit::hint;
use super::build3d::{laid, string, view};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::jsmath::to_fixed;
use crate::plantmore;
use crate::plantstand::{least_high, outline, stand, Opts, Stand, MORE, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

/// ein Topf mit nasser Erde, grob: so hoch wie 0,9 mal sein Durchmesser, 1,4 kg je Liter
fn weight(pot: f64) -> f64 {
    std::f64::consts::PI / 4.0 * pot * pot * 0.9 * pot * 1.4e-6
}

/// die ersten drei stehen (plantstand.rs), Ampel und Wandhalter kommen aus plantmore.rs
const KINDS: [&str; 5] = ["cross", "hold", "stairs", "hang", "wall"];

pub struct PlantStand {
    pub o: Opts,
    theme: String,
    /// Ampel und Wandhalter: Rand um den Topf, Schnüre, ihr Loch, Schrauben
    rim: f64,
    cords: usize,
    cord: f64,
    screw: f64,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), pot: 160.0, h: 180.0, shape: "round".into(), ring: true, rise: 80.0, n: 3, w: 450.0, motif: vec![], size: 40.0, t: 6.0, play: 0.15, tool: 0.0 };
    match kind {
        "hold" => Opts { rise: 60.0, ..o },
        // kleine Töpfe auf der Fensterbank: so passt jedes Teil auf ein Bett mit 300 mm
        "stairs" => Opts { pot: 80.0, h: 70.0, rise: 70.0, w: 270.0, ..o },
        "hang" => Opts { pot: 120.0, h: 80.0, ..o },
        "wall" => Opts { pot: 120.0, h: 90.0, size: 45.0, ..o },
        _ => o,
    }
}
impl Default for PlantStand {
    fn default() -> Self {
        PlantStand { o: preset("cross"), theme: "spring".into(), rim: 28.0, cords: 3, cord: 5.0, screw: 4.5 }
    }
}
impl PlantStand {
    fn hangs(&self) -> bool {
        self.o.kind == "hang" || self.o.kind == "wall"
    }
    fn more(&self, tool: f64) -> plantmore::Opts {
        let o = &self.o;
        plantmore::Opts { wall: o.kind == "wall", n: 1, gap: 0.0, strip: 0.0, pot: o.pot, rim: self.rim, h: o.h, form: outline(&o.shape, o.pot + 2.0 * self.rim), cords: self.cords, cord: self.cord, screw: self.screw, motif: theme(&self.theme).and_then(|t| tile(t.0[0])).into_iter().collect(), size: o.size, t: o.t, play: o.play, tool }
    }
    fn made(&self, tool: f64) -> Option<Stand> {
        if self.hangs() {
            return plantmore::build(&self.more(tool)).ok().map(|m| Stand { pieces: m.pieces, size: m.size, motif: m.motif });
        }
        let motif = theme(&self.theme).and_then(|t| tile(t.0[0])).unwrap_or_default();
        stand(&Opts { tool, motif, ..self.o.clone() }).ok()
    }
}

impl Generator for PlantStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "plantStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_plant_stand"
    }
    fn title_key(&self) -> &'static str {
        "pst.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pst.desc")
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
        take_enum(&s, "kind", &mut self.o.kind, &KINDS);
        self.o = preset(&self.o.kind);
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_count(&s, "n", &mut o.n, 2, 6);
        for (k, v, lo, hi) in [("pot", &mut o.pot, 40.0, 600.0), ("h", &mut o.h, 20.0, 1000.0), ("rise", &mut o.rise, 10.0, 400.0), ("w", &mut o.w, 100.0, 1500.0), ("size", &mut o.size, 12.0, 200.0), ("t", &mut o.t, 3.0, 30.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "ring", &mut o.ring);
        take_count(&s, "cords", &mut self.cords, 3, 6);
        for (k, v, lo, hi) in [("rim", &mut self.rim, 10.0, 200.0), ("cord", &mut self.cord, 1.0, 20.0), ("screw", &mut self.screw, 0.0, 10.0)] {
            take_num(&s, k, v, lo, hi);
        }
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "theme": self.theme, "shape": o.shape, "n": o.n, "pot": o.pot, "h": o.h, "rise": o.rise, "w": o.w, "size": o.size, "t": o.t, "play": o.play, "ring": o.ring, "rim": self.rim, "cords": self.cords, "cord": self.cord, "screw": self.screw }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "pst-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "pst.kind.");
        if self.o.kind != old {
            self.o = preset(&self.o.kind);
        }
        if self.hangs() {
            self.hang_fields(ui, c);
            return;
        }
        let o = &mut self.o;
        let (cross, stairs) = (o.kind == "cross", o.kind == "stairs");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("pst.pot"), &mut o.pot, 40.0, 600.0, 5.0, "mm");
        num(ui, tx.t(if stairs { "pst.low" } else { "pst.h" }), &mut o.h, 20.0, 1000.0, 5.0, "mm");
        if !cross {
            num(ui, tx.t(if stairs { "pst.step" } else { "pst.arm" }), &mut o.rise, 10.0, 400.0, 5.0, "mm");
        }
        if stairs {
            count(ui, tx.t("pst.n"), &mut o.n, 2, 6);
            num(ui, tx.t("part.width"), &mut o.w, 100.0, 1500.0, 10.0, "mm");
        } else {
            super::form::card(ui, tx, "shape");
            if cross {
                pick(ui, tx, "pst-shape", tx.t("cst.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "cst.shape.");
            }
            check(ui, tx.t(if cross { "pst.ring" } else { "pst.plate" }), &mut o.ring);
        }
        if cross || stairs {
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "pst-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            if self.theme != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 12.0, 200.0, 1.0, "mm");
            }
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 30.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("pst.load"));
        hint(ui, tx.t("pst.wet"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.55, elev: 0.4, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        if self.o.kind == "hang" {
            // die Schnüre: durch Platte und Ring senkrecht, dann zur Scheibe und darüber zusammen
            let m = plantmore::build(&self.more(0.0)).unwrap_or_default();
            let (high, tint) = (m.size[2], [222, 210, 184]);
            let mut v = view(&m.pieces);
            let l = v.as_array_mut()?;
            for (a, b) in m.cords.iter().zip(&m.top) {
                l.push(string("advCord", [a[0], a[1], -12.0], [a[0], a[1], self.o.h], 2.0, tint));
                l.push(string("advCord", [a[0], a[1], self.o.h], [b[0], b[1], high], 2.0, tint));
                l.push(string("advCord", [b[0], b[1], high], [0.0, 0.0, high + 40.0], 2.0, tint));
            }
            l.push(string("advCord", [0.0, 0.0, high + 40.0], [0.0, 0.0, high + 110.0], 3.0, tint));
            return Some((v, self.o.t));
        }
        Some((view(&self.made(0.0).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, stairs) = (&self.o, self.o.kind == "stairs");
        let stop = |w: String| Out { warn: vec![w], ..Out::default() };
        let hangs = self.hangs();
        let need = if hangs { plantmore::least(&self.more(tool)) } else { least_high(o) };
        if hangs && self.rim < need[0] - 1e-6 {
            return stop(tx.tv("pst.warnRim", &[("v", to_fixed(need[0].ceil(), 0))]));
        }
        if hangs && o.h < need[1] - 1e-6 {
            return stop(tx.tv("pst.warnHigh", &[("v", to_fixed(need[1].ceil(), 0))]));
        }
        if o.pot < 8.0 * o.t - 1e-6 {
            return stop(tx.tv("pst.warnPot", &[("v", to_fixed(8.0 * o.t, 0))]));
        }
        if !hangs && o.h < need[0] - 1e-6 {
            return stop(tx.tv("pst.warnLow", &[("h", to_fixed(need[0].ceil(), 0))]));
        }
        if !hangs && o.rise < need[1] - 1e-6 {
            return stop(tx.tv("pst.warnRise", &[("v", to_fixed(need[1], 0))]));
        }
        let Some(m) = self.made(tool) else {
            return stop(tx.t("osg.warnCalc"));
        };
        let f = |v: f64| to_fixed(v, 0);
        // Töpfe nebeneinander auf einer Stufe
        let row = if stairs { ((o.w - 2.0 * o.t) / o.pot).floor().max(1.0) } else { 1.0 };
        let kg = weight(o.pot) * row;
        if kg > o.t {
            warn.push(tx.tv("pst.warnThin", &[("k", f(kg.ceil())), ("t", to_fixed(o.t, 1))]));
        }
        if !hangs && m.size[2] > if stairs { 1.5 * m.size[1] } else { 2.5 * m.size[0] } {
            warn.push(tx.t("pst.warnTip"));
        }
        if !["hold", "hang"].contains(&o.kind.as_str()) && self.theme != "none" && m.motif == 0.0 {
            warn.push(tx.t("pnh.warnMotif"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv(if stairs { "pst.kgStep" } else { "pst.kg" }, &[("p", f(o.pot)), ("m", f(row)), ("k", f(kg.ceil()))]),
            tx.t(&format!("pst.build.{}", o.kind)),
        ];
        if o.kind == "hang" {
            // gerades Stück, schräges Stück und 250 mm für die Knoten
            let r = o.pot / 2.0 + self.rim / 2.0;
            let l = o.h + (m.size[2] - o.h).hypot(0.7 * r) + 250.0;
            info.insert(2, tx.tv("pst.cordInfo", &[("n", self.cords.to_string()), ("l", f((l / 50.0).ceil() * 50.0))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

impl PlantStand {
    /// Felder von Ampel und Wandhalter
    fn hang_fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, wall) = (c.tx, self.o.kind == "wall");
        let o = &mut self.o;
        super::form::card(ui, tx, "size");
        num(ui, tx.t("pst.hole"), &mut o.pot, 40.0, 600.0, 1.0, "mm");
        hint(ui, tx.t("pst.holeHint"));
        num(ui, tx.t("pst.rim"), &mut self.rim, 10.0, 200.0, 1.0, "mm");
        num(ui, tx.t(if wall { "pst.under" } else { "pst.gap" }), &mut o.h, 20.0, 1000.0, 5.0, "mm");
        if wall {
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "pst-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            if self.theme != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 12.0, 200.0, 1.0, "mm");
            }
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("crk.screw"), &mut self.screw, 0.0, 10.0, 0.5, "mm");
        } else {
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "pst-shape", tx.t("cst.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "cst.shape.");
            super::form::card(ui, tx, "hang");
            count(ui, tx.t("pst.cords"), &mut self.cords, 3, 6);
            num(ui, tx.t("pst.cord"), &mut self.cord, 1.0, 20.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 3.0, 30.0, 0.1, "mm");
        if wall {
            num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
        hint(ui, tx.t(if wall { "pst.wallLoad" } else { "pst.hangLoad" }));
        hint(ui, tx.t("pst.wetHang"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hanging_planters_can_be_cut() {
        let tx = Texts::new("de");
        for (i, (kind, shape)) in super::super::forms(&SHAPES, &MORE).iter().map(|s| ("hang", *s)).chain([("wall", "round")]).enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
            let mut g = PlantStand::default();
            g.load(&format!(r#"{{"kind":"{kind}","shape":"{shape}","cords":{}}}"#, 3 + i % 4));
            let m = g.made(tool.unwrap_or(0.0)).unwrap();
            super::super::build3d::check_kit(&format!("{kind} {shape}"), &m.pieces, g.o.t);
            let o = g.build(&c);
            assert_eq!((o.parts.len(), o.warn.len()), (if kind == "hang" { 3 } else { 4 }, 0), "{kind} {shape}: {:?}", o.warn);
            let strings = if kind == "hang" { 3 * g.cords + 1 } else { 0 };
            assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + strings);
            let mut h = PlantStand::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"kind":"wall","rim":10}"#, "pst.warnRim"), (r#"{"kind":"wall","h":30}"#, "pst.warnHigh"), (r#"{"kind":"hang","rim":10}"#, "pst.warnRim")] {
            let mut g = PlantStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_plant_stand_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            for (kind, more) in [("cross", format!(r#""shape":"{}","ring":{}"#, SHAPES[i % 3], i % 2 == 0)), ("hold", format!(r#""ring":{}"#, i % 2 == 0)), ("stairs", format!(r#""n":{},"rise":110"#, 2 + i % 3))] {
                let set = format!(r#"{{"kind":"{kind}","theme":"{theme}",{more}}}"#);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(4.0)) };
                let c = Ctx { tx: &tx, bed: [2500.0, 1500.0], mode, tool_d: tool };
                let mut g = PlantStand::default();
                g.load(&set);
                let m = g.made(tool.unwrap_or(0.0)).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(m.motif > 0.0, *theme != "none" && kind != "hold", "{set}");
                let mut h = PlantStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    /// von Hand: 20 cm Topf, 18 cm hoch: 5,65 Liter, mal 1,4 = 7,9 kg
    #[test]
    fn a_wet_pot_is_heavy() {
        assert!((weight(200.0) - 7.917).abs() < 0.001, "{}", weight(200.0));
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2500.0, 1500.0], mode: "mill", tool_d: Some(4.0) };
        assert!(PlantStand::default().build(&c).warn.is_empty(), "{:?}", PlantStand::default().build(&c).warn);
        for (set, key) in [(r#"{"pot":40}"#, "pst.warnPot"), (r#"{"h":25}"#, "pst.warnLow"), (r#"{"kind":"hold","h":30}"#, "pst.warnLow"), (r#"{"kind":"stairs","rise":10}"#, "pst.warnRise"), (r#"{"pot":300}"#, "pst.warnThin"), (r#"{"h":600}"#, "pst.warnTip"), (r#"{"h":40}"#, "pnh.warnMotif"), (r#"{"t":3.5}"#, "sw.warn.tool")] {
            let mut g = PlantStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
