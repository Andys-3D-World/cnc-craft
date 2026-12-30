//! SCHMUCKSTÄNDER – Fenster zu den Rechnungen aus core/src/jewelstand.rs und jewelwall.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::contours::{join, ALL};
use crate::jewelstand::{least_base, stand, Opts, Stand, HANGS, KINDS as TABLE};
use crate::jewelwall;
use crate::jsmath::to_fixed;
use crate::motifs::TOPS;
use eframe::egui;
use serde_json::{json, Value};

/// Motive auf der Spitze des Baums: sie sind auch als Umriss zu erkennen
const TILES: [&str; ALL.len() + 1] = join(&["none"], &[]);

/// die Leiste für die Wand kommt aus jewelwall.rs
const KINDS: [&str; 4] = [TABLE[0], TABLE[1], TABLE[2], "wall"];

pub struct JewelStand {
    pub o: Opts,
    /// Wand: Breite der Kerben, Abstand der Paare, Schrauben
    notch: f64,
    pair: f64,
    screw: f64,
    tile: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let (w, h, base) = match kind {
        "board" => (200.0, 220.0, 90.0),
        "bust" => (200.0, 240.0, 60.0),
        _ => (180.0, 240.0, 120.0),
    };
    if kind == "wall" {
        return Opts { kind: kind.into(), w: 260.0, base: 45.0, pitch: 16.0, drop: 26.0, ..preset("tree") };
    }
    Opts { kind: kind.into(), w, h, base, levels: 3, top: "arch".into(), hang: "holes".into(), pitch: 20.0, drop: 40.0, hole: 2.0, lean: 12.0, notches: 3, tile: vec![], t: 4.0, play: 0.1, tool: 0.0 }
}
impl Default for JewelStand {
    fn default() -> Self {
        JewelStand { o: preset("tree"), notch: 4.0, pair: 24.0, screw: 4.5, tile: "heart".into(), words: Words::new("") }
    }
}
impl JewelStand {
    fn is_wall(&self) -> bool {
        self.o.kind == "wall"
    }
    fn wall(&self, tool: f64) -> jewelwall::Opts {
        let o = &self.o;
        jewelwall::Opts { w: o.w, h: o.h, top: o.top.clone(), pitch: o.pitch, notch: self.notch, deep: o.base, pair: self.pair, drop: o.drop, hole: o.hole, screw: self.screw, t: o.t, play: o.play, tool }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        if self.is_wall() {
            let mut m = jewelwall::build(&self.wall(tool)).ok()?;
            // Rückwand: die Mitte ist x = 0
            (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, m.text, warn);
            return Some(Stand { pieces: m.pieces, text: Some((0, m.text)), size: m.size, places: m.chains });
        }
        let tile = crate::boxpattern::tile(&self.tile).unwrap_or_default();
        let mut r = stand(&Opts { tool, tile, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(r)
    }
}

impl Generator for JewelStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "jewelStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_jewel_stand"
    }
    fn title_key(&self) -> &'static str {
        "jwl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("jwl.desc")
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
        take_enum(&s, "tile", &mut self.tile, &TILES);
        for (k, v, lo, hi) in [("notch", &mut self.notch, 2.0, 15.0), ("pair", &mut self.pair, 12.0, 80.0), ("screw", &mut self.screw, 0.0, 10.0)] {
            take_num(&s, k, v, lo, hi);
        }
        let low = if self.is_wall() { 20.0 } else { 40.0 };
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_enum(&s, "hang", &mut o.hang, &HANGS);
        take_count(&s, "levels", &mut o.levels, 2, 6);
        take_count(&s, "notches", &mut o.notches, 0, 6);
        for (k, v, lo, hi) in [("w", &mut o.w, 80.0, 500.0), ("h", &mut o.h, 100.0, 600.0), ("base", &mut o.base, low, 350.0), ("pitch", &mut o.pitch, 10.0, 60.0), ("drop", &mut o.drop, 15.0, 150.0), ("hole", &mut o.hole, 1.0, 10.0), ("lean", &mut o.lean, 0.0, 25.0), ("t", &mut o.t, 2.5, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({
            "kind": o.kind, "tile": self.tile, "top": o.top, "hang": o.hang, "levels": o.levels, "notches": o.notches, "w": o.w, "h": o.h, "base": o.base,
            "pitch": o.pitch, "drop": o.drop, "hole": o.hole, "notch": self.notch, "pair": self.pair, "screw": self.screw, "lean": o.lean, "t": o.t, "play": o.play,
        });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "jwl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "jwl.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, ..preset(&self.o.kind) };
        }
        let kind = self.o.kind.clone();
        let o = &mut self.o;
        match kind.as_str() {
            "tree" => {
                pick(ui, tx, "jwl-tile", tx.t("jwl.tile"), &mut self.tile, &TILES, "jwl.tile.");
                count(ui, tx.t("jwl.levels"), &mut o.levels, 2, 6);
            }
            "board" => {
                pick(ui, tx, "jwl-top", tx.t("jwl.top"), &mut o.top, &TOPS, "jwl.top.");
                pick(ui, tx, "jwl-hang", tx.t("jwl.hang"), &mut o.hang, &HANGS, "jwl.hang.");
            }
            "wall" => {
                pick(ui, tx, "jwl-top", tx.t("jwl.top"), &mut o.top, &TOPS, "jwl.top.");
            }
            _ => {}
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("jwl.w"), &mut o.w, 80.0, 500.0, 5.0, "mm");
        num(ui, tx.t("jwl.h"), &mut o.h, 100.0, 600.0, 5.0, "mm");
        num(ui, tx.t(&format!("jwl.base.{kind}")), &mut o.base, if kind == "wall" { 20.0 } else { 40.0 }, 350.0, 5.0, "mm");
        match kind.as_str() {
            "board" => {
                num(ui, tx.t("jwl.drop"), &mut o.drop, 15.0, 150.0, 1.0, "mm");
                if o.hang == "holes" {
                    num(ui, tx.t("jwl.pitch"), &mut o.pitch, 10.0, 60.0, 1.0, "mm");
                    num(ui, tx.t("jwl.hole"), &mut o.hole, 1.0, 10.0, 0.1, "mm");
                    hint(ui, tx.t("jwl.holeHint"));
                }
            }
            "bust" => {
                num(ui, tx.t("jwl.lean"), &mut o.lean, 0.0, 25.0, 1.0, "°");
                count(ui, tx.t("jwl.notches"), &mut o.notches, 0, 6);
                hint(ui, tx.t("jwl.notchHint"));
            }
            "wall" => {
                super::form::card(ui, tx, "holes");
                num(ui, tx.t("jwl.slots"), &mut o.pitch, 10.0, 60.0, 1.0, "mm");
                num(ui, tx.t("jwl.slot"), &mut self.notch, 2.0, 15.0, 0.5, "mm");
                num(ui, tx.t("jwl.pair"), &mut self.pair, 12.0, 80.0, 1.0, "mm");
                num(ui, tx.t("jwl.drop"), &mut o.drop, 15.0, 150.0, 1.0, "mm");
                num(ui, tx.t("jwl.hole"), &mut o.hole, 1.0, 10.0, 0.1, "mm");
                hint(ui, tx.t("jwl.holeHint"));
                super::form::card(ui, tx, "mount");
                num(ui, tx.t("crk.screw"), &mut self.screw, 0.0, 10.0, 0.5, "mm");
            }
            _ => {}
        }
        if kind != "tree" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "jwl", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        // an der Wand steht die Schrift unter dem Brett
        super::box3d::Cam { yaw: 0.5, elev: if self.is_wall() { 0.12 } else { 0.3 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let wall = self.is_wall();
        let Some(m) = self.made(c, tool, &mut warn) else {
            if wall {
                let v = jewelwall::least(&self.wall(tool)).map(|v| f(v.ceil()));
                return Out { warn: vec![tx.tv("jwl.warnWall", &[("w", v[0].clone()), ("h", v[1].clone()), ("d", v[2].clone()), ("p", v[3].clone())])], ..Out::default() };
            }
            let least = least_base(o.t).ceil();
            let w = if o.kind == "tree" && o.base < least { tx.tv("jwl.warnBase", &[("v", f(least))]) } else { tx.t("jwl.warnSmall") };
            return Out { warn: vec![w], ..Out::default() };
        };
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        if (wall || o.kind == "board" && o.hang == "holes") && tool > o.hole {
            warn.push(tx.tv("jwl.warnHole", &[("v", to_fixed(tool, 1))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if wall {
            let k = jewelwall::build(&self.wall(tool)).map_or(0, |m| m.holes);
            info.push(tx.tv("jwl.places.wall", &[("n", m.places.to_string()), ("k", k.to_string())]));
        } else if m.places > 0 {
            let key = if o.kind == "board" { format!("jwl.places.{}", o.hang) } else { format!("jwl.places.{}", o.kind) };
            info.push(tx.tv(&key, &[("n", m.places.to_string())]));
        }
        info.push(tx.t(&format!("jwl.build.{}", o.kind)));
        info.push(tx.t("jwl.smooth"));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_jewel_stand_can_be_cut() {
        let tx = Texts::new("de");
        for (i, tile) in TILES.iter().enumerate() {
            for kind in KINDS {
                let d = preset(kind);
                let set = json!({ "kind": kind, "tile": tile, "top": TOPS[i % TOPS.len()], "hang": HANGS[i % 2], "levels": 2 + i % 3, "notches": i % 6, "t": 3 + i % 3, "h": d.h * (1.0 + 0.1 * (i % 6) as f64), "text": if i % 2 == 0 { "Emma" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = JewelStand::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                // ein Loch für Ohrringe ist dünner als der Fräser: das steht im Fenster
                assert_eq!(o.warn.len(), usize::from(tool.is_some() && (kind == "wall" || kind == "board" && HANGS[i % 2] == "holes")), "{set}: {:?}", o.warn);
                assert!(o.info.iter().all(|t| !t.contains("jwl.")), "{:?}", o.info);
                let mut h = JewelStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        assert!(JewelStand::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = JewelStand::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(5.0) };
        for (set, key) in [(r#"{"base":50}"#, "jwl.warnBase"), (r#"{"kind":"wall","base":20}"#, "jwl.warnWall"), (r#"{"kind":"board","base":40}"#, "jwl.warnSmall"), (r#"{"kind":"board"}"#, "jwl.warnHole"), ("{}", "sw.warn.tool")] {
            let mut g = JewelStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
