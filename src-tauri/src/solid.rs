//! KÖRPER FÜR DEN 3D-DRUCK – Zwilling von `src/view3d/solid.ts`: Fläche der Formen (gerade/ungerade), Fläche zu einem
//! Körper hochziehen (Wände, Deckel und Boden über earcut.rs), Grundkörper mit Vertiefungen und Erhebungen; dazu die
//! Dreiecke des 3D-Körpers aus der Skizze (bodyShells aus body3d.ts).
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: exportiert wird weiter, was das Fenster rechnet
//! (stlExportDialog.ts, bodyDialog.ts). Fälle: `tests/fixtures/solid-cases.json.gz`.

use crate::body3d;
use crate::earcut::earcut;
use crate::gcodesim::hypot2;
use crate::polyclip::{self, Multi, Op, Poly};
use crate::shapes::shape_to_paths;
use serde::Deserialize;
use serde_json::{json, Value};

const MM_TO_PIXEL: f64 = 2.0;
type R<T> = Result<T, String>;

/// Fläche der geschlossenen Formen nach Gerade/Ungerade (innere Konturen = Löcher)
pub fn region_of(shapes: &[Value]) -> R<Multi> {
    let mut rings: Vec<Poly> = Vec::new();
    for s in shapes {
        for p in shape_to_paths(s) {
            if p.closed && p.pts.len() >= 3 {
                rings.push(vec![p.pts.iter().map(|q| [q.x / MM_TO_PIXEL, q.y / MM_TO_PIXEL]).collect()]);
            }
        }
    }
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    if rings.len() == 1 {
        return Ok(vec![rings.remove(0)]);
    }
    let geoms: Vec<Multi> = rings.into_iter().map(|r| vec![r]).collect();
    polyclip::run(Op::Xor, &geoms)
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    if n == 0 {
        return 0.0;
    }
    let mut j = n - 1;
    for i in 0..n {
        a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
        j = i;
    }
    a / 2.0
}

/// Fläche zu einem Körper von z0 bis z1
pub fn extrude_region(mp: &Multi, z0: f64, z1: f64, out: &mut Vec<f64>) {
    if !(z1 - z0 > 1e-4) {
        return;
    }
    for poly in mp {
        let (mut flat, mut holes): (Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new());
        for (ri, ring0) in poly.iter().enumerate() {
            let mut r: Vec<[f64; 2]> = if ring0.len() > 1 && ring0[0][0] == ring0[ring0.len() - 1][0] && ring0[0][1] == ring0[ring0.len() - 1][1] {
                ring0[..ring0.len() - 1].to_vec()
            } else {
                ring0.clone()
            };
            if r.len() < 3 {
                continue;
            }
            // außen gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn → Wände zeigen immer nach außen
            if (ring_area(&r) > 0.0) != (ri == 0) {
                r.reverse();
            }
            if ri > 0 {
                holes.push(flat.len() / 2);
            }
            for &[x, y] in &r {
                flat.push(x);
                flat.push(y);
            }
            for i in 0..r.len() {
                let ([ax, ay], [bx, by]) = (r[i], r[(i + 1) % r.len()]);
                if hypot2(bx - ax, by - ay) < 1e-9 {
                    continue;
                }
                out.extend_from_slice(&[ax, ay, z0, bx, by, z0, bx, by, z1, ax, ay, z0, bx, by, z1, ax, ay, z1]);
            }
        }
        if flat.len() < 6 {
            continue;
        }
        let tri = earcut(&flat, &holes, 2);
        let mut k = 0;
        while k + 2 < tri.len() {
            let (a, mut b, mut c) = (tri[k], tri[k + 1], tri[k + 2]);
            let cr = (flat[b * 2] - flat[a * 2]) * (flat[c * 2 + 1] - flat[a * 2 + 1]) - (flat[b * 2 + 1] - flat[a * 2 + 1]) * (flat[c * 2] - flat[a * 2]);
            k += 3;
            if cr.abs() < 1e-12 {
                continue;
            }
            if cr < 0.0 {
                std::mem::swap(&mut b, &mut c);
            }
            out.extend_from_slice(&[flat[a * 2], flat[a * 2 + 1], z1, flat[b * 2], flat[b * 2 + 1], z1, flat[c * 2], flat[c * 2 + 1], z1]);
            out.extend_from_slice(&[flat[a * 2], flat[a * 2 + 1], z0, flat[c * 2], flat[c * 2 + 1], z0, flat[b * 2], flat[b * 2 + 1], z0]);
        }
    }
}

