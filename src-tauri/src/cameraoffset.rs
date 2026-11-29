//! KAMERA-OFFSET – Zwilling von `src/camera/cameraOffset.ts` (und `clampJog` aus `src/jogLimit.ts`): Offset einlesen und
//! messen, Nullpunkt-Befehl am Fadenkreuz, der Fahrt-Plan (Z nur hoch, dann X/Y als Jog, dann G10 L20 P0 X0 Y0), Ankunft
//! prüfen, oberste Z-Höhe aus $22/$23/$27, und das Fadenkreuz im Bild (Drehen/Spiegeln, object-fit: contain).
//!
//! SICHERHEIT: nur Vergleich. Gefahren und gesendet wird, was das Fenster geplant hat (cameraZero.ts); das Fenster fragt
//! Rust erst, nachdem es selbst gerechnet hat, und wartet nicht auf die Antwort. Rust schickt nichts an die Maschine.
//! Aufrufe [Name, Argumente …] wie in `tests/cameraOffsetRust.test.ts`; Fälle: `tests/fixtures/cameraoffset-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx, to_int32};
use crate::heightmap::fixed;
use crate::importdxf::parse_float;
use crate::jsmath::{js_num, js_round};
use crate::twosided::{js_string, js_to_number};
use serde_json::{json, Value};

pub const OFFSET_MAX: f64 = 2000.0;
pub const MEASURE_MIN: f64 = 0.05;
pub const ARRIVE_TOLERANCE: f64 = 0.02;

/// auf 3 Stellen runden, ohne „-0“
fn r3(v: f64) -> f64 {
    let n = fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN);
    if n == 0.0 {
        0.0
    } else {
        n
    }
}
fn f3(v: f64) -> String {
    fixed(r3(v), 3)
}

pub fn parse_offset_value(v: Option<&Value>) -> Option<f64> {
    let n = match v {
        None | Some(Value::Null) => return None,
        Some(Value::String(s)) if s.is_empty() => return None,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(x) => parse_float(&crate::gcodelint::js_trim(&js_string(x)).replacen(',', ".", 1)),
    };
    if !n.is_finite() || n.abs() > OFFSET_MAX {
        return None;
    }
    Some(r3(n))
}

pub fn offset_problem(x: Option<f64>, y: Option<f64>) -> &'static str {
    match (x, y) {
        (Some(x), Some(y)) if x == 0.0 && y == 0.0 => "zero",
        (Some(_), Some(_)) => "",
        _ => "unset",
    }
}

pub fn zero_at_crosshair_command(ox: f64, oy: f64) -> String {
    format!("G10 L20 P0 X{} Y{}", f3(-ox), f3(-oy))
}

pub fn measure_offset(mark: &[f64], cross: &[f64]) -> (f64, f64) {
    let g = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    (r3(g(mark, 0) - g(cross, 0)), r3(g(mark, 1) - g(cross, 1)))
}

pub fn measure_is_plausible(ox: f64, oy: f64) -> bool {
    hypot2(ox, oy) >= MEASURE_MIN && ox.abs() <= OFFSET_MAX && oy.abs() <= OFFSET_MAX
}

/// clampJog (jogLimit.ts): welche X/Y-Achsen müssten gekürzt werden, damit die Lage im Bett bleibt
pub fn clamp_jog(pos: &[f64], delta: &[f64], bed_w: f64, bed_h: f64) -> (Vec<f64>, Vec<usize>) {
    let mut out = delta.to_vec();
    let mut clamped = Vec::new();
    let max = [bed_w, bed_h];
    for i in 0..2 {
        let d = delta.get(i).copied().unwrap_or(f64::NAN);
        // !d: 0 und NaN; !(max > 0): auch NaN
        if d == 0.0 || d.is_nan() || !(max[i] > 0.0) {
            continue;
        }
        let p = pos.get(i).copied().unwrap_or(f64::NAN);
        let target = p + d;
        let mut ok = target;
        if d > 0.0 && target > max[i] {
            ok = mx(p, max[i]);
        }
        if d < 0.0 && target < 0.0 {
            ok = mn(p, 0.0);
        }
        if ok != target {
            if i < out.len() {
                out[i] = fixed(ok - p, 3).parse::<f64>().unwrap_or(f64::NAN);
            }
            clamped.push(i);
        }
    }
    (out, clamped)
}

