//! WAND-SKULPTUR AUS GEDREHTEN RINGEN: Ringe, die ineinander aus einer Platte geschnitten werden, jeder ein Stück weiter
//! gedreht und auf einer eigenen Höhe. Zwei gekreuzte Leisten mit Stufen tragen sie. Die Stufen werden so gerechnet, dass
//! die Leiste unter jedem Ring höchstens so hoch ist, wie er liegt – auch dort, wo gedrehte Ringe übereinander reichen.
use crate::contours::{all_but, ALL};
use crate::flatkit::{area_of, circle, closed, cut, rect, slot, soften, XY};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub const SHAPES: [&str; 4] = ["polygon", "flower", "star", "square"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; ALL.len() - 2] = all_but(&["flower", "star"]);
pub const HEIGHTS: [&str; 3] = ["in", "out", "wave"];
/// so breit soll ein Ring auf jeder Leiste mindestens liegen
pub const MIN_SEAT: f64 = 2.0;
/// Luft neben einer Stufe
const AIR: f64 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// Ecken, Blätter oder Zacken
    pub corners: usize,
    pub size: f64,
    pub rings: usize,
    pub width: f64,
    pub gap: f64,
    /// Drehung von Ring zu Ring in Grad
    pub twist: f64,
    pub t: f64,
    pub play: f64,
    pub heights: String,
    pub step: f64,
    /// Höhe der niedrigsten Stufe über der Wand
    pub low: f64,
    /// innerstes Teil ohne Loch
    pub solid: bool,
    pub tool: f64,
}

#[derive(Clone, Debug)]
pub struct Ring {
    pub area: Multi,
    pub turn: f64,
    /// Unterseite über der Wand
    pub z: f64,
    /// schmalste Auflage auf den vier Armen
    pub seat: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Art {
    pub rings: Vec<Ring>,
    /// zwei Leisten: x entlang der Leiste (Mitte 0), y von der Wand weg
    pub bars: Vec<Multi>,
    /// Drehung der Leisten auf der Wand
    pub bar_turn: [f64; 2],
}

fn outline(o: &Opts) -> Vec<XY> {
    if let Some(r) = MORE.contains(&o.shape.as_str()).then(|| crate::contours::contour(&o.shape, o.size)).flatten() {
        return soften(&r, 0.0, o.tool / 2.0 + 0.1);
    }
    let r = o.size / 2.0;
    let n = if o.shape == "square" { 4 } else { o.corners.clamp(3, 24) };
    let at = |a: f64, r: f64| [r * a.cos(), r * a.sin()];
    let up = PI / 2.0;
    match o.shape.as_str() {
        "flower" => {
            let k = crate::flatkit::steps(r).max(n * 24);
            (0..k).map(|i| 2.0 * PI * i as f64 / k as f64).map(|a| at(a + up, r * (0.86 + 0.14 * (n as f64 * a).cos()))).collect()
        }
        "star" => {
            let p: Vec<XY> = (0..2 * n).map(|i| at(up + PI * i as f64 / n as f64, if i % 2 == 0 { r } else { r * 0.72 })).collect();
            soften(&p, (r * 0.04).max(1.0), (r * 0.04).max(o.tool / 2.0 + 0.1))
        }
        _ => {
            let turn = if n == 4 { up + PI / 4.0 } else { up };
            let p: Vec<XY> = (0..n).map(|i| at(turn + 2.0 * PI * i as f64 / n as f64, r)).collect();
            soften(&p, (r * 0.03).max(1.0), 0.0)
        }
    }
}
/// Radius der Kontur in Richtung `a` (die Formen sind sternförmig um die Mitte)
fn reach(ring: &[XY], a: f64) -> f64 {
    let (c, s) = (a.cos(), a.sin());
    let mut best: f64 = 0.0;
    for (i, p) in ring.iter().enumerate() {
        let q = ring[(i + 1) % ring.len()];
        // Lage quer zum Strahl
        let (d, e) = (p[1] * c - p[0] * s, q[1] * c - q[0] * s);
        if (d <= 0.0) != (e <= 0.0) {
            let t = d / (d - e);
            best = best.max((p[0] + (q[0] - p[0]) * t) * c + (p[1] + (q[1] - p[1]) * t) * s);
        }
    }
    best
}
fn biggest(v: Vec<Vec<XY>>) -> Option<Vec<XY>> {
    v.into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()))
}
/// Stufe jedes Rings: 0 = niedrigste
fn level(o: &Opts, i: usize) -> usize {
    match o.heights.as_str() {
        "out" => o.rings - 1 - i,
        // auf und ab, Nachbarn liegen immer eine Stufe auseinander
        "wave" => {
            let p = 4;
            let k = i % (2 * p);
            if k <= p { k } else { 2 * p - k }
        }
        _ => i,
    }
}

