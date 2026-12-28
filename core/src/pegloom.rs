//! STÄBCHEN-WEBRAHMEN: eine Reihe Rundstäbe steckt in einem Brett mit Löchern. Jeder Stab hat unten eine Bohrung für einen Kettfaden; man webt um
//! die Stäbe, zieht sie dann heraus und schiebt das Gewebe auf die Fäden. Unter den Löchern liegt ein zweites Brett, auf dem die Stäbe stehen,
//! hinten bleibt es offen: dort laufen die Kettfäden heraus. Welt: x nach rechts, y nach hinten, z nach oben, vorn links unten = 0.
use crate::flatkit::{area_of, circle, filleted, XY};
use crate::kit::{Piece, Place, V3};
use crate::polyclip::Multi;
use crate::sidekit::{board, foot, sides, Board, Mat};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub n: usize,
    /// Abstand der Stäbe, ihr Ø und wie weit sie oben herausschauen
    pub pitch: f64,
    pub rod: f64,
    pub over: f64,
    /// so tief stecken sie
    pub sink: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Brett vorn
    pub pieces: Vec<Piece>,
    pub text: [f64; 4],
    pub size: V3,
    /// Lage und Länge der Stäbe
    pub rods: Vec<Place>,
    pub len: f64,
}
impl Opts {
    /// Länge eines Stabs
    pub fn len(&self) -> f64 {
        self.sink + self.t + self.over
    }
}
/// Loch für den Stab: er geht leicht heraus
fn hole(o: &Opts) -> f64 {
    (o.rod + 0.4).max(o.tool)
}
/// kleinster Abstand der Stäbe
pub fn least(o: &Opts) -> f64 {
    hole(o) + (0.8 * o.t).max(3.0)
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, h) = (o.t, hole(o));
    if o.pitch < least(o) - 1e-9 || o.n < 2 || o.sink < 2.0 * t {
        return Err("small".into());
    }
    let m = Mat { t, play: o.play, tool: o.tool };
    let rim = h / 2.0 + (1.5 * t).max(10.0);
    let wi = (o.n - 1) as f64 * o.pitch + 2.0 * rim;
    let deep = (h + 6.0 * t).max(64.0);
    let (e, foot) = ((1.3 * t).max(7.0), foot(t));
    let top = foot + t + o.sink;
    let xs: Vec<f64> = (0..o.n).map(|i| rim + i as f64 * o.pitch).collect();
    let holes: Vec<Multi> = xs.iter().map(|x| area_of(circle([*x, deep / 2.0], h / 2.0))).collect();
    let mut cuts: Vec<Multi> = vec![];
    let mut pieces = vec![];
    for b in [
        Board { name: "wlpFront", up: true, at: [e, foot], size: t + o.sink, holes: &[], more: &[] },
        Board { name: "wlpTop", up: false, at: [e, top], size: deep, holes: &holes, more: &[] },
        Board { name: "wlpStop", up: false, at: [e + t, foot], size: deep - t, holes: &[], more: &[] },
    ] {
        pieces.push(board(wi, &b, m, &mut cuts)?);
    }
    let (d, high) = (deep + 2.0 * e, top + t + e);
    let ring: Vec<XY> = filleted(&[([0.0, 0.0], 3.0), ([d, 0.0], 3.0), ([d, high], e), ([0.0, high], e)]);
    pieces.push(sides("wlpSide", ring, wi, m, cuts)?);
    Ok(Made {
        pieces,
        text: [6.0, 4.0, wi - 6.0, t + o.sink - 4.0],
        size: [wi + 2.0 * t, d, top + t + o.over],
        rods: xs.iter().map(|x| Place::flat([t + x, e + deep / 2.0, foot + t])).collect(),
        len: o.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { n: 15, pitch: 18.0, rod: 8.0, over: 110.0, sink: 26.0, t: 4.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_loom_fits_together() {
        for (n, pitch, rod, sink, t, tool) in [(15, 18.0, 8.0, 26.0, 4.0, 0.0), (2, 40.0, 16.0, 50.0, 15.0, 6.0), (40, 12.0, 5.0, 20.0, 6.0, 3.0), (25, 25.0, 12.0, 30.0, 10.0, 3.0)] {
            let o = Opts { n, pitch, rod, sink, t, tool, ..defaults() };
            let name = format!("{n} {pitch} {rod} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t.min(5.0), "{name} {}: {th:?}", p.name);
            }
            assert_eq!(m.rods.len(), n);
        }
    }
    /// von Hand: 15 Stäbe alle 18 mm, am Rand 4,2 + 10 → 252 + 28,4 innen; Stab 26 + 4 + 110 lang
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.size[0] - 288.4).abs() < 1e-9 && (m.len - 140.0).abs() < 1e-9, "{:?} {}", m.size, m.len);
        assert!(build(&Opts { pitch: 10.0, ..defaults() }).is_err());
    }
}
