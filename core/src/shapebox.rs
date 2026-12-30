//! FORMBOX – Zwilling von `src/shapeBox.ts` (shapeBox, shapeOutline, sizedArea; flexWall, segmentWall, wallChords).
//!
//! Kiste in beliebiger Form: eine Wand entlang einer geschlossenen Mittellinie – als Flex-Streifen mit Biegescharnier
//! und Puzzle-Verschluss oder aus geraden Wandstücken –, Zapfen in Schlitzen von Boden und Ring, Löcher der Form mit
//! eigener innerer Wand, auf Wunsch ein Stülpdeckel. Folgt dem TypeScript Zeile für Zeile (Platten fertigstellen,
//! Zapfen und Biegeschnitte aus boxgen.rs, Versatz aus joints.rs/polyoffset.rs, Flächen über polyclip.rs).
//! Nur Vergleich: welche Platten eingefügt werden, bestimmt weiter das Fenster (editor/shapeBoxGen.ts).
//! Gemeinsame Fälle: `tests/fixtures/shapebox-cases.json.gz`.

use crate::boxgen::{finish_panels, flex_cuts, tabs_on, Panel, Place, Pt2, Wrap};
use crate::gcodesim::{hypot2, mn, mx};
use crate::joints::offset_area;
use crate::jsmath::{self, js_round};
use crate::nameconnect::{bounds, union_many};
use crate::ornament::{exact_diff, ornament_body, OrnamentOptions};
use crate::polyclip::{self, Multi, Op, Poly, Ring};
use crate::polyoffset::{point_in_poly, polygon_area, simplify_polygon};
use crate::seasonshapes::{ellipse, poly, smooth_loop, star_points, stroke, Ctrl};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::f64::consts::PI;

type P = [f64; 2];
type XY = [f64; 2];

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Clone, Debug)]
pub struct ShapeBoxOptions {
    pub area: Multi,
    #[serde(deserialize_with = "nan_num")]
    pub h: f64,
    #[serde(deserialize_with = "nan_num")]
    pub t: f64,
    #[serde(deserialize_with = "nan_num")]
    pub kerf: f64,
    #[serde(deserialize_with = "nan_num")]
    pub finger: f64,
    pub wall: String,
    pub lid: bool,
    #[serde(deserialize_with = "nan_num")]
    pub rim: f64,
    #[serde(deserialize_with = "nan_num")]
    pub bend: f64,
    #[serde(deserialize_with = "nan_num")]
    pub tool: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: ShapeBoxOptions,
}

fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}
fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn atan2(y: f64, x: f64) -> f64 {
    jsmath::atan2(y, x)
}
fn dist(a: P, b: P) -> f64 {
    hypot2(a[0] - b[0], a[1] - b[1])
}
/// `x || 1` für Zahlen
fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        1.0
    } else {
        x
    }
}
fn pt2(q: P) -> Pt2 {
    Pt2 { x: q[0], y: q[1] }
}
fn pts2(v: &[P]) -> Vec<Pt2> {
    v.iter().map(|&q| pt2(q)).collect()
}
fn flat(x: f64, y: f64, z: f64) -> Place {
    Place { o: [x, y, z], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0], n: [0.0, 0.0, 1.0] }
}
fn new_panel(name: &str, w: f64, h: f64, pts: Vec<Pt2>) -> Panel {
    Panel { name: name.into(), w, h, pts, holes: None, lines: None, at: None, wrap: None }
}

// ---------- Formen ----------

fn regular(n: usize) -> Multi {
    let nf = n as f64;
    let odd = if n % 2 == 1 { 1.0 } else { 0.0 };
    poly(
        &(0..n)
            .map(|i| {
                let a = PI / 2.0 + ((2.0 * i as f64 + 1.0 + odd * -1.0) * PI) / nf;
                [cos(a), sin(a)]
            })
            .collect::<Vec<XY>>(),
    )
}

fn c(x: f64, y: f64) -> Ctrl {
    (x, y, false)
}
fn k(x: f64, y: f64) -> Ctrl {
    (x, y, true)
}

/// Eigene, einfache Umrisse (für CNC Craft gezeichnet)
fn own_shape(kind: &str) -> Result<Multi, String> {
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    Ok(match kind {
        "mitten" => poly(&smooth_loop(
            &[k(-0.32, 0.0), k(0.32, 0.0), k(0.32, 0.24), k(0.27, 0.24), c(0.33, 0.46), c(0.5, 0.62), c(0.66, 0.8), c(0.57, 0.92), c(0.42, 0.82), k(0.34, 0.72),
              c(0.33, 0.95), c(0.16, 1.14), c(-0.1, 1.16), c(-0.3, 0.98), c(-0.36, 0.64), k(-0.27, 0.24), k(-0.32, 0.24)],
            10,
        )),
        "stocking" => poly(&smooth_loop(
            &[k(-0.3, 1.1), k(0.3, 1.1), k(0.3, 0.86), k(0.24, 0.86), c(0.22, 0.55), c(0.3, 0.42), c(0.55, 0.36), c(0.72, 0.22), c(0.68, 0.06), c(0.5, 0.0), c(0.1, 0.0),
              c(-0.18, 0.1), c(-0.24, 0.4), k(-0.24, 0.86), k(-0.3, 0.86)],
            10,
        )),
        "sweater" => {
            let body = union_many(&[rect(-0.42, 0.0, 0.42, 0.9), stroke([0.3, 0.76], [0.74, 0.22], 0.28), stroke([-0.3, 0.76], [-0.74, 0.22], 0.28)]);
            polyclip::run(Op::Difference, &[body, poly(&ellipse(0.0, 0.92, 0.17, 0.11, 0.0, 48))])?
        }
        "snowman" => union_many(&[
            poly(&ellipse(0.0, 0.38, 0.38, 0.38, 0.0, 48)),
            poly(&ellipse(0.0, 0.92, 0.28, 0.28, 0.0, 48)),
            poly(&ellipse(0.0, 1.32, 0.2, 0.2, 0.0, 48)),
        ]),
        "house" => poly(&[[-0.5, 0.0], [0.5, 0.0], [0.5, 0.6], [0.0, 1.05], [-0.5, 0.6]]),
        _ => poly(&ellipse(0.0, 0.0, 1.0, 1.0, 0.0, 48)),
    })
}

