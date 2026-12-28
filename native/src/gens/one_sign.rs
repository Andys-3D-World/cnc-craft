//! SCHILD AUS EINEM STÜCK – Fenster zur Rechnung aus core/src/onesign.rs: Schrift, die mit Rahmen, Leisten, Ring,
//! Fußleiste oder dem Rand einer Form (Herz, Katze, Wappen …) verwachsen ist. Gemacht für Blech, geht auch in Holz.
use super::boxkit::{area_lines, hint};
use super::orn::trace_at;
use super::platelist::{bed_warnings, lay};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::jsmath::to_fixed;
use crate::onesign::{sign, Opts, HOLES, STYLES};
use crate::textshape::FALLBACK_FONT;
use eframe::egui;
use serde_json::{json, Value};

pub struct OneSign {
    pub o: Opts,
    text: String,
    font: String,
    bold: bool,
}
impl Default for OneSign {
    fn default() -> Self {
        let o = Opts { style: "rails".into(), form: "heart".into(), h: 60.0, size: 200.0, bar: 10.0, side: 10.0, radius: 4.0, fat: 0.8, link: 4.0, both: false, holes: "2".into(), hole: 5.0 };
        OneSign { o, text: "Garage".into(), font: FALLBACK_FONT.into(), bold: true }
    }
}
/// So breit sollte jede Stelle bleiben: Plasma verzieht dünne Stege, ein Fräser bricht sie aus
pub fn least(mode: &str) -> f64 {
    match mode {
        "plasma" => 4.0,
        "mill" => 3.0,
        _ => 1.5,
    }
}

