//! KNOBELSPIELE – Fenster zur Rechnung aus core/src/brain.rs
use super::boxkit::hint;
use super::build3d::{dowel, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::brain::{game, Game, Opts, KINDS};
use crate::jsmath::to_fixed;
use crate::kit::Place;
use eframe::egui;
use serde_json::{json, Value};

pub struct BrainGame {
    pub o: Opts,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    Opts { kind: kind.into(), size: if kind == "hanoi" { 80.0 } else { 150.0 }, rim: 13.0, tray: true, hint: true, discs: 6, rod: 8.0, t: 4.0, play: 0.4, tool: 0.0 }
}
impl Default for BrainGame {
    fn default() -> Self {
        BrainGame { o: preset("tangram"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl BrainGame {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Game> {
        let mut r = game(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = r.text {
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(r)
    }
}

impl Generator for BrainGame {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "brainGame"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_brain_game"
    }
    fn title_key(&self) -> &'static str {
        "brn.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("brn.desc")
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
        let o = &mut self.o;
        take_count(&s, "discs", &mut o.discs, 3, 9);
        for (k, v, lo, hi) in [("size", &mut o.size, 40.0, 600.0), ("rim", &mut o.rim, 8.0, 50.0), ("rod", &mut o.rod, 4.0, 25.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 2.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "tray", &mut o.tray);
        take_bool(&s, "hint", &mut o.hint);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "size": o.size, "rim": o.rim, "tray": o.tray, "hint": o.hint, "discs": o.discs, "rod": o.rod, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "brn-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "brn.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, ..preset(&self.o.kind) };
        }
        let tower = self.o.kind == "hanoi";
        let o = &mut self.o;
        if tower {
            count(ui, tx.t("brn.discs"), &mut o.discs, 3, 9);
        } else {
            check(ui, tx.t("brn.tray"), &mut o.tray);
            if o.tray {
                check(ui, tx.t("brn.hint"), &mut o.hint);
            }
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if tower { "brn.disc" } else { "brn.size" }), &mut o.size, 40.0, 600.0, 5.0, "mm");
        if tower {
            num(ui, tx.t("rod.d"), &mut o.rod, 4.0, 25.0, 0.5, "mm");
        } else if o.tray {
            num(ui, tx.t("brn.rim"), &mut o.rim, 8.0, 50.0, 1.0, "mm");
        }
        if tower || o.tray {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "brn", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if !tower {
            num(ui, tx.t("brn.play"), &mut self.o.play, 0.0, 2.0, 0.05, "mm");
            hint(ui, tx.t("brn.playHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.75, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        for q in &m.rods {
            // sie stehen auf der unteren Platte
            v.as_array_mut()?.extend(dowel(&Place::flat([q[0], q[1], self.o.t]), self.o.rod, m.rod_len));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let tower = o.kind == "hanoi";
        let Some(m) = self.made(c, tool, &mut warn) else {
            let key = if tower && tool > o.rod { "rod.warnTool" } else { "brn.warnSmall" };
            return Out { warn: vec![tx.t(key)], ..Out::default() };
        };
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if tower {
            info.push(tx.tv("rod.need", &[("n", m.rods.len().to_string()), ("d", to_fixed(o.rod, 1)), ("l", f(m.rod_len))]));
            // so viele Züge braucht es mindestens: 2 hoch n, weniger eins
            info.push(tx.tv("brn.moves", &[("n", o.discs.to_string()), ("m", ((1u32 << o.discs) - 1).to_string())]));
        }
        info.push(tx.t(&format!("brn.play.{}", o.kind)));
        info.push(tx.t(if tower { "brn.build.tower" } else if o.tray { "brn.build.tray" } else { "brn.build.loose" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_brain_game_can_be_cut() {
        let tx = Texts::new("de");
        for i in 0..6usize {
            for kind in KINDS {
                let k = 1.0 + 0.15 * i as f64;
                let set = json!({ "kind": kind, "size": preset(kind).size * k, "tray": i != 3, "hint": i % 2 == 0, "discs": 3 + i % 4, "t": 3 + i, "text": if i % 3 == 0 { "Emma" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = BrainGame::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                let mut h = BrainGame::default();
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
            let mut g = BrainGame::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.is_empty(), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"kind":"pentomino","size":60}"#, "brn.warnSmall"), (r#"{"kind":"hanoi","rod":5}"#, "rod.warnTool"), (r#"{"kind":"hanoi","size":50,"discs":9}"#, "brn.warnSmall")] {
            let mut g = BrainGame::default();
            g.load(set);
            assert_eq!(g.build(&c).warn, vec![tx.t(key)], "{set}");
        }
    }
}
