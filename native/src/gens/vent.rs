//! LÜFTUNGSGITTER / LOCHMUSTER – Felder und Vorgaben wie src-ui/vent.rs + gens1.rs (vent_def, vent_load, vent_place),
//! Rechnung `vent()` aus core/src/generators.rs. Sterne, Schuppen, Voronoi-Zellen und Bilder aus Löchern rechnet
//! core/src/holepat.rs; ihre Felder stehen in `e`, das Bild klein gerechnet als Text (`holePic`).
use super::{check, form, num, pick, random_seed, take_bool, take_enum, take_num, Ctx, Generator, Line, Out, Part};
use crate::generators::{vent, vent_with, VentOptions};
use crate::holepat::{self, Extra, Pic};
use crate::jsmath::to_fixed;
use eframe::egui;
use serde_json::{json, Value};

const SHAPES: [&str; 2] = ["rect", "circle"];
/// weitere Umrisse aus contours.rs
const MORE: [&str; 17] = ["heart", "star", "flower", "clover", "sun", "leaf", "drop", "cloud", "egg", "apple", "shield", "house", "tree", "cat", "bear", "octagon", "hexagon"];
const PATTERNS: [&str; 8] = ["hex", "round", "square", "slot", "star", "scales", "voronoi", "image"];

pub struct Vent {
    o: VentOptions,
    e: Extra,
    /// warum das letzte Bild nicht ging
    fail: String,
}

fn defaults() -> VentOptions {
    VentOptions {
        shape: "rect".into(),
        width: 120.0,
        height: 80.0,
        radius: 6.0,
        margin: 6.0,
        pattern: "hex".into(),
        size: 6.0,
        web: 1.5,
        slot_length: 20.0,
        plate: true,
        mount_d: 4.0,
        mount_inset: 6.0,
    }
}

impl Default for Vent {
    fn default() -> Self {
        Vent { o: defaults(), e: Extra::default(), fail: String::new() }
    }
}

impl Vent {
    /// eines der Muster aus holepat.rs?
    fn new_pattern(&self) -> bool {
        holepat::PATTERNS.contains(&self.o.pattern.as_str())
    }
    /// werden die Lochgrößen aus einem eigenen Bild gelesen?
    fn own_pic(&self) -> bool {
        self.o.pattern == "image" && self.e.source == "own"
    }
    fn pick_picture(&mut self, tx: &crate::texts::Texts) {
        let exts: Vec<String> = crate::import::dialog_exts(&["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"]);
        let list: Vec<&str> = exts.iter().map(String::as_str).collect();
        let Some(p) = crate::filedlg::FileDialog::new().add_filter("", &list).pick_file() else { return };
        let ok = std::fs::metadata(&p).is_ok_and(|m| m.len() <= crate::import::MAX_FILE);
        let bytes = ok.then(|| std::fs::read(&p).ok()).flatten().unwrap_or_default();
        self.take_picture(&bytes, tx);
    }
    fn take_picture(&mut self, bytes: &[u8], tx: &crate::texts::Texts) {
        match crate::picture::decode(bytes) {
            Ok(i) => {
                self.e.pic = Pic::from_rgba(i.w as usize, i.h as usize, &i.px).unwrap_or_default();
                self.fail.clear();
            }
            Err(f) => self.fail = f.text(tx),
        }
    }
}

