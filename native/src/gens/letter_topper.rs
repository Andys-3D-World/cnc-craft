//! BUCHSTABEN-STECKER – Felder, Vorgaben und Grenzen wie src-ui/lt.rs (read(), DEF) + gens4.rs (lt_def, lt_load, lt_place),
//! Rechnung `run()` aus core/src/lettertopper.rs. Jedes Zeichen (oder der ganze Text) wird wie trace_plain der App
//! nachgezeichnet (10 mm, mittig, Zeilenabstand 140 %), hier über fontlib.rs/textshape.rs statt im Browser – die Linien
//! der Buchstaben weichen deshalb leicht ab; alles danach (Einpassen, Rahmen, Lage) ist dieselbe Rechnung.
//! Lage wie lt_place: in Reihen ab (10 | 10) mm, 5 mm Abstand, Umbruch vor dem rechten Rand (Bettbreite − 10), jeder
//! Stecker eine Gruppe; Schnitt als Fläche (außen/Löcher), Gravurlinien des doppelten Rands als Ritzlinien.
use super::boxkit::area_lines;
use super::{check, num, pick, take_bool, take_enum, take_num_clamped, take_text, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::fontlib::{self, Fail};
use crate::jsmath::to_fixed;
use crate::lettertopper::{run, Job, TopperOptions};
use crate::nameconnect::bounds;
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::textshape::FALLBACK_FONT;
use eframe::egui;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

const SHAPES: [&str; 5] = ["oval", "circle", "square", "hexagon", "heart"];
/// weitere Umrisse aus contours.rs
const MORE: [&str; 15] = ["star", "flower", "clover", "sun", "leaf", "drop", "cloud", "egg", "apple", "shield", "house", "tree", "cat", "bear", "octagon"];
const EDGES: [&str; 7] = ["plain", "scallop", "beads", "double", "spikes", "leaves", "hearts"];
const MOUNTS: [&str; 4] = ["stick", "hole", "garland", "none"];
/// Abstand der Stecker auf dem Bett (lt_place)
const GAP: f64 = 5.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub text: String,
    pub single: bool,
    pub font: String,
    pub bold: bool,
    pub thicken: f64,
    pub shape: String,
    pub edge: String,
    pub h: f64,
    pub w: f64,
    pub ring: f64,
    pub mount: String,
    pub stick_w: f64,
    pub stick_l: f64,
    pub hole_d: f64,
}

/// lt_def der App
pub fn defaults() -> Opts {
    Opts {
        text: "ABC".into(),
        single: false,
        font: "Pacifico".into(),
        bold: false,
        thicken: 0.0,
        shape: "oval".into(),
        edge: "scallop".into(),
        h: 60.0,
        w: 48.0,
        ring: 4.0,
        mount: "stick".into(),
        stick_w: 5.0,
        stick_l: 60.0,
        hole_d: 4.0,
    }
}

impl Opts {
    /// Werte für die Rechnung (TopperOptions)
    pub fn topper(&self) -> TopperOptions {
        TopperOptions {
            shape: self.shape.clone(),
            edge: self.edge.clone(),
            w: self.w,
            h: self.h,
            ring: self.ring,
            mount: self.mount.clone(),
            stick_w: self.stick_w,
            stick_l: self.stick_l,
            hole_d: self.hole_d,
            thicken: self.thicken,
        }
    }
}

/// Die Stecker: jedes Zeichen einzeln (Leerzeichen zählen nicht) oder der ganze Text auf einem (items() in lt.rs)
pub fn items(o: &Opts) -> Vec<String> {
    let l: Vec<String> = if o.single {
        let t = o.text.trim();
        if t.is_empty() { Vec::new() } else { vec![t.to_string()] }
    } else {
        o.text.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_string()).collect()
    };
    l.into_iter().take(80).collect()
}

pub struct LetterTopper {
    pub o: Opts,
    /// nachgezeichnete Zeichen (Zeichen, Schrift, fett) → Text, Ersatzschrift genommen
    cache: RefCell<HashMap<(String, String, bool), (OrnamentText, bool)>>,
}

