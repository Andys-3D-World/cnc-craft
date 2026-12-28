//! TON ALS BILD ODER SCHALLPLATTE – Fenster zur Rechnung aus core/src/soundart.rs. Ins Projekt kommen nur die Werte der
//! Lautstärke; für eine Schallplatte wird die Tondatei selbst gebraucht (ihr Pfad wird gemerkt).
use super::boxkit::{area_lines, hint};
use super::platelist::{bed_warnings, count, lay, take_count};
use super::{num, pick, take_enum, take_num, take_text, Ctx, Generator, Layout, Line, Out};
use crate::jsmath::to_fixed;
use crate::soundart::{art, groove, loudness, parse_wav, sample, Disc, Groove, Opts, Sound, FORMS, MAKES, STYLES, VALUES};
use eframe::egui;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

/// größere Dateien (etwa eine Stunde Ton) werden nicht gelesen
const MAX_FILE: u64 = 700 << 20;

fn defaults() -> Opts {
    Opts { style: "bars".into(), make: "piece".into(), w: 200.0, h: 60.0, n: 50, fill: 55.0, spine: 3.0, margin: 12.0, radius: 6.0, form: "heart".into() }
}
fn disc() -> Disc {
    Disc { size: 178.0, hole: 7.2, rpm: 45.0, pitch: 0.4, amp: 0.1, edge: 6.0, inner: 45.0, from: 0.0, len: 20.0 }
}
const SPEEDS: [&str; 3] = ["33", "45", "78"];

/// Kranz und Form haben nur ein Maß
fn one_size(style: &str) -> bool {
    style == "circle" || style == "form"
}

pub struct SoundArt {
    pub o: Opts,
    d: Disc,
    speed: String,
    /// Lautstärke 0 … 255; leer = Beispiel
    values: Vec<u8>,
    name: String,
    path: String,
    sound: Option<Arc<Sound>>,
    bad: bool,
}
impl Default for SoundArt {
    fn default() -> Self {
        SoundArt { o: defaults(), d: disc(), speed: "45".into(), values: vec![], name: String::new(), path: String::new(), sound: None, bad: false }
    }
}

impl SoundArt {
    fn read(&mut self, p: &Path) {
        let s = std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() <= MAX_FILE).and_then(|_| std::fs::read(p).ok()).and_then(|b| parse_wav(&b));
        self.take(s, p);
    }
    /// Ein Kreis mit der Höhe eines Balkenbilds wäre winzig und die Balken zu dünn: mit einem brauchbaren Ø anfangen, zurück wieder flach.
    /// Eigene Maße bleiben
    fn restyled(&mut self, before: &str) {
        let (flat, round) = (defaults().h, 150.0);
        match (one_size(before), one_size(&self.o.style)) {
            (false, true) if self.o.h == flat => self.o.h = round,
            (true, false) if self.o.h == round => self.o.h = flat,
            _ => {}
        }
    }
    fn take(&mut self, s: Option<Sound>, p: &Path) {
        self.bad = s.is_none();
        let Some(s) = s else { return };
        self.values = loudness(&s, VALUES).iter().map(|v| (v * 255.0).round() as u8).collect();
        self.name = p.file_name().map(|n| n.to_string_lossy().chars().take(80).collect()).unwrap_or_default();
        self.path = p.to_string_lossy().into_owned();
        self.sound = Some(Arc::new(s));
    }
    fn list(&self) -> Vec<f64> {
        if self.values.is_empty() { sample() } else { self.values.iter().map(|v| *v as f64 / 255.0).collect() }
    }
    fn disc(&self) -> Disc {
        Disc { rpm: match self.speed.as_str() { "33" => 100.0 / 3.0, "78" => 78.26, _ => 45.0 }, ..self.d.clone() }
    }
    fn record(&self) -> bool {
        self.o.style == "record"
    }
}

