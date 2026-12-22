//! 3D-KÖRPER AUS DER SKIZZE – Zwilling von `src/editor/body3d.ts`: Scheiben des Körpers aus den Schritten
//! (Aufbauen/Ausschneiden, mit Fase oder Rundung an der Kante), Rauminhalt, Oberkante und der Fräsplan von oben.
//!
//! Folgt dem TypeScript Zeile für Zeile; die Flächen-Verknüpfung ist der Zwilling von polygon-clipping
//! (polyclip.rs), der Versatz der von polyOffset.ts (polyoffset.rs). Nur Vergleich: was angezeigt und gefräst wird,
//! rechnet weiter das Fenster (ui/bodyDialog.ts). Fälle: `tests/fixtures/body3d-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::polyclip::{self, Multi, Op, Poly, Ring};
use crate::polyoffset::offset_polygon;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Edge {
    kind: EdgeKind,
    size: f64,
}
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum EdgeKind {
    Chamfer,
    Round,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Feat {
    op: String,
    z0: f64,
    z1: f64,
    region: Multi,
    #[serde(default)]
    edge: Option<Edge>,
}

#[derive(Clone, Debug)]
pub(crate) struct Slab {
    pub(crate) z0: f64,
    pub(crate) z1: f64,
    pub(crate) region: Multi,
}

type R<T> = Result<T, String>;

fn clip(op: Op, geoms: &[Multi]) -> R<Multi> {
    polyclip::run(op, geoms)
}

fn area(mp: &Multi) -> f64 {
    let mut a = 0.0;
    for poly in mp {
        for (i, r) in poly.iter().enumerate() {
            let mut s = 0.0;
            let n = r.len();
            if n > 0 {
                let mut j = n - 1;
                for k in 0..n {
                    s += r[j][0] * r[k][1] - r[k][0] * r[j][1];
                    j = k;
                }
            }
            a += (if i == 0 { 1.0 } else { -1.0 }) * (s / 2.0).abs();
        }
    }
    a
}

/// Gleiche Fläche? (Unterschied kleiner als 1e-6 mm²)
fn same_region(a: &Multi, b: &Multi) -> R<bool> {
    if a.is_empty() && b.is_empty() {
        return Ok(true);
    }
    if a.is_empty() || b.is_empty() {
        return Ok(false);
    }
    Ok(area(&clip(Op::Xor, &[a.clone(), b.clone()])?) < 1e-6)
}

/// Fläche um d verschieben (d > 0 = größer); Löcher gehen entgegengesetzt mit
fn offset_region(mp: &Multi, d: f64, tol: f64) -> R<Multi> {
    if d.abs() < 1e-9 {
        return Ok(mp.clone());
    }
    let ring = |r: &Ring| -> Vec<[f64; 2]> {
        if r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1] {
            r[..r.len() - 1].to_vec()
        } else {
            r.clone()
        }
    };
    let to_mp = |loops: Vec<Vec<[f64; 2]>>| -> Vec<Poly> {
        loops
            .into_iter()
            .filter(|l| l.len() >= 3)
            .map(|l| {
                let mut r = l.clone();
                r.push(l[0]);
                vec![r]
            })
            .collect()
    };
    let mut out: Multi = Vec::new();
    for poly in mp {
        let Some(ext) = poly.first() else { continue };
        let mut part: Multi = Vec::new();
        for m in to_mp(offset_polygon(&ring(ext), d, tol)) {
            part = if part.is_empty() { vec![m] } else { clip(Op::Union, &[part, vec![m]])? };
        }
        for hole in &poly[1..] {
            let h = to_mp(offset_polygon(&ring(hole), -d, tol));
            if !h.is_empty() && !part.is_empty() {
                let mut geoms = vec![part];
                geoms.extend(h.into_iter().map(|p| vec![p]));
                part = clip(Op::Difference, &geoms)?;
            }
        }
        if !part.is_empty() {
            out = if out.is_empty() { part } else { clip(Op::Union, &[out, part])? };
        }
    }
    Ok(out)
}

/// Wie weit die Kante auf Höhe v zurückspringt: Fase linear, Rundung als Viertelkreis
fn edge_inset(kind: EdgeKind, s: f64, v: f64) -> f64 {
    let t = mx(0.0, mn(s, v));
    if kind == EdgeKind::Chamfer {
        t
    } else {
        s - mx(0.0, s * s - t * t).sqrt()
    }
}

