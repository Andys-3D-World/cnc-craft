//! BEARBEITEN-BEFEHLE – Zwilling von `src/editor/dogbone.ts` (addDogbones: Dogbones und T-Bones in Innenecken) und
//! `src/editor/thickness.ts` (adjustThickness: Schlitze, Zapfen und Rechteck-Löcher auf eine andere Materialstärke,
//! guessThickness: Vorschlag für die gezeichnete Stärke).
//!
//! Beide arbeiten auf Kopien der Formen (shapes.rs liest und ändert sie). Folgt dem TypeScript Zeile für Zeile.
//! Nur Vergleich: übernommen wird weiter, was das Fenster gerechnet hat. Verglichen werden die Pfade der Formen danach,
//! die Markierungen und die Zählungen. Gemeinsame Fälle: `tests/fixtures/editops-cases.json.gz`.

use crate::edgerows::Outline;
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyoffset::offset_polygon;
use crate::shapes::{convert_to_polyline, group_bounds, path_area, scale_shape, shape_to_paths, truthy, update_polyline_bounds, Pt};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::f64::consts::PI;

const MM_TO_PIXEL: f64 = 2.0;

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
fn sub(a: Pt, b: Pt) -> Pt {
    p(a.x - b.x, a.y - b.y)
}
fn len(v: Pt) -> f64 {
    hypot2(v.x, v.y)
}
fn dot(a: Pt, b: Pt) -> f64 {
    a.x * b.x + a.y * b.y
}
fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}
fn unit(v: Pt) -> Pt {
    let l = len(v);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    p(v.x / l, v.y / l)
}
fn neg(v: Pt) -> Pt {
    p(-v.x, -v.y)
}
/// Math.sign
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// Doppelte und gerade durchlaufende Punkte weg (Importe zerlegen Kanten oft in mehrere Stücke)
fn simplify(src: &[Pt]) -> Vec<Pt> {
    let mut pts = src.to_vec();
    let eps = 0.005 * MM_TO_PIXEL;
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        let mut i: isize = 0;
        while (i as usize) < pts.len() && pts.len() > 3 {
            let n = pts.len();
            let iu = i as usize;
            let (a, q, b) = (pts[(iu + n - 1) % n], pts[iu], pts[(iu + 1) % n]);
            let ab = sub(b, a);
            let l = len(ab);
            let off = if l > 1e-9 { cross(ab, sub(q, a)).abs() / l } else { len(sub(q, a)) };
            if len(sub(q, a)) < eps || (off < eps && dot(sub(q, a), sub(b, q)) >= 0.0) {
                pts.remove(iu);
                i -= 1;
                changed = true;
            }
            i += 1;
        }
    }
    pts
}

fn loop_of(s: &Value) -> Option<Vec<Pt>> {
    let kind = s["type"].as_str().unwrap_or("");
    let closed_poly = kind == "polyline" && truthy(s.get("closed"));
    if closed_poly || kind == "rect" {
        shape_to_paths(s).into_iter().next().map(|q| q.pts)
    } else {
        None
    }
}

fn set_points(s: &mut Value, pts: &[Pt]) {
    if s["type"] == "rect" {
        convert_to_polyline(s);
    }
    if let Some(m) = s.as_object_mut() {
        m.insert("points".into(), json!(pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>()));
        m.insert("closed".into(), json!(true));
        m.shift_remove("bez");
    }
    update_polyline_bounds(s);
}

/// Pfade einer Form für den Vergleich: Art, Kennung, Pfade, ob noch Bézier-Knoten dran sind
fn shape_summary(s: &Value) -> Value {
    let paths: Vec<Value> = shape_to_paths(s).iter().map(|q| json!({ "pts": q.pts.iter().map(|r| [r.x, r.y]).collect::<Vec<_>>(), "closed": q.closed })).collect();
    json!({ "id": s.get("id").cloned().unwrap_or(Value::Null), "type": s.get("type").cloned().unwrap_or(Value::Null), "paths": paths, "bez": s.get("bez").is_some() })
}

