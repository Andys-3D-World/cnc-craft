//! FORMEN KOMBINIEREN UND ZERSCHNEIDEN – Zwilling von `combine` und `splitByLines` in `src/editor/shapeOps.ts`:
//! Auswahl in Teile (Gruppe oder einzelne Form), Fläche eines Teils nach Gerade/Ungerade (xor), vereinen, abziehen
//! (vom größten Teil), Schnittmenge, zerschneiden mit offenen Linien (Streifen 0,01 mm breit). Formen liest shapes.rs,
//! Flächen verknüpft polyclip.rs. Verglichen wird, was entsteht: entfernte Formen (Kennungen), neue Konturen mit
//! Punkten, außen/innen, gruppiert, Vorlage – ohne die zufälligen Kennungen der neuen Formen.
//! Nur Vergleich (commands.ts); übernommen wird weiter, was das Fenster gerechnet hat. Fälle: `tests/fixtures/shapeops-cases.json.gz`.

use crate::gcodesim::hypot2;
use crate::polyclip::{self, Multi, Op, Ring};
use crate::shapes::{shape_to_paths, Pt};
use serde::Deserialize;
use serde_json::{json, Value};

const MM_TO_PIXEL: f64 = 2.0;

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub op: String,
    pub shapes: Vec<Value>,
}

fn key_of(s: &Value) -> String {
    let g = &s["groupId"];
    let truthy = match g {
        Value::String(x) => !x.is_empty(),
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0 && !v.is_nan()),
        _ => true,
    };
    let v = if truthy { g } else { &s["id"] };
    match v {
        Value::String(x) => x.clone(),
        other => other.to_string(),
    }
}

/// Auswahl in Teile (Reihenfolge des ersten Auftretens wie eine Map)
fn units(shapes: &[Value]) -> Vec<Vec<usize>> {
    let mut keys: Vec<String> = Vec::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        let k = key_of(s);
        match keys.iter().position(|x| *x == k) {
            Some(j) => out[j].push(i),
            None => {
                keys.push(k);
                out.push(vec![i]);
            }
        }
    }
    out
}

fn ring_of(pts: &[Pt]) -> Ring {
    pts.iter().map(|p| [p.x, p.y]).collect()
}

/// Fläche eines Teils: geschlossene Konturen nach Gerade/Ungerade
fn region(shapes: &[Value], members: &[usize]) -> Result<Option<Multi>, String> {
    let mut rings: Vec<Multi> = Vec::new();
    for &i in members {
        for p in shape_to_paths(&shapes[i]) {
            if p.closed && p.pts.len() >= 3 {
                rings.push(vec![vec![ring_of(&p.pts)]]);
            }
        }
    }
    if rings.is_empty() {
        return Ok(None);
    }
    if rings.len() == 1 {
        return Ok(Some(rings.remove(0)));
    }
    Ok(Some(polyclip::run(Op::Xor, &rings)?))
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
        j = i;
    }
    a / 2.0
}

fn mp_area(m: &Multi) -> f64 {
    m.iter().fold(0.0, |s, poly| s + poly.iter().enumerate().fold(0.0, |t, (i, r)| t + (if i > 0 { -1.0 } else { 1.0 }) * ring_area(r).abs()))
}

fn id_of(s: &Value) -> Value {
    s["id"].clone()
}

/// Eigenschaften, die das Ergebnis von der Vorlage übernimmt (KEEP in shapeOps.ts; createPolyline setzt Tiefe −2)
fn keep_of(like: &Value) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("millingDepth".into(), json!(-2.0));
    for k in ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"] {
        if let Some(v) = like.get(k) {
            m.insert(k.into(), v.clone());
        }
    }
    Value::Object(m)
}

/// toShapes ohne Kennungen: je Ring Punkte, außen/innen, gruppiert, Vorlage
fn to_shapes(m: &Multi, like: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for poly in m {
        let grouped = poly.len() > 1;
        for (i, r) in poly.iter().enumerate() {
            let closed_twice = r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1];
            let pts: &[[f64; 2]] = if closed_twice { &r[..r.len() - 1] } else { r };
            if pts.len() < 3 {
                continue;
            }
            out.push(json!({ "pts": pts, "mode": if i == 0 { "outside" } else { "inside" }, "grouped": grouped, "keep": keep_of(like) }));
        }
    }
    out
}

fn err(key: &str) -> Value {
    json!({ "error": key, "remove": [], "add": [] })
}

