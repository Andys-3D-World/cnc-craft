//! STIFTHALTER – Fenster zu den Rechnungen aus core/src/penholder.rs und pendesk.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::flatkit::area_of;
use crate::jsmath::to_fixed;
use crate::motifs::row;
use crate::pendesk;
use crate::penholder::{pens, Opts, Pens};
use eframe::egui;
use serde_json::{json, Value};

const FORMS: [&str; 9] = ["heart", "star", "tree", "flower", "circle", "hex", "leaf", "pumpkin", "egg"];

const KINDS: [&str; 4] = ["rack", "stairs", "stack", "desk"];

pub struct PenHolder {
    pub o: Opts,
    /// Tisch-Ordner: Breite innen, Fächer, ihre Tiefe, Höhe vorn und hinten
    d: pendesk::Opts,
    form: String,
    theme: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), cols: 6, rows: 3, hole: 12.0, web: 6.0, h: 90.0, rise: 25.0, form: vec![], w: 130.0, sink: 40.0, t: 4.0, front: true, motif: vec![], size: 24.0, play: 0.15, tool: 0.0 };
    match kind {
        "stairs" => Opts { h: 65.0, ..o },
        "stack" => Opts { hole: 11.0, web: 5.0, t: 6.0, ..o },
        "desk" => Opts { size: 30.0, ..o },
        _ => o,
    }
}
fn desk() -> pendesk::Opts {
    pendesk::Opts { w: 180.0, n: 3, deep: 45.0, low: 55.0, high: 130.0, motif: vec![], size: 30.0, t: 4.0, play: 0.15, tool: 0.0 }
}
impl Default for PenHolder {
    fn default() -> Self {
        PenHolder { o: preset("stairs"), d: desk(), form: "heart".into(), theme: "sea".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl PenHolder {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Pens> {
        let tiles: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let (o, motif) = (&self.o, tiles.first().cloned().unwrap_or_default());
        let mut p = if o.kind == "desk" {
            let m = pendesk::build(&pendesk::Opts { tool, motif, size: o.size, t: o.t, play: o.play, ..self.d.clone() }).ok()?;
            Pens { pieces: m.pieces, holes: self.d.n, size: m.size, text: Some(m.text), motif: m.motif }
        } else {
            pens(&Opts { tool, form: tile(&self.form)?, motif, ..o.clone() }).ok()?
        };
        if let Some((i, b)) = p.text {
            if self.words.text.trim().is_empty() {
                // ohne Text eine Reihe Motive
                p.pieces[i].marks = row(b, &tiles).into_iter().flat_map(area_of).collect();
            } else {
                (p.pieces[i].marks, p.pieces[i].lines) = self.words.fit(c.tx, b, warn);
            }
        }
        Some(p)
    }
}

impl Generator for PenHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "penHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_pen_holder"
    }
    fn title_key(&self) -> &'static str {
        "pnh.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pnh.desc")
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
        let o = &mut self.o;
        take_count(&s, "cols", &mut o.cols, 1, 20);
        take_count(&s, "rows", &mut o.rows, 1, 10);
        for (k, v, lo, hi) in [("hole", &mut o.hole, 5.0, 60.0), ("web", &mut o.web, 1.5, 30.0), ("h", &mut o.h, 30.0, 250.0), ("rise", &mut o.rise, 8.0, 100.0), ("w", &mut o.w, 50.0, 500.0), ("sink", &mut o.sink, 5.0, 120.0),
            ("t", &mut o.t, 2.0, 20.0), ("size", &mut o.size, 8.0, 120.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "front", &mut o.front);
        let d = &mut self.d;
        take_count(&s, "n", &mut d.n, 1, 8);
        for (k, v, lo, hi) in [("dw", &mut d.w, 50.0, 800.0), ("deep", &mut d.deep, 20.0, 200.0), ("low", &mut d.low, 20.0, 250.0), ("high", &mut d.high, 30.0, 400.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let (o, d) = (&self.o, &self.d);
        let mut s = json!({ "n": d.n, "dw": d.w, "deep": d.deep, "low": d.low, "high": d.high, "kind": o.kind, "form": self.form, "theme": self.theme, "cols": o.cols, "rows": o.rows, "hole": o.hole, "web": o.web, "h": o.h, "rise": o.rise, "w": o.w, "sink": o.sink, "t": o.t, "size": o.size, "play": o.play, "front": o.front });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "pnh-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "pnh.kind.");
        if self.o.kind != old {
            self.o = Opts { cols: self.o.cols, rows: self.o.rows, ..preset(&self.o.kind) };
        }
        let o = &mut self.o;
        let (stack, desk) = (o.kind == "stack", o.kind == "desk");
        if desk {
            let d = &mut self.d;
            super::form::card(ui, tx, "size");
            num(ui, tx.t("pnh.inner"), &mut d.w, 50.0, 800.0, 5.0, "mm");
            count(ui, tx.t("pnh.n"), &mut d.n, 1, 8);
            num(ui, tx.t("pnh.deep"), &mut d.deep, 20.0, 200.0, 1.0, "mm");
            num(ui, tx.t("pnh.lowFront"), &mut d.low, 20.0, 250.0, 5.0, "mm");
            num(ui, tx.t("pnh.highBack"), &mut d.high, 30.0, 400.0, 5.0, "mm");
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "pnh-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            if self.theme != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 8.0, 120.0, 1.0, "mm");
            }
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "pnh", tx.t("ds.text"));
            hint(ui, tx.t("pnh.frontHint"));
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), &mut o.t, 2.0, 20.0, 0.1, "mm");
            num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
            return;
        }
        super::form::card(ui, tx, "holes");
        if !stack {
            count(ui, tx.t("pnh.cols"), &mut o.cols, 1, 20);
            count(ui, tx.t("pnh.rows"), &mut o.rows, 1, 10);
        }
        num(ui, tx.t("pnh.hole"), &mut o.hole, 5.0, 60.0, 0.5, "mm");
        hint(ui, tx.t("pnh.holeHint"));
        num(ui, tx.t("box.patWeb"), &mut o.web, 1.5, 30.0, 0.5, "mm");
        super::form::card(ui, tx, "size");
        if stack {
            pick(ui, tx, "pnh-form", tx.t("cst.shape"), &mut self.form, &FORMS, "tlt.form.");
            num(ui, tx.t("tlt.size"), &mut o.w, 50.0, 500.0, 5.0, "mm");
            num(ui, tx.t("pnh.sink"), &mut o.sink, 5.0, 120.0, 1.0, "mm");
        } else {
            num(ui, tx.t(if o.kind == "stairs" { "pnh.low" } else { "pnh.h" }), &mut o.h, 30.0, 250.0, 5.0, "mm");
            if o.kind == "stairs" {
                num(ui, tx.t("pnh.rise"), &mut o.rise, 8.0, 100.0, 1.0, "mm");
            }
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "pnh-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            if self.theme != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 8.0, 120.0, 1.0, "mm");
            }
            super::form::card(ui, tx, "text");
            check(ui, tx.t("pnh.front"), &mut o.front);
            if o.front {
                self.words.fields(ui, tx, "pnh", tx.t("ds.text"));
                hint(ui, tx.t("pnh.frontHint"));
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
        super::box3d::Cam { yaw: 0.5, elev: 0.55, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, stack, desk) = (&self.o, self.o.kind == "stack", self.o.kind == "desk");
        // Füße, Boden, oberste Platte und dazwischen Platz für die Stifte
        let need = 2.0 * o.t + (2.0 * o.t).max(8.0) + 12.0;
        if !stack && !desk && o.h < need {
            return Out { warn: vec![tx.tv("pnh.warnLow", &[("h", to_fixed(need, 0))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![if desk { { let [w, d, h] = pendesk::least(o.t).map(|v| to_fixed(v.ceil(), 0)); tx.tv("pnh.warnDesk", &[("w", w), ("d", d), ("h", h)]) } } else { tx.t("osg.warnCalc") }], ..Out::default() };
        };
        let (f, min) = (|v: f64| to_fixed(v, 0), least(c.mode));
        if !desk && m.holes == 0 {
            warn.push(tx.t("pnh.warnHoles"));
        }
        if !desk && o.web < min - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(min, 1))]));
        }
        if !stack && self.theme != "none" && m.motif == 0.0 {
            warn.push(tx.t("pnh.warnMotif"));
        }
        // höher als tief kippt er mit schweren Stiften nach vorn oder hinten
        if !stack && m.size[2] > 2.2 * m.size[1] {
            warn.push(tx.t("pnh.warnTip"));
        }
        if !stack && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![
            tx.tv(if desk { "pnh.infoDesk" } else { "pnh.info" }, &[("n", n.clone()), ("k", m.holes.to_string()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.t(if stack { "pnh.build.stack" } else if desk { "pnh.build.desk" } else { "pnh.build.rack" }),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_pen_holder_can_be_cut() {
        let tx = Texts::new("de");
        let go = |set: String, i: usize| {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
            let mut g = PenHolder::default();
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            // gespeichert und wieder geladen: dasselbe
            let mut h = PenHolder::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
            m
        };
        for (i, theme) in WREATH.iter().enumerate() {
            for kind in ["rack", "stairs", "desk"] {
                let m = go(format!(r#"{{"kind":"{kind}","theme":"{theme}","cols":{},"rows":{},"text":"{}"}}"#, 5 + i % 4, 3 + i % 3, if i % 3 == 0 { "Emma" } else { "" }), i);
                // Motiv in den Seiten, Name oder Motive vorn
                assert_eq!(m.motif > 0.0, *theme != "none", "{theme}");
                assert_eq!(m.pieces[m.text.unwrap().0].marks.is_empty(), *theme == "none" && i % 3 != 0, "{theme}");
            }
        }
        for (i, form) in FORMS.iter().enumerate() {
            assert!(go(format!(r#"{{"kind":"stack","form":"{form}"}}"#), i).holes >= 9, "{form}");
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(PenHolder::default().build(&c).warn.is_empty(), "{:?}", PenHolder::default().build(&c).warn);
        for (set, key) in [(r#"{"h":30,"t":6}"#, "pnh.warnLow"), (r#"{"kind":"stack","w":50,"hole":45}"#, "pnh.warnHoles"), (r#"{"web":2}"#, "lmp.warnWeb"), (r#"{"kind":"rack","h":30,"theme":"love"}"#, "pnh.warnMotif"), (r#"{"kind":"rack","rows":1,"h":200}"#, "pnh.warnTip"), (r#"{"t":2.5}"#, "sw.warn.tool"), (r#"{"kind":"desk","low":20}"#, "pnh.warnDesk")] {
            let mut g = PenHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
