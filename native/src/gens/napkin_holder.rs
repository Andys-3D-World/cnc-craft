//! SERVIETTENHALTER UND SERVIETTENRINGE – Fenster zu den Rechnungen aus core/src/napkin.rs und napkinring.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::contours::{around, ALL};
use crate::jsmath::to_fixed;
use crate::motifs::TOPS;
use crate::napkin::{holder, Holder, Opts, KINDS as BOXES, LOOKS};
use crate::napkinring;
use eframe::egui;
use serde_json::{json, Value};

/// offene Größe und die Kante zusammengefaltet (ein Viertel): die üblichen drei und ein eigenes Maß
const SIZES: [(&str, f64); 4] = [("s25", 125.0), ("s33", 165.0), ("s40", 200.0), ("own", 0.0)];

/// die Ringe kommen aus napkinring.rs
const KINDS: [&str; 4] = [BOXES[0], BOXES[1], BOXES[2], "ring"];

pub struct NapkinHolder {
    pub o: Opts,
    /// Ringe: Form, Loch, Holz darum, Anzahl
    form: String,
    hole: f64,
    rim: f64,
    n: usize,
    open: String,
    theme: String,
    words: Words,
}
impl Default for NapkinHolder {
    fn default() -> Self {
        NapkinHolder {
            o: Opts { kind: "stand".into(), size: 165.0, stack: 40.0, w: 150.0, h: 130.0, top: "arch".into(), look: "one".into(), small: 14.0, strip: 0.0, weight: true, cells: 3, cell: 60.0, tiles: vec![], t: 4.0, play: 0.15, tool: 0.0 },
            form: "flower".into(),
            hole: 38.0,
            rim: 10.0,
            n: 6,
            open: "s33".into(),
            theme: "love".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl NapkinHolder {
    fn side(&self) -> f64 {
        SIZES.iter().find(|s| s.0 == self.open && s.1 > 0.0).map_or(self.o.size, |s| s.1)
    }
    fn is_ring(&self) -> bool {
        self.o.kind == "ring"
    }
    fn names(&self) -> Vec<&str> {
        self.words.text.split(super::COMMAS).map(str::trim).filter(|q| !q.is_empty()).collect()
    }
    fn rings(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Holder> {
        let r = self.hole.max(tool) / 2.0 + self.rim;
        let form = if self.form == "round" { crate::flatkit::circle([0.0; 2], r) } else { around(&self.form, r)? };
        let names = self.names();
        let band = if names.is_empty() { 0.0 } else { (0.42 * self.hole).clamp(12.0, 24.0) };
        let mut m = napkinring::build(&napkinring::Opts { form, hole: self.hole, rim: self.rim, n: self.n, band, t: self.o.t, tool }).ok()?;
        if let Some(b) = m.text {
            for (p, name) in m.pieces.iter_mut().zip(names.iter().cycle()) {
                (p.marks, p.lines) = Words { text: name.to_string(), ..self.words.clone() }.fit(c.tx, b, warn);
            }
        }
        Some(Holder { pieces: m.pieces, size: m.size, ..Holder::default() })
    }
    fn caddy(&self) -> bool {
        self.o.kind == "caddy"
    }
    /// so breit muss der Träger sein, damit die Servietten zwischen die hinteren Querwände passen (Maße wie in `napkin::caddy`)
    fn need(&self) -> f64 {
        self.side() + 4.0 + 2.0 * ((1.6 * self.o.t).max(7.0) + 2.6 * self.o.t) + self.o.t
    }
    fn sizes(&mut self) {
        let a = self.side();
        (self.o.w, self.o.h) = if self.caddy() { ((self.need() / 5.0).ceil() * 5.0, ((0.145 * a).round() * 5.0).max(90.0)) } else { ((0.18 * a).round() * 5.0, (0.16 * a).round() * 5.0) };
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Holder> {
        if self.is_ring() {
            return self.rings(c, tool, warn);
        }
        let o = &self.o;
        let strip = if self.words.text.trim().is_empty() { 0.0 } else { (0.17 * o.h).clamp(16.0, 40.0) };
        let mut r = holder(&Opts { tool, strip, size: self.side(), tiles: tiles(&self.theme), ..o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(r)
    }
}

impl Generator for NapkinHolder {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "napkinHolder"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_napkin_holder"
    }
    fn title_key(&self) -> &'static str {
        "npk.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("npk.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH[1..]);
        take_enum(&s, "open", &mut self.open, &SIZES.map(|s| s.0));
        take_enum(&s, "form", &mut self.form, &super::forms(&["round"], &ALL));
        take_num(&s, "hole", &mut self.hole, 20.0, 80.0);
        take_num(&s, "rim", &mut self.rim, 6.0, 40.0);
        take_count(&s, "n", &mut self.n, 1, 24);
        let o = &mut self.o;
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_enum(&s, "look", &mut o.look, &LOOKS);
        for (k, v, lo, hi) in [("size", &mut o.size, 60.0, 400.0), ("stack", &mut o.stack, 15.0, 200.0), ("w", &mut o.w, 80.0, 500.0), ("h", &mut o.h, 60.0, 400.0), ("small", &mut o.small, 8.0, 60.0), ("t", &mut o.t, 2.0, 15.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "weight", &mut o.weight);
        take_count(&s, "cells", &mut o.cells, 1, 8);
        take_num(&s, "cell", &mut o.cell, 25.0, 150.0);
        // nur mit der Vorlage geladen: Maße wie beim Auswählen
        if self.caddy() && s["w"].is_null() {
            self.sizes();
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "top": o.top, "look": o.look, "open": self.open, "theme": self.theme, "size": o.size, "stack": o.stack, "w": o.w, "h": o.h, "small": o.small, "weight": o.weight, "cells": o.cells, "cell": o.cell, "form": self.form, "hole": self.hole, "rim": self.rim, "n": self.n, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let was = self.caddy();
        if pick(ui, tx, "npk-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "npk.kind.") && was != self.caddy() {
            self.sizes();
        }
        if self.is_ring() {
            self.ring_fields(ui, c);
            return;
        }
        let (stand, caddy) = (self.o.kind == "stand", self.caddy());
        super::form::card(ui, tx, "size");
        if pick(ui, tx, "npk-open", tx.t("npk.open"), &mut self.open, &SIZES.map(|s| s.0), "npk.open.") && self.open != "own" {
            // die Platten gehen mit, die Servietten schauen immer etwas heraus
            self.sizes();
        }
        let o = &mut self.o;
        if self.open == "own" {
            num(ui, tx.t("npk.size"), &mut o.size, 60.0, 400.0, 1.0, "mm");
        }
        num(ui, tx.t("npk.stack"), &mut o.stack, 15.0, 200.0, 1.0, "mm");
        hint(ui, tx.t("npk.stackHint"));
        if stand || caddy {
            num(ui, tx.t("part.width"), &mut o.w, 80.0, 500.0, 5.0, "mm");
            num(ui, tx.t("part.height"), &mut o.h, 60.0, 400.0, 5.0, "mm");
        }
        if caddy {
            super::form::card(ui, tx, "content");
            count(ui, tx.t("npk.cells"), &mut o.cells, 1, 8);
            num(ui, tx.t("npk.cell"), &mut o.cell, 25.0, 150.0, 1.0, "mm");
        } else {
            super::form::card(ui, tx, "deco");
        }
        if caddy {
            // der Träger bleibt schlicht, verziert wird über die gemeinsamen Karten
        } else if stand {
            pick(ui, tx, "npk-top", tx.t("grw.top"), &mut o.top, &TOPS, "tlt.top.");
            pick(ui, tx, "npk-look", tx.t("npk.look"), &mut o.look, &LOOKS, "npk.look.");
            if o.look == "many" {
                num(ui, tx.t("npk.small"), &mut o.small, 8.0, 60.0, 1.0, "mm");
            }
        } else {
            let mut on = o.look != "none";
            check(ui, tx.t("npk.deco"), &mut on);
            if on != (o.look != "none") {
                o.look = if on { "one" } else { "none" }.into();
            }
            check(ui, tx.t("npk.weight"), &mut o.weight);
        }
        if o.look != "none" && !caddy {
            pick(ui, tx, "npk-theme", tx.t("cst.theme"), &mut self.theme, &WREATH[1..], "box.pat.");
        }
        if stand || caddy || o.weight {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "npk", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 15.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.6, elev: 0.45, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let ring = self.is_ring();
        let Some(m) = self.made(c, tool, &mut warn) else {
            if ring {
                return Out { warn: vec![tx.tv("pst.warnRim", &[("v", f(napkinring::least(o.t).ceil()))])], ..Out::default() };
            }
            return Out { warn: vec![tx.t(if self.caddy() { "npk.warnCaddy" } else { "npk.warnSmall" })], ..Out::default() };
        };
        if ring {
            let k = self.names().len();
            if k > self.n {
                warn.push(tx.tv("cbl.warnNames", &[("n", k.to_string())]));
            }
            let l = laid(tx, &m.pieces, c.bed);
            warn.extend(bed_warnings(tx, &l));
            let n = l.parts.len().to_string();
            let info = vec![tx.tv("cbl.infoLoose", &[("n", n.clone()), ("w", f(m.size[0])), ("h", f(m.size[1]))]), tx.t("npk.build.ring")];
            return Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts };
        }
        let caddy = self.caddy();
        if caddy && o.w < self.need() - 1e-6 {
            warn.push(tx.tv("npk.warnWide", &[("v", f(self.need().ceil()))]));
        }
        if o.look != "none" && m.motif == 0.0 && !caddy {
            warn.push(tx.t("npk.warnMotif"));
        }
        let stand = o.kind == "stand";
        // stehend: die Platten sollen nicht höher sein als die Servietten, sonst kommt man nicht heran
        let out = self.side() + (3.5 * o.t).max(16.0) - o.h;
        if stand && out < 10.0 {
            warn.push(tx.tv("npk.warnHigh", &[("v", f(o.h + out - 10.0))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if stand && out > 0.0 {
            info.push(tx.tv("npk.out", &[("v", f(out))]));
        }
        info.push(tx.t(&format!("npk.build.{}", o.kind)));
        if o.kind == "flat" && o.weight {
            info.push(tx.t("npk.weightHint"));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

impl NapkinHolder {
    /// Felder der Ringe
    fn ring_fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "npk-form", tx.t("cst.shape"), &mut self.form, &super::forms(&["round"], &ALL), "cst.shape.");
        super::form::card(ui, tx, "size");
        count(ui, tx.t("cst.n"), &mut self.n, 1, 24);
        num(ui, tx.t("npk.hole"), &mut self.hole, 20.0, 80.0, 1.0, "mm");
        hint(ui, tx.t("npk.holeHint"));
        num(ui, tx.t("pst.rim"), &mut self.rim, 6.0, 40.0, 1.0, "mm");
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "npk", tx.t("cst.names"));
        hint(ui, tx.t("cbl.namesHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 15.0, 0.1, "mm");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_napkin_holder_can_be_cut() {
        let tx = Texts::new("de");
        std::thread::scope(|s| {
            for (i, theme) in WREATH[1..].iter().enumerate() {
                let tx = &tx;
                s.spawn(move || {
                    for kind in KINDS {
                        let open = SIZES[i % 3];
                        let set = format!(r#"{{"kind":"{kind}","theme":"{theme}","open":"{}","top":"{}","look":"{}","text":"{}","w":{},"h":{},"weight":{},"form":"{}","n":{}}}"#, open.0, TOPS[i % 3], LOOKS[i % 2], if i % 4 == 1 { "Guten Appetit" } else { "" }, open.1 * if kind == "caddy" { 1.5 } else { 0.9 }, open.1 * 0.8, i % 5 != 2, if i == 0 { "round" } else { ALL[(i - 1) % ALL.len()] }, 1 + i);
                        let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                        let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                        let mut g = NapkinHolder::default();
                        g.load(&set);
                        let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                        super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                        let o = g.build(&c);
                        assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                        let mut h = NapkinHolder::default();
                        h.load(&g.save());
                        assert_eq!(h.save(), g.save());
                    }
                });
            }
        });
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        for kind in KINDS {
            let mut g = NapkinHolder::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&c).warn.is_empty(), "{:?}", g.build(&c).warn);
        }
        for (set, key) in [(r#"{"h":60,"t":12}"#, "npk.warnSmall"), (r#"{"h":70,"w":80,"t":6,"text":"A"}"#, "npk.warnMotif"), (r#"{"h":200}"#, "npk.warnHigh"), (r#"{"t":2.5}"#, "sw.warn.tool"), (r#"{"kind":"caddy","w":100}"#, "npk.warnCaddy"), (r#"{"kind":"caddy","w":180}"#, "npk.warnWide"), (r#"{"kind":"ring","t":10,"rim":10}"#, "pst.warnRim"), (r#"{"kind":"ring","n":1,"text":"Emma, Ben"}"#, "cbl.warnNames")] {
            let mut g = NapkinHolder::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
