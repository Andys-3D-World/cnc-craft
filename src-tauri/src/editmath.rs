//! BEARBEITEN-RECHNUNGEN – Zwilling von
//!   `src/editor/bezierCore.ts`  Bézier-Knoten → Punkte (Kurve zeichnen, Punkte bearbeiten)
//!   `src/editor/distribute.ts`  gleichmäßig verteilen (gleiche Lücken)
//!   `src/editor/printCut.ts`    Print & Cut und schiefe Platte: Drehung und Verschiebung aus zwei gemessenen Punkten
//!   `src/editor/lineDim.ts`     Linie bemaßen: gerades Stück finden, seine Länge ändern, Seite der Maßlinie
//!   `src/editor/parts.ts`       Teile erkennen: Außenkontur + Löcher + Gravur darauf werden eine Gruppe
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was in die Zeichnung kommt, bestimmt weiter das Fenster
//! (bezier.ts, commands.ts, editTools.ts, dims.ts, importManager.ts). Gemeinsame Fälle: `tests/fixtures/editmath-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use crate::shapes;
use crate::trim::Pt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::f64::consts::PI;

const MM_TO_PIXEL: f64 = 2.0;

// =====================================================================
// BÉZIER (bezierCore.ts)
// =====================================================================

#[derive(Deserialize, Clone, Copy)]
pub struct BezNode {
    x: f64,
    y: f64,
    #[serde(default)]
    hi: Option<Pt>,
    #[serde(default)]
    ho: Option<Pt>,
}

fn cubic(a: Pt, b: Pt, c: Pt, d: Pt, t: f64) -> Pt {
    let u = 1.0 - t;
    Pt {
        x: u * u * u * a.x + 3.0 * u * u * t * b.x + 3.0 * u * t * t * c.x + t * t * t * d.x,
        y: u * u * u * a.y + 3.0 * u * u * t * b.y + 3.0 * u * t * t * c.y + t * t * t * d.y,
    }
}

/// Kontrollpunkte des Abschnitts i → i+1
fn segment(n: &[BezNode], i: usize) -> [Pt; 4] {
    let (a, b) = (n[i], n[(i + 1) % n.len()]);
    let (pa, pb) = (Pt { x: a.x, y: a.y }, Pt { x: b.x, y: b.y });
    [pa, a.ho.unwrap_or(pa), b.hi.unwrap_or(pb), pb]
}

fn is_straight(n: &[BezNode], i: usize) -> bool {
    n[i].ho.is_none() && n[(i + 1) % n.len()].hi.is_none()
}

/// Knoten → Punkte (gerade Abschnitte = 1 Strecke, Kurven fein genug für ~0,02 mm)
pub fn flatten(n: &[BezNode], closed: bool) -> Vec<Pt> {
    // ohne Knoten bricht das TypeScript ab (n[0] fehlt): hier einfach nichts
    if n.is_empty() {
        return Vec::new();
    }
    let mut out = vec![Pt { x: n[0].x, y: n[0].y }];
    let tol = 0.02 * MM_TO_PIXEL;
    let count = if closed { n.len() } else { n.len() - 1 };
    for i in 0..count {
        let [a, b, c, d] = segment(n, i);
        let mut steps = 1.0;
        if !is_straight(n, i) {
            let len = hypot2(b.x - a.x, b.y - a.y) + hypot2(c.x - b.x, c.y - b.y) + hypot2(d.x - c.x, d.y - c.y);
            steps = mx(6.0, mn(400.0, ((len / tol).sqrt() * 1.5).ceil()));
        }
        let mut k = 1.0;
        while k <= steps {
            out.push(cubic(a, b, c, d, k / steps));
            k += 1.0;
        }
    }
    if closed {
        out.pop(); // letzter = erster Punkt
    }
    out
}

// =====================================================================
// GLEICHMÄSSIG VERTEILEN (distribute.ts)
// =====================================================================

