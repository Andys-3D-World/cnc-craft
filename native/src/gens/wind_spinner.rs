//! WINDSPIEL – Fenster zu den Rechnungen aus core/src/windspin.rs (Ringe) und windchime.rs (Spirale, Klangspiel)
use super::boxkit::hint;
use super::build3d::{extra, laid, laid_nested, string, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::tile;
use crate::contours::ALL;
use crate::flatkit::{area_of, circle, cut};
use crate::jsmath::to_fixed;
use crate::windchime::{chime, chime_preset, lengths, spiral, spiral_preset, Chime, Made, Spiral, NODE, SCALES};
use crate::windspin::{spin, Opts, Spin};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 4] = ["bend", "thread", "spiral", "chime"];
const FORMS: [&str; 9] = ["circle", "heart", "star", "flower", "hex", "diamond", "egg", "tree", "pumpkin"];
/// Mitte: wie außen oder eine eigene Form
const CORES: [&str; 6] = ["same", "heart", "star", "flower", "circle", "diamond"];

/// Ausschnitt im Segel des Klangspiels; ohne ist dort Platz für Text
const CUTS: [&str; 7] = ["none", "heart", "star", "flower", "circle", "diamond", "tree"];

pub struct WindSpinner {
    kind: String,
    pub o: Opts,
    form: String,
    core: String,
    coil: Spiral,
    bells: Chime,
    cut: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), form: vec![], size: 220.0, n: 6, ring: 9.0, gap: 4.0, link: 4.0, core: vec![], eye: 6.0, low: false, cord: 2.0, t: 1.0, turn: 20.0, tool: 0.0 };
    if kind == "thread" { Opts { n: 4, ring: 12.0, gap: 6.0, t: 4.0, turn: 25.0, ..o } } else { o }
}
impl Default for WindSpinner {
    fn default() -> Self {
        WindSpinner { kind: "thread".into(), o: preset("thread"), form: "circle".into(), core: "heart".into(), coil: spiral_preset(), bells: chime_preset(), cut: "heart".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl WindSpinner {
    fn made(&self, tool: f64) -> Option<Spin> {
        spin(&Opts { tool, form: tile(&self.form)?, core: tile(&self.core).unwrap_or_default(), ..self.o.clone() }).ok()
    }
    /// Spirale oder Klangspiel
    fn hung(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Made> {
        if self.kind == "spiral" {
            return spiral(&Spiral { tool, ..self.coil.clone() }).ok();
        }
        let mut m = chime(&Chime { tool, motif: tile(&self.cut).unwrap_or_default(), ..self.bells.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            let (marks, lines) = self.words.fit(c.tx, b, warn);
            for q in [&mut m.pieces, &mut m.shown] {
                (q[i].marks, q[i].lines) = (marks.clone(), lines.clone());
            }
        }
        Some(m)
    }
    fn build_hung(&self, c: &Ctx, tool: f64) -> Out {
        let (tx, mut warn, f, coil) = (c.tx, vec![], |v: f64| to_fixed(v, 0), self.kind == "spiral");
        let Some(m) = self.hung(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("wsp.warnCoil")], ..Out::default() };
        };
        if coil && tool > self.coil.gap + 1e-6 {
            warn.push(tx.tv("wsp.warnWide", &[("t", to_fixed(tool, 2))]));
        }
        if coil && self.coil.band < 2.0 * self.coil.t {
            warn.push(tx.tv("wsp.warnBand", &[("v", f((2.0 * self.coil.t).ceil()))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![];
        if coil {
            info.push(tx.tv("wsp.infoSpiral", &[("d", f(self.coil.size)), ("n", to_fixed(m.turns, 1))]));
        } else {
            let k = lengths(&self.bells);
            let list = |v: &dyn Fn(f64) -> f64| k.iter().map(|l| f(v(*l))).collect::<Vec<_>>().join(", ");
            info.push(tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]));
            info.push(tx.tv("wsp.tubes", &[("n", k.len().to_string()), ("d", crate::jsmath::js_num(self.bells.d)), ("l", list(&|l| l))]));
            info.push(tx.tv("wsp.node", &[("l", list(&|l| l * NODE))]));
        }
        info.push(tx.t(&format!("wsp.build.{}", self.kind)));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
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
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.o = preset(if self.kind == "bend" { "bend" } else { "thread" });
        take_enum(&s, "cut", &mut self.cut, &CUTS);
        let (q, b) = (&mut self.coil, &mut self.bells);
        take_count(&s, "tubes", &mut b.count, 3, 8);
        take_enum(&s, "scale", &mut b.scale, &SCALES);
        take_enum(&s, "top", &mut b.top, &super::forms(&["round"], &ALL));
        take_enum(&s, "sail", &mut b.sail, &ALL);
        for (k, v, lo, hi) in [("coil", &mut q.size, 80.0, 1000.0), ("band", &mut q.band, 4.0, 60.0), ("slit", &mut q.gap, 0.3, 20.0), ("middle", &mut q.middle, 12.0, 200.0), ("loop", &mut q.eye, 1.0, 20.0), ("drop", &mut q.drop, 0.0, 1500.0), ("qt", &mut q.t, 0.5, 15.0),
            ("tube", &mut b.d, 6.0, 80.0), ("long", &mut b.long, 100.0, 2000.0), ("wind", &mut b.wind, 40.0, 300.0), ("line", &mut b.cord, 1.0, 10.0), ("bt", &mut b.t, 2.0, 25.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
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
        let (o, q, b) = (&self.o, &self.coil, &self.bells);
        let mut s = json!({ "kind": self.kind, "cut": self.cut, "tubes": b.count, "scale": b.scale, "top": b.top, "sail": b.sail, "tube": b.d, "long": b.long, "wind": b.wind, "line": b.cord, "bt": b.t,
            "coil": q.size, "band": q.band, "slit": q.gap, "middle": q.middle, "loop": q.eye, "drop": q.drop, "qt": q.t, "form": self.form, "core": self.core, "size": o.size, "n": o.n, "ring": o.ring, "gap": o.gap, "link": o.link, "eye": o.eye, "low": o.low, "cord": o.cord, "t": o.t, "turn": o.turn });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "wsp-kind", tx.t("lmp.kind"), &mut self.kind, &KINDS, "wsp.kind.");
        if self.kind == "spiral" {
            let q = &mut self.coil;
            hint(ui, tx.t("wsp.spiralHint"));
            super::form::card(ui, tx, "size");
            num(ui, tx.t("tlt.size"), &mut q.size, 80.0, 1000.0, 5.0, "mm");
            num(ui, tx.t("wsp.band"), &mut q.band, 4.0, 60.0, 0.5, "mm");
            num(ui, tx.t("wsp.slit"), &mut q.gap, 0.3, 20.0, 0.1, "mm");
            num(ui, tx.t("wsp.middle"), &mut q.middle, 12.0, 200.0, 1.0, "mm");
            num(ui, tx.t("wsp.drop"), &mut q.drop, 0.0, 1500.0, 10.0, "mm");
            hint(ui, tx.t("wsp.dropHint"));
            super::form::card(ui, tx, "hang");
            num(ui, tx.t("wsp.eye"), &mut q.eye, 1.0, 20.0, 0.5, "mm");
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), &mut q.t, 0.5, 15.0, 0.1, "mm");
            hint(ui, tx.t("wsp.wet"));
            return;
        }
        if self.kind == "chime" {
            let b = &mut self.bells;
            hint(ui, tx.t("wsp.chimeHint"));
            super::form::card(ui, tx, "content");
            count(ui, tx.t("wsp.count"), &mut b.count, 3, 8);
            num(ui, tx.t("wsp.tube"), &mut b.d, 6.0, 80.0, 0.5, "mm");
            num(ui, tx.t("wsp.long"), &mut b.long, 100.0, 2000.0, 5.0, "mm");
            pick(ui, tx, "wsp-scale", tx.t("wsp.scale"), &mut b.scale, &SCALES, "wsp.scale.");
            hint(ui, tx.t("wsp.scaleHint"));
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "wsp-top", tx.t("wsp.top"), &mut b.top, &super::forms(&["round"], &ALL), "wsp.top.");
            pick(ui, tx, "wsp-sail", tx.t("wsp.sail"), &mut b.sail, &ALL, "wsp.sail.");
            num(ui, tx.t("wsp.wind"), &mut b.wind, 40.0, 300.0, 5.0, "mm");
            pick(ui, tx, "wsp-cut", tx.t("wsp.cut"), &mut self.cut, &CUTS, "wsp.form.");
            if self.cut == "none" {
                super::form::card(ui, tx, "text");
                self.words.fields(ui, tx, "wsp", tx.t("ds.text"));
            }
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("wsp.cord"), &mut self.bells.cord, 1.0, 10.0, 0.1, "mm");
            num(ui, tx.t("box.t"), &mut self.bells.t, 2.0, 25.0, 0.1, "mm");
            hint(ui, tx.t("wsp.wet"));
            return;
        }
        if self.kind != old {
            self.o = Opts { size: self.o.size, low: self.o.low, ..preset(&self.kind) };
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
        super::box3d::Cam { yaw: 0.35, elev: if self.kind == "spiral" { 0.35 } else { 0.15 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if self.kind == "spiral" || self.kind == "chime" {
            let m = self.hung(c, 0.0, &mut vec![]).unwrap_or_default();
            let mut v = view(&m.shown);
            if let Some(v) = v.as_array_mut() {
                let d = self.bells.d;
                let tube = cut(area_of(circle([0.0; 2], d / 2.0)), &[area_of(circle([0.0; 2], 0.42 * d))]).unwrap_or_default();
                v.extend(m.tubes.iter().flat_map(|(p, l)| extra("tube", &tube, p, *l, [188, 194, 201])));
                v.extend(m.cords.iter().map(|q| string("advCord", q[0], q[1], 1.2, [120, 112, 100])));
            }
            return Some((v, if self.kind == "spiral" { self.coil.t } else { self.bells.t }));
        }
        Some((view(&self.made(0.0).unwrap_or_default().shown), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if self.kind == "spiral" || self.kind == "chime" {
            return self.build_hung(c, tool);
        }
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
            for kind in ["bend", "thread"] {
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
    #[test]
    fn spirals_and_chimes_can_be_cut() {
        let tx = Texts::new("de");
        let test = |set: &str, mode: &'static str, tool: Option<f64>, n: usize| {
            let c = Ctx { tx: &tx, bed: [1200.0, 1200.0], mode, tool_d: tool };
            let mut g = WindSpinner::default();
            g.load(set);
            let m = g.hung(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(set, &m.pieces, 6.0);
            let o = g.build(&c);
            assert!(o.warn.is_empty() && o.parts.len() == n, "{set}: {:?}", o.warn);
            assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), m.shown.len() + m.tubes.len() + m.cords.len(), "{set}");
            let mut h = WindSpinner::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
            m
        };
        for (set, mode, tool) in [(r#"{"kind":"spiral"}"#, "laser", None), (r#"{"kind":"spiral","slit":3,"band":14,"coil":300}"#, "mill", Some(3.0))] {
            test(set, mode, tool, 1);
        }
        for (i, form) in ALL.iter().enumerate() {
            let set = format!(r#"{{"kind":"chime","top":"{form}","sail":"{form}","cut":"{}","text":"Emma","tubes":{}}}"#, CUTS[i % 7], 3 + i % 6);
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let m = test(&set, mode, tool, 3);
            assert_eq!(!m.pieces[2].marks.is_empty(), i % 7 == 0, "{set}");
        }
        // Längen und Löcher stehen im Text: 400 mm, das Loch 90 mm vom Ende
        let c = Ctx { tx: &tx, bed: [1200.0, 1200.0], mode: "laser", tool_d: None };
        let mut g = WindSpinner::default();
        g.load(r#"{"kind":"chime"}"#);
        let info = g.build(&c).info;
        assert!(info[1].contains("400, 377, 358, 327, 310") && info[2].contains("90, 85, 80, 73, 69"), "{info:?}");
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
        for (set, key) in [(r#"{"size":60,"ring":30}"#, "wsp.warnSmall"), (r#"{"size":120}"#, "wsp.warnRings"), (r#"{"kind":"bend","gap":2}"#, "wsp.warnGap"), (r#"{"kind":"bend","link":1.5}"#, "wsp.warnLink"), (r#"{"kind":"bend","t":2.5,"link":6}"#, "wsp.warnThick"), (r#"{"ring":4}"#, "wsp.warnCord"), (r#"{"kind":"spiral"}"#, "wsp.warnWide"), (r#"{"kind":"spiral","band":5,"slit":3}"#, "wsp.warnBand"), (r#"{"kind":"spiral","coil":80,"band":30}"#, "wsp.warnCoil")] {
            let mut g = WindSpinner::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
