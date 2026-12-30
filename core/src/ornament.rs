//! ANHÄNGER-GENERATOR – Zwilling von `src/ornament.ts`: Formen (Kugel, Stern, Tanne, Glocke, Herz, Schneeflocke,
//! Schild, Jahreszeiten-Formen, eigene Form), Aufsätze, Loch oder Ring, Textfeld (fest oder gesucht), Zierlinie,
//! ausgeschnittene Motive, der Name (gravieren, ausschneiden, im Band, als Linie, als eigenes Teil) und zwei Schichten
//! (Rahmen mit Landschaft vor einer Grundplatte, oder nur der Rahmen).
//!
//! Die Schrift kommt fertig als Fläche bzw. Linien aus dem Fenster (wie im TypeScript). Nur Vergleich beim Einfügen
//! (ornamentGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat. Fälle: `tests/fixtures/ornament-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::landscape::{scene, SceneOptions};
use crate::nameconnect::{bounds, clip_lines, grow, in_region, outline_lines, union, union_many, Bounds, ScoreLine, XY};
use crate::polyclip::{self, v8_sort, Multi, Op};
use crate::seasonshapes::{season_motif, season_outline, season_topper};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// Umrisse aus contours.rs, Namen in den Texten `form.*`
pub const FORM_SHAPES: [&str; 22] = [
    "clover", "drop", "cloud", "apple", "shield", "house", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
    "whale",
];
const SEASON_SHAPES: [&str; 12] = ["egg", "bunny", "pumpkin", "ghost", "bat", "flower", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom"];
const SEASON_MOTIFS: [&str; 7] = ["eggs", "flowers", "bats", "pumpkins", "leaves", "suns", "butterflies"];
const SEASON_TOPPERS: [&str; 5] = ["bunny", "witch", "cat", "leaves", "flower"];
const MIXED: [&str; 4] = ["stars", "flakes", "trees", "hearts"];

fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OrnamentOptions {
    pub shape: String,
    pub size: f64,
    pub points: f64,
    pub hanger: String,
    pub hole_d: f64,
    pub inner: String,
    pub text_size: f64,
    pub border: bool,
    pub deco: String,
    pub vertical: Option<bool>,
    pub layers: Option<f64>,
    pub topper: Option<String>,
    pub scene: Option<String>,
    pub seed: Option<f64>,
    pub text_lines: Option<f64>,
    pub custom_area: Option<Multi>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct OrnamentText {
    pub area: Multi,
    pub lines: Vec<ScoreLine>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: OrnamentOptions,
    pub text: OrnamentText,
}

type Bx = Bounds;

fn bx(x0: f64, y0: f64, x1: f64, y1: f64) -> Bx {
    Bounds { x0, y0, x1, y1 }
}

// ---------- kleine Helfer ----------

fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn circle(cx: f64, cy: f64, r: f64, n: usize) -> Vec<XY> {
    (0..n).map(|i| [cx + r * cos((i as f64 / n as f64) * PI * 2.0), cy + r * sin((i as f64 / n as f64) * PI * 2.0)]).collect()
}

fn disk(cx: f64, cy: f64, r: f64) -> Multi {
    poly(&circle(cx, cy, r, 72))
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}

fn map_area(m: &Multi, f: &dyn Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| f(q)).collect()).collect()).collect()
}

fn mirror(right: &[XY]) -> Vec<XY> {
    let mut out = right.to_vec();
    if right.len() > 2 {
        out.extend(right[1..right.len() - 1].iter().rev().map(|&[x, y]| [-x, y]));
    }
    out
}

/// geschlossene Kontur weich machen (Catmull-Rom)
fn smooth(p: &[XY], n: usize) -> Vec<XY> {
    let len = p.len();
    let mut out = Vec::new();
    for i in 0..len {
        let (p0, p1, p2, p3) = (p[(i + len - 1) % len], p[i], p[(i + 1) % len], p[(i + 2) % len]);
        for s in 0..n {
            let t = s as f64 / n as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let f = |a: f64, b: f64, c: f64, d: f64| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            out.push([f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]);
        }
    }
    out
}

/// Streifen mit runden Enden von a nach b, Breite w
pub(crate) fn capsule(a: XY, b: XY, w: f64) -> Multi {
    let dir = jsmath::atan2(b[1] - a[1], b[0] - a[0]);
    let r = w / 2.0;
    let n = 12;
    let half = |c: XY, from: f64| -> Vec<XY> {
        (0..=n)
            .map(|i| {
                let t = from + (i as f64 / n as f64) * PI;
                [c[0] + r * cos(t), c[1] + r * sin(t)]
            })
            .collect()
    };
    let mut pts = half(b, dir - PI / 2.0);
    pts.extend(half(a, dir + PI / 2.0));
    poly(&pts)
}

fn star_pts(cx: f64, cy: f64, n: usize, ro: f64, ri: f64) -> Vec<XY> {
    (0..2 * n)
        .map(|i| {
            let a = PI / 2.0 + (i as f64 * PI) / n as f64;
            let r = if i % 2 == 1 { ri } else { ro };
            [cx + r * cos(a), cy + r * sin(a)]
        })
        .collect()
}

