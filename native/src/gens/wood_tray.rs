//! TABLETT UND SCHALE – Fenster zu den Rechnungen aus core/src/tray.rs und traybox.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::kit::{Piece, Place};
use crate::traybox;
use crate::tray::{tray, Opts, Tray, GRIPS, MORE, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

const BUILDS: [&str; 2] = ["solid", "layers"];
/// `dish` = Schale mit Mulden (tray.rs), die anderen stecken aus Platten zusammen (traybox.rs)
const KINDS: [&str; 3] = ["dish", "crate", "bed"];

fn preset(kind: &str) -> traybox::Opts {
    let o = traybox::Opts { w: 420.0, d: 300.0, wall: 45.0, grip: 95.0, foot: 0.0, t: 8.0, play: 0.15, tool: 0.0 };
    if kind == "bed" { traybox::Opts { w: 540.0, d: 330.0, wall: 40.0, grip: 90.0, foot: 210.0, t: 9.0, ..o } } else { o }
}

pub struct WoodTray {
    kind: String,
    x: traybox::Opts,
    pub o: Opts,
    /// nur mit der Fräse zu wählen: aus einem Stück oder aus Schichten; `block` = Dicke dieses Stücks
    build: String,
    block: f64,
    words: Words,
}
impl Default for WoodTray {
    fn default() -> Self {
        WoodTray {
            kind: "dish".into(),
            x: preset("crate"),
            o: Opts { shape: "rect".into(), w: 280.0, d: 180.0, t: 4.0, floor: 6.0, layers: 3, milled: false, rim: 14.0, radius: 20.0, cols: 1, rows: 1, bar: 10.0, grip: "holes".into(), tool: 0.0 },
            build: "solid".into(),
            block: 20.0,
            words: Words::new(""),
        }
    }
}
impl WoodTray {
    fn dish(&self) -> bool {
        self.kind == "dish"
    }
    fn crate_made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<traybox::Made> {
        let mut m = traybox::build(&traybox::Opts { tool, ..self.x.clone() }).ok()?;
        let p = m.pieces.first_mut()?;
        (p.marks, p.lines) = self.words.fit(c.tx, m.text, warn);
        Some(m)
    }
    fn milled(&self, c: &Ctx) -> bool {
        self.dish() && c.mode == "mill" && self.build == "solid"
    }
    fn thick(&self, c: &Ctx) -> f64 {
        if self.milled(c) { self.block } else { self.o.t }
    }
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Tray> {
        let mut m = tray(&Opts { tool, milled: self.milled(c), t: self.thick(c), ..self.o.clone() }).ok()?;
        // ohne Platz im Rahmen (Herz: vorn ist die Spitze) kommt der Name auf den Boden
        let p = if m.on_floor { m.pieces.first_mut()? } else { m.pieces.last_mut()? };
        (p.marks, p.lines) = self.words.fit(c.tx, m.text, warn);
        Some(m)
    }
}

impl Generator for WoodTray {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "tray"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_tray"
    }
    fn title_key(&self) -> &'static str {
        "wtr.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wtr.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        *self = Self::default();
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.x = preset(&self.kind);
        let x = &mut self.x;
        for (k, v, lo, hi) in [("xw", &mut x.w, 140.0, 1000.0), ("xd", &mut x.d, 150.0, 800.0), ("wall", &mut x.wall, 10.0, 200.0), ("handle", &mut x.grip, 40.0, 250.0), ("foot", &mut x.foot, 0.0, 400.0), ("xt", &mut x.t, 3.0, 25.0), ("play", &mut x.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_enum(&s, "build", &mut self.build, &BUILDS);
        take_num(&s, "block", &mut self.block, 8.0, 80.0);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "grip", &mut o.grip, &GRIPS);
        for (k, v, lo, hi) in [("w", &mut o.w, 80.0, 1000.0), ("d", &mut o.d, 80.0, 800.0), ("t", &mut o.t, 2.0, 25.0), ("floor", &mut o.floor, 3.0, 30.0), ("rim", &mut o.rim, 6.0, 60.0), ("radius", &mut o.radius, 0.0, 200.0),
            ("bar", &mut o.bar, 4.0, 60.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "layers", &mut o.layers, 1, 12);
        take_count(&s, "cols", &mut o.cols, 1, 8);
        take_count(&s, "rows", &mut o.rows, 1, 8);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let (o, x) = (&self.o, &self.x);
        let mut s = json!({ "kind": self.kind, "xw": x.w, "xd": x.d, "wall": x.wall, "handle": x.grip, "foot": x.foot, "xt": x.t, "play": x.play, "build": self.build, "block": self.block, "shape": o.shape, "grip": o.grip, "w": o.w, "d": o.d, "t": o.t, "floor": o.floor, "rim": o.rim, "radius": o.radius, "bar": o.bar, "layers": o.layers,
            "cols": o.cols, "rows": o.rows });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "wtr-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "wtr.kind.");
        if self.kind != old && !self.dish() {
            self.x = preset(&self.kind);
        }
        if !self.dish() {
            let x = &mut self.x;
            super::form::card(ui, tx, "size");
            num(ui, tx.t("part.width"), &mut x.w, 140.0, 1000.0, 5.0, "mm");
            num(ui, tx.t("wtr.d"), &mut x.d, 150.0, 800.0, 5.0, "mm");
            num(ui, tx.t("wtr.wall"), &mut x.wall, 10.0, 200.0, 1.0, "mm");
            num(ui, tx.t("wtr.handle"), &mut x.grip, 40.0, 250.0, 1.0, "mm");
            if self.kind == "bed" {
                num(ui, tx.t("wtr.foot"), &mut x.foot, 0.0, 400.0, 5.0, "mm");
                hint(ui, tx.t("wtr.footHint"));
            }
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "wtr", tx.t("ds.text"));
            super::form::card(ui, tx, "fit");
            num(ui, tx.t("box.t"), &mut self.x.t, 3.0, 25.0, 0.1, "mm");
            num(ui, tx.t("ds.play"), &mut self.x.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
            hint(ui, tx.t("wtr.foodHint"));
            return;
        }
        let milled = self.milled(c);
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "wtr-shape", tx.t("wtr.shape"), &mut self.o.shape, &super::forms(&SHAPES, &MORE), "wtr.shape.");
        let o = &mut self.o;
        num(ui, tx.t(if o.shape == "round" { "wtr.across" } else { "part.width" }), &mut o.w, 80.0, 1000.0, 1.0, "mm");
        if o.shape != "round" {
            num(ui, tx.t("wtr.d"), &mut o.d, 80.0, 800.0, 1.0, "mm");
        }
        if o.shape == "rect" {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 1.0, "mm");
        }
        num(ui, tx.t("wtr.rim"), &mut o.rim, 6.0, 60.0, 1.0, "mm");
        pick(ui, tx, "wtr-grip", tx.t("wtr.grip"), &mut o.grip, &GRIPS, "wtr.grip.");
        super::form::card(ui, tx, "cells");
        count(ui, tx.t("wtr.cols"), &mut o.cols, 1, 8);
        count(ui, tx.t("wtr.rows"), &mut o.rows, 1, 8);
        if o.cols * o.rows > 1 {
            num(ui, tx.t("wtr.bar"), &mut o.bar, 4.0, 60.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "wtr", tx.t("ds.text"));
        super::form::card(ui, tx, "layout");
        if c.mode == "mill" {
            pick(ui, tx, "wtr-build", tx.t("wtr.build"), &mut self.build, &BUILDS, "wtr.build.");
        } else {
            hint(ui, tx.t("wtr.buildHint"));
        }
        if milled {
            num(ui, tx.t("wtr.block"), &mut self.block, 8.0, 80.0, 0.5, "mm");
            num(ui, tx.t("wtr.floor"), &mut self.o.floor, 3.0, 30.0, 0.5, "mm");
        } else {
            num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 25.0, 0.1, "mm");
            count(ui, tx.t("wtr.layers"), &mut self.o.layers, 1, 12);
        }
        hint(ui, tx.t("wtr.foodHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.6, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if !self.dish() {
            return Some((view(&self.crate_made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.x.t));
        }
        let m = self.made(0.0, c, &mut vec![]).unwrap_or_default();
        if !self.milled(c) {
            return Some((view(&m.pieces), self.o.t));
        }
        // ein Stück mit Mulden: der Boden und darauf der Rand, beide unbeweglich
        let p = m.pieces.first()?;
        let floor = (self.block - m.deep).max(0.1);
        let low = Piece { marks: vec![], lines: vec![], ..p.clone() };
        let high = Piece { area: crate::flatkit::cut(p.area.clone(), &[p.pocket.clone()]).ok()?, at: vec![Place::flat([0.0, 0.0, floor])], ..p.clone() };
        let mut v = view(&[low, high]);
        for (i, q) in v.as_array_mut()?.iter_mut().enumerate() {
            q["t"] = json!(if i < p.area.len() { floor } else { m.deep });
            q["still"] = true.into();
        }
        Some((v, self.block))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        if !self.dish() {
            let x = &self.x;
            let Some(m) = self.crate_made(tool, c, &mut warn) else {
                let l = traybox::least(x.t);
                return Out { warn: vec![tx.tv("wtr.warnCrate", &[("w", to_fixed(l[0].ceil(), 0)), ("d", to_fixed(l[1].ceil(), 0)), ("h", to_fixed((2.0 * x.t).ceil(), 0))])], ..Out::default() };
            };
            if tool > x.t + x.play + 1e-6 {
                warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(x.t + x.play, 2))]));
            }
            let l = laid(tx, &m.pieces, c.bed);
            warn.extend(bed_warnings(tx, &l));
            let (n, f) = (l.parts.len().to_string(), |v: f64| to_fixed(v, 0));
            let info = vec![
                tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]),
                tx.tv("wtr.free", &[("w", f(m.free[0])), ("d", f(m.free[1]))]),
                tx.t("wtr.buildCrate"),
            ];
            return Out { layout: Layout::Keep, info, warn, done: tx.tv("wtr.done", &[("n", n)]), parts: l.parts };
        }
        let Some(m) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let o = &self.o;
        let l = laid(tx, &m.pieces, c.bed);
        if m.cells == 0 || m.cell[0].min(m.cell[1]) < 15.0_f64.max(tool * 1.5) {
            warn.push(tx.t("wtr.warnCells"));
        }
        if m.no_grip {
            warn.push(tx.t("wtr.warnGrip"));
        }
        if self.milled(c) && m.deep < 1.0 {
            warn.push(tx.t("wtr.warnFloor"));
        }
        if o.cols * o.rows > 1 && o.bar < super::one_sign::least(c.mode) {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(super::one_sign::least(c.mode), 1))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let f = |v: f64| to_fixed(v, 0);
        let mut info = vec![tx.tv("wtr.info", &[("n", m.cells.to_string()), ("w", f(m.cell[0].max(0.0))), ("d", f(m.cell[1].max(0.0))), ("h", to_fixed(m.deep, 1))])];
        info.push(if self.milled(c) { tx.tv("wtr.buildSolid", &[("h", to_fixed(m.deep, 1)), ("t", to_fixed(self.block, 1))]) } else { tx.tv("wtr.buildLayers", &[("n", n.clone())]) });
        Out { layout: Layout::Keep, info, warn, done: tx.tv("wtr.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn plugged_trays() {
        let tx = Texts::new("de");
        for kind in ["crate", "bed"] {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                let mut g = WoodTray::default();
                g.load(&format!(r#"{{"kind":"{kind}","text":"Oma"}}"#));
                super::super::build3d::check_kit(kind, &g.crate_made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap().pieces, g.x.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (5, 0), "{kind}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), 5);
                let mut h = WoodTray::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
                // die genannten kleinsten Maße gehen wirklich
                for t in [3.0, 8.0, 18.0] {
                    let l = traybox::least(t);
                    g.x = traybox::Opts { w: l[0].ceil(), d: l[1].ceil(), wall: 2.0 * t, t, ..preset(kind) };
                    assert!(g.crate_made(0.0, &c, &mut vec![]).is_some(), "{kind} {t}");
                    g.x.w -= 5.0;
                    assert!(g.crate_made(0.0, &c, &mut vec![]).is_none(), "{kind} {t}");
                }
            }
        }
    }
    #[test]
    fn solid_and_layered_trays() {
        let tx = Texts::new("en");
        for (i, shape) in super::super::forms(&SHAPES, &MORE).into_iter().enumerate() {
            for (j, grip) in GRIPS.into_iter().enumerate() {
                // jede Form mit jedem Griff und auf jede Bauart, reihum
                for (mode, tool, build, parts) in [[("laser", None, "solid", 4), ("mill", Some(6.0), "solid", 1), ("mill", Some(6.0), "layers", 4)][(i + j) % 3]] {
                    let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode, tool_d: tool };
                    let mut g = WoodTray::default();
                    g.load(&format!(r#"{{"shape":"{shape}","grip":"{grip}","build":"{build}","cols":2,"text":"Anna"}}"#));
                    let m = g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap();
                    super::super::build3d::check_kit(&format!("{shape} {grip} {mode} {build}"), &m.pieces, g.thick(&c));
                    let o = g.build(&c);
                    assert_eq!((o.parts.len(), o.warn.len()), (parts, 0), "{shape} {grip} {mode} {build} {:?}", o.warn);
                    // Mulden nur beim Stück aus der Fräse
                    assert_eq!(o.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "pocket")), parts == 1);
                    let v = g.panels3d(&c).unwrap().0;
                    assert_eq!(v.as_array().unwrap().len(), if parts == 1 { 2 } else { 4 });
                }
            }
        }
        let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"cols":8,"rows":6}"#, "wtr.warnCells"), (r#"{"d":90}"#, "wtr.warnGrip"), (r#"{"block":8,"floor":10}"#, "wtr.warnFloor")] {
            let mut g = WoodTray::default();
            g.load(set);
            assert!(g.build(&c).warn.contains(&tx.t(key)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
