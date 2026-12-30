//! TISCHKARTEN – Fenster zur Rechnung aus core/src/placecard.rs, Anhänger für Flaschen aus napkinring.rs
use super::boxkit::hint;
use super::build3d::{laid, tiles, view, Words};
use super::one_sign::least;
use super::platelist::{bed_warnings, count, take_count};
use super::wall_clock::WREATH;
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::boxpattern::tile;
use crate::contours::{around, ALL};
use crate::flatkit::{moved, span};
use crate::jsmath::to_fixed;
use crate::kit::{Piece, Place};
use crate::napkinring;
use crate::placecard::{card, foot, glass, Glass, Opts, SHAPES, SPOTS, FORMS};
use crate::polyclip::Multi;
use eframe::egui;
use serde_json::{json, Value};

const KINDS: [&str; 4] = ["name", "table", "glass", "bottle"];
/// Zeichen der Liste, Karten im ganzen und in der 3D-Ansicht
const LONG: usize = 2000;
const MANY: usize = 150;
const SEEN: usize = 12;

pub struct PlaceCard {
    pub o: Opts,
    kind: String,
    names: String,
    /// Tischnummern von … bis und das Wort darüber (`text` in `words`)
    from: usize,
    to: usize,
    /// Höhe der Schrift
    h: f64,
    theme: String,
    /// Anhänger am Glas: Form, Größe, Dicke des Stiels
    form: String,
    w: f64,
    stem: f64,
    /// Anhänger für Flaschen: Form, Loch, Holz darum
    tag: String,
    hole: f64,
    rim: f64,
    words: Words,
}
/// diese Motive erkennt man als bloßen Umriss oben auf der Karte kaum; das Thema hat dort noch ein zweites
const FLAT: [&str; 3] = ["bat", "butterfly", "fish"];
/// Motive des Themas für diesen Platz
fn motifs(theme: &str, spot: &str) -> Vec<Vec<[f64; 2]>> {
    if spot != "top" {
        return tiles(theme);
    }
    crate::boxpattern::theme(theme).map(|t| t.0.iter().filter(|s| !FLAT.contains(s)).filter_map(|s| crate::boxpattern::tile(s)).collect()).unwrap_or_default()
}

