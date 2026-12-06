//! PLANFRÄSEN (Rohteil beidseitig planen gegen Verzug, Opferplatte planen) – die Fräsbahn und das ganze Programm,
//! wie facingPath in src/facing.ts und facingGcode in src/ui/facingDialog.ts bisher, Zeichen für Zeichen
//! (tests/facingRust.test.ts vergleicht mit der TypeScript-Fassung).
//!
//! Bahn: Zickzack-Zeilen über die ganze Fläche, in mehreren Tiefen. Jede Tiefe beginnt NEBEN dem Rohteil (Fräsermitte
//! einen Radius + 1 mm außerhalb) – dort taucht der Fräser ins Leere ein. Die Zeilen laufen über den Rand hinaus. Mit
//! `bounds` (Opferplatte: das Bett) bleibt die Fräsermitte innerhalb dieser Grenzen.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_num, js_round, to_fixed};
use serde_json::{json, Value};
use std::collections::HashMap;

const SAFE_Z: f64 = 5.0; // wie cam.ts

/// Fläche, Tiefe, Werkzeug (fehlende Zahlen = NaN)
pub struct Params {
    pub x0: f64,
    pub y0: f64,
    pub w: f64,
    pub h: f64,
    pub depth: f64,
    pub step_z: f64,
    pub tool_d: f64,
    pub step_over: f64,
    pub feed: f64,
    pub plunge: f64,
    pub safe_z: f64,
    /// Zeilen entlang X (sonst Y)
    pub along_x: bool,
    /// Fräsermitte bleibt hier drin: x0, y0, x1, y1
    pub bounds: Option<[f64; 4]>,
}

pub struct Path {
    pub lines: Vec<String>,
    pub passes: f64,
    pub rows: f64,
    pub length: f64,
}

/// `String(+v.toFixed(3))`
fn f3(v: f64) -> String {
    js_num(to_fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN))
}

/// Fräsbahn (nur Bewegungen, ohne Kopf/Spindel). Leer bei unsinnigen Werten.
pub fn path(p: &Params) -> Path {
    let empty = Path {
        lines: vec![],
        passes: 0.0,
        rows: 0.0,
        length: 0.0,
    };
    if !(p.w > 0.0 && p.h > 0.0 && p.depth > 0.0 && p.tool_d > 0.0 && p.step_z > 0.0) {
        return empty;
    }
    let r = p.tool_d / 2.0;
    let step = p.tool_d * mn(0.9, mx(0.1, p.step_over));
    // entlang "dir" laufen die Zeilen, quer dazu wird zugestellt
    let bx = p.along_x;
    let (along, across) = if bx { (p.w, p.h) } else { (p.h, p.w) };
    let inf = f64::INFINITY;
    let (a_lo, a_hi, c_lo, c_hi) = match p.bounds {
        Some(b) if bx => (b[0], b[2], b[1], b[3]),
        Some(b) => (b[1], b[3], b[0], b[2]),
        None => (-inf, inf, -inf, inf),
    };
    let (sa, sc) = if bx { (p.x0, p.y0) } else { (p.y0, p.x0) };
    let a0 = mx(a_lo, sa - r - 1.0);
    let a1 = mn(a_hi, sa + along + r + 1.0);
    let c0 = mx(c_lo, sc);
    let c1 = mn(c_hi, sc + across);
    if !(a1 > a0 && c1 >= c0) {
        return empty;
    }
    // Zeilen gleichmäßig von Kante zu Kante (Fräsermitte genau auf beiden Kanten)
    let rows = if c1 - c0 < 1e-9 {
        1.0
    } else {
        mx(1.0, ((c1 - c0) / step).ceil()) + 1.0
    };
    let dc = if rows > 1.0 { (c1 - c0) / (rows - 1.0) } else { 0.0 };
    let passes = mx(1.0, (p.depth / p.step_z - 1e-9).ceil());
    let pt = |a: f64, c: f64| {
        if bx {
            format!("X{} Y{}", f3(a), f3(c))
        } else {
            format!("X{} Y{}", f3(c), f3(a))
        }
    };
    let mut l = vec![];
    let mut length = 0.0;
    let (plunge, feed) = (js_num(js_round(p.plunge)), js_num(js_round(p.feed)));
    let mut k = 1.0;
    while k <= passes {
        let z = -mn(p.depth, k * p.step_z);
        l.push(format!("G0 Z{}", f3(p.safe_z)));
        l.push(format!("G0 {}", pt(a0, c0)));
        l.push(format!("G1 Z{} F{plunge}", f3(z)));
        let mut i = 0.0;
        while i < rows {
            let c = c0 + i * dc;
            let fwd = i % 2.0 == 0.0;
            if i > 0.0 {
                l.push(format!("G1 {}", pt(if fwd { a0 } else { a1 }, c)));
                length += dc;
            }
            let f = if i == 0.0 { format!(" F{feed}") } else { String::new() };
            l.push(format!("G1 {}{f}", pt(if fwd { a1 } else { a0 }, c)));
            length += a1 - a0;
            i += 1.0;
        }
        k += 1.0;
    }
    l.push(format!("G0 Z{}", f3(p.safe_z)));
    Path {
        lines: l,
        passes,
        rows,
        length,
    }
}