/// Form in Einheiten mit Textfeld (None: wird gesucht)
fn raw_shape(o: &OrnamentOptions) -> Result<(Multi, Option<Bx>), String> {
    if let Some(c) = &o.custom_area {
        if !c.is_empty() {
            return Ok((c.clone(), None));
        }
    }
    if SEASON_SHAPES.contains(&o.shape.as_str()) {
        return Ok((season_outline(&o.shape).unwrap(), None));
    }
    if FORM_SHAPES.contains(&o.shape.as_str()) {
        return Ok((poly(&crate::contours::contour(&o.shape, 100.0).unwrap_or_default()), None));
    }
    Ok(match o.shape.as_str() {
        "star" => {
            let p = if o.points == 0.0 || o.points.is_nan() { 5.0 } else { o.points };
            let n = js_round(mx(5.0, mn(12.0, p)));
            let ri = mn(0.7, 0.48 + 0.03 * (n - 5.0));
            let rin = ri * cos(PI / n);
            let b = if n == 5.0 { bx(-0.6, 0.02, 0.6, 0.25) } else { bx(-0.85 * rin, -0.32 * rin, 0.85 * rin, 0.32 * rin) };
            (poly(&star_pts(0.0, 0.0, n as usize, 1.0, ri)), Some(b))
        }
        "tree" => {
            let right = [[0.0, 0.0], [0.08, 0.0], [0.08, 0.1], [0.45, 0.1], [0.22, 0.36], [0.36, 0.36], [0.15, 0.6], [0.27, 0.6], [0.0, 0.92]];
            (poly(&mirror(&right)), Some(bx(-0.23, 0.13, 0.23, 0.29)))
        }
        "bell" => {
            let right = [
                [0.0, 0.0],
                [0.07, 0.015],
                [0.11, 0.06],
                [0.3, 0.06],
                [0.5, 0.065],
                [0.5, 0.11],
                [0.43, 0.17],
                [0.37, 0.28],
                [0.32, 0.42],
                [0.28, 0.58],
                [0.24, 0.71],
                [0.19, 0.8],
                [0.11, 0.86],
                [0.06, 0.88],
                [0.06, 0.93],
                [0.03, 0.96],
                [0.0, 0.965],
            ];
            (poly(&smooth(&mirror(&right), 6)), Some(bx(-0.27, 0.15, 0.27, 0.4)))
        }
        "heart" => {
            let pts: Vec<XY> = (0..144)
                .map(|i| {
                    let a = (i as f64 / 144.0) * PI * 2.0;
                    let s = sin(a);
                    [16.0 * s * s * s, 13.0 * cos(a) - 5.0 * cos(2.0 * a) - 2.0 * cos(3.0 * a) - cos(4.0 * a)]
                })
                .collect();
            (poly(&pts), Some(bx(-9.0, -5.0, 9.0, 3.0)))
        }
        "snowflake" => {
            let hex: Vec<XY> = (0..6).map(|i| [0.5 * cos(PI / 2.0 + (i as f64 * PI) / 3.0), 0.5 * sin(PI / 2.0 + (i as f64 * PI) / 3.0)]).collect();
            let mut parts = vec![poly(&hex)];
            let w = 0.13;
            for i in 0..6 {
                let a = PI / 2.0 + (i as f64 * PI) / 3.0;
                let at = |r: f64| -> XY { [r * cos(a), r * sin(a)] };
                parts.push(capsule([0.0, 0.0], at(0.93), w));
                for (r, len) in [(0.6, 0.27), (0.8, 0.14)] {
                    for side in [-1.0, 1.0] {
                        let b = a + side * (PI / 3.6);
                        let p = at(r);
                        parts.push(capsule(p, [p[0] + len * cos(b), p[1] + len * sin(b)], w * 0.85));
                    }
                }
            }
            (union_many(&parts), Some(bx(-0.36, -0.16, 0.36, 0.16)))
        }
        "arch" => {
            let mut pts: Vec<XY> = vec![[-0.36, 0.0], [0.36, 0.0]];
            for i in 0..=36 {
                let a = (i as f64 / 36.0) * PI;
                pts.push([0.36 * cos(a), 0.64 + 0.36 * sin(a)]);
            }
            (poly(&pts), Some(bx(-0.29, 0.07, 0.29, 0.66)))
        }
        _ => {
            let (cap_w, cap_h) = (0.42, 0.24);
            let cap = [[-cap_w / 2.0, 1.0 - cap_h * 0.4], [cap_w / 2.0, 1.0 - cap_h * 0.4], [cap_w / 2.0, 1.0 + cap_h * 0.6], [-cap_w / 2.0, 1.0 + cap_h * 0.6]];
            (union(&[disk(0.0, 0.0, 1.0), poly(&cap)])?, Some(bx(-0.75, -0.33, 0.75, 0.33)))
        }
    })
}

/// liegt ein Kreis ganz in der Fläche?
fn disk_fits(m: &Multi, cx: f64, cy: f64, r: f64) -> bool {
    if !in_region(m, cx, cy) {
        return false;
    }
    circle(cx, cy, r, 32).iter().all(|&[x, y]| in_region(m, x, y))
}

/// höchster Materialpunkt auf der Mittellinie
fn top_at_center(m: &Multi) -> f64 {
    let b = bounds(m);
    let mut best = b.y0;
    for p in m {
        for r in p {
            let n = r.len();
            let mut j = n.wrapping_sub(1);
            for i in 0..n {
                let ([ax, ay], [bx2, by]) = (r[j], r[i]);
                if (ax > 0.0) != (bx2 > 0.0) {
                    best = mx(best, ay + ((0.0 - ax) * (by - ay)) / (bx2 - ax));
                }
                j = i;
            }
        }
    }
    best
}

fn topper_area(kind: &str, top: f64, s: f64) -> Result<Multi, String> {
    if SEASON_TOPPERS.contains(&kind) {
        return Ok(season_topper(kind, top, s)?.unwrap_or_default());
    }
    let p = |x: f64, y: f64| -> XY { [x * s, top + y * s] };
    let ell = |cx: f64, cy: f64, rx: f64, ry: f64, rot: f64| -> Vec<XY> {
        (0..40)
            .map(|i| {
                let a = (i as f64 / 40.0) * PI * 2.0;
                let (x, y, c, s2) = (rx * cos(a), ry * sin(a), cos(rot), sin(rot));
                [cx + x * c - y * s2, cy + x * s2 + y * c]
            })
            .collect()
    };
    match kind {
        "antlers" => {
            let mut parts: Vec<Multi> = Vec::new();
            let w = s * 0.045;
            for sd in [-1.0, 1.0] {
                let q = |x: f64, y: f64| p(sd * x, y);
                let beam = [q(0.03, -0.1), q(0.1, -0.01), q(0.17, 0.08), q(0.28, 0.19), q(0.38, 0.35)];
                for i in 1..beam.len() {
                    parts.push(capsule(beam[i - 1], beam[i], w));
                }
                parts.push(capsule(q(0.17, 0.08), q(0.11, 0.25), w * 0.85));
                parts.push(capsule(q(0.28, 0.19), q(0.24, 0.34), w * 0.8));
                parts.push(capsule(q(0.28, 0.19), q(0.43, 0.22), w * 0.75));
            }
            Ok(union_many(&parts))
        }
        "bow" => {
            let mut parts: Vec<Multi> = Vec::new();
            for sd in [-1.0, 1.0] {
                parts.push(diff(
                    poly(&ell(sd * 0.17 * s, top + 0.07 * s, 0.17 * s, 0.08 * s, sd * 0.3)),
                    &poly(&ell(sd * 0.17 * s, top + 0.07 * s, 0.1 * s, 0.042 * s, sd * 0.3)),
                )?);
            }
            for sd in [-1.0, 1.0] {
                parts.push(poly(&[p(sd * 0.02, 0.04), p(sd * 0.07, 0.04), p(sd * 0.16, -0.12), p(sd * 0.1, -0.13)]));
            }
            parts.push(poly(&ell(0.0, top + 0.05 * s, 0.055 * s, 0.06 * s, 0.0)));
            Ok(union_many(&parts))
        }
        "cap" => {
            let cap = round_rect(-0.17 * s, top - 0.03 * s, 0.17 * s, top + 0.1 * s, 0.03 * s);
            let dots: Vec<Multi> = [-0.09, 0.0, 0.09].iter().map(|&x| disk(x * s, top + 0.035 * s, 0.018 * s)).collect();
            diff(cap, &union(&dots)?)
        }
        _ => Ok(Vec::new()),
    }
}