/// Umrisse aus contours.rs; die übrigen Formen sind hier oder beim Deko-Anhänger gezeichnet
pub const FORMS: [&str; 20] = [
    "clover", "drop", "cloud", "apple", "shield", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
];
/// Rohform (beliebiger Maßstab). letter und custom kommen von außen (die Familien-Deko braucht Fäustling, Socke, Schneemann)
pub fn shape_outline(kind: &str, points: f64) -> Result<Multi, String> {
    Ok(match kind {
        "circle" => poly(&ellipse(0.0, 0.0, 1.0, 1.0, 0.0, 96)),
        "oval" => poly(&ellipse(0.0, 0.0, 1.0, 0.65, 0.0, 96)),
        "triangle" => regular(3),
        "square" => poly(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
        "pentagon" => regular(5),
        "hexagon" => regular(6),
        "octagon" => regular(8),
        _ if FORMS.contains(&kind) => poly(&crate::contours::contour(kind, 100.0).unwrap_or_default()),
        "mitten" | "stocking" | "sweater" | "snowman" | "house" => own_shape(kind)?,
        "star" => {
            let n = js_round(mx(4.0, mn(12.0, points)));
            poly(&star_points(0.0, 0.0, n as usize, 1.0, mn(0.72, 0.5 + 0.03 * (n - 5.0))))
        }
        _ => {
            let o = OrnamentOptions { shape: kind.into(), size: 100.0, points: 5.0, hanger: "none".into(), hole_d: 1.0, topper: Some("none".into()), ..Default::default() };
            ornament_body(&o)?.body
        }
    })
}

/// Form auf Breite w (und Tiefe d; d = 0: Seitenverhältnis behalten) bringen, unten links auf (0, 0) – für das Fenster
/// (WebAssembly, sizedArea in shapeBox.ts; das Rust-Fenster fbx.rs) und den Test, der so auch die Rohformen prüft
#[cfg_attr(not(test), allow(dead_code))]
pub fn sized_area(m: &Multi, w: f64, d: f64) -> Multi {
    let b = bounds(m);
    let kx = w / mx(1e-6, b.x1 - b.x0);
    let ky = if d > 0.0 { d / mx(1e-6, b.y1 - b.y0) } else { kx };
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [(x - b.x0) * kx, (y - b.y0) * ky]).collect()).collect()).collect()
}

/// Umrisse in Einstellungen speichern (Edit with generator): Ringe ohne doppelten Schlusspunkt, so lange stärker vereinfacht,
/// bis höchstens max_pts Punkte bleiben (höchstens 12 Mal), auf 1/100 mm gerundet. Früher packArea in shapeBox.ts
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn pack_area(m: &Multi, max_pts: f64) -> Vec<Vec<XY>> {
    let rings: Vec<Vec<P>> = m.iter().flat_map(|p| p.iter().map(|r| ring_pts(r))).collect();
    let count = |l: &[Vec<P>]| l.iter().map(|r| r.len()).sum::<usize>() as f64;
    let total = count(&rings);
    let mut tol = 0.02;
    let mut out = rings.clone();
    let mut k = 0;
    while k < 12 && count(&out) > max_pts && total > max_pts {
        tol *= 1.8;
        out = rings.iter().map(|r| simplify_polygon(r, tol)).collect();
        k += 1;
    }
    let r2 = |v: f64| js_round(v * 100.0) / 100.0;
    out.iter().map(|r| r.iter().map(|q| [r2(q[0]), r2(q[1])]).collect()).collect()
}

// ---------- Hilfen ----------

fn ring_pts(r: &[XY]) -> Vec<P> {
    if r.len() > 1 && dist(r[0], r[r.len() - 1]) < 1e-9 {
        r[..r.len() - 1].to_vec()
    } else {
        r.to_vec()
    }
}
fn ring_of(l: &[P]) -> Ring {
    let mut q = l.to_vec();
    if let Some(&f) = l.first() {
        q.push(f);
    }
    q
}

/// Wie weit ragte die Form über die gerundete Form hinaus? Eine Spitze wenig, ein abgefallener Ärmel viel
fn lost_depth(before: &Multi, after: &Multi) -> f64 {
    let ends: Vec<P> = after.iter().flat_map(|p| p.iter().flat_map(|r| simplify_polygon(&ring_pts(r), 0.1))).collect();
    if ends.is_empty() {
        return 0.0;
    }
    let mut far = 0.0;
    for p in before {
        for q in simplify_polygon(&ring_pts(&p[0]), 0.3) {
            let mut near = f64::INFINITY;
            for &e in &ends {
                near = mn(near, dist(q, e));
            }
            far = mx(far, near);
        }
    }
    far
}

