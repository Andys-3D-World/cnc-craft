//! SCHICHT-ANHÄNGER – Fenster zu `layer_ornament()` aus src-tauri/src/layerorn.rs: 2 bis 5 gleich große Schichten (hinten
//! Grundplatte mit Himmel, dazwischen Fenster mit Landschaft, vorne Rahmen mit Zierrand), Aufhängeloch durch alle.
//! Name wie die Schattenbox (185 % Zeilenabstand, Schrift über fontlib.rs/textshape.rs) graviert auf der Grundplatte.
//! Aufs Bett: alle Schichten nebeneinander ab (10, 10) mm, 8 mm Abstand, hinten zuerst; jede Schicht eine Gruppe.
//! 3D: die Schichten aufeinander gestapelt in ihrer Dicke („Auseinander“ zieht sie entlang der Höhe auseinander).
use super::boxkit::{area_lines, hint, rows};
use super::orn::{engrave_lines, joined, multi, score_lines, trace};
use super::{check, num, pick, random_seed, take_bool, take_text, Ctx, Generator, Layout, Out, Part};
use crate::jsmath::{js_round, to_fixed};
use crate::layerorn::{layer_ornament, LayerOrnOptions};
use crate::nameconnect::bounds;
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::themes::{self, Key};
use eframe::egui;
use serde_json::{json, Value};

/// Formen mit genug Platz für ein Fenster (ohne Schneeflocke: ihre Arme wären zu schmal)
const SHAPES: [&str; 18] = ["ball", "bell", "heart", "tree", "star", "arch", "egg", "pumpkin", "ghost", "bat", "flower", "bunny", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom"];
const HANGERS: [&str; 2] = ["hole", "ring"];
const SKIES: [&str; 3] = ["engrave", "cut", "none"];
const RIMS: [&str; 5] = ["stars", "hearts", "dots", "line", "none"];
const LAYERS: [&str; 4] = ["2", "3", "4", "5"];

fn shapes_of(th: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(th, Key::Shapes).into_iter().filter(|s| SHAPES.contains(s)).collect();
    if l.is_empty() { SHAPES.to_vec() } else { l }
}
fn scenes_of(th: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, Key::Scenes));
    l
}
fn toppers_of(th: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, Key::Toppers));
    l
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub calc: LayerOrnOptions,
    pub text: String,
    pub line2: String,
    pub font: String,
    pub bold: bool,
}

fn defaults() -> Opts {
    Opts { calc: LayerOrnOptions::default(), text: String::new(), line2: String::new(), font: "Pacifico".into(), bold: false }
}

#[derive(Default)]
pub struct LayerOrnament {
    pub o: Opts,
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

/// Ringe als [{x, y}] ohne doppelten Endpunkt
fn ring_json(r: &[[f64; 2]]) -> Value {
    let n = if r.len() > 1 && r[0] == r[r.len() - 1] { r.len() - 1 } else { r.len() };
    json!(r[..n].iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect::<Vec<_>>())
}

/// Schichten als Platten für die 3D-Ansicht: hinten auf dem Boden, jede weitere eine Dicke höher
pub fn panels(r: &Value) -> Value {
    let t = r["t"].as_f64().unwrap_or(3.0);
    let ls = r["layers"].as_array().cloned().unwrap_or_default();
    let n = ls.len();
    let mut out = Vec::new();
    for (i, l) in ls.iter().enumerate() {
        let m = multi(l);
        let Some(p) = m.first() else { continue };
        let Some(outer) = p.first() else { continue };
        let marks: Vec<Value> = multi(&r["engrave"][i]).iter().filter_map(|q| q.first()).map(|q| ring_json(q)).collect();
        out.push(json!({
            "name": panel_name(i, n), "pts": ring_json(outer), "holes": p[1..].iter().map(|h| ring_json(h)).collect::<Vec<_>>(), "marks": marks,
            "marksTop": true, "at": { "o": [0.0, 0.0, i as f64 * t], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] },
        }));
    }
    json!(out)
}

