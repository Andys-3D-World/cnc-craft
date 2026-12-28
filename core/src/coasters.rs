//! UNTERSETZER MIT HALTER: gleiche Scheiben mit Motiv, Name oder Lochmuster und ein Ständer aus Bodenplatte und vier Pfosten.
//! Die Pfosten stehen in der Mitte der Seiten, an den Ecken greift man den Stapel heraus.
//! Mitte der Scheibe = (0, 0). Welt wie in kit.rs, der Stapel steht auf z = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tenons, with_tenons, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 4] = ["round", "square", "hex", "octagon"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; 15] = ["heart", "flower", "clover", "star", "sun", "leaf", "drop", "cloud", "egg", "apple", "shield", "house", "tree", "cat", "bear"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    pub size: f64,
    pub t: f64,
    pub n: usize,
    pub radius: f64,
    /// geritzte Linie am Rand
    pub ring: bool,
    /// Lochmuster statt Gravur: Größe und Steg
    pub open: bool,
    pub hole: f64,
    pub web: f64,
    pub holder: bool,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Set {
    pub pieces: Vec<Piece>,
    /// Feld für Motiv oder Name auf einer Scheibe: halbe Breite, halbe Höhe
    pub field: XY,
    pub holes: usize,
    /// Höhe des Ständers mit Pfosten
    pub high: f64,
}

/// Umriss, `s` = Breite über die Seiten
fn outline(shape: &str, s: f64, radius: f64) -> Vec<XY> {
    let r = s / 2.0;
    let poly = |n: usize| -> Vec<XY> {
        let step = 2.0 * PI / n as f64;
        let big = r / (step / 2.0).cos();
        let p: Vec<XY> = (0..n).map(|i| (i as f64 + 0.5) * step - PI / 2.0).map(|a| [big * a.cos(), big * a.sin()]).collect();
        if radius > 0.0 { soften(&p, radius.min(r * 0.8), 0.0) } else { p }
    };
    match shape {
        "square" => round_rect(-r, -r, r, r, radius.min(r * 0.95)),
        "hex" => poly(6),
        "octagon" => poly(8),
        "round" => circle([0.0, 0.0], r),
        id => crate::contours::contour(id, s).unwrap_or_else(|| circle([0.0, 0.0], r)),
    }
}

/// Umriss `d` vom Rand nach innen
fn inner(o: &Opts, d: f64) -> Vec<XY> {
    if SHAPES.contains(&o.shape.as_str()) {
        return outline(&o.shape, o.size - 2.0 * d, (o.radius - d).max(0.0));
    }
    let big = |p: &Vec<XY>| crate::polyoffset::polygon_area(p).abs();
    crate::polyoffset::offset_polygon(&outline(&o.shape, o.size, 0.0), -d, 0.005).into_iter().max_by(|a, b| big(a).total_cmp(&big(b))).map(tidy).unwrap_or_default()
}
/// Wo ein Pfosten die Form berührt: die äußersten Stellen entlang einer Seite, `w` = Breite des Pfostens. Ein Herz hat oben zwei
fn touches(ring: &[XY], axis: usize, sign: f64, w: f64) -> Vec<f64> {
    let far = ring.iter().map(|q| sign * q[axis]).fold(f64::MIN, f64::max);
    let mut at: Vec<f64> = ring.iter().filter(|q| sign * q[axis] > far - 0.3).map(|q| q[1 - axis]).collect();
    at.sort_by(f64::total_cmp);
    let mut runs: Vec<XY> = vec![];
    for v in at {
        match runs.last_mut() {
            Some(r) if v - r[1] < 1.2 * w => r[1] = v,
            _ => runs.push([v, v]),
        }
    }
    let (lo, hi) = ring.iter().fold((f64::MAX, f64::MIN), |b, q| (b.0.min(q[1 - axis]), b.1.max(q[1 - axis])));
    runs.iter().map(|r| ((r[0] + r[1]) / 2.0).clamp(lo + w / 2.0, (hi - w / 2.0).max(lo + w / 2.0))).collect()
}

