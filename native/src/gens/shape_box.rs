//! FORMBOX (Kiste in beliebiger Form) – Felder, Vorgaben und Grenzen wie src-ui/fbx.rs + gens3.rs (sbx_def, sbx_load, sbx_insert),
//! Rechnung `shape_outline()`, `sized_area()`, `shape_box()` aus core/src/shapebox.rs.
//! „Buchstabe oder Ziffer“ wie letter_area (100 mm hoch, Schrift über fontlib.rs; Einzellinien-Schrift hat keine Fläche),
//! „Eigene Form“ aus der Auswahl beim Öffnen (around.rs) oder der gespeicherten Form.
use super::boxkit::{panel_parts, panels_of};
use super::orn::{take_row, unpack_area, Packed};
use super::{check, num, pick, take_bool, take_enum, take_num, take_text, Ctx, Generator, Layout, Out};
use crate::fontlib;
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::polyclip::{self, Multi, Op};
use crate::shapebox::{shape_box, shape_outline, sized_area, ShapeBoxOptions, FORMS};
use eframe::egui;
use serde_json::{json, Value};

/// Formen in der Reihenfolge der Gruppen (SHAPE_GROUPS)
const OWN: [&str; 28] = [
    "circle", "oval", "triangle", "square", "pentagon", "hexagon", "octagon", "heart", "star", "arch", "tree", "bell", "ball", "mitten", "stocking", "sweater", "snowman",
    "house", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom",
];
/// eigene Formen, Umrisse aus contours.rs, Buchstabe und eigene Form
fn kinds() -> Vec<&'static str> {
    [&OWN[..], &FORMS[..], &["letter", "custom"]].concat()
}
/// Formen, deren Name schon beim Deko-Anhänger steht (shapeLabelKey)
const ORNAMENT_NAMED: [&str; 16] = ["heart", "star", "arch", "tree", "bell", "ball", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"];
const WALLS: [&str; 2] = ["flex", "segments"];
/// größtes Maß (mm); die Rechnung nimmt Kisten nur bis dahin. Ein riesiger Biegeradius hielt sie sonst endlos auf
const MAX: f64 = 5000.0;

fn label_key(k: &str) -> String {
    format!("{}{k}", if ORNAMENT_NAMED.contains(&k) { "orn.shape." } else if FORMS.contains(&k) { "form." } else { "fbx.shape." })
}

#[derive(Clone, Debug, PartialEq)]
struct Opts {
    kind: String,
    w: f64,
    d: f64,
    keep: bool,
    h: f64,
    t: f64,
    kerf: f64,
    finger: f64,
    rim: f64,
    bend: f64,
    tool: f64,
    /// None = Vorgabe nach Maschine (Fräse: Segmente, sonst Biegestreifen)
    wall: Option<String>,
    lid: bool,
    points: f64,
    text: String,
    font: String,
    bold: bool,
    custom: Packed,
}

fn defaults() -> Opts {
    Opts {
        kind: "heart".into(),
        w: 120.0,
        d: 100.0,
        keep: true,
        h: 60.0,
        t: 3.0,
        kerf: 0.1,
        finger: 10.0,
        rim: 3.0,
        bend: 9.0,
        tool: 0.0,
        wall: None,
        lid: true,
        points: 5.0,
        text: "A".into(),
        font: "Open Sans".into(),
        bold: true,
        custom: Vec::new(),
    }
}

/// höchstens zwei Zeichen wie `slice(0, 2)` (UTF-16, halbe Zeichen fallen weg)
fn two(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if out.encode_utf16().count() + ch.len_utf16() > 2 {
            break;
        }
        out.push(ch);
    }
    out
}

