//! ZEICHEN-WERKZEUGE WIE IN DER APP (src-ui/drawtools.rs, Vorschau aus src-ui/ovdraw.rs, Fang aus src-ui/snapw.rs):
//! Rechteck (mit Eckenradius), Kreis, Ellipse, Polygon, Stern, Langloch, Ring – ziehen oder zweimal klicken –,
//! Bogen (Start, Ende, Wölbung), Bogen mit Mitte (Mitte, Start, Ende), Messen, dazu Objektfang und Ortho (90°).
//! Die Formen haben dieselben Felder wie in der App (createPolyline/createCircle/createArc aus src/shapeTransform.ts);
//! die Punkte rechnen dieselben Rust-Teile (shapes.rs, inputs.rs, snapgeom.rs, editmath.rs). Jede fertige Form ist ein
//! Rückgängig-Schritt. Die Werkzeug-Werte stehen unter `cnc_craft_editor_options` wie in der App (localStorage), im
//! Probestück in trial-settings.json (natstore.rs).
use crate::edit::{self, Tool};
use crate::gcodesim::hypot2;
use crate::project::MM_TO_PX;
use crate::shapes::{self, Pt};
use crate::snapgeom;
use crate::theme::{self, W};
use crate::view2d::fix;
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Response, Stroke, StrokeKind, UiBuilder, Vec2};
use serde_json::{json, Map, Value};
use std::borrow::Borrow;
use std::f64::consts::PI;

/// Schlüssel der Werkzeug-Werte (editorState.ts OPTIONS_KEY)
pub const OPTIONS_KEY: &str = "cnc_craft_editor_options";
/// Fangradius in Bildschirm-Punkten (SNAP_PX in snapw.rs)
const SNAP_PX: f64 = 10.0;
const MAX_POINTS_PER_SHAPE: usize = 4000;
/// Farbe der Vorschau (PREVIEW in ovdraw.rs) und des Messens
const PREVIEW: Color32 = Color32::from_rgb(0x00, 0xd4, 0xff);
const MEASURE: Color32 = Color32::from_rgb(0xff, 0xc0, 0x43);
const SNAP_MARK: Color32 = Color32::from_rgb(0xff, 0x3d, 0xf0);

/// Zeichen der Werkzeug-Werte in der zweiten Zeile (src-wasm/panels.rs)
const ICO_RECT: &str = r#"<rect x="4" y="6" width="16" height="12" rx="1"/>"#;
const ICO_STAR: &str = r#"<path d="M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.4-5.5-3-5.5 3 1-6.4L3 9.7l6.2-.9z"/>"#;
const ICO_RING: &str = r#"<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4"/>"#;
const ICO_BLEND: &str = r#"<path d="M3 19h4M17 5h4"/><path d="M7 19c6 0 4-14 10-14"/>"#;
const ICO_CORNER: &str = r#"<path d="M5 20V5h15" opacity=".3" stroke-dasharray="2 2"/><path d="M5 20v-6a9 9 0 019-9h6"/><circle cx="8.6" cy="8.6" r="1.4"/>"#;
const ICO_CON: &str = r#"<path d="M4 20h16M7 20V5"/><path d="M7 16h4v4"/><path d="M12 6l7 7M15 4l5 5" opacity=".7"/>"#;
const ICO_FREE: &str = r#"<path d="M3 17c2-7 5-9 6.5-6.5S8 18 10.5 18.5 14 9 16.5 8.5 18 13 21 11"/>"#;
const ICO_SPIRAL: &str = r#"<path d="M12 12c.6-1.2 2.4-.8 2.6.8.2 2-1.8 3.2-3.8 2.7-2.7-.7-3.700-3.500-2.800-5.900 1.200-3 4.800-4 7.700-2.700 3.700 1.700 4.700 6 3.100 9.500C17 20.200 12 21.500 8 19.700"/>"#;
const ICO_ARROW: &str = r#"<path d="M3 10h10V5.500L21 12l-8 6.500V14H3z"/>"#;
const ICO_POLY: &str = r#"<path d="M12 3.5l7.5 4.3v8.4L12 20.5l-7.5-4.3V7.8z"/>"#;
/// Arten des Werkzeugs „Bedingung“ (opt-con-kind)
pub const CON_KINDS: [&str; 12] = ["h", "v", "par", "perp", "eq", "len", "ang", "coin", "on", "fix", "tan", "conc"];

// ------------------------------------------------------------------ Werkzeug-Werte

/// options aus src/editor/editorState.ts (gleiche Standardwerte)
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub snap_objects: bool,
    /// Lineal und Hilfslinien zeigen (guides.rs; nur hier, die App kennt es nicht)
    pub rulers: bool,
    pub ortho: bool,
    pub rect_radius: f64,
    pub polygon_sides: f64,
    pub star_tips: f64,
    pub star_inner: f64,
    pub ring_wall: f64,
    /// Windungen der Spirale, Breite des Pfeil-Schafts (mm), Glättung beim Freihand-Zeichnen (%)
    pub spiral_turns: f64,
    pub arrow_width: f64,
    pub free_smooth: f64,
    pub corner_size: f64,
    pub corner_chamfer: bool,
    /// weiche Kurve: Stärke in Prozent (blendcurve.rs)
    pub blend_strength: f64,
    /// Bezugspunkt der Felder für Lage und Größe: 0 oben links … 4 Mitte … 8 unten rechts (refpoint.rs)
    pub ref_point: usize,
    pub con_kind: String,
    /// alles, was die App sonst noch darin speichert (snapGrid, gridStep, showTools …) – bleibt erhalten
    raw: Map<String, Value>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            snap_objects: true,
            rulers: true,
            ortho: false,
            rect_radius: 0.0,
            polygon_sides: 6.0,
            star_tips: 5.0,
            star_inner: 50.0,
            ring_wall: 5.0,
            spiral_turns: 5.0,
            arrow_width: 6.0,
            free_smooth: 50.0,
            corner_size: 3.0,
            corner_chamfer: false,
            blend_strength: 100.0,
            ref_point: crate::refpoint::MIDDLE,
            con_kind: "h".into(),
            raw: Map::new(),
        }
    }
}