// ---------- Dogbones ----------

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BoneOptions {
    pub kind: String,
    pub tside: String,
    #[serde(deserialize_with = "nan_num")]
    pub radius: f64,
    #[serde(deserialize_with = "nan_num")]
    pub extra: f64,
    #[serde(deserialize_with = "nan_num")]
    pub max_angle: f64,
    #[serde(deserialize_with = "nan_num")]
    pub min_edge: f64,
}

#[derive(Clone, Copy)]
struct Bone {
    c: Pt,
    a: f64,
    b: f64,
    pa: Pt,
    pb: Pt,
}

struct BoneCount {
    marks: Vec<(Pt, f64)>,
    corners: usize,
    tight: usize,
}

/// Kreisbogen von A nach B um c, der durchs Material läuft. Ohne A und B selbst
fn arc_points(pc: Pt, u1: Pt, u2: Pt, c: Pt, r: f64, a_pt: Pt, b_pt: Pt) -> Vec<Pt> {
    let s = sign(cross(neg(u1), u2));
    let in_wedge = |q: Pt| {
        let v = sub(q, pc);
        cross(neg(u1), v) * s > 1e-9 && cross(v, u2) * s > 1e-9
    };
    let a0 = jsmath::atan2(a_pt.y - c.y, a_pt.x - c.x);
    let a1 = jsmath::atan2(b_pt.y - c.y, b_pt.x - c.x);
    let mut ccw = a1 - a0;
    while ccw <= 1e-9 {
        ccw += 2.0 * PI;
    }
    let cw = ccw - 2.0 * PI;
    let at = |sw: f64, f: f64| p(c.x + r * jsmath::cos(a0 + sw * f), c.y + r * jsmath::sin(a0 + sw * f));
    let outside = |sw: f64| [0.25, 0.5, 0.75].iter().filter(|&&f| !in_wedge(at(sw, f))).count();
    let sweep = if outside(ccw) >= outside(cw) { ccw } else { cw };
    let tol = 0.005 * MM_TO_PIXEL;
    let step = if r > tol { 2.0 * jsmath::acos(1.0 - tol / r) } else { PI / 8.0 };
    let n = mx(6.0, (sweep.abs() / step).ceil());
    let mut out = vec![];
    let mut k = 1.0;
    while k < n {
        out.push(at(sweep, k / n));
        k += 1.0;
    }
    out
}

/// Dogbones in eine Kontur einsetzen. cutter_side = +1: Fräser links der Kanten, −1: rechts. R in Pixeln
fn add_bones(pts: &[Pt], cutter_side: f64, big_r: f64, o: &BoneOptions, res: &mut BoneCount) -> Option<Vec<Pt>> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let at = |i: isize| pts[(((i % n as isize) + n as isize) % n as isize) as usize];
    let max_cos = jsmath::cos(mn(179.0, mx(1.0, o.max_angle)) * PI / 180.0);
    let min_edge = mx(0.01, o.min_edge) * MM_TO_PIXEL;
    let edge_len: Vec<f64> = (0..n).map(|i| len(sub(at(i as isize + 1), pts[i]))).collect();
    let mut bones: Vec<Option<Bone>> = vec![None; n];
    for i in 0..n {
        let pc = pts[i];
        let (d1, d2) = (sub(pc, at(i as isize - 1)), sub(at(i as isize + 1), pc));
        let (l_in, l_out) = (edge_len[(i + n - 1) % n], edge_len[i]);
        if l_in < min_edge || l_out < min_edge {
            continue;
        }
        if cross(d1, d2) * cutter_side <= 0.0 {
            continue;
        }
        let (u1, u2) = (unit(d1), unit(d2));
        let cos_a = dot(neg(u1), u2);
        if cos_a < max_cos - 1e-9 {
            continue;
        }
        let w = if o.kind == "tbone" {
            let in_longer = l_in >= l_out;
            if (o.tside == "long") == in_longer {
                neg(u1)
            } else {
                u2
            }
        } else {
            unit(p(u2.x - u1.x, u2.y - u1.y))
        };
        let c = p(pc.x + w.x * big_r, pc.y + w.y * big_r);
        let a = mx(0.0, 2.0 * big_r * dot(neg(u1), w));
        let b = mx(0.0, 2.0 * big_r * dot(u2, w));
        let prev_b = bones[(i + n - 1) % n].map(|q| q.b).unwrap_or(0.0);
        if a + prev_b > l_in + 1e-6 || b > l_out + 1e-6 {
            res.tight += 1;
            continue;
        }
        bones[i] = Some(Bone { c, a, b, pa: p(pc.x - u1.x * a, pc.y - u1.y * a), pb: p(pc.x + u2.x * b, pc.y + u2.y * b) });
    }
    // die letzte Ecke hat die erste beim Prüfen noch nicht gekannt
    if let (Some(last), Some(first)) = (bones[n - 1], bones[0]) {
        if n > 1 && last.b + first.a > edge_len[n - 1] + 1e-6 {
            bones[n - 1] = None;
            res.tight += 1;
        }
    }
    if bones.iter().all(|b| b.is_none()) {
        return None;
    }
    let mut out: Vec<Pt> = vec![];
    let near = |a: Pt, b: Pt| len(sub(a, b)) < 1e-6;
    for i in 0..n {
        let pc = pts[i];
        let Some(bn) = bones[i] else {
            out.push(pc);
            continue;
        };
        let (u1, u2) = (unit(sub(pc, at(i as isize - 1))), unit(sub(at(i as isize + 1), pc)));
        let a_pt = if near(bn.pa, pc) { pc } else { bn.pa };
        let b_pt = if near(bn.pb, pc) { pc } else { bn.pb };
        if out.last().is_none_or(|&l| !near(l, a_pt)) {
            out.push(a_pt);
        }
        out.extend(arc_points(pc, u1, u2, bn.c, big_r, a_pt, b_pt));
        out.push(b_pt);
        res.marks.push((bn.c, big_r));
        res.corners += 1;
    }
    if out.len() > 1 && near(out[0], out[out.len() - 1]) {
        out.pop();
    }
    Some(out)
}

