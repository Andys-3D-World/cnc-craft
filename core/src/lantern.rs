//! LATERNE: Kiste mit Zinken, in jeder der vier Seiten Formen als Ausschnitt, oben offen; innen hält ein Ring das Licht.
//! Vorn links unten = 0, z nach oben.
use crate::flatkit::{area_of, circle, round_rect, soften, XY};
use crate::kit::{closed_box, plate, Piece, Place};
use crate::motifs::{put, scatter};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// außen: Breite = Tiefe, Höhe
    pub w: f64,
    pub h: f64,
    /// Öffnung oben (Durchmesser), Loch für das Licht
    pub open: f64,
    pub hole: f64,
    /// Formen (Ø 1), Größe, Steg; `big` = die erste groß in der Mitte
    pub tiles: Vec<Vec<XY>>,
    pub size: f64,
    pub web: f64,
    pub big: bool,
    /// Streifen unten für einen Text, 0 = ohne
    pub foot: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// 0 = Seite vorn
    pub pieces: Vec<Piece>,
    pub text: [f64; 4],
    /// Formen je Seite
    pub count: usize,
}

/// größte Öffnung oben und kleinste Breite
pub fn limits(o: &Opts) -> XY {
    [o.w - 2.0 * o.t - 2.0 * (1.2 * o.t).max(6.0), o.hole + 16.0 + 2.0 * o.t + 2.0]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (w, h, t, tool) = (o.w, o.h, o.t, o.tool);
    let l = limits(o);
    if w < l[1] || h < 8.0 * t || o.open > l[0] + 1e-9 {
        return Err("small".into());
    }
    // Feld für die Formen: Abstand zu den Zinken
    let e = t + (1.2 * t).max(5.0);
    let low = e.max(t + o.foot);
    let field = round_rect(e - w / 2.0, low, w / 2.0 - e, h - e, 1.0);
    let c = [0.0, (low + h - e) / 2.0];
    let mut cuts: Vec<Vec<XY>> = vec![];
    let mut keep = vec![];
    if o.big && !o.tiles.is_empty() {
        let r = ((w / 2.0 - e).min((h - e - low) / 2.0)) * if o.size > 0.0 { 0.72 } else { 1.0 };
        if r >= 8.0 {
            cuts.push(put(&o.tiles[0], c, 2.0 * r, 0.0));
            keep.push((c, r));
        }
    }
    cuts.extend(scatter(&field, c[1], 0.0, o.size, o.web, &o.tiles, &keep));
    let count = cuts.len();
    let holes: Vec<Multi> = cuts.into_iter().map(|q| q.iter().map(|p| [p[0] + w / 2.0, p[1]]).collect::<Vec<XY>>()).map(|q| area_of(if tool > 0.0 { soften(&q, tool / 2.0, 0.0) } else { q })).collect();
    let mut pieces: Vec<Piece> = vec![];
    for (i, (area, _, at)) in closed_box(w, w, h, t, (2.5 * t).max(12.0), o.play, tool)?.into_iter().enumerate() {
        match i {
            // vorn ist ein eigenes Teil: dort steht der Text
            0 => pieces.push(Piece::new("lanFront", plate(area, &holes)?, vec![at])),
            1 | 2 => pieces.push(Piece::new("lanSide", plate(area, &holes)?, vec![at])),
            3 => pieces[1].at.push(at),
            4 => pieces.push(Piece::new("lanTop", plate(area, &[area_of(circle([w / 2.0, w / 2.0], o.open / 2.0))])?, vec![at])),
            _ => pieces.push(Piece::new("teaFloor", area, vec![at])),
        }
    }
    let ring = plate(area_of(circle([0.0, 0.0], o.hole / 2.0 + 8.0)), &[area_of(circle([0.0, 0.0], o.hole / 2.0))])?;
    pieces.push(Piece::new("lanRing", ring, vec![Place::flat([w / 2.0, w / 2.0, t])]));
    Ok(Made { pieces, text: [e, t + 0.18 * o.foot, w - e, t + 0.82 * o.foot], count })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 110.0, h: 150.0, open: 80.0, hole: 41.0, tiles: vec![circle([0.0; 2], 0.5)], size: 12.0, web: 4.0, big: true, foot: 0.0, t: 4.0, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_lantern_fits_together() {
        for (w, h, open, t, tool, big, size, foot) in [(110.0, 150.0, 80.0, 4.0, 0.0, true, 12.0, 0.0), (160.0, 260.0, 110.0, 6.0, 3.0, true, 18.0, 25.0), (70.0, 60.0, 40.0, 3.0, 0.0, false, 8.0, 12.0), (250.0, 300.0, 150.0, 12.0, 4.0, true, 0.0, 0.0)] {
            let o = Opts { w, h, open, t, tool, big, size, foot, ..defaults() };
            let name = format!("{w} {h} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            assert_eq!(m.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 7);
            assert!(m.count > 0, "{name}");
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.5, "{name} {}: {th:?}", p.name);
            }
        }
    }
    /// von Hand: 110 − 2·4 − 2·6 = 90 als größte Öffnung, 41 + 16 + 8 + 2 = 67 als kleinste Breite
    #[test]
    fn limits_by_hand() {
        assert_eq!(limits(&defaults()), [90.0, 67.0]);
        assert!(build(&Opts { open: 95.0, ..defaults() }).is_err());
        assert!(build(&Opts { w: 60.0, open: 30.0, ..defaults() }).is_err());
    }
}