/// Zahl wie JSON.stringify: ganze Zahlen ohne „.0“
fn jnum(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

impl Opts {
    /// Object.assign(options, JSON.parse(text)) wie loadOptions(); kaputt = Standardwerte
    pub fn parse(v: Option<&Value>) -> Self {
        let mut o = Opts::default();
        let Some(m) = v.and_then(|v| v.as_object()) else { return o };
        o.raw = m.clone();
        let b = |k: &str, d: bool| m.get(k).and_then(Value::as_bool).unwrap_or(d);
        let n = |k: &str, d: f64| m.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
        o.snap_objects = b("snapObjects", o.snap_objects);
        o.ortho = b("ortho", o.ortho);
        o.rulers = b("rulers", o.rulers);
        o.rect_radius = n("rectRadius", o.rect_radius);
        o.polygon_sides = n("polygonSides", o.polygon_sides);
        o.star_tips = n("starTips", o.star_tips);
        o.star_inner = n("starInner", o.star_inner);
        o.ring_wall = n("ringWall", o.ring_wall);
        o.spiral_turns = clamp_opt("spiralTurns", n("spiralTurns", o.spiral_turns), o.spiral_turns);
        o.arrow_width = clamp_opt("arrowWidth", n("arrowWidth", o.arrow_width), o.arrow_width);
        o.free_smooth = clamp_opt("freeSmooth", n("freeSmooth", o.free_smooth), o.free_smooth);
        o.corner_size = n("cornerSize", o.corner_size);
        o.corner_chamfer = b("cornerChamfer", o.corner_chamfer);
        o.blend_strength = clamp_opt("blendStrength", n("blendStrength", o.blend_strength), o.blend_strength);
        o.ref_point = n("refPoint", o.ref_point as f64).clamp(0.0, 8.0) as usize;
        if let Some(k) = m.get("conKind").and_then(Value::as_str) {
            o.con_kind = k.to_string();
        }
        o
    }

    /// Raster-Werte der App (snapGrid, gridStep)
    pub fn grid(&self) -> (bool, f64) {
        (self.raw.get("snapGrid").and_then(Value::as_bool).unwrap_or(false), self.raw.get("gridStep").and_then(Value::as_f64).unwrap_or(1.0))
    }

    /// JSON.stringify(options) – mit den Raster-Werten der Oberfläche
    pub fn to_text(&self, snap_grid: bool, grid_step: f64) -> String {
        let mut m = self.raw.clone();
        m.insert("snapObjects".into(), json!(self.snap_objects));
        m.insert("snapGrid".into(), json!(snap_grid));
        if !self.rulers || m.contains_key("rulers") {
            m.insert("rulers".into(), json!(self.rulers));
        }
        m.insert("gridStep".into(), jnum(grid_step));
        m.insert("rectRadius".into(), jnum(self.rect_radius));
        m.insert("polygonSides".into(), jnum(self.polygon_sides));
        m.insert("starTips".into(), jnum(self.star_tips));
        m.insert("starInner".into(), jnum(self.star_inner));
        m.insert("ringWall".into(), jnum(self.ring_wall));
        m.insert("cornerSize".into(), jnum(self.corner_size));
        m.insert("cornerChamfer".into(), json!(self.corner_chamfer));
        m.insert("conKind".into(), json!(self.con_kind));
        // nur, was jemand verstellt hat: die Datei bleibt sonst wie bisher
        for (k, v, std) in [("spiralTurns", self.spiral_turns, 5.0), ("arrowWidth", self.arrow_width, 6.0), ("freeSmooth", self.free_smooth, 50.0)] {
            if v != std || m.contains_key(k) {
                m.insert(k.into(), jnum(v));
            }
        }
        if self.blend_strength != 100.0 || m.contains_key("blendStrength") {
            m.insert("blendStrength".into(), jnum(self.blend_strength));
        }
        if self.ref_point != crate::refpoint::MIDDLE || m.contains_key("refPoint") {
            m.insert("refPoint".into(), json!(self.ref_point));
        }
        m.insert("ortho".into(), json!(self.ortho));
        serde_json::to_string(&Value::Object(m)).unwrap_or_default()
    }
}

/// Grenzen wie bindNum in src/toolsHandler.ts (ganze Zahl bei Ecken und Zacken)
pub fn clamp_opt(key: &str, v: f64, old: f64) -> f64 {
    let (min, max) = match key {
        "rectRadius" => (0.0, f64::INFINITY),
        "polygonSides" => (3.0, f64::INFINITY),
        "starTips" => (3.0, 100.0),
        "starInner" => (5.0, 95.0),
        "blendStrength" => (10.0, 300.0),
        "ringWall" | "cornerSize" | "gridStep" => (0.01, f64::INFINITY),
        "spiralTurns" => (0.25, 100.0),
        "arrowWidth" => (0.1, 1000.0),
        "freeSmooth" => (0.0, 100.0),
        _ => (f64::NEG_INFINITY, f64::INFINITY),
    };
    if !v.is_finite() {
        return old;
    }
    let v = if key == "polygonSides" || key == "starTips" { js_round(v) } else { v };
    v.max(min).min(max)
}

fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

// ------------------------------------------------------------------ Zustand beim Zeichnen

#[derive(Default)]
pub struct DrawState {
    pub opts: Opts,
    /// gesetzte Punkte von Bogen, Bogen-Mitte, Rechteck und Kreis aus drei Punkten
    pub pts: Vec<[f64; 2]>,
    /// Freihand: Weg der Maus, solange die Taste gedrückt ist
    pub free: Vec<[f64; 2]>,
    /// Startpunkt beim Ziehen bzw. nach dem ersten Klick (mode „dragDraw“)
    pub drag_start: Option<[f64; 2]>,
    pub click_draw: bool,
    /// Maustaste auf der Zeichenfläche gedrückt (für das Loslassen)
    down: bool,
    /// Mauszeiger nach dem Fang (Welt-Pixel) und die Art des Fangs für die Marke
    pub world: [f64; 2],
    pub snap_kind: Option<&'static str>,
    pub shift: bool,
    pub ctrl_alt: bool,
    /// fertiges Messergebnis (bleibt stehen, bis neu gemessen wird)
    pub measure: Option<([f64; 2], [f64; 2])>,
    /// Maus ohne Fang (letzte Lage über der Zeichenfläche)
    raw: [f64; 2],
    /// getippte Maße beim Zeichnen (typedbox.rs)
    pub typed: Option<crate::typedbox::Typed>,
    /// Griffe, Verschieben und Pfeiltasten der Auswahl (selgrip.rs)
    pub grip: crate::selgrip::GripState,
}

// ------------------------------------------------------------------ Formen (createPolyline/createCircle/createArc)

/// createCircle(cx, cy, r, millingMode)
pub fn circle(seed: &mut u64, cx: f64, cy: f64, r: f64, mode: &str) -> Value {
    json!({ "id": edit::new_id(seed), "type": "circle", "x": cx, "y": cy, "w": r, "h": r, "rotation": 0, "millingMode": mode, "millingDepth": -2.0 })
}

/// createArc(sx, sy, ex, ey, mx, my) – Bogen durch drei Punkte, Linie fräsen
pub fn arc(seed: &mut u64, s: [f64; 2], e: [f64; 2], m: [f64; 2]) -> Value {
    json!({
        "id": edit::new_id(seed), "type": "arc", "x": s[0], "y": s[1], "w": e[0] - s[0], "h": e[1] - s[1], "midX": m[0], "midY": m[1],
        "rotation": 0, "millingMode": "on-line", "millingDepth": -2.0
    })
}

fn pts_of(v: &[Value]) -> Vec<Pt> {
    v.iter().map(|q| Pt { x: q["x"].as_f64().unwrap_or(f64::NAN), y: q["y"].as_f64().unwrap_or(f64::NAN) }).collect()
}

fn ok_pts(p: &[Pt]) -> bool {
    p.iter().all(|q| q.x.is_finite() && q.y.is_finite())
}

/// Winkel der Maus vom Mittelpunkt (Shift = 15°-Schritte), wie dragPolygonPoints/dragStarPoints
fn drag_angle(c: [f64; 2], w: [f64; 2], shift: bool) -> (f64, f64) {
    let r = hypot2(w[0] - c[0], w[1] - c[1]);
    let mut a = crate::jsmath::atan2(w[1] - c[1], w[0] - c[0]);
    if shift {
        let step = PI / 12.0;
        a = js_round(a / step) * step;
    }
    (r, a)
}

/// Rechteck aus Ziehpunkt und Maus (drag_rect in drawtools.rs): Shift = quadratisch, `center` = von der Mitte
pub fn drag_rect(a: [f64; 2], b: [f64; 2], shift: bool, center: bool) -> [f64; 4] {
    let (mut dx, mut dy) = (b[0] - a[0], b[1] - a[1]);
    if shift {
        let m = dx.abs().max(dy.abs());
        let sign = |v: f64| if v == 0.0 || v.is_nan() || v > 0.0 { 1.0 } else { -1.0 };
        dx = sign(dx) * m;
        dy = sign(dy) * m;
    }
    if center {
        [a[0] - dx, a[1] - dy, a[0] + dx, a[1] + dy]
    } else {
        [a[0], a[1], a[0] + dx, a[1] + dy]
    }
}

/// Von der Mitte aus? Ellipse: immer, außer mit Strg/Alt. Rechteck & Co.: nur mit Strg/Alt
pub(crate) fn from_center(tool: Tool, ctrl_alt: bool) -> bool {
    if tool == Tool::Ellipse {
        !ctrl_alt
    } else {
        ctrl_alt
    }
}

/// Punkte für die Vorschau/den Bau von Polygon, Stern, Langloch (None = nichts zu zeigen)
pub fn drag_points(tool: Tool, o: &Opts, a: [f64; 2], w: [f64; 2], shift: bool, ctrl_alt: bool) -> Option<Vec<Pt>> {
    match tool {
        Tool::Rect => {
            let r = drag_rect(a, w, shift, from_center(tool, ctrl_alt));
            Some(shapes::make_rect_points(r[0], r[1], r[2], r[3], o.rect_radius * MM_TO_PX))
        }
        Tool::Ellipse => {
            let r = drag_rect(a, w, shift, from_center(tool, ctrl_alt));
            Some(shapes::make_ellipse_points((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0, (r[2] - r[0]).abs() / 2.0, (r[3] - r[1]).abs() / 2.0))
        }
        Tool::Polygon => {
            let (r, ang) = drag_angle(a, w, shift);
            Some(shapes::make_polygon_points(a[0], a[1], r, o.polygon_sides, ang))
        }
        Tool::Star => {
            let (r, ang) = drag_angle(a, w, shift);
            let p = pts_of(&crate::inputs::star_points(a[0], a[1], r, o.star_tips, o.star_inner / 100.0, ang));
            ok_pts(&p).then_some(p)
        }
        Tool::Slot => {
            let r = drag_rect(a, w, shift, from_center(tool, ctrl_alt));
            let p = pts_of(&crate::inputs::slot_points(r[0], r[1], r[2], r[3]));
            ok_pts(&p).then_some(p)
        }
        Tool::Spiral => {
            let (r, ang) = drag_angle(a, w, shift);
            Some(crate::drawmore::spiral(a, [a[0] + r * ang.cos(), a[1] + r * ang.sin()], o.spiral_turns))
        }
        Tool::Arrow => Some(crate::drawmore::arrow(a, if shift { snap_angle(a, w, 15.0) } else { w }, o.arrow_width * MM_TO_PX)),
        _ => None,
    }
}

/// Form aus drei Punkten: Rechteck in beliebiger Lage oder Kreis (None = die Punkte ergeben keine)
pub fn from_three(seed: &mut u64, tool: Tool, a: [f64; 2], b: [f64; 2], c: [f64; 2], shift: bool) -> Option<Value> {
    if tool == Tool::Circle3 {
        let (m, r) = crate::drawmore::circle3(a, b, c)?;
        return Some(circle(seed, m[0], m[1], r, "outside"));
    }
    crate::drawmore::rect3(a, b, c, shift).map(|p| edit::polyline(seed, &p, true, "outside"))
}

/// Ergebnis eines fertigen Ziehens (finish_drag_draw): neue Formen oder ein Hinweis
#[derive(Debug, PartialEq)]
pub enum Made {
    Shapes(Vec<Value>),
    TooThick,
    Nothing,
}

/// Form(en) aus Startpunkt und Maus (finish_drag_draw in src-ui/drawtools.rs, ohne Messen)
pub fn finish_drag(seed: &mut u64, tool: Tool, o: &Opts, start: [f64; 2], w: [f64; 2], shift: bool, ctrl_alt: bool) -> Made {
    let size = hypot2(w[0] - start[0], w[1] - start[1]);
    let poly = |seed: &mut u64, p: &[Pt]| edit::polyline(seed, p, true, "outside");
    let wide = |r: &[f64; 4]| (r[2] - r[0]).abs() > 0.0 && (r[3] - r[1]).abs() > 0.0;
    let one = |v: Value| Made::Shapes(vec![v]);
    match tool {
        Tool::Rect => {
            let r = drag_rect(start, w, shift, from_center(tool, ctrl_alt));
            if !wide(&r) {
                return Made::Nothing;
            }
            one(poly(seed, &shapes::make_rect_points(r[0], r[1], r[2], r[3], o.rect_radius * MM_TO_PX)))
        }
        Tool::Circle => one(circle(seed, start[0], start[1], size, "outside")),
        Tool::Ellipse => {
            let r = drag_rect(start, w, shift, from_center(tool, ctrl_alt));
            let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
            let (rx, ry) = ((r[2] - r[0]).abs() / 2.0, (r[3] - r[1]).abs() / 2.0);
            if !(rx > 0.0 && ry > 0.0) {
                return Made::Nothing;
            }
            if (rx - ry).abs() < 1e-9 {
                one(circle(seed, cx, cy, rx, "outside"))
            } else {
                one(poly(seed, &shapes::make_ellipse_points(cx, cy, rx, ry)))
            }
        }
        Tool::Spiral => match drag_points(tool, o, start, w, shift, ctrl_alt).filter(|p| p.len() > 1) {
            Some(p) => one(edit::polyline(seed, &p, false, "on-line")),
            None => Made::Nothing,
        },
        Tool::Polygon | Tool::Star | Tool::Arrow => match drag_points(tool, o, start, w, shift, ctrl_alt).filter(|p| p.len() > 2) {
            Some(p) => one(poly(seed, &p)),
            None => Made::Nothing,
        },
        Tool::Slot => {
            let r = drag_rect(start, w, shift, from_center(tool, ctrl_alt));
            if !wide(&r) {
                return Made::Nothing;
            }
            match drag_points(tool, o, start, w, shift, ctrl_alt) {
                Some(p) => one(poly(seed, &p)),
                None => Made::Nothing,
            }
        }
        Tool::Ring => {
            let wall = o.ring_wall * MM_TO_PX;
            match crate::inputs::ring_inner(size, wall) {
                None => Made::TooThick,
                Some(inner) => {
                    // Außen und Loch gehören zusammen und bleiben echte Kreise (G2)
                    let gid = format!("grp-{}", edit::new_id(seed));
                    let mut outer = circle(seed, start[0], start[1], size, "outside");
                    let mut hole = circle(seed, start[0], start[1], inner, "inside");
                    outer["groupId"] = json!(gid);
                    hole["groupId"] = json!(gid);
                    Made::Shapes(vec![outer, hole])
                }
            }
        }
        _ => Made::Nothing,
    }
}

/// Bogen mit Mittelpunkt (centerArc in inputs.rs): Start, Ende, Mitte, Radius, Winkel – oder None
pub fn center_arc(c: [f64; 2], s: [f64; 2], mouse: [f64; 2], ctrl_alt: bool, shift: bool) -> Option<([f64; 2], [f64; 2], [f64; 2], f64, f64)> {
    let p = |q: [f64; 2]| json!({ "x": q[0], "y": q[1] });
    let snap = if shift { PI / 12.0 } else { 0.0 };
    // wie inputsNow({op: "centerArc", …}) im Fenster
    let job: crate::inputs::Job = serde_json::from_value(json!({ "op": "centerArc", "c": p(c), "start": p(s), "mouse": p(mouse), "ccw": !ctrl_alt, "snapRad": snap })).ok()?;
    let v = crate::inputs::run(&job);
    let g = |o: &Value| -> Option<[f64; 2]> {
        let (x, y) = (o["x"].as_f64()?, o["y"].as_f64()?);
        (x.is_finite() && y.is_finite()).then_some([x, y])
    };
    if v.is_null() {
        return None;
    }
    Some((g(&v["start"])?, g(&v["end"])?, g(&v["mid"])?, v["radius"].as_f64()?, v["sweep"].as_f64()?))
}

// ------------------------------------------------------------------ Fang (snapPoint in snapw.rs)

/// Bausteine nahe der Maus (primsNear in src/editor/snapGeom.ts)
pub fn prims_near<S: Borrow<Value>>(list: &[S], at: [f64; 2], radius: f64, exclude: &[&str], max_pts: usize) -> Vec<snapgeom::Prim> {
    let mut out = Vec::new();
    let sp = |p: Pt| snapgeom::Pt { x: p.x, y: p.y };
    for s in list {
        let s: &Value = s.borrow();
        let id = s.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        if exclude.contains(&id.as_str()) || crate::laserview::unseen(s) {
            continue;
        }
        let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
        if ty == "image" || ty == "text" {
            continue;
        }
        let Some(b) = shapes::shape_bounds(s) else { continue };
        if at[0] < b.min_x - radius || at[0] > b.max_x + radius || at[1] < b.min_y - radius || at[1] > b.max_y + radius {
            continue;
        }
        let num = |k: &str| shapes::num(s, k);
        if ty == "circle" {
            let r = num("w").abs();
            if (hypot2(at[0] - num("x"), at[1] - num("y")) - r).abs() <= radius {
                out.push(snapgeom::Prim::Circ { c: snapgeom::Pt { x: num("x"), y: num("y") }, r, a0: None, sweep: None, id });
            }
            continue;
        }
        if ty == "arc" {
            if let Some(g) = shapes::arc_geometry(s) {
                if (hypot2(at[0] - g.cx, at[1] - g.cy) - g.r).abs() <= radius {
                    out.push(snapgeom::Prim::Circ { c: snapgeom::Pt { x: g.cx, y: g.cy }, r: g.r, a0: Some(g.start), sweep: Some(g.sweep), id });
                }
                continue;
            }
        }
        for p in shapes::shape_to_paths(s) {
            let n = p.pts.len();
            if n > max_pts {
                continue;
            }
            let m = if p.closed { n } else { n.saturating_sub(1) };
            for j in 0..m {
                let (a, q) = (p.pts[j], p.pts[(j + 1) % n]);
                if shapes::seg_dist(at[0], at[1], a, q) <= radius {
                    out.push(snapgeom::Prim::Seg { a: sp(a), b: sp(q), id: id.clone() });
                }
            }
        }
    }
    out
}

struct Best {
    x: f64,
    y: f64,
    kind: &'static str,
    d: f64,
    wx: f64,
    wy: f64,
}
impl Best {
    fn consider(&mut self, x: f64, y: f64, kind: &'static str) {
        let (dx, dy) = (x - self.wx, y - self.wy);
        if dx.abs() >= self.d || dy.abs() >= self.d {
            return;
        }
        let d = hypot2(dx, dy);
        if d < self.d {
            self.d = d;
            self.x = x;
            self.y = y;
            self.kind = kind;
        }
    }
}

/// Fangpunkt (snap_point in src-ui/snapw.rs): Endpunkte, Mitten, Kreismitten, Viertelpunkte, Schnittpunkte, Lot und
/// Tangente (nur mit `from`), sonst das Raster. `radius` in Welt-Pixeln. Gibt (x, y, Art) zurück, Art "none" = frei.
#[allow(clippy::too_many_arguments)]
pub fn snap_point<S: Borrow<Value>>(list: &[S], wx: f64, wy: f64, radius: f64, snap_objects: bool, grid: Option<f64>, exclude: &[&str], extra: &[[f64; 2]], from: Option<[f64; 2]>) -> (f64, f64, &'static str) {
    let mut b = Best { x: wx, y: wy, kind: "none", d: radius, wx, wy };
    if snap_objects {
        for p in extra {
            b.consider(p[0], p[1], "point");
        }
        for s in list {
            let s: &Value = s.borrow();
            let id = s.get("id").and_then(Value::as_str).unwrap_or("");
            if exclude.contains(&id) || crate::laserview::unseen(s) {
                continue;
            }
            let Some(bb) = shapes::shape_bounds(s) else { continue };
            if wx < bb.min_x - radius || wx > bb.max_x + radius || wy < bb.min_y - radius || wy > bb.max_y + radius {
                continue;
            }
            let num = |k: &str| shapes::num(s, k);
            match s.get("type").and_then(Value::as_str).unwrap_or("") {
                "polyline" => {
                    let pts = s.get("points").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                    let n = pts.len();
                    if n > MAX_POINTS_PER_SHAPE {
                        continue;
                    }
                    let closed = s.get("closed").is_some_and(|c| c.as_bool() == Some(true) || c.as_f64().is_some_and(|v| v != 0.0));
                    let xy = |p: &Value| (p.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN), p.get("y").and_then(Value::as_f64).unwrap_or(f64::NAN));
                    for i in 0..n {
                        let (px, py) = xy(&pts[i]);
                        b.consider(px, py, "point");
                        if n <= 200 && (closed || i < n - 1) {
                            let (qx, qy) = xy(&pts[(i + 1) % n]);
                            b.consider((px + qx) / 2.0, (py + qy) / 2.0, "mid");
                        }
                    }
                }
                "line" => {
                    let (x, y, w, h) = (num("x"), num("y"), num("w"), num("h"));
                    b.consider(x, y, "point");
                    b.consider(x + w, y + h, "point");
                    b.consider(x + w / 2.0, y + h / 2.0, "mid");
                }
                "circle" => {
                    let (x, y, r) = (num("x"), num("y"), num("w").abs());
                    b.consider(x, y, "center");
                    b.consider(x + r, y, "quad");
                    b.consider(x - r, y, "quad");
                    b.consider(x, y + r, "quad");
                    b.consider(x, y - r, "quad");
                }
                "arc" => {
                    let (x, y, w, h) = (num("x"), num("y"), num("w"), num("h"));
                    b.consider(x, y, "point");
                    b.consider(x + w, y + h, "point");
                    if let Some(g) = shapes::arc_geometry(s) {
                        b.consider(g.cx, g.cy, "center");
                    }
                }
                _ => {}
            }
        }
        let prims = prims_near(list, [wx, wy], radius, exclude, MAX_POINTS_PER_SHAPE);
        if !prims.is_empty() {
            let job = snapgeom::Job::Snap { prims, from: from.map(|f| snapgeom::Pt { x: f[0], y: f[1] }) };
            let r = snapgeom::run(&job);
            for (k, kind) in [("quads", "quad"), ("ints", "int"), ("perp", "perp"), ("tan", "tan")] {
                for q in r[k].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                    if let (Some(x), Some(y)) = (q["x"].as_f64(), q["y"].as_f64()) {
                        b.consider(x, y, kind);
                    }
                }
            }
        }
    }
    if b.kind == "none" {
        if let Some(step) = grid {
            let step = step.max(0.01) * MM_TO_PX;
            b.x = js_round(wx / step) * step;
            b.y = js_round(wy / step) * step;
            b.kind = "grid";
        }
    }
    (b.x, b.y, b.kind)
}

