//! MOBILE – Fenster zur Rechnung aus core/src/mobile.rs
use super::boxkit::hint;
use super::build3d::{laid, string, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::mobile::{mobile, preset, Mobile, Opts, KINDS, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

const CORD: [u8; 3] = [0xd8, 0xd2, 0xc4];

pub struct MobileHang {
    pub o: Opts,
    theme: String,
    words: Words,
}
impl Default for MobileHang {
    fn default() -> Self {
        MobileHang { o: preset("cloud"), theme: "night".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl MobileHang {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Mobile> {
        let mut m = mobile(&Opts { tool, ..self.o.clone() }, &tiles(&self.theme)).ok()?;
        if let Some(b) = m.text.filter(|_| !self.words.text.trim().is_empty()) {
            (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
}

impl Generator for MobileHang {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "mobile"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_mobile"
    }
    fn title_key(&self) -> &'static str {
        "mbl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mbl.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH[1..]);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_count(&s, "n", &mut o.n, 2, 12);
        take_bool(&s, "middle", &mut o.middle);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 800.0), ("bar", &mut o.bar, 6.0, 60.0), ("size", &mut o.size, 25.0, 200.0), ("drop", &mut o.drop, 10.0, 400.0), ("step", &mut o.step, 0.0, 300.0), ("hole", &mut o.hole, 1.0, 6.0),
            ("t", &mut o.t, 2.0, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "theme": self.theme, "shape": o.shape, "n": o.n, "middle": o.middle, "w": o.w, "bar": o.bar, "size": o.size, "drop": o.drop, "step": o.step, "hole": o.hole, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "mbl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "mbl.kind.") {
            let old = self.o.clone();
            self.o = Opts { t: old.t, play: old.play, shape: old.shape, hole: old.hole, ..preset(&old.kind) };
        }
        let o = &mut self.o;
        let kind = o.kind.clone();
        if kind == "cloud" {
            pick(ui, tx, "mbl-shape", tx.t("mbl.shape"), &mut o.shape, &SHAPES, "mbl.shape.");
        }
        super::form::card(ui, tx, "content");
        pick(ui, tx, "mbl-theme", tx.t("cst.theme"), &mut self.theme, &WREATH[1..], "box.pat.");
        num(ui, tx.t("mbl.size"), &mut o.size, 25.0, 200.0, 1.0, "mm");
        if kind != "cross" {
            count(ui, tx.t("mbl.n"), &mut o.n, 2, 12);
        }
        if kind == "ring" || kind == "cross" {
            check(ui, tx.t("mbl.middle"), &mut o.middle);
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t(&format!("mbl.w.{kind}")), &mut o.w, 60.0, 800.0, 5.0, "mm");
        if kind != "cloud" {
            num(ui, tx.t("mbl.bar"), &mut o.bar, 6.0, 60.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "hang");
        num(ui, tx.t("mbl.drop"), &mut o.drop, 10.0, 400.0, 5.0, "mm");
        num(ui, tx.t("mbl.step"), &mut o.step, 0.0, 300.0, 5.0, "mm");
        num(ui, tx.t("mbl.hole"), &mut o.hole, 1.0, 6.0, 0.1, "mm");
        if kind == "cloud" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "mbl", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 12.0, 0.1, "mm");
        if kind == "cross" {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: if self.o.kind == "ring" { 0.45 } else { 0.15 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        v.as_array_mut()?.extend(m.strings.iter().map(|s| string("advCord", s[0], s[1], 1.0, CORD)));
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("mbl.warnSmall")], ..Out::default() };
        };
        if m.tight {
            warn.push(tx.t("mbl.warnTight"));
        }
        if m.off > 0.01 * o.w {
            warn.push(tx.t("mbl.warnOff"));
        }
        if o.kind == "cross" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if tool > o.hole + 1e-6 {
            warn.push(tx.tv("mbl.warnHole", &[("d", to_fixed(o.hole, 1))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        // Schnur: alle Stücke und für jeden Knoten etwas mehr
        let cord = m.strings.iter().map(|s| (0..3).map(|k| (s[0][k] - s[1][k]).powi(2)).sum::<f64>().sqrt() + 100.0).sum::<f64>() / 1000.0;
        let info = vec![
            tx.tv("mbl.info", &[("n", n.clone()), ("w", f(m.size[0])), ("h", f(m.size[1]))]),
            tx.tv("mbl.cord", &[("n", m.strings.len().to_string()), ("v", to_fixed(cord, 1))]),
            tx.t(&format!("mbl.build.{}", o.kind)),
            tx.t("mbl.care"),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_mobile_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH[1..].iter().enumerate() {
            for kind in KINDS {
                let d = preset(kind);
                // gerade Zahl: links und rechts hängt gleich viel
                let set = json!({ "kind": kind, "theme": theme, "shape": SHAPES[i % SHAPES.len()], "n": 4 + 2 * (i % 2), "middle": i % 2 == 0, "w": d.w + 10.0 * i as f64, "size": 40 + i, "t": 3 + i % 3, "text": if i % 2 == 0 { "Emma" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = MobileHang::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + m.strings.len(), "{set}");
                let mut h = MobileHang::default();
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
            let mut g = MobileHang::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.is_empty(), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"kind":"cross","bar":6}"#, "mbl.warnSmall"), (r#"{"n":12,"size":90}"#, "mbl.warnTight"), (r#"{"kind":"ring","theme":"halloween","n":3}"#, "mbl.warnOff"), (r#"{"kind":"cross"}"#, "sw.warn.tool"), ("{}", "mbl.warnHole")] {
            let mut g = MobileHang::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
