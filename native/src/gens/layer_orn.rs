//! SCHICHT-ANHÄNGER – Fenster zu `layer_ornament()` aus core/src/layerorn.rs: 2 bis 5 gleich große Schichten (hinten
//! Grundplatte mit Himmel, dazwischen Fenster mit Landschaft, vorne Rahmen mit Zierrand), Aufhängeloch durch alle.
//! Name wie die Schattenbox (185 % Zeilenabstand, Schrift über fontlib.rs/textshape.rs): graviert auf der Grundplatte,
//! auf einem Band vorn oder als Buchstaben vorn. Mehrere Namen = eine Reihe gleicher Anhänger.
//! Gravur je Schicht hell / mittel / dunkel / aus (Folge „hinten dunkel“, „vorne dunkel“, „gleich“ oder je Schicht): in
//! der Vorschau Fläche × Faktor, beim Einfügen eigene Füll-Ebenen bzw. Frästiefen (genpost.rs `finish_tones`).
//! Eigene Farbe je Schicht nur für die Vorschau (2D und 3D), z. B. für bemalte oder verschiedene Hölzer.
//! Eigener Umriss und eigene Silhouette kommen aus der Auswahl beim Öffnen (wie „Eigene Form“ beim Deko-Anhänger).
//! Aufs Bett: alle Schichten nebeneinander ab (10, 10) mm, 8 mm Abstand, hinten zuerst; jede Schicht eine Gruppe.
//! 3D: die Schichten aufeinander gestapelt in ihrer Dicke („Auseinander“ zieht sie entlang der Höhe auseinander).
use super::boxkit::{area_lines, hint, rows};
use super::orn::{joined, multi, score_lines, take_row, trace, unpack_area, Packed};
use super::{check, choose, num, pick, random_seed, take_bool, take_text, Ctx, Generator, Layout, Line, Out, Part, TONE_MODES};
use crate::jsmath::{js_round, to_fixed};
use crate::layerorn::{layer_ornament, LayerOrnOptions};
use crate::nameconnect::bounds;
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::themes::{self, Key};
use crate::texts::Texts;
use eframe::egui;
use serde_json::{json, Value};

/// Formen mit genug Platz für ein Fenster (ohne Schneeflocke: ihre Arme wären zu schmal)
const SHAPES: [&str; 39] = [
    "ball", "bell", "heart", "tree", "star", "arch", "egg", "pumpkin", "ghost", "bat", "flower", "bunny", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom",
    "clover", "drop", "cloud", "apple", "shield", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
    "whale",
];
/// eigene Formen dieses Anhängers (Texte `lo.shape.*`)
const OWN_SHAPES: [&str; 4] = ["house", "lantern", "globe", "custom"];
const HANGERS: [&str; 2] = ["hole", "ring"];
const SKIES: [&str; 3] = ["engrave", "cut", "none"];
const RIMS: [&str; 5] = ["stars", "hearts", "dots", "line", "none"];
const LAYERS: [&str; 4] = ["2", "3", "4", "5"];
const FILLS: [&str; 4] = ["scenes", "all", "edges", "none"];
const NAME_AT: [&str; 3] = ["back", "banner", "cut"];
const TONE_SCHEMES: [&str; 4] = ["backDark", "frontDark", "same", "own"];
/// Gravur je Schicht: 0 aus, 1 hell, 2 mittel, 3 dunkel
const TONES: [&str; 4] = ["0", "1", "2", "3"];
/// so viele Namen höchstens in einer Reihe
pub const MAX_NAMES: usize = 20;
/// Helligkeit der Gravur in der Vorschau: Fläche × Faktor
const TONE_K: [f32; 3] = [0.8, 0.6, 0.4];
/// Farben je Schicht ab Werk (hinten dunkler)
const COLORS: [[u8; 3]; 5] = [[118, 78, 44], [160, 114, 70], [192, 150, 100], [216, 180, 130], [236, 206, 162]];

/// eigene Landschaften (layerscene.rs) je Thema
fn extra_scenes(th: &str) -> Vec<&'static str> {
    match th {
        "christmas" => vec!["snowmen", "lanterns", "candles", "sleigh", "fence"],
        "easter" | "spring" => vec!["bunnies"],
        "halloween" => vec!["spooky"],
        "summer" => vec!["beach"],
        "autumn" => vec!["harvest"],
        "all" => crate::layerscene::KINDS.to_vec(),
        _ => Vec::new(),
    }
}

