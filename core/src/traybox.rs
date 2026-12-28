//! TABLETT AUS PLATTEN: Boden, zwei lange Seiten und zwei kurze mit Griffloch, alles gesteckt. Mit `foot` stehen die kurzen Seiten als Füße
//! nach unten: das wird ein Tablett fürs Bett. Lage: x nach rechts, y nach hinten, z nach oben, vorn links unten = 0.
use crate::flatkit::{area_of, filleted, rect, round_rect, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// außen
    pub w: f64,
    pub d: f64,
    /// Höhe der Seiten über dem Boden, der Griffe über dem Boden
    pub wall: f64,
    pub grip: f64,
    /// Platz unter dem Boden, 0 = ohne Füße
    pub foot: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Seite vorn
    pub pieces: Vec<Piece>,
    pub size: V3,
    /// innen auf dem Boden
    pub free: XY,
    pub text: [f64; 4],
}

/// Rand außen neben den langen Seiten und unter dem Boden
fn edge(t: f64) -> f64 {
    (1.2 * t).max(5.0)
}
/// Griffloch: Höhe, Holz darunter und darüber
const HOLE: f64 = 28.0;
/// kleinste Maße: Breite, Tiefe, Höhe der Griffe über dem Boden
pub fn least(t: f64) -> [f64; 3] {
    [140.0f64.max(16.0 * t), 150.0f64.max(16.0 * t), HOLE + 10.0 + (1.6 * t).max(14.0)]
}

pub fn build(o: &Opts) -> Result<Made, String> {
    let (w, d, t, tool) = (o.w, o.d, o.t, o.tool);
    let e = edge(t);
    let l = least(t);
    if w < l[0] - 1e-9 || d < l[1] - 1e-9 || o.wall < 2.0 * t {
        return Err("small".into());
    }
    let grip = o.grip.max(l[2]).max(o.wall);
    // Unterkante des Bodens; die langen Seiten reichen `e` tiefer
    let zf = o.foot.max(e);
    let low = zf - e;
    let hl = e + t + o.wall;
    let top = zf + t + grip;
    let (lx, ly) = (w - 2.0 * t, d - 2.0 * (e + t));
    // --- kurze Seite: u = y, v = z; in der Mitte höher
    let half = ((0.5 * d).min(120.0) / 2.0 + 30.0).min(d / 2.0 - 2.0 * e);
    let ha = zf + t + o.wall;
    let k = ((top - ha) * 0.9).min(d / 2.0 - half - e);
    let r = (0.45 * (top - ha)).min(0.6 * k).max(0.0);
    let c = d / 2.0;
    let mut p: Vec<(XY, f64)> = vec![([0.0, 0.0], 3.0), ([d, 0.0], 3.0), ([d, ha], e.min(8.0))];
    if top - ha > 2.0 {
        p.extend([([c + half + k, ha], r), ([c + half, top], r.max(4.0)), ([c - half, top], r.max(4.0)), ([c - half - k, ha], r)]);
    }
    p.push(([0.0, ha], e.min(8.0)));
    let across = tabs(ly, 130.0, t);
    let along = tabs(lx, 150.0, t);
    let up = tabs(hl, 90.0, t.min(hl / 3.0));
    let mut cuts = mortises([e + t, zf + t / 2.0], false, &across, t, o.play, tool);
    for y in [e + t / 2.0, d - e - t / 2.0] {
        cuts.extend(mortises([y, low], true, &up, t, o.play, tool));
    }
    let g = half - 30.0;
    let zg = top - (1.6 * t).max(14.0) - HOLE;
    cuts.push(area_of(round_rect(c - g, zg, c + g, zg + HOLE, HOLE / 2.0 - 0.01)));
    if low > 25.0 {
        // Bogen zwischen den Füßen
        let leg = (0.13 * d).max(2.5 * t);
        let a = low - (0.6 * t).max(4.0);
        cuts.push(area_of(round_rect(leg, -a, d - leg, a, (0.6 * a).min(d / 2.0 - leg - 0.01))));
    }
    let short = plate(area_of(filleted(&p)), &cuts)?;
    // --- lange Seite: u = x, v = z ab `low`
    let mut q = tenons([lx, 0.0], [lx, hl], &up, t);
    q.extend(tenons([0.0, hl], [0.0, 0.0], &up.iter().rev().map(|q| [hl - q[1], hl - q[0]]).collect::<Vec<_>>(), t));
    let long = plate(with_tenons(rect(0.0, 0.0, lx, hl), &q, tool)?, &mortises([0.0, e + t / 2.0], false, &along, t, o.play, tool))?;
    // --- Boden
    let flip = |at: &[XY], l: f64| -> Vec<XY> { at.iter().rev().map(|q| [l - q[1], l - q[0]]).collect() };
    let mut q = tenons([0.0, 0.0], [lx, 0.0], &along, t);
    q.extend(tenons([lx, 0.0], [lx, ly], &across, t));
    q.extend(tenons([lx, ly], [0.0, ly], &flip(&along, lx), t));
    q.extend(tenons([0.0, ly], [0.0, 0.0], &flip(&across, ly), t));
    let floor = with_tenons(rect(0.0, 0.0, lx, ly), &q, tool)?;
    let y1 = d - e - t;
    Ok(Made {
        text: [2.0 * t, e + t + 0.18 * o.wall, lx - 2.0 * t, e + t + 0.84 * o.wall],
        pieces: vec![
            Piece::new("trbLong", long.clone(), vec![Place::front([t, e + t, low])]),
            Piece::new("trbLong", long, vec![Place { o: [t + lx, y1, low], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]),
            Piece::new("trbShort", short, vec![Place::side([0.0, 0.0, 0.0]), Place::side([w - t, 0.0, 0.0])]),
            Piece::new("trbFloor", floor, vec![Place::flat([t, e + t, zf])]),
        ],
        size: [w, d, top],
        free: [lx, ly],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 420.0, d: 300.0, wall: 45.0, grip: 90.0, foot: 0.0, t: 8.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_tray_fits_together() {
        for (w, d, wall, grip, foot, t, tool) in [(420.0, 300.0, 45.0, 90.0, 0.0, 8.0, 3.0), (520.0, 330.0, 45.0, 90.0, 210.0, 10.0, 6.0), (150.0, 160.0, 20.0, 0.0, 0.0, 4.0, 0.0), (300.0, 300.0, 80.0, 80.0, 60.0, 18.0, 6.0), (600.0, 170.0, 30.0, 120.0, 40.0, 6.0, 3.0)] {
            let o = Opts { w, d, wall, grip, foot, t, tool, ..defaults() };
            let name = format!("{w} {d} {foot} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t.min(8.0), "{name} {}: {th:?}", p.name);
            }
            let b = span(&m.pieces[2].area);
            assert!((b[3] - m.size[2]).abs() < 1e-6 && (b[2] - d).abs() < 1e-6, "{name} {b:?} {:?}", m.size);
        }
    }
    /// von Hand: 420 − 2·8 = 404 innen; Rand 9,6: 300 − 2·(9,6 + 8) = 264,8
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.free[0] - 404.0).abs() < 1e-9 && (m.free[1] - 264.8).abs() < 1e-9, "{:?}", m.free);
        // Boden bei 9,6 + 8 dick + Griff 90
        assert!((m.size[2] - 107.6).abs() < 1e-9);
        assert!(build(&Opts { w: 100.0, ..defaults() }).is_err());
    }
}
