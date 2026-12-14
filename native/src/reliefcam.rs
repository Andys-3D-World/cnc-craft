//! RELIEF FÜR DIE FRÄSE UND 3D-FRÄSEN – die Rechnung der beiden Fenster ohne Oberfläche, Schritt für Schritt wie in der App:
//! - Relief (src-ui/rlfh.rs): Werte, Vorgaben und Merken, kleines Raster für die Vorschau, volles Raster für „Weiter“.
//!   Das Höhenfeld rechnet `relief.rs` der App (unverändert eingebunden)
//! - 3D-Fräsen (src-ui/c3dh.rs, nur was ein Relief braucht: flach, im Rechteck, ohne Flächenwahl, zwei Seiten, Drehachse,
//!   Gravieren und Restbearbeitung): Startwerte, Warnungen, der Auftrag an `cam3d.rs` (wie computePaths3d in src/cam3d.ts)
//!   und das Programm aus `src-wasm/gcode3d.rs` (wie gcode3d / packGcode3d in cam3d.ts) samt eigenen Zeilen und Umrichter
//!   über M8 (withOwnLines, gcodefinish.rs)
//! Zwillings-Test gegen die App: `tests/fixtures/relief-photo-twins.json` (native/tests/relief-photo-fixtures.ts).
use crate::gcode::js_roundtrip;
use crate::gcodesim::mx;
use crate::jobtext::{self, js_number, js_string};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::relief::{self, HeightField, VPt};
use crate::texts::Texts;
use crate::{cam3d, gcode3d, gcodefinish, gcodelines};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

// =====================================================================
// Werkzeuge (toolLibrary.ts)
// =====================================================================

const CONE_TYPES: [&str; 5] = ["vbit", "chamfer", "countersink", "drill", "spotdrill"];

fn num(t: &Value, k: &str) -> f64 {
    js_number(t.get(k))
}
fn ty(t: &Value) -> &str {
    t.get("type").and_then(Value::as_str).unwrap_or("")
}
/// `v || d`
fn or(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}
/// `+(v).toFixed(2)`
pub fn fix2(v: f64) -> f64 {
    to_fixed(v, 2).parse().unwrap_or(f64::NAN)
}
/// Zahl für JSON wie JSON.stringify (keine endliche Zahl = null)
fn jv(v: f64) -> Value {
    crate::picture::jn(v)
}

/// Schneidendurchmesser (cutDiameter)
pub fn cut_diameter(t: &Value) -> f64 {
    if CONE_TYPES.contains(&ty(t)) || ty(t) == "taper" {
        return num(t, "diameter");
    }
    let wear = or(num(t, "wearOffset"), 0.0);
    0.01f64.max(num(t, "diameter") - wear)
}
/// Durchmesser für den Bahnabstand (stepDia)
pub fn step_dia(t: &Value) -> f64 {
    if ty(t) == "taper" {
        0.1f64.max(num(t, "tipDia").min(num(t, "diameter")))
    } else {
        num(t, "diameter")
    }
}
pub fn is_ball_tip(t: &Value) -> bool {
    matches!(ty(t), "ball" | "taper")
}
/// Form des Fräsers für den Rechenkern (cutterShape)
pub(crate) fn cutter_shape(t: &Value) -> Map<String, Value> {
    let taper = ty(t) == "taper" && num(t, "angle") > 0.0;
    let raw = |k: &str| if taper { t.get(k).cloned().unwrap_or(Value::Null) } else { json!(0) };
    let mut m = Map::new();
    m.insert("ball".into(), json!(ty(t) == "ball"));
    m.insert("diameter".into(), jv(cut_diameter(t)));
    m.insert("taperAngle".into(), raw("angle"));
    m.insert("tipDia".into(), raw("tipDia"));
    // undefined fällt bei JSON.stringify weg
    m.retain(|_, v| !v.is_null() || false);
    m
}

// =====================================================================
// RELIEF (rlfh.rs)
// =====================================================================

pub const RELIEF_KEY: &str = "cnc_craft_relief";
pub const PREVIEW_CELLS: f64 = 240.0;

/// Zellen auf der längsten Seite je Detailstufe
pub fn detail_cells(k: &str) -> Option<f64> {
    match k {
        "low" => Some(300.0),
        "mid" => Some(600.0),
        "high" => Some(1000.0),
        _ => None,
    }
}

/// Woher das Relief kommt
#[derive(Clone)]
pub enum Src {
    /// Grauwerte 0…1 (Zeile 0 oben) und eine kleine Kopie für die Vorschau
    Image { gray: Vec<f32>, w: usize, h: usize, small: Vec<f32>, pw: usize, ph: usize },
    /// geschlossene Konturen in mm (Y nach oben) und ihr Rahmen
    Vector { loops: Vec<Vec<VPt>>, b: [f64; 4] },
}

/// Zahlenfelder: Schlüssel, Text, Hinweis, Grenzen, Schritt, Einheit
pub type Field = (&'static str, &'static str, &'static str, f64, f64, f64, &'static str);
pub const IMAGE_FIELDS: [Field; 9] = [
    ("w", "rlf.width", "", 1.0, 5000.0, 0.1, "mm"),
    ("h", "rlf.height", "", 1.0, 5000.0, 0.1, "mm"),
    ("depth", "rlf.depth", "", 0.01, 200.0, 0.1, "mm"),
    ("base", "rlf.base", "rlf.baseTip", 0.0, 500.0, 0.1, "mm"),
    ("smooth", "rlf.smooth", "rlf.smoothTip", 0.0, 50.0, 0.1, "mm"),
    ("contrast", "rlf.contrast", "", 0.2, 5.0, 0.1, ""),
    ("gamma", "rlf.gamma", "rlf.gammaTip", 0.2, 5.0, 0.1, ""),
    ("border", "rlf.border", "rlf.borderTip", 0.0, 500.0, 0.1, "mm"),
    ("fade", "rlf.fade", "rlf.fadeTip", 0.0, 500.0, 0.1, "mm"),
];
pub const VECTOR_FIELDS: [Field; 5] = [
    ("vHeight", "rlf.vHeight", "", 0.01, 200.0, 0.1, "mm"),
    ("base", "rlf.base", "rlf.baseTip", 0.0, 500.0, 0.1, "mm"),
    ("vWidth", "rlf.vWidth", "rlf.vWidthTip", 0.0, 500.0, 0.1, "mm"),
    ("vSmooth", "rlf.smooth", "rlf.vSmoothTip", 0.0, 50.0, 0.1, "mm"),
    ("vPad", "rlf.vPad", "rlf.vPadTip", 0.0, 500.0, 0.1, "mm"),
];

/// Werte des Relief-Fensters wie das Objekt `o` der App (Reihenfolge und Arten wie dort)
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefOpts(pub Map<String, Value>);

fn typeof_(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Null => "object",
        _ => "object",
    }
}