impl Generator for OneSign {
    fn tool_hints(&self) -> bool {
        true
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        super::look::Look::metal()
    }
    fn key(&self) -> &'static str {
        "oneSign"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_one_sign"
    }
    fn title_key(&self) -> &'static str {
        "osg.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("osg.desc")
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
        take_enum(&s, "style", &mut o.style, &STYLES);
        take_enum(&s, "form", &mut o.form, &crate::contours::ALL);
        take_num(&s, "h", &mut o.h, 20.0, 1500.0);
        take_num(&s, "size", &mut o.size, 40.0, 2000.0);
        take_num(&s, "bar", &mut o.bar, 3.0, 150.0);
        take_num(&s, "side", &mut o.side, 0.0, 500.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 200.0);
        take_num(&s, "fat", &mut o.fat, 0.0, 20.0);
        take_num(&s, "link", &mut o.link, 1.0, 40.0);
        take_bool(&s, "both", &mut o.both);
        take_enum(&s, "holes", &mut o.holes, &HOLES);
        take_num(&s, "hole", &mut o.hole, 2.0, 30.0);
        take_text(&s, "text", &mut self.text, 60);
        take_text(&s, "font", &mut self.font, 60);
        take_bool(&s, "bold", &mut self.bold);
    }
    fn save(&self) -> String {
        let o = &self.o;
        json!({ "style": o.style, "form": o.form, "h": o.h, "size": o.size, "bar": o.bar, "side": o.side, "radius": o.radius, "fat": o.fat, "link": o.link, "both": o.both,
            "holes": o.holes, "hole": o.hole, "text": self.text, "font": self.font, "bold": self.bold })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "text");
        super::deco_text(ui, tx, tx.t("ds.text"), &mut self.text, 60, "");
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, "osg", &mut self.font);
        ui.end_row();
        check(ui, tx.t("text.bold"), &mut self.bold);
        let o = &mut self.o;
        num(ui, tx.t("osg.fat"), &mut o.fat, 0.0, 20.0, 0.1, "mm");
        super::form::card(ui, tx, "frame");
        pick(ui, tx, "osg-style", tx.t("osg.style"), &mut o.style, &STYLES, "osg.style.");
        // rundherum gefasst: die Schrift richtet sich nach der Größe, nicht umgekehrt
        let round = matches!(o.style.as_str(), "ring" | "form");
        if o.style == "form" {
            pick(ui, tx, "osg-form", tx.t("part.shape"), &mut o.form, &crate::contours::ALL, "form.");
        }
        if round {
            num(ui, tx.t(if o.style == "ring" { "osg.size" } else { "tlt.size" }), &mut o.size, 40.0, 2000.0, 1.0, "mm");
        } else {
            num(ui, tx.t("osg.h"), &mut o.h, 20.0, 1500.0, 1.0, "mm");
        }
        num(ui, tx.t("osg.bar"), &mut o.bar, 3.0, 150.0, 0.5, "mm");
        if !round {
            num(ui, tx.t("osg.side"), &mut o.side, 0.0, 500.0, 1.0, "mm");
            num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "mount");
        num(ui, tx.t("osg.link"), &mut o.link, 1.0, 40.0, 0.5, "mm");
        if !round {
            check(ui, tx.t("osg.both"), &mut o.both);
            hint(ui, tx.t("osg.bothHint"));
        }
        super::form::card(ui, tx, "hang");
        pick(ui, tx, "osg-holes", tx.t("osg.holes"), &mut o.holes, &HOLES, "osg.holes.");
        if o.holes != "0" {
            num(ui, tx.t("osg.hole"), &mut o.hole, 2.0, 30.0, 0.5, "mm");
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, mut warn) = (c.tx, vec![]);
        // höchstens etwa 0,05 mm neben der echten Rundung, auch bei großen Buchstaben
        let high = if matches!(self.o.style.as_str(), "ring" | "form") { self.o.size } else { self.o.h };
        let t = trace_at(tx, self.text.trim(), &self.font, self.bold, 130.0, (high / 2.5).clamp(10.0, 200.0), &mut warn);
        // Schrift nur aus Strichen hat keine Fläche, die stehen bleiben könnte
        if t.area.is_empty() && !t.lines.is_empty() {
            warn.push(tx.t("osg.warnLines"));
        }
        let s = match sign(&self.o, &t.area) {
            Ok(s) => s,
            Err(e) => {
                warn.push(tx.t(if e == "small" { "osg.warnSmall" } else { "osg.warnCalc" }));
                return Out { warn, ..Out::default() };
            }
        };
        let laid = lay(vec![(area_lines(&s.area, [0.0, 0.0]), tx.t("osg.title"))], c.bed);
        let f = |v: f64| to_fixed(v, 1);
        if s.loose > 0 {
            warn.push(tx.tv("osg.warnLoose", &[("n", s.loose.to_string())]));
        }
        let min = least(c.mode);
        let thin = s.thin.map_or(f64::MAX, |t| t.0);
        // gerundet gezeigt: 4,0 bei nötigen 4,0 ist keine Warnung
        if thin < min - 0.05 {
            warn.push(tx.tv("osg.warnThin", &[("w", f(thin)), ("min", f(min))]));
        }
        warn.extend(bed_warnings(tx, &laid));
        let b = crate::nameconnect::bounds(&s.area);
        let mut info = vec![tx.tv("osg.info", &[("w", f(b.x1 - b.x0)), ("h", f(b.y1 - b.y0)), ("n", s.links.to_string())])];
        if thin < f64::MAX {
            info.push(tx.tv("osg.infoThin", &[("w", f(thin))]));
        }
        Out { layout: Layout::Keep, info, warn, done: tx.t("osg.done"), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn real_letters_become_one_piece() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2000.0, 1000.0], mode: "plasma", tool_d: None };
        for style in STYLES {
            for text in ["Werkstatt", "ÄÖÜ äöü ij", "Café: 24!", "A", ""] {
                let mut g = OneSign { text: text.into(), ..OneSign::default() };
                g.o.style = style.into();
                let o = g.build(&c);
                // ein Umriss, alles andere sind Öffnungen darin
                let outer = o.parts[0].lines.iter().filter(|l| l.mode == "outside").count();
                assert_eq!((o.parts.len(), outer), (1, 1), "{style} {text}: {:?}", o.warn);
                assert!(o.parts[0].lines.iter().all(|l| l.closed));
            }
        }
    }
    /// jede Form fasst echte Schrift, ohne dünne Stelle; ist der Rand zu breit, sagt es das Fenster
    #[test]
    fn every_outline_takes_real_letters() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [2000.0, 1000.0], mode: "laser", tool_d: None };
        for form in crate::contours::ALL {
            for text in ["Mia", "Café 24", "M", ""] {
                let mut g = OneSign { text: text.into(), ..OneSign::default() };
                g.load(&json!({ "style": "form", "form": form, "size": 300, "text": text }).to_string());
                let o = g.build(&c);
                assert_eq!((o.parts.len(), o.warn.len()), (1, 0), "{form} {text}: {:?}", o.warn);
                assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1, "{form} {text}");
            }
        }
        let mut g = OneSign::default();
        g.load(r#"{"style":"form","size":60,"bar":40}"#);
        assert_eq!(g.build(&c).warn, vec![tx.t("osg.warnSmall")]);
    }
    #[test]
    fn thin_places_are_named() {
        let tx = Texts::new("en");
        let mut g = OneSign::default();
        (g.o.h, g.bold, g.o.fat, g.o.link) = (25.0, false, 0.0, 1.0);
        let head = tx.t("osg.warnThin").split('{').next().unwrap().to_string();
        let warns = |g: &OneSign, mode| g.build(&Ctx { tx: &tx, bed: [900.0, 900.0], mode, tool_d: None }).warn.iter().any(|w| w.starts_with(&head));
        assert!(warns(&g, "plasma"));
        for mode in ["laser", "mill", "plasma"] {
            assert!(!warns(&OneSign::default(), mode), "{mode}");
        }
    }
}
