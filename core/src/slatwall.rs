//! LAMELLEN-WAND – Wandverkleidung aus vielen schmalen Lamellen auf einer Rückwand. Jede Lamelle ist hinten gerade und
//! vorne so tief ausgeschnitten, wie es eine Fläche (Welle, Dünen, Ringe …) an ihrer Stelle vorgibt; nebeneinander sieht
//! man wieder die ganze Fläche. Zapfen an der Rückseite stecken in Schlitzen der Rückwand (Platte oder Leisten).
//!
//! Die Wand kann in Felder geteilt werden (`cols` × `rows`), jedes mit eigener Rückwand: senkrechte Fugen liegen immer
//! mitten zwischen zwei Lamellen, an waagrechten Fugen stoßen die Lamellen stumpf aneinander, die Fläche läuft weiter.
//!
//! Maße in mm, Wand von vorne gesehen: x nach rechts, y nach oben. Gerechnet wird entlang (l) und quer (a) zu den
//! Lamellen; bei stehenden Lamellen ist a = x und l = y, bei liegenden umgekehrt.

use crate::joints::add_bones;
use crate::polyclip::{self, Multi, Op};
use std::f64::consts::PI;

type XY = [f64; 2];

pub const PATTERNS: [&str; 6] = ["wave", "dunes", "rings", "drops", "dome", "random"];
pub const SHAPES: [&str; 3] = ["rect", "oval", "arch"];
pub const BACKS: [&str; 3] = ["plate", "rails", "none"];
/// höchstens so viele Felder je Richtung
pub const MAX_SPLIT: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct SlatOptions {
    pub w: f64,
    pub h: f64,
    pub shape: String,
    /// Lamellen stehen (sonst liegen sie)
    pub upright: bool,
    pub n: usize,
    /// Dicke der Lamellen und der Rückwand
    pub t: f64,
    pub tb: f64,
    /// Tiefe der Lamellen vor der Rückwand: kleinste und größte
    pub d_min: f64,
    pub d_max: f64,
    pub pattern: String,
    /// Wellen entlang der Lamellen bzw. Ringe von der Mitte zum Rand
    pub waves: f64,
    /// um so viele Wellen verschiebt sich das Muster von der ersten bis zur letzten Lamelle
    pub shift: f64,
    pub seed: u32,
    pub invert: bool,
    pub back: String,
    pub rail_w: f64,
    /// Leisten je Feld
    pub rails: usize,
    /// so weit bleibt die Rückwand hinter dem Rand zurück
    pub inset: f64,
    pub play: f64,
    /// Fräser-Ø (0 = Laser: keine Dogbones)
    pub tool: f64,
    pub bones: bool,
    /// Schraubenlöcher Ø, 0 = keine
    pub screw: f64,
    pub cols: usize,
    pub rows: usize,
    /// so lang darf eine Lamelle höchstens werden, wenn ein kurzes Reststück an ihr bleibt (Bett)
    pub max_len: f64,
}

/// eine Lamelle oder ein Stück davon: x entlang, y von den Zapfen-Enden (0) nach vorne
#[derive(Clone, Debug)]
pub struct Slat {
    /// Nummer von links bzw. unten, ab 0
    pub no: usize,
    /// Stück der Länge nach, ab 0 (unten bzw. links)
    pub row: usize,
    /// Lage auf der Wand: Mitte quer, Anfang entlang
    pub a: f64,
    pub l0: f64,
    pub len: f64,
    pub area: Multi,
    /// Anzahl Zapfen (für die Tests)
    #[allow(dead_code)]
    pub tabs: usize,
}

/// ein Stück Rückwand oder eine Leiste, Punkte in Wand-Maßen
#[derive(Clone, Debug)]
pub struct Back {
    pub area: Multi,
}

#[derive(Clone, Debug, Default)]
pub struct SlatWall {
    pub slats: Vec<Slat>,
    pub backs: Vec<Back>,
    /// freier Raum zwischen zwei Lamellen
    pub gap: f64,
    pub slot_w: f64,
    /// Stücke am Rand, die zu kurz für einen Halt sind und deshalb fehlen
    pub dropped: usize,
    pub screws: usize,
    /// Schraubenlöcher passen nicht zwischen die Lamellen
    pub no_screws: bool,
    /// Rückwand wirklich so gebaut (runde Wände brauchen eine Platte)
    pub back: &'static str,
}