#[derive(Deserialize, Clone, Copy)]
pub struct Extent {
    min: f64,
    max: f64,
}

/// Verschiebung je Teil und die Lücke; None = weniger als 3 Teile
pub fn distribute_deltas(items: &[Extent]) -> Option<(Vec<f64>, f64)> {
    if items.len() < 3 {
        return None;
    }
    let mut order: Vec<(Extent, usize)> = items.iter().copied().zip(0..).collect();
    // (a, b) => a.min - b.min || a.max - b.max: 0 und NaN gehen an den zweiten Vergleich
    order.sort_by(|(a, _), (b, _)| {
        let c = a.min - b.min;
        let v = if c != 0.0 && !c.is_nan() { c } else { a.max - b.max };
        v.partial_cmp(&0.0).unwrap_or(Ordering::Equal)
    });
    let first = order[0].0;
    // Rechter Rand: das am weitesten reichende Teil bleibt am Ende
    let mut last_at = order.len() - 1;
    for k in 0..order.len() {
        if order[k].0.max > order[last_at].0.max {
            last_at = k;
        }
    }
    let last = order[last_at].0;
    let used = order.iter().fold(0.0, |n, (e, _)| n + (e.max - e.min));
    let gap = (last.max - first.min - used) / (order.len() as f64 - 1.0);
    let mut deltas = vec![0.0; items.len()];
    let mut x = first.max + gap;
    for (k, (e, i)) in order.iter().enumerate() {
        if k == 0 || k == last_at {
            continue;
        }
        deltas[*i] = x - e.min;
        x += e.max - e.min + gap;
    }
    Some((deltas, gap))
}

// =====================================================================
// PRINT & CUT, SCHIEFE PLATTE (printCut.ts)
// =====================================================================

/// mm – so weit müssen die Marken auseinander liegen
const MIN_MARK_DISTANCE_MM: f64 = 10.0;
/// weicht der Abstand mehr ab, wurde vermutlich die falsche Marke angefahren
const MAX_LENGTH_ERROR_RATIO: f64 = 0.05;

#[derive(Clone, Copy)]
pub struct Fit {
    angle: f64,
    center: Pt,
    dx: f64,
    dy: f64,
    length_a: f64,
    length_b: f64,
    length_error: f64,
}

pub fn two_point_fit(a1: Pt, a2: Pt, b1: Pt, b2: Pt) -> Fit {
    let (ax, ay, bx, by) = (a2.x - a1.x, a2.y - a1.y, b2.x - b1.x, b2.y - b1.y);
    let center = Pt { x: (a1.x + a2.x) / 2.0, y: (a1.y + a2.y) / 2.0 };
    let (length_a, length_b) = (hypot2(ax, ay), hypot2(bx, by));
    let mut angle = jsmath::atan2(by, bx) - jsmath::atan2(ay, ax);
    while angle > PI {
        angle -= 2.0 * PI;
    }
    while angle < -PI {
        angle += 2.0 * PI;
    }
    Fit {
        angle,
        center,
        length_a,
        length_b,
        length_error: length_b - length_a,
        dx: (b1.x + b2.x) / 2.0 - center.x,
        dy: (b1.y + b2.y) / 2.0 - center.y,
    }
}

/// Punkt der Zeichnung → Lage nach dem Ausrichten
pub fn apply_fit(f: &Fit, p: Pt) -> Pt {
    let (c, s) = (jsmath::cos(f.angle), jsmath::sin(f.angle));
    let (x, y) = (p.x - f.center.x, p.y - f.center.y);
    Pt { x: f.center.x + x * c - y * s + f.dx, y: f.center.y + x * s + y * c + f.dy }
}

pub fn plate_fit(c: Pt, e: Pt) -> Fit {
    two_point_fit(Pt { x: 0.0, y: 0.0 }, Pt { x: hypot2(e.x - c.x, e.y - c.y), y: 0.0 }, c, e)
}

