//! WÖRTER-BILD – Fenster zur Rechnung `collage()` aus core/src/wordcollage.rs: Wörter, Schrift, Form, Größen und Stege. Die
//! Umrisse der Wörter kommen aus der Schriftdatei (fontlib.rs), einmal je Wort und Schrift gerechnet.
use super::boxkit::{area_lines, hint};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Line, Out, Part};
use crate::fontlib::{self, Fail};
use crate::jsmath::to_fixed;
use crate::polyclip::Multi;
use crate::textshape::{FALLBACK_FONT, SINGLE_LINE_FONT};
use crate::wordcollage::{collage, CollageOptions, KINDS, MAX_WORDS, MORE, SHAPES};
use eframe::egui;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

/// so viele Zeichen fasst das Feld
const TEXT_MAX: usize = 1000;
/// dünnere Striche brechen beim Ausschneiden leicht
const THIN: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub words: String,
    pub font: String,
    pub bold: bool,
    pub upper: bool,
    pub c: CollageOptions,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            words: "Family\nLove\nHome\nHappy\nTogether\nLaugh\nDream\nSmile\nHope\nJoy".into(),
            font: "Poppins".into(),
            bold: true,
            upper: true,
            c: CollageOptions {
                shape: "heart".into(),
                w: 240.0,
                h: 220.0,
                kind: "joined".into(),
                frame: 6.0,
                gap: 1.5,
                min: 7.0,
                bridge: 1.6,
                mix: 60.0,
                upright: true,
                fill: true,
                seed: 1,
            },
        }
    }
}

impl Opts {
    /// die Wörter in ihrer Reihenfolge: je Zeile oder mit Komma getrennt
    fn list(&self, lang: &str) -> Vec<String> {
        let one = |w: &str| {
            let w = w.split_whitespace().collect::<Vec<_>>().join(" ");
            if self.upper { crate::texts::upper(lang, &w) } else { w }
        };
        self.words.split(['\n', ',', ';']).map(one).filter(|w| !w.is_empty()).take(MAX_WORDS).collect()
    }
    /// Die Einzellinien-Schrift hat keine Flächen: dafür steht die Ersatzschrift
    fn face(&self) -> &str {
        if self.font == SINGLE_LINE_FONT { FALLBACK_FONT } else { &self.font }
    }
}

type Key = (String, String, bool);

#[derive(Default)]
pub struct WordArt {
    pub o: Opts,
    cache: RefCell<HashMap<Key, (Multi, bool)>>,
}

impl WordArt {
    fn outline(&self, w: &str) -> Result<(Multi, bool), Fail> {
        let key = (w.to_string(), self.o.face().to_string(), self.o.bold);
        if let Some(hit) = self.cache.borrow().get(&key) {
            return Ok(hit.clone());
        }
        let (v, missing) = fontlib::plate_text(w, &key.1, key.2, 140.0)?;
        let t: crate::ornament::OrnamentText = serde_json::from_value(v).unwrap_or_default();
        let mut c = self.cache.borrow_mut();
        if c.len() > 300 {
            c.clear();
        }
        c.insert(key, (t.area.clone(), missing));
        Ok((t.area, missing))
    }
}

