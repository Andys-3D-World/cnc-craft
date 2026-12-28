//! WANDUHR: Zifferblatt in einer von fünf Formen, Zahlen, Striche oder Punkte graviert oder durchgeschnitten, auf Wunsch ein Kranz
//! aus Motiven. Dahinter Abstandsringe um das Uhrwerk, damit die Uhr an der Wand nicht auf ihm aufliegt.
//! Mitte des Zifferblatts = (0, 0), y nach oben.
use crate::flatkit::{area_of, circle, cut, moved, round_rect, soften, span, thinnest, XY};
use crate::kit::{Piece, Place};
use crate::letterstencil::hold;
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use std::f64::consts::{PI, TAU};

pub const SHAPES: [&str; 5] = ["round", "square", "twelve", "wave", "sun"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; 13] = ["hexagon", "octagon", "heart", "flower", "clover", "star", "cloud", "egg", "apple", "shield", "house", "cat", "bear"];
pub const MARKS: [&str; 3] = ["none", "strokes", "dots"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    pub d: f64,
    pub t: f64,
    pub radius: f64,
    /// Höhe der Zahlen in mm; Striche oder Punkte statt oder neben den Zahlen
    pub num_h: f64,
    pub marks: String,
    pub minutes: bool,
    /// Zahlen und Striche durchschneiden, Breite der Stege
    pub open: bool,
    pub link: f64,
    /// Loch für das Gewinde, Kante des Uhrwerks, Ringe dahinter
    pub hole: f64,
    pub movement: f64,
    pub layers: usize,
    /// Motive im Kranz (Ø 1), Material dazwischen
    pub motifs: Vec<Vec<XY>>,
    pub web: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Clock {
    pub pieces: Vec<Piece>,
    /// Größe eines Motivs im Kranz (0 = keins passt)
    pub motif: f64,
    /// Zahlen stoßen aneinander oder an die Mitte
    pub tight: bool,
    pub loose: usize,
    pub thin: Option<(f64, XY)>,
    pub wide: f64,
}

fn at(r: f64, a: f64) -> XY {
    // a = 0 oben, im Uhrzeigersinn
    [r * a.sin(), r * a.cos()]
}
/// Umriss; `r` = Abstand, bis zu dem das Zifferblatt überall reicht
fn outline(shape: &str, r: f64, radius: f64) -> Vec<XY> {
    let n = 720;
    let wavy = |high: f64| -> Vec<XY> { (0..n).map(|i| TAU * i as f64 / n as f64).map(|a| at(r + high * (0.5 + 0.5 * (12.0 * a).cos()), a)).collect() };
    match shape {
        "square" => round_rect(-r, -r, r, r, radius.min(r * 0.9)),
        "twelve" => {
            // die Ecken zwischen den Stunden, die Seiten bei den Stunden
            let big = r / (PI / 12.0).cos();
            let p: Vec<XY> = (0..12).map(|i| at(big, -(i as f64 + 0.5) * PI / 6.0)).collect();
            if radius > 0.0 { soften(&p, radius.min(big * 0.5), 0.0) } else { p }
        }
        "wave" => wavy(r * 0.09),
        "sun" => {
            let p: Vec<XY> = (0..24).map(|i| at(if i % 2 == 0 { r * 1.22 } else { r }, -(i as f64) * PI / 12.0)).collect();
            soften(&p, (r * 0.02).max(1.0), (r * 0.02).max(1.0))
        }
        // Herz, Apfel, Katze …: ringsum über das Zifferblatt hinaus
        id => crate::contours::around(id, r).unwrap_or_else(|| circle([0.0, 0.0], r)),
    }
}
fn turned(m: &Multi, a: f64) -> Multi {
    // im Uhrzeigersinn um die Mitte
    let (s, c) = a.sin_cos();
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * c + q[1] * s, -q[0] * s + q[1] * c]).collect()).collect()).collect()
}

