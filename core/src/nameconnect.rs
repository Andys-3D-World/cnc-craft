//! VERBUNDENE NAMEN, GEMEINSAME FLÄCHEN-BAUSTEINE – Zwilling von `src/nameConnect.ts`: Grenzen, Punkt in Fläche,
//! Abstand zum Rand, Vereinfachen (Douglas-Peucker), Läufe entlang einer Kontur, Vereinigen (auch viele Teile in
//! Paketen mit Rundung auf 1/1000 mm), Wachsen lassen (Kapseln entlang der Kanten), Ritzlinien an Überlappungen,
//! Linien auf eine Fläche beschneiden, Konturen als Linien, Skalieren und Drehen.
//!
//! Baustein für die Deko-Generatoren (Namen, Anhänger, Landschaft, Schattenbox …). Flächen verknüpft polyclip.rs.
//! Fälle: `tests/fixtures/nameconnect-cases.json.gz` (die Bausteine einzeln).
#![allow(dead_code)]

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op, Ring};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub type XY = [f64; 2];

/// Gravurlinie: offen (Ritzlinie) oder geschlossen
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScoreLine {
    pub pts: Vec<XY>,
    pub closed: bool,
}

#[derive(Serialize, Clone, Copy, Debug)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

pub fn bounds(m: &Multi) -> Bounds {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in m {
        if let Some(r) = poly.first() {
            for &[x, y] in r {
                x0 = mn(x0, x);
                x1 = mx(x1, x);
                y0 = mn(y0, y);
                y1 = mx(y1, y);
            }
        }
    }
    Bounds { x0, y0, x1, y1 }
}

/// Punkt in Fläche (gerade/ungerade über alle Ringe)
pub fn in_region(m: &Multi, x: f64, y: f64) -> bool {
    let mut n = 0;
    for poly in m {
        for r in poly {
            let mut inside = false;
            let len = r.len();
            let mut j = len.wrapping_sub(1);
            for i in 0..len {
                let ([xi, yi], [xj, yj]) = (r[i], r[j]);
                if (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi {
                    inside = !inside;
                }
                j = i;
            }
            if inside {
                n += 1;
            }
        }
    }
    n % 2 == 1
}

/// Abstand Punkt – Rand der Fläche
pub fn edge_dist(m: &Multi, x: f64, y: f64) -> f64 {
    let mut d = f64::INFINITY;
    for poly in m {
        for r in poly {
            let len = r.len();
            let mut j = len.wrapping_sub(1);
            for i in 0..len {
                let ([ax, ay], [bx, by]) = (r[j], r[i]);
                let (dx, dy) = (bx - ax, by - ay);
                let l = dx * dx + dy * dy;
                let u = if l != 0.0 && !l.is_nan() { mx(0.0, mn(1.0, ((x - ax) * dx + (y - ay) * dy) / l)) } else { 0.0 };
                d = mn(d, hypot2(x - ax - u * dx, y - ay - u * dy));
                j = i;
            }
        }
    }
    d
}

pub fn line_len(p: &[XY]) -> f64 {
    let mut s = 0.0;
    for i in 1..p.len() {
        s += hypot2(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]);
    }
    s
}

/// Douglas-Peucker für offene Linien
fn dp(pts: &[XY], tol: f64) -> Vec<XY> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((s, e)) = stack.pop() {
        let ([ax, ay], [bx, by]) = (pts[s], pts[e]);
        let l = hypot2(bx - ax, by - ay);
        let (mut md, mut idx): (f64, isize) = (0.0, -1);
        for i in s + 1..e {
            let d = if l < 1e-9 {
                hypot2(pts[i][0] - ax, pts[i][1] - ay)
            } else {
                ((bx - ax) * (ay - pts[i][1]) - (ax - pts[i][0]) * (by - ay)).abs() / l
            };
            if d > md {
                md = d;
                idx = i as isize;
            }
        }
        if idx >= 0 && md > tol {
            keep[idx as usize] = true;
            stack.push((s, idx as usize));
            stack.push((idx as usize, e));
        }
    }
    pts.iter().zip(&keep).filter(|(_, &k)| k).map(|(p, _)| *p).collect()
}