fn shapes_of(th: &str) -> Vec<&'static str> {
    let mut l: Vec<&'static str> = themes::list(th, Key::Shapes).into_iter().filter(|s| SHAPES.contains(s)).collect();
    if l.is_empty() {
        l = SHAPES.to_vec();
    }
    if th == "christmas" || th == "all" {
        l.extend(["house", "lantern", "globe"]);
    }
    l.push("custom");
    l
}
fn scenes_of(th: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, Key::Scenes));
    l.extend(extra_scenes(th));
    l.push("own");
    l
}
fn toppers_of(th: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, Key::Toppers));
    l
}
/// Text einer Form bzw. Landschaft: eigene unter `lo.*`, die übrigen wie beim Deko-Anhänger
fn shape_text(k: &str) -> String {
    if OWN_SHAPES.contains(&k) { format!("lo.shape.{k}") } else { super::orn::shape_key(k) }
}
fn scene_text(k: &str) -> String {
    if k == "own" || crate::layerscene::KINDS.contains(&k) { format!("lo.scene.{k}") } else { format!("orn.scene.{k}") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub calc: LayerOrnOptions,
    pub text: String,
    pub line2: String,
    pub font: String,
    pub bold: bool,
    /// weitere Namen, je Zeile einer (jeder ein eigener Anhänger)
    pub names: String,
    /// Folge der Gravur-Stufen (TONE_SCHEMES)
    pub tones: String,
    /// Stufen je Schicht bei „own“ (0 = hinten)
    pub own_tones: [String; 5],
    /// Laser: Leistung % je Stufe, Geschwindigkeit der Gravur
    pub pow: [f64; 3],
    pub eng_speed: f64,
    /// Fräsen: Tiefe je Stufe
    pub depth: [f64; 3],
    /// eigene Farbe je Schicht (nur Vorschau)
    pub own_colors: bool,
    pub colors: [[u8; 3]; 5],
    /// eigener Umriss und eigene Silhouette (aus der Auswahl)
    pub custom: Packed,
    pub own: Packed,
}

fn defaults() -> Opts {
    Opts {
        calc: LayerOrnOptions::default(),
        text: String::new(),
        line2: String::new(),
        font: "Pacifico".into(),
        bold: false,
        names: String::new(),
        tones: "backDark".into(),
        own_tones: ["3", "2", "2", "2", "1"].map(String::from),
        pow: [20.0, 40.0, 70.0],
        eng_speed: 3000.0,
        depth: [0.3, 0.6, 1.0],
        own_colors: false,
        colors: COLORS,
        custom: Vec::new(),
        own: Vec::new(),
    }
}

#[derive(Default)]
pub struct LayerOrnament {
    pub o: Opts,
    /// Auswahl beim Öffnen (für eigenen Umriss und eigene Silhouette)
    take: Packed,
}

impl Default for Opts {
    fn default() -> Self {
        defaults()
    }
}

/// Name der Schicht i von n (0 = hinten) für Teil und 3D
fn panel_name(i: usize, n: usize) -> &'static str {
    if i == 0 {
        "loBack"
    } else if i + 1 == n {
        "loFront"
    } else {
        "loMid"
    }
}

/// Stufe der Gravur je Schicht (0 = hinten): 0 aus, 1 hell, 2 mittel, 3 dunkel
pub fn tones_of(scheme: &str, own: &[String; 5], n: usize) -> Vec<u8> {
    let f = |i: usize| if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
    (0..n)
        .map(|i| match scheme {
            "frontDark" => 1 + (2.0 * f(i)).round() as u8,
            "same" => 2,
            "own" => own[i.min(4)].parse::<u8>().unwrap_or(2).min(3),
            _ => 3 - (2.0 * f(i)).round() as u8,
        })
        .collect()
}

/// Ringe als [{x, y}] ohne doppelten Endpunkt
fn ring_json(r: &[[f64; 2]]) -> Value {
    let n = if r.len() > 1 && r[0] == r[r.len() - 1] { r.len() - 1 } else { r.len() };
    json!(r[..n].iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>())
}

/// Schichten als Platten für die 3D-Ansicht: hinten auf dem Boden, jede weitere eine Dicke höher; je Schicht die
/// Helligkeit der Gravur (`markK`) und, wenn gewählt, die eigene Farbe (`tint`)
pub fn panels(r: &Value, tones: &[u8], colors: Option<&[[u8; 3]; 5]>) -> Value {
    let t = r["t"].as_f64().unwrap_or(3.0);
    let ls = r["layers"].as_array().cloned().unwrap_or_default();
    let n = ls.len();
    let mut out = Vec::new();
    for (i, l) in ls.iter().enumerate() {
        let m = multi(l);
        let Some(p) = m.first() else { continue };
        let Some(outer) = p.first() else { continue };
        let tone = tones.get(i).copied().unwrap_or(2);
        let marks: Vec<Value> = if tone == 0 { Vec::new() } else { multi(&r["engrave"][i]).iter().filter_map(|q| q.first()).map(|q| ring_json(q)).collect() };
        let mut v = json!({
            "name": panel_name(i, n), "pts": ring_json(outer), "holes": p[1..].iter().map(|h| ring_json(h)).collect::<Vec<_>>(), "marks": marks,
            "marksTop": true, "at": { "o": [0.0, 0.0, i as f64 * t], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] },
        });
        if tone > 0 {
            v["markK"] = json!(TONE_K[tone as usize - 1]);
        }
        if let Some(c) = colors {
            v["tint"] = json!(c[i.min(4)]);
        }
        out.push(v);
    }
    json!(out)
}

/// Gravur-Flächen einer Schicht in ihrer Stufe (0 = keine)
fn tone_lines(m: &Multi, d: [f64; 2], tone: u8) -> Vec<Line> {
    if tone == 0 {
        return Vec::new();
    }
    let mode = TONE_MODES[tone.min(3) as usize - 1];
    area_lines(m, d).into_iter().map(|l| Line { mode, ..l }).collect()
}