/// größtes Teil einer Fläche und die Zahl der übrigen
fn largest(m: &Multi) -> (Option<Poly>, usize) {
    let mut best: Option<&Poly> = None;
    let mut best_a = 0.0;
    for p in m {
        let a = polygon_area(&ring_pts(&p[0])).abs();
        if a > best_a {
            best_a = a;
            best = Some(p);
        }
    }
    let n = m.iter().filter(|p| polygon_area(&ring_pts(&p[0])).abs() > best_a * 0.01).count();
    (best.cloned(), n.saturating_sub(1))
}

/// Bogenlängen einer geschlossenen Linie
struct Arc {
    pts: Vec<P>,
    cum: Vec<f64>,
    l: f64,
}
impl Arc {
    fn new(pts: Vec<P>) -> Arc {
        let mut cum = vec![0.0];
        let mut l = 0.0;
        let n = pts.len();
        for i in 0..n {
            l += dist(pts[i], pts[(i + 1) % n]);
            cum.push(l);
        }
        Arc { pts, cum, l }
    }
    fn at(&self, s: f64) -> P {
        let s = ((s % self.l) + self.l) % self.l;
        let n = self.pts.len();
        let (mut lo, mut hi) = (0usize, n);
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if self.cum[m] <= s {
                lo = m;
            } else {
                hi = m;
            }
        }
        let (a, b) = (self.pts[lo], self.pts[(lo + 1) % n]);
        let d = or1(self.cum[lo + 1] - self.cum[lo]);
        let f = (s - self.cum[lo]) / d;
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }
    /// dieselbe Linie, beginnend bei s
    fn from(&self, s: f64) -> Arc {
        let start = self.at(s);
        let mut pts = vec![start];
        let n = self.pts.len();
        let mut i = 0;
        while i < n && self.cum[i + 1] <= s + 1e-9 {
            i += 1;
        }
        for k in 1..=n {
            let q = self.pts[(i + k) % n];
            if dist(q, pts[pts.len() - 1]) > 1e-6 {
                pts.push(q);
            }
        }
        if dist(pts[pts.len() - 1], start) < 1e-6 {
            pts.pop();
        }
        Arc::new(pts)
    }
}

/// Rechteck-Schlitz um die Strecke a–b, Breite w, um off zur Seite geschoben
fn slot_rect(a: P, b: P, w: f64, off: f64) -> Vec<P> {
    let l = or1(dist(a, b));
    let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
    let (nx, ny) = (-uy, ux);
    let r = w / 2.0;
    let c = |p: P, d: f64| -> P { [p[0] + nx * (d + off), p[1] + ny * (d + off)] };
    vec![c(a, -r), c(b, -r), c(b, r), c(a, r)]
}

struct Bends {
    flags: Vec<bool>,
    ds: f64,
    sections: Vec<[f64; 2]>,
}

/// Wo biegt sich die Linie? Abschnitte [von, bis] in Bogenlänge
fn bend_sections(arc: &Arc, t: f64) -> Bends {
    let n = mn(1600.0, mx(16.0, (arc.l / 0.5).ceil()));
    let ds = arc.l / n;
    let win = mx(1.5, t);
    let mut flags = Vec::new();
    let mut i = 0.0;
    while i < n {
        let s = i * ds;
        let (a, m, b) = (arc.at(s - win), arc.at(s), arc.at(s + win));
        let d = atan2(b[1] - m[1], b[0] - m[0]) - atan2(m[1] - a[1], m[0] - a[0]);
        let d = atan2(sin(d), cos(d)).abs();
        flags.push(d > (3.0 * PI) / 180.0);
        i += 1.0;
    }
    let mut sections = Vec::new();
    let nn = flags.len();
    let mut i = 0;
    while i < nn {
        if flags[i] {
            let mut j = i;
            while j + 1 < nn && flags[j + 1] {
                j += 1;
            }
            sections.push([i as f64 * ds, (j + 1) as f64 * ds]);
            i = j;
        }
        i += 1;
    }
    Bends { flags, ds, sections }
}

fn info_json(lp: &[P], length: f64, tab_len: &[f64], slot_len: &[f64]) -> Value {
    json!({ "loop": pts2(lp), "length": length, "tabs": tab_len.len(), "tabLen": tab_len, "slotLen": slot_len })
}

