//! KOPFHÖRERHALTER – Fenster zur Rechnung aus core/src/headstand.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::headstand::{least_base, stand, Opts, Stand, BODIES, KINDS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

pub struct HeadphoneStand {
    pub o: Opts,
    /// Höhe des Bretts an der Wand (`o.h` ist die des Ständers)
    board: f64,
    /// unter dem Tisch: von der Auflage bis zum Brett
    drop: f64,
    theme: String,
    words: Words,
}
impl Default for HeadphoneStand {
    fn default() -> Self {
        HeadphoneStand {
            o: Opts { kind: "stand".into(), body: "post".into(), h: 250.0, w: 150.0, rest: 100.0, band: 32.0, plates: 2, n: 1, pitch: 110.0, base: [150.0, 130.0], cable: true, tile: vec![], screw: 4.0, t: 5.0, play: 0.15, tool: 0.0 },
            board: 130.0,
            drop: 90.0,
            theme: "none".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl HeadphoneStand {
    fn wall(&self) -> bool {
        self.o.kind == "wall"
    }
    fn table(&self) -> bool {
        self.o.kind == "table"
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        let o = &self.o;
        let h = if self.wall() { self.board } else if self.table() { self.drop } else { o.h };
        let tile = if self.wall() || self.table() { vec![] } else { tiles(&self.theme).into_iter().next().unwrap_or_default() };
        let mut r = stand(&Opts { tool, h, tile, ..o.clone() }).ok()?;
        if self.table() {
            // das Brett sieht man nicht
            return Some(r);
        }
        let (i, b) = r.text;
        // an der Wand stehen die Motive neben dem Text, am Ständer ist eins ausgeschnitten
        let (marks, lines) = if self.wall() { self.words.banner(c.tx, b, &tiles(&self.theme), warn) } else { self.words.fit(c.tx, b, warn) };
        (r.pieces[i].marks, r.pieces[i].lines) = (marks, lines);
        Some(r)
    }
}

impl Generator for HeadphoneStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "headphoneStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_headphone_stand"
    }
    fn title_key(&self) -> &'static str {
        "hph.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("hph.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        take_num(&s, "board", &mut self.board, 80.0, 500.0);
        take_num(&s, "drop", &mut self.drop, 40.0, 250.0);
        let o = &mut self.o;
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        take_enum(&s, "body", &mut o.body, &BODIES);
        take_count(&s, "plates", &mut o.plates, 2, 4);
        take_count(&s, "n", &mut o.n, 1, 3);
        for (k, v, lo, hi) in [("h", &mut o.h, 120.0, 500.0), ("w", &mut o.w, 90.0, 500.0), ("rest", &mut o.rest, 50.0, 180.0), ("band", &mut o.band, 15.0, 80.0), ("pitch", &mut o.pitch, 60.0, 250.0), ("baseW", &mut o.base[0], 80.0, 400.0), ("screw", &mut o.screw, 0.0, 10.0), ("t", &mut o.t, 2.5, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_num(&s, "baseD", &mut o.base[1], 60.0, 400.0);
        take_bool(&s, "cable", &mut o.cable);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "body": o.body, "theme": self.theme, "h": o.h, "board": self.board, "drop": self.drop, "w": o.w, "rest": o.rest, "band": o.band, "plates": o.plates, "n": o.n, "pitch": o.pitch, "baseW": o.base[0], "baseD": o.base[1], "cable": o.cable, "screw": o.screw, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "hph-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "hph.kind.");
        let (wall, table) = (self.wall(), self.table());
        let o = &mut self.o;
        if !wall && !table {
            pick(ui, tx, "hph-body", tx.t("hph.body"), &mut o.body, &BODIES, "hph.body.");
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("hph.rest"), &mut o.rest, 50.0, 180.0, 1.0, "mm");
        hint(ui, tx.t("hph.restHint"));
        num(ui, tx.t("hph.band"), &mut o.band, 15.0, 80.0, 1.0, "mm");
        if wall {
            num(ui, tx.t("hph.boardW"), &mut o.w, 90.0, 500.0, 5.0, "mm");
            num(ui, tx.t("hph.boardH"), &mut self.board, 80.0, 500.0, 5.0, "mm");
        } else if table {
            num(ui, tx.t("hph.boardW"), &mut o.w, 90.0, 500.0, 5.0, "mm");
            num(ui, tx.t("hph.drop"), &mut self.drop, 40.0, 250.0, 5.0, "mm");
        } else {
            num(ui, tx.t("hph.h"), &mut o.h, 120.0, 500.0, 5.0, "mm");
            hint(ui, tx.t("hph.hHint"));
            num(ui, tx.t("hph.baseW"), &mut o.base[0], 80.0, 400.0, 5.0, "mm");
            num(ui, tx.t("hph.baseD"), &mut o.base[1], 60.0, 400.0, 5.0, "mm");
            super::form::card(ui, tx, "layout");
            count(ui, tx.t("hph.plates"), &mut o.plates, 2, 4);
            count(ui, tx.t("hph.n"), &mut o.n, 1, 3);
            if o.n > 1 {
                num(ui, tx.t("hph.pitch"), &mut o.pitch, 60.0, 250.0, 5.0, "mm");
            }
            check(ui, tx.t("hph.cable"), &mut o.cable);
        }
        if !table {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "hph", tx.t("ds.text"));
            pick(ui, tx, "hph-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
        }
        if wall || table {
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("crk.screw"), &mut self.o.screw, 0.0, 10.0, 0.5, "mm");
            hint(ui, tx.t(if table { "hph.tableHint" } else { "crk.loadHint" }));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 20.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        // unter dem Tisch schaut man eher von vorn, sonst verdeckt das Brett die Haken
        super::box3d::Cam { yaw: 0.55, elev: if self.table() { 0.12 } else { 0.3 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f, wall) = (&self.o, |v: f64| to_fixed(v, 0), self.wall() || self.table());
        let need = least_base(o);
        if !wall && (o.base[0] < need[0] || o.base[1] < need[1]) {
            return Out { warn: vec![tx.tv("hph.warnBase", &[("w", f(need[0].ceil())), ("d", f(need[1].ceil()))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t(if self.table() { "hph.warnTable" } else { "hph.warnSmall" })], ..Out::default() };
        };
        if !wall {
            if self.theme != "none" && m.motif == 0.0 {
                warn.push(tx.t("hph.warnMotif"));
            }
            if o.h < 190.0 {
                warn.push(tx.t("hph.warnLow"));
            }
            if o.base[0].min(m.size[1]) < 0.4 * o.h {
                warn.push(tx.tv("hph.warnTip", &[("v", f((0.4 * o.h).ceil()))]));
            }
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t(&format!("hph.build.{}", o.kind)), tx.t("hph.felt")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_headphone_stand_can_be_cut() {
        let tx = Texts::new("de");
        std::thread::scope(|s| {
            for (i, theme) in WREATH.iter().enumerate() {
                let tx = &tx;
                s.spawn(move || {
                    for kind in KINDS {
                        // ein Motiv passt in die breite Form und den Kopf
                        let body = if *theme == "none" { "post" } else { BODIES[1 + i % 2] };
                        let set = format!(r#"{{"kind":"{kind}","body":"{body}","theme":"{theme}","text":"{}","plates":{},"n":{},"cable":{},"baseW":160}}"#, if i % 2 == 0 { "Emma" } else { "" }, 2 + i % 2, 1 + i % 3, i % 3 != 0);
                        let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                        let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                        let mut g = HeadphoneStand::default();
                        g.load(&set);
                        let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                        super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                        let o = g.build(&c);
                        assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                        let mut h = HeadphoneStand::default();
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
            let mut g = HeadphoneStand::default();
            g.o.kind = kind.into();
            assert!(g.build(&c).warn.is_empty(), "{:?}", g.build(&c).warn);
        }
        for (set, key) in [(r#"{"baseD":60,"band":60}"#, "hph.warnBase"), (r#"{"band":15,"plates":4}"#, "hph.warnSmall"), (r#"{"kind":"wall","board":80}"#, "hph.warnSmall"), (r#"{"kind":"table","w":90}"#, "hph.warnTable"), (r#"{"theme":"love","rest":60}"#, "hph.warnMotif"), (r#"{"h":180}"#, "hph.warnLow"), (r#"{"h":400}"#, "hph.warnTip"), (r#"{"t":2.6}"#, "sw.warn.tool")] {
            let mut g = HeadphoneStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
