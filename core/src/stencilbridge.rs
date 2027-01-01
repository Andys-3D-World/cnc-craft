//! SCHABLONEN-STEGE – Zwilling von `src/stencilBridge.ts`: welche Konturen Ausschnitte und welche lose Mittelstücke
//! sind (Verschachtelung), in welche Richtung der Steg am kürzesten über den Ausschnitt reicht, und der Ausschnitt
//! minus die Stege (polyclip.rs, Zwilling von polygon-clipping).
//!
//! Nur Vergleich beim Übernehmen (stencilTool.ts); übernommen wird weiter, was das Fenster gerechnet hat. Winkel gehen
//! über Sinus/Kosinus (letzte Stelle kann abweichen, jsmath.rs), deshalb mit kleiner Toleranz verglichen.
//! Fälle: `tests/fixtures/stencil-cases.json.gz`.

use crate::edgerows::Outline;
use crate::gcodesim::{mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, v8_sort, Multi, Op, Ring};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

pub type XY = [f64; 2];

fn area(r: &[XY]) -> f64 {
    let mut a = 0.0;
    let n = r.len();
    for i in 0..n {
        let (p, q) = (r[i], r[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn inside(p: XY, r: &[XY]) -> bool {
    let mut c = false;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (r[i], r[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// je Kontur: kleinste umschließende Kontur (-1 = keine) und Tiefe der Verschachtelung
fn nesting(loops: &[Vec<XY>]) -> Vec<(i64, i64)> {
    let ar: Vec<f64> = loops.iter().map(|l| area(l).abs()).collect();
    let outlines: Vec<Outline> = loops.iter().map(|l| Outline::new(l)).collect();
    let parent: Vec<i64> = loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let mut best: i64 = -1;
            for (j, o) in outlines.iter().enumerate() {
                if j == i || ar[j] <= ar[i] || l.is_empty() || !o.holds(l[0][0], l[0][1]) {
                    continue;
                }
                if best < 0 || ar[j] < ar[best as usize] {
                    best = j as i64;
                }
            }
            best
        })
        .collect();
    (0..loops.len())
        .map(|i| {
            let (mut d, mut k) = (0i64, parent[i]);
            let mut guard = 0;
            while k >= 0 && guard < loops.len() {
                d += 1;
                k = parent[k as usize];
                guard += 1;
            }
            (parent[i], d)
        })
        .collect()
}

fn find_islands(loops: &[Vec<XY>], outer_is_part: bool) -> Vec<(usize, usize)> {
    let n = nesting(loops);
    let mut out = Vec::new();
    for (i, &(parent, _)) in n.iter().enumerate() {
        let parent_is_cutout = parent >= 0 && ((n[parent as usize].1 % 2 == 1) == outer_is_part);
        if parent_is_cutout && loops[i].len() >= 3 {
            out.push((i, parent as usize));
        }
    }
    out
}

/// Für das Fenster: lose Mittelstücke ({loop, hole}), Tiefe jeder Kontur und ob die äußerste Kontur wohl das Teil ist
/// (eine einzige äußerste Kontur, die alles hält, und etwas mindestens zwei Ebenen tief)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // im Fenster als WebAssembly (stencil_islands)
pub fn islands_info(loops: &[Vec<XY>], outer_is_part: bool) -> Value {
    let n = nesting(loops);
    let guess = n.iter().filter(|v| v.1 == 0).count() == 1 && n.iter().any(|v| v.1 >= 2);
    json!({
        "islands": find_islands(loops, outer_is_part).iter().map(|&(l, h)| json!({ "loop": l, "hole": h })).collect::<Vec<_>>(),
        "depth": n.iter().map(|v| v.1).collect::<Vec<_>>(),
        "outerIsPart": guess,
    })
}

fn centroid(r: &[XY]) -> XY {
    let (mut a, mut x, mut y) = (0.0, 0.0, 0.0);
    let n = r.len();
    for i in 0..n {
        let (p, q) = (r[i], r[(i + 1) % n]);
        let f = p[0] * q[1] - q[0] * p[1];
        a += f;
        x += (p[0] + q[0]) * f;
        y += (p[1] + q[1]) * f;
    }
    if a.abs() < 1e-12 {
        let sx = r.iter().fold(0.0, |s, p| s + p[0]);
        let sy = r.iter().fold(0.0, |s, p| s + p[1]);
        return [sx / n as f64, sy / n as f64];
    }
    [x / (3.0 * a), y / (3.0 * a)]
}

fn ray_hits(o: XY, d: XY, r: &[XY]) -> Vec<f64> {
    let mut out = Vec::new();
    let n = r.len();
    for i in 0..n {
        let (a, b) = (r[i], r[(i + 1) % n]);
        let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
        let den = d[0] * ey - d[1] * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = ((a[0] - o[0]) * ey - (a[1] - o[1]) * ex) / den;
        let u = ((a[0] - o[0]) * d[1] - (a[1] - o[1]) * d[0]) / den;
        if t > 1e-9 && u >= 0.0 && u < 1.0 {
            out.push(t);
        }
    }
    v8_sort(&mut out, |x, y| {
        let v = x - y;
        if v < 0.0 {
            -1
        } else if v > 0.0 {
            1
        } else {
            0
        }
    });
    out
}

/// Steg in Richtung `deg`: Richtung, Länge bis in das Material hinter dem Ausschnitt, Breite des Ausschnitts
fn span(c: XY, deg: f64, island: &[XY], hole: &[XY]) -> Option<(XY, f64, f64)> {
    let d = [jsmath::cos((deg * PI) / 180.0), jsmath::sin((deg * PI) / 180.0)];
    let hi = ray_hits(c, d, island);
    let hh = ray_hits(c, d, hole);
    if hi.is_empty() || hh.is_empty() {
        return None;
    }
    let leave = hi[hi.len() - 1];
    let reach = *hh.iter().find(|&&t| t > leave - 1e-9)?;
    Some((d, reach, reach - leave))
}

fn close_ring(r: &[XY]) -> Ring {
    if !r.is_empty() && (r[0][0] != r[r.len() - 1][0] || r[0][1] != r[r.len() - 1][1]) {
        let mut v = r.to_vec();
        v.push(r[0]);
        v
    } else {
        r.to_vec()
    }
}

fn open_ring(r: &[XY]) -> Vec<XY> {
    if r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1] {
        r[..r.len() - 1].to_vec()
    } else {
        r.to_vec()
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BridgeOptions {
    pub width: f64,
    pub count: f64,
    pub angle: Option<f64>,
    pub outer_is_part: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub loops: Vec<Vec<XY>>,
    pub o: BridgeOptions,
}

pub fn bridge_islands(loops: &[Vec<XY>], o: &BridgeOptions) -> Value {
    let mut cutouts: Vec<Value> = Vec::new();
    let mut bridges: Vec<Vec<XY>> = Vec::new();
    let (mut bridged, mut loose) = (0usize, 0usize);
    let width = mx(0.0, o.width);
    let rc = js_round(o.count);
    let count = mx(1.0, mn(4.0, if rc == 0.0 || rc.is_nan() { 1.0 } else { rc }));
    let islands = find_islands(loops, o.outer_is_part);
    if islands.is_empty() || !(width > 0.0) {
        return json!({ "cutouts": [], "bridges": [], "bridged": 0, "loose": islands.len() });
    }
    // Map in der Reihenfolge des ersten Auftretens
    let mut by_hole: Vec<(usize, Vec<usize>)> = Vec::new();
    for &(li, hole) in &islands {
        match by_hole.iter_mut().find(|e| e.0 == hole) {
            Some(e) => e.1.push(li),
            None => by_hole.push((hole, vec![li])),
        }
    }
    for (hole, list) in &by_hole {
        let h = &loops[*hole];
        let mut strips: Vec<Vec<XY>> = Vec::new();
        for &li in list {
            let isl = &loops[li];
            let c = centroid(isl);
            let from = if inside(c, isl) {
                c
            } else {
                [(isl[0][0] + isl[1][0] + isl[2][0]) / 3.0, (isl[0][1] + isl[1][1] + isl[2][1]) / 3.0]
            };
            let first = match o.angle {
                Some(a) if a.is_finite() => a,
                _ => {
                    let (mut best, mut first) = (f64::INFINITY, 90.0);
                    for k in 0..24 {
                        let deg = 90.0 + k as f64 * 15.0;
                        if let Some((_, _, gap)) = span(from, deg, isl, h) {
                            if gap < best - 1e-9 {
                                best = gap;
                                first = deg;
                            }
                        }
                    }
                    first
                }
            };
            let mut k = 0.0;
            while k < count {
                if let Some((d, t1, _)) = span(from, first + (k * 360.0) / count, isl, h) {
                    let len = t1 + width;
                    let (nx, ny) = (-d[1] * width / 2.0, d[0] * width / 2.0);
                    let a = from;
                    let b = [from[0] + d[0] * len, from[1] + d[1] * len];
                    strips.push(vec![[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]]);
                }
                k += 1.0;
            }
        }
        if strips.is_empty() {
            loose += list.len();
            continue;
        }
        let mut subject: Vec<Ring> = vec![close_ring(h)];
        subject.extend(list.iter().map(|&li| close_ring(&loops[li])));
        let mut geoms: Vec<Multi> = vec![vec![subject]];
        geoms.extend(strips.iter().map(|s| vec![vec![close_ring(s)]]));
        let Ok(region) = polyclip::run(Op::Difference, &geoms) else {
            loose += list.len();
            continue;
        };
        let mut rings: Vec<Vec<XY>> = Vec::new();
        let mut lo = 0usize;
        for poly in &region {
            for (k, r) in poly.iter().enumerate() {
                let q = open_ring(r);
                if q.len() >= 3 {
                    rings.push(q);
                    if k > 0 {
                        lo += 1;
                    }
                }
            }
        }
        cutouts.push(json!({ "hole": hole, "islands": list, "rings": rings, "loose": lo }));
        bridges.extend(strips);
        bridged += list.len() - list.len().min(lo);
        loose += list.len().min(lo);
    }
    json!({ "cutouts": cutouts, "bridges": bridges, "bridged": bridged, "loose": loose })
}

#[cfg(test)]
mod tests {
    #[test]
    fn islands_and_guess() {
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let (sheet, hole, mid) = (rect(0.0, 0.0, 100.0, 100.0), rect(20.0, 20.0, 80.0, 80.0), rect(40.0, 40.0, 60.0, 60.0));
        let r = islands_info(&[mid.clone(), sheet.clone(), hole.clone()], true);
        assert_eq!(r["depth"], json!([2, 0, 1]));
        assert_eq!(r["islands"], json!([{ "loop": 0, "hole": 2 }]));
        assert_eq!(r["outerIsPart"], json!(true));
        let r = islands_info(&[hole.clone(), mid.clone()], false);
        assert_eq!(r["outerIsPart"], json!(false));
        assert_eq!(r["islands"], json!([{ "loop": 1, "hole": 0 }]));
        assert_eq!(islands_info(&[hole, mid], true)["islands"], json!([]));
        assert_eq!(islands_info(&[sheet, rect(20.0, 20.0, 80.0, 80.0)], true)["islands"], json!([]));
    }

    use super::*;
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
    fn same_stencil_bridges_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("stencil-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            same(&bridge_islands(&job.loops, &job.o), &c["want"], &format!("{}", c["name"]));
        }
        println!("{} stencils the same as stencilBridge.ts", cases.len());
    }
}
