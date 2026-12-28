//! FOTO MIT DEM V-STICHEL – die Rechnung des Fensters ohne Oberfläche, Schritt für Schritt wie in der App:
//! - Werte, Vorgaben und Merken wie `src-ui/photow.rs` (open, keep, on_input, on_select)
//! - Bild aufbereiten wie `compute` dort: Raster der Linien (resample_gray aus relief.rs), dann Dunkelheit, Umkehren,
//!   Kontrast und Gamma
//! - Bahnen und G-Code-Zeilen rechnet `photovcarve.rs` der App (unverändert eingebunden), das ganze Programm schreibt
//!   `wrap` aus `core/src/facing.rs` wie `photoGcode` in `src/ui/photoVcarveDialog.ts` (gc_wrap)
//! - Hinweise und Warnungen wie `shown` in photow.rs
//! Zwillings-Test gegen die App: `tests/fixtures/relief-photo-twins.json` (native/tests/relief-photo-fixtures.ts).
use crate::gcode::js_roundtrip;
use crate::jobtext::{self, js_number};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::photovcarve::{self, PhotoOpts, PhotoPt};
use crate::texts::Texts;
use crate::{facing, relief};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const KEY: &str = "cnc_craft_photo_vcarve";
/// wie cam.ts
pub const SAFE_Z: f64 = 5.0;
/// mehr Punkte als das werden nicht gerechnet (wie photoVcarve.ts)
pub const MAX_POINTS: f64 = 3_000_000.0;
/// wie DEFAULT_PLUNGE in toolLibrary.ts
pub const DEFAULT_PLUNGE: f64 = 300.0;
/// Texte des Programms (WRAP_TEXTS in gcWrap.ts) – dazu die Überschrift pvc.gcHead
pub const WRAP_TEXTS: [&str; 9] = ["gc.tool", "gc.unitMm", "gc.absolute", "gc.safeZ", "gc.spindleOn", "gc.spinUp", "gc.spindleOff", "gc.park", "gc.end"];

/// Zahlenfelder: Kennung, Grenzen (FIELDS in photow.rs)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum K {
    W,
    H,
    X0,
    Y0,
    Spacing,
    MaxDepth,
    StepDown,
    Contrast,
    Gamma,
}
pub const FIELDS: [(K, &str, &str, f64, f64, f64); 9] = [
    (K::W, "c3d.sizeX", "", 1.0, 5000.0, 0.1),
    (K::H, "c3d.sizeY", "", 1.0, 5000.0, 0.1),
    (K::X0, "c3d.posX", "", -5000.0, 5000.0, 0.1),
    (K::Y0, "c3d.posY", "", -5000.0, 5000.0, 0.1),
    (K::Spacing, "pvc.spacing", "pvc.spacingTip", 0.1, 10.0, 0.05),
    (K::MaxDepth, "pvc.maxDepth", "pvc.maxDepthTip", 0.05, 20.0, 0.1),
    (K::StepDown, "c3d.stepDown", "", 0.05, 20.0, 0.1),
    (K::Contrast, "rlf.contrast", "", 0.2, 5.0, 0.1),
    (K::Gamma, "rlf.gamma", "pvc.gammaTip", 0.2, 5.0, 0.1),
];
/// Richtungen der Linien
pub const LINES: [f64; 4] = [0.0, 45.0, 90.0, 135.0];

/// Werte des Fensters
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub tool_id: Value,
    pub x0: f64,
    pub y0: f64,
    pub w: f64,
    pub h: f64,
    pub spacing: f64,
    pub max_depth: f64,
    pub step_down: f64,
    pub lines: f64,
    pub contrast: f64,
    pub gamma: f64,
    pub invert: bool,
}

