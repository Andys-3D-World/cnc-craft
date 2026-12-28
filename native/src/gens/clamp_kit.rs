//! SPANNHILFEN – Fenster zur Rechnung aus core/src/clamps.rs
use super::boxkit::hint;
use super::build3d::{extra, laid, view};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::clamps::{clamps, preset, Opts, KINDS};
use crate::flatkit::rect;
use crate::jsmath::{js_num, to_fixed};
use crate::kit::Place;
use eframe::egui;
use serde_json::{json, Value};

/// steiler rutscht Holz auf Holz leicht zurück: Steigung etwa 1 : 8
const STEEP: f64 = 7.2;

pub struct ClampKit {
    pub o: Opts,
}
impl Default for ClampKit {
    fn default() -> Self {
        ClampKit { o: preset("cam") }
    }
}

impl Generator for ClampKit {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "clampKit"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_clamp_kit"
    }
    fn title_key(&self) -> &'static str {
        "clp.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("clp.desc")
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
        let o = &mut self.o;
        take_count(&s, "n", &mut o.n, 1, 12);
        take_count(&s, "stops", &mut o.stops, 0, 12);
        take_count(&s, "layers", &mut o.layers, 1, 3);
        for (k, v, lo, hi) in [("screw", &mut o.screw, 3.0, 16.0), ("stroke", &mut o.stroke, 1.0, 20.0), ("r", &mut o.r, 10.0, 60.0), ("lever", &mut o.lever, 20.0, 200.0), ("len", &mut o.len, 40.0, 300.0), ("slope", &mut o.slope, 5.0, 20.0),
            ("reach", &mut o.reach, 60.0, 300.0), ("high", &mut o.high, 5.0, 120.0), ("step", &mut o.step, 2.0, 20.0), ("cell", &mut o.cell, 5.0, 40.0), ("bed", &mut o.bed, 11.0, 100.0), ("sheet", &mut o.sheet, 0.5, 20.0),
            ("over", &mut o.over, 3.0, 40.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.5)] {
            take_num(&s, k, v, lo, hi);
        }
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "n": o.n, "stops": o.stops, "layers": o.layers, "screw": o.screw, "stroke": o.stroke, "r": o.r, "lever": o.lever, "len": o.len, "slope": o.slope, "reach": o.reach, "high": o.high, "step": o.step,
            "cell": o.cell, "bed": o.bed, "sheet": o.sheet, "over": o.over, "t": o.t, "play": o.play }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "clp-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "clp.kind.") {
            self.o = preset(&self.o.kind);
        }
        let o = &mut self.o;
        let kind = o.kind.clone();
        hint(ui, tx.t(&format!("clp.for.{kind}")));
        count(ui, tx.t(&format!("clp.n.{kind}")), &mut o.n, 1, 12);
        if kind != "step" {
            count(ui, tx.t("clp.stops"), &mut o.stops, 0, 12);
        }
        super::form::card(ui, tx, "size");
        match kind.as_str() {
            "cam" => {
                num(ui, tx.t("clp.r"), &mut o.r, 10.0, 60.0, 1.0, "mm");
                num(ui, tx.t("clp.stroke"), &mut o.stroke, 1.0, 20.0, 0.5, "mm");
                num(ui, tx.t("clp.lever"), &mut o.lever, 20.0, 200.0, 5.0, "mm");
            }
            "wedge" => {
                num(ui, tx.t("clp.len"), &mut o.len, 40.0, 300.0, 5.0, "mm");
                num(ui, tx.t("clp.slope"), &mut o.slope, 5.0, 20.0, 1.0, "");
            }
            "step" => {
                num(ui, tx.t("clp.reach"), &mut o.reach, 60.0, 300.0, 5.0, "mm");
                num(ui, tx.t("clp.high"), &mut o.high, 5.0, 120.0, 1.0, "mm");
                num(ui, tx.t("clp.step"), &mut o.step, 2.0, 20.0, 0.5, "mm");
            }
            _ => {
                num(ui, tx.t("clp.cell"), &mut o.cell, 5.0, 40.0, 0.1, "mm");
                num(ui, tx.t("clp.bed"), &mut o.bed, 11.0, 100.0, 1.0, "mm");
                num(ui, tx.t("clp.sheet"), &mut o.sheet, 0.5, 20.0, 0.1, "mm");
                num(ui, tx.t("clp.over"), &mut o.over, 3.0, 40.0, 1.0, "mm");
            }
        }
        if kind != "pins" {
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("clp.screw"), &mut o.screw, 3.0, 16.0, 0.1, "mm");
            hint(ui, tx.t("clp.screwHint"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 2.0, 20.0, 0.1, "mm");
        if kind == "cam" || kind == "wedge" {
            count(ui, tx.t("clp.layers"), &mut o.layers, 1, 3);
        }
        if kind == "pins" {
            num(ui, tx.t("clp.play"), &mut o.play, 0.0, 1.5, 0.05, "mm");
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        let (yaw, elev) = match self.o.kind.as_str() {
            "step" => (0.75, 0.35),
            "pins" => (0.6, 0.4),
            _ => (0.35, 0.8),
        };
        super::box3d::Cam { yaw, elev, ..Default::default() }
    }
    fn panels3d(&self, _: &Ctx) -> Option<(Value, f64)> {
        let m = clamps(&Opts { tool: 0.0, ..self.o.clone() }).unwrap_or_default();
        let mut v = view(&m.pieces);
        if let Some((b, z, t)) = m.work {
            // die Dicke geht bei `flat` nach oben
            v.as_array_mut()?.extend(extra("clpWork", &rect(b[0], b[1], b[2], b[3]), &Place::flat([0.0, 0.0, z]), t, [0x8f, 0xa9, 0xbf]));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, one) = (&self.o, |v: f64| to_fixed(v, 1));
        let Ok(m) = clamps(&Opts { tool, ..o.clone() }) else {
            return Out { warn: vec![tx.t(&format!("clp.warnSmall.{}", o.kind))], ..Out::default() };
        };
        if m.angle > STEEP {
            warn.push(tx.tv("clp.warnSteep", &[("v", one(m.angle))]));
        }
        if o.kind != "pins" && o.kind != "step" && tool > o.screw + 1e-6 {
            warn.push(tx.tv("clp.warnTool", &[("d", js_num(o.screw))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("clp.parts", &[("n", n.clone())])];
        match o.kind.as_str() {
            "pins" => {}
            "step" => info.push(tx.tv("clp.range.step", &[("a", js_num(m.range[0])), ("b", js_num(m.range[1])), ("s", one(m.slot)), ("k", m.plies.to_string())])),
            k => info.push(tx.tv(&format!("clp.range.{k}"), &[("a", one(m.range[0])), ("b", one(m.range[1])), ("v", one(m.angle))])),
        }
        info.push(tx.t(&format!("clp.build.{}", o.kind)));
        info.push(tx.t(if o.kind == "pins" { "clp.safeLaser" } else { "clp.safe" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("trl.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_clamp_can_be_cut() {
        let tx = Texts::new("de");
        for i in 0..6 {
            for kind in KINDS {
                let d = preset(kind);
                let k = i as f64;
                let set = json!({ "kind": kind, "n": 1 + i, "stops": i, "layers": 1 + i % 3, "screw": 5 + i, "r": 18.0 + 3.0 * k, "stroke": 3.0 + 0.6 * k, "len": 80 + 15 * i, "slope": 8 + i, "reach": 100 + 15 * i, "high": 20 + 8 * i, "step": 4 + i,
                    "cell": 8 + 2 * i, "bed": 18 + 6 * i, "sheet": 1.5 + k, "over": 10 + 2 * i, "t": d.t + 0.5 * k }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = ClampKit::default();
                g.load(&set);
                let m = clamps(&Opts { tool: tool.unwrap_or(0.0), ..g.o.clone() }).unwrap_or_else(|e| panic!("{set} {e}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + 1, "{set}");
                let mut h = ClampKit::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        for kind in KINDS {
            let mut g = ClampKit::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.is_empty(), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "mill", tool_d: Some(8.0) };
        for (set, key) in [(r#"{"r":10}"#, "clp.warnSmall.cam"), (r#"{"kind":"wedge","len":40,"slope":5,"t":20}"#, "clp.warnSmall.wedge"), (r#"{"kind":"step","reach":60}"#, "clp.warnSmall.step"), (r#"{"kind":"pins","t":12}"#, "clp.warnSmall.pins"),
            (r#"{"kind":"wedge","slope":5}"#, "clp.warnSteep"), ("{}", "clp.warnTool")] {
            let mut g = ClampKit::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
