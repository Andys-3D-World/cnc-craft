//! WINDSPIEL – Fenster zur Rechnung aus core/src/windspin.rs
use super::boxkit::hint;
use super::build3d::{laid, laid_nested, view};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::tile;
use crate::jsmath::to_fixed;
use crate::windspin::{spin, Opts, Spin, KINDS};
use eframe::egui;
use serde_json::{json, Value};

const FORMS: [&str; 9] = ["circle", "heart", "star", "flower", "hex", "diamond", "egg", "tree", "pumpkin"];
/// Mitte: wie außen oder eine eigene Form
const CORES: [&str; 6] = ["same", "heart", "star", "flower", "circle", "diamond"];

pub struct WindSpinner {
    pub o: Opts,
    form: String,
    core: String,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), form: vec![], size: 220.0, n: 6, ring: 9.0, gap: 4.0, link: 4.0, core: vec![], eye: 6.0, low: false, cord: 2.0, t: 1.0, turn: 20.0, tool: 0.0 };
    if kind == "thread" { Opts { n: 4, ring: 12.0, gap: 6.0, t: 4.0, turn: 25.0, ..o } } else { o }
}
impl Default for WindSpinner {
    fn default() -> Self {
        WindSpinner { o: preset("thread"), form: "circle".into(), core: "heart".into() }
    }
}
impl WindSpinner {
    fn made(&self, tool: f64) -> Option<Spin> {
        spin(&Opts { tool, form: tile(&self.form)?, core: tile(&self.core).unwrap_or_default(), ..self.o.clone() }).ok()
    }
}

