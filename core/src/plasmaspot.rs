//! PLASMA: was mit einer Form geschieht – schneiden, nur die Mitte ankörnen oder auslassen (früher `src/plasmaSpot.ts`).
//!
//! Ankörnen = der Brenner zündet kurz über der Mitte eines Lochs, ohne zu fahren (Marke zum späteren Bohren).
//!   shape.plasmaOp  "cut" | "spot" | "skip" | "pilot" (kleiner vorschneiden) – fehlt oder anderes = automatisch
//!   automatisch:    geschlossene Löcher (innen geschnitten) bis `spotMax` werden angekörnt, alles andere geschnitten.
//!                   spotMax 0 = aus, dann bleibt der G-Code wie vorher.
//! Aufrufe [Name, Argumente …] wie das Fenster sie schickt (plasmaCam.ts). Fälle: `tests/fixtures/plasmaspot-cases.json.gz`.
use serde_json::{json, Value};

type XY = [f64; 2];

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|o| o.get(k))
}
/// Zahl oder (null, fehlt, Text) NaN – wie eine Koordinate, die keine Zahl ist
fn num(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
}

/// Einstellung der Form, gesäubert: "auto" | "cut" | "spot" | "skip"
pub fn plasma_op_of(shape: &Value) -> &'static str {
    match get(shape, "plasmaOp").and_then(|v| v.as_str()) {
        Some("cut") => "cut",
        Some("spot") => "spot",
        Some("skip") => "skip",
        // kleiner vorschneiden, zum Aufbohren (nur Löcher, plasmajob.rs)
        Some("pilot") => "pilot",
        _ => "auto",
    }
}

/// Rahmen aller Bahnen: Mitte und größere Seite. None = kein Punkt mit Zahlen
pub fn box_of(paths: &[(Vec<XY>, bool)]) -> Option<(XY, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (pts, _) in paths {
        for q in pts {
            if !q[0].is_finite() || !q[1].is_finite() {
                continue;
            }
            x0 = x0.min(q[0]);
            x1 = x1.max(q[0]);
            y0 = y0.min(q[1]);
            y1 = y1.max(q[1]);
        }
    }
    if x0 > x1 {
        return None;
    }
    Some(([(x0 + x1) / 2.0, (y0 + y1) / 2.0], (x1 - x0).max(y1 - y0)))
}

/// Was mit der Form geschieht ({op} oder {op: "spot", at: Mitte}); Bahnen und spotMax in derselben Einheit
pub fn shape_op(shape: &Value, paths: &[(Vec<XY>, bool)], spot_max: f64) -> Value {
    let spot = |b: Option<(XY, f64)>| match b {
        Some((c, _)) => json!({ "op": "spot", "at": { "x": c[0], "y": c[1] } }),
        None => json!({ "op": "cut" }),
    };
    let op = plasma_op_of(shape);
    if op == "pilot" {
        return json!({ "op": "cut" });
    }
    if op != "auto" {
        return if op == "spot" { spot(box_of(paths)) } else { json!({ "op": op }) };
    }
    let inside = get(shape, "millingMode").and_then(|v| v.as_str()) == Some("inside");
    if !(spot_max > 0.0) || !inside || paths.len() != 1 || !paths[0].1 {
        return json!({ "op": "cut" });
    }
    match box_of(paths) {
        Some(b) if b.1 <= spot_max + 1e-9 => spot(Some(b)),
        _ => json!({ "op": "cut" }),
    }
}

fn paths_of(v: Option<&Value>) -> Vec<(Vec<XY>, bool)> {
    v.and_then(|p| p.as_array())
        .map(|a| {
            a.iter()
                .map(|p| {
                    let pts = get(p, "pts").and_then(|x| x.as_array()).map(|l| l.iter().map(|q| [num(get(q, "x")), num(get(q, "y"))]).collect()).unwrap_or_default();
                    (pts, get(p, "closed") == Some(&Value::Bool(true)))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Ein Aufruf [Name, Argumente …]; unbekannt = null
pub fn call(c: &[Value]) -> Value {
    match c.first().and_then(|n| n.as_str()) {
        Some("shapeOp") => shape_op(c.get(1).unwrap_or(&Value::Null), &paths_of(c.get(2)), num(c.get(3))),
        // Einstellung einer Form (plasmaOpOf im Fenster): ["opOf", Form]
        Some("opOf") => Value::from(plasma_op_of(c.get(1).unwrap_or(&Value::Null))),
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
    fn op_of_a_shape() {
        use serde_json::json;
        for (shape, want) in [(json!({ "plasmaOp": "spot" }), "spot"), (json!({ "plasmaOp": "cut" }), "cut"), (json!({ "plasmaOp": "skip" }), "skip"),
            (json!({ "plasmaOp": "SPOT" }), "auto"), (json!({ "plasmaOp": 3 }), "auto"), (json!({}), "auto"), (Value::Null, "auto")] {
            assert_eq!(call(&[json!("opOf"), shape]), json!(want));
        }
    }

    #[test]
    fn same_plasma_spot_as_pinned() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/plasmaspot-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 500, "too few cases: {}", cases.len());
        let bad: Vec<String> = cases.iter().filter_map(|(c, want)| exact_diff(&call(c), want, "").map(|d| format!("{}: {d}", serde_json::to_string(c).unwrap().chars().take(160).collect::<String>()))).collect();
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
    }
}
