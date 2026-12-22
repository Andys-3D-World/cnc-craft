//! ZEICHNUNG IN STÜCKE TEILEN – Zwilling von `splitDrawing` in `src/seamSplit.ts`: das Teil, die Fugen, die Zellen,
//! welche Form ganz in ein Stück kommt und welche an der Fuge geteilt wird (Flächen, Linien, Planfräsen), die neuen
//! Umrisse, die Inseln der Taschen und der Platzbedarf der Stücke.
//!
//! Was das Fenster über eine Form weiß (Bahn, Rahmen, Bearbeitungen, Laser/Plasma-Angaben, Flöte) und die Schneid-Radien
//! kommen mit dem Auftrag (`splitJobForRust`); geteilt wird hier. Folgt dem TypeScript Zeile für Zeile, die
//! Flächen-Verknüpfung ist polyclip.rs, der Versatz joints.rs, die Fugen seamsplit.rs. Nur Vergleich: erzeugt werden die
//! Stücke weiter im Fenster (splitJob.ts). Fälle: `tests/fixtures/splitpieces-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::joints::offset_area;
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op, Poly, Ring};
use crate::seamsplit::{area_of, box_of, box_of_ring, grid_seams, issue, layout_seam, rect, ring_area, seam_path, seam_profile, to_world, Bx, Feature, Profile, Seam, MAX_SEAMS};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::f64::consts::PI;

const PX: f64 = 2.0;
type XY = [f64; 2];

#[derive(Deserialize, Clone, Debug)]
struct Virt {
    op: f64,
    mode: String,
    #[serde(default)]
    out: Option<String>,
    #[serde(rename = "toolId", default)]
    tool_id: Option<Value>,
    depth: f64,
    #[serde(rename = "finishAllow", default)]
    finish_allow: Option<Value>,
    #[serde(rename = "millDir", default)]
    mill_dir: Option<Value>,
    #[serde(default)]
    extra: Option<Map<String, Value>>,
}
#[derive(Deserialize, Clone, Copy, Debug)]
struct Beam {
    cut: bool,
    #[allow(dead_code)]
    fill: bool,
    line: bool,
    kerf: f64,
    margin: f64,
}
#[derive(Deserialize, Clone, Copy, Debug)]
struct Flute {
    #[serde(rename = "in")]
    fin: f64,
    out: f64,
    start: f64,
    end: f64,
    linear: bool,
}
#[derive(Deserialize, Clone, Copy, Debug)]
struct BoxJ {
    #[serde(rename = "minX")]
    min_x: f64,
    #[serde(rename = "minY")]
    min_y: f64,
    #[serde(rename = "maxX")]
    max_x: f64,
    #[serde(rename = "maxY")]
    max_y: f64,
}
#[derive(Deserialize, Debug)]
struct Entry {
    s: Value,
    ring: Option<Vec<XY>>,
    closed: bool,
    bounds: Option<BoxJ>,
    beam: Option<Beam>,
    flute: Option<Flute>,
    virts: Vec<Virt>,
    #[serde(rename = "beamAs", default)]
    beam_as: Option<HashMap<String, Option<Beam>>>,
}
#[derive(Deserialize, Debug)]
struct Rad {
    mode: String,
    #[serde(rename = "toolId")]
    tool_id: Option<String>,
    depth: f64,
    r: f64,
}
#[derive(Deserialize, Debug, Clone, Copy)]
struct Bed {
    w: f64,
    h: f64,
}
#[derive(Deserialize, Debug)]
pub struct Job {
    shapes: Vec<Entry>,
    seams: Vec<Seam>,
    bed: Bed,
    kind: String,
    radius: Vec<Rad>,
}

// ---- kleine Helfer wie im TypeScript ----

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// Schlüssel eines Punkts wie `${x},${y}` (−0 und 0 sind derselbe Text)
fn key(x: f64, y: f64) -> (u64, u64) {
    ((x + 0.0).to_bits(), (y + 0.0).to_bits())
}
fn in_box(b: Bx, c: Bx) -> bool {
    b.min_x >= c.min_x && b.max_x <= c.max_x && b.min_y >= c.min_y && b.max_y <= c.max_y
}
fn apart(a: Bx, b: Bx, pad: f64) -> bool {
    a.max_x < b.min_x - pad || a.min_x > b.max_x + pad || a.max_y < b.min_y - pad || a.min_y > b.max_y + pad
}
fn in_ring(r: &[XY], x: f64, y: f64) -> bool {
    let mut inside = false;
    let n = r.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi, xj, yj) = (r[i][0], r[i][1], r[j][0], r[j][1]);
        if (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}
pub fn in_area(m: &Multi, x: f64, y: f64) -> bool {
    m.iter().any(|poly| in_ring(&poly[0], x, y) && !poly[1..].iter().any(|h| in_ring(h, x, y)))
}
fn outer_only(m: &Multi) -> Multi {
    m.iter().map(|poly| vec![poly[0].clone()]).collect()
}
fn bx(b: BoxJ) -> Bx {
    Bx { min_x: b.min_x, min_y: b.min_y, max_x: b.max_x, max_y: b.max_y }
}
fn box_json(b: Option<Bx>) -> Value {
    match b {
        Some(b) => json!({ "minX": b.min_x, "minY": b.min_y, "maxX": b.max_x, "maxY": b.max_y }),
        None => Value::Null,
    }
}
fn piece_name(col: usize, row: usize) -> String {
    let mut s = String::new();
    let mut c = col as i64;
    loop {
        s.insert(0, (65 + (c % 26)) as u8 as char);
        c = c / 26 - 1;
        if c < 0 {
            break;
        }
    }
    format!("{s}{}", row + 1)
}
fn is_island(pocket: &[XY], shape: &[XY]) -> bool {
    ring_area(shape).abs() < ring_area(pocket).abs() && in_ring(pocket, shape[0][0], shape[0][1])
}
/// Ring (mm, erster = letzter) → Punkte in Welt-Pixeln ab `start`
fn ring_points(r: &[XY], start: usize) -> Vec<XY> {
    let open = if r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1] { &r[..r.len() - 1] } else { r };
    let n = open.len();
    (0..n).map(|i| [open[(i + start) % n][0] * PX, open[(i + start) % n][1] * PX]).collect()
}