impl ReliefOpts {
    /// Vorgaben, darüber die gemerkten Werte (nur gleiche Art wie die Vorgabe) – load_vals
    pub fn load(stored: Option<&Value>) -> Self {
        let mut o = Map::new();
        for (k, v) in [
            ("w", json!(100)),
            ("h", json!(100)),
            ("keep", json!(true)),
            ("depth", json!(5)),
            ("invert", json!(false)),
            ("smooth", json!(0.3)),
            ("contrast", json!(1)),
            ("gamma", json!(1)),
            ("border", json!(0)),
            ("fade", json!(0)),
            ("fadeTo", json!("top")),
            ("base", json!(3)),
            ("detail", json!("mid")),
            ("vHeight", json!(4)),
            ("vProfile", json!("round")),
            ("vWidth", json!(1.5)),
            ("vPad", json!(4)),
            ("vSmooth", json!(0)),
        ] {
            o.insert(k.into(), v);
        }
        if let Some(Value::Object(s)) = stored {
            for (k, v) in o.iter_mut() {
                if let Some(x) = s.get(k) {
                    if typeof_(x) == typeof_(v) {
                        *v = x.clone();
                    }
                }
            }
        }
        if !o.get("detail").and_then(Value::as_str).is_some_and(|d| detail_cells(d).is_some()) {
            o.insert("detail".into(), json!("mid"));
        }
        if !matches!(o.get("vProfile").and_then(Value::as_str), Some("round" | "slope" | "dome")) {
            o.insert("vProfile".into(), json!("round"));
        }
        if o.get("fadeTo") != Some(&json!("bottom")) {
            o.insert("fadeTo".into(), json!("top"));
        }
        ReliefOpts(o)
    }
    pub fn n(&self, k: &str) -> f64 {
        js_number(self.0.get(k))
    }
    pub fn b(&self, k: &str) -> bool {
        crate::gcode::truthy(self.0.get(k))
    }
    pub fn s(&self, k: &str) -> String {
        self.0.get(k).map(js_string).unwrap_or_default()
    }
    pub fn set(&mut self, k: &str, v: Value) {
        self.0.insert(k.into(), v);
    }
    /// Text für localStorage (JSON.stringify(o))
    pub fn text(&self) -> String {
        js_roundtrip(Value::Object(self.0.clone())).to_string()
    }
    pub fn cells(&self) -> f64 {
        detail_cells(&self.s("detail")).unwrap_or(f64::NAN)
    }
}

/// Seitenverhältnis des Bildes (None bei Konturen)
pub fn aspect(src: &Src) -> Option<f64> {
    match src {
        Src::Image { w, h, .. } => Some(*w as f64 / *h as f64).filter(|a| *a != 0.0 && !a.is_nan()),
        Src::Vector { .. } => None,
    }
}

/// Startwerte für ein Bild: Höhe nach dem Seitenverhältnis
pub fn start(o: &mut ReliefOpts, src: &Src) {
    if let Some(a) = aspect(src) {
        let h = fix2(o.n("w") / a);
        o.set("h", jv(h));
    }
}

/// Eingabe in ein Zahlenfeld (num in rlfh.rs). Some(anderes Feld, neuer Wert) = auch das andere Maß geändert;
/// None = nichts. true im ersten Teil = geändert
pub fn input(o: &mut ReliefOpts, src: &Src, key: &str, v: f64) -> (bool, Option<&'static str>) {
    let fields: &[Field] = match src {
        Src::Image { .. } => &IMAGE_FIELDS,
        Src::Vector { .. } => &VECTOR_FIELDS,
    };
    let Some(f) = fields.iter().find(|f| f.0 == key) else { return (false, None) };
    if !v.is_finite() || v < f.3 || v > f.4 {
        return (false, None);
    }
    let old = o.0.get(key).and_then(Value::as_f64);
    o.set(key, jv(v));
    let mut other = None;
    if let Some(a) = aspect(src) {
        if o.b("keep") && (key == "w" || key == "h") {
            if key == "w" {
                o.set("h", jv(fix2(v / a)));
                other = Some("h");
            } else {
                o.set("w", jv(fix2(v * a)));
                other = Some("w");
            }
        }
    }
    (old != Some(v), other)
}

/// Haken „Seitenverhältnis halten“ eingeschaltet: Höhe nach dem Bild
pub fn keep_on(o: &mut ReliefOpts, src: &Src) {
    if o.b("keep") {
        if let Some(a) = aspect(src) {
            o.set("h", jv(fix2(o.n("w") / a)));
        }
    }
}

fn image_opts(o: &ReliefOpts, long: f64) -> relief::ImageReliefOpts {
    let (nx, ny) = relief::grid_for(o.n("w"), o.n("h"), long);
    relief::ImageReliefOpts {
        w: o.n("w"),
        h: o.n("h"),
        nx,
        ny,
        depth: o.n("depth"),
        invert: o.b("invert"),
        smooth: o.n("smooth"),
        contrast: o.n("contrast"),
        gamma: o.n("gamma"),
        border: o.n("border"),
        fade: o.n("fade"),
        fade_to: o.s("fadeTo"),
    }
}
fn vector_opts(o: &ReliefOpts, long: f64) -> relief::VectorReliefOpts {
    relief::VectorReliefOpts { height: o.n("vHeight"), profile: o.s("vProfile"), width: o.n("vWidth"), pad: o.n("vPad"), smooth: o.n("vSmooth"), long }
}

/// Ein fertiges Relief: Feld, Netz, Lage (Konturen), flach?
pub struct Built {
    pub field: HeightField,
    pub x0: f64,
    pub y0: f64,
    pub flat: bool,
}

/// Höhenfeld mit `long` Zellen auf der längsten Seite; die Vorschau nimmt die kleine Kopie des Bildes
pub fn build(o: &ReliefOpts, src: &Src, long: f64, preview: bool) -> Option<Built> {
    match src {
        Src::Image { gray, w, h, small, pw, ph } => {
            let (g, sw, sh) = if preview { (small, *pw, *ph) } else { (gray, *w, *h) };
            let (field, flat) = relief::gray_to_field(g, sw, sh, &image_opts(o, long));
            Some(Built { field, x0: 0.0, y0: 0.0, flat })
        }
        Src::Vector { loops, .. } => relief::loops_to_field(loops, &vector_opts(o, long)).map(|(field, x0, y0, flat)| Built { field, x0, y0, flat }),
    }
}

/// Größe des Reliefs (info in rlfh.rs)
pub fn size_of(o: &ReliefOpts, src: &Src) -> (f64, f64) {
    match src {
        Src::Image { .. } => (o.n("w"), o.n("h")),
        Src::Vector { b, .. } => {
            let pad = o.n("vPad");
            (b[2] - b[0] + 2.0 * pad, b[3] - b[1] + 2.0 * pad)
        }
    }
}

/// Zeile unter der Vorschau (rlf.sizeInfo) und die Materialdicke
pub fn size_info(o: &ReliefOpts, src: &Src, f: &HeightField, tx: &Texts) -> (String, f64) {
    let range = relief::field_range(f);
    let thick = range + o.n("base");
    let (w, h) = size_of(o, src);
    let (nx, ny) = relief::grid_for(w, h, o.cells());
    let text = tx.tv(
        "rlf.sizeInfo",
        &[("w", to_fixed(w, 1)), ("h", to_fixed(h, 1)), ("d", to_fixed(range, 2)), ("t", to_fixed(thick, 2)), ("nx", nx.to_string()), ("ny", ny.to_string())],
    );
    (text, thick)
}