/// Höhe der Leiste entlang eines Arms: (von, bis, Höhe), von der Mitte nach außen; dazu die Auflage jedes Rings.
/// `on` = (innen, außen, Höhe der Unterseite) je Ring auf diesem Arm
fn arm(on: &[[f64; 3]], mid: f64) -> (Vec<[f64; 3]>, Vec<f64>) {
    let end = on.iter().map(|r| r[1]).fold(0.0, f64::max) - 1.5;
    let mut at: Vec<f64> = on.iter().flat_map(|r| [r[0], r[0] - AIR, r[1], r[1] + AIR]).filter(|x| *x > 0.0 && *x < end).collect();
    at.extend([0.0, end]);
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let mut out: Vec<[f64; 3]> = vec![];
    for p in at.windows(2) {
        let m = (p[0] + p[1]) / 2.0;
        let h = on.iter().filter(|r| m > r[0] - AIR && m < r[1] + AIR).map(|r| r[2]).fold(f64::MAX, f64::min);
        // zwischen zwei Ringen: so hoch wie der niedrigere Nachbar
        let h = if h < f64::MAX {
            h
        } else {
            let near = |f: &dyn Fn(&&[f64; 3]) -> bool, d: &dyn Fn(&[f64; 3]) -> f64| on.iter().filter(f).min_by(|a, b| d(a).total_cmp(&d(b))).map(|r| r[2]);
            let (i, a) = (near(&|r| r[1] <= m, &|r| m - r[1]), near(&|r| r[0] >= m, &|r| r[0] - m));
            i.map_or(mid, |i| i).min(a.unwrap_or(f64::MAX))
        };
        match out.last_mut() {
            Some(l) if (l[2] - h).abs() < 1e-9 => l[1] = p[1],
            _ => out.push([p[0], p[1], h]),
        }
    }
    // schmale Zacken brechen ab: auf die Höhe des höheren Nachbarn stutzen
    while let Some((i, h)) = (0..out.len()).find_map(|i| {
        let near = [i.checked_sub(1).map(|k| out[k][2]), out.get(i + 1).map(|p| p[2])];
        let h = near.into_iter().flatten().fold(0.0, f64::max);
        // ganz innen geht die Leiste auf der anderen Seite weiter
        (i > 0 && out[i][1] - out[i][0] < MIN_SEAT && out[i][2] > h + 1e-9).then_some((i, h))
    }) {
        out[i][2] = h;
        out.dedup_by(|b, a| {
            let same = (a[2] - b[2]).abs() < 1e-9;
            if same {
                a[1] = b[1];
            }
            same
        });
    }
    let seat = on.iter().map(|r| out.iter().filter(|p| (p[2] - r[2]).abs() < 1e-9).map(|p| (p[1].min(r[1]) - p[0].max(r[0])).max(0.0)).sum()).collect();
    (out, seat)
}