/// Teile aufs Bett: alle Schichten aller Anhänger in Reihen ab (10, 10) mm, 8 mm Abstand, umbrechen vor dem rechten
/// Rand; `label(Anhänger, Schicht, n)`; zweiter Wert: übers Bett hinaus
pub fn placed(rs: &[Value], tones: &[u8], bed: [f64; 2], label: &dyn Fn(usize, usize, usize) -> String) -> (Vec<Part>, bool) {
    let mut list: Vec<(usize, usize, usize, &Value, Multi)> = Vec::new();
    for (k, r) in rs.iter().enumerate() {
        let ls = r["layers"].as_array().cloned().unwrap_or_default();
        let n = ls.len();
        for (i, l) in ls.iter().enumerate() {
            list.push((k, i, n, r, multi(l)));
        }
    }
    let bs: Vec<_> = list.iter().map(|e| bounds(&e.4)).collect();
    let at = rows(&bs.iter().map(|b| (b.x1 - b.x0, b.y1 - b.y0)).collect::<Vec<_>>(), 8.0, bed[0] - 15.0);
    let mut parts = Vec::new();
    let (mut top, mut right): (f64, f64) = (0.0, 0.0);
    for ((k, i, n, r, m), (b, a)) in list.iter().zip(bs.iter().zip(&at)) {
        let (x, y) = (10.0 + a[0], 10.0 + a[1]);
        let d = [x - b.x0, y - b.y0];
        let mut lines = area_lines(m, d);
        lines.extend(tone_lines(&multi(&r["engrave"][*i]), d, tones.get(*i).copied().unwrap_or(2)));
        lines.extend(score_lines(&r["lines"][*i], d));
        parts.push(Part { lines, label: label(*k, *i, *n) });
        top = top.max(y + (b.y1 - b.y0));
        right = right.max(x + (b.x1 - b.x0));
    }
    (parts, top > bed[1] || right > bed[0])
}

/// Namen der Reihe: der erste aus „Text“, dann je Zeile einer (leere weg, höchstens MAX_NAMES)
pub fn name_list(first: &str, more: &str) -> Vec<String> {
    let mut l: Vec<String> = vec![first.trim().to_string()];
    l.extend(more.split('\n').map(|x| x.trim().chars().take(40).collect::<String>()).filter(|x| !x.is_empty()));
    if l.len() > 1 && l[0].is_empty() {
        l.remove(0);
    }
    l.truncate(MAX_NAMES);
    l
}

impl Opts {
    fn layers_s(&self) -> String {
        js_round(self.calc.layers).to_string()
    }
    fn n(&self) -> usize {
        js_round(self.calc.layers.clamp(2.0, 5.0)) as usize
    }
    fn tones(&self) -> Vec<u8> {
        tones_of(&self.tones, &self.own_tones, self.n())
    }
    /// Rechen-Werte mit eigenem Umriss und eigener Silhouette
    fn calc_full(&self) -> LayerOrnOptions {
        LayerOrnOptions {
            custom: if self.calc.shape == "custom" { unpack_area(&self.custom) } else { Vec::new() },
            own: if self.calc.scene == "own" { unpack_area(&self.own) } else { Vec::new() },
            ..self.calc.clone()
        }
    }
}

fn color_row(ui: &mut egui::Ui, tx: &Texts, o: &mut Opts) {
    let n = o.n();
    for i in 0..n {
        ui.label(tx.tv("lo.part", &[("i", (i + 1).to_string()), ("n", n.to_string()), ("where", tx.t(&format!("gen.3d.p.{}", panel_name(i, n))))]));
        ui.horizontal(|ui| {
            if o.tones == "own" {
                let cur = o.own_tones[i].clone();
                crate::controls::combo(format!("lo-tone{i}")).width(110.0).selected_text(tx.t(&format!("lo.tone.{cur}"))).show_ui(ui, |ui| {
                    for v in TONES {
                        ui.selectable_value(&mut o.own_tones[i], v.to_string(), tx.t(&format!("lo.tone.{v}")));
                    }
                });
            }
            if o.own_colors {
                ui.color_edit_button_srgb(&mut o.colors[i]);
            }
        });
        ui.end_row();
    }
}