fn cutter_inside(s: &Value, is_hole: bool, in_pocket: bool) -> bool {
    if in_pocket {
        return false;
    }
    match s["millingMode"].as_str() {
        Some("inside") | Some("pocket") => true,
        Some("outside") => false,
        _ => is_hole,
    }
}

/// Dogbones auf Kopien der Formen
/// Formen fürs Ergebnis: ganz (das Fenster übernimmt sie) oder nur die Zusammenfassung (Vergleich)
fn shapes_out(shapes: &[Value], full: bool) -> Vec<Value> {
    if full {
        shapes.to_vec()
    } else {
        shapes.iter().map(shape_summary).collect()
    }
}

/// Dogbones auf Kopien der Formen: full = die ganzen Formen (wie addDogbones im Fenster), sonst ihre Zusammenfassung
pub fn add_dogbones(src: &[Value], o: &BoneOptions, full: bool) -> Value {
    let (shapes, res) = dogbone_shapes(src, o);
    json!({ "shapes": shapes_out(&shapes, full), "marks": res.marks.iter().map(|(c, r)| json!({ "c": { "x": c.x, "y": c.y }, "r": r })).collect::<Vec<_>>(),
        "corners": res.corners, "tight": res.tight })
}

/// Die geänderten Kopien selbst (für den Knoten „Dogbones“) mit Anzahl Ecken und zu kurzer Kanten
pub(crate) fn dogbones_for_node(src: &[Value], o: &BoneOptions) -> (Vec<Value>, usize, usize) {
    let (shapes, res) = dogbone_shapes(src, o);
    (shapes, res.corners, res.tight)
}

