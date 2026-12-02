//! PRÜFUNG VON GENERATOR-ERGEBNISSEN (alle Maße in mm), früher `src/genCheck.ts`:
//! - cleanPoints: Punkte, die fast aufeinander liegen, entfernen (Antwort: Nummern der Punkte, die bleiben)
//! - thinnestWeb: dünnster Steg zwischen zwei verschiedenen Bahnen, gesucht bis `limit` (null = nichts Näheres)
//! - outsideBed: Gesamtgröße, wenn etwas über das Bett (0…w, 0…h) ragt, sonst null
//! - minWebFor: ab wann ein Steg als zu dünn gilt, je Maschinenart
//! Aufrufe [Name, Argumente …] wie das Fenster sie schickt (editor/genEdit.ts). Fälle: `tests/fixtures/gencheck-cases.json.gz`.
use crate::gcodesim::hypot2;
use serde_json::{json, Value};
use std::collections::HashMap;

type Pt = [f64; 2];

fn num(v: Option<&Value>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
}
fn pt(v: &Value) -> Pt {
    [num(v.get("x")), num(v.get("y"))]
}
fn pts(v: Option<&Value>) -> Vec<Pt> {
    v.and_then(|x| x.as_array()).map(|a| a.iter().map(pt).collect()).unwrap_or_default()
}
/// [{pts, closed}]
fn paths(v: Option<&Value>) -> Vec<(Vec<Pt>, bool)> {
    v.and_then(|x| x.as_array())
        .map(|a| a.iter().map(|p| (pts(p.get("pts")), p.get("closed") == Some(&Value::Bool(true)))).collect())
        .unwrap_or_default()
}

/// Nummern der Punkte, die bleiben (zu wenig übrig: alle – lieber nichts ändern, als aus einer kleinen Form einen Punkt zu machen)
pub fn clean_points(p: &[Pt], closed: bool, tol: f64) -> Vec<usize> {
    let all: Vec<usize> = (0..p.len()).collect();
    if p.len() < 2 {
        return all;
    }
    let mut out = vec![0usize];
    for i in 1..p.len() {
        let a = p[*out.last().unwrap()];
        if hypot2(p[i][0] - a[0], p[i][1] - a[1]) >= tol {
            out.push(i);
        }
    }
    while closed && out.len() > 1 {
        let (f, l) = (p[out[0]], p[*out.last().unwrap()]);
        if hypot2(f[0] - l[0], f[1] - l[1]) < tol {
            out.pop();
        } else {
            break;
        }
    }
    if out.len() >= if closed { 3 } else { 2 } { out } else { all }
}

fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l != 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).min(1.0).max(0.0) } else { 0.0 };
    hypot2(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy)
}

/// Kleinster Abstand zwischen verschiedenen Bahnen, gesucht bis `limit`. None = nichts Näheres gefunden
pub fn thinnest_web(ps: &[(Vec<Pt>, bool)], limit: f64) -> Option<f64> {
    let cell = limit.max(0.5);
    let key = |v: f64| (v / cell).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<(usize, Pt, Pt)>> = HashMap::new();
    for (pi, (p, closed)) in ps.iter().enumerate() {
        let n = p.len();
        let count = if *closed { n } else { n.saturating_sub(1) };
        for i in 0..count {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (x0, x1) = (((a[0].min(b[0]) - limit) / cell).floor() as i64, ((a[0].max(b[0]) + limit) / cell).floor() as i64);
            let (y0, y1) = (((a[1].min(b[1]) - limit) / cell).floor() as i64, ((a[1].max(b[1]) + limit) / cell).floor() as i64);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    grid.entry((x, y)).or_default().push((pi, a, b));
                }
            }
        }
    }
    let mut min = f64::INFINITY;
    for (pi, (p, _)) in ps.iter().enumerate() {
        for &q in p {
            if let Some(list) = grid.get(&(key(q[0]), key(q[1]))) {
                for &(pj, a, b) in list {
                    if pj != pi {
                        min = min.min(seg_dist(q, a, b));
                    }
                }
            }
        }
    }
    (min <= limit).then_some(min)
}

/// Gesamtgröße (w, h), wenn sie nicht ins Bett passt, sonst None
pub fn outside_bed(ps: &[(Vec<Pt>, bool)], w: f64, h: f64, tol: f64) -> Option<(f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (p, _) in ps {
        for q in p {
            x0 = x0.min(q[0]);
            y0 = y0.min(q[1]);
            x1 = x1.max(q[0]);
            y1 = y1.max(q[1]);
        }
    }
    if x0 == f64::INFINITY {
        return None;
    }
    (x0 < -tol || y0 < -tol || x1 > w + tol || y1 > h + tol).then_some((x1 - x0, y1 - y0))
}

/// Ab wann ein Steg als zu dünn gilt (mm): Richtwerte je Maschinenart
pub fn min_web_for(mode: &str) -> f64 {
    match mode {
        "plasma" => 3.0,
        "mill" => 1.5,
        _ => 0.8,
    }
}

/// Ein Aufruf [Name, Argumente …]; unbekannt = null
pub fn call(c: &[Value]) -> Value {
    let a = |i: usize| c.get(i);
    match c.first().and_then(|n| n.as_str()) {
        Some("cleanPoints") => json!(clean_points(&pts(a(1)), a(2) == Some(&Value::Bool(true)), num(a(3)))),
        Some("thinnestWeb") => thinnest_web(&paths(a(1)), num(a(2))).map_or(Value::Null, |v| json!(v)),
        Some("outsideBed") => {
            let tol = a(4).and_then(|v| v.as_f64()).unwrap_or(0.01);
            outside_bed(&paths(a(1)), num(a(2)), num(a(3)), tol).map_or(Value::Null, |(w, h)| json!({ "w": w, "h": h }))
        }
        Some("minWebFor") => json!(min_web_for(a(1).and_then(|v| v.as_str()).unwrap_or(""))),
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
    fn same_gen_result_as_pinned() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/gencheck-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 500, "too few cases: {}", cases.len());
        let bad: Vec<String> = cases.iter().filter_map(|(c, want)| exact_diff(&call(c), want, "").map(|d| format!("{}: {d}", serde_json::to_string(c).unwrap().chars().take(160).collect::<String>()))).collect();
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
    }
}
