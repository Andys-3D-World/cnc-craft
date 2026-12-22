//! PFAD-WERKZEUGE – Zwilling der Rechnung in
//!   `src/editor/dedupe.ts`      Doppelte Linien entfernen
//!   `src/editor/simplify.ts`    Form vereinfachen (Douglas-Peucker, echte Ecken bleiben)
//!   `src/editor/perforate.ts`   Perforieren, Stellen gleichmäßig auf einer Strecke verteilen
//!   `src/editor/joinExplode.ts` Verbinden, Auflösen, Strecken
//!   `src/joinPaths.ts`          offene Pfade zu geschlossenen verbinden (Vektoren schließen, Außen/Innen/Tasche)
//!
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was in die Zeichnung kommt, bestimmt weiter das Fenster
//! (editTools.ts, commands.ts, cmdLine.ts, healDialog.ts, offsetModes.ts). Formen kommen als Nummern (Stelle in der
//! Liste) statt als Objekte. Gemeinsame Fälle: `tests/fixtures/pathops-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::trim::{path_length, slice_path, Path, Pt, Span};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

type Seg = (Pt, Pt);

fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
fn dist(a: Pt, b: Pt) -> f64 {
    hypot2(a.x - b.x, a.y - b.y)
}
/// Array.prototype.sort mit (a, b) => a - b: stabil, NaN zählt als gleich
fn by(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

// =====================================================================
// DOPPELTE LINIEN (dedupe.ts)
// =====================================================================

#[derive(Clone, Copy)]
struct BBox {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

fn bbox_of(p: &Path) -> BBox {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in &p.pts {
        min_x = mn(min_x, q.x);
        max_x = mx(max_x, q.x);
        min_y = mn(min_y, q.y);
        max_y = mx(max_y, q.y);
    }
    BBox { min_x, min_y, max_x, max_y }
}

fn area_abs(pts: &[Pt]) -> f64 {
    let n = pts.len();
    let mut a = 0.0;
    if n == 0 {
        return 0.0;
    }
    let mut j = n - 1;
    for i in 0..n {
        a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
        j = i;
    }
    a.abs() / 2.0
}

fn segs_of(p: &Path) -> Vec<Seg> {
    let mut v = p.pts.clone();
    if p.closed && !p.pts.is_empty() {
        v.push(p.pts[0]);
    }
    (1..v.len()).map(|i| (v[i - 1], v[i])).collect()
}

fn dist_to_seg(q: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let u = if l2 > 0.0 { mx(0.0, mn(1.0, ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2)) } else { 0.0 };
    hypot2(a.x + u * dx - q.x, a.y + u * dy - q.y)
}

/// Raster über die schon behaltenen Strecken: schnelle Frage „was liegt hier in der Nähe?“
struct SegGrid {
    cells: HashMap<(i64, i64), Vec<usize>>,
    cell: f64,
    segs: Vec<Seg>,
}

impl SegGrid {
    fn new(size: f64) -> Self {
        SegGrid { cells: HashMap::new(), cell: mx(1.0, size / 200.0), segs: Vec::new() }
    }
    fn keys(&self, a: Pt, b: Pt, pad: f64) -> Vec<(i64, i64)> {
        let c = self.cell;
        let x0 = ((mn(a.x, b.x) - pad) / c).floor();
        let x1 = ((mx(a.x, b.x) + pad) / c).floor();
        let y0 = ((mn(a.y, b.y) - pad) / c).floor();
        let y1 = ((mx(a.y, b.y) + pad) / c).floor();
        let mut out = Vec::new();
        // NaN oder ±Unendlich: im TypeScript läuft die Schleife dann gar nicht (bzw. ewig) – hier gar nicht
        if !(x0.is_finite() && x1.is_finite() && y0.is_finite() && y1.is_finite()) {
            return out;
        }
        for x in x0 as i64..=x1 as i64 {
            for y in y0 as i64..=y1 as i64 {
                out.push((x, y));
            }
        }
        out
    }
    fn add(&mut self, s: Seg) {
        let idx = self.segs.len();
        self.segs.push(s);
        for k in self.keys(s.0, s.1, 0.0) {
            self.cells.entry(k).or_default().push(idx);
        }
    }
    /// Strecken in der Nähe, jede einmal, in der Reihenfolge wie das Set im TypeScript
    fn near(&self, a: Pt, b: Pt, pad: f64) -> Vec<usize> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for k in self.keys(a, b, pad) {
            if let Some(l) = self.cells.get(&k) {
                for &i in l {
                    if seen.insert(i) {
                        out.push(i);
                    }
                }
            }
        }
        out
    }
}

/// Liegt jeder Punkt von a auf der Kontur b?
fn points_on(a: &Path, b_segs: &[Seg], tol: f64) -> bool {
    a.pts.iter().all(|&q| b_segs.iter().any(|s| dist_to_seg(q, s.0, s.1) <= tol))
}

/// Stücke der Kontur (als Stationen), die auf schon behaltenen Strecken liegen; zusammengefasst und sortiert
fn covered_spans(path: &Path, grid: &SegGrid, tol: f64) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut run = 0.0;
    for (a, b) in segs_of(path) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = hypot2(dx, dy);
        if len < 1e-9 {
            continue;
        }
        for i in grid.near(a, b, tol) {
            let (c, d) = grid.segs[i];
            let uc = ((c.x - a.x) * dx + (c.y - a.y) * dy) / (len * len);
            let ud = ((d.x - a.x) * dx + (d.y - a.y) * dy) / (len * len);
            let lo = mx(0.0, mn(uc, ud));
            let hi = mn(1.0, mx(uc, ud));
            if hi <= lo {
                continue;
            }
            let p_lo = p(a.x + dx * lo, a.y + dy * lo);
            let p_hi = p(a.x + dx * hi, a.y + dy * hi);
            if dist_to_seg(p_lo, c, d) <= tol && dist_to_seg(p_hi, c, d) <= tol {
                spans.push(Span { from: run + lo * len, to: run + hi * len });
            }
        }
        run += len;
    }
    spans.sort_by(|x, y| by(x.from, y.from));
    let mut merged: Vec<Span> = Vec::new();
    // Kleine Lücken zwischen zwei Treffern schließen: Vielecke treffen sich nicht auf den hundertstel Millimeter
    for s in spans {
        match merged.last_mut() {
            Some(last) if s.from <= last.to + tol => last.to = mx(last.to, s.to),
            _ => merged.push(s),
        }
    }
    // Winzige Treffer sind nur Berührungen an einem Kreuzungspunkt
    merged.into_iter().filter(|s| s.to - s.from > 4.0 * tol).collect()
}