fn dogbone_shapes(src: &[Value], o: &BoneOptions) -> (Vec<Value>, BoneCount) {
    let mut shapes: Vec<Value> = src.to_vec();
    let mut res = BoneCount { marks: vec![], corners: 0, tight: 0 };
    let big_r = (mx(0.0, o.radius) + mx(0.0, o.extra)) * MM_TO_PIXEL;
    if big_r > 0.0 {
        let loops: Vec<Option<Vec<Pt>>> = shapes.iter().map(loop_of).collect();
        let areas: Vec<f64> = loops.iter().map(|q| q.as_ref().filter(|q| q.len() >= 3).map(|q| path_area(q).abs()).unwrap_or(0.0)).collect();
        let outlines: Vec<Option<Outline>> = loops.iter().map(|q| q.as_deref().map(Outline::of)).collect();
        for i in 0..shapes.len() {
            let Some(raw) = loops[i].clone().filter(|r| r.len() >= 3) else { continue };
            // Loch = liegt in ungerade vielen größeren Konturen; Insel = die nächste größere Kontur ist eine Tasche
            let (mut depth, mut parent): (usize, Option<usize>) = (0, None);
            for (j, q) in outlines.iter().enumerate() {
                let Some(q) = q else { continue };
                if j == i || areas[j] <= areas[i] || !q.holds(raw[0].x, raw[0].y) {
                    continue;
                }
                depth += 1;
                if parent.is_none_or(|pp| areas[j] < areas[pp]) {
                    parent = Some(j);
                }
            }
            let in_pocket = parent.is_some_and(|pp| shapes[pp]["millingMode"] == "pocket");
            let pts = simplify(&raw);
            let side = sign(path_area(&pts)) * if cutter_inside(&shapes[i], depth % 2 == 1, in_pocket) { 1.0 } else { -1.0 };
            let Some(out) = add_bones(&pts, side, big_r, o, &mut res) else { continue };
            set_points(&mut shapes[i], &out);
        }
    }
    (shapes, res)
}

// ---------- Materialstärke ----------

#[derive(Deserialize, Clone, Debug)]
pub struct ThickOptions {
    #[serde(deserialize_with = "nan_num")]
    pub from: f64,
    #[serde(deserialize_with = "nan_num")]
    pub to: f64,
    #[serde(deserialize_with = "nan_num")]
    pub tol: f64,
    pub slots: bool,
    pub tabs: bool,
    pub holes: bool,
    #[serde(deserialize_with = "nan_num")]
    pub scale: f64,
    #[serde(deserialize_with = "nan_num")]
    pub kerf: f64,
}

fn sin_tol() -> f64 {
    jsmath::sin(4.0 * PI / 180.0)
}
const MIN_WALL: f64 = 0.4 * MM_TO_PIXEL;

struct ThickCount {
    slots: usize,
    tabs: usize,
    holes: usize,
    tight: usize,
}

/// Schlitze / Zapfen in einer Kontur umrechnen. mat_side = +1: Material links der Kanten
fn adjust_loop(pts: &mut [Pt], mat_side: f64, w0: f64, w1: f64, tol: f64, o: &ThickOptions, res: &mut ThickCount) -> Vec<([usize; 4], &'static str)> {
    let n = pts.len();
    let mut found = vec![];
    if n < 6 {
        return found;
    }
    let st = sin_tol();
    let mut used = vec![false; n];
    let mut moves: Vec<([usize; 2], Pt)> = vec![];
    for i in 0..n {
        let ids = [i % n, (i + 1) % n, (i + 2) % n, (i + 3) % n];
        if ids.iter().any(|&k| used[k]) {
            continue;
        }
        let (p1, p2, p3, p4) = (pts[ids[0]], pts[ids[1]], pts[ids[2]], pts[ids[3]]);
        let m = sub(p3, p2);
        let w = len(m);
        if (w - w0).abs() > tol {
            continue;
        }
        let (d1, d2) = (sub(p2, p1), sub(p4, p3));
        if len(d1) < MIN_WALL || len(d2) < MIN_WALL {
            continue;
        }
        let (mu, u1, u2) = (unit(m), unit(d1), unit(d2));
        if dot(u1, mu).abs() > st || dot(u2, mu).abs() > st || dot(u1, u2) > -0.99 {
            continue;
        }
        let tab = cross(d1, m) * mat_side > 0.0;
        if if tab { !o.tabs } else { !o.slots } {
            continue;
        }
        let delta = (w1 - w) / 2.0;
        if delta > 0.0 {
            let before = dot(sub(p1, pts[(i + n - 1) % n]), mu);
            let after = dot(sub(pts[(i + 4) % n], p4), mu);
            if before < delta + 0.05 * MM_TO_PIXEL || after < delta + 0.05 * MM_TO_PIXEL {
                res.tight += 1;
                continue;
            }
        }
        for &k in &ids {
            used[k] = true;
        }
        moves.push(([ids[0], ids[1]], p(-mu.x * delta, -mu.y * delta)));
        moves.push(([ids[2], ids[3]], p(mu.x * delta, mu.y * delta)));
        if tab {
            res.tabs += 1;
        } else {
            res.slots += 1;
        }
        found.push((ids, if tab { "tab" } else { "slot" }));
    }
    for (idx, d) in moves {
        for k in idx {
            pts[k].x += d.x;
            pts[k].y += d.y;
        }
    }
    found
}