/// größtes Rechteck (Breite : Höhe = aspect) auf der Mittellinie, das ganz in der Form liegt
fn auto_box(body: &Multi, aspect: f64) -> Bx {
    let b = bounds(body);
    let h_all = b.y1 - b.y0;
    let fits = |cy: f64, h: f64| {
        let w = h * aspect;
        for i in 0..=24 {
            let fx = -w + (2.0 * w * i as f64) / 24.0;
            let fy = cy - h + (2.0 * h * i as f64) / 24.0;
            if !in_region(body, fx, cy - h) || !in_region(body, fx, cy + h) || !in_region(body, -w, fy) || !in_region(body, w, fy) {
                return false;
            }
        }
        in_region(body, 0.0, cy)
    };
    let (mut best_cy, mut best_h) = ((b.y0 + b.y1) / 2.0, 0.0);
    for k in 1..24 {
        let cy = b.y0 + (h_all * k as f64) / 24.0;
        if !in_region(body, 0.0, cy) {
            continue;
        }
        let (mut lo, mut hi) = (0.0, h_all / 2.0);
        for _ in 0..22 {
            let m = (lo + hi) / 2.0;
            if fits(cy, m) {
                lo = m;
            } else {
                hi = m;
            }
        }
        if lo > best_h {
            best_cy = cy;
            best_h = lo;
        }
    }
    let h = best_h * 0.92;
    let w = h * aspect;
    bx(-w, best_cy - h, w, best_cy + h)
}

pub(crate) fn hole_margin(r: f64) -> f64 {
    mx(1.5, r * 0.8)
}

pub(crate) struct Body {
    pub(crate) body: Multi,
    pub(crate) hole: Multi,
    pub(crate) text_box: Bx,
    pub(crate) hole_at: Option<XY>,
    pub(crate) hole_r: f64,
}

pub(crate) fn ornament_body(o: &OrnamentOptions) -> Result<Body, String> {
    let (raw, raw_box) = raw_shape(o)?;
    let b = bounds(&raw);
    let k = mx(10.0, o.size) / (b.y1 - b.y0);
    let cx = (b.x0 + b.x1) / 2.0;
    let tf = |[x, y]: XY| -> XY { [(x - cx) * k, (y - b.y0) * k] };
    let mut body = map_area(&raw, &tf);
    if let Some(t) = &o.topper {
        if !t.is_empty() && t != "none" {
            let ta = topper_area(t, top_at_center(&body), mx(10.0, o.size))?;
            body = union_many(&[body, ta]);
        }
    }
    let mut tb = match raw_box {
        Some(r) => bx((r.x0 - cx) * k, (r.y0 - b.y0) * k, (r.x1 - cx) * k, (r.y1 - b.y0) * k),
        None => auto_box(&map_area(&raw, &tf), 2.6),
    };
    let mut hole: Multi = Vec::new();
    let mut hole_at: Option<XY> = None;
    let mut hole_r = 0.0;
    let r_in = mx(0.5, o.hole_d / 2.0);
    if o.hanger == "hole" {
        let top = top_at_center(&body);
        let mut r = r_in;
        while r >= 0.5 && hole_at.is_none() {
            let m = hole_margin(r);
            let mut y = top - r - m;
            while y > tb.y1 + r + 0.5 {
                if disk_fits(&body, 0.0, y, r + m) {
                    hole_at = Some([0.0, y]);
                    hole_r = r;
                    break;
                }
                y -= 0.2;
            }
            r *= 0.8;
        }
        if let Some(at) = hole_at {
            hole = disk(at[0], at[1], hole_r);
        }
    }
    if o.hanger == "ring" || (o.hanger == "hole" && hole_at.is_none()) {
        let r_out = r_in + mx(1.5, o.size * 0.03);
        let top = top_at_center(&body);
        let cy = top + r_out * 0.25;
        body = union(&[body, disk(0.0, cy, r_out)])?;
        hole = disk(0.0, cy, r_in);
        hole_at = Some([0.0, cy]);
        hole_r = r_in;
    }
    if let Some(at) = hole_at {
        if at[1] - hole_r - hole_margin(hole_r) < tb.y1 {
            tb.y1 = mx(tb.y0 + 1.0, at[1] - hole_r - hole_margin(hole_r));
        }
    }
    Ok(Body { body, hole, text_box: tb, hole_at, hole_r })
}

fn border_inset(o: &OrnamentOptions) -> f64 {
    mx(1.5, o.size * 0.035)
}

pub(crate) fn fit_text(text: &OrnamentText, b: Bx, pct: f64) -> OrnamentText {
    let mut lb = bounds(&text.area);
    for l in &text.lines {
        for &[x, y] in &l.pts {
            lb.x0 = mn(lb.x0, x);
            lb.x1 = mx(lb.x1, x);
            lb.y0 = mn(lb.y0, y);
            lb.y1 = mx(lb.y1, y);
        }
    }
    let (lw, lh) = (lb.x1 - lb.x0, lb.y1 - lb.y0);
    if !(lw > 0.0) || !(lh > 0.0) {
        return OrnamentText::default();
    }
    let k = mn((b.x1 - b.x0) / lw, (b.y1 - b.y0) / lh) * mx(0.2, mn(1.0, pct / 100.0));
    let (mxx, my, lx, ly) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0, (lb.x0 + lb.x1) / 2.0, (lb.y0 + lb.y1) / 2.0);
    let f = |[x, y]: XY| -> XY { [mxx + (x - lx) * k, my + (y - ly) * k] };
    OrnamentText { area: map_area(&text.area, &f), lines: text.lines.iter().map(|l| ScoreLine { closed: l.closed, pts: l.pts.iter().map(|&p| f(p)).collect() }).collect() }
}

/// nur Außenkonturen
fn solid(m: &Multi) -> Result<Multi, String> {
    let list: Vec<Multi> = m.iter().filter_map(|p| p.first().map(|r| vec![vec![r.clone()]])).collect();
    union(&list)
}

fn count_pieces(m: &Multi) -> usize {
    m.iter().filter(|p| p.first().is_some_and(|r| r.len() >= 3)).count()
}

fn ring_area(r: &[XY]) -> f64 {
    let mut a = 0.0;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
        j = i;
    }
    (a / 2.0).abs()
}

fn ring0_area(p: &[Vec<XY>]) -> f64 {
    p.first().map_or(f64::NAN, |r| ring_area(r))
}