/// `nums`: Stunde (1 … 12) und Fläche der Zahl in beliebiger Lage, alle in derselben Schriftgröße; `cap` = Höhe der Ziffern darin
pub fn clock(o: &Opts, nums: &[(usize, Multi)], cap: f64) -> Result<Clock, String> {
    let mut out = Clock::default();
    let full = o.d / 2.0;
    // Wellen und Strahlen gehen über das Zifferblatt hinaus, der Durchmesser gilt außen
    let r = match o.shape.as_str() {
        "wave" => full / 1.09,
        "sun" => full / 1.22,
        "twelve" => full * (PI / 12.0).cos(),
        id => crate::contours::contour(id, o.d).map_or(full, |q| crate::motifs::gap(&q, [0.0; 2])),
    };
    let rim = (r * 0.06).max(5.0).max(o.web);
    let mut top = r - rim;
    let mut lines: Vec<ScoreLine> = vec![];
    if o.minutes {
        let l = (r * 0.04).max(2.0);
        for i in (0..60).filter(|i| i % 5 != 0 || o.marks == "none") {
            let a = TAU * i as f64 / 60.0;
            let l = if i % 5 == 0 { 1.6 * l } else { l };
            lines.push(ScoreLine { pts: vec![at(top, a), at(top - l, a)], closed: false });
        }
        if o.marks == "none" {
            top -= 1.6 * l + rim * 0.5;
        }
    }
    // Striche und Punkte
    let mut marks: Vec<Multi> = vec![];
    if o.marks != "none" {
        // ohne Zahlen größer
        let big: f64 = if nums.is_empty() { 1.0 } else { 0.55 };
        let mut deep: f64 = 0.0;
        for i in 0..12 {
            let (a, main) = (PI / 6.0 * i as f64, i % 3 == 0);
            let m = if o.marks == "strokes" {
                let (w, l) = (r * if main { 0.055 } else { 0.035 } * big.max(0.7), r * if main { 0.2 } else { 0.14 } * big);
                deep = deep.max(l);
                area_of(round_rect(-w / 2.0, top - l, w / 2.0, top, (w * 0.25).max(o.tool / 2.0).min(w / 2.0)))
            } else {
                let q = r * if main { 0.05 } else { 0.032 } * big.max(0.7);
                deep = deep.max(2.0 * q);
                area_of(circle([0.0, top - r * 0.05 * big.max(0.7)], q))
            };
            marks.push(turned(&m, a));
        }
        top -= deep + rim * 0.6;
    }
    // Zahlen: alle auf einem Kreis, aufrecht
    let mut inner = top;
    if !nums.is_empty() {
        let k = o.num_h / cap.max(1e-6);
        let sized: Vec<(usize, Multi)> = nums.iter().map(|(h, m)| (*h, m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * k, q[1] * k]).collect()).collect()).collect())).collect();
        let half = |m: &Multi| -> XY { let b = span(m); [(b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0] };
        // so weit reicht eine Zahl nach außen: Abstand ihrer äußersten Ecke von der Mitte
        let ring = |rn: f64| sized.iter().all(|(h, m)| { let (c, s) = (at(rn, PI / 6.0 * *h as f64), half(m)); (c[0].abs() + s[0]).hypot(c[1].abs() + s[1]) <= top });
        let (mut lo, mut hi) = (0.0, top);
        for _ in 0..40 {
            let mid = (lo + hi) / 2.0;
            if ring(mid) { lo = mid } else { hi = mid }
        }
        let mut boxes: Vec<[f64; 4]> = vec![];
        for (h, m) in &sized {
            let (c, s, b) = (at(lo, PI / 6.0 * *h as f64), half(m), span(m));
            boxes.push([c[0] - s[0], c[1] - s[1], c[0] + s[0], c[1] + s[1]]);
            marks.push(moved(m, [c[0] - (b[0] + b[2]) / 2.0, c[1] - (b[1] + b[3]) / 2.0]));
            // nächste Stelle zur Mitte
            let near = |c: f64, s: f64| (c.abs() - s).max(0.0);
            inner = inner.min(near(c[0], s[0]).hypot(near(c[1], s[1])));
        }
        let gap = |a: &[f64; 4], b: &[f64; 4]| (b[0] - a[2]).max(a[0] - b[2]).max((b[1] - a[3]).max(a[1] - b[3]));
        out.tight = (0..boxes.len()).any(|i| (0..i).any(|j| gap(&boxes[i], &boxes[j]) < o.web));
    }
    // Uhrwerk und Abstandsring in der Mitte
    let m = o.movement + 2.0;
    let around = m / 2.0 * 2f64.sqrt() + (3.0 * o.t).clamp(8.0, 20.0);
    let core = if o.layers > 0 { around } else { m / 2.0 * 2f64.sqrt() };
    out.tight |= inner < core;
    if !o.motifs.is_empty() {
        let (lo, hi) = (core + o.web, inner - o.web);
        let mid = (lo + hi) / 2.0;
        // Platz nach innen und außen und zum Nachbarn
        let s = (hi - lo).min(2.0 * mid * (PI / 12.0).sin() - o.web);
        if s >= (3.0 * o.tool).max(6.0) {
            out.motif = s;
            for i in 0..12 {
                let p: Vec<XY> = o.motifs[i % o.motifs.len()].iter().map(|q| [q[0] * s, q[1] * s + mid]).collect();
                let p = if o.tool > 0.0 { soften(&p, o.tool / 2.0, 0.0) } else { p };
                marks.push(turned(&area_of(p), PI / 6.0 * i as f64));
            }
        }
    }
    let hole = area_of(circle([0.0, 0.0], (o.hole / 2.0).max(o.tool / 2.0)));
    let mut face = cut(area_of(outline(&o.shape, r, o.radius)), &[hole])?;
    let mut dial = Piece::new("clockFace", vec![], vec![Place::front([0.0, 0.0, 0.0])]);
    if o.open && !marks.is_empty() {
        face = cut(face, &marks)?;
        (face, _, out.loose) = hold(face, o.link, true, o.num_h.max(o.link * 4.0))?;
        out.thin = thinnest(&face);
    } else {
        dial.marks = marks.concat();
    }
    dial.lines = lines;
    dial.area = face;
    let b = span(&dial.area);
    out.wide = b[2] - b[0];
    out.pieces.push(dial);
    if o.layers > 0 {
        let h = m / 2.0;
        let ring = cut(area_of(circle([0.0, 0.0], around)), &[area_of(round_rect(-h, -h, h, h, (o.tool / 2.0 + 0.1).max(2.0)))])?;
        out.pieces.push(Piece::new("clockRing", ring, (1..=o.layers).map(|i| Place::front([0.0, i as f64 * o.t, 0.0])).collect()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::rect;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { shape: "round".into(), d: 300.0, t: 4.0, radius: 20.0, num_h: 26.0, marks: "none".into(), minutes: true, open: false, link: 2.5, hole: 10.0, movement: 56.0, layers: 2, motifs: vec![], web: 3.0, tool: 0.0 }
    }
    /// Zahlen aus Kästen: einstellig 5 × 10, zweistellig 11 × 10
    fn nums() -> Vec<(usize, Multi)> {
        (1..=12).map(|h| (h, if h < 10 { rect(0.0, 0.0, 5.0, 10.0) } else { [rect(0.0, 0.0, 5.0, 10.0), rect(6.0, 0.0, 11.0, 10.0)].concat() })).collect()
    }
    #[test]
    fn every_clock_is_one_plate_with_everything_on_it() {
        for shape in SHAPES {
            for marks in MARKS {
                for open in [false, true] {
                    for with in [false, true] {
                        for tool in [0.0, 3.0] {
                            let o = Opts { shape: shape.into(), marks: marks.into(), open, tool, motifs: vec![circle([0.0, 0.0], 0.5)], minutes: !open, num_h: 20.0, ..defaults() };
                            let c = clock(&o, &if with { nums() } else { vec![] }, 10.0).unwrap();
                            let name = format!("{shape} {marks} {open} {with} {tool}");
                            let f = &c.pieces[0];
                            assert_eq!((f.area.len(), c.loose, c.tight), (1, 0, false), "{name}");
                            assert!(c.motif > 6.0, "{name}: {}", c.motif);
                            // Zwölfeck: 300 über die Ecken, 289,8 über die Seiten
                            assert!((c.wide - if shape == "twelve" { 289.8 } else { 300.0 }).abs() < 3.2, "{name}: {}", c.wide);
                            for q in f.marks.iter().flatten().flatten().chain(f.lines.iter().flat_map(|l| &l.pts)) {
                                assert!(crate::kit::inside(&f.area, q[0], q[1]), "{name}: {q:?}");
                            }
                            if open {
                                let th = thinnest(&f.area).unwrap();
                                // die beiden Ziffern der 10 bis 12 stehen in dieser Probe 2 mm auseinander
                                assert!(th.0 > 1.99, "{name}: {th:?}");
                            }
                            assert_eq!(clash(&c.pieces, o.t, 0.03), None, "{name}");
                            assert_eq!(c.pieces[1].at.len(), 2);
                        }
                    }
                }
            }
        }
    }
    /// von Hand: die 12 steht oben, die 3 rechts, beide gleich weit von der Mitte
    #[test]
    fn numbers_stand_at_their_hour() {
        let c = clock(&Opts { minutes: false, ..defaults() }, &nums(), 10.0).unwrap();
        let m = &c.pieces[0].marks;
        // 9 einstellige, dann 10, 11, 12 je zwei Flächen
        let mid = |b: [f64; 4]| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        let three = mid(span(&vec![m[2].clone()]));
        let twelve = mid(span(&m[13..15].to_vec()));
        assert!(three[0] > 90.0 && three[1].abs() < 1e-6, "{three:?}");
        assert!(twelve[1] > 90.0 && twelve[0].abs() < 1e-6 && (twelve[1] - three[0]).abs() < 1e-6, "{twelve:?}");
        // Höhe 26 wie eingestellt
        assert!((span(&vec![m[2].clone()])[3] - 13.0).abs() < 1e-6);
        // alles bleibt innerhalb des Rands von 9 mm
        assert!(m.iter().flatten().flatten().all(|q| q[0].hypot(q[1]) <= 141.0 + 1e-6));
    }
    #[test]
    fn a_small_clock_says_what_does_not_fit() {
        let c = clock(&Opts { d: 120.0, motifs: vec![circle([0.0, 0.0], 0.5)], ..defaults() }, &nums(), 10.0).unwrap();
        assert!(c.tight && c.motif == 0.0);
        assert_eq!(clock(&Opts { layers: 0, ..defaults() }, &[], 10.0).unwrap().pieces.len(), 1);
    }
    #[test]
    fn the_dial_fits_into_every_other_shape_too() {
        for shape in MORE {
            for open in [false, true] {
                let o = Opts { shape: shape.into(), marks: "strokes".into(), open, minutes: !open, num_h: 14.0, d: 320.0, ..defaults() };
                let c = clock(&o, &nums(), 10.0).unwrap();
                let f = &c.pieces[0];
                assert_eq!((f.area.len(), c.loose), (1, 0), "{shape} {open}");
                let ring = &f.area[0][0][..f.area[0][0].len() - 1];
                assert!(f.marks.iter().flatten().flatten().all(|q| crate::motifs::gap(ring, *q) > 3.0), "{shape} {open}");
                let b = span(&f.area);
                assert!(((b[2] - b[0]).max(b[3] - b[1]) - 320.0).abs() < 0.05, "{shape}: {b:?}");
                assert_eq!(clash(&c.pieces, o.t, 0.03), None, "{shape}");
            }
        }
    }
}
