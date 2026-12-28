//! DEKO-ANHÄNGER – Felder, Vorgaben und Grenzen wie src-ui/orn.rs + gens3.rs (orn_def, orn_load, orn_place, orn_insert),
//! Rechnung `ornament()` aus core/src/ornament.rs, Themen aus core/src/themes.rs.
//! Name und zweite Zeile wie trace_orn der App (10 mm, mittig, Zeilenabstand 140 %, bei zwei/drei Schichten 185 %), Schrift
//! über fontlib.rs/textshape.rs (die App zeichnet sie im Browser nach – die Text-Linien weichen leicht ab).
//! Aufs Bett wie orn_place: Anhänger in die Bettmitte (Schnitt + Gravur-Fläche + Ritzlinien eine Gruppe), Name als eigene
//! Schicht 8 mm darüber, Grundplatte (zwei Schichten) als eigene Gruppe 8 mm rechts daneben, das Ganze bleibt mittig.
//! „Eigene Form“: die Auswahl beim Öffnen (around.rs) oder die gespeicherte Form (`custom`).
use super::boxkit::{area_lines, hint};
use super::{check, num, pick, random_seed, take_bool, take_text, Ctx, Generator, Layout, Line, Out, Part, XY};
use crate::fontlib::{self, Fail};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::{bounds, union};
use crate::ornament::{ornament, FORM_SHAPES, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, Multi, Op};
use crate::texts::Texts;
use crate::themes::{self, Key};
use eframe::egui;
use serde_json::{json, Value};

const HANGERS: [&str; 3] = ["hole", "ring", "none"];
const INNERS: [&str; 5] = ["engrave", "cut", "band", "score", "layer"];
const LAYERS: [&str; 3] = ["1", "2", "3"];

pub type Packed = Vec<Vec<[f64; 2]>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub theme: String,
    pub shape: String,
    pub points: f64,
    pub size: f64,
    pub text: String,
    pub line2: String,
    pub font: String,
    pub bold: bool,
    pub text_size: f64,
    pub inner: String,
    pub hanger: String,
    pub hole_d: f64,
    pub border: bool,
    pub deco: String,
    pub vertical: bool,
    /// "1", "2" oder "3"
    pub layers: String,
    pub topper: String,
    pub scene: String,
    pub seed: f64,
    pub custom: Packed,
}

/// orn_def der App (die Werte, die das Fenster beim ersten Öffnen zeigt)
pub fn defaults() -> Opts {
    Opts {
        theme: "christmas".into(),
        shape: "ball".into(),
        points: 5.0,
        size: 80.0,
        text: "Andreas".into(),
        line2: String::new(),
        font: "Pacifico".into(),
        bold: false,
        text_size: 100.0,
        inner: "engrave".into(),
        hanger: "hole".into(),
        hole_d: 4.0,
        border: false,
        deco: "none".into(),
        vertical: false,
        layers: "1".into(),
        topper: "none".into(),
        scene: "trees".into(),
        seed: 1.0,
        custom: Vec::new(),
    }
}

/// Name einer Form in den Texten
pub fn shape_key(k: &str) -> String {
    format!("{}{k}", if FORM_SHAPES.contains(&k) { "form." } else { "orn.shape." })
}
/// Listen eines Themas wie applyTheme() im Fenster
fn shapes_of(th: &str) -> Vec<&'static str> {
    let mut l = themes::list(th, Key::Shapes);
    l.push("custom");
    l
}
fn with_none(th: &str, k: Key) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, k));
    l
}

/// gespeicherter Umriss wieder als Fläche – unpack_area() in src-ui/orn.rs (unpackArea() in shapeBox.ts)
pub fn unpack_area(raw: &Packed) -> Multi {
    let mut rings: Vec<Multi> = Vec::new();
    for r in raw.iter().take(60) {
        let mut pts: Vec<[f64; 2]> = r.iter().filter(|q| q[0].is_finite() && q[1].is_finite()).take(2000).copied().collect();
        if pts.len() >= 3 {
            pts.push(pts[0]);
            rings.push(vec![vec![pts]]);
        }
    }
    match rings.len() {
        0 => Vec::new(),
        1 => rings.remove(0),
        _ => polyclip::run(Op::Xor, &rings).unwrap_or_default(),
    }
}

