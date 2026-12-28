//! DAUERKALENDER – Fenster zu den Rechnungen aus core/src/percal.rs (Würfel im Halter, Tafel mit Schiebern) und calwheel.rs
//! (drehbare Scheiben, Tafel mit Steckern)
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::bed_warnings;
use super::{num, pick, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::calwheel::{discs, pegs, Discs, Pegs};
use crate::jsmath::to_fixed;
use crate::percal::{cubes, slider, Built, Cubes, Slider};
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 4] = ["cubes", "slider", "discs", "pegs"];
const NAMES: [&str; 2] = ["long", "short"];

pub struct PerpCal {
    kind: String,
    cube: Cubes,
    slide: Slider,
    disc: Discs,
    peg: Pegs,
    t: f64,
    /// Monate ausgeschrieben oder abgekürzt; eigene Namen mit Komma
    names: String,
    months: String,
    days: String,
    words: Words,
}
impl Default for PerpCal {
    fn default() -> Self {
        PerpCal {
            kind: "cubes".into(),
            cube: Cubes { size: 60.0, t: 3.0, play: 0.1, tool: 0.0 },
            slide: Slider { w: 320.0, slot: 8.0, t: 3.0, play: 0.4, radius: 8.0, hole: 4.0, tool: 0.0 },
            disc: Discs { size: 180.0, bolt: 4.0, t: 3.0, tool: 0.0 },
            peg: Pegs { w: 260.0, radius: 8.0, hole: 4.0, t: 3.0, play: 0.2, tool: 0.0 },
            t: 3.0,
            names: "long".into(),
            months: String::new(),
            days: String::new(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
/// eigene Namen, wenn es genau `n` sind, sonst die der Sprache
fn list_of(own: &str, usual: &str, n: usize) -> Vec<String> {
    let cut = |s: &str| -> Vec<String> { s.split(super::COMMAS).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect() };
    let o = cut(own);
    if o.len() == n { o } else { cut(usual) }
}
impl PerpCal {
    fn months(&self, c: &Ctx) -> Vec<String> {
        // Tafeln und Scheiben haben nur Platz für kurze Namen, eigene bleiben, wie sie sind
        let short = self.names == "short" || self.kind != "cubes";
        list_of(&self.months, &c.tx.t(if short { "pcal.short" } else { "pcal.long" }), 12)
    }
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Built> {
        let w = std::cell::RefCell::new(vec![]);
        let g = |s: &str| self.words.area(c.tx, s, &mut w.borrow_mut());
        let line = self.words.text.trim();
        let (t, days) = (self.t, list_of(&self.days, &c.tx.t("pcal.weekdays"), 7));
        let b = match self.kind.as_str() {
            "slider" => slider(&Slider { t, tool, ..self.slide.clone() }, &g, &self.months(c), &days, line),
            "discs" => discs(&Discs { t, tool, ..self.disc.clone() }, &g, &self.months(c), &days, line),
            "pegs" => pegs(&Pegs { t, tool, ..self.peg.clone() }, &g, &self.months(c), &days, line),
            _ => cubes(&Cubes { t, tool, ..self.cube.clone() }, &g, &self.months(c), line),
        };
        warn.append(&mut w.borrow_mut());
        b.ok()
    }
}

impl Generator for PerpCal {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "perpCal"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_perp_cal"
    }
    fn title_key(&self) -> &'static str {
        "pcal.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("pcal.desc")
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
        take_num(&s, "size", &mut self.cube.size, 30.0, 200.0);
        take_num(&s, "play", &mut self.cube.play, 0.0, 0.6);
        take_num(&s, "w", &mut self.slide.w, 200.0, 1000.0);
        take_num(&s, "slot", &mut self.slide.slot, 5.0, 20.0);
        take_num(&s, "air", &mut self.slide.play, 0.1, 2.0);
        take_num(&s, "radius", &mut self.slide.radius, 0.0, 60.0);
        take_num(&s, "hole", &mut self.slide.hole, 0.0, 10.0);
        take_num(&s, "disc", &mut self.disc.size, 100.0, 600.0);
        take_num(&s, "bolt", &mut self.disc.bolt, 2.0, 12.0);
        take_num(&s, "pw", &mut self.peg.w, 140.0, 1000.0);
        take_num(&s, "ppl", &mut self.peg.play, 0.0, 1.0);
        take_num(&s, "pr", &mut self.peg.radius, 0.0, 60.0);
        take_num(&s, "ph", &mut self.peg.hole, 0.0, 10.0);
        take_num(&s, "t", &mut self.t, 2.0, 12.0);
        take_enum(&s, "names", &mut self.names, &NAMES);
        take_text(&s, "months", &mut self.months, 160);
        take_text(&s, "days", &mut self.days, 90);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let mut s = json!({ "kind": self.kind, "size": self.cube.size, "play": self.cube.play, "w": self.slide.w, "slot": self.slide.slot, "air": self.slide.play,
            "radius": self.slide.radius, "hole": self.slide.hole, "disc": self.disc.size, "bolt": self.disc.bolt, "pw": self.peg.w, "ppl": self.peg.play, "pr": self.peg.radius, "ph": self.peg.hole, "t": self.t, "names": self.names, "months": self.months, "days": self.days });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "pcal-kind", tx.t("pcal.kind"), &mut self.kind, &KINDS, "pcal.kind.");
        let cube = self.kind == "cubes";
        super::form::card(ui, tx, "size");
        match self.kind.as_str() {
            "cubes" => {
                num(ui, tx.t("pcal.size"), &mut self.cube.size, 30.0, 200.0, 1.0, "mm");
            }
            "slider" => {
                num(ui, tx.t("part.width"), &mut self.slide.w, 200.0, 1000.0, 1.0, "mm");
                num(ui, tx.t("pcal.slot"), &mut self.slide.slot, 5.0, 20.0, 0.5, "mm");
                num(ui, tx.t("part.radius"), &mut self.slide.radius, 0.0, 60.0, 1.0, "mm");
                num(ui, tx.t("pcal.hole"), &mut self.slide.hole, 0.0, 10.0, 0.5, "mm");
            }
            "discs" => {
                num(ui, tx.t("pcal.disc"), &mut self.disc.size, 100.0, 600.0, 5.0, "mm");
                num(ui, tx.t("pcal.bolt"), &mut self.disc.bolt, 2.0, 12.0, 0.1, "mm");
            }
            _ => {
                num(ui, tx.t("part.width"), &mut self.peg.w, 140.0, 1000.0, 1.0, "mm");
                num(ui, tx.t("part.radius"), &mut self.peg.radius, 0.0, 60.0, 1.0, "mm");
                num(ui, tx.t("pcal.hole"), &mut self.peg.hole, 0.0, 10.0, 0.5, "mm");
            }
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "pcal", tx.t("pcal.line"));
        if cube {
            pick(ui, tx, "pcal-names", tx.t("pcal.names"), &mut self.names, &NAMES, "pcal.names.");
        }
        super::text(ui, tx.t("pcal.months"), &mut self.months, 160);
        if !cube {
            super::text(ui, tx.t("pcal.days"), &mut self.days, 90);
        }
        hint(ui, tx.t("pcal.ownHint"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.t, 2.0, 12.0, 0.1, "mm");
        if cube {
            num(ui, tx.t("pcal.play"), &mut self.cube.play, 0.0, 0.6, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        } else if self.kind == "pegs" {
            num(ui, tx.t("ds.play"), &mut self.peg.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        } else if self.kind == "slider" {
            num(ui, tx.t("pcal.air"), &mut self.slide.play, 0.1, 2.0, 0.1, "mm");
            hint(ui, tx.t("pcal.airHint"));
        }
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        let (yaw, elev) = match self.kind.as_str() { "slider" | "pegs" => (0.18, 0.15), "discs" => (0.25, 0.2), _ => (0.45, 0.32) };
        super::box3d::Cam { yaw, elev, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(b) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t(if self.kind == "discs" || self.kind == "pegs" { "pcal.warnSmall" } else { "osg.warnCalc" })], ..Out::default() };
        };
        let (f, slide, cube) = (|v: f64| to_fixed(v, 1), self.kind == "slider", self.kind == "cubes");
        for (own, n) in [(&self.months, 12), (&self.days, 7)] {
            let k = list_of(own, "", n).len();
            if !own.trim().is_empty() && k != n && (!cube || n == 12) {
                warn.push(tx.tv("pcal.warnNames", &[("n", n.to_string())]));
            }
        }
        // Leiste: innen sollte Luft bleiben, sonst lassen sich die Finger nicht verleimen
        if cube && b.pitch < 4.0 * self.t {
            warn.push(tx.tv("pcal.warnBar", &[("s", f(12.0 * self.t))]));
        }
        if slide && b.pitch < 7.0 {
            warn.push(tx.tv("pcal.warnDay", &[("w", f(b.pitch))]));
        }
        let wide = self.t + if self.kind == "pegs" { self.peg.play } else { 0.0 };
        if !slide && tool > wide + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", f(wide))]));
        }
        let l = laid(tx, &b.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let mut info = vec![tx.tv("pcal.info", &[("n", l.parts.len().to_string()), ("w", f(b.size[0])), ("h", f(b.size[1])), ("d", f(b.size[2]))])];
        if self.kind == "discs" {
            info.push(tx.tv("pcal.screw", &[("d", crate::jsmath::js_num(self.disc.bolt)), ("l", to_fixed((5.0 * self.t + 8.0).ceil(), 0))]));
        }
        info.push(tx.t(match self.kind.as_str() { "slider" => "pcal.buildSlider", "discs" => "pcal.buildDiscs", "pegs" => "pcal.buildPegs", _ => "pcal.buildCubes" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("pcal.done", &[("n", l.parts.len().to_string())]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_calendar_fits_in_every_language() {
        for lang in ["de", "en", "es", "fr", "it", "nl", "pl", "zh"] {
            let tx = Texts::new(lang);
            let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "laser", tool_d: None };
            for kind in KINDS {
                let mut g = PerpCal::default();
                g.load(&format!(r#"{{"kind":"{kind}","text":"Familie"}}"#));
                assert_eq!((g.months(&c).len(), list_of("", &tx.t("pcal.weekdays"), 7).len()), (12, 7), "{lang}");
                let b = g.made(0.0, &c, &mut vec![]).unwrap();
                super::super::build3d::check_kit(&format!("{lang} {kind}"), &b.pieces, 3.0);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{lang} {kind}: {:?}", o.warn);
                assert_eq!(o.parts.len(), match kind { "cubes" => 35, "slider" => 12, "discs" => 9, _ => 4 });
                let mut h = PerpCal::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn own_names_and_limits() {
        let tx = Texts::new("de");
        let c = Ctx { tx: &tx, bed: [900.0, 600.0], mode: "laser", tool_d: None };
        let mut g = PerpCal::default();
        g.load(r#"{"kind":"slider","months":"1,2,3,4,5,6,7,8,9,10,11,12","days":"a,b","w":200}"#);
        assert_eq!(g.months(&c)[11], "12");
        let w = g.build(&c).warn;
        assert!(w.contains(&tx.tv("pcal.warnNames", &[("n", "7".into())])) && w.len() == 2, "{w:?}");
        g.load(r#"{"kind":"pegs","pw":140,"t":8}"#);
        assert_eq!(g.build(&c).warn, vec![tx.t("pcal.warnSmall")]);
        g.load(r#"{"size":30}"#);
        assert_eq!(g.build(&c).warn, vec![tx.tv("pcal.warnBar", &[("s", "36.0".into())])]);
        assert_eq!(g.months(&c)[2], "März");
        g.names = "short".into();
        assert_eq!(g.months(&c)[2], "MÄR");
    }
}