impl Generator for Vent {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie vent.rs der App: Blech grau, Kante hell
        let mut l = super::look::Look::metal();
        if self.o.pattern == "image" {
            // helle Ränder um kleine Löcher würden die dunklen Stellen aufhellen, das Bild wäre kaum zu erkennen
            if let Some(b) = l.base.body {
                (l.base.edge, l.base.line) = (b, b);
            }
        }
        l
    }
    fn tool_hints(&self) -> bool {
        true
    }
    fn key(&self) -> &'static str {
        "vent"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_vent"
    }
    fn title_key(&self) -> &'static str {
        "vent.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("vent.desc")
    }
    fn place_key(&self) -> &'static str {
        "vent.place"
    }
    fn reset(&mut self) {
        *self = Vent::default();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // Grenzen wie num() im Fenster der App
        take_num(&s, "width", &mut o.width, 10.0, 3000.0);
        take_num(&s, "height", &mut o.height, 10.0, 3000.0);
        take_num(&s, "radius", &mut o.radius, 0.0, 1000.0);
        take_num(&s, "margin", &mut o.margin, 0.0, 500.0);
        take_num(&s, "size", &mut o.size, 0.3, 500.0);
        take_num(&s, "web", &mut o.web, 0.3, 100.0);
        take_num(&s, "slotLength", &mut o.slot_length, 1.0, 1000.0);
        take_num(&s, "mountD", &mut o.mount_d, 0.0, 50.0);
        take_num(&s, "mountInset", &mut o.mount_inset, 1.0, 500.0);
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "pattern", &mut o.pattern, &PATTERNS);
        take_bool(&s, "plate", &mut o.plate);
        let e = &mut self.e;
        take_num(&s, "points", &mut e.points, 4.0, 8.0);
        take_num(&s, "seed", &mut e.seed, 0.0, 4294967295.0);
        take_enum(&s, "source", &mut e.source, &holepat::SOURCES);
        take_bool(&s, "whole", &mut e.whole);
        take_bool(&s, "invert", &mut e.invert);
        take_num(&s, "bright", &mut e.bright, -100.0, 100.0);
        take_num(&s, "min", &mut e.min, 0.3, 100.0);
        // die Werte eines Laufs mit eigenem Bild bringen das Bild mit; fehlt es, darf kein anderes stehen bleiben
        if self.own_pic() {
            self.e.pic = s.get("holePic").and_then(Value::as_str).and_then(Pic::parse).unwrap_or_default();
        }
        self.fail.clear();
    }
    fn save(&self) -> String {
        let (o, e) = (&self.o, &self.e);
        let mut v = json!({
            "shape": o.shape, "width": o.width, "height": o.height, "radius": o.radius, "margin": o.margin,
            "pattern": o.pattern, "size": o.size, "web": o.web, "slotLength": o.slot_length, "plate": o.plate,
            "mountD": o.mount_d, "mountInset": o.mount_inset,
            "points": e.points, "seed": e.seed, "source": e.source, "whole": e.whole, "invert": e.invert, "bright": e.bright, "min": e.min,
        });
        // nur mitgeben, wenn es auch benutzt wird
        if self.own_pic() && !e.pic.is_empty() {
            v["holePic"] = e.pic.text().into();
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let mut load = false;
        let (o, e) = (&mut self.o, &mut self.e);
        super::form::card(ui, c.tx, "shape");
        pick(ui, tx, "vt-shape", tx.t("vent.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "vent.shape.");
        num(ui, tx.t("vent.width"), &mut o.width, 10.0, 3000.0, 1.0, "mm");
        if o.shape != "circle" {
            num(ui, tx.t("vent.height"), &mut o.height, 10.0, 3000.0, 1.0, "mm");
        }
        if o.shape == "rect" {
            num(ui, tx.t("vent.radius"), &mut o.radius, 0.0, 1000.0, 0.5, "mm");
        }
        num(ui, tx.t("vent.margin"), &mut o.margin, 0.0, 500.0, 0.5, "mm");
        super::form::card(ui, c.tx, "pattern");
        pick(ui, tx, "vt-pat", tx.t("vent.pattern"), &mut o.pattern, &PATTERNS, "vent.pattern.");
        let size = match o.pattern.as_str() {
            "voronoi" => "vent.sizeCell",
            "image" => "vent.sizeMax",
            _ => "vent.size",
        };
        num(ui, tx.t(size), &mut o.size, 0.3, 500.0, 0.1, "mm");
        if o.pattern == "image" {
            num(ui, tx.t("vent.sizeMin"), &mut e.min, 0.3, 100.0, 0.1, "mm");
        }
        num(ui, tx.t("vent.web"), &mut o.web, 0.3, 100.0, 0.1, "mm");
        match o.pattern.as_str() {
            "slot" => {
                num(ui, tx.t("vent.slotLength"), &mut o.slot_length, 1.0, 1000.0, 0.5, "mm");
            }
            "star" => {
                num(ui, tx.t("vent.points"), &mut e.points, 4.0, 8.0, 1.0, "");
            }
            "voronoi" => {
                if form::wide(ui, "vt-dice", |ui| ui.button(tx.t("deco.seed")).clicked()) {
                    e.seed = random_seed();
                }
            }
            "image" => {
                super::form::card(ui, c.tx, "pics");
                pick(ui, tx, "vt-src", tx.t("vent.source"), &mut e.source, &holepat::SOURCES, "vent.source.");
                if e.source == "own" {
                    load = form::wide(ui, "vt-load", |ui| ui.button(tx.t("pz.load")).on_hover_text(tx.t("vent.loadTip")).clicked());
                    if !self.fail.is_empty() {
                        form::note(ui, self.fail.clone(), crate::theme::WARNING, true);
                    } else if e.pic.is_empty() {
                        form::note(ui, tx.t("vent.noPic"), crate::theme::MUTED, true);
                    }
                    check(ui, tx.t("vent.whole"), &mut e.whole);
                }
                num(ui, tx.t("eng.brightness"), &mut e.bright, -100.0, 100.0, 1.0, "");
                check(ui, tx.t("vent.invert"), &mut e.invert);
            }
            _ => {}
        }
        super::form::card(ui, c.tx, "mount");
        check(ui, tx.t("vent.plate"), &mut o.plate);
        num(ui, tx.t("vent.mountD"), &mut o.mount_d, 0.0, 50.0, 0.1, "mm");
        if o.mount_d > 0.0 {
            num(ui, tx.t("vent.mountInset"), &mut o.mount_inset, 1.0, 500.0, 0.5, "mm");
        }
        if load {
            self.pick_picture(tx);
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let f = if self.new_pattern() { holepat::holes(o, &self.e) } else { Default::default() };
        let r = if self.new_pattern() { vent_with(o, f.holes) } else { vent(o) };
        // erst die Löcher, dann der Umriss (vent_place)
        let mut lines: Vec<Line> = r.holes.iter().chain(r.mounts.iter()).map(|h| Line::closed(h.clone(), "inside")).collect();
        if let Some(ol) = &r.outline {
            lines.push(Line::closed(ol.clone(), "outside"));
        }
        let open = if r.open_area.is_finite() { r.open_area } else { 0.0 };
        let n = r.holes.len();
        let mut info = vec![tx.tv("vent.info", &[("n", n.to_string()), ("p", to_fixed(open, 0))])];
        let empty_pic = self.own_pic() && self.e.pic.is_empty();
        let mut warn: Vec<String> = r.warnings.iter().filter(|k| *k != "vent.warnNone" || (f.too_many.is_none() && !empty_pic)).map(|k| tx.t(k)).collect();
        if let Some(m) = f.too_many {
            warn.push(tx.tv("vent.warnMany", &[("n", to_fixed(m, 0)), ("max", holepat::MAX_HOLES.to_string())]));
        }
        if o.pattern == "image" && n > 0 {
            let (lo, hi) = f.inner.iter().fold((f64::MAX, 0.0), |b: (f64, f64), d| (b.0.min(*d), b.1.max(*d)));
            info.push(tx.tv("vent.sizes", &[("a", to_fixed(lo, 1)), ("b", to_fixed(hi, 1))]));
        }
        if c.mode == "mill" {
            if self.new_pattern() {
                if let Some(d) = c.tool_d {
                    let small = f.inner.iter().filter(|s| **s < d).count();
                    if small > 0 {
                        warn.push(tx.tv("vent.warnFit", &[("tool", to_fixed(d, 2)), ("n", small.to_string()), ("all", n.to_string())]));
                    }
                    if ["star", "scales"].contains(&o.pattern.as_str()) {
                        info.push(tx.tv("vent.corners", &[("tool", to_fixed(d, 2))]));
                    }
                }
            } else if let Some(d) = c.tool_d.filter(|d| *d > o.size) {
                warn.push(tx.tv("vent.warnTool", &[("tool", to_fixed(d, 2)), ("s", to_fixed(o.size, 1))]));
            }
        }
        Out {
            parts: if r.holes.is_empty() && r.mounts.is_empty() { Vec::new() } else { vec![Part { lines, label: tx.t("vent.title") }] },
            info,
            warn,
            done: tx.tv("vent.done", &[("n", n.to_string())]),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> crate::texts::Texts {
        crate::texts::Texts::new("en")
    }
    fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        use image::ImageEncoder;
        let px: Vec<u8> = (0..w * h).map(|i| f(i % w, i / w)).collect();
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out).write_image(&px, w, h, image::ExtendedColorType::L8).unwrap();
        out
    }

    #[test]
    fn old_settings_give_the_old_holes() {
        // so stehen die Werte in Projekten vor den neuen Mustern
        let old = r#"{"shape":"rect","width":100,"height":60,"radius":5,"margin":6,"pattern":"slot","size":5,"web":2,"slotLength":18,"plate":true,"mountD":4,"mountInset":6}"#;
        let tx = texts();
        let mut g = Vent::default();
        g.load(old);
        let out = g.build(&Ctx { tx: &tx, bed: [400.0, 400.0], mode: "laser", tool_d: None });
        let want = vent(&g.o);
        assert_eq!(out.parts[0].lines.len(), want.holes.len() + want.mounts.len() + 1);
        assert!(out.parts[0].lines.iter().zip(&want.holes).all(|(l, h)| l.pts == *h));
        // gespeichert und wieder geladen: dieselben Werte
        let mut h = Vent::default();
        h.load(&g.save());
        assert_eq!((h.o, h.e), (g.o, g.e));
    }

    #[test]
    fn a_picture_goes_along_and_comes_back() {
        let tx = texts();
        let c = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "mill", tool_d: Some(3.0) };
        let mut g = Vent::default();
        g.load(r#"{"pattern":"image","source":"own"}"#);
        let out = g.build(&c);
        assert!(out.warn.is_empty() && out.parts[0].lines.len() == 5, "no picture yet: only the plate, no complaint about the size: {:?}", out.warn);
        g.take_picture(&png(200, 120, |x, _| (x * 255 / 199) as u8), &tx);
        assert!(g.fail.is_empty());
        let out = g.build(&c);
        assert!(out.parts[0].lines.len() > 60);
        assert_eq!(out.warn.len(), 1, "holes smaller than the 3 mm bit: {:?}", out.warn);
        assert!(g.save().len() < 5000, "{}", g.save().len());
        let mut h = Vent::default();
        h.load(&g.save());
        assert_eq!(h.e.pic, g.e.pic);
        // kaputte Datei: das alte Bild bleibt, der Grund steht da
        h.take_picture(b"no picture", &tx);
        assert!(!h.fail.is_empty() && h.e.pic == g.e.pic);
        // anderes Muster: das Bild geht nicht ins Projekt
        h.o.pattern = "star".into();
        assert!(!h.save().contains("holePic"));
        // Werte ohne Bild dürfen kein fremdes zeigen
        g.load(r#"{"pattern":"image","source":"own"}"#);
        assert!(g.e.pic.is_empty());
        g.load(r#"{"pattern":"image","source":"own","holePic":"9999x9999:AA"}"#);
        assert!(g.e.pic.is_empty());
    }

    #[test]
    fn warnings_name_the_numbers() {
        let tx = texts();
        let mut g = Vent::default();
        g.load(r#"{"pattern":"star","width":3000,"height":3000,"size":2,"web":1}"#);
        let mill = Ctx { tx: &tx, bed: [400.0, 400.0], mode: "mill", tool_d: Some(3.0) };
        let w = g.build(&mill).warn;
        assert!(w.len() == 1 && w[0].contains("8000"), "{w:?}");
        g.load(r#"{"pattern":"star","width":120,"height":80,"size":6,"web":1.5}"#);
        let out = g.build(&mill);
        assert!(out.warn.len() == 1 && out.warn[0].contains("3.00"), "{:?}", out.warn);
        assert_eq!(out.info.len(), 2);
        let laser = g.build(&Ctx { mode: "laser", ..mill });
        assert!(laser.warn.is_empty() && laser.info.len() == 1);
    }
}