/// Richtung auf 15°-Schritte einrasten (snap_angle_rs)
pub fn snap_angle(from: [f64; 2], p: [f64; 2], step_deg: f64) -> [f64; 2] {
    let (dx, dy) = (p[0] - from[0], p[1] - from[1]);
    let len = hypot2(dx, dy);
    if len == 0.0 {
        return p;
    }
    let step = step_deg * PI / 180.0;
    let a = js_round(crate::jsmath::atan2(dy, dx) / step) * step;
    [from[0] + crate::jsmath::cos(a) * len, from[1] + crate::jsmath::sin(a) * len]
}

/// Ortho: waagerecht oder senkrecht zum Bezugspunkt (orthoPoint, Richtung aus editmath.rs)
pub fn ortho_point(from: [f64; 2], p: [f64; 2]) -> [f64; 2] {
    if crate::editmath::ortho_horizontal(from[0], from[1], p[0], p[1]) {
        [p[0], from[1]]
    } else {
        [from[0], p[1]]
    }
}

/// Länge (Welt-Pixel) für den Text an der Maus: mm wie bisher ohne Nullen am Ende, Zoll mit vier Stellen (fmtLen)
fn label_len(px: f64) -> String {
    if crate::unitfld::inch() {
        crate::unitfld::fmt_len(px / MM_TO_PX, 2.0)
    } else {
        fix(px / MM_TO_PX, 2)
    }
}