impl Generator for LayerOrnament {
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        // hinten dunkel, vorne hell (wie die Schattenbox) oder die eigenen Farben; Gravur je Stufe dunkler
        use super::look::*;
        let n = self.o.n();
        let tones = self.o.tones();
        let body = |i: usize| if self.o.own_colors { let c = self.o.colors[i.min(4)]; egui::Color32::from_rgb(c[0], c[1], c[2]) } else { layer_shade(n - 1 - i, n) };
        let k = |i: usize| tones.get(i).copied().filter(|t| *t > 0).map_or(TONE_K[1], |t| TONE_K[t as usize - 1]);
        let parts = (0..out.parts.len()).map(|p| p % n).map(|i| Paint::wood().fill(body(i), BURN).area(scaled(body(i), k(i)))).collect();
        let mut lk = Look::wood().with_parts(parts);
        lk.area_k = (0..out.parts.len()).map(|p| k(p % n)).collect();
        lk.keep_body = self.o.own_colors;
        lk
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn key(&self) -> &'static str {
        "layerOrnament"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_layer_ornament"
    }
    fn title_key(&self) -> &'static str {
        "lo.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("lo.desc")
    }
    fn place_key(&self) -> &'static str {
        "lo.place"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn opened(&mut self, a: &super::around::Around) {
        self.take = a.take.clone();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = defaults();
        let o = &mut self.o;
        take_text(&s, "text", &mut o.text, 60);
        take_text(&s, "line2", &mut o.line2, 60);
        take_text(&s, "font", &mut o.font, 60);
        take_text(&s, "names", &mut o.names, 600);
        take_bool(&s, "bold", &mut o.bold);
        take_bool(&s, "ownColors", &mut o.own_colors);
        let fin = |k: &str| s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite());
        for k in 0..3 {
            if let Some(v) = s["pow"][k].as_f64().filter(|x| x.is_finite()) {
                o.pow[k] = v.clamp(1.0, 100.0);
            }
            if let Some(v) = s["depth"][k].as_f64().filter(|x| x.is_finite()) {
                o.depth[k] = v.clamp(0.05, 10.0);
            }
        }
        if let Some(v) = fin("engSpeed") {
            o.eng_speed = v.clamp(100.0, 60000.0);
        }
        for i in 0..5 {
            if let Some(v) = s["ownTones"][i].as_str().filter(|v| TONES.contains(v)) {
                o.own_tones[i] = v.to_string();
            }
            if let Some(c) = s["colors"][i].as_array().filter(|c| c.len() == 3) {
                let ch = |j: usize| c[j].as_f64().filter(|x| x.is_finite()).map(|x| x.clamp(0.0, 255.0) as u8);
                if let (Some(r), Some(g), Some(b)) = (ch(0), ch(1), ch(2)) {
                    o.colors[i] = [r, g, b];
                }
            }
        }
        for (k, v) in [("custom", &mut o.custom), ("own", &mut o.own)] {
            if let Some(c) = s.get(k).filter(|c| c.is_array()) {
                *v = serde_json::from_value(c.clone()).unwrap_or_default();
            }
        }
        if let Some(v) = s.get("tones").and_then(|x| x.as_str()).filter(|x| TONE_SCHEMES.contains(x)) {
            o.tones = v.to_string();
        }
        let c = &mut o.calc;
        let num_in = |k: &str, v: &mut f64, lo: f64, hi: f64| {
            if let Some(x) = fin(k) {
                *v = x.clamp(lo, hi);
            }
        };
        num_in("size", &mut c.size, 30.0, 600.0);
        num_in("points", &mut c.points, 5.0, 12.0);
        c.points = js_round(c.points);
        num_in("holeD", &mut c.hole_d, 1.0, 30.0);
        num_in("layers", &mut c.layers, 2.0, 5.0);
        c.layers = js_round(c.layers);
        num_in("t", &mut c.t, 0.5, 20.0);
        num_in("frame", &mut c.frame, 1.0, 60.0);
        num_in("step", &mut c.step, 0.0, 20.0);
        num_in("pinD", &mut c.pin_d, 0.5, 6.0);
        if let Some(v) = fin("seed").filter(|x| *x > 0.0) {
            c.seed = v;
        }
        take_bool(&s, "pins", &mut c.pins);
        let en = |k: &str, list: &[&str], v: &mut String| {
            if let Some(x) = s.get(k).and_then(|x| x.as_str()).filter(|x| list.contains(x)) {
                *v = x.to_string();
            }
        };
        en("hanger", &HANGERS, &mut c.hanger);
        en("sky", &SKIES, &mut c.sky);
        en("rim", &RIMS, &mut c.rim);
        en("fill", &FILLS, &mut c.fill);
        en("nameAt", &NAME_AT, &mut c.name_at);
        if let Some(th) = s.get("theme").and_then(|x| x.as_str()).filter(|x| themes::is_theme(x)) {
            c.theme = th.to_string();
        }
        let st = |k: &str, cur: &str| s.get(k).and_then(|x| x.as_str()).unwrap_or(cur).to_string();
        c.shape = themes::keep(&shapes_of(&c.theme), &st("shape", &c.shape));
        c.scene = themes::keep(&scenes_of(&c.theme), &st("scene", &c.scene));
        c.topper = themes::keep(&toppers_of(&c.theme), &st("topper", &c.topper));
    }
    fn save(&self) -> String {
        let (o, c) = (&self.o, &self.o.calc);
        json!({
            "theme": c.theme, "shape": c.shape, "points": c.points, "size": c.size, "layers": c.layers, "t": c.t, "frame": c.frame, "step": c.step,
            "scene": c.scene, "seed": c.seed, "sky": c.sky, "rim": c.rim, "topper": c.topper, "hanger": c.hanger, "holeD": c.hole_d, "pins": c.pins,
            "pinD": c.pin_d, "fill": c.fill, "nameAt": c.name_at, "text": o.text, "line2": o.line2, "font": o.font, "bold": o.bold, "names": o.names,
            "tones": o.tones, "ownTones": o.own_tones, "pow": o.pow, "engSpeed": o.eng_speed, "depth": o.depth, "ownColors": o.own_colors,
            "colors": o.colors, "custom": o.custom, "own": o.own,
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, tx, "shape");
        let before = o.calc.theme.clone();
        pick(ui, tx, "lo-theme", tx.t("deco.theme"), &mut o.calc.theme, &themes::THEMES, "deco.theme.");
        if o.calc.theme != before {
            o.calc.shape = themes::keep(&shapes_of(&o.calc.theme), &o.calc.shape);
            o.calc.topper = themes::keep(&toppers_of(&o.calc.theme), &o.calc.topper);
            let first = themes::list(&o.calc.theme, Key::Scenes).first().map(|s| s.to_string()).unwrap_or_else(|| o.calc.scene.clone());
            o.calc.scene = themes::keep(&scenes_of(&o.calc.theme), &first);
        }
        let opts: Vec<(String, String)> = shapes_of(&o.calc.theme).iter().map(|k| (k.to_string(), tx.t(&shape_text(k)))).collect();
        choose(ui, "lo-shape", tx.t("orn.shape"), &mut o.calc.shape, &opts);
        if o.calc.shape == "custom" {
            take_row(ui, tx, &self.take, &mut o.custom);
        }
        if o.calc.shape == "star" && num(ui, tx.t("orn.points"), &mut o.calc.points, 5.0, 12.0, 1.0, "") {
            o.calc.points = js_round(o.calc.points);
        }
        num(ui, tx.t("orn.size"), &mut o.calc.size, 30.0, 600.0, 1.0, "mm");
        super::form::card(ui, tx, "layout");
        let mut l = o.layers_s();
        if pick(ui, tx, "lo-layers", tx.t("lo.layers"), &mut l, &LAYERS, "lo.layers.") {
            o.calc.layers = l.parse().unwrap_or(4.0);
        }
        num(ui, tx.t("box.t"), &mut o.calc.t, 0.5, 20.0, 0.1, "mm");
        num(ui, tx.t("lo.frame"), &mut o.calc.frame, 1.0, 60.0, 0.5, "mm");
        num(ui, tx.t("lo.step"), &mut o.calc.step, 0.0, 20.0, 0.5, "mm");
        super::form::card(ui, tx, "deco");
        let opts: Vec<(String, String)> = scenes_of(&o.calc.theme).iter().map(|k| (k.to_string(), tx.t(&scene_text(k)))).collect();
        choose(ui, "lo-scene", tx.t("orn.scene"), &mut o.calc.scene, &opts);
        if o.calc.scene == "own" {
            take_row(ui, tx, &self.take, &mut o.own);
        } else if o.calc.scene != "none" {
            ui.label("");
            if ui.button(tx.t("orn.dice")).clicked() {
                o.calc.seed = random_seed();
            }
            ui.end_row();
        }
        pick(ui, tx, "lo-sky", tx.t("sb.sky"), &mut o.calc.sky, &SKIES, "sb.sky.");
        pick(ui, tx, "lo-rim", tx.t("lo.rim"), &mut o.calc.rim, &RIMS, "lo.rim.");
        // Gravur: was, wie hell, wie stark
        super::form::card_named(ui, tx.t("lo.sec.engrave"), "sparkle");
        pick(ui, tx, "lo-fill", tx.t("lo.fill"), &mut o.calc.fill, &FILLS, "lo.fill.");
        pick(ui, tx, "lo-tones", tx.t("lo.tones"), &mut o.tones, &TONE_SCHEMES, "lo.tones.");
        if c.mode == "laser" {
            for k in 0..3 {
                num(ui, tx.tv("lo.powOf", &[("tone", tx.t(&format!("lo.tone.{}", k + 1)))]), &mut o.pow[k], 1.0, 100.0, 1.0, "%");
            }
            num(ui, tx.t("lo.engSpeed"), &mut o.eng_speed, 100.0, 60000.0, 100.0, "mm/min");
        } else if c.mode == "mill" {
            for k in 0..3 {
                num(ui, tx.tv("lo.depthOf", &[("tone", tx.t(&format!("lo.tone.{}", k + 1)))]), &mut o.depth[k], 0.05, 10.0, 0.05, "mm");
            }
        }
        check(ui, tx.t("lo.ownColors"), &mut o.own_colors);
        if o.tones == "own" || o.own_colors {
            color_row(ui, tx, o);
        }
        hint(ui, tx.t("lo.engHint"));
        super::form::card(ui, tx, "text");
        super::deco_text(ui, tx, tx.t("sb.text"), &mut o.text, 40, "");
        super::deco_text(ui, tx, tx.t("orn.line2"), &mut o.line2, 40, "");
        ui.label(tx.t("lo.names"));
        ui.add_sized([super::form::COL, 64.0], egui::TextEdit::multiline(&mut o.names).char_limit(600).hint_text(tx.t("lo.namesHint")));
        ui.end_row();
        if !format!("{}{}{}", o.text, o.line2, o.names).trim().is_empty() {
            pick(ui, tx, "lo-nameAt", tx.t("lo.nameAt"), &mut o.calc.name_at, &NAME_AT, "lo.nameAt.");
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "lo", &mut o.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut o.bold);
        }
        super::form::card(ui, tx, "hang");
        pick(ui, tx, "lo-topper", tx.t("orn.topper"), &mut o.calc.topper, &toppers_of(&o.calc.theme), "orn.topper.");
        pick(ui, tx, "lo-hang", tx.t("orn.hanger"), &mut o.calc.hanger, &HANGERS, "orn.hang.");
        num(ui, tx.t("orn.holeD"), &mut o.calc.hole_d, 1.0, 30.0, 0.5, "mm");
        check(ui, tx.t("lo.pins"), &mut o.calc.pins);
        if o.calc.pins {
            num(ui, tx.t("lo.pinD"), &mut o.calc.pin_d, 0.5, 6.0, 0.1, "mm");
        }
        hint(ui, tx.t("lo.hint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "lo.hint3d"
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        // 3D zeigt den ersten Anhänger der Reihe mit seinem Namen (nur neu gerechnet, wenn sich Werte ändern)
        let first = name_list(&self.o.text, &self.o.names).swap_remove(0);
        let j = joined(&first, &self.o.line2);
        let txt = if j.is_empty() { OrnamentText::default() } else { trace(c.tx, &j, &self.o.font, self.o.bold, 185.0, &mut Vec::new()) };
        let r = layer_ornament(&self.o.calc_full(), &txt).unwrap_or(json!({}));
        let colors = self.o.own_colors.then_some(&self.o.colors);
        Some((panels(&r, &self.o.tones(), colors), r["t"].as_f64().unwrap_or(self.o.calc.t)))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let calc = o.calc_full();
        let names = name_list(&o.text, &o.names);
        let series = names.len() > 1;
        let mut rs: Vec<Value> = Vec::new();
        let mut shown: Vec<String> = Vec::new();
        let mut missing_room = Vec::new();
        for name in &names {
            let j = joined(name, &o.line2);
            let txt = if j.is_empty() { OrnamentText::default() } else { trace(tx, &j, &o.font, o.bold, 185.0, &mut warn) };
            match layer_ornament(&calc, &txt) {
                Ok(r) => {
                    if r["textFit"].as_bool() == Some(false) {
                        missing_room.push(name.clone());
                    }
                    rs.push(r);
                    shown.push(name.clone());
                }
                Err(_) => {
                    warn.push(tx.t("lo.warnFrame"));
                    return Out { warn, ..Default::default() };
                }
            }
        }
        warn.dedup();
        let Some(r) = rs.first().cloned() else { return Out { warn, ..Default::default() } };
        let g = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
        let n = r["n"].as_u64().unwrap_or(0) as usize;
        let mut info = vec![tx.tv("lo.info", &[("n", n.to_string()), ("w", to_fixed(g("w"), 0)), ("h", to_fixed(g("h"), 0)), ("d", to_fixed(g("t") * n as f64, 1))])];
        if series {
            info.push(tx.tv("lo.series", &[("n", rs.len().to_string())]));
        }
        // Grenzen mit Zahlen nennen, nichts still ändern
        let fw = g("frame");
        if fw < 3.0 {
            warn.push(tx.tv("lo.warnThin", &[("w", to_fixed(fw, 1))]));
        }
        let deep = g("deepest");
        if deep < g("h") * 0.3 {
            warn.push(tx.tv("lo.warnDeep", &[("h", to_fixed(deep, 0))]));
        }
        if o.calc.pins && r["pins"].as_bool() != Some(true) {
            warn.push(tx.tv("lo.warnPins", &[("w", to_fixed(o.calc.pin_d + 2.0, 1))]));
        }
        if r["customMissing"].as_bool() == Some(true) {
            warn.push(tx.t("lo.warnCustom"));
        }
        if r["ownMissing"].as_bool() == Some(true) {
            warn.push(tx.t("lo.warnOwn"));
        }
        if !missing_room.is_empty() {
            warn.push(if series { tx.tv("lo.noTextRoomFor", &[("names", missing_room.join(", "))]) } else { tx.t("lo.noTextRoom") });
        }
        let dropped: f64 = rs.iter().map(|r| r["dropped"].as_f64().unwrap_or(0.0)).sum();
        if dropped > 0.0 {
            warn.push(tx.tv("orn.dropped", &[("n", to_fixed(dropped, 0))]));
        }
        let label = |k: usize, i: usize, n: usize| {
            let one = tx.tv("lo.part", &[("i", (i + 1).to_string()), ("n", n.to_string()), ("where", tx.t(&format!("gen.3d.p.{}", panel_name(i, n))))]);
            if series { format!("{}: {one}", shown[k]) } else { one }
        };
        let (parts, over) = placed(&rs, &o.tones(), c.bed, &label);
        if over {
            warn.push(tx.t("sb.bigger"));
        }
        let done = tx.tv("lo.done", &[("n", parts.len().to_string())]);
        Out { parts, layout: Layout::Offset([0.0, 0.0]), info, warn, done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [400.0, 300.0], mode: "laser", tool_d: None }
    }

    #[test]
    fn defaults_put_four_layers_side_by_side_back_first() {
        let tx = Texts::new("en");
        let g = LayerOrnament::default();
        let out = g.build(&ctx(&tx));
        assert!(out.ok());
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        assert_eq!(out.parts.len(), 4);
        // rows from (10, 10) with 8 mm gaps, all inside the bed
        let bb: Vec<[f64; 4]> = out.parts.iter().map(|p| {
            p.lines.iter().flat_map(|l| l.pts.iter()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
        }).collect();
        assert!((bb[0][0] - 10.0).abs() < 1e-6 && (bb[0][1] - 10.0).abs() < 1e-6, "{:?}", bb[0]);
        for k in 0..3 {
            assert!((bb[k + 1][0] - bb[k][2] - 8.0).abs() < 1e-6, "{bb:?}");
        }
        // engraving in its tone: back dark, middle mid, front light (default "back dark")
        let modes = |i: usize| out.parts[i].lines.iter().filter(|l| l.mode.starts_with("engraveArea")).map(|l| l.mode).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(modes(0).into_iter().collect::<Vec<_>>(), vec!["engraveArea3"]);
        assert_eq!(modes(1).into_iter().collect::<Vec<_>>(), vec!["engraveArea2"]);
        assert_eq!(modes(2).into_iter().collect::<Vec<_>>(), vec!["engraveArea2"]);
        assert_eq!(modes(3).into_iter().collect::<Vec<_>>(), vec!["engraveArea1"]);
        assert!(out.parts.iter().all(|p| p.lines.iter().filter(|l| l.mode == "outside").count() == 1));
        assert_eq!(out.parts[0].label, tx.tv("lo.part", &[("i", "1".into()), ("n", "4".into()), ("where", tx.t("gen.3d.p.loBack"))]));
    }

    #[test]
    fn tone_schemes() {
        let own = ["0", "3", "1", "2", "2"].map(String::from);
        assert_eq!(tones_of("backDark", &own, 4), vec![3, 2, 2, 1]);
        assert_eq!(tones_of("backDark", &own, 2), vec![3, 1]);
        assert_eq!(tones_of("frontDark", &own, 5), vec![1, 2, 2, 3, 3]);
        assert_eq!(tones_of("same", &own, 3), vec![2, 2, 2]);
        assert_eq!(tones_of("own", &own, 3), vec![0, 3, 1]);
        // tone "off" on a layer: no engraved areas there
        let tx = Texts::new("en");
        let mut g = LayerOrnament::default();
        g.o.tones = "own".into();
        g.o.own_tones = own;
        let out = g.build(&ctx(&tx));
        assert!(!out.parts[0].lines.iter().any(|l| l.mode.starts_with("engraveArea")));
        assert!(out.parts[1].lines.iter().any(|l| l.mode == "engraveArea3"));
    }

    #[test]
    fn a_series_makes_one_set_of_layers_per_name() {
        let tx = Texts::new("en");
        let mut g = LayerOrnament::default();
        g.o.text = "Mia".into();
        g.o.names = "Ben\n\n  Lea  \n".into();
        assert_eq!(name_list(&g.o.text, &g.o.names), vec!["Mia", "Ben", "Lea"]);
        assert_eq!(name_list("", "A\nB"), vec!["A", "B"]);
        assert_eq!(name_list(" ", ""), vec![""]);
        let out = g.build(&ctx(&tx));
        assert_eq!(out.parts.len(), 12);
        assert!(out.parts[0].label.starts_with("Mia: "), "{}", out.parts[0].label);
        assert!(out.parts[11].label.starts_with("Lea: "), "{}", out.parts[11].label);
        // 12 layers of 75 × 80 mm fit on 400 × 300 mm; more than the bed holds is said, not hidden
        assert!(out.warn.is_empty(), "{:?}", out.warn);
        g.o.names = "Ben\nLea\nTom\nEva".into();
        let out = g.build(&ctx(&tx));
        assert_eq!(out.parts.len(), 20);
        assert!(out.warn.contains(&tx.t("sb.bigger")), "{:?}", out.warn);
    }

    #[test]
    fn panels_stack_up_by_the_thickness() {
        let tx = Texts::new("en");
        let mut g = LayerOrnament::default();
        g.o.calc.layers = 5.0;
        g.o.calc.t = 4.0;
        let (ps, t) = g.panels3d(&ctx(&tx)).unwrap();
        assert_eq!(t, 4.0);
        let ps = ps.as_array().unwrap();
        assert_eq!(ps.len(), 5);
        for (i, p) in ps.iter().enumerate() {
            assert_eq!(p["at"]["o"][2].as_f64(), Some(i as f64 * 4.0));
            assert_eq!(p["marksTop"].as_bool(), Some(true));
            assert!(p.get("tint").is_none());
        }
        assert_eq!(ps[0]["name"], "loBack");
        assert_eq!(ps[4]["name"], "loFront");
        assert!(!ps[0]["marks"].as_array().unwrap().is_empty());
        assert_eq!(ps[0]["markK"].as_f64(), Some(TONE_K[2] as f64));
        // the 3D scene builds and has something to show
        let sc = super::super::box3d::Scene3::new(&json!(ps), t, 0.0);
        assert!(!sc.is_empty());
        // own colours per layer go along
        g.o.own_colors = true;
        let (ps, _) = g.panels3d(&ctx(&tx)).unwrap();
        assert_eq!(ps[1]["tint"], json!(COLORS[1]));
    }

    #[test]
    fn load_save_round_trip_and_limits() {
        let mut g = LayerOrnament::default();
        g.load(r#"{"theme":"halloween","shape":"ball","layers":7.4,"frame":0.2,"step":-3,"sky":"cut","rim":"x","hanger":"ring","pins":true,"scene":"village","topper":"cat","text":"Mia","pow":[0,50,500],"tones":"own","ownTones":["9","1"],"colors":[[300,-2,7]],"fill":"all","nameAt":"cut","custom":[[[0,0],[5,0],[5,5]]]}"#);
        let c = &g.o.calc;
        assert_eq!((c.theme.as_str(), c.shape.as_str(), c.layers, c.frame, c.step), ("halloween", "ball", 5.0, 1.0, 0.0));
        assert_eq!((c.sky.as_str(), c.rim.as_str(), c.hanger.as_str(), c.pins), ("cut", "stars", "ring", true));
        assert_eq!((c.fill.as_str(), c.name_at.as_str()), ("all", "cut"));
        // village is not a Halloween scene → first of the list ("none"); the cat topper is
        assert_eq!((c.scene.as_str(), c.topper.as_str(), g.o.text.as_str()), ("none", "cat", "Mia"));
        assert_eq!(g.o.pow, [1.0, 50.0, 100.0]);
        assert_eq!((g.o.tones.as_str(), g.o.own_tones[0].as_str(), g.o.own_tones[1].as_str()), ("own", "3", "1"));
        assert_eq!(g.o.colors[0], [255, 0, 7]);
        assert_eq!(g.o.custom.len(), 1);
        let mut h = LayerOrnament::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        // a thin frame is warned about with a number, not changed
        let tx = Texts::new("en");
        let out = h.build(&ctx(&tx));
        assert!(out.warn.iter().any(|w| w == &tx.tv("lo.warnThin", &[("w", "1.0".into())])), "{:?}", out.warn);
        // own outline wanted but none taken: said
        let mut k = LayerOrnament::default();
        k.o.calc.shape = "custom".into();
        assert!(k.build(&ctx(&tx)).warn.contains(&tx.t("lo.warnCustom")));
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = ["lo.title", "lo.desc", "lo.place", "lo.layers", "lo.frame", "lo.step", "lo.rim", "lo.pins", "lo.pinD", "lo.hint", "lo.hint3d", "lo.info",
            "lo.done", "lo.part", "lo.warnFrame", "lo.warnThin", "lo.warnDeep", "lo.warnPins", "lo.noTextRoom", "lo.noTextRoomFor", "gen.3d.p.loBack", "gen.3d.p.loMid",
            "gen.3d.p.loFront", "tip.cmd.layerOrnament", "deco.theme", "orn.shape", "orn.points", "orn.size", "box.t", "orn.scene", "orn.dice", "sb.sky", "sb.text",
            "orn.line2", "text.font", "text.bold", "orn.topper", "orn.hanger", "orn.holeD", "orn.dropped", "sb.bigger", "lo.sec.engrave", "lo.fill", "lo.tones", "lo.powOf",
            "lo.engSpeed", "lo.depthOf", "lo.ownColors", "lo.engHint", "lo.names", "lo.namesHint", "lo.nameAt", "lo.series", "lo.warnCustom", "lo.warnOwn", "lo.toneLayer",
            "fbx.take", "fbx.customNone", "fbx.customSet"]
            .map(String::from)
            .to_vec();
        keys.extend(LAYERS.iter().map(|k| format!("lo.layers.{k}")));
        keys.extend(RIMS.iter().map(|k| format!("lo.rim.{k}")));
        keys.extend(SKIES.iter().map(|k| format!("sb.sky.{k}")));
        keys.extend(HANGERS.iter().map(|k| format!("orn.hang.{k}")));
        keys.extend(FILLS.iter().map(|k| format!("lo.fill.{k}")));
        keys.extend(NAME_AT.iter().map(|k| format!("lo.nameAt.{k}")));
        keys.extend(TONE_SCHEMES.iter().map(|k| format!("lo.tones.{k}")));
        keys.extend(TONES.iter().map(|k| format!("lo.tone.{k}")));
        for th in themes::THEMES {
            keys.push(format!("deco.theme.{th}"));
            keys.extend(shapes_of(th).iter().map(|s| shape_text(s)));
            keys.extend(scenes_of(th).iter().map(|s| scene_text(s)));
            keys.extend(toppers_of(th).iter().map(|s| format!("orn.topper.{s}")));
        }
        keys.sort();
        keys.dedup();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
