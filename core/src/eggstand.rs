//! EIERHALTER: eine Bank mit Löchern, zwei Hennen mit den Eiern dazwischen oder einzelne Eierbecher aus einem Ring auf gekreuzten Füßen.
//! Ein Hühnerei ist etwa 44 mm dick und 57 mm lang; die Spitze schaut unter einem Loch von 38 mm rund 16 mm heraus.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, span, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use crate::seasonshapes::{smooth_loop, Ctrl};

pub const KINDS: [&str; 3] = ["bench", "hen", "cup"];
pub const EDGES: [&str; 2] = ["round", "wave"];
/// Platz unter einem Loch für die Spitze des Eis
pub const DEEP: f64 = 22.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Eier nebeneinander und hintereinander, bei `cup` ist `nx` die Zahl der Becher
    pub nx: usize,
    pub ny: usize,
    pub hole: f64,
    /// Holz zwischen zwei Löchern
    pub gap: f64,
    /// Höhe der Platte mit den Löchern (Oberseite)
    pub h: f64,
    /// Bank: Text auf der vorderen Leiste (die es dann auch bei einer Reihe gibt)
    pub named: bool,
    pub edge: String,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    pub text: Option<(usize, [f64; 4])>,
    pub size: [f64; 3],
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    match o.kind.as_str() {
        "bench" => bench(o),
        "hen" => hens(o),
        _ => cups(o),
    }
}

fn holes(o: &Opts, first: XY) -> Vec<Multi> {
    let p = o.hole + o.gap;
    (0..o.nx * o.ny).map(|i| area_of(circle([first[0] + (i % o.nx) as f64 * p, first[1] + (i / o.nx) as f64 * p], o.hole / 2.0))).collect()
}