/// Tiefe als Anteil 0 … 1 an der Stelle (x, y) der Wand
pub fn height_at(o: &SlatOptions, x: f64, y: f64) -> f64 {
    let (u, v) = (x / o.w, y / o.h);
    // entlang und quer zu den Lamellen, je 0 … 1
    let (p, q) = if o.upright { (v, u) } else { (u, v) };
    let turn = 2.0 * PI;
    let ring = |cx: f64, cy: f64| (x - cx * o.w).hypot(y - cy * o.h) / (o.w.max(o.h) / 2.0);
    let z = match o.pattern.as_str() {
        "dunes" => {
            let ph = o.waves * p + o.shift * q + 0.35 * (turn * (0.9 * q + 0.1)).sin() + 0.12 * (turn * (1.7 * q + p)).sin();
            let strong = 0.7 + 0.3 * (turn * (0.5 * p + 0.8 * q)).sin();
            0.5 + 0.5 * strong * (turn * ph).sin()
        }
        "rings" => 0.5 + 0.5 * (turn * o.waves * ring(0.5, 0.5)).cos(),
        "drops" => 0.5 + 0.25 * ((turn * o.waves * ring(0.28, 0.7)).cos() + (turn * o.waves * ring(0.75, 0.3)).cos()),
        "dome" => {
            let r = (2.0 * u - 1.0).hypot(2.0 * v - 1.0).min(1.0);
            (PI * r / 2.0).cos().powi(2)
        }
        "random" => {
            let k = (o.waves + 1.0) / o.w.max(o.h);
            let z = 0.75 * noise(o.seed, x * k, y * k) + 0.25 * noise(o.seed ^ 0x5bd1, x * k * 2.0, y * k * 2.0);
            ease(((z - 0.2) / 0.6).clamp(0.0, 1.0))
        }
        _ => 0.5 + 0.5 * (turn * (o.waves * p + o.shift * q)).sin(),
    };
    let z = z.clamp(0.0, 1.0);
    if o.invert { 1.0 - z } else { z }
}

