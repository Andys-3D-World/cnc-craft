//! PFLANZENSTÄNDER – Fenster zur Rechnung aus core/src/plantstand.rs
use super::boxkit::hint;
use super::build3d::{laid, view};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::jsmath::to_fixed;
use crate::plantstand::{least_high, stand, Opts, Stand, KINDS, MORE, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

/// ein Topf mit nasser Erde, grob: so hoch wie 0,9 mal sein Durchmesser, 1,4 kg je Liter
fn weight(pot: f64) -> f64 {
    std::f64::consts::PI / 4.0 * pot * pot * 0.9 * pot * 1.4e-6
}

pub struct PlantStand {
    pub o: Opts,
    theme: String,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), pot: 160.0, h: 180.0, shape: "round".into(), ring: true, rise: 80.0, n: 3, w: 450.0, motif: vec![], size: 40.0, t: 6.0, play: 0.15, tool: 0.0 };
    match kind {
        "hold" => Opts { rise: 60.0, ..o },
        // kleine Töpfe auf der Fensterbank: so passt jedes Teil auf ein Bett mit 300 mm
        "stairs" => Opts { pot: 80.0, h: 70.0, rise: 70.0, w: 270.0, ..o },
        _ => o,
    }
}
impl Default for PlantStand {
    fn default() -> Self {
        PlantStand { o: preset("cross"), theme: "spring".into() }
    }
}
impl PlantStand {
    fn made(&self, tool: f64) -> Option<Stand> {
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
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "theme": self.theme, "shape": o.shape, "n": o.n, "pot": o.pot, "h": o.h, "rise": o.rise, "w": o.w, "size": o.size, "t": o.t, "play": o.play, "ring": o.ring }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "pst-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "pst.kind.");
        if self.o.kind != old {
            self.o = preset(&self.o.kind);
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
        Some((view(&self.made(0.0).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, stairs) = (&self.o, self.o.kind == "stairs");
        let stop = |w: String| Out { warn: vec![w], ..Out::default() };
        let need = least_high(o);
        if o.pot < 8.0 * o.t - 1e-6 {
            return stop(tx.tv("pst.warnPot", &[("v", to_fixed(8.0 * o.t, 0))]));
        }
        if o.h < need[0] - 1e-6 {
            return stop(tx.tv("pst.warnLow", &[("h", to_fixed(need[0].ceil(), 0))]));
        }
        if o.rise < need[1] - 1e-6 {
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
        if m.size[2] > if stairs { 1.5 * m.size[1] } else { 2.5 * m.size[0] } {
            warn.push(tx.t("pst.warnTip"));
        }
        if o.kind != "hold" && self.theme != "none" && m.motif == 0.0 {
            warn.push(tx.t("pnh.warnMotif"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.tv(if stairs { "pst.kgStep" } else { "pst.kg" }, &[("p", f(o.pot)), ("m", f(row)), ("k", f(kg.ceil()))]),
            tx.t(&format!("pst.build.{}", o.kind)),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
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