/// „Eigene Form“: Knopf „Auswahl übernehmen“ und Hinweis. Ist noch keine Form da, wird die Auswahl gleich genommen
pub fn take_row(ui: &mut egui::Ui, tx: &Texts, take: &Packed, custom: &mut Packed) {
    if custom.is_empty() && !take.is_empty() {
        *custom = take.clone();
    }
    ui.label("");
    if ui.add_enabled(!take.is_empty(), egui::Button::new(tx.t("fbx.take"))).clicked() {
        *custom = take.clone();
    }
    ui.end_row();
    hint(ui, tx.t(if custom.is_empty() { "fbx.customNone" } else { "fbx.customSet" }));
}

/// Zeilen wie trace_orn: beide getrimmt, leere weg, mit Zeilenumbruch verbunden
pub fn joined(a: &str, b: &str) -> String {
    [a, b].iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Text als Gravur (trace_orn): leer = ohne Text; fehlt die Schrift, ein Hinweis in `warn`
pub fn trace(tx: &Texts, text: &str, font: &str, bold: bool, spacing: f64, warn: &mut Vec<String>) -> OrnamentText {
    trace_at(tx, text, font, bold, spacing, 10.0, warn)
}
/// Schrift in dieser Höhe (mm) nachfahren, für große Schilder
pub fn trace_at(tx: &Texts, text: &str, font: &str, bold: bool, spacing: f64, height: f64, warn: &mut Vec<String>) -> OrnamentText {
    trace_wide(tx, text, font, bold, spacing, [height, 0.0], warn)
}
/// … `size` = Höhe und zusätzlicher Abstand der Zeichen
pub fn trace_wide(tx: &Texts, text: &str, font: &str, bold: bool, spacing: f64, size: [f64; 2], warn: &mut Vec<String>) -> OrnamentText {
    if text.is_empty() {
        return OrnamentText::default();
    }
    match fontlib::plate_text_wide(text, font, bold, spacing, size[0], size[1]) {
        Ok((v, missing)) => {
            if missing {
                warn.push(tx.tv("text.fontMissing", &[("font", font.to_string()), ("fallback", crate::textshape::FALLBACK_FONT.into())]));
            }
            serde_json::from_value(v).unwrap_or_default()
        }
        Err(e) => {
            warn.push(match e {
                Fail::Load(e) => tx.tv("text.fontLoadError", &[("e", e)]),
                _ => tx.t("nat.fontsMissing"),
            });
            OrnamentText::default()
        }
    }
}

pub fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Ritzlinien `[{pts, closed}]` um `d` verschoben (score_lines der App: auf der Linie, -0,3 mm, isScore)
pub fn score_lines(v: &Value, d: XY) -> Vec<Line> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap_or_default();
            Line { pts: pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), closed: l["closed"].as_bool().unwrap_or(false), mode: "engrave" }
        })
        .collect()
}

/// Gravur-Fläche (engrave() der App: Tasche, -0,5 mm) um `d` verschoben
pub fn engrave_lines(m: &Multi, d: XY) -> Vec<Line> {
    area_lines(m, d).into_iter().map(|l| Line { mode: "engraveArea", ..l }).collect()
}

pub struct Ornament {
    pub o: Opts,
    /// Auswahl beim Öffnen als eigene Form (leer = nichts Passendes ausgewählt)
    take: Packed,
}

impl Default for Ornament {
    fn default() -> Self {
        Ornament { o: defaults(), take: Vec::new() }
    }
}

impl Opts {
    fn text_lines(&self) -> f64 {
        [&self.text, &self.line2].iter().filter(|x| !x.trim().is_empty()).count() as f64
    }
    fn layers_n(&self) -> f64 {
        self.layers.parse::<f64>().unwrap_or(1.0)
    }
    /// Optionen der Rechnung wie `current` im Fenster
    pub fn calc(&self) -> OrnamentOptions {
        OrnamentOptions {
            shape: self.shape.clone(),
            size: self.size,
            points: self.points,
            hanger: self.hanger.clone(),
            hole_d: self.hole_d,
            inner: self.inner.clone(),
            text_size: self.text_size,
            border: self.border,
            deco: self.deco.clone(),
            vertical: Some(self.vertical),
            layers: Some(self.layers_n()),
            topper: Some(self.topper.clone()),
            scene: Some(self.scene.clone()),
            seed: Some(self.seed),
            text_lines: Some(self.text_lines()),
            custom_area: (self.shape == "custom").then(|| unpack_area(&self.custom)),
        }
    }
    /// Zeilenabstand des Namens: mehr bei zwei/drei Schichten (Steg unter der ersten Zeile)
    pub fn spacing(&self) -> f64 {
        if self.layers != "1" { 185.0 } else { 140.0 }
    }
}

