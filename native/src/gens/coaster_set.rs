//! UNTERSETZER MIT HALTER – Fenster zur Rechnung aus core/src/coasters.rs
use super::boxkit::hint;
use super::build3d::{laid, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::boxpattern::{theme, tile};
use crate::coasters::{coasters, Opts, Set, MORE, SHAPES};
use crate::flatkit::area_of;
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const DESIGNS: [&str; 4] = ["motif", "names", "holes", "plain"];
use crate::boxpattern::IDS as THEMES;

/// so viele Zeichen fasst das Feld mit den Namen (zwölf Untersetzer)
const NAMES: usize = 300;

pub struct CoasterSet {
    pub o: Opts,
    design: String,
    theme: String,
    words: Words,
}
impl Default for CoasterSet {
    fn default() -> Self {
        CoasterSet {
            o: Opts { shape: "round".into(), size: 95.0, t: 4.0, n: 6, radius: 10.0, ring: true, open: false, hole: 11.0, web: 3.0, holder: true, play: 0.15, tool: 0.0 },
            design: "motif".into(),
            theme: "autumn".into(),
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
impl CoasterSet {
    fn made(&self, c: &Ctx, tool: f64, warn: &mut Vec<String>) -> Option<Set> {
        let shapes: Vec<Vec<[f64; 2]>> = theme(&self.theme).map(|t| t.0.iter().filter_map(|s| tile(s)).collect()).unwrap_or_default();
        let mut s = coasters(&Opts { tool, open: self.design == "holes", ..self.o.clone() }, &shapes).ok()?;
        let names: Vec<&str> = self.words.text.split(super::COMMAS).map(str::trim).filter(|q| !q.is_empty()).collect();
        if self.design == "motif" || self.design == "names" {
            // jede Scheibe wird ein eigenes Teil mit ihrem Motiv oder Namen
            let one = s.pieces.remove(0);
            let k = self.o.size * 0.58;
            // Herz, Katze …: so groß wie der Kreis, der hineinpasst
            let k = if SHAPES.contains(&self.o.shape.as_str()) { k } else { k.min(s.field[0] / 0.43) };
            let list: Vec<_> = one.at.iter().enumerate().map(|(i, at)| {
                let mut p = crate::kit::Piece { at: vec![*at], ..one.clone() };
                if self.design == "motif" && !shapes.is_empty() {
                    p.marks = area_of(shapes[i % shapes.len()].iter().map(|q| [q[0] * k, q[1] * k]).collect());
                } else if !names.is_empty() {
                    let w = Words { text: names[i % names.len()].into(), ..self.words.clone() };
                    let (a, lines) = w.fit(c.tx, [-s.field[0], -s.field[1], s.field[0], s.field[1]], warn);
                    p.marks = a;
                    p.lines.extend(lines);
                }
                p
            }).collect();
            s.pieces.splice(0..0, list);
        }
        Some(s)
    }
}

impl Generator for CoasterSet {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "coasters"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_coasters"
    }
    fn title_key(&self) -> &'static str {
        "cst.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("cst.desc")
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
        take_enum(&s, "design", &mut self.design, &DESIGNS);
        take_enum(&s, "theme", &mut self.theme, &THEMES);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        for (k, v, lo, hi) in [("size", &mut o.size, 50.0, 300.0), ("t", &mut o.t, 2.0, 15.0), ("radius", &mut o.radius, 0.0, 100.0), ("hole", &mut o.hole, 4.0, 60.0), ("web", &mut o.web, 1.0, 20.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_count(&s, "n", &mut o.n, 1, 12);
        take_bool(&s, "ring", &mut o.ring);
        take_bool(&s, "holder", &mut o.holder);
        self.words.load(&s);
        super::take_text(&s, "text", &mut self.words.text, NAMES);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "design": self.design, "theme": self.theme, "shape": o.shape, "size": o.size, "t": o.t, "radius": o.radius, "hole": o.hole, "web": o.web, "play": o.play, "n": o.n, "ring": o.ring, "holder": o.holder });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "cst-shape", tx.t("cst.shape"), &mut self.o.shape, &super::forms(&SHAPES, &MORE), "cst.shape.");
        num(ui, tx.t("cst.size"), &mut self.o.size, 50.0, 300.0, 1.0, "mm");
        if self.o.shape != "round" && SHAPES.contains(&self.o.shape.as_str()) {
            num(ui, tx.t("part.radius"), &mut self.o.radius, 0.0, 100.0, 1.0, "mm");
        }
        count(ui, tx.t("cst.n"), &mut self.o.n, 1, 12);
        super::form::card(ui, tx, "deco");
        pick(ui, tx, "cst-design", tx.t("cst.design"), &mut self.design, &DESIGNS, "cst.design.");
        match self.design.as_str() {
            "names" => {
                super::deco_text(ui, tx, tx.t("cst.names"), &mut self.words.text, NAMES, &tx.t("gen.textEmpty"));
                self.words.font_fields(ui, tx, "cst");
                hint(ui, tx.t("cst.namesHint"));
            }
            "motif" | "holes" => {
                pick(ui, tx, "cst-theme", tx.t("cst.theme"), &mut self.theme, &THEMES, "box.pat.");
            }
            _ => {}
        }
        if self.design == "holes" {
            num(ui, tx.t("box.patSize"), &mut self.o.hole, 4.0, 60.0, 0.5, "mm");
            num(ui, tx.t("box.patWeb"), &mut self.o.web, 1.0, 20.0, 0.5, "mm");
        }
        check(ui, tx.t("cst.ring"), &mut self.o.ring);
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 2.0, 15.0, 0.1, "mm");
        check(ui, tx.t("cst.holder"), &mut self.o.holder);
        if self.o.holder {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
        hint(ui, tx.t("cst.wet"));
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.5, elev: 0.6, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let Some(m) = self.made(c, tool, &mut warn) else {
            return Out { warn: vec![tx.t("osg.warnCalc")], ..Out::default() };
        };
        let (o, f, min) = (&self.o, |v: f64| to_fixed(v, 1), least(c.mode));
        if self.design == "names" && self.words.text.trim().is_empty() {
            warn.push(tx.t("cst.warnNames"));
        }
        if self.design == "holes" {
            if m.holes == 0 {
                warn.push(tx.t("cst.warnHoles"));
            } else if o.web < min - 1e-9 {
                warn.push(tx.tv("lmp.warnWeb", &[("v", f(min))]));
            }
        }
        if o.holder && tool > o.t + o.play + 1e-6 {
            warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let mut info = vec![tx.tv("cst.info", &[("n", n.clone()), ("k", o.n.to_string()), ("s", f(o.size))])];
        if o.holder {
            info.push(tx.tv("cst.build", &[("h", f(m.high))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("cst.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_set_can_be_cut() {
        let tx = Texts::new("de");
        for (s, shape) in super::super::forms(&SHAPES, &MORE).into_iter().enumerate() {
            // jede Form mit jedem siebten Motiv, reihum versetzt: so kommt jedes Motiv auf mehrere Formen
            for (i, theme) in THEMES.iter().enumerate().filter(|(i, _)| (i + s) % 7 == 0) {
                let design = DESIGNS[i % 4];
                let (mode, tool) = if i % 3 == 0 { ("mill", Some(2.0)) } else { ("laser", None) };
                let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode, tool_d: tool };
                let mut g = CoasterSet::default();
                g.load(&format!(r#"{{"shape":"{shape}","theme":"{theme}","design":"{design}","n":{},"text":"Anna, Großvater; Bo"}}"#, 2 + i % 6));
                let m = g.made(&c, tool.unwrap_or(0.0), &mut vec![]).unwrap();
                let name = format!("{shape} {theme} {design}");
                super::super::build3d::check_kit(&name, &m.pieces, g.o.t);
                // Boden und Pfosten: einer je Seite, beim Herz oben zwei
                let posts = m.pieces.last().unwrap().at.len();
                assert!((4..=9).contains(&posts) && (posts == 4 || MORE.contains(&shape)), "{name}: {posts}");
                assert_eq!(g.build(&c).parts.len(), 2 + i % 6 + 1 + posts, "{name}");
                assert!(design == "plain" || design == "holes" || m.pieces[..2].iter().all(|p| !p.marks.is_empty()), "{name}");
            }
        }
    }
    #[test]
    fn twelve_long_names_are_kept() {
        let names = ["Alexandra", "Bernhard", "Charlotte", "Dominik", "Elisabeth", "Friedrich", "Gabriele", "Heinrich", "Ingeborg", "Johannes", "Katharina", "Leopold"].join(", ");
        let mut g = CoasterSet::default();
        g.load(&json!({ "design": "names", "n": 12, "text": names }).to_string());
        let mut h = CoasterSet::default();
        h.load(&g.save());
        assert_eq!(h.words.text, names);
        let tx = Texts::new("de");
        let m = h.made(&Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None }, 0.0, &mut vec![]).unwrap();
        // der letzte Name ist ein anderer als der erste
        assert!(m.pieces[..12].iter().all(|p| !p.marks.is_empty()) && m.pieces[0].marks != m.pieces[11].marks);
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [800.0, 600.0], mode: "laser", tool_d: None };
        assert!(CoasterSet::default().build(&c).warn.is_empty(), "{:?}", CoasterSet::default().build(&c).warn);
        for (set, key) in [(r#"{"design":"names"}"#, "cst.warnNames"), (r#"{"design":"holes","hole":60,"size":60}"#, "cst.warnHoles"), (r#"{"design":"holes","web":1}"#, "lmp.warnWeb")] {
            let mut g = CoasterSet::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