/// Was das 3D-Fenster vom Relief bekommt (ReliefPreset): Lage (nur Konturen), Materialdicke, Netz und Feld
pub struct Preset {
    pub x0: Option<f64>,
    pub y0: Option<f64>,
    pub thick: f64,
    pub pos: Vec<f32>,
    pub field: HeightField,
}

/// „Weiter“: volles Raster, Netz und die Werte fürs 3D-Fenster (next in rlfh.rs). None = kein Relief
pub fn preset(o: &ReliefOpts, src: &Src) -> Option<Preset> {
    let r = build(o, src, o.cells(), false)?;
    let thick = relief::field_range(&r.field) + o.n("base");
    let pos = relief::field_to_mesh(&r.field);
    let vec = matches!(src, Src::Vector { .. });
    Some(Preset {
        x0: vec.then(|| fix2(r.x0)),
        y0: vec.then(|| fix2(r.y0)),
        thick: fix2(thick),
        pos,
        field: r.field,
    })
}

/// Konturen der gewählten geschlossenen Formen in mm (relief_from_selection); dazu die Zahl offener Pfade
pub fn selection_loops(shapes: &[&Value]) -> (Vec<Vec<VPt>>, usize) {
    let mut loops = vec![];
    let mut open = 0;
    for s in shapes {
        if !crate::shapes::is_closed_shape(s) {
            if s.get("type").and_then(Value::as_str) != Some("image") {
                open += 1;
            }
            continue;
        }
        for p in crate::shapes::shape_to_paths(s) {
            loops.push(p.pts.iter().map(|q| VPt { x: q.x / crate::project::MM_TO_PX, y: q.y / crate::project::MM_TO_PX }).collect());
        }
    }
    (loops, open)
}

/// Rahmen der Konturen (loopBounds, relief.rs parts)
pub fn loop_bounds(loops: &[Vec<VPt>]) -> [f64; 4] {
    let r = relief::parts(&json!({ "op": "loopBounds", "loops": loops })).unwrap_or(Value::Null);
    ["x0", "y0", "x1", "y1"].map(|k| js_number(r.get(k)))
}

// =====================================================================
// 3D-FRÄSEN (c3dh.rs) – flach, für ein Relief
// =====================================================================

pub const CAM_KEY: &str = "cnc_craft_cam3d";
/// Ab diesem Flächenanteil warnt das Fenster: der Kugelfräser ist zu grob für das Relief
const COARSE_SHARE: f64 = 0.03;
/// Richtungen beim Schlichten (flach)
pub const DIRS: [(&str, &str); 9] = [
    ("x", "c3d.dirX"),
    ("y", "c3d.dirY"),
    ("xy", "c3d.dirXY"),
    ("angle", "c3d.dirAngle"),
    ("z", "c3d.dirZ"),
    ("spiral", "c3d.dirSpiral"),
    ("radial", "c3d.dirRadial"),
    ("scallop", "c3d.dirScallop"),
    ("pencil", "c3d.dirPencil"),
];

/// Werte des 3D-Fensters
#[derive(Clone, Debug, PartialEq)]
pub struct Cam {
    pub x0: f64,
    pub y0: f64,
    pub size_x: f64,
    pub size_y: f64,
    pub height: f64,
    pub thick: f64,
    pub keep: bool,
    pub margin: bool,
    pub rough: bool,
    pub rough_tool: Value,
    pub rough_down: f64,
    pub rough_over: f64,
    pub allow: f64,
    pub finish: bool,
    pub finish_tool: Value,
    pub finish_over: f64,
    pub dir: String,
    pub tol: f64,
    pub finish_down: f64,
    pub angle: f64,
    pub curved: bool,
    pub flats: bool,
    pub adaptive: bool,
    pub slope_min: f64,
    pub slope_max: f64,
}

impl Cam {
    pub fn val(&self, k: &str) -> f64 {
        match k {
            "x0" => self.x0,
            "y0" => self.y0,
            "sizeX" => self.size_x,
            "sizeY" => self.size_y,
            "height" => self.height,
            "thick" => self.thick,
            "roughDown" => self.rough_down,
            "roughOver" => self.rough_over,
            "allow" => self.allow,
            "finishOver" => self.finish_over,
            "tol" => self.tol,
            "finishDown" => self.finish_down,
            "angle" => self.angle,
            "slopeMin" => self.slope_min,
            "slopeMax" => self.slope_max,
            _ => f64::NAN,
        }
    }
    fn put(&mut self, k: &str, v: f64) {
        match k {
            "x0" => self.x0 = v,
            "y0" => self.y0 = v,
            "sizeX" => self.size_x = v,
            "sizeY" => self.size_y = v,
            "height" => self.height = v,
            "thick" => self.thick = v,
            "roughDown" => self.rough_down = v,
            "roughOver" => self.rough_over = v,
            "allow" => self.allow = v,
            "finishOver" => self.finish_over = v,
            "tol" => self.tol = v,
            "finishDown" => self.finish_down = v,
            "angle" => self.angle = v,
            "slopeMin" => self.slope_min = v,
            "slopeMax" => self.slope_max = v,
            _ => {}
        }
    }
}

pub fn tool<'a>(tools: &'a [Value], id: &Value) -> Option<&'a Value> {
    tools.iter().find(|x| x.get("id").unwrap_or(&Value::Null) == id)
}

/// Ausdehnung der Dreiecke (lo, hi je Achse)
pub fn extent(pos: &[f32]) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in pos.chunks_exact(3) {
        for a in 0..3 {
            let v = p[a] as f64;
            lo[a] = lo[a].min(v);
            hi[a] = hi[a].max(v);
        }
    }
    (lo, hi)
}

