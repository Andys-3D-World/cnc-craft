//! SPARDOSE – Fenster zu den Rechnungen aus core/src/moneybox.rs und moneysplit.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::flatkit::{moved, span};
use crate::jsmath::to_fixed;
use crate::moneybox::{bank, Bank, Opts, DOORS, WINDOWS};
use crate::moneysplit::{self, split};
use eframe::egui;
use serde_json::{json, Value};

/// `split` = Kiste mit Fächern (moneysplit.rs), alles andere aus moneybox.rs
const BODIES: [&str; crate::contours::ALL.len() + 4] = crate::contours::join(&["box", "split", "pig", "house", "heart", "round", "frame"], &["pig", "house", "heart"]);

pub struct MoneyBox {
    pub o: Opts,
    /// Kiste mit Fächern: Anzahl, Namen mit Komma, Namen zeigen
    n: usize,
    names: String,
    labels: bool,
    theme: String,
    words: Words,
}
impl Default for MoneyBox {
    fn default() -> Self {
        MoneyBox {
            o: Opts { body: "pig".into(), w: 170.0, h: 150.0, d: 100.0, deep: 24.0, rim: 10.0, foot: 24.0, slot: [32.0, 4.0], window: "shape".into(), pane: 2.0, door: "plug".into(), hole: 35.0, t: 4.0, finger: 14.0, play: 0.1, tool: 0.0 },
            n: 3,
            names: String::new(),
            labels: true,
            theme: "clover".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl MoneyBox {
    fn boxed(&self) -> bool {
        self.o.body == "box" || self.parted()
    }
    fn parted(&self) -> bool {
        self.o.body == "split"
    }
    /// Kiste mit Fächern: jedes Fach mit seinem Namen, alle in derselben Größe
    fn split_made(&self, c: &Ctx, o: &Opts, warn: &mut Vec<String>) -> Option<Bank> {
        let cut = |s: &str| -> Vec<String> { s.split(super::COMMAS).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect() };
        let own = cut(&self.names);
        let names = if own.is_empty() { cut(&c.tx.t("mny.goals")) } else { own };
        let mut m = split(o, self.n).ok()?;
        if !self.labels {
            return Some(m.bank);
        }
        let list: Vec<_> = names.iter().zip(&m.texts).map(|(s, b)| (self.words.area(c.tx, s, warn), b)).filter(|(a, _)| !a.is_empty()).map(|(a, b)| (span(&a), a, b)).collect();
        let k = list.iter().map(|(s, _, b)| ((b[2] - b[0]) / (s[2] - s[0])).min((b[3] - b[1]) / (s[3] - s[1]))).fold(f64::MAX, f64::min);
        let i = m.bank.text.0;
        for (s, a, b) in &list {
            let a: Vec<Vec<Vec<[f64; 2]>>> = a.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect()).collect();
            m.bank.pieces[i].marks.extend(moved(&a, [(b[0] + b[2] - (s[0] + s[2]) * k) / 2.0, (b[1] + b[3] - (s[1] + s[3]) * k) / 2.0]));
        }
        Some(m.bank)
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Bank> {
        let o = &self.o;
        // Zinken passend zur Größe; eine Kiste ohne Text und Motive braucht unten keinen Streifen
        let finger = (0.12 * o.w.min(o.d).min(o.h)).max(2.5 * o.t).min(25.0);
        if self.parted() {
            return self.split_made(c, &Opts { tool, finger, foot: if self.labels { o.foot } else { 0.0 }, ..o.clone() }, warn);
        }
        let bare = self.boxed() && self.words.text.trim().is_empty() && self.theme == "none";
        let mut r = bank(&Opts { tool, finger, foot: if bare { 0.0 } else { o.foot }, ..o.clone() }).ok()?;
        if !bare {
            let (i, b) = r.text;
            let (marks, lines) = self.words.banner(c.tx, b, &tiles(&self.theme), warn);
            r.pieces[i].marks.extend(marks);
            r.pieces[i].lines.extend(lines);
        }
        Some(r)
    }
}

impl Generator for MoneyBox {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "moneyBox"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_money_box"
    }
    fn title_key(&self) -> &'static str {
        "mny.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("mny.desc")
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
        take_count(&s, "n", &mut self.n, 2, 6);
        take_text(&s, "names", &mut self.names, 200);
        take_bool(&s, "labels", &mut self.labels);
        let o = &mut self.o;
        take_enum(&s, "body", &mut o.body, &BODIES);
        take_enum(&s, "window", &mut o.window, &WINDOWS);
        take_enum(&s, "door", &mut o.door, &DOORS);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 500.0), ("h", &mut o.h, 60.0, 500.0), ("d", &mut o.d, 40.0, 400.0), ("deep", &mut o.deep, 4.0, 150.0), ("rim", &mut o.rim, 5.0, 60.0), ("foot", &mut o.foot, 14.0, 100.0), ("pane", &mut o.pane, 0.5, 10.0), ("hole", &mut o.hole, 15.0, 100.0), ("t", &mut o.t, 2.0, 18.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_num(&s, "slotL", &mut o.slot[0], 15.0, 200.0);
        take_num(&s, "slotW", &mut o.slot[1], 1.5, 20.0);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "n": self.n, "names": self.names, "labels": self.labels, "body": o.body, "window": o.window, "door": o.door, "theme": self.theme, "w": o.w, "h": o.h, "d": o.d, "deep": o.deep, "rim": o.rim, "foot": o.foot, "pane": o.pane, "hole": o.hole, "t": o.t, "play": o.play, "slotL": o.slot[0], "slotW": o.slot[1] });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let (boxed, parted) = (self.boxed(), self.parted());
        let o = &mut self.o;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "mny-body", tx.t("mny.body"), &mut o.body, &BODIES, "mny.body.");
        pick(ui, tx, "mny-win", tx.t("mny.win"), &mut o.window, &WINDOWS, "mny.win.");
        if o.window != "none" {
            num(ui, tx.t("mny.pane"), &mut o.pane, 0.5, 10.0, 0.5, "mm");
        }
        if parted {
            super::form::card(ui, tx, "cells");
            count(ui, tx.t("mny.n"), &mut self.n, 2, 6);
            check(ui, tx.t("mny.labels"), &mut self.labels);
            if self.labels {
                super::text(ui, tx.t("mny.names"), &mut self.names, 200);
                hint(ui, tx.t("mny.namesHint"));
                self.words.font_fields(ui, tx, "mny");
            }
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 60.0, 500.0, 5.0, "mm");
        num(ui, tx.t("part.height"), &mut o.h, 60.0, 500.0, 5.0, "mm");
        if boxed {
            num(ui, tx.t("mny.d"), &mut o.d, 40.0, 400.0, 5.0, "mm");
        } else {
            num(ui, tx.t("mny.deep"), &mut o.deep, 4.0, 150.0, 1.0, "mm");
        }
        num(ui, tx.t("mny.rim"), &mut o.rim, 5.0, 60.0, 1.0, "mm");
        num(ui, tx.t(if boxed { "mny.strip" } else { "mny.foot" }), &mut o.foot, 14.0, 100.0, 1.0, "mm");
        super::form::card(ui, tx, "openings");
        num(ui, tx.t("mny.slotL"), &mut o.slot[0], 15.0, 200.0, 1.0, "mm");
        num(ui, tx.t("mny.slotW"), &mut o.slot[1], 1.5, 20.0, 0.5, "mm");
        hint(ui, tx.t("mny.coinHint"));
        pick(ui, tx, "mny-door", tx.t("mny.door"), &mut o.door, &DOORS, "mny.door.");
        if o.door != "none" {
            num(ui, tx.t("mny.hole"), &mut o.hole, 15.0, 100.0, 1.0, "mm");
        }
        hint(ui, tx.t(&format!("mny.doorHint.{}", o.door)));
        if !parted {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "mny", tx.t("ds.text"));
            pick(ui, tx, "mny-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 18.0, 0.1, "mm");
        if boxed {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
        hint(ui, tx.t("mny.small"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.55, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let mut v = view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces);
        // die Scheibe ist durchsichtig und hat ihre eigene Dicke
        for p in v.as_array_mut().into_iter().flatten().filter(|p| p["name"] == "moneyPane") {
            (p["t"], p["tint"], p["clear"]) = (json!(self.o.pane), json!([0xb4, 0xd2, 0xe0]), json!(true));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f, boxed) = (&self.o, |v: f64| to_fixed(v, 0), self.boxed());
        // an den Ecken der Kiste sitzen die Zinken, dazwischen muss Platz für Schlitz und Loch bleiben
        let parted = self.parted();
        if parted && o.w < moneysplit::least(o, self.n) - 1e-6 {
            return Out { warn: vec![tx.tv("mny.warnSplit", &[("n", self.n.to_string()), ("w", f(moneysplit::least(o, self.n).ceil()))])], ..Out::default() };
        }
        let tight = boxed && !parted && (o.w < o.slot[0] + 6.0 * o.t || o.d < o.slot[1] + 8.0 * o.t || o.door != "none" && (o.w < o.hole + 6.0 * o.t || o.h < o.hole + 6.0 * o.t));
        let made = if tight { None } else { self.made(c, tool, &mut warn) };
        let Some(m) = made else {
            return Out { warn: vec![tx.t("mny.warnSmall")], ..Out::default() };
        };
        if o.slot[0] < 27.0 || m.slot < 2.9 {
            warn.push(tx.t("mny.warnCoin"));
        }
        if o.door != "none" && o.hole < o.slot[0] {
            warn.push(tx.tv("mny.warnHole", &[("v", f(o.slot[0].ceil()))]));
        }
        if !boxed && m.size[1] < 0.2 * m.size[2] {
            warn.push(tx.tv("mny.warnTip", &[("d", f(m.size[1])), ("v", f((0.2 * m.size[2]).ceil()))]));
        }
        if boxed && tool > o.slot[1] + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.slot[1], 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if !boxed {
            info.push(tx.tv("mny.layers", &[("k", m.layers.to_string()), ("s", to_fixed(m.slot, 1))]));
        }
        if o.window != "none" {
            info.push(tx.tv("mny.paneInfo", &[("t", to_fixed(o.pane, 1))]));
        }
        if parted {
            let cell = (o.w - (self.n + 1) as f64 * o.t) / self.n as f64;
            info.push(tx.tv("mny.infoSplit", &[("n", self.n.to_string()), ("w", f(cell.floor()))]));
        }
        info.push(tx.t(if parted { "mny.build.split" } else if boxed { "mny.build.box" } else { "mny.build.layers" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_box_with_compartments() {
        let tx = Texts::new("de");
        for n in 2..=6 {
            for (mode, tool) in [("laser", None), ("mill", Some(3.0))] {
                let c = Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: tool };
                let mut g = MoneyBox::default();
                g.load(&format!(r#"{{"body":"split","n":{n},"names":"{}","door":"{}"}}"#, if n % 2 == 0 { "A, B, C, D, E, F" } else { "" }, DOORS[n % 3]));
                g.o.w = moneysplit::least(&g.o, n).ceil() + 8.0;
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                super::super::build3d::check_kit(&format!("split {n}"), &m.pieces.iter().filter(|p| p.name != "moneyPane").cloned().collect::<Vec<_>>(), g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{n}: {:?}", o.warn);
                // sechs Wände, dazwischen n − 1, n Scheiben, mit Schrauben n Deckel
                assert_eq!(o.parts.len(), 6 + n - 1 + n + if g.o.door == "cover" { n } else { 0 });
                assert!(!m.pieces[m.text.0].marks.is_empty());
                let mut h = MoneyBox::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
                g.o.w = moneysplit::least(&g.o, n).ceil();
                assert!(g.made(&c, 0.0, &mut vec![]).is_some(), "{n}");
                g.o.w -= 3.0;
                let start: String = tx.t("mny.warnSplit").chars().take_while(|c| *c != '{').collect();
                assert!(g.build(&c).warn[0].starts_with(&start), "{:?}", g.build(&c).warn);
            }
        }
    }
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_money_box_can_be_cut() {
        let tx = Texts::new("de");
        // dieselbe Liste wie in der Rechnung, nur die Kiste mit Fächern kommt dazu
        assert_eq!(BODIES.into_iter().filter(|b| *b != "split").collect::<Vec<_>>(), crate::moneybox::BODIES);
        let list: Vec<(usize, &str)> = BODIES.into_iter().filter(|b| *b != "split").enumerate().collect();
        std::thread::scope(|s| {
            for part in list.chunks(6) {
                let tx = &tx;
                s.spawn(move || for &(i, body) in part {
                    for (k, window) in WINDOWS.iter().enumerate() {
                        // die ersten sechs mit jedem Fenster, die übrigen mit jedem siebten
                        if i >= 6 && k > 0 && (i + k) % 7 > 0 {
                            continue;
                        }
                        let set = format!(r#"{{"body":"{body}","window":"{window}","door":"{}","theme":"{}","text":"{}","pane":4}}"#, DOORS[(i + k) % 3], WREATH[(3 * i + k) % WREATH.len()], ["", "Urlaub", "Für später"][k % 3]);
                        let (mode, tool) = if (i + k) % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                        let c = Ctx { tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                        let mut g = MoneyBox::default();
                        g.load(&set);
                        let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                        super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                        let o = g.build(&c);
                        assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                        // so viele Platten in der 3D-Ansicht wie auf dem Bett, und nur die Scheibe ist durchsichtig
                        let v = g.panels3d(&c).unwrap().0;
                        let clear = v.as_array().unwrap().iter().filter(|p| p["clear"] == true).count();
                        assert_eq!((v.as_array().unwrap().len(), clear), (o.parts.len(), (*window != "none") as usize), "{set}");
                        let mut h = MoneyBox::default();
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
        assert!(MoneyBox::default().build(&c).warn.is_empty(), "{:?}", MoneyBox::default().build(&c).warn);
        for (set, key) in [(r#"{"w":60}"#, "mny.warnSmall"), (r#"{"body":"box","d":40,"t":6}"#, "mny.warnSmall"), (r#"{"slotL":25}"#, "mny.warnCoin"), (r#"{"slotL":40}"#, "mny.warnHole"), (r#"{"deep":4,"h":220}"#, "mny.warnTip"), (r#"{"body":"box","slotW":2.9}"#, "sw.warn.tool")] {
            let mut g = MoneyBox::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