/// geschlossener Ring ohne doppelten Endpunkt, vereinfacht
pub fn clean_ring(r: &[XY], tol: f64) -> Vec<XY> {
    let pts: &[XY] = if r.len() > 1 && r[r.len() - 1][0] == r[0][0] && r[r.len() - 1][1] == r[0][1] { &r[..r.len() - 1] } else { r };
    if pts.len() < 4 || tol <= 0.0 {
        return pts.to_vec();
    }
    let (mut far, mut fd) = (0usize, -1.0);
    for i in 1..pts.len() {
        let d = hypot2(pts[i][0] - pts[0][0], pts[i][1] - pts[0][1]);
        if d > fd {
            fd = d;
            far = i;
        }
    }
    let a = dp(&pts[..far + 1], tol);
    let mut tail = pts[far..].to_vec();
    tail.push(pts[0]);
    let b = dp(&tail, tol);
    let mut out = a[..a.len().saturating_sub(1)].to_vec();
    out.extend_from_slice(&b[..b.len().saturating_sub(1)]);
    out
}

/// Teile eines Rings, für die keep(Mitte) gilt – abgetastet in Schritten von `step`; kürzer als `min_len` fällt weg
pub fn keep_runs(r: &[XY], closed: bool, keep: &mut dyn FnMut(f64, f64) -> bool, step: f64, min_len: f64) -> Vec<Vec<XY>> {
    let mut seq = r.to_vec();
    if closed {
        if let Some(&f) = r.first() {
            seq.push(f);
        }
    }
    let mut runs: Vec<Vec<XY>> = Vec::new();
    let mut cur: Option<usize> = None;
    for i in 1..seq.len() {
        let ([ax, ay], [bx, by]) = (seq[i - 1], seq[i]);
        let n = mx(1.0, (hypot2(bx - ax, by - ay) / step).ceil());
        let mut k = 0.0;
        while k < n {
            let p = [ax + ((bx - ax) * k) / n, ay + ((by - ay) * k) / n];
            let q = [ax + ((bx - ax) * (k + 1.0)) / n, ay + ((by - ay) * (k + 1.0)) / n];
            if keep((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0) {
                let c = match cur {
                    Some(c) => c,
                    None => {
                        runs.push(vec![p]);
                        cur = Some(runs.len() - 1);
                        runs.len() - 1
                    }
                };
                runs[c].push(q);
            } else {
                cur = None;
            }
            k += 1.0;
        }
    }
    if closed && runs.len() > 1 {
        let f = &runs[0];
        let l = &runs[runs.len() - 1];
        let e = l[l.len() - 1];
        if hypot2(f[0][0] - e[0], f[0][1] - e[1]) < 1e-9 {
            let mut merged = l.clone();
            merged.extend_from_slice(&f[1..]);
            runs[0] = merged;
            runs.pop();
        }
    }
    runs.iter().map(|p| dp(p, 0.01)).filter(|p| p.len() >= 2 && line_len(p) >= min_len).collect()
}

/// Vereinigung (leere Listen erlaubt)
pub fn union(list: &[Multi]) -> Result<Multi, String> {
    let l: Vec<Multi> = list.iter().filter(|m| !m.is_empty()).cloned().collect();
    if l.len() > 1 {
        polyclip::run(Op::Union, &l)
    } else {
        Ok(l.into_iter().next().unwrap_or_default())
    }
}

/// Viele Flächen vereinigen: auf 1/1000 mm runden und in Paketen zu 16 vereinigen; was scheitert, einzeln
pub fn union_many(parts: &[Multi]) -> Multi {
    let q = |v: f64| js_round(v * 1000.0) / 1000.0;
    let mut list: Vec<Multi> = parts
        .iter()
        .filter(|m| !m.is_empty())
        .map(|m| m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [q(x), q(y)]).collect()).collect()).collect())
        .collect();
    while list.len() > 1 {
        let mut next: Vec<Multi> = Vec::new();
        for chunk in list.chunks(16) {
            match polyclip::run(Op::Union, chunk) {
                Ok(u) => next.push(u),
                Err(_) => {
                    let mut acc = chunk[0].clone();
                    for c in &chunk[1..] {
                        // scheitert auch das, liegt es an fast gleichen Punkten: um Tausendstel verschoben noch einmal
                        let shifted = |k: usize| -> Multi {
                            let d = k as f64 * 0.001;
                            c.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [q(x + d), q(y + 0.7 * d)]).collect()).collect()).collect()
                        };
                        if let Some(u) = (0..6).find_map(|k| polyclip::run(Op::Union, &[acc.clone(), if k == 0 { c.clone() } else { shifted(k) }]).ok()) {
                            acc = u;
                        }
                    }
                    next.push(acc);
                }
            }
        }
        list = next;
    }
    list.into_iter().next().unwrap_or_default()
}