impl Opts {
    pub fn val(&self, k: K) -> f64 {
        match k {
            K::W => self.w,
            K::H => self.h,
            K::X0 => self.x0,
            K::Y0 => self.y0,
            K::Spacing => self.spacing,
            K::MaxDepth => self.max_depth,
            K::StepDown => self.step_down,
            K::Contrast => self.contrast,
            K::Gamma => self.gamma,
        }
    }
    fn put(&mut self, k: K, v: f64) {
        match k {
            K::W => self.w = v,
            K::H => self.h = v,
            K::X0 => self.x0 = v,
            K::Y0 => self.y0 = v,
            K::Spacing => self.spacing = v,
            K::MaxDepth => self.max_depth = v,
            K::StepDown => self.step_down = v,
            K::Contrast => self.contrast = v,
            K::Gamma => self.gamma = v,
        }
    }
}

/// `+(v).toFixed(2)`
pub fn fix2(v: f64) -> f64 {
    to_fixed(v, 2).parse().unwrap_or(f64::NAN)
}
fn num(t: &Value, k: &str) -> f64 {
    js_number(t.get(k))
}
fn s(t: &Value, k: &str) -> String {
    t.get(k).map(jobtext::js_string).unwrap_or_else(|| "undefined".into())
}
/// `v || alt`
fn or(v: f64, alt: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        alt
    } else {
        v
    }
}

/// V-Stichel und Fasen-Fräser mit Winkel (open in photow.rs)
pub fn usable_tools(tools: &[Value]) -> Vec<Value> {
    tools.iter().filter(|x| matches!(x.get("type").and_then(Value::as_str), Some("vbit" | "chamfer")) && num(x, "angle") > 0.0).cloned().collect()
}

pub fn tool_of<'a>(tools: &'a [Value], id: &Value) -> Option<&'a Value> {
    tools.iter().find(|x| x.get("id").unwrap_or(&Value::Null) == id).or_else(|| first(tools))
}
fn first(tools: &[Value]) -> Option<&Value> {
    tools.iter().find(|x| x.get("type").and_then(Value::as_str) == Some("vbit")).or(tools.first())
}
/// Zustellung des Werkzeugs: max(0,05; +(stepZ || 1).toFixed(2))
pub fn step_of(tool: &Value) -> f64 {
    0.05f64.max(fix2(or(num(tool, "stepZ"), 1.0)))
}

/// Startwerte (open in photow.rs): Vorgaben, darüber die gemerkten Werte (nur passende Arten, keine unendlichen Zahlen),
/// Höhe nach dem Seitenverhältnis des Fotos, Zustellung vom Werkzeug
pub fn defaults(tools: &[Value], bed_w: f64, stored: Option<&Value>, gw: f64, gh: f64) -> Opts {
    let first = first(tools).cloned().unwrap_or(Value::Null);
    let mut o = Opts {
        tool_id: first.get("id").cloned().unwrap_or(Value::Null),
        x0: 10.0,
        y0: 10.0,
        w: 150f64.min(20f64.max(bed_w - 20.0)),
        h: 0.0,
        spacing: 0.8,
        max_depth: 1.0,
        step_down: 0.0,
        lines: 45.0,
        contrast: 1.0,
        gamma: 1.0,
        invert: false,
    };
    if let Some(sv) = stored {
        let n = |k: &str| sv.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        o.w = n("w").unwrap_or(o.w);
        o.spacing = n("spacing").unwrap_or(o.spacing);
        o.max_depth = n("maxDepth").unwrap_or(o.max_depth);
        o.lines = n("lines").unwrap_or(o.lines);
        o.contrast = n("contrast").unwrap_or(o.contrast);
        o.gamma = n("gamma").unwrap_or(o.gamma);
        if let Some(v) = sv.get("invert").and_then(Value::as_bool) {
            o.invert = v;
        }
        let tid = sv.get("toolId").cloned().unwrap_or(Value::Null);
        if tools.iter().any(|x| x.get("id").unwrap_or(&Value::Null) == &tid) {
            o.tool_id = tid;
        }
    }
    o.h = fix2(o.w * gh / gw);
    o.step_down = tool_of(tools, &o.tool_id).map_or(0.05, step_of);
    o
}

