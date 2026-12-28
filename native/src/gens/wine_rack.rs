//! WEINREGAL – Fenster zur Rechnung aus core/src/winerack.rs
use super::boxkit::hint;
use super::build3d::{extra, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::flatkit::{area_of, circle};
use crate::jsmath::to_fixed;
use crate::kit::Place;
use crate::winerack::{rack, Opts, Rack, KINDS};
use eframe::egui;
use serde_json::{json, Value};

/// volle Flasche mit 0,75 l, etwa
const BOTTLE_KG: f64 = 1.3;

pub struct WineRack {
    pub o: Opts,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), cols: 3, rows: 3, hole: 90.0, web: 16.0, deep: 170.0, t: 6.0, comb: true, head: 45.0, side: 400.0, foot: 80.0, screw: 5.0, play: 0.15, tool: 0.0 };
    match kind {
        "grid" => Opts { hole: 95.0, deep: 220.0, ..o },
        "cross" => Opts { hole: 82.0, deep: 220.0, t: 9.0, ..o },
        "wall" => Opts { cols: 4, rows: 1, hole: 84.0, t: 9.0, ..o },
        _ => o,
    }
}
impl Default for WineRack {
    fn default() -> Self {
        WineRack { o: preset("holes"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl WineRack {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Rack> {
        // ohne Text kein leerer Streifen
        let head = if self.words.text.trim().is_empty() { 0.0 } else { self.o.head };
        let mut r = rack(&Opts { tool, head, ..self.o.clone() }).ok()?;
        if let Some(b) = r.text {
            (r.pieces[0].marks, r.pieces[0].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(r)
    }
}

impl Generator for WineRack {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "wineRack"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_wine_rack"
    }
    fn title_key(&self) -> &'static str {
        "wnr.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wnr.desc")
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
        take_count(&s, "cols", &mut o.cols, 1, 12);
        take_count(&s, "rows", &mut o.rows, 1, 12);
        for (k, v, lo, hi) in [("hole", &mut o.hole, 40.0, 200.0), ("web", &mut o.web, 4.0, 80.0), ("deep", &mut o.deep, 60.0, 400.0), ("t", &mut o.t, 3.0, 25.0), ("head", &mut o.head, 20.0, 200.0), ("side", &mut o.side, 100.0, 1200.0), ("foot", &mut o.foot, 40.0, 120.0), ("screw", &mut o.screw, 0.0, 10.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "comb", &mut o.comb);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "cols": o.cols, "rows": o.rows, "hole": o.hole, "web": o.web, "deep": o.deep, "t": o.t, "head": o.head, "side": o.side, "foot": o.foot, "screw": o.screw, "play": o.play, "comb": o.comb });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "wnr-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "wnr.kind.");
        if self.o.kind != old {
            let p = preset(&self.o.kind);
            // Löcher und Fächer haben beide Reihen: die Anzahl bleibt
            let rows = |k: &str| matches!(k, "holes" | "grid");
            self.o = if rows(&old) && rows(&p.kind) { Opts { cols: self.o.cols, rows: self.o.rows, ..p } } else { p };
        }
        let o = &mut self.o;
        let (holes, cross, wall) = (o.kind == "holes", o.kind == "cross", o.kind == "wall");
        super::form::card(ui, tx, "size");
        if cross {
            num(ui, tx.t("wnr.side"), &mut o.side, 100.0, 1200.0, 5.0, "mm");
        } else {
            count(ui, tx.t("wnr.cols"), &mut o.cols, 1, 12);
        }
        if !cross && !wall {
            count(ui, tx.t("wnr.rows"), &mut o.rows, 1, 12);
        }
        num(ui, tx.t(if cross { "wnr.dia" } else if holes || wall { "wnr.hole" } else { "wnr.cell" }), &mut o.hole, 40.0, 200.0, 1.0, "mm");
        hint(ui, tx.t("wnr.bottle"));
        if holes || wall {
            num(ui, tx.t("box.patWeb"), &mut o.web, 4.0, 80.0, 1.0, "mm");
        }
        if wall {
            num(ui, tx.t("wnr.foot"), &mut o.foot, 40.0, 120.0, 1.0, "mm");
            hint(ui, tx.t("wnr.footHint"));
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("crk.screw"), &mut o.screw, 0.0, 10.0, 0.5, "mm");
            hint(ui, tx.t("wnr.wallHint"));
        } else {
            num(ui, tx.t(if holes { "wnr.gap" } else { "fbk.d" }), &mut o.deep, 60.0, 400.0, 5.0, "mm");
        }
        if holes {
            check(ui, tx.t("wnr.comb"), &mut o.comb);
        }
        if holes || wall {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "wnr", tx.t("ds.text"));
            if !self.words.text.trim().is_empty() {
                num(ui, tx.t("wnr.head"), &mut self.o.head, 20.0, 200.0, 1.0, "mm");
            }
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 25.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("wnr.load"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.3, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        let list = v.as_array_mut()?;
        // Flaschen: Bauch, Schulter und Hals; im Kreuz liegen sie mit dem Boden nach vorn, an der Wand stehen sie
        let wall = self.o.kind == "wall";
        let r = if wall { self.o.hole / 2.0 - 4.0 } else { self.o.hole / 2.0 - 0.5 };
        for (i, q) in m.at.iter().enumerate() {
            let tint = if i % 3 == 1 { [92, 30, 44] } else { [44, 74, 54] };
            for (from, len, r) in [(0.0, 180.0, r), (180.0, 16.0, 0.7 * r), (196.0, 90.0, 0.37 * r)] {
                let at = if wall { Place::flat([q[0], q[1], m.stand + from]) } else { Place { o: [q[0], 4.0 + from, q[1]], u: [0.0, 0.0, 1.0], v: [1.0, 0.0, 0.0] } };
                list.extend(extra("wineBottle", &area_of(circle([0.0; 2], r)), &at, len, tint));
            }
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t(if matches!(o.kind.as_str(), "cross" | "wall") { "wnr.warnSmall" } else { "osg.warnCalc" })], ..Out::default() };
        };
        let f = |v: f64| to_fixed(v, 0);
        // tragende Stege: zwei Materialstärken
        if o.kind == "holes" && o.web < 2.0 * o.t - 1e-6 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(2.0 * o.t, 1))]));
        }
        if o.t < 5.0 && m.bottles > 4 {
            warn.push(tx.t("wnr.warnThin"));
        }
        if o.kind != "wall" && m.size[2] > 3.0 * m.size[1] {
            warn.push(tx.t("wnr.warnTip"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![
            tx.tv("wnr.info", &[("n", n.clone()), ("b", m.bottles.to_string()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2])), ("k", f((m.bottles as f64 * BOTTLE_KG).ceil()))]),
            tx.t(&format!("wnr.build.{}", o.kind)),
        ];
        if m.glasses > 0 {
            info.insert(1, tx.tv("wnr.glasses", &[("n", m.glasses.to_string())]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_rack_can_be_cut() {
        let tx = Texts::new("de");
        for (i, set) in [r#"{"text":"Vino"}"#, r#"{"cols":4,"rows":2,"comb":false}"#, r#"{"cols":2,"rows":3}"#, r#"{"kind":"grid"}"#, r#"{"kind":"grid","cols":4,"rows":3,"text":"Vino"}"#, r#"{"cols":1,"rows":2,"deep":180}"#, r#"{"kind":"cross"}"#, r#"{"kind":"cross","side":520,"t":12}"#, r#"{"kind":"wall","text":"Vino"}"#, r#"{"kind":"wall","cols":3}"#].iter().enumerate() {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(4.0)) };
            let c = Ctx { tx: &tx, bed: [2500.0, 1500.0], mode, tool_d: tool };
            let mut g = WineRack::default();
            g.load(set);
            let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
            super::super::build3d::check_kit(set, &m.pieces, g.o.t);
            assert_eq!(!m.pieces[0].marks.is_empty(), i == 0 || i == 8, "{set}");
            let o = g.build(&c);
            assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
            // jede Flasche sind drei runde Körper, nur in der 3D-Ansicht
            let n = g.panels3d(&c).unwrap().0.as_array().unwrap().len();
            assert_eq!(n, o.parts.len() + 3 * m.at.len(), "{set}");
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2500.0, 1500.0], mode: "mill", tool_d: Some(3.0) };
        assert!(WineRack::default().build(&c).warn.is_empty(), "{:?}", WineRack::default().build(&c).warn);
        for (set, key) in [(r#"{"web":8}"#, "lmp.warnWeb"), (r#"{"t":4}"#, "wnr.warnThin"), (r#"{"rows":8}"#, "wnr.warnTip"), (r#"{"t":3,"play":0,"web":10}"#, "wnr.warnThin"), (r#"{"kind":"cross","side":150}"#, "wnr.warnSmall"), (r#"{"kind":"wall","foot":120}"#, "wnr.warnSmall")] {
            let mut g = WineRack::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