/// cut.reduce: größtes Teil (nach dem Außenring)
pub(crate) fn biggest(cut: &Multi) -> Multi {
    let mut a = &cut[0];
    for p in &cut[1..] {
        if ring0_area(p) > ring0_area(a) {
            a = p;
        }
    }
    vec![a.clone()]
}

pub(crate) fn round_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Multi {
    let r = mx(0.0, mn(mn(r, (x1 - x0) / 2.0), (y1 - y0) / 2.0));
    let mut pts: Vec<XY> = Vec::new();
    for (cx, cy, a0) in [(x1 - r, y0 + r, -90.0), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
        for k in 0..=6 {
            let a = ((a0 + k as f64 * 15.0) * PI) / 180.0;
            pts.push([cx + r * cos(a), cy + r * sin(a)]);
        }
    }
    poly(&pts)
}

fn num_sort(v: &mut [f64]) {
    v8_sort(v, |a, b| {
        let d = a - b;
        if d < 0.0 {
            -1
        } else if d > 0.0 {
            1
        } else {
            0
        }
    });
}

fn min_y(r: Option<&Vec<XY>>) -> f64 {
    r.map_or(f64::INFINITY, |r| r.iter().fold(f64::INFINITY, |a, q| mn(a, q[1])))
}

/// Grundlinie: Median der Unterkanten der Teile
fn baseline_of(m: &Multi) -> f64 {
    let mut ys: Vec<f64> = m.iter().map(|p| min_y(p.first())).filter(|v| v.is_finite()).collect();
    num_sort(&mut ys);
    if ys.is_empty() {
        0.0
    } else {
        ys[ys.len() / 2]
    }
}

/// Grundlinien je Textzeile
pub(crate) fn line_baselines(m: &Multi, count: f64) -> Vec<f64> {
    struct It {
        c: f64,
        h: f64,
        mins: Vec<f64>,
    }
    let mut items: Vec<It> = m
        .iter()
        .filter(|p| p.first().is_some_and(|r| !r.is_empty()))
        .map(|p| {
            let b = bounds(&vec![p.clone()]);
            let r = &p[0];
            let n = r.len();
            let mut mins = Vec::new();
            for i in 0..n {
                let (y, yp, yn) = (r[i][1], r[(i + n - 1) % n][1], r[(i + 1) % n][1]);
                if y <= yp && y < yn {
                    mins.push(y);
                }
            }
            It { c: (b.y0 + b.y1) / 2.0, h: b.y1 - b.y0, mins: if mins.is_empty() { vec![b.y0] } else { mins } }
        })
        .collect();
    let mut idx: Vec<usize> = (0..items.len()).collect();
    v8_sort(&mut idx, |a, b| {
        let d = items[b].c - items[a].c;
        if d < 0.0 {
            -1
        } else if d > 0.0 {
            1
        } else {
            0
        }
    });
    let mut sorted: Vec<It> = Vec::new();
    for i in idx {
        sorted.push(It { c: items[i].c, h: items[i].h, mins: std::mem::take(&mut items[i].mins) });
    }
    let items = sorted;
    if items.is_empty() {
        return Vec::new();
    }
    let mut hs: Vec<f64> = items.iter().map(|i| i.h).collect();
    num_sort(&mut hs);
    let typical = hs[hs.len() / 2];
    let cuts: Vec<usize> = if count > 1.0 {
        let mut gaps: Vec<(usize, f64)> = (1..items.len()).map(|i| (i, items[i - 1].c - items[i].c)).collect();
        v8_sort(&mut gaps, |a, b| {
            let d = b.1 - a.1;
            if d < 0.0 {
                -1
            } else if d > 0.0 {
                1
            } else {
                0
            }
        });
        gaps.iter().take((count - 1.0) as usize).map(|g| g.0).collect()
    } else {
        (1..items.len()).filter(|&i| items[i - 1].c - items[i].c > typical * 0.4).collect()
    };
    let mut lines: Vec<Vec<f64>> = vec![items[0].mins.clone()];
    for (i, it) in items.iter().enumerate().skip(1) {
        if cuts.contains(&i) {
            lines.push(Vec::new());
        }
        lines.last_mut().unwrap().extend_from_slice(&it.mins);
    }
    lines
        .into_iter()
        .map(|mut l| {
            num_sort(&mut l);
            l.get(l.len() / 2).copied().unwrap_or(f64::NAN)
        })
        .collect()
}

/// kleines Motiv zum Ausschneiden, Mitte (cx, cy), passt in einen Kreis mit Ø s
pub(crate) fn motif(kind: &str, cx: f64, cy: f64, s: f64) -> Multi {
    if SEASON_MOTIFS.contains(&kind) {
        let m: Multi = season_motif(kind).unwrap().iter().map(|p| vec![p[0].clone()]).collect();
        return map_area(&m, &|[x, y]| [cx + x * s, cy + y * s]);
    }
    let at = |pts: &[XY]| poly(&pts.iter().map(|&[x, y]| [cx + x * s, cy + y * s]).collect::<Vec<_>>());
    match kind {
        "stars" => at(&star_pts(0.0, 0.03, 5, 0.5, 0.21)),
        "flakes" => at(&star_pts(0.0, 0.0, 6, 0.5, 0.15)),
        "trees" => {
            let right = [[0.1, -0.47], [0.1, -0.3], [0.38, -0.3], [0.17, -0.06], [0.29, -0.06], [0.12, 0.2], [0.2, 0.2], [0.0, 0.5]];
            let mut pts = right.to_vec();
            pts.extend(right[..right.len() - 1].iter().rev().map(|&[x, y]| [-x, y]));
            at(&pts)
        }
        "hearts" => at(&(0..48)
            .map(|i| {
                let a = (i as f64 / 48.0) * PI * 2.0;
                let q = sin(a);
                [(16.0 * q * q * q) / 32.0, (13.0 * cos(a) - 5.0 * cos(2.0 * a) - 2.0 * cos(3.0 * a) - cos(4.0 * a) + 2.5) / 32.0]
            })
            .collect::<Vec<_>>()),
        _ => at(&circle(0.0, 0.0, 0.32, 32)),
    }
}

fn deco_size(o: &OrnamentOptions) -> (f64, f64) {
    (mx(4.0, o.size * 0.11), mx(1.5, o.size * 0.025))
}

