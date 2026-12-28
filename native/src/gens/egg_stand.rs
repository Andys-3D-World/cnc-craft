//! EIERHALTER – Fenster zu den Rechnungen aus core/src/eggstand.rs und eggshelf.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::eggshelf;
use crate::eggstand::{stand, Opts, Stand, DEEP, EDGES, KINDS as SMALL};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

/// Dicke eines Hühnereis; schwerere sind eher länger als dicker
const EGG: f64 = 44.0;
/// das Regal kommt aus eggshelf.rs
const KINDS: [&str; 4] = [SMALL[0], SMALL[1], SMALL[2], "shelf"];

pub struct EggStand {
    pub o: Opts,
    /// Regal: Etagen und die Höhe einer Etage
    floors: usize,
    rise: f64,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let (nx, h) = if kind == "cup" || kind == "shelf" { (4, 52.0) } else { (3, 55.0) };
    Opts { kind: kind.into(), nx, ny: 2, hole: 38.0, gap: 14.0, h, named: false, edge: "wave".into(), t: 4.0, play: 0.15, tool: 0.0 }
}
impl Default for EggStand {
    fn default() -> Self {
        EggStand { o: preset("bench"), floors: 3, rise: 85.0, words: Words { bold: true, ..Words::new("") } }
    }
}
impl EggStand {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        if self.o.kind == "shelf" {
            let o = &self.o;
            let mut m = eggshelf::build(&eggshelf::Opts { nx: o.nx, ny: o.ny, floors: self.floors, hole: o.hole, gap: o.gap, rise: self.rise, t: o.t, play: o.play, tool }).ok()?;
            (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, m.text, warn);
            return Some(Stand { pieces: m.pieces, text: Some((0, m.text)), size: m.size });
        }
        let named = !self.words.text.trim().is_empty();
        let mut r = stand(&Opts { tool, named, ..self.o.clone() }).ok()?;
        if let (true, Some((i, b))) = (named, r.text) {
            // bei der Henne steht der Name statt des Flügels
            (r.pieces[i].marks, r.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(r)
    }
}

impl Generator for EggStand {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "eggStand"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_egg_stand"
    }
    fn title_key(&self) -> &'static str {
        "egg.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("egg.desc")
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
        take_count(&s, "floors", &mut self.floors, 1, 8);
        take_num(&s, "rise", &mut self.rise, 60.0, 200.0);
        let o = &mut self.o;
        take_enum(&s, "edge", &mut o.edge, &EDGES);
        take_count(&s, "nx", &mut o.nx, 1, 12);
        take_count(&s, "ny", &mut o.ny, 1, 6);
        for (k, v, lo, hi) in [("hole", &mut o.hole, 20.0, 80.0), ("gap", &mut o.gap, 5.0, 40.0), ("h", &mut o.h, 30.0, 150.0), ("t", &mut o.t, 2.5, 15.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "edge": o.edge, "nx": o.nx, "ny": o.ny, "hole": o.hole, "gap": o.gap, "h": o.h, "floors": self.floors, "rise": self.rise, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "egg-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "egg.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, hole: self.o.hole, edge: self.o.edge.clone(), ..preset(&self.o.kind) };
        }
        let o = &mut self.o;
        let (cup, shelf) = (o.kind == "cup", o.kind == "shelf");
        if cup {
            pick(ui, tx, "egg-edge", tx.t("egg.edge"), &mut o.edge, &EDGES, "egg.edge.");
            count(ui, tx.t("egg.cups"), &mut o.nx, 1, 12);
        } else {
            count(ui, tx.t("egg.nx"), &mut o.nx, 1, 12);
            count(ui, tx.t("egg.ny"), &mut o.ny, 1, 6);
            if shelf {
                count(ui, tx.t("egg.floors"), &mut self.floors, 1, 8);
            }
        }
        super::form::card(ui, tx, "size");
        num(ui, tx.t("egg.hole"), &mut o.hole, 20.0, 80.0, 1.0, "mm");
        hint(ui, tx.t("egg.holeHint"));
        if !cup {
            num(ui, tx.t("egg.gap"), &mut o.gap, 5.0, 40.0, 1.0, "mm");
        }
        if shelf {
            num(ui, tx.t("egg.rise"), &mut self.rise, 60.0, 200.0, 1.0, "mm");
        } else {
            num(ui, tx.t("egg.h"), &mut o.h, 30.0, 150.0, 1.0, "mm");
        }
        if !cup {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "egg", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.5, 15.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.5, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let shelf = o.kind == "shelf";
        let Some(m) = self.made(c, tool, &mut warn) else {
            if shelf {
                return Out { warn: vec![tx.tv("egg.warnRise", &[("v", f(eggshelf::least(o.t).ceil()))])], ..Out::default() };
            }
            return Out { warn: vec![tx.tv("egg.warnSmall", &[("v", f((o.t + DEEP + if o.kind == "cup" { 14.0 } else { 6.0 }).ceil()))])], ..Out::default() };
        };
        if o.hole > EGG - 3.0 {
            warn.push(tx.tv("egg.warnHole", &[("v", f(EGG))]));
        }
        if o.kind != "cup" && o.hole + o.gap < EGG + 2.0 {
            warn.push(tx.tv("egg.warnGap", &[("v", f((EGG + 2.0 - o.hole).ceil()))]));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t(&format!("egg.build.{}", o.kind)), tx.t("egg.food")];
        if shelf {
            info.insert(1, tx.tv("egg.places", &[("n", (o.nx * o.ny * self.floors).to_string())]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_egg_stand_can_be_cut() {
        let tx = Texts::new("de");
        for i in 0..8usize {
            for kind in KINDS {
                let set = format!(r#"{{"kind":"{kind}","edge":"{}","text":"{}","nx":{},"ny":{},"t":{}}}"#, EDGES[i % 2], if i % 2 == 0 { "Emma" } else { "" }, 1 + i % 5, 1 + i % 3, 3 + i % 4);
                let (mode, tool) = if i % 3 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = EggStand::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                assert_eq!(m.pieces.iter().any(|p| !p.marks.is_empty()), i % 2 == 0 && kind != "cup", "{set}");
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                let mut h = EggStand::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        assert!(EggStand::default().build(&small).warn.is_empty());
        for kind in KINDS {
            let mut g = EggStand::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&small).warn.iter().all(|w| w.starts_with(tx.t("sw.warn.bed").split('{').next().unwrap())), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(5.0) };
        for (set, key) in [(r#"{"h":30}"#, "egg.warnSmall"), (r#"{"kind":"shelf","rise":65}"#, "egg.warnRise"), (r#"{"hole":43}"#, "egg.warnHole"), (r#"{"gap":5}"#, "egg.warnGap"), ("{}", "sw.warn.tool")] {
            let mut g = EggStand::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
