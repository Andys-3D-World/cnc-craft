//! SCHMUCKLEISTE für die Wand: Rückwand mit Löchern für Ohrringe, davor ein Brett mit Kerben, in denen Ketten hängen, von zwei Stützen getragen.
//! Welt: x nach rechts (Mitte 0), y nach hinten, z nach oben; das Brett beginnt vorn bei y = 0, die Wand ist hinten.
use crate::flatkit::{area_of, circle, filleted, round_rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::{gap, panel};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub w: f64,
    pub h: f64,
    /// Form oben wie bei der Tafel: arch, house, flat
    pub top: String,
    /// Kerben für die Ketten: Abstand und Breite; so weit steht das Brett vor
    pub pitch: f64,
    pub notch: f64,
    pub deep: f64,
    /// Ohrringe: Abstand der Paare, der Reihen, Ø der Löcher
    pub pair: f64,
    pub drop: f64,
    pub hole: f64,
    pub screw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Rückwand
    pub pieces: Vec<Piece>,
    pub size: V3,
    pub chains: usize,
    pub holes: usize,
    /// Streifen unter dem Brett für einen Text
    pub text: [f64; 4],
}
/// kleinste Maße: Breite, Höhe, Tiefe des Bretts, Abstand der Kerben
pub fn least(o: &Opts) -> [f64; 4] {
    let t = o.t;
    [120.0f64.max(20.0 * t), 130.0f64.max(20.0 * t), 25.0f64.max(4.5 * t), o.notch.max(o.tool + 0.1) + 4.0f64.max(t)]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, tool, l) = (o.t, o.tool, least(o));
    if o.w < l[0] - 1e-9 || o.h < l[1] - 1e-9 || o.deep < l[2] - 1e-9 || o.pitch < l[3] - 1e-9 {
        return Err("small".into());
    }
    let notch = o.notch.max(tool + 0.1);
    // Brett: etwas schmaler als die Rückwand, die Stützen sitzen außen neben den Kerben
    let e = (1.5 * t).max(8.0);
    let (wb, arm) = (o.w - 2.0 * e, (0.8 * o.deep).max(4.0 * t).min(o.deep - 0.5 * t));
    let low = (0.8 * o.deep).max(5.0 * t).min(0.3 * o.h);
    let strip = (0.09 * o.h).max(16.0);
    let zb = low + strip;
    let bx = wb / 2.0 - (1.5 * t).max(7.0);
    let ring = panel(&o.top, o.w, o.h);
    let ring = tidy(soften(&ring, 3.0, 0.0));
    // --- Brett (u = x, v = y): Kerben von vorn, unten rund
    let room = 2.0 * (bx - t / 2.0 - (0.8 * t).max(4.0)) - notch;
    let n = (room / o.pitch + 1e-9).floor().max(0.0) as usize + 1;
    let cut = 0.55 * o.deep;
    let mut open: Vec<Multi> = (0..n).map(|i| (i as f64 - (n - 1) as f64 / 2.0) * o.pitch).map(|x| area_of(round_rect(x - notch / 2.0, -notch, x + notch / 2.0, cut, 0.499 * notch))).collect();
    let (ta, tb, th) = (tabs(arm, 90.0, t), tabs(wb, 110.0, t), tabs(low, 90.0, t));
    for x in [-bx, bx] {
        open.extend(mortises([x, o.deep - arm], true, &ta, t, o.play, tool));
    }
    let r = (0.35 * o.deep).min(12.0);
    let ring_b = filleted(&[([-wb / 2.0, 0.0], r), ([wb / 2.0, 0.0], r), ([wb / 2.0, o.deep], 0.0), ([-wb / 2.0, o.deep], 0.0)]);
    let shelf = plate(with_tenons(area_of(ring_b), &tenons([wb / 2.0, o.deep], [-wb / 2.0, o.deep], &tb, t), tool)?, &open)?;
    // --- Rückwand (u = x, v = z)
    let mut holes = mortises([-wb / 2.0, zb + t / 2.0], false, &tb, t, o.play, tool);
    for x in [-bx, bx] {
        holes.extend(mortises([x, zb - low], true, &th, t, o.play, tool));
    }
    let mut keep: Vec<(XY, f64)> = vec![];
    if o.screw > 0.0 {
        let q = o.screw.max(tool) / 2.0;
        for x in [-1.0, 1.0] {
            let c = [x * (o.w / 2.0 - e - q - 4.0), zb + t + 9.0 + q];
            keep.push((c, q + 7.0));
            holes.push(area_of(circle(c, q)));
        }
    }
    // Löcher in Paaren, so weit sie auf die Tafel passen
    let q = o.hole.max(tool) / 2.0;
    let half = (2.0 * q + 4.0).max(9.0) / 2.0;
    let pair = o.pair.max(2.0 * half + 2.0 * q + 4.0);
    let mut count = 0;
    let mut z = zb + t + 0.6 * o.drop.max(18.0);
    while z < o.h {
        let k = (o.w / 2.0 / pair).ceil() as i64;
        for i in -k..=k {
            let c = [[i as f64 * pair - half, z], [i as f64 * pair + half, z]];
            if c.iter().all(|c| gap(&ring, *c) > q + 7.0 && keep.iter().all(|k| (k.0[0] - c[0]).hypot(k.0[1] - c[1]) > k.1 + q)) {
                holes.extend(c.map(|c| area_of(circle(c, q))));
                count += 2;
            }
        }
        z += o.drop.max(2.0 * q + 5.0);
    }
    let back = plate(area_of(ring), &holes)?;
    // --- Stütze: u = y ab `deep − arm`, v = z ab `zb − low`
    let nose = (1.3 * t).max(6.0);
    let mut side: Vec<XY> = vec![[arm, 0.0], [arm, low], [0.0, low], [0.0, low - nose]];
    side.extend((1..32).map(|i| std::f64::consts::FRAC_PI_2 * i as f64 / 32.0).map(|a| [(arm - nose) * (1.0 - a.cos()), (low - nose) * (1.0 - a.sin())]));
    side.push([arm - nose, 0.0]);
    let mut q = tenons([arm, 0.0], [arm, low], &th, t);
    q.extend(tenons([arm, low], [0.0, low], &ta.iter().rev().map(|q| [arm - q[1], arm - q[0]]).collect::<Vec<_>>(), t));
    let side = with_tenons(area_of(side), &q, tool)?;
    Ok(Made {
        pieces: vec![
            Piece::new("jwwBack", back, vec![Place::front([0.0, o.deep + t, 0.0])]),
            Piece::new("jwwShelf", shelf, vec![Place::flat([0.0, 0.0, zb])]),
            Piece::new("jwwArm", side, [-bx, bx].iter().map(|x| Place::side([x - t / 2.0, o.deep - arm, zb - low])).collect()),
        ],
        size: [o.w, o.deep + t, o.h],
        chains: n,
        holes: count,
        text: [-bx + 2.0 * t + 2.0, 6.0, bx - 2.0 * t - 2.0, zb - 6.0],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 260.0, h: 240.0, top: "arch".into(), pitch: 16.0, notch: 4.0, deep: 45.0, pair: 24.0, drop: 26.0, hole: 2.0, screw: 4.5, t: 4.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_jewel_wall_fits_together() {
        for top in ["arch", "house", "flat"] {
            for (w, h, deep, pitch, t, tool) in [(260.0, 240.0, 45.0, 16.0, 4.0, 0.0), (120.0, 130.0, 27.0, 14.0, 6.0, 3.0), (600.0, 400.0, 80.0, 25.0, 12.0, 6.0), (280.0, 150.0, 30.0, 8.0, 3.0, 0.0)] {
                let far = w / 8.0;
                let o = Opts { w, h, deep, pitch, t, tool, top: top.into(), pair: far, drop: far.max(26.0), ..defaults() };
                let name = format!("{top} {w} {h} {t}");
                let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
                for p in &m.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 0.6 * t.min(5.0), "{name} {}: {th:?}", p.name);
                }
                assert!(m.chains >= 3 && m.holes >= 4, "{name}: {} {}", m.chains, m.holes);
                assert_eq!(m.holes % 2, 0);
            }
        }
    }
    /// von Hand: 260 − 2 · 8 = 244 breit, Stützen bei ±115, dazwischen 2 · (115 − 2 − 4) − 4 = 214 → alle 16 mm: 14 Kerben
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert_eq!(m.chains, 14);
        assert!((m.size[1] - 49.0).abs() < 1e-9);
        assert!(build(&Opts { pitch: 6.0, ..defaults() }).is_err() && build(&Opts { w: 60.0, ..defaults() }).is_err());
    }
}
