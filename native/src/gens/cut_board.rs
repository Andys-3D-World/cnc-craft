//! SCHNEIDEBRETT – Fenster zur Rechnung aus core/src/cutboard.rs. Die Frästiefen setzt genpost.rs (`finish_board`)
use super::boxkit::hint;
use super::build3d::{lines_of, view, Words};
use super::platelist::{bed_warnings, count, lay, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Line, Out};
use crate::cutboard::{board, Board, Opts, PLACES, SHAPES};
use crate::flatkit::{area_of, circle, cut};
use crate::jsmath::{js_num, to_fixed};
use crate::kit::{Piece, Place};
use eframe::egui;
use serde_json::{json, Value};

const LONG: usize = 400;

pub struct CutBoard {
    pub o: Opts,
    /// Dicke des Bretts, Tiefe von Rille und Mulden
    block: f64,
    gd: f64,
    wd: f64,
    /// ohne Namen so viele gleiche Bretter, sonst je Name eins
    n: usize,
    names: String,
    words: Words,
}
impl Default for CutBoard {
    fn default() -> Self {
        CutBoard {
            o: Opts { shape: "rect".into(), w: 280.0, d: 190.0, radius: 18.0, hl: 110.0, hw: 45.0, hang: 0.0, groove: true, edge: 14.0, gw: 8.0, wells: 0, well: 46.0, place: "bottom".into(), tool: 0.0 },
            block: 20.0,
            gd: 4.0,
            wd: 10.0,
            n: 1,
            names: String::new(),
            words: Words::new(""),
        }
    }
}
fn has_grip(shape: &str) -> bool {
    matches!(shape, "paddle" | "pizza")
}
impl CutBoard {
    fn list(&self) -> Vec<String> {
        let l: Vec<String> = self.names.split(super::COMMAS_LINES).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect();
        if l.is_empty() { vec![String::new(); self.n.max(1)] } else { l }
    }
    /// Rille und Mulden gibt es nur mit der Fräse
    fn made(&self, c: &Ctx, tool: f64) -> Option<Board> {
        let mill = c.mode == "mill";
        let place = if has_grip(&self.o.shape) || self.o.place != "handle" { self.o.place.clone() } else { "bottom".into() };
        board(&Opts { tool, place, groove: self.o.groove && mill, wells: if mill { self.o.wells } else { 0 }, ..self.o.clone() }).ok()
    }
    fn piece(&self, c: &Ctx, b: &Board, name: &str, warn: &mut Vec<String>) -> Piece {
        let mut p = Piece::new("cbdBoard", b.area.clone(), vec![Place::flat([0.0; 3])]);
        if let Some(t) = b.text {
            (p.marks, p.lines) = Words { text: name.into(), ..self.words.clone() }.fit(c.tx, t, warn);
        }
        p
    }
}

