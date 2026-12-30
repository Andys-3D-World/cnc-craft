//! BUCHSTÄNDER, TELLERSTÄNDER, STAFFELEI UND BILDERLEISTE – Fenster zu den Rechnungen aus core/src/easel.rs und pictureledge.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::bed_warnings;
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::easel::{stand, Opts, Stand, KINDS as TABLE, MOTIFS, TOPS};
use crate::jsmath::to_fixed;
use crate::pictureledge;
use eframe::egui;
use serde_json::{json, Value};

/// die Leiste für die Wand kommt aus pictureledge.rs
const KINDS: [&str; 4] = [TABLE[0], TABLE[1], TABLE[2], "ledge"];
fn preset(kind: &str) -> Opts {
    let o = crate::easel::preset(kind);
    if kind == "ledge" { Opts { w: 280.0, deep: 50.0, lip: 14.0, ..o } } else { o }
}
/// längste Leiste für die Wand, breitester Ständer
fn widest(kind: &str) -> f64 {
    if kind == "ledge" { 1500.0 } else { 600.0 }
}

pub struct EaselStand {
    pub o: Opts,
    /// Leiste: Höhe der Rückwand über der Ablage, Schrauben
    back: f64,
    screw: f64,
    words: Words,
}
impl Default for EaselStand {
    fn default() -> Self {
        EaselStand { o: preset("book"), back: 60.0, screw: 4.5, words: Words { bold: true, ..Words::new("") } }
    }
}
impl EaselStand {
    fn is_ledge(&self) -> bool {
        self.o.kind == "ledge"
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        if self.is_ledge() {
            let o = &self.o;
            let mut m = pictureledge::build(&pictureledge::Opts { w: o.w, deep: o.deep, lip: o.lip, back: self.back, screw: self.screw, t: o.t, play: o.play, tool }).ok()?;
            if let Some(b) = m.text {
                (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, b, warn);
            }
            return Some(Stand { pieces: m.pieces, text: m.text.map(|b| (0, b)), size: m.size, no_motif: false });
        }
        let mut m = stand(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            (m.pieces[i].marks, m.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
}

impl Generator for EaselStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "easel"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_easel"
    }
    fn title_key(&self) -> &'static str {
        "esl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("esl.desc")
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
        take_num(&s, "back", &mut self.back, 20.0, 300.0);
        take_num(&s, "screw", &mut self.screw, 0.0, 10.0);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_enum(&s, "motif", &mut o.motif, &MOTIFS);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, widest(&o.kind)), ("h", &mut o.h, 60.0, 700.0), ("lean", &mut o.lean, 5.0, 45.0), ("deep", &mut o.deep, 8.0, 100.0), ("lip", &mut o.lip, 5.0, 60.0), ("size", &mut o.size, 15.0, 400.0),
            ("t", &mut o.t, 3.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "top": o.top, "motif": o.motif, "w": o.w, "h": o.h, "lean": o.lean, "deep": o.deep, "lip": o.lip, "size": o.size, "back": self.back, "screw": self.screw, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "esl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "esl.kind.") {
            let old = self.o.clone();
            self.o = Opts { t: old.t, play: old.play, top: old.top, motif: old.motif, ..preset(&old.kind) };
        }
        let o = &mut self.o;
        let kind = o.kind.clone();
        hint(ui, tx.t(&format!("esl.for.{kind}")));
        if kind == "book" {
            pick(ui, tx, "esl-top", tx.t("esl.top"), &mut o.top, &TOPS, "jwl.top.");
            pick(ui, tx, "esl-motif", tx.t("esl.motif"), &mut o.motif, &MOTIFS, "esl.motif.");
            if o.motif != "none" {
                num(ui, tx.t("sto.size"), &mut o.size, 15.0, 400.0, 1.0, "mm");
            }
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("jwl.w"), &mut o.w, 60.0, widest(&kind), 5.0, "mm");
        if kind == "ledge" {
            num(ui, tx.t("esl.back"), &mut self.back, 20.0, 300.0, 1.0, "mm");
        } else {
            num(ui, tx.t("esl.h"), &mut o.h, 60.0, 700.0, 5.0, "mm");
            num(ui, tx.t("jwl.lean"), &mut o.lean, 5.0, 45.0, 1.0, "°");
        }
        num(ui, tx.t("esl.deep"), &mut o.deep, 8.0, 100.0, 1.0, "mm");
        num(ui, tx.t(if kind == "plate" { "esl.hook" } else { "esl.lip" }), &mut o.lip, 5.0, 60.0, 1.0, "mm");
        if kind == "ledge" {
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("crk.screw"), &mut self.screw, 0.0, 10.0, 0.5, "mm");
        }
        if kind != "plate" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "esl", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        Some((view(&m.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let ledge = self.is_ledge();
        let Some(m) = self.made(c, tool, &mut warn) else {
            if ledge {
                let v = pictureledge::least(o.t, o.lip).map(|v| f(v.ceil()));
                return Out { warn: vec![tx.tv("esl.warnLedge", &[("w", v[0].clone()), ("d", v[1].clone()), ("l", v[2].clone()), ("b", v[3].clone())])], ..Out::default() };
            }
            return Out { warn: vec![tx.t("esl.warnSmall")], ..Out::default() };
        };
        if m.no_motif {
            warn.push(tx.t("esl.warnMotif"));
        }
        if (o.kind == "easel" || ledge) && m.text.is_none() && !self.words.text.trim().is_empty() {
            warn.push(tx.t("esl.warnText"));
        }
        if ledge && self.screw > 0.0 && tool > self.screw {
            warn.push(tx.tv("adv.warnHole", &[("v", to_fixed(tool, 1))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t(&format!("esl.build.{}", o.kind)), tx.t(if ledge { "pst.wallLoad" } else { "esl.load" })];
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
        for (i, motif) in MOTIFS.into_iter().enumerate() {
            for kind in KINDS {
                let (d, i) = (preset(kind), i % 10);
                let set = json!({ "kind": kind, "top": TOPS[i % 3], "motif": motif, "w": d.w + 20.0 * i as f64, "h": d.h + 20.0 * i as f64, "lean": 10 + 3 * i, "deep": 26 + 4 * i, "lip": 12 + i, "t": 3 + i, "size": 60, "text": if i % 2 == 0 { "Emma" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = EaselStand::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
                let mut h = EaselStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        for kind in KINDS {
            let mut g = EaselStand::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"h":60,"t":12}"#, "esl.warnSmall"), (r#"{"kind":"ledge","back":20}"#, "esl.warnLedge"), (r#"{"kind":"ledge","lip":7,"text":"Emma"}"#, "esl.warnText"), (r#"{"kind":"ledge","screw":4}"#, "adv.warnHole"), (r#"{"size":300}"#, "esl.warnMotif"), (r#"{"kind":"easel","lip":6,"text":"Emma"}"#, "esl.warnText"), ("{}", "sw.warn.tool")] {
            let mut g = EaselStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
