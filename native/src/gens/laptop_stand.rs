//! LAPTOP-STÄNDER – Fenster zu den Rechnungen aus core/src/lapstand.rs und lapdock.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::lapdock;
use crate::lapstand::{sag, stand, Opts, Stand, KINDS as FLAT};
use eframe::egui;
use serde_json::{json, Value};

/// hochkant kommt aus lapdock.rs
const KINDS: [&str; 4] = [FLAT[0], FLAT[1], FLAT[2], "dock"];

pub struct LaptopStand {
    pub o: Opts,
    /// hochkant: Plätze, ihre Breite, Höhe der Wände
    n: usize,
    gap: f64,
    wall: f64,
    theme: String,
    words: Words,
}
/// die gekreuzten Platten gehen über die Ecken: schmaler, damit sie auf ein kleines Bett passen
fn preset(kind: &str) -> Opts {
    let (w, d, front) = match kind {
        "cross" => (190.0, 190.0, 40.0),
        "riser" => (380.0, 220.0, 100.0),
        "dock" => (230.0, 200.0, 40.0),
        _ => (230.0, 210.0, 40.0),
    };
    Opts { kind: kind.into(), w, d, front, tilt: 18.0, lip: 14.0, open: true, cells: 2, t: 5.0, play: 0.15, tool: 0.0 }
}
impl Default for LaptopStand {
    fn default() -> Self {
        LaptopStand { o: preset("frame"), n: 2, gap: 24.0, wall: 120.0, theme: "none".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl LaptopStand {
    fn is_dock(&self) -> bool {
        self.o.kind == "dock"
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        if self.is_dock() {
            let named = self.theme != "none" || !self.words.text.trim().is_empty();
            let mut m = lapdock::build(&lapdock::Opts { n: self.n, gap: self.gap, d: self.o.d, h: self.wall, named, t: self.o.t, play: self.o.play, tool }).ok()?;
            if named {
                (m.pieces[0].marks, m.pieces[0].lines) = self.words.banner(c.tx, m.text, &tiles(&self.theme), warn);
            }
            return Some(Stand { pieces: m.pieces, text: named.then_some((0, m.text)), size: m.size, free: 0.0 });
        }
        let mut r = stand(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.banner(c.tx, b, &tiles(&self.theme), warn);
        }
        Some(r)
    }
}

impl Generator for LaptopStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "laptopStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_laptop_stand"
    }
    fn title_key(&self) -> &'static str {
        "lps.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lps.desc")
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
        take_count(&s, "n", &mut self.n, 1, 8);
        take_num(&s, "gap", &mut self.gap, 6.0, 80.0);
        take_num(&s, "wall", &mut self.wall, 45.0, 300.0);
        let o = &mut self.o;
        for (k, v, lo, hi) in [("w", &mut o.w, 120.0, if o.kind == "riser" { 1200.0 } else { 600.0 }), ("d", &mut o.d, 120.0, 450.0), ("front", &mut o.front, 25.0, 250.0), ("tilt", &mut o.tilt, 3.0, 40.0), ("lip", &mut o.lip, 5.0, 40.0), ("t", &mut o.t, 3.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "open", &mut o.open);
        take_count(&s, "cells", &mut o.cells, 1, 6);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "theme": self.theme, "w": o.w, "d": o.d, "front": o.front, "tilt": o.tilt, "lip": o.lip, "open": o.open, "cells": o.cells, "n": self.n, "gap": self.gap, "wall": self.wall, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "lps-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "lps.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, ..preset(&self.o.kind) };
        }
        let dock = self.is_dock();
        let o = &mut self.o;
        let riser = o.kind == "riser";
        super::form::card(ui, tx, "size");
        if dock {
            count(ui, tx.t("lps.places"), &mut self.n, 1, 8);
            num(ui, tx.t("lps.gap"), &mut self.gap, 6.0, 80.0, 0.5, "mm");
            hint(ui, tx.t("lps.gapHint"));
            num(ui, tx.t("fbk.d"), &mut o.d, 120.0, 450.0, 5.0, "mm");
            num(ui, tx.t("lps.wall"), &mut self.wall, 45.0, 300.0, 5.0, "mm");
        } else if riser {
            num(ui, tx.t("part.width"), &mut o.w, 120.0, 1200.0, 5.0, "mm");
            num(ui, tx.t("fbk.d"), &mut o.d, 120.0, 450.0, 5.0, "mm");
            num(ui, tx.t("part.height"), &mut o.front, 25.0, 250.0, 1.0, "mm");
            count(ui, tx.t("lps.cells"), &mut o.cells, 1, 6);
            hint(ui, tx.t("lps.cellsHint"));
            check(ui, tx.t("lps.cable"), &mut o.open);
        } else {
            num(ui, tx.t("lps.w"), &mut o.w, 120.0, 600.0, 5.0, "mm");
            hint(ui, tx.t("lps.wHint"));
            num(ui, tx.t("lps.d"), &mut o.d, 120.0, 450.0, 5.0, "mm");
            num(ui, tx.t("lps.front"), &mut o.front, 25.0, 250.0, 1.0, "mm");
            num(ui, tx.t("lps.tilt"), &mut o.tilt, 3.0, 40.0, 1.0, "°");
            num(ui, tx.t("lps.lip"), &mut o.lip, 5.0, 40.0, 1.0, "mm");
            hint(ui, tx.t("lps.lipHint"));
            check(ui, tx.t("lps.open"), &mut o.open);
        }
        if o.kind != "cross" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "lps", tx.t("ds.text"));
            pick(ui, tx, "lps-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
            hint(ui, tx.t(if dock { "lps.textDock" } else if riser { "lps.textTop" } else { "lps.textHint" }));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        // beim Ständer für zugeklappte Geräte steht die Schrift auf der rechten Wand
        super::box3d::Cam { yaw: if self.is_dock() { -0.7 } else { 0.6 }, elev: 0.4, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let dock = self.is_dock();
        let Some(m) = self.made(c, tool, &mut warn) else {
            if dock {
                let v = lapdock::least(o.t).map(|v| f(v.ceil()));
                return Out { warn: vec![tx.tv("lps.warnDock", &[("g", v[0].clone()), ("d", v[1].clone()), ("h", v[2].clone())])], ..Out::default() };
            }
            return Out { warn: vec![tx.t(if self.o.kind == "riser" { "lps.warnRiser" } else { "lps.warnSmall" })], ..Out::default() };
        };
        // je steiler, desto eher rutscht das Gerät über eine niedrige Nase
        let lip = (0.6 * o.tilt).ceil();
        let riser = o.kind == "riser";
        if riser && m.free > sag(o.t) {
            warn.push(tx.tv("lps.warnSag", &[("w", f(m.free)), ("v", f(sag(o.t)))]));
        }
        if !riser && !dock && o.lip < lip {
            warn.push(tx.tv("lps.warnLip", &[("v", f(lip))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
            tx.t(&format!("lps.build.{}", o.kind)),
            tx.t(if dock { "lps.air" } else if riser { "lps.loadRiser" } else { "lps.load" }),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_laptop_stand_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH.iter().enumerate() {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","theme":"{theme}","text":"{}","tilt":{},"open":{},"t":{},"cells":4}}"#, if i % 2 == 0 { "Emma" } else { "" }, 6 + i % 12, i % 3 != 0, 3 + i % 5);
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = LaptopStand::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                let mut h = LaptopStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        assert!(LaptopStand::default().build(&small).warn.is_empty());
        for kind in KINDS {
            // das Podest ist breiter als ein Laptop: Es passt auf ein Bett mit 400 mm
            let small = Ctx { bed: if kind == "riser" { [400.0, 400.0] } else { small.bed }, tx: &tx, mode: "laser", tool_d: None };
            let mut g = LaptopStand::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        for (set, key) in [(r#"{"front":25,"t":15}"#, "lps.warnSmall"), (r#"{"tilt":35}"#, "lps.warnLip"), (r#"{"kind":"dock","wall":45,"t":8}"#, "lps.warnDock"), (r#"{"kind":"riser","cells":1}"#, "lps.warnSag"), (r#"{"kind":"riser","w":200,"cells":6}"#, "lps.warnRiser"), (r#"{"t":3,"play":0,"front":60}"#, "sw.warn.tool")] {
            let mut g = LaptopStand::default();
            g.load(set);
            let c = Ctx { tool_d: Some(if key == "sw.warn.tool" { 4.0 } else { 3.0 }), ..Ctx { tx: c.tx, bed: c.bed, mode: c.mode, tool_d: None } };
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
