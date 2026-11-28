//! FORMEN KOMBINIEREN UND ZERSCHNEIDEN – Zwilling von `combine` und `splitByLines` in `src/editor/shapeOps.ts`:
//! Auswahl in Teile (Gruppe oder einzelne Form), Fläche eines Teils nach Gerade/Ungerade (xor), vereinen, abziehen
//! (vom größten Teil), Schnittmenge, zerschneiden mit offenen Linien (Streifen 0,01 mm breit). Formen liest shapes.rs,
//! Flächen verknüpft polyclip.rs. Verglichen wird, was entsteht: entfernte Formen (Kennungen), neue Konturen mit
//! Punkten, außen/innen, gruppiert, Vorlage – ohne die zufälligen Kennungen der neuen Formen.
//! Nur Vergleich (commands.ts); übernommen wird weiter, was das Fenster gerechnet hat. Fälle: `tests/fixtures/shapeops-cases.json.gz`.

use crate::gcodesim::{hypot2, mx};
use crate::polyclip::{self, Multi, Op, Ring};
use crate::nameconnect::in_region;
use crate::shapes::{group_bounds, shape_to_paths, truthy, Pt};
use serde::Deserialize;
use serde_json::{json, Value};

const MM_TO_PIXEL: f64 = 2.0;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub op: String,
    pub shapes: Vec<Value>,
    /// Kachelgröße (Welt-Pixel); NaN kommt aus JSON als null
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub h: Option<f64>,
    #[serde(default)]
    pub score_extra: Value,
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
            out.push(json!({ "pts": pts, "mode": if i == 0 { "outside" } else { "inside" }, "closed": true, "grouped": grouped, "isScore": false, "keep": keep_of(like) }));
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

// ---------- verbinden + anritzen ----------

const STEP: f64 = 0.1 * MM_TO_PIXEL;

fn simplify_run(r: &[Pt]) -> Vec<Pt> {
    if r.len() < 3 {
        return r.to_vec();
    }
    let mut out = vec![r[0]];
    for i in 1..r.len() - 1 {
        let (a, b, c) = (out[out.len() - 1], r[i], r[i + 1]);
        let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        let l = hypot2(c.x - a.x, c.y - a.y);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        if cross.abs() / l > 0.002 * MM_TO_PIXEL {
            out.push(b);
        }
    }
    out.push(r[r.len() - 1]);
    out
}