/// Teile aufs Bett: Reihe ab (10, 10) mm, 8 mm Abstand, umbrechen vor dem rechten Rand; zweiter Wert: übers Bett hinaus
pub fn placed(r: &Value, bed: [f64; 2], label: &dyn Fn(usize, usize) -> String) -> (Vec<Part>, bool) {
    let ls = r["layers"].as_array().cloned().unwrap_or_default();
    let n = ls.len();
    let list: Vec<Multi> = ls.iter().map(multi).collect();
    let bs: Vec<_> = list.iter().map(bounds).collect();
    let at = rows(&bs.iter().map(|b| (b.x1 - b.x0, b.y1 - b.y0)).collect::<Vec<_>>(), 8.0, bed[0] - 15.0);
    let mut parts = Vec::new();
    let mut top: f64 = 0.0;
    let mut right: f64 = 0.0;
    for (i, (m, (b, a))) in list.iter().zip(bs.iter().zip(&at)).enumerate() {
        let (x, y) = (10.0 + a[0], 10.0 + a[1]);
        let d = [x - b.x0, y - b.y0];
        let mut lines = area_lines(m, d);
        lines.extend(engrave_lines(&multi(&r["engrave"][i]), d));
        lines.extend(score_lines(&r["lines"][i], d));
        parts.push(Part { lines, label: label(i, n) });
        top = top.max(y + (b.y1 - b.y0));
        right = right.max(x + (b.x1 - b.x0));
    }
    (parts, top > bed[1] || right > bed[0])
}

impl Opts {
    fn layers_s(&self) -> String {
        js_round(self.calc.layers).to_string()
    }
}