/// Teile aufs Bett wie orn_place (mm, schon an ihrer Stelle): Anhänger, Namens-Schicht, Grundplatte
pub fn placed(r: &Value, bed: XY, name: &str) -> Vec<Part> {
    let (cut, top, back) = (multi(&r["cut"]), multi(&r["top"]), multi(&r["back"]));
    let Ok(u) = union(&[cut.clone(), top.clone()]) else { return Vec::new() };
    let b = bounds(&u);
    let lift = if top.is_empty() { 0.0 } else { (b.y1 - b.y0 + 8.0) / 2.0 };
    let dx = bed[0] / 2.0 - (b.x0 + b.x1) / 2.0;
    let dy = bed[1] / 2.0 - (b.y0 + b.y1) / 2.0 - lift;
    // mit Grundplatte rückt alles um die halbe Breite der Platte (+ 8 mm) nach links
    let sx = if back.is_empty() {
        0.0
    } else {
        let bb = bounds(&back);
        bb.x1 - bb.x0 + 8.0
    };
    let left = -sx / 2.0;
    let mv = |m: &Multi, ddx: f64, ddy: f64| -> Multi { m.iter().map(|p| p.iter().map(|rg| rg.iter().map(|q| [q[0] + ddx, q[1] + ddy]).collect()).collect()).collect() };
    let label = name.to_string();
    let mut main = area_lines(&mv(&cut, dx, dy), [left, 0.0]);
    main.extend(engrave_lines(&mv(&multi(&r["engrave"]), dx, dy), [left, 0.0]));
    main.extend(score_lines(&r["lines"], [dx + left, dy]));
    let mut parts = vec![Part { lines: main, label: label.clone() }];
    let top_lines = area_lines(&mv(&top, dx, dy + 2.0 * lift), [left, 0.0]);
    if !top_lines.is_empty() {
        parts.push(Part { lines: top_lines, label: label.clone() });
    }
    if !back.is_empty() {
        let (bx, by) = (dx + sx / 2.0, dy);
        let mut bl = area_lines(&mv(&back, bx, by), [0.0, 0.0]);
        bl.extend(engrave_lines(&mv(&multi(&r["backEngrave"]), bx, by), [0.0, 0.0]));
        bl.extend(score_lines(&r["backLines"], [bx, by]));
        parts.push(Part { lines: bl, label });
    }
    parts
}

fn arr_len(v: &Value) -> usize {
    v.as_array().map(|a| a.len()).unwrap_or(0)
}