/// Flex-Wand entlang einer Linie: EIN Streifen. Der Stoß kommt mitten auf die längste gerade Strecke.
fn flex_wall(lp: &[P], hw: f64, t: f64, finger: f64, ring: f64) -> Option<(Panel, Vec<Vec<P>>, Value)> {
    let mut arc = Arc::new(lp.to_vec());
    let first = bend_sections(&arc, t);
    // längste gerade Strecke suchen (auch über das Ende hinweg)
    let (mut best, mut best_s) = (-1.0, 0.0);
    let n = first.flags.len();
    let mut run = 0.0;
    for i in 0..2 * n {
        if first.flags[i % n] {
            run = 0.0;
        } else {
            run += 1.0;
            if run > best && run <= n as f64 {
                best = run;
                best_s = (i as f64 + 1.0 - run / 2.0) * first.ds;
            }
        }
    }
    arc = arc.from(best_s);
    let l = arc.l;
    let kd = mx(4.0, 2.0 * t);
    let start = kd + 2.0;
    let usable = l - kd - 4.0;
    let f = mx(2.0 * t, finger);
    let big_n = (usable / (2.0 * f)).floor();
    if big_n < 3.0 {
        return None;
    }
    let mut tabs: Vec<[f64; 2]> = Vec::new();
    let mut slots: Vec<Vec<P>> = Vec::new();
    let mut slot_len: Vec<f64> = Vec::new();
    let mut i = 0.0;
    while i < big_n {
        let c = start + ((i + 0.5) * usable) / big_n;
        let mut len = mn(f, (usable / big_n) * 0.6);
        let mut sag = 0.0;
        let mid = arc.at(c);
        let (mut s0, mut s1, mut a, mut b) = (0.0, 0.0, mid, mid);
        for k in 0..8 {
            s0 = c - len / 2.0;
            s1 = c + len / 2.0;
            a = arc.at(s0);
            b = arc.at(s1);
            let l = or1(dist(a, b));
            sag = (((b[0] - a[0]) * (mid[1] - a[1]) - (b[1] - a[1]) * (mid[0] - a[0])) / l).abs();
            if sag <= 0.25 {
                break;
            }
            len = mx(2.5, len * (0.25 / sag).sqrt() * 0.98);
            if len <= 2.5 && k > 2 {
                break;
            }
        }
        i += 1.0;
        if sag > 0.6 {
            continue;
        }
        let l = or1(dist(a, b));
        let off = ((b[0] - a[0]) * (mid[1] - a[1]) - (b[1] - a[1]) * (mid[0] - a[0])) / l / 2.0;
        let k = (s1 - s0) / l;
        let (ax, ay) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let a2 = [ax + (a[0] - ax) * k, ay + (a[1] - ay) * k];
        let b2 = [ax + (b[0] - ax) * k, ay + (b[1] - ay) * k];
        slots.push(slot_rect(a2, b2, t + sag, off));
        slot_len.push(dist(a2, b2));
        tabs.push([s0, s1]);
    }
    if tabs.len() < 3 {
        return None;
    }
    let (y0, y1) = (t, t + hw);
    let h = y1 + if ring != 0.0 && !ring.is_nan() { t } else { 0.0 };
    // Biegescharnier: etwas breiter als die Biegung; nie in den Verschluss
    let sections = bend_sections(&arc, t).sections;
    let mut merged: Vec<[f64; 2]> = Vec::new();
    for [a, b] in sections {
        let lo = mx(kd + 1.0, a - t);
        let hi = mn(l - 1.0, b + t);
        if hi - lo < 1.0 {
            continue;
        }
        match merged.last_mut() {
            Some(last) if lo - last[1] < 2.0 * t => last[1] = hi,
            _ => merged.push([lo, hi]),
        }
    }
    let lines: Vec<Vec<Pt2>> = merged.iter().flat_map(|&[a, b]| flex_cuts(a, b - a, y0, hw, t)).collect();

    // Puzzle-Verschluss wie bei der runden Kiste
    let (hwk, nw, free) = (kd * 1.3, kd * 0.75, hw - 4.0);
    let nk = mx(1.0, mn(4.0, (free / (2.6 * hwk)).floor()));
    let mut knobs = Vec::new();
    let mut j = 0.0;
    while j < nk {
        knobs.push(y0 + 2.0 + (free * (j + 0.5)) / nk);
        j += 1.0;
    }
    let mut pts: Vec<P> = vec![[0.0, y0]];
    for &[a, b] in &tabs {
        pts.extend([[a, y0], [a, 0.0], [b, 0.0], [b, y0]]);
    }
    pts.push([l, y0]);
    for &yc in &knobs {
        pts.extend([[l, yc - nw / 2.0], [l + kd, yc - hwk / 2.0], [l + kd, yc + hwk / 2.0], [l, yc + nw / 2.0]]);
    }
    pts.push([l, y1]);
    if ring != 0.0 && !ring.is_nan() {
        for &[a, b] in tabs.iter().rev() {
            pts.extend([[b, y1], [b, h], [a, h], [a, y1]]);
        }
    }
    pts.push([0.0, y1]);
    for &yc in knobs.iter().rev() {
        pts.extend([[0.0, yc + nw / 2.0], [kd, yc + hwk / 2.0], [kd, yc - hwk / 2.0], [0.0, yc - nw / 2.0]]);
    }
    let panel = Panel { lines: Some(lines), wrap: Some(Wrap { lp: pts2(&arc.pts), z0: 0.0, z1: h, along_x: false, seam: None }), ..new_panel("flexWall", l + kd, h, pts2(&pts)) };
    let tab_len: Vec<f64> = tabs.iter().map(|&[a, b]| b - a).collect();
    let info = info_json(&arc.pts, l, &tab_len, &slot_len);
    Some((panel, slots, info))
}

/// Knick an jeder Ecke einer geschlossenen Linie (Bogenmaß, Betrag)
fn turns(v: &[P]) -> Vec<f64> {
    let n = v.len();
    (0..n)
        .map(|i| {
            let (p, a, b) = (v[i], v[(i + n - 1) % n], v[(i + 1) % n]);
            let d = atan2(b[1] - p[1], b[0] - p[0]) - atan2(p[1] - a[1], p[0] - a[0]);
            atan2(sin(d), cos(d)).abs()
        })
        .collect()
}

/// Linie zu geraden Wandstücken vereinfachen. Jedes Stück bleibt mindestens minW breit (dort, wo die Wand steht)
fn wall_chords(lp: &[P], t: f64, min_w: f64) -> Vec<P> {
    let mut v = simplify_polygon(lp, mx(0.4, t * 0.2));
    let retreat = |turn: f64| (t / 2.0) * jsmath::tan(mn(turn, 2.6) / 2.0);
    while v.len() > 3 {
        let tr = turns(&v);
        let (mut worst, mut worst_w) = (usize::MAX, min_w);
        let n = v.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let w = dist(v[i], v[j]) - retreat(tr[i]) - retreat(tr[j]);
            if w < worst_w {
                worst_w = w;
                worst = i;
            }
        }
        if worst == usize::MAX {
            break;
        }
        // von den beiden Enden die flachere Ecke weglassen
        let j = (worst + 1) % n;
        let drop = if tr[worst] < tr[j] { worst } else { j };
        v.remove(drop);
    }
    v
}

