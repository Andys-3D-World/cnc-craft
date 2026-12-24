//! MESSLATTE FÜR KINDER – Fenster zur Rechnung aus core/src/growth.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::platelist::{bed_warnings, count, take_count};
use super::{num, pick, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::flatkit::{area_of, span};
use crate::growth::{growth, Growth, Opts, TOPS};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

pub struct GrowthChart {
    pub o: Opts,
    theme: String,
    words: Words,
}
impl Default for GrowthChart {
    fn default() -> Self {
        GrowthChart {
            o: Opts { from: 60.0, to: 160.0, w: 100.0, t: 4.0, parts: 5, top: "round".into(), play: 0.1, screw: 4.0, tool: 0.0 },
            theme: "forest".into(),
            words: Words { bold: true, ..Words::new("Emma") },
        }
    }
}
impl GrowthChart {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Growth> {
        let mut g = growth(&Opts { tool, ..self.o.clone() }).ok()?;
        // Zahlen: alle in derselben Größe
        let nums: Vec<_> = g.numbers.iter().map(|s| self.words.area(c.tx, &to_fixed(s.cm, 0), warn)).collect();
        let k = g.numbers.iter().zip(&nums).filter(|(_, a)| !a.is_empty()).map(|(s, a)| { let b = span(a); ((s.at[2] - s.at[0]) / (b[2] - b[0])).min((s.at[3] - s.at[1]) / (b[3] - b[1])) }).fold(f64::MAX, f64::min);
        for (s, a) in g.numbers.clone().iter().zip(&nums).filter(|(_, a)| !a.is_empty()) {
            let b = span(a);
            let (dx, dy) = (s.at[0] - b[0] * k, (s.at[1] + s.at[3]) / 2.0 - (b[1] + b[3]) / 2.0 * k);
            g.pieces[s.piece].marks.extend(a.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * k + dx, q[1] * k + dy]).collect()).collect()));
        }
        let shapes: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        if !shapes.is_empty() {
            for (i, s) in g.motifs.clone().iter().enumerate() {
                let (c, d) = ([(s.at[0] + s.at[2]) / 2.0, (s.at[1] + s.at[3]) / 2.0], s.at[2] - s.at[0]);
                g.pieces[s.piece].marks.extend(area_of(shapes[i % shapes.len()].iter().map(|q| [c[0] + q[0] * d, c[1] + q[1] * d]).collect()));
            }
        }
        if let Some(s) = g.name {
            let (a, lines) = self.words.fit(c.tx, s.at, warn);
            g.pieces[s.piece].marks.extend(a);
            g.pieces[s.piece].lines.extend(lines);
        }
        Some(g)
    }
}

impl Generator for GrowthChart {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "growthChart"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_growth_chart"
    }
    fn title_key(&self) -> &'static str {
        "grw.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("grw.desc")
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
        take_enum(&s, "theme", &mut self.theme, &super::wall_clock::WREATH);
        let o = &mut self.o;
        take_enum(&s, "top", &mut o.top, &TOPS);
        for (k, v, lo, hi) in [("from", &mut o.from, 0.0, 150.0), ("to", &mut o.to, 50.0, 220.0), ("w", &mut o.w, 60.0, 300.0), ("t", &mut o.t, 2.0, 20.0), ("play", &mut o.play, 0.0, 1.0), ("screw", &mut o.screw, 0.0, 8.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "parts", &mut o.parts, 1, 12);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "theme": self.theme, "top": o.top, "from": o.from, "to": o.to, "w": o.w, "t": o.t, "play": o.play, "screw": o.screw, "parts": o.parts });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "size");
        num(ui, tx.t("grw.from"), &mut self.o.from, 0.0, 150.0, 10.0, "cm");
        num(ui, tx.t("grw.to"), &mut self.o.to, 50.0, 220.0, 10.0, "cm");
        num(ui, tx.t("part.width"), &mut self.o.w, 60.0, 300.0, 1.0, "mm");
        count(ui, tx.t("grw.parts"), &mut self.o.parts, 1, 12);
        pick(ui, tx, "grw-top", tx.t("grw.top"), &mut self.o.top, &TOPS, "grw.top.");
        super::form::card(ui, tx, "text");
        self.words.fields(ui, tx, "grw", tx.t("ds.text"));
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "grw-theme", tx.t("cst.theme"), &mut self.theme, &super::wall_clock::WREATH, "box.pat.");
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 20.0, 0.1, "mm");
        num(ui, tx.t("grw.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
        num(ui, tx.t("crk.screw"), &mut self.o.screw, 0.0, 8.0, 0.5, "mm");
        hint(ui, tx.t("grw.hint"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.25, elev: 0.1, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let o = &self.o;
        if o.to < o.from + 20.0 {
            return Out { warn: vec![tx.t("grw.warnRange")], ..Out::default() };
        }
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let f = |v: f64| to_fixed(v, 0);
        if m.pieces.len() < o.parts {
            warn.push(tx.tv("grw.warnParts", &[("n", m.pieces.len().to_string())]));
        }
        if m.pieces.len() > 1 && tool > 0.1 * o.w {
            warn.push(tx.tv("grw.warnTool", &[("w", f(tool * 10.0))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let info = vec![tx.tv("grw.info", &[("n", n.clone()), ("l", f(m.long)), ("h", f(m.high))]), tx.tv("grw.build", &[("v", f(o.from))])];
        Out { layout: Layout::Keep, info, warn, done: tx.tv("grw.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_chart_can_be_cut() {
        let tx = Texts::new("de");
        for top in TOPS {
            for (i, theme) in super::super::wall_clock::WREATH.iter().enumerate() {
                let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(3.0)) };
                let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                let mut g = GrowthChart::default();
                g.load(&format!(r#"{{"top":"{top}","theme":"{theme}","parts":{},"from":{},"w":{}}}"#, 1 + i % 6, 10 * (i % 8), 90 + 10 * i));
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                let name = format!("{top} {theme}");
                super::super::build3d::check_kit(&name, &m.pieces, g.o.t);
                assert_eq!(g.build(&c).parts.len(), 1 + i % 6, "{name}");
                assert!(m.pieces.iter().all(|p| !p.marks.is_empty()), "{name}");
            }
        }
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode: "mill", tool_d: Some(8.0) };
        assert!(GrowthChart::default().build(&c).warn.is_empty(), "{:?}", GrowthChart::default().build(&c).warn);
        for (set, key) in [(r#"{"from":100,"to":110}"#, "grw.warnRange"), (r#"{"from":100,"to":130,"parts":12}"#, "grw.warnParts"), (r#"{"w":60}"#, "grw.warnTool")] {
            let mut g = GrowthChart::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
