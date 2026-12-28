//! HOCKER, TRITT, BANK UND KINDERMÖBEL – Fenster zu den Rechnungen aus core/src/stool.rs und kidchair.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::bed_warnings;
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::jsmath::to_fixed;
use crate::kidchair;
use crate::stool::{stool, Opts, Stool};
use eframe::egui;
use serde_json::{json, Value};

/// die ersten drei und der Tisch sind dieselbe Bauart (stool.rs), der Stuhl hat seine eigene
const KINDS: [&str; 5] = ["stool", "step", "bench", "table", "chair"];

pub struct StoolGen {
    pub o: Opts,
    /// Stuhl: Höhe der Lehne über dem Boden, Neigung in Grad
    back: f64,
    lean: f64,
    kind: String,
    motif: String,
    words: Words,
}
fn preset(kind: &str) -> Opts {
    let o = Opts { step: false, w: 400.0, d: 280.0, h: 420.0, t: 18.0, play: 0.2, radius: 25.0, inset: 35.0, rail: 80.0, grip: true, motif: vec![], size: 70.0, tool: 0.0 };
    match kind {
        "step" => Opts { step: true, d: 400.0, h: 440.0, radius: 15.0, inset: 20.0, rail: 70.0, size: 60.0, ..o },
        "bench" => Opts { w: 900.0, d: 320.0, h: 450.0, t: 27.0, inset: 60.0, rail: 100.0, grip: false, size: 90.0, ..o },
        // passt zum Stuhl: 200 mm höher als sein Sitz
        "table" => Opts { w: 600.0, d: 450.0, h: 460.0, grip: false, ..o },
        "chair" => Opts { w: 320.0, d: 270.0, h: 260.0, rail: 60.0, grip: false, size: 60.0, ..o },
        _ => o,
    }
}
impl Default for StoolGen {
    fn default() -> Self {
        StoolGen { o: preset("stool"), back: 520.0, lean: 8.0, kind: "stool".into(), motif: "love".into(), words: Words { bold: true, ..Words::new("") } }
    }
}
impl StoolGen {
    fn chair(&self) -> bool {
        self.kind == "chair"
    }
    fn made(&self, tool: f64, c: &Ctx, warn: &mut Vec<String>) -> Option<Stool> {
        // eine Form: die erste des Themas (die große Form in der Mitte ist bei den Kleeblättern ein Herz)
        let motif = theme(&self.motif).and_then(|t| tile(t.0[0])).unwrap_or_default();
        let o = &self.o;
        let mut s = if self.chair() {
            let m = kidchair::chair(&kidchair::Opts { w: o.w, d: o.d, h: o.h, back: self.back, lean: self.lean, rail: o.rail, motif, size: o.size, t: o.t, play: o.play, tool }).ok()?;
            Stool { pieces: m.pieces, span: o.w - 2.0 * o.t, text: m.text, motif: m.motif }
        } else {
            stool(&Opts { tool, motif, ..o.clone() }).ok()?
        };
        let (i, b) = s.text;
        (s.pieces[i].marks, s.pieces[i].lines) = self.words.fit(c.tx, b, warn);
        Some(s)
    }
}