/// Werte merken (keep in photow.rs): Text für localStorage
pub fn stored_text(o: &Opts) -> String {
    let v = json!({ "toolId": o.tool_id, "w": o.w, "spacing": o.spacing, "maxDepth": o.max_depth, "lines": o.lines,
        "contrast": o.contrast, "gamma": o.gamma, "invert": o.invert });
    js_roundtrip(v).to_string()
}

/// Eingabe in ein Zahlenfeld (on_input): außerhalb der Grenzen oder keine Zahl = nichts; Breite/Höhe halten das
/// Seitenverhältnis des Fotos. true = geändert
pub fn input(o: &mut Opts, k: K, v: f64, gw: f64, gh: f64) -> bool {
    let Some(&(_, _, _, lo, hi, _)) = FIELDS.iter().find(|f| f.0 == k) else { return false };
    if !v.is_finite() || v < lo || v > hi {
        return false;
    }
    o.put(k, v);
    if k == K::W {
        o.h = fix2(v * gh / gw);
    }
    if k == K::H {
        o.w = fix2(v * gw / gh);
    }
    true
}

/// anderes Werkzeug (on_select): Zustellung vom Werkzeug
pub fn pick_tool(o: &mut Opts, tools: &[Value], id: Value) {
    o.tool_id = id;
    o.step_down = tool_of(tools, &o.tool_id).map_or(0.05, step_of);
}

/// Einstellungen für die Rechnung (opts in photow.rs)
pub fn params(o: &Opts, tool: &Value) -> PhotoOpts {
    PhotoOpts {
        x0: o.x0,
        y0: o.y0,
        w: o.w,
        h: o.h,
        spacing: o.spacing,
        angle: num(tool, "angle"),
        tip_dia: num(tool, "tipDia"),
        tool_dia: num(tool, "diameter"),
        max_depth: o.max_depth,
        step_down: o.step_down,
        lines: o.lines,
    }
}

pub fn too_much(p: &PhotoOpts) -> bool {
    !(p.spacing > 0.0) || p.w * p.h / (p.spacing * photovcarve::sample_step(p.spacing)) > MAX_POINTS
}

/// Raster des aufbereiteten Bildes: so fein wie die halbe Linie (feiner sieht man nicht), höchstens 1500 Punkte
pub fn grid(o: &Opts) -> (usize, usize) {
    let cell = 0.1f64.max(o.spacing / 2.0);
    let n = |v: f64| 2f64.max(1500f64.min(js_round(v / cell))) as usize;
    (n(o.w), n(o.h))
}

/// Bild aufbereiten (compute in photow.rs): Grauwerte 0…255 (toGray) → Dunkelheit 0…1 auf dem Raster
pub fn prepare(gray: &[f32], gw: usize, gh: usize, o: &Opts) -> (Vec<f32>, usize, usize) {
    let (nx, ny) = grid(o);
    let mut g = relief::resample_gray(gray, gw, gh, nx, ny);
    for x in g.iter_mut() {
        let mut v = 1.0 - (*x as f64) / 255.0;
        if o.invert {
            v = 1.0 - v;
        }
        // Math.max(0, Math.min(1, …)) – NaN bleibt NaN
        let c = (v - 0.5) * o.contrast + 0.5;
        v = if c.is_nan() { c } else { c.clamp(0.0, 1.0) };
        *x = if o.gamma == 1.0 { v as f32 } else { crate::jsmath::pow(v, o.gamma) as f32 };
    }
    (g, nx, ny)
}

/// Ergebnis einer Rechnung (photoRun)
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    pub segs: Vec<Vec<PhotoPt>>,
    pub deepest: f64,
    pub clipped: f64,
    pub lines_n: f64,
    pub lines: Vec<String>,
    pub cut: f64,
    pub air: f64,
    pub width: f64,
}

/// Vorschub und Eintauchen des Werkzeugs (feedrate || 800, plungeFeed ?? 300)
pub fn feeds(tool: &Value) -> (f64, f64) {
    let plunge = match tool.get("plungeFeed") {
        None | Some(Value::Null) => DEFAULT_PLUNGE,
        Some(v) => js_number(Some(v)),
    };
    (or(num(tool, "feedrate"), 800.0), plunge)
}