/// drivePlan: Z nur hoch (höchstens bis topZ), dann um den Offset fahren, dann X0 Y0 setzen
#[allow(clippy::too_many_arguments)]
pub fn drive_plan(ox: f64, oy: f64, mpos: &[f64], wpos: &[f64], safe_z: f64, top_z: Option<f64>, bed_w: f64, bed_h: f64, feed: f64) -> Value {
    let g = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    let (dx, dy) = (r3(ox), r3(oy));
    let mut lift_to = mx(g(mpos, 2), g(mpos, 2) + (safe_z - g(wpos, 2)));
    if let Some(top) = top_z {
        lift_to = mx(g(mpos, 2), mn(lift_to, top));
    }
    let lift_to = r3(lift_to);
    let lift = r3(lift_to - g(mpos, 2));
    let (_, clamped) = clamp_jog(&[g(wpos, 0), g(wpos, 1), g(wpos, 2)], &[dx, dy, 0.0], bed_w, bed_h);
    let feed = js_num(js_round(feed));
    json!({
        "dx": dx, "dy": dy, "dist": r3(hypot2(dx, dy)), "lift": lift, "liftTo": lift_to,
        "target": [r3(g(mpos, 0) + dx), r3(g(mpos, 1) + dy)],
        "liftCmd": if lift > 0.0 { format!("$J=G53 G21 Z{} F{feed}", f3(lift_to)) } else { String::new() },
        "moveCmd": format!("$J=G91 G21 X{} Y{} F{feed}", f3(dx), f3(dy)),
        // zeroCommand("XY") in wcs.ts
        "zeroCmd": "G10 L20 P0 X0 Y0",
        "outside": clamped
    })
}

pub fn has_arrived(mpos: &[f64], target: &[f64]) -> bool {
    let g = |a: &[f64], i: usize| a.get(i).copied().unwrap_or(f64::NAN);
    (g(mpos, 0) - g(target, 0)).abs() <= ARRIVE_TOLERANCE && (g(mpos, 1) - g(target, 1)).abs() <= ARRIVE_TOLERANCE
}

/// topZFromSettings: nur mit Referenzfahrt nach oben bekannt ($22 Bit 1 an, $23 Bit 4 aus)
pub fn top_z_from_settings(get: &dyn Fn(&str) -> Option<String>) -> Option<f64> {
    // parseFloat(s.get(k) || "")
    let num = |k: &str| parse_float(&get(k).unwrap_or_default());
    let homing = to_int32(num("$22")) & 1;
    let z_down = to_int32(num("$23")) & 4;
    if homing == 0 || z_down != 0 {
        return None;
    }
    let pull = num("$27");
    Some(-mx(1.0, if pull.is_finite() { pull } else { 1.0 }))
}

pub fn zero_block_reason(m: &Value) -> &'static str {
    let truthy = |k: &str| match m.get(k) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    let is = |k: &str, v: &str| m.get(k).and_then(|x| x.as_str()) == Some(v);
    if !truthy("connected") {
        return "notConnected";
    }
    if !is("protocol", "grbl") {
        return "notGrbl";
    }
    if truthy("jobActive") {
        return "job";
    }
    if is("state", "Alarm") {
        return "alarm";
    }
    if truthy("otherBusy") {
        return "busy";
    }
    if !is("state", "Idle") {
        return "notIdle";
    }
    ""
}

pub fn clamp_centre(v: Option<&Value>) -> f64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        // String(undefined) = "undefined", String(null) = "null": beides keine Zahl
        None | Some(Value::Null) => f64::NAN,
        Some(x) => parse_float(&js_string(x)),
    };
    if !n.is_finite() {
        return 0.0;
    }
    mx(-0.5, mn(0.5, n))
}

pub fn flip_centre(cx: f64, cy: f64, rot180: bool, mirror: bool) -> (f64, f64) {
    let sx = (if rot180 { -1.0 } else { 1.0 }) * (if mirror { -1.0 } else { 1.0 });
    let sy = if rot180 { -1.0 } else { 1.0 };
    let (x, y) = (cx * sx, cy * sy);
    (if x == 0.0 { 0.0 } else { x }, if y == 0.0 { 0.0 } else { y })
}

pub fn fitted_rect(view_w: f64, view_h: f64, img_w: f64, img_h: f64) -> (f64, f64, f64, f64) {
    if !(img_w > 0.0) || !(img_h > 0.0) {
        return (0.0, 0.0, view_w, view_h);
    }
    let k = mn(view_w / img_w, view_h / img_h);
    let (w, h) = (img_w * k, img_h * k);
    ((view_w - w) / 2.0, (view_h - h) / 2.0, w, h)
}