/// Rechteck-Loch (4 Ecken, rechte Winkel): Seite ≈ alte Stärke → in dieser Richtung auf die neue Stärke
fn adjust_rect_hole(pts: &mut [Pt], w0: f64, w1: f64, tol: f64, res: &mut ThickCount) -> bool {
    if pts.len() != 4 {
        return false;
    }
    let st = sin_tol();
    let e: Vec<Pt> = (0..4).map(|i| sub(pts[(i + 1) % 4], pts[i])).collect();
    for i in 0..4 {
        if dot(unit(e[i]), unit(e[(i + 1) % 4])).abs() > st {
            return false;
        }
    }
    let mut hit = false;
    for (dir, a, b) in [(1usize, [0usize, 1], [2usize, 3]), (0, [3, 0], [1, 2])] {
        let w = len(e[dir]);
        if (w - w0).abs() > tol {
            continue;
        }
        let u = unit(e[dir]);
        let delta = (w1 - w) / 2.0;
        for k in a {
            pts[k].x -= u.x * delta;
            pts[k].y -= u.y * delta;
        }
        for k in b {
            pts[k].x += u.x * delta;
            pts[k].y += u.y * delta;
        }
        hit = true;
    }
    if hit {
        res.holes += 1;
    }
    hit
}

/// Umrechnen auf Kopien der Formen: full = die ganzen Formen (wie adjustThickness im Fenster), sonst ihre Zusammenfassung
pub fn adjust_thickness(src: &[Value], o: &ThickOptions, full: bool) -> Value {
    let mut shapes: Vec<Value> = src.to_vec();
    let mut res = ThickCount { slots: 0, tabs: 0, holes: 0, tight: 0 };
    let mut marks: Vec<Value> = vec![];
    let sc = if o.scale > 0.0 { o.scale / 100.0 } else { 1.0 };
    if (sc - 1.0).abs() > 1e-9 {
        if let Some(b) = group_bounds(&shapes) {
            let (cx, cy) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            for s in shapes.iter_mut() {
                scale_shape(s, cx, cy, sc, sc);
            }
        }
    }
    let (w0, w1, tol) = (o.from * sc * MM_TO_PIXEL, o.to * MM_TO_PIXEL, mx(0.01, o.tol) * MM_TO_PIXEL);
    let loops: Vec<Option<Vec<Pt>>> = shapes.iter().map(loop_of).collect();
    let areas: Vec<f64> = loops.iter().map(|q| q.as_ref().filter(|q| q.len() >= 3).map(|q| path_area(q).abs()).unwrap_or(0.0)).collect();
    let outlines: Vec<Option<Outline>> = loops.iter().map(|q| q.as_deref().map(Outline::of)).collect();
    let mark_pts = |v: &[Pt]| json!(v.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>());
    for i in 0..shapes.len() {
        let Some(raw) = loops[i].clone().filter(|r| r.len() >= 3) else { continue };
        let depth = outlines.iter().enumerate().filter(|(j, q)| q.as_ref().is_some_and(|q| *j != i && areas[*j] > areas[i] && q.holds(raw[0].x, raw[0].y))).count();
        let is_hole = depth % 2 == 1;
        let mut pts = simplify(&raw);
        let mat_side = sign(path_area(&pts)) * if is_hole { -1.0 } else { 1.0 };
        let found = adjust_loop(&mut pts, mat_side, w0, w1, tol, o, &mut res);
        for (idx, kind) in &found {
            marks.push(json!({ "pts": mark_pts(&idx.iter().map(|&k| pts[k]).collect::<Vec<_>>()), "kind": kind }));
        }
        let mut changed = !found.is_empty();
        if !changed && is_hole && o.holes && adjust_rect_hole(&mut pts, w0, w1, tol, &mut res) {
            changed = true;
            let mut ring = pts.clone();
            ring.push(pts[0]);
            marks.push(json!({ "pts": mark_pts(&ring), "kind": "hole" }));
        }
        if o.kerf > 0.0 {
            let xy: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.y]).collect();
            if let Some(off) = offset_polygon(&xy, (if is_hole { -1.0 } else { 1.0 }) * o.kerf / 2.0 * MM_TO_PIXEL, 0.01).into_iter().next() {
                if off.len() >= 3 {
                    pts = off.iter().map(|&[x, y]| p(x, y)).collect();
                    changed = true;
                }
            }
        }
        if !changed {
            continue;
        }
        set_points(&mut shapes[i], &pts);
    }
    json!({ "shapes": shapes_out(&shapes, full), "marks": marks, "slots": res.slots, "tabs": res.tabs, "holes": res.holes, "tight": res.tight })
}