/// Bahnen und G-Code-Zeilen (photovcarve.rs run); None = Rust kann es nicht (dann wie in der App: nichts zu fräsen)
pub fn run(g: &[f32], nx: usize, ny: usize, p: &PhotoOpts, tool: &Value) -> Option<Out> {
    let (feed, plunge) = feeds(tool);
    let head = photovcarve::Head { opts: p.clone(), nx, ny, feed, plunge, safe_z: SAFE_Z };
    if g.len() != nx * ny || nx < 2 || ny < 2 {
        return None;
    }
    let r = photovcarve::run(&head, g);
    let plan = r.get("plan")?;
    let segs: Vec<Vec<PhotoPt>> = serde_json::from_value(plan.get("segs")?.clone()).ok()?;
    let f = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| x.is_finite());
    let lines: Vec<String> = serde_json::from_value(r.get("lines")?.clone()).ok()?;
    Some(Out {
        segs,
        deepest: f(plan.get("deepest"))?,
        clipped: f(plan.get("clipped"))?,
        lines_n: plan.get("lines").and_then(Value::as_f64).unwrap_or(0.0),
        lines,
        cut: f(r.get("cut"))?,
        air: f(r.get("air"))?,
        width: f(r.get("width"))?,
    })
}

/// grob: Schneiden im Vorschub, Wege oben mit 3000 mm/min, je Stück ein Eintauchen (minutes in photow.rs)
pub fn minutes(r: &Out, tool: &Value) -> f64 {
    let (feed, plunge) = feeds(tool);
    r.cut / feed + r.air / 3000.0 + r.segs.len() as f64 * 2.0 / plunge
}

fn half(angle: f64) -> f64 {
    10f64.max(170f64.min(angle)) / 2.0 * std::f64::consts::PI / 180.0
}
/// Höhe des Kegels (cone_depth in photow.rs)
fn cone_depth(p: &PhotoOpts) -> f64 {
    0f64.max((p.tool_dia - p.tip_dia) / 2.0 / half(p.angle).tan())
}

/// Hinweis und Warnungen unter der Vorschau (shown in photow.rs)
pub fn notes(r: &Out, p: &PhotoOpts, tool: &Value, bed: [f64; 2], tx: &Texts) -> (String, String) {
    let info = if !r.segs.is_empty() {
        let m = 1f64.max(js_round(minutes(r, tool)));
        tx.tv("pvc.info", &[("n", js_num(r.lines_n)), ("d", to_fixed(r.deepest, 2)), ("b", to_fixed(r.width, 2)), ("m", js_num(m))])
    } else {
        tx.t("pvc.empty")
    };
    let mut warn: Vec<String> = vec![];
    if r.clipped > 0.02 {
        let d = p.max_depth.min(cone_depth(p));
        warn.push(tx.tv("pvc.warnClip", &[("p", js_num(js_round(r.clipped * 100.0))), ("d", to_fixed(d, 2))]));
    }
    if num(tool, "tipDia") > p.spacing / 2.0 {
        warn.push(tx.tv("pvc.warnTip", &[("d", s(tool, "tipDia"))]));
    }
    if p.x0 < -1e-6 || p.y0 < -1e-6 || p.x0 + p.w > bed[0] + 1e-6 || p.y0 + p.h > bed[1] + 1e-6 {
        warn.push(tx.tv("pvc.warnBed", &[("w", js_num(bed[0])), ("h", js_num(bed[1]))]));
    }
    (info, warn.join(" "))
}