/// Motive im freien Platz verteilen (versetztes Raster, spiegelgleich)
pub(crate) fn decorate(o: &OrnamentOptions, shape: &Multi, keep: Option<Bx>, edge: f64, hole: Option<(XY, f64)>) -> Vec<Multi> {
    if o.deco == "none" {
        return Vec::new();
    }
    let (s, web) = deco_size(o);
    let step = s + web;
    let dy = step * 0.87;
    let b = bounds(shape);
    let cy0 = match keep {
        Some(k) => (k.y0 + k.y1) / 2.0,
        None => (b.y0 + b.y1) / 2.0,
    };
    let mut out = Vec::new();
    let mut j = ((b.y0 - cy0) / dy).floor();
    while cy0 + j * dy <= b.y1 {
        let y = cy0 + j * dy;
        let off = if j.abs() % 2.0 != 0.0 && !j.is_nan() { 0.5 } else { 0.0 };
        let mut k = (b.x0 / step).floor() - 1.0;
        while k * step <= b.x1 + step {
            let x = (k + off) * step;
            k += 1.0;
            if let Some(kp) = keep {
                if x + s / 2.0 + web > kp.x0 && x - s / 2.0 - web < kp.x1 && y + s / 2.0 + web > kp.y0 && y - s / 2.0 - web < kp.y1 {
                    continue;
                }
            }
            if let Some((at, r)) = hole {
                if hypot2(x - at[0], y - at[1]) < r + s / 2.0 + web {
                    continue;
                }
            }
            if !disk_fits(shape, x, y, s / 2.0 + edge) {
                continue;
            }
            let kind = if o.deco == "mixed" {
                let i = j.abs() + js_round(x / step * 2.0).abs();
                let m = i % MIXED.len() as f64;
                if m.is_nan() {
                    "dots"
                } else {
                    MIXED[m as usize]
                }
            } else {
                o.deco.as_str()
            };
            out.push(motif(kind, x, y, s));
        }
        j += 1.0;
    }
    out
}

fn result_json(cut: &Multi, engrave: &Multi, top: &Multi, lines: &[ScoreLine], dropped: usize, back: &Multi, back_engrave: &Multi, back_lines: &[ScoreLine]) -> Result<Value, String> {
    let all = bounds(&union(&[cut.clone(), top.clone()])?);
    Ok(json!({ "cut": cut, "engrave": engrave, "top": top, "lines": lines, "pieces": count_pieces(cut), "w": all.x1 - all.x0, "h": all.y1 - all.y0,
        "dropped": dropped, "back": back, "backEngrave": back_engrave, "backLines": back_lines }))
}