#[allow(clippy::too_many_arguments)]
pub fn crosshair_to_pixel(cx: f64, cy: f64, vw: f64, vh: f64, iw: f64, ih: f64, rot180: bool, mirror: bool) -> (f64, f64) {
    let (rx, ry, rw, rh) = fitted_rect(vw, vh, iw, ih);
    let (dx, dy) = flip_centre(cx, cy, rot180, mirror);
    (rx + rw * (0.5 + dx), ry + rh * (0.5 + dy))
}

#[allow(clippy::too_many_arguments)]
pub fn pixel_to_crosshair(px: f64, py: f64, vw: f64, vh: f64, iw: f64, ih: f64, rot180: bool, mirror: bool) -> (f64, f64) {
    let (rx, ry, rw, rh) = fitted_rect(vw, vh, iw, ih);
    let dx = clamp_centre(Some(&json!((px - rx) / rw - 0.5)));
    let dy = clamp_centre(Some(&json!((py - ry) / rh - 0.5)));
    flip_centre(dx, dy, rot180, mirror)
}

/// eine Zahl für JSON: NaN/±Unendlich kommen beim Fenster als null an
fn num(v: f64) -> Value {
    json!(v)
}
fn xy(p: (f64, f64)) -> Value {
    json!({ "x": num(p.0), "y": num(p.1) })
}

/// Aufruf [Name, Argumente …] wie im Test; das Ergebnis so, wie JSON.stringify es schreiben würde
pub fn call(c: &[Value]) -> Value {
    let name = c.first().and_then(|v| v.as_str()).unwrap_or("");
    let n = |i: usize| js_to_number(c.get(i));
    let b = |i: usize| c.get(i).and_then(|v| v.as_bool()).unwrap_or(false);
    let arr = |i: usize| -> Vec<f64> { c.get(i).and_then(|v| v.as_array()).map(|a| a.iter().map(|x| js_to_number(Some(x))).collect()).unwrap_or_default() };
    let field = |i: usize, k: &str| js_to_number(c.get(i).and_then(|v| v.get(k)));
    let opt = |i: usize| match c.get(i) {
        None | Some(Value::Null) => None,
        Some(x) => Some(js_to_number(Some(x))),
    };
    match name {
        "parseOffsetValue" => parse_offset_value(c.get(1)).map(num).unwrap_or(Value::Null),
        "offsetProblem" => json!(offset_problem(opt(1), opt(2))),
        "zeroAtCrosshairCommand" => json!(zero_at_crosshair_command(field(1, "x"), field(1, "y"))),
        "measureOffset" => xy(measure_offset(&arr(1), &arr(2))),
        "measureIsPlausible" => json!(measure_is_plausible(field(1, "x"), field(1, "y"))),
        "drivePlan" => drive_plan(field(1, "x"), field(1, "y"), &arr(2), &arr(3), n(4), opt(5), field(6, "w"), field(6, "h"), n(7)),
        "hasArrived" => json!(has_arrived(&arr(1), &arr(2))),
        "clampJog" => {
            let (delta, clamped) = clamp_jog(&arr(1), &arr(2), field(3, "w"), field(3, "h"));
            json!({ "delta": delta, "clamped": clamped })
        }
        "topZFromSettings" => {
            let s = c.get(1).cloned().unwrap_or(Value::Null);
            let get = move |k: &str| s.get(k).and_then(|v| v.as_str()).map(str::to_string);
            top_z_from_settings(&get).map(num).unwrap_or(Value::Null)
        }
        "zeroBlockReason" => json!(zero_block_reason(c.get(1).unwrap_or(&Value::Null))),
        "clampCentre" => num(clamp_centre(c.get(1))),
        "flipCentre" => xy(flip_centre(n(1), n(2), b(3), b(4))),
        "fittedRect" => {
            let (x, y, w, h) = fitted_rect(n(1), n(2), n(3), n(4));
            json!({ "x": num(x), "y": num(y), "w": num(w), "h": num(h) })
        }
        "crosshairToPixel" => xy(crosshair_to_pixel(n(1), n(2), n(3), n(4), n(5), n(6), b(7), b(8))),
        "pixelToCrosshair" => xy(pixel_to_crosshair(n(1), n(2), n(3), n(4), n(5), n(6), b(7), b(8))),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn same_camera_offset_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/cameraoffset-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 100, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            if let Some(d) = exact_diff(&call(c), want, "") {
                bad.push(format!("{}: {d}", serde_json::to_string(c).unwrap_or_default().chars().take(160).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