impl Generator for WindSpinner {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "windSpinner"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_wind_spinner"
    }
    fn title_key(&self) -> &'static str {
        "wsp.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wsp.desc")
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
        take_enum(&s, "form", &mut self.form, &FORMS);
        take_enum(&s, "core", &mut self.core, &CORES);
        let o = &mut self.o;
        take_count(&s, "n", &mut o.n, 1, 20);
        for (k, v, lo, hi) in [("size", &mut o.size, 60.0, 1000.0), ("ring", &mut o.ring, 3.0, 60.0), ("gap", &mut o.gap, 0.5, 40.0), ("link", &mut o.link, 1.5, 30.0), ("eye", &mut o.eye, 2.0, 30.0), ("cord", &mut o.cord, 1.0, 10.0), ("t", &mut o.t, 0.5, 15.0), ("turn", &mut o.turn, 0.0, 90.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "low", &mut o.low);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "form": self.form, "core": self.core, "size": o.size, "n": o.n, "ring": o.ring, "gap": o.gap, "link": o.link, "eye": o.eye, "low": o.low, "cord": o.cord, "t": o.t, "turn": o.turn }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "wsp-kind", tx.t("lmp.kind"), &mut self.o.kind, &KINDS, "wsp.kind.");
        if self.o.kind != old {
            self.o = Opts { size: self.o.size, low: self.o.low, ..preset(&self.o.kind) };
        }
        let o = &mut self.o;
        let bend = o.kind == "bend";
        hint(ui, tx.t(if bend { "wsp.bendHint" } else { "wsp.threadHint" }));
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "wsp-form", tx.t("cst.shape"), &mut self.form, &FORMS, "wsp.form.");
        pick(ui, tx, "wsp-core", tx.t("wsp.core"), &mut self.core, &CORES, "wsp.form.");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("tlt.size"), &mut o.size, 60.0, 1000.0, 5.0, "mm");
        count(ui, tx.t("wsp.n"), &mut o.n, 1, 20);
        num(ui, tx.t("wsp.ring"), &mut o.ring, 3.0, 60.0, 0.5, "mm");
        num(ui, tx.t("wsp.gap"), &mut o.gap, 0.5, 40.0, 0.5, "mm");
        if bend {
            num(ui, tx.t("osg.link"), &mut o.link, 1.5, 30.0, 0.5, "mm");
            hint(ui, tx.t("wsp.linkHint"));
        }
        num(ui, tx.t("wsp.turn"), &mut o.turn, 0.0, 90.0, 1.0, "°");
        hint(ui, tx.t("wsp.turnHint"));
        super::form::card(ui, tx, "hang");
        num(ui, tx.t("wsp.eye"), &mut o.eye, 2.0, 30.0, 0.5, "mm");
        check(ui, tx.t("wsp.low"), &mut o.low);
        if !bend {
            num(ui, tx.t("wsp.cord"), &mut o.cord, 1.0, 10.0, 0.1, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, 15.0, 0.1, "mm");
        hint(ui, tx.t("wsp.wet"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.15, ..Default::default() }
    }
    fn panels3d(&self, _: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0).unwrap_or_default().shown), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, bend, f, min) = (&self.o, self.o.kind == "bend", |v: f64| to_fixed(v, 0), least(c.mode));
        let Some(m) = self.made(tool) else {
            return Out { warn: vec![tx.t("wsp.warnSmall")], ..Out::default() };
        };
        if m.rings < o.n {
            warn.push(tx.tv("wsp.warnRings", &[("n", m.rings.to_string())]));
        }
        if bend && tool > o.gap + 1e-6 {
            warn.push(tx.tv("wsp.warnGap", &[("t", to_fixed(tool, 2))]));
        }
        if o.ring < min - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(min, 1))]));
        }
        if bend {
            let need = (2.0 * o.t).max(2.0);
            if o.link < need - 1e-9 {
                warn.push(tx.tv("wsp.warnLink", &[("v", to_fixed(need, 1))]));
            }
            if o.t > 2.0 {
                warn.push(tx.t("wsp.warnThick"));
            }
        } else if m.web < 1.5 {
            warn.push(tx.tv("wsp.warnCord", &[("v", to_fixed(m.web, 1))]));
        }
        // lose Ringe liegen beim Schneiden ineinander, wenn der Fräser durch den Spalt passt
        let l = if !bend && tool <= o.gap + 1e-6 { laid_nested(tx, &m.pieces, c.bed) } else { laid(tx, &m.pieces, c.bed) };
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv(if bend { "wsp.infoBend" } else { "wsp.info" }, &[("n", n.clone()), ("k", m.rings.to_string()), ("w", f(m.size[0])), ("h", f(m.size[1]))]), tx.t(if bend { "wsp.build.bend" } else { "wsp.build.thread" }), tx.t("wsp.sharp")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_wind_spinner_can_be_cut() {
        let tx = Texts::new("de");
        for (i, form) in FORMS.iter().enumerate() {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","form":"{form}","core":"{}","n":3,"low":{},"size":400}}"#, CORES[i % 6], i % 2 == 0);
                let (mode, tool) = if kind == "bend" { ("plasma", None) } else { ("mill", Some(2.0)) };
                let c = Ctx { tx: &tx, bed: [1200.0, 1200.0], mode, tool_d: tool };
                let mut g = WindSpinner::default();
                g.load(&set);
                let m = g.made(tool.unwrap_or(0.0)).unwrap();
                super::super::build3d::check_kit(&set, if kind == "bend" { &m.pieces } else { &m.shown }, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!((m.rings, o.parts.len()), (3, if kind == "bend" { 1 } else { 4 }), "{set}");
                // lose Ringe passen zusammen auf den Platz des äußersten
                let wide = o.parts.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pts).fold([f64::MAX, f64::MIN], |b, q| [b[0].min(q[0]), b[1].max(q[0])]);
                assert!((wide[1] - wide[0] - m.size[0]).abs() < 0.01, "{set}: {wide:?}");
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), 4);
                let mut h = WindSpinner::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    /// passt der Fräser nicht durch den Spalt, liegen die Ringe einzeln
    #[test]
    fn rings_lie_apart_for_a_thick_bit() {
        let tx = Texts::new("de");
        let wide = |tool: f64| {
            let c = Ctx { tx: &tx, bed: [2000.0, 1200.0], mode: "mill", tool_d: Some(tool) };
            let o = WindSpinner::default().build(&c);
            assert!(o.warn.is_empty() && o.parts.len() == 5, "{:?}", o.warn);
            o.parts.iter().flat_map(|p| &p.lines).flat_map(|l| &l.pts).map(|q| q[0]).fold(0.0, f64::max)
        };
        assert!(wide(3.0) < 230.0 && wide(8.0) > 500.0);
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(WindSpinner::default().build(&c).warn.is_empty(), "{:?}", WindSpinner::default().build(&c).warn);
        for (set, key) in [(r#"{"size":60,"ring":30}"#, "wsp.warnSmall"), (r#"{"size":120}"#, "wsp.warnRings"), (r#"{"kind":"bend","gap":2}"#, "wsp.warnGap"), (r#"{"kind":"bend","link":1.5}"#, "wsp.warnLink"), (r#"{"kind":"bend","t":2.5,"link":6}"#, "wsp.warnThick"), (r#"{"ring":4}"#, "wsp.warnCord")] {
            let mut g = WindSpinner::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
