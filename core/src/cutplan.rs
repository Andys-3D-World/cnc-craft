//! PLANUNG JE FORM FÜR LASER UND PLASMA – Zwilling von computePlan (plasmaCam.ts), withLeadIn (laserCam.ts),
//! tabRuns (tabs.ts) und applyCut (cutSetting.ts).
//!
//! Plasma: aus den versetzten Konturen (Schnittspalt; das Versetzen selbst hat seinen Zwilling in polyoffset.rs)
//! aufräumen, Richtung (außen im Uhrzeigersinn, Löcher gegen, von Hand gesetzt gewinnt), Startpunkt (von Hand oder
//! schärfste Ecke – von gleich scharfen die erste), Anfahrbahn, Haltestege, Überlauf, Ausfahrbahn.
//! Laser: gesetzte Richtung und gesetzten Start anwenden, Freischnitt an der schärfsten Ecke, Haltestege.
//! Das Fenster schickt beim Erzeugen des G-Codes, was es geplant hat, und vergleicht (planRust.ts).
//! Gemeinsame Fälle: `tests/fixtures/cutplan-cases.json.gz` (festgehalten von `tests/cutPlanRust.test.ts`).

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// Was an der Form von Hand gesetzt ist (planRust.ts shapeCutData)
#[derive(Deserialize, Clone, Debug)]
pub struct ShapeCut {
    pub dir: Option<String>,
    pub start: Option<f64>,
    /// erster Pfad der Form in Welt-Pixeln (für den gesetzten Startpunkt)
    pub path: Option<RawPath>,
    pub px: f64,
    pub tab: Tab,
}
#[derive(Deserialize, Clone, Debug)]
pub struct RawPath {
    pub pts: Vec<Pt>,
    pub closed: bool,
}
#[derive(Deserialize, Clone, Debug)]
pub struct Tab {
    pub len: f64,
    pub mode: String,
    pub n: f64,
    /// tabPts ist eine Liste (Array.isArray)
    pub list: bool,
    pub pts: Vec<Option<f64>>,
    /// Kontur der Form in Welt-Pixeln (nur Kreise und geschlossene Linienzüge)
    pub outline: Option<Vec<Pt>>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlasmaPath {
    pub closed: bool,
    pub pts: Vec<Pt>,
    /// versetzte Konturen (null bei offenen Pfaden und „auf der Linie“)
    pub loops: Option<Vec<Vec<Pt>>>,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlasmaIn {
    pub cut: ShapeCut,
    pub mode: String,
    pub kerf: f64,
    pub lead_in: f64,
    pub lead_out: f64,
    pub overcut: f64,
    pub small_hole: f64,
    pub paths: Vec<PlasmaPath>,
    /// im Bogen anfahren statt gerade
    #[serde(default)]
    pub lead_arc: bool,
    /// kleine Löcher: so viele mm vor dem Ende geht der Brenner aus (0 = Überlauf wie immer)
    #[serde(default)]
    pub hole_off: f64,
}
#[derive(Serialize, Clone, Debug)]
pub struct PlasmaPlan {
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub lead: Option<Pt>,
    pub over: Vec<Pt>,
    pub out: Option<Pt>,
    pub area: f64,
    pub hole: bool,
    pub size: f64,
    pub runs: Option<Vec<Vec<Pt>>>,
    /// Punkte zwischen Einstich und Kontur (Anfahrt im Bogen)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub way: Vec<Pt>,
    /// so viele mm vor dem Ende geht der Brenner aus (kleine Löcher)
    #[serde(skip_serializing_if = "is_zero")]
    pub off: f64,
    /// beginnt neben dem Blech: hier wird vorher die Blechhöhe gemessen
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge: Option<Pt>,
}
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ShapePlan {
    pub plans: Vec<PlasmaPlan>,
    pub too_small: bool,
    pub lead_short: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dir_by_hand: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub start_in_tab: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct LaserClosed {
    pub pts: Vec<Pt>,
    pub cut: ShapeCut,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LaserIn {
    pub lead_in: f64,
    pub closed: Vec<LaserClosed>,
    pub open: Vec<(Vec<Pt>, Option<String>)>,
    /// geschnittene Konturen anderer Ebenen (mm): ein Loch auf einer eigenen Ebene erkennt man nur mit ihnen
    #[serde(default)]
    pub other: Vec<Vec<Pt>>,
}
#[derive(Serialize, Clone, Debug)]
pub struct LaserPath {
    pub pts: Vec<Pt>,
    pub lead: Option<Pt>,
    pub runs: Option<Vec<Vec<Pt>>>,
}
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LaserOut {
    pub closed: Vec<LaserPath>,
    pub open: Vec<Vec<Pt>>,
    pub start_in_tab: usize,
}

#[derive(Deserialize)]
pub struct Job {
    pub plasma: Vec<PlasmaIn>,
    pub laser: Vec<LaserIn>,
}
#[derive(Serialize)]
pub struct Output {
    pub plasma: Vec<ShapePlan>,
    pub laser: Vec<LaserOut>,
}

pub fn run(job: &Job) -> Output {
    Output { plasma: job.plasma.iter().map(plasma_plan).collect(), laser: job.laser.iter().map(laser_plan).collect() }
}

const CORNER_TIE: f64 = 1e-9;

fn d(a: Pt, b: Pt) -> f64 {
    hypot2(a.x - b.x, a.y - b.y)
}
fn area(pts: &[Pt]) -> f64 {
    let mut a = 0.0;
    let n = pts.len();
    if n == 0 {
        return 0.0;
    }
    let mut j = n - 1;
    for i in 0..n {
        a += pts[j].x * pts[i].y - pts[i].x * pts[j].y;
        j = i;
    }
    a / 2.0
}
fn point_in_poly(px: f64, py: f64, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi, xj, yj) = (poly[i].x, poly[i].y, poly[j].x, poly[j].y);
        if ((yi > py) != (yj > py)) && (px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}
fn rot(loop_: &[Pt], k: usize) -> Vec<Pt> {
    loop_[k..].iter().chain(&loop_[..k]).copied().collect()
}

// ---- cutSetting.ts ----

fn cut_dir(c: &ShapeCut) -> Option<&str> {
    c.dir.as_deref().filter(|d| matches!(*d, "cw" | "ccw" | "forward" | "reverse"))
}
fn cut_start(c: &ShapeCut) -> Option<f64> {
    c.start.filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
}
fn orient_closed(loop_: Vec<Pt>, dir: &str) -> Vec<Pt> {
    if loop_.len() < 3 {
        return loop_;
    }
    if (area(&loop_) > 0.0) == (dir == "ccw") {
        loop_
    } else {
        std::iter::once(loop_[0]).chain(loop_[1..].iter().rev().copied()).collect()
    }
}
fn open_loop(l: &[Pt]) -> &[Pt] {
    let n = l.len();
    if n > 1 && d(l[0], l[n - 1]) < 1e-9 {
        &l[..n - 1]
    } else {
        l
    }
}
fn rotate_loop_to(input: Vec<Pt>, target: Pt) -> Vec<Pt> {
    let lp = open_loop(&input).to_vec();
    let n = lp.len();
    if n < 2 {
        return input;
    }
    let (mut best, mut edge, mut u) = (f64::INFINITY, 0, 0.0);
    for i in 0..n {
        let (a, b) = (lp[i], lp[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let k = if l2 > 0.0 { mx(0.0, mn(1.0, ((target.x - a.x) * dx + (target.y - a.y) * dy) / l2)) } else { 0.0 };
        let dd = hypot2(a.x + dx * k - target.x, a.y + dy * k - target.y);
        if dd < best - 1e-12 {
            best = dd;
            edge = i;
            u = k;
        }
    }
    let (a, b) = (lp[edge], lp[(edge + 1) % n]);
    let len = d(a, b);
    if u * len < 1e-6 {
        return rot(&lp, edge);
    }
    if (1.0 - u) * len < 1e-6 {
        return rot(&lp, (edge + 1) % n);
    }
    let p = Pt { x: a.x + (b.x - a.x) * u, y: a.y + (b.y - a.y) * u };
    std::iter::once(p).chain(lp[edge + 1..].iter().copied()).chain(lp[..=edge].iter().copied()).collect()
}
fn point_at_fraction(pts: &[Pt], closed: bool, f: f64) -> Pt {
    let list: Vec<Pt> = if closed { pts.iter().chain(std::iter::once(&pts[0])).copied().collect() } else { pts.to_vec() };
    let mut total = 0.0;
    for i in 1..list.len() {
        total += d(list[i], list[i - 1]);
    }
    let mut left = mx(0.0, mn(1.0, f)) * total;
    for i in 1..list.len() {
        let l = d(list[i], list[i - 1]);
        if left <= l && l > 0.0 {
            let u = left / l;
            return Pt { x: list[i - 1].x + (list[i].x - list[i - 1].x) * u, y: list[i - 1].y + (list[i].y - list[i - 1].y) * u };
        }
        left -= l;
    }
    list[list.len() - 1]
}
/// gesetzter Startpunkt in mm (cutStartMm)
fn cut_start_mm(c: &ShapeCut) -> Option<Pt> {
    let f = cut_start(c)?;
    let p = c.path.as_ref()?;
    if !p.closed || p.pts.len() < 2 {
        return None;
    }
    let q = point_at_fraction(&p.pts, true, f);
    Some(Pt { x: q.x / c.px, y: q.y / c.px })
}
fn apply_cut_closed(lp: Vec<Pt>, c: &ShapeCut) -> Vec<Pt> {
    if cut_dir(c).is_none() && cut_start(c).is_none() {
        return lp;
    }
    let mut out = lp;
    if let Some(dir @ ("cw" | "ccw")) = cut_dir(c) {
        out = orient_closed(out, dir);
    }
    if let Some(s) = cut_start_mm(c) {
        out = rotate_loop_to(out, s);
    }
    out
}

// ---- plasmaCam.ts ----

fn far_point(lp: &[Pt], i: usize, step: i64, dist: f64) -> Pt {
    let n = lp.len() as i64;
    let p = lp[i];
    for k in 1..n {
        let q = lp[((i as i64 + step * k) % n + n) as usize % n as usize];
        if d(q, p) >= dist {
            return q;
        }
    }
    lp[((i as i64 + step) % n + n) as usize % n as usize]
}

pub fn corner_index(lp: &[Pt]) -> usize {
    let (mut best, mut best_turn) = (0, 0.52);
    for i in 0..lp.len() {
        let (a, p, b) = (far_point(lp, i, -1, 0.5), lp[i], far_point(lp, i, 1, 0.5));
        let (ux, uy, vx, vy) = (p.x - a.x, p.y - a.y, b.x - p.x, b.y - p.y);
        let (lu, lv) = (hypot2(ux, uy), hypot2(vx, vy));
        if lu < 1e-6 || lv < 1e-6 {
            continue;
        }
        let turn = jsmath::acos(mx(-1.0, mn(1.0, (ux * vx + uy * vy) / (lu * lv))));
        if turn > best_turn + CORNER_TIE {
            best_turn = turn;
            best = i;
        }
    }
    best
}

/// `x || 1`
fn or1(v: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        1.0
    } else {
        v
    }
}

pub fn lead_point(lp: &[Pt], outside: bool, len: f64) -> Option<Pt> {
    if !(len > 0.0) {
        return None;
    }
    let p0 = lp[0];
    let (prev, next) = (far_point(lp, 0, -1, 0.5), far_point(lp, 0, 1, 0.5));
    let ln = or1(hypot2(next.x - p0.x, next.y - p0.y));
    let lpv = or1(hypot2(p0.x - prev.x, p0.y - prev.y));
    let mut dx = (next.x - p0.x) / ln + (p0.x - prev.x) / lpv;
    let mut dy = (next.y - p0.y) / ln + (p0.y - prev.y) / lpv;
    let l = hypot2(dx, dy);
    if l < 1e-9 {
        dx = next.x - p0.x;
        dy = next.y - p0.y;
    } else {
        dx /= l;
        dy /= l;
    }
    let mut ll = len;
    for _ in 0..4 {
        for s in [1.0, -1.0] {
            let (nx, ny) = (-dy * s, dx * s);
            let q = Pt { x: p0.x + nx * ll, y: p0.y + ny * ll };
            let mid = Pt { x: p0.x + nx * ll * 0.5, y: p0.y + ny * ll * 0.5 };
            let (in_q, in_m) = (point_in_poly(q.x, q.y, lp), point_in_poly(mid.x, mid.y, lp));
            if if outside { !in_q && !in_m } else { in_q && in_m } {
                return Some(q);
            }
        }
        ll /= 2.0;
    }
    None
}

pub fn overcut_points(lp: &[Pt], len: f64) -> Vec<Pt> {
    let mut out = vec![];
    let mut rest = len;
    let mut i = 1;
    while i <= lp.len() && rest > 1e-6 {
        let (a, b) = (lp[i - 1], lp[i % lp.len()]);
        let dd = d(b, a);
        i += 1;
        if dd < 1e-9 {
            continue;
        }
        if dd >= rest {
            out.push(Pt { x: a.x + (b.x - a.x) * (rest / dd), y: a.y + (b.y - a.y) * (rest / dd) });
            rest = 0.0;
        } else {
            out.push(b);
            rest -= dd;
        }
    }
    out
}

fn loop_from(lp: &[Pt], over: &[Pt]) -> Vec<Pt> {
    if over.is_empty() {
        return lp.to_vec();
    }
    let end = over[over.len() - 1];
    let k = over.len() % lp.len();
    let rest = rot(lp, k);
    if d(rest[0], end) < 1e-6 {
        rest
    } else {
        std::iter::once(end).chain(rest).collect()
    }
}

fn extent(pts: &[Pt]) -> f64 {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        x0 = mn(x0, p.x);
        y0 = mn(y0, p.y);
        x1 = mx(x1, p.x);
        y1 = mx(y1, p.y);
    }
    if pts.is_empty() {
        0.0
    } else {
        mx(x1 - x0, y1 - y0)
    }
}

fn clean_loop(lp: &[Pt], tol: f64) -> Vec<Pt> {
    let mut pts: Vec<Pt> = vec![];
    for &p in lp {
        match pts.last() {
            Some(&l) if !(d(p, l) > tol) => {}
            _ => pts.push(p),
        }
    }
    while pts.len() > 3 && d(pts[0], pts[pts.len() - 1]) <= tol {
        pts.pop();
    }
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        let mut i: i64 = 0;
        while (i as usize) < pts.len() && pts.len() > 3 {
            let n = pts.len();
            let iu = i as usize;
            let (a, p, b) = (pts[(iu + n - 1) % n], pts[iu], pts[(iu + 1) % n]);
            let (ux, uy, vx, vy) = (p.x - a.x, p.y - a.y, b.x - p.x, b.y - p.y);
            let (lu, lv) = (hypot2(ux, uy), hypot2(vx, vy));
            // fast genau umkehren = Zacke
            if lu > 0.0 && lv > 0.0 && (ux * vx + uy * vy) / (lu * lv) < -0.95 {
                pts.remove(iu);
                changed = true;
                i -= 1;
            }
            i += 1;
        }
    }
    pts
}

// ---- tabs.ts ----

fn cumulative(ring: &[Pt]) -> Vec<f64> {
    let mut cum = vec![0.0];
    for i in 1..=ring.len() {
        let (a, b) = (ring[i - 1], ring[i % ring.len()]);
        cum.push(cum[i - 1] + d(b, a));
    }
    cum
}
fn point_at(ring: &[Pt], cum: &[f64], s: f64) -> Pt {
    let l = cum[cum.len() - 1];
    let s = ((s % l) + l) % l;
    let mut i = 1;
    while i < cum.len() - 1 && cum[i] < s {
        i += 1;
    }
    let (a, b) = (ring[i - 1], ring[i % ring.len()]);
    let f = (s - cum[i - 1]) / mx(1e-12, cum[i] - cum[i - 1]);
    Pt { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f }
}
fn project(ring: &[Pt], cum: &[f64], p: Pt) -> (f64, f64) {
    let (mut bs, mut bd) = (0.0, f64::INFINITY);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { mx(0.0, mn(1.0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) } else { 0.0 };
        let dd = hypot2(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
        if dd < bd {
            bs = cum[i] + l2.sqrt() * t;
            bd = dd;
        }
    }
    (bs, bd)
}
/// tabSettings(shape, false) != null
fn has_tabs(t: &Tab) -> bool {
    if !(t.len > 0.0) {
        return false;
    }
    if t.mode == "manual" {
        return t.list && !t.pts.is_empty();
    }
    jsmath::js_round(t.n) > 0.0
}
fn tab_centers(t: &Tab, px: f64, ring: &[Pt], cum: &[f64], near: f64) -> Vec<f64> {
    let l = cum[cum.len() - 1];
    if t.mode == "manual" {
        let mut out = vec![];
        for f in &t.pts {
            let f = f.unwrap_or(f64::NAN);
            let Some(ol) = t.outline.as_ref() else { continue };
            let oc = cumulative(ol);
            let w = point_at(ol, &oc, f * oc[oc.len() - 1]);
            let (s, dd) = project(ring, cum, Pt { x: w.x / px, y: w.y / px });
            if dd <= near {
                out.push(s);
            }
        }
        return out;
    }
    let n = jsmath::js_round(t.n);
    let n = if n > 0.0 { n as usize } else { 0 };
    (0..n).map(|k| ((k as f64 + 0.5) / n as f64) * l).collect()
}

/// Laser/Plasma: Kontur an den Stegen in Schneid-Stücke zerlegen; rotated = Anfang lag in einem Steg
pub fn tab_runs(c: &ShapeCut, lp: &[Pt], gap: f64) -> Option<(Vec<Vec<Pt>>, bool)> {
    if !has_tabs(&c.tab) || lp.len() < 3 || !(gap > 0.0) {
        return None;
    }
    let cum = cumulative(lp);
    let l = cum[cum.len() - 1];
    let half = gap / 2.0;
    let mut centers = tab_centers(&c.tab, c.px, lp, &cum, half + 1.0);
    // sort((a, b) => a - b)
    centers.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if centers.is_empty() || centers.len() as f64 * gap >= l * 0.9 {
        return None;
    }
    let mut s0 = 0.0;
    for &cc in &centers {
        let dd = mn(cc.abs(), (cc - l).abs());
        if dd < half {
            s0 = if cc < l / 2.0 { cc + half } else { cc - l + half };
            break;
        }
    }
    let rel = |x: f64| (((x - s0) % l) + l) % l;
    let mut gaps: Vec<[f64; 2]> = centers.iter().map(|&cc| [rel(cc) - half, rel(cc) + half]).collect();
    gaps.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    let mut merged: Vec<[f64; 2]> = vec![];
    for g in gaps {
        match merged.last_mut() {
            Some(last) if g[0] <= last[1] => last[1] = mx(last[1], g[1]),
            _ => merged.push(g),
        }
    }
    let mut bounds: Vec<[f64; 2]> = vec![];
    let mut from = 0.0;
    for [a, b] in merged {
        if a > from + 1e-6 {
            bounds.push([from, mn(a, l)]);
        }
        from = mx(from, b);
    }
    if from < l - 1e-6 {
        bounds.push([from, l]);
    }
    let verts: Vec<(Pt, f64)> = lp.iter().enumerate().map(|(i, &p)| (p, rel(cum[i]))).collect();
    let runs = bounds
        .iter()
        .map(|&[a, b]| {
            let mut mid: Vec<(Pt, f64)> = verts.iter().filter(|v| v.1 > a + 1e-6 && v.1 < b - 1e-6).copied().collect();
            // stabile Sortierung wie Array.prototype.sort
            mid.sort_by(|u, v| u.1.partial_cmp(&v.1).unwrap_or(std::cmp::Ordering::Equal));
            std::iter::once(point_at(lp, &cum, s0 + a)).chain(mid.into_iter().map(|v| v.0)).chain(std::iter::once(point_at(lp, &cum, s0 + b))).collect()
        })
        .collect();
    Some((runs, s0.abs() > 1e-9))
}

// ---- Plasma: computePlan ----

pub fn plasma_plan(inp: &PlasmaIn) -> ShapePlan {
    let mut res = ShapePlan { plans: vec![], too_small: false, lead_short: false, dir_by_hand: false, start_in_tab: false };
    let c = &inp.cut;
    for path in &inp.paths {
        if path.pts.len() < 2 {
            continue;
        }
        let Some(loops) = path.loops.as_ref() else {
            // offen oder „auf der Linie“: nur gesetzte Richtung/Start
            let pts = if path.closed { apply_cut_closed(path.pts.clone(), c) } else if cut_dir(c) == Some("reverse") { path.pts.iter().rev().copied().collect() } else { path.pts.clone() };
            res.plans.push(PlasmaPlan { pts, closed: path.closed, lead: None, over: vec![], out: None, area: 0.0, hole: false, size: extent(&path.pts), runs: None, way: vec![], off: 0.0, edge: None });
            continue;
        };
        let outside = inp.mode == "outside";
        if loops.is_empty() {
            res.too_small = true;
            continue;
        }
        for lp0 in loops {
            let mut lp = clean_loop(lp0, 0.05);
            if lp.len() < 3 {
                continue;
            }
            let ccw = area(&lp) > 0.0;
            match cut_dir(c) {
                Some(dir @ ("cw" | "ccw")) => {
                    if (dir == "ccw") == outside {
                        res.dir_by_hand = true;
                    }
                    lp = orient_closed(lp, dir);
                }
                _ => {
                    if outside == ccw {
                        lp.reverse();
                    }
                }
            }
            if let Some(s) = cut_start_mm(c) {
                lp = rotate_loop_to(lp, s);
            } else {
                let si = corner_index(&lp);
                lp = rot(&lp, si);
            }
            let (mut lead, mut way) = (None, vec![]);
            if inp.lead_arc {
                if let Some((l, a)) = arc_start(&lp, outside, inp.lead_in, cut_start(c).is_some()) {
                    lp = l;
                    (lead, way) = (Some(a[0]), a[1..].to_vec());
                }
            }
            if lead.is_none() {
                lead = lead_point(&lp, outside, inp.lead_in);
            }
            if inp.lead_in > 0.0 && lead.is_none() {
                res.lead_short = true;
            }
            let tr = tab_runs(c, &lp, c.tab.len + inp.kerf);
            if tr.as_ref().is_some_and(|t| t.1) {
                lead = None;
                way = vec![];
                if cut_start(c).is_some() {
                    res.start_in_tab = true;
                }
            }
            let over = if tr.is_some() { vec![] } else { overcut_points(&lp, inp.overcut) };
            let mut plan = PlasmaPlan { area: area(&lp).abs(), size: extent(&lp), pts: lp, closed: true, lead, over, out: None, hole: !outside, runs: tr.map(|t| t.0), way, off: 0.0, edge: None };
            // Ausfahrbahn: nicht mit Haltestegen und nicht bei kleinen Löchern
            let small = plan.hole && inp.small_hole > 0.0 && plan.size <= inp.small_hole + 1e-9;
            // Kleines Loch: der Lichtbogen läuft nach – vorher aus, sonst wird das Ende ausgewaschen
            if small && inp.hole_off > 0.0 && plan.runs.is_none() {
                plan.over = vec![];
                plan.off = inp.hole_off.min(plan.size * 0.5);
            }
            if inp.lead_out > 0.0 && plan.runs.is_none() && !small {
                plan.out = lead_point(&loop_from(&plan.pts, &plan.over), outside, inp.lead_out);
            }
            res.plans.push(plan);
        }
    }
    res
}

// ---- Anfahrt im Bogen, Anfahrt neben Nachbarteilen ----

/// Bogen, der glatt in die Kontur übergeht: erster Punkt = Einstich, letzter = kurz vor dem Startpunkt. Außen ein Viertel
/// mit Radius `len`; in Löchern auch ein halber Kreis (bei runden Löchern beginnt er in der Mitte). Genommen wird, was den
/// Einstich am weitesten von der Kontur weg bringt (höchstens `len`). None = kein Platz
fn arc_lead(lp: &[Pt], outside: bool, len: f64) -> Option<Vec<Pt>> {
    if !(len > 0.0) || lp.len() < 3 {
        return None;
    }
    let (p0, next) = (lp[0], far_point(lp, 0, 1, 0.2));
    let l = hypot2(next.x - p0.x, next.y - p0.y);
    if l < 1e-9 {
        return None;
    }
    let t = Pt { x: (next.x - p0.x) / l, y: (next.y - p0.y) / l };
    // Abfall liegt links, wenn außen im Uhrzeigersinn oder innen dagegen gefahren wird
    let s = if (area(lp) > 0.0) == outside { -1.0 } else { 1.0 };
    let w = Pt { x: -t.y * s, y: t.x * s };
    let arc = |r: f64, turn: f64| -> Vec<Pt> {
        let k = (((r * turn) / 0.6).ceil() as usize).clamp(6, 48);
        (0..k)
            .map(|i| {
                let a = -turn * (1.0 - i as f64 / k as f64);
                Pt { x: p0.x + w.x * r * (1.0 - jsmath::cos(a)) + t.x * r * jsmath::sin(a), y: p0.y + w.y * r * (1.0 - jsmath::cos(a)) + t.y * r * jsmath::sin(a) }
            })
            .collect()
    };
    let half = std::f64::consts::PI;
    let mut tries: Vec<(f64, f64)> = [1.0, 0.75, 0.5, 0.35, 0.25].iter().map(|k| (len * k, half / 2.0)).collect();
    if !outside {
        let r = extent(lp) / 4.0;
        tries.extend([1.0, 0.8, 0.6].iter().map(|k| ((r * k).min(len), half)));
    }
    let mut best: Option<(f64, Vec<Pt>)> = None;
    for (r, turn) in tries {
        let a = arc(r, turn);
        if a.iter().any(|q| point_in_poly(q.x, q.y, lp) == outside) {
            continue;
        }
        let far = mn(len, dist_to_loop(a[0], lp));
        if far > mn(len, 0.5) - 1e-9 && best.as_ref().is_none_or(|b| far > b.0 + 1e-6) {
            best = Some((far, a));
        }
    }
    best.map(|b| b.1)
}

fn dist_to_loop(p: Pt, lp: &[Pt]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..lp.len() {
        let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let k = if l2 > 0.0 { mx(0.0, mn(1.0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) } else { 0.0 };
        best = mn(best, hypot2(a.x + dx * k - p.x, a.y + dy * k - p.y));
    }
    best
}

/// Mitte der längsten Seite: dort hat der Bogen Platz, wenn er in einer Innenecke keinen hat
fn long_side_mid(lp: &[Pt]) -> Pt {
    let i = (0..lp.len()).fold(0, |b, i| if d(lp[i], lp[(i + 1) % lp.len()]) > d(lp[b], lp[(b + 1) % lp.len()]) + 1e-9 { i } else { b });
    let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
    Pt { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }
}

/// Kontur (vielleicht mit anderem Anfang) und Bogen; ein von Hand gesetzter Anfang bleibt
fn arc_start(lp: &[Pt], outside: bool, len: f64, fixed: bool) -> Option<(Vec<Pt>, Vec<Pt>)> {
    let room = |a: &[Pt], l: &[Pt]| dist_to_loop(a[0], l);
    let here = arc_lead(lp, outside, len);
    if fixed || here.as_ref().is_some_and(|a| room(a, lp) > len * 0.6) {
        return here.map(|a| (lp.to_vec(), a));
    }
    let other = rotate_loop_to(lp.to_vec(), long_side_mid(lp));
    match (here, arc_lead(&other, outside, len)) {
        (Some(a), Some(b)) if room(&b, &other) <= room(&a, lp) + 0.2 => Some((lp.to_vec(), a)),
        (_, Some(b)) => Some((other, b)),
        (a, None) => a.map(|a| (lp.to_vec(), a)),
    }
}

/// Eine geschlossene Kontur des ganzen Auftrags: innen ist das Teil (außen geschnitten) oder Abfall (Loch)
pub struct Area {
    pub pts: Vec<Pt>,
    pub part: bool,
    size: f64,
    b: [f64; 4],
}
impl Area {
    pub fn new(pts: Vec<Pt>, part: bool) -> Area {
        let b = pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [mn(b[0], p.x), mn(b[1], p.y), mx(b[2], p.x), mx(b[3], p.y)]);
        Area { size: area(&pts).abs(), pts, part, b }
    }
}
/// Liegt der Punkt in einem Teil? Es zählt die kleinste Kontur, die ihn umschließt: Teil, Loch darin, Teil in dem Loch …
pub fn in_part(all: &[Area], q: Pt) -> bool {
    all.iter()
        .filter(|a| q.x >= a.b[0] && q.x <= a.b[2] && q.y >= a.b[1] && q.y <= a.b[3] && point_in_poly(q.x, q.y, &a.pts))
        .min_by(|a, b| a.size.partial_cmp(&b.size).unwrap_or(std::cmp::Ordering::Equal))
        .is_some_and(|a| a.part)
}

/// Fährt der Brenner auf diesem Weg durch ein Teil? (`way` endet am Startpunkt `end`, der selbst nicht zählt)
fn hits(all: &[Area], way: &[Pt], end: Pt) -> bool {
    let mut line = way.to_vec();
    line.push(end);
    line.windows(2).any(|w| {
        let n = ((d(w[0], w[1]) / 0.5).ceil() as usize).clamp(1, 200);
        (0..n).any(|i| {
            let k = i as f64 / n as f64;
            let q = Pt { x: w[0].x + (w[1].x - w[0].x) * k, y: w[0].y + (w[1].y - w[0].y) * k };
            d(q, end) > 0.05 && in_part(all, q)
        })
    })
}

/// Womit eine Kontur neu angefahren wird
pub struct Approach {
    pub len: f64,
    pub out: f64,
    pub over: f64,
    pub arc: bool,
    /// Startpunkt ist von Hand gesetzt
    pub fixed: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    /// war schon frei
    No,
    Yes,
    /// nirgends Platz: Einstich direkt auf der Kontur
    OnLine,
}

/// Anfahrt und Ausfahrt, die durch ein anderes Teil liefen, woanders hinlegen: zuerst an andere Ecken, dann an andere
/// Stellen, dann kürzer, zuletzt ohne Anfahrt. Liegt schon die Kontur selbst in einem anderen Teil, bleibt alles, wie es ist
/// (`me` = die eigene Kontur in `all`)
pub fn clear_of_parts(p: &mut PlasmaPlan, all: &[Area], me: usize, o: &Approach) -> Moved {
    if !p.closed || p.edge.is_some() {
        return Moved::No;
    }
    let outside = !p.hole;
    // der Startpunkt liegt auf der eigenen Kontur: es zählen nur die anderen, bei einem Loch nur kleinere darin
    let own = all.get(me).map_or(f64::INFINITY, |a| a.size);
    let buried = |q: Pt| {
        all.iter()
            .enumerate()
            .filter(|(i, a)| *i != me && (outside || a.size < own) && point_in_poly(q.x, q.y, &a.pts))
            .min_by(|a, b| a.1.size.partial_cmp(&b.1.size).unwrap_or(std::cmp::Ordering::Equal))
            .is_some_and(|a| a.1.part)
    };
    let lead_of = |lp: &[Pt], len: f64| -> Option<Vec<Pt>> {
        let a = if o.arc { arc_lead(lp, outside, len) } else { None };
        a.or_else(|| lead_point(lp, outside, len).map(|q| vec![q]))
    };
    let mut res = Moved::No;
    if let Some(l) = p.lead {
        let way: Vec<Pt> = std::iter::once(l).chain(p.way.iter().copied()).collect();
        if hits(all, &way, p.pts[0]) && !buried(p.pts[0]) {
            res = Moved::OnLine;
            let mut starts: Vec<Vec<Pt>> = vec![p.pts.clone()];
            if !o.fixed && p.runs.is_none() {
                let n = p.pts.len();
                let sharp = |i: usize| {
                    let (a, q, b) = (p.pts[(i + n - 1) % n], p.pts[i], p.pts[(i + 1) % n]);
                    let (ux, uy, vx, vy) = (q.x - a.x, q.y - a.y, b.x - q.x, b.y - q.y);
                    (ux * vy - uy * vx).atan2(ux * vx + uy * vy).abs() > 0.52
                };
                starts.extend((1..n).filter(|&i| sharp(i)).take(48).map(|i| rot(&p.pts, i)));
                let cum = cumulative(&p.pts);
                starts.extend((0..48).map(|k| rotate_loop_to(p.pts.clone(), point_at(&p.pts, &cum, (k as f64 + 0.5) / 48.0 * cum[n]))));
            }
            'find: for k in [1.0, 0.5, 0.25] {
                for lp in &starts {
                    let Some(w) = lead_of(lp, o.len * k) else { continue };
                    // lead_point halbiert selbst: gleich lang wie verlangt, sonst kommt die Stelle später dran
                    if !o.arc && d(w[0], lp[0]) < o.len * k - 1e-6 || hits(all, &w, lp[0]) {
                        continue;
                    }
                    if p.runs.is_none() {
                        p.pts = lp.clone();
                        if p.off == 0.0 {
                            p.over = overcut_points(lp, o.over);
                        }
                        if p.out.is_some() {
                            p.out = lead_point(&loop_from(&p.pts, &p.over), outside, o.out);
                        }
                    }
                    p.lead = Some(w[0]);
                    p.way = w[1..].to_vec();
                    res = Moved::Yes;
                    break 'find;
                }
            }
            if res == Moved::OnLine {
                p.lead = None;
                p.way = vec![];
            }
        }
    }
    if p.out.is_some() {
        let lp = loop_from(&p.pts, &p.over);
        let bad = |q: Option<Pt>| q.is_some_and(|q| hits(all, &[q], lp[0]));
        if bad(p.out) && !buried(lp[0]) {
            p.out = [0.5, 0.25].iter().map(|k| lead_point(&lp, outside, o.out * k)).find(|q| q.is_some() && !bad(*q)).flatten();
        }
    }
    res
}

/// Vom Blechrand aus anfangen: der Brenner zündet auf der Kante (oder `beside` mm daneben) statt im Blech einzustechen.
/// Nur außen geschnittene Konturen, die höchstens `reach` mm vom Rand weg sind, und nur, wenn auf dem Weg nichts liegt.
/// `sheet` = [x, y, Breite, Höhe]. true = die Kontur beginnt jetzt am Rand
pub fn start_at_edge(p: &mut PlasmaPlan, all: &[Area], sheet: [f64; 4], reach: f64, beside: f64, over: f64) -> bool {
    if !p.closed || p.hole || p.runs.is_some() || !(reach > 0.0) || p.pts.len() < 3 {
        return false;
    }
    let (x0, y0, x1, y1) = (sheet[0], sheet[1], sheet[0] + sheet[2], sheet[1] + sheet[3]);
    // die Kontur muss ganz auf dem Blech liegen, sonst stimmt die Platte nicht
    if p.pts.iter().any(|q| q.x < x0 - 0.01 || q.y < y0 - 0.01 || q.x > x1 + 0.01 || q.y > y1 + 0.01) {
        return false;
    }
    let n = p.pts.len();
    let mut best: Option<(f64, usize, Pt, Pt)> = None;
    for i in 0..n {
        let q = p.pts[i];
        let next = p.pts[(i + 1) % n];
        let l = or1(d(q, next));
        for (dist, m) in [(q.x - x0, (1.0, 0.0)), (x1 - q.x, (-1.0, 0.0)), (q.y - y0, (0.0, 1.0)), (y1 - q.y, (0.0, -1.0))] {
            if dist > reach + 1e-9 {
                continue;
            }
            // glatt hinein ist besser als quer hinein
            let along = ((next.x - q.x) * m.0 + (next.y - q.y) * m.1) / l;
            let score = dist - along * mn(6.0, reach / 4.0);
            if best.as_ref().is_some_and(|b| score >= b.0 - 1e-9) {
                continue;
            }
            let from = Pt { x: q.x - m.0 * (dist + beside), y: q.y - m.1 * (dist + beside) };
            let mid = Pt { x: q.x - m.0 * dist * 0.5, y: q.y - m.1 * dist * 0.5 };
            if point_in_poly(mid.x, mid.y, &p.pts) || hits(all, &[from], q) {
                continue;
            }
            // Blechhöhe weiter innen messen, wo der Kopf ganz aufliegt
            let inside = mx(dist, EDGE_PROBE);
            let at = Pt { x: mn(x1, mx(x0, q.x + m.0 * (inside - dist))), y: mn(y1, mx(y0, q.y + m.1 * (inside - dist))) };
            best = Some((score, i, from, at));
        }
    }
    let Some((_, i, from, at)) = best else { return false };
    p.pts = rot(&p.pts, i);
    p.over = overcut_points(&p.pts, over);
    p.out = None;
    p.lead = Some(from);
    p.way = vec![];
    p.edge = Some(at);
    true
}
/// mm vom Blechrand, bei denen vor einem Start am Rand die Blechhöhe gemessen wird
const EDGE_PROBE: f64 = 15.0;

// ---- Laser: applyCut, withLeadIn, tabRuns ----

pub fn laser_plan(inp: &LaserIn) -> LaserOut {
    let open = inp.open.iter().map(|(pts, dir)| if dir.as_deref() == Some("reverse") { pts.iter().rev().copied().collect() } else { pts.clone() }).collect();
    let closed: Vec<Vec<Pt>> = inp.closed.iter().map(|c| apply_cut_closed(c.pts.clone(), &c.cut)).collect();
    let mut start_in_tab = 0;
    // Material = in einer ungeraden Zahl von Konturen der Ebene (wie die Anfahrt selbst innen und außen unterscheidet)
    let areas: Vec<Area> = closed.iter().map(|p| Area::new(p.clone(), true)).collect();
    let around = |l: &[Area], q: Pt| l.iter().filter(|a| q.x >= a.b[0] && q.x <= a.b[2] && q.y >= a.b[1] && q.y <= a.b[3] && point_in_poly(q.x, q.y, &a.pts)).count();
    let others: Vec<Area> = inp.other.iter().filter(|p| p.len() > 2).map(|p| Area::new(p.clone(), true)).collect();
    // Loch, dessen Umriss auf einer anderen Ebene liegt: auf der eigenen steckt die Kontur in keiner anderen
    let foreign_hole = |k: usize| {
        let me = &areas[k];
        let alone = !areas.iter().enumerate().any(|(i, a)| i != k && point_in_poly(me.pts[0].x, me.pts[0].y, &a.pts));
        alone && others.iter().filter(|a| a.size > me.size * 1.001 && a.b[0] <= me.b[0] && a.b[1] <= me.b[1] && a.b[2] >= me.b[2] && a.b[3] >= me.b[3] && point_in_poly(me.pts[0].x, me.pts[0].y, &a.pts)).count() % 2 == 1
    };
    let out = closed
        .iter()
        .enumerate()
        .map(|(k, pts)| {
            let c = &inp.closed[k].cut;
            let foreign = !others.is_empty() && inp.lead_in > 0.0 && pts.len() > 2 && foreign_hole(k);
            let in_mat = |q: Pt| (around(&areas, q) + if foreign { around(&others, q) } else { 0 }) % 2 == 1;
            let (mut lp, mut lead) = with_lead_in(pts, k, &closed, inp.lead_in, cut_start(c).is_some(), foreign);
            // der Einstich läge in einem anderen Teil: andere Stelle, dann kürzer, sonst direkt auf der Kontur
            if lead.is_some_and(in_mat) {
                let outside = closed.iter().enumerate().filter(|(i, o)| *i != k && point_in_poly(lp[0].x, lp[0].y, o)).count() % 2 == usize::from(foreign);
                let cum = cumulative(&lp);
                let n = if cut_start(c).is_some() { 0 } else { 48 };
                let starts: Vec<Vec<Pt>> = std::iter::once(lp.clone()).chain((0..n).map(|i| rotate_loop_to(lp.clone(), point_at(&lp, &cum, (i as f64 + 0.5) / 48.0 * cum[lp.len()])))).collect();
                lead = None;
                'find: for f in [1.0, 0.5, 0.25] {
                    for l in &starts {
                        if let Some(q) = lead_point(l, outside, inp.lead_in * f).filter(|q| !in_mat(*q)) {
                            lead = Some(q);
                            lp = l.clone();
                            break 'find;
                        }
                    }
                }
            }
            let tr = tab_runs(c, &lp, c.tab.len);
            if tr.as_ref().is_some_and(|t| t.1) && cut_start(c).is_some() {
                start_in_tab += 1;
            }
            let rotated = tr.as_ref().is_some_and(|t| t.1);
            LaserPath { pts: lp, lead: if rotated { None } else { lead }, runs: tr.map(|t| t.0) }
        })
        .collect();
    LaserOut { closed: out, open, start_in_tab }
}

fn with_lead_in(pts: &[Pt], me: usize, all: &[Vec<Pt>], len: f64, fixed_start: bool, foreign: bool) -> (Vec<Pt>, Option<Pt>) {
    if !(len > 0.0) || pts.len() < 3 {
        return (pts.to_vec(), None);
    }
    let mut lp = pts.to_vec();
    if d(lp[0], lp[lp.len() - 1]) < 1e-6 {
        lp.pop();
    }
    if lp.len() < 3 {
        return (pts.to_vec(), None);
    }
    let depth = all.iter().enumerate().filter(|(k, o)| *k != me && point_in_poly(lp[0].x, lp[0].y, o)).count();
    let si = if fixed_start { 0 } else { corner_index(&lp) };
    let lp = rot(&lp, si);
    let lead = lead_point(&lp, depth % 2 == usize::from(foreign), len);
    (lp, lead)
}


/// Richtung und Startpunkt von Hand auf eine Bahn anwenden (laserjob.rs, op "applyCuts"): geschlossen wie
/// apply_cut_closed, offen rückwärts bei „reverse“
pub fn apply_cut(pts: Vec<Pt>, closed: bool, cut: &ShapeCut) -> Vec<Pt> {
    if closed {
        apply_cut_closed(pts, cut)
    } else if cut_dir(cut) == Some("reverse") {
        pts.into_iter().rev().collect()
    } else {
        pts
    }
}

/// Für die Tests im Fenster (WebAssembly cutplan_parts): op "cornerIndex" { pts: [{x, y}] } → Nummer der Startecke
#[allow(dead_code)]
pub fn parts(a: &serde_json::Value) -> Result<serde_json::Value, String> {
    match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "cornerIndex" => {
            let pts: Vec<Pt> = serde_json::from_value(a["pts"].clone()).map_err(|e| e.to_string())?;
            Ok(serde_json::json!(corner_index(&pts)))
        }
        "cornerTie" => Ok(serde_json::json!(CORNER_TIE)),
        // Richtung und Startpunkt von Hand (laserJob.ts): je Bahn { pts, closed, cut } → die Punkte in der Reihenfolge, in
        // der gelasert wird (geschlossen: apply_cut_closed; offen: rückwärts bei „reverse“)
        // Bausteine für die Tests: Kontur in eine Richtung drehen, an einem Punkt beginnen lassen
        "orientClosed" => {
            let pts: Vec<Pt> = serde_json::from_value(a["pts"].clone()).map_err(|e| e.to_string())?;
            Ok(serde_json::json!(orient_closed(pts, a["dir"].as_str().unwrap_or(""))))
        }
        "rotateLoopTo" => {
            let pts: Vec<Pt> = serde_json::from_value(a["pts"].clone()).map_err(|e| e.to_string())?;
            let t: Pt = serde_json::from_value(a["target"].clone()).map_err(|e| e.to_string())?;
            Ok(serde_json::json!(rotate_loop_to(pts, t)))
        }
        "applyCuts" => {
            let list = a["paths"].as_array().ok_or("paths")?;
            let mut out = Vec::with_capacity(list.len());
            for p in list {
                let pts: Vec<Pt> = serde_json::from_value(p["pts"].clone()).map_err(|e| e.to_string())?;
                let cut: ShapeCut = serde_json::from_value(p["cut"].clone()).map_err(|e| e.to_string())?;
                out.push(apply_cut(pts, p["closed"].as_bool().unwrap_or(false), &cut));
            }
            Ok(serde_json::json!(out))
        }
        o => Err(format!("cutplan_parts: unknown op {o}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::io::Read;

    #[test]
    fn regular_polygon_starts_at_the_first_corner() {
        let p: Vec<Pt> = (0..6).map(|i| {
            let a = 0.3 + 2.0 * std::f64::consts::PI * i as f64 / 6.0;
            Pt { x: 50.0 + 20.0 * a.cos(), y: 50.0 + 20.0 * a.sin() }
        }).collect();
        assert_eq!(corner_index(&p), 0);
        assert_eq!(overcut_points(&[Pt { x: 0.0, y: 0.0 }, Pt { x: 10.0, y: 0.0 }, Pt { x: 10.0, y: 10.0 }], 12.0), [Pt { x: 10.0, y: 0.0 }, Pt { x: 10.0, y: 2.0 }]);
    }

    #[test]
    fn same_result_as_typescript() {
        fn same(a: &Value, b: &Value, at: &str) {
            match (a, b) {
                (Value::Number(x), Value::Number(y)) => {
                    let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                    assert!(x == y || (x - y).abs() <= 1e-9, "{at}: {x} vs {y}");
                }
                (Value::Array(x), Value::Array(y)) => {
                    assert_eq!(x.len(), y.len(), "{at}: entries");
                    for (k, (p, q)) in x.iter().zip(y).enumerate() {
                        same(p, q, &format!("{at}[{k}]"));
                    }
                }
                (Value::Object(x), Value::Object(y)) => {
                    let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
                    keys.sort();
                    keys.dedup();
                    for k in keys {
                        same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{at}.{k}"));
                    }
                }
                _ => assert_eq!(a, b, "{at}"),
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("cutplan-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let job: Job = serde_json::from_value(all["job"].clone()).unwrap();
        assert!(job.plasma.len() >= 30 && job.laser.len() >= 10, "{} plasma, {} laser", job.plasma.len(), job.laser.len());
        let got = serde_json::to_value(run(&job)).unwrap();
        let names = all["names"].as_object().unwrap();
        for kind in ["plasma", "laser"] {
            let (g, w) = (got[kind].as_array().unwrap(), all["want"][kind].as_array().unwrap());
            assert_eq!(g.len(), w.len());
            for (k, (gi, wi)) in g.iter().zip(w).enumerate() {
                same(wi, gi, &format!("{kind} {k} {}", names[kind][k]));
            }
        }
        println!("{} plasma shapes and {} laser layers planned the same as the TypeScript", job.plasma.len(), job.laser.len());
    }
}