/// Kanten in feine Teilschritte zerlegen (je Stufe höchstens 0,25 mm hoch)
fn expand_edges(feats: &[Feat], rim_top_of: &dyn Fn(&Feat) -> R<f64>) -> R<Vec<Feat>> {
    let mut out: Vec<Feat> = Vec::new();
    for f0 in feats {
        let rt = if f0.op == "cut" && f0.edge.is_some() { rim_top_of(f0)? } else { f64::INFINITY };
        let f = if rt < f0.z1 { Feat { z1: rt, ..f0.clone() } } else { f0.clone() };
        let h = f.z1 - f.z0;
        let Some(e) = f.edge.filter(|e| e.size > 0.0) else {
            out.push(Feat { edge: None, ..f });
            continue;
        };
        if f.region.is_empty() || h <= 1e-6 {
            out.push(Feat { edge: None, ..f });
            continue;
        }
        let s = mn(e.size, h);
        let zb = f.z1 - s;
        if f.op == "join" && zb > f.z0 + 1e-9 {
            out.push(Feat { op: "join".into(), z0: f.z0, z1: zb, region: f.region.clone(), edge: None });
        }
        if f.op == "cut" {
            out.push(Feat { op: "cut".into(), z0: f0.z0, z1: f0.z1, region: f.region.clone(), edge: None });
        }
        let n = mx(3.0, mn(24.0, (s / 0.25).ceil())) as usize;
        for i in 0..n {
            let a = zb + (s * i as f64) / n as f64;
            let b = zb + (s * (i + 1) as f64) / n as f64;
            let d = edge_inset(e.kind, s, (a + b) / 2.0 - zb);
            let region = offset_region(&f.region, if f.op == "join" { -d } else { d }, 0.01)?;
            if !region.is_empty() {
                out.push(Feat { op: f.op.clone(), z0: a, z1: b, region, edge: None });
            }
        }
    }
    Ok(out)
}

/// Höhe der Oberfläche rund um eine Öffnung; -Infinity = dort ist kein Material
fn rim_top(plain: &[Slab], region: &Multi, d: f64) -> R<f64> {
    let band = clip(Op::Difference, &[offset_region(region, mx(0.05, d), 0.01)?, region.clone()])?;
    let a = area(&band);
    if a < 1e-9 {
        return Ok(f64::NEG_INFINITY);
    }
    for s in plain.iter().rev() {
        if area(&clip(Op::Intersection, &[band.clone(), s.region.clone()])?) >= 0.5 * a {
            return Ok(s.z1);
        }
    }
    Ok(f64::NEG_INFINITY)
}

/// Scheiben des Körpers (von unten nach oben), leere weggelassen
pub(crate) fn slabs(feats0: &[Feat]) -> R<Vec<Slab>> {
    let plain_feats: Vec<Feat> = feats0.iter().map(|f| Feat { edge: None, ..f.clone() }).collect();
    let expanded;
    let feats: &[Feat] = if feats0.iter().any(|f| f.edge.is_some()) {
        let plain = slabs(&plain_feats)?;
        expanded = expand_edges(feats0, &|f: &Feat| rim_top(&plain, &f.region, f.edge.map(|e| e.size).unwrap_or(0.0)))?;
        &expanded
    } else {
        feats0
    };
    let usable: Vec<&Feat> = feats.iter().filter(|f| f.z1 - f.z0 > 1e-6 && !f.region.is_empty()).collect();
    // [...new Set(…)].sort((a, b) => a - b)
    let mut levels: Vec<f64> = Vec::new();
    for f in &usable {
        for z in [f.z0, f.z1] {
            if !levels.contains(&z) {
                levels.push(z);
            }
        }
    }
    levels.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Slab> = Vec::new();
    for i in 0..levels.len().saturating_sub(1) {
        let (a, b) = (levels[i], levels[i + 1]);
        let mid = (a + b) / 2.0;
        let mut region: Multi = Vec::new();
        for f in &usable {
            if f.z0 > mid || f.z1 < mid {
                continue;
            }
            region = if f.op == "join" {
                if region.is_empty() { f.region.clone() } else { clip(Op::Union, &[region, f.region.clone()])? }
            } else if region.is_empty() {
                region
            } else {
                clip(Op::Difference, &[region, f.region.clone()])?
            };
        }
        if region.is_empty() || area(&region) < 1e-9 {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if (last.z1 - a).abs() < 1e-9 && same_region(&last.region, &region)? {
                last.z1 = b;
                continue;
            }
        }
        out.push(Slab { z0: a, z1: b, region });
    }
    Ok(out)
}

fn open_ring(r: &Ring) -> Ring {
    if r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1] {
        r[..r.len() - 1].to_vec()
    } else {
        r.clone()
    }
}