/// Ergebnis wie `findDuplicates` (Formen als Stelle in `paths`): removeWhole, trims (ref, keep), removed
pub fn find_duplicates(paths: &[Path], tol: f64) -> Value {
    let usable: Vec<usize> = (0..paths.len()).filter(|&i| paths[i].pts.len() >= 2).collect();
    let mut remove_whole: Vec<usize> = Vec::new();
    let mut trims: Vec<Value> = Vec::new();
    let mut removed: Vec<Path> = Vec::new();
    if usable.is_empty() {
        return json!({ "removeWhole": remove_whole, "trims": trims, "removed": removed });
    }
    let mut size = 1.0;
    for &i in &usable {
        let b = bbox_of(&paths[i]);
        size = mx(size, mx(b.max_x - b.min_x, b.max_y - b.min_y));
    }
    let mut grid = SegGrid::new(size);

    // Reihenfolge: geschlossene zuerst (größte zuerst), dann offene (längste zuerst); gleiche behalten ihre Reihenfolge
    struct C {
        i: usize,
        a: f64,
        len: f64,
        bx: BBox,
        segs: Vec<Seg>,
    }
    let mut closed: Vec<C> = usable
        .iter()
        .filter(|&&i| paths[i].closed)
        .map(|&i| C { i, a: area_abs(&paths[i].pts), len: path_length(&paths[i]), bx: bbox_of(&paths[i]), segs: segs_of(&paths[i]) })
        .collect();
    closed.sort_by(|x, y| by(y.a, x.a));
    let mut kept: Vec<C> = Vec::new();
    for c in closed {
        let same = kept.iter().any(|k| {
            (k.len - c.len).abs() <= 4.0 * tol * mx(1.0, c.segs.len() as f64 / 8.0)
                && (k.bx.min_x - c.bx.min_x).abs() <= tol
                && (k.bx.max_x - c.bx.max_x).abs() <= tol
                && (k.bx.min_y - c.bx.min_y).abs() <= tol
                && (k.bx.max_y - c.bx.max_y).abs() <= tol
                && points_on(&paths[c.i], &k.segs, tol)
                && points_on(&paths[k.i], &c.segs, tol)
        });
        if same {
            remove_whole.push(c.i);
            removed.push(paths[c.i].clone());
            continue;
        }
        for &s in &c.segs {
            grid.add(s);
        }
        kept.push(c);
    }

    let mut open: Vec<(usize, f64)> = usable.iter().filter(|&&i| !paths[i].closed).map(|&i| (i, path_length(&paths[i]))).collect();
    open.sort_by(|x, y| by(y.1, x.1));
    for (i, len) in open {
        let path = &paths[i];
        let covered = covered_spans(path, &grid, tol);
        if covered.is_empty() {
            for s in segs_of(path) {
                grid.add(s);
            }
            continue;
        }
        let mut keep: Vec<Span> = Vec::new();
        let mut at = 0.0;
        for s in &covered {
            if s.from - at > 4.0 * tol {
                keep.push(Span { from: at, to: s.from });
            }
            at = mx(at, s.to);
        }
        if len - at > 4.0 * tol {
            keep.push(Span { from: at, to: len });
        }
        for s in &covered {
            removed.push(Path { pts: slice_path(path, *s), closed: false });
        }
        if keep.is_empty() {
            remove_whole.push(i);
            continue;
        }
        trims.push(json!({ "ref": i, "keep": keep }));
        for s in &keep {
            let pts = slice_path(path, *s);
            for k in 1..pts.len() {
                grid.add((pts[k - 1], pts[k]));
            }
        }
    }
    json!({ "removeWhole": remove_whole, "trims": trims, "removed": removed })
}