impl Generator for WordArt {
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "wordArt"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_word_art"
    }
    fn title_key(&self) -> &'static str {
        "wa.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("wa.desc")
    }
    fn place_key(&self) -> &'static str {
        "wt.place"
    }
    fn reset(&mut self) {
        self.o = Opts::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = Opts::default();
        let o = &mut self.o;
        take_text(&s, "words", &mut o.words, TEXT_MAX);
        take_text(&s, "font", &mut o.font, 300);
        take_bool(&s, "bold", &mut o.bold);
        take_bool(&s, "upper", &mut o.upper);
        let c = &mut o.c;
        take_enum(&s, "shape", &mut c.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "kind", &mut c.kind, &KINDS);
        take_num(&s, "w", &mut c.w, 40.0, 2000.0);
        take_num(&s, "h", &mut c.h, 40.0, 2000.0);
        take_num(&s, "frame", &mut c.frame, 0.0, 100.0);
        take_num(&s, "gap", &mut c.gap, 0.3, 30.0);
        take_num(&s, "min", &mut c.min, 2.0, 200.0);
        take_num(&s, "bridge", &mut c.bridge, 0.5, 20.0);
        take_num(&s, "mix", &mut c.mix, 0.0, 100.0);
        take_bool(&s, "upright", &mut c.upright);
        take_bool(&s, "fill", &mut c.fill);
        let mut seed = c.seed as f64;
        take_num(&s, "seed", &mut seed, 0.0, u32::MAX as f64);
        c.seed = seed as u32;
    }
    fn save(&self) -> String {
        let (o, c) = (&self.o, &self.o.c);
        json!({
            "words": o.words, "font": o.font, "bold": o.bold, "upper": o.upper, "shape": c.shape, "kind": c.kind, "w": c.w, "h": c.h,
            "frame": c.frame, "gap": c.gap, "min": c.min, "bridge": c.bridge, "mix": c.mix, "upright": c.upright, "fill": c.fill, "seed": c.seed,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "text");
        ui.label(tx.t("wa.words"));
        ui.add_sized([super::form::COL, 110.0], egui::TextEdit::multiline(&mut o.words).char_limit(TEXT_MAX));
        ui.end_row();
        hint(ui, tx.t("wa.wordsHint"));
        ui.label(tx.t("wa.font"));
        crate::textwin::font_combo(ui, tx, "wa-font", &mut o.font);
        ui.end_row();
        check(ui, tx.t("wa.bold"), &mut o.bold);
        check(ui, tx.t("wa.upper"), &mut o.upper);
        super::form::card(ui, tx, "shape");
        pick(ui, tx, "wa-shape", tx.t("wa.shape"), &mut o.c.shape, &super::forms(&SHAPES, &MORE), "wa.shape.");
        num(ui, tx.t("wa.w"), &mut o.c.w, 40.0, 2000.0, 1.0, "mm");
        num(ui, tx.t("wa.h"), &mut o.c.h, 40.0, 2000.0, 1.0, "mm");
        pick(ui, tx, "wa-kind", tx.t("wa.kind"), &mut o.c.kind, &KINDS, "wa.kind.");
        let joined = o.c.kind == "joined";
        num(ui, tx.t(if joined { "wa.frame" } else { "wa.margin" }), &mut o.c.frame, 0.0, 100.0, 0.5, "mm");
        super::form::card(ui, tx, "layout");
        num(ui, tx.t("wa.mix"), &mut o.c.mix, 0.0, 100.0, 1.0, "%");
        num(ui, tx.t("wa.min"), &mut o.c.min, 2.0, 200.0, 0.5, "mm");
        num(ui, tx.t("wa.gap"), &mut o.c.gap, 0.3, 30.0, 0.1, "mm");
        if joined {
            num(ui, tx.t("wa.bridge"), &mut o.c.bridge, 0.5, 20.0, 0.1, "mm");
        }
        check(ui, tx.t("wa.upright"), &mut o.c.upright);
        check(ui, tx.t("wa.fill"), &mut o.c.fill);
        if super::form::wide(ui, "wa-dice", |ui| ui.button(tx.t("wt.dice")).clicked()) {
            o.c.seed = super::random_seed() as u32;
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let list = o.list(&tx.lang);
        let (mut words, mut warn, mut missing) = (vec![], vec![], false);
        for w in &list {
            match self.outline(w) {
                Ok((m, miss)) => {
                    missing |= miss;
                    words.push(m);
                }
                Err(e) => {
                    warn.push(match e {
                        Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                        _ => tx.t("nat.fontsMissing"),
                    });
                    return Out { warn, ..Default::default() };
                }
            }
        }
        if words.iter().all(|w| w.is_empty()) {
            return Out { info: vec![tx.t("wa.empty")], warn, ..Default::default() };
        }
        if missing {
            warn.push(tx.tv("text.fontMissing", &[("font", o.font.clone()), ("fallback", FALLBACK_FONT.into())]));
        }
        let r = collage(&o.c, &words);
        let joined = o.c.kind == "joined";
        if !r.left_out.is_empty() {
            let l: Vec<&str> = r.left_out.iter().map(|i| list[*i].as_str()).collect();
            warn.push(tx.tv("wa.leftOut", &[("w", l.join(", "))]));
        }
        if r.words.is_empty() {
            return Out { warn, ..Default::default() };
        }
        let mut lines = area_lines(&r.area, [0.0, 0.0]);
        if joined {
            if r.area.len() > 1 {
                warn.push(tx.t("wa.loose"));
            }
            if r.thin < THIN {
                warn.push(tx.tv("wa.warnThin", &[("w", to_fixed(r.thin, 1))]));
            }
            if let Some(d) = c.tool_d.filter(|d| c.mode == "mill" && *d > o.c.gap) {
                warn.push(tx.tv("wa.warnTool", &[("tool", to_fixed(d, 1)), ("gap", to_fixed(o.c.gap, 1))]));
            }
        } else {
            for l in &mut lines {
                l.mode = "engraveArea";
            }
            lines.extend(area_lines(&r.plate, [0.0, 0.0]).into_iter().map(|l| Line { mode: "outside", ..l }));
        }
        let small = r.words.iter().map(|w| w.size).fold(f64::MAX, f64::min);
        let mut info = vec![tx.tv("wa.info", &[("n", r.words.len().to_string()), ("a", to_fixed(r.words[0].size, 1)), ("b", to_fixed(small, 1))])];
        if joined {
            info.push(tx.tv("wa.links", &[("n", r.links.to_string())]));
        }
        Out { parts: vec![Part { lines, label: tx.t("wa.title") }], info, warn, done: tx.tv("wa.done", &[("n", r.words.len().to_string())]), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx<'a>(tx: &'a Texts, mode: &'a str) -> Ctx<'a> {
        Ctx { tx, bed: [600.0, 400.0], mode, tool_d: (mode == "mill").then_some(3.0) }
    }

    #[test]
    fn one_piece_from_real_letters() {
        let tx = Texts::new("en");
        let mut g = WordArt::default();
        let t = std::time::Instant::now();
        let o = g.build(&ctx(&tx, "laser"));
        println!("build {:?}, {} lines, {:?} {:?}", t.elapsed(), o.parts[0].lines.len(), o.info, o.warn);
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        // ein Umriss außen, sonst nur Löcher
        let l = &o.parts[0].lines;
        assert_eq!(l.iter().filter(|l| l.mode == "outside").count(), 1);
        assert!(l.len() > 30 && l[1..].iter().all(|l| l.mode == "inside" && l.closed));
        // Fräser breiter als der Abstand: es steht da
        let w = g.build(&ctx(&tx, "mill")).warn;
        assert!(w.len() == 1 && w[0].contains("3.0") && w[0].contains("1.5"), "{w:?}");
        g.o.c.kind = "engrave".into();
        let o = g.build(&ctx(&tx, "mill"));
        assert!(o.warn.is_empty() && o.info.len() == 1);
        assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1);
        assert!(o.parts[0].lines.iter().filter(|l| l.mode == "engraveArea").count() > 60);
    }

    /// Schreibschrift, Umlaute, Punkte auf dem i und verschachtelte Ringe: es bleibt ein Stück
    #[test]
    fn capitals_follow_the_language() {
        let mut g = WordArt::default();
        g.o.words = "izmir, ışık".into();
        g.o.upper = true;
        assert_eq!(g.o.list("tr"), ["İZMİR", "IŞIK"]);
        assert_eq!(g.o.list("de"), ["IZMIR", "IŞIK"]);
    }

    #[test]
    fn other_fonts_stay_one_piece() {
        let tx = Texts::new("de");
        for (font, upper) in [("Great Vibes", false), ("Open Sans", false), ("Pacifico", false), ("Poppins", true), (SINGLE_LINE_FONT, false)] {
            for shape in ["rect", "star"] {
                let mut g = WordArt::default();
                (g.o.font, g.o.upper) = (font.into(), upper);
                g.o.words = "Glück, Familie; Öffnen\nviel  Spaß\nLiebe, §%&, Äpfel".into();
                g.o.c.shape = shape.into();
                assert_eq!(g.o.list("de").len(), 7);
                let o = g.build(&ctx(&tx, "laser"));
                assert!(o.ok() && !o.warn.iter().any(|w| *w == tx.t("wa.loose")), "{font} {shape}: {:?}", o.warn);
                assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1, "{font} {shape}");
            }
        }
    }

    #[test]
    fn values_come_back_and_limits_hold() {
        let tx = Texts::new("en");
        let mut g = WordArt::default();
        g.load(r#"{"words":"a,b","shape":"cloud","kind":"engrave","w":300,"seed":4000000000,"gap":-3,"min":"x","upright":false}"#);
        assert_eq!((g.o.c.shape.as_str(), g.o.c.w, g.o.c.seed, g.o.c.gap, g.o.c.min, g.o.c.upright), ("cloud", 300.0, 4_000_000_000, 1.5, 7.0, false));
        let mut h = WordArt::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        g.o.words = " , ;\n".into();
        let o = g.build(&ctx(&tx, "laser"));
        assert!(!o.ok() && o.info == [tx.t("wa.empty")]);
        // viel zu groß für die Form: sagen, welche Wörter fehlen
        g.load(r#"{"words":"alpha,beta,gamma","w":60,"h":40,"min":12}"#);
        let o = g.build(&ctx(&tx, "laser"));
        assert!(o.warn.iter().any(|w| w.contains("GAMMA")), "{:?}", o.warn);
    }
}
