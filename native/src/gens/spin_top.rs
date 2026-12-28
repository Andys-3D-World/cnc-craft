//! KREISEL – Fenster zur Rechnung aus core/src/spintop.rs
use super::boxkit::hint;
use super::build3d::{dowel, laid, view};
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::{js_num, to_fixed};
use crate::kit::Place;
use crate::spintop::{preset, tops, Opts, FORMS, PATTERNS, STEMS};
use eframe::egui;
use serde_json::{json, Value};

/// alle Muster und die leere Scheibe zum Bemalen
fn designs() -> Vec<&'static str> {
    PATTERNS.iter().copied().chain(["none"]).collect()
}
pub struct SpinTop {
    pub o: Opts,
}
impl Default for SpinTop {
    fn default() -> Self {
        SpinTop { o: preset() }
    }
}

impl Generator for SpinTop {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "spinTop"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_spin_top"
    }
    fn title_key(&self) -> &'static str {
        "spt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("spt.desc")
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
        take_enum(&s, "pattern", &mut o.pattern, &designs());
        take_enum(&s, "stem", &mut o.stem, &STEMS);
        take_enum(&s, "form", &mut o.form, &FORMS);
        take_count(&s, "n", &mut o.n, 1, 12);
        take_bool(&s, "wave", &mut o.wave);
        for (k, v, lo, hi) in [("d", &mut o.d, 40.0, 150.0), ("rod", &mut o.rod, 3.0, 12.0), ("t", &mut o.t, 2.0, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "pattern": o.pattern, "stem": o.stem, "form": o.form, "n": o.n, "wave": o.wave, "d": o.d, "rod": o.rod, "t": o.t, "play": o.play }).to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "pattern");
        pick(ui, tx, "spt-pattern", tx.t(if o.n > 1 { "spt.first" } else { "spt.pattern" }), &mut o.pattern, &designs(), "spt.pat.");
        count(ui, tx.t("spt.n"), &mut o.n, 1, 12);
        if o.n > 1 && o.pattern != "none" {
            hint(ui, tx.t("spt.nextHint"));
        }
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "spt-form", tx.t("part.shape"), &mut o.form, &FORMS, "spt.form.");
        if o.form == "round" {
            check(ui, tx.t("spt.wave"), &mut o.wave);
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("spt.d"), &mut o.d, 40.0, 150.0, 1.0, "mm");
        super::form::card(ui, tx, "mount");
        pick(ui, tx, "spt-stem", tx.t("spt.stem"), &mut o.stem, &STEMS, "spt.stem.");
        if o.stem == "rod" {
            num(ui, tx.t("rod.d"), &mut o.rod, 3.0, 12.0, 0.1, "mm");
        }
        hint(ui, tx.t(&format!("spt.tip.{}", o.stem)));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 2.0, 12.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("spt.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.4, elev: 0.75, ..Default::default() }
    }
    fn panels3d(&self, _: &Ctx) -> Option<(Value, f64)> {
        let m = tops(&Opts { tool: 0.0, ..self.o.clone() }).unwrap_or_default();
        let mut v = view(&m.pieces);
        for q in &m.rods {
            v.as_array_mut()?.extend(dowel(&Place::flat([q[0], q[1], 0.0]), self.o.rod, m.rod_len));
        }
        Some((v, self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Ok(m) = tops(&Opts { tool, ..o.clone() }) else {
            return Out { warn: vec![tx.t("spt.warnSmall")], ..Out::default() };
        };
        if o.stem == "rod" && tool > o.rod + o.play + 1e-6 {
            warn.push(tx.t("rod.warnTool"));
        }
        if o.stem != "rod" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("spt.info", &[("n", n.clone()), ("d", js_num(o.d)), ("h", f(m.high))])];
        if !m.rods.is_empty() {
            info.push(tx.tv("rod.need", &[("n", m.rods.len().to_string()), ("d", to_fixed(o.rod, 1)), ("l", f(m.rod_len))]));
        }
        info.push(tx.tv(&format!("spt.build.{}", o.stem), &[("h", f(m.low))]));
        // steht der Farbkreisel mit im Satz?
        if let Some(i) = PATTERNS.iter().position(|q| *q == o.pattern) {
            if (0..o.n).any(|k| PATTERNS[(i + k) % PATTERNS.len()] == "arcs") {
                info.push(tx.t("spt.colours"));
            }
        }
        info.push(tx.t("spt.small"));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_top_can_be_cut() {
        let tx = Texts::new("de");
        for (i, pattern) in designs().into_iter().enumerate() {
            for stem in STEMS {
                let set = json!({ "pattern": pattern, "stem": stem, "n": 1 + i, "wave": i % 2 == 1, "d": 60 + 8 * i, "t": 3 + i % 4, "rod": 6 }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
                let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode, tool_d: tool };
                let mut g = SpinTop::default();
                g.load(&set);
                let m = tops(&Opts { tool: tool.unwrap_or(0.0), ..g.o.clone() }).unwrap();
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // Farbkreisel im Satz: von Hand ab dem ersten Muster weiterzählen
                let arcs = PATTERNS.iter().position(|q| *q == pattern).is_some_and(|at| (at..at + g.o.n).any(|k| PATTERNS[k % PATTERNS.len()] == "arcs"));
                assert_eq!(o.info.contains(&tx.t("spt.colours")), arcs, "{set}");
                assert!(g.panels3d(&c).unwrap().0.as_array().unwrap().len() >= o.parts.len() + m.rods.len(), "{set}");
                let mut h = SpinTop::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"d":40,"t":12}"#, "spt.warnSmall"), (r#"{"rod":4}"#, "rod.warnTool"), (r#"{"stem":"cross"}"#, "sw.warn.tool")] {
            let mut g = SpinTop::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