// =====================================================================
// SHARED CUTS: what an earlier cut already covers is not cut again
// =====================================================================

/// `cuts` = for each contour the stretches that are cut (closed = the whole contour, first point not repeated).
/// Answer for each contour: None = leave it as it is, Some(stretches) = only these are left (empty = nothing)
pub fn shared_cuts(cuts: &[(Vec<Vec<[f64; 2]>>, bool)], tol: f64) -> Vec<Option<Vec<Vec<[f64; 2]>>>> {
    let to = |l: &Vec<Vec<[f64; 2]>>| -> Vec<Vec<Pt>> { l.iter().map(|r| r.iter().map(|q| p(q[0], q[1])).collect()).collect() };
    let cuts: Vec<(Vec<Vec<Pt>>, bool)> = cuts.iter().map(|(l, c)| (to(l), *c)).collect();
    shared(&cuts, tol).into_iter().map(|x| x.map(|l| l.iter().map(|r| r.iter().map(|q| [q.x, q.y]).collect()).collect())).collect()
}

fn shared(cuts: &[(Vec<Vec<Pt>>, bool)], tol: f64) -> Vec<Option<Vec<Vec<Pt>>>> {
    let mut size = 1.0;
    let path = |pts: &[Pt], closed: bool| {
        let mut l = pts.to_vec();
        if closed && l.len() > 1 && hypot2(l[0].x - l[l.len() - 1].x, l[0].y - l[l.len() - 1].y) > 1e-9 {
            l.push(l[0]);
        }
        Path { pts: l, closed: false }
    };
    for (l, _) in cuts {
        for pts in l.iter().filter(|p| !p.is_empty()) {
            let b = bbox_of(&Path { pts: pts.clone(), closed: false });
            size = mx(size, mx(b.max_x - b.min_x, b.max_y - b.min_y));
        }
    }
    let mut grid = SegGrid::new(size);
    let mut out = vec![];
    for (stretches, closed) in cuts {
        let mut left: Vec<Vec<Pt>> = vec![];
        let mut changed = false;
        for pts in stretches {
            let full = path(pts, *closed);
            let len = path_length(&full);
            let covered = covered_spans(&full, &grid, tol);
            if covered.is_empty() {
                left.push(pts.clone());
                continue;
            }
            changed = true;
            let mut keep: Vec<Span> = vec![];
            let mut at = 0.0;
            for s in &covered {
                if s.from - at > 4.0 * tol {
                    keep.push(Span { from: at, to: s.from });
                }
                at = mx(at, s.to);
            }
            if len - at > 4.0 * tol {
                keep.push(Span { from: at, to: len });
            }
            let mut got: Vec<Vec<Pt>> = keep.iter().map(|s| slice_path(&full, *s)).filter(|l| l.len() >= 2).collect();
            // round the start of a closed contour the cut goes on: one stretch, not two
            if *closed && got.len() > 1 && keep[0].from < 1e-9 && len - keep[keep.len() - 1].to < 1e-9 {
                let first = got.remove(0);
                if let Some(last) = got.last_mut() {
                    last.extend(first.into_iter().skip(1));
                }
            }
            left.extend(got);
        }
        for pts in &left {
            for s in segs_of(&path(pts, *closed && !changed)) {
                grid.add(s);
            }
        }
        out.push(changed.then_some(left));
    }
    out
}

#[cfg(test)]
mod shared_tests {
    use super::*;