/// Offene Linie auf eine Fläche zuschneiden → Stücke, die in der Fläche liegen (clipLine)
pub fn clip_line(pts: &[XY], m: &Multi) -> Vec<Vec<XY>> {
    let mut edges: Vec<(XY, XY, Bx)> = Vec::new();
    for poly in m {
        for r in poly {
            let n = r.len();
            if n == 0 {
                continue;
            }
            let mut j = n - 1;
            for i in 0..n {
                let (a, b) = (r[j], r[i]);
                edges.push((a, b, Bx { min_x: mn(a[0], b[0]), max_x: mx(a[0], b[0]), min_y: mn(a[1], b[1]), max_y: mx(a[1], b[1]) }));
                j = i;
            }
        }
    }
    let mut out: Vec<Vec<XY>> = Vec::new();
    let mut cur: Vec<XY> = Vec::new();
    let end = |cur: &mut Vec<XY>, out: &mut Vec<Vec<XY>>| {
        if cur.len() >= 2 {
            out.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let (rx, ry) = (b[0] - a[0], b[1] - a[1]);
        if hypot2(rx, ry) < 1e-12 {
            continue;
        }
        let sb = Bx { min_x: mn(a[0], b[0]), max_x: mx(a[0], b[0]), min_y: mn(a[1], b[1]), max_y: mx(a[1], b[1]) };
        let mut ts = vec![0.0, 1.0];
        for &(c, e, eb) in &edges {
            if apart(sb, eb, 0.0) {
                continue;
            }
            let (sx, sy) = (e[0] - c[0], e[1] - c[1]);
            let den = rx * sy - ry * sx;
            if den.abs() < 1e-14 {
                continue;
            }
            let t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
            let w = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
            if t > 1e-9 && t < 1.0 - 1e-9 && w >= 0.0 && w <= 1.0 {
                ts.push(t);
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        for k in 1..ts.len() {
            if ts[k] - ts[k - 1] < 1e-12 {
                continue;
            }
            let tm = (ts[k] + ts[k - 1]) / 2.0;
            let p = [a[0] + rx * ts[k - 1], a[1] + ry * ts[k - 1]];
            let q = [a[0] + rx * ts[k], a[1] + ry * ts[k]];
            if in_area(m, a[0] + rx * tm, a[1] + ry * tm) {
                let need_new = cur.last().is_none_or(|l| hypot2(l[0] - p[0], l[1] - p[1]) > 1e-7);
                if need_new {
                    end(&mut cur, &mut out);
                    cur.push(p);
                }
                cur.push(q);
            } else {
                end(&mut cur, &mut out);
            }
        }
    }
    end(&mut cur, &mut out);
    out
}

/// Anfangspunkt eines abgeschnittenen Rings (startIndex)
fn start_index(ring: &[XY], src: &[XY], piece: &Multi) -> usize {
    let own: std::collections::HashSet<(u64, u64)> = src.iter().map(|q| key(q[0], q[1])).collect();
    let n = ring.len().saturating_sub(1);
    let mut any: i64 = -1;
    for k in 0..n {
        if !own.contains(&key(ring[k][0], ring[k][1])) {
            continue;
        }
        if in_area(piece, ring[k][0], ring[k][1]) {
            return k;
        }
        if any < 0 {
            any = k as i64;
        }
    }
    any.max(0) as usize
}

/// Eine Form in einem Stück, wie sie zum Vergleich gebraucht wird
enum PShape {
    /// Kopie der Form mit dieser Stelle (Gruppe als Kennung, Ausschnitt eines Bildes)
    Copy { k: usize, group: Option<String>, crop: Option<Bx> },
    /// neue Polylinie aus dem Teilen; src = Form, von der Einstellungen und Laser/Plasma-Angaben stammen
    New { pts: Vec<XY>, closed: bool, mode: String, group: Option<String>, props: Map<String, Value>, src: usize, split_of: Option<Value> },
}

struct Cell {
    col: usize,
    row: usize,
    name: String,
    terr: Multi,
    core: Bx,
    reg: Multi,
    outer: Multi,
    shapes: Vec<PShape>,
    grown: HashMap<i64, Multi>,
}

struct Ctx<'a> {
    job: &'a Job,
    clip_errors: usize,
}
impl Ctx<'_> {
    fn clip(&mut self, op: Op, geoms: &[Multi], fallback: Multi) -> Multi {
        match polyclip::run(op, geoms) {
            Ok(m) => m,
            Err(_) => {
                self.clip_errors += 1;
                fallback
            }
        }
    }
    /// inter(a, …b): a leer → leer
    fn inter(&mut self, a: &Multi, b: &[Multi]) -> Multi {
        if a.is_empty() {
            return Vec::new();
        }
        let mut g = vec![a.clone()];
        g.extend(b.iter().cloned());
        self.clip(Op::Intersection, &g, Vec::new())
    }
    fn diff(&mut self, a: &Multi, b: &[Multi]) -> Multi {
        let mut g = vec![a.clone()];
        g.extend(b.iter().cloned());
        self.clip(Op::Difference, &g, Vec::new())
    }
    fn radius_of(&self, mode: &str, tool_id: Option<&Value>, depth: f64) -> f64 {
        let t = tool_id.and_then(|v| v.as_str());
        self.job.radius.iter().find(|r| r.mode == mode && r.tool_id.as_deref() == t && r.depth == depth).map(|r| r.r).unwrap_or(f64::NAN)
    }
}

/// Einstellungen, die ein neu entstandenes Stück einer Form von ihr erbt (carry)
fn carry(v: &Virt, s: &Value, contour: bool) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("millingDepth".into(), json!(v.depth));
    if let Some(Value::String(t)) = &v.tool_id {
        out.insert("toolId".into(), json!(t));
    }
    if truthy(v.finish_allow.as_ref()) {
        out.insert("finishAllow".into(), v.finish_allow.clone().unwrap());
    }
    if truthy(v.mill_dir.as_ref()) {
        out.insert("millDir".into(), v.mill_dir.clone().unwrap());
    }
    let take = |out: &mut Map<String, Value>, k: &str| {
        if let Some(x) = s.get(k) {
            out.insert(k.into(), x.clone());
        }
    };
    for k in ["laserLayerId", "plasmaCutId", "source", "laserOverride", "foldLine", "millStart"] {
        take(&mut out, k);
    }
    if v.op < 0.0 {
        for k in ["cutData", "restToolId", "vClearToolId", "vStart"] {
            take(&mut out, k);
        }
    }
    if contour {
        for k in ["tabN", "tabLen", "tabH", "skinH", "skinCut", "skinFeed", "leadIn", "leadOut", "leadType", "leadLen", "tro", "troW", "troStep", "troDown"] {
            take(&mut out, k);
        }
    }
    out
}