fn ease(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
/// feste Zufallszahl 0 … 1 je Gitterpunkt (gleicher Startwert = gleiche Wand)
fn dice(seed: u32, i: i64, j: i64) -> f64 {
    let mut h = seed as u64 ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (j as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((h ^ (h >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}
fn noise(seed: u32, x: f64, y: f64) -> f64 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i64, j as i64);
    let row = |j: i64| dice(seed, i, j) * (1.0 - fx) + dice(seed, i + 1, j) * fx;
    row(j) * (1.0 - fy) + row(j + 1) * fy
}

/// Umriss der Wand, seitlich um `ix` und oben/unten um `iy` kleiner (links herum, ohne doppelten Schluss-Punkt); immer ohne
/// Einbuchtung
pub fn outline(o: &SlatOptions, ix: f64, iy: f64) -> Vec<XY> {
    let (w, h) = (o.w, o.h);
    let arc = |cx: f64, cy: f64, rx: f64, ry: f64, from: f64, to: f64| -> Vec<XY> {
        // so viele Punkte, dass die Sehne höchstens 0,02 mm neben dem Bogen liegt
        let r = rx.max(ry).max(1.0);
        let step = 2.0 * (1.0 - 0.02 / r).acos();
        let n = ((to - from) / step).ceil().clamp(12.0, 720.0) as usize;
        (0..=n).map(|k| from + (to - from) * k as f64 / n as f64).map(|a| [cx + rx * a.cos(), cy + ry * a.sin()]).collect()
    };
    match o.shape.as_str() {
        "oval" => {
            let mut v = arc(w / 2.0, h / 2.0, w / 2.0 - ix, h / 2.0 - iy, 0.0, 2.0 * PI);
            v.pop();
            v
        }
        "arch" => {
            // Halbkreis oben, bei niedrigen Wänden flacher
            let ry = (w / 2.0).min(h * 0.75);
            let mut v = vec![[ix, iy], [w - ix, iy]];
            v.extend(arc(w / 2.0, h - ry, w / 2.0 - ix, ry - iy, 0.0, PI));
            v
        }
        _ => vec![[ix, iy], [w - ix, iy], [w - ix, h - iy], [ix, h - iy]],
    }
}

/// Strecke der Linie „quer = a“ im Umriss (`poly` in Wand-Maßen)
fn chord(poly: &[XY], upright: bool, a: f64) -> Option<[f64; 2]> {
    let f = |q: &XY| if upright { (q[0], q[1]) } else { (q[1], q[0]) };
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for i in 0..poly.len() {
        let ((a0, l0), (a1, l1)) = (f(&poly[i]), f(&poly[(i + 1) % poly.len()]));
        if (a0 <= a && a <= a1) || (a1 <= a && a <= a0) {
            let ends = if (a1 - a0).abs() < 1e-12 { [l0, l1] } else { [l0 + (l1 - l0) * (a - a0) / (a1 - a0); 2] };
            for l in ends {
                lo = lo.min(l);
                hi = hi.max(l);
            }
        }
    }
    (hi - lo > 1e-9).then_some([lo, hi])
}

/// Punkte weglassen, die höchstens `tol` neben der Linie liegen (Douglas-Peucker)
fn thin(v: &[XY], tol: f64) -> Vec<XY> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let mut keep = vec![false; v.len()];
    keep[0] = true;
    keep[v.len() - 1] = true;
    let mut todo = vec![(0, v.len() - 1)];
    while let Some((i, j)) = todo.pop() {
        let (a, b) = (v[i], v[j]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
        let far = (i + 1..j).map(|k| (((b[0] - a[0]) * (v[k][1] - a[1]) - (b[1] - a[1]) * (v[k][0] - a[0])).abs() / l, k)).fold((0.0, 0), |m, c| if c.0 > m.0 { c } else { m });
        if far.0 > tol {
            keep[far.1] = true;
            todo.push((i, far.1));
            todo.push((far.1, j));
        }
    }
    v.iter().zip(&keep).filter(|(_, k)| **k).map(|(q, _)| *q).collect()
}

fn closed(mut r: Vec<XY>) -> Vec<XY> {
    if let Some(f) = r.first().copied() {
        r.push(f);
    }
    r
}

/// Zapfen in der Strecke `span`: (Mitte, Länge); leer, wenn zu wenig Platz ist
fn tabs_in(span: [f64; 2]) -> Vec<(f64, f64)> {
    let l = span[1] - span[0];
    if l < 16.0 {
        return vec![];
    }
    let n = if l < 90.0 { 1 } else { ((l / 220.0).round() as usize).max(2) };
    let each = l / n as f64;
    let len = (each * 0.5).min(40.0);
    (0..n).map(|k| (span[0] + each * (k as f64 + 0.5), len)).collect()
}

/// kleinste Teilung (Spalten, Reihen), bei der jedes Stück aufs Bett passt; bei gleich vielen Feldern bleiben die
/// Lamellen möglichst lang. None = auch die feinste Teilung reicht nicht
pub fn auto_split(o: &SlatOptions, bed: XY) -> Option<(usize, usize)> {
    let (bl, bs) = (bed[0].max(bed[1]) - 2.0, bed[0].min(bed[1]) - 2.0);
    let fits = |x: f64, y: f64| x.max(y) <= bl && x.min(y) <= bs;
    let (across, along) = if o.upright { (o.w, o.h) } else { (o.h, o.w) };
    let depth = o.d_max.max(o.d_min) + if o.back == "none" { 0.0 } else { o.tb };
    let mut best: Option<(usize, usize)> = None;
    for r in 1..=MAX_SPLIT {
        for g in 1..=MAX_SPLIT.min(o.n.max(1)) {
            // das breiteste Feld: aufgerundete Zahl der Lamellen
            let wide = o.n.div_ceil(g) as f64 * across / o.n.max(1) as f64;
            let plate = match real_back(o) {
                "none" => true,
                "rails" => fits(wide, o.rail_w),
                _ => fits(wide, along / r as f64),
            };
            if plate && fits(along / r as f64, depth) && best.is_none_or(|(bg, br)| g * r < bg * br) {
                best = Some((g, r));
            }
            if o.back == "none" {
                break;
            }
        }
    }
    best.map(|(g, r)| if o.upright { (g, r) } else { (r, g) })
}

/// Leisten gibt es nur bei eckigen Wänden: an runden hätten die kurzen Lamellen am Rand keinen Halt
fn real_back(o: &SlatOptions) -> &'static str {
    match o.back.as_str() {
        "none" => "none",
        "rails" if o.shape == "rect" => "rails",
        _ => "plate",
    }
}

/// die ganze Wand rechnen; `tol` = wie genau die Vorderkante der Fläche folgt (Schnitt 0,03 mm, 3D-Bild gröber)
pub fn slat_wall(o: &SlatOptions, tol: f64) -> Result<SlatWall, String> {
    let n = o.n.max(1);
    let (across, along) = if o.upright { (o.w, o.h) } else { (o.h, o.w) };
    let (groups, rows) = if o.upright { (o.cols, o.rows) } else { (o.rows, o.cols) };
    let (groups, rows) = (groups.clamp(1, n.min(MAX_SPLIT)), rows.clamp(1, MAX_SPLIT));
    let pitch = across / n as f64;
    let back = real_back(o);
    let slot_w = o.t + o.play;
    let tb = if back == "none" { 0.0 } else { o.tb };
    let r = if o.bones && o.tool > 0.0 { o.tool / 2.0 + 0.02 } else { 0.0 };
    let (d0, d1) = (o.d_min.min(o.d_max), o.d_min.max(o.d_max));
    // (quer, entlang) → Wand
    let wall = |a: f64, l: f64| -> XY { if o.upright { [a, l] } else { [l, a] } };
    let block = |a0: f64, a1: f64, l0: f64, l1: f64| -> Vec<XY> { closed(vec![wall(a0, l0), wall(a1, l0), wall(a1, l1), wall(a0, l1)]) };

    // Rand, der um jeden Schlitz stehen bleibt
    let edge = o.t.max(4.0);
    // neben der ersten und letzten Lamelle bleibt dieser Rand auch: dort darf die Rückwand weniger zurückstehen. Die runde Wand
    // hat dort keine gerade Kante, ihre kurzen Lamellen fallen einfach weg
    let side_inset = if o.shape == "oval" { o.inset } else { o.inset.min((pitch - slot_w) / 2.0 - edge).max(0.0) };
    let outer = outline(o, 0.0, 0.0);
    let inner = if o.upright { outline(o, side_inset, o.inset) } else { outline(o, o.inset, side_inset) };
    let row_at = |k: usize| along * k as f64 / rows as f64;
    let rail_at = |row: usize, j: usize| row_at(row) + along / rows as f64 * (j as f64 + 0.5) / o.rails.max(1) as f64;

    let mut out = SlatWall { gap: pitch - o.t, slot_w, back, ..Default::default() };
    // Schlitze je Reihe: (Lamelle, Mitte entlang, Länge)
    let mut slots: Vec<Vec<(usize, f64, f64)>> = vec![vec![]; rows];
    for i in 0..n {
        let a = pitch * (i as f64 + 0.5);
        let Some(full) = chord(&outer, o.upright, a) else { continue };
        // Stücke der Lamelle: (Reihe, Anfang, Ende, Zapfen)
        let mut bits: Vec<(usize, f64, f64, Vec<(f64, f64)>)> = Vec::new();
        for row in 0..rows {
            let (l0, l1) = (full[0].max(row_at(row)), full[1].min(row_at(row + 1)));
            if l1 - l0 <= 0.5 {
                continue;
            }
            let tabs = match back {
                "none" => vec![],
                "rails" => (0..o.rails.max(1)).map(|j| (rail_at(row, j), o.rail_w * 0.5)).collect(),
                _ => {
                    // der Schlitz mit Rand muss ganz in der Platte liegen, auch wo sie rund ist
                    let side = slot_w / 2.0 + edge;
                    let c = [a - side, a + side].map(|x| chord(&inner, o.upright, x.clamp(side_inset, across - side_inset)));
                    match c {
                        [Some(p), Some(q)] => tabs_in([p[0].max(q[0]).max(row_at(row)).max(l0) + edge, p[1].min(q[1]).min(row_at(row + 1)).min(l1) - edge]),
                        _ => vec![],
                    }
                }
            };
            bits.push((row, l0, l1, tabs));
        }
        // zu kurz für einen eigenen Halt: bleibt am Nachbarstück und ragt über die Fuge
        let loose = |b: &(usize, f64, f64, Vec<(f64, f64)>)| b.2 - b.1 < 15.0 || (back != "none" && b.3.is_empty());
        let mut k = 0;
        while k < bits.len() {
            if loose(&bits[k]) {
                let (a, b) = (bits[k].1, bits[k].2);
                if k > 0 && !loose(&bits[k - 1]) && b - bits[k - 1].1 <= o.max_len {
                    bits[k - 1].2 = b;
                } else if k + 1 < bits.len() && !loose(&bits[k + 1]) && bits[k + 1].2 - a <= o.max_len {
                    bits[k + 1].1 = a;
                } else {
                    out.dropped += 1;
                }
                bits.remove(k);
            } else {
                k += 1;
            }
        }
        for (row, l0, l1, tabs) in bits {
            let len = l1 - l0;
            // Rückseite von rechts nach links mit Zapfen nach unten, Vorderseite von links nach rechts
            let m = (len / 1.5).ceil().clamp(8.0, 1600.0) as usize;
            let front: Vec<XY> = (0..=m)
                .map(|k| len * k as f64 / m as f64)
                .map(|s| {
                    let q = wall(a, l0 + s);
                    [s, tb + d0 + (d1 - d0) * height_at(o, q[0], q[1])]
                })
                .collect();
            let mut ring = vec![[0.0, tb]];
            for &(c, tl) in &tabs {
                let (x0, x1) = (c - l0 - tl / 2.0, c - l0 + tl / 2.0);
                ring.extend([[x0, tb], [x0, 0.0], [x1, 0.0], [x1, tb]]);
                slots[row].push((i, c, tl));
            }
            ring.push([len, tb]);
            ring.extend(thin(&front, tol).into_iter().rev());
            let area = add_bones(vec![vec![closed(ring)]], if tabs.is_empty() { 0.0 } else { r }, "dogbone")?.0;
            out.slats.push(Slat { no: i, row, a, l0, len, area, tabs: tabs.len() });
        }
    }
    if back == "none" {
        return Ok(out);
    }

    // Schraubenlöcher liegen mitten zwischen zwei Lamellen
    let room = pitch - slot_w;
    let screws = o.screw > 0.0;
    out.no_screws = screws && o.screw + 4.0 > room;
    for g in 0..groups {
        let (i0, i1) = (g * n / groups, (g + 1) * n / groups);
        let (a0, a1) = (pitch * i0 as f64, pitch * i1 as f64);
        for row in 0..rows {
            let strips: Vec<(f64, f64)> = if back == "rails" {
                (0..o.rails.max(1)).map(|j| rail_at(row, j)).map(|c| (c - o.rail_w / 2.0, c + o.rail_w / 2.0)).collect()
            } else {
                vec![(row_at(row), row_at(row + 1))]
            };
            for (s0, s1) in strips {
                let body = polyclip::run(Op::Intersection, &[vec![vec![closed(inner.clone())]], vec![vec![block(a0, a1, s0, s1)]]])?;
                if body.is_empty() {
                    continue;
                }
                let mut cuts: Vec<Multi> = slots[row]
                    .iter()
                    .filter(|(i, c, _)| (i0..i1).contains(i) && *c > s0 && *c < s1)
                    .map(|(i, c, tl)| {
                        let (a, l) = (pitch * (*i as f64 + 0.5), (tl + o.play) / 2.0);
                        vec![vec![block(a - slot_w / 2.0, a + slot_w / 2.0, c - l, c + l)]]
                    })
                    .collect();
                // erst die Schlitze mit Dogbones, dann die runden Löcher (deren Punkte sind keine Ecken)
                let mut geoms = vec![body];
                geoms.append(&mut cuts);
                let mut area = if geoms.len() > 1 { polyclip::run(Op::Difference, &geoms)? } else { geoms.remove(0) };
                area = add_bones(area, r, "dogbone")?.0;
                if screws && !out.no_screws {
                    let holes: Vec<XY> = screw_spots(&inner, o.upright, pitch, i0, i1, [s0, s1], o.screw).into_iter().map(|q| wall(q[0], q[1])).collect();
                    out.screws += holes.len();
                    if !holes.is_empty() {
                        let mut geoms = vec![area];
                        geoms.extend(holes.iter().map(|c| vec![vec![closed((0..48).map(|k| 2.0 * PI * k as f64 / 48.0).map(|w| [c[0] + o.screw / 2.0 * w.cos(), c[1] + o.screw / 2.0 * w.sin()]).collect())]]));
                        area = polyclip::run(Op::Difference, &geoms)?;
                    }
                }
                out.backs.push(Back { area });
            }
        }
    }
    Ok(out)
}

/// Schraubenlöcher (quer, entlang) eines Stücks: in der äußersten Lücke links und rechts, die noch lang genug ist
fn screw_spots(inner: &[XY], upright: bool, pitch: f64, i0: usize, i1: usize, s: [f64; 2], d: f64) -> Vec<XY> {
    let spans: Vec<(f64, [f64; 2])> = (i0 + 1..i1)
        .filter_map(|k| {
            let a = pitch * k as f64;
            chord(inner, upright, a).map(|c| (a, [c[0].max(s[0]), c[1].min(s[1])]))
        })
        .collect();
    let long = spans.iter().map(|q| q.1[1] - q.1[0]).fold(0.0, f64::max);
    let good: Vec<_> = spans.into_iter().filter(|q| q.1[1] - q.1[0] >= long * 0.6 && q.1[1] - q.1[0] >= d + 8.0).collect();
    let (Some(first), Some(last)) = (good.first(), good.last()) else { return vec![] };
    let mut at = vec![first];
    if last.0 - first.0 > 1e-6 {
        at.push(last);
    }
    at.iter()
        .flat_map(|(a, c)| {
            let l = c[1] - c[0];
            // schmale Leiste: ein Loch in der Mitte, sonst oben und unten eins
            let ks: &[f64] = if l < 80.0 { &[0.5] } else { &[0.12, 0.88] };
            ks.iter().map(|k| [*a, c[0] + l * k]).collect::<Vec<_>>()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn opts() -> SlatOptions {
        SlatOptions {
            w: 600.0, h: 600.0, shape: "rect".into(), upright: true, n: 24, t: 6.0, tb: 6.0, d_min: 20.0, d_max: 60.0, pattern: "wave".into(), waves: 1.5, shift: 1.0, seed: 1,
            invert: false, back: "plate".into(), rail_w: 60.0, rails: 2, inset: 10.0, play: 0.1, tool: 0.0, bones: true, screw: 4.0, cols: 1, rows: 1, max_len: 1e9,
        }
    }
    fn size(m: &Multi) -> [f64; 4] {
        m.iter().flatten().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
    }
    fn area(r: &[XY]) -> f64 {
        r.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>().abs() / 2.0
    }

    #[test]
    fn every_tab_has_its_slot_with_play() {
        let o = opts();
        let r = slat_wall(&o, 0.03).unwrap();
        // 600 / 24 = 25 mm Teilung, 19 mm Luft
        assert_eq!((r.slats.len(), r.backs.len(), r.dropped), (24, 1, 0));
        assert!((r.gap - 19.0).abs() < 1e-9);
        // 600 − 2·(10 Rand + 6 Steg) = 568 mm → 3 Zapfen je Lamelle, dazu 4 Schraubenlöcher
        assert!(r.slats.iter().all(|s| s.tabs == 3));
        let plate = &r.backs[0].area;
        assert_eq!((plate.len(), plate[0].len()), (1, 1 + 24 * 3 + 4));
        for s in &r.slats {
            let ring = &s.area[0][0];
            // Zapfen: Punkte auf y = 0
            let feet: Vec<f64> = ring[..ring.len() - 1].iter().filter(|q| q[1].abs() < 1e-9).map(|q| q[0] + s.l0).collect();
            assert_eq!(feet.len(), 6);
            for (lo, hi) in [(0, 1), (2, 3), (4, 5)].map(|(a, b)| (feet[a].min(feet[b]), feet[a].max(feet[b]))) {
                let hit = plate[0][1..].iter().map(|h| size(&vec![vec![h.clone()]])).any(|b| {
                    (b[0] - (s.a - 3.05)).abs() < 1e-6 && (b[2] - (s.a + 3.05)).abs() < 1e-6 && (b[1] - (lo - 0.05)).abs() < 1e-6 && (b[3] - (hi + 0.05)).abs() < 1e-6
                });
                assert!(hit, "slat {} tab {lo}..{hi}", s.no);
            }
        }
    }

    #[test]
    fn front_follows_the_surface_within_the_limits() {
        for p in PATTERNS {
            for inv in [false, true] {
                let o = SlatOptions { pattern: p.into(), invert: inv, ..opts() };
                let r = slat_wall(&o, 0.03).unwrap();
                let (mut lo, mut hi) = (f64::MAX, f64::MIN);
                for s in &r.slats {
                    let b = size(&s.area);
                    assert!((b[0], b[1], b[2]) == (0.0, 0.0, 600.0), "{p}: {b:?}");
                    for q in s.area[0][0].iter().filter(|q| q[1] > 6.5) {
                        let want = 6.0 + 20.0 + 40.0 * height_at(&o, s.a, s.l0 + q[0]);
                        assert!((q[1] - want).abs() < 0.05, "{p}: {q:?} {want}");
                        lo = lo.min(q[1]);
                        hi = hi.max(q[1]);
                    }
                }
                assert!(lo >= 26.0 - 1e-9 && hi <= 66.0 + 1e-9, "{p}: {lo} {hi}");
                // das Muster nutzt die Tiefe auch aus
                assert!(hi - lo > 25.0, "{p}: {lo} {hi}");
            }
        }
        // Rechnung von Hand: Welle ohne Versatz, eine Welle, bei einem Viertel ganz vorne, bei drei Vierteln ganz hinten
        let o = SlatOptions { waves: 1.0, shift: 0.0, ..opts() };
        assert!((height_at(&o, 100.0, 150.0) - 1.0).abs() < 1e-9 && height_at(&o, 500.0, 450.0) < 1e-9);
    }

    #[test]
    fn split_walls_join_without_a_gap() {
        for upright in [true, false] {
            let o = SlatOptions { upright, w: 1000.0, h: 700.0, n: 25, cols: 3, rows: 2, ..opts() };
            let r = slat_wall(&o, 0.03).unwrap();
            assert_eq!(r.backs.len(), 6);
            // stehend 2 Stücke je Lamelle (Reihen), liegend 3 (Spalten)
            let k = if upright { 2 } else { 3 };
            assert_eq!(r.slats.len(), 25 * k);
            let long = if upright { 700.0 } else { 1000.0 };
            for i in 0..25 {
                let mine: Vec<&Slat> = r.slats.iter().filter(|s| s.no == i).collect();
                assert!((mine.iter().map(|s| s.len).sum::<f64>() - long).abs() < 1e-6);
                // an der Fuge gleich tief
                for w in mine.windows(2) {
                    assert!((w[0].l0 + w[0].len - w[1].l0).abs() < 1e-9);
                    let end = w[0].area[0][0].iter().filter(|q| (q[0] - w[0].len).abs() < 1e-9).map(|q| q[1]).fold(0.0, f64::max);
                    let start = w[1].area[0][0].iter().filter(|q| q[0].abs() < 1e-9).map(|q| q[1]).fold(0.0, f64::max);
                    assert!((end - start).abs() < 1e-6);
                }
            }
            // alle Schlitze sind geschlossene Löcher: keine Fuge schneidet einen an
            let holes: usize = r.backs.iter().map(|b| b.area[0].len() - 1).sum();
            assert_eq!(holes, r.slats.iter().map(|s| s.tabs).sum::<usize>() + r.screws);
            assert!(r.backs.iter().all(|b| b.area.len() == 1));
            // Platten zusammen so groß wie die Wand ohne Rand; liegend 28 mm Teilung: 14 − 3,05 − 6 = 4,95 mm Rand oben und unten
            let sum: f64 = r.backs.iter().map(|b| area(&b.area[0][0])).sum();
            let want = if upright { 980.0 * 680.0 } else { 980.0 * 690.1 };
            assert!((sum - want).abs() < 1e-3, "{sum}");
        }
    }

    #[test]
    fn round_walls_keep_every_slot_inside_the_plate() {
        for shape in ["oval", "arch"] {
            for upright in [true, false] {
                for back in ["plate", "rails"] {
                    let o = SlatOptions { shape: shape.into(), upright, back: back.into(), n: 30, ..opts() };
                    let r = slat_wall(&o, 0.03).unwrap();
                    assert_eq!(r.back, "plate");
                    assert_eq!(r.slats.len() + r.dropped, 30, "{shape}");
                    assert!(r.slats.len() >= 28);
                    assert_eq!(r.backs.len(), 1);
                    assert_eq!(r.backs[0].area.len(), 1);
                    // jeder Schlitz ist ein Loch mit Rand, keiner reißt die Kante auf
                    assert_eq!(r.backs[0].area[0].len() - 1, r.slats.iter().map(|s| s.tabs).sum::<usize>() + r.screws, "{shape} {upright}");
                }
            }
        }
    }

    #[test]
    fn short_ends_stay_on_their_neighbour() {
        let o = SlatOptions { shape: "oval".into(), n: 36, cols: 3, rows: 3, max_len: 398.0, ..opts() };
        let r = slat_wall(&o, 0.03).unwrap();
        let cut = slat_wall(&SlatOptions { max_len: 0.0, ..o.clone() }, 0.03).unwrap();
        // nur die beiden äußersten Lamellen fehlen: hinter ihnen ist keine Rückwand mehr
        assert!(r.dropped == 2 && cut.dropped == 10, "{} {}", r.dropped, cut.dropped);
        // die dritte Lamelle (a = 41,7) ist 304 mm lang: mit höchstens 298 mm bleibt links und rechts je ein Endstück weg
        let short = slat_wall(&SlatOptions { max_len: 298.0, ..o.clone() }, 0.03).unwrap();
        assert_eq!(short.dropped, 4);
        assert!(short.slats.iter().all(|s| s.len <= 298.0 && s.tabs > 0));
        // jede Lamelle reicht lückenlos über die ganze Höhe an ihrer Stelle
        let outer = outline(&o, 0.0, 0.0);
        for i in 0..36 {
            let mine: f64 = r.slats.iter().filter(|s| s.no == i).map(|s| s.len).sum();
            let c = chord(&outer, true, 600.0 / 36.0 * (i as f64 + 0.5)).unwrap();
            assert!(mine == 0.0 || (mine - (c[1] - c[0])).abs() < 1e-6, "{i}");
        }
        assert_eq!(r.backs.iter().flat_map(|b| &b.area).map(|p| p.len() - 1).sum::<usize>(), r.slats.iter().map(|s| s.tabs).sum::<usize>() + r.screws);
    }

    #[test]
    fn rails_and_no_back() {
        let r = slat_wall(&SlatOptions { back: "rails".into(), rails: 3, ..opts() }, 0.03).unwrap();
        assert_eq!(r.backs.len(), 3);
        for b in &r.backs {
            let s = size(&b.area);
            assert!((s[3] - s[1] - 60.0).abs() < 1e-6 && (s[2] - s[0] - 593.1).abs() < 1e-6);
            // 24 Schlitze, 2 Schrauben; seitlich 12,5 − 3,05 − 6 = 3,45 mm zurück
            assert_eq!(b.area[0].len() - 1, 26);
        }
        let r = slat_wall(&SlatOptions { back: "none".into(), ..opts() }, 0.03).unwrap();
        assert!(r.backs.is_empty() && r.slats.len() == 24 && r.slats.iter().all(|s| s.tabs == 0));
        assert!(r.slats.iter().all(|s| size(&s.area)[1] == 0.0));
    }

    #[test]
    fn screws_need_room_and_a_router_gets_dogbones() {
        // 60 Lamellen: 10 mm Teilung, 3,9 mm frei – kein Platz für 4-mm-Schrauben
        let r = slat_wall(&SlatOptions { n: 60, ..opts() }, 0.03).unwrap();
        assert!(r.no_screws && r.screws == 0);
        let flat = slat_wall(&opts(), 0.03).unwrap();
        let mill = slat_wall(&SlatOptions { tool: 3.0, ..opts() }, 0.03).unwrap();
        let count = |r: &SlatWall| r.backs[0].area.iter().flatten().map(Vec::len).sum::<usize>();
        assert!(count(&mill) > count(&flat));
        assert_eq!(mill.backs[0].area[0].len(), flat.backs[0].area[0].len());
    }

    #[test]
    fn automatic_split_fits_the_bed() {
        let o = opts();
        assert_eq!(auto_split(&o, [700.0, 700.0]), Some((1, 1)));
        // 600 breit: zwei Felder zu 300 × 600 passen quer auf 700 × 400, die Lamellen bleiben ganz
        assert_eq!(auto_split(&o, [700.0, 400.0]), Some((2, 1)));
        assert_eq!(auto_split(&SlatOptions { upright: false, ..o.clone() }, [700.0, 400.0]), Some((1, 2)));
        // 400 × 400: 600 lange Lamellen müssen geteilt werden
        assert_eq!(auto_split(&o, [400.0, 400.0]), Some((2, 2)));
        // nur Lamellen
        assert_eq!(auto_split(&SlatOptions { back: "none".into(), ..o.clone() }, [400.0, 400.0]), Some((1, 2)));
        assert_eq!(auto_split(&o, [50.0, 50.0]), None);
    }
}
