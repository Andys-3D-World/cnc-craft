//! FORMEN KOMBINIEREN UND ZERSCHNEIDEN – Zwilling von `combine` und `splitByLines` in `src/editor/shapeOps.ts`:
//! Auswahl in Teile (Gruppe oder einzelne Form), Fläche eines Teils nach Gerade/Ungerade (xor), vereinen, abziehen
//! (vom größten Teil), Schnittmenge, zerschneiden mit offenen Linien (Streifen 0,01 mm breit). Formen liest shapes.rs,
//! Flächen verknüpft polyclip.rs. Verglichen wird, was entsteht: entfernte Formen (Kennungen), neue Konturen mit
//! Punkten, außen/innen, gruppiert, Vorlage – ohne die zufälligen Kennungen der neuen Formen.
//! Dazu: verbinden und anritzen, in Kacheln teilen, Ecken abrunden/abschrägen, Musterfüllung.
//! Nur Vergleich (commands.ts); übernommen wird weiter, was das Fenster gerechnet hat. Fälle: `tests/fixtures/shapeops-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use crate::polyclip::{self, Multi, Op, Ring};
use crate::edgerows::EdgeRows;
use crate::nameconnect::{bounds, in_region};
use crate::shapes::{convert_to_polyline, group_bounds, shape_to_paths, translate_shape, truthy, update_polyline_bounds, Pt};
use std::collections::HashMap;
use std::f64::consts::PI;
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
    /// Ecken abrunden: Radius (Welt-Pixel), Fase statt Bogen
    #[serde(default)]
    pub r: Option<f64>,
    #[serde(default)]
    pub chamfer: bool,
    /// Musterfüllung
    #[serde(default)]
    pub o: Option<PatternOptions>,
    /// Musterfüllung als Plan (für das Übernehmen im Fenster): Kennungen des Motivs, je ganze Kopie nur die Verschiebung
    /// `{ "copy": { dx, dy } }`, die Stücke am Rand als Konturen wie bei combine – statt der Zusammenfassung zum Vergleichen
    #[serde(default)]
    pub plan: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PatternOptions {
    pub gap_x: f64,
    pub gap_y: f64,
    pub brick: bool,
    pub clip: bool,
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
pub(crate) fn units(shapes: &[Value]) -> Vec<Vec<usize>> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        let j = *at.entry(key_of(s)).or_insert(out.len());
        if j == out.len() {
            out.push(vec![]);
        }
        out[j].push(i);
    }
    out
}

fn ring_of(pts: &[Pt]) -> Ring {
    pts.iter().map(|p| [p.x, p.y]).collect()
}