/// Text des Messens (measure_text in drawtools.rs): Länge, Winkel, ΔX, ΔY in der gewählten Einheit
pub fn measure_text(a: [f64; 2], b: [f64; 2]) -> String {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = hypot2(dx, dy);
    let ang = crate::jsmath::atan2(dy, dx) * 180.0 / PI;
    let len = |v: f64| crate::unitfld::fmt_len(v / MM_TO_PX, 2.0);
    format!("{} {} · {}° · ΔX {} · ΔY {}", len(l), crate::unitfld::unit(), format!("{ang:.1}"), len(dx), len(dy))
}

// ------------------------------------------------------------------ Bedienung im Fenster

impl App {
    /// beim Start: Werkzeug-Werte der App (bzw. des Probestücks) lesen, Raster-Fang übernehmen
    pub fn dt_init(&mut self) {
        let st = crate::settings::Settings::load();
        self.dt.opts = Opts::parse(st.json(OPTIONS_KEY).as_ref());
        let (g, step) = self.dt.opts.grid();
        self.st.snap_grid = g;
        self.st.grid_step = step;
    }

    /// Werkzeug-Werte in trial-settings.json (nie in die settings.json der App)
    pub fn dt_save(&mut self) {
        let mut own = crate::natstore::Store::load();
        own.set(OPTIONS_KEY, self.dt.opts.to_text(self.st.snap_grid, self.st.grid_step));
        if let Err(e) = own.save() {
            self.log(e);
        }
    }

    pub(crate) fn screen_dist(&self, px: f64) -> f64 {
        px / self.view.scale.max(1e-6) as f64
    }

    /// Fang wie update_snap: Objekte, Raster, Shift (15°, nur Linie), Ortho. Gibt Punkt und Art zurück.
    pub fn snap_full(&self, raw: [f64; 2]) -> ([f64; 2], Option<&'static str>) {
        let tool = self.ed.tool;
        let from = match tool {
            Tool::Line => self.ed.line.last().copied(),
            Tool::Measure => self.dt.drag_start,
            _ => None,
        };
        let extra: &[[f64; 2]] = if tool == Tool::Line { &self.ed.line } else { &[] };
        let grid = self.st.snap_grid.then_some(self.st.grid_step);
        let (reach, objects) = (self.screen_dist(SNAP_PX), self.dt.opts.snap_objects);
        let list: Vec<&Value> = if objects { crate::facts::near(&self.project, raw[0], raw[1], reach).into_iter().map(|i| &self.project.shapes()[i]).collect() } else { Vec::new() };
        let (x, y, kind) = snap_point(&list, raw[0], raw[1], reach, objects, grid, &[], extra, from);
        let mut w = [x, y];
        let mut kind = (kind != "none").then_some(kind);
        // Hilfslinien: Punkte der Zeichnung gehen vor, das Raster nicht (guides.rs)
        if kind.is_none() || kind == Some("grid") {
            if let Some(q) = crate::guides::snap_to(&self.guide_lines(), raw, w, self.screen_dist(SNAP_PX)) {
                w = q;
                kind = Some("guide");
            }
        }
        if self.dt.shift && tool == Tool::Line {
            if let Some(last) = self.ed.line.last() {
                w = snap_angle(*last, raw, 15.0);
                kind = None;
            }
        }
        if let Some(f) = from {
            if self.dt.opts.ortho && (kind.is_none() || kind == Some("grid") || kind == Some("guide")) {
                w = ortho_point(f, w);
                kind = None;
            }
        }
        (w, kind)
    }

    /// Werkzeug wechseln: laufende Zeichnung verwerfen (cancel_current)
    pub fn dt_cancel(&mut self) {
        self.dt.pts.clear();
        self.dt.free.clear();
        self.dt.drag_start = None;
        self.dt.click_draw = false;
        self.dt.down = false;
        self.dt.typed = None;
        self.grip_cancel();
        self.cv_cancel();
        self.ms_cancel();
    }

    /// Escape: laufende Zeichnung abbrechen (true = etwas abgebrochen)
    pub fn dt_escape(&mut self) -> bool {
        let busy = self.guide_escape() | self.grip_cancel() || !self.dt.pts.is_empty() || !self.dt.free.is_empty() || self.dt.drag_start.is_some() || self.dt.measure.is_some();
        self.dt.measure = None;
        let other = self.cv_escape() | self.ms_escape() | self.con_escape();
        if busy {
            self.dt_cancel();
        }
        busy || other
    }

    /// pro Bild vor der Maus-Logik: Tasten und Fangpunkt unter der Maus
    pub fn dt_frame(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) {
        let m = ui.input(|i| i.modifiers);
        self.dt.shift = m.shift;
        self.dt.ctrl_alt = m.command || m.ctrl || m.alt;
        self.dt.snap_kind = None;
        self.typed_start(ui.ctx());
        let at = resp.hover_pos().or_else(|| resp.interact_pointer_pos()).map(|p| self.view.to_world(vr, p));
        if let Some(raw) = at.or(self.dt.typed.is_some().then_some(self.dt.raw)) {
            self.dt.raw = raw;
            let tool = self.ed.tool;
            if tool.draws() || tool == Tool::Measure || tool == Tool::Text {
                let (w, k) = self.snap_full(raw);
                self.dt.world = w;
                self.dt.snap_kind = k;
                self.typed_lock();
            } else {
                self.dt.world = raw;
            }
        }
    }

