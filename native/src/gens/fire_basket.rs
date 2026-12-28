//! FEUERKORB – Fenster zur Rechnung aus core/src/firebasket.rs
use super::boxkit::hint;
use super::build3d::{laid, view};
use super::one_sign::least;
use super::platelist::bed_warnings;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::firebasket::{basket, flame, preset, Basket, Opts, KINDS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const PATTERNS: [&str; 18] = ["flames", "none", "love", "clover", "winter", "christmas", "spring", "easter", "summer", "sea", "autumn", "halloween", "birthday", "night", "forest", "circles", "honeycomb", "diamonds"];

pub struct FireBasket {
    pub o: Opts,
    pattern: String,
}
impl Default for FireBasket {
    fn default() -> Self {
        FireBasket {
            o: preset("square"),
            pattern: "flames".into(),
        }
    }
}
impl FireBasket {
    fn made(&self, tool: f64) -> Option<Basket> {
        let shapes = if self.pattern == "flames" { vec![flame()] } else { theme(&self.pattern).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default() };
        basket(&Opts { tool, shapes, ..self.o.clone() }).ok()
    }
}

impl Generator for FireBasket {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        super::look::Look::metal()
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "fireBasket"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_fire_basket"
    }
    fn title_key(&self) -> &'static str {
        "fbk.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("fbk.desc")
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
        take_enum(&s, "pattern", &mut self.pattern, &PATTERNS);
        let o = &mut self.o;
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 1500.0), ("d", &mut o.d, 60.0, 1500.0), ("h", &mut o.h, 100.0, 1000.0), ("t", &mut o.t, 1.0, 12.0), ("play", &mut o.play, 0.0, 2.0), ("over", &mut o.over, 5.0, 120.0),
            ("foot", &mut o.foot, 10.0, 400.0), ("air", &mut o.air, 3.0, 40.0), ("bar", &mut o.bar, 4.0, 60.0), ("grid", &mut o.grid, 3.0, 30.0), ("size", &mut o.size, 10.0, 300.0), ("web", &mut o.web, 3.0, 80.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "grips", &mut o.grips);
        take_bool(&s, "big", &mut o.big);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "kind": o.kind, "pattern": self.pattern, "w": o.w, "d": o.d, "h": o.h, "t": o.t, "play": o.play, "over": o.over, "foot": o.foot, "air": o.air, "bar": o.bar, "grid": o.grid, "size": o.size, "web": o.web, "grips": o.grips, "big": o.big }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.o.kind.clone();
        pick(ui, tx, "fbk-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "fbk.kind.");
        if self.o.kind != old {
            self.o = Opts { big: self.o.big, ..preset(&self.o.kind) };
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "size");
        num(ui, tx.t("fbk.w"), &mut o.w, 60.0, 1500.0, 5.0, "mm");
        if o.kind != "hex" {
            num(ui, tx.t("fbk.d"), &mut o.d, 60.0, 1500.0, 5.0, "mm");
        }
        num(ui, tx.t("part.height"), &mut o.h, 100.0, 1000.0, 5.0, "mm");
        num(ui, tx.t("fbk.foot"), &mut o.foot, 10.0, 400.0, 5.0, "mm");
        num(ui, tx.t("fbk.over"), &mut o.over, 5.0, 120.0, 1.0, "mm");
        if o.kind != "stove" {
            check(ui, tx.t("fbk.grips"), &mut o.grips);
        }
        super::form::card(ui, tx, "pattern");
        super::choose(ui, "fbk-pattern", tx.t("box.pat"), &mut self.pattern, &PATTERNS.iter().map(|p| (p.to_string(), tx.t(&if *p == "flames" { "fbk.flames".to_string() } else { format!("box.pat.{p}") }))).collect::<Vec<_>>());
        if self.pattern != "none" {
            check(ui, tx.t("fbk.big"), &mut o.big);
            if !o.big {
                num(ui, tx.t("box.patSize"), &mut o.size, 10.0, 300.0, 1.0, "mm");
                num(ui, tx.t("box.patWeb"), &mut o.web, 3.0, 80.0, 1.0, "mm");
            }
        }
        super::form::card(ui, tx, "grate");
        num(ui, tx.t("fbk.air"), &mut o.air, 3.0, 40.0, 1.0, "mm");
        num(ui, tx.t("fbk.bar"), &mut o.bar, 4.0, 60.0, 1.0, "mm");
        if o.kind == "grill" {
            num(ui, tx.t("fbk.grid"), &mut o.grid, 3.0, 30.0, 1.0, "mm");
            hint(ui, tx.t("fbk.food"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 1.0, 12.0, 0.5, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 2.0, 0.1, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("fbk.safe"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.45, elev: 0.45, ..Default::default() }
    }
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(m) = self.made(tool) else {
            return Out { warn: vec![tx.t("fbk.warnSmall")], ..Out::default() };
        };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        if self.pattern != "none" && m.holes == 0 {
            warn.push(tx.t("lmp.warnPattern"));
        } else if self.pattern != "none" && !o.big && o.web < least(c.mode).max(2.0 * o.t) - 1e-9 {
            warn.push(tx.tv("lmp.warnWeb", &[("v", to_fixed(least(c.mode).max(2.0 * o.t), 1))]));
        }
        if o.t < 2.0 {
            warn.push(tx.t("fbk.warnThin"));
        }
        if c.mode != "plasma" {
            warn.push(tx.t("fbk.warnWood"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        // Stahl wiegt 7,85 g je cm³
        let info = vec![tx.tv("fbk.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("kg", to_fixed(m.sheet * o.t * 7.85e-6, 1))]), tx.t(&if o.kind == "square" { "fbk.build".to_string() } else { format!("fbk.build.{}", o.kind) })];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("fbk.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_basket_can_be_cut() {
        let tx = Texts::new("de");
        for (i, pattern) in PATTERNS.iter().enumerate() {
            for big in [false, true] {
                let c = Ctx { tx: &tx, bed: [1250.0, 1250.0], mode: "plasma", tool_d: None };
                let mut g = FireBasket::default();
                g.load(&format!(r#"{{"pattern":"{pattern}","big":{big},"grips":{},"w":{}}}"#, i % 2 == 0, 250 + 20 * i));
                let m = g.made(0.0).unwrap();
                let name = format!("{pattern} {big}");
                super::super::build3d::check_kit(&name, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (5, 0), "{name}: {:?}", o.warn);
            }
        }
    }
    #[test]
    fn every_template_can_be_cut() {
        let tx = Texts::new("de");
        for (kind, n) in [("square", 5), ("hex", 7), ("stove", 5), ("grill", 6)] {
            for (mode, tool) in [("plasma", 0.0), ("laser", 0.0)] {
                let c = Ctx { tx: &tx, bed: [1250.0, 1250.0], mode, tool_d: None };
                let mut g = FireBasket::default();
                g.load(&format!(r#"{{"kind":"{kind}"}}"#));
                super::super::build3d::check_kit(kind, &g.made(tool).unwrap().pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (n, (mode != "plasma") as usize), "{kind}: {:?}", o.warn);
                let mut h = FireBasket::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        for (set, mode, key) in [(r#"{"size":300}"#, "plasma", "lmp.warnPattern"), (r#"{"web":4}"#, "plasma", "lmp.warnWeb"), (r#"{"t":1.5}"#, "plasma", "fbk.warnThin"), (r#"{"kind":"grill","h":100,"foot":40,"t":6}"#, "plasma", "fbk.warnSmall"), ("{}", "laser", "fbk.warnWood")] {
            let c = Ctx { tx: &tx, bed: [1250.0, 1250.0], mode, tool_d: None };
            let mut g = FireBasket::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