/// G-Code für eine Seite (für beide Seiten derselbe). texts = übersetzt und in ASCII (Platzhalter bleiben),
/// name = Werkzeugname in ASCII, spindle = „M3“/„M4“. None = keine Bahn.
pub fn gcode(p: &Params, texts: &HashMap<String, String>, name: &str, dia: f64, rpm: f64, spindle: &str) -> Option<String> {
    let res = path(p);
    if res.lines.is_empty() {
        return None;
    }
    let head = [("d", js_num(p.depth)), ("w", js_num(p.w)), ("h", js_num(p.h))];
    Some(wrap(texts, "face.gcHead", &head, name, dia, rpm, spindle, res.lines))
}

/// Ein ganzes Fräsprogramm um fertige Bahnen (Planfräsen, Foto-V-Carve, Leisten – wie bisher in den Fenstern):
/// Überschrift, Werkzeug, mm/absolut/XY-Ebene, sichere Höhe, Spindel an und warten, Bahnen, Spindel aus, Parken, Ende.
/// texts = übersetzt und in ASCII (Platzhalter bleiben); head = Schlüssel der Überschrift und ihre Werte (in dieser
/// Reihenfolge eingesetzt, wie tMm im Fenster)
#[allow(clippy::too_many_arguments)]
pub fn wrap(
    texts: &HashMap<String, String>,
    head_key: &str,
    head: &[(&str, String)],
    name: &str,
    dia: f64,
    rpm: f64,
    spindle: &str,
    body: Vec<String>,
) -> String {
    let c = |key: &str, v: &[(&str, String)]| {
        let mut s = texts.get(key).cloned().unwrap_or_else(|| key.to_string());
        for (k, x) in v {
            s = s.replace(&format!("{{{k}}}"), x);
        }
        format!("({s})")
    };
    let rpm = js_num(js_round(rpm));
    let mut out = vec![
        c(head_key, head),
        c("gc.tool", &[("name", name.to_string()), ("d", to_fixed(dia, 1))]),
        format!("G21 {}", c("gc.unitMm", &[])),
        format!("G90 {}", c("gc.absolute", &[])),
        "G17".to_string(),
        format!("G0 Z{} {}", to_fixed(SAFE_Z, 2), c("gc.safeZ", &[])),
        format!("{spindle} S{rpm} {}", c("gc.spindleOn", &[("rpm", rpm.clone())])),
        format!("G4 P3 {}", c("gc.spinUp", &[])),
    ];
    out.extend(body);
    out.push(format!("M5 {}", c("gc.spindleOff", &[])));
    out.push(format!("G0 X0 Y0 {}", c("gc.park", &[])));
    out.push(format!("M30 {}", c("gc.end", &[])));
    out.join("\n") + "\n"
}