/// Startwerte (cam3d_open): Maße vom Modell, Werkzeuge, gemerkte Werte, dann das Relief und die Werte der Werkzeuge
pub fn cam_defaults(pos: &[f32], tools: &[Value], stored: Option<&Value>, p: &Preset) -> Cam {
    let (lo, hi) = extent(pos);
    let span = [0, 1, 2].map(|a| mx(0.01, hi[a] - lo[a]));
    let pick = |types: &[&str]| -> Value {
        let id = tools.iter().find(|x| types.contains(&ty(x))).and_then(|x| x.get("id").cloned()).unwrap_or(Value::Null);
        if crate::gcode::truthy(Some(&id)) {
            return id;
        }
        let id0 = tools.first().and_then(|x| x.get("id").cloned()).unwrap_or(Value::Null);
        if crate::gcode::truthy(Some(&id0)) {
            id0
        } else {
            json!("")
        }
    };
    let mut c = Cam {
        x0: 10.0,
        y0: 10.0,
        size_x: fix2(span[0]),
        size_y: fix2(span[1]),
        height: fix2(span[2]),
        thick: (span[2] + 2.0).ceil(),
        keep: true,
        margin: true,
        rough: true,
        rough_tool: pick(&["endmill", "bullnose", "facemill"]),
        rough_down: 0.0,
        rough_over: 0.0,
        allow: 0.5,
        finish: true,
        finish_tool: pick(&["ball", "taper"]),
        finish_over: 0.0,
        dir: "x".into(),
        tol: 0.02,
        finish_down: 0.0,
        angle: 45.0,
        curved: false,
        flats: false,
        adaptive: false,
        slope_min: 0.0,
        slope_max: 90.0,
    };
    if let Some(Value::Object(sv)) = stored {
        let truth = |v: &Value| crate::gcode::truthy(Some(v));
        for (k, v) in sv {
            match k.as_str() {
                "x0" | "y0" | "allow" | "tol" | "angle" | "slopeMin" | "slopeMax" => c.put(k, js_number(Some(v))),
                "keep" => c.keep = truth(v),
                "margin" => c.margin = truth(v),
                "rough" => c.rough = truth(v),
                "finish" => c.finish = truth(v),
                "curved" => c.curved = truth(v),
                "flats" => c.flats = truth(v),
                "adaptive" => c.adaptive = truth(v),
                "dir" => c.dir = js_string(v),
                _ => {}
            }
        }
        for k in ["roughTool", "finishTool"] {
            if let Some(v) = sv.get(k).filter(|v| tool(tools, v).is_some()) {
                if k == "roughTool" {
                    c.rough_tool = v.clone();
                } else {
                    c.finish_tool = v.clone();
                }
            }
        }
    }
    // Relief: eigene Lage und Dicke, nur im Rechteck fräsen
    c.thick = p.thick;
    c.margin = false;
    if let Some(x) = p.x0 {
        c.x0 = x;
    }
    if let Some(y) = p.y0 {
        c.y0 = y;
    }
    tool_defaults(&mut c, tools, true);
    tool_defaults(&mut c, tools, false);
    c
}

/// Werte vom Werkzeug (tool_defaults)
pub fn tool_defaults(c: &mut Cam, tools: &[Value], rough: bool) {
    if rough {
        if let Some(r) = tool(tools, &c.rough_tool) {
            c.rough_down = fix2(or(num(r, "stepZ"), 1.0));
            c.rough_over = fix2(step_dia(r) * 0.4);
        }
    } else if let Some(f) = tool(tools, &c.finish_tool) {
        let k = if is_ball_tip(f) { 0.1 } else { 0.4 };
        c.finish_over = fix2(step_dia(f) * k);
        c.finish_down = fix2(or(num(f, "stepZ"), 1.0));
    }
}

/// Eingabe in ein Zahlenfeld (num in c3dh.rs): Some(Wert) = so übernommen; None = verworfen (das Feld zeigt den alten Wert)
pub fn cam_input(c: &mut Cam, k: &str, v: f64) -> bool {
    let min = match k {
        "x0" | "y0" => -1e6,
        "angle" => -360.0,
        "allow" | "slopeMin" | "slopeMax" => 0.0,
        _ => 0.001,
    };
    if !v.is_finite() || v < min || ((k == "slopeMin" || k == "slopeMax") && v > 90.0) {
        return false;
    }
    let old = c.val(k);
    c.put(k, v);
    // Seitenverhältnis halten
    if c.keep && (k == "sizeX" || k == "sizeY") {
        let f = v / old;
        if k == "sizeX" {
            c.size_y = fix2(c.size_y * f);
        } else {
            c.size_x = fix2(c.size_x * f);
        }
    }
    true
}

