//! FORMBOX (Kiste in beliebiger Form) – Felder, Vorgaben und Grenzen wie src-ui/fbx.rs + gens3.rs (sbx_def, sbx_load, sbx_insert),
//! Rechnung `shape_outline()`, `sized_area()`, `shape_box()` aus src-tauri/src/shapebox.rs.
//! Weggelassen (braucht die Umgebung der App): die Formen „Buchstabe/Ziffer“ (Schrift) und „Eigene Form“ (Auswahl im Bett)
//! sowie die 3D-Ansicht. Ihre gespeicherten Werte (text, font, bold, custom) bleiben beim Speichern erhalten.
use super::boxkit::{panel_parts, panels_of};
use super::{check, num, pick, take_bool, take_enum, take_num, Ctx, Generator, Layout, Out};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::shapebox::{shape_box, shape_outline, sized_area, ShapeBoxOptions};
use eframe::egui;
use serde_json::{json, Value};

/// Formen in der Reihenfolge der Gruppen (SHAPE_GROUPS ohne letter/custom)
const KINDS: [&str; 28] = [
    "circle", "oval", "triangle", "square", "pentagon", "hexagon", "octagon", "heart", "star", "arch", "tree", "bell", "ball", "mitten", "stocking", "sweater", "snowman",
    "house", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom",
];
/// Formen, deren Name schon beim Deko-Anhänger steht (shapeLabelKey)
const ORNAMENT_NAMED: [&str; 16] = ["heart", "star", "arch", "tree", "bell", "ball", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"];
const WALLS: [&str; 2] = ["flex", "segments"];
const MAX: f64 = 100000.0;

fn label_key(k: &str) -> String {
    format!("{}{k}", if ORNAMENT_NAMED.contains(&k) { "orn.shape." } else { "fbx.shape." })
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
}

fn defaults() -> Opts {
    Opts { kind: "heart".into(), w: 120.0, d: 100.0, keep: true, h: 60.0, t: 3.0, kerf: 0.1, finger: 10.0, rim: 3.0, bend: 9.0, tool: 0.0, wall: None, lid: true, points: 5.0 }
}

/// Rechen-Auftrag (job() in fbx.rs): Rohform auf Größe, Wandart je Maschine, Fräser nur bei festen Wänden
fn job(b: &Opts, c: &Ctx, kerf: f64) -> ShapeBoxOptions {
    let wall = b.wall_of(c.mode);
    let raw = shape_outline(&b.kind, b.points).unwrap_or_default();
    let area = if raw.is_empty() { Vec::new() } else { sized_area(&raw, b.w, if b.keep { 0.0 } else { b.d }) };
    ShapeBoxOptions { area, h: b.h, t: b.t, kerf, finger: b.finger, wall: wall.clone(), lid: b.lid, rim: b.rim, bend: b.bend, tool: if wall == "flex" { 0.0 } else { b.tool } }
}

pub struct ShapeBox {
    o: Opts,
    /// gespeicherte Werte, die das Probestück nicht bearbeitet (Buchstabe, eigene Form)
    keep_extra: Vec<(&'static str, Value)>,
}

impl Default for ShapeBox {
    fn default() -> Self {
        ShapeBox { o: defaults(), keep_extra: Vec::new() }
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
        }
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
        self.keep_extra.clear();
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
        take_enum(&s, "kind", &mut o.kind, &KINDS);
        let mut wall = String::new();
        take_enum(&s, "wall", &mut wall, &WALLS);
        o.wall = (!wall.is_empty()).then_some(wall);
        self.keep_extra.clear();
        for k in ["text", "font", "bold", "custom"] {
            if let Some(v) = s.get(k) {
                self.keep_extra.push((k, v.clone()));
            }
        }
    }
    fn save(&self) -> String {
        let o = self.o.norm();
        let mut v = json!({
            "kind": o.kind, "w": o.w, "d": o.d, "keep": o.keep, "h": o.h, "t": o.t, "kerf": o.kerf, "finger": o.finger, "rim": o.rim, "bend": o.bend,
            "tool": o.tool, "lid": o.lid, "points": o.points,
        });
        if let Some(w) = &o.wall {
            v["wall"] = json!(w);
        }
        for (k, x) in &self.keep_extra {
            v[*k] = x.clone();
        }
        v.to_string()
    }
    fn fields(&mut self, ui: &mut egui::Ui, c: &Ctx) {
        let (tx, o) = (c.tx, &mut self.o);
        ui.label(tx.t("fbx.shape"));
        egui::ComboBox::from_id_salt("sb-kind").selected_text(tx.t(&label_key(&o.kind))).width(180.0).show_ui(ui, |ui| {
            for k in KINDS {
                ui.selectable_value(&mut o.kind, k.to_string(), tx.t(&label_key(k)));
            }
        });
        ui.end_row();
        if o.kind == "star" {
            num(ui, tx.t("fbx.points"), &mut o.points, 4.0, 12.0, 1.0, "");
        }
        num(ui, tx.t("fbx.w"), &mut o.w, 0.0, MAX, 1.0, "mm");
        check(ui, tx.t("fbx.keep"), &mut o.keep);
        if !o.keep {
            num(ui, tx.t("fbx.d"), &mut o.d, 0.0, MAX, 1.0, "mm");
        }
        num(ui, tx.t("fbx.h"), &mut o.h, 0.0, MAX, 1.0, "mm");
        num(ui, tx.t("box.t"), &mut o.t, 0.5, MAX, 0.1, "mm");
        let mut wall = o.wall_of(c.mode);
        pick(ui, tx, "sb-wall", tx.t("fbx.wall"), &mut wall, &WALLS, "fbx.wall.");
        o.wall = Some(wall.clone());
        if wall == "flex" {
            num(ui, tx.t("fbx.bend"), &mut o.bend, 2.0, MAX, 0.5, "mm");
        } else {
            num(ui, tx.t("box.tool"), &mut o.tool, 0.0, MAX, 0.5, "mm");
        }
        check(ui, tx.t("fbx.lid"), &mut o.lid);
        num(ui, tx.t("fbx.finger"), &mut o.finger, 1.0, MAX, 0.5, "mm");
        num(ui, tx.t("fbx.rim"), &mut o.rim, 1.0, MAX, 0.5, "mm");
        num(ui, tx.t("box.kerf"), &mut o.kerf, 0.0, MAX, 0.01, "mm");
    }
    fn has3d(&self) -> bool {
        true
    }
    /// fertige Kiste ohne Schnittspalt, nur ohne Fehler – wie fbx.rs
    fn panels3d(&self, c: &Ctx) -> Option<(Value, f64)> {
        let b = self.o.norm();
        let ok = shape_box(&job(&b, c, b.kerf))["error"].as_str().unwrap_or("").is_empty();
        let ps = if ok { shape_box(&job(&b, c, 0.0))["panels"].clone() } else { json!([]) };
        Some((ps, b.t))
    }
    fn build(&self, c: &Ctx) -> Out {
        let (tx, b) = (c.tx, self.o.norm());
        let wall = b.wall_of(c.mode);
        let r = shape_box(&job(&b, c, b.kerf));
        let e = r["error"].as_str().unwrap_or("");
        if !e.is_empty() {
            return Out { warn: vec![tx.tv(e, &[("t", js_num(b.t))])], ..Default::default() };
        }
        let g = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
        let ps = panels_of(&r["panels"]);
        let mut s = tx.tv("fbx.info", &[("n", ps.len().to_string()), ("w", to_fixed(g("W"), 1)), ("d", to_fixed(g("D"), 1)), ("h", to_fixed(g("H"), 1))]);
        if wall == "flex" {
            let l: Vec<String> = r["walls"].as_array().map(|a| a.iter().map(|w| to_fixed(w["length"].as_f64().unwrap_or(f64::NAN), 0)).collect()).unwrap_or_default();
            s.push_str(" · ");
            s.push_str(&tx.tv("fbx.stripLen", &[("l", l.join(" + "))]));
        }
        let mut warn = Vec::new();
        let dropped = g("dropped");
        if dropped != 0.0 && !dropped.is_nan() {
            s.push_str(" · ");
            s.push_str(&tx.tv("fbx.warn.dropped", &[("n", js_num(dropped))]));
        }
        if g("longest") > c.bed[0].max(c.bed[1]) {
            warn.push(tx.tv("fbx.warn.bed", &[("l", to_fixed(g("longest"), 0))]));
        }
        Out {
            parts: panel_parts(&ps, &tx.t("fbx.title"), c.bed[0]),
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
    fn too_small_gives_an_error_message_and_extras_survive() {
        let tx = Texts::new("en");
        let mut g = ShapeBox::default();
        g.load(r#"{"w":0.5,"kind":"letter","text":"A","font":"Pacifico","custom":[[[0,0],[1,0],[1,1]]]}"#);
        assert_eq!(g.o.kind, "heart");
        let s: Value = serde_json::from_str(&g.save()).unwrap();
        assert_eq!(s["text"], "A");
        assert!(s["custom"].is_array());
        g.o.h = 0.0;
        g.o.w = 120.0;
        let _ = g.build(&ctx(&tx));
        let mut keys: Vec<String> = KINDS.iter().map(|k| label_key(k)).collect();
        keys.extend(["fbx.shape", "fbx.points", "fbx.w", "fbx.keep", "fbx.d", "fbx.h", "box.t", "fbx.wall", "fbx.wall.flex", "fbx.wall.segments", "fbx.bend", "box.tool", "fbx.lid",
            "fbx.finger", "fbx.rim", "box.kerf", "fbx.info", "fbx.stripLen", "fbx.warn.dropped", "fbx.warn.bed", "fbx.note.flex", "fbx.note.segments", "fbx.note.fit", "box.done",
            "fbx.err.noShape", "fbx.err.tooSmall", "fbx.err.tight", "fbx.err.narrow"].map(String::from));
        assert!(crate::gens::boxkit::missing(&keys).is_empty(), "{:?}", crate::gens::boxkit::missing(&keys));
    }
}