fn plate_problem(f: &Fit, units_per_mm: f64) -> &'static str {
    if f.length_b < MIN_MARK_DISTANCE_MM * units_per_mm {
        return "tooClose";
    }
    if f.angle.abs() > (20.0 * PI) / 180.0 {
        "angle"
    } else {
        ""
    }
}

fn fit_problem(f: &Fit, units_per_mm: f64) -> &'static str {
    let min = MIN_MARK_DISTANCE_MM * units_per_mm;
    if f.length_a < min || f.length_b < min {
        return "tooClose";
    }
    if f.length_error.abs() > f.length_a * MAX_LENGTH_ERROR_RATIO {
        return "lengthOff";
    }
    ""
}

/// Reihenfolge der Marken: links vor rechts, bei gleicher Spalte unten vor oben (Stellen 0 und 1)
fn order_marks(a: Pt, b: Pt) -> [usize; 2] {
    if (a.x - b.x).abs() > 1e-6 {
        return if a.x < b.x { [0, 1] } else { [1, 0] };
    }
    if a.y <= b.y {
        [0, 1]
    } else {
        [1, 0]
    }
}

fn fit_json(f: &Fit) -> Value {
    json!({ "angle": f.angle, "center": f.center, "dx": f.dx, "dy": f.dy, "lengthA": f.length_a, "lengthB": f.length_b, "lengthError": f.length_error })
}

// =====================================================================
// LINIE BEMASSEN (lineDim.ts)
// =====================================================================

/// Abweichung (Sinus des Winkels), bis zu der zwei Strecken als eine Gerade gelten
const COLLINEAR: f64 = 1e-3;

fn collinear(a: Pt, b: Pt, c: Pt) -> bool {
    let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, c.x - b.x, c.y - b.y);
    let (lu, lv) = (hypot2(ux, uy), hypot2(vx, vy));
    if lu < 1e-9 || lv < 1e-9 {
        return true;
    }
    (ux * vy - uy * vx).abs() / (lu * lv) < COLLINEAR && ux * vx + uy * vy > 0.0
}