/// Häufigste Breite schmaler U-Formen (1–12 mm) als Vorschlag für die gezeichnete Stärke
pub fn guess_thickness(src: &[Value]) -> Option<f64> {
    let st = sin_tol();
    let mut count: Vec<(f64, usize)> = vec![];
    for s in src {
        let Some(raw) = loop_of(s) else { continue };
        let pts = simplify(&raw);
        let n = pts.len();
        if n < 4 {
            continue;
        }
        for i in 0..n {
            let (p1, p2, p3, p4) = (pts[i % n], pts[(i + 1) % n], pts[(i + 2) % n], pts[(i + 3) % n]);
            let (m, d1, d2) = (sub(p3, p2), sub(p2, p1), sub(p4, p3));
            let w = len(m) / MM_TO_PIXEL;
            if w < 1.0 || w > 12.0 || len(d1) < MIN_WALL || len(d2) < MIN_WALL {
                continue;
            }
            let mu = unit(m);
            if dot(unit(d1), mu).abs() > st || dot(unit(d2), mu).abs() > st || dot(unit(d1), unit(d2)) > -0.99 {
                continue;
            }
            let k = js_round(w * 10.0) / 10.0;
            match count.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1 += 1,
                None => count.push((k, 1)),
            }
        }
    }
    let (mut best, mut best_n) = (None, 0);
    for &(k, c) in &count {
        if c > best_n {
            best_n = c;
            best = Some(k);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_edit_ops_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("editops-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let bones = all["bones"].as_array().unwrap();
        for c in bones {
            let src: Vec<Value> = serde_json::from_value(c["src"].clone()).unwrap();
            let o: BoneOptions = serde_json::from_value(c["o"].clone()).unwrap();
            assert_eq!(exact_diff(&add_dogbones(&src, &o, false), &c["want"], ""), None, "{}", c["name"]);
            // die ganzen Formen (die übernimmt das Fenster in der App): jedes Feld gleich
            let full = add_dogbones(&src, &o, true);
            assert_eq!(exact_diff(&full, &c["full"], ""), None, "{} (whole shapes)", c["name"]);
            assert_eq!(crate::ornament::same_keys(&full, &c["full"], ""), None, "{} (fields)", c["name"]);
        }
        let thick = all["thick"].as_array().unwrap();
        for c in thick {
            let src: Vec<Value> = serde_json::from_value(c["src"].clone()).unwrap();
            let o: ThickOptions = serde_json::from_value(c["o"].clone()).unwrap();
            assert_eq!(exact_diff(&adjust_thickness(&src, &o, false), &c["want"], ""), None, "{}", c["name"]);
            let full = adjust_thickness(&src, &o, true);
            assert_eq!(exact_diff(&full, &c["full"], ""), None, "{} (whole shapes)", c["name"]);
            assert_eq!(crate::ornament::same_keys(&full, &c["full"], ""), None, "{} (fields)", c["name"]);
            assert_eq!(exact_diff(&json!(guess_thickness(&src)), &c["guess"], ""), None, "guess {}", c["name"]);
        }
        assert!(bones.len() >= 15 && thick.len() >= 15);
        println!("{} dogbone and {} thickness cases the same as dogbone.ts and thickness.ts", bones.len(), thick.len());
    }
}