impl Generator for SoundArt {
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "soundArt"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_sound_art"
    }
    fn title_key(&self) -> &'static str {
        "sna.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("sna.desc")
    }
    fn place_key(&self) -> &'static str {
        "shelf.place"
    }
    fn reset(&mut self) {
        *self = Self::default();
    }
    fn cache_key(&self) -> String {
        // die Datei selbst steht nicht in den gespeicherten Werten
        format!("{}{}", self.save(), self.sound.is_some())
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let old = std::mem::take(self);
        let o = &mut self.o;
        take_enum(&s, "style", &mut o.style, &STYLES);
        take_enum(&s, "make", &mut o.make, &MAKES);
        take_enum(&s, "form", &mut o.form, &FORMS);
        take_num(&s, "w", &mut o.w, 30.0, 2000.0);
        take_num(&s, "h", &mut o.h, 10.0, 1000.0);
        take_count(&s, "n", &mut o.n, 8, 300);
        take_num(&s, "fill", &mut o.fill, 20.0, 85.0);
        take_num(&s, "spine", &mut o.spine, 1.0, 40.0);
        take_num(&s, "margin", &mut o.margin, 3.0, 200.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 200.0);
        let d = &mut self.d;
        take_num(&s, "size", &mut d.size, 80.0, 320.0);
        take_num(&s, "hole", &mut d.hole, 2.0, 40.0);
        take_num(&s, "pitch", &mut d.pitch, 0.15, 3.0);
        take_num(&s, "amp", &mut d.amp, 0.02, 1.0);
        take_num(&s, "from", &mut d.from, 0.0, 3600.0);
        take_num(&s, "len", &mut d.len, 1.0, 600.0);
        take_enum(&s, "speed", &mut self.speed, &SPEEDS);
        if let Some(v) = s["values"].as_array().filter(|v| v.len() <= VALUES) {
            self.values = v.iter().filter_map(|v| v.as_u64()).map(|v| v.min(255) as u8).collect();
            take_text(&s, "name", &mut self.name, 80);
            take_text(&s, "path", &mut self.path, 1000);
        }
        // dieselbe Datei muss nicht noch einmal gelesen werden
        if self.path == old.path {
            self.sound = old.sound;
        }
    }
    fn save(&self) -> String {
        let (o, d) = (&self.o, &self.d);
        let mut v = json!({ "style": o.style, "make": o.make, "w": o.w, "h": o.h, "n": o.n, "fill": o.fill, "spine": o.spine, "margin": o.margin, "radius": o.radius, "form": o.form,
            "size": d.size, "hole": d.hole, "pitch": d.pitch, "amp": d.amp, "from": d.from, "len": d.len, "speed": self.speed });
        if !self.values.is_empty() {
            (v["values"], v["name"], v["path"]) = (json!(self.values), self.name.clone().into(), self.path.clone().into());
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        super::form::card(ui, tx, "sound");
        ui.label(if self.name.is_empty() { tx.t("sna.example") } else { crate::simtab::clean_line(&self.name) });
        super::form::right(ui, |ui| {
            if ui.button(tx.t("sna.open")).clicked() {
                if let Some(p) = crate::filedlg::FileDialog::new().add_filter("WAV", &["wav", "WAV", "wave"]).pick_file() {
                    self.read(&p);
                }
            }
        });
        ui.end_row();
        hint(ui, tx.t(if self.bad { "sna.bad" } else { "sna.wav" }));
        super::form::card(ui, tx, "shape");
        let before = self.o.style.clone();
        pick(ui, tx, "sna-style", tx.t("sna.style"), &mut self.o.style, &STYLES, "sna.style.");
        self.restyled(&before);
        if self.record() {
            // die Datei von einem gespeicherten Projekt wieder holen, sobald sie gebraucht wird
            if self.sound.is_none() && !self.path.is_empty() && !self.bad {
                let p = std::path::PathBuf::from(&self.path);
                self.read(&p);
            }
            hint(ui, tx.t("sna.recordHint"));
            let d = &mut self.d;
            super::form::card(ui, tx, "size");
            num(ui, tx.t("sna.size"), &mut d.size, 80.0, 320.0, 1.0, "mm");
            num(ui, tx.t("sna.hole"), &mut d.hole, 2.0, 40.0, 0.1, "mm");
            pick(ui, tx, "sna-speed", tx.t("sna.speed"), &mut self.speed, &SPEEDS, "sna.speed.");
            super::form::card(ui, tx, "groove");
            num(ui, tx.t("sna.from"), &mut d.from, 0.0, 3600.0, 1.0, "s");
            num(ui, tx.t("sna.len"), &mut d.len, 1.0, 600.0, 1.0, "s");
            num(ui, tx.t("sna.pitch"), &mut d.pitch, 0.15, 3.0, 0.05, "mm");
            num(ui, tx.t("sna.amp"), &mut d.amp, 0.02, 1.0, 0.01, "mm");
            return;
        }
        let o = &mut self.o;
        if o.style == "form" {
            pick(ui, tx, "sna-form", tx.t("part.shape"), &mut o.form, &FORMS, "form.");
        }
        pick(ui, tx, "sna-make", tx.t("sna.make"), &mut o.make, &MAKES, "sna.make.");
        super::form::card(ui, tx, "size");
        if one_size(&o.style) {
            num(ui, tx.t(if o.style == "form" { "tlt.size" } else { "sna.size" }), &mut o.h, 10.0, 1000.0, 1.0, "mm");
        } else {
            num(ui, tx.t("part.width"), &mut o.w, 30.0, 2000.0, 1.0, "mm");
            num(ui, tx.t("part.height"), &mut o.h, 10.0, 1000.0, 1.0, "mm");
        }
        super::form::card(ui, tx, "pattern");
        count(ui, tx.t(if o.style == "wave" { "sna.points" } else { "sna.n" }), &mut o.n, 8, 300);
        if o.style != "wave" {
            num(ui, tx.t("sna.fill"), &mut o.fill, 20.0, 85.0, 1.0, "%");
        }
        num(ui, tx.t("sna.spine"), &mut o.spine, 1.0, 40.0, 0.5, "mm");
        if o.make != "piece" {
            super::form::card(ui, tx, "frame");
            num(ui, tx.t("sna.margin"), &mut o.margin, 3.0, 200.0, 1.0, "mm");
            if !one_size(&o.style) {
                num(ui, tx.t("part.radius"), &mut o.radius, 0.0, 200.0, 1.0, "mm");
            }
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let f = |v: f64| to_fixed(v, 1);
        let mut warn = vec![];
        let (lines, info, name) = if self.record() {
            let d = self.disc();
            let ring = |r: f64| crate::flatkit::circle([0.0, 0.0], r);
            let g = self.sound.as_ref().map_or_else(Groove::default, |s| groove(s, &d));
            let mut l = vec![];
            let mut info = vec![];
            if g.pts.is_empty() {
                warn.push(tx.t(if self.sound.is_some() { "sna.warnEmpty" } else { "sna.warnFile" }));
            } else {
                info.push(tx.tv("sna.infoRecord", &[("s", f(g.seconds)), ("hz", format!("{:.0}", g.rate / 2.0)), ("n", g.pts.len().to_string())]));
                if g.seconds < d.len - 0.1 && self.sound.as_ref().is_some_and(|s| s.seconds() - d.from > g.seconds + 0.1) {
                    warn.push(tx.tv("sna.warnLong", &[("s", f(g.seconds))]));
                }
                l.push(Line::open(g.pts, "engrave"));
            }
            if d.amp * 2.0 > d.pitch * 0.75 {
                warn.push(tx.t("sna.warnAmp"));
            }
            if c.mode != "laser" {
                warn.push(tx.t("sna.warnLaser"));
            }
            l.push(Line::closed(ring(d.hole / 2.0), "inside"));
            l.push(Line::closed(ring(d.size / 2.0), "outside"));
            (l, info, tx.t("sna.p.record"))
        } else {
            let o = if o.style == "circle" { Opts { w: o.h, ..o.clone() } } else { o.clone() };
            let Ok(a) = art(&self.list(), &o) else { return Out::default() };
            let mut l = area_lines(&a.body, [0.0, 0.0]);
            let mode = if o.make == "engrave" { "engraveArea" } else { "inside" };
            l.splice(0..0, a.marks.into_iter().map(|m| Line::closed(m, mode)));
            // was dünner als 1 mm ist, bricht; beim Fräsen müssen auch die Lücken frei werden
            if o.make != "engrave" {
                let thin = if o.make == "piece" { a.bar } else { a.gap };
                if thin < 1.0 {
                    warn.push(tx.tv("sna.warnThin", &[("w", to_fixed(thin, 2))]));
                }
                let tool = if c.mode == "mill" { c.tool_d.unwrap_or(0.0) } else { 0.0 };
                let free = if o.make == "piece" { a.gap } else { a.bar };
                if tool > free + 1e-6 {
                    warn.push(tx.tv("sna.warnTool", &[("w", to_fixed(free, 2)), ("d", to_fixed(tool, 2))]));
                }
            }
            let info = if o.style == "wave" { vec![] } else { vec![tx.tv("sna.info", &[("b", to_fixed(a.bar, 2)), ("g", to_fixed(a.gap, 2))])] };
            (l, info, tx.t("sna.p.art"))
        };
        let laid = lay(vec![(lines, name)], c.bed);
        warn.extend(bed_warnings(tx, &laid));
        Out { layout: Layout::Keep, info, warn, done: tx.t("sna.done"), parts: laid.parts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    #[test]
    fn pictures_and_a_record_from_one_sound() {
        let tx = Texts::new("en");
        let c = Ctx { tx: &tx, bed: [300.0, 300.0], mode: "laser", tool_d: None };
        let mut g = SoundArt::default();
        for style in &STYLES[..4] {
            for make in MAKES {
                let before = std::mem::replace(&mut g.o.style, style.to_string());
                g.restyled(&before);
                g.o.make = make.into();
                let o = g.build(&c);
                assert!(o.ok() && o.warn.is_empty(), "{style} {make} {:?}", o.warn);
                assert_eq!(o.parts[0].lines.iter().filter(|l| l.mode == "outside").count(), 1, "{style} {make}");
                assert_eq!(o.parts[0].lines.iter().any(|l| l.mode == "engraveArea"), make == "engrave");
            }
        }
        g.o.style = "record".into();
        assert!(g.build(&c).warn.contains(&tx.t("sna.warnFile")));
        let s = Sound { rate: 8000.0, data: (0..80_000).map(|i| (i as f32 * 0.3).sin() * if i < 40_000 { 0.2 } else { 1.0 }).collect() };
        g.take(Some(s), Path::new("/x/My song.wav"));
        let o = g.build(&c);
        assert!(o.warn.is_empty() && o.info[0].contains("10.0"), "{:?} {:?}", o.warn, o.info);
        assert!(o.parts[0].lines.iter().any(|l| !l.closed && l.pts.len() > 50_000));
        // Werte im Projekt: erste Hälfte leise
        // der lauteste Wert ist 255; die anderen der lauten Hälfte schwanken etwas, je nachdem, wo die Welle geteilt wird
        assert_eq!((g.values.len(), g.values.iter().max(), g.name.as_str()), (VALUES, Some(&255), "My song.wav"));
        assert!(g.values[320..].iter().all(|v| *v > 240));
        assert!((45..58).contains(&g.values[10]), "{}", g.values[10]);
        let mut h = SoundArt::default();
        h.load(&g.save());
        assert_eq!((h.save(), h.sound.is_none()), (g.save(), true));
        // keine WAV-Datei: Hinweis, der alte Ton bleibt
        g.take(None, Path::new("/x/y.mp3"));
        assert!(g.bad && g.name == "My song.wav");
    }
}
