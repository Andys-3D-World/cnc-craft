//! JAHRESZEITEN-MOTIVE – Zwilling von `src/seasonShapes.ts`: Umrisse (Ei, Hase, Kürbis, Gespenst, Fledermaus, Blume,
//! Schmetterling, Sonne, Muschel, Blatt, Eichel, Pilz), kleine Motive, Aufsätze (Hasenohren, Hexenhut, Katzenohren,
//! Blätter, Blume) und Landschafts-Teile (Tulpe, Blume, Osterei, runder Baum, Pilz, Palme, Grabstein, kahler Baum,
//! Kürbis mit Gesicht). Baustein für Landschaft, Anhänger und Schattenbox. Flächen über nameconnect.rs/polyclip.rs.
//! Fälle: `tests/fixtures/season-cases.json.gz`.
#![allow(dead_code)]

use crate::jsmath;
use crate::nameconnect::{union_many, XY};
use crate::polyclip::{self, Multi, Op};
use std::f64::consts::PI;

fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}

pub fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}

/// Ellipse um (cx, cy), gedreht um rot (Bogenmaß)
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, n: usize) -> Vec<XY> {
    let (c, s) = (cos(rot), sin(rot));
    (0..n)
        .map(|i| {
            let a = (i as f64 / n as f64) * PI * 2.0;
            let (x, y) = (rx * cos(a), ry * sin(a));
            [cx + x * c - y * s, cy + x * s + y * c]
        })
        .collect()
}