/// Wand aus geraden Stücken: Zapfen unten (und oben), Enden so zurückgesetzt, dass sich die Stücke innen gerade berühren
fn segment_wall(v: &[P], hw: f64, t: f64, finger: f64, ring: bool) -> Option<(Vec<Panel>, Vec<Vec<P>>, Value)> {
    if v.len() < 3 {
        return None;
    }
    let tr = turns(v);
    let h = t + hw + if ring { t } else { 0.0 };
    let (mut panels, mut slots) = (Vec::new(), Vec::new());
    let (mut tab_len, mut slot_len) = (Vec::new(), Vec::new());
    let mut length = 0.0;
    let retreat = |turn: f64| (t / 2.0) * jsmath::tan(mn(turn, 2.6) / 2.0);
    let n = v.len();
    for i in 0..n {
        let (a, b, j) = (v[i], v[(i + 1) % n], (i + 1) % n);
        let l = dist(a, b);
        let (da, db) = (retreat(tr[i]), retreat(tr[j]));
        let w = l - da - db;
        if w < 2.0 * t {
            return None;
        }
        length += l;
        let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        let tabs = tabs_on(w, t, finger);
        if tabs.is_empty() {
            return None;
        }
        for &[s0, s1] in &tabs {
            let pa = [a[0] + ux * (da + s0), a[1] + uy * (da + s0)];
            let pb = [a[0] + ux * (da + s1), a[1] + uy * (da + s1)];
            slots.push(slot_rect(pa, pb, t, 0.0));
            tab_len.push(s1 - s0);
            slot_len.push(dist(pa, pb));
        }
        let (y0, y1) = (t, t + hw);
        let mut pts: Vec<P> = vec![[0.0, y0]];
        for &[s0, s1] in &tabs {
            pts.extend([[s0, y0], [s0, 0.0], [s1, 0.0], [s1, y0]]);
        }
        pts.extend([[w, y0], [w, y1]]);
        if ring {
            for &[s0, s1] in tabs.iter().rev() {
                pts.extend([[s1, y1], [s1, h], [s0, h], [s0, y1]]);
            }
        }
        pts.push([0.0, y1]);
        // Lage: x entlang der Sehne, Dicke quer zur Linie mittig darauf
        let (nx, ny) = (uy, -ux);
        let o = [a[0] + ux * da - nx * t / 2.0, a[1] + uy * da - ny * t / 2.0, 0.0];
        panels.push(Panel { at: Some(Place { o, u: [ux, uy, 0.0], v: [0.0, 0.0, 1.0], n: [nx, ny, 0.0] }), ..new_panel("hexWall", w, h, pts2(&pts)) });
    }
    let info = info_json(v, length, &tab_len, &slot_len);
    Some((panels, slots, info))
}

/// Berühren sich zwei Wand-Stellen (nicht direkte Nachbarn auf derselben Kontur)?
fn walls_too_close(rings: &[Vec<P>], t: f64) -> bool {
    let mut pts: Vec<(P, usize, f64)> = Vec::new();
    let mut lens: Vec<f64> = Vec::new();
    for (r, rg) in rings.iter().enumerate() {
        let a = Arc::new(rg.clone());
        let n = mn(400.0, mx(8.0, (a.l / 2.0).ceil()));
        lens.push(a.l);
        let mut i = 0.0;
        while i < n {
            pts.push((a.at((i * a.l) / n), r, (i * a.l) / n));
            i += 1.0;
        }
    }
    let (lim, near) = (t + 0.5, 4.0 * t + 3.0);
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let (a, b) = (pts[i], pts[j]);
            if (a.0[0] - b.0[0]).abs() > lim || (a.0[1] - b.0[1]).abs() > lim {
                continue;
            }
            if a.1 == b.1 {
                let d = (a.2 - b.2).abs();
                if mn(d, lens[a.1] - d) < near {
                    continue;
                }
            }
            if dist(a.0, b.0) < lim {
                return true;
            }
        }
    }
    false
}

/// Überkreuzt sich eine geschlossene Linie?
fn crosses(p: &[P]) -> bool {
    let o = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let n = p.len();
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (a, b, c, d) = (p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]);
            if o(c, d, a) * o(c, d, b) < 0.0 && o(a, b, c) * o(a, b, d) < 0.0 {
                return true;
            }
        }
    }
    false
}

fn in_plate(q: P, plate: &Poly) -> bool {
    point_in_poly(q[0], q[1], &ring_pts(&plate[0])) && !plate[1..].iter().any(|h| point_in_poly(q[0], q[1], &ring_pts(h)))
}