/// `tiles`: Formen für das Lochmuster (Ø 1), im Wechsel gesetzt
pub fn coasters(o: &Opts, tiles: &[Vec<XY>]) -> Result<Set, String> {
    let mut out = Set::default();
    let r = o.size / 2.0;
    let rim = (o.size * 0.06).max(3.0);
    // Quadrat im Kreis: so weit darf Schrift in die Ecken
    let plain = SHAPES.contains(&o.shape.as_str());
    // bei den anderen Formen zählt der größte Kreis um die Mitte
    let q = if plain { r } else { crate::motifs::gap(&outline(&o.shape, o.size, 0.0), [0.0; 2]) };
    out.field = if o.shape == "square" { [r - 2.2 * rim, r - 2.2 * rim] } else { [(q - 1.6 * rim) * 0.86, (q - 1.6 * rim) * 0.5] };
    let mut disc = area_of(outline(&o.shape, o.size, o.radius));
    if o.open && !tiles.is_empty() {
        let inside = inner(o, rim);
        let ok = |q: &XY| within(&inside, *q);
        let (p, d) = (o.hole + o.web, o.hole);
        let row = p * 3f64.sqrt() / 2.0;
        let k = (r / row).ceil() as i64 + 1;
        let mut cuts: Vec<Multi> = vec![];
        for j in -k..=k {
            for i in -k..=k {
                let c = [i as f64 * p + if j.rem_euclid(2) == 1 { p / 2.0 } else { 0.0 }, j as f64 * row];
                let ring: Vec<XY> = circle(c, d / 2.0);
                if !ring.iter().all(ok) {
                    continue;
                }
                let s: Vec<XY> = tiles[(i + 2 * j).rem_euclid(tiles.len() as i64) as usize].iter().map(|q| [c[0] + d * q[0], c[1] + d * q[1]]).collect();
                cuts.push(area_of(if o.tool > 0.0 { soften(&s, o.tool / 2.0, 0.0) } else { s }));
            }
        }
        out.holes = cuts.len();
        disc = plate(disc, &cuts)?;
    }
    let one_area = disc.clone();
    let mut one = Piece::new("coaster", disc, (0..o.n.max(1)).map(|i| Place::flat([0.0, 0.0, i as f64 * o.t])).collect());
    if o.ring {
        let q = rim * 0.55;
        one.lines.push(ScoreLine { pts: inner(o, q), closed: true });
    }
    out.pieces.push(one);
    if o.holder {
        let t = o.t;
        // Pfosten 1 mm vom Stapel weg und eine halbe Scheibe niedriger, damit man die oberste greifen kann
        let b = crate::flatkit::span(&one_area);
        // das Sechseck ist über die Ecken breiter als über die Seiten
        let (gx, gy) = (b[2] + 1.0, b[3] + 1.0);
        let stack = o.n.max(1) as f64 * t;
        let high = (stack - 0.5 * t).max(3.0 * t).max(12.0);
        let w = (o.size * 0.3).max(5.0 * t);
        let at = [[w * 0.2, w * 0.8]];
        let post = {
            let body = area_of(soften(&[[0.0, -0.6], [w, -0.6], [w, high], [0.0, high]], (w * 0.3).min(high * 0.5), 0.0));
            let body = crate::polyclip::run(crate::polyclip::Op::Union, &[body, rect(0.0, 0.0, w, high * 0.5)])?;
            let body = crate::flatkit::cut(body, &[rect(-1.0, -5.0, w + 1.0, 0.0)])?;
            with_tenons(body, &tenons([0.0, 0.0], [w, 0.0], &at, t), o.tool)?
        };
        let e = t + (1.5 * t).max(6.0);
        let (hx, hy) = (gx + e, gy + e);
        let mut slots: Vec<Multi> = vec![];
        if !plain {
            // Pfosten dort, wo die Form den Rahmen berührt; so rutscht der Stapel nach keiner Seite
            let ring = outline(&o.shape, o.size, 0.0);
            let (x0, y0, x1, y1) = (b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0);
            let mut places = vec![];
            for (axis, sign, edge) in [(1, -1.0, y0), (0, 1.0, x1), (1, 1.0, y1), (0, -1.0, x0)] {
                for c in touches(&ring, axis, sign, w) {
                    let from = c - w / 2.0;
                    slots.extend(mortises(if axis == 1 { [from, edge + sign * t / 2.0] } else { [edge + sign * t / 2.0, from] }, axis == 0, &at, t, o.play, o.tool));
                    places.push(match (axis, sign > 0.0) {
                        (1, false) => Place { o: [from, edge, 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
                        (0, true) => Place { o: [edge, from, 0.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] },
                        (1, true) => Place { o: [from + w, edge, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
                        _ => Place { o: [edge, from + w, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] },
                    });
                }
            }
            let base = plate(area_of(round_rect(x0 - e, y0 - e, x1 + e, y1 + e, (hy * 0.2).max(4.0))), &slots)?;
            out.pieces.push(Piece::new("coasterBase", base, vec![Place::flat([0.0, 0.0, -t])]));
            out.pieces.push(Piece::new("coasterPost", post, places));
            out.high = high + t;
            return Ok(out);
        }
        for s in [-1.0, 1.0] {
            slots.extend(mortises([-w / 2.0, s * (gy + t / 2.0)], false, &at, t, o.play, o.tool));
            slots.extend(mortises([s * (gx + t / 2.0), -w / 2.0], true, &at, t, o.play, o.tool));
        }
        let base = plate(area_of(round_rect(-hx, -hy, hx, hy, (hy * 0.2).max(4.0))), &slots)?;
        // Oberseite der Pfosten nach außen
        let places = vec![
            Place { o: [-w / 2.0, -gy, 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
            Place { o: [gx, -w / 2.0, 0.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] },
            Place { o: [w / 2.0, gy, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
            Place { o: [-gx, w / 2.0, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] },
        ];
        out.pieces.push(Piece::new("coasterBase", base, vec![Place::flat([0.0, 0.0, -t])]));
        out.pieces.push(Piece::new("coasterPost", post, places));
        out.high = high + t;
    }
    Ok(out)
}
fn within(ring: &[XY], q: XY) -> bool {
    let n = ring.len();
    (0..n).filter(|i| { let (a, b) = (ring[*i], ring[(i + 1) % n]); (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] }).count() % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { shape: "round".into(), size: 95.0, t: 4.0, n: 6, radius: 8.0, ring: true, open: false, hole: 9.0, web: 3.0, holder: true, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_set_fits_its_holder() {
        for shape in SHAPES {
            for (size, t, n, tool) in [(95.0, 4.0, 6, 0.0), (100.0, 3.0, 4, 0.0), (120.0, 6.0, 2, 3.0), (80.0, 3.0, 12, 0.0)] {
                for open in [false, true] {
                    let o = Opts { shape: shape.into(), size, t, n, tool, open, ..defaults() };
                    let s = coasters(&o, &[circle([0.0, 0.0], 0.5)]).unwrap();
                    let name = format!("{shape} {size} {t} {open}");
                    assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), n + 5, "{name}");
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    let b = span(&s.pieces[0].area);
                    // über die Seiten gemessen, das Sechseck ist über die Ecken breiter
                    assert!((b[3] - b[1] - size).abs() < 0.02, "{name}: {b:?}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                    }
                    assert_eq!(s.holes > 10, open, "{name}: {}", s.holes);
                }
            }
        }
    }
    /// von Hand: Scheibe 95, Pfosten 48,5 von der Mitte, Boden 48,5 + 4 + 6 = 58,5
    #[test]
    fn sizes_by_hand() {
        let s = coasters(&defaults(), &[]).unwrap();
        assert!((span(&s.pieces[1].area)[2] - 58.5).abs() < 1e-6);
        assert_eq!(s.pieces[2].at[0].o[1], -48.5);
        // Stapel 24 hoch, Pfosten 22, Boden 4
        assert_eq!(s.high, 26.0);
        // ohne Ständer nur die Scheiben
        assert_eq!(coasters(&Opts { holder: false, ..defaults() }, &[]).unwrap().pieces.len(), 1);
    }
    /// heart, cat, star …: every coaster keeps its size, and the posts really touch it on all four sides
    #[test]
    fn every_other_shape_fits_its_holder_too() {
        for shape in MORE {
            for (size, t, tool, open) in [(100.0, 4.0, 0.0, false), (100.0, 4.0, 0.0, true), (140.0, 6.0, 3.0, true)] {
                let o = Opts { shape: shape.into(), size, t, tool, open, hole: 7.0, ..defaults() };
                let s = coasters(&o, &[circle([0.0, 0.0], 0.5)]).unwrap();
                let name = format!("{shape} {size} {open}");
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                let b = span(&s.pieces[0].area);
                assert!(((b[2] - b[0]).max(b[3] - b[1]) - size).abs() < 0.02, "{name}: {b:?}");
                let posts = s.pieces[2].at.len();
                assert!((4..=9).contains(&posts), "{name}: {posts}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                }
                assert!(!open || s.holes > 5, "{name}: {}", s.holes);
                assert!(s.field[0] > 0.13 * size, "{name}: {:?}", s.field);
            }
        }
    }
}