impl Default for PlaceCard {
    fn default() -> Self {
        PlaceCard {
            o: Opts { shape: "plate".into(), margin: 6.0, radius: 5.0, motif: vec![], size: 20.0, spot: "top".into(), open: false, link: 1.5, feet: 1, fl: 34.0, fh: 14.0, t: 3.0, play: 0.1, tool: 0.0 },
            kind: "name".into(),
            names: String::new(),
            from: 1,
            to: 8,
            h: 12.0,
            theme: "love".into(),
            form: "heart".into(),
            w: 62.0,
            stem: 8.0,
            tag: "heart".into(),
            hole: 32.0,
            rim: 10.0,
            words: Words { bold: true, ..Words::new("") },
        }
    }
}
/// Karten (je Karte die Karte und ihre Füße), größte Breite und Höhe, lose Teile, dünnste Stelle
#[derive(Default)]
struct Cards {
    pieces: Vec<Piece>,
    size: [f64; 2],
    loose: usize,
    thin: f64,
    all: usize,
}
impl PlaceCard {
    /// flache Anhänger statt Karten mit Fuß
    fn tags(&self) -> bool {
        self.kind == "glass" || self.kind == "bottle"
    }
    fn list(&self, c: &Ctx) -> Vec<String> {
        if self.kind == "table" {
            return (self.from..=self.to.max(self.from)).map(|n| n.to_string()).collect();
        }
        let cut = |s: &str| -> Vec<String> { s.split(super::COMMAS_LINES).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect() };
        let own = cut(&self.names);
        if own.is_empty() { cut(&c.tx.t("tkt.sample")) } else { own }
    }
    /// `most` = so viele Karten höchstens
    fn made(&self, c: &Ctx, tool: f64, most: usize, warn: &mut Vec<String>) -> Option<Cards> {
        let names = self.list(c);
        // ausgeschnittene Buchstaben rücken auseinander, damit die Stege dazwischen halten
        let apart = |h: f64| if !self.tags() && self.o.open { (least(c.mode) + 0.3 - 0.08 * h).max(0.04 * h) } else { 0.0 };
        let mut areas: Vec<Multi> = names.iter().take(MANY).map(|s| self.words.area_wide(c.tx, s, [self.h, apart(self.h)], warn)).collect();
        let mut out = Cards { thin: f64::MAX, all: names.len(), ..Default::default() };
        let line = self.words.text.trim();
        if self.kind == "table" && !line.is_empty() {
            // das Wort steht über der Nummer
            let word = self.words.area_wide(c.tx, line, [0.42 * self.h, apart(0.42 * self.h)], warn);
            if !word.is_empty() {
                let w = span(&word);
                for a in areas.iter_mut().filter(|a| !a.is_empty()) {
                    let b = span(a);
                    a.extend(moved(&word, [(b[0] + b[2] - w[0] - w[2]) / 2.0, b[3] + 0.35 * self.h - w[1]]));
                }
            }
        }
        // alle Karten gleich groß: so breit wie der längste Name, so hoch wie der höchste
        let size = areas.iter().filter(|a| !a.is_empty()).map(span).fold([10.0_f64, self.h], |m, b| [m[0].max(b[2] - b[0]), m[1].max(b[3] - b[1])]);
        // für die 3D-Ansicht in Reihen hintereinander
        let per = (names.len().min(most) as f64).sqrt().ceil().max(1.0) as usize;
        if self.kind == "bottle" {
            let r = self.hole.max(tool) / 2.0 + self.rim;
            let form = if self.tag == "round" { crate::flatkit::circle([0.0; 2], r) } else { around(&self.tag, r)? };
            let m = napkinring::build(&napkinring::Opts { form, hole: self.hole, rim: self.rim, n: 1, band: (0.44 * self.hole).clamp(12.0, 26.0), t: self.o.t, tool }).ok()?;
            let (area, f) = (&m.pieces[0].area, m.text?);
            let b = span(area);
            out.size = [b[2] - b[0], b[3] - b[1]];
            // alle Namen gleich groß, der längste füllt das Band
            let k = ((f[2] - f[0]) / size[0]).min((f[3] - f[1]) / size[1]);
            for (i, a) in areas.iter().take(most).enumerate() {
                let at = [(i % per) as f64 * (out.size[0] + 12.0) - b[0], (i / per) as f64 * -(out.size[1] + 12.0) - b[1], 0.0];
                let mut p = Piece::new("bottleTag", area.clone(), vec![Place::flat(at)]);
                if !a.is_empty() {
                    let s = span(a);
                    let big: Multi = a.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect()).collect();
                    p.marks = moved(&big, [(f[0] + f[2] - (s[0] + s[2]) * k) / 2.0, (f[1] + f[3] - (s[1] + s[3]) * k) / 2.0]);
                }
                out.pieces.push(p);
            }
            return Some(out);
        }
        if self.kind == "glass" {
            let (area, f) = glass(&Glass { form: tile(&self.form)?, w: self.w, stem: self.stem, web: least(c.mode).max(3.0), tool }, size[0] / size[1]).ok()??;
            let b = span(&area);
            out.size = [b[2] - b[0], b[3] - b[1]];
            for (i, a) in areas.iter().take(most).enumerate() {
                let at = [(i % per) as f64 * (out.size[0] + 12.0) - b[0], (i / per) as f64 * -(out.size[1] + 12.0) - b[1], 0.0];
                let mut p = Piece::new("glassTag", area.clone(), vec![Place::flat(at)]);
                if !a.is_empty() {
                    let (s, k) = (span(a), (f[2] - f[0]) / size[0]);
                    let big: Multi = a.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect()).collect();
                    p.marks = moved(&big, [(f[0] + f[2] - (s[0] + s[2]) * k) / 2.0, (f[1] + f[3] - (s[1] + s[3]) * k) / 2.0]);
                }
                out.pieces.push(p);
            }
            return Some(out);
        }
        let shapes = motifs(&self.theme, &self.o.spot);
        let base = foot(&Opts { tool, ..self.o.clone() }).ok()?;
        out.thin = crate::flatkit::thinnest(&base).map_or(f64::MAX, |t| t.0);
        let mut made = vec![];
        for (i, a) in areas.iter().take(most).enumerate() {
            let motif = if shapes.is_empty() { vec![] } else { shapes[i % shapes.len()].clone() };
            let q = card(&Opts { tool, motif, ..self.o.clone() }, a, size[0], size[1]).ok()?;
            out.size = [out.size[0].max(q.size[0]), out.size[1].max(q.size[1])];
            out.loose += q.loose;
            out.thin = q.thin.map_or(out.thin, |t| out.thin.min(t.0));
            made.push(q);
        }
        for (i, q) in made.into_iter().enumerate() {
            let (x, y) = ((i % per) as f64 * (out.size[0] + 15.0), (i / per) as f64 * (self.o.fl + 25.0));
            let mut p = Piece::new("tableCard", q.area, vec![Place::front([x, y, 0.0])]);
            p.marks = q.marks;
            out.pieces.push(p);
            let t = self.o.t;
            out.pieces.push(Piece::new("cardFoot", base.clone(), q.feet.iter().map(|f| Place::side([x + f - t / 2.0, y - t / 2.0, 0.0])).collect()));
        }
        Some(out)
    }
}