/// fertiger Anhänger
pub fn ornament(o: &OrnamentOptions, text: &OrnamentText) -> Result<Value, String> {
    let mut text = text.clone();
    if o.vertical == Some(true) {
        let rot = |[x, y]: XY| -> XY { [-y, x] };
        text = OrnamentText { area: map_area(&text.area, &rot), lines: text.lines.iter().map(|l| ScoreLine { closed: l.closed, pts: l.pts.iter().map(|&p| rot(p)).collect() }).collect() };
    }
    if o.layers == Some(2.0) || o.layers == Some(3.0) {
        return two_layers(o, &text);
    }
    let ob = ornament_body(o)?;
    let shape = diff(ob.body.clone(), &ob.hole)?;
    let mut tbox = ob.text_box;
    let mut lines: Vec<ScoreLine> = Vec::new();
    let mut inset = 0.0;
    if o.border {
        let d = border_inset(o);
        let b = bounds(&shape);
        let around = diff(poly(&[[b.x0 - 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y1 + 5.0], [b.x0 - 5.0, b.y1 + 5.0]]), &shape)?;
        lines = outline_lines(&diff(shape.clone(), &grow(&around, d, true))?);
        tbox.x0 += d;
        tbox.x1 -= d;
        tbox.y0 += d;
        tbox.y1 -= d;
        inset = d;
    }
    let pad = if o.inner == "band" { mx(1.2, (tbox.y1 - tbox.y0) * 0.13) } else { 0.0 };
    let tx = fit_text(&text, bx(tbox.x0 + pad, tbox.y0 + pad, tbox.x1 - pad, tbox.y1 - pad), o.text_size);
    let open = !tx.lines.is_empty();
    let (mut cut, mut engrave, mut top, mut text_lines, mut dropped): (Multi, Multi, Multi, Vec<ScoreLine>, usize) = (shape.clone(), Vec::new(), Vec::new(), Vec::new(), 0);
    let mut keep: Option<Bx> = None;
    if open {
        text_lines = tx.lines.clone();
        let mut k = bx(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for l in &tx.lines {
            for &[x, y] in &l.pts {
                k.x0 = mn(k.x0, x);
                k.x1 = mx(k.x1, x);
                k.y0 = mn(k.y0, y);
                k.y1 = mx(k.y1, y);
            }
        }
        keep = Some(k);
    } else if !tx.area.is_empty() {
        let tb = bounds(&tx.area);
        keep = Some(tb);
        match o.inner.as_str() {
            "engrave" => engrave = tx.area.clone(),
            "score" => text_lines = outline_lines(&tx.area),
            "layer" => top = tx.area.clone(),
            "band" => {
                let th = tb.y1 - tb.y0;
                let bar = mx(1.2, th * 0.08);
                let base = baseline_of(&tx.area);
                let win = round_rect(tb.x0 - pad, tb.y0 - pad, tb.x1 + pad, tb.y1 + pad, pad * 0.8);
                let steg = poly(&[[tb.x0 - pad, base - bar * 0.6], [tb.x1 + pad, base - bar * 0.6], [tb.x1 + pad, base + bar * 0.4], [tb.x0 - pad, base + bar * 0.4]]);
                cut = diff(shape.clone(), &diff(win, &union(&[tx.area.clone(), steg])?)?)?;
                if cut.len() > 1 {
                    dropped = cut.len() - 1;
                    cut = biggest(&cut);
                }
                keep = Some(bx(tb.x0 - pad, tb.y0 - pad, tb.x1 + pad, tb.y1 + pad));
            }
            _ => cut = diff(shape.clone(), &solid(&tx.area)?)?,
        }
    }
    let hole = match ob.hole_at {
        Some(at) if ob.hole_r != 0.0 && !ob.hole_r.is_nan() => Some((at, ob.hole_r)),
        _ => None,
    };
    let motifs = decorate(o, &shape, keep, deco_size(o).1 + inset, hole);
    if !motifs.is_empty() {
        let mut g = vec![cut];
        g.extend(motifs);
        cut = polyclip::run(Op::Difference, &g)?;
    }
    let mut all_lines = clip_lines(&lines, &cut, 0.2);
    all_lines.extend(clip_lines(&text_lines, &cut, 0.2));
    result_json(&cut, &engrave, &top, &all_lines, dropped, &Vec::new(), &Vec::new(), &[])
}

fn frame_width(o: &OrnamentOptions) -> f64 {
    mx(2.5, o.size * 0.06)
}

/// Fläche um d nach innen
fn inset_area(m: &Multi, d: f64) -> Result<Multi, String> {
    let b = bounds(m);
    let around = diff(poly(&[[b.x0 - 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y1 + 5.0], [b.x0 - 5.0, b.y1 + 5.0]]), m)?;
    diff(m.clone(), &grow(&around, d, true))
}

fn rect_poly(k: Bx) -> Multi {
    poly(&[[k.x0, k.y0], [k.x1, k.y0], [k.x1, k.y1], [k.x0, k.y1]])
}

/// zwei Schichten bzw. nur der Rahmen
fn two_layers(o: &OrnamentOptions, text: &OrnamentText) -> Result<Value, String> {
    let ob = ornament_body(o)?;
    let h = mx(10.0, o.size);
    let fw = frame_width(o);
    let frame_only = o.layers == Some(3.0);
    let back = diff(ob.body.clone(), &ob.hole)?;
    let plain = OrnamentOptions { hanger: "none".into(), topper: Some("none".into()), ..o.clone() };
    let plain_body = ornament_body(&plain)?.body;
    let mut win = inset_area(&plain_body, fw)?;
    if let Some(at) = ob.hole_at {
        win = diff(win, &disk(at[0], at[1], ob.hole_r + hole_margin(ob.hole_r) + fw * 0.5))?;
    }
    let wb = bounds(&win);
    let reach = inset_area(&plain_body, fw / 2.0)?;
    let kind = o.scene.clone().unwrap_or_else(|| "none".into());
    let kind = if kind.is_empty() { "none".to_string() } else { kind };
    let land = if kind == "none" {
        Vec::new()
    } else {
        let seed = match o.seed {
            Some(s) if s != 0.0 && !s.is_nan() => s,
            _ => 1.0,
        };
        scene(&SceneOptions {
            x0: wb.x0 - 1.0,
            x1: wb.x1 + 1.0,
            bottom: wb.y0 - fw,
            base: wb.y0 + (wb.y1 - wb.y0) * 0.17,
            hill: h * 0.035,
            item: h * 0.17,
            kind,
            seed,
            houses: Some(0.35),
        })?
        .0
    };
    let land_in = if land.is_empty() { Vec::new() } else { polyclip::run(Op::Intersection, &[land, reach.clone()])? };
    let mut tbox = ob.text_box;
    if !land_in.is_empty() {
        let m = h * 0.025;
        let y0 = bounds(&land_in).y1 + m;
        let room = wb.y1 - m - y0;
        let y1 = y0 + mn(room, mx(h * 0.12, room * (if o.vertical == Some(true) { 0.9 } else { 0.55 })));
        let half = |y: f64| {
            let mut w = 0.0;
            while w < wb.x1 && in_region(&win, w + 0.5, y) && in_region(&win, -w - 0.5, y) {
                w += 0.5;
            }
            w
        };
        let hw = mn(mn(half(y0), half((y0 + y1) / 2.0)), half(y1)) * 0.88;
        if room > h * 0.06 && hw > 2.0 {
            tbox = bx(-hw, y0, hw, y1);
        }
    } else {
        tbox.x0 = mx(tbox.x0, wb.x0 + fw * 0.3);
        tbox.x1 = mn(tbox.x1, wb.x1 - fw * 0.3);
    }
    let tx = fit_text(text, tbox, o.text_size);
    let stand = (frame_only || o.inner == "cut" || o.inner == "band") && tx.lines.is_empty() && !tx.area.is_empty();
    let (mut back_engrave, mut back_lines, mut top): (Multi, Vec<ScoreLine>, Multi) = (Vec::new(), Vec::new(), Vec::new());
    let mut parts: Vec<Multi> = vec![diff(back.clone(), &win)?, land_in.clone()];
    let mut keep: Option<Bx> = None;
    if !tx.area.is_empty() || !tx.lines.is_empty() {
        let tb = if !tx.area.is_empty() { bounds(&tx.area) } else { tbox };
        keep = Some(tb);
        if stand {
            let th = if o.vertical == Some(true) { tb.x1 - tb.x0 } else { tb.y1 - tb.y0 };
            let bar = mx(1.2, th * 0.09);
            let steg = if o.vertical == Some(true) {
                poly(&[[tb.x1 - bar * 0.4, wb.y0 - 1.0], [tb.x1 + bar * 0.6, wb.y0 - 1.0], [tb.x1 + bar * 0.6, wb.y1 + 1.0], [tb.x1 - bar * 0.4, wb.y1 + 1.0]])
            } else {
                let count = match o.text_lines {
                    Some(c) if !c.is_nan() => c,
                    _ => 0.0,
                };
                let bars: Vec<Multi> = line_baselines(&tx.area, count)
                    .iter()
                    .map(|&base| poly(&[[wb.x0 - 1.0, base - bar * 0.6], [wb.x1 + 1.0, base - bar * 0.6], [wb.x1 + 1.0, base + bar * 0.4], [wb.x0 - 1.0, base + bar * 0.4]]))
                    .collect();
                union(&bars)?
            };
            let a = polyclip::run(Op::Intersection, &[tx.area.clone(), win.clone()])?;
            let b = polyclip::run(Op::Intersection, &[steg, reach.clone()])?;
            parts.push(union(&[a, b])?);
        } else if o.inner == "layer" {
            top = tx.area.clone();
        } else if o.inner == "score" || !tx.lines.is_empty() {
            back_lines = outline_lines(&tx.area);
            back_lines.extend(tx.lines.iter().cloned());
        } else {
            back_engrave = tx.area.clone();
        }
    }
    let nonempty: Vec<Multi> = parts.into_iter().filter(|m| !m.is_empty()).collect();
    let mut cut = diff(union_many(&nonempty), &ob.hole)?;
    let mut dropped = 0;
    if cut.len() > 1 {
        dropped = cut.len() - 1;
        cut = biggest(&cut);
    }
    if o.deco != "none" && !frame_only {
        let mut cover = vec![land_in.clone()];
        if let Some(k) = keep {
            cover.push(rect_poly(k));
        }
        let free = diff(win.clone(), &union(&cover)?)?;
        let motifs = decorate(o, &free, None, deco_size(o).1 * 0.5, None);
        if !motifs.is_empty() {
            let mut list = vec![back_engrave];
            list.extend(motifs);
            back_engrave = union(&list)?;
        }
    }
    let lines = if o.border { clip_lines(&outline_lines(&inset_area(&plain_body, fw / 2.0)?), &cut, 0.2) } else { Vec::new() };
    let all = bounds(&union(&[back.clone(), top.clone()])?);
    let base = json!({ "cut": cut, "engrave": [], "top": top, "lines": lines, "pieces": count_pieces(&cut), "w": all.x1 - all.x0, "h": all.y1 - all.y0, "dropped": dropped });
    let mut v = base;
    if frame_only {
        v["back"] = json!([]);
        v["backEngrave"] = json!([]);
        v["backLines"] = json!([]);
    } else {
        v["back"] = json!(back);
        v["backEngrave"] = json!(back_engrave);
        v["backLines"] = json!(clip_lines(&back_lines, &back, 0.2));
    }
    Ok(v)
}

// ---------- 3D-Steckanhänger (slotOrnament.ts) ----------

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SlotOptions {
    pub shape: String,
    pub size: f64,
    pub points: f64,
    pub t: f64,
    pub clear: f64,
    pub hanger: String,
    pub hole_d: f64,
    pub deco: String,
    pub border: bool,
}

fn rect_area(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    vec![vec![vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]]]
}