fn diff(a: &Multi, b: &Multi) -> R<Multi> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a.clone(), b.clone()])
    } else {
        Ok(a.clone())
    }
}
fn inter(a: &Multi, b: &Multi) -> R<Multi> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Intersection, &[a.clone(), b.clone()])
    } else {
        Ok(Vec::new())
    }
}
fn union(list: &[Multi]) -> R<Multi> {
    let l: Vec<Multi> = list.iter().filter(|m| !m.is_empty()).cloned().collect();
    if l.len() > 1 {
        polyclip::run(Op::Union, &l)
    } else {
        Ok(l.into_iter().next().unwrap_or_default())
    }
}

#[derive(Deserialize)]
pub struct Part {
    kind: String,
    value: f64,
    shapes: Vec<Value>,
}

/// Alle Gruppen zu Körpern (buildSolid): [(Art, Dreiecke)]
pub fn build_solid(parts: &[Part]) -> R<Vec<(String, Vec<f64>)>> {
    let pick = |k: &str| -> R<Vec<(f64, Multi)>> {
        let mut v = Vec::new();
        for p in parts.iter().filter(|p| p.kind == k && p.value > 0.0) {
            let r = region_of(&p.shapes)?;
            if !r.is_empty() {
                v.push((p.value, r));
            }
        }
        Ok(v)
    };
    let (bodies, recesses, raises) = (pick("body")?, pick("recess")?, pick("raise")?);
    let mut shells: Vec<(String, Vec<f64>)> = Vec::new();
    let all_rec = union(&recesses.iter().map(|r| r.1.clone()).collect::<Vec<_>>())?;
    for (h, r) in &bodies {
        let mut tris = Vec::new();
        extrude_region(&diff(r, &all_rec)?, 0.0, *h, &mut tris);
        let mut done: Multi = Vec::new();
        for (d, rc) in &recesses {
            let here = diff(&inter(r, rc)?, &done)?;
            done = union(&[done, rc.clone()])?;
            if h - d > 0.05 {
                extrude_region(&here, 0.0, h - d, &mut tris);
            }
        }
        shells.push(("body".into(), tris));
    }
    let all_body = union(&bodies.iter().map(|b| b.1.clone()).collect::<Vec<_>>())?;
    for (rh, rr) in &raises {
        let mut tris = Vec::new();
        for (h, r) in &bodies {
            extrude_region(&inter(rr, r)?, 0.0, h + rh, &mut tris);
        }
        extrude_region(&diff(rr, &all_body)?, 0.0, *rh, &mut tris);
        shells.push(("raise".into(), tris));
    }
    Ok(shells.into_iter().filter(|s| !s.1.is_empty()).collect())
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// STL für den 3D-Druck aus Gruppen von Formen
    #[serde(rename = "solid")]
    Solid { parts: Vec<Part> },
    /// Dreiecke des 3D-Körpers aus der Skizze (bodyShells)
    #[serde(rename = "body")]
    Body {
        #[serde(flatten)]
        job: body3d::Job,
    },
}

pub fn run(job: &Job) -> Value {
    let shells = match job {
        Job::Solid { parts } => build_solid(parts),
        Job::Body { job } => (|| -> R<Vec<(String, Vec<f64>)>> {
            let mut tris = Vec::new();
            for s in body3d::slabs(&job.feats)? {
                extrude_region(&s.region, s.z0, s.z1, &mut tris);
            }
            Ok(if tris.is_empty() { Vec::new() } else { vec![("body".into(), tris)] })
        })(),
    };
    match shells {
        Ok(s) => json!(s.into_iter().map(|(kind, tris)| json!({ "kind": kind, "tris": tris })).collect::<Vec<_>>()),
        Err(e) => json!({ "error": e }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn same_solids_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/solid-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    #[test]
    fn earcut_square_with_hole() {
        let data = [0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0, 2.0, 2.0, 2.0, 8.0, 8.0, 8.0, 8.0, 2.0];
        let t = earcut(&data, &[4], 2);
        assert_eq!(t.len(), 24);
    }
}