/// Gerades Stück der Kontur am nächsten zum Punkt: (i, j, moves, length); None bei weniger als 2 Punkten oder Länge 0
pub fn pick_segment(pts: &[Pt], closed: bool, at: Pt) -> Option<(usize, usize, usize, f64)> {
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let edges = if closed { n } else { n - 1 };
    let (mut best, mut best_d) = (0usize, f64::INFINITY);
    let mut found = false;
    for e in 0..edges {
        let (a, b) = (pts[e], pts[(e + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let u = if l2 > 0.0 { mx(0.0, mn(1.0, ((at.x - a.x) * dx + (at.y - a.y) * dy) / l2)) } else { 0.0 };
        let d = hypot2(a.x + u * dx - at.x, a.y + u * dy - at.y);
        if d < best_d {
            best_d = d;
            best = e;
            found = true;
        }
    }
    // ohne Treffer (nur NaN) ist best im TypeScript -1: pts[-1] fehlt, das gibt dort NaN
    if !found {
        return None;
    }
    let (mut i, mut j, mut steps) = (best, (best + 1) % n, 0usize);
    while steps < n && (closed || i > 0) && collinear(pts[(i + n - 1) % n], pts[i], pts[j]) {
        i = (i + n - 1) % n;
        steps += 1;
    }
    while steps < n && (closed || j < n - 1) && collinear(pts[i], pts[j], pts[(j + 1) % n]) {
        j = (j + 1) % n;
        steps += 1;
    }
    let length = hypot2(pts[j].x - pts[i].x, pts[j].y - pts[i].y);
    if length < 1e-9 {
        return None;
    }
    let moves = if hypot2(pts[i].x - at.x, pts[i].y - at.y) < hypot2(pts[j].x - at.x, pts[j].y - at.y) { i } else { j };
    Some((i, j, moves, length))
}

/// Neue Punktliste mit neuer Länge des Stücks
pub fn set_segment_length(pts: &[Pt], closed: bool, si: usize, sj: usize, moves: usize, length: f64) -> Vec<Pt> {
    let n = pts.len();
    let fixed_idx = if moves == si { sj } else { si };
    let (fixed, moved) = (pts[fixed_idx], pts[moves]);
    let old = hypot2(moved.x - fixed.x, moved.y - fixed.y);
    if old < 1e-9 || !(length > 0.0) {
        return pts.to_vec();
    }
    let (ux, uy) = ((moved.x - fixed.x) / old, (moved.y - fixed.y) / old);
    let d = length - old;
    let mut out = pts.to_vec();
    let shift = |out: &mut Vec<Pt>, k: usize, by: f64| {
        out[k].x += ux * by;
        out[k].y += uy * by;
    };
    // Indizes von i bis j in Zeichenrichtung (auch über die Naht)
    let mut inside = vec![si];
    let mut k = si;
    while k != sj {
        k = (k + 1) % n;
        inside.push(k);
    }
    for &k in &inside {
        if k == fixed_idx || k == moves {
            continue;
        }
        let at = (pts[k].x - fixed.x) * ux + (pts[k].y - fixed.y) * uy;
        shift(&mut out, k, (at / old) * d);
    }
    shift(&mut out, moves, d);
    if closed {
        for k in 0..n {
            if inside.contains(&k) {
                continue;
            }
            let at = (pts[k].x - fixed.x) * ux + (pts[k].y - fixed.y) * uy;
            if at >= old - 1e-6 {
                shift(&mut out, k, d);
            }
        }
    } else if moves == sj {
        for k in sj + 1..n {
            shift(&mut out, k, d);
        }
    } else {
        for k in 0..si {
            shift(&mut out, k, d);
        }
    }
    out
}

/// Seite der Maßlinie: außerhalb der Form
pub fn dim_side(pts: &[Pt], closed: bool) -> f64 {
    if !closed {
        return 1.0;
    }
    let mut area = 0.0;
    let n = pts.len();
    if n > 0 {
        let mut m = n - 1;
        for k in 0..n {
            area += pts[m].x * pts[k].y - pts[k].x * pts[m].y;
            m = k;
        }
    }
    if area > 0.0 {
        -1.0
    } else {
        1.0
    }
}

// =====================================================================
// TEILE ERKENNEN (parts.ts)
// =====================================================================

struct PartInfo {
    k: usize,
    pts: Vec<shapes::Pt>,
    area: f64,
    bx: shapes::Bounds,
}

/// Gruppe je Form wie `assignPartGroups`: Some(n) = neue Gruppe n (in Reihenfolge des Anlegens), None = Gruppe entfernt,
/// "same" = unverändert (Text, keine brauchbare Kontur, offene Linie ohne Teil und ohne Gruppe). Dazu die Zahl der Teile.
pub fn part_groups(list: &[Value]) -> (Vec<Value>, usize) {
    let mut out: Vec<Value> = vec![json!("same"); list.len()];
    let mut closed: Vec<PartInfo> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (k, s) in list.iter().enumerate() {
        if shapes::truthy(s.get("textData")) || shapes::truthy(s.get("isText")) {
            continue;
        }
        let b = shapes::shape_bounds(s);
        let paths = shapes::shape_to_paths(s);
        let (Some(b), Some(path)) = (b, paths.first()) else { continue };
        if path.pts.len() < 2 {
            continue;
        }
        if shapes::is_closed_shape(s) && path.pts.len() >= 3 {
            closed.push(PartInfo { k, pts: path.pts.clone(), area: shapes::path_area(&path.pts).abs(), bx: b });
        } else {
            open.push(k);
        }
    }
    // Größte zuerst (stabil wie im TypeScript)
    closed.sort_by(|a, b| b.area.partial_cmp(&a.area).unwrap_or(Ordering::Equal));
    let containing = |p: shapes::Pt, min_area: f64, skip: Option<usize>| -> Option<usize> {
        let mut best: Option<usize> = None;
        for (ci, c) in closed.iter().enumerate() {
            if Some(ci) == skip || c.area <= min_area {
                continue;
            }
            if let Some(bi) = best {
                if c.area >= closed[bi].area {
                    continue;
                }
            }
            if p.x < c.bx.min_x || p.x > c.bx.max_x || p.y < c.bx.min_y || p.y > c.bx.max_y {
                continue;
            }
            if shapes::point_in_path(p.x, p.y, &c.pts) {
                best = Some(ci);
            }
        }
        best
    };
    let mut parent: Vec<Option<usize>> = vec![None; closed.len()];
    let mut depth: Vec<usize> = vec![0; closed.len()];
    for ci in 0..closed.len() {
        let par = containing(closed[ci].pts[0], closed[ci].area, Some(ci));
        parent[ci] = par;
        depth[ci] = par.map(|p| depth[p] + 1).unwrap_or(0);
    }
    let root_of = |ci: usize| if depth[ci] % 2 == 0 { ci } else { parent[ci].unwrap_or(ci) };
    let mut group_for: Vec<Option<usize>> = vec![None; closed.len()];
    let (mut parts, mut groups) = (0usize, 0usize);
    let mut gid = |root: usize, parts: &mut usize| -> usize {
        if let Some(g) = group_for[root] {
            return g;
        }
        let g = groups;
        groups += 1;
        group_for[root] = Some(g);
        *parts += 1;
        g
    };
    for ci in 0..closed.len() {
        let g = gid(root_of(ci), &mut parts);
        out[closed[ci].k] = json!(g);
    }
    // Offene Linien gehören zu dem Teil, auf dem sie liegen
    for &k in &open {
        let p = shapes::shape_to_paths(&list[k])[0].pts[0];
        match containing(p, 0.0, None) {
            Some(host) => {
                let g = gid(root_of(host), &mut parts);
                out[k] = json!(g);
            }
            None => {
                if list[k].get("groupId").is_some() {
                    out[k] = Value::Null;
                }
                parts += 1;
            }
        }
    }
    (out, parts)
}

/// Gruppen-Nummern nach erstem Auftreten in der Liste (so sind beide Seiten vergleichbar)
fn renumber(groups: &mut [Value]) {
    let mut map: Vec<(u64, usize)> = Vec::new();
    for g in groups.iter_mut() {
        if let Some(n) = g.as_u64() {
            let idx = match map.iter().find(|(a, _)| *a == n) {
                Some(&(_, i)) => i,
                None => {
                    map.push((n, map.len()));
                    map.len() - 1
                }
            };
            *g = json!(idx);
        }
    }
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "flatten")]
    Flatten { nodes: Vec<BezNode>, closed: bool },
    #[serde(rename = "distribute")]
    Distribute { items: Vec<Extent> },
    /// Print & Cut: die zwei Marken (Mitte, in der Reihenfolge der Auswahl), ihre gemessene Lage, Punkte zum Umrechnen
    #[serde(rename = "printCut")]
    PrintCut {
        marks: [Pt; 2],
        b1: Pt,
        b2: Pt,
        #[serde(rename = "unitsPerMm")]
        units_per_mm: f64,
        probe: Vec<Pt>,
    },
    /// Linie bemaßen: Stück am Klickpunkt und Seite der Maßlinie
    #[serde(rename = "lineDimPick")]
    LineDimPick { pts: Vec<Pt>, closed: bool, at: Pt },
    /// Linie bemaßen: neue Länge des Stücks
    #[serde(rename = "lineDimSet")]
    LineDimSet { pts: Vec<Pt>, closed: bool, i: usize, j: usize, moves: usize, length: f64 },
    /// Teile erkennen: die Formen, wie sie vor dem Gruppieren waren
    #[serde(rename = "partGroups")]
    PartGroups { shapes: Vec<Value> },
    /// Ortho: liegt der Punkt eher waagerecht (true) oder senkrecht (false) zum Bezugspunkt?
    #[serde(rename = "ortho")]
    Ortho {
        #[serde(default)]
        from: Value,
        #[serde(default)]
        p: Value,
    },
    /// Schiefe Platte: Ecke und Punkt auf der Kante
    #[serde(rename = "plate")]
    Plate {
        c: Pt,
        e: Pt,
        #[serde(rename = "unitsPerMm")]
        units_per_mm: f64,
        probe: Vec<Pt>,
    },
}

/// Ortho: Punkt waagerecht (true: Y vom Bezugspunkt) oder senkrecht (false: X vom Bezugspunkt) ausrichten – was näher liegt
pub fn ortho_horizontal(fx: f64, fy: f64, px: f64, py: f64) -> bool {
    (px - fx).abs() >= (py - fy).abs()
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Flatten { nodes, closed } => json!(flatten(nodes, *closed)),
        Job::Distribute { items } => match distribute_deltas(items) {
            Some((deltas, gap)) => json!({ "deltas": deltas, "gap": gap }),
            None => Value::Null,
        },
        Job::PrintCut { marks, b1, b2, units_per_mm, probe } => {
            let order = order_marks(marks[0], marks[1]);
            let f = two_point_fit(marks[order[0]], marks[order[1]], *b1, *b2);
            json!({ "order": order, "fit": fit_json(&f), "problem": fit_problem(&f, *units_per_mm), "moved": probe.iter().map(|&q| apply_fit(&f, q)).collect::<Vec<_>>() })
        }
        Job::LineDimPick { pts, closed, at } => json!({
            "seg": pick_segment(pts, *closed, *at).map(|(i, j, moves, length)| json!({ "i": i, "j": j, "moves": moves, "length": length })),
            "side": dim_side(pts, *closed),
        }),
        Job::LineDimSet { pts, closed, i, j, moves, length } => json!(set_segment_length(pts, *closed, *i, *j, *moves, *length)),
        Job::PartGroups { shapes } => {
            let (mut groups, parts) = part_groups(shapes);
            renumber(&mut groups);
            json!({ "groups": groups, "parts": parts })
        }
        Job::Ortho { from, p } => {
            // Zahlen wie im Fenster (Number(…): fehlt = NaN, keine endliche als Text)
            let n = |v: &Value, k: &str| crate::jobtext::js_number(v.get(k));
            json!(ortho_horizontal(n(from, "x"), n(from, "y"), n(p, "x"), n(p, "y")))
        }
        Job::Plate { c, e, units_per_mm, probe } => {
            let f = plate_fit(*c, *e);
            json!({ "fit": fit_json(&f), "problem": plate_problem(&f, *units_per_mm), "moved": probe.iter().map(|&q| apply_fit(&f, q)).collect::<Vec<_>>() })
        }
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
    fn ortho_picks_the_nearer_axis() {
        assert!(ortho_horizontal(0.0, 0.0, 10.0, 3.0));
        assert!(!ortho_horizontal(0.0, 0.0, 3.0, -10.0));
        assert!(ortho_horizontal(1.0, 1.0, 4.0, 4.0)); // gleich weit: waagerecht
        assert!(!ortho_horizontal(0.0, 0.0, f64::NAN, 1.0));
        let j: Job = serde_json::from_value(json!({ "op": "ortho", "from": { "x": 0, "y": 0 }, "p": { "x": 2, "y": "NaN" } })).unwrap();
        assert_eq!(run(&j), json!(false));
    }

    #[test]
    fn same_edit_math_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/editmath-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 15, "too few cases: {}", cases.len());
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
