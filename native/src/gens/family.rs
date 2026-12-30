//! FAMILIEN-SCHMUCK – Felder, Vorgaben und Grenzen wie src-ui/fam.rs + gens2.rs (fam_def, fam_load, fam_place),
//! Rechnung `family_deco()` aus core/src/familydeco.rs. Jeder Name wie trace_orn der App (10 mm, mittig, 140 %),
//! Schrift über fontlib.rs/textshape.rs (die Text-Linien weichen leicht von der App ab).
//! Aufs Bett wie fam_place: alle Teile zusammen in die Bettmitte (wie in der Vorschau aufgehängt), jedes Teil eine Gruppe
//! (Schnitt, Gravur als Fläche, Ritzlinien).
use super::boxkit::{area_lines, hint};
use super::orn::{engrave_lines, multi, score_lines, trace};
use super::{check, Ctx, Generator, Layout, Out, Part, XY};
use crate::familydeco::{family_deco, FamilyOptions, FIRST, MOTIFS};
use crate::jsmath::to_fixed;
use crate::nameconnect::{bounds, union};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Value};

const LAYOUTS: [&str; 5] = ["branch", "joined", "tree", "house", "heart"];
/// ein Stück mit allen Namen untereinander; braucht mehr Höhe als ein Anhänger
const WHOLE: [&str; 3] = ["tree", "house", "heart"];
const BARS: [&str; 2] = ["plain", "branch"];
const INNERS: [&str; 2] = ["engrave", "score"];
const MAX_NAMES: usize = 12;
/// Vorgabe-Namen der App (fam_load)
const DEFAULT_NAMES: &str = "Anna\nBen\nClara\nDavid";

/// Text-Schlüssel des Motivs wie motifKey() in familyDeco.ts
fn motif_key(m: &str) -> String {
    match m {
        "hat" => "fam.motif.hat".into(),
        "mitten" | "stocking" | "snowman" => format!("fbx.shape.{m}"),
        _ if FIRST.contains(&m) => format!("orn.shape.{m}"),
        _ => format!("form.{m}"),
    }
}

