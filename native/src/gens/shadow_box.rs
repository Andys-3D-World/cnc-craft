//! SCHATTENBOX / LICHTBOGEN – Felder, Vorgaben und Grenzen wie src-ui/sb.rs + gens4.rs (sb_def, sb_load, sb_place),
//! Rechnung `shadow_box()` aus core/src/shadowbox.rs, Themen aus core/src/themes.rs.
//! Text wie trace_orn der App mit 185 % Zeilenabstand (Schrift über fontlib.rs/textshape.rs – die Text-Linien weichen
//! leicht ab). Aufs Bett wie sb_place: Schichten, Grundplatte (mit Himmel-Gravur und Linien), Fuß in einer Reihe ab
//! (10, 10) mm, 8 mm Abstand, umbrechen vor dem rechten Rand (5 mm); jedes Teil eine Gruppe.
use super::boxkit::{area_lines, hint, rows};
use super::build3d::{flat, front, strokes};
use super::platelist::panels;
use super::orn::{engrave_lines, joined, multi, score_lines, trace};
use super::{check, num, pick, random_seed, take_bool, take_text, Ctx, Generator, Layout, Out, Part, XY};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::bounds;
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::shadowbox::{shadow_box, ShadowBoxOptions};
use crate::themes::{self, Key};
use eframe::egui;
use serde_json::{json, Value};

/// BOX_SHAPES aus shadowBox.ts, dazu Formen der Jahreszeiten aus der Anhänger-Sammlung (ornament_body)
const BOX_SHAPES: [&str; 41] = [
    "arch", "bell", "ball", "heart", "tree", "egg", "pumpkin", "ghost", "star", "snowflake", "flower", "bunny", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom", "bat",
    "clover", "drop", "cloud", "apple", "shield", "house", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
    "whale",
];
/// SCENE_KINDS ohne „none“
const SCENES: [&str; 9] = ["hills", "trees", "village", "gifts", "easter", "spring", "summer", "autumn", "halloween"];
const SKIES: [&str; 3] = ["engrave", "cut", "none"];
const POSITIONS: [&str; 2] = ["front", "back"];

fn shapes_of(th: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(th, Key::Shapes).into_iter().filter(|s| BOX_SHAPES.contains(s)).collect();
    if l.is_empty() { BOX_SHAPES.to_vec() } else { l }
}
fn scenes_of(th: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(th, Key::Scenes).into_iter().filter(|s| *s != "none").collect();
    if l.is_empty() { SCENES.to_vec() } else { l }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub theme: String,
    pub shape: String,
    pub h: f64,
    pub layers: f64,
    pub frame: f64,
    pub scene: String,
    pub seed: f64,
    pub sky: String,
    pub bow: bool,
    pub stand: bool,
    pub t: f64,
    pub gap: f64,
    pub cable: bool,
    pub text: String,
    pub line2: String,
    pub font: String,
    pub bold: bool,
    pub text_pos: String,
}

/// sb_def der App
fn defaults() -> Opts {
    Opts {
        theme: "christmas".into(),
        shape: "bell".into(),
        h: 220.0,
        layers: 3.0,
        frame: 9.0,
        scene: "village".into(),
        seed: 1.0,
        sky: "engrave".into(),
        bow: true,
        stand: true,
        t: 3.0,
        gap: 6.0,
        cable: true,
        text: String::new(),
        line2: String::new(),
        font: "Pacifico".into(),
        bold: false,
        text_pos: "front".into(),
    }
}

impl Opts {
    fn text_lines(&self) -> f64 {
        [&self.text, &self.line2].iter().filter(|x| !x.trim().is_empty()).count() as f64
    }
    /// Optionen der Rechnung wie `current` im Fenster
    pub fn calc(&self) -> ShadowBoxOptions {
        ShadowBoxOptions {
            shape: self.shape.clone(),
            h: self.h,
            layers: self.layers,
            frame: self.frame,
            scene: self.scene.clone(),
            seed: self.seed,
            sky: self.sky.clone(),
            bow: self.bow,
            stand: self.stand,
            t: self.t,
            gap: self.gap,
            cable: self.cable,
            text_pos: Some(self.text_pos.clone()),
            text_lines: Some(self.text_lines()),
            theme: Some(self.theme.clone()),
        }
    }
}

