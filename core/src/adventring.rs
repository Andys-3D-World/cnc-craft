//! ADVENTSKALENDER ALS RING: ein bis drei flache Ringe hängen untereinander an drei Schnüren, der größte unten. An jedem Loch hängt ein Säckchen,
//! daneben steht die Nummer. Die Gravur zeigt nach unten, so liest man sie, wenn man davor steht und hinaufschaut.
//! Welt: Mitte bei x = y = 0, der unterste Ring liegt auf z = 0.
use crate::flatkit::{area_of, circle, XY};
use crate::kit::{plate, Piece, Place, V3};
use crate::polyclip::Multi;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub days: usize,
    pub mixed: bool,
    pub rings: usize,
    /// Ø des größten Rings, Breite der Ringe, Abstand dazwischen
    pub w: f64,
    pub band: f64,
    pub apart: f64,
    pub hole: f64,
    pub t: f64,
    pub tool: f64,
}
/// Nummer: Ring, Mitte, Drehung (0 = aufrecht), Feld um (0, 0)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub piece: usize,
    pub at: XY,
    pub turn: f64,
    pub half: XY,
    pub day: usize,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub spots: Vec<Spot>,
    pub size: V3,
    /// drei Schnüre je Ring und Länge einer Schnur
    pub cords: Vec<[V3; 2]>,
    pub cord: f64,
}
/// kleinste Breite der Ringe
pub fn least(o: &Opts) -> f64 {
    2.0 * (o.hole.max(o.tool) + 5.0) + 16.0
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let r = o.hole.max(o.tool) / 2.0;
    let k = o.rings.clamp(1, 3);
    // oben der kleinste
    let radius: Vec<f64> = (0..k).map(|i| o.w / 2.0 * (1.0 - 0.27 * (k - 1 - i) as f64)).collect();
    if o.band < least(o) - 1e-9 || radius[0] < o.band {
        return Err("small".into());
    }
    // durch drei teilbar, dann hängen die Schnüre genau zwischen zwei Löchern
    let n = o.days.div_ceil(3).max(k);
    let sum: f64 = radius.iter().sum();
    let mut each: Vec<usize> = radius.iter().map(|q| ((n as f64 * q / sum).round() as usize).max(1)).collect();
    while each.iter().sum::<usize>() < n {
        each[k - 1] += 1;
    }
    while each.iter().sum::<usize>() > n {
        let i = (0..k).rev().find(|i| each[*i] > 1).ok_or("small")?;
        each[i] -= 1;
    }
    let day = crate::advent::order(o.days, o.mixed);
    let mut out = Made::default();
    let edge = r + 5.0;
    let mut d = 0;
    let step = o.t + o.apart;
    let mut last: Vec<V3> = vec![[0.0, 0.0, (k - 1) as f64 * step + o.t + 1.3 * radius[0]]; 3];
    for (i, big) in radius.iter().enumerate() {
        let m = 3 * each[i];
        let a = TAU / m as f64;
        // Nummer innen neben dem Loch, so groß wie es zwischen den Nachbarn und der Schnur geht
        let ry = big - 2.0 * edge - (o.band - 2.0 * edge) / 2.0;
        let half = [(PI * ry / m as f64 - 2.0).min(0.9 * (o.band - 2.0 * edge)), (o.band - 2.0 * edge) / 2.0 - 1.5];
        if half[0] < 5.0 || PI * (big - edge) / m as f64 <= 2.0 * r + 3.0 {
            return Err("full".into());
        }
        let inner = big - o.band;
        let mut holes: Vec<Multi> = if inner > 12.0 { vec![area_of(circle([0.0; 2], inner))] } else { vec![] };
        let p = |rad: f64, w: f64| [rad * w.cos(), rad * w.sin()];
        let z = (k - 1 - i) as f64 * step;
        for j in 0..m {
            // das erste Loch hinten oben, dann im Uhrzeigersinn
            let w = PI / 2.0 - (j as f64 + 0.5) * a;
            holes.push(area_of(circle(p(big - edge, w), r)));
            if d < day.len() {
                out.spots.push(Spot { piece: i, at: p(ry, w), turn: w - PI / 2.0, half, day: day[d] });
                d += 1;
            }
        }
        for (c, from) in last.iter_mut().enumerate() {
            let w = PI / 2.0 - (c * each[i]) as f64 * a;
            let q = p(big - edge, w);
            holes.push(area_of(circle(q, r)));
            // die Fläche mit der Gravur zeigt nach unten: y des Teils läuft nach vorn
            let to = [q[0], -q[1], z + o.t / 2.0];
            out.cords.push([*from, to]);
            *from = to;
        }
        out.pieces.push(Piece::new("advRing", plate(area_of(circle([0.0; 2], *big)), &holes)?, vec![Place { o: [0.0, 0.0, z + o.t], u: [1.0, 0.0, 0.0], v: [0.0, -1.0, 0.0] }]));
    }
    let len = |c: &[V3; 2]| (0..3).map(|i| (c[0][i] - c[1][i]).powi(2)).sum::<f64>().sqrt();
    out.cord = out.cords.iter().step_by(3).map(len).sum::<f64>() + 12.0 * k as f64 + 60.0;
    out.size = [o.w, o.w, (k - 1) as f64 * step + o.t + 1.3 * radius[0]];
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::inside;

    fn defaults() -> Opts {
        Opts { days: 24, mixed: false, rings: 2, w: 280.0, band: 40.0, apart: 90.0, hole: 4.0, t: 4.0, tool: 0.0 }
    }
    #[test]
    fn every_number_has_its_place() {
        for (days, rings, w, band, hole, t, tool, mixed) in [(24, 2, 280.0, 40.0, 4.0, 4.0, 0.0, false), (24, 1, 300.0, 40.0, 4.0, 4.0, 3.0, true), (31, 3, 420.0, 45.0, 5.0, 6.0, 0.0, true), (4, 1, 150.0, 60.0, 3.0, 3.0, 0.0, false), (24, 3, 600.0, 70.0, 8.0, 10.0, 6.0, false)] {
            let o = Opts { days, rings, w, band, hole, t, tool, mixed, ..defaults() };
            let m = build(&o).unwrap_or_else(|e| panic!("{days} {rings} {w}: {e}"));
            assert_eq!((m.pieces.len(), m.cords.len()), (rings, 3 * rings));
            let mut all: Vec<usize> = m.spots.iter().map(|s| s.day).collect();
            all.sort_unstable();
            assert_eq!(all, (1..=days).collect::<Vec<_>>());
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1);
                assert!(thinnest(&p.area).unwrap_or((99.0, [0.0; 2])).0 > 2.9, "{days} {rings} {w}: {:?}", thinnest(&p.area));
            }
            // jede Nummer steht ganz im Holz
            for s in &m.spots {
                for c in [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [0.0, 0.0]] {
                    let q = [c[0] * s.half[0], c[1] * s.half[1]];
                    let (sn, cs) = s.turn.sin_cos();
                    assert!(inside(&m.pieces[s.piece].area, s.at[0] + q[0] * cs - q[1] * sn, s.at[1] + q[0] * sn + q[1] * cs), "{days} {rings} {w} day {}", s.day);
                }
            }
        }
    }
    /// von Hand: zwei Ringe mit 140 und 102,2 Halbmesser: 8 Dreier teilen sich 5 zu 3 → 9 und 15 Löcher
    #[test]
    fn shares_by_hand() {
        let m = build(&defaults()).unwrap();
        let n: Vec<usize> = (0..2).map(|i| m.spots.iter().filter(|s| s.piece == i).count()).collect();
        assert_eq!(n, [9, 15]);
        // Gravur nach unten
        assert!((m.pieces[0].at[0].n()[2] + 1.0).abs() < 1e-9 && m.pieces[1].at[0].o[2] == 4.0);
        assert!(build(&Opts { band: 20.0, ..defaults() }).is_err() && build(&Opts { rings: 1, w: 120.0, ..defaults() }).is_err());
    }
}