/// Befehl "gc_wrap": {texts, head: {key, vals: [[name, Zahl oder Text]…]}, name, d, rpm, spindle, lines} → {g}
pub fn wrap_json(a: &Value) -> Result<Value, String> {
    let texts: HashMap<String, String> = a
        .get("texts")
        .and_then(|v| v.as_object())
        .ok_or("gc_wrap: texts")?
        .iter()
        .map(|(k, v)| {
            v.as_str()
                .map(|x| (k.clone(), x.to_string()))
                .ok_or_else(|| "gc_wrap: texts".to_string())
        })
        .collect::<Result<_, _>>()?;
    let h = a.get("head").ok_or("gc_wrap: head")?;
    let key = h.get("key").and_then(|v| v.as_str()).ok_or("gc_wrap: head")?;
    let mut vals: Vec<(String, String)> = vec![];
    for pair in h.get("vals").and_then(|v| v.as_array()).ok_or("gc_wrap: head")? {
        let k = pair.get(0).and_then(|v| v.as_str()).ok_or("gc_wrap: head")?;
        let x = match pair.get(1) {
            Some(Value::String(s)) => s.clone(),
            Some(v) if v.is_number() => js_num(v.as_f64().unwrap_or(f64::NAN)),
            _ => return Err("gc_wrap: head".into()),
        };
        vals.push((k.to_string(), x));
    }
    let head: Vec<(&str, String)> = vals.iter().map(|(k, x)| (k.as_str(), x.clone())).collect();
    let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("gc_wrap: {k}"));
    let str_ = |k: &str| a.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("gc_wrap: {k}"));
    let lines: Vec<String> = a
        .get("lines")
        .and_then(|v| v.as_array())
        .ok_or("gc_wrap: lines")?
        .iter()
        .map(|v| v.as_str().map(String::from).ok_or_else(|| "gc_wrap: lines".to_string()))
        .collect::<Result<_, _>>()?;
    Ok(json!({ "g": wrap(&texts, key, &head, str_("name")?, num("d")?, num("rpm")?, str_("spindle")?, lines) }))
}

/// Parameter aus JSON (FacingParams des Fensters)
pub fn params(v: &Value) -> Params {
    let f = |o: &Value, k: &str| o.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    let bounds = v
        .get("bounds")
        .filter(|b| b.is_object())
        .map(|b| [f(b, "x0"), f(b, "y0"), f(b, "x1"), f(b, "y1")]);
    Params {
        x0: f(v, "x0"),
        y0: f(v, "y0"),
        w: f(v, "w"),
        h: f(v, "h"),
        depth: f(v, "depth"),
        step_z: f(v, "stepZ"),
        tool_d: f(v, "toolD"),
        step_over: f(v, "stepOver"),
        feed: f(v, "feed"),
        plunge: f(v, "plunge"),
        safe_z: f(v, "safeZ"),
        along_x: v.get("dir").and_then(|d| d.as_str()) == Some("x"),
        bounds,
    }
}

/// Antwort für das Fenster: { lines, passes, rows, length }
pub fn path_json(v: &Value) -> Value {
    let r = path(&params(v));
    json!({ "lines": r.lines, "passes": r.passes, "rows": r.rows, "length": r.length })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Params {
        Params {
            x0: 0.0,
            y0: 0.0,
            w: 100.0,
            h: 50.0,
            depth: 1.0,
            step_z: 0.5,
            tool_d: 20.0,
            step_over: 0.6,
            feed: 2000.0,
            plunge: 300.0,
            safe_z: 5.0,
            along_x: true,
            bounds: None,
        }
    }

    #[test]
    fn zigzag_over_the_whole_area_in_two_depths() {
        let r = path(&base());
        assert_eq!((r.passes, r.rows), (2.0, 6.0));
        assert_eq!(r.lines[1], "G0 X-11 Y0");
        assert_eq!(r.lines[2], "G1 Z-0.5 F300");
        assert_eq!(r.lines[3], "G1 X111 Y0 F2000");
        assert_eq!(r.lines[4], "G1 X111 Y10");
        assert!(r.lines.contains(&"G1 Z-1 F300".to_string()));
        assert_eq!(r.lines.last().unwrap(), "G0 Z5");
        // Länge: je Tiefe 6 Zeilen à 122 mm + 5 × 10 mm quer
        assert_eq!(r.length, 2.0 * (6.0 * 122.0 + 50.0));
    }

    #[test]
    fn bed_bounds_keep_the_cutter_centre_inside_and_nonsense_is_empty() {
        let p = Params {
            bounds: Some([0.0, 0.0, 100.0, 50.0]),
            along_x: false,
            ..base()
        };
        let r = path(&p);
        assert!(r.lines.iter().all(|l| !l.contains("-11") && !l.contains("Y111")));
        assert!(path(&Params { depth: 0.0, ..base() }).lines.is_empty());
        assert!(path(&Params { w: f64::NAN, ..base() }).lines.is_empty());
        let g = gcode(&base(), &HashMap::new(), "Planfraeser", 20.0, 12000.4, "M3").unwrap();
        assert!(g.starts_with("(face.gcHead)\n(gc.tool)\nG21 (gc.unitMm)\nG90 (gc.absolute)\nG17\nG0 Z5.00 (gc.safeZ)\nM3 S12000 "));
        assert!(g.ends_with("M30 (gc.end)\n"));
    }
}