impl Generator for StoolGen {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "stool"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_stool"
    }
    fn title_key(&self) -> &'static str {
        "sto.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("sto.desc")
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
        take_enum(&s, "motif", &mut self.motif, &super::wall_clock::WREATH);
        self.o = preset(&self.kind);
        let o = &mut self.o;
        for (k, v, lo, hi) in [("w", &mut o.w, 120.0, 2000.0), ("d", &mut o.d, 80.0, 800.0), ("h", &mut o.h, 80.0, 900.0), ("t", &mut o.t, 3.0, 45.0), ("play", &mut o.play, 0.0, 1.0), ("radius", &mut o.radius, 0.0, 200.0),
            ("inset", &mut o.inset, 0.0, 400.0), ("rail", &mut o.rail, 20.0, 300.0), ("size", &mut o.size, 10.0, 300.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_num(&s, "back", &mut self.back, 150.0, 1200.0);
        take_num(&s, "lean", &mut self.lean, 0.0, 15.0);
        take_bool(&s, "grip", &mut o.grip);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "motif": self.motif, "w": o.w, "d": o.d, "h": o.h, "t": o.t, "play": o.play, "radius": o.radius, "inset": o.inset, "rail": o.rail, "size": o.size, "grip": o.grip, "back": self.back, "lean": self.lean });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        let old = self.kind.clone();
        pick(ui, tx, "sto-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "sto.kind.");
        if self.kind != old {
            self.o = preset(&self.kind);
        }
        let chair = self.chair();
        if chair || self.kind == "table" {
            hint(ui, tx.t(if chair { "sto.chairHint" } else { "sto.tableHint" }));
        }
        let o = &mut self.o;
        super::form::card(ui, tx, "size");
        num(ui, tx.t("part.width"), &mut o.w, 120.0, 2000.0, 5.0, "mm");
        num(ui, tx.t("fbk.d"), &mut o.d, 80.0, 800.0, 5.0, "mm");
        num(ui, tx.t(if chair { "sto.seat" } else { "part.height" }), &mut o.h, 80.0, 900.0, 5.0, "mm");
        if chair {
            num(ui, tx.t("sto.back"), &mut self.back, 150.0, 1200.0, 5.0, "mm");
            num(ui, tx.t("sto.lean"), &mut self.lean, 0.0, 15.0, 1.0, "°");
        } else {
            num(ui, tx.t("sto.inset"), &mut o.inset, 0.0, 400.0, 1.0, "mm");
        }
        num(ui, tx.t("sto.rail"), &mut o.rail, 20.0, 300.0, 1.0, "mm");
        if !chair {
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "deco");
        if !chair {
            check(ui, tx.t("sto.grip"), &mut o.grip);
        }
        pick(ui, tx, "sto-motif", tx.t(if chair { "sto.motifBack" } else { "sto.motif" }), &mut self.motif, &super::wall_clock::WREATH, "box.pat.");
        if self.motif != "none" {
            num(ui, tx.t("sto.size"), &mut o.size, 10.0, 300.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "sto", tx.t("ds.text"));
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 3.0, 45.0, 0.1, "mm");
        num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        hint(ui, tx.t("gen.fitHint"));
        hint(ui, tx.t("sto.load"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.55, elev: 0.35, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(0.0, c, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, chair) = (&self.o, self.chair());
        let l = kidchair::least(o.t);
        if chair && (o.w < l[0] || o.d < l[1] || o.h < l[2] || self.back - o.h < l[3]) {
            return Out { warn: vec![tx.t("sto.warnSmall")], ..Out::default() };
        }
        if !chair && (o.w - 2.0 * o.inset - 2.0 * o.t < 3.0 * o.t || o.h < 5.0 * o.t || o.d < if o.step { 9.0 } else { 5.0 } * o.t) {
            return Out { warn: vec![tx.t("sto.warnSmall")], ..Out::default() };
        }
        let Some(m) = self.made(tool, c, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let f = |v: f64| to_fixed(v, 0);
        if o.t < 15.0 {
            warn.push(tx.t("sto.warnThin"));
        }
        if chair && self.back > 3.0 * o.h {
            warn.push(tx.t("sto.warnBack"));
        }
        if m.span > 30.0 * o.t {
            warn.push(tx.tv("sto.warnSpan", &[("v", f(m.span)), ("t", to_fixed(o.t, 1))]));
        }
        if self.motif != "none" && m.motif == 0.0 {
            warn.push(tx.t("sto.warnMotif"));
        }
        if tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        // der Stuhl ist unten tiefer als sein Sitz
        let deep = m.pieces.iter().filter(|p| p.name == "chairSide").map(|p| crate::flatkit::span(&p.area)).map(|b| b[2] - b[0]).fold(o.d, f64::max);
        let info = vec![
            tx.tv("sto.info", &[("n", n.clone()), ("w", f(o.w)), ("d", f(deep)), ("h", f(if chair { self.back } else { o.h }))]),
            tx.t(if chair { "sto.buildChair" } else if o.step { "sto.buildStep" } else { "sto.build" }),
        ];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_stool_can_be_cut() {
        let tx = Texts::new("de");
        for kind in KINDS {
            for (i, motif) in super::super::wall_clock::WREATH.iter().enumerate() {
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(6.0)) };
                let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode, tool_d: tool };
                let mut g = StoolGen::default();
                g.load(&format!(r#"{{"kind":"{kind}","motif":"{motif}","text":"Oma","grip":{}}}"#, i % 3 != 0));
                let m = g.made(tool.unwrap_or(0.0), &c, &mut vec![]).unwrap();
                let name = format!("{kind} {motif}");
                super::super::build3d::check_kit(&name, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert_eq!(o.parts.len(), match kind { "step" => 7, "bench" | "table" => 5, "chair" => 6, _ => 4 }, "{name}");
                assert!(o.warn.is_empty(), "{name}: {:?}", o.warn);
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1300.0, 900.0], mode: "laser", tool_d: None };
        for (set, key) in [(r#"{"t":10}"#, "sto.warnThin"), (r#"{"w":900}"#, "sto.warnSpan"), (r#"{"h":130}"#, "sto.warnMotif"), (r#"{"w":130}"#, "sto.warnSmall"), (r#"{"kind":"chair","w":130}"#, "sto.warnSmall"), (r#"{"kind":"chair","h":200,"back":620}"#, "sto.warnBack")] {
            let mut g = StoolGen::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