/// Buchstabe/Ziffer als Fläche (letter_area): eine offene Linie (Einzellinien-Schrift) = keine Fläche.
/// Zweiter Wert: Ersatzschrift genommen
fn letter_area(text: &str, font: &str, bold: bool) -> Result<(Multi, bool), fontlib::Fail> {
    let p = crate::textshape::TextParams { height_mm: 100.0, ..crate::textshape::plate_params(text, font, bold, 140.0) };
    let (t, missing) = fontlib::trace(&p, true)?;
    if t.closed.iter().any(|c| !c) {
        return Ok((Vec::new(), missing));
    }
    let rings: Vec<Multi> = t
        .loops
        .iter()
        .filter(|l| l.len() >= 3)
        .map(|l| {
            let mut r = l.clone();
            r.push(r[0]);
            vec![vec![r]]
        })
        .collect();
    Ok((if rings.is_empty() { Vec::new() } else { polyclip::run(Op::Xor, &rings).unwrap_or_default() }, missing))
}

/// Rohform der Kiste (rawArea) und ein Hinweis zur Schrift
fn raw_area(b: &Opts, c: &Ctx) -> (Multi, Option<String>) {
    let tx = c.tx;
    match b.kind.as_str() {
        "custom" => (unpack_area(&b.custom), None),
        "letter" => {
            let txt = b.text.trim();
            if txt.is_empty() {
                return (Vec::new(), None);
            }
            match letter_area(txt, &b.font, b.bold) {
                Ok((m, missing)) => (m, missing.then(|| tx.tv("text.fontMissing", &[("font", b.font.clone()), ("fallback", crate::textshape::FALLBACK_FONT.into())]))),
                Err(fontlib::Fail::Load(e)) => (Vec::new(), Some(tx.tv("text.fontLoadError", &[("e", e)]))),
                Err(_) => (Vec::new(), Some(tx.t("nat.fontsMissing"))),
            }
        }
        k => (shape_outline(k, b.points).unwrap_or_default(), None),
    }
}

/// Rechen-Auftrag (job() in fbx.rs): Rohform auf Größe, Wandart je Maschine, Fräser nur bei festen Wänden
fn job(b: &Opts, c: &Ctx, raw: &Multi, kerf: f64) -> ShapeBoxOptions {
    let wall = b.wall_of(c.mode);
    let area = if raw.is_empty() { Vec::new() } else { sized_area(raw, b.w, if b.keep { 0.0 } else { b.d }) };
    ShapeBoxOptions { area, h: b.h, t: b.t, kerf, finger: b.finger, wall: wall.clone(), lid: b.lid, rim: b.rim, bend: b.bend, tool: if wall == "flex" { 0.0 } else { b.tool } }
}

pub struct ShapeBox {
    o: Opts,
    /// Auswahl beim Öffnen als eigene Form (leer = nichts Passendes ausgewählt)
    take: Packed,
}

impl Default for ShapeBox {
    fn default() -> Self {
        ShapeBox { o: defaults(), take: Vec::new() }
    }
}

impl Opts {
    fn wall_of(&self, mode: &str) -> String {
        self.wall.clone().unwrap_or_else(|| if mode == "mill" { "segments" } else { "flex" }.to_string())
    }
    /// wie read() im Fenster: keine Zahl oder kleiner 0 = Vorgabe
    fn norm(&self) -> Opts {
        let d = defaults();
        let mut o = self.clone();
        for (v, dv) in [(&mut o.w, d.w), (&mut o.d, d.d), (&mut o.h, d.h), (&mut o.t, d.t), (&mut o.kerf, d.kerf), (&mut o.finger, d.finger), (&mut o.rim, d.rim), (&mut o.bend, d.bend), (&mut o.tool, d.tool)] {
            if !(v.is_finite() && *v >= 0.0) {
                *v = dv;
            }
            // etwas über der Grenze bleibt darüber: dann meldet die Rechnung „zu groß“
            *v = v.min(MAX + 1.0);
        }
        o.kerf = o.kerf.min(5.0);
        o.points = if o.points.is_finite() && o.points >= 0.0 { js_round(o.points) } else { d.points };
        o
    }
}