/// Fräs-Formen aus den Schritten des Körpers (von oben, Oberkante = Z 0), wie `millPlan`
fn mill_plan(feats: &[Feat], eps: f64) -> R<Value> {
    let plain: Vec<Feat> = feats.iter().map(|f| Feat { edge: None, ..f.clone() }).collect();
    let s = slabs(&plain)?;
    if s.is_empty() {
        return Ok(json!({ "ops": [], "height": 0, "bottom": 0, "inner": 0, "raised": 0, "rounds": 0, "edgeLow": 0 }));
    }
    let (bottom, top) = (s[0].z0, s[s.len() - 1].z1);
    let height = top - bottom;
    let mut foot = s[0].region.clone();
    for x in &s[1..] {
        foot = clip(Op::Union, &[foot, x.region.clone()])?;
    }
    let mut ops: Vec<Value> = Vec::new();
    for poly in &foot {
        for (i, ring) in poly.iter().enumerate() {
            ops.push(json!({ "mode": if i == 0 { "outside" } else { "inside" }, "depth": height, "ring": open_ring(ring) }));
        }
    }
    let mut n = 0;
    for i in 1..s.len() {
        let a = s[i].z0;
        if a <= bottom + eps {
            continue;
        }
        let mut above = s[i].region.clone();
        for x in &s[i + 1..] {
            above = clip(Op::Union, &[above, x.region.clone()])?;
        }
        let free = clip(Op::Difference, &[foot.clone(), above.clone()])?;
        if area(&free) < 1e-6 {
            continue;
        }
        let depth = top - a;
        for poly in &free {
            let key = format!("p{n}");
            n += 1;
            ops.push(json!({ "mode": "pocket", "depth": depth, "ring": open_ring(&poly[0]), "key": key }));
            for hole in &poly[1..] {
                let hp: Multi = vec![vec![hole.clone()]];
                if area(&clip(Op::Intersection, &[hp, above.clone()])?) < 1e-6 {
                    continue;
                }
                ops.push(json!({ "mode": "outside", "depth": depth, "ring": open_ring(hole), "islandOf": key }));
            }
        }
    }
    let (mut inner, mut raised) = (0, 0);
    for i in 0..s.len() - 1 {
        if area(&clip(Op::Difference, &[s[i + 1].region.clone(), s[i].region.clone()])?) > 1e-6 {
            inner += 1;
        }
    }
    let first_join = feats.iter().position(|f| f.op == "join" && !f.region.is_empty() && f.z1 - f.z0 > eps);
    for (i, f) in feats.iter().enumerate() {
        if f.op == "join" && Some(i) != first_join && !f.region.is_empty() && f.z1 - f.z0 > eps && f.z0 > bottom + eps {
            raised += 1;
        }
    }
    let (mut rounds, mut edge_low) = (0, 0);
    let outline: Multi = foot.iter().map(|poly| vec![poly[0].clone()]).collect();
    for f in feats {
        let Some(e) = f.edge.filter(|e| e.size > 0.0) else { continue };
        if f.region.is_empty() {
            continue;
        }
        if e.kind == EdgeKind::Round {
            rounds += 1;
            continue;
        }
        let at_top = if f.op == "cut" { f.z1 >= top - eps && (rim_top(&s, &f.region, e.size)? - top).abs() <= eps } else { (f.z1 - top).abs() <= eps };
        if !at_top {
            edge_low += 1;
            continue;
        }
        let ar = clip(Op::Intersection, &[f.region.clone(), outline.clone()])?;
        let outer = if f.op == "join" { 1.0 } else { -1.0 };
        for poly in &ar {
            for (k, ring) in poly.iter().enumerate() {
                ops.push(json!({ "mode": "chamfer", "depth": 0, "ring": open_ring(ring), "width": e.size, "side": if k == 0 { outer } else { -outer } }));
            }
        }
    }
    let ops: Vec<Value> = ops.into_iter().filter(|o| o["ring"].as_array().is_some_and(|r| r.len() >= 3)).collect();
    Ok(json!({ "ops": ops, "height": height, "bottom": bottom, "inner": inner, "raised": raised, "rounds": rounds, "edgeLow": edge_low }))
}

#[derive(Deserialize)]
pub struct Job {
    pub(crate) feats: Vec<Feat>,
}

/// Scheiben (mit Kanten), Rauminhalt, Oberkante und Fräsplan – wie `bodySummary` in src/editor/body3dRust.ts
pub fn run(job: &Job) -> Value {
    let res = (|| -> R<Value> {
        let s = slabs(&job.feats)?;
        let volume = s.iter().fold(0.0, |v, x| v + area(&x.region) * (x.z1 - x.z0));
        let top = s.last().map(|x| x.z1).unwrap_or(0.0);
        Ok(json!({
            "slabs": s.iter().map(|x| json!({ "z0": x.z0, "z1": x.z1, "region": x.region })).collect::<Vec<_>>(),
            "volume": volume, "top": top, "plan": mill_plan(&job.feats, 1e-6)?,
        }))
    })();
    res.unwrap_or_else(|e| json!({ "error": e }))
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
    fn same_bodies_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/body3d-cases.json.gz")).unwrap();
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
}