/// Teil einer Fläche als Platte: eigene Koordinaten ab (0, 0), Lage in der Kiste auf Höhe z; Schlitze, die hineinfallen, werden Löcher
fn plate_from(name: &str, p: &Poly, z: f64, slots: &[Vec<P>]) -> Panel {
    let o = ring_pts(&p[0]);
    let x0 = o.iter().fold(f64::INFINITY, |m, q| mn(m, q[0]));
    let y0 = o.iter().fold(f64::INFINITY, |m, q| mn(m, q[1]));
    let mv = |l: &[P]| -> Vec<Pt2> { l.iter().map(|q| Pt2 { x: q[0] - x0, y: q[1] - y0 }).collect() };
    let own: Vec<&Vec<P>> = slots
        .iter()
        .filter(|s| {
            let n = s.len() as f64;
            let c = [s.iter().fold(0.0, |a, q| a + q[0]) / n, s.iter().fold(0.0, |a, q| a + q[1]) / n];
            in_plate(c, p)
        })
        .collect();
    let mut holes: Vec<Vec<Pt2>> = p[1..].iter().map(|h| mv(&ring_pts(h))).collect();
    holes.extend(own.iter().map(|s| mv(s)));
    let w = o.iter().fold(f64::NEG_INFINITY, |m, q| mx(m, q[0])) - x0;
    let h = o.iter().fold(f64::NEG_INFINITY, |m, q| mx(m, q[1])) - y0;
    Panel { holes: Some(holes), at: Some(flat(x0, y0, z)), ..new_panel(name, w, h, mv(&o)) }
}

fn fail(error: &str, dropped: usize) -> Value {
    json!({ "panels": [], "walls": [], "error": error, "dropped": dropped, "W": 0, "D": 0, "H": 0, "longest": 0 })
}

/// Das Runden der Ecken macht Spitzen kürzer; die Form wird danach passend vergrößert und noch einmal gerechnet.
pub fn shape_box(o: &ShapeBoxOptions) -> Value {
    if o.area.is_empty() {
        return fail("fbx.err.noShape", 0);
    }
    let b = bounds(&o.area);
    let (want_w, want_d) = (b.x1 - b.x0, b.y1 - b.y0);
    if !(want_w > 1.0) || !(want_d > 1.0) || want_w > 5000.0 || want_d > 5000.0 || !(o.h > 0.0) || o.h > 5000.0 {
        return fail("fbx.err.tooSmall", 0);
    }
    // Fremde oder sehr verwinkelte Umrisse können die Flächen-Rechnung überfordern: dann eine Meldung statt eines Absturzes
    let go = || -> Result<Value, String> {
        let mut area = o.area.clone();
        let mut r = build_any(o)?;
        let mut i = 0;
        while i < 4 && r["error"] == "" {
            let kx = want_w / r["W"].as_f64().unwrap_or(f64::NAN);
            let ky = want_d / r["D"].as_f64().unwrap_or(f64::NAN);
            if (kx - 1.0).abs() < 0.003 && (ky - 1.0).abs() < 0.003 {
                break;
            }
            area = area.iter().map(|p| p.iter().map(|q| q.iter().map(|&[x, y]| [x * kx, y * ky]).collect()).collect()).collect();
            let next = build_any(&ShapeBoxOptions { area: area.clone(), ..o.clone() })?;
            if next["error"] != "" {
                break;
            }
            r = next;
            i += 1;
        }
        Ok(r)
    };
    go().unwrap_or_else(|_| fail("fbx.err.tight", 0))
}

fn build_any(o: &ShapeBoxOptions) -> Result<Value, String> {
    let first = build_box(o, 0.0)?;
    // Wandstücke: scharfe Ecken bleiben; nur wenn die Form zu schmal ist, schmale Spitzen (Stiel …) abrunden und nochmal
    if o.wall == "segments" && first["error"] == "fbx.err.narrow" {
        let again = build_box(o, mx(o.t, 0.5) + 1.0)?;
        if again["error"] == "" {
            return Ok(again);
        }
    }
    Ok(first)
}