impl Default for LetterTopper {
    fn default() -> Self {
        LetterTopper { o: defaults(), cache: RefCell::new(HashMap::new()) }
    }
}

/// Stecker in Reihen wie lt_place: ab (10 | 10), Umbruch, wenn x > 10 und x + w > Bettbreite − 10. Ergebnis je Stecker die
/// Verschiebung (mm)
pub fn place_rows(cuts: &[Multi], bed_w: f64) -> Vec<XY> {
    let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
    let mut out = Vec::new();
    for c in cuts {
        let b = bounds(c);
        let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
        if x > 10.0 && x + w > bed_w - 10.0 {
            x = 10.0;
            y += row_h + GAP;
            row_h = 0.0;
        }
        out.push([x - b.x0, y - b.y0]);
        x += w + GAP;
        row_h = row_h.max(h);
    }
    out
}

/// Stecker aus dem Ergebnis von `run()` als Teile (Name = Zeichen, höchstens 40 Zeichen)
pub fn parts_of(list: &[Value], chars: &[String], bed_w: f64) -> Vec<Part> {
    let cuts: Vec<Multi> = list.iter().map(|r| serde_json::from_value(r["cut"].clone()).unwrap_or_default()).collect();
    let at = place_rows(&cuts, bed_w);
    let mut parts = Vec::new();
    for (i, (r, d)) in list.iter().zip(&at).enumerate() {
        let mut lines = area_lines(&cuts[i], *d);
        for l in r["lines"].as_array().into_iter().flatten() {
            let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap_or_default().iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
            lines.push(Line { pts, closed: l["closed"].as_bool().unwrap_or(false), mode: "engrave" });
        }
        parts.push(Part { lines, label: chars.get(i).map(|c| c.chars().take(40).collect()).unwrap_or_default() });
    }
    parts
}

impl LetterTopper {
    /// Zeichen nachzeichnen (trace_plain: 10 mm, mittig, 140 %); Fehler = Hinweis
    fn traced(&self, s: &str) -> Result<(OrnamentText, bool), Fail> {
        let key = (s.to_string(), self.o.font.clone(), self.o.bold);
        if let Some(hit) = self.cache.borrow().get(&key) {
            return Ok(hit.clone());
        }
        let (v, missing) = fontlib::plate_text(s, &self.o.font, self.o.bold, 140.0)?;
        let t: OrnamentText = serde_json::from_value(v).unwrap_or_default();
        let mut c = self.cache.borrow_mut();
        if c.len() > 200 {
            c.clear();
        }
        c.insert(key, (t.clone(), missing));
        Ok((t, missing))
    }

    /// rechnen mit fertig nachgezeichneten Zeichen (für die Tests auch mit festen Umrissen)
    pub fn build_with(&self, c: &Ctx, chars: &[String], texts: Vec<OrnamentText>, mut warn: Vec<String>) -> Out {
        let tx = c.tx;
        let list = run(&Job { o: self.o.topper(), texts }).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        let info = match list.first() {
            Some(r) => {
                let g = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
                tx.tv("lt.info", &[("n", list.len().to_string()), ("w", g("w")), ("h", g("h"))])
            }
            None => tx.t("lt.empty"),
        };
        let loose: Vec<&str> = chars
            .iter()
            .zip(&list)
            .filter(|(_, r)| r["dropped"].as_f64().is_some_and(|d| d != 0.0 && !d.is_nan()))
            .map(|(c, _)| c.as_str())
            .collect();
        if !loose.is_empty() {
            warn.push(tx.tv("lt.dropped", &[("c", loose.join(" "))]));
        }
        Out {
            parts: parts_of(&list, chars, c.bed[0]),
            layout: Layout::Offset([0.0, 0.0]),
            info: vec![info],
            warn,
            done: tx.tv("lt.done", &[("n", list.len().to_string())]),
        }
    }
}