pub fn combine(op: &str, shapes: &[Value]) -> Result<Value, String> {
    let mut list: Vec<(Vec<usize>, Multi)> = Vec::new();
    for u in units(shapes) {
        if let Some(r) = region(shapes, &u)? {
            if !r.is_empty() {
                list.push((u, r));
            }
        }
    }
    if list.len() < 2 {
        return Ok(err("ops.needTwo"));
    }
    let mut like = list[0].0[0];
    let res = if op == "union" {
        polyclip::run(Op::Union, &list.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?
    } else if op == "intersect" {
        polyclip::run(Op::Intersection, &list.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?
    } else {
        let mut base = 0;
        for (i, x) in list.iter().enumerate().skip(1) {
            if mp_area(&x.1) > mp_area(&list[base].1) {
                base = i;
            }
        }
        like = list[base].0[0];
        let mut g = vec![list[base].1.clone()];
        g.extend(list.iter().enumerate().filter(|(i, _)| *i != base).map(|(_, x)| x.1.clone()));
        polyclip::run(Op::Difference, &g)?
    };
    if res.is_empty() {
        return Ok(err(if op == "intersect" { "ops.noOverlap" } else { "ops.empty" }));
    }
    let remove: Vec<Value> = list.iter().flat_map(|x| x.0.iter().map(|&i| id_of(&shapes[i]))).collect();
    Ok(json!({ "remove": remove, "add": to_shapes(&res, &shapes[like]) }))
}

/// schmale Fläche entlang einer offenen Linie
fn strip(pts: &[Pt], w: f64) -> Result<Multi, String> {
    let mut quads: Vec<Multi> = Vec::new();
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let l = hypot2(b.x - a.x, b.y - a.y);
        if l < 1e-9 {
            continue;
        }
        let (ux, uy) = ((b.x - a.x) / l, (b.y - a.y) / l);
        let (nx, ny, ex, ey) = ((-uy * w) / 2.0, (ux * w) / 2.0, (ux * w) / 2.0, (uy * w) / 2.0);
        quads.push(vec![vec![vec![
            [a.x - ex + nx, a.y - ey + ny],
            [b.x + ex + nx, b.y + ey + ny],
            [b.x + ex - nx, b.y + ey - ny],
            [a.x - ex - nx, a.y - ey - ny],
        ]]]);
    }
    if quads.is_empty() {
        return Ok(Vec::new());
    }
    if quads.len() == 1 {
        return Ok(quads.remove(0));
    }
    polyclip::run(Op::Union, &quads)
}

pub fn split_by_lines(shapes: &[Value]) -> Result<Value, String> {
    let is_cutter: Vec<bool> = shapes.iter().map(|s| shape_to_paths(s).iter().any(|p| !p.closed)).collect();
    if !is_cutter.iter().any(|&c| c) {
        return Ok(err("ops.needCutLine"));
    }
    let targets: Vec<Value> = shapes.iter().zip(&is_cutter).filter(|(_, &c)| !c).map(|(s, _)| s.clone()).collect();
    let mut list: Vec<(Vec<usize>, Multi)> = Vec::new();
    for u in units(&targets) {
        if let Some(r) = region(&targets, &u)? {
            if !r.is_empty() {
                list.push((u, r));
            }
        }
    }
    if list.is_empty() {
        return Ok(err("ops.needClosed"));
    }
    let w = 0.01 * MM_TO_PIXEL;
    let mut knives: Vec<Multi> = Vec::new();
    for (s, _) in shapes.iter().zip(&is_cutter).filter(|(_, &c)| c) {
        for p in shape_to_paths(s).iter().filter(|p| !p.closed) {
            let k = strip(&p.pts, w)?;
            if !k.is_empty() {
                knives.push(k);
            }
        }
    }
    if knives.is_empty() {
        return Ok(err("ops.needCutLine"));
    }
    let knife = if knives.len() == 1 { knives.remove(0) } else { polyclip::run(Op::Union, &knives)? };
    let (mut remove, mut add): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    for (u, r) in &list {
        let res = polyclip::run(Op::Difference, &[r.clone(), knife.clone()])?;
        if res.len() < 2 {
            continue;
        }
        remove.extend(u.iter().map(|&i| id_of(&targets[i])));
        add.extend(to_shapes(&res, &targets[u[0]]));
    }
    if add.is_empty() {
        return Ok(err("ops.notThrough"));
    }
    remove.extend(shapes.iter().zip(&is_cutter).filter(|(_, &c)| c).map(|(s, _)| id_of(s)));
    Ok(json!({ "remove": remove, "add": add }))
}

pub fn run(job: &Job) -> Result<Value, String> {
    if job.op == "split" {
        split_by_lines(&job.shapes)
    } else {
        combine(&job.op, &job.shapes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_shape_ops_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("shapeops-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = run(&job).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} shape operations the same as shapeOps.ts", cases.len());
    }
}