fn build_box(o: &ShapeBoxOptions, soften: f64) -> Result<Value, String> {
    let t = mx(0.5, o.t);
    let rim = mx(1.0, o.rim);
    let big_h = o.h;
    let clear = 0.2;
    if o.area.is_empty() {
        return Ok(fail("fbx.err.noShape", 0));
    }
    let hw = big_h - 2.0 * t;
    let flex = o.wall == "flex";
    if if flex { big_h < 6.0 * mx(2.0, t) + 8.0 } else { hw < 2.0 * t + 2.0 } {
        return Ok(fail("fbx.err.height", 0));
    }
    if flex && o.tool > 0.0 {
        return Ok(fail("fbx.err.flexRouter", 0));
    }
    if o.tool > 0.67 * t {
        return Ok(fail("fbx.err.toolThick", 0));
    }

    let (main_poly, others) = largest(&o.area);
    let Some(main_poly) = main_poly else { return Ok(fail("fbx.err.tooSmall", 0)) };
    // Mittellinie der Wand: Form nach innen; bei Flex alle Knicke auf den Biegeradius runden (innen und außen)
    let clean: Poly = main_poly.iter().map(|r| ring_of(&simplify_polygon(&ring_pts(r), 0.03))).collect();
    let mut mid = offset_area(&vec![clean], -(rim + t / 2.0))?;
    let mut lost = 0;
    let r = if flex { mx(o.bend, t + 1.0) } else { soften };
    if r > 0.0 && !mid.is_empty() {
        let before = mid.clone();
        mid = offset_area(&offset_area(&mid, -r)?, r)?;
        // Fällt mehr weg als eine Spitze (ein Ärmel, ein Ohr …), lieber melden als heimlich eine andere Form schneiden
        if lost_depth(&before, &mid) > 2.5 * r {
            if flex {
                return Ok(fail("fbx.err.narrow", others));
            }
            lost = 1;
        }
        mid = offset_area(&offset_area(&mid, r)?, -r)?;
    }
    let (pick_poly, pick_others) = largest(&mid);
    let Some(mut pick_poly) = pick_poly else { return Ok(fail("fbx.err.tooSmall", others)) };
    if pick_others > 0 {
        return Ok(fail("fbx.err.narrow", others));
    }
    let mut rings: Vec<Vec<P>> = pick_poly.iter().map(|r| simplify_polygon(&ring_pts(r), 0.02)).collect();
    // Wandstücke: Platten und Öffnung richten sich nach den wirklichen Sehnen, nicht nach der Kurve
    if !flex && o.wall == "segments" {
        rings = rings.iter().map(|r| wall_chords(r, t, mx(3.0 * t, 8.0))).collect();
        if rings.iter().any(|r| r.len() < 3 || crosses(r)) {
            return Ok(fail("fbx.err.tight", others));
        }
        let geom: Multi = vec![rings.iter().map(|r| ring_of(r)).collect()];
        match polyclip::run(Op::Union, &[geom]) {
            Ok(u) => match u.into_iter().next() {
                Some(p) => pick_poly = p,
                None => return Ok(fail("fbx.err.tight", others)),
            },
            Err(_) => return Ok(fail("fbx.err.tight", others)),
        }
    }
    if walls_too_close(&rings, t) {
        return Ok(fail("fbx.err.narrow", others));
    }

    // Innenöffnung im Ring
    let ring_w = mx(3.0, t);
    let opening = offset_area(&vec![pick_poly.clone()], -(t / 2.0 + ring_w))?;
    if opening.is_empty() {
        return Ok(fail("fbx.err.narrow", others));
    }

    // Wände. Äußere Kontur gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn: so zeigt die Oberseite des Streifens immer nach außen
    let (mut walls, mut wall_panels, mut slots): (Vec<Value>, Vec<Panel>, Vec<Vec<P>>) = (Vec::new(), Vec::new(), Vec::new());
    for (i, rg) in rings.iter().enumerate() {
        let ccw = polygon_area(rg) > 0.0;
        let lp: Vec<P> = if ccw == (i == 0) { rg.clone() } else { rg.iter().rev().copied().collect() };
        if flex {
            let Some((panel, s, info)) = flex_wall(&lp, hw, t, o.finger, 1.0) else { return Ok(fail("fbx.err.tight", others)) };
            wall_panels.push(panel);
            slots.extend(s);
            walls.push(info);
        } else {
            let Some((panels, s, info)) = segment_wall(&lp, hw, t, o.finger, true) else { return Ok(fail("fbx.err.tight", others)) };
            wall_panels.extend(panels);
            slots.extend(s);
            walls.push(info);
        }
    }

    // Platten: Wandlinie nach außen. Alle Schlitze müssen im Boden liegen
    let Some(plate) = largest(&offset_area(&vec![pick_poly.clone()], t / 2.0 + rim)?).0 else { return Ok(fail("fbx.err.tooSmall", others)) };
    for s in &slots {
        if s.iter().any(|&q| !in_plate(q, &plate)) {
            return Ok(fail("fbx.err.tight", others));
        }
    }

    let mut panels: Vec<Panel> = vec![plate_from("bottom", &plate, 0.0, &slots)];
    let ring_area = polyclip::run(Op::Difference, &[vec![plate.clone()], opening.clone()])?;
    for piece in &ring_area {
        panels.push(plate_from("flexRing", piece, big_h - t, &slots));
    }
    panels.extend(wall_panels);
    if o.lid {
        panels.push(plate_from("lidOuter", &plate, big_h, &[]));
        for piece in &offset_area(&opening, -clear)? {
            panels.push(plate_from("lidInner", piece, big_h - t, &[]));
        }
    }

    let done = finish_panels(panels, o.kerf, if flex { 0.0 } else { o.tool });
    let b = bounds(&vec![plate]);
    let longest = done.iter().fold(f64::NEG_INFINITY, |m, p| mx(m, mx(p.w, p.h)));
    Ok(json!({ "panels": done, "walls": walls, "error": "", "dropped": others + lost, "W": b.x1 - b.x0, "D": b.y1 - b.y0,
        "H": big_h + if o.lid { t } else { 0.0 }, "longest": longest }))
}

// ---------- Vergleich ----------