pub struct ShadowBox {
    pub o: Opts,
}

impl Default for ShadowBox {
    fn default() -> Self {
        ShadowBox { o: defaults() }
    }
}
impl ShadowBox {
    fn text(&self, c: &Ctx, warn: &mut Vec<String>) -> OrnamentText {
        let o = &self.o;
        let j = joined(&o.text, &o.line2);
        if j.is_empty() { OrnamentText::default() } else { trace(c.tx, &j, &o.font, o.bold, 185.0, warn) }
    }
}

/// Teile aufs Bett wie sb_place (mm, an ihrer Stelle); zweiter Wert: übers Bett hinaus
pub fn placed(r: &Value, bed: XY, label: &str) -> (Vec<Part>, bool) {
    let empty = json!([]);
    let mut list: Vec<(Multi, &Value, &Value)> = r["layers"].as_array().into_iter().flatten().map(|l| (multi(l), &empty, &empty)).collect();
    list.push((multi(&r["back"]), &r["backEngrave"], &r["backLines"]));
    let foot = multi(&r["foot"]);
    if !foot.is_empty() {
        list.push((foot, &empty, &empty));
    }
    let bs: Vec<_> = list.iter().map(|(m, _, _)| bounds(m)).collect();
    // wie die Schleife in sb_place (Start 10 mm, umbrechen, wenn x + w > Bettbreite − 5): rows() ab 0 mit Breite − 15
    let at = rows(&bs.iter().map(|b| (b.x1 - b.x0, b.y1 - b.y0)).collect::<Vec<_>>(), 8.0, bed[0] - 15.0);
    let mut parts = Vec::new();
    let mut top: f64 = 0.0;
    for ((m, e, l), (b, a)) in list.iter().zip(bs.iter().zip(&at)) {
        let (x, y) = (10.0 + a[0], 10.0 + a[1]);
        let d = [x - b.x0, y - b.y0];
        let mut lines = area_lines(m, d);
        lines.extend(engrave_lines(&multi(e), d));
        lines.extend(score_lines(l, d));
        parts.push(Part { lines, label: label.to_string() });
        top = top.max(y + (b.y1 - b.y0));
    }
    (parts, top > bed[1])
}

