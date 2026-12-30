//! NAPFSTÄNDER – Fenster zu den Rechnungen aus core/src/petbowl.rs und plantmore.rs (Brett an der Wand)
use super::boxkit::hint;
use super::build3d::{extra, laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::flatkit::circle;
use crate::jsmath::to_fixed;
use crate::kit::Place;
use crate::petbowl::{motif, stand, Opts, Stand, KINDS as FLOOR, MOTIFS, TOPS};
use crate::plantmore;
use eframe::egui;
use serde_json::{json, Value};

/// an der Wand: dieselbe Rechnung wie beim Wandhalter für Pflanzen
const KINDS: [&str; 4] = [FLOOR[0], FLOOR[1], FLOOR[2], "wall"];
fn preset(kind: &str) -> Opts {
    let o = crate::petbowl::preset(kind);
    // `h` ist hier die Höhe der Stützen
    if kind == "wall" { Opts { h: 70.0, rim: 28.0, t: 6.0, ..o } } else { o }
}

pub struct PetBowl {
    pub o: Opts,
    screw: f64,
    words: Words,
}
impl Default for PetBowl {
    fn default() -> Self {
        PetBowl { o: preset("low"), screw: 4.5, words: Words { bold: true, ..Words::new("") } }
    }
}
impl PetBowl {
    fn is_wall(&self) -> bool {
        self.o.kind == "wall"
    }
    fn wall(&self, tool: f64) -> plantmore::Opts {
        let o = &self.o;
        let shape = if o.motif == "none" { vec![] } else { motif(&o.motif, [0.0; 2], 1.0).into_iter().filter_map(|p| p.into_iter().next()).collect() };
        let strip = if self.words.text.trim().is_empty() { 0.0 } else { (0.22 * o.hole).clamp(16.0, 40.0) };
        plantmore::Opts { wall: true, n: o.n.min(2), gap: o.gap, strip, pot: o.hole, rim: o.rim, h: o.h, form: vec![], cords: 0, cord: 0.0, screw: self.screw, motif: shape, size: 0.36 * o.hole, t: o.t, play: o.play, tool }
    }
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Stand> {
        if self.is_wall() {
            let w = self.wall(tool);
            let mut m = plantmore::build(&w).ok()?;
            if w.strip > 0.0 {
                (m.pieces[1].marks, m.pieces[1].lines) = self.words.fit(c.tx, m.text, warn);
            }
            return Some(Stand { no_motif: !w.motif.is_empty() && m.motif == 0.0, pieces: m.pieces, bowls: m.holes, size: m.size, air: f64::MAX, ..Stand::default() });
        }
        let mut m = stand(&Opts { tool, ..self.o.clone() }).ok()?;
        if let Some((i, b)) = m.text {
            let (marks, lines) = self.words.fit(c.tx, b, warn);
            m.pieces[i].marks.extend(marks);
            m.pieces[i].lines.extend(lines);
        }
        Some(m)
    }
}

impl Generator for PetBowl {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "petBowl"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_pet_bowl"
    }
    fn title_key(&self) -> &'static str {
        "bwl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("bwl.desc")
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
        take_num(&s, "screw", &mut self.screw, 0.0, 10.0);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        take_enum(&s, "motif", &mut o.motif, &MOTIFS);
        take_count(&s, "n", &mut o.n, 1, 3);
        for (k, v, lo, hi) in [("hole", &mut o.hole, 60.0, 400.0), ("deep", &mut o.deep, 10.0, 200.0), ("h", &mut o.h, 40.0, 600.0), ("rim", &mut o.rim, 15.0, 120.0), ("gap", &mut o.gap, 10.0, 200.0), ("t", &mut o.t, 3.0, 25.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "top": o.top, "motif": o.motif, "n": o.n, "hole": o.hole, "deep": o.deep, "h": o.h, "rim": o.rim, "gap": o.gap, "screw": self.screw, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "bwl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "bwl.kind.") {
            self.o = Opts { t: self.o.t, play: self.o.play, ..preset(&self.o.kind) };
        }
        let wall = self.is_wall();
        let o = &mut self.o;
        let round = o.kind == "round";
        if !round && !wall {
            pick(ui, tx, "bwl-top", tx.t("bwl.top"), &mut o.top, &TOPS, "bwl.top.");
        }
        super::form::card(ui, tx, "content");
        if !round {
            count(ui, tx.t("bwl.n"), &mut o.n, 1, if wall { 2 } else { 3 });
        }
        num(ui, tx.t("bwl.hole"), &mut o.hole, 60.0, 400.0, 1.0, "mm");
        num(ui, tx.t("bwl.deep"), &mut o.deep, 10.0, 200.0, 1.0, "mm");
        hint(ui, tx.t("bwl.holeHint"));
        super::form::card(ui, tx, "size");
        num(ui, tx.t(if wall { "pst.under" } else { "bwl.h" }), &mut o.h, 40.0, 600.0, 5.0, "mm");
        num(ui, tx.t("bwl.rim"), &mut o.rim, 15.0, 120.0, 1.0, "mm");
        if !round && o.n > 1 {
            num(ui, tx.t("bwl.gap"), &mut o.gap, 10.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "bwl-motif", tx.t("bwl.motif"), &mut o.motif, &MOTIFS, "bwl.motif.");
        self.words.fields(ui, tx, "bwl", tx.t("ds.text"));
        if wall {
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("crk.screw"), &mut self.screw, 0.0, 10.0, 0.5, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 25.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        if wall {
            hint(ui, tx.t("pst.wallLoad"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.55, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        const STEEL: [u8; 3] = [186, 192, 200];
        let o = &self.o;
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        let mut v = view(&m.pieces);
        let list = v.as_array_mut()?;
        // Näpfe: Boden, Wand und Rand, nur zum Anschauen
        let ring = |a: f64, b: f64| vec![vec![circle([0.0; 2], a), circle([0.0; 2], b).into_iter().rev().collect()]];
        let r = o.hole / 2.0 - 0.5;
        // Oberkante der Platte
        let high = if self.is_wall() { m.pieces.first().and_then(|p| p.at.first()).map_or(0.0, |p| p.o[2] + o.t) } else { o.h };
        for b in &m.bowls {
            let at = |z: f64| Place::flat([b[0], b[1], z]);
            list.extend(extra("bwlBowl", &crate::flatkit::area_of(circle([0.0; 2], r)), &at(high - o.deep), 1.5, STEEL));
            list.extend(extra("bwlBowl", &ring(r, r - 1.5), &at(high - o.deep + 1.5), o.deep - 1.5, STEEL));
            list.extend(extra("bwlBowl", &ring(r + 6.0, r - 1.5), &at(high), 1.5, STEEL));
        }
        Some((v, o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let wall = self.is_wall();
        let Some(m) = self.made(c, tool, &mut warn) else {
            if wall {
                let v = plantmore::least(&self.wall(tool));
                return Out { warn: vec![if o.rim < v[0] { tx.tv("pst.warnRim", &[("v", f(v[0].ceil()))]) } else { tx.tv("pst.warnHigh", &[("v", f(v[1].ceil()))]) }], ..Out::default() };
            }
            return Out { warn: vec![tx.t("bwl.warnSmall")], ..Out::default() };
        };
        if m.air < 3.0 {
            warn.push(tx.tv("bwl.warnDeep", &[("h", f((o.h + 3.0 - m.air).ceil()))]));
        }
        if m.no_motif {
            warn.push(tx.t("sto.warnMotif"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("sto.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))])];
        if wall && self.screw > 0.0 && tool > self.screw {
            warn.push(tx.tv("adv.warnHole", &[("v", to_fixed(tool, 1))]));
        }
        if !wall && m.air >= 3.0 {
            info.push(tx.tv("bwl.air", &[("v", f(m.air.floor()))]));
        }
        info.push(tx.t(match o.kind.as_str() { "round" => "bwl.buildRound", "wall" => "bwl.buildWall", _ => "bwl.build" }));
        if wall {
            info.push(tx.t("pst.wallLoad"));
        }
        info.extend([tx.t("bwl.care"), tx.t("bwl.vet")]);
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_bowl_stand_can_be_cut() {
        let tx = Texts::new("de");
        for (i, motif) in MOTIFS.iter().enumerate() {
            for kind in KINDS {
                let (d, i) = (preset(kind), i % 5);
                let set = json!({ "kind": kind, "motif": motif, "top": TOPS[i % 2], "n": 1 + i % 3, "h": d.h + 25.0 * i as f64, "t": 6 + i, "rim": 36 + i, "text": if i % 2 == 0 { "Bello" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = PetBowl::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                // die Näpfe stehen nur in der 3D-Ansicht
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len() + 3 * m.bowls.len(), "{set}");
                let mut h = PetBowl::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_a_small_bed() {
        let tx = Texts::new("en");
        let small = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None };
        assert!(PetBowl::default().build(&small).warn.is_empty(), "{:?}", PetBowl::default().build(&small).warn);
        for kind in KINDS {
            let mut g = PetBowl::default();
            g.load(&json!({ "kind": kind }).to_string());
            // ein Ständer für große Hunde ist größer als dieses Bett
            assert!(g.build(&small).warn.iter().all(|w| ["sw.warn.bed", "pls.big"].iter().any(|k| w.starts_with(tx.t(k).split('{').next().unwrap()))), "{kind}: {:?}", g.build(&small).warn);
        }
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(8.0) };
        for (set, key) in [(r#"{"rim":15,"t":12}"#, "bwl.warnSmall"), (r#"{"deep":95}"#, "bwl.warnDeep"), (r#"{"h":50,"deep":20}"#, "sto.warnMotif"), ("{}", "sw.warn.tool"), (r#"{"kind":"wall","rim":20}"#, "pst.warnRim"), (r#"{"kind":"wall","h":40}"#, "pst.warnHigh"), (r#"{"kind":"wall"}"#, "adv.warnHole")] {
            let mut g = PetBowl::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
