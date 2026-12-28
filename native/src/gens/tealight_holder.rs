//! TEELICHTHALTER – Fenster zu den Rechnungen aus core/src/tealight.rs und lantern.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::flatkit::area_of;
use crate::jsmath::to_fixed;
use crate::lantern;
use crate::motifs::{put, TOPS};
use crate::tealight::{light, Light, Opts};
use eframe::egui;
use serde_json::{json, Value};

const FORMS: [&str; 11] = ["heart", "star", "tree", "flower", "circle", "hex", "moon", "leaf", "pumpkin", "egg", "bell"];

const KINDS: [&str; 4] = ["stack", "row", "screen", "lantern"];

pub struct TealightHolder {
    pub o: Opts,
    /// Laterne: Öffnung oben
    open: f64,
    form: String,
    theme: String,
    numbers: bool,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), form: vec![], w: 120.0, d: 90.0, h: 170.0, top: "arch".into(), t: 4.0, n: 1, hole: 40.0, sink: 16.0, tiles: vec![], size: 16.0, web: 5.0, big: true, both: false, play: 0.1, tool: 0.0 };
    match kind {
        "row" => Opts { w: 290.0, n: 4, sink: 28.0, ..o },
        "screen" => Opts { w: 150.0, ..o },
        "lantern" => Opts { w: 110.0, h: 150.0, hole: 41.0, size: 13.0, web: 4.0, ..o },
        _ => o,
    }
}
impl Default for TealightHolder {
    fn default() -> Self {
        TealightHolder { o: preset("screen"), open: 80.0, form: "star".into(), theme: "winter".into(), numbers: false, words: Words { bold: true, ..Words::new("") } }
    }
}
impl TealightHolder {
    fn lantern(&self, tool: f64) -> lantern::Opts {
        let o = &self.o;
        let tiles = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let foot = if self.words.text.trim().is_empty() { 0.0 } else { (0.16 * o.w).clamp(12.0, 40.0) };
        lantern::Opts { w: o.w, h: o.h, open: self.open, hole: o.hole, tiles, size: o.size, web: o.web, big: o.big, foot, t: o.t, play: o.play, tool }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Light> {
        let tiles: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let mut l = if self.o.kind == "lantern" {
            let m = lantern::build(&self.lantern(tool)).ok()?;
            Light { pieces: m.pieces, wall: 99.0, count: m.count, tall: self.o.h, text: Some((0, m.text)), ..Default::default() }
        } else {
            light(&Opts { tool, form: tile(&self.form)?, tiles: tiles.clone(), ..self.o.clone() }).ok()?
        };
        if let Some((i, b)) = l.text {
            (l.pieces[i].marks, l.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        if !tiles.is_empty() {
            for (k, (i, b)) in l.between.clone().into_iter().enumerate() {
                let q = put(&tiles[k % tiles.len()], [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], b[2] - b[0], 0.0);
                l.pieces[i].marks.extend(area_of(q));
            }
        }
        if self.numbers {
            for (k, (i, b)) in l.front.clone().into_iter().enumerate() {
                let (a, lines) = Words { text: (k + 1).to_string(), ..self.words.clone() }.fit(c.tx, b, warn);
                l.pieces[i].marks.extend(a);
                l.pieces[i].lines.extend(lines);
            }
        }
        Some(l)
    }
}

impl Generator for TealightHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "teaLight"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_tea_light"
    }
    fn title_key(&self) -> &'static str {
        "tlt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tlt.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        take_bool(&s, "numbers", &mut self.numbers);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_count(&s, "n", &mut o.n, 1, 12);
        for (k, v, lo, hi) in [("w", &mut o.w, 50.0, 1500.0), ("d", &mut o.d, 40.0, 400.0), ("h", &mut o.h, 40.0, 600.0), ("t", &mut o.t, 2.0, 20.0), ("hole", &mut o.hole, 10.0, 120.0), ("sink", &mut o.sink, 3.0, 80.0),
            ("size", &mut o.size, 5.0, 150.0), ("web", &mut o.web, 1.0, 30.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_num(&s, "open", &mut self.open, 20.0, 600.0);
        take_bool(&s, "big", &mut o.big);
        take_bool(&s, "both", &mut o.both);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "form": self.form, "theme": self.theme, "numbers": self.numbers, "top": o.top, "n": o.n, "w": o.w, "d": o.d, "h": o.h, "t": o.t, "hole": o.hole, "sink": o.sink, "size": o.size, "web": o.web, "play": o.play, "open": self.open, "big": o.big, "both": o.both });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "tlt-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "tlt.kind.");
        if self.o.kind != old {
            self.o = preset(&self.o.kind);
        }
        let o = &mut self.o;
        let (stack, row, screen, lantern) = (o.kind == "stack", o.kind == "row", o.kind == "screen", o.kind == "lantern");
        super::form::card(ui, tx, "shape");
        if stack {
            pick(ui, tx, "tlt-form", tx.t("cst.shape"), &mut self.form, &FORMS, "tlt.form.");
        }
        if screen {
            pick(ui, tx, "tlt-top", tx.t("grw.top"), &mut o.top, &TOPS, "tlt.top.");
        }
        num(ui, tx.t(if stack { "tlt.size" } else { "part.width" }), &mut o.w, 50.0, 1500.0, 5.0, "mm");
        if screen || lantern {
            num(ui, tx.t(if screen { "tlt.h" } else { "part.height" }), &mut o.h, 40.0, 600.0, 5.0, "mm");
        }
        if lantern {
            num(ui, tx.t("tlt.open"), &mut self.open, 20.0, 600.0, 1.0, "mm");
        }
        if !stack && !lantern {
            num(ui, tx.t("fbk.d"), &mut o.d, 40.0, 400.0, 5.0, "mm");
        }
        if screen {
            check(ui, tx.t("tlt.both"), &mut o.both);
        }
        super::form::card(ui, tx, "lamp");
        if !stack && !lantern {
            count(ui, tx.t("tlt.n"), &mut o.n, 1, 12);
        }
        num(ui, tx.t("tlt.hole"), &mut o.hole, 10.0, 120.0, 0.5, "mm");
        if !screen && !lantern {
            num(ui, tx.t("tlt.sink"), &mut o.sink, 3.0, 80.0, 1.0, "mm");
        }
        hint(ui, tx.t("tlt.fire"));
        if !stack {
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "tlt-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            if (screen || lantern) && self.theme != "none" {
                check(ui, tx.t("tlt.big"), &mut o.big);
                num(ui, tx.t("box.patSize"), &mut o.size, 5.0, 150.0, 1.0, "mm");
                num(ui, tx.t("box.patWeb"), &mut o.web, 1.0, 30.0, 0.5, "mm");
            }
            if row {
                check(ui, tx.t("tlt.numbers"), &mut self.numbers);
            }
            if row || lantern {
                super::form::card(ui, tx, "text");
                self.words.fields(ui, tx, "tlt", tx.t("ds.text"));
            }
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if !stack {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: if self.o.kind == "screen" || self.o.kind == "lantern" { 0.3 } else { 0.6 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        let lamp = o.kind == "lantern";
        let screen = o.kind == "screen" || lamp;
        let l = lantern::limits(&self.lantern(tool));
        if lamp && (o.w < l[1] || o.h < 8.0 * o.t || self.open > l[0] + 1e-6) {
            let f = |v: f64| to_fixed(v, 0);
            return Out { warn: vec![tx.tv("tlt.warnLantern", &[("w", f(l[1].ceil())), ("h", f((8.0 * o.t).ceil())), ("v", f(l[0].floor().max(0.0)))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (f, min) = (|v: f64| to_fixed(v, 1), least(c.mode));
        if m.wall < min.max(o.t.min(4.0)) - 1e-6 {
            warn.push(tx.t("tlt.warnWall"));
        }
        // der Ring um das Licht muss durch die Öffnung passen
        if lamp && self.open < o.hole + 16.0 {
            warn.push(tx.tv("tlt.warnOpen", &[("v", to_fixed((o.hole + 16.0).ceil(), 0))]));
        }
        if o.kind == "row" && (self.numbers && m.front.is_empty() || !self.words.text.trim().is_empty() && m.text.is_none()) {
            warn.push(tx.t("tlt.warnText"));
        }
        if screen && self.theme != "none" {
            if m.count == 0 {
                warn.push(tx.t("tlt.warnHoles"));
            } else if o.web < min - 1e-9 {
                warn.push(tx.tv("lmp.warnWeb", &[("v", f(min))]));
            }
        }
        if o.kind != "stack" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("tlt.info", &[("n", n.clone()), ("h", f(m.tall))]), tx.t(&format!("tlt.build.{}", o.kind))];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_lantern_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
            let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
            let mut g = TealightHolder::default();
            g.load(&format!(r#"{{"kind":"lantern","theme":"{theme}","text":"{}","w":{},"open":70}}"#, if i % 3 == 0 { "Oma" } else { "" }, 110 + 10 * (i % 4)));
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(theme, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert_eq!((o.parts.len(), o.warn.len()), (7, 0), "{theme}: {:?}", o.warn);
            assert_eq!((m.count > 0, m.pieces[0].marks.is_empty()), (*theme != "none", i % 3 != 0), "{theme}");
            let mut h = TealightHolder::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
        let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"kind":"lantern","open":100}"#, "tlt.warnLantern"), (r#"{"kind":"lantern","open":50}"#, "tlt.warnOpen")] {
            let mut g = TealightHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_holder_can_be_cut() {
        let tx = Texts::new("de");
        let go = |set: String, i: usize| {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
            let mut g = TealightHolder::default();
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            m
        };
        for (i, form) in FORMS.iter().enumerate() {
            go(format!(r#"{{"kind":"stack","form":"{form}","w":180}}"#), i);
        }
        for (i, theme) in WREATH.iter().enumerate() {
            let m = go(format!(r#"{{"kind":"row","theme":"{theme}","numbers":true,"text":"Advent"}}"#), i);
            // Name vorn, Zahlen und Motive oben
            assert!(!m.pieces[0].marks.is_empty() && m.pieces[4].marks.len() >= if *theme == "none" { 4 } else { 7 }, "{theme}");
            let m = go(format!(r#"{{"kind":"screen","theme":"{theme}","top":"{}","both":{},"w":200}}"#, TOPS[i % 3], i % 4 > 1), i);
            assert_eq!(m.count > 6, *theme != "none", "{theme}: {}", m.count);
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(TealightHolder::default().build(&c).warn.is_empty(), "{:?}", TealightHolder::default().build(&c).warn);
        for (set, key) in [(r#"{"kind":"stack","form":"star","w":90}"#, "tlt.warnWall"), (r#"{"kind":"row","n":8}"#, "tlt.warnWall"), (r#"{"kind":"row","numbers":true,"d":56}"#, "tlt.warnText"), (r#"{"kind":"row","text":"Hi","sink":8}"#, "tlt.warnText"), (r#"{"web":1}"#, "lmp.warnWeb"), (r#"{"big":false,"size":140}"#, "tlt.warnHoles"), (r#"{"t":2.5}"#, "sw.warn.tool")] {
            let mut g = TealightHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
