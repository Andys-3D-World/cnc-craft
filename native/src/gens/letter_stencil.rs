//! SCHRIFTSCHABLONE – Fenster zur Rechnung aus core/src/letterstencil.rs
use super::boxkit::{area_lines, hint};
use super::build3d::Words;
use super::one_sign::least;
use super::platelist::{bed_warnings, lay};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::contours::{contour, ALL};
use crate::flatkit::{area_of, span};
use crate::jsmath::to_fixed;
use crate::letterstencil::{stencil, Opts, Stencil, HOLES};
use eframe::egui;
use serde_json::{json, Value};

const WHAT: [&str; 5] = ["text", "digits", "letters", "both", "form"];

pub struct LetterStencil {
    pub o: Opts,
    what: String,
    /// Umriss, wenn statt Schrift eine Form gebraucht wird
    form: String,
    /// Höhe der Großbuchstaben
    h: f64,
    /// zusätzlicher Abstand der Zeichen: dazwischen bleibt Material stehen
    gap: f64,
    /// eine Platte je Zeichen
    each: bool,
    words: Words,
}
impl Default for LetterStencil {
    fn default() -> Self {
        LetterStencil {
            o: Opts { margin: 20.0, radius: 4.0, link: 3.0, both: true, holes: "4".into(), hole: 4.0, marks: true },
            what: "text".into(),
            form: "heart".into(),
            h: 60.0,
            gap: 4.0,
            each: false,
            words: Words { bold: true, ..Words::new("GARAGE") },
        }
    }
}
impl LetterStencil {
    fn content(&self) -> String {
        let abc = || ('A'..='Z').collect::<String>();
        match self.what.as_str() {
            "digits" => "0123456789".into(),
            "letters" => abc(),
            "both" => abc() + "0123456789",
            "form" => self.form.clone(),
            _ => self.words.text.trim().to_string(),
        }
    }
    /// Platten mit ihrem Namen
    fn plates(&self, c: &Ctx, warn: &mut Vec<String>) -> Vec<(Stencil, String)> {
        let tx = c.tx;
        if self.what == "form" {
            let name = tx.t(&format!("form.{}", self.form));
            // so hoch wie eingestellt, die Breite folgt der Form
            let high = |r: &[[f64; 2]]| { let b = crate::motifs::bounds(r); b[3] - b[1] };
            return contour(&self.form, self.h).and_then(|r| contour(&self.form, self.h * self.h / high(&r))).and_then(|r| stencil(&self.o, &area_of(r), None).ok()).map(|s| (s, name)).into_iter().collect();
        }
        let text = self.content();
        if !self.each {
            let a = self.words.area_wide(tx, &text, [self.h, self.gap], warn);
            return stencil(&self.o, &a, None).ok().map(|s| (s, tx.t("lstn.title"))).into_iter().collect();
        }
        let mut seen: Vec<char> = vec![];
        for ch in text.chars().filter(|c| !c.is_whitespace()) {
            // jedes Zeichen nur einmal: die Platte wird wieder benutzt
            if !seen.contains(&ch) {
                seen.push(ch);
            }
        }
        let areas: Vec<_> = seen.iter().map(|ch| self.words.area_wide(tx, &ch.to_string(), [self.h, 0.0], warn)).collect();
        // alle Platten gleich hoch: vom tiefsten bis zum höchsten Zeichen
        let field = areas.iter().filter(|a| !a.is_empty()).map(span).fold([0.0, self.h], |f: [f64; 2], b| [f[0].min(b[1]), f[1].max(b[3])]);
        areas.iter().zip(&seen).filter(|(a, _)| !a.is_empty()).filter_map(|(a, ch)| Some((stencil(&self.o, a, Some(field)).ok()?, ch.to_string()))).collect()
    }
}

