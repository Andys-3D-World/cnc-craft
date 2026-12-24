//! LAMPE – Fenster zur Rechnung aus core/src/lamp.rs
use super::boxkit::hint;
use super::build3d::{laid, view};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, one_sign, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::lamp::{lamp, Lamp, Opts};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 2] = ["table", "hang"];
const PATTERNS: [&str; 18] = [
    "none", "window", "love", "clover", "winter", "christmas", "spring", "easter", "summer", "sea", "autumn", "halloween", "birthday", "night", "forest", "circles", "honeycomb", "diamonds",
];

pub struct TableLamp {
    pub o: Opts,
    kind: String,
    pattern: String,
}
impl Default for TableLamp {
    fn default() -> Self {
        TableLamp {
            o: Opts { hang: false, sides: 6, w: 80.0, h: 200.0, t: 4.0, play: 0.15, shapes: vec![], window: false, size: 16.0, web: 4.0, hole: 40.0, vents: true, foot: 30.0, edge: 8.0, tool: 0.0 },
            kind: "table".into(),
            pattern: "night".into(),
        }
    }
}
impl TableLamp {
    fn made(&self, tool: f64) -> Option<Lamp> {
        let shapes = crate::boxpattern::theme(&self.pattern).map(|t| t.0.to_vec()).unwrap_or_default();
        lamp(&Opts { tool, hang: self.kind == "hang", window: self.pattern == "window", shapes, ..self.o.clone() }).ok()
    }
}

impl Generator for TableLamp {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "lamp"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_lamp"
    }
    fn title_key(&self) -> &'static str {
        "lmp.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lmp.desc")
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
        take_enum(&s, "pattern", &mut self.pattern, &PATTERNS);
        let o = &mut self.o;
        take_count(&s, "sides", &mut o.sides, 3, 8);
        for (k, v, lo, hi) in [("w", &mut o.w, 40.0, 400.0), ("h", &mut o.h, 60.0, 800.0), ("t", &mut o.t, 2.0, 12.0), ("play", &mut o.play, 0.0, 1.0), ("size", &mut o.size, 5.0, 100.0), ("web", &mut o.web, 1.0, 30.0),
            ("hole", &mut o.hole, 0.0, 200.0), ("foot", &mut o.foot, 0.0, 200.0), ("edge", &mut o.edge, 0.0, 60.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "vents", &mut o.vents);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": self.kind, "pattern": self.pattern, "sides": o.sides, "w": o.w, "h": o.h, "t": o.t, "play": o.play, "size": o.size, "web": o.web, "hole": o.hole, "foot": o.foot, "edge": o.edge, "vents": o.vents }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "layout");
        pick(ui, tx, "lmp-kind", tx.t("lmp.kind"), &mut self.kind, &KINDS, "lmp.kind.");
        let o = &mut self.o;
        count(ui, tx.t("lmp.sides"), &mut o.sides, 3, 8);
        super::form::card(ui, tx, "size");
        num(ui, tx.t("lmp.w"), &mut o.w, 40.0, 400.0, 1.0, "mm");
        num(ui, tx.t("part.height"), &mut o.h, 60.0, 800.0, 1.0, "mm");
        num(ui, tx.t(if self.kind == "hang" { "lmp.above" } else { "lmp.foot" }), &mut o.foot, 0.0, 200.0, 1.0, "mm");
        num(ui, tx.t("lmp.edge"), &mut o.edge, 0.0, 60.0, 1.0, "mm");
        super::form::card(ui, tx, "pattern");
        pick(ui, tx, "lmp-pattern", tx.t("box.pat"), &mut self.pattern, &PATTERNS, "box.pat.");
        if !["none", "window"].contains(&self.pattern.as_str()) {
            num(ui, tx.t("box.patSize"), &mut o.size, 5.0, 100.0, 1.0, "mm");
            num(ui, tx.t("box.patWeb"), &mut o.web, 1.0, 30.0, 0.5, "mm");
        }
        if self.pattern != "none" {
            hint(ui, tx.t("lmp.paperHint"));
        }
        super::form::card(ui, tx, "lamp");
        num(ui, tx.t("lmp.hole"), &mut o.hole, 0.0, 200.0, 0.5, "mm");
        check(ui, tx.t("lmp.vents"), &mut o.vents);
        hint(ui, tx.t("lmp.safe"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 2.0, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: if self.kind == "hang" { -0.15 } else { 0.35 }, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(m) = self.made(tool) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let l = laid(tx, &m.pieces, c.bed);
        let themed = !["none", "window"].contains(&self.pattern.as_str());
        if !m.hole_fits {
            warn.push(tx.tv("lmp.warnHole", &[("d", f((m.inner - 2.0 * (2.0 * o.t).max(8.0)).max(0.0)))]));
        }
        if self.pattern != "none" && m.holes == 0 {
            warn.push(tx.t("lmp.warnPattern"));
        } else if themed && o.web < one_sign::least(c.mode) - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(one_sign::least(c.mode), 1))]));
        }
        if self.kind == "table" && m.wide < o.h / 3.0 {
            warn.push(tx.tv("lmp.warnTip", &[("w", f(m.wide)), ("h", f(o.h))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("lmp.info", &[("n", n.clone()), ("w", f(m.wide)), ("h", f(o.h))])];
        if m.holes > 0 {
            info.push(tx.tv("lmp.paper", &[("n", o.sides.to_string()), ("w", f(m.paper[0])), ("h", f(m.paper[1]))]));
        }
        info.push(tx.t(if self.kind == "hang" { "lmp.buildHang" } else { "lmp.build" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("lmp.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_lamp_fits_together() {
        let tx = Texts::new("en");
        for kind in KINDS {
            for (i, pattern) in PATTERNS.iter().enumerate() {
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
                let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                let mut g = TableLamp::default();
                g.load(&format!(r#"{{"kind":"{kind}","pattern":"{pattern}","sides":{},"size":18}}"#, 3 + i % 6));
                let m = g.made(tool.unwrap_or(0.0)).unwrap();
                super::super::build3d::check_kit(&format!("{kind} {pattern} {mode}"), &m.pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!(o.parts.len(), 3 + i % 6 + 2, "{kind} {pattern}");
                assert!(!o.info.is_empty() && !o.warn.iter().any(|w| *w == tx.t("lmp.warnPattern")), "{kind} {pattern}: {:?}", o.warn);
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode: "laser", tool_d: None };
        assert!(TableLamp::default().build(&c).warn.is_empty(), "{:?}", TableLamp::default().build(&c).warn);
        for (set, key) in [(r#"{"hole":140}"#, "lmp.warnHole"), (r#"{"size":100,"w":50}"#, "lmp.warnPattern"), (r#"{"web":1}"#, "lmp.warnWeb"), (r#"{"h":700}"#, "lmp.warnTip")] {
            let mut g = TableLamp::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