impl Generator for PlaceCard {
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "placeCard"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_place_card"
    }
    fn title_key(&self) -> &'static str {
        "tkt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("tkt.desc")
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
        take_enum(&s, "theme", &mut self.theme, &WREATH);
        take_enum(&s, "form", &mut self.form, &FORMS);
        take_enum(&s, "tag", &mut self.tag, &super::forms(&["round"], &ALL));
        take_text(&s, "names", &mut self.names, LONG);
        take_count(&s, "from", &mut self.from, 0, 999);
        take_count(&s, "to", &mut self.to, 0, 999);
        let o = &mut self.o;
        take_enum(&s, "shape", &mut o.shape, &SHAPES);
        take_enum(&s, "spot", &mut o.spot, &SPOTS);
        take_count(&s, "feet", &mut o.feet, 1, 2);
        for (k, v, lo, hi) in [("h", &mut self.h, 4.0, 120.0), ("w", &mut self.w, 25.0, 200.0), ("stem", &mut self.stem, 4.0, 25.0), ("hole", &mut self.hole, 18.0, 60.0), ("rim", &mut self.rim, 5.0, 40.0), ("margin", &mut o.margin, 2.0, 60.0), ("radius", &mut o.radius, 0.0, 60.0), ("size", &mut o.size, 6.0, 200.0),
            ("link", &mut o.link, 0.8, 10.0), ("fl", &mut o.fl, 15.0, 200.0), ("fh", &mut o.fh, 8.0, 60.0), ("t", &mut o.t, 1.5, 12.0), ("play", &mut o.play, 0.0, 1.0)] {
            take_num(&s, k, v, lo, hi);
        }
        take_bool(&s, "open", &mut o.open);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "kind": self.kind, "names": self.names, "from": self.from, "to": self.to, "h": self.h, "theme": self.theme, "form": self.form, "w": self.w, "stem": self.stem, "tag": self.tag, "hole": self.hole, "rim": self.rim, "shape": o.shape, "margin": o.margin,
            "radius": o.radius, "size": o.size, "spot": o.spot, "open": o.open, "link": o.link, "feet": o.feet, "fl": o.fl, "fh": o.fh, "t": o.t, "play": o.play });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "template");
        pick(ui, tx, "tkt-kind", tx.t("crk.kind"), &mut self.kind, &KINDS, "tkt.kind.");
        let tag = self.tags();
        super::form::card(ui, tx, "text");
        if self.kind == "table" {
            count(ui, tx.t("tkt.from"), &mut self.from, 0, 999);
            count(ui, tx.t("tkt.to"), &mut self.to, 0, 999);
            super::deco_text(ui, tx, tx.t("tkt.line"), &mut self.words.text, 30, "");
        } else {
            ui.label(tx.t("gst.names"));
            ui.add_sized([super::form::COL, 90.0], egui::TextEdit::multiline(&mut self.names).char_limit(LONG));
            ui.end_row();
            hint(ui, tx.t("tkt.namesHint"));
        }
        self.words.font_fields(ui, tx, "tkt");
        if self.kind == "bottle" {
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "tkt-tag", tx.t("cst.shape"), &mut self.tag, &super::forms(&["round"], &ALL), "cst.shape.");
            num(ui, tx.t("tkt.hole"), &mut self.hole, 18.0, 60.0, 0.5, "mm");
            hint(ui, tx.t("tkt.holeHint"));
            num(ui, tx.t("pst.rim"), &mut self.rim, 5.0, 40.0, 0.5, "mm");
        } else if tag {
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "tkt-form", tx.t("cst.shape"), &mut self.form, &FORMS, "tlt.form.");
            num(ui, tx.t("tlt.size"), &mut self.w, 25.0, 200.0, 1.0, "mm");
            num(ui, tx.t("tkt.stem"), &mut self.stem, 4.0, 25.0, 0.5, "mm");
            hint(ui, tx.t("tkt.stemHint"));
        } else {
            num(ui, tx.t("gst.h"), &mut self.h, 4.0, 120.0, 0.5, "mm");
            let o = &mut self.o;
            check(ui, tx.t("gst.open"), &mut o.open);
            if o.open {
                num(ui, tx.t("osg.link"), &mut o.link, 0.8, 10.0, 0.1, "mm");
            }
            super::form::card(ui, tx, "shape");
            pick(ui, tx, "tkt-shape", tx.t("tkt.shape"), &mut o.shape, &SHAPES, "tkt.shape.");
            num(ui, tx.t("gst.margin"), &mut o.margin, 2.0, 60.0, 0.5, "mm");
            if ["plate", "ticket"].contains(&o.shape.as_str()) {
                num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 60.0, 0.5, "mm");
            }
            super::form::card(ui, tx, "deco");
            pick(ui, tx, "tkt-spot", tx.t("tkt.spot"), &mut o.spot, &SPOTS, "tkt.spot.");
            if o.spot != "none" {
                pick(ui, tx, "tkt-theme", tx.t("cst.theme"), &mut self.theme, &WREATH, "box.pat.");
                num(ui, tx.t("sto.size"), &mut o.size, 6.0, 200.0, 1.0, "mm");
            }
            super::form::card(ui, tx, "mount");
            count(ui, tx.t("tkt.feet"), &mut o.feet, 1, 2);
            num(ui, tx.t("tkt.fl"), &mut o.fl, 15.0, 200.0, 1.0, "mm");
            num(ui, tx.t("tkt.fh"), &mut o.fh, 8.0, 60.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "fit");
        num(ui, tx.t("box.t"), &mut self.o.t, 1.5, 12.0, 0.1, "mm");
        if !tag {
            num(ui, tx.t("ds.play"), &mut self.o.play, 0.0, 1.0, 0.05, "mm");
            hint(ui, tx.t("gen.fitHint"));
        }
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.4, elev: if self.tags() { 1.1 } else { 0.45 }, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        Some((view(&self.made(c, 0.0, SEEN, &mut vec![]).unwrap_or_default().pieces), self.o.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
        let (o, tag, f, min) = (&self.o, self.tags(), |v: f64| to_fixed(v, 0), least(c.mode));
        let Some(m) = self.made(c, tool, MANY, &mut warn) else {
            if self.kind == "bottle" {
                return Out { warn: vec![tx.tv("pst.warnRim", &[("v", f(napkinring::least(o.t).ceil()))])], ..Out::default() };
            }
            return Out { warn: vec![tx.t(if tag { "tkt.warnSmall" } else { "osg.warnCalc" })], ..Out::default() };
        };
        if m.all > MANY {
            warn.push(tx.tv("tkt.warnMany", &[("n", MANY.to_string())]));
        }
        if m.loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", m.loose.to_string())]));
        }
        if !tag {
            if m.thin < min - 0.05 {
                warn.push(tx.tv("tkt.warnThin", &[("w", to_fixed(m.thin, 1)), ("min", to_fixed(min, 1))]));
            }
            if o.fl < 0.45 * m.size[1] {
                warn.push(tx.tv("tkt.warnTip", &[("h", f(m.size[1])), ("v", f((0.45 * m.size[1]).ceil()))]));
            }
            if tool > o.t + o.play + 1e-6 {
                warn.push(tx.tv("sw.warn.tool", &[("s", to_fixed(o.t + o.play, 2))]));
            }
        }
        let l = laid(tx, &m.pieces, c.bed);
        warn.extend(bed_warnings(tx, &l));
        let n = l.parts.len().to_string();
        let k = m.all.min(MANY);
        let mut info = vec![tx.tv(if tag { "tkt.infoGlass" } else { "tkt.info" }, &[("n", n.clone()), ("k", k.to_string()), ("w", f(m.size[0])), ("h", f(m.size[1]))])];
        if k > SEEN {
            info.push(tx.tv("tkt.seen", &[("n", SEEN.to_string())]));
        }
        info.push(tx.t(if self.kind == "bottle" { "tkt.build.bottle" } else if tag { "tkt.build.glass" } else { "tkt.build.card" }));
        Out { layout: Layout::Keep, info, warn, done: tx.tv("sto.done", &[("n", n)]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    /// oben auf der Karte nur Motive, die man am Umriss erkennt; jedes Thema behält mindestens eines
    #[test]
    fn every_theme_keeps_a_motif_on_top() {
        for theme in &WREATH[1..] {
            let (top, left) = (motifs(theme, "top").len(), motifs(theme, "left").len());
            let flat = crate::boxpattern::theme(theme).unwrap().0.iter().filter(|s| FLAT.contains(s)).count();
            assert!(top > 0 && left == tiles(theme).len() && top + flat == left, "{theme}: {top} {left}");
        }
        assert!(motifs("none", "top").is_empty() && motifs("none", "left").is_empty());
    }

    #[test]
    fn every_place_card_can_be_cut() {
        let tx = Texts::new("de");
        let bad = std::cell::RefCell::new(vec![]);
        let go = |set: String, i: usize| {
            let (mode, tool) = if i % 2 == 0 { ("laser", None) } else { ("mill", Some(2.0)) };
            let c = Ctx { tx: &tx, bed: [1200.0, 1200.0], mode, tool_d: tool };
            let mut g = PlaceCard::default();
            g.load(&set);
            let m = g.made(&c, tool.unwrap_or(0.0), MANY, &mut vec![]).unwrap();
            super::super::build3d::check_kit(&set, &m.pieces, g.o.t);
            let o = g.build(&c);
            // mit dem Fräser sind Schneeflocke, Laub und andere feine Motive bei 24 mm zu schmal, das sagt das Fenster
            let fine = mode == "mill" && ["winter", "autumn", "polar", "ocean", "dinos", "fruit", "kitchen", "sport", "knights", "baby", "lilies"].iter().any(|s| set.contains(s)) && o.warn.len() == 1 && o.warn[0].contains("dünnste");
            if !o.warn.is_empty() && !fine {
                bad.borrow_mut().push(format!("{set}: {:?}", o.warn));
            }
            let mut h = PlaceCard::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
            m
        };
        for (i, theme) in WREATH.iter().enumerate() {
            for (j, shape) in SHAPES.iter().enumerate() {
                let (k, spot) = (i + j, SPOTS[(i + j) % 3]);
                let m = go(format!(r#"{{"theme":"{theme}","shape":"{shape}","spot":"{spot}","names":"Emma, Jörg\nOpa Bob","h":20,"margin":7,"open":{},"link":3.2,"feet":{},"size":24,"fl":50}}"#, k % 2 == 0, 1 + k % 2), k);
                // drei Karten mit Füßen, alle gleich breit
                assert_eq!((m.pieces.len(), m.loose), (6, 0));
                let wide: Vec<f64> = m.pieces.iter().step_by(2).map(|p| span(&p.area)[2]).collect();
                assert!(wide.iter().all(|w| (w - wide[0]).abs() < 0.01), "{theme} {shape} {spot}: {wide:?}");
            }
        }
        for (i, form) in FORMS.iter().enumerate() {
            let m = go(format!(r#"{{"kind":"glass","form":"{form}"}}"#), i);
            assert!(m.pieces.iter().all(|p| !p.marks.is_empty()), "{form}");
        }
        for (i, tag) in super::super::forms(&["round"], &ALL).iter().enumerate() {
            let m = go(format!(r#"{{"kind":"bottle","tag":"{tag}","names":"Emma, Opa Bob"}}"#), i);
            assert!(m.pieces.len() == 2 && m.pieces.iter().all(|p| p.area[0].len() == 2 && !p.marks.is_empty()), "{tag}");
        }
        assert_eq!(go(r#"{"kind":"table","from":3,"to":9,"text":"Tisch","h":30,"theme":"none","fl":40}"#.into(), 0).pieces.len(), 14);
        // der Abstand zwischen Punkten und Buchstabe im ö ist bei 20 mm Schrift breit genug
        assert!(bad.borrow().is_empty(), "{:#?}", bad.borrow());
    }
    #[test]
    fn every_limit_is_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [1600.0, 1200.0], mode: "mill", tool_d: Some(2.0) };
        assert!(PlaceCard::default().build(&c).warn.is_empty(), "{:?}", PlaceCard::default().build(&c).warn);
        let many = format!(r#"{{"names":"{}","h":4,"spot":"none"}}"#, "A,".repeat(155));
        for (set, key) in [(many.as_str(), "tkt.warnMany"), (r#"{"open":true,"link":0.8,"names":"BOB"}"#, "tkt.warnThin"), (r#"{"fl":16}"#, "tkt.warnTip"), (r#"{"t":1.5}"#, "sw.warn.tool"), (r#"{"kind":"glass","w":25,"stem":12}"#, "tkt.warnSmall"),
            (r#"{"kind":"bottle","rim":5,"t":6}"#, "pst.warnRim")] {
            let mut g = PlaceCard::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