/// Fläche um d nach außen wachsen lassen (Kapseln entlang jeder Kante); keep_holes: Innenräume schrumpfen mit
pub fn grow(m: &Multi, d: f64, keep_holes: bool) -> Multi {
    if !(d > 0.0) {
        return m.clone();
    }
    let mut parts: Vec<Multi> = Vec::new();
    let steps = mx(8.0, mn(16.0, (d * 5.0).ceil()));
    let tol = mn(0.15, d / 8.0);
    for poly in m {
        let Some(first) = poly.first() else { continue };
        let src: Vec<&Ring> = if keep_holes { poly.iter().collect() } else { vec![first] };
        let rings: Vec<Vec<XY>> = src.into_iter().map(|r| clean_ring(r, tol)).filter(|r| r.len() >= 3).collect();
        if rings.is_empty() {
            continue;
        }
        parts.push(vec![rings
            .iter()
            .map(|r| {
                let mut v = r.clone();
                v.push(r[0]);
                v
            })
            .collect()]);
        for pts in &rings {
            let n = pts.len();
            for i in 0..n {
                let (a, c) = (pts[i], pts[(i + 1) % n]);
                let l = hypot2(c[0] - a[0], c[1] - a[1]);
                if l > 1e-9 {
                    let nx = (-(c[1] - a[1]) / l) * d;
                    let ny = ((c[0] - a[0]) / l) * d;
                    parts.push(vec![vec![vec![[a[0] + nx, a[1] + ny], [c[0] + nx, c[1] + ny], [c[0] - nx, c[1] - ny], [a[0] - nx, a[1] - ny]]]]);
                }
                let circ: Ring = (0..steps as usize)
                    .map(|k| {
                        let t = (k as f64 / steps) * PI * 2.0;
                        [a[0] + d * jsmath::cos(t), a[1] + d * jsmath::sin(t)]
                    })
                    .collect();
                parts.push(vec![vec![circ]]);
            }
        }
    }
    union_many(&parts)
}

/// Ritzlinien an Überlappungen (parts in Zeichen-Reihenfolge, später = oben)
pub fn overlap_scores(parts: &[Multi], margin: f64, min_len: f64) -> Result<Vec<ScoreLine>, String> {
    let list: Vec<&Multi> = parts.iter().filter(|m| !m.is_empty()).collect();
    if list.len() < 2 {
        return Ok(Vec::new());
    }
    let n = list.len();
    let mut pre: Vec<Multi> = vec![list[0].clone()];
    for i in 1..n {
        let u = union(&[pre[i - 1].clone(), list[i].clone()])?;
        pre.push(u);
    }
    let mut suf: Vec<Multi> = vec![Vec::new(); n];
    for i in (0..n - 1).rev() {
        suf[i] = union(&[suf[i + 1].clone(), list[i + 1].clone()])?;
    }
    let all = &pre[n - 1];
    let mut out = Vec::new();
    for (i, m) in list.iter().enumerate() {
        if i == 0 {
            continue;
        }
        let (under, over) = (&pre[i - 1], &suf[i]);
        let (ub, mb) = (bounds(under), bounds(m));
        if ub.x1 < mb.x0 || mb.x1 < ub.x0 || ub.y1 < mb.y0 || mb.y1 < ub.y0 {
            continue;
        }
        for poly in m.iter() {
            for r in poly {
                let pts = clean_ring(r, 0.0);
                let mut keep = |x: f64, y: f64| in_region(under, x, y) && !(!over.is_empty() && in_region(over, x, y)) && edge_dist(all, x, y) >= margin;
                for run in keep_runs(&pts, true, &mut keep, 0.1, min_len) {
                    out.push(ScoreLine { pts: run, closed: false });
                }
            }
        }
    }
    Ok(out)
}