/// wie slice(0, n) im Fenster (UTF-16-Einheiten)
pub fn cut16(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

/// Namen je Zeile, getrimmt, höchstens 30 Zeichen, leere weg (name_list im Fenster)
fn name_list(s: &str) -> Vec<String> {
    s.split('\n').map(|x| x.trim().chars().take(30).collect::<String>()).filter(|x| !x.is_empty()).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub layout: String,
    pub motif: String,
    pub bar: String,
    pub size: f64,
    pub hole_d: f64,
    pub inner: String,
    /// None = noch nichts gespeichert: der Familienname der Sprache (fam.defaultFamily)
    pub family: Option<String>,
    pub names: String,
    pub font: String,
    pub bold: bool,
}

/// fam_def + Vorgabe-Namen
fn defaults() -> Opts {
    Opts {
        layout: "branch".into(),
        motif: "ball".into(),
        bar: "branch".into(),
        size: 50.0,
        hole_d: 4.0,
        inner: "engrave".into(),
        family: None,
        names: DEFAULT_NAMES.into(),
        font: "Pacifico".into(),
        bold: false,
    }
}

impl Opts {
    fn family_of(&self, tx: &Texts) -> String {
        self.family.clone().unwrap_or_else(|| cut16(&tx.t("fam.defaultFamily"), 40))
    }
    fn calc(&self) -> FamilyOptions {
        FamilyOptions { layout: self.layout.clone(), motif: self.motif.clone(), bar: self.bar.clone(), size: self.size, hole_d: self.hole_d, inner: self.inner.clone() }
    }
}

pub struct Family {
    pub o: Opts,
}

impl Default for Family {
    fn default() -> Self {
        Family { o: defaults() }
    }
}

/// Teile aufs Bett wie fam_place (mm, an ihrer Stelle)
pub fn placed(r: &Value, bed: XY, label: &str) -> Vec<Part> {
    let list: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let cuts: Vec<Multi> = list.iter().map(|p| multi(&p["cut"])).collect();
    let Ok(u) = union(&cuts) else { return Vec::new() };
    let b = bounds(&u);
    let d = [bed[0] / 2.0 - (b.x0 + b.x1) / 2.0, bed[1] / 2.0 - (b.y0 + b.y1) / 2.0];
    list.iter()
        .zip(&cuts)
        .map(|(p, c)| {
            let mut lines = area_lines(c, d);
            lines.extend(engrave_lines(&multi(&p["engrave"]), d));
            lines.extend(score_lines(&p["lines"], d));
            Part { lines, label: label.to_string() }
        })
        .collect()
}

impl Generator for Family {
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "family"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_family"
    }
    fn title_key(&self) -> &'static str {
        "fam.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("fam.desc")
    }
    fn place_key(&self) -> &'static str {
        "orn.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // fam_load: immer von den Vorgaben aus
        self.o = defaults();
        let o = &mut self.o;
        // matchDefaults: nur bekannte Schlüssel in ihrer Art; Listenwerte aus den Listen, Zahlen > 0
        let st = |k: &str| s.get(k).and_then(|x| x.as_str());
        for (k, v, list) in [("layout", &mut o.layout, &LAYOUTS[..]), ("motif", &mut o.motif, &MOTIFS[..]), ("bar", &mut o.bar, &BARS[..]), ("inner", &mut o.inner, &INNERS[..])] {
            if let Some(x) = st(k).filter(|x| list.contains(x)) {
                *v = x.to_string();
            }
        }
        if let Some(x) = s.get("size").and_then(|x| x.as_f64()).filter(|x| *x > 0.0) {
            o.size = x;
        }
        if let Some(x) = s.get("holeD").and_then(|x| x.as_f64()).filter(|x| *x > 0.0) {
            o.hole_d = x;
        }
        if let Some(x) = st("family") {
            o.family = Some(cut16(x, 40));
        }
        if let Some(x) = st("names") {
            o.names = cut16(x, 600);
        }
        if let Some(x) = st("font") {
            o.font = cut16(x, 4000);
        }
        super::take_bool(&s, "bold", &mut o.bold);
    }
    fn save(&self) -> String {
        // Reihenfolge wie Opts im Fenster; ohne eigenen Familiennamen bleibt der der Sprache
        let o = &self.o;
        let mut v = json!({
            "layout": o.layout, "motif": o.motif, "bar": o.bar, "size": o.size, "holeD": o.hole_d, "inner": o.inner,
            "family": o.family, "names": o.names, "font": o.font, "bold": o.bold,
        });
        if o.family.is_none() {
            if let Some(m) = v.as_object_mut() {
                m.remove("family");
            }
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let tx = c.tx;
        let o = &mut self.o;
        if o.family.is_none() {
            o.family = Some(o.family_of(tx));
        }
        let sel = |ui: &mut egui::Ui, id: &str, label: String, v: &mut String, list: &[&str], key: &dyn Fn(&str) -> String| {
            let opts: Vec<(String, String)> = list.iter().map(|k| (k.to_string(), key(k))).collect();
            super::choose(ui, id, label, v, &opts);
        };
        super::form::card(ui, c.tx, "shape");
        let before = o.layout.clone();
        sel(ui, "fam-layout", tx.t("fam.layout"), &mut o.layout, &LAYOUTS, &|k| tx.t(&format!("fam.layout.{k}")));
        // von Anhängern zum ganzen Stück und zurück: die Höhe passt sonst nie
        if WHOLE.contains(&before.as_str()) != WHOLE.contains(&o.layout.as_str()) {
            o.size = if WHOLE.contains(&o.layout.as_str()) { o.size.max(160.0) } else { o.size.min(50.0) };
        }
        super::form::card(ui, c.tx, "text");
        if let Some(f) = o.family.as_mut() {
            super::text(ui, tx.t("fam.family"), f, 40);
        }
        ui.label(tx.t("fam.names"));
        ui.add_sized([super::form::COL, 90.0], egui::TextEdit::multiline(&mut o.names).char_limit(600));
        ui.end_row();
        if !WHOLE.contains(&o.layout.as_str()) {
            super::form::card(ui, c.tx, "deco");
            sel(ui, "fam-motif", tx.t("fam.motif"), &mut o.motif, &MOTIFS, &|k| tx.t(&motif_key(k)));
            sel(ui, "fam-bar", tx.t("fam.bar"), &mut o.bar, &BARS, &|k| tx.t(&format!("fam.bar.{k}")));
        }
        super::form::card(ui, c.tx, "size");
        // read(): Zahl größer 0 (ohne Obergrenze – die Rechnung meldet zu klein/zu groß)
        super::num(ui, tx.t("fam.size"), &mut o.size, 0.1, f64::MAX, 1.0, "mm");
        super::num(ui, tx.t("orn.holeD"), &mut o.hole_d, 0.1, f64::MAX, 0.5, "mm");
        super::form::card(ui, c.tx, "font");
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, "fam", &mut o.font);
        ui.end_row();
        check(ui, tx.t("text.bold"), &mut o.bold);
        sel(ui, "fam-inner", tx.t("orn.inner"), &mut o.inner, &INNERS, &|k| tx.t(&format!("orn.inner.{k}")));
        hint(ui, format!("{} {}", tx.t(&format!("fam.note.{}", o.layout)), tx.t("fbx.note.fit")));
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let family = o.family_of(tx);
        let list = name_list(&o.names);
        let one = |s: &str, warn: &mut Vec<String>| if s.trim().is_empty() { OrnamentText::default() } else { trace(tx, s.trim(), &o.font, o.bold, 140.0, warn) };
        let fam = one(&family, &mut warn);
        let names: Vec<OrnamentText> = list.iter().take(MAX_NAMES).map(|s| one(s, &mut warn)).collect();
        warn.dedup();
        let r = family_deco(&o.calc(), &fam, &names).unwrap_or_else(|e| json!({ "parts": [], "threads": [], "error": e, "w": 0, "h": 0 }));
        let err = r["error"].as_str().unwrap_or("");
        if !err.is_empty() {
            warn.push(tx.t(err));
            return Out { warn, ..Default::default() };
        }
        let (w, h) = (r["w"].as_f64().unwrap_or(f64::NAN), r["h"].as_f64().unwrap_or(f64::NAN));
        let n = r["parts"].as_array().map(|a| a.len()).unwrap_or(0);
        if list.len() > MAX_NAMES {
            warn.push(tx.tv("fam.warn.many", &[("n", MAX_NAMES.to_string())]));
        }
        if w > c.bed[0] || h > c.bed[1] {
            warn.push(format!("⚠ {}", tx.t("fam.warn.bed")));
        }
        let label = family.trim();
        let label = if label.is_empty() { tx.t("fam.title") } else { cut16(label, 40) };
        Out {
            parts: placed(&r, c.bed, &label),
            layout: Layout::Offset([0.0, 0.0]),
            info: vec![tx.tv("fam.info", &[("n", n.to_string()), ("w", to_fixed(w, 0)), ("h", to_fixed(h, 0))])],
            warn,
            done: tx.tv("fam.done", &[("n", n.to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::Line;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 400.0], mode: "laser", tool_d: None }
    }
    fn traced(s: &str) -> OrnamentText {
        let (v, _) = crate::fontlib::plate_text(s, "Pacifico", false, 140.0).ok().unwrap();
        serde_json::from_value(v).unwrap()
    }

    /// Zwilling: Vorgaben wie fam_load (englischer Familienname, vier Namen), dieselben nachgezeichneten Namen in die
    /// Rechnung der App, Lage wie fam_place – Punkt für Punkt (nur die Buchstaben selbst kommen aus der Schrift-Datei)
    #[test]
    fn twin_defaults_match_the_app_point_for_point() {
        let tx = Texts::new("en");
        let out = Family::default().build(&ctx(&tx));
        assert!(out.ok() && out.warn.is_empty(), "{:?}", out.warn);
        let fam = traced(&tx.t("fam.defaultFamily"));
        let names: Vec<OrnamentText> = ["Anna", "Ben", "Clara", "David"].iter().map(|s| traced(s)).collect();
        let want = family_deco(&FamilyOptions { layout: "branch".into(), motif: "ball".into(), bar: "branch".into(), size: 50.0, hole_d: 4.0, inner: "engrave".into() }, &fam, &names).unwrap();
        let parts = want["parts"].as_array().unwrap();
        let cuts: Vec<Multi> = parts.iter().map(|p| multi(&p["cut"])).collect();
        let b = bounds(&union(&cuts).unwrap());
        let d = [300.0 - (b.x0 + b.x1) / 2.0, 200.0 - (b.y0 + b.y1) / 2.0];
        assert_eq!(out.parts.len(), parts.len());
        // Leiste + 4 Anhänger
        assert_eq!(out.parts.len(), 5);
        for ((got, p), c) in out.parts.iter().zip(parts).zip(&cuts) {
            let mut e: Vec<Line> = Vec::new();
            for (k, mode) in [(c.clone(), ("outside", "inside")), (multi(&p["engrave"]), ("engraveArea", "engraveArea"))] {
                for poly in &k {
                    for (i, rg) in poly.iter().enumerate() {
                        let mut pts: Vec<XY> = rg.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                        if pts.first() == pts.last() {
                            pts.pop();
                        }
                        if pts.len() >= 3 {
                            e.push(Line::closed(pts, if i == 0 { mode.0 } else { mode.1 }));
                        }
                    }
                }
            }
            for l in p["lines"].as_array().unwrap() {
                let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap().iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                e.push(Line { pts, closed: l["closed"].as_bool().unwrap(), mode: "engrave" });
            }
            assert_eq!(got.lines, e);
            assert_eq!(got.label, tx.t("fam.defaultFamily"));
        }
        assert!(out.parts.iter().any(|p| p.lines.iter().any(|l| l.mode == "engraveArea")));
        assert_eq!(out.done, tx.tv("fam.done", &[("n", "5".into())]));
    }

    /// every motif is kept when saved and gives the right number of pieces
    #[test]
    fn every_motif_can_be_chosen() {
        let tx = Texts::new("de");
        for (i, motif) in MOTIFS.into_iter().enumerate() {
            let (layout, parts) = [("branch", 3), ("joined", 1)][i % 2];
            let mut g = Family::default();
            g.load(&json!({ "layout": layout, "motif": motif, "size": 60, "names": "Anna\nBen", "bar": "plain" }).to_string());
            assert_eq!(g.o.motif, motif);
            let o = g.build(&ctx(&tx));
            assert!(o.ok() && o.warn.is_empty() && o.parts.len() == parts, "{motif} {layout}: {} {:?}", o.parts.len(), o.warn);
        }
    }

    /// Haus und Herz: ein Teil, mit den vier Vorgabe-Namen und mit zwölf
    #[test]
    fn house_and_heart_are_one_piece() {
        let tx = Texts::new("de");
        for layout in ["house", "heart"] {
            for (size, names) in [(160.0, DEFAULT_NAMES.to_string()), (380.0, (1..=12).map(|i| format!("Name {i}")).collect::<Vec<_>>().join("\n"))] {
                let mut g = Family::default();
                g.load(&json!({ "layout": layout, "size": size, "names": names }).to_string());
                let o = g.build(&ctx(&tx));
                assert!(o.ok() && o.warn.is_empty() && o.parts.len() == 1, "{layout} {size}: {:?}", o.warn);
                assert!(o.parts[0].lines.iter().filter(|l| l.mode == "engraveArea").count() >= 5);
            }
        }
    }

    #[test]
    fn errors_limits_and_saved_values() {
        let tx = Texts::new("en");
        let mut g = Family::default();
        g.o.names = " \n ".into();
        let o = g.build(&ctx(&tx));
        assert!(!o.ok() && o.warn == vec![tx.t("fam.err.noNames")]);
        g.o.names = (1..=14).map(|i| format!("N{i}")).collect::<Vec<_>>().join("\n");
        g.o.layout = "tree".into();
        g.o.size = 40.0;
        assert_eq!(g.build(&ctx(&tx)).warn, vec![tx.t("fam.err.tooSmall")]);
        g.o.size = 200.0;
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.warn.contains(&tx.tv("fam.warn.many", &[("n", "12".into())])), "{:?}", o.warn);
        // gespeichert ohne eigenen Familiennamen: beim Lesen wieder der der Sprache
        let s: Value = serde_json::from_str(&Family::default().save()).unwrap();
        assert!(s.get("family").is_none());
        g.load(r#"{"layout":"x","size":-3,"holeD":"5","family":"The Testers","names":"A\nB","bold":true,"motif":"hat"}"#);
        assert_eq!((g.o.layout.as_str(), g.o.size, g.o.hole_d, g.o.family.as_deref(), g.o.bold, g.o.motif.as_str()), ("branch", 50.0, 4.0, Some("The Testers"), true, "hat"));
        let mut h = Family::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        let mut keys: Vec<String> = ["fam.title", "fam.desc", "orn.place", "fam.layout", "fam.family", "fam.defaultFamily", "fam.names", "fam.motif", "fam.bar", "fam.size", "orn.holeD",
            "text.font", "text.bold", "orn.inner", "fbx.note.fit", "fam.info", "fam.warn.many", "fam.warn.bed", "fam.err.noNames", "fam.err.tooSmall", "fam.done"]
            .map(String::from)
            .to_vec();
        keys.extend(LAYOUTS.iter().flat_map(|k| [format!("fam.layout.{k}"), format!("fam.note.{k}")]));
        keys.extend(BARS.iter().map(|k| format!("fam.bar.{k}")));
        keys.extend(INNERS.iter().map(|k| format!("orn.inner.{k}")));
        keys.extend(MOTIFS.iter().map(|k| motif_key(k)));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