/// Das ganze Programm (photoGcode: wrapProgram / gc_wrap). spindle = „M3“ oder „M4“ (Drehrichtung umgekehrt).
/// None = ein Wert, den die App nicht schreiben kann (dann gibt es dort einen Fehler und kein Programm)
pub fn gcode(r: &Out, p: &PhotoOpts, tool: &Value, spindle: &str, tx: &Texts) -> Option<String> {
    let texts: HashMap<String, String> =
        std::iter::once("pvc.gcHead").chain(WRAP_TEXTS).map(|k| (k.to_string(), jobtext::ascii(&tx.gc_raw(k)))).collect();
    let d = tool.get("diameter").and_then(Value::as_f64)?;
    let rpm = js_round(or(num(tool, "rpm"), 12000.0));
    if !rpm.is_finite() {
        return None;
    }
    let head = [("w", js_num(p.w)), ("h", js_num(p.h)), ("s", js_num(p.spacing))];
    Some(facing::wrap(&texts, "pvc.gcHead", &head, &jobtext::ascii(&s(tool, "name")), d, rpm, spindle, r.lines.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vbit() -> Value {
        json!({ "id": "v1", "name": "V 60°", "type": "vbit", "diameter": 6, "angle": 60, "tipDia": 0.2, "stepZ": 0.5, "feedrate": 900, "rpm": 18000 })
    }

    #[test]
    fn defaults_follow_the_window() {
        let tools = vec![json!({ "id": "e", "type": "endmill", "diameter": 3 }), json!({ "id": "c", "type": "chamfer", "angle": 90, "diameter": 6 }), vbit()];
        let usable = usable_tools(&tools);
        assert_eq!(usable.len(), 2);
        let o = defaults(&usable, 300.0, None, 400.0, 300.0);
        assert_eq!((o.tool_id.clone(), o.w, o.h, o.step_down), (json!("v1"), 150.0, 112.5, 0.5));
        let st = json!({ "w": 80, "spacing": 1.2, "lines": 90, "invert": true, "toolId": "c", "gamma": "x" });
        let o = defaults(&usable, 100.0, Some(&st), 400.0, 300.0);
        assert_eq!((o.tool_id.clone(), o.w, o.h, o.spacing, o.lines, o.invert, o.gamma, o.step_down), (json!("c"), 80.0, 60.0, 1.2, 90.0, true, 1.0, 1.0));
        assert_eq!(stored_text(&o), r#"{"toolId":"c","w":80,"spacing":1.2,"maxDepth":1,"lines":90,"contrast":1,"gamma":1,"invert":true}"#);
    }

    #[test]
    fn inputs_keep_the_photo_shape() {
        let mut o = defaults(&[vbit()], 300.0, None, 300.0, 200.0);
        assert!(input(&mut o, K::W, 90.0, 300.0, 200.0));
        assert_eq!((o.w, o.h), (90.0, 60.0));
        assert!(!input(&mut o, K::Spacing, 0.05, 300.0, 200.0), "below the limit");
        assert!(!input(&mut o, K::H, f64::NAN, 300.0, 200.0));
        assert_eq!(grid(&o), (225, 150));
    }

    #[test]
    fn photo_from_a_gradient_cuts_and_wraps() {
        let (gw, gh) = (40usize, 20usize);
        let gray: Vec<f32> = (0..gw * gh).map(|i| ((i % gw) as f64 * 6.0) as f32).collect();
        let tool = vbit();
        let mut o = defaults(&[tool.clone()], 300.0, None, gw as f64, gh as f64);
        o.w = 40.0;
        o.h = 20.0;
        let (g, nx, ny) = prepare(&gray, gw, gh, &o);
        let p = params(&o, &tool);
        let r = run(&g, nx, ny, &p, &tool).unwrap();
        assert!(!r.segs.is_empty() && r.deepest > 0.0 && r.deepest <= 1.0 + 1e-9);
        let tx = Texts::new("en");
        let text = gcode(&r, &p, &tool, "M3", &tx).unwrap();
        assert!(text.starts_with("(Photo with V-bit: 40 x 20 mm, line spacing 0.8 mm)\n(tool: V 60deg"), "{}", &text[..80]);
        assert!(text.contains("\nM3 S18000 ") && text.contains("\nM30 (") && text.ends_with(")\n"), "{text}");
        let (info, warn) = notes(&r, &p, &tool, [300.0, 200.0], &tx);
        assert!(info.contains("lines"), "{info}");
        assert_eq!(warn, "");
    }
}