impl Generator for ShadowBox {
    fn look(&self, _c: &Ctx, out: &Out) -> super::look::Look {
        // wie sb.rs der App: Schichten von hell (vorne) nach dunkel, Rückwand Nachthimmel mit gelber Gravur, Fuß Holz
        use super::look::*;
        let Some(back) = biggest(&out.parts) else { return Look::wood() };
        let gold = egui::Color32::from_rgb(0xf2, 0xd9, 0x8a);
        let parts = (0..out.parts.len())
            .map(|i| match i.cmp(&back) {
                std::cmp::Ordering::Less => Paint::wood().fill(layer_shade(i, back), BURN),
                std::cmp::Ordering::Equal => Paint::wood().fill(egui::Color32::from_rgb(0x2c, 0x35, 0x50), egui::Color32::from_rgb(0x1a, 0x1f, 0x30)).area(gold).lines(gold, gold),
                std::cmp::Ordering::Greater => Paint::wood().fill(WOOD, BURN),
            })
            .collect();
        Look::wood().with_parts(parts)
    }
    fn mark_rule(&self) -> super::MarkRule {
        super::MarkRule::Asc
    }
    fn group_prefix(&self, _part: usize) -> &'static str {
        "sbox"
    }
    fn key(&self) -> &'static str {
        "shadowBox"
    }
    fn store_key(&self) -> &'static str {
        "cnc_craft_shadowbox"
    }
    fn title_key(&self) -> &'static str {
        "sb.title"
    }
    fn desc_key(&self) -> Option<&'static str> {
        Some("sb.desc")
    }
    fn place_key(&self) -> &'static str {
        "sb.create"
    }
    fn reset(&mut self) {
        self.o = defaults();
    }
    fn load(&mut self, saved: &str) {
        let Ok(s) = serde_json::from_str::<Value>(saved) else { return };
        // sb_load: immer von den Vorgaben aus
        self.o = defaults();
        let o = &mut self.o;
        take_text(&s, "text", &mut o.text, 60);
        take_text(&s, "line2", &mut o.line2, 60);
        take_text(&s, "font", &mut o.font, 60);
        take_bool(&s, "bold", &mut o.bold);
        if let Some(p) = s.get("textPos").and_then(|x| x.as_str()).filter(|x| POSITIONS.contains(x)) {
            o.text_pos = p.to_string();
        }
        // sb_load: Zahlen ≥ 0, dann die Grenzen von read() (Schichten gerundet)
        let nn = |k: &str| s.get(k).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0);
        if let Some(v) = nn("h") {
            o.h = v.clamp(60.0, 1000.0);
        }
        if let Some(v) = nn("layers") {
            o.layers = js_round(v.clamp(1.0, 6.0));
        }
        if let Some(v) = nn("frame") {
            o.frame = v.clamp(3.0, 50.0);
        }
        if let Some(v) = nn("seed") {
            o.seed = v;
        }
        if let Some(v) = nn("t") {
            o.t = v.clamp(1.0, 20.0);
        }
        if let Some(v) = nn("gap") {
            o.gap = v.clamp(0.0, 50.0);
        }
        for (k, v) in [("bow", &mut o.bow), ("stand", &mut o.stand), ("cable", &mut o.cable)] {
            take_bool(&s, k, v);
        }
        if let Some(th) = s.get("theme").and_then(|x| x.as_str()).filter(|x| themes::is_theme(x)) {
            o.theme = th.to_string();
        }
        if let Some(v) = s.get("sky").and_then(|x| x.as_str()).filter(|x| SKIES.contains(x)) {
            o.sky = v.to_string();
        }
        // Umriss und Landschaft: nur was zum Thema passt (applyTheme beim Öffnen), sonst der erste Eintrag
        let st = |k: &str, cur: &str| s.get(k).and_then(|x| x.as_str()).unwrap_or(cur).to_string();
        o.shape = themes::keep(&shapes_of(&o.theme), &st("shape", &o.shape));
        o.scene = themes::keep(&scenes_of(&o.theme), &st("scene", &o.scene));
    }
    fn save(&self) -> String {
        // Reihenfolge wie read() im Fenster
        let o = &self.o;
        json!({
            "theme": o.theme, "shape": o.shape, "h": o.h, "layers": o.layers, "frame": o.frame, "scene": o.scene, "seed": o.seed, "sky": o.sky,
            "bow": o.bow, "stand": o.stand, "t": o.t, "gap": o.gap, "cable": o.cable, "text": o.text, "line2": o.line2, "font": o.font,
            "bold": o.bold, "textPos": o.text_pos, "textLines": o.text_lines(),
        })
        .to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        super::form::card(ui, c.tx, "shape");
        let before = o.theme.clone();
        pick(ui, tx, "sb-theme", tx.t("deco.theme"), &mut o.theme, &themes::THEMES, "deco.theme.");
        if o.theme != before {
            o.shape = themes::keep(&shapes_of(&o.theme), &o.shape);
            o.scene = themes::keep(&scenes_of(&o.theme), &o.scene);
        }
        pick(ui, tx, "sb-shape", tx.t("sb.shape"), &mut o.shape, &shapes_of(&o.theme), "sb.shape.");
        super::form::card(ui, c.tx, "size");
        num(ui, tx.t("sb.h"), &mut o.h, 60.0, 1000.0, 5.0, "mm");
        if num(ui, tx.t("sb.layers"), &mut o.layers, 1.0, 6.0, 1.0, "") {
            o.layers = js_round(o.layers);
        }
        num(ui, tx.t("sb.frame"), &mut o.frame, 3.0, 50.0, 0.5, "mm");
        super::form::card(ui, c.tx, "deco");
        pick(ui, tx, "sb-scene", tx.t("sb.scene"), &mut o.scene, &scenes_of(&o.theme), "orn.scene.");
        ui.label("");
        if ui.button(tx.t("orn.dice")).clicked() {
            o.seed = random_seed();
        }
        ui.end_row();
        pick(ui, tx, "sb-sky", tx.t("sb.sky"), &mut o.sky, &SKIES, "sb.sky.");
        super::form::card(ui, c.tx, "text");
        super::deco_text(ui, tx, tx.t("sb.text"), &mut o.text, 40, "");
        super::deco_text(ui, tx, tx.t("orn.line2"), &mut o.line2, 40, "");
        if !format!("{}{}", o.text, o.line2).trim().is_empty() {
            ui.label(tx.t("text.font"));
            crate::textwin::font_combo(ui, tx, "sb", &mut o.font);
            ui.end_row();
            check(ui, tx.t("text.bold"), &mut o.bold);
            pick(ui, tx, "sb-tpos", tx.t("sb.textPos"), &mut o.text_pos, &POSITIONS, "sb.textPos.");
        }
        super::form::card(ui, c.tx, "options");
        check(ui, tx.t("sb.bow"), &mut o.bow);
        check(ui, tx.t("sb.cable"), &mut o.cable);
        check(ui, tx.t("sb.stand"), &mut o.stand);
        if o.stand {
            num(ui, tx.t("box.t"), &mut o.t, 1.0, 20.0, 0.1, "mm");
            num(ui, tx.t("sb.gap"), &mut o.gap, 0.0, 50.0, 0.5, "mm");
        }
        hint(ui, tx.t("sb.hint"));
    }
    fn has3d(&self) -> bool {
        true
    }
    fn hint3d(&self) -> &'static str {
        "gen.3d.hint"
    }
    fn cam3d(&self) -> super::box3d::Cam {
        super::box3d::Cam { yaw: 0.35, elev: 0.25, ..Default::default() }
    }
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let o = &self.o;
        let t = o.t.max(1.0);
        let r = shadow_box(&o.calc(), &self.text(c, &mut Vec::new())).unwrap_or_default();
        let layers: Vec<Multi> = r["layers"].as_array().into_iter().flatten().map(multi).collect();
        // wie die Schlitze im Fuß (shadowbox.rs): vorn die erste Schicht; ohne Fuß liegen sie mit demselben Abstand
        let m = if o.stand { (t * 3.0).max(8.0) } else { 0.0 };
        let y = |i: usize| m + i as f64 * (t + o.gap.max(0.0)) + t;
        let n = layers.len();
        let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
        let mut out = vec![];
        for (i, l) in layers.iter().enumerate() {
            out.extend(panels("sbLayer", l, &front([0.0, y(i), 0.0]), Some(rgb(super::look::layer_shade(i, n))), &[]));
        }
        // Himmel und Schrift auf der Grundplatte leuchten hell
        let mut marks: Vec<Vec<XY>> = multi(&r["backEngrave"]).into_iter().flatten().collect();
        marks.extend(strokes(&serde_json::from_value::<Vec<crate::nameconnect::ScoreLine>>(r["backLines"].clone()).unwrap_or_default(), 0.6));
        out.extend(panels("back", &multi(&r["back"]), &front([0.0, y(n), 0.0]), Some([0x46, 0x54, 0x7c]), &marks).into_iter().map(|mut p| {
            p["markK"] = json!(3.0);
            p
        }));
        out.extend(panels("sbFoot", &multi(&r["foot"]), &flat([0.0, 0.0, -t]), None, &[]));
        Some((Value::Array(out), t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, o) = (c.tx, &self.o);
        let mut warn = Vec::new();
        let txt = self.text(c, &mut warn);
        let Ok(r) = shadow_box(&o.calc(), &txt) else { return Out { warn, ..Default::default() } };
        let bb = bounds(&multi(&r["back"]));
        let n = r["layers"].as_array().map(|a| a.len()).unwrap_or(0) + 1 + usize::from(r["foot"].as_array().is_some_and(|a| !a.is_empty()));
        let mut info = tx.tv("sb.info", &[("n", n.to_string()), ("w", to_fixed(bb.x1 - bb.x0, 0)), ("h", to_fixed(bb.y1 - bb.y0.max(0.0), 0))]);
        let dropped = r["dropped"].as_f64().unwrap_or(0.0);
        if dropped != 0.0 && dropped.is_finite() {
            info.push_str(" · ");
            info.push_str(&tx.tv("orn.dropped", &[("n", js_num(dropped))]));
        }
        let (parts, over) = placed(&r, c.bed, &tx.t("sb.title"));
        if over {
            warn.push(tx.t("sb.bigger"));
        }
        let done = tx.tv("sb.done", &[("n", parts.len().to_string())]);
        Out { parts, layout: Layout::Offset([0.0, 0.0]), info: vec![info], warn, done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gens::Line;
    use crate::texts::Texts;

    fn ctx(tx: &Texts) -> Ctx<'_> {
        Ctx { tx, bed: [1000.0, 600.0], mode: "laser", tool_d: None }
    }

    fn ring_lines(m: &Multi, d: XY, mode_out: &'static str, mode_in: &'static str) -> Vec<Line> {
        let mut out = Vec::new();
        for p in m {
            for (i, rg) in p.iter().enumerate() {
                let mut pts: Vec<XY> = rg.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                if pts.first() == pts.last() {
                    pts.pop();
                }
                if pts.len() >= 3 {
                    out.push(Line::closed(pts, if i == 0 { mode_out } else { mode_in }));
                }
            }
        }
        out
    }

    /// Schichten hintereinander wie die Schlitze im Fuß: 9 mm Rand, dann alle 9 mm (Brett 3 + Abstand 6)
    #[test]
    fn layers_stand_in_the_foot() {
        let tx = Texts::new("en");
        let mut g = ShadowBox::default();
        let (v, _) = g.panels3d(&ctx(&tx)).unwrap();
        let v = v.as_array().unwrap();
        assert_eq!(v.len(), g.build(&ctx(&tx)).parts.len());
        let ys: Vec<f64> = v.iter().map(|p| p["at"]["o"][1].as_f64().unwrap()).collect();
        assert_eq!(ys, vec![12.0, 21.0, 30.0, 39.0, 0.0]);
        let slots = shadow_box(&g.o.calc(), &OrnamentText::default()).unwrap()["slots"].clone();
        for (i, s) in slots.as_array().unwrap().iter().enumerate() {
            assert!((s["y"].as_f64().unwrap() + 3.0 - ys[i]).abs() < 1e-9);
        }
        assert!(!v[3]["marks"].as_array().unwrap().is_empty());
        g.o.stand = false;
        assert_eq!(g.panels3d(&ctx(&tx)).unwrap().0.as_array().unwrap().len(), 4);
    }

    /// Zwilling: Vorgaben wie sb_def (ohne Text), Rechnung wie die App, Lage wie sb_place (die Schleife dort nachgerechnet)
    #[test]
    fn twin_defaults_match_the_app_point_for_point() {
        let tx = Texts::new("en");
        let g = ShadowBox::default();
        let out = g.build(&ctx(&tx));
        let want = shadow_box(
            &ShadowBoxOptions {
                shape: "bell".into(), h: 220.0, layers: 3.0, frame: 9.0, scene: "village".into(), seed: 1.0, sky: "engrave".into(), bow: true, stand: true, t: 3.0,
                gap: 6.0, cable: true, text_pos: Some("front".into()), text_lines: Some(0.0), theme: Some("christmas".into()),
            },
            &OrnamentText::default(),
        )
        .unwrap();
        // sb_place Schritt für Schritt
        let mut expect: Vec<Vec<Line>> = Vec::new();
        let mut list: Vec<(Multi, Multi, Value)> = want["layers"].as_array().unwrap().iter().map(|l| (multi(l), Vec::new(), json!([]))).collect();
        list.push((multi(&want["back"]), multi(&want["backEngrave"]), want["backLines"].clone()));
        let foot = multi(&want["foot"]);
        assert!(!foot.is_empty(), "Standfuß an");
        list.push((foot, Vec::new(), json!([])));
        let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
        for (pc, pe, pl) in &list {
            let b = bounds(pc);
            let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
            if x > 10.0 && x + w > 1000.0 - 5.0 {
                x = 10.0;
                y += row_h + 8.0;
                row_h = 0.0;
            }
            let d = [x - b.x0, y - b.y0];
            let mut ls = ring_lines(pc, d, "outside", "inside");
            ls.extend(ring_lines(pe, d, "engraveArea", "engraveArea"));
            for l in pl.as_array().unwrap() {
                let pts: Vec<XY> = serde_json::from_value::<Vec<XY>>(l["pts"].clone()).unwrap().iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect();
                ls.push(Line { pts, closed: l["closed"].as_bool().unwrap(), mode: "engrave" });
            }
            expect.push(ls);
            x += w + 8.0;
            row_h = row_h.max(h);
        }
        assert_eq!(out.parts.len(), expect.len());
        for (p, e) in out.parts.iter().zip(&expect) {
            assert_eq!(&p.lines, e);
        }
        // Himmel graviert (Grundplatte = vorletztes Teil)
        assert!(out.parts[out.parts.len() - 2].lines.iter().any(|l| l.mode == "engraveArea"));
        assert_eq!(out.done, tx.tv("sb.done", &[("n", "5".into())]));
        assert_eq!(out.warn, Vec::<String>::new());
        // kleines Bett: Hinweis „größer als das Bett“
        let small = g.build(&Ctx { tx: &tx, bed: [200.0, 200.0], mode: "laser", tool_d: None });
        assert_eq!(small.warn, vec![tx.t("sb.bigger")]);
    }

    /// Text hinten graviert (Text-Linien lose: Schrift aus der Datei statt aus dem Browser)
    #[test]
    fn text_on_the_back_is_engraved_and_settings_round_trip() {
        let tx = Texts::new("en");
        let mut g = ShadowBox::default();
        g.load(r#"{"text":"Frohe","line2":"Weihnachten","textPos":"back","layers":9.6,"theme":"halloween","shape":"bell","scene":"village","seed":0}"#);
        assert_eq!((g.o.layers, g.o.shape.as_str(), g.o.scene.as_str(), g.o.seed), (6.0, "pumpkin", "halloween", 0.0));
        g.load(r#"{"theme":"christmas","shape":"bell","scene":"village","layers":3,"text":"Frohe","textPos":"back"}"#);
        let o = g.build(&ctx(&tx));
        assert!(o.ok() && o.warn.is_empty(), "{:?}", o.warn);
        assert_eq!((g.o.text.as_str(), g.o.text_pos.as_str()), ("Frohe", "back"));
        let mut h = ShadowBox::default();
        h.load(&g.save());
        assert_eq!(h.o, g.o);
        let mut keys: Vec<String> = ["sb.title", "sb.desc", "sb.create", "deco.theme", "sb.shape", "sb.h", "sb.layers", "sb.frame", "sb.scene", "orn.dice", "sb.sky", "sb.text",
            "orn.line2", "text.font", "text.bold", "sb.textPos", "sb.bow", "sb.cable", "sb.stand", "box.t", "sb.gap", "sb.hint", "sb.info", "orn.dropped", "sb.bigger", "sb.done"]
            .map(String::from)
            .to_vec();
        keys.extend(SKIES.iter().map(|k| format!("sb.sky.{k}")));
        keys.extend(POSITIONS.iter().map(|k| format!("sb.textPos.{k}")));
        keys.extend(BOX_SHAPES.iter().map(|k| format!("{}{k}", if crate::ornament::FORM_SHAPES.contains(k) { "form." } else { "sb.shape." })));
        keys.extend(SCENES.iter().map(|k| format!("orn.scene.{k}")));
        for th in themes::THEMES {
            keys.push(format!("deco.theme.{th}"));
        }
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }

    #[test]
    fn text_behind_adds_engraving() {
        let tx = Texts::new("en");
        let mut g = ShadowBox::default();
        let plain = g.build(&ctx(&tx));
        g.o.text = "Frohe".into();
        g.o.text_pos = "back".into();
        let o = g.build(&ctx(&tx));
        assert!(o.warn.is_empty(), "{:?}", o.warn);
        // die Buchstaben verschmelzen mit dem Himmel: mehr Punkte in der Gravur
        let n = |o: &Out| o.parts.iter().flat_map(|p| p.lines.iter()).filter(|l| l.mode == "engraveArea").map(|l| l.pts.len()).sum::<usize>();
        assert!(n(&o) > n(&plain), "{} {}", n(&o), n(&plain));
    }
}