/// Gemerkte Werte für das nächste Mal: was die App beim nächsten Öffnen liest. Lage, Außenkante und Art bleiben wie
/// gespeichert (ein Relief ändert sie nicht, keep_saved in c3dh.rs)
pub fn cam_stored_text(c: &Cam, stored: Option<&Value>) -> String {
    let mut m = match stored {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    for (k, v) in [
        ("keep", json!(c.keep)),
        ("rough", json!(c.rough)),
        ("roughTool", c.rough_tool.clone()),
        ("roughDown", jv(c.rough_down)),
        ("roughOver", jv(c.rough_over)),
        ("allow", jv(c.allow)),
        ("finish", json!(c.finish)),
        ("finishTool", c.finish_tool.clone()),
        ("finishOver", jv(c.finish_over)),
        ("dir", json!(c.dir)),
        ("tol", jv(c.tol)),
        ("finishDown", jv(c.finish_down)),
        ("angle", jv(c.angle)),
        ("curved", json!(c.curved)),
        ("flats", json!(c.flats)),
        ("adaptive", json!(c.adaptive)),
        ("slopeMin", jv(c.slope_min)),
        ("slopeMax", jv(c.slope_max)),
    ] {
        m.insert(k.into(), v);
    }
    js_roundtrip(Value::Object(m)).to_string()
}

/// Warnungen (warnings + relief_warnings in c3dh.rs, flach). `loss` merkt die letzte Rechnung der Detail-Warnung
pub fn warnings(c: &Cam, tools: &[Value], field: &HeightField, loss: &mut Option<(String, f64, f64)>, tx: &Texts) -> Vec<String> {
    let mut w = vec![];
    if c.height > c.thick + 1e-6 {
        w.push(tx.t("c3d.warnThick"));
    }
    let mut used: Vec<&Value> = vec![];
    for (on, id) in [(c.rough, &c.rough_tool), (c.finish, &c.finish_tool)] {
        if on && crate::gcode::truthy(Some(id)) && !used.contains(&id) {
            used.push(id);
        }
    }
    for id in used {
        if let Some(t) = tool(tools, id) {
            let fl = num(t, "fluteLen");
            if fl > 0.0 && fl < c.height {
                let s = |k: &str| t.get(k).map(js_string).unwrap_or_else(|| "undefined".into());
                w.push(tx.tv("c3d.warnFlute", &[("name", s("name")), ("l", s("fluteLen")), ("h", js_num(c.height))]));
            }
        }
    }
    // Relief: ohne Schlichten Stufen, ohne Kugelfräser Stufen, zu grober Kugelfräser
    let ft = if c.finish { tool(tools, &c.finish_tool) } else { None };
    let Some(ft) = ft else {
        w.push(tx.t("rlf.warnNoFinish"));
        return w;
    };
    let name = ft.get("name").map(js_string).unwrap_or_else(|| "undefined".into());
    if !is_ball_tip(ft) {
        w.push(tx.tv("rlf.warnNotBall", &[("name", name)]));
        return w;
    }
    let d_tip = if ty(ft) == "taper" { step_dia(ft) } else { cut_diameter(ft) };
    let key = [d_tip, c.size_x, c.size_y, c.height].map(js_num).join("|");
    if loss.as_ref().map(|l| &l.0) != Some(&key) {
        let r = relief::detail_loss(field, c.size_x, c.size_y, c.height, d_tip / 2.0);
        *loss = Some((key, r.share, r.worst));
    }
    let (share, worst) = loss.as_ref().map_or((0.0, 0.0), |l| (l.1, l.2));
    if share >= COARSE_SHARE {
        w.push(tx.tv("rlf.warnCoarse", &[("name", name), ("d", js_num(d_tip)), ("p", js_num(js_round(share * 100.0))), ("w", to_fixed(worst, 1))]));
    }
    w
}

/// Prüfung vor dem Rechnen (compute in c3dh.rs, flach): Some(Text) = nicht rechnen
pub fn refuse(c: &Cam, tools: &[Value], tx: &Texts) -> Option<String> {
    if tools.is_empty() {
        return Some(tx.t("c3d.noTools"));
    }
    let on = |o: bool, id: &Value| o && tool(tools, id).is_some();
    let (rough, finish) = (on(c.rough, &c.rough_tool), on(c.finish, &c.finish_tool));
    if !rough && !finish {
        return Some(tx.t("c3d.noOp"));
    }
    if finish && c.dir == "z" && !rough {
        return Some(tx.t("c3d.zRough"));
    }
    if finish && (c.slope_min > 0.0 || c.slope_max < 90.0) && c.slope_min >= c.slope_max {
        return Some(tx.t("c3d.slopeBad"));
    }
    None
}

/// Der Auftrag an den Rechenkern, wie computePaths3d ihn schickt (job() in c3dh.rs, op() in cam3d.ts)
pub fn cam_job(c: &Cam, tools: &[Value]) -> Value {
    let op = |rough: bool| -> Value {
        let (on, id, down, over, allow) =
            if rough { (c.rough, &c.rough_tool, c.rough_down, c.rough_over, 0f64.max(c.allow)) } else { (c.finish, &c.finish_tool, c.finish_down, c.finish_over, 0.0) };
        let Some(t) = tool(tools, id).filter(|_| on) else { return Value::Null };
        let mut m = cutter_shape(t);
        m.insert("stepDown".into(), jv(down));
        m.insert("stepOver".into(), jv(over));
        m.insert("allowance".into(), jv(allow));
        m.insert("dir".into(), json!(c.dir));
        m.insert("tolerance".into(), jv(c.tol));
        if rough {
            if c.flats {
                m.insert("flats".into(), json!(true));
            }
            if c.adaptive {
                m.insert("adaptive".into(), json!(true));
            }
        } else {
            if c.slope_min > 0.0 || c.slope_max < 90.0 {
                m.insert("slopeMin".into(), jv(c.slope_min));
                m.insert("slopeMax".into(), jv(c.slope_max));
            }
            if c.curved {
                m.insert("curved".into(), json!(true));
            }
            if c.dir == "angle" {
                m.insert("angle".into(), jv(c.angle));
            }
        }
        Value::Object(m)
    };
    let place = json!({ "x0": jv(c.x0), "y0": jv(c.y0), "sizeX": jv(c.size_x), "sizeY": jv(c.size_y), "height": jv(c.height) });
    js_roundtrip(json!({ "place": place, "margin": c.margin, "rough": op(true), "finish": op(false), "stockTop": 0, "floor": null, "bounds": null }))
}

/// Das Netz wie über die Brücke (meshToStl → parse_stl)
pub fn model(pos: &[f32]) -> Result<Vec<cam3d::Tri>, String> {
    let n = pos.len() / 9;
    let mut b = vec![0u8; 84 + n * 50];
    b[80..84].copy_from_slice(&(n as u32).to_le_bytes());
    for i in 0..n {
        let o = 84 + i * 50 + 12;
        for k in 0..9 {
            b[o + k * 4..o + k * 4 + 4].copy_from_slice(&pos[i * 9 + k].to_le_bytes());
        }
    }
    cam3d::parse_stl(&b)
}

/// Bahnen wie nach der Brücke (encode → decodePaths3d): Punkte und `top` als f32
pub fn to_gcode_paths(p: &[cam3d::Path]) -> Vec<gcode3d::Path> {
    p.iter()
        .map(|q| gcode3d::Path { kind: q.kind, layer: q.layer, top: q.top as f32 as f64, a: f64::NAN, pts: q.pts.iter().flatten().map(|v| *v as f32).collect() })
        .collect()
}

/// Wie der G-Code entsteht: Werkzeug-Tabelle und fremde Steuerung (withPost, nur beim Speichern), Drehrichtung, eigene
/// Zeilen und Umrichter über M8 (gespeicherte Texte), Texte
pub struct GcCtx<'a> {
    pub table: bool,
    pub foreign: bool,
    pub spindle: &'a str,
    pub own: Option<&'a str>,
    pub mill_spindle: Option<&'a str>,
    /// Anfang der Wechsel-Zeile je Werkzeugnummer (toolChangeGcode)
    pub change: &'a dyn Fn(usize, bool, bool) -> String,
}

const GC3D_TEXTS: [&str; 20] = [
    "c3d.gcHead", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.toolList", "gc.toolListItem", "gc.spindleOff", "gc.toolLoad", "gc.toolChange", "gc.tool",
    "gc.spindleOn", "gc.spinUp", "gc.feed", "c3d.gcRough", "c3d.gcFinish", "c3d.gcEngrave", "c3d.gcLayer", "r3d.gcSide", "gc.park", "gc.end",
];

/// Zusätze beim 3D-Fräsen eines Modells (modelcam.rs): Gravieren auf der Fläche (Werkzeug-Kennung, Tiefe, Zustellung)
/// und die Art der Drehachse für den G-Code ("" = flach, "wrap" = rundum, "index" = mehrere Seiten)
#[derive(Default, Clone)]
pub struct Extra {
    pub engrave: Option<(Value, f64, f64)>,
    pub rotary: &'static str,
}

/// Werkzeug und Werte einer Arbeit für den G-Code (op in packGcode3d). Err = ein Wert, den JSON nicht tragen kann
fn gc_op_of(tools: &[Value], on: bool, id: &Value, down: f64, allow: f64, g: &GcCtx) -> Result<Option<gcode3d::Op>, ()> {
    let Some((i, t)) = tools.iter().enumerate().find(|(_, x)| x.get("id").unwrap_or(&Value::Null) == id).filter(|_| on) else { return Ok(None) };
    let f = |k: &str| t.get(k).and_then(Value::as_f64);
    let opt = |k: &str| match t.get(k) {
        None | Some(Value::Null) => Ok(f64::NAN),
        Some(Value::Number(n)) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        _ => Err(()),
    };
    let diameter = f("diameter").ok_or(())?;
    if !allow.is_finite() || !down.is_finite() {
        return Err(());
    }
    let name = jobtext::ascii(&t.get("name").map(js_string).unwrap_or_else(|| "undefined".into()));
    Ok(Some(gcode3d::Op {
        tool: gcode3d::Tool {
            name,
            diameter,
            feedrate: opt("feedrate")?,
            plunge_feed: opt("plungeFeed")?,
            rpm: opt("rpm")?,
            ramp_angle: opt("rampAngle")?,
            change: (g.change)(i + 1, g.table, g.foreign),
        },
        allowance: allow,
        step_down: down,
    }))
}
fn gc_op(c: &Cam, tools: &[Value], rough: bool, g: &GcCtx) -> Result<Option<gcode3d::Op>, ()> {
    if rough {
        gc_op_of(tools, c.rough, &c.rough_tool, c.rough_down, 0f64.max(c.allow), g)
    } else {
        gc_op_of(tools, c.finish, &c.finish_tool, c.finish_down, 0.0, g)
    }
}
fn gc_engrave(tools: &[Value], ex: &Extra, g: &GcCtx) -> Result<Option<gcode3d::Op>, ()> {
    match &ex.engrave {
        Some((id, depth, down)) => gc_op_of(tools, true, id, *down, *depth, g),
        None => Ok(None),
    }
}