impl Generator for LayerOrnament {
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        // hinten dunkel, vorne hell (wie die Schattenbox)
        use super::look::*;
        let n = out.parts.len();
        let parts = (0..n).map(|i| Paint::wood().fill(layer_shade(n - 1 - i, n), BURN)).collect();
        Look::wood().with_parts(parts)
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
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        self.o = defaults();
        let o = &mut self.o;
        take_text(&s, "text", &mut o.text, 60);
        take_text(&s, "line2", &mut o.line2, 60);
        take_text(&s, "font", &mut o.font, 60);
        take_bool(&s, "bold", &mut o.bold);
        let c = &mut o.calc;
        let num_in = |k: &str, v: &mut f64, lo: f64, hi: f64| {
            if let Some(x) = s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite()) {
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
        if let Some(v) = s.get("seed").and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0) {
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
            "pinD": c.pin_d, "text": o.text, "line2": o.line2, "font": o.font, "bold": o.bold,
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
        pick(ui, tx, "lo-shape", tx.t("orn.shape"), &mut o.calc.shape, &shapes_of(&o.calc.theme), "orn.shape.");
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
        pick(ui, tx, "lo-scene", tx.t("orn.scene"), &mut o.calc.scene, &scenes_of(&o.calc.theme), "orn.scene.");
        if o.calc.scene != "none" {
            ui.label("");
            if ui.button(tx.t("orn.dice")).clicked() {
                o.calc.seed = random_seed();
            }
            ui.end_row();
        }
        pick(ui, tx, "lo-sky", tx.t("sb.sky"), &mut o.calc.sky, &SKIES, "sb.sky.");
        pick(ui, tx, "lo-rim", tx.t("lo.rim"), &mut o.calc.rim, &RIMS, "lo.rim.");
        super::form::card(ui, tx, "text");
        super::deco_text(ui, tx, tx.t("sb.text"), &mut o.text, 40, "");
        super::deco_text(ui, tx, tx.t("orn.line2"), &mut o.line2, 40, "");
        if !format!("{}{}", o.text, o.line2).trim().is_empty() {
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
    fn panels3d(&self, _c: &Ctx) -> Option<(Value, f64)> {
        // für die 3D-Ansicht reicht der Text als Fläche – gerechnet wird ohne Schrift (schneller); der Himmel bleibt gleich
        let r = layer_ornament(&self.o.calc, &OrnamentText::default()).unwrap_or(json!({}));
        Some((panels(&r), r["t"].as_f64().unwrap_or(self.o.calc.t)))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let j = joined(&o.text, &o.line2);
        let txt = if j.is_empty() { OrnamentText::default() } else { trace(tx, &j, &o.font, o.bold, 185.0, &mut warn) };
        let r = match layer_ornament(&o.calc, &txt) {
            Ok(r) => r,
            Err(_) => {
                warn.push(tx.t("lo.warnFrame"));
                return Out { warn, ..Default::default() };
            }
        };
        let g = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
        let n = r["n"].as_u64().unwrap_or(0) as usize;
        let info = tx.tv("lo.info", &[("n", n.to_string()), ("w", to_fixed(g("w"), 0)), ("h", to_fixed(g("h"), 0)), ("d", to_fixed(g("t") * n as f64, 1))]);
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
        if r["textFit"].as_bool() == Some(false) {
            warn.push(tx.t("lo.noTextRoom"));
        }
        let dropped = g("dropped");
        if dropped > 0.0 {
            warn.push(tx.tv("orn.dropped", &[("n", to_fixed(dropped, 0))]));
        }
        let label = |i: usize, n: usize| tx.tv("lo.part", &[("i", (i + 1).to_string()), ("n", n.to_string()), ("where", tx.t(&format!("gen.3d.p.{}", panel_name(i, n))))]);
        let (parts, over) = placed(&r, c.bed, &label);
        if over {
            warn.push(tx.t("sb.bigger"));
        }
        let done = tx.tv("lo.done", &[("n", parts.len().to_string())]);
        Out { parts, layout: Layout::Offset([0.0, 0.0]), info: vec![info], warn, done }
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
        // back plate: sky engraved; front: stars on the frame; each part has an outside cut
        assert!(out.parts[0].lines.iter().any(|l| l.mode == "engraveArea"));
        assert!(out.parts[3].lines.iter().any(|l| l.mode == "engraveArea"));
        assert!(out.parts.iter().all(|p| p.lines.iter().filter(|l| l.mode == "outside").count() == 1));
        assert_eq!(out.parts[0].label, tx.tv("lo.part", &[("i", "1".into()), ("n", "4".into()), ("where", tx.t("gen.3d.p.loBack"))]));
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
        }
        assert_eq!(ps[0]["name"], "loBack");
        assert_eq!(ps[4]["name"], "loFront");
        assert!(!ps[0]["marks"].as_array().unwrap().is_empty());
        // the 3D scene builds and has something to show
        let sc = super::super::box3d::Scene3::new(&json!(ps), t, 0.0);
        assert!(!sc.is_empty());
    }

    #[test]
    fn load_save_round_trip_and_limits() {
        let mut g = LayerOrnament::default();
        g.load(r#"{"theme":"halloween","shape":"ball","layers":7.4,"frame":0.2,"step":-3,"sky":"cut","rim":"x","hanger":"ring","pins":true,"scene":"village","topper":"cat","text":"Mia"}"#);
        let c = &g.o.calc;
        assert_eq!((c.theme.as_str(), c.shape.as_str(), c.layers, c.frame, c.step), ("halloween", "ball", 5.0, 1.0, 0.0));
        assert_eq!((c.sky.as_str(), c.rim.as_str(), c.hanger.as_str(), c.pins), ("cut", "stars", "ring", true));
        // village is not a Halloween scene → first of the list ("none"); the cat topper is
        assert_eq!((c.scene.as_str(), c.topper.as_str(), g.o.text.as_str()), ("none", "cat", "Mia"));
        let mut h = LayerOrnament::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        // a thin frame is warned about with a number, not changed
        let tx = Texts::new("en");
        let out = h.build(&ctx(&tx));
        assert!(out.warn.iter().any(|w| w == &tx.tv("lo.warnThin", &[("w", "1.0".into())])), "{:?}", out.warn);
    }

    #[test]
    fn all_texts_exist() {
        let mut keys: Vec<String> = ["lo.title", "lo.desc", "lo.place", "lo.layers", "lo.frame", "lo.step", "lo.rim", "lo.pins", "lo.pinD", "lo.hint", "lo.hint3d", "lo.info",
            "lo.done", "lo.part", "lo.warnFrame", "lo.warnThin", "lo.warnDeep", "lo.warnPins", "lo.noTextRoom", "gen.3d.p.loBack", "gen.3d.p.loMid", "gen.3d.p.loFront",
            "tip.cmd.layerOrnament", "deco.theme", "orn.shape", "orn.points", "orn.size", "box.t", "orn.scene", "orn.dice", "sb.sky", "sb.text", "orn.line2", "text.font",
            "text.bold", "orn.topper", "orn.hanger", "orn.holeD", "orn.dropped", "sb.bigger"]
            .map(String::from)
            .to_vec();
        keys.extend(LAYERS.iter().map(|k| format!("lo.layers.{k}")));
        keys.extend(RIMS.iter().map(|k| format!("lo.rim.{k}")));
        keys.extend(SKIES.iter().map(|k| format!("sb.sky.{k}")));
        keys.extend(HANGERS.iter().map(|k| format!("orn.hang.{k}")));
        for th in themes::THEMES {
            keys.push(format!("deco.theme.{th}"));
            keys.extend(shapes_of(th).iter().map(|s| format!("orn.shape.{s}")));
            keys.extend(scenes_of(th).iter().map(|s| format!("orn.scene.{s}")));
            keys.extend(toppers_of(th).iter().map(|s| format!("orn.topper.{s}")));
        }
        keys.sort();
        keys.dedup();
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