/// zwei gleiche Teile, über Kreuz gesteckt: A mit Schlitz von oben, B von unten (mit Aufhänger)
pub fn slot_ornament(o: &SlotOptions) -> Result<Value, String> {
    let base = OrnamentOptions {
        shape: o.shape.clone(),
        size: mx(20.0, o.size),
        points: o.points,
        hanger: "none".into(),
        hole_d: o.hole_d,
        inner: "engrave".into(),
        text_size: 100.0,
        border: false,
        deco: o.deco.clone(),
        ..Default::default()
    };
    let plain = ornament_body(&base)?;
    let with_hang = ornament_body(&OrnamentOptions { hanger: o.hanger.clone(), ..base.clone() })?;
    let b = bounds(&plain.body);
    let mid = (b.y0 + b.y1) / 2.0;
    let slot_w = mx(0.5, o.t) + mx(0.0, o.clear);
    let web = deco_size(&base).1;
    let band = bx(-slot_w / 2.0 - web, b.y0 - 1000.0, slot_w / 2.0 + web, b.y1 + 1000.0);
    let edge = web + if o.border { border_inset(&base) } else { 0.0 };
    let hole = match with_hang.hole_at {
        Some(at) if with_hang.hole_r != 0.0 && !with_hang.hole_r.is_nan() => Some((at, with_hang.hole_r)),
        _ => None,
    };
    let motifs = decorate(&base, &with_hang.body, Some(band), edge, hole);
    let cut_motifs = |m: Multi| -> Result<Multi, String> {
        if motifs.is_empty() {
            return Ok(m);
        }
        let mut g = vec![m];
        g.extend(motifs.iter().cloned());
        polyclip::run(Op::Difference, &g)
    };
    let a = cut_motifs(diff(plain.body.clone(), &rect_area(-slot_w / 2.0, mid, slot_w / 2.0, b.y1 + 5.0))?)?;
    let bb = cut_motifs(diff(diff(with_hang.body.clone(), &with_hang.hole)?, &rect_area(-slot_w / 2.0, b.y0 - 5.0, slot_w / 2.0, mid))?)?;
    let line = |piece: &Multi, body: &Multi| -> Result<Vec<ScoreLine>, String> {
        if o.border {
            Ok(clip_lines(&outline_lines(&inset_area(body, border_inset(&base))?), piece, 0.3))
        } else {
            Ok(Vec::new())
        }
    };
    let (la, lb) = (line(&a, &plain.body)?, line(&bb, &with_hang.body)?);
    let all = bounds(&with_hang.body);
    Ok(json!({ "a": { "cut": a, "lines": la }, "b": { "cut": bb, "lines": lb }, "mid": mid, "slotW": slot_w, "w": all.x1 - all.x0, "h": all.y1 - all.y0 }))
}

/// Fläche einer Fläche-Liste (Außenringe minus Löcher)
pub(crate) fn area_of(m: &Value) -> f64 {
    let mut a = 0.0;
    for p in m.as_array().into_iter().flatten() {
        for (k, r) in p.as_array().into_iter().flatten().enumerate() {
            let pts: Vec<XY> = serde_json::from_value(r.clone()).unwrap_or_default();
            let ar = ring_area(&pts);
            a += if k == 0 { ar } else { -ar };
        }
    }
    a
}

/// Gleicher Aufbau? Dieselben Felder in jedem Objekt (auch kein null, wo das Fenster nichts hat) und dieselbe Art je Wert
/// (Zahl, Text, Liste …); Zahlen und die Länge von Listen zählen nicht – die vergleicht exact_diff bzw. compare. Für
/// Ergebnisse, die das Fenster aus Rust übernimmt (Generatoren mit lockerem Vergleich). None = gleich
#[cfg(test)]
pub(crate) fn same_keys(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            if kx != ky {
                return Some(format!("{at}: fields {kx:?} vs {ky:?}"));
            }
            x.iter().find_map(|(k, v)| same_keys(v, &y[k], &format!("{at}.{k}")))
        }
        (Value::Array(x), Value::Array(y)) => x.iter().zip(y).enumerate().find_map(|(i, (p, q))| same_keys(p, q, &format!("{at}[{i}]"))),
        (Value::Number(_), Value::Number(_)) | (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) | (Value::Null, Value::Null) => None,
        _ => Some(format!("{at}: {a} vs {b}")),
    }
}

/// Erste Stelle, an der zwei Zahlenbäume mehr als 1e-9 auseinander liegen
pub(crate) fn exact_diff(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= 1e-9 * (1.0 + x.abs()) {
                None
            } else {
                Some(format!("{at}: {x} vs {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{at}: {} vs {} entries", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(k, (p, q))| exact_diff(p, q, &format!("{at}[{k}]")))
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                if let Some(d) = exact_diff(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{at}.{k}")) {
                    return Some(d);
                }
            }
            None
        }
        _ => {
            if a == b {
                None
            } else {
                Some(format!("{at}: {a} vs {b}"))
            }
        }
    }
}