    fn sq(x: f64, y: f64, w: f64, h: f64) -> (Vec<Vec<Pt>>, bool) {
        (vec![vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)]], true)
    }
    fn total(l: &[Vec<Pt>]) -> f64 {
        l.iter().map(|q| path_length(&Path { pts: q.clone(), closed: false })).sum()
    }

    #[test]
    fn neighbours_cut_their_common_edge_once() {
        let r = shared(&[sq(0.0, 0.0, 40.0, 30.0), sq(40.0, 0.0, 40.0, 30.0), sq(100.0, 0.0, 10.0, 10.0)], 0.05);
        assert!(r[0].is_none() && r[2].is_none());
        let l = r[1].as_ref().unwrap();
        // three sides in one go, round the start of the contour
        assert_eq!(l.len(), 1, "{l:?}");
        assert!((total(l) - 110.0).abs() < 1e-6);
    }

    #[test]
    fn a_part_of_an_edge_and_the_inner_one_of_a_block() {
        // longer neighbour: only the common half goes
        let r = shared(&[sq(0.0, 0.0, 40.0, 30.0), sq(40.0, 10.0, 40.0, 40.0)], 0.05);
        assert!((total(r[1].as_ref().unwrap()) - 140.0).abs() < 1e-6);
        // last one of nine: all four sides are cut already
        let mut l: Vec<_> = (0..9).filter(|&k| k != 4).map(|k| sq((k % 3) as f64 * 10.0, (k / 3) as f64 * 10.0, 10.0, 10.0)).collect();
        l.push(sq(10.0, 10.0, 10.0, 10.0));
        let r = shared(&l, 0.05);
        assert_eq!(r[8].as_ref().map(|x| x.len()), Some(0));
    }

    #[test]
    fn a_tab_in_the_first_cut_stays_one() {
        // the left part leaves a tab from y 12 to 18 in the common edge: the second one must not close that gap unasked
        let a = (vec![vec![p(40.0, 18.0), p(40.0, 30.0), p(0.0, 30.0), p(0.0, 0.0), p(40.0, 0.0), p(40.0, 12.0)]], false);
        let b = (vec![vec![p(40.0, 12.0), p(40.0, 0.0), p(80.0, 0.0), p(80.0, 30.0), p(40.0, 30.0), p(40.0, 18.0)]], false);
        let r = shared(&[a, b], 0.05);
        let l = r[1].as_ref().unwrap();
        assert!((total(l) - 110.0).abs() < 1e-6, "{l:?}");
    }

    #[test]
    fn crossing_and_close_lines_are_left_alone() {
        let r = shared(&[(vec![vec![p(0.0, 5.0), p(20.0, 5.0)]], false), (vec![vec![p(10.0, 0.0), p(10.0, 10.0)]], false), (vec![vec![p(0.0, 5.5), p(20.0, 5.5)]], false)], 0.05);
        assert!(r.iter().all(|x| x.is_none()));
    }
}

// =====================================================================
// FORM VEREINFACHEN (simplify.ts)
// =====================================================================

/// Ab diesem Knick (Grad) gilt ein Punkt als echte Ecke
const CORNER_DEG: f64 = 30.0;

fn seg_distance(q: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-18 {
        return hypot2(q.x - a.x, q.y - a.y);
    }
    let u = mx(0.0, mn(1.0, ((q.x - a.x) * dx + (q.y - a.y) * dy) / l2));
    hypot2(a.x + u * dx - q.x, a.y + u * dy - q.y)
}

/// Echte Ecke: starker Knick und beide Kanten länger als die Toleranz (kurze Kanten sind nur Rauschen)
fn is_corner(a: Pt, b: Pt, c: Pt, tol: f64) -> bool {
    let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, c.x - b.x, c.y - b.y);
    let (lu, lv) = (hypot2(ux, uy), hypot2(vx, vy));
    if lu <= tol || lv <= tol {
        return false;
    }
    let turn = jsmath::atan2((ux * vy - uy * vx).abs(), ux * vx + uy * vy);
    (turn * 180.0) / PI >= CORNER_DEG
}

/// Douglas-Peucker von Index first bis last (ohne Rekursion: Konturen können sehr lang sein)
fn dp_mark(pts: &[Pt], first: usize, last: usize, tol: f64, keep: &mut [bool]) {
    let mut stack = vec![(first, last)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let mut far: Option<usize> = None;
        let mut far_d = tol;
        for k in i + 1..j {
            let d = seg_distance(pts[k], pts[i], pts[j]);
            if d > far_d {
                far_d = d;
                far = Some(k);
            }
        }
        if let Some(f) = far {
            keep[f] = true;
            stack.push((i, f));
            stack.push((f, j));
        }
    }
}

fn simplify_open(pts: &[Pt], tol: f64) -> Vec<Pt> {
    let n = pts.len();
    if n <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    for i in 1..n - 1 {
        if is_corner(pts[i - 1], pts[i], pts[i + 1], tol) {
            keep[i] = true;
        }
    }
    let anchors: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    for a in 0..anchors.len() - 1 {
        dp_mark(pts, anchors[a], anchors[a + 1], tol, &mut keep);
    }
    (0..n).filter(|&i| keep[i]).map(|i| pts[i]).collect()
}

fn farthest(pts: &[Pt], from: Pt) -> usize {
    let (mut best, mut d) = (0, -1.0);
    for (i, q) in pts.iter().enumerate() {
        let e = hypot2(q.x - from.x, q.y - from.y);
        if e > d {
            d = e;
            best = i;
        }
    }
    best
}