impl Generator for LetterStencil {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "letterStencil"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_letter_stencil"
    }
    fn title_key(&self) -> &'static str {
        "lstn.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lstn.desc")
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
        let o = &mut self.o;
        take_num(&s, "margin", &mut o.margin, 5.0, 200.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 60.0);
        take_num(&s, "link", &mut o.link, 1.0, 30.0);
        take_bool(&s, "both", &mut o.both);
        take_enum(&s, "holes", &mut o.holes, &HOLES);
        take_num(&s, "hole", &mut o.hole, 2.0, 20.0);
        take_bool(&s, "marks", &mut o.marks);
        take_enum(&s, "what", &mut self.what, &WHAT);
        take_enum(&s, "form", &mut self.form, &ALL);
        take_num(&s, "h", &mut self.h, 8.0, 800.0);
        take_num(&s, "gap", &mut self.gap, 0.0, 100.0);
        take_bool(&s, "each", &mut self.each);
        self.words.load(&s);
    }
    fn save(&self) -> String {
        let o = &self.o;
        let mut s = json!({ "margin": o.margin, "radius": o.radius, "link": o.link, "both": o.both, "holes": o.holes, "hole": o.hole, "marks": o.marks,
            "what": self.what, "form": self.form, "h": self.h, "gap": self.gap, "each": self.each });
        self.words.save(&mut s);
        s.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "text");
        pick(ui, tx, "lstn-what", tx.t("lstn.what"), &mut self.what, &WHAT, "lstn.what.");
        if self.what == "text" {
            self.words.fields(ui, tx, "lstn", tx.t("ds.text"));
        } else if self.what == "form" {
            pick(ui, tx, "lstn-form", tx.t("part.shape"), &mut self.form, &ALL, "form.");
        } else {
            self.words.font_fields(ui, tx, "lstn");
        }
        num(ui, tx.t(if self.what == "form" { "part.height" } else { "lstn.h" }), &mut self.h, 8.0, 800.0, 1.0, "mm");
        let o = &mut self.o;
        // eine Form ist ein Loch: nichts fällt heraus, also keine Stege und keine Platte je Zeichen
        if self.what != "form" {
            if !self.each {
                num(ui, tx.t("lstn.gap"), &mut self.gap, 0.0, 100.0, 0.5, "mm");
            }
            check(ui, tx.t("lstn.each"), &mut self.each);
            hint(ui, tx.t("lstn.eachHint"));
            super::form::card(ui, tx, "mount");
            num(ui, tx.t("osg.link"), &mut o.link, 1.0, 30.0, 0.5, "mm");
            check(ui, tx.t("lstn.both"), &mut o.both);
        }
        super::form::card(ui, tx, "frame");
        num(ui, tx.t(if self.what == "form" { "sna.margin" } else { "lstn.margin" }), &mut o.margin, 5.0, 200.0, 1.0, "mm");
        num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 60.0, 1.0, "mm");
        pick(ui, tx, "lstn-holes", tx.t("lstn.holes"), &mut o.holes, &HOLES, "osg.holes.");
        if o.holes != "0" {
            num(ui, tx.t("osg.hole"), &mut o.hole, 2.0, 20.0, 0.5, "mm");
        }
        check(ui, tx.t("lstn.marks"), &mut o.marks);
        hint(ui, tx.t("lstn.marksHint"));
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        let made = self.plates(c, &mut warn);
        if made.is_empty() || self.content().is_empty() {
            warn.push(tx.t("lstn.warnEmpty"));
        }
        let f = |v: f64| to_fixed(v, 1);
        let loose: usize = made.iter().map(|s| s.0.loose).sum();
        if loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", loose.to_string())]));
        }
        let min = least(c.mode);
        let thin = made.iter().filter_map(|s| s.0.thin).map(|t| t.0).fold(f64::MAX, f64::min);
        if thin < min - 0.05 {
            warn.push(tx.tv("lstn.warnThin", &[("w", f(thin)), ("min", f(min))]));
        }
        if self.o.holes != "0" && self.o.hole + 4.0 > self.o.margin {
            warn.push(tx.t("lstn.warnHole"));
        }
        let links: usize = made.iter().map(|s| s.0.links).sum();
        let size = made.iter().map(|s| span(&s.0.area)).fold([0.0; 2], |a: [f64; 2], b| [a[0].max(b[2] - b[0]), a[1].max(b[3] - b[1])]);
        let l = lay(made.into_iter().map(|(s, name)| (area_lines(&s.area, [0.0; 2]), name)).collect(), c.bed);
        warn.extend(bed_warnings(tx, &l));
        let mut info = vec![tx.tv("lstn.info", &[("n", l.parts.len().to_string()), ("w", f(size[0])), ("h", f(size[1])), ("k", links.to_string())])];
        if thin < f64::MAX {
            info.push(tx.tv("osg.infoThin", &[("w", f(thin))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.tv("lstn.done", &[("n", l.parts.len().to_string())]), parts: l.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn every_letter_stays_in_one_piece() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [3000.0, 1000.0], mode: "laser", tool_d: None };
        for font in ["", "Arimo", "Pacifico"] {
            for what in WHAT {
                for each in [false, true] {
                    let mut g = LetterStencil::default();
                    (g.what, g.each, g.words.text) = (what.into(), each, "Öffner 80 %&@ äß".into());
                    if !font.is_empty() {
                        g.words.font = font.into();
                    }
                    let o = g.build(&c);
                    let want = if !each { 1 } else { match what { "digits" => 10, "letters" => 26, "both" => 36, "form" => 1, _ => 12 } };
                    assert_eq!(o.parts.len(), want, "{font} {what}: {:?}", o.warn);
                    for p in &o.parts {
                        assert_eq!(p.lines.iter().filter(|l| l.mode == "outside").count(), 1, "{font} {what} {}", p.label);
                    }
                    assert!(!o.warn.iter().any(|w| w.contains("loose")), "{:?}", o.warn);
                }
            }
        }
    }
    /// Schablone einer Form: ein Loch in einer Platte, so hoch wie eingestellt
    #[test]
    fn every_form_has_a_plate() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        for form in ALL {
            let mut g = LetterStencil::default();
            g.load(&format!(r#"{{"what":"form","form":"{form}","h":100,"holes":"0","marks":false}}"#));
            let o = g.build(&c);
            assert!(o.warn.is_empty() && o.parts.len() == 1 && o.parts[0].lines.len() == 2, "{form}: {} {:?}", o.parts[0].lines.len(), o.warn);
            let hole = o.parts[0].lines.iter().find(|l| l.mode != "outside").unwrap();
            let b = crate::motifs::bounds(&hole.pts);
            assert!((b[3] - b[1] - 100.0).abs() < 0.1, "{form} {b:?}");
            // nicht verzerrt: Breite zu Höhe wie beim Umriss selbst
            let own = crate::motifs::bounds(&contour(form, 100.0).unwrap());
            assert!(((b[2] - b[0]) / (b[3] - b[1]) - (own[2] - own[0]) / (own[3] - own[1])).abs() < 0.01, "{form} {b:?}");
            let mut h = LetterStencil::default();
            h.load(&g.save());
            assert_eq!(h.save(), g.save());
        }
    }
    #[test]
    fn limits_are_named() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [600.0, 400.0], mode: "laser", tool_d: None };
        assert!(LetterStencil::default().build(&c).warn.is_empty(), "{:?}", LetterStencil::default().build(&c).warn);
        for (set, key) in [(r#"{"link":1}"#, "lstn.warnThin"), (r#"{"margin":6}"#, "lstn.warnHole"), (r#"{"text":" "}"#, "lstn.warnEmpty")] {
            let mut g = LetterStencil::default();
            g.load(set);
            let start: String = tx.t(key).chars().take_while(|c| *c != '{').collect();
            assert!(g.build(&c).warn.iter().any(|w| w.starts_with(&start)), "{set}: {:?}", g.build(&c).warn);
        }
    }
}
