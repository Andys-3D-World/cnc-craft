//! ETAGERE, MUFFIN-STÄNDER UND TORTENPLATTE – Fenster zu den Rechnungen aus core/src/tierstand.rs und cakestand.rs
use super::boxkit::hint;
use super::build3d::{laid, view};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::cakestand::cake;
use crate::jsmath::to_fixed;
use crate::tierstand::{tier, Opts, Tier, MORE, SHAPES, TOPS};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 3] = ["tiers", "cups", "cake"];

pub struct TierStand {
    kind: String,
    pub o: Opts,
    theme: String,
}
impl Default for TierStand {
    fn default() -> Self {
        TierStand::preset("tiers")
    }
}
impl TierStand {
    fn preset(kind: &str) -> Self {
        let o = Opts { shape: "scallop".into(), n: 3, low: 280.0, high: 180.0, gap: 100.0, t: 4.0, top: "ring".into(), tiles: vec![], size: 16.0, open: true, cup: 55.0, play: 0.15, tool: 0.0 };
        let o = match kind {
            "cups" => Opts { low: 330.0, high: 230.0, ..o },
            "cake" => Opts { n: 1, low: 300.0, gap: 90.0, ..o },
            _ => o,
        };
        TierStand { kind: kind.into(), o, theme: "love".into() }
    }
    fn made(&self, tool: f64) -> Option<Tier> {
        let tiles = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let o = Opts { tool, tiles, cup: if self.kind == "cups" { self.o.cup } else { 0.0 }, ..self.o.clone() };
        if self.kind == "cake" { cake(&o) } else { tier(&o) }.ok()
    }
}

impl Generator for TierStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "tierStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_tier_stand"
    }
    fn title_key(&self) -> &'static str {
        "tir.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tir.desc")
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
        let mut kind = "tiers".to_string();
        take_enum(&s, "kind", &mut kind, &KINDS);
        *self = Self::preset(&kind);
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_count(&s, "n", &mut o.n, 1, 5);
        for (k, v, lo, hi) in [("low", &mut o.low, 80.0, 800.0), ("high", &mut o.high, 60.0, 800.0), ("gap", &mut o.gap, 15.0, 400.0), ("cup", &mut o.cup, 20.0, 150.0), ("t", &mut o.t, 2.0, 20.0), ("size", &mut o.size, 5.0, 100.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "open", &mut o.open);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": self.kind, "theme": self.theme, "shape": o.shape, "top": o.top, "n": o.n, "low": o.low, "high": o.high, "gap": o.gap, "t": o.t, "size": o.size, "open": o.open, "cup": o.cup, "play": o.play }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "tir-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "tir.kind.");
        if self.kind != old {
            // Form, Motive und Material bleiben
            let new = Self::preset(&self.kind);
            self.o = Opts { shape: self.o.shape.clone(), t: self.o.t, play: self.o.play, ..new.o };
        }
        let (cups, cake) = (self.kind == "cups", self.kind == "cake");
        let o = &mut self.o;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "tir-shape", tx.t("tir.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "tir.shape.");
        if !cake {
            pick(ui, tx, "tir-top", tx.t("tir.top"), &mut o.top, &TOPS, "tir.top.");
        }
        super::form::card(ui, tx, "size");
        if !cake {
            count(ui, tx.t("tir.n"), &mut o.n, 1, 5);
        }
        num(ui, tx.t(if cake { "part.width" } else { "tir.low" }), &mut o.low, 80.0, 800.0, 5.0, "mm");
        if cake {
            num(ui, tx.t("tir.cakeHigh"), &mut o.gap, 15.0, 400.0, 5.0, "mm");
        } else if o.n > 1 {
            num(ui, tx.t("tir.high"), &mut o.high, 60.0, 800.0, 5.0, "mm");
            num(ui, tx.t("tir.gap"), &mut o.gap, 30.0, 400.0, 5.0, "mm");
        }
        if cups {
            super::form::card(ui, tx, "holes");
            num(ui, tx.t("tir.cup"), &mut o.cup, 20.0, 150.0, 1.0, "mm");
            hint(ui, tx.t("tir.cupHint"));
        } else {
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "tir-theme", tx.t("tir.theme"), &mut self.theme, &WREATH, "box.pat.");
            if self.theme != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 5.0, 100.0, 1.0, "mm");
                check(ui, tx.t("tir.open"), &mut o.open);
            }
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("tir.food"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (cups, cake) = (self.kind == "cups", self.kind == "cake");
        let Some(m) = self.made(tool) else {
            return Out { warn: vec![tx.t(if cake { "tir.warnCake" } else { "osg.warnCalc" })], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        if let Some((i, q)) = m.plates.iter().enumerate().find(|(_, q)| q[0] < q[1] - 1e-6) {
            warn.push(tx.tv("tir.warnSmall", &[("n", (i + 1).to_string()), ("v", f(q[1].ceil()))]));
        }
        if !cups && self.theme != "none" && m.motifs == 0 {
            warn.push(tx.t("tir.warnMotif"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv(if cake { "tir.infoCake" } else { "tir.info" }, &[("n", n.clone()), ("d", f(o.low)), ("h", f(m.tall))]), tx.t(if cake { "tir.buildCake" } else { "tir.build" })];
        if cups {
            info.insert(1, tx.tv("tir.cups", &[("k", m.motifs.to_string())]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_stand_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
            let mut g = TierStand::default();
            g.load(&format!(r#"{{"theme":"{theme}","shape":"{}","top":"{}","n":{},"open":{}}}"#, SHAPES[i % 5], TOPS[i % 3], 2 + i % 3, i % 4 < 2));
            let m = g.made(tool.unwrap_or(0.0)).unwrap();
            super::super::build3d::check_kit(theme, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert_eq!(o.parts.len(), 4 + i % 3, "{theme}");
            assert!(o.warn.is_empty(), "{theme}: {:?}", o.warn);
        }
    }
    #[test]
    fn muffins_and_cakes() {
        let tx = Texts::new("de");
        for (i, shape) in super::super::forms(&SHAPES, &MORE).iter().enumerate() {
            for (kind, parts) in [("cups", 5), ("cake", 3)] {
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = TierStand::default();
                // Herz, Blatt und Ähnliches haben innen weniger Platz
                let set = if SHAPES.contains(shape) { String::new() } else { r#","low":560,"high":460"#.to_string() };
                g.load(&format!(r#"{{"kind":"{kind}","shape":"{shape}","theme":"{}"{set}}}"#, WREATH[1 + i % (WREATH.len() - 1)]));
                let m = g.made(tool.unwrap_or(0.0)).unwrap();
                super::super::build3d::check_kit(&format!("{kind} {shape}"), &m.pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!(o.parts.len(), parts, "{kind} {shape}");
                assert!(o.warn.is_empty(), "{kind} {shape}: {:?}", o.warn);
                assert!(m.motifs >= 8, "{kind} {shape}: {}", m.motifs);
                let mut h = TierStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(TierStand::default().build(&c).warn.is_empty(), "{:?}", TierStand::default().build(&c).warn);
        for (set, key) in [(r#"{"high":60}"#, "tir.warnSmall"), (r#"{"size":90}"#, "tir.warnMotif"), (r#"{"t":2.5}"#, "sw.warn.tool"), (r#"{"kind":"cups","high":180}"#, "tir.warnSmall"), (r#"{"kind":"cake","gap":15}"#, "tir.warnCake")] {
            let mut g = TierStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