fn simplify_closed(pts: &[Pt], tol: f64) -> Vec<Pt> {
    let n = pts.len();
    if n <= 3 {
        return pts.to_vec();
    }
    let corners: Vec<usize> = (0..n).filter(|&i| is_corner(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], tol)).collect();
    // Bezugspunkte: die Ecken; ohne Ecken zwei möglichst weit entfernte Punkte
    let mut anchors = corners;
    if anchors.len() < 2 {
        let a = if let Some(&c) = anchors.first() { c } else { farthest(pts, pts[0]) };
        anchors = vec![a, farthest(pts, pts[a])];
        anchors.sort();
    }
    // Doppelt geführte Liste, so kann der letzte Abschnitt über die Naht laufen
    let twice: Vec<Pt> = pts.iter().chain(pts.iter()).copied().collect();
    let mut keep = vec![false; n * 2];
    for &i in &anchors {
        keep[i] = true;
    }
    for k in 0..anchors.len() {
        let from = anchors[k];
        let to = if k + 1 < anchors.len() { anchors[k + 1] } else { anchors[0] + n };
        dp_mark(&twice, from, to, tol, &mut keep);
    }
    // wie das Set im TypeScript: Reihenfolge des ersten Eintrags
    let mut marks: HashSet<usize> = HashSet::new();
    let mut list: Vec<usize> = Vec::new();
    for (i, &v) in keep.iter().enumerate() {
        if v && marks.insert(i % n) {
            list.push(i % n);
        }
    }
    // Mindestens ein Dreieck: sonst fiele die Form zu einem Strich zusammen
    if marks.len() < 3 {
        let (mut best, mut best_d): (Option<usize>, f64) = (None, -1.0);
        for (i, &q) in pts.iter().enumerate() {
            if marks.contains(&i) {
                continue;
            }
            let d = if list.len() >= 2 { seg_distance(q, pts[list[0]], pts[list[1]]) } else { hypot2(q.x - pts[list[0]].x, q.y - pts[list[0]].y) };
            if d > best_d {
                best_d = d;
                best = Some(i);
            }
        }
        if let Some(b) = best {
            marks.insert(b);
        }
    }
    let mut out: Vec<usize> = marks.into_iter().collect();
    out.sort();
    out.into_iter().map(|i| pts[i]).collect()
}

pub fn simplify_path(pts: &[Pt], closed: bool, tol: f64) -> Vec<Pt> {
    if closed {
        simplify_closed(pts, tol)
    } else {
        simplify_open(pts, tol)
    }
}

// =====================================================================
// PERFORIEREN, VERTEILEN AUF EINER STRECKE (perforate.ts)
// =====================================================================

fn with_cum(pts: &[Pt], closed: bool) -> (Vec<Pt>, Vec<f64>) {
    let mut list = pts.to_vec();
    if closed && pts.len() > 2 {
        list.push(pts[0]);
    }
    let mut cum = vec![0.0];
    for i in 1..list.len() {
        let c = cum[i - 1] + hypot2(list[i].x - list[i - 1].x, list[i].y - list[i - 1].y);
        cum.push(c);
    }
    (list, cum)
}

/// Strecke in Schnitt und Lücke zerlegen. Geschlossene Pfade: der Abstand wird angeglichen, damit das Muster aufgeht
pub fn perforate(pts: &[Pt], closed: bool, cut: f64, gap: f64) -> Vec<Vec<Pt>> {
    let (list, cum) = with_cum(pts, closed);
    let total = cum[cum.len() - 1];
    if !(cut > 0.0) || !(gap > 0.0) || !(total > 0.0) {
        return vec![list];
    }
    let (mut c, mut g) = (cut, gap);
    if closed {
        let n = mx(1.0, js_round(total / (cut + gap)));
        let k = total / (n * (cut + gap));
        c = cut * k;
        g = gap * k;
    } else if total > cut {
        // offen: beide Enden werden geschnitten
        let n = mx(1.0, js_round((total + gap) / (cut + gap)));
        g = if n > 1.0 { (total - n * cut) / (n - 1.0) } else { gap };
        if g <= 0.0 {
            return vec![list];
        }
    }
    let at = |s: f64| -> Pt {
        let (mut lo, mut hi) = (0usize, cum.len() - 1);
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if cum[m] <= s {
                lo = m;
            } else {
                hi = m;
            }
        }
        let u = if cum[hi] > cum[lo] { (s - cum[lo]) / (cum[hi] - cum[lo]) } else { 0.0 };
        p(list[lo].x + (list[hi].x - list[lo].x) * u, list[lo].y + (list[hi].y - list[lo].y) * u)
    };
    let mut out: Vec<Vec<Pt>> = Vec::new();
    let mut s = 0.0;
    while s < total - 1e-9 {
        let e = mn(total, s + c);
        let mut piece = vec![at(s)];
        for i in 0..list.len() {
            if cum[i] > s + 1e-9 && cum[i] < e - 1e-9 {
                piece.push(list[i]);
            }
        }
        piece.push(at(e));
        out.push(piece);
        s += c + g;
    }
    out
}