fn ell(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<XY> {
    ellipse(cx, cy, rx, ry, 0.0, 48)
}

/// Streifen mit runden Enden
pub fn stroke(a: XY, b: XY, w: f64) -> Multi {
    let dir = jsmath::atan2(b[1] - a[1], b[0] - a[0]);
    let r = w / 2.0;
    let n = 10;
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

pub fn star_points(cx: f64, cy: f64, n: usize, ro: f64, ri: f64) -> Vec<XY> {
    (0..2 * n)
        .map(|i| {
            let a = PI / 2.0 + (i as f64 * PI) / n as f64;
            let r = if i % 2 == 1 { ri } else { ro };
            [cx + r * cos(a), cy + r * sin(a)]
        })
        .collect()
}

fn mirror(right: &[XY]) -> Vec<XY> {
    let mut out = right.to_vec();
    if right.len() > 2 {
        out.extend(right[1..right.len() - 1].iter().rev().map(|&[x, y]| [-x, y]));
    }
    out
}

/// Blüte: n runde Blätter um eine Mitte, Gesamtradius r
pub fn petals(cx: f64, cy: f64, r: f64, n: usize, seg: usize) -> Multi {
    let pr = r * 0.36;
    let d = r - pr;
    let mut parts: Vec<Multi> = (0..n)
        .map(|i| {
            let a = PI / 2.0 + (i as f64 * 2.0 * PI) / n as f64;
            poly(&ellipse(cx + d * cos(a), cy + d * sin(a), pr, pr, 0.0, seg))
        })
        .collect();
    parts.push(poly(&ellipse(cx, cy, d * 0.85, d * 0.85, 0.0, seg)));
    union_many(&parts)
}

fn polar(cx: f64, cy: f64, r: &dyn Fn(f64) -> f64, n: usize) -> Vec<XY> {
    (0..n)
        .map(|i| {
            let a = (i as f64 / n as f64) * PI * 2.0;
            [cx + r(a) * cos(a), cy + r(a) * sin(a)]
        })
        .collect()
}

/// Kontrollpunkt: x, y, Ecke
pub type Ctrl = (f64, f64, bool);

pub fn smooth_half(right: &[Ctrl], seg: usize) -> Vec<XY> {
    let mut l = right.to_vec();
    if right.len() > 2 {
        l.extend(right[1..right.len() - 1].iter().rev().map(|&(x, y, c)| (-x, y, c)));
    }
    smooth_loop(&l, seg)
}

pub fn smooth_loop(lp: &[Ctrl], seg: usize) -> Vec<XY> {
    let n = lp.len();
    let tan = |i: usize| -> XY {
        let c = lp[i];
        if c.2 {
            return [0.0, 0.0];
        }
        let (a, b) = (lp[(i + n - 1) % n], lp[(i + 1) % n]);
        [(b.0 - a.0) / 2.0, (b.1 - a.1) / 2.0]
    };
    let mut out = Vec::new();
    for i in 0..n {
        let (p, q, m0, m1) = (lp[i], lp[(i + 1) % n], tan(i), tan((i + 1) % n));
        for k in 0..seg {
            let t = k as f64 / seg as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            out.push([h00 * p.0 + h10 * m0[0] + h01 * q.0 + h11 * m1[0], h00 * p.1 + h10 * m0[1] + h01 * q.1 + h11 * m1[1]]);
        }
    }
    out
}

const fn c(x: f64, y: f64) -> Ctrl {
    (x, y, false)
}
const fn k(x: f64, y: f64) -> Ctrl {
    (x, y, true)
}

const BAT: [Ctrl; 16] = [
    c(0.0, -0.26),
    c(0.05, -0.17),
    k(0.07, -0.08),
    c(0.14, -0.1),
    k(0.21, -0.24),
    c(0.28, -0.1),
    k(0.37, -0.2),
    c(0.43, -0.05),
    k(0.5, 0.02),
    c(0.42, 0.17),
    k(0.3, 0.24),
    c(0.2, 0.17),
    c(0.09, 0.15),
    k(0.085, 0.3),
    c(0.04, 0.2),
    c(0.0, 0.19),
];

fn pts_n(n: usize, f: impl Fn(f64) -> XY) -> Vec<XY> {
    (0..n).map(|i| f((i as f64 / n as f64) * PI * 2.0)).collect()
}

pub fn season_outline(s: &str) -> Option<Multi> {
    Some(match s {
        "egg" => poly(&pts_n(120, |t| [0.38 * sin(t) * (1.0 + 0.16 * cos(t)), -0.5 * cos(t)])),
        "bunny" => union_many(&[
            poly(&ell(0.0, -0.12, 0.34, 0.3)),
            poly(&ellipse(-0.13, 0.3, 0.095, 0.3, 0.16, 48)),
            poly(&ellipse(0.13, 0.3, 0.095, 0.3, -0.16, 48)),
            poly(&ell(-0.17, -0.25, 0.2, 0.15)),
            poly(&ell(0.17, -0.25, 0.2, 0.15)),
        ]),
        "pumpkin" => union_many(&[
            poly(&ell(0.0, 0.0, 0.26, 0.36)),
            poly(&ell(-0.2, -0.01, 0.25, 0.34)),
            poly(&ell(0.2, -0.01, 0.25, 0.34)),
            poly(&ell(-0.36, -0.03, 0.17, 0.29)),
            poly(&ell(0.36, -0.03, 0.17, 0.29)),
            poly(&[[-0.04, 0.3], [0.05, 0.3], [0.1, 0.5], [0.03, 0.52]]),
        ]),
        "ghost" => poly(&smooth_half(
            &[
                c(0.0, -0.5),
                c(0.07, -0.47),
                k(0.13, -0.37),
                c(0.19, -0.47),
                c(0.26, -0.5),
                c(0.34, -0.45),
                c(0.37, -0.32),
                c(0.35, -0.1),
                c(0.39, -0.03),
                c(0.46, 0.03),
                c(0.41, 0.1),
                c(0.34, 0.1),
                c(0.32, 0.25),
                c(0.24, 0.41),
                c(0.12, 0.49),
                c(0.0, 0.5),
            ],
            12,
        )),
        "bat" => poly(&smooth_half(&BAT, 12)),
        "flower" => petals(0.0, 0.0, 0.5, 5, 40),
        "butterfly" => union_many(&[
            poly(&ellipse(-0.22, 0.12, 0.24, 0.2, 0.5, 48)),
            poly(&ellipse(0.22, 0.12, 0.24, 0.2, -0.5, 48)),
            poly(&ellipse(-0.17, -0.18, 0.16, 0.13, -0.5, 48)),
            poly(&ellipse(0.17, -0.18, 0.16, 0.13, 0.5, 48)),
            poly(&ell(0.0, -0.02, 0.05, 0.3)),
            stroke([0.0, 0.24], [-0.1, 0.42], 0.03),
            stroke([0.0, 0.24], [0.1, 0.42], 0.03),
        ]),
        "sun" => union_many(&[poly(&star_points(0.0, 0.0, 12, 0.5, 0.33)), poly(&ellipse(0.0, 0.0, 0.36, 0.36, 0.0, 72))]),
        "shell" => {
            let mut right: Vec<Ctrl> = vec![c(0.0, -0.5), k(0.09, -0.49), c(0.2, -0.47), c(0.21, -0.42), k(0.13, -0.36)];
            let (ribs, steps, a0, a1) = (7.0, 42, 0.32, PI / 2.0);
            for i in 0..=steps {
                let u = i as f64 / steps as f64;
                let a = a0 + (a1 - a0) * u;
                let w = sin(((a - PI / 2.0) * ribs) / (PI - 2.0 * a0) * PI + PI / 2.0).abs();
                right.push((0.92 * (1.0 + 0.035 * w) * cos(a) * 0.62, -0.42 + 0.92 * (1.0 + 0.035 * w) * sin(a), w < 0.08));
            }
            let last = right.len() - 1;
            right[last].0 = 0.0;
            poly(&smooth_half(&right, 3))
        }
        "leaf" => poly(&mirror(&[
            [0.0, -0.5],
            [0.025, -0.5],
            [0.025, -0.3],
            [0.12, -0.27],
            [0.38, -0.2],
            [0.3, -0.1],
            [0.5, 0.08],
            [0.32, 0.12],
            [0.36, 0.3],
            [0.2, 0.2],
            [0.16, 0.36],
            [0.08, 0.3],
            [0.0, 0.5],
        ])),
        "acorn" => union_many(&[
            poly(&pts_n(80, |t| {
                let y = sin(t);
                [0.27 * cos(t), -0.08 + 0.32 * y * (if y < 0.0 { 1.15 } else { 1.0 })]
            })),
            poly(&ell(0.0, 0.16, 0.34, 0.16)),
            poly(&[[-0.03, 0.28], [0.04, 0.28], [0.06, 0.44], [0.0, 0.45]]),
        ]),
        "mushroom" => poly(&smooth_half(
            &[
                c(0.0, -0.5),
                c(0.12, -0.49),
                c(0.18, -0.42),
                c(0.15, -0.25),
                k(0.13, -0.08),
                c(0.3, -0.05),
                c(0.45, -0.04),
                c(0.5, 0.04),
                c(0.45, 0.2),
                c(0.3, 0.38),
                c(0.14, 0.47),
                c(0.0, 0.5),
            ],
            12,
        )),
        _ => return None,
    })
}

pub fn season_motif(kind: &str) -> Option<Multi> {
    Some(match kind {
        "eggs" => poly(&pts_n(40, |t| [0.32 * sin(t) * (1.0 + 0.15 * cos(t)), -0.45 * cos(t)])),
        "flowers" => petals(0.0, 0.0, 0.5, 5, 24),
        "bats" => poly(&smooth_half(&BAT, 5)),
        "pumpkins" => union_many(&[
            poly(&ellipse(0.0, -0.04, 0.2, 0.3, 0.0, 32)),
            poly(&ellipse(-0.18, -0.05, 0.2, 0.27, 0.0, 32)),
            poly(&ellipse(0.18, -0.05, 0.2, 0.27, 0.0, 32)),
            poly(&[[-0.03, 0.2], [0.04, 0.2], [0.07, 0.45], [0.01, 0.46]]),
        ]),
        "leaves" => poly(&pts_n(40, |t| [0.24 * sin(t) * jsmath::pow(sin(t).abs(), 0.3), 0.48 * cos(t)])),
        "suns" => union_many(&[poly(&star_points(0.0, 0.0, 10, 0.5, 0.32)), poly(&ellipse(0.0, 0.0, 0.33, 0.33, 0.0, 40))]),
        "butterflies" => union_many(&[
            poly(&ellipse(-0.2, 0.12, 0.22, 0.18, 0.5, 28)),
            poly(&ellipse(0.2, 0.12, 0.22, 0.18, -0.5, 28)),
            poly(&ellipse(-0.15, -0.18, 0.15, 0.12, -0.5, 24)),
            poly(&ellipse(0.15, -0.18, 0.15, 0.12, 0.5, 24)),
            poly(&ellipse(0.0, -0.02, 0.06, 0.3, 0.0, 20)),
        ]),
        _ => return None,
    })
}

pub fn season_topper(kind: &str, top: f64, s: f64) -> Result<Option<Multi>, String> {
    let p = |x: f64, y: f64| -> XY { [x * s, top + y * s] };
    Ok(Some(match kind {
        "bunny" => {
            let mut parts: Vec<Multi> = [-1.0, 1.0].iter().map(|&sd: &f64| poly(&ellipse(sd * 0.1 * s, top + 0.2 * s, 0.075 * s, 0.27 * s, -sd * 0.22, 48))).collect();
            parts.extend([-1.0, 1.0].iter().map(|&sd: &f64| stroke(p(0.0, -0.12), p(sd * 0.09, 0.0), 0.06 * s)));
            union_many(&parts)
        }
        "cat" => {
            let ear = |sd: f64| {
                let q = |x: f64, y: f64| -> XY { [sd * x * s, top + y * s] };
                let mut pts: Vec<XY> = Vec::new();
                for i in 0..=12 {
                    let t = i as f64 / 12.0;
                    pts.push(q(0.06 + 0.18 * t - 0.03 * sin(t * PI), -0.08 + 0.34 * t));
                }
                for i in 1..=12 {
                    let t = i as f64 / 12.0;
                    pts.push(q(0.24 + 0.09 * t + 0.02 * sin(t * PI), 0.26 - 0.34 * t));
                }
                poly(&pts)
            };
            union_many(&[ear(-1.0), ear(1.0), poly(&ell(0.0, top - 0.08 * s, 0.34 * s, 0.1 * s))])
        }
        "witch" => {
            let brim = poly(&ell(0.0, top + 0.02 * s, 0.34 * s, 0.06 * s));
            let cone = poly(&[p(-0.2, 0.02), p(0.2, 0.02), p(0.12, 0.2), p(0.24, 0.42), p(-0.02, 0.24)]);
            diff(union_many(&[brim, cone]), &poly(&[p(-0.15, 0.06), p(0.16, 0.06), p(0.15, 0.1), p(-0.14, 0.1)]))?
        }
        "leaves" => {
            let mut parts: Vec<Multi> = [-1.0, 1.0]
                .iter()
                .map(|&sd: &f64| {
                    poly(&(0..36)
                        .map(|i| {
                            let t = (i as f64 / 36.0) * PI * 2.0;
                            let x = 0.07 * sin(t) * jsmath::pow(sin(t).abs(), 0.3);
                            let y = 0.17 * cos(t);
                            let (rot, cx, cy) = (-sd * 0.8, sd * 0.1, 0.08);
                            [(cx + x * cos(rot) - y * sin(rot)) * s, top + (cy + x * sin(rot) + y * cos(rot)) * s]
                        })
                        .collect::<Vec<XY>>())
                })
                .collect();
            parts.push(stroke(p(0.0, -0.12), p(0.0, 0.08), 0.05 * s));
            union_many(&parts)
        }
        "flower" => {
            let head = poly(&polar(0.0, top + 0.17 * s, &|a| (0.13 + 0.06 * cos(5.0 * (a - PI / 2.0))) * s, 60));
            diff(union_many(&[head, stroke(p(0.0, -0.08), p(0.0, 0.1), 0.05 * s)]), &poly(&ellipse(0.0, top + 0.17 * s, 0.035 * s, 0.035 * s, 0.0, 24)))?
        }
        _ => return Ok(None),
    }))
}

// ---------- Landschafts-Teile ----------

pub struct Item {
    pub area: Multi,
    pub lights: Multi,
}

pub fn tulip(x: f64, y: f64, h: f64) -> Item {
    let cup = poly(&[
        [x - h * 0.12, y + h * 0.7],
        [x - h * 0.13, y + h * 0.9],
        [x - h * 0.06, y + h * 0.84],
        [x, y + h],
        [x + h * 0.06, y + h * 0.84],
        [x + h * 0.13, y + h * 0.9],
        [x + h * 0.12, y + h * 0.7],
        [x, y + h * 0.62],
    ]);
    let leaf = poly(&ellipse(x + h * 0.08, y + h * 0.28, h * 0.05, h * 0.2, -0.5, 24));
    Item { area: union_many(&[stroke([x, y - h * 0.08], [x, y + h * 0.72], h * 0.05), cup, leaf]), lights: Vec::new() }
}

pub fn flower_item(x: f64, y: f64, h: f64) -> Item {
    let head = poly(&polar(x, y + h * 0.8, &|a| h * (0.14 + 0.07 * cos(5.0 * a)), 50));
    Item {
        area: union_many(&[stroke([x, y - h * 0.08], [x, y + h * 0.8], h * 0.045), head, poly(&ellipse(x - h * 0.08, y + h * 0.3, h * 0.04, h * 0.14, 0.6, 20))]),
        lights: poly(&ellipse(x, y + h * 0.8, h * 0.04, h * 0.04, 0.0, 16)),
    }
}

pub fn egg_item(x: f64, y: f64, w: f64) -> Item {
    let h = w * 1.3;
    let egg = poly(&pts_n(48, |t| [x + (w / 2.0) * sin(t) * (1.0 + 0.15 * cos(t)), y - w * 0.1 + h / 2.0 - (h / 2.0) * cos(t)]));
    let yz = y - w * 0.1 + h * 0.5;
    let mut band: Vec<XY> = Vec::new();
    for i in 0..=6 {
        band.push([x - w * 0.3 + (w * 0.6 * i as f64) / 6.0, yz + if i % 2 == 1 { w * 0.08 } else { -w * 0.02 }]);
    }
    for i in (0..=6).rev() {
        band.push([x - w * 0.3 + (w * 0.6 * i as f64) / 6.0, yz + if i % 2 == 1 { w * 0.14 } else { w * 0.04 }]);
    }
    Item { area: egg, lights: poly(&band) }
}

pub fn round_tree(x: f64, y: f64, h: f64) -> Item {
    let (cc, r) = (y + h * 0.66, h * 0.2);
    Item {
        area: union_many(&[
            stroke([x, y - h * 0.08], [x, y + h * 0.5], h * 0.08),
            poly(&ell(x, cc, r * 1.3, r * 1.2)),
            poly(&ell(x - r * 0.9, cc - r * 0.3, r * 0.9, r * 0.8)),
            poly(&ell(x + r * 0.9, cc - r * 0.3, r * 0.9, r * 0.8)),
            poly(&ell(x, cc + r * 0.8, r, r * 0.8)),
        ]),
        lights: Vec::new(),
    }
}

pub fn mushroom_item(x: f64, y: f64, h: f64) -> Item {
    let area = season_outline("mushroom")
        .unwrap()
        .iter()
        .map(|p| p.iter().map(|r| r.iter().map(|&[u, v]| [x + u * h * 0.68, y - h * 0.08 + (v + 0.5) * h * 1.03]).collect()).collect())
        .collect();
    Item {
        area,
        lights: union_many(&[
            poly(&ellipse(x - h * 0.12, y + h * 0.72, h * 0.045, h * 0.04, 0.0, 16)),
            poly(&ellipse(x + h * 0.1, y + h * 0.8, h * 0.05, h * 0.045, 0.0, 16)),
        ]),
    }
}

pub fn palm(x: f64, y: f64, h: f64) -> Item {
    let mut parts: Vec<Multi> = Vec::new();
    let pts: Vec<XY> = (0..6).map(|i| [x + h * 0.12 * sin((i as f64 / 5.0) * 1.4), y - h * 0.08 + (h * 0.85 * i as f64) / 5.0]).collect();
    for i in 1..pts.len() {
        parts.push(stroke(pts[i - 1], pts[i], h * (0.07 - i as f64 * 0.006)));
    }
    let top = pts[pts.len() - 1];
    for a in [0.3, 0.9, 1.6, 2.3, 2.85] {
        let rot = if a > 1.57 { a - PI - 0.4 } else { a + 0.4 };
        parts.push(poly(&ellipse(top[0] + cos(a) * h * 0.17, top[1] + sin(a) * h * 0.08 - h * 0.04, h * 0.2, h * 0.045, rot, 24)));
    }
    Item { area: union_many(&parts), lights: Vec::new() }
}

pub fn tombstone(x: f64, y: f64, w: f64) -> Item {
    let h = w * 1.3;
    let mut pts: Vec<XY> = vec![[x - w / 2.0, y - w * 0.12], [x + w / 2.0, y - w * 0.12]];
    for i in 0..=16 {
        let a = (i as f64 / 16.0) * PI;
        pts.push([x + (w / 2.0) * cos(a), y + h - w / 2.0 + (w / 2.0) * sin(a)]);
    }
    let (cx, cy, s) = (x, y + h * 0.58, w * 0.08);
    let cross = union_many(&[
        poly(&[[cx - s, cy - w * 0.28], [cx + s, cy - w * 0.28], [cx + s, cy + w * 0.2], [cx - s, cy + w * 0.2]]),
        poly(&[[cx - w * 0.2, cy - s], [cx + w * 0.2, cy - s], [cx + w * 0.2, cy + s], [cx - w * 0.2, cy + s]]),
    ]);
    Item { area: poly(&pts), lights: cross }
}

pub fn bare_tree(x: f64, y: f64, h: f64) -> Item {
    let w = h * 0.06;
    let mut parts = vec![stroke([x, y - h * 0.08], [x + h * 0.03, y + h * 0.75], w * 1.4)];
    let br: [(XY, XY, f64); 5] = [
        ([x + h * 0.01, y + h * 0.35], [x - h * 0.26, y + h * 0.6], 1.0),
        ([x + h * 0.02, y + h * 0.5], [x + h * 0.28, y + h * 0.72], 0.9),
        ([x + h * 0.03, y + h * 0.7], [x - h * 0.12, y + h * 0.95], 0.7),
        ([x - h * 0.15, y + h * 0.48], [x - h * 0.22, y + h * 0.78], 0.6),
        ([x + h * 0.18, y + h * 0.62], [x + h * 0.15, y + h * 0.92], 0.6),
    ];
    for (a, b, k) in br {
        parts.push(stroke(a, b, w * k));
    }
    Item { area: union_many(&parts), lights: Vec::new() }
}

pub fn jack_lantern(x: f64, y: f64, w: f64) -> Item {
    let cy = y + w * 0.36;
    let area = union_many(&[
        poly(&ell(x, cy, w * 0.26, w * 0.36)),
        poly(&ell(x - w * 0.2, cy, w * 0.24, w * 0.33)),
        poly(&ell(x + w * 0.2, cy, w * 0.24, w * 0.33)),
        poly(&[[x - w * 0.04, cy + w * 0.3], [x + w * 0.05, cy + w * 0.3], [x + w * 0.1, cy + w * 0.5], [x + w * 0.02, cy + w * 0.52]]),
    ]);
    let eye = |sd: f64| poly(&[[x + sd * w * 0.2, cy + w * 0.04], [x + sd * w * 0.06, cy + w * 0.04], [x + sd * w * 0.13, cy + w * 0.17]]);
    let mouth = poly(&[
        [x - w * 0.24, cy - w * 0.08],
        [x - w * 0.12, cy - w * 0.14],
        [x - w * 0.06, cy - w * 0.08],
        [x, cy - w * 0.15],
        [x + w * 0.06, cy - w * 0.08],
        [x + w * 0.12, cy - w * 0.14],
        [x + w * 0.24, cy - w * 0.08],
        [x + w * 0.12, cy - w * 0.22],
        [x - w * 0.12, cy - w * 0.22],
    ]);
    Item { area, lights: union_many(&[eye(-1.0), eye(1.0), mouth]) }
}