impl Generator for CutBoard {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "cutBoard"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_cut_board"
    }
    fn title_key(&self) -> &'static str {
        "cbd.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("cbd.desc")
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
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "place", &mut o.place, &PLACES);
        take_bool(&s, "groove", &mut o.groove);
        take_count(&s, "wells", &mut o.wells, 0, 4);
        for (k, v, lo, hi) in [("w", &mut o.w, 100.0, 800.0), ("d", &mut o.d, 80.0, 600.0), ("radius", &mut o.radius, 0.0, 150.0), ("hl", &mut o.hl, 40.0, 300.0), ("hw", &mut o.hw, 20.0, 120.0), ("hang", &mut o.hang, 0.0, 40.0),
            ("edge", &mut o.edge, 6.0, 60.0), ("gw", &mut o.gw, 3.0, 25.0), ("well", &mut o.well, 15.0, 200.0), ("block", &mut self.block, 3.0, 60.0), ("gd", &mut self.gd, 1.0, 15.0), ("wd", &mut self.wd, 1.0, 40.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "n", &mut self.n, 1, 12);
        take_text(&s, "names", &mut self.names, LONG);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "shape": o.shape, "place": o.place, "groove": o.groove, "wells": o.wells, "w": o.w, "d": o.d, "radius": o.radius, "hl": o.hl, "hw": o.hw, "hang": o.hang, "edge": o.edge, "gw": o.gw, "well": o.well,
            "block": self.block, "gd": self.gd, "wd": self.wd, "n": self.n, "names": self.names });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, mill) = (c.tx, c.mode == "mill");
        super::form::card(ui, tx, "template");
        pick(ui, tx, "cbd-shape", tx.t("wtr.shape"), &mut self.o.shape, &SHAPES, "cbd.shape.");
        let o = &mut self.o;
        let round = matches!(o.shape.as_str(), "round" | "pizza");
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if round { "wtr.across" } else { "part.width" }), &mut o.w, 100.0, 800.0, 5.0, "mm");
        if matches!(o.shape.as_str(), "rect" | "paddle" | "oval") {
            num(ui, tx.t("cbd.d"), &mut o.d, 80.0, 600.0, 5.0, "mm");
        }
        if matches!(o.shape.as_str(), "rect" | "paddle") {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 150.0, 1.0, "mm");
        }
        if has_grip(&o.shape) {
            num(ui, tx.t("cbd.hl"), &mut o.hl, 40.0, 300.0, 5.0, "mm");
            num(ui, tx.t("cbd.hw"), &mut o.hw, 20.0, 120.0, 1.0, "mm");
        }
        num(ui, tx.t("gdh.hang"), &mut o.hang, 0.0, 40.0, 0.5, "mm");
        num(ui, tx.t("wtr.block"), &mut self.block, 3.0, 60.0, 0.5, "mm");
        super::form::card(ui, tx, "groove");
        if mill {
            check(ui, tx.t("cbd.groove"), &mut o.groove);
            if o.groove {
                num(ui, tx.t("cbd.edge"), &mut o.edge, 6.0, 60.0, 1.0, "mm");
                num(ui, tx.t("cbd.gw"), &mut o.gw, 3.0, 25.0, 0.5, "mm");
                num(ui, tx.t("cbd.gd"), &mut self.gd, 1.0, 15.0, 0.5, "mm");
                hint(ui, tx.t("cbd.grooveHint"));
            }
            count(ui, tx.t("cbd.wells"), &mut o.wells, 0, 4);
            if o.wells > 0 {
                num(ui, tx.t("cbd.well"), &mut o.well, 15.0, 200.0, 1.0, "mm");
                num(ui, tx.t("cbd.wd"), &mut self.wd, 1.0, 40.0, 0.5, "mm");
            }
        } else {
            hint(ui, tx.t("cbd.millOnly"));
        }
        super::form::card(ui, tx, "text");
        ui.label(tx.t("gst.names"));
        ui.add_sized([super::form::COL, 48.0], egui::TextEdit::multiline(&mut self.names).char_limit(LONG));
        ui.end_row();
        hint(ui, tx.t("cbd.namesHint"));
        if self.names.trim().is_empty() {
            count(ui, tx.t("cbd.n"), &mut self.n, 1, 12);
        } else {
            self.words.font_fields(ui, tx, "cbd");
            let places = if has_grip(&self.o.shape) { &PLACES[..] } else { &PLACES[..2] };
            if !places.contains(&self.o.place.as_str()) {
                self.o.place = "bottom".into();
            }
            pick(ui, tx, "cbd-place", tx.t("cbd.place"), &mut self.o.place, places, "cbd.place.");
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.75, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let b = self.made(c, tool)?;
        let p = self.piece(c, &b, self.list().first().map_or("", String::as_str), &mut vec![]);
        // in Lagen: ganz unten das volle Brett, darüber fehlen erst die Mulden, dann auch die Rille
        let max = (self.block - 0.5).max(0.1);
        let (gd, wd) = (if b.groove.is_empty() { 0.0 } else { self.gd.min(max) }, if b.wells.is_empty() { 0.0 } else { self.wd.min(max) });
        let wells: Vec<crate::polyclip::Multi> = b.wells.iter().map(|(q, r)| area_of(circle(*q, *r))).collect();
        let mut at = vec![0.0, self.block - gd, self.block - wd, self.block];
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let mut out = vec![];
        for z in at.windows(2) {
            let deep = self.block - z[0];
            let mut gone = vec![];
            if gd > deep - 1e-6 {
                gone.push(b.groove.clone());
            }
            if wd > deep - 1e-6 {
                gone.extend(wells.iter().cloned());
            }
            let last = z[1] > self.block - 1e-6;
            let q = Piece { area: cut(p.area.clone(), &gone).ok()?, at: vec![Place::flat([0.0, 0.0, z[0]])], marks: if last { p.marks.clone() } else { vec![] }, lines: if last { p.lines.clone() } else { vec![] }, ..p.clone() };
            for mut v in view(&[q]).as_array()?.iter().cloned() {
                (v["t"], v["still"]) = (json!(z[1] - z[0]), json!(true));
                out.push(v);
            }
        }
        Some((Value::Array(out), self.block))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let f = |v: f64| to_fixed(v, 0);
        let Some(b) = self.made(c, tool) else {
            return Out { warn: vec![tx.t("cbd.warnSmall")], ..Out::default() };
        };
        let mut sets = vec![];
        for name in self.list() {
            let mut p = self.piece(c, &b, &name, &mut warn);
            if b.path.is_none() {
                p.pocket = b.groove.clone();
            }
            p.pocket.extend(b.wells.iter().flat_map(|(q, r)| area_of(circle(*q, *r))));
            let mut l = lines_of(&p);
            l.extend(b.path.iter().map(|r| Line::closed(r.clone(), "on-line")));
            sets.push((l, if name.is_empty() { tx.t("gen.3d.p.cbdBoard") } else { name }));
        }
        if b.no_groove {
            warn.push(tx.t("cbd.warnGroove"));
        }
        if b.no_wells {
            warn.push(tx.t("cbd.warnWells"));
        }
        if b.no_hang {
            warn.push(tx.t("cbd.warnHang"));
        }
        if b.text.is_none() && !self.names.trim().is_empty() {
            warn.push(tx.t("cbd.warnText"));
        }
        // unter Rille und Mulden bleiben mindestens 4 mm Holz
        let deep = (if b.groove.is_empty() { 0.0 } else { self.gd }).max(if b.wells.is_empty() { 0.0 } else { self.wd });
        if deep > self.block - 4.0 {
            warn.push(tx.t("cbd.warnDeep"));
        }
        let l = lay(sets, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let z = |v: f64| js_num((v * 10.0).round() / 10.0);
        let mut info = vec![tx.tv("cbd.info", &[("n", n.clone()), ("w", f(b.size[0])), ("h", f(b.size[1])), ("t", z(self.block))])];
        if !b.groove.is_empty() {
            info.push(tx.tv(if b.path.is_some() { "cbd.onePass" } else { "cbd.pocket" }, &[("w", z(b.gw)), ("d", z(self.gd))]));
        }
        if c.mode == "mill" {
            info.extend([tx.t("cbd.depths"), tx.t("cbd.edgeHint")]);
        }
        info.push(tx.t("cbd.food"));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_board_can_be_made_1() {
        boards(0);
    }
    #[test]
    fn every_board_can_be_made_2() {
        boards(1);
    }
    #[test]
    fn every_board_can_be_made_3() {
        boards(2);
    }
    /// jede dritte Form: so laufen die Tests nebeneinander
    fn boards(part: usize) {
        let tx = Texts::new("de");
        for (i, shape) in SHAPES.iter().enumerate().filter(|(i, _)| i % 3 == part) {
            for (mode, tool, gw) in [("laser", None, 8.0), ("mill", Some(3.0), 8.0), ("mill", Some(8.0), 8.0)] {
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let set = json!({ "shape": shape, "gw": gw, "wells": i % 2, "hang": 12, "names": if i % 3 == 0 { "" } else { "Emma, Opa" }, "n": 3, "place": PLACES[i % 3], "w": 300 }).to_string();
                let mut g = CutBoard::default();
                g.load(&set);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set} {mode}: {:?}", o.warn);
                assert_eq!(o.parts.len(), if i % 3 == 0 { 3 } else { 2 }, "{set}");
                for p in &o.parts {
                    let n = |m: &str| p.lines.iter().filter(|l| l.mode == m).count();
                    // Rille: zwei Ringe zum Ausräumen oder eine Mittellinie; Loch und Mulde
                    let mill = mode == "mill";
                    assert_eq!((n("pocket"), n("on-line")), if !mill { (0, 0) } else if tool == Some(8.0) { (i % 2, 1) } else { (2 + i % 2, 0) }, "{set} {mode}");
                    assert_eq!((n("outside"), n("inside")), (1, 1), "{set}");
                }
                let v = g.panels3d(&c).unwrap().0;
                let h: f64 = v.as_array().unwrap().iter().map(|p| p["at"]["o"][2].as_f64().unwrap() + p["t"].as_f64().unwrap()).fold(0.0, f64::max);
                assert!((h - g.block).abs() < 1e-9);
                let mut h = CutBoard::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        for (mode, tool) in [("laser", None), ("mill", Some(6.0))] {
            let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode, tool_d: tool };
            assert!(CutBoard::default().build(&small).warn.is_empty(), "{:?}", CutBoard::default().build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [
            (r#"{"edge":60,"w":140,"d":100}"#, "cbd.warnGroove"), (r#"{"wells":4,"well":120}"#, "cbd.warnWells"), (r#"{"shape":"paddle","hang":40}"#, "cbd.warnHang"), (r#"{"gd":15,"block":15}"#, "cbd.warnDeep"),
        ] {
            let mut g = CutBoard::default();
            g.load(set);
            assert!(g.build(&c).warn.contains(&tx.t(key)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
