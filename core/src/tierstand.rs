//! ETAGERE: runde (oder eckige) Böden auf einem Kreuz aus zwei Platten, die mit halben Schlitzen ineinander stecken. Das Kreuz wird nach
//! oben schmaler: Jeder Boden wird von oben darübergeschoben und liegt auf einem Absatz, darum gibt es keine Schrauben.
//! Mitte = (0, 0), z = 0 ist der Tisch, die Füße gehören zum Kreuz.
use crate::flatkit::{area_of, circle, round_rect, slot, soften, union, XY};
use crate::kit::{plate, with_tenons, Piece, Place};
use crate::motifs::{put, widest};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 5] = ["round", "scallop", "flower", "octagon", "square"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; 9] = ["hexagon", "heart", "clover", "star", "sun", "leaf", "egg", "apple", "shield"];
pub const TOPS: [&str; 3] = ["ring", "heart", "plain"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    pub n: usize,
    /// Breite des untersten und des obersten Bodens
    pub low: f64,
    pub high: f64,
    /// freie Höhe zwischen zwei Böden
    pub gap: f64,
    pub t: f64,
    pub top: String,
    /// Motive am Rand (Formen mit Ø 1), ihre Größe; durchgeschnitten oder graviert
    pub tiles: Vec<Vec<XY>>,
    pub size: f64,
    pub open: bool,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Tier {
    pub pieces: Vec<Piece>,
    /// ganze Höhe
    pub tall: f64,
    /// je Boden, von unten: Breite und wie breit er mindestens sein muss
    pub plates: Vec<XY>,
    /// Motive auf allen Böden zusammen
    pub motifs: usize,
}

/// Umriss (Breite `s`) und der Kreis, der ganz hineinpasst
fn outline(shape: &str, s: f64) -> (Vec<XY>, f64) {
    let r = s / 2.0;
    // Wellen: außen auf dem Kreis, innen `a` tiefer
    let wave = |k: usize, a: f64| -> (Vec<XY>, f64) {
        let n = k * 24;
        ((0..n).map(|i| 2.0 * PI * i as f64 / n as f64).map(|w| (w, r - a / 2.0 * (1.0 - (k as f64 * w).cos()))).map(|(w, q)| [q * w.cos(), q * w.sin()]).collect(), r - a)
    };
    match shape {
        // je Welle etwa 30 mm, eine durch vier teilbare Zahl: dann ist der Boden in beide Richtungen genau `s` breit
        "scallop" => wave((((PI * s / 30.0 / 4.0).round() as usize) * 4).max(12), 0.03 * s),
        "flower" => wave(8, 0.1 * s),
        "octagon" => {
            let big = r / (PI / 8.0).cos();
            (soften(&(0..8).map(|i| (i as f64 + 0.5) * PI / 4.0).map(|a| [big * a.cos(), big * a.sin()]).collect::<Vec<_>>(), r * 0.15, 0.0), r)
        }
        "square" => (round_rect(-r, -r, r, r, r * 0.25), r),
        id => match crate::contours::contour(id, s) {
            Some(q) => { let g = crate::motifs::gap(&q, [0.0; 2]); (q, g) }
            None => (circle([0.0, 0.0], r), r),
        },
    }
}

pub fn tier(o: &Opts) -> Result<Tier, String> {
    let (t, tool, n) = (o.t, o.tool, o.n.clamp(1, 5));
    let ledge = (2.0 * t).max(8.0);
    // Steg um das Griffloch; das Loch ist mindestens 28 mm weit
    let wall = (2.0 * t).max(9.0);
    let grip = (28.0 + 2.0 * wall).max(56.0) * if o.top == "heart" { 1.2 } else { 1.0 };
    let foot = (4.0 * t).max(16.0);
    // Breite des Kreuzes in jedem Boden, von unten; nach oben je Boden um zwei Absätze und etwas Luft schmaler
    let hole: Vec<f64> = (0..n).map(|i| grip + (n - 1 - i) as f64 * (2.0 * ledge + 4.0)).collect();
    let z: Vec<f64> = (0..n).map(|i| foot + i as f64 * (o.gap + t)).collect();
    let size: Vec<f64> = (0..n).map(|i| if n == 1 { o.low } else { o.low + (o.high - o.low) * i as f64 / (n - 1) as f64 }).collect();
    let feet = (hole[0] + 2.0 * ledge).max(0.55 * o.low).min((0.9 * o.low).max(hole[0] + 2.0 * ledge));
    let deck = z[n - 1] + t;
    let mut out = Tier::default();

    // --- Kreuz: rechte Hälfte des Umrisses von unten nach oben, dann gespiegelt
    let stem = |cap: &str| -> Result<(Multi, f64), String> {
        let mut e: Vec<XY> = vec![[feet / 2.0, 0.0], [feet / 2.0 - 0.15 * foot, foot], [hole[0] / 2.0, foot]];
        for i in 0..n - 1 {
            // zwischen zwei Böden geschwungen: unten so breit wie das Loch, oben der Absatz für den nächsten
            let (a, b) = (hole[i] / 2.0, hole[i + 1] / 2.0 + ledge);
            let (z0, z1) = (z[i] + t, z[i + 1]);
            let deep = (0.22 * b).min(0.12 * (z1 - z0));
            let k = 32;
            e.extend((0..=k).map(|j| j as f64 / k as f64).map(|u| [a + (b - a) * u - deep * (PI * u).sin(), z0 + (z1 - z0) * u]));
            e.push([hole[i + 1] / 2.0, z1]);
        }
        let g = grip / 2.0;
        let mut extra: Vec<Multi> = vec![];
        let mut holes: Vec<Multi> = vec![];
        let tall;
        match cap {
            "ring" => {
                let c = deck + 10.0 + g;
                e.push([g, c]);
                extra.push(area_of(circle([0.0, c], g)));
                holes.push(area_of(circle([0.0, c], g - wall)));
                tall = c + g;
            }
            "heart" => {
                // Herz so breit wie der Griff, damit es noch durch die Böden passt; Loch in der Mitte
                let h = crate::boxpattern::tile("heart").ok_or("heart")?;
                let b = crate::motifs::bounds(&h);
                let k = grip / (b[2] - b[0]);
                let (hc, hr) = widest(&h);
                let y = deck + 12.0 - b[1] * k;
                e.extend([[g, deck], [0.22 * grip, deck + 10.0], [0.22 * grip, y + hc[1] * k]]);
                extra.push(area_of(put(&h, [0.0, y], k, 0.0)));
                holes.push(area_of(circle([0.0, y + hc[1] * k], (hr * k - wall * 0.8).max(6.0))));
                tall = y + b[3] * k;
            }
            _ => {
                e.extend([[g, deck + 6.0], [g - 6.0, deck + 12.0]]);
                tall = deck + 12.0;
            }
        }
        let ring: Vec<XY> = e.iter().copied().chain(e.iter().rev().map(|q| [-q[0], q[1]])).collect();
        // Bogen zwischen den Füßen
        let a = feet / 2.0 - (0.18 * feet).max(3.0 * t);
        holes.push(area_of(round_rect(-a, -foot, a, foot / 2.0, foot / 2.0)));
        Ok((plate(union(area_of(ring), &extra)?, &holes)?, tall))
    };
    let (a, tall) = stem(&o.top)?;
    let (b, _) = stem("plain")?;
    // halbe Schlitze: in der einen Platte von unten, in der anderen von oben
    let (s, mid) = ((t + o.play) / 2.0, (deck + 12.0) / 2.0);
    let a = with_tenons(plate(a, &[area_of(slot(-s, -1.0, s, mid + o.play / 2.0, tool, [false, false, true, true]))])?, &[], tool)?;
    let b = with_tenons(plate(b, &[area_of(slot(-s, mid - o.play / 2.0, s, tall + 50.0, tool, [true, true, false, false]))])?, &[], tool)?;
    out.tall = tall;
    out.pieces.push(Piece::new("tierCross", a, vec![Place::front([0.0, t / 2.0, 0.0])]));
    out.pieces.push(Piece::new("tierCross", b, vec![Place::side([-t / 2.0, 0.0, 0.0])]));

    // --- Böden
    let p = o.play / 2.0;
    for i in 0..n {
        let (ring, inner) = outline(&o.shape, size[i]);
        let h = hole[i] / 2.0 + p;
        let cross = union(area_of(slot(-h, -s, h, s, tool, [true; 4])), &[area_of(slot(-s, 0.1, s, h, tool, [false, false, true, true])), area_of(slot(-s, -h, s, -0.1, tool, [true, true, false, false]))])?;
        let mut cuts = vec![cross];
        let mut marks: Multi = vec![];
        // Motive im Kreis, mit dem Kopf nach außen; innen bleibt der Boden um das Kreuz herum ganz
        let edge = (1.5 * t).max(6.0);
        let r = inner - edge - o.size / 2.0;
        let keep = if i + 1 < n || n == 1 { hole[i] / 2.0 + ledge + 4.0 } else { grip / 2.0 + ledge };
        if !o.tiles.is_empty() && r - o.size / 2.0 >= keep {
            let k = o.tiles.len();
            let m = ((2.0 * PI * r / (o.size * 1.45)) as usize / k * k).max(k);
            for j in 0..m {
                let w = PI / 2.0 + 2.0 * PI * j as f64 / m as f64;
                let q = put(&o.tiles[j % k], [r * w.cos(), r * w.sin()], o.size, w - PI / 2.0);
                if o.open {
                    cuts.push(area_of(if tool > 0.0 { soften(&q, tool / 2.0, 0.0) } else { q }));
                } else {
                    marks.extend(area_of(q));
                }
            }
            out.motifs += m;
        }
        // bei Formen wie dem Herz ist neben dem größten Kreis weniger Platz: dann muss der Boden breiter sein
        let more = if SHAPES.contains(&o.shape.as_str()) { 1.0 } else { size[i] / (2.0 * inner) };
        out.plates.push([size[i], (2.0 * (hole[i] / 2.0 + ledge) + 20.0) * more]);
        let mut q = Piece::new("tierPlate", plate(area_of(ring), &cuts)?, vec![Place::flat([0.0, 0.0, z[i]])]);
        q.marks = marks;
        out.pieces.push(q);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { shape: "round".into(), n: 3, low: 280.0, high: 180.0, gap: 110.0, t: 4.0, top: "ring".into(), tiles: vec![circle([0.0, 0.0], 0.5)], size: 14.0, open: true, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_stand_goes_together() {
        for shape in SHAPES {
            for top in TOPS {
                for (n, low, high, gap, t, tool) in [(3, 280.0, 180.0, 110.0, 4.0, 0.0), (2, 240.0, 170.0, 90.0, 3.0, 0.0), (4, 360.0, 200.0, 120.0, 6.0, 3.0), (1, 250.0, 200.0, 100.0, 4.0, 0.0)] {
                    let o = Opts { shape: shape.into(), top: top.into(), n, low, high, gap, t, tool, ..defaults() };
                    let s = tier(&o).unwrap();
                    let name = format!("{shape} {top} {n}");
                    assert_eq!(s.pieces.len(), n + 2, "{name}");
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    assert!(s.motifs >= 8 * n, "{name}: {}", s.motifs);
                    for (i, p) in s.pieces.iter().enumerate() {
                        assert_eq!(p.area.len(), 1, "{name} {} {i}", p.name);
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 3.4, "{name} {} {i}: {th:?}", p.name);
                    }
                    for (q, p) in s.plates.iter().zip(&s.pieces[2..]) {
                        let b = span(&p.area);
                        assert!((b[2] - b[0] - q[0]).abs() < 0.03 && (b[3] - b[1] - q[0]).abs() < 0.03, "{name}: {b:?}");
                        assert!(q[0] >= q[1], "{name}: {q:?}");
                    }
                    assert!((span(&s.pieces[0].area)[3] - s.tall).abs() < 0.02, "{name}");
                }
            }
        }
    }
    /// von Hand: 4 mm, zwei Böden. Fuß 16, Griff 56, unteres Loch 56 + 2 · 8 + 4 = 76; der zweite Boden liegt auf 16 + 110 + 4 = 130.
    /// Jeder Boden passt von oben über alles, was darüber kommt
    #[test]
    fn sizes_by_hand() {
        let s = tier(&Opts { n: 2, play: 0.0, tiles: vec![], ..defaults() }).unwrap();
        assert_eq!((s.pieces[2].at[0].o[2], s.pieces[3].at[0].o[2]), (16.0, 130.0));
        let hole = |i: usize| span(&vec![vec![s.pieces[i].area[0][1].clone()]]);
        assert!((hole(2)[2] - 38.0).abs() < 1e-6 && (hole(3)[2] - 28.0).abs() < 1e-6);
        assert_eq!(s.motifs, 0);
        for cross in &s.pieces[..2] {
            for (i, z) in [(2, 16.0), (3, 130.0)] {
                let above = cross.area[0][0].iter().filter(|q| q[1] > z + 1e-6).map(|q| q[0].abs()).fold(0.0, f64::max);
                assert!(above <= hole(i)[2] + 1e-6, "{i}: {above}");
            }
        }
        // Griff: 130 + 4 + 10 + 56
        assert!((s.tall - 200.0).abs() < 1e-9);
    }
    #[test]
    fn every_other_shape_goes_together_too() {
        for shape in MORE {
            for (n, low, high, gap, t, tool) in [(3, 300.0, 200.0, 110.0, 4.0, 0.0), (2, 320.0, 240.0, 120.0, 6.0, 3.0)] {
                let o = Opts { shape: shape.into(), n, low, high, gap, t, tool, ..defaults() };
                let s = tier(&o).unwrap();
                let name = format!("{shape} {n}");
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for (i, p) in s.pieces.iter().enumerate() {
                    assert_eq!(p.area.len(), 1, "{name} {} {i}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 3.4, "{name} {} {i}: {th:?}", p.name);
                }
                for (q, p) in s.plates.iter().zip(&s.pieces[2..]) {
                    let b = span(&p.area);
                    assert!(((b[2] - b[0]).max(b[3] - b[1]) - q[0]).abs() < 0.03, "{name}: {b:?}");
                }
            }
        }
    }
}