    /// Maus auf der Zeichenfläche für alle Formen-Werkzeuge außer der Linie und für das Messen
    pub fn dt_input(&mut self, ui: &egui::Ui, resp: &Response) {
        let tool = self.ed.tool;
        let (pressed, released, secondary) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.secondary_pressed()));
        if secondary && resp.hovered() {
            // Rechtsklick: Zeichnen abbrechen
            self.dt_cancel();
            return;
        }
        if pressed && resp.hovered() {
            self.dt.down = true;
            if matches!(tool, Tool::Rect | Tool::Ellipse | Tool::Circle | Tool::Polygon | Tool::Star | Tool::Slot | Tool::Ring | Tool::Spiral | Tool::Arrow | Tool::Measure) {
                if tool == Tool::Measure {
                    self.dt.measure = None;
                }
                if !(self.dt.click_draw && self.dt.drag_start.is_some()) {
                    self.dt.drag_start = Some(self.dt.world);
                }
            }
        }
        if tool == Tool::Free && self.dt.down {
            // Anfang und Ende fangen wie jeder andere Punkt, dazwischen zählt nur die Hand
            let p = if self.dt.free.is_empty() || released { self.dt.world } else { self.dt.raw };
            if self.dt.free.last() != Some(&p) {
                self.dt.free.push(p);
            }
        }
        if released && self.dt.down {
            self.dt.down = false;
            match tool {
                Tool::Free => self.free_done(),
                Tool::Rect3 | Tool::Circle3 => self.three_click(),
                Tool::Arc => self.arc_click(),
                Tool::ArcCenter => self.center_arc_click(),
                _ => {
                    if self.dt.drag_start.is_some() {
                        self.finish_drag_draw();
                    }
                    // Werte verbraucht; nach dem ersten Klick warten Rechteck & Co. noch auf den zweiten
                    if self.dt.drag_start.is_none() {
                        self.dt.typed = None;
                    }
                }
            }
        }
    }

    /// Hinweis zum Werkzeug in der Statuszeile; mit „Zahl tippen“, wo das geht (tool_hint)
    pub(crate) fn dt_hint(&self) -> String {
        let h = self.tx.t(&format!("hint.{}", self.ed.tool.name()));
        if crate::typedbox::fields_for(self.ed.tool).is_some() {
            return format!("{h} · {}", self.tx.t("hint.typed"));
        }
        h
    }

    pub(crate) fn finish_drag_draw(&mut self) {
        let Some(start) = self.dt.drag_start else { return };
        let tool = self.ed.tool;
        let w = self.dt.world;
        let size = hypot2(w[0] - start[0], w[1] - start[1]);
        let min_size = self.screen_dist(3.0);
        if tool == Tool::Measure {
            if size <= min_size && !self.dt.click_draw {
                self.dt.click_draw = true;
                return;
            }
            self.dt.click_draw = false;
            self.dt.measure = (size > min_size).then_some((start, w));
            self.dt.drag_start = None;
            return;
        }
        if size < min_size {
            // Klick ohne Ziehen: Startpunkt bleibt, der nächste Klick setzt die Form
            if !self.dt.click_draw {
                self.dt.click_draw = true;
                return;
            }
            self.dt.drag_start = None;
            self.dt.click_draw = false;
            return;
        }
        self.dt.click_draw = false;
        self.dt.drag_start = None;
        let o = self.dt.opts.clone();
        match finish_drag(&mut self.ed.seed, tool, &o, start, w, self.dt.shift, self.dt.ctrl_alt) {
            Made::Shapes(v) => {
                self.ed.add(&mut self.project, v);
                self.refresh(false);
            }
            Made::TooThick => {
                let m = self.tx.t("ring.tooThickLog");
                self.log(m);
            }
            Made::Nothing => {}
        }
    }

    pub(crate) fn arc_click(&mut self) {
        let p = self.dt.world;
        match self.dt.pts.len() {
            0 => self.dt.pts.push(p),
            1 => {
                if hypot2(p[0] - self.dt.pts[0][0], p[1] - self.dt.pts[0][1]) >= self.screen_dist(3.0) {
                    self.dt.pts.push(p);
                }
            }
            _ => {
                // 3. Klick: Wölbung
                let (a, b) = (self.dt.pts[0], self.dt.pts[1]);
                self.dt.pts.clear();
                let s = arc(&mut self.ed.seed, a, b, p);
                self.ed.add(&mut self.project, vec![s]);
                self.refresh(false);
            }
        }
    }

    /// Freihand: Taste losgelassen, der Strich wird geglättet und gesetzt
    pub(crate) fn free_done(&mut self) {
        let raw = std::mem::take(&mut self.dt.free);
        let (p, closed) = crate::drawmore::freehand(&raw, self.dt.opts.free_smooth, self.screen_dist(1.0));
        if p.len() < 2 {
            return;
        }
        let s = edit::polyline(&mut self.ed.seed, &p, closed, if closed { "outside" } else { "on-line" });
        self.ed.add(&mut self.project, vec![s]);
        self.refresh(false);
    }

    /// Rechteck oder Kreis aus drei Klicks
    pub(crate) fn three_click(&mut self) {
        let (p, tool) = (self.dt.world, self.ed.tool);
        if let [a, b] = self.dt.pts[..] {
            // liegen alle drei auf einer Geraden, wartet das Werkzeug auf einen besseren dritten Punkt
            if let Some(s) = from_three(&mut self.ed.seed, tool, a, b, p, self.dt.shift) {
                self.dt.pts.clear();
                self.ed.add(&mut self.project, vec![s]);
                self.refresh(false);
            }
            return;
        }
        let near = self.screen_dist(3.0);
        if self.dt.pts.iter().all(|q| hypot2(p[0] - q[0], p[1] - q[1]) >= near) {
            self.dt.pts.push(p);
        }
    }

    pub(crate) fn center_arc_click(&mut self) {
        let p = self.dt.world;
        match self.dt.pts.len() {
            0 => self.dt.pts.push(p),
            1 => {
                if hypot2(p[0] - self.dt.pts[0][0], p[1] - self.dt.pts[0][1]) >= self.screen_dist(3.0) {
                    self.dt.pts.push(p);
                }
            }
            _ => {
                let Some((s, e, m, _, _)) = center_arc(self.dt.pts[0], self.dt.pts[1], p, self.dt.ctrl_alt, self.dt.shift) else { return };
                self.dt.pts.clear();
                let a = arc(&mut self.ed.seed, s, e, m);
                self.ed.add(&mut self.project, vec![a]);
                self.refresh(false);
            }
        }
    }

    /// Text neben der Maus beim Zeichnen (update_label), in mm oder Zoll wie eingestellt
    fn dt_label(&self) -> Option<String> {
        let tool = self.ed.tool;
        let w = self.dt.world;
        let (mm, un) = (|v: f64| label_len(v), crate::unitfld::unit());
        if tool == Tool::Select {
            return self.dt.grip.label.clone();
        }
        if tool == Tool::Line {
            let last = self.ed.line.last()?;
            let l = hypot2(w[0] - last[0], w[1] - last[1]);
            let ang = crate::jsmath::atan2(w[1] - last[1], w[0] - last[0]) * 180.0 / PI;
            return Some(format!("{} {un}  {:.1}°", mm(l), ang));
        }
        if let Some(ds) = self.dt.drag_start {
            let rad = hypot2(w[0] - ds[0], w[1] - ds[1]);
            let r = drag_rect(ds, w, self.dt.shift, from_center(tool, self.dt.ctrl_alt));
            let o = &self.dt.opts;
            return Some(match tool {
                Tool::Circle => format!("Ø {} {un}", mm(rad * 2.0)),
                Tool::Rect | Tool::Ellipse | Tool::Slot => format!("{} × {} {un}", mm((r[2] - r[0]).abs()), mm((r[3] - r[1]).abs())),
                Tool::Polygon => format!("Ø {} {un} · {}", mm(rad * 2.0), self.tx.tv("label.corners", &[("n", fix(o.polygon_sides, 0))])),
                Tool::Star => format!("Ø {} {un} · {}", mm(rad * 2.0), self.tx.tv("label.tips", &[("n", fix(o.star_tips, 0))])),
                Tool::Ring => {
                    let wall = o.ring_wall * MM_TO_PX;
                    let inner = match crate::inputs::ring_inner(rad, wall) {
                        None => self.tx.t("ring.wallTooThick"),
                        Some(_) => format!("Ø {} {un}", mm((rad - wall) * 2.0)),
                    };
                    format!("Ø {} {un} · {inner}", mm(rad * 2.0))
                }
                Tool::Spiral => format!("Ø {} {un} · {}", mm(rad * 2.0), self.tx.tv("label.turns", &[("n", fix(o.spiral_turns, 2))])),
                Tool::Arrow => format!("{} {un}  {:.1}°", mm(rad), crate::jsmath::atan2(w[1] - ds[1], w[0] - ds[0]) * 180.0 / PI),
                Tool::Measure => measure_text(ds, w),
                _ => return None,
            });
        }
        if let (Tool::Rect3 | Tool::Circle3, [a, rest @ ..]) = (tool, &self.dt.pts[..]) {
            let l = |a: [f64; 2], b: [f64; 2]| hypot2(b[0] - a[0], b[1] - a[1]);
            return match (rest, tool) {
                ([], _) => Some(format!("{} {un}  {:.1}°", mm(l(*a, w)), crate::jsmath::atan2(w[1] - a[1], w[0] - a[0]) * 180.0 / PI)),
                ([b], Tool::Circle3) => crate::drawmore::circle3(*a, *b, w).map(|(_, r)| format!("Ø {} {un}", mm(r * 2.0))),
                ([b], _) => crate::drawmore::rect3(*a, *b, w, self.dt.shift).map(|p| format!("{} × {} {un}", mm(l(*a, *b)), mm(l([p[1].x, p[1].y], [p[2].x, p[2].y])))),
                _ => None,
            };
        }
        if tool == Tool::ArcCenter && self.dt.pts.len() == 1 {
            let p0 = self.dt.pts[0];
            return Some(format!("R {} {un}", mm(hypot2(w[0] - p0[0], w[1] - p0[1]))));
        }
        if tool == Tool::ArcCenter && self.dt.pts.len() == 2 {
            let (_, _, _, r, sw) = center_arc(self.dt.pts[0], self.dt.pts[1], w, self.dt.ctrl_alt, self.dt.shift)?;
            return Some(format!("R {} {un} · {}°", mm(r), fix((sw * 180.0 / PI).abs(), 1)));
        }
        None
    }

    /// Vorschau, Fangmarke, Messen und Text an der Maus (draw_preview in ovdraw.rs)
    pub fn dt_overlay(&self, p: &egui::Painter, vr: Rect, hover: Option<Pos2>) {
        let v = &self.view;
        let scr = |q: [f64; 2]| v.to_screen(vr, q[0] as f32, q[1] as f32);
        let st = Stroke::new(1.6, PREVIEW);
        let poly = |pts: &[Pt], closed: bool| {
            let mut s: Vec<Pos2> = pts.iter().map(|q| scr([q.x, q.y])).collect();
            if closed && s.len() > 2 {
                s.push(s[0]);
            }
            p.add(egui::Shape::line(s, st));
        };
        let dot = |q: [f64; 2]| p.circle_filled(scr(q), 2.5, PREVIEW);
        let tool = self.ed.tool;
        let w = self.dt.world;
        let shift = self.dt.shift;
        let ca = self.dt.ctrl_alt;
        // Bogen: Start/Ende gesetzt, die Maus wölbt; Bogen-Mitte: Radius-Linie, dann der Bogen
        if tool == Tool::Arc && !self.dt.pts.is_empty() {
            if self.dt.pts.len() == 1 {
                p.line_segment([scr(self.dt.pts[0]), scr(w)], st);
            } else {
                let mut seed = 1;
                let fake = arc(&mut seed, self.dt.pts[0], self.dt.pts[1], w);
                let paths = shapes::shape_to_paths(&fake);
                if shapes::arc_geometry(&fake).is_some() && !paths.is_empty() {
                    for pa in paths {
                        poly(&pa.pts, pa.closed);
                    }
                } else {
                    p.line_segment([scr(self.dt.pts[0]), scr(self.dt.pts[1])], st);
                }
            }
        }
        if tool == Tool::ArcCenter && !self.dt.pts.is_empty() {
            let c = self.dt.pts[0];
            dot(c);
            if self.dt.pts.len() == 1 {
                p.extend(egui::Shape::dashed_line(&[scr(c), scr(w)], st, 4.0, 4.0));
            } else if let Some((s, e, m, _, _)) = center_arc(c, self.dt.pts[1], w, ca, shift) {
                let mut seed = 1;
                for pa in shapes::shape_to_paths(&arc(&mut seed, s, e, m)) {
                    poly(&pa.pts, pa.closed);
                }
            }
        }
        if tool == Tool::Free && self.dt.free.len() > 1 {
            p.add(egui::Shape::line(self.dt.free.iter().map(|q| scr(*q)).collect(), st));
        }
        if matches!(tool, Tool::Rect3 | Tool::Circle3) && !self.dt.pts.is_empty() {
            self.dt.pts.iter().for_each(|q| {
                dot(*q);
            });
            let mut seed = 1;
            match self.dt.pts[..] {
                [a, b] => match from_three(&mut seed, tool, a, b, w, shift) {
                    Some(s) => shapes::shape_to_paths(&s).iter().for_each(|pa| poly(&pa.pts, pa.closed)),
                    None => {
                        p.line_segment([scr(a), scr(b)], st);
                    }
                },
                [a, ..] => {
                    p.line_segment([scr(a), scr(w)], st);
                }
                _ => {}
            }
        }
        if let Some(ds) = self.dt.drag_start {
            match tool {
                Tool::Spiral | Tool::Arrow => {
                    if let Some(pts) = drag_points(tool, &self.dt.opts, ds, w, shift, ca) {
                        poly(&pts, tool == Tool::Arrow);
                    }
                    dot(ds);
                }
                Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Star | Tool::Slot => {
                    if let Some(pts) = drag_points(tool, &self.dt.opts, ds, w, shift, ca) {
                        poly(&pts, true);
                    }
                    if matches!(tool, Tool::Polygon | Tool::Star) {
                        dot(ds);
                    }
                }
                Tool::Circle | Tool::Ring => {
                    let r = hypot2(w[0] - ds[0], w[1] - ds[1]);
                    poly(&shapes::make_ellipse_points(ds[0], ds[1], r, r), true);
                    if tool == Tool::Ring {
                        let inner = r - self.dt.opts.ring_wall * MM_TO_PX;
                        if inner > 0.0 {
                            poly(&shapes::make_ellipse_points(ds[0], ds[1], inner, inner), true);
                        }
                    } else {
                        p.extend(egui::Shape::dashed_line(&[scr(ds), scr(w)], st, 4.0, 4.0));
                    }
                    dot(ds);
                }
                Tool::Measure => self.draw_measure(p, vr, ds, w, false),
                _ => {}
            }
        }
        if let Some((a, b)) = self.dt.measure {
            if tool == Tool::Measure {
                self.draw_measure(p, vr, a, b, true);
            }
        }
        if let Some(k) = self.dt.snap_kind {
            draw_snap_marker(p, scr(w), k);
        }
        self.even_overlay(p, vr);
        if let Some((q, k)) = self.dt.grip.snap {
            draw_snap_marker(p, scr(q), k);
        }
        if let (Some(text), Some(h)) = (self.dt_label(), hover) {
            if vr.contains(h) {
                label_box(p, h + vec2(14.0, 18.0), &text, TEXTC);
            }
        }
    }

    fn draw_measure(&self, p: &egui::Painter, vr: Rect, a: [f64; 2], b: [f64; 2], text: bool) {
        let (sa, sb) = (self.view.to_screen(vr, a[0] as f32, a[1] as f32), self.view.to_screen(vr, b[0] as f32, b[1] as f32));
        let st = Stroke::new(1.5, MEASURE);
        p.line_segment([sa, sb], st);
        p.circle_stroke(sa, 3.0, st);
        p.circle_stroke(sb, 3.0, st);
        if text {
            label_box(p, pos2((sa.x + sb.x) / 2.0 + 8.0, (sa.y + sb.y) / 2.0 - 20.0), &measure_text(a, b), MEASURE);
        }
    }

    /// Werkzeug-Werte in der zweiten Befehlszeile (nur beim passenden Werkzeug, wie data-for in panels.rs)
    pub fn dt_options_row(&mut self, ui: &mut egui::Ui, x: f32, y: f32) {
        let tool = self.ed.tool;
        let mut x = x;
        let mut changed = false;
        let ctx = ui.ctx().clone();
        #[allow(clippy::too_many_arguments)]
        fn num(me: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, y: f32, x: &mut f32, icon: Option<(&'static str, &'static str)>, lbl: Option<&str>, key: &str, tip: &str, val: f64, step: f64) -> Option<f64> {
            let p = ui.painter().clone();
            let start = *x;
            if let Some((n, body)) = icon {
                me.icons.paint_own(ctx, &p, n, body, 1.7, Rect::from_min_size(pos2(*x, y + 4.0), Vec2::splat(16.0)), theme::MUTED);
                *x += 19.0;
            }
            if let Some(l) = lbl {
                let g = p.layout_no_wrap(l.to_string(), theme::font(9.75, W::Semi), theme::MUTED);
                let gw = g.size().x;
                p.galley(pos2(*x, y + 12.0 - g.size().y / 2.0), g, theme::MUTED);
                *x += gw + 4.0;
            }
            let r = Rect::from_min_size(pos2(*x, y), vec2(48.0, 24.0));
            *x += 60.0;
            ui.allocate_rect(Rect::from_min_max(pos2(start, y), pos2(r.min.x, y + 24.0)), egui::Sense::hover()).on_hover_text(me.tx.t(tip));
            let mut v = val;
            let resp = ui
                .scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    ui.spacing_mut().interact_size.y = 24.0;
                    ui.add(crate::calcnum::dv(egui::DragValue::new(&mut v)).speed(step * 0.2).max_decimals(2))
                })
                .inner
                .on_hover_text(me.tx.t(tip));
            (resp.changed() && v != val).then(|| clamp_opt(key, v, val))
        }
        let o = self.dt.opts.clone();
        match tool {
            Tool::Rect => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optRect", ICO_RECT)), Some("R"), "rectRadius", "tip.rectRadius", o.rect_radius, 0.5) {
                    self.dt.opts.rect_radius = v;
                    changed = true;
                }
            }
            Tool::Star => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optStar", ICO_STAR)), None, "starTips", "tip.starTips", o.star_tips, 1.0) {
                    self.dt.opts.star_tips = v;
                    changed = true;
                }
                if let Some(v) = num(self, ui, &ctx, y, &mut x, None, Some("%"), "starInner", "tip.starInner", o.star_inner, 5.0) {
                    self.dt.opts.star_inner = v;
                    changed = true;
                }
            }
            Tool::Ring => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optRing", ICO_RING)), None, "ringWall", "tip.ringWall", o.ring_wall, 0.5) {
                    self.dt.opts.ring_wall = v;
                    changed = true;
                }
            }
            Tool::Polygon => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optPoly", ICO_POLY)), None, "polygonSides", "tip.polySides", o.polygon_sides, 1.0) {
                    self.dt.opts.polygon_sides = v;
                    changed = true;
                }
            }
            Tool::Spiral => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optSpiral", ICO_SPIRAL)), None, "spiralTurns", "tip.spiralTurns", o.spiral_turns, 1.0) {
                    self.dt.opts.spiral_turns = v;
                    changed = true;
                }
            }
            Tool::Arrow => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optArrow", ICO_ARROW)), None, "arrowWidth", "tip.arrowWidth", o.arrow_width, 1.0) {
                    self.dt.opts.arrow_width = v;
                    changed = true;
                }
            }
            Tool::Free => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optFree", ICO_FREE)), Some("%"), "freeSmooth", "tip.freeSmooth", o.free_smooth, 5.0) {
                    self.dt.opts.free_smooth = v;
                    changed = true;
                }
            }
            Tool::Corner => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optCorner", ICO_CORNER)), Some("R"), "cornerSize", "tip.cornerSize", o.corner_size, 0.5) {
                    self.dt.opts.corner_size = v;
                    changed = true;
                }
                let r = Rect::from_min_size(pos2(x, y), vec2(110.0, 24.0));
                let mut on = o.corner_chamfer;
                let resp = ui
                    .scope_builder(UiBuilder::new().max_rect(r), |ui| crate::controls::check(ui, &mut on, self.tx.t("corner.chamferShort")))
                    .inner
                    .on_hover_text(self.tx.t("tip.cornerChamfer"));
                if resp.changed() {
                    self.dt.opts.corner_chamfer = on;
                    changed = true;
                }
            }
            Tool::Blend => {
                if let Some(v) = num(self, ui, &ctx, y, &mut x, Some(("optBlend", ICO_BLEND)), Some("%"), "blendStrength", "tip.blendStrength", o.blend_strength, 5.0) {
                    self.dt.opts.blend_strength = v;
                    changed = true;
                }
            }
            Tool::Constrain => {
                let p = ui.painter().clone();
                self.icons.paint_own(&ctx, &p, "optCon", ICO_CON, 1.7, Rect::from_min_size(pos2(x, y + 4.0), Vec2::splat(16.0)), theme::MUTED);
                let r = Rect::from_min_size(pos2(x + 20.0, y), vec2(170.0, 24.0));
                let cur = o.con_kind.clone();
                let mut pick = cur.clone();
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    crate::controls::combo("con-kind")
                        .selected_text(self.tx.t(&format!("con.k.{cur}")))
                        .width(160.0)
                        .show_ui(ui, |ui| {
                            for k in CON_KINDS {
                                ui.selectable_value(&mut pick, k.to_string(), self.tx.t(&format!("con.k.{k}")));
                            }
                        })
                        .response
                        .on_hover_text(self.tx.t("tip.conKind"));
                });
                if pick != cur {
                    self.dt.opts.con_kind = pick;
                    self.ms_kind_changed();
                    changed = true;
                }
            }
            _ => {}
        }
        if changed {
            self.dt_save();
        }
    }
}