/// Läufe entlang einer Kontur, für die keep(Mitte) gilt (keepRuns in shapeOps.ts, Schritt 0,1 mm)
fn keep_runs(pts: &[Pt], closed: bool, keep: &dyn Fn(f64, f64) -> bool) -> Vec<Vec<Pt>> {
    let mut seq = pts.to_vec();
    if closed {
        if let Some(&f) = pts.first() {
            seq.push(f);
        }
    }
    let mut runs: Vec<Vec<Pt>> = Vec::new();
    let mut cur: Option<usize> = None;
    for i in 1..seq.len() {
        let (a, b) = (seq[i - 1], seq[i]);
        let n = mx(1.0, (hypot2(b.x - a.x, b.y - a.y) / STEP).ceil());
        let mut k = 0.0;
        while k < n {
            let p = Pt { x: a.x + ((b.x - a.x) * k) / n, y: a.y + ((b.y - a.y) * k) / n };
            let q = Pt { x: a.x + ((b.x - a.x) * (k + 1.0)) / n, y: a.y + ((b.y - a.y) * (k + 1.0)) / n };
            if keep((p.x + q.x) / 2.0, (p.y + q.y) / 2.0) {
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
        let l = runs[runs.len() - 1].clone();
        let e = l[l.len() - 1];
        if hypot2(runs[0][0].x - e.x, runs[0][0].y - e.y) < 1e-6 {
            let mut merged = l;
            merged.extend_from_slice(&runs[0][1..]);
            runs[0] = merged;
            runs.pop();
        }
    }
    runs.iter().map(|r| simplify_run(r)).filter(|r| r.len() >= 2).collect()
}

fn pts_json(p: &[Pt]) -> Value {
    json!(p.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>())
}

pub fn weld_and_score(shapes: &[Value], score_extra: &Value) -> Result<Value, String> {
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
    let union = polyclip::run(Op::Union, &list.iter().map(|x| x.1.clone()).collect::<Vec<_>>())?;
    let mut add = to_shapes(&union, &shapes[list[0].0[0]]);
    let mut scores = 0;
    let union_of = |v: &[Multi]| -> Result<Multi, String> { if v.len() == 1 { Ok(v[0].clone()) } else { polyclip::run(Op::Union, v) } };
    for i in 0..list.len() {
        let below: Vec<Multi> = list[..i].iter().map(|y| y.1.clone()).collect();
        let above: Vec<Multi> = list[i + 1..].iter().map(|y| y.1.clone()).collect();
        if below.is_empty() {
            continue;
        }
        let under = union_of(&below)?;
        let over = if above.is_empty() { None } else { Some(union_of(&above)?) };
        for poly in &list[i].1 {
            for rg in poly {
                let pts: Vec<Pt> = rg.iter().map(|&[x, y]| Pt { x, y }).collect();
                let keep = |x: f64, y: f64| in_region(&under, x, y) && !over.as_ref().is_some_and(|o| in_region(o, x, y));
                for run in keep_runs(&pts, true, &keep) {
                    add.push(json!({ "pts": pts_json(&run), "mode": "on-line", "closed": false, "grouped": false, "isScore": true, "keep": keep_of(score_extra) }));
                    scores += 1;
                }
            }
        }
    }
    let remove: Vec<Value> = list.iter().flat_map(|x| x.0.iter().map(|&i| id_of(&shapes[i]))).collect();
    Ok(json!({ "remove": remove, "add": add, "scores": scores }))
}

// ---------- in Kacheln teilen ----------

/// offene Linie auf ein Rechteck zuschneiden (Liang–Barsky je Abschnitt)
fn clip_open(pts: &[Pt], x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Vec<Pt>> {
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut cur: Vec<Pt> = Vec::new();
    fn close(cur: &mut Vec<Pt>, out: &mut Vec<Vec<Pt>>) {
        if cur.len() >= 2 {
            out.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    }
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let (mut t0, mut t1, mut ok) = (0.0, 1.0, true);
        for (p, q) in [(-dx, a.x - x0), (dx, x1 - a.x), (-dy, a.y - y0), (dy, y1 - a.y)] {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    ok = false;
                    break;
                }
                continue;
            }
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    ok = false;
                    break;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    ok = false;
                    break;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
        if !ok {
            close(&mut cur, &mut out);
            continue;
        }
        let pa = Pt { x: a.x + t0 * dx, y: a.y + t0 * dy };
        let pb = Pt { x: a.x + t1 * dx, y: a.y + t1 * dy };
        let fresh = match cur.last() {
            None => true,
            Some(l) => t0 > 1e-9 || hypot2(l.x - pa.x, l.y - pa.y) > 1e-6,
        };
        if fresh {
            close(&mut cur, &mut out);
            cur.push(pa);
        }
        cur.push(pb);
        if t1 < 1.0 - 1e-9 {
            close(&mut cur, &mut out);
        }
    }
    close(&mut cur, &mut out);
    out
}

pub fn tile_shapes(sel: &[Value], w: f64, h: f64) -> Result<Value, String> {
    let vec: Vec<Value> = sel.iter().filter(|s| s["type"] != "image").cloned().collect();
    let Some(b) = group_bounds(sel) else { return Ok(json!({ "tiles": [], "error": "tile.select" })) };
    if !(w > 0.0) || !(h > 0.0) {
        return Ok(json!({ "tiles": [], "error": "tile.select" }));
    }
    let cols = mx(1.0, ((b.max_x - b.min_x) / w - 1e-6).ceil());
    let rows = mx(1.0, ((b.max_y - b.min_y) / h - 1e-6).ceil());
    if cols * rows > 400.0 {
        return Ok(json!({ "tiles": [], "error": "tile.tooMany" }));
    }
    let mut tiles: Vec<([f64; 4], f64, f64, Vec<Value>)> = Vec::new();
    // Zähler wie in JS (r < rows), NaN ergibt keine Kachel
    let mut rf = 0.0;
    while rf < rows {
        let mut cf = 0.0;
        while cf < cols {
            tiles.push(([b.min_x + cf * w, b.min_y + rf * h, b.min_x + (cf + 1.0) * w, b.min_y + (rf + 1.0) * h], cf, rf, Vec::new()));
            cf += 1.0;
        }
        rf += 1.0;
    }
    for u in units(&vec) {
        let members: Vec<Value> = u.iter().map(|&i| vec[i].clone()).collect();
        let Some(ub) = group_bounds(&members) else { continue };
        if let Some(t) = tiles.iter_mut().find(|t| ub.min_x >= t.0[0] - 1e-6 && ub.max_x <= t.0[2] + 1e-6 && ub.min_y >= t.0[1] - 1e-6 && ub.max_y <= t.0[3] + 1e-6) {
            for m in &members {
                t.3.push(json!({ "copy": id_of(m), "grouped": members.len() > 1 }));
            }
            continue;
        }
        let reg = region(&vec, &u)?;
        let like = &members[0];
        for t in tiles.iter_mut() {
            let [x0, y0, x1, y1] = t.0;
            if ub.max_x < x0 || ub.min_x > x1 || ub.max_y < y0 || ub.min_y > y1 {
                continue;
            }
            if let Some(r) = &reg {
                if !r.is_empty() {
                    let bx = vec![vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]]];
                    let part = polyclip::run(Op::Intersection, &[r.clone(), bx])?;
                    if !part.is_empty() {
                        t.3.extend(to_shapes(&part, like));
                    }
                }
            }
            for s in &members {
                for p in shape_to_paths(s) {
                    if p.closed || p.pts.len() < 2 {
                        continue;
                    }
                    let mode = if truthy(s.get("millingMode")) { s["millingMode"].clone() } else { json!("on-line") };
                    for seg in clip_open(&p.pts, x0, y0, x1, y1) {
                        t.3.push(json!({ "pts": pts_json(&seg), "mode": mode, "closed": false, "grouped": false, "isScore": false, "keep": keep_of(like) }));
                    }
                }
            }
        }
    }
    let tiles: Vec<Value> = tiles.into_iter().map(|(bx, c, r, shapes)| json!({ "col": c, "row": r, "x0": bx[0], "y0": bx[1], "x1": bx[2], "y1": bx[3], "shapes": shapes })).collect();
    Ok(json!({ "tiles": tiles }))
}

pub fn run(job: &Job) -> Result<Value, String> {
    match job.op.as_str() {
        "split" => split_by_lines(&job.shapes),
        "weld" => weld_and_score(&job.shapes, &job.score_extra),
        "tiles" => tile_shapes(&job.shapes, job.w.unwrap_or(f64::NAN), job.h.unwrap_or(f64::NAN)),
        _ => combine(&job.op, &job.shapes),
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
