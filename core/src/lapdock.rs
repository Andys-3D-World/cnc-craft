//! LAPTOP HOCHKANT: Wände auf einer Platte, dazwischen stehen zugeklappte Laptops oder Tablets auf zwei Leisten. Wände und Leisten stecken über
//! Kreuz ineinander, die Wände dazu mit Zapfen in der Platte. Welt: x nach rechts, y nach hinten, z nach oben, vorn links unten = 0.
use crate::flatkit::{area_of, cut, filleted, rect, round_rect, slot, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Plätze und ihre Breite
    pub n: usize,
    pub gap: f64,
    pub d: f64,
    /// Höhe der Wände über der Platte
    pub h: f64,
    /// in der rechten Wand bleibt Platz für einen Text
    pub named: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = rechte Wand
    pub pieces: Vec<Piece>,
    pub text: [f64; 4],
    pub size: V3,
    /// so hoch steht das Gerät
    #[cfg_attr(not(test), allow(dead_code))]
    pub floor: f64,
}
/// Höhe der Leisten und kleinste Maße: Breite eines Platzes, Tiefe, Höhe
fn bar(t: f64) -> f64 {
    (3.2 * t).max(18.0)
}
pub fn least(t: f64) -> [f64; 3] {
    [6.0f64.max(1.5 * t), 100.0f64.max(20.0 * t), bar(t) + (4.0 * t).max(30.0)]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, tool, n, h) = (o.t, o.tool, o.n.max(1), o.h);
    let l = least(t);
    if o.gap < l[0] - 1e-9 || o.d < l[1] - 1e-9 || h < l[2] - 1e-9 {
        return Err("small".into());
    }
    let hb = bar(t);
    // Platte steht außen über, damit nichts kippt; Wände bleiben vom Rand weg
    let (e, ey) = ((2.0 * t).max(0.28 * h).max(20.0), (1.3 * t).max(7.0));
    let w = 2.0 * e + (n + 1) as f64 * t + n as f64 * o.gap;
    let xs: Vec<f64> = (0..=n).map(|i| e + i as f64 * (t + o.gap)).collect();
    let len = o.d - 2.0 * ey;
    let ys = [0.2 * len, 0.8 * len];
    // --- Zapfen unten an der Wand, neben den Leisten bleibt Holz
    let free = 1.7 * t.max(4.0);
    let at: Vec<XY> = [[free, ys[0] - free], [ys[0] + free, ys[1] - free], [ys[1] + free, len - free]]
        .iter()
        .filter(|q| q[1] - q[0] > 3.0 * t)
        .flat_map(|q| tabs(q[1] - q[0], 90.0, t).into_iter().map(move |k| [q[0] + k[0], q[0] + k[1]]))
        .collect();
    let half = (t + o.play) / 2.0;
    let (r, low) = ((0.16 * h).clamp(6.0, 25.0), (0.62 * h).max(hb + 1.2 * t));
    let ring = filleted(&[([0.0, 0.0], 0.0), ([len, 0.0], 0.0), ([len, h], r), ([0.42 * len, h], 1.6 * r), ([0.24 * len, low], r), ([0.0, low], 0.6 * r)]);
    let lap: Vec<Multi> = ys.iter().map(|y| area_of(slot(y - half, -1.0, y + half, hb / 2.0 + o.play / 2.0, tool, [false, false, true, true]))).collect();
    let solid = cut(with_tenons(area_of(ring), &tenons([0.0, 0.0], [len, 0.0], &at, t), tool)?, &lap)?;
    // Öffnung im hinteren Teil: weniger Gewicht, die Luft kommt durch
    let b = [0.5 * len, hb + 1.5 * t + 2.0, len - (2.2 * t).max(12.0), h - (2.2 * t).max(12.0)];
    let q = (0.4 * (b[3] - b[1])).min(12.0);
    let open = if b[3] - b[1] > (1.5 * tool).max(12.0) { cut(solid.clone(), &[area_of(round_rect(b[0], b[1], b[2], b[3], q.max(tool / 2.0)))])? } else { solid.clone() };
    // --- Leisten: Schlitze von oben
    let out = (1.7 * t).max(8.0);
    let wb = w - 2.0 * e + 2.0 * out;
    let rib = cut(rect(0.0, 0.0, wb, hb), &xs.iter().map(|x| { let c = x - e + out + t / 2.0; area_of(slot(c - half, hb / 2.0 - o.play / 2.0, c + half, hb + 1.0, tool, [true, true, false, false])) }).collect::<Vec<_>>())?;
    let base = plate(area_of(round_rect(0.0, 0.0, w, o.d, 10.0)), &xs.iter().flat_map(|x| mortises([x + t / 2.0, ey], true, &at, t, o.play, tool)).collect::<Vec<_>>())?;
    let side = |x: &f64| Place::side([*x, ey, t]);
    Ok(Made {
        pieces: vec![
            Piece::new("lpdWall", if o.named { solid } else { open.clone() }, vec![side(&xs[n])]),
            Piece::new("lpdWall", open, xs[..n].iter().map(side).collect()),
            Piece::new("lpdRib", rib, ys.iter().map(|y| Place::front([e - out, ey + y + t / 2.0, t])).collect()),
            Piece::new("lpdBase", base, vec![Place::flat([0.0; 3])]),
        ],
        text: [0.42 * len, hb + 4.0, len - 8.0, h - 8.0],
        size: [w, o.d, t + h],
        floor: t + hb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { n: 1, gap: 22.0, d: 180.0, h: 100.0, named: false, t: 5.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_dock_fits_together() {
        for (n, gap, d, h, named, t, tool) in [(1, 22.0, 180.0, 100.0, false, 5.0, 0.0), (3, 30.0, 220.0, 120.0, true, 9.0, 3.0), (4, 8.0, 100.0, 48.0, false, 3.0, 0.0), (2, 40.0, 400.0, 160.0, true, 18.0, 6.0)] {
            let o = Opts { n, gap, d, h, named, t, tool, ..defaults() };
            let name = format!("{n} {gap} {d} {h} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t.min(6.0), "{name} {}: {th:?}", p.name);
            }
            assert_eq!(m.pieces[1].at.len(), n);
        }
    }
    /// von Hand: außen je 28 mm Platte, zwei Wände mit 5, ein Platz mit 22 → 88 breit; das Gerät steht auf 5 + 18
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.size[0] - 88.0).abs() < 1e-9 && (m.floor - 23.0).abs() < 1e-9, "{:?} {}", m.size, m.floor);
        assert!(build(&Opts { h: 40.0, ..defaults() }).is_err());
    }
}