/// Fläche einer Platte (Umriss minus Löcher), Punkte als {x, y}
fn panel_area(p: &Value) -> f64 {
    let area = |v: &Value| -> f64 {
        let pts: Vec<P> = v.as_array().map(|a| a.iter().map(|q| [q["x"].as_f64().unwrap_or(0.0), q["y"].as_f64().unwrap_or(0.0)]).collect()).unwrap_or_default();
        polygon_area(&pts).abs()
    };
    area(&p["pts"]) - p["holes"].as_array().map(|h| h.iter().map(area).sum::<f64>()).unwrap_or(0.0)
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// Gleich? Erst Punkt für Punkt. Sonst locker: Der Versatz rundet Ecken mit Sinus und Kosinus, deren letzte Stelle im
/// Fenster (Safari/Chrome) anders sein kann; das Vereinfachen der Wandlinie wählt dann an einzelnen Stellen andere Punkte
/// und ein Zapfen wird etwas kürzer. Dann müssen Meldung, Platten (Namen, Zahl der Löcher), Wände (Zahl der Zapfen),
/// Maße auf 0,3 mm und die Fläche jeder Platte auf 1 % stimmen. None = gleich.
pub fn compare(got: &Value, want: &Value) -> Option<String> {
    exact_diff(got, want, "")?;
    for k in ["error", "dropped"] {
        if got[k] != want[k] {
            return Some(format!(".{k}: {} vs {}", got[k], want[k]));
        }
    }
    for (k, tol) in [("W", 0.3), ("D", 0.3), ("H", 0.3), ("longest", 0.5)] {
        if !((num(&got[k]) - num(&want[k])).abs() <= tol) {
            return Some(format!(".{k}: {} vs {}", got[k], want[k]));
        }
    }
    let empty = vec![];
    let (gp, wp) = (got["panels"].as_array().unwrap_or(&empty), want["panels"].as_array().unwrap_or(&empty));
    if gp.len() != wp.len() {
        return Some(format!(".panels: {} vs {} entries", gp.len(), wp.len()));
    }
    for (i, (a, b)) in gp.iter().zip(wp).enumerate() {
        if a["name"] != b["name"] {
            return Some(format!(".panels[{i}].name: {} vs {}", a["name"], b["name"]));
        }
        for k in ["w", "h"] {
            if !((num(&a[k]) - num(&b[k])).abs() <= 0.3) {
                return Some(format!(".panels[{i}].{k}: {} vs {}", a[k], b[k]));
            }
        }
        let holes = |p: &Value| p["holes"].as_array().map(|h| h.len()).unwrap_or(0);
        if holes(a) != holes(b) {
            return Some(format!(".panels[{i}].holes: {} vs {} entries", holes(a), holes(b)));
        }
        let (fa, fb) = (panel_area(a), panel_area(b));
        if !((fa - fb).abs() <= mx(2.0, fb.abs() * 0.01)) {
            return Some(format!(".panels[{i}] area: {fa} vs {fb}"));
        }
    }
    let (gw, ww) = (got["walls"].as_array().unwrap_or(&empty), want["walls"].as_array().unwrap_or(&empty));
    if gw.len() != ww.len() {
        return Some(format!(".walls: {} vs {} entries", gw.len(), ww.len()));
    }
    for (i, (a, b)) in gw.iter().zip(ww).enumerate() {
        if a["tabs"] != b["tabs"] || !((num(&a["length"]) - num(&b["length"])).abs() <= 0.5) {
            return Some(format!(".walls[{i}]: {} tabs, {} long vs {} tabs, {} long", a["tabs"], a["length"], b["tabs"], b["length"]));
        }
    }
    None
}

/// Rust rechnet selbst und vergleicht mit dem Ergebnis des Fensters (null = gleich, sonst die erste Stelle)
pub fn check(job: &Job, want: &Value) -> Value {
    match compare(&shape_box(&job.o), want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    /// Kisten, die nur locker gleich sind (siehe compare)
    const LOOSE: [&str; 1] = ["pumpkin flex big bend"];

    #[test]
    fn same_shape_boxes_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("shapebox-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let outlines = all["outlines"].as_array().unwrap();
        for c in outlines {
            let got = shape_outline(c["kind"].as_str().unwrap(), c["points"].as_f64().unwrap()).map(|m| json!(m)).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "outline {}", c["kind"]);
        }
        let boxes = all["boxes"].as_array().unwrap();
        assert!(boxes.len() >= 20);
        let mut exact = 0;
        for c in boxes {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            if let Some(kind) = c["kind"].as_str() {
                let raw = shape_outline(kind, c["points"].as_f64().unwrap()).unwrap();
                let area = sized_area(&raw, c["w"].as_f64().unwrap(), c["d"].as_f64().unwrap());
                assert_eq!(exact_diff(&json!(area), &c["job"]["o"]["area"], ""), None, "sized area {}", c["name"]);
            }
            let got = shape_box(&job.o);
            // Punkt für Punkt – außer bei Kisten, deren Wandlinie durch die letzte Stelle von Sinus/Kosinus anders
            // vereinfacht wird (gemessen; node und libm rechnen auf jedem Rechner gleich, die Liste bleibt also stabil).
            // Sonst verdeckte der lockere Vergleich echte Fehler (eine fehlende Verschlussnase ändert die Fläche kaum).
            if LOOSE.contains(&c["name"].as_str().unwrap_or("")) {
                assert_eq!(compare(&got, &c["want"]), None, "{}", c["name"]);
                assert!(exact_diff(&got, &c["want"], "").is_some(), "{} is point for point now – take it off LOOSE", c["name"]);
            } else {
                assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
                exact += 1;
            }
            // das Fenster übernimmt das Ergebnis aus Rust: dieselben Felder wie im Fenster
            assert_eq!(crate::ornament::same_keys(&got, &c["want"], ""), None, "{}: fields", c["name"]);
        }
        println!("{} outlines and {} shape boxes the same as shapeBox.ts ({exact} point for point)", outlines.len(), boxes.len());
    }

    #[test]
    fn packed_outline_stays_small() {
        let heart = sized_area(&shape_outline("heart", 5.0).unwrap(), 120.0, 0.0);
        let n: usize = heart.iter().flat_map(|p| p.iter().map(|r| r.len())).sum();
        let packed = pack_area(&heart, 700.0);
        let m: usize = packed.iter().map(|r| r.len()).sum();
        assert!(m <= n && m >= 3, "{m} of {n}");
        assert!(packed.iter().flatten().all(|q| (q[0] * 100.0 - (q[0] * 100.0).round()).abs() < 1e-6));
        // kleine Umrisse bleiben ganz (nur ohne Schlusspunkt, gerundet)
        let sq: Multi = vec![vec![vec![[0.0, 0.0], [10.004, 0.0], [10.004, 5.0], [0.0, 5.0], [0.0, 0.0]]]];
        assert_eq!(pack_area(&sq, 700.0), vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]]]);
        assert!(pack_area(&vec![], 700.0).is_empty());
    }
}