fn bench(o: &Opts) -> Result<Stand, String> {
    let (t, tool, p) = (o.t, o.tool, o.hole + o.gap);
    let e = (1.5 * t).max(8.0);
    // von der Mitte des letzten Lochs bis zum Rand: Holz neben dem Schlitz, der Fuß, der Überstand
    let m = o.hole / 2.0 + t.max(6.0) + t + e;
    // hinten und vorn sitzt noch eine Leiste zwischen Loch und Rand
    let my = m + t;
    let (w, d) = (2.0 * m + (o.nx - 1) as f64 * p, 2.0 * my + (o.ny - 1) as f64 * p);
    let up = o.h - t;
    if up < DEEP + 6.0 {
        return Err("small".into());
    }
    // zwei Füße längs, dazwischen Leisten hinten (und vorn, wenn die Bank tief ist)
    let (fd, wi) = (d - 2.0 * e, w - 2.0 * (e + t));
    let bar = (0.55 * up).clamp(DEEP, 45.0).min(up - 4.0);
    let (tf, tb) = (tabs(fd, 60.0, t), tabs(bar, 60.0, t));
    // die Zapfen der Leisten bleiben von den Schlitzen der Füße weg
    let keep = t.max(5.0);
    let tw: Vec<XY> = tabs(wi - 2.0 * keep, 70.0, t).iter().map(|q| q.map(|v| v + keep)).collect();
    let rows: Vec<f64> = if d >= 110.0 || o.named { vec![d - e - 1.5 * t, e + 1.5 * t] } else { vec![d - e - 1.5 * t] };
    let mut top: Vec<Multi> = holes(o, [m, my]);
    for x in [e + t / 2.0, w - e - t / 2.0] {
        top.extend(mortises([x, e], true, &tf, t, o.play, tool));
    }
    for y in &rows {
        top.extend(mortises([e + t, *y], false, &tw, t, o.play, tool));
    }
    let board = plate(area_of(round_rect(0.0, 0.0, w, d, 8.0)), &top)?;
    // Fuß: x nach hinten, y nach oben, unten ein flacher Bogen
    let leg = {
        let (f, a) = ((0.24 * fd).max(12.0), (0.28 * up).min(16.0));
        let mut ring: Vec<XY> = vec![[0.0, 0.0], [f, 0.0]];
        ring.extend((1..24).map(|i| i as f64 / 24.0).map(|k| [f + (fd - 2.0 * f) * k, a * (std::f64::consts::PI * k).sin()]));
        ring.extend([[fd - f, 0.0], [fd, 0.0], [fd, up], [0.0, up]]);
        let at: Vec<XY> = tf.iter().rev().map(|q| [fd - q[1], fd - q[0]]).collect();
        let body = with_tenons(area_of(tidy(ring)), &tenons([fd, up], [0.0, up], &at, t), tool)?;
        plate(body, &rows.iter().flat_map(|y| mortises([y - e, up - bar], true, &tb, t, o.play, tool)).collect::<Vec<_>>())?
    };
    let rail = {
        let mut q = tenons([wi, 0.0], [wi, bar], &tb, t);
        q.extend(tenons([wi, bar], [0.0, bar], &tw.iter().rev().map(|q| [wi - q[1], wi - q[0]]).collect::<Vec<_>>(), t));
        q.extend(tenons([0.0, bar], [0.0, 0.0], &tb.iter().rev().map(|q| [bar - q[1], bar - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(rect(0.0, 0.0, wi, bar), &q, tool)?
    };
    let mut pieces = vec![
        Piece::new("eggTop", board, vec![Place::flat([0.0, 0.0, up])]),
        Piece::new("eggLeg", leg, vec![Place::side([e, e, 0.0]), Place::side([w - e - t, e, 0.0])]),
    ];
    let at = |y: &f64| Place::front([e + t, y + t / 2.0, up - bar]);
    if !o.named {
        pieces.push(Piece::new("eggRail", rail, rows.iter().map(at).collect()));
        return Ok(Stand { pieces, text: None, size: [w, d, o.h] });
    }
    // die vordere Leiste trägt den Text und ist deshalb ein eigenes Teil
    pieces.extend(rows.iter().map(|y| Piece::new("eggRail", rail.clone(), vec![at(y)])));
    Ok(Stand { pieces, text: Some((3, [6.0, 5.0, wi - 6.0, bar - 7.0])), size: [w, d, o.h] })
}

const fn c(x: f64, y: f64) -> Ctrl {
    (x, y, false)
}
const fn k(x: f64, y: f64) -> Ctrl {
    (x, y, true)
}
/// eigene Henne von der Seite, Kopf rechts, sitzt auf y = 0; Breite etwa 1
const HEN: [Ctrl; 34] = [
    k(-0.35, 0.0),
    k(0.34, 0.0),
    c(0.425, 0.06),
    c(0.462, 0.17),
    c(0.46, 0.29),
    c(0.425, 0.4),
    c(0.405, 0.49),
    c(0.425, 0.53),
    c(0.415, 0.575),
    k(0.39, 0.595),
    k(0.475, 0.625),
    k(0.4, 0.675),
    c(0.385, 0.71),
    k(0.36, 0.735),
    c(0.365, 0.795),
    c(0.335, 0.8),
    k(0.315, 0.76),
    c(0.3, 0.83),
    c(0.265, 0.83),
    k(0.255, 0.765),
    c(0.225, 0.81),
    c(0.195, 0.795),
    k(0.2, 0.72),
    c(0.17, 0.62),
    c(0.09, 0.51),
    c(-0.03, 0.445),
    c(-0.16, 0.47),
    c(-0.28, 0.58),
    k(-0.4, 0.71),
    c(-0.415, 0.6),
    k(-0.5, 0.6),
    c(-0.455, 0.49),
    k(-0.525, 0.455),
    c(-0.455, 0.22),
];
/// Flügel als Ritzlinie
const WING: [Ctrl; 9] = [c(0.2, 0.33), c(0.1, 0.4), c(-0.06, 0.385), k(-0.24, 0.43), c(-0.19, 0.34), k(-0.22, 0.3), c(-0.13, 0.24), c(0.0, 0.19), c(0.14, 0.22)];

/// Umriss `s` mm breit
pub fn hen(s: f64) -> Vec<XY> {
    let seg = ((s / 14.0).ceil() as usize).clamp(8, 40);
    smooth_loop(&HEN, seg).iter().map(|q| [q[0] * s, q[1] * s]).collect()
}
/// so breit ist die Form zwischen den Höhen y0 und y1 überall mindestens, links und rechts von x = 0
fn chord(ring: &[XY], y0: f64, y1: f64) -> XY {
    let n = ring.len();
    let mut r = [f64::MIN, f64::MAX];
    for i in 0..=12 {
        let y = y0 + (y1 - y0) * i as f64 / 12.0 + 1e-6;
        let xs: Vec<f64> = (0..n).filter_map(|i| { let (a, b) = (ring[i], ring[(i + 1) % n]); ((a[1] > y) != (b[1] > y)).then(|| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])) }).collect();
        r[0] = r[0].max(xs.iter().filter(|x| **x < 0.0).fold(f64::MIN, |a, b| a.max(*b)));
        r[1] = r[1].min(xs.iter().filter(|x| **x > 0.0).fold(f64::MAX, |a, b| a.min(*b)));
    }
    r
}

fn hens(o: &Opts) -> Result<Stand, String> {
    let (t, tool, p) = (o.t, o.tool, o.hole + o.gap);
    // Brett mit den Eiern zwischen den Hennen; darunter an beiden Enden eine Leiste
    let m = o.hole / 2.0 + 6.0 + t + 4.0;
    let (w, d) = (2.0 * m + (o.nx - 1) as f64 * p, o.hole + 2.0 * 6.0f64.max(0.8 * o.gap) + (o.ny - 1) as f64 * p);
    let up = o.h - t;
    if up < DEEP + 6.0 {
        return Err("small".into());
    }
    let bar = (up - 6.0).min(40.0);
    // so groß, dass Schlitze und Leisten mit Rand in die Henne passen
    let need = w / 2.0 + (1.5 * t).max(8.0);
    let mut s = (w * 1.2).max(o.h / 0.24);
    let fits = |s: f64| { let q = chord(&hen(s), up - bar, o.h + 2.0); q[1].min(-q[0]) >= need };
    while !fits(s) {
        s *= 1.02;
        if s > 3000.0 {
            return Err("small".into());
        }
    }
    let ring = tidy(soften(&hen(s), 1.0, 1.0f64.max(tool / 2.0)));
    let (tl, td, tb) = (tabs(w, 60.0, t), tabs(d, 60.0, t), tabs(bar, 60.0, t));
    let xs = [-w / 2.0 + 4.0, w / 2.0 - 4.0 - t];
    let mut slots = mortises([-w / 2.0, up + t / 2.0], false, &tl, t, o.play, tool);
    for x in xs {
        slots.extend(mortises([x + t / 2.0, up - bar], true, &tb, t, o.play, tool));
    }
    slots.push(area_of(circle([0.345 * s, 0.665 * s], (0.011 * s).max(1.0).max(tool / 2.0 + 0.05))));
    let body = plate(area_of(ring), &slots)?;
    let board = {
        let rev = |q: &[XY], l: f64| q.iter().rev().map(|q| [l - q[1], l - q[0]]).collect::<Vec<XY>>();
        let mut q = tenons([0.0, 0.0], [w, 0.0], &tl, t);
        q.extend(tenons([w, d], [0.0, d], &rev(&tl, w), t));
        let mut cuts = holes(o, [m, d / 2.0 - (o.ny - 1) as f64 * p / 2.0]);
        for x in xs {
            cuts.extend(mortises([x + w / 2.0 + t / 2.0, 0.0], true, &td, t, o.play, tool));
        }
        plate(with_tenons(rect(0.0, 0.0, w, d), &q, tool)?, &cuts)?
    };
    let rail = {
        let rev = |q: &[XY], l: f64| q.iter().rev().map(|q| [l - q[1], l - q[0]]).collect::<Vec<XY>>();
        let mut q = tenons([d, 0.0], [d, bar], &tb, t);
        q.extend(tenons([d, bar], [0.0, bar], &rev(&td, d), t));
        q.extend(tenons([0.0, bar], [0.0, 0.0], &rev(&tb, bar), t));
        with_tenons(rect(0.0, 0.0, d, bar), &q, tool)?
    };
    let b = span(&body);
    // Feld für Text im Bauch über dem Brett; ohne Text ist dort der Flügel
    let (y0, y1) = (o.h + 11.0, 0.41 * s);
    let q = chord(&hen(s), y0, y1);
    let x = 0.8 * q[1].min(-q[0]);
    let wing = |low: f64| -> Vec<ScoreLine> {
        let top = 0.435 * s;
        // Flügel über das Brett schieben, wenn es höher sitzt als sein unterer Rand
        let f = ((top - low) / (0.435 - 0.19) / s).min(1.0);
        if f < 0.35 { vec![] } else { vec![ScoreLine { closed: true, pts: smooth_loop(&WING, 12).iter().map(|q| [q[0] * s * f, top - (0.435 - q[1]) * s * f]).collect() }] }
    };
    let mut front = Piece::new("eggHen", body, vec![Place::front([0.0, t, 0.0]), Place::front([0.0, 2.0 * t + d, 0.0])]);
    front.lines = wing(o.h + 4.0);
    let pieces = vec![
        front,
        Piece::new("eggTop", board, vec![Place::flat([-w / 2.0, t, up])]),
        Piece::new("eggRail", rail, xs.iter().map(|x| Place::side([*x, t, up - bar])).collect()),
    ];
    let text = (y1 - y0 > 8.0 && x > 15.0).then(|| (0, [-x, y0, x, y1]));
    Ok(Stand { pieces, text, size: [b[2] - b[0], d + 2.0 * t, b[3]] })
}

fn cups(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let r = o.hole / 2.0;
    // Ring: Holz innen, der Zapfen, Holz außen
    let len = (2.0 * t).max(8.0);
    let (r0, big) = (r + 3.5, r + 7.0 + len);
    let up = o.h - t;
    let rest = up - DEEP;
    if rest < 14.0 {
        return Err("small".into());
    }
    let ring: Vec<XY> = if o.edge == "wave" {
        // acht Wellen, die Zapfen sitzen unter den Bergen
        let n = 480;
        (0..n).map(|i| i as f64 / n as f64 * std::f64::consts::TAU).map(|a| (a, big + 1.6 * (1.0 + (8.0 * a).cos()))).map(|(a, q)| [q * a.cos(), q * a.sin()]).collect()
    } else {
        circle([0.0, 0.0], big)
    };
    let mut holes = vec![area_of(circle([0.0, 0.0], r))];
    for x in [r0, -r0 - len] {
        holes.extend(mortises([x, 0.0], false, &[[0.0, len]], t, o.play, tool));
        holes.extend(mortises([0.0, x], true, &[[0.0, len]], t, o.play, tool));
    }
    let top = plate(area_of(ring), &holes)?;
    // Fuß von vorn: oben eine Mulde für das Ei, in der Mitte schmaler, unten breit
    let edge = r0 + len + 2.0;
    let leg = {
        let (waist, foot) = ((r + 3.0).min(edge - 2.0).max(4.0 * t), edge);
        let y = 0.42 * rest;
        let mut p: Vec<XY> = vec![[foot, 0.0], [foot, 4.0]];
        p.extend((0..=16).map(|i| i as f64 / 16.0).map(|k| [foot + (waist - foot) * (std::f64::consts::FRAC_PI_2 * k).sin(), 4.0 + (y - 4.0).max(1.0) * (1.0 - (std::f64::consts::FRAC_PI_2 * k).cos())]));
        p.extend([[edge, up - 5.0], [edge, up]]);
        // Mulde: halbe Ellipse, oben 1,5 mm neben dem Loch
        let dip = (0..=36).map(|i| std::f64::consts::PI * i as f64 / 36.0).map(|a| [(r + 1.5) * a.cos(), up - DEEP * a.sin()]);
        let right = p.clone();
        p.extend(dip);
        p.extend(right.iter().rev().map(|q| [-q[0], q[1]]));
        // unten in der Mitte etwas frei, dann wackelt nichts
        let q = 0.55 * foot;
        p.extend([[-q, 0.0], [-q + 4.0, 3.0], [q - 4.0, 3.0], [q, 0.0]]);
        area_of(tidy(p))
    };
    let mut pegs = tenons([edge, up], [-edge, up], &[[edge - r0 - len, edge - r0], [edge + r0, edge + r0 + len]], t);
    let body = with_tenons(leg, &std::mem::take(&mut pegs), tool)?;
    // Verblattung in der Mitte: ein Schlitz von oben, einer von unten
    let (g, mid) = ((t + o.play) / 2.0, 3.0 + (rest - 3.0) / 2.0);
    let slit = |y0: f64, y1: f64, bones: [bool; 4]| area_of(crate::flatkit::slot(-g, y0, g, y1, tool, bones));
    let a = cut(body.clone(), &[slit(mid - o.play / 2.0, up + 5.0, [true, true, false, false])])?;
    let b = cut(body, &[slit(-5.0, mid + o.play / 2.0, [false, false, true, true])])?;
    let step = 2.0 * big + 12.0;
    let across = (o.nx as f64).sqrt().ceil() as usize;
    let at: Vec<XY> = (0..o.nx).map(|i| [(i % across) as f64 * step, (i / across) as f64 * step]).collect();
    let pieces = vec![
        Piece::new("eggRing", top, at.iter().map(|c| Place::flat([c[0], c[1], up])).collect()),
        Piece::new("eggFoot", a, at.iter().map(|c| Place::front([c[0], c[1] + t / 2.0, 0.0])).collect()),
        Piece::new("eggFoot", b, at.iter().map(|c| Place::side([c[0] - t / 2.0, c[1], 0.0])).collect()),
    ];
    Ok(Stand { pieces, text: None, size: [2.0 * big, 2.0 * big, o.h] })
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), nx: 3, ny: 2, hole: 38.0, gap: 14.0, h: 55.0, named: false, edge: "round".into(), t: 4.0, play: 0.15, tool: 0.0 };
    if kind == "cup" { Opts { nx: 4, h: 52.0, ..o } } else { o }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn check(o: &Opts) -> Stand {
        let s = stand(o).unwrap();
        let name = format!("{} {} {} {}", o.kind, o.nx, o.ny, o.t);
        assert_eq!(clash(&s.pieces, o.t, 0.03), None, "{name}");
        for p in &s.pieces {
            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
            let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
            assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
            for l in &p.lines {
                assert!(l.pts.iter().all(|q| inside(&p.area, q[0], q[1])), "{name}");
            }
        }
        if let Some((i, q)) = s.text {
            assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
        }
        s
    }
    #[test]
    fn every_egg_stand_goes_together() {
        for kind in KINDS {
            for (nx, ny, h, named, t, tool) in [(3, 2, 55.0, false, 4.0, 0.0), (1, 1, 50.0, true, 3.0, 0.0), (6, 2, 70.0, true, 6.0, 3.0), (4, 3, 60.0, true, 9.0, 6.0), (6, 1, 45.0, false, 3.0, 0.0)] {
                for edge in EDGES {
                    let s = check(&Opts { nx, ny, h, named, t, tool, edge: edge.into(), ..defaults(kind) });
                    assert_eq!(s.text.is_some(), kind == "hen" || (kind == "bench" && named), "{kind} {nx}");
                }
            }
            assert!(stand(&Opts { h: 20.0, ..defaults(kind) }).is_err());
        }
    }
    /// unter jedem Loch ist Platz für die Spitze eines Eis: ein Ei als Ellipsoid 44 × 57 im Loch berührt kein anderes Teil
    #[test]
    fn a_real_egg_has_room() {
        for kind in KINDS {
            for (nx, ny, t, named) in [(3, 2, 4.0, false), (2, 1, 9.0, false), (1, 1, 3.0, false), (3, 1, 4.0, true)] {
                let o = Opts { nx, ny, t, h: 60.0, named, ..defaults(kind) };
                let s = stand(&o).unwrap();
                let top = &s.pieces[if kind == "hen" { 1 } else { 0 }];
                // Löcher finden: Mitte jedes runden Lochs in der Größe des Eis
                let mut eggs: Vec<[f64; 3]> = vec![];
                for a in &top.at {
                    for h in top.area[0][1..].iter() {
                        let b = span(&vec![vec![h.clone()]]);
                        if (b[2] - b[0] - o.hole).abs() < 0.1 && (b[3] - b[1] - o.hole).abs() < 0.1 {
                            eggs.push(a.at((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, t));
                        }
                    }
                }
                assert_eq!(eggs.len(), if kind == "cup" { nx } else { nx * ny }, "{kind}");
                // wo das Ei so dick ist wie das Loch, liegt es an der Oberkante an
                let (r, l) = (22.0f64, 28.5f64);
                let lift = l * (1.0 - (o.hole / 2.0 / r).powi(2)).sqrt();
                for p in s.pieces.iter().filter(|p| p.name != top.name) {
                    for a in &p.at {
                        for c in &eggs {
                            for i in 0..14 {
                                for j in 0..24 {
                                    let (u, v) = (i as f64 / 14.0 * std::f64::consts::FRAC_PI_2, j as f64 / 24.0 * std::f64::consts::TAU);
                                    let q = [c[0] + r * u.cos() * v.cos(), c[1] + r * u.cos() * v.sin(), c[2] + lift - l * u.sin()];
                                    let b = a.back(q);
                                    assert!(!(b[2] > 0.0 && b[2] < t && inside(&p.area, b[0], b[1])), "{kind} {nx} {t} {}: {q:?}", p.name);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    /// von Hand: Loch 38, Abstand 14: Mitten alle 52; am Rand 19 + 6 + 4 + 8 = 37, hinten und vorn mit Leiste 41
    #[test]
    fn a_bench_by_hand() {
        let s = stand(&defaults("bench")).unwrap();
        assert_eq!(s.size, [2.0 * 37.0 + 104.0, 2.0 * 41.0 + 52.0, 55.0]);
        assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 5);
    }
}