/// Gleichmäßig verteilte Stellen auf einer Strecke, mit Richtung. Offen: von Anfang bis Ende, geschlossen: rundum
pub fn spots_on_path(pts: &[Pt], closed: bool, count: f64) -> Vec<Value> {
    let (list, cum) = with_cum(pts, closed);
    let total = cum[cum.len() - 1];
    if !(total > 0.0) || count < 1.0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let step = if closed { total / count } else if count > 1.0 { total / (count - 1.0) } else { 0.0 };
    let mut n = 0.0;
    while n < count {
        let s = mn(total, n * step);
        let (mut lo, mut hi) = (0usize, cum.len() - 1);
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if cum[m] <= s {
                lo = m;
            } else {
                hi = m;
            }
        }
        // Abschnitte ohne Länge überspringen, sonst gäbe es keine Richtung
        while hi < list.len() - 1 && cum[hi] - cum[lo] < 1e-9 {
            hi += 1;
        }
        while lo > 0 && cum[hi] - cum[lo] < 1e-9 {
            lo -= 1;
        }
        let u = if cum[hi] > cum[lo] { (s - cum[lo]) / (cum[hi] - cum[lo]) } else { 0.0 };
        out.push(json!({
            "x": list[lo].x + (list[hi].x - list[lo].x) * u,
            "y": list[lo].y + (list[hi].y - list[lo].y) * u,
            "angle": jsmath::atan2(list[hi].y - list[lo].y, list[hi].x - list[lo].x),
        }));
        n += 1.0;
    }
    out
}

// =====================================================================
// VERBINDEN, AUFLÖSEN, STRECKEN (joinExplode.ts)
// =====================================================================

/// Offene Wege zu Ketten verbinden (Reihenfolge und Richtung werden passend gedreht)
pub fn join_open(items: &[Vec<Pt>], tol: f64) -> Vec<Value> {
    let mut left: Vec<(usize, Vec<Pt>)> = items.iter().enumerate().filter(|(_, q)| q.len() >= 2).map(|(i, q)| (i, q.clone())).collect();
    let mut out = Vec::new();
    while !left.is_empty() {
        let (first, mut pts) = left.remove(0);
        let mut from = vec![first];
        let mut grew = true;
        while grew {
            grew = false;
            if dist(pts[0], pts[pts.len() - 1]) <= tol && pts.len() >= 3 {
                break; // schon geschlossen
            }
            for k in 0..left.len() {
                let q = &left[k].1;
                let (head, tail) = (pts[0], pts[pts.len() - 1]);
                let rev = || q.iter().rev().copied().collect::<Vec<Pt>>();
                let add: Option<(Vec<Pt>, bool)> = if dist(tail, q[0]) <= tol {
                    Some((q.clone(), true))
                } else if dist(tail, q[q.len() - 1]) <= tol {
                    Some((rev(), true))
                } else if dist(head, q[q.len() - 1]) <= tol {
                    Some((q.clone(), false))
                } else if dist(head, q[0]) <= tol {
                    Some((rev(), false))
                } else {
                    None
                };
                let Some((add, at_end)) = add else { continue };
                pts = if at_end {
                    pts.iter().chain(add[1..].iter()).copied().collect()
                } else {
                    add[..add.len() - 1].iter().chain(pts.iter()).copied().collect()
                };
                from.push(left[k].0);
                left.remove(k);
                grew = true;
                break;
            }
        }
        let closed = pts.len() >= 3 && dist(pts[0], pts[pts.len() - 1]) <= tol;
        let pts = if closed { pts[..pts.len() - 1].to_vec() } else { pts };
        out.push(json!({ "pts": pts, "closed": closed, "from": from }));
    }
    out
}

/// Linienzug in einzelne Strecken zerlegen (doppelte Punkte übersprungen)
pub fn explode_path(pts: &[Pt], closed: bool) -> Vec<[Pt; 2]> {
    let n = pts.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    let mut out = Vec::new();
    for i in 0..count {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if dist(a, b) > 1e-9 {
            out.push([a, b]);
        }
    }
    out
}

