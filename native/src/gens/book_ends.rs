//! BUCHSTÜTZEN – Fenster zur Rechnung aus core/src/bookend.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::bed_warnings;
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::bookend::{ends, Ends, Opts, RIBS};
use crate::boxpattern::{theme, tile};
use crate::jsmath::to_fixed;
use crate::motifs::TOPS;
use eframe::egui;
use serde_json::{json, Value};

const PLATES: [&str; 3] = ["motif", "text", "plain"];

pub struct BookEnds {
    pub o: Opts,
    plate: String,
    theme: String,
    ribs: bool,
    words: Words,
}
impl Default for BookEnds {
    fn default() -> Self {
        BookEnds {
            o: Opts { d: 140.0, h: 180.0, under: 110.0, out: 60.0, t: 5.0, top: "arch".into(), rib: "round".into(), in_rib: vec![], in_plate: vec![], pair: true, play: 0.15, tool: 0.0 },
            plate: "motif".into(),
            theme: "forest".into(),
            ribs: false,
            words: Words { bold: true, ..Words::new("A; Z") },
        }
    }
}
impl BookEnds {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Ends> {
        let form = |i: usize| theme(&self.theme).and_then(|t| tile(t.0[i % t.0.len()])).unwrap_or_default();
        let mut s = ends(&Opts { tool, in_plate: if self.plate == "motif" { form(0) } else { vec![] }, in_rib: if self.ribs { form(1) } else { vec![] }, ..self.o.clone() }).ok()?;
        if self.plate == "text" {
            // links der erste, rechts der zweite Text; nur einer: auf beiden derselbe
            let list: Vec<&str> = self.words.text.split([';', ',']).map(str::trim).filter(|q| !q.is_empty()).collect();
            for (k, i) in (2..s.pieces.len()).enumerate().filter(|_| !list.is_empty()) {
                let w = Words { text: list[k.min(list.len() - 1)].into(), ..self.words.clone() };
                (s.pieces[i].marks, s.pieces[i].lines) = w.fit(c.tx, s.text, warn);
            }
        }
        Some(s)
    }
}

impl Generator for BookEnds {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "bookEnds"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_book_ends"
    }
    fn title_key(&self) -> &'static str {
        "bke.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("bke.desc")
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
        take_enum(&s, "plate", &mut self.plate, &PLATES);
        take_enum(&s, "theme", &mut self.theme, &WREATH[1..]);
        take_bool(&s, "ribs", &mut self.ribs);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_enum(&s, "rib", &mut o.rib, &RIBS);
        for (k, v, lo, hi) in [("d", &mut o.d, 60.0, 400.0), ("h", &mut o.h, 60.0, 500.0), ("under", &mut o.under, 30.0, 400.0), ("out", &mut o.out, 20.0, 300.0), ("t", &mut o.t, 2.0, 25.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "pair", &mut o.pair);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "plate": self.plate, "theme": self.theme, "ribs": self.ribs, "top": o.top, "rib": o.rib, "d": o.d, "h": o.h, "under": o.under, "out": o.out, "t": o.t, "play": o.play, "pair": o.pair });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "bke-top", tx.t("grw.top"), &mut o.top, &TOPS, "tlt.top.");
        pick(ui, tx, "bke-rib", tx.t("bke.rib"), &mut o.rib, &RIBS, "bke.rib.");
        check(ui, tx.t("bke.pair"), &mut o.pair);
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.height"), &mut o.h, 60.0, 500.0, 5.0, "mm");
        num(ui, tx.t("bke.d"), &mut o.d, 60.0, 400.0, 5.0, "mm");
        num(ui, tx.t("bke.under"), &mut o.under, 30.0, 400.0, 5.0, "mm");
        num(ui, tx.t("bke.out"), &mut o.out, 20.0, 300.0, 5.0, "mm");
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "bke-plate", tx.t("bke.plate"), &mut self.plate, &PLATES, "bke.plate.");
        check(ui, tx.t("bke.ribs"), &mut self.ribs);
        if self.ribs || self.plate == "motif" {
            pick(ui, tx, "bke-theme", tx.t("cst.theme"), &mut self.theme, &WREATH[1..], "box.pat.");
        }
        if self.plate == "text" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "bke", tx.t("ds.text"));
            hint(ui, tx.t("bke.textHint"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 25.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: -0.6, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        // zwischen den Rippen muss etwas frei bleiben, eine Rippe braucht Platz für ihren Zapfen
        let need = 2.0 * (1.5 * o.t).max(8.0) + 7.0 * o.t;
        if o.d < need || o.h < 10.0 * o.t || o.out < 4.0 * o.t {
            return Out { warn: vec![tx.tv("bke.warnSmall", &[("d", to_fixed(need, 0)), ("h", to_fixed(10.0 * o.t, 0)), ("o", to_fixed(4.0 * o.t, 0))])], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let f = |v: f64| to_fixed(v, 0);
        if self.ribs && m.motifs[0] == 0.0 || self.plate == "motif" && m.motifs[1] == 0.0 {
            warn.push(tx.t("bke.warnMotif"));
        }
        if o.under < 0.4 * o.h {
            warn.push(tx.tv("bke.warnUnder", &[("v", f(0.4 * o.h))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("bke.info", &[("n", n.clone()), ("d", f(o.d)), ("h", f(o.h + o.t))]), tx.t("bke.build")];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_pair_can_be_cut() {
        let tx = Texts::new("de");
        for (i, theme) in WREATH[1..].iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
            let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
            let mut g = BookEnds::default();
            let set = format!(r#"{{"theme":"{theme}","plate":"{}","ribs":{},"top":"{}","rib":"{}","out":90,"pair":{}}}"#, PLATES[i % 3], i % 2 == 0, TOPS[i / 3 % 3], RIBS[1 + i % 2], i % 5 != 4);
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            assert_eq!(o.parts.len(), if i % 5 != 4 { 8 } else { 4 }, "{set}");
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
        }
        // zwei Texte: links der erste, rechts der zweite
        let mut g = BookEnds::default();
        g.load(r#"{"plate":"text","text":"A; Z"}"#);
        let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        let m = g.made(&c, 0.0, &mut vec![]).unwrap();
        assert!(!m.pieces[2].marks.is_empty() && !m.pieces[3].marks.is_empty() && m.pieces[2].marks != m.pieces[3].marks);
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(3.0) };
        assert!(BookEnds::default().build(&c).warn.is_empty(), "{:?}", BookEnds::default().build(&c).warn);
        for (set, key) in [(r#"{"d":60,"t":10}"#, "bke.warnSmall"), (r#"{"under":40}"#, "bke.warnUnder"), (r#"{"ribs":true,"rib":"curve","out":25}"#, "bke.warnMotif"), (r#"{"t":2.5}"#, "sw.warn.tool")] {
            let mut g = BookEnds::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