impl Generator for ShapeBox {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        super::look::Look::panel(true)
    }
    fn key(&self) -> &'static str {
        "shapeBox"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_shape_box"
    }
    fn title_key(&self) -> &'static str {
        "fbx.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("fbx.desc")
    }
    fn place_key(&self) -> &'static str {
        "box.create"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        let o = &mut self.o;
        // Maße: Zahl > 0 (Größen) bzw. ≥ 0 (Schnittspalt, Fräser) wie in sbx_load
        for (k, v) in [("w", &mut o.w), ("d", &mut o.d), ("h", &mut o.h), ("t", &mut o.t), ("finger", &mut o.finger), ("rim", &mut o.rim), ("bend", &mut o.bend)] {
            take_num(&s, k, v, f64::MIN_POSITIVE, f64::MAX);
        }
        take_num(&s, "kerf", &mut o.kerf, 0.0, f64::MAX);
        take_num(&s, "tool", &mut o.tool, 0.0, f64::MAX);
        take_num(&s, "points", &mut o.points, 0.0, f64::MAX);
        take_bool(&s, "keep", &mut o.keep);
        take_bool(&s, "lid", &mut o.lid);
        take_enum(&s, "kind", &mut o.kind, &kinds());
        let mut wall = String::new();
        take_enum(&s, "wall", &mut wall, &WALLS);
        o.wall = (!wall.is_empty()).then_some(wall);
        take_text(&s, "text", &mut o.text, 2);
        o.text = two(&o.text);
        take_text(&s, "font", &mut o.font, 80);
        take_bool(&s, "bold", &mut o.bold);
        if let Some(c) = s.get("custom").filter(|c| c.is_array()) {
            o.custom = serde_json::from_value(c.clone()).unwrap_or_default();
        }
    }
    fn save(&self) -> String {
        let o = self.o.norm();
        let mut v = json!({
            "kind": o.kind, "w": o.w, "d": o.d, "keep": o.keep, "h": o.h, "t": o.t, "kerf": o.kerf, "finger": o.finger, "rim": o.rim, "bend": o.bend,
            "tool": o.tool, "lid": o.lid, "points": o.points, "text": o.text, "font": o.font, "bold": o.bold, "custom": o.custom,
        });
        if let Some(w) = &o.wall {
            v["wall"] = json!(w);
        }
        v.to_string()
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.take = a.take.clone();
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        let opts: Vec<(String, String)> = kinds().iter().map(|k| (k.to_string(), tx.t(&label_key(k)))).collect();
        super::choose(ui, "bx-form", tx.t("fbx.shape"), &mut o.kind, &opts);
        if o.kind == "star" {
            num(ui, tx.t("fbx.points"), &mut o.points, 4.0, 12.0, 1.0, "");
        }
        if o.kind == "letter" {
            super::text(ui, tx.t("fbx.letter"), &mut o.text, 2);
            o.text = two(&o.text);
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "fbx", &mut o.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut o.bold);
        }
        if o.kind == "custom" {
            take_row(ui, tx, &self.take, &mut o.custom);
        }
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("fbx.w"), &mut o.w, 0.0, MAX, 1.0, "mm");
        check(ui, tx.t("fbx.keep"), &mut o.keep);
        if !o.keep {
            num(ui, tx.t("fbx.d"), &mut o.d, 0.0, MAX, 1.0, "mm");
        }
        num(ui, tx.t("fbx.h"), &mut o.h, 0.0, MAX, 1.0, "mm");
        check(ui, tx.t("fbx.lid"), &mut o.lid);
        super::form::card(ui, c.tx, "fit");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, MAX, 0.1, "mm");
        let mut wall = o.wall_of(c.mode);
        pick(ui, tx, "sb-wall", tx.t("fbx.wall"), &mut wall, &WALLS, "fbx.wall.");
        o.wall = Some(wall.clone());
        if wall == "flex" {
            num(ui, tx.t("fbx.bend"), &mut o.bend, 2.0, MAX, 0.5, "mm");
        } else {
            num(ui, tx.t("box.tool"), &mut o.tool, 0.0, MAX, 0.5, "mm");
        }
        num(ui, tx.t("fbx.finger"), &mut o.finger, 1.0, MAX, 0.5, "mm");
        num(ui, tx.t("fbx.rim"), &mut o.rim, 1.0, MAX, 0.5, "mm");
        num(ui, tx.t("box.kerf"), &mut o.kerf, 0.0, 5.0, 0.01, "mm");
    }
    fn has3d(&self) -> bool {
        true
    }
    /// fertige Kiste ohne Schnittspalt, nur ohne Fehler – wie fbx.rs
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let b = self.o.norm();
        let raw = raw_area(&b, c).0;
        let ok = shape_box(&job(&b, c, &raw, b.kerf))["error"].as_str().unwrap_or("").is_empty();
        let ps = if ok { shape_box(&job(&b, c, &raw, 0.0))["panels"].clone() } else { json!([]) };
        Some((ps, b.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, b) = (c.tx, self.o.norm());
        let wall = b.wall_of(c.mode);
        let (raw, note) = raw_area(&b, c);
        let mut warn: Vec<String> = note.into_iter().collect();
        let r = shape_box(&job(&b, c, &raw, b.kerf));
        let e = r["error"].as_str().unwrap_or("");
        if !e.is_empty() {
            warn.push(tx.tv(e, &[("t", js_num(b.t))]));
            return Out { warn, ..Default::default() };
        }
        let g = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
        let ps = panels_of(&r["panels"]);
        let mut s = tx.tv("fbx.info", &[("n", ps.len().to_string()), ("w", to_fixed(g("W"), 1)), ("d", to_fixed(g("D"), 1)), ("h", to_fixed(g("H"), 1))]);
        if wall == "flex" {
            let l: Vec<String> = r["walls"].as_array().map(|a| a.iter().map(|w| to_fixed(w["length"].as_f64().unwrap_or(f64::NAN), 0)).collect()).unwrap_or_default();
            s.push_str(" · ");
            s.push_str(&tx.tv("fbx.stripLen", &[("l", l.join(" + "))]));
        }
        let dropped = g("dropped");
        if dropped != 0.0 && !dropped.is_nan() {
            s.push_str(" · ");
            s.push_str(&tx.tv("fbx.warn.dropped", &[("n", js_num(dropped))]));
        }
        if g("longest") > c.bed[0].max(c.bed[1]) {
            warn.push(tx.tv("fbx.warn.bed", &[("l", to_fixed(g("longest"), 0))]));
        }
        Out {
            parts: panel_parts(&ps, tx, "fbx.title", c.bed[0]),
            layout: Layout::Keep,
            info: vec![s, format!("{} {}", tx.t(&format!("fbx.note.{wall}")), tx.t("fbx.note.fit"))],
            warn,
            done: tx.tv("box.done", &[("n", ps.len().to_string())]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [600.0, 600.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn default_heart_box_with_flex_wall() {
        let tx = Texts::new("en");
        let g = ShapeBox::default();
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        // Boden, Rahmenring, mindestens ein Biegestreifen, Deckel (aussen + innen)
        let n = o.parts.len();
        assert!(n >= 4, "{n}");
        assert_eq!(o.done, tx.tv("box.done", &[("n", n.to_string())]));
        // Boden = erste Platte: so breit wie eingegeben (120 mm) plus der Schnittspalt 0,1 mm (je Seite 0,05)
        let xs: Vec<f64> = o.parts[0].lines[0].pts.iter().map(|p| p[0]).collect();
        let w = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((w - 120.1).abs() < 0.05, "{w}");
        // auf der Fräse ist die Wand aus Segmenten
        let mill = Ctx { tx: &tx, bed: [600.0, 600.0], mode: "mill", tool_d: Some(3.0) };
        assert!(g.build(&mill).ok());
    }

    #[test]
    fn too_small_gives_an_error_message_and_texts_exist() {
        let tx = Texts::new("en");
        let mut g = ShapeBox::default();
        g.load(r#"{"w":0.5,"kind":"letter","text":"ABC","font":"Pacifico","custom":[[[0,0],[1,0],[1,1]]]}"#);
        assert_eq!((g.o.kind.as_str(), g.o.text.as_str(), g.o.font.as_str()), ("letter", "AB", "Pacifico"));
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((&s["text"], &s["custom"]), (&json!("AB"), &json!([[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]])));
        assert!(!g.build(&ctx(&tx)).ok());
        g.o.h = 0.0;
        g.o.w = 120.0;
        let _ = g.build(&ctx(&tx));
        let mut keys: Vec<String> = kinds().iter().map(|k| label_key(k)).collect();
        keys.extend(["fbx.letter", "fbx.take", "fbx.customSet", "fbx.customNone", "text.font", "text.bold", "fbx.shape", "fbx.points", "fbx.w", "fbx.keep", "fbx.d", "fbx.h", "box.t", "fbx.wall", "fbx.wall.flex", "fbx.wall.segments", "fbx.bend", "box.tool", "fbx.lid",
            "fbx.finger", "fbx.rim", "box.kerf", "fbx.info", "fbx.stripLen", "fbx.warn.dropped", "fbx.warn.bed", "fbx.note.flex", "fbx.note.segments", "fbx.note.fit", "box.done",
            "fbx.err.noShape", "fbx.err.tooSmall", "fbx.err.tight", "fbx.err.narrow"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }

    /// Wolke, Katze und Co. ergeben eine ganze Kiste mit beiden Arten von Wand
    #[test]
    fn the_new_outlines_become_boxes() {
        let tx = Texts::new("de");
        for kind in FORMS {
            for wall in WALLS {
                let mut g = ShapeBox::default();
                g.load(&format!(r#"{{"kind":"{kind}","w":160,"wall":"{wall}"}}"#));
                assert_eq!(g.o.kind, kind);
                let o = g.build(&ctx(&tx));
                assert!(o.ok() && o.parts.len() >= 4, "{kind} {wall}: {} {:?}", o.parts.len(), o.warn);
            }
        }
    }

    /// Buchstabe: Fläche aus der Schrift (Loch im A fällt als Kiste weg wie in der App), Einzellinien-Schrift geht nicht;
    /// eigene Form: Auswahl beim Öffnen, so breit wie eingegeben
    #[test]
    fn letter_and_own_shape() {
        use super::super::around::Around;
        let tx = Texts::new("en");
        let c = ctx(&tx);
        let (a, missing) = letter_area("A", "Open Sans", true).ok().unwrap();
        assert!(!missing && a.len() == 1 && a[0].len() == 2, "{}", a.len());
        assert!(letter_area("A", crate::textshape::SINGLE_LINE_FONT, false).ok().unwrap().0.is_empty());
        let mut g = ShapeBox::default();
        g.load(r#"{"kind":"letter","text":"B","w":150}"#);
        let width = |o: &Out| {
            let xs: Vec<f64> = o.parts[0].lines[0].pts.iter().map(|p| p[0]).collect();
            xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min)
        };
        let o = g.build(&c);
        assert!(o.ok() && (width(&o) - 150.1).abs() < 0.1, "{:?}", o.warn);
        g.o.text = " ".into();
        assert_eq!(g.build(&c).warn, vec![tx.t("fbx.err.noShape")]);
        // eigene Form: ohne Auswahl nichts, mit Auswahl ein Dreieck
        g.o.kind = "custom".into();
        assert!(!g.build(&c).ok());
        let tri = json!({ "id": "t", "type": "polyline", "closed": true, "points": [{ "x": 0, "y": 0 }, { "x": 80, "y": 0 }, { "x": 40, "y": 60 }] });
        g.opened(&Around::of(&[&tri], vec![]));
        g.o.custom = g.take.clone();
        let o = g.build(&c);
        assert!(o.ok() && (width(&o) - 150.1).abs() < 0.1, "{:?}", o.warn);
    }
}