/// Linien auf die Fläche beschneiden
pub fn clip_lines(lines: &[ScoreLine], m: &Multi, margin: f64) -> Vec<ScoreLine> {
    let mut out = Vec::new();
    for l in lines {
        let mut ok = |x: f64, y: f64| in_region(m, x, y) && (margin == 0.0 || margin.is_nan() || edge_dist(m, x, y) >= margin);
        let runs = keep_runs(&l.pts, l.closed, &mut ok, 0.1, 0.5);
        let full = if l.closed {
            let mut v = l.pts.clone();
            if let Some(&f) = l.pts.first() {
                v.push(f);
            }
            line_len(&v)
        } else {
            line_len(&l.pts)
        };
        let whole = runs.len() == 1 && (line_len(&runs[0]) - full).abs() < 0.05;
        if whole {
            out.push(l.clone());
        } else {
            for run in runs {
                out.push(ScoreLine { pts: run, closed: false });
            }
        }
    }
    out
}

/// Konturen einer Fläche als geschlossene Gravurlinien
pub fn outline_lines(m: &Multi) -> Vec<ScoreLine> {
    m.iter().flat_map(|poly| poly.iter().map(|r| ScoreLine { pts: clean_ring(r, 0.0), closed: true })).filter(|l| l.pts.len() >= 3).collect()
}

pub fn scale_area(m: &Multi, k: f64) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [x * k, y * k]).collect()).collect()).collect()
}

pub fn scale_lines(l: &[ScoreLine], k: f64) -> Vec<ScoreLine> {
    l.iter().map(|s| ScoreLine { closed: s.closed, pts: s.pts.iter().map(|&[x, y]| [x * k, y * k]).collect() }).collect()
}

/// Fläche um ihre Mitte drehen (Grad, gegen den Uhrzeigersinn)
pub fn rotate_area(m: &Multi, deg: f64) -> Multi {
    if deg == 0.0 || deg.is_nan() || m.is_empty() {
        return m.clone();
    }
    let b = bounds(m);
    let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let (c, s) = (jsmath::cos((deg * PI) / 180.0), jsmath::sin((deg * PI) / 180.0));
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c]).collect()).collect()).collect()
}

/// Die Bausteine einzeln für das Fenster (WebAssembly `nameconnect_parts`) und die Tests: {fn, …Argumente}.
/// Fehler beim Vereinigen kommen als {"err": …} zurück (wie in den festgehaltenen Fällen).
pub fn parts(a: &serde_json::Value) -> Result<serde_json::Value, String> {
    use serde_json::json;
    let m = |k: &str| -> Result<Multi, String> { serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}")) };
    let ms = |k: &str| -> Result<Vec<Multi>, String> { serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}")) };
    let f = |k: &str| -> Result<f64, String> { a[k].as_f64().ok_or_else(|| format!("{k}: no number")) };
    let lines = |k: &str| -> Result<Vec<ScoreLine>, String> { serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}")) };
    let or_err = |r: Result<serde_json::Value, String>| r.unwrap_or_else(|e| json!({ "err": e }));
    Ok(match a["fn"].as_str().unwrap_or("") {
        "bounds" => json!(bounds(&m("m")?)),
        "inRegion" => json!(in_region(&m("m")?, f("x")?, f("y")?)),
        "union" => or_err(union(&ms("list")?).map(|v| json!(v))),
        "unionMany" => json!(union_many(&ms("parts")?)),
        "grow" => json!(grow(&m("m")?, f("d")?, a["keepHoles"].as_bool().unwrap_or(false))),
        "overlapScores" => or_err(overlap_scores(&ms("parts")?, f("margin")?, f("minLen")?).map(|v| json!(v))),
        "clipLines" => json!(clip_lines(&lines("lines")?, &m("m")?, f("margin")?)),
        "outlineLines" => json!(outline_lines(&m("m")?)),
        "rotateArea" => json!(rotate_area(&m("m")?, f("deg")?)),
        "scaleLines" => json!(scale_lines(&lines("lines")?, f("k")?)),
        other => return Err(format!("nameconnect: unknown {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::io::Read;

    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn same_building_blocks_as_name_connect() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("nameconnect-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 40);
        for c in &cases {
            let mut job = c["args"].clone();
            job["fn"] = c["fn"].clone();
            let got = parts(&job).unwrap();
            same(&got, &c["want"], &format!("{}", c["name"]));
        }
        println!("{} building blocks the same as nameConnect.ts", cases.len());
    }
}
