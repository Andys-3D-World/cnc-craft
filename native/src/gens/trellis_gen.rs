//! RANKHILFE – Fenster zur Rechnung aus core/src/trellis.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::trellis::{preset, trellis, Opts, Trellis, KINDS, PATTERNS, SHAPES};
use eframe::egui;
use serde_json::{json, Value};

pub struct TrellisGen {
    pub o: Opts,
    words: Words,
}
impl Default for TrellisGen {
    fn default() -> Self {
        TrellisGen { o: preset("pot"), words: Words { bold: true, ..Words::new("") } }
    }
}
impl TrellisGen {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Trellis> {
        let sign = self.o.kind == "pot" && !self.words.text.trim().is_empty();
        let mut m = trellis(&Opts { tool, sign, ..self.o.clone() }).ok()?;
        if let Some(b) = m.text {
            (m.pieces[0].marks, m.pieces[0].lines) = self.words.fit(c.tx, b, warn);
        }
        Some(m)
    }
}

impl Generator for TrellisGen {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "trellis"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_trellis"
    }
    fn title_key(&self) -> &'static str {
        "trl.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("trl.desc")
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
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
        take_count(&s, "n", &mut o.n, 1, 12);
        take_count(&s, "stakes", &mut o.stakes, 1, 2);
        for (k, v, lo, hi) in [("w", &mut o.w, 60.0, 1200.0), ("h", &mut o.h, 60.0, 2000.0), ("rim", &mut o.rim, 3.0, 60.0), ("bar", &mut o.bar, 2.0, 40.0), ("cell", &mut o.cell, 12.0, 300.0), ("stake", &mut o.stake, 20.0, 400.0),
            ("screw", &mut o.screw, 2.0, 10.0), ("away", &mut o.away, 3.0, 100.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": o.kind, "shape": o.shape, "pattern": o.pattern, "n": o.n, "stakes": o.stakes, "w": o.w, "h": o.h, "rim": o.rim, "bar": o.bar, "cell": o.cell, "stake": o.stake, "screw": o.screw, "away": o.away, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        if pick(ui, tx, "trl-kind", tx.t("crk.kind"), &mut self.o.kind, &KINDS, "trl.kind.") {
            self.o = preset(&self.o.kind);
        }
        let o = &mut self.o;
        let kind = o.kind.clone();
        pick(ui, tx, "trl-shape", tx.t("cda.shape"), &mut o.shape, &SHAPES, "trl.shape.");
        if crate::trellis::is_figure(&o.shape) {
            hint(ui, tx.t("gen.figHint"));
        }
        if kind == "pot" {
            count(ui, tx.t("trl.n"), &mut o.n, 1, 12);
        }
        super::form::card(ui, tx, "pattern");
        pick(ui, tx, "trl-pattern", tx.t("spt.pattern"), &mut o.pattern, &PATTERNS, "trl.pat.");
        num(ui, tx.t("trl.cell"), &mut o.cell, 12.0, 300.0, 1.0, "mm");
        num(ui, tx.t("trl.bar"), &mut o.bar, 2.0, 40.0, 0.5, "mm");
        super::form::card(ui, tx, "size");
        num(ui, tx.t("jwl.w"), &mut o.w, 60.0, 1200.0, 5.0, "mm");
        num(ui, tx.t(if o.kind == "wall" { "shelf.height" } else { "trl.h" }), &mut o.h, 60.0, 2000.0, 5.0, "mm");
        num(ui, tx.t("cda.rim"), &mut o.rim, 3.0, 60.0, 0.5, "mm");
        super::form::card(ui, tx, "mount");
        if kind == "wall" {
            num(ui, tx.t("trl.screw"), &mut o.screw, 2.0, 10.0, 0.1, "mm");
            num(ui, tx.t("trl.away"), &mut o.away, 3.0, 100.0, 1.0, "mm");
        } else {
            if kind == "pot" {
                count(ui, tx.t("trl.stakes"), &mut o.stakes, 1, 2);
            }
            num(ui, tx.t("trl.stake"), &mut o.stake, 20.0, 400.0, 5.0, "mm");
        }
        if kind == "pot" {
            super::form::card(ui, tx, "text");
            self.words.fields(ui, tx, "trl", tx.t("ds.text"));
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        if kind == "cross" {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.25, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let m = self.made(c, 0.0, &mut vec![]).unwrap_or_default();
        Some((view(&m.pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, f) = (&self.o, |v: f64| to_fixed(v, 0));
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("trl.warnSmall")], ..Out::default() };
        };
        if o.kind == "cross" && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("trl.info", &[("n", n.clone()), ("w", f(m.size[0])), ("d", f(m.size[1])), ("h", f(m.size[2]))]), tx.t(&format!("trl.build.{}", o.kind))];
        if o.kind == "wall" {
            info.push(tx.tv("trl.rings", &[("n", m.rings.to_string()), ("v", to_fixed(m.away, 1))]));
        }
        info.push(tx.t("trl.outside"));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("trl.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_trellis_can_be_cut() {
        let tx = Texts::new("de");
        for (i, shape) in SHAPES.into_iter().enumerate() {
            for (k, kind) in KINDS.into_iter().enumerate() {
                // die eigenen Formen mit jeder Art, die Figuren abwechselnd
                if i > 10 && (i + k) % 3 > 0 {
                    continue;
                }
                let (d, s) = (preset(kind), (i % 8) as f64);
                let set = json!({ "kind": kind, "shape": shape, "pattern": PATTERNS[(i + 2 * k) % 6], "n": 1 + i % 3, "stakes": 1 + i % 2, "w": d.w + 10.0 * s, "h": d.h + 15.0 * s, "t": d.t + (i % 3) as f64, "text": if i % 2 == 0 { "Basilikum" } else { "" } }).to_string();
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [2400.0, 1500.0], mode, tool_d: tool };
                let mut g = TrellisGen::default();
                g.load(&set);
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap_or_else(|| panic!("{set}"));
                super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
                let o = g.build(&c);
                assert!(o.warn.is_empty(), "{set}: {:?}", o.warn);
                assert_eq!(g.panels3d(&c).unwrap().0.as_array().unwrap().len(), o.parts.len(), "{set}");
                let mut h = TrellisGen::default();
                h.load(&g.save());
                assert_eq!(h.save(), g.save());
            }
        }
    }
    #[test]
    fn every_limit_is_named_and_the_start_fits_the_bed() {
        let tx = Texts::new("en");
        for (kind, bed) in [("pot", 300.0), ("cross", 700.0), ("wall", 700.0)] {
            let c = Ctx { tx: &tx, bed: [bed, bed], mode: "laser", tool_d: None };
            let mut g = TrellisGen::default();
            g.load(&json!({ "kind": kind }).to_string());
            assert!(g.build(&c).warn.is_empty(), "{kind}: {:?}", g.build(&c).warn);
        }
        let c = Ctx { tx: &tx, bed: [1200.0, 900.0], mode: "mill", tool_d: Some(6.0) };
        for (set, key) in [(r#"{"stake":20}"#, "trl.warnSmall"), (r#"{"kind":"cross","t":5}"#, "sw.warn.tool"), (r#"{"kind":"wall","w":1200,"h":1500}"#, "pls.big")] {
            let mut g = TrellisGen::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