#[derive(Deserialize, Clone, Copy)]
pub struct BoxR {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn in_box(p: Pt, b: BoxR) -> bool {
    p.x >= mn(b.x0, b.x1) && p.x <= mx(b.x0, b.x1) && p.y >= mn(b.y0, b.y1) && p.y <= mx(b.y0, b.y1)
}

/// Punkte im Rechteck um (dx, dy) verschieben; None = kein Punkt im Rechteck
pub fn stretch_points(pts: &[Pt], bx: BoxR, dx: f64, dy: f64) -> Option<Vec<Pt>> {
    let mut hit = false;
    let out: Vec<Pt> = pts
        .iter()
        .map(|&q| {
            if !in_box(q, bx) {
                return q;
            }
            hit = true;
            p(q.x + dx, q.y + dy)
        })
        .collect();
    if hit {
        Some(out)
    } else {
        None
    }
}

// =====================================================================
// OFFENE PFADE ZU GESCHLOSSENEN (joinPaths.ts)
// =====================================================================

const SAME: f64 = 1e-6;

fn area_chain(p: &[Pt]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    if n == 0 {
        return 0.0;
    }
    let mut j = n - 1;
    for i in 0..n {
        s += (p[j].x + p[i].x) * (p[j].y - p[i].y);
        j = i;
    }
    (s / 2.0).abs()
}

/// Ergebnis wie `joinChains`: closed (pts, from), left (from, gap); Formen als Stelle in `items`
pub fn join_chains(input: &[Vec<Pt>], tol: f64, keep_gaps: bool) -> Value {
    let idx: Vec<usize> = (0..input.len()).filter(|&i| input[i].len() >= 2).collect();
    let mut used = vec![false; idx.len()];
    let mut closed: Vec<Value> = Vec::new();
    let mut left: Vec<Value> = Vec::new();
    for i in 0..idx.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut chain = input[idx[i]].clone();
        let mut from = vec![idx[i]];
        // im TypeScript `while (grew && …)`: grew ist hier immer wahr, ohne Treffer geht es mit break hinaus
        while dist(chain[0], chain[chain.len() - 1]) > tol {
            let (start, end) = (chain[0], chain[chain.len() - 1]);
            // das nächstgelegene Ende nehmen, nicht das erstbeste
            let (mut best, mut best_d, mut how): (Option<usize>, f64, usize) = (None, f64::INFINITY, 0);
            for j in 0..idx.len() {
                if used[j] {
                    continue;
                }
                let q = &input[idx[j]];
                let (a, b) = (q[0], q[q.len() - 1]);
                let c = [dist(end, a), dist(end, b), dist(start, b), dist(start, a)];
                for (k, &ck) in c.iter().enumerate() {
                    if ck <= tol && ck < best_d {
                        best_d = ck;
                        best = Some(j);
                        how = k;
                    }
                }
            }
            let Some(best) = best else { break };
            let mut q = input[idx[best]].clone();
            if how == 1 || how == 3 {
                q.reverse();
            }
            let front = how >= 2;
            // Beim Anhängen fällt der doppelte Punkt weg; mit keepGaps nur, wenn er wirklich derselbe ist
            let drop = !keep_gaps || best_d < SAME;
            if front {
                let mut nq = if drop { q[..q.len() - 1].to_vec() } else { q };
                nq.extend(chain);
                chain = nq;
            } else if drop {
                chain.extend_from_slice(&q[1..]);
            } else {
                chain.extend(q);
            }
            used[best] = true;
            from.push(idx[best]);
        }
        let gap = dist(chain[0], chain[chain.len() - 1]);
        if chain.len() > 2 && gap <= tol {
            if !keep_gaps || gap < SAME {
                chain.pop();
            }
            // zwei gleiche Linien hin und zurück schließen nichts ein
            if chain.len() > 2 && area_chain(&chain) > mx(tol * tol, 1e-9) {
                closed.push(json!({ "pts": chain, "from": from }));
                continue;
            }
        }
        left.push(json!({ "from": from, "gap": gap }));
    }
    json!({ "closed": closed, "left": left })
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "dedupe")]
    Dedupe { paths: Vec<Path>, tol: f64 },
    #[serde(rename = "simplify")]
    Simplify { list: Vec<Path>, tol: f64 },
    #[serde(rename = "perforate")]
    Perforate { list: Vec<Path>, cut: f64, gap: f64 },
    /// wie perforate, aber je Form (Liste ihrer Pfade) eine eigene Liste Teile – das Fenster gruppiert sie je Form
    #[serde(rename = "perforateEach")]
    PerforateEach { shapes: Vec<Vec<Path>>, cut: f64, gap: f64 },
    #[serde(rename = "spots")]
    Spots { path: Path, count: f64 },
    #[serde(rename = "joinChains")]
    JoinChains {
        items: Vec<Vec<Pt>>,
        tol: f64,
        #[serde(rename = "keepGaps")]
        keep_gaps: bool,
    },
    #[serde(rename = "joinOpen")]
    JoinOpen { items: Vec<Vec<Pt>>, tol: f64 },
    #[serde(rename = "explode")]
    Explode { list: Vec<Path> },
    #[serde(rename = "stretch")]
    Stretch {
        list: Vec<Vec<Pt>>,
        #[serde(rename = "box")]
        bx: BoxR,
        dx: f64,
        dy: f64,
    },
    /// Liegt der Punkt im Rechteck (Rand zählt mit)? Zahlen wie im Fenster (Number(…): fehlt = NaN, keine endliche als Text)
    #[serde(rename = "inBox")]
    InBox {
        #[serde(default)]
        p: Value,
        #[serde(rename = "box", default)]
        bx: Value,
    },
}