/// Farbe der Schrift an der Maus
const TEXTC: Color32 = theme::TEXT;

/// Text mit dunklem Kasten (wie die Beschriftung beim Messen in ovdraw.rs)
pub fn label_box(p: &egui::Painter, at: Pos2, text: &str, col: Color32) {
    let g = p.layout_no_wrap(text.to_string(), theme::mono(11.0), col);
    let r = Rect::from_min_size(at, g.size()).expand2(vec2(5.0, 3.0));
    p.rect_filled(r, 3, Color32::from_rgba_unmultiplied(18, 18, 22, 224));
    p.galley(at, g, col);
}

/// Fangmarke (draw_snap_marker in ovdraw.rs)
pub fn draw_snap_marker(p: &egui::Painter, s: Pos2, kind: &str) {
    let st = Stroke::new(1.5, SNAP_MARK);
    let l = |a: Pos2, b: Pos2, st: Stroke| p.line_segment([a, b], st);
    let o = |x: f32, y: f32| s + vec2(x, y);
    match kind {
        "center" => {
            p.circle_stroke(s, 6.0, st);
        }
        "mid" => {
            p.add(egui::Shape::closed_line(vec![o(0.0, -7.0), o(7.0, 5.0), o(-7.0, 5.0)], st));
        }
        "grid" => {
            l(o(-5.0, -5.0), o(5.0, 5.0), st);
            l(o(5.0, -5.0), o(-5.0, 5.0), st);
        }
        "quad" => {
            p.add(egui::Shape::closed_line(vec![o(0.0, -7.0), o(7.0, 0.0), o(0.0, 7.0), o(-7.0, 0.0)], st));
        }
        "int" => {
            let st = Stroke::new(2.2, SNAP_MARK);
            l(o(-7.0, -7.0), o(7.0, 7.0), st);
            l(o(7.0, -7.0), o(-7.0, 7.0), st);
        }
        "perp" => {
            l(o(-7.0, 6.0), o(7.0, 6.0), st);
            l(o(0.0, 6.0), o(0.0, -8.0), st);
            p.rect_stroke(Rect::from_min_size(o(0.0, 1.0), Vec2::splat(5.0)), 0.0, st, StrokeKind::Middle);
        }
        "tan" => {
            p.circle_stroke(o(0.0, 1.0), 5.0, st);
            l(o(-8.0, -4.0), o(8.0, -4.0), st);
        }
        _ => {
            p.rect_stroke(Rect::from_center_size(s, Vec2::splat(10.0)), 0.0, st, StrokeKind::Middle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_like_the_app() {
        let o = Opts::parse(None);
        assert_eq!((o.snap_objects, o.polygon_sides, o.star_tips, o.star_inner, o.ring_wall, o.corner_size), (true, 6.0, 5.0, 50.0, 5.0, 3.0));
        let o = Opts::parse(Some(&json!({ "snapObjects": false, "polygonSides": 8, "gridStep": 2.5, "snapGrid": true, "showTools": false })));
        assert!(!o.snap_objects);
        assert_eq!(o.polygon_sides, 8.0);
        assert_eq!(o.grid(), (true, 2.5));
        let back: Value = serde_json::from_str(&o.to_text(false, 1.0)).unwrap();
        assert_eq!(back["showTools"], json!(false), "unbekannte Werte bleiben");
        assert_eq!((back["polygonSides"].to_string(), back["snapGrid"].clone()), ("8".to_string(), json!(false)));
        assert_eq!(clamp_opt("starTips", 200.0, 5.0), 100.0);
        assert_eq!(clamp_opt("polygonSides", 4.4, 6.0), 4.0);
        assert_eq!(clamp_opt("starInner", 2.0, 50.0), 5.0);
        assert_eq!(clamp_opt("ringWall", f64::NAN, 5.0), 5.0);
    }

    fn proj_shapes() -> Vec<Value> {
        vec![
            json!({"id":"r","type":"polyline","closed":true,"x":0,"y":0,"w":100,"h":50,"points":[{"x":0,"y":0},{"x":100,"y":0},{"x":100,"y":50},{"x":0,"y":50}]}),
            json!({"id":"c","type":"circle","x":200,"y":100,"w":20,"h":20}),
            json!({"id":"l","type":"polyline","closed":false,"x":30,"y":-20,"w":0,"h":100,"points":[{"x":30,"y":-20},{"x":30,"y":80}]}),
        ]
    }

    #[test]
    fn snap_finds_points_mids_centres_and_crossings() {
        let s = proj_shapes();
        assert_eq!(snap_point(&s, 98.0, 2.0, 5.0, true, None, &[], &[], None), (100.0, 0.0, "point"));
        assert_eq!(snap_point(&s, 101.0, 26.0, 5.0, true, None, &[], &[], None), (100.0, 25.0, "mid"));
        assert_eq!(snap_point(&s, 218.0, 101.0, 5.0, true, None, &[], &[], None), (220.0, 100.0, "quad"));
        // Linie l kreuzt die Oberkante des Rechtecks bei (30, 50)
        assert_eq!(snap_point(&s, 31.0, 49.0, 5.0, true, None, &[], &[], None), (30.0, 50.0, "int"));
        // Lot von einem Punkt links auf die Linie l (nur beim Zeichnen von einem Punkt aus)
        assert_eq!(snap_point(&s, 29.0, 63.0, 5.0, true, None, &[], &[], Some([10.0, 63.0])), (30.0, 63.0, "perp"));
        assert_eq!(snap_point(&s, 29.0, 63.0, 5.0, true, None, &[], &[], None).2, "none");
        // ohne Objektfang: Raster (1 mm = 2 Welt-Pixel)
        assert_eq!(snap_point(&s, 98.6, 2.2, 5.0, false, Some(1.0), &[], &[], None), (98.0, 2.0, "grid"));
        assert_eq!(snap_point(&s, 98.6, 2.2, 5.0, false, None, &[], &[], None), (98.6, 2.2, "none"));
        assert_eq!(ortho_point([0.0, 0.0], [10.0, 3.0]), [10.0, 0.0]);
        assert_eq!(ortho_point([0.0, 0.0], [2.0, -3.0]), [0.0, -3.0]);
        let q = snap_angle([0.0, 0.0], [10.0, 1.0], 15.0);
        assert!((q[1]).abs() < 1e-12 && (q[0] - 101f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn mouse_label_follows_the_unit() {
        // 25,4 mm nach rechts (2 Pixel je mm)
        let (a, b) = ([0.0, 0.0], [50.8, 0.0]);
        assert_eq!((measure_text(a, b), label_len(50.8)), ("25.40 mm · 0.0° · ΔX 25.40 · ΔY 0.00".to_string(), "25.4".to_string()));
        crate::unitfld::set(true);
        let got = (measure_text(a, b), label_len(50.8));
        crate::unitfld::set(false);
        assert_eq!(got, ("1.0000 in · 0.0° · ΔX 1.0000 · ΔY 0.0000".to_string(), "1.0000".to_string()));
    }

    #[test]
    fn new_tools_keep_their_values_and_old_settings_stay_as_they_are() {
        let o = Opts::parse(None);
        assert_eq!((o.spiral_turns, o.arrow_width, o.free_smooth), (5.0, 6.0, 50.0));
        let text = o.to_text(false, 1.0);
        assert!(["spiralTurns", "arrowWidth", "freeSmooth"].iter().all(|k| !text.contains(k)), "nur geschrieben, wenn geändert: {text}");
        let o = Opts::parse(Some(&json!({ "spiralTurns": 2.5, "arrowWidth": 12, "freeSmooth": 400 })));
        assert_eq!((o.spiral_turns, o.arrow_width, o.free_smooth), (2.5, 12.0, 100.0));
        let back = Opts::parse(Some(&serde_json::from_str(&o.to_text(false, 1.0)).unwrap()));
        assert_eq!((back.spiral_turns, back.arrow_width, back.free_smooth), (2.5, 12.0, 100.0));
    }

    #[test]
    fn arrow_spiral_and_shapes_from_three_points() {
        let (o, mut seed) = (Opts::default(), 5);
        let Made::Shapes(a) = finish_drag(&mut seed, Tool::Arrow, &o, [0.0, 0.0], [200.0, 0.0], false, false) else { panic!() };
        assert_eq!((a.len(), a[0]["closed"].as_bool(), a[0]["points"].as_array().map(Vec::len)), (1, Some(true), Some(7)));
        let Made::Shapes(s) = finish_drag(&mut seed, Tool::Spiral, &o, [10.0, 20.0], [110.0, 20.0], false, false) else { panic!() };
        let pts = s[0]["points"].as_array().unwrap();
        let end = pts.last().unwrap();
        // sie hört genau dort auf, wo die Maus losgelassen wurde, und ist eine offene Linie auf der Linie
        assert_eq!((s[0]["closed"].as_bool(), s[0]["millingMode"].as_str()), (Some(false), Some("on-line")));
        assert!((end["x"].as_f64().unwrap() - 110.0).hypot(end["y"].as_f64().unwrap() - 20.0) < 1e-6);
        assert_eq!(finish_drag(&mut seed, Tool::Arrow, &o, [3.0, 3.0], [3.0, 3.0], false, false), Made::Nothing);
        assert_eq!(finish_drag(&mut seed, Tool::Spiral, &o, [3.0, 3.0], [3.0, 3.0], false, false), Made::Nothing);
        // drei Punkte auf dem Kreis um (0, 0) mit Radius 50
        let c = from_three(&mut seed, Tool::Circle3, [50.0, 0.0], [0.0, 50.0], [-50.0, 0.0], false).unwrap();
        assert!(c["type"] == "circle" && (c["w"].as_f64().unwrap() - 50.0).abs() < 1e-9 && c["x"].as_f64().unwrap().abs() < 1e-9);
        assert_eq!(from_three(&mut seed, Tool::Circle3, [0.0, 0.0], [10.0, 0.0], [20.0, 0.0], false), None, "auf einer Geraden gibt es keinen Kreis");
        // Grundseite 30 lang und schräg, 20 hoch: Fläche 600
        let r = from_three(&mut seed, Tool::Rect3, [0.0, 0.0], [24.0, 18.0], [12.0, 34.0], false).unwrap();
        let p: Vec<[f64; 2]> = r["points"].as_array().unwrap().iter().map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()]).collect();
        let area = (0..4).map(|i| (p[i], p[(i + 1) % 4])).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>().abs() / 2.0;
        assert!((area - 600.0).abs() < 1e-6, "{area}");
    }

    #[test]
    fn ring_too_thick_and_tiny_rects_give_nothing() {
        let o = Opts::default();
        let mut seed = 3;
        assert_eq!(finish_drag(&mut seed, Tool::Ring, &o, [0.0, 0.0], [5.0, 0.0], false, false), Made::TooThick);
        assert_eq!(finish_drag(&mut seed, Tool::Slot, &o, [0.0, 0.0], [5.0, 0.0], false, false), Made::Nothing);
        let Made::Shapes(r) = finish_drag(&mut seed, Tool::Ring, &o, [0.0, 0.0], [30.0, 0.0], false, false) else { panic!() };
        assert_eq!((r[0]["w"].as_f64(), r[1]["w"].as_f64(), r[1]["millingMode"].as_str()), (Some(30.0), Some(20.0), Some("inside")));
        assert_eq!(r[0]["groupId"], r[1]["groupId"]);
    }

    /// Zahlen als f64 (JavaScript kennt nur eine Art Zahl); Reihenfolge der Felder bleibt
    pub fn norm(v: &Value) -> Value {
        match v {
            Value::Number(n) => json!(n.as_f64().unwrap()),
            Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
            Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
            _ => v.clone(),
        }
    }

    /// Kennungen der Reihe nach nummerieren (wie renumber in tests/drawtools-fixtures.ts)
    pub fn renumber(v: &Value) -> Value {
        fn walk(x: &Value, map: &mut Vec<String>) -> Value {
            let id = |s: &str, map: &mut Vec<String>| {
                let i = map.iter().position(|k| k == s).unwrap_or_else(|| {
                    map.push(s.to_string());
                    map.len() - 1
                });
                format!("id{}", i + 1)
            };
            match x {
                Value::Array(a) => Value::Array(a.iter().map(|q| walk(q, map)).collect()),
                Value::Object(m) => Value::Object(
                    m.iter()
                        .map(|(k, val)| {
                            let s = val.as_str().unwrap_or("");
                            let nv = match k.as_str() {
                                "id" => json!(id(s, map)),
                                "groupId" => json!(format!("grp-{}", id(&s[4..], map))),
                                _ => walk(val, map),
                            };
                            (k.clone(), nv)
                        })
                        .collect(),
                ),
                _ => x.clone(),
            }
        }
        walk(v, &mut Vec::new())
    }

    /// Zwilling: dieselben Klicks wie tests/drawtools-fixtures.ts (Rechnungen der App) → dieselben Formen, aufs Bit
    #[test]
    fn drawtools_twins_match_the_app() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/drawtools-twins.json")).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        let p = |v: &Value| [v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap()];
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tool = Tool::from_name(c["tool"].as_str().unwrap()).unwrap();
            let (shift, ctrl) = (c["shift"].as_bool().unwrap_or(false), c["ctrl"].as_bool().unwrap_or(false));
            let mut seed = 99;
            let got = if c["kind"] == "drag" {
                let o = Opts::parse(Some(&c["opts"]));
                match finish_drag(&mut seed, tool, &o, p(&c["start"]), p(&c["end"]), shift, ctrl) {
                    Made::Shapes(v) => Value::Array(v),
                    Made::Nothing => json!([]),
                    Made::TooThick => json!("tooThick"),
                }
            } else {
                let q: Vec<[f64; 2]> = c["pts"].as_array().unwrap().iter().map(p).collect();
                if tool == Tool::Arc {
                    json!([arc(&mut seed, q[0], q[1], q[2])])
                } else {
                    match center_arc(q[0], q[1], q[2], ctrl, shift) {
                        Some((s, e, m, _, _)) => json!([arc(&mut seed, s, e, m)]),
                        None => json!([]),
                    }
                }
            };
            let (a, b) = (norm(&renumber(&got)), norm(&c["result"]));
            if LOOSE.contains(&name) {
                // gleiche Felder in gleicher Reihenfolge, Zahlen bis auf wenige letzte Stellen (Winkelfunktionen)
                let mut worst = 0;
                assert!(same_loose(&a, &b, &mut worst), "{name}\n{a}\n{b}");
                assert!(worst <= MAX_ULPS, "{name}: {worst} ulps");
            } else {
                assert_eq!(a.to_string(), b.to_string(), "{name}");
            }
        }
    }

    /// LOOSE (gemessen 13.12.2026): Punkte aus Math.cos/sin rechnet die App mit node, das Probestück mit libm (jsmath.rs):
    /// bei diesen drei Fällen weicht hier und da die letzte Stelle ab (gemessen höchstens 1 ulp); alle anderen sind gleich aufs Bit
    const LOOSE: [&str; 3] = ["ellipse-center", "ellipse-corner", "polygon"];
    const MAX_ULPS: u64 = 1;

    fn ulps(a: f64, b: f64) -> u64 {
        if a == b {
            return 0;
        }
        if a.signum() != b.signum() {
            return u64::MAX;
        }
        a.to_bits().abs_diff(b.to_bits())
    }

    fn same_loose(a: &Value, b: &Value, worst: &mut u64) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                *worst = (*worst).max(ulps(x.as_f64().unwrap(), y.as_f64().unwrap()));
                true
            }
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_loose(p, q, worst)),
            (Value::Object(x), Value::Object(y)) => x.keys().eq(y.keys()) && x.values().zip(y.values()).all(|(p, q)| same_loose(p, q, worst)),
            _ => a == b,
        }
    }
}
