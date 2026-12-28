//! BILDERLEISTE für die Wand: Rückwand mit Schraubenlöchern, Ablage, vorn eine niedrige Leiste und zwei Wangen, alles gesteckt.
//! Welt: x nach rechts, y nach hinten, z nach oben; vorn links unten an der linken Wange ist 0, die Wand ist hinten.
use crate::flatkit::{area_of, circle, filleted, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;
use crate::sidekit::{board, Board, Mat};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Länge außen (ohne den Rand der Rückwand), Platz auf der Ablage, Höhe der Leiste vorn über ihr, der Rückwand über ihr
    pub w: f64,
    pub deep: f64,
    pub lip: f64,
    pub back: f64,
    /// Schraubenloch, 0 = ohne
    pub screw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Leiste vorn
    pub pieces: Vec<Piece>,
    /// auf der Leiste vorn über den Zapfen der Ablage; `None`: sie ist zu niedrig dafür
    pub text: Option<[f64; 4]>,
    pub size: V3,
    #[cfg_attr(not(test), allow(dead_code))]
    pub screws: usize,
}
fn edge(t: f64) -> f64 {
    (1.3 * t).max(7.0)
}
/// kleinste Maße: Länge, Platz, Leiste, Rückwand (höher als die Leiste)
pub fn least(t: f64, lip: f64) -> [f64; 4] {
    [150.0f64.max(20.0 * t), 25.0f64.max(4.0 * t), 6.0, 30.0f64.max(4.0 * t).max(lip + (0.6 * t).max(3.0) + (0.8 * t).max(5.0))]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, tool, l) = (o.t, o.tool, least(o.t, o.lip));
    if o.w < l[0] - 1e-9 || o.deep < l[1] - 1e-9 || o.lip < l[2] - 1e-9 || o.back < l[3] - 1e-9 {
        return Err("small".into());
    }
    let (e, wi, m) = (edge(t), o.w - 2.0 * t, Mat { t, play: o.play, tool });
    // Leiste vorn bei y = e, dahinter die Ablage bis zur Rückwand bei y1; Unterkante der Ablage bei e
    let (y1, hl, hb) = (e + t + o.deep, e + t + o.lip, e + t + o.back);
    let along = tabs(wi, 130.0, t);
    let back: Vec<XY> = along.iter().rev().map(|q| [wi - q[1], wi - q[0]]).collect();
    let mut cuts: Vec<Multi> = vec![];
    let lip = board(wi, &Board { name: "plgLip", up: true, at: [e, 0.0], size: hl, holes: &mortises([0.0, e + t / 2.0], false, &along, t, o.play, tool), more: &[] }, m, &mut cuts)?;
    let mut more = tenons([0.0, 0.0], [wi, 0.0], &along, t);
    more.extend(tenons([wi, o.deep], [0.0, o.deep], &back, t));
    let shelf = board(wi, &Board { name: "plgShelf", up: false, at: [e + t, e], size: o.deep, holes: &[], more: &more }, m, &mut cuts)?;
    // --- Wange: vorn so hoch wie die Leiste, zur Wand hin höher
    let (h0, h1) = (hl + (0.6 * t).max(3.0), hb - (0.8 * t).max(5.0));
    // oben ein kurzes gerades Stück an der Wand, dann schräg nach vorn hinunter
    let (x1, x0, r) = (y1 - (2.0 * t).max(10.0), (e + t + 4.0).min(0.5 * y1), (0.5 * e).min(6.0));
    let mut side = vec![([0.0, 0.0], r), ([y1, 0.0], 0.0), ([y1, h1], 0.0)];
    if h1 - h0 > 4.0 && x1 - x0 > 4.0 {
        side.extend([([x1, h1], 0.3 * (h1 - h0)), ([x0, h0], 0.3 * (h1 - h0))]);
    }
    side.push(([0.0, h0], r));
    let up = tabs(h1, 90.0, t.min(h1 / 3.0));
    let side = plate(with_tenons(area_of(filleted(&side)), &tenons([y1, 0.0], [y1, h1], &up, t), tool)?, &cuts)?;
    // --- Rückwand: links und rechts etwas breiter, sonst wären die Schlitze offen
    let mut holes = mortises([t, e + t / 2.0], false, &along, t, o.play, tool);
    for x in [t / 2.0, o.w - t / 2.0] {
        holes.extend(mortises([x, 0.0], true, &up, t, o.play, tool));
    }
    let mut screws = 0;
    if o.screw > 0.0 {
        let n = (wi / 400.0).ceil().max(1.0) as usize + 1;
        let (r, z) = (o.screw.max(tool) / 2.0, e + t + 0.62 * o.back);
        let x0 = t + (0.12 * wi).clamp(r + 8.0, 70.0);
        for i in 0..n {
            holes.push(area_of(circle([x0 + (o.w - 2.0 * x0) * i as f64 / (n - 1) as f64, z], r)));
        }
        screws = n;
    }
    let r = (0.3 * o.back).min(12.0);
    let wall = plate(area_of(filleted(&[([-e, 0.0], 4.0), ([o.w + e, 0.0], 4.0), ([o.w + e, hb], r), ([-e, hb], r)])), &holes)?;
    Ok(Made {
        pieces: vec![
            lip,
            shelf,
            Piece::new("plgSide", side, vec![Place::side([0.0; 3]), Place::side([o.w - t, 0.0, 0.0])]),
            Piece::new("plgBack", wall, vec![Place::front([0.0, y1 + t, 0.0])]),
        ],
        text: (o.lip >= 10.0).then_some([8.0, e + t + 2.0, wi - 8.0, hl - 2.0]),
        size: [o.w + 2.0 * e, y1 + t, hb],
        screws,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 280.0, deep: 45.0, lip: 20.0, back: 60.0, screw: 4.5, t: 5.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_ledge_fits_together() {
        for (w, deep, lip, back, t, tool) in [(280.0f64, 45.0, 20.0, 60.0f64, 5.0, 0.0), (1200.0, 90.0, 40.0, 60.0, 12.0, 6.0), (150.0, 25.0, 6.0, 30.0, 3.0, 0.0), (700.0, 72.0, 15.0, 110.0, 18.0, 6.0), (300.0, 40.0, 60.0, 40.0, 6.0, 3.0)] {
            let o = Opts { w: w.max(least(t, lip)[0]), deep, lip, back: back.max(least(t, lip)[3]), t, tool, ..defaults() };
            let name = format!("{w} {deep} {lip} {back} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.5 * t.min(6.0), "{name} {}: {th:?}", p.name);
            }
        }
    }
    /// von Hand: Rand 7, Leiste 5, Platz 45, Rückwand 5 → 62 tief; Rückwand 7 + 5 + 60 hoch; bis 400 mm zwei Schrauben
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.size[1] - 62.0).abs() < 1e-9 && (m.size[2] - 72.0).abs() < 1e-9 && m.screws == 2, "{:?} {}", m.size, m.screws);
        assert_eq!(build(&Opts { w: 1000.0, ..defaults() }).unwrap().screws, 4);
        assert!(build(&Opts { deep: 15.0, ..defaults() }).is_err());
    }
}