/// Rechnung für einen Auftrag; die Antwort hat dieselbe Form wie die Zusammenfassung in `src/editor/pathOpsRust.ts`
pub fn run(job: &Job) -> Value {
    match job {
        Job::Dedupe { paths, tol } => find_duplicates(paths, *tol),
        Job::Simplify { list, tol } => json!(list.iter().map(|q| simplify_path(&q.pts, q.closed, *tol)).collect::<Vec<_>>()),
        Job::Perforate { list, cut, gap } => json!(list.iter().flat_map(|q| perforate(&q.pts, q.closed, *cut, *gap)).collect::<Vec<_>>()),
        Job::PerforateEach { shapes, cut, gap } => {
            json!(shapes.iter().map(|qs| qs.iter().flat_map(|q| perforate(&q.pts, q.closed, *cut, *gap)).collect::<Vec<_>>()).collect::<Vec<_>>())
        }
        Job::Spots { path, count } => json!(spots_on_path(&path.pts, path.closed, *count)),
        Job::JoinChains { items, tol, keep_gaps } => join_chains(items, *tol, *keep_gaps),
        Job::JoinOpen { items, tol } => json!(join_open(items, *tol)),
        Job::Explode { list } => json!(list.iter().map(|q| explode_path(&q.pts, q.closed)).collect::<Vec<_>>()),
        Job::InBox { p, bx } => {
            let n = |v: &Value, k: &str| crate::jobtext::js_number(v.get(k));
            json!(in_box(Pt { x: n(p, "x"), y: n(p, "y") }, BoxR { x0: n(bx, "x0"), y0: n(bx, "y0"), x1: n(bx, "x1"), y1: n(bx, "y1") }))
        }
        Job::Stretch { list, bx, dx, dy } => json!(list.iter().map(|q| stretch_points(q, *bx, *dx, *dy)).collect::<Vec<_>>()),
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
    fn point_in_box() {
        let inb = |p: Value, b: Value| run(&serde_json::from_value(json!({ "op": "inBox", "p": p, "box": b })).unwrap());
        assert_eq!(inb(json!({ "x": 5, "y": 5 }), json!({ "x0": 10, "y0": 10, "x1": 0, "y1": 0 })), json!(true));
        assert_eq!(inb(json!({ "x": 10, "y": 0 }), json!({ "x0": 0, "y0": 0, "x1": 10, "y1": 10 })), json!(true));
        assert_eq!(inb(json!({ "x": 10.001, "y": 0 }), json!({ "x0": 0, "y0": 0, "x1": 10, "y1": 10 })), json!(false));
        assert_eq!(inb(json!({ "x": "NaN", "y": 0 }), json!({ "x0": 0, "y0": 0, "x1": 10, "y1": 10 })), json!(false));
        assert_eq!(inb(json!({ "y": 5 }), json!({ "x0": 0, "y0": 0, "x1": 10, "y1": 10 })), json!(false));
        assert_eq!(inb(json!({ "x": 5, "y": 5 }), json!({ "x0": "NaN", "y0": 0, "x1": 10, "y1": 10 })), json!(false));
        assert_eq!(inb(json!({ "x": 5, "y": 5 }), json!({ "x0": "-Infinity", "y0": 0, "x1": 0, "y1": 10 })), json!(false));
        assert_eq!(inb(json!({ "x": -5, "y": 5 }), json!({ "x0": "-Infinity", "y0": 0, "x1": 0, "y1": 10 })), json!(true));
    }

    #[test]
    fn same_path_ops_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/pathops-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 30, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    /// perforateEach = perforate je Form: zusammengehängt dieselben Teile, und jede Form bekommt genau ihre
    #[test]
    fn perforate_each_groups_the_same_pieces_by_shape() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/pathops-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        let mut checked = 0;
        for c in cases.iter().filter(|c| c.job["op"] == "perforate") {
            let list = c.job["list"].as_array().unwrap();
            // je Pfad eine „Form“, dazu eine Form mit allen Pfaden
            let mut shapes: Vec<Value> = list.iter().map(|q| json!([q])).collect();
            shapes.push(json!(list));
            let each: Job = serde_json::from_value(json!({ "op": "perforateEach", "shapes": shapes, "cut": c.job["cut"], "gap": c.job["gap"] })).unwrap();
            let got = run(&each);
            let got = got.as_array().unwrap();
            let flat: Vec<Value> = got[..list.len()].iter().flat_map(|g| g.as_array().unwrap().clone()).collect();
            assert_eq!(exact_diff(&json!(flat), &c.want, ""), None, "{}: per shape", c.name);
            assert_eq!(exact_diff(&got[list.len()], &c.want, ""), None, "{}: all in one shape", c.name);
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn explode_of_nothing_is_nothing() {
        assert!(explode_path(&[], false).is_empty());
        assert!(explode_path(&[], true).is_empty());
        assert!(explode_path(&[p(1.0, 1.0)], false).is_empty());
    }
}
