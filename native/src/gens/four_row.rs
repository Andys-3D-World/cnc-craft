//! VIER IN EINER REIHE – Fenster zu den Rechnungen aus core/src/fourrow.rs (Gitter) und fourcube.rs (Stäbe, drei Richtungen)
use super::boxkit::hint;
use super::build3d::{dowel, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::fourcube::{self, cube, Cube};
use crate::fourrow::{game, preset, Game, Opts, SIGNS};
use crate::jsmath::{js_num, to_fixed};
use eframe::egui;
use serde_json::{json, Value};

/// die ersten vier sind dasselbe Spiel in anderer Größe
const KINDS: [&str; 5] = ["classic", "travel", "big", "five", "cube"];

pub struct FourRow {
    kind: String,
    pub o: Opts,
    /// Ø der Stäbe
    rod: f64,
    words: Words,
}
impl Default for FourRow {
    fn default() -> Self {
        FourRow { kind: "classic".into(), o: preset(), rod: 6.0, words: Words { bold: true, ..Words::new("") } }
    }
}
impl FourRow {
    /// Vorgaben je Vorlage: Schächte, Steine übereinander, Ø, Materialstärke
    fn start(&mut self) {
        let (cols, rows, d, t) = match self.kind.as_str() {
            "travel" => (6, 5, 18.0, 3.0),
            "big" => (7, 6, 48.0, 6.0),
            "five" => (9, 7, 26.0, 4.0),
            "cube" => (4, 4, 28.0, 6.0),
            _ => { let p = preset(); (p.cols, p.rows, p.d, p.t) }
        };
        (self.o.cols, self.o.rows, self.o.d, self.o.t) = (cols, rows, d, t);
    }
    fn cube(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Cube> {
        let mut m = cube(&fourcube::Opts { d: self.o.d, rod: self.rod, t: self.o.t, play: self.o.play, men: self.o.men, tool }).ok()?;
        if let Some((i, b)) = m.text {
            (m.pieces[i].marks, m.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Game> {
        let mut m = game(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            (m.pieces[i].marks, m.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
}

impl Generator for FourRow {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "fourRow"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_four_row"
    }
    fn title_key(&self) -> &'static str {
        "frw.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("frw.desc")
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
        take_enum(&s, "kind", &mut self.kind, &KINDS);
        self.start();
        take_num(&s, "rod", &mut self.rod, 3.0, 20.0);
        let o = &mut self.o;
        take_count(&s, "cols", &mut o.cols, 4, 10);
        take_count(&s, "rows", &mut o.rows, 4, 9);
        take_enum(&s, "signA", &mut o.signs[0], &SIGNS);
        take_enum(&s, "signB", &mut o.signs[1], &SIGNS);
        take_bool(&s, "men", &mut o.men);
        for (k, v, lo, hi) in [("d", &mut o.d, 14.0, 80.0), ("t", &mut o.t, 2.0, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "rod": self.rod, "cols": o.cols, "rows": o.rows, "signA": o.signs[0], "signB": o.signs[1], "men": o.men, "d": o.d, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "frw-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "frw.kind.");
        if self.kind != old {
            self.start();
        }
        let (o, solid) = (&mut self.o, self.kind == "cube");
        if solid {
            hint(ui, tx.t("frw.cubeHint"));
        } else {
            super::form::card(ui, tx, "grid");
            count(ui, tx.t("frw.cols"), &mut o.cols, 4, 10);
            count(ui, tx.t("frw.rows"), &mut o.rows, 4, 9);
        }
        super::form::card(ui, tx, "content");
        num(ui, tx.t("frw.d"), &mut o.d, 14.0, 80.0, 1.0, "mm");
        if solid {
            num(ui, tx.t("frw.rod"), &mut self.rod, 3.0, 20.0, 0.5, "mm");
        }
        check(ui, tx.t("gmb.men"), &mut o.men);
        if o.men && !solid {
            pick(ui, tx, "frw-a", tx.t("frw.signA"), &mut o.signs[0], &SIGNS, "frw.sign.");
            pick(ui, tx, "frw-b", tx.t("frw.signB"), &mut o.signs[1], &SIGNS, "frw.sign.");
            hint(ui, tx.t("gmb.menHint"));
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "frw", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t(if solid { "gen.fitHint" } else { "frw.tHint" }));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        if self.kind == "cube" {
            let m = self.cube(c, 0.0, &mut vec![]).unwrap_or_default();
            let mut v = view(&m.pieces);
            if let Some(v) = v.as_array_mut() {
                v.extend(m.rods.iter().flat_map(|p| dowel(p, self.rod, m.long)));
            }
            return Some((v, self.o.t));
        }
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        Some((view(&m.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        if self.kind == "cube" {
            let Some(m) = self.cube(c, tool, &mut warn) else {
                return Out { warn: vec![tx.tv("frw.warnMan", &[("d", f((self.rod + 1.0 + 2.0 * (1.2 * o.t).clamp(4.0, 6.0)).ceil()))])], ..Out::default() };
            };
            let l = laid(tx, &m.pieces, c.bed);
            warn.extend(bed_warnings(tx, &l));
            let n = l.parts.len().to_string();
            let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.tv("frw.rods", &[("n", m.rods.len().to_string()), ("d", js_num(self.rod)), ("l", f(m.long))])];
            if o.men {
                info.push(tx.tv("frw.cubeMen", &[("a", m.count[0].to_string()), ("b", m.count[1].to_string()), ("d", js_num(o.d))]));
            }
            info.extend([tx.t("frw.build.cube"), tx.t("frw.use.cube")]);
            return Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.tv("frw.warnSmall", &[("d", f((4.0 * o.t).max((3.0 + o.play) / 0.24).ceil()))])], ..Out::default() };
        };
        if o.men && o.signs[0] == o.signs[1] {
            warn.push(tx.t("frw.warnSame"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if o.men {
            info.push(tx.tv("frw.men", &[("a", m.count[0].to_string()), ("b", m.count[1].to_string()), ("d", js_num(o.d))]));
        } else {
            info.push(tx.tv("frw.noMen", &[("n", (o.cols * o.rows).to_string()), ("d", js_num(o.d)), ("t", js_num(o.t))]));
        }
        if self.kind == "five" {
            info.push(tx.t("frw.fiveHint"));
        }
        info.extend([tx.t("frw.build"), tx.t("frw.use")]);
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_game_can_be_cut() {
        let tx = Texts::new("de");
        for (i, (cols, rows)) in [(7, 6), (4, 4), (10, 9), (5, 7)].into_iter().enumerate() {
            let set = json!({ "cols": cols, "rows": rows, "d": 26 + 8 * i, "t": 3 + 2 * i, "signA": SIGNS[i], "signB": SIGNS[7 - i], "men": i != 3, "text": if i < 2 { "Emma" } else { "" } }).to_string();
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1600.0, 1600.0], mode, tool_d: tool };
            let mut g = FourRow::default();
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
            let mut h = FourRow::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }
    #[test]
    fn every_template_can_be_cut() {
        let tx = Texts::new("de");
        for (kind, parts) in [("classic", 0), ("travel", 0), ("big", 0), ("five", 0), ("cube", 66)] {
            for (mode, tool) in [("laser", None), ("mill", Some(2.0))] {
                let c = Ctx { tx: &tx, bed: [1600.0, 1600.0], mode, tool_d: tool };
                let mut g = FourRow::default();
                g.load(&format!(r#"{{"kind":"{kind}","text":"Emma"}}"#));
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{kind} {mode}: {:?}", o.warn);
                assert!(parts == 0 || o.parts.len() == parts, "{kind}: {}", o.parts.len());
                // die Stäbe werden gekauft und stehen nur im Bild
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + if kind == "cube" { 16 } else { 0 }, "{kind}");
                let mut h = FourRow::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1600.0], mode: "laser", tool_d: None };
        let mut g = FourRow::default();
        g.load(r#"{"kind":"cube","d":14}"#);
        assert_eq!(g.build(&c).warn, vec![tx.tv("frw.warnMan", &[("d", "19".into())])]);
        g.load(r#"{"kind":"cube","d":19}"#);
        assert!(g.build(&c).warn.is_empty());
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"d":14,"t":4}"#, "frw.warnSmall"), (r#"{"signB":"star"}"#, "frw.warnSame"), ("{}", "sw.warn.tool")] {
            let mut g = FourRow::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
        // der genannte kleinste Ø geht wirklich
        for t in [2.0, 3.0, 4.0, 6.0, 9.0] {
            let d = (4.0 * t as f64).max(3.15 / 0.24).ceil();
            assert!(game(&Opts { d, t, ..preset() }).is_ok() && game(&Opts { d: d - 1.0, t, ..preset() }).is_err(), "{t} {d}");
        }
    }
}