/// createPolyline: millingDepth −2, dann die Zusätze
fn new_props(extra: Map<String, Value>) -> Map<String, Value> {
    let mut p = Map::new();
    p.insert("millingDepth".into(), json!(-2.0));
    for (k, v) in extra {
        p.insert(k, v);
    }
    p
}

fn pt_bounds(pts: &[XY]) -> Option<Bx> {
    if pts.is_empty() {
        return None;
    }
    let (mut a, mut b, mut c, mut d) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        if p[0] < a {
            a = p[0];
        }
        if p[0] > c {
            c = p[0];
        }
        if p[1] < b {
            b = p[1];
        }
        if p[1] > d {
            d = p[1];
        }
    }
    // updatePolylineBounds + shapeBounds: x, w = max − min, maxX = x + w
    Some(Bx { min_x: a, min_y: b, max_x: a + (c - a), max_y: b + (d - b) })
}

/// Kleinste gleichmäßige Aufteilung, bei der jedes Stück aufs Bett passt (null = geht auch mit MAX_SEAMS Fugen nicht).
/// Probiert wirklich: erst Spalten, dann Reihen dazu, bis kein Stück mehr zu groß ist. Die Fugen des Auftrags zählen nicht
#[allow(dead_code)] // nur die WebAssembly-Datei (Fenster)
pub fn fit_grid(job: &mut Job, like: &Value) -> Result<Value, String> {
    job.seams.clear();
    let b = split(job)["bounds"].clone();
    if b.is_null() {
        return Ok(Value::Null);
    }
    let f = |o: &Value, k: &str| o[k].as_f64().unwrap_or(f64::NAN);
    let (bed, max) = (job.bed, MAX_SEAMS as f64 + 1.0);
    let mut cols = mx(1.0, ((f(&b, "maxX") - f(&b, "minX")) / bed.w - 1e-9).ceil());
    let mut rows = mx(1.0, ((f(&b, "maxY") - f(&b, "minY")) / bed.h - 1e-9).ceil());
    for _ in 0..2 * MAX_SEAMS {
        if cols > max || rows > max {
            return Ok(Value::Null);
        }
        let seams = grid_seams(&b, cols, rows, like);
        job.seams = seams.iter().map(|s| serde_json::from_value(s.clone())).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
        let r = split(job);
        let bad: Vec<&Value> = r["pieces"].as_array().into_iter().flatten().filter(|p| p["fits"] != true && !p["extent"].is_null()).map(|p| &p["extent"]).collect();
        if bad.is_empty() {
            return Ok(json!({ "cols": cols, "rows": rows, "seams": seams }));
        }
        // dort mehr teilen, wo ein Stück übersteht
        let wide = bad.iter().any(|e| f(e, "maxX") - f(e, "minX") > bed.w + 1e-6);
        let high = bad.iter().any(|e| f(e, "maxY") - f(e, "minY") > bed.h + 1e-6);
        if !wide && !high {
            return Ok(Value::Null);
        }
        cols += f64::from(u8::from(wide));
        rows += f64::from(u8::from(high));
    }
    Ok(Value::Null)
}

