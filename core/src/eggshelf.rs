//! EIERREGAL: mehrere Bretter mit Löchern übereinander zwischen zwei Seiten. Ein Hühnerei schaut etwa 41 mm oben und 16 mm unten aus einem
//! Loch von 38 mm. Welt: x nach rechts, y nach hinten, z nach oben, vorn links unten = 0.
use crate::flatkit::{area_of, circle, filleted, moved};
use crate::kit::{Piece, V3};
use crate::polyclip::Multi;
use crate::sidekit::{board, foot, sides, Board, Mat};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Eier nebeneinander und hintereinander je Etage
    pub nx: usize,
    pub ny: usize,
    pub floors: usize,
    pub hole: f64,
    /// Holz zwischen zwei Löchern
    pub gap: f64,
    /// Höhe einer Etage
    pub rise: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Leiste vorn
    pub pieces: Vec<Piece>,
    pub text: [f64; 4],
    pub size: V3,
}
/// so weit steht ein Ei über und unter seinem Brett
const UP: f64 = 41.0;
const DOWN: f64 = 17.0;
/// niedrigste Etage: das Ei, Platz für die Finger, die Spitze des Eis darüber
pub fn least(t: f64) -> f64 {
    t + UP + DOWN + 17.0
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, p) = (o.t, o.hole + o.gap);
    if o.rise < least(t) - 1e-9 || o.hole < 15.0 || o.gap < 4.0 {
        return Err("small".into());
    }
    let m = Mat { t, play: o.play, tool: o.tool };
    // Holz zwischen den äußeren Löchern und dem Rand
    let rim = o.gap.max(t + 3.0).max(8.0);
    let (wi, d) = ((o.nx - 1) as f64 * p + o.hole + 2.0 * rim, (o.ny - 1) as f64 * p + o.hole + 2.0 * rim);
    let e = (1.3 * t).max(7.0);
    // vorn unter der ersten Etage eine Leiste, hinten je eine hinter der untersten und der obersten
    let (foot, band, rail) = (foot(t), 30.0f64.max(5.0 * t), 34.0f64.max(5.0 * t));
    let z = |k: usize| foot + band + k as f64 * o.rise;
    let (depth, last) = (e + d + t + e, o.floors.max(1) - 1);
    let high = z(last) - 8.0 + rail + e;
    let mut cuts: Vec<Multi> = vec![];
    let mut pieces = vec![board(wi, &Board { name: "egsFront", up: true, at: [e, foot], size: band, holes: &[], more: &[] }, m, &mut cuts)?];
    let holes: Vec<Multi> = (0..o.nx * o.ny).map(|i| area_of(circle([rim + o.hole / 2.0 + (i % o.nx) as f64 * p, rim + o.hole / 2.0 + (i / o.nx) as f64 * p], o.hole / 2.0))).collect();
    for k in 0..=last {
        let b = board(wi, &Board { name: "egsShelf", up: false, at: [e, z(k)], size: d, holes: &holes, more: &[] }, m, &mut cuts)?;
        if k == 0 { pieces.push(b) } else { pieces[1].at.extend(b.at) }
    }
    for k in if last > 0 { vec![0, last] } else { vec![0] } {
        let b = board(wi, &Board { name: "egsRail", up: true, at: [e + d, z(k) - 8.0], size: rail, holes: &[], more: &[] }, m, &mut cuts)?;
        if k == 0 { pieces.push(b) } else { pieces[2].at.extend(b.at) }
    }
    // Fenster in Form eines Eis zwischen den Etagen
    let s = (0.62 * (o.rise - t)).min(0.55 * d);
    if let Some(q) = crate::contours::contour("egg", s) {
        let q = area_of(q);
        cuts.extend((0..last).map(|k| moved(&q, [e + d / 2.0, z(k) + t + (o.rise - t) / 2.0])));
    }
    let r = (0.3 * depth).min(0.5 * (high - z(last) - t)).max(4.0);
    let ring = filleted(&[([0.0, 0.0], 3.0), ([depth, 0.0], 3.0), ([depth, high], r), ([0.0, high], r)]);
    pieces.push(sides("egsSide", ring, wi, m, cuts)?);
    Ok(Made { pieces, text: [8.0, 6.0, wi - 8.0, band - 6.0], size: [wi + 2.0 * t, depth, high] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { nx: 4, ny: 2, floors: 2, hole: 38.0, gap: 14.0, rise: 95.0, t: 4.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_shelf_fits_together() {
        for (nx, ny, floors, hole, gap, t, tool) in [(4, 2, 2, 38.0, 14.0, 4.0, 0.0), (3, 1, 4, 38.0, 14.0, 6.0, 3.0), (1, 1, 1, 30.0, 5.0, 3.0, 0.0), (6, 3, 3, 45.0, 20.0, 15.0, 6.0), (12, 6, 2, 38.0, 14.0, 9.0, 3.0)] {
            let o = Opts { nx, ny, floors, hole, gap, rise: least(t).max(95.0), t, tool, ..defaults() };
            let name = format!("{nx} {ny} {floors} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t.min(6.0), "{name} {}: {th:?}", p.name);
            }
            assert_eq!(m.pieces[1].at.len(), floors);
        }
    }
    /// von Hand: vier Löcher 38 mit 14 dazwischen und am Rand: 4 · 38 + 5 · 14 = 222 innen, mit zwei Seiten 230
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.size[0] - 230.0).abs() < 1e-9, "{:?}", m.size);
        // die zweite Etage liegt 95 mm über der ersten
        assert!((m.pieces[1].at[1].o[2] - m.pieces[1].at[0].o[2] - 95.0).abs() < 1e-9);
        assert!(build(&Opts { rise: 70.0, ..defaults() }).is_err());
    }
}