/// Vergleich mit dem Ergebnis des Fensters. Eine Schicht: Punkt für Punkt. Zwei Schichten und nur Rahmen: dort wird
/// die runde Form nach innen versetzt und vereinfacht; weicht ein Sinus in der letzten Stelle ab (jsmath.rs), behält
/// die Vereinfachung andere Punkte – um Hundertstel bis gut einen Zehntel Millimeter. Darum dort: gleiche Teile und
/// Ringe, Größe auf 0,3 mm, Flächen auf 1 % (mindestens 1 mm²), gleich viele Linien.
pub fn compare(o: &OrnamentOptions, got: &Value, want: &Value) -> Option<String> {
    if !(o.layers == Some(2.0) || o.layers == Some(3.0)) || want.get("err").is_some() || got.get("err").is_some() {
        return exact_diff(got, want, "");
    }
    for k in ["pieces", "dropped"] {
        if got[k] != want[k] && exact_diff(&got[k], &want[k], k).is_some() {
            return Some(format!("{k}: {} vs {}", got[k], want[k]));
        }
    }
    for k in ["w", "h"] {
        let (a, b) = (got[k].as_f64().unwrap_or(f64::NAN), want[k].as_f64().unwrap_or(f64::NAN));
        if !((a - b).abs() <= 0.3) {
            return Some(format!("{k}: {a} vs {b}"));
        }
    }
    for k in ["cut", "engrave", "top", "back", "backEngrave"] {
        let (gp, wp) = (got[k].as_array().map_or(0, |v| v.len()), want[k].as_array().map_or(0, |v| v.len()));
        if gp != wp {
            return Some(format!("{k}: {gp} vs {wp} parts"));
        }
        for (i, (p, q)) in got[k].as_array().into_iter().flatten().zip(want[k].as_array().into_iter().flatten()).enumerate() {
            let (rp, rq) = (p.as_array().map_or(0, |v| v.len()), q.as_array().map_or(0, |v| v.len()));
            if rp != rq {
                return Some(format!("{k}[{i}]: {rp} vs {rq} rings"));
            }
        }
        let (a, b) = (area_of(&got[k]), area_of(&want[k]));
        if !((a - b).abs() <= mx(1.0, 0.01 * b.abs())) {
            return Some(format!("{k}: area {a} vs {b}"));
        }
    }
    for k in ["lines", "backLines"] {
        let (a, b) = (got[k].as_array().map_or(0, |v| v.len()), want[k].as_array().map_or(0, |v| v.len()));
        if a != b {
            return Some(format!("{k}: {a} vs {b} lines"));
        }
    }
    None
}

/// Für das Fenster: selbst rechnen und mit dessen Ergebnis vergleichen (null = gleich)
pub fn check(job: &Job, want: &Value) -> Value {
    let got = ornament(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
    match compare(&job.o, &got, want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

/// Einzelne Helfer für das Fenster (WebAssembly `ornament_parts`) und die Tests: Schrift einpassen, Motiv, Rechteck mit
/// runden Ecken, Grundform einer Kiste, Körper eines Anhängers, Grundlinien. {op, …}
#[allow(dead_code)]
pub fn parts(a: &Value) -> Result<Value, String> {
    let f = |k: &str| -> Result<f64, String> { a[k].as_f64().ok_or_else(|| format!("{k}: no number")) };
    let multi = |k: &str| -> Result<Multi, String> { serde_json::from_value(a[k].clone()).map_err(|e| format!("{k}: {e}")) };
    Ok(match a["op"].as_str().unwrap_or("") {
        "fitText" => {
            let text: OrnamentText = serde_json::from_value(a["text"].clone()).map_err(|e| format!("text: {e}"))?;
            let b = &a["box"];
            let n = |k: &str| -> Result<f64, String> { b[k].as_f64().ok_or_else(|| format!("box.{k}: no number")) };
            let t = fit_text(&text, bx(n("x0")?, n("y0")?, n("x1")?, n("y1")?), a["pct"].as_f64().unwrap_or(100.0));
            json!({ "area": t.area, "lines": t.lines })
        }
        "motif" => json!(motif(a["kind"].as_str().unwrap_or(""), f("cx")?, f("cy")?, f("s")?)),
        "roundRect" => json!(round_rect(f("x0")?, f("y0")?, f("x1")?, f("y1")?, f("r")?)),
        "shapeOutline" => json!(crate::shapebox::shape_outline(a["kind"].as_str().unwrap_or(""), a["points"].as_f64().unwrap_or(5.0))?),
        "ornamentBody" => {
            let o: OrnamentOptions = serde_json::from_value(a["o"].clone()).map_err(|e| format!("o: {e}"))?;
            let b = ornament_body(&o)?;
            let mut r = json!({ "body": b.body, "hole": b.hole, "textBox": b.text_box, "holeR": b.hole_r });
            if let Some(at) = b.hole_at {
                r["holeAt"] = json!(at);
            }
            r
        }
        "lineBaselines" => json!(line_baselines(&multi("m")?, a["count"].as_f64().unwrap_or(0.0))),
        other => return Err(format!("ornament: unknown {other}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn same_slot_ornaments_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("slotornament-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        for c in &cases {
            let o: SlotOptions = serde_json::from_value(c["o"].clone()).unwrap();
            let got = slot_ornament(&o).unwrap_or_else(|e| json!({ "err": e }));
            same(&got, &c["want"], &format!("{}", c["name"]));
        }
        println!("{} slot ornaments the same as slotOrnament.ts", cases.len());
    }

    #[test]
    fn same_keys_finds_other_fields() {
        assert_eq!(same_keys(&json!({ "a": [1, { "b": "x" }] }), &json!({ "a": [2, { "b": "y" }, 3] }), ""), None);
        assert!(same_keys(&json!({ "a": 1 }), &json!({ "a": 1, "b": null }), "").is_some());
        assert!(same_keys(&json!({ "a": [{ "b": 1 }] }), &json!({ "a": [{ "c": 1 }] }), "").is_some());
        assert!(same_keys(&json!({ "a": null }), &json!({ "a": 0 }), "").is_some());
        assert!(same_keys(&json!([[1, 2]]), &json!([{ "x": 1 }]), "").is_some());
    }

    /// Zwei-Schicht-Anhänger, die nur locker gleich sind (siehe compare)
    const LOOSE: [&str; 10] = ["two layers none", "two layers village", "two layers trees", "two layers halloween", "two layers engraved name", "two layers lines",
        "two layers two lines", "frame only", "frame only single line", "two layers two lines without count"];

    #[test]
    fn same_ornaments_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("ornament-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 40);
        let mut loose = 0;
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = ornament(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
            let name = format!("{}", c["name"]);
            // Punkt für Punkt – außer den gemessenen Fällen, deren Vereinfachung durch die letzte Stelle von Sinus/Kosinus
            // andere Punkte behält (node und libm rechnen auf jedem Rechner gleich, die Liste bleibt stabil). Sonst
            // verdeckte der lockere Vergleich echte Fehler.
            if LOOSE.contains(&c["name"].as_str().unwrap_or("")) {
                loose += 1;
                assert!(exact_diff(&got, &c["want"], "").is_some(), "{name} is point for point now – take it off LOOSE");
            } else {
                same(&got, &c["want"], &name);
            }
            assert_eq!(compare(&job.o, &got, &c["want"]), None, "{name}");
            // das Fenster übernimmt das Ergebnis aus Rust: dieselben Felder wie im Fenster
            assert_eq!(same_keys(&got, &c["want"], ""), None, "{name}: fields");
        }
        assert_eq!(loose, LOOSE.len());
        println!("{} ornaments the same as ornament.ts ({loose} with two layers only by parts, size and area)", cases.len());
    }
}