fn gc_job(c: &Cam, tools: &[Value], name: &str, g: &GcCtx, tx: &Texts, ex: &Extra) -> Result<gcode3d::Job, ()> {
    let texts: HashMap<String, String> = GC3D_TEXTS.iter().map(|k| (k.to_string(), jobtext::ascii(&tx.raw(k)))).collect();
    Ok(gcode3d::Job {
        name: jobtext::ascii(name),
        rough: gc_op(c, tools, true, g)?,
        finish: gc_op(c, tools, false, g)?,
        engrave: gc_engrave(tools, ex, g)?,
        texts,
        spindle: g.spindle.to_string(),
        tool_table: g.table,
        default_plunge: crate::photocalc::DEFAULT_PLUNGE,
        rotary: ex.rotary.to_string(),
    })
}

/// Das Programm (gcode3d in cam3d.ts): G-Code aus Rust, dann eigene Zeilen und Umrichter über M8. Err = keine Antwort
pub fn gcode(paths: &[gcode3d::Path], c: &Cam, tools: &[Value], name: &str, g: &GcCtx, tx: &Texts) -> Result<String, String> {
    gcode_ex(paths, c, tools, name, g, tx, &Extra::default())
}

/// wie `gcode`, mit Gravieren und Drehachse (gcode3d(paths, job, { rotary }))
pub fn gcode_ex(paths: &[gcode3d::Path], c: &Cam, tools: &[Value], name: &str, g: &GcCtx, tx: &Texts, ex: &Extra) -> Result<String, String> {
    let job = gc_job(c, tools, name, g, tx, ex).map_err(|_| "cam3d_gcode: no answer from Rust (WebAssembly)".to_string())?;
    let text = gcode3d::gcode(paths, &job);
    // withOwnLines(…, "mill", notes, millSpindle): eigene Zeilen nur, wenn sie brauchbar sind
    let notes = [format!("({})", jobtext::ascii(&tx.raw("gc.own"))), format!("({})", jobtext::ascii(&tx.raw("gc.ownEnd")))];
    let own = g.own.filter(|r| !r.is_empty()).and_then(|raw| match gcodelines::stored(raw, "mill") {
        Ok(Some(mut o)) => {
            o.notes = notes.to_vec();
            Some(o)
        }
        _ => None,
    });
    let spindle = g.mill_spindle.filter(|r| !r.is_empty()).map(|raw| json!({ "raw": raw, "on": tx.raw("gc.vfdOn"), "off": tx.raw("gc.vfdOff"), "spinUp": tx.raw("gc.spinUp") }));
    if own.is_none() && spindle.is_none() {
        return Ok(text);
    }
    let steps = js_roundtrip(json!({ "own": own.map(|o| json!(o)).unwrap_or(Value::Null), "spindle": spindle.unwrap_or(Value::Null) }));
    match serde_json::from_value::<gcodefinish::Steps>(steps) {
        Ok(s) => Ok(gcodefinish::finish(text.clone(), &s).get("gcode").and_then(Value::as_str).map(String::from).unwrap_or(text)),
        Err(_) => Ok(text),
    }
}

/// Länge je Art und grobe Laufzeit (stats3d); ohne brauchbare Werte alles 0
pub fn stats(paths: &[gcode3d::Path], c: &Cam, tools: &[Value]) -> [f64; 3] {
    stats_ex(paths, c, tools, &Extra::default())
}
pub fn stats_ex(paths: &[gcode3d::Path], c: &Cam, tools: &[Value], ex: &Extra) -> [f64; 3] {
    let none = |_: usize, _: bool, _: bool| String::new();
    let g = GcCtx { table: false, foreign: false, spindle: "M3", own: None, mill_spindle: None, change: &none };
    match (gc_op(c, tools, true, &g), gc_op(c, tools, false, &g), gc_engrave(tools, ex, &g)) {
        (Ok(r), Ok(f), Ok(e)) => {
            let feed = |o: &Option<gcode3d::Op>| o.as_ref().map_or(f64::NAN, |o| o.tool.feedrate);
            gcode3d::stats(paths, feed(&r), feed(&f), feed(&e))
        }
        _ => [0.0; 3],
    }
}