pub fn art(o: &Opts) -> Result<Art, String> {
    let base = outline(o);
    let mut rings: Vec<(Vec<XY>, Option<Vec<XY>>)> = vec![];
    for i in 0..o.rings {
        let d = i as f64 * (o.width + o.gap);
        let Some(a) = (if i == 0 { Some(base.clone()) } else { biggest(offset_polygon(&base, -d, 0.01)) }) else { break };
        let b = biggest(offset_polygon(&base, -d - o.width, 0.01)).filter(|b| b.len() > 2 && reach(b, 0.0) > 1.0);
        // ist innen kein Platz mehr für ein Loch, wird es das letzte, volle Teil
        let last = b.is_none() || (o.solid && i + 1 == o.rings);
        if a.len() < 3 || reach(&a, 0.0) < 3.0 {
            break;
        }
        rings.push((a, if last { None } else { b }));
        if last {
            break;
        }
    }
    let n = rings.len();
    if n == 0 {
        return Ok(Art::default());
    }
    let count = Opts { rings: n, ..o.clone() };
    let z: Vec<f64> = (0..n).map(|i| o.low + level(&count, i) as f64 * o.step).collect();
    let turn: Vec<f64> = (0..n).map(|i| i as f64 * o.twist.to_radians()).collect();
    let mut out = Art { bar_turn: [PI / 2.0, 0.0], ..Default::default() };
    let mut seat = vec![f64::MAX; n];
    // Mitte: unter einem Loch etwas tiefer, damit man die Leisten weniger sieht
    let mid = if rings[n - 1].1.is_none() { z[n - 1] } else { (z[n - 1] - o.t).max(o.low.min(z[n - 1])) };
    let gap = o.t + o.play;
    for (k, dir) in out.bar_turn.iter().enumerate() {
        let mut top: Vec<XY> = vec![];
        let mut sides = vec![];
        for s in [0.0, PI] {
            let on: Vec<[f64; 3]> = rings.iter().enumerate().map(|(i, (a, b))| [b.as_ref().map_or(0.0, |b| reach(b, dir + s - turn[i])), reach(a, dir + s - turn[i]), z[i]]).collect();
            let (p, got) = arm(&on, mid);
            seat.iter_mut().zip(got).for_each(|(a, b)| *a = a.min(b));
            sides.push(p);
        }
        // oben von rechts außen nach links außen, dann unten zurück
        for p in sides[0].iter().rev() {
            top.extend([[p[1], p[2]], [p[0], p[2]]]);
        }
        for p in &sides[1] {
            top.extend([[-p[0], p[2]], [-p[1], p[2]]]);
        }
        let (r, l) = (top[0][0], top[top.len() - 1][0]);
        top.extend([[l, 0.0], [r, 0.0]]);
        top.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
        // Punkte auf einer Geraden weg
        let ring = crate::polyoffset::simplify_polygon(&top, 1e-6);
        // Kreuzung: die senkrechte Leiste oben, die waagerechte unten eingeschnitten
        let half = mid / 2.0;
        let notch = if k == 0 { slot(-gap / 2.0, half - 0.1, gap / 2.0, mid + 50.0, o.tool, [true, true, false, false]) } else { slot(-gap / 2.0, -50.0, gap / 2.0, half + 0.1, o.tool, [false, false, true, true]) };
        let mut holes = vec![area_of(notch)];
        if k == 0 {
            // Loch für einen Draht zum Aufhängen, im oberen Arm
            holes.push(area_of(circle([(r * 0.55).max(gap * 2.0), o.low / 2.0], (o.low / 5.0).clamp(1.2, 2.5))));
        }
        out.bars.push(cut(area_of(ring), &holes)?);
    }
    for (i, (a, b)) in rings.into_iter().enumerate() {
        let mut p = vec![closed(a)];
        p.extend(b.map(closed));
        out.rings.push(Ring { area: vec![p], turn: turn[i], z: z[i], seat: seat[i] });
    }
    Ok(out)
}
/// Ring um die Mitte gedreht
pub fn turned(m: &Multi, a: f64) -> Multi {
    let (s, c) = a.sin_cos();
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c]).collect()).collect()).collect()
}
/// Umriss einer Leiste von vorn, für die Schablone
pub fn bar_front(o: &Opts, bar: &Multi, a: f64) -> Multi {
    let b = crate::flatkit::span(bar);
    turned(&rect(b[0], -o.t / 2.0, b[2], o.t / 2.0), a)
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { shape: "polygon".into(), corners: 6, size: 280.0, rings: 8, width: 10.0, gap: 3.0, twist: 6.0, t: 4.0, play: 0.15, heights: "in".into(), step: 6.0, low: 12.0, solid: true, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, wood};
    use crate::polyclip::{run, Op};

    fn inside(m: &Multi, x: f64, y: f64) -> bool {
        m.iter().flatten().filter(|r| crate::polyoffset::point_in_poly(x, y, r)).count() % 2 == 1
    }

    #[test]
    fn rings_lie_inside_each_other_with_the_gap() {
        for shape in SHAPES {
            let o = Opts { shape: shape.into(), ..defaults() };
            let a = art(&o).unwrap();
            assert_eq!(a.rings.len(), 8, "{shape}");
            for p in a.rings.windows(2) {
                // nichts gemeinsam, und mit der Lücke noch immer nichts
                let hit = run(Op::Intersection, &[p[0].area.clone(), p[1].area.clone()]).unwrap();
                assert!(wood(&hit) < 1e-6);
                let near = offset_polygon(&p[1].area[0][0], o.gap - 0.05, 0.01);
                let hit = run(Op::Intersection, &[p[0].area.clone(), area_of(near[0].clone())]).unwrap();
                assert!(wood(&hit) < 0.5, "{shape} {}", wood(&hit));
            }
            assert_eq!((a.rings[0].area[0].len(), a.rings[7].area[0].len()), (2, 1), "das letzte ist voll");
        }
    }

    /// Schnitt durch die fertige Skulptur: Die Leisten stecken in keinem Ring, und jeder Ring liegt auf allen Armen auf
    #[test]
    fn bars_carry_every_ring_and_never_run_into_one() {
        for shape in SHAPES {
            for heights in HEIGHTS {
                for twist in [0.0, 6.0, -11.0] {
                    let o = Opts { shape: shape.into(), heights: heights.into(), twist, ..defaults() };
                    let a = art(&o).unwrap();
                    assert_eq!(a.bars.len(), 2);
                    for (bar, turn) in a.bars.iter().zip(a.bar_turn) {
                        assert_eq!(bar.len(), 1, "{shape} {heights} {twist}: Leiste ein Stück");
                        // keine Zacken, die abbrechen: jede Stufe nach oben ist breit genug
                        let r = &bar[0][0];
                        for q in r.windows(4) {
                            let up = q[1][1] - q[0][1] > 0.5 && q[2][1] - q[3][1] > 0.5;
                            assert!(!up || (q[1][0] - q[2][0]).abs() >= MIN_SEAT - 1e-6, "{shape} {heights} {twist}: {q:?}");
                        }
                        let b = span(bar);
                        for r in &a.rings {
                            let m = turned(&r.area, r.turn);
                            let mut x = b[0] + 0.05;
                            while x < b[2] {
                                let q = [x * turn.cos(), x * turn.sin()];
                                // knapp über der Unterseite des Rings darf kein Holz der Leiste sein
                                if inside(&m, q[0], q[1]) {
                                    assert!(!inside(bar, x, r.z + 0.1), "{shape} {heights} {twist}: {x}");
                                }
                                x += 0.37;
                            }
                        }
                    }
                }
            }
        }
        let a = art(&defaults()).unwrap();
        assert!(a.rings.iter().all(|r| r.seat > MIN_SEAT), "{:?}", a.rings.iter().map(|r| r.seat).collect::<Vec<_>>());
        // Höhen: 12, 18 … 54; Sechseck mit Spitze oben: Höhe 280 minus Rundung
        assert_eq!((a.rings[0].z, a.rings[7].z), (12.0, 54.0));
    }

    /// Herz und Co. werden innen schmaler: dort ist früher Schluss, aber jeder Ring liegt auf
    #[test]
    fn the_other_outlines_are_carried_too() {
        for shape in MORE {
            for heights in HEIGHTS {
                for (twist, tool) in [(0.0, 0.0), (6.0, 0.0), (-9.0, 3.0)] {
                    let o = Opts { shape: shape.into(), heights: heights.into(), twist, tool, ..defaults() };
                    let a = art(&o).unwrap();
                    assert!(a.rings.len() >= 4, "{shape}: {}", a.rings.len());
                    for p in a.rings.windows(2) {
                        let hit = run(Op::Intersection, &[p[0].area.clone(), p[1].area.clone()]).unwrap();
                        assert!(wood(&hit) < 1e-6, "{shape}");
                    }
                    for (bar, turn) in a.bars.iter().zip(a.bar_turn) {
                        assert_eq!(bar.len(), 1, "{shape} {heights} {twist}");
                        let b = span(bar);
                        for r in &a.rings {
                            let m = turned(&r.area, r.turn);
                            for k in 1..((b[2] - b[0]) / 0.7) as usize {
                                let x = b[0] + 0.7 * k as f64;
                                if inside(&m, x * turn.cos(), x * turn.sin()) {
                                    assert!(!inside(bar, x, r.z + 0.1), "{shape} {heights} {twist}: {x}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_two_bars_slide_into_each_other() {
        for tool in [0.0, 3.0] {
            let o = Opts { tool, ..defaults() };
            let a = art(&o).unwrap();
            // in der Mitte: jede Leiste etwa halb so hoch, zusammen nicht mehr als die Höhe
            let h = |m: &Multi| (0..2000).filter(|i| inside(m, 0.0, *i as f64 * 0.05)).count() as f64 * 0.05;
            let (u, v) = (h(&a.bars[0]), h(&a.bars[1]));
            assert!((u - 26.9).abs() < 0.5 + tool && (v - 26.9).abs() < 0.5 + tool && u + v < 54.0, "{u} {v}");
            // Draht-Loch nur in der ersten
            assert_eq!((a.bars[0][0].len(), a.bars[1][0].len()), (2, 1));
        }
    }

    #[test]
    fn too_many_rings_stop_in_the_middle() {
        let a = art(&Opts { rings: 40, size: 100.0, ..defaults() }).unwrap();
        assert!(a.rings.len() < 6 && a.rings.last().unwrap().area[0].len() == 1);
        let l: Vec<usize> = (0..10).map(|i| level(&Opts { heights: "wave".into(), ..defaults() }, i)).collect();
        assert_eq!(l, [0, 1, 2, 3, 4, 3, 2, 1, 0, 1]);
    }
}