impl Generator for Ornament {
    fn look(&self, _c: &Ctx, _out: &Out) -> super::look::Look {
        // wie orn.rs der App: Anhänger Holz, Namens-Schicht hell, Grundplatte rot mit heller Gravur
        use super::look::*;
        let light = egui::Color32::from_rgb(0xc9, 0xa2, 0x7a);
        let red = egui::Color32::from_rgb(0x7a, 0x2e, 0x2e);
        let back = Paint::wood().fill(red, red).area(light).lines(light, light);
        let mut parts = vec![Paint::wood()];
        if self.o.inner == "layer" {
            parts.push(Paint::wood().fill(CREAM, BURN));
        }
        parts.push(back);
        Look::wood().with_parts(parts)
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "ornament"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_ornament"
    }
    fn title_key(&self) -> &'static str {
        "orn.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("orn.desc")
    }
    fn place_key(&self) -> &'static str {
        "orn.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // orn_load: immer von den Vorgaben aus
        self.o = defaults();
        let o = &mut self.o;
        // orn_load: Zahlen > 0, dann die Grenzen von read() (Punkte gerundet)
        let pos = |k: &str| s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0);
        if let Some(v) = pos("size") {
            o.size = v.clamp(20.0, 1000.0);
        }
        if let Some(v) = pos("points") {
            o.points = js_round(v.clamp(5.0, 12.0));
        }
        if let Some(v) = pos("holeD") {
            o.hole_d = v.clamp(1.0, 30.0);
        }
        if let Some(v) = pos("textSize") {
            o.text_size = v.clamp(20.0, 100.0);
        }
        take_text(&s, "text", &mut o.text, 60);
        take_text(&s, "line2", &mut o.line2, 60);
        take_text(&s, "font", &mut o.font, 60);
        take_bool(&s, "bold", &mut o.bold);
        take_bool(&s, "border", &mut o.border);
        take_bool(&s, "vertical", &mut o.vertical);
        if let Some(l) = s.get("layers").and_then(|x| x.as_f64()).filter(|x| *x == 2.0 || *x == 3.0) {
            o.layers = js_num(l);
        }
        if let Some(th) = s.get("theme").and_then(|x| x.as_str()).filter(|x| themes::is_theme(x)) {
            o.theme = th.to_string();
        }
        if let Some(v) = s.get("seed").and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0) {
            o.seed = v;
        }
        if let Some(c) = s.get("custom").filter(|c| c.is_array()) {
            o.custom = serde_json::from_value(c.clone()).unwrap_or_default();
        }
        if let Some(h) = s.get("hanger").and_then(|x| x.as_str()).filter(|x| HANGERS.contains(x)) {
            o.hanger = h.to_string();
        }
        if let Some(h) = s.get("inner").and_then(|x| x.as_str()).filter(|x| INNERS.contains(x)) {
            o.inner = h.to_string();
        }
        // Formen, Aufsätze, Verzierungen, Landschaften: nur was zum Thema gehört (applyTheme beim Öffnen), sonst der erste
        let st = |k: &str, cur: &str| s.get(k).and_then(|x| x.as_str()).unwrap_or(cur).to_string();
        o.shape = themes::keep(&shapes_of(&o.theme), &st("shape", &o.shape));
        o.deco = themes::keep(&with_none(&o.theme, Key::Decos), &st("deco", &o.deco));
        o.topper = themes::keep(&with_none(&o.theme, Key::Toppers), &st("topper", &o.topper));
        o.scene = themes::keep(&with_none(&o.theme, Key::Scenes), &st("scene", &o.scene));
    }
    fn save(&self) -> String {
        // Reihenfolge wie read() im Fenster
        let o = &self.o;
        json!({
            "theme": o.theme, "shape": o.shape, "points": o.points, "size": o.size, "text": o.text, "line2": o.line2, "font": o.font,
            "bold": o.bold, "textSize": o.text_size, "inner": o.inner, "hanger": o.hanger, "holeD": o.hole_d, "border": o.border,
            "deco": o.deco, "vertical": o.vertical, "layers": o.layers_n(), "topper": o.topper, "scene": o.scene, "seed": o.seed,
            "textLines": o.text_lines(), "custom": o.custom,
        })
        .to_string()
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.take = a.take.clone();
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        let before = o.theme.clone();
        pick(ui, tx, "orn-theme", tx.t("deco.theme"), &mut o.theme, &themes::THEMES, "deco.theme.");
        if o.theme != before {
            // change_theme: Formen, Verzierung, Aufsatz bleiben, wenn es sie gibt; Landschaft = die erste des Themas
            o.shape = themes::keep(&shapes_of(&o.theme), &o.shape);
            o.deco = themes::keep(&with_none(&o.theme, Key::Decos), &o.deco);
            o.topper = themes::keep(&with_none(&o.theme, Key::Toppers), &o.topper);
            let first = themes::list(&o.theme, Key::Scenes).first().map(|s| s.to_string()).unwrap_or_else(|| o.scene.clone());
            o.scene = themes::keep(&with_none(&o.theme, Key::Scenes), &first);
        }
        pick(ui, tx, "orn-shape", tx.t("orn.shape"), &mut o.shape, &shapes_of(&o.theme), "orn.shape.");
        pick(ui, tx, "orn-layers", tx.t("orn.layers"), &mut o.layers, &LAYERS, "orn.layers.");
        if o.layers != "1" {
            pick(ui, tx, "orn-scene", tx.t("orn.scene"), &mut o.scene, &with_none(&o.theme, Key::Scenes), "orn.scene.");
            if o.scene != "none" {
                ui.label("");
                if ui.button(tx.t("orn.dice")).clicked() {
                    o.seed = random_seed();
                }
                ui.end_row();
            }
        }
        if o.shape == "custom" {
            take_row(ui, tx, &self.take, &mut o.custom);
        }
        if o.shape == "star" {
            if num(ui, tx.t("orn.points"), &mut o.points, 5.0, 12.0, 1.0, "") {
                o.points = js_round(o.points);
            }
        }
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("orn.size"), &mut o.size, 20.0, 1000.0, 1.0, "mm");
        super::form::card(ui, c.tx, "text");
        super::deco_text(ui, tx, tx.t("orn.text"), &mut o.text, 40, "");
        super::deco_text(ui, tx, tx.t("orn.line2"), &mut o.line2, 40, &tx.t("orn.line2Ph"));
        ui.label(tx.t("text.font"));
        crate::textwin::font_combo(ui, tx, "orn", &mut o.font);
        ui.end_row();
        check(ui, tx.t("text.bold"), &mut o.bold);
        check(ui, tx.t("orn.vertical"), &mut o.vertical);
        num(ui, tx.t("orn.textSize"), &mut o.text_size, 20.0, 100.0, 5.0, "%");
        // nur Rahmen: der Name steht immer auf dem Steg
        if o.layers != "3" {
            pick(ui, tx, "orn-inner", tx.t("orn.inner"), &mut o.inner, &INNERS, "orn.inner.");
        }
        super::form::card(ui, c.tx, "hang");
        pick(ui, tx, "orn-topper", tx.t("orn.topper"), &mut o.topper, &with_none(&o.theme, Key::Toppers), "orn.topper.");
        pick(ui, tx, "orn-hang", tx.t("orn.hanger"), &mut o.hanger, &HANGERS, "orn.hang.");
        if o.hanger != "none" {
            num(ui, tx.t("orn.holeD"), &mut o.hole_d, 1.0, 30.0, 0.5, "mm");
        }
        super::form::card(ui, c.tx, "deco");
        pick(ui, tx, "orn-deco", tx.t("orn.deco"), &mut o.deco, &with_none(&o.theme, Key::Decos), "orn.deco.");
        check(ui, tx.t("orn.border"), &mut o.border);
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let txt = trace(tx, &joined(&o.text, &o.line2), &o.font, o.bold, o.spacing(), &mut warn);
        let Ok(r) = ornament(&o.calc(), &txt) else { return Out { warn, ..Default::default() } };
        let g = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
        let info = vec![tx.tv("orn.info", &[("w", g("w")), ("h", g("h"))])];
        // ein Hinweis wie im Fenster
        let (pieces, dropped) = (r["pieces"].as_f64().unwrap_or(0.0), r["dropped"].as_f64().unwrap_or(0.0));
        if !txt.lines.is_empty() && o.inner != "score" {
            warn.push(tx.t("orn.openFont"));
        } else if pieces > 1.0 {
            warn.push(tx.tv("orn.pieces", &[("n", js_num(pieces))]));
        } else if dropped != 0.0 && dropped.is_finite() {
            warn.push(tx.tv("orn.dropped", &[("n", js_num(dropped))]));
        }
        if arr_len(&r["cut"]) == 0 {
            return Out { info, warn, ..Default::default() };
        }
        let name = o.text.trim();
        let name = if name.is_empty() { tx.t("orn.title") } else { name.to_string() };
        let key = if arr_len(&r["back"]) > 0 {
            "orn.doneTwo"
        } else if arr_len(&r["top"]) > 0 {
            "orn.doneLayer"
        } else {
            "orn.done"
        };
        Out { parts: placed(&r, c.bed, &name), layout: Layout::Offset([0.0, 0.0]), info, warn, done: tx.tv(key, &[("w", g("w")), ("h", g("h"))]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }
    fn bb(ls: &[Line]) -> [f64; 4] {
        ls.iter().flat_map(|l| l.pts.iter()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
    }

    /// Zwilling: Werte wie das Fenster (orn_def, ohne Text), Rechnung wie die App, Lage wie orn_place – Punkt für Punkt
    #[test]
    fn twin_default_without_text_matches_the_app_point_for_point() {
        let tx = Texts::new("en");
        let mut g = Ornament::default();
        g.o.text.clear();
        let out = g.build(&ctx(&tx));
        // was das Fenster der App rechnet: dieselben Optionen (read() mit orn_def), kein Text
        let want = ornament(
            &OrnamentOptions {
                shape: "ball".into(), size: 80.0, points: 5.0, hanger: "hole".into(), hole_d: 4.0, inner: "engrave".into(), text_size: 100.0, border: false,
                deco: "none".into(), vertical: Some(false), layers: Some(1.0), topper: Some("none".into()), scene: Some("trees".into()), seed: Some(1.0),
                text_lines: Some(0.0), custom_area: None,
            },
            &OrnamentText::default(),
        )
        .unwrap();
        let cut = multi(&want["cut"]);
        let b = bounds(&cut);
        let (dx, dy) = (200.0 - (b.x0 + b.x1) / 2.0, 150.0 - (b.y0 + b.y1) / 2.0);
        let mut lines = Vec::new();
        for poly in &cut {
            for (i, rg) in poly.iter().enumerate() {
                let mut pts: Vec<XY> = rg.iter().map(|q| [q[0] + dx + 0.0, q[1] + dy + 0.0]).collect();
                if pts.first() == pts.last() {
                    pts.pop();
                }
                lines.push(Line::closed(pts, if i == 0 { "outside" } else { "inside" }));
            }
        }
        assert_eq!(out.parts.len(), 1);
        assert_eq!(out.parts[0].lines, lines);
        assert_eq!(out.parts[0].label, tx.t("orn.title"));
        assert_eq!(out.layout, Layout::Offset([0.0, 0.0]));
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(out.done, tx.tv("orn.done", &[("w", to_fixed(want["w"].as_f64().unwrap(), 1)), ("h", to_fixed(want["h"].as_f64().unwrap(), 1))]));
    }

    /// Zwilling mit Grundplatte (zwei Schichten, Landschaft, Verzierung): Rahmen links, Platte 8 mm rechts, zusammen mittig
    #[test]
    fn twin_two_layers_put_the_back_plate_beside_the_frame() {
        let tx = Texts::new("en");
        let mut g = Ornament::default();
        g.o.text.clear();
        g.load(r#"{"layers":2,"scene":"village","deco":"stars","border":true,"text":""}"#);
        assert_eq!((g.o.layers.as_str(), g.o.scene.as_str(), g.o.deco.as_str()), ("2", "village", "stars"));
        let out = g.build(&ctx(&tx));
        let want = ornament(&g.o.calc(), &OrnamentText::default()).unwrap();
        let (cut, back) = (multi(&want["cut"]), multi(&want["back"]));
        assert!(!back.is_empty());
        assert_eq!(out.parts.len(), 2);
        let b = bounds(&cut);
        let bb0 = bounds(&back);
        let sx = bb0.x1 - bb0.x0 + 8.0;
        let (dx, dy) = (200.0 - (b.x0 + b.x1) / 2.0, 150.0 - (b.y0 + b.y1) / 2.0);
        // erster Ring des Rahmens Punkt für Punkt
        let first: Vec<XY> = cut[0][0][..cut[0][0].len() - 1].iter().map(|q| [q[0] + dx - sx / 2.0, q[1] + dy]).collect();
        assert_eq!(out.parts[0].lines[0].pts, first);
        let firstb: Vec<XY> = back[0][0][..back[0][0].len() - 1].iter().map(|q| [q[0] + (dx + sx / 2.0), q[1] + dy]).collect();
        assert_eq!(out.parts[1].lines[0].pts, firstb);
        // Rand als Ritzlinien am Rahmen, Motive als Gravur auf der Platte
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "engrave"));
        assert!(out.parts[1].lines.iter().any(|l| l.mode == "engraveArea"));
        assert!(out.done.starts_with(&tx.t("orn.doneTwo").split('{').next().unwrap().to_string()));
        // Anzahl der Linien je Teil wie die App sie legt
        let n_cut: usize = cut.iter().map(|p| p.len()).sum::<usize>() + multi(&want["engrave"]).iter().map(|p| p.len()).sum::<usize>() + arr_len(&want["lines"]);
        assert_eq!(out.parts[0].lines.len(), n_cut);
        let n_back: usize = back.iter().map(|p| p.len()).sum::<usize>() + multi(&want["backEngrave"]).iter().map(|p| p.len()).sum::<usize>() + arr_len(&want["backLines"]);
        assert_eq!(out.parts[1].lines.len(), n_back);
    }

    /// Name als eigene Schicht (Fläche „layer“): zweite Gruppe über dem Anhänger; Text ist lose verglichen (Schrift)
    #[test]
    fn name_as_layer_is_lifted_above_and_default_name_is_engraved() {
        let tx = Texts::new("en");
        let mut g = Ornament::default();
        let o = g.build(&ctx(&tx));
        assert!(o.ok());
        assert_eq!(o.parts[0].label, "Andreas");
        assert!(o.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        g.o.inner = "layer".into();
        let o = g.build(&ctx(&tx));
        assert_eq!(o.parts.len(), 2, "{:?}", o.warn);
        let (a, t) = (bb(&o.parts[0].lines), bb(&o.parts[1].lines));
        assert!(t[1] > a[3] + 7.9, "{a:?} {t:?}");
    }

    #[test]
    fn load_follows_the_app_and_theme_lists() {
        let mut g = Ornament::default();
        g.load(r#"{"theme":"halloween","shape":"bunny","size":5000,"points":7.6,"topper":"bow","layers":4,"seed":0,"text":"abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijkl","inner":"x","hanger":"ring"}"#);
        // „bunny“ und „bow“ gehören nicht zu Halloween → erster Eintrag
        assert_eq!((g.o.shape.as_str(), g.o.topper.as_str(), g.o.size, g.o.points, g.o.layers.as_str(), g.o.seed), ("pumpkin", "none", 1000.0, 8.0, "1", 1.0));
        assert_eq!((g.o.text.chars().count(), g.o.inner.as_str(), g.o.hanger.as_str()), (60, "engrave", "ring"));
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!((s["layers"].as_f64(), s["textLines"].as_f64(), s["theme"].as_str()), (Some(1.0), Some(1.0), Some("halloween")));
        let mut h = Ornament::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        // eigene Form: der gespeicherte Umriss
        let tx = Texts::new("en");
        h.o.shape = "custom".into();
        h.o.custom = vec![vec![[0.0, 0.0], [60.0, 0.0], [60.0, 50.0], [0.0, 50.0]]];
        assert!(h.build(&ctx(&tx)).ok());
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = ["orn.title", "orn.desc", "orn.place", "deco.theme", "orn.shape", "orn.layers", "orn.scene", "orn.dice", "fbx.customNone", "fbx.customSet", "orn.points",
            "orn.size", "orn.text", "orn.line2", "orn.line2Ph", "text.font", "text.bold", "orn.vertical", "orn.textSize", "orn.inner", "orn.topper", "orn.hanger", "orn.holeD",
            "orn.deco", "orn.border", "orn.info", "orn.openFont", "orn.pieces", "orn.dropped", "orn.done", "orn.doneLayer", "orn.doneTwo"]
            .map(String::from)
            .to_vec();
        keys.extend(LAYERS.iter().map(|k| format!("orn.layers.{k}")));
        keys.extend(INNERS.iter().map(|k| format!("orn.inner.{k}")));
        keys.extend(HANGERS.iter().map(|k| format!("orn.hang.{k}")));
        for th in themes::THEMES {
            keys.push(format!("deco.theme.{th}"));
            keys.extend(shapes_of(th).iter().map(|s| shape_key(s)));
            keys.extend(with_none(th, Key::Toppers).iter().map(|s| format!("orn.topper.{s}")));
            keys.extend(with_none(th, Key::Decos).iter().map(|s| format!("orn.deco.{s}")));
            keys.extend(with_none(th, Key::Scenes).iter().map(|s| format!("orn.scene.{s}")));
        }
        keys.sort();
        keys.dedup();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