pub fn split(job: &Job) -> Value {
    let mut cx = Ctx { job, clip_errors: 0 };
    let mut issues: Vec<Value> = Vec::new();
    let kind = job.kind.as_str();
    let beam = kind != "mill";
    let info = &job.shapes;
    let boxes: Vec<Option<Bx>> = info.iter().map(|i| i.ring.as_ref().map(|r| box_of_ring(r))).collect();

    // ---- das Teil ----
    let mut t_max = 0.0;
    for i in info {
        if i.closed {
            for v in &i.virts {
                if v.mode == "outside" {
                    t_max = mx(t_max, v.depth.abs());
                }
            }
        }
    }
    let is_through = |i: &Entry, v: &Virt| -> bool {
        if beam {
            i.closed && i.beam.is_some_and(|b| b.cut)
        } else {
            i.closed && (v.mode == "outside" || v.mode == "inside") && t_max > 0.0 && v.depth.abs() >= t_max - 0.011
        }
    };
    let through: Vec<usize> = (0..info.len()).filter(|&k| info[k].virts.iter().any(|v| is_through(&info[k], v))).collect();
    let empty = |issues: Vec<Value>| json!({ "pieces": [], "cols": 1, "rows": 1, "issues": issues, "part": [], "bounds": null, "toolDia": 0, "kind": kind, "kerfShift": 0, "ok": false });
    let no_outline = if kind == "laser" { "noOutlineLaser" } else if kind == "plasma" { "noOutlinePlasma" } else { "noOutline" };
    if through.is_empty() {
        issues.push(issue(no_outline, "error", None, &[]));
        return empty(issues);
    }
    let rings: Vec<Multi> = through.iter().map(|&k| vec![vec![info[k].ring.clone().unwrap()]]).collect();
    let m: Multi = if rings.len() == 1 { cx.clip(Op::Union, &rings[..1], rings[0].clone()) } else { cx.clip(Op::Xor, &rings, Vec::new()) };
    let Some(bounds) = box_of(&m) else {
        issues.push(issue(no_outline, "error", None, &[]));
        return empty(issues);
    };
    let tool_dia = if beam {
        through.iter().fold(0.0, |a, &k| mx(a, info[k].beam.map(|b| if b.kerf.is_nan() || b.kerf == 0.0 { 0.0 } else { b.kerf }).unwrap_or(0.0)))
    } else {
        2.0 * through.iter().fold(0.0, |a, &k| {
            info[k].virts.iter().filter(|v| is_through(&info[k], v)).fold(a, |a, v| mx(a, cx.radius_of(&v.mode, v.tool_id.as_ref(), v.depth)))
        })
    };
    let shift = if kind == "laser" { tool_dia / 2.0 } else { 0.0 };
    if kind == "laser" && !(tool_dia > 0.0) {
        issues.push(issue("kerf0", "warn", None, &[]));
    }
    let mut owner: HashMap<(u64, u64), usize> = HashMap::new();
    for &k in &through {
        for q in info[k].ring.as_ref().unwrap() {
            owner.insert(key(q[0], q[1]), k);
        }
    }
    let mut biggest = through[0];
    for &k in &through[1..] {
        if ring_area(info[k].ring.as_ref().unwrap()).abs() > ring_area(info[biggest].ring.as_ref().unwrap()).abs() {
            biggest = k;
        }
    }

    // ---- Fugen ----
    let all: Vec<Profile> = job.seams.iter().enumerate().map(|(i, s)| seam_profile(s, tool_dia, i, kind)).collect();
    let mut inside: Vec<usize> = Vec::new();
    for (i, s) in job.seams.iter().enumerate() {
        let (lo, hi) = if s.axis == "x" { (bounds.min_x, bounds.max_x) } else { (bounds.min_y, bounds.max_y) };
        if s.pos > lo + 0.5 && s.pos < hi - 0.5 {
            inside.push(i);
        } else {
            issues.push(issue("outside", "warn", Some(i), &[]));
        }
    }
    for &i in &inside {
        issues.extend(all[i].errors.iter().cloned());
    }
    let edge = mx(3.0, tool_dia);
    let along = |ax: &str| -> Vec<usize> {
        let mut v: Vec<usize> = inside.iter().copied().filter(|&i| job.seams[i].axis == ax).collect();
        v.sort_by(|&p, &q| (job.seams[p].pos - job.seams[q].pos).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        v
    };
    let (xs, ys) = (along("x"), along("y"));
    let band = |i: usize| (if all[i].errors.is_empty() { all[i].reach } else { 0.0 }) + mx(all[i].c, shift);
    for set in [&xs, &ys] {
        for k in 1..set.len() {
            let need = band(set[k - 1]) + band(set[k]) + edge;
            if job.seams[set[k]].pos - job.seams[set[k - 1]].pos < need {
                issues.push(issue("close", "error", Some(set[k]), &[("v", need.ceil())]));
            }
        }
    }
    let big = mx(bounds.max_x - bounds.min_x, bounds.max_y - bounds.min_y) * 2.0 + 1000.0;
    struct Lay {
        index: usize,
        feats: Vec<Feature>,
        reach_a: f64,
        reach_b: f64,
    }
    let mut lays: Vec<Lay> = Vec::new();
    for &i in &inside {
        let s = &job.seams[i];
        let cross: Vec<(f64, f64)> = (if s.axis == "x" { &ys } else { &xs }).iter().map(|&c| (job.seams[c].pos, band(c))).collect();
        let feats = layout_seam(s, i, &all[i], &m, &cross, tool_dia, &mut issues);
        let ka = feats.iter().any(|f| matches!(f, Feature::Knob { dir, .. } if *dir < 0.0));
        let kb = feats.iter().any(|f| matches!(f, Feature::Knob { dir, .. } if *dir > 0.0));
        let runs = feats.iter().any(|f| matches!(f, Feature::Run { .. }));
        lays.push(Lay { index: i, reach_a: if runs || ka { all[i].reach } else { 0.0 }, reach_b: if runs || kb { all[i].reach } else { 0.0 }, feats });
    }
    let lay = |i: usize| lays.iter().find(|l| l.index == i).unwrap();
    for l in &lays {
        let s = &job.seams[l.index];
        let mut n = 0;
        for poly in &m {
            for h in &poly[1..] {
                let b = box_of_ring(h);
                if if s.axis == "x" { b.min_x < s.pos && b.max_x > s.pos } else { b.min_y < s.pos && b.max_y > s.pos } {
                    n += 1;
                }
            }
        }
        if n > 0 {
            issues.push(issue("hole", "warn", Some(l.index), &[("n", n as f64)]));
        }
    }
    let side = |l: &Lay, b: bool| -> Poly {
        let s = &job.seams[l.index];
        let dd = all[l.index].c - shift;
        let d = if b { dd } else { -dd };
        let far = if b { big } else { -big };
        let (u0, u1) = if s.axis == "x" { (bounds.min_y - big, bounds.max_y + big) } else { (bounds.min_x - big, bounds.max_x + big) };
        let mut path = seam_path(&all[l.index], &l.feats, d, u0, u1);
        path.push([u1, far]);
        path.push([u0, far]);
        let mut lp: Ring = path.iter().map(|&[u, v]| to_world(s, u, v)).collect();
        lp.push(lp[0]);
        vec![lp]
    };
    let sides: HashMap<usize, (Poly, Poly)> = lays.iter().map(|l| (l.index, (side(l, false), side(l, true)))).collect();

    // ---- Zellen ----
    let (cols, rows) = (xs.len() + 1, ys.len() + 1);
    let world = rect(bounds.min_x - big, bounds.min_y - big, bounds.max_x + big, bounds.max_y + big);
    let mut cells: Vec<Cell> = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let yi = ys.len() - row;
            let left = if col >= 1 { Some(xs[col - 1]) } else { None };
            let right = xs.get(col).copied();
            let below = if yi >= 1 { Some(ys[yi - 1]) } else { None };
            let above = ys.get(yi).copied();
            let mut parts: Vec<Multi> = Vec::new();
            if let Some(s) = left {
                parts.push(vec![sides[&s].1.clone()]);
            }
            if let Some(s) = right {
                parts.push(vec![sides[&s].0.clone()]);
            }
            if let Some(s) = below {
                parts.push(vec![sides[&s].1.clone()]);
            }
            if let Some(s) = above {
                parts.push(vec![sides[&s].0.clone()]);
            }
            let terr = if parts.is_empty() { world.clone() } else { cx.inter(&world, &parts) };
            let core = Bx {
                min_x: left.map(|s| job.seams[s].pos + lay(s).reach_b + all[s].c + 0.01).unwrap_or(f64::NEG_INFINITY),
                max_x: right.map(|s| job.seams[s].pos - lay(s).reach_a - all[s].c - 0.01).unwrap_or(f64::INFINITY),
                min_y: below.map(|s| job.seams[s].pos + lay(s).reach_b + all[s].c + 0.01).unwrap_or(f64::NEG_INFINITY),
                max_y: above.map(|s| job.seams[s].pos - lay(s).reach_a - all[s].c - 0.01).unwrap_or(f64::INFINITY),
            };
            let reg = cx.inter(&m, std::slice::from_ref(&terr));
            let outer = outer_only(&reg);
            cells.push(Cell { col, row, name: piece_name(col, row), terr, core, reg, outer, shapes: Vec::new(), grown: HashMap::new() });
        }
    }
    let grown_of = |cx: &mut Ctx, c: &mut Cell, g: f64| -> Multi {
        let k = js_round(g * 1000.0) as i64;
        if let Some(m) = c.grown.get(&k) {
            return m.clone();
        }
        let m = if g > 1e-6 {
            let o = match offset_area(&c.outer, g) {
                Ok(x) => x,
                Err(_) => {
                    cx.clip_errors += 1;
                    c.outer.clone()
                }
            };
            outer_only(&o)
        } else {
            c.outer.clone()
        };
        c.grown.insert(k, m.clone());
        m
    };

    // ---- jede Form: ganz in einer Zelle → mit; sonst teilen ----
    let whole_in = |cx: &mut Ctx, k: usize, c: &Cell| -> bool {
        let i = &info[k];
        let Some(bb) = boxes[k] else { return false };
        let point_like = i.virts.iter().all(|v| v.mode == "drill" || v.mode == "thread");
        let (mut b, mut ring) = (bb, i.ring.clone().unwrap());
        let cb = i.virts.iter().fold(0.0, |a, v| {
            mx(a, if v.mode == "cbore" { v.extra.as_ref().and_then(|e| e.get("cboreD")).and_then(|x| x.as_f64()).unwrap_or(0.0) / 2.0 } else { 0.0 })
        });
        if point_like || cb > 0.0 {
            let (ccx, ccy) = ((bb.min_x + bb.max_x) / 2.0, (bb.min_y + bb.max_y) / 2.0);
            let mut r = mx(mx((bb.max_x - bb.min_x) / 2.0, (bb.max_y - bb.min_y) / 2.0), cb);
            if point_like {
                for v in &i.virts {
                    r = mx(r, cx.radius_of(&v.mode, v.tool_id.as_ref(), v.depth));
                }
            }
            r += if point_like { 0.5 } else { 0.0 };
            b = Bx { min_x: ccx - r, min_y: ccy - r, max_x: ccx + r, max_y: ccy + r };
            ring = (0..24).map(|k| [ccx + r * jsmath::cos(k as f64 * PI / 12.0), ccy + r * jsmath::sin(k as f64 * PI / 12.0)]).collect();
        }
        if in_box(b, c.core) {
            return true;
        }
        let Some(tb) = box_of(&c.terr) else { return false };
        if !in_box(b, tb) {
            return false;
        }
        if i.closed || point_like {
            return area_of(&cx.diff(&vec![vec![ring]], std::slice::from_ref(&c.terr))) < 1e-7;
        }
        ring.iter().all(|q| in_area(&c.terr, q[0], q[1])) && clip_line(&ring, &c.terr).len() == 1
    };
    let (mut cut_flutes, mut lost_drill, mut lost_chamfer, mut images, mut images_cut, mut fill_lines) = (0, 0, 0, 0, 0, 0);
    let mut first_drill: Option<XY> = None;
    let mut whole_rings: Vec<Vec<(Bx, f64)>> = cells.iter().map(|_| Vec::new()).collect();
    let mut crossing: Vec<usize> = Vec::new();
    let copy_group = |k: usize, ci: usize| -> Option<String> {
        match info[k].s.get("groupId") {
            None | Some(Value::Null) => None,
            Some(g) if truthy(Some(g)) => Some(format!("c{ci}:{g}")),
            Some(g) => Some(format!("raw:{g}")),
        }
    };
    for k in 0..info.len() {
        let i = &info[k];
        if i.ring.is_none() {
            let Some(b) = i.bounds.map(bx) else { continue };
            let (ccx, ccy) = ((b.min_x + b.max_x) / 2.0 / PX, (b.min_y + b.max_y) / 2.0 / PX);
            let ci = cells.iter().position(|c| in_area(&c.terr, ccx, ccy)).unwrap_or(0);
            let mb = Bx { min_x: b.min_x / PX, min_y: b.min_y / PX, max_x: b.max_x / PX, max_y: b.max_y / PX };
            if i.s.get("type").and_then(|t| t.as_str()) == Some("image") && !in_box(mb, cells[ci].core) {
                let q = i.s.get("points").and_then(|p| p.as_array());
                let f = |p: &Value, c: &str| p.get(c).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
                let straight = kind == "laser" && q.is_some_and(|q| q.len() == 4 && (f(&q[1], "y") - f(&q[0], "y")).abs() < 1e-6 && (f(&q[3], "x") - f(&q[0], "x")).abs() < 1e-6);
                if straight {
                    let mut n = 0;
                    for kk in 0..cells.len() {
                        let Some(cb) = box_of(&cells[kk].outer) else { continue };
                        let crop = Bx { min_x: mx(mb.min_x, cb.min_x), min_y: mx(mb.min_y, cb.min_y), max_x: mn(mb.max_x, cb.max_x), max_y: mn(mb.max_y, cb.max_y) };
                        if crop.max_x - crop.min_x < 0.2 || crop.max_y - crop.min_y < 0.2 {
                            continue;
                        }
                        let group = copy_group(k, kk);
                        cells[kk].shapes.push(PShape::Copy { k, group, crop: Some(crop) });
                        n += 1;
                    }
                    if n > 0 {
                        images_cut += 1;
                        continue;
                    }
                }
                images += 1;
            }
            let group = copy_group(k, ci);
            cells[ci].shapes.push(PShape::Copy { k, group, crop: None });
            continue;
        }
        let mut found = None;
        for ci in 0..cells.len() {
            if whole_in(&mut cx, k, &cells[ci]) {
                found = Some(ci);
                break;
            }
        }
        match found {
            Some(ci) => {
                let group = copy_group(k, ci);
                cells[ci].shapes.push(PShape::Copy { k, group, crop: None });
                if through.contains(&k) {
                    whole_rings[ci].push((boxes[k].unwrap(), ring_area(i.ring.as_ref().unwrap()).abs()));
                }
            }
            None => crossing.push(k),
        }
    }

    // ---- Umrisse der Stücke ----
    let mut outline_n = 0;
    for ci in 0..cells.len() {
        let reg = cells[ci].reg.clone();
        for poly in &reg {
            let gid = if poly.len() > 1 {
                outline_n += 1;
                Some(format!("o{ci}:{outline_n}"))
            } else {
                None
            };
            for (ri, r) in poly.iter().enumerate() {
                let rb = box_of_ring(r);
                let ra = ring_area(r).abs();
                if whole_rings[ci].iter().any(|(w, a)| {
                    (w.min_x - rb.min_x).abs() < 1e-6 && (w.max_x - rb.max_x).abs() < 1e-6 && (w.min_y - rb.min_y).abs() < 1e-6 && (w.max_y - rb.max_y).abs() < 1e-6 && (a - ra).abs() < 1e-6 * mx(1.0, ra)
                }) {
                    continue;
                }
                if r.len() < 4 || ra < 1e-4 {
                    continue;
                }
                let mut votes: Vec<(usize, usize)> = Vec::new();
                let mut start: i64 = -1;
                for (kq, q) in r.iter().enumerate() {
                    if let Some(&w) = owner.get(&key(q[0], q[1])) {
                        match votes.iter_mut().find(|(o, _)| *o == w) {
                            Some(e) => e.1 += 1,
                            None => votes.push((w, 1)),
                        }
                        if start < 0 && kq < r.len() - 1 {
                            start = kq as i64;
                        }
                    }
                }
                let (mut like, mut best) = (biggest, 0);
                for &(w, n) in &votes {
                    if n > best {
                        best = n;
                        like = w;
                    }
                }
                let v = info[like].virts.iter().find(|x| is_through(&info[like], x)).unwrap();
                let mut props = new_props(carry(v, &info[like].s, true));
                if beam {
                    if let Some(Value::String(d)) = info[like].s.get("cutDir") {
                        if d == "cw" || d == "ccw" {
                            props.insert("cutDir".into(), json!(d));
                        }
                    }
                }
                if ri == 0 {
                    props.insert("noIsland".into(), json!(true));
                }
                let pts = ring_points(r, start.max(0) as usize);
                cells[ci].shapes.push(PShape::New { pts, closed: true, mode: if ri == 0 { "outside" } else { "inside" }.into(), group: gid.clone(), props, src: like, split_of: None });
            }
        }
    }

    // ---- Formen über einer Fuge teilen ----
    let mut lost_islands: Vec<String> = Vec::new();
    for &k in &crossing {
        let i = &info[k];
        let iring = i.ring.clone().unwrap();
        let ibox = boxes[k].unwrap();
        for v in &i.virts {
            if is_through(i, v) {
                continue;
            }
            if v.mode == "drill" || v.mode == "thread" || v.mode == "cbore" {
                lost_drill += 1;
                if first_drill.is_none() {
                    first_drill = Some([(ibox.min_x + ibox.max_x) / 2.0, (ibox.min_y + ibox.max_y) / 2.0]);
                }
                continue;
            }
            if v.mode == "chamfer" || v.mode == "roundover" {
                lost_chamfer += 1;
                continue;
            }
            let r = if beam { 0.0 } else { mx(0.0, cx.radius_of(&v.mode, v.tool_id.as_ref(), v.depth)) };
            let as_area = i.closed && v.mode != "on-line";
            if as_area && beam && i.beam.is_some_and(|b| b.line) {
                fill_lines += 1;
            }
            let g = if !as_area {
                r
            } else if v.mode == "inside" {
                3.0 * r + 0.23
            } else if v.mode == "outside" {
                r + 0.37
            } else {
                2.0 * r
            };
            let mut eff: Option<Multi> = None;
            let mut line_islands: Vec<Ring> = Vec::new();
            if v.mode == "pocket" && i.closed {
                let isl: Vec<usize> = (0..info.len()).filter(|&q| info[q].closed && q != k && is_island(&iring, info[q].ring.as_ref().unwrap())).collect();
                if !isl.is_empty() {
                    let others: Vec<Multi> = isl.iter().map(|&q| vec![vec![info[q].ring.clone().unwrap()]]).collect();
                    eff = Some(cx.diff(&vec![vec![iring.clone()]], &others));
                }
                line_islands = isl.iter().filter(|&&q| crossing.contains(&q) && info[q].virts.iter().all(|x| x.mode == "on-line")).map(|&q| info[q].ring.clone().unwrap()).collect();
            }
            let mode_out = v.out.clone().unwrap_or_else(|| v.mode.clone());
            for ci in 0..cells.len() {
                if cells[ci].reg.is_empty() {
                    continue;
                }
                let cb = box_of(&cells[ci].outer).unwrap();
                if apart(ibox, cb, g + 0.01) {
                    continue;
                }
                let grown = grown_of(&mut cx, &mut cells[ci], g);
                if v.mode == "face" {
                    let gb = box_of(&grown).unwrap();
                    let (x0, x1) = (mx(ibox.min_x, gb.min_x), mn(ibox.max_x, gb.max_x));
                    let (y0, y1) = (mx(ibox.min_y, gb.min_y), mn(ibox.max_y, gb.max_y));
                    if x1 - x0 > 0.05 && y1 - y0 > 0.05 {
                        let pts = ring_points(&rect(x0, y0, x1, y1)[0][0], 0);
                        cells[ci].shapes.push(PShape::New { pts, closed: true, mode: "face".into(), group: None, props: new_props(carry(v, &i.s, false)), src: k, split_of: None });
                    }
                    continue;
                }
                if as_area {
                    let base: Multi = eff.clone().unwrap_or_else(|| vec![vec![iring.clone()]]);
                    let outer = cells[ci].outer.clone();
                    if area_of(&cx.inter(&base, std::slice::from_ref(&outer))) < 1e-4 {
                        continue;
                    }
                    for poly in cx.inter(&vec![vec![iring.clone()]], std::slice::from_ref(&grown)) {
                        let ring = &poly[0];
                        if ring.len() < 4 || ring_area(ring).abs() < 1e-4 {
                            continue;
                        }
                        let mut extra = carry(v, &i.s, false);
                        if let Some(e) = &v.extra {
                            for (kk, vv) in e {
                                extra.insert(kk.clone(), vv.clone());
                            }
                        }
                        let pts = ring_points(ring, start_index(ring, &iring, &outer));
                        cells[ci].shapes.push(PShape::New { pts, closed: true, mode: mode_out.clone(), group: None, props: new_props(extra), src: k, split_of: i.s.get("id").cloned().or(Some(Value::Null)) });
                    }
                    let name = cells[ci].name.clone();
                    let hit = line_islands.iter().any(|q| area_of(&cx.inter(&vec![vec![q.clone()]], std::slice::from_ref(&outer))) > 1e-4);
                    if hit && !lost_islands.contains(&name) {
                        lost_islands.push(name);
                    }
                } else {
                    let mut path = iring.clone();
                    if i.closed {
                        path.push(iring[0]);
                    }
                    let mut runs = clip_line(&path, &grown);
                    let same = |a: XY, b: XY| hypot2(a[0] - b[0], a[1] - b[1]) < 1e-7;
                    let mut lp = false;
                    if i.closed && !runs.is_empty() && same(runs[0][0], path[0]) && same(*runs.last().unwrap().last().unwrap(), path[0]) {
                        if runs.len() == 1 {
                            lp = true;
                        } else {
                            let last = runs.pop().unwrap();
                            let mut joined = last;
                            joined.extend_from_slice(&runs[0][1..]);
                            runs[0] = joined;
                        }
                    }
                    let outer = cells[ci].outer.clone();
                    for run in runs {
                        if !run.iter().any(|q| in_area(&outer, q[0], q[1])) && clip_line(&run, &outer).is_empty() {
                            continue;
                        }
                        let src_pts: &[XY] = if lp { &run[..run.len() - 1] } else { &run };
                        let pts: Vec<XY> = src_pts.iter().map(|q| [q[0] * PX, q[1] * PX]).collect();
                        let fl = if !lp && !i.closed && v.mode == "on-line" { i.flute } else { None };
                        let mut extra = carry(v, &i.s, false);
                        if let Some(fl) = fl {
                            extra.insert("flute".into(), json!(true));
                            extra.insert("fluteIn".into(), json!(if same(run[0], path[0]) { fl.fin } else { 0.0 }));
                            extra.insert("fluteOut".into(), json!(if same(run[run.len() - 1], path[path.len() - 1]) { fl.out } else { 0.0 }));
                            extra.insert("fluteStart".into(), json!(fl.start));
                            extra.insert("fluteEnd".into(), json!(fl.end));
                            if fl.linear {
                                extra.insert("fluteEase".into(), json!("linear"));
                            }
                            cut_flutes += 1;
                        }
                        cells[ci].shapes.push(PShape::New { pts, closed: lp, mode: mode_out.clone(), group: None, props: new_props(extra), src: k, split_of: None });
                    }
                }
            }
        }
    }
    if lost_drill > 0 {
        let fd = first_drill.unwrap();
        issues.push(issue("drill", "warn", None, &[("n", lost_drill as f64), ("x", js_round(fd[0] * 10.0) / 10.0), ("y", js_round(fd[1] * 10.0) / 10.0)]));
    }
    for (code, n) in [("chamfer", lost_chamfer), ("flute", cut_flutes), ("image", images), ("imageCut", images_cut), ("fillLine", fill_lines)] {
        if n > 0 {
            issues.push(issue(code, "warn", None, &[("n", n as f64)]));
        }
    }

    // ---- Inseln der Taschen ----
    let mut src_ring: HashMap<String, Ring> = HashMap::new();
    for i in info {
        if i.closed {
            src_ring.insert(i.s.get("id").map(|v| v.to_string()).unwrap_or_default(), i.ring.clone().unwrap());
        }
    }
    let mm_ring = |pts: &[XY]| -> Ring { pts.iter().map(|p| [p[0] / PX, p[1] / PX]).collect() };
    for c in cells.iter_mut() {
        // die geteilten Flächen dieses Stücks (nur Fräse)
        let idx: Vec<usize> = if beam {
            Vec::new()
        } else {
            (0..c.shapes.len())
                .filter(|&n| matches!(&c.shapes[n], PShape::New { closed: true, split_of: Some(so), .. } if truthy(Some(so)) && src_ring.contains_key(&so.to_string())))
                .collect()
        };
        let mut bad = false;
        for &pi in &idx {
            let (pmode, pso, pr) = match &c.shapes[pi] {
                PShape::New { mode, split_of, pts, .. } => (mode.clone(), split_of.clone().unwrap().to_string(), mm_ring(pts)),
                _ => unreachable!(),
            };
            if pmode != "pocket" {
                continue;
            }
            for &qi in &idx {
                if qi == pi {
                    continue;
                }
                let (qso, qr) = match &c.shapes[qi] {
                    PShape::New { split_of, pts, .. } => (split_of.clone().unwrap().to_string(), mm_ring(pts)),
                    _ => unreachable!(),
                };
                if qso == pso {
                    continue;
                }
                let want = is_island(&src_ring[&pso], &src_ring[&qso]);
                if ring_area(&qr).abs() >= ring_area(&pr).abs() {
                    if want {
                        bad = true;
                    }
                    continue;
                }
                if in_ring(&pr, qr[0][0], qr[0][1]) == want {
                    continue;
                }
                let Some(kk) = qr.iter().position(|pt| in_ring(&pr, pt[0], pt[1]) == want) else {
                    bad = true;
                    continue;
                };
                if let PShape::New { pts, .. } = &mut c.shapes[qi] {
                    pts.rotate_left(kk);
                }
            }
        }
        if bad || lost_islands.contains(&c.name) {
            issues.push(json!({ "code": "island", "level": "warn", "piece": c.name }));
        }
    }

    // ---- Stücke: Platzbedarf, passt es aufs Bett, lose Reste ----
    let min_part = mx(5.0, 2.0 * tool_dia);
    let mut groups: Vec<String> = Vec::new();
    let mut gnum = |g: &Option<String>| -> Value {
        match g {
            None => Value::Null,
            Some(t) => match groups.iter().position(|x| x == t) {
                Some(n) => json!(n),
                None => {
                    groups.push(t.clone());
                    json!(groups.len() - 1)
                }
            },
        }
    };
    let mut pieces: Vec<Value> = Vec::new();
    for c in &cells {
        if c.shapes.is_empty() {
            continue;
        }
        let mut ext: Option<Bx> = None;
        let mut out_shapes: Vec<Value> = Vec::new();
        for s in &c.shapes {
            let (b, mode, tool, depth, is_image, beam_info, js) = match s {
                PShape::Copy { k, group, crop } => {
                    let o = &info[*k].s;
                    let mut b = info[*k].bounds.map(bx);
                    if let (Some(_), Some(cr)) = (b, crop) {
                        b = Some(Bx { min_x: cr.min_x * PX, min_y: cr.min_y * PX, max_x: cr.max_x * PX, max_y: cr.max_y * PX });
                    }
                    let mode = o.get("millingMode").and_then(|v| v.as_str()).filter(|m| !m.is_empty()).unwrap_or("outside").to_string();
                    let depth = o.get("millingDepth").and_then(|v| v.as_f64()).filter(|d| *d != 0.0 && !d.is_nan()).unwrap_or(0.0);
                    let mut j = json!({ "copy": k, "group": gnum(group) });
                    if let Some(cr) = crop {
                        j["cropMm"] = box_json(Some(*cr));
                    }
                    (b, mode, o.get("toolId").cloned(), depth, o.get("type").and_then(|t| t.as_str()) == Some("image"), info[*k].beam, j)
                }
                PShape::New { pts, closed, mode, group, props, src, .. } => {
                    let depth = props.get("millingDepth").and_then(|v| v.as_f64()).filter(|d| *d != 0.0 && !d.is_nan()).unwrap_or(0.0);
                    let bi = info[*src].beam_as.as_ref().and_then(|m| m.get(mode.as_str()).copied().flatten());
                    let m = if mode.is_empty() { "outside".to_string() } else { mode.clone() };
                    let j = json!({ "pts": pts, "closed": closed, "mode": mode, "group": gnum(group), "props": props });
                    (pt_bounds(pts), m, props.get("toolId").cloned(), depth, false, bi, j)
                }
            };
            out_shapes.push(js);
            let Some(b) = b else { continue };
            let rr = if is_image { 0.0 } else { mx(0.0, cx.radius_of(&mode, tool.as_ref(), depth)) };
            let grow = if beam {
                mx(0.0, beam_info.map(|x| if x.margin.is_nan() { 0.0 } else { x.margin }).unwrap_or(0.0))
            } else if mode == "outside" {
                2.0 * rr
            } else if mode == "on-line" {
                rr
            } else {
                0.0
            };
            let e = Bx { min_x: b.min_x / PX - grow, min_y: b.min_y / PX - grow, max_x: b.max_x / PX + grow, max_y: b.max_y / PX + grow };
            ext = Some(match ext {
                None => e,
                Some(x) => Bx { min_x: mn(x.min_x, e.min_x), min_y: mn(x.min_y, e.min_y), max_x: mx(x.max_x, e.max_x), max_y: mx(x.max_y, e.max_y) },
            });
        }
        let (w, h) = ext.map(|x| (x.max_x - x.min_x, x.max_y - x.min_y)).unwrap_or((0.0, 0.0));
        let fits = w <= job.bed.w + 1e-6 && h <= job.bed.h + 1e-6;
        if !fits {
            issues.push(json!({ "code": "noFit", "level": "warn", "piece": c.name, "w": (w * 10.0).ceil() / 10.0, "h": (h * 10.0).ceil() / 10.0 }));
        }
        if c.reg.len() > 1 {
            issues.push(json!({ "code": "fragments", "level": "warn", "piece": c.name, "n": c.reg.len() }));
        }
        for poly in &c.reg {
            let b = box_of_ring(&poly[0]);
            if mn(b.max_x - b.min_x, b.max_y - b.min_y) < min_part {
                issues.push(json!({ "code": "sliver", "level": "warn", "piece": c.name, "w": js_round((b.max_x - b.min_x) * 10.0) / 10.0, "h": js_round((b.max_y - b.min_y) * 10.0) / 10.0 }));
                break;
            }
        }
        pieces.push(json!({ "name": c.name, "col": c.col, "row": c.row, "region": c.reg, "extent": box_json(ext), "fits": fits, "shapes": out_shapes }));
    }
    if cx.clip_errors > 0 {
        issues.push(issue("geometry", "error", None, &[]));
    }
    let ok = !issues.iter().any(|x| x.get("level").and_then(|l| l.as_str()) == Some("error"));
    json!({ "pieces": pieces, "issues": issues, "part": m, "bounds": box_json(Some(bounds)), "toolDia": tool_dia, "kind": kind, "kerfShift": shift, "ok": ok, "cols": cols, "rows": rows })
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
    fn same_pieces_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/splitpieces-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&split(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