/// Zeile nach dem Rechnen (c3d.result)
pub fn result_text(n: usize, s: [f64; 3], tx: &Texts) -> String {
    tx.tv("c3d.result", &[("n", n.to_string()), ("r", to_fixed(s[0], 1)), ("f", to_fixed(s[1], 1)), ("min", js_num(1f64.max(js_round(s[2]))))])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools() -> Vec<Value> {
        vec![
            json!({ "id": "e6", "name": "Flat 6", "type": "endmill", "diameter": 6, "stepZ": 2, "feedrate": 1500, "rpm": 16000, "plungeFeed": 400, "rampAngle": 3 }),
            json!({ "id": "b3", "name": "Ball 3", "type": "ball", "diameter": 3, "stepZ": 1, "feedrate": 1200, "rpm": 18000, "fluteLen": 2 }),
        ]
    }

    #[test]
    fn relief_values_load_like_the_window() {
        let st = json!({ "w": 80, "depth": "3", "detail": "huge", "vProfile": "dome", "fadeTo": "x", "invert": true });
        let o = ReliefOpts::load(Some(&st));
        assert_eq!((o.n("w"), o.n("depth"), o.s("detail"), o.s("vProfile"), o.s("fadeTo"), o.b("invert")), (80.0, 5.0, "mid".into(), "dome".into(), "top".into(), true));
        assert!(o.text().starts_with(r#"{"w":80,"h":100,"keep":true,"depth":5,"#), "{}", o.text());
    }

    #[test]
    fn image_relief_goes_to_the_3d_window() {
        let (w, h) = (30usize, 20usize);
        let gray: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 / (w - 1) as f32).collect();
        let small = relief::resample_gray(&gray, w, h, w, h);
        let src = Src::Image { gray, w, h, small, pw: w, ph: h };
        let mut o = ReliefOpts::load(None);
        start(&mut o, &src);
        assert_eq!((o.n("w"), o.n("h")), (100.0, 66.67));
        let (changed, other) = input(&mut o, &src, "w", 60.0);
        assert!(changed && other == Some("h") && o.n("h") == 40.0);
        o.set("detail", json!("low"));
        let p = preset(&o, &src).unwrap();
        assert_eq!((p.x0, p.thick), (None, 7.99));
        let ts = tools();
        let c = cam_defaults(&p.pos, &ts, None, &p);
        assert_eq!((c.size_x, c.size_y, c.height, c.thick, c.margin), (60.0, 40.0, 4.99, 7.99, false));
        assert_eq!((c.rough_tool.clone(), c.rough_down, c.rough_over, c.finish_tool.clone(), c.finish_over, c.finish_down), (json!("e6"), 2.0, 2.4, json!("b3"), 0.3, 1.0));
        let job = cam_job(&c, &ts);
        assert_eq!(job["rough"], json!({ "ball": false, "diameter": 6, "taperAngle": 0, "tipDia": 0, "stepDown": 2, "stepOver": 2.4, "allowance": 0.5, "dir": "x", "tolerance": 0.02 }));
        let tx = Texts::new("en");
        let mut loss = None;
        let w = warnings(&c, &ts, &p.field, &mut loss, &tx);
        assert_eq!(w, vec![tx.tv("c3d.warnFlute", &[("name", "Ball 3".into()), ("l", "2".into()), ("h", "4.99".into())])]);
        assert!(refuse(&c, &ts, &tx).is_none());
    }

    #[test]
    fn three_d_program_of_a_small_relief() {
        let (w, h) = (12usize, 8usize);
        let gray: Vec<f32> = (0..w * h).map(|i| if (i % w) > 3 && (i % w) < 8 && i / w > 2 && i / w < 6 { 1.0 } else { 0.0 }).collect();
        let small = gray.clone();
        let src = Src::Image { gray, w, h, small, pw: w, ph: h };
        let mut o = ReliefOpts::load(None);
        o.set("w", json!(24));
        o.set("h", json!(16));
        o.set("depth", json!(2));
        o.set("smooth", json!(0));
        o.set("detail", json!("low"));
        let p = preset(&o, &src).unwrap();
        let ts = tools();
        let mut c = cam_defaults(&p.pos, &ts, None, &p);
        c.rough_down = 1.0;
        c.finish_over = 1.0;
        let job: cam3d::Job = serde_json::from_value(cam_job(&c, &ts)).unwrap();
        let tris = model(&p.pos).unwrap();
        let paths = cam3d::compute(&tris, &job, &std::sync::atomic::AtomicBool::new(false), &|_, _| {}).unwrap();
        assert!(paths.iter().any(|q| q.kind == 0) && paths.iter().any(|q| q.kind == 1));
        let gp = to_gcode_paths(&paths);
        let tx = Texts::new("en");
        let ch = |n: usize, table: bool, _: bool| if table { format!("M6 T{n} ") } else { "M0 ".into() };
        let g = GcCtx { table: false, foreign: false, spindle: "M3", own: None, mill_spindle: None, change: &ch };
        let text = gcode(&gp, &c, &ts, "Bild.png", &g, &tx).unwrap();
        assert!(text.starts_with("(3D milling: Bild.png)\nG21"), "{}", &text[..60]);
        assert!(text.contains("\nM0 "), "tool change between roughing and finishing");
        // Z nie unter der Modell-Unterkante
        for l in text.lines() {
            if let Some(z) = l.split_whitespace().find_map(|w| w.strip_prefix('Z')).and_then(|z| z.parse::<f64>().ok()) {
                assert!(z >= -c.height - 1e-6, "{l}");
            }
        }
        let s = stats(&gp, &c, &ts);
        assert!(s[0] > 0.0 && s[1] > 0.0 && s[2] > 0.0);
        let own = r#"{"mill":{"start":"M7","end":"M9"}}"#;
        let g2 = GcCtx { own: Some(own), ..g };
        let t2 = gcode(&gp, &c, &ts, "Bild.png", &g2, &tx).unwrap();
        assert!(t2.contains("\nM7\n") && t2.contains("\nM9\n"), "own lines");
    }
}

/// ZWILLINGE: Relief und Foto mit dem V-Stichel gegen die App (tests/fixtures/relief-photo-twins.json, geschrieben von
/// native/tests/relief-photo-fixtures.ts mit dem Code der App)
#[cfg(test)]
mod twins {
    use super::*;
    use crate::gcode::{posted_text, ActivePost, Job};
    use crate::photocalc as pc;
    use crate::project::Project;
    use crate::settings::Settings;

    fn cases() -> Vec<Value> {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/relief-photo-twins.json")).expect("node native/tests/relief-photo-fixtures.ts");
        serde_json::from_str(&text).unwrap()
    }
    fn settings(c: &Value) -> Settings {
        Settings::from_map(c["settings"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect())
    }
    fn nums(v: &Value) -> Vec<f64> {
        v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
    }
    fn strings(v: &Value) -> Vec<String> {
        v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
    }
    fn first_diff(a: &str, b: &str) -> String {
        let at = a.lines().zip(b.lines()).position(|(x, y)| x != y).unwrap_or(a.lines().count().min(b.lines().count()));
        format!("line {} (native {:?}, app {:?}; {} / {} lines)", at + 1, a.lines().nth(at), b.lines().nth(at), a.lines().count(), b.lines().count())
    }
    fn cam_of(v: &Value) -> Cam {
        let n = |k: &str| v[k].as_f64().unwrap();
        let b = |k: &str| v[k].as_bool().unwrap();
        Cam {
            x0: n("x0"),
            y0: n("y0"),
            size_x: n("sizeX"),
            size_y: n("sizeY"),
            height: n("height"),
            thick: n("thick"),
            keep: b("keep"),
            margin: b("margin"),
            rough: b("rough"),
            rough_tool: v["roughTool"].clone(),
            rough_down: n("roughDown"),
            rough_over: n("roughOver"),
            allow: n("allow"),
            finish: b("finish"),
            finish_tool: v["finishTool"].clone(),
            finish_over: n("finishOver"),
            dir: v["dir"].as_str().unwrap().into(),
            tol: n("tol"),
            finish_down: n("finishDown"),
            angle: n("angle"),
            curved: b("curved"),
            flats: b("flats"),
            adaptive: b("adaptive"),
            slope_min: n("slopeMin"),
            slope_max: n("slopeMax"),
        }
    }
    fn summary(f: &HeightField, x0: f64, y0: f64, flat: bool) -> Value {
        let mut s = serde_json::to_value(relief::summary(f, x0, y0, flat)).unwrap();
        s["range"] = json!(relief::field_range(f));
        js_roundtrip(s)
    }
    /// gespeicherte Datei wie die App: withPost (Tabelle, fremde Steuerung), dann postedText
    fn file_of(st: &Settings, tx: &Texts, neutral: impl Fn(bool, bool) -> String) -> (Option<String>, Vec<String>, Vec<String>, ActivePost) {
        let post = ActivePost::of(st, true);
        let text = neutral(post.rewrite() && post.tool_table, post.rewrite());
        let mut log = vec![];
        let file = posted_text(&text, &post, tx, &mut log);
        let exts = post.extensions();
        (file, log, exts, post)
    }

    #[test]
    fn same_relief_and_photo_programs_as_the_app() {
        let all = cases();
        assert!(all.len() >= 12, "{} cases", all.len());
        let mut bad: Vec<String> = vec![];
        for c in &all {
            let name = c["name"].as_str().unwrap();
            let st = settings(c);
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let project = Project::empty();
            let job = Job { project: &project, settings: &st, tx: &tx, grbl: None };
            let tools = job.tools_now();
            if js_roundtrip(json!(tools)) != c["tools"] {
                bad.push(format!("{name}: tools differ"));
                continue;
            }
            let spindle = if st.get("cnc_craft_spindle_invert").as_deref() == Some("1") { "M4" } else { "M3" };
            if c["kind"] == "photo" {
                let v = &c["o"];
                let n = |k: &str| v[k].as_f64().unwrap();
                let o = pc::Opts {
                    tool_id: v["toolId"].clone(),
                    x0: n("x0"),
                    y0: n("y0"),
                    w: n("w"),
                    h: n("h"),
                    spacing: n("spacing"),
                    max_depth: n("maxDepth"),
                    step_down: n("stepDown"),
                    lines: n("lines"),
                    contrast: n("contrast"),
                    gamma: n("gamma"),
                    invert: v["invert"].as_bool().unwrap(),
                };
                let usable = pc::usable_tools(&tools);
                let tool = pc::tool_of(&usable, &o.tool_id).unwrap().clone();
                let gray: Vec<f32> = nums(&c["gray"]).iter().map(|x| *x as f32).collect();
                let (gw, gh) = (c["gw"].as_u64().unwrap() as usize, c["gh"].as_u64().unwrap() as usize);
                let (g, nx, ny) = pc::prepare(&gray, gw, gh, &o);
                // Prüfsumme über die f32-Bits (FNV-1a wie f32Hash in reliefRust.ts)
                if (nx, ny) != (c["nx"].as_u64().unwrap() as usize, c["ny"].as_u64().unwrap() as usize) || relief::f32_hash(&g) != c["g"].as_u64().unwrap() {
                    bad.push(format!("{name}: picture on the grid differs"));
                    continue;
                }
                let p = pc::params(&o, &tool);
                let r = pc::run(&g, nx, ny, &p, &tool).unwrap();
                let got = json!([r.segs.len(), r.deepest, r.clipped, r.lines_n, r.cut, r.air, r.width]);
                let want = json!([c["segs"], c["deepest"], c["clipped"], c["lines"], c["cut"], c["air"], c["width"]]);
                if js_roundtrip(got.clone()) != want {
                    bad.push(format!("{name}: plan differs {got} / app {want}"));
                }
                let text = pc::gcode(&r, &p, &tool, spindle, &tx).unwrap();
                if text != c["gcode"].as_str().unwrap() {
                    bad.push(format!("{name}: G-code differs at {}", first_diff(&text, c["gcode"].as_str().unwrap())));
                }
                let (file, log, exts, post) = file_of(&st, &tx, |_, _| text.clone());
                if (file.as_deref(), &log, &exts, post.file_name(&format!("{}-v.gcode", crate::reliefwin::strip_ext(name))))
                    != (c["file"].as_str(), &strings(&c["fileLog"]), &strings(&c["exts"]), c["fileName"].as_str().unwrap().to_string())
                {
                    bad.push(format!("{name}: file differs at {}, log {log:?} / app {}", first_diff(file.as_deref().unwrap_or(""), c["file"].as_str().unwrap_or("")), c["fileLog"]));
                }
                continue;
            }
            // ---- Relief: kleines und volles Raster, Materialdicke, Lage
            let o = ReliefOpts::load(Some(&c["o"]));
            let src = if let Some(im) = c.get("image") {
                let (w, h) = (im["gw"].as_u64().unwrap() as usize, im["gh"].as_u64().unwrap() as usize);
                let gray: Vec<f32> = nums(&im["gray"]).iter().map(|x| (*x as f32 as f64 / 255.0) as f32).collect();
                let k = 1f64.min(480.0 / w.max(h) as f64);
                let pw = 2f64.max(js_round(w as f64 * k)) as usize;
                let ph = 2f64.max(js_round(h as f64 * k)) as usize;
                let small = relief::resample_gray(&gray, w, h, pw, ph);
                Src::Image { gray, w, h, small, pw, ph }
            } else {
                let loops: Vec<Vec<VPt>> = serde_json::from_value(c["loops"].clone()).unwrap();
                let b = loop_bounds(&loops);
                Src::Vector { loops, b }
            };
            let pr = build(&o, &src, PREVIEW_CELLS, true).unwrap();
            if summary(&pr.field, pr.x0, pr.y0, pr.flat) != c["preview"] {
                bad.push(format!("{name}: preview differs"));
            }
            let p = preset(&o, &src).unwrap();
            let fb = build(&o, &src, o.cells(), false).unwrap();
            if summary(&p.field, fb.x0, fb.y0, fb.flat) != c["full"] || relief::f32_hash(&p.pos) != c["full"]["pos"].as_u64().unwrap() {
                bad.push(format!("{name}: relief differs"));
            }
            let vec = c.get("loops").is_some();
            if js_roundtrip(json!([p.thick, p.x0, p.y0])) != js_roundtrip(json!([c["thick"], if vec { c["x0"].clone() } else { Value::Null }, if vec { c["y0"].clone() } else { Value::Null }])) {
                bad.push(format!("{name}: thickness/position {} {:?} {:?} / app {} {} {}", p.thick, p.x0, p.y0, c["thick"], c["x0"], c["y0"]));
            }
            // ---- 3D: Auftrag an den Rechenkern, Programm, Längen, Datei
            let cam = cam_of(&c["cam"]);
            if cam_job(&cam, &tools) != c["camJob"] {
                bad.push(format!("{name}: job for cam3d differs: {} / app {}", cam_job(&cam, &tools), c["camJob"]));
            }
            if serde_json::from_value::<cam3d::Job>(cam_job(&cam, &tools)).is_err() {
                bad.push(format!("{name}: cam3d does not read the job"));
            }
            let paths: Vec<gcode3d::Path> = c["paths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| gcode3d::Path {
                    kind: q["kind"].as_u64().unwrap() as u32,
                    layer: q["layer"].as_u64().unwrap() as u32,
                    top: q["top"].as_f64().unwrap(),
                    a: f64::NAN,
                    pts: nums(&q["pts"]).iter().map(|x| *x as f32).collect(),
                })
                .collect();
            let file_name = c["pic"].as_str().unwrap();
            let own = st.get("cnc_craft_gcode_lines");
            let mill = st.get("cnc_craft_mill_spindle");
            let change = |n: usize, t: bool, f: bool| job.tool_change(n, t, f);
            let text_of = |table: bool, foreign: bool| {
                let g = GcCtx { table, foreign, spindle, own: own.as_deref(), mill_spindle: mill.as_deref(), change: &change };
                gcode(&paths, &cam, &tools, file_name, &g, &tx).unwrap()
            };
            let text = text_of(false, false);
            if text != c["gcode"].as_str().unwrap() {
                bad.push(format!("{name}: G-code differs at {}", first_diff(&text, c["gcode"].as_str().unwrap())));
            }
            let s = stats(&paths, &cam, &tools);
            if js_roundtrip(json!(s)) != json!([c["stats"]["rough"], c["stats"]["finish"], c["stats"]["minutes"]]) {
                bad.push(format!("{name}: stats {s:?} / app {}", c["stats"]));
            }
            let (file, log, exts, post) = file_of(&st, &tx, text_of);
            if (file.as_deref(), &log, &exts, post.file_name(&format!("{}-3d.gcode", crate::reliefwin::strip_ext(file_name))))
                != (c["file"].as_str(), &strings(&c["fileLog"]), &strings(&c["exts"]), c["fileName"].as_str().unwrap().to_string())
            {
                bad.push(format!("{name}: file differs at {}, log {log:?} / app {}", first_diff(file.as_deref().unwrap_or(""), c["file"].as_str().unwrap_or("")), c["fileLog"]));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