/// Fläche eines Teils: geschlossene Konturen nach Gerade/Ungerade
pub(crate) fn region(shapes: &[Value], members: &[usize]) -> Result<Option<Multi>, String> {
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

pub(crate) fn mp_area(m: &Multi) -> f64 {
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
    // nur Teile, die an dieses heranreichen, können über oder unter seinem Rand liegen
    let boxes: Vec<_> = list.iter().map(|x| bounds(&x.1)).collect();
    let rows = |m: &Multi| EdgeRows::new(m.iter().flatten().map(Vec::as_slice));
    for i in 0..list.len() {
        let b = &boxes[i];
        let near = |j: &usize| {
            let o = &boxes[*j];
            o.x0 <= b.x1 + 0.1 && b.x0 <= o.x1 + 0.1 && o.y0 <= b.y1 + 0.1 && b.y0 <= o.y1 + 0.1
        };
        let below: Vec<Multi> = (0..i).filter(near).map(|j| list[j].1.clone()).collect();
        if below.is_empty() {
            continue;
        }
        let above: Vec<Multi> = (i + 1..list.len()).filter(near).map(|j| list[j].1.clone()).collect();
        let under = rows(&union_of(&below)?);
        let over = if above.is_empty() { None } else { Some(rows(&union_of(&above)?)) };
        for poly in &list[i].1 {
            for rg in poly {
                let pts: Vec<Pt> = rg.iter().map(|&[x, y]| Pt { x, y }).collect();
                let keep = |x: f64, y: f64| under.inside(x, y) && !over.as_ref().is_some_and(|o| o.inside(x, y));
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
pub(crate) fn clip_open(pts: &[Pt], x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Vec<Pt>> {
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

// ---------- Ecken abrunden / abschrägen ----------

fn xy_of(v: &Value) -> Pt {
    Pt { x: v["x"].as_f64().unwrap_or(f64::NAN), y: v["y"].as_f64().unwrap_or(f64::NAN) }
}

/// Jede echte Ecke (Knick über 12°) einer geschlossenen Polylinie bekommt einen Bogen mit Radius r (bzw. eine Fase)
pub fn round_corners(s: &mut Value, r: f64, chamfer: bool) -> usize {
    if s["type"] == "rect" {
        convert_to_polyline(s);
    }
    let pts: Vec<Pt> = s["points"].as_array().map(|a| a.iter().map(xy_of).collect()).unwrap_or_default();
    if s["type"] != "polyline" || !truthy(s.get("closed")) || pts.len() < 3 {
        return 0;
    }
    let n = pts.len();
    let mut out: Vec<Pt> = Vec::new();
    let mut changed = 0;
    for i in 0..n {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (l1, l2) = (hypot2(a.x - b.x, a.y - b.y), hypot2(c.x - b.x, c.y - b.y));
        if l1 < 1e-9 || l2 < 1e-9 {
            out.push(b);
            continue;
        }
        let u1 = Pt { x: (a.x - b.x) / l1, y: (a.y - b.y) / l1 };
        let u2 = Pt { x: (c.x - b.x) / l2, y: (c.y - b.y) / l2 };
        let inner = jsmath::acos(mx(-1.0, mn(1.0, u1.x * u2.x + u1.y * u2.y)));
        if PI - inner < (12.0 * PI) / 180.0 {
            out.push(b);
            continue;
        }
        let half = inner / 2.0;
        // Abstand der Berührpunkte von der Ecke
        let d = mn(mn(if chamfer { r } else { r / jsmath::tan(half) }, l1 / 2.0), l2 / 2.0);
        if d < 1e-6 {
            out.push(b);
            continue;
        }
        let t1 = Pt { x: b.x + u1.x * d, y: b.y + u1.y * d };
        let t2 = Pt { x: b.x + u2.x * d, y: b.y + u2.y * d };
        changed += 1;
        if chamfer {
            out.push(t1);
            out.push(t2);
            continue;
        }
        let rr = d * jsmath::tan(half);
        let bis = Pt { x: u1.x + u2.x, y: u1.y + u2.y };
        let bl = hypot2(bis.x, bis.y);
        let bl = if bl == 0.0 || bl.is_nan() { 1.0 } else { bl };
        let cx = b.x + (bis.x / bl) * (rr / jsmath::sin(half));
        let cy = b.y + (bis.y / bl) * (rr / jsmath::sin(half));
        let (a0, a1) = (jsmath::atan2(t1.y - cy, t1.x - cx), jsmath::atan2(t2.y - cy, t2.x - cx));
        let mut sweep = a1 - a0;
        while sweep > PI {
            sweep -= 2.0 * PI;
        }
        while sweep < -PI {
            sweep += 2.0 * PI;
        }
        let tol = 0.01 * MM_TO_PIXEL;
        let steps = mx(3.0, (sweep.abs() / (2.0 * jsmath::acos(mx(-1.0, 1.0 - tol / mx(rr, tol))))).ceil());
        let mut k = 0.0;
        while k <= steps {
            let t = a0 + (sweep * k) / steps;
            out.push(Pt { x: cx + rr * jsmath::cos(t), y: cy + rr * jsmath::sin(t) });
            k += 1.0;
        }
    }
    if changed == 0 {
        return 0;
    }
    if let Some(m) = s.as_object_mut() {
        m.insert("points".into(), json!(out.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>()));
        m.shift_remove("bez");
        m.shift_remove("tabPts");
        if m.get("tabMode").and_then(|v| v.as_str()) == Some("manual") {
            m.insert("tabMode".into(), json!("auto"));
        }
    }
    update_polyline_bounds(s);
    changed
}

/// Was nach dem Abrunden in der Auswahl steht (fillet in shapeOpsRust.ts)
fn fillet(shapes: &[Value], r: f64, chamfer: bool) -> Value {
    let rows: Vec<Value> = shapes
        .iter()
        .map(|s0| {
            let mut s = s0.clone();
            let n = round_corners(&mut s, r, chamfer);
            let g = |k: &str| s.get(k).cloned().unwrap_or(Value::Null);
            let pts = s["points"].as_array().map(|a| json!(a.iter().map(|p| [p["x"].clone(), p["y"].clone()]).collect::<Vec<_>>())).unwrap_or(Value::Null);
            json!({ "id": g("id"), "n": n, "type": g("type"), "closed": truthy(s.get("closed")), "pts": pts, "box": [g("x"), g("y"), g("w"), g("h")],
                "bez": s.get("bez").is_some(), "tabPts": s.get("tabPts").is_some(), "tabMode": g("tabMode") })
        })
        .collect();
    json!(rows)
}

// ---------- Musterfüllung ----------

/// eine neue Form im Muster: Art, Pfade, Fräsart, gruppiert, übernommene Eigenschaften
fn pattern_entry(s: &Value) -> Value {
    let paths: Vec<Value> = shape_to_paths(s).iter().map(|p| json!({ "pts": p.pts.iter().map(|q| [q.x, q.y]).collect::<Vec<_>>(), "closed": p.closed })).collect();
    let mut keep = serde_json::Map::new();
    for k in ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"] {
        if let Some(v) = s.get(k) {
            keep.insert(k.into(), v.clone());
        }
    }
    json!({ "type": s["type"].clone(), "paths": paths, "mode": s.get("millingMode").cloned().unwrap_or(Value::Null), "grouped": truthy(s.get("groupId")), "keep": keep })
}

/// to_shapes-Eintrag als neue Polylinie (wie createPolyline): Pfad = die Punkte, geschlossen
fn pattern_poly(e: &Value) -> Value {
    json!({ "type": "polyline", "paths": [{ "pts": e["pts"].clone(), "closed": true }], "mode": e["mode"].clone(), "grouped": e["grouped"].clone(), "keep": e["keep"].clone() })
}

fn pat_err(key: &str) -> Value {
    json!({ "error": key, "add": [] })
}

/// Die größte geschlossene Form (mit ihrer Gruppe) ist die Fläche, der Rest ist das Motiv; Kopien im Raster
pub fn pattern_fill(sel: &[Value], o: &PatternOptions, plan: bool) -> Result<Value, String> {
    let mut us: Vec<(Vec<usize>, Option<Multi>)> = Vec::new();
    for u in units(sel) {
        let r = region(sel, &u)?;
        us.push((u, r));
    }
    let closed: Vec<usize> = (0..us.len()).filter(|&i| us[i].1.as_ref().is_some_and(|r| !r.is_empty())).collect();
    if us.len() < 2 || closed.is_empty() {
        return Ok(pat_err("pat.select"));
    }
    let mut area = closed[0];
    for &i in &closed[1..] {
        if mp_area(us[i].1.as_ref().unwrap()) > mp_area(us[area].1.as_ref().unwrap()) {
            area = i;
        }
    }
    let motif: Vec<usize> = (0..us.len()).filter(|&i| i != area).flat_map(|i| us[i].0.clone()).collect();
    let motif_shapes: Vec<Value> = motif.iter().map(|&i| sel[i].clone()).collect();
    let area_shapes: Vec<Value> = us[area].0.iter().map(|&i| sel[i].clone()).collect();
    let (Some(mb), Some(ab)) = (group_bounds(&motif_shapes), group_bounds(&area_shapes)) else { return Ok(pat_err("pat.select")) };
    let area_r = us[area].1.clone().unwrap();
    let (mw, mh) = (mb.max_x - mb.min_x, mb.max_y - mb.min_y);
    let sx = mw + mx(0.0, o.gap_x) * MM_TO_PIXEL;
    let sy = mh + mx(0.0, o.gap_y) * MM_TO_PIXEL;
    if sx < 0.5 || sy < 0.5 {
        return Ok(pat_err("pat.tooSmall"));
    }
    let (aw, ah) = (ab.max_x - ab.min_x, ab.max_y - ab.min_y);
    let cols = (aw / sx).ceil() + 2.0;
    let rows = (ah / sy).ceil() + 2.0;
    if cols * rows > 5000.0 {
        return Ok(pat_err("pat.tooMany"));
    }
    // Raster mittig über der Fläche
    let x0 = (ab.min_x + ab.max_x) / 2.0 - (cols * sx) / 2.0 + (sx - mw) / 2.0;
    let y0 = (ab.min_y + ab.max_y) / 2.0 - (rows * sy) / 2.0 + (sy - mh) / 2.0;
    let motif_region = region(sel, &motif)?;
    let motif_pts: Vec<Pt> = motif_shapes.iter().flat_map(|m| shape_to_paths(m).into_iter().flat_map(|p| p.pts)).collect();
    let mut add: Vec<Value> = Vec::new();
    let mut r = 0.0;
    while r < rows {
        let mut c = 0.0;
        while c < cols {
            let odd = (r % 2.0) != 0.0;
            let dx = x0 + c * sx + (if o.brick && odd { sx / 2.0 } else { 0.0 }) - mb.min_x;
            let dy = y0 + r * sy - mb.min_y;
            c += 1.0;
            let inside = |q: &Pt| in_region(&area_r, q.x + dx, q.y + dy);
            let all_in = motif_pts.iter().all(inside);
            let any_in = all_in || motif_pts.iter().any(inside);
            if all_in && plan {
                add.push(json!({ "copy": { "dx": dx, "dy": dy } }));
            } else if all_in {
                // ganze Kopie: alle Teile einer Kopie in eine Gruppe
                for m in &motif_shapes {
                    let mut k = m.clone();
                    if let Some(obj) = k.as_object_mut() {
                        obj.insert("groupId".into(), json!("pat"));
                        obj.shift_remove("gen");
                    }
                    translate_shape(&mut k, dx, dy);
                    add.push(pattern_entry(&k));
                }
            } else if o.clip && any_in {
                if let Some(mr) = &motif_region {
                    let moved: Multi = mr.iter().map(|p| p.iter().map(|rg| rg.iter().map(|&[x, y]| [x + dx, y + dy]).collect()).collect()).collect();
                    let cut = polyclip::run(Op::Intersection, &[moved, area_r.clone()])?;
                    if !cut.is_empty() && plan {
                        add.extend(to_shapes(&cut, &motif_shapes[0]));
                    } else if !cut.is_empty() {
                        add.extend(to_shapes(&cut, &motif_shapes[0]).iter().map(pattern_poly));
                    }
                }
            }
        }
        r += 1.0;
    }
    if add.is_empty() {
        return Ok(pat_err("pat.none"));
    }
    if plan {
        let ids: Vec<Value> = motif_shapes.iter().map(|m| m["id"].clone()).collect();
        return Ok(json!({ "motif": ids, "add": add }));
    }
    Ok(json!({ "add": add }))
}

pub fn run(job: &Job) -> Result<Value, String> {
    match job.op.as_str() {
        "split" => split_by_lines(&job.shapes),
        "weld" => weld_and_score(&job.shapes, &job.score_extra),
        "tiles" => tile_shapes(&job.shapes, job.w.unwrap_or(f64::NAN), job.h.unwrap_or(f64::NAN)),
        "fillet" => Ok(fillet(&job.shapes, job.r.unwrap_or(f64::NAN), job.chamfer)),
        "pattern" => match &job.o {
            Some(o) => pattern_fill(&job.shapes, o, job.plan),
            None => Err("pattern options missing".into()),
        },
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

    /// Der Plan der Musterfüllung (den das Fenster übernimmt) ergibt nachgebaut genau die festgehaltene Zusammenfassung
    #[test]
    fn pattern_plan_gives_the_same_pattern() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("shapeops-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut n = 0;
        for c in cases.iter().filter(|c| c["job"]["op"] == "pattern") {
            let mut job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            job.plan = true;
            let got = run(&job).unwrap();
            let rebuilt = if got.get("error").is_some() {
                got.clone()
            } else {
                let motif: Vec<Value> = got["motif"].as_array().unwrap().iter()
                    .map(|id| job.shapes.iter().find(|s| &s["id"] == id).unwrap().clone()).collect();
                let mut add = Vec::new();
                for e in got["add"].as_array().unwrap() {
                    if let Some(cp) = e.get("copy") {
                        for m in &motif {
                            let mut k = m.clone();
                            if let Some(obj) = k.as_object_mut() {
                                obj.insert("groupId".into(), json!("pat"));
                                obj.shift_remove("gen");
                            }
                            translate_shape(&mut k, cp["dx"].as_f64().unwrap(), cp["dy"].as_f64().unwrap());
                            add.push(pattern_entry(&k));
                        }
                    } else {
                        add.push(pattern_poly(e));
                    }
                }
                json!({ "add": add })
            };
            assert_eq!(exact_diff(&rebuilt, &c["want"], ""), None, "{}", c["name"]);
            n += 1;
        }
        assert!(n >= 5, "only {n} pattern cases");
    }
}