impl Generator for LetterTopper {
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "topper"
    }
    fn key(&self) -> &'static str {
        "letterTopper"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_lettertopper"
    }
    fn title_key(&self) -> &'static str {
        "lt.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lt.desc")
    }
    fn place_key(&self) -> &'static str {
        "lt.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // lt_load (Zahlen ≥ 0), danach die Grenzen von read() im Fenster
        take_num_clamped(&s, "w", &mut o.w, 20.0, 1000.0, false);
        take_num_clamped(&s, "h", &mut o.h, 20.0, 1000.0, false);
        take_num_clamped(&s, "ring", &mut o.ring, 1.5, 100.0, false);
        take_num_clamped(&s, "stickW", &mut o.stick_w, 2.0, 50.0, false);
        take_num_clamped(&s, "stickL", &mut o.stick_l, 5.0, 1000.0, false);
        take_num_clamped(&s, "holeD", &mut o.hole_d, 1.0, 30.0, false);
        take_num_clamped(&s, "thicken", &mut o.thicken, 0.0, 5.0, false);
        take_text(&s, "text", &mut o.text, 80);
        take_text(&s, "font", &mut o.font, 80);
        take_bool(&s, "single", &mut o.single);
        take_bool(&s, "bold", &mut o.bold);
        take_enum(&s, "shape", &mut o.shape, &super::forms(&SHAPES, &MORE));
        take_enum(&s, "edge", &mut o.edge, &EDGES);
        take_enum(&s, "mount", &mut o.mount, &MOUNTS);
    }
    fn save(&self) -> String {
        // Reihenfolge wie read() in letterTopperGen.ts
        let o = &self.o;
        json!({
            "text": o.text, "single": o.single, "font": o.font, "bold": o.bold, "thicken": o.thicken, "shape": o.shape, "edge": o.edge,
            "h": o.h, "w": o.w, "ring": o.ring, "mount": o.mount, "stickW": o.stick_w, "stickL": o.stick_l, "holeD": o.hole_d,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "text");
        super::form::wide(ui, "text", |ui| ui.add(crate::theme::line(&mut o.text).char_limit(80).font(egui::FontId::proportional(16.0)).desired_width(super::form::FULL)));
        ui.label("");
        ui.horizontal(|ui| {
            super::say_menu(ui, tx, &mut o.text, 80);
            for (label, v) in [("A–Z", "ABCDEFGHIJKLMNOPQRSTUVWXYZ"), ("a–z", "abcdefghijklmnopqrstuvwxyz"), ("0–9", "0123456789")] {
                if ui.button(label).clicked() {
                    o.text = v.into();
                }
            }
        });
        ui.end_row();
        check(ui, tx.t("lt.single"), &mut o.single);
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, "lt", &mut o.font);
        ui.end_row();
        check(ui, tx.t("text.bold"), &mut o.bold);
        num(ui, tx.t("lt.thicken"), &mut o.thicken, 0.0, 5.0, 0.1, "mm");
        super::form::card(ui, c.tx, "frame");
        pick(ui, tx, "lt-shape", tx.t("lt.shape"), &mut o.shape, &super::forms(&SHAPES, &MORE), "lt.shape.");
        pick(ui, tx, "lt-edge", tx.t("lt.edge"), &mut o.edge, &EDGES, "lt.edge.");
        num(ui, tx.t("lt.h"), &mut o.h, 20.0, 1000.0, 1.0, "mm");
        if matches!(o.shape.as_str(), "oval" | "square") {
            num(ui, tx.t("lt.w"), &mut o.w, 20.0, 1000.0, 1.0, "mm");
        }
        num(ui, tx.t("lt.ring"), &mut o.ring, 1.5, 100.0, 0.5, "mm");
        super::form::card(ui, c.tx, "mount");
        pick(ui, tx, "lt-mount", tx.t("lt.mount"), &mut o.mount, &MOUNTS, "lt.mount.");
        if o.mount == "stick" {
            num(ui, tx.t("lt.stickW"), &mut o.stick_w, 2.0, 50.0, 0.5, "mm");
            num(ui, tx.t("lt.stickL"), &mut o.stick_l, 5.0, 1000.0, 5.0, "mm");
        }
        if matches!(o.mount.as_str(), "hole" | "garland") {
            num(ui, tx.t("lt.holeD"), &mut o.hole_d, 1.0, 30.0, 0.5, "mm");
        }
    }
    fn build(&self, c: &Ctx) -> Out {
        let tx = c.tx;
        let chars = items(&self.o);
        let mut texts = Vec::new();
        let mut warn = Vec::new();
        let mut missing = false;
        for s in &chars {
            match self.traced(s) {
                Ok((t, m)) => {
                    missing |= m;
                    texts.push(t);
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
        if missing {
            warn.push(tx.tv("text.fontMissing", &[("font", self.o.font.clone()), ("fallback", FALLBACK_FONT.into())]));
        }
        self.build_with(c, &chars, texts, warn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;
    use std::io::Read;

    fn ctx(tx: &Texts, bed: XY) -> Ctx<'_> {
        Ctx { tx, bed, mode: "laser", tool_d: None }
    }

    fn cases() -> Vec<Value> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/lettertopper-cases.json.gz");
        let mut s = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(p).unwrap()).read_to_string(&mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    }

    /// Ringe einer Fläche verschoben, ohne doppelten Schlusspunkt (wie toShapes)
    fn rings(m: &Value, d: XY) -> Vec<Vec<XY>> {
        let m: Multi = serde_json::from_value(m.clone()).unwrap();
        m.iter()
            .flatten()
            .map(|r| {
                let mut v: Vec<XY> = r.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                if v.len() > 1 && v[0] == v[v.len() - 1] {
                    v.pop();
                }
                v
            })
            .collect()
    }

    #[test]
    fn defaults_and_limits_like_the_app_window() {
        let mut g = LetterTopper::default();
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        // lt_def der App, Reihenfolge wie read()
        assert_eq!(
            s,
            json!({ "text": "ABC", "single": false, "font": "Pacifico", "bold": false, "thicken": 0.0, "shape": "oval", "edge": "scallop",
                "h": 60.0, "w": 48.0, "ring": 4.0, "mount": "stick", "stickW": 5.0, "stickL": 60.0, "holeD": 4.0 })
        );
        g.load(r#"{"h":5,"w":-3,"ring":500,"thicken":9,"shape":"nope","edge":"beads","mount":"garland","text":"Hi there","single":true,"holeD":"x"}"#);
        assert_eq!((g.o.h, g.o.w, g.o.ring, g.o.thicken, g.o.hole_d), (20.0, 48.0, 100.0, 5.0, 4.0));
        assert_eq!((g.o.shape.as_str(), g.o.edge.as_str(), g.o.mount.as_str()), ("oval", "beads", "garland"));
        assert_eq!(items(&g.o), vec!["Hi there".to_string()]);
        g.o.single = false;
        assert_eq!(items(&g.o).concat(), "Hithere");
    }

    #[test]
    fn same_toppers_and_layout_as_the_app_with_the_recorded_outlines() {
        // Zwilling: Umrisse der Zeichen aus der Aufnahme der App (Browser), dazu die Werte des Falls → dieselben Punkte wie
        // die Aufnahme (letterTopper.ts), verschoben wie lt_place
        let tx = Texts::new("en");
        for c in cases().iter().filter(|c| ["square several letters", "oval letters", "square single line"].contains(&c["name"].as_str().unwrap())) {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let o = &c["job"]["o"];
            let mut g = LetterTopper::default();
            g.load(&o.to_string());
            let t = g.o.topper();
            assert_eq!(
                (t.shape, t.edge, t.w, t.h, t.ring, t.mount, t.stick_w, t.stick_l, t.hole_d, t.thicken),
                (job.o.shape.clone(), job.o.edge.clone(), job.o.w, job.o.h, job.o.ring, job.o.mount.clone(), job.o.stick_w, job.o.stick_l, job.o.hole_d, job.o.thicken)
            );
            let chars: Vec<String> = (0..job.texts.len()).map(|i| format!("{i}")).collect();
            let out = g.build_with(&ctx(&tx, [300.0, 200.0]), &chars, job.texts.clone(), Vec::new());
            let want = c["want"].as_array().unwrap();
            assert_eq!(out.parts.len(), want.len());
            let cuts: Vec<Multi> = want.iter().map(|r| serde_json::from_value(r["cut"].clone()).unwrap()).collect();
            // Lage unabhängig nachgerechnet wie lt_place
            let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
            for (i, (p, r)) in out.parts.iter().zip(want).enumerate() {
                let b = bounds(&cuts[i]);
                if x > 10.0 && x + (b.x1 - b.x0) > 290.0 {
                    x = 10.0;
                    y += row_h + 5.0;
                    row_h = 0.0;
                }
                let d = [x - b.x0, y - b.y0];
                let cut: Vec<&Line> = p.lines.iter().filter(|l| l.mode != "engrave").collect();
                let got: Vec<Vec<XY>> = cut.iter().map(|l| l.pts.clone()).collect();
                assert_eq!(got, rings(&r["cut"], d), "{} [{i}]", c["name"]);
                // erster Ring jeder Fläche außen, die übrigen innen
                let m: Multi = serde_json::from_value(r["cut"].clone()).unwrap();
                let modes: Vec<&str> = m.iter().flat_map(|poly| (0..poly.len()).map(|k| if k == 0 { "outside" } else { "inside" })).collect();
                assert_eq!(cut.iter().map(|l| l.mode).collect::<Vec<_>>(), modes);
                let eng: Vec<&Line> = p.lines.iter().filter(|l| l.mode == "engrave").collect();
                let wl = r["lines"].as_array().unwrap();
                assert_eq!(eng.len(), wl.len());
                for (l, w) in eng.iter().zip(wl) {
                    let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(w["pts"].clone()).unwrap().iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                    assert_eq!((&l.pts, l.closed), (&pts, w["closed"].as_bool().unwrap()));
                }
                assert_eq!(p.label, chars[i]);
                x += b.x1 - b.x0 + 5.0;
                row_h = row_h.max(b.y1 - b.y0);
            }
            if c["name"] == "square several letters" {
                // 5 × 70 mm passen nicht in 280 mm: zweite Reihe
                assert!(out.parts[4].lines[0].pts.iter().any(|q| q[1] > 150.0));
            }
        }
    }

    #[test]
    fn default_toppers_build_from_the_font_with_info_and_texts() {
        let tx = Texts::new("en");
        let g = LetterTopper::default();
        let o = g.build(&ctx(&tx, [400.0, 300.0]));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert_eq!(o.parts.len(), 3);
        assert_eq!(o.parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        assert!(o.info[0].starts_with("3 "), "{}", o.info[0]);
        assert_eq!(o.done, tx.tv("lt.done", &[("n", "3".into())]));
        let mut e = LetterTopper::default();
        e.o.text = "  ".into();
        let x = e.build(&ctx(&tx, [400.0, 300.0]));
        assert!(!x.ok() && x.info == vec![tx.t("lt.empty")]);
        let mut keys: Vec<String> = ["lt.title", "lt.desc", "lt.single", "lt.thicken", "lt.shape", "lt.edge", "lt.h", "lt.w", "lt.ring", "lt.mount", "lt.stickW", "lt.stickL",
            "lt.holeD", "lt.info", "lt.empty", "lt.dropped", "lt.place", "lt.done", "text.font", "text.bold"]
            .map(String::from)
            .to_vec();
        keys.extend(SHAPES.iter().map(|k| format!("lt.shape.{k}")));
        keys.extend(EDGES.iter().map(|k| format!("lt.edge.{k}")));
        keys.extend(MOUNTS.iter().map(|k| format!("lt.mount.{k}")));
        assert!(super::super::boxkit::missing(&keys).is_empty(), "{:?}", super::super::boxkit::missing(&keys));
    }
}
