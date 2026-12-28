//! SERVIETTENRINGE: flache Formen mit einem Loch, durch das die Serviette gezogen wird, auf Wunsch mit einem Band für den Namen unter dem Loch.
//! Mitte des Lochs = (0, 0). Zum Anschauen stehen sie nebeneinander.
use crate::flatkit::{area_of, circle, common, rect, round_rect, soften, tidy, union, XY};
use crate::kit::{plate, Piece, Place, V3};
use crate::motifs::bounds;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Umriss, in den ein Kreis mit dem halben Loch und `rim` passt; `rim` = Holz rund um das Loch
    pub form: Vec<XY>,
    pub hole: f64,
    pub rim: f64,
    pub n: usize,
    /// Höhe des Bands für den Namen, 0 = ohne; wie weit es links und rechts übersteht
    pub band: f64,
    pub t: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub text: Option<[f64; 4]>,
    /// ein Ring
    pub size: V3,
}
/// so viel Holz muss neben dem Loch stehen bleiben
pub fn least(t: f64) -> f64 {
    (1.2 * t).max(6.0)
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let r = o.hole.max(o.tool) / 2.0;
    if o.rim < least(o.t) - 1e-9 || o.form.len() < 3 || r < 5.0 {
        return Err("small".into());
    }
    let mut ring = if o.tool > 0.0 { soften(&o.form, 0.0, o.tool / 2.0) } else { o.form.clone() };
    let b = bounds(&ring);
    let mut text = None;
    if o.band > 0.0 {
        // das Band beginnt gleich unter dem Loch und ist etwas breiter als die Form dort
        let (top, half) = (-r - 3.0, (0.5 * (b[2] - b[0])).max(r + o.rim) + 5.0);
        let low = top - o.band;
        // was von der Form unter dem Band herausschaut (Spitze, Stiel), fällt weg
        let upper = common(area_of(ring), rect(b[0] - 1.0, (top + low) / 2.0, b[2] + 1.0, b[3] + 1.0))?;
        let m = union(upper, &[area_of(round_rect(-half, low, half, top, 0.3 * o.band))])?;
        ring = tidy(soften(m.first().and_then(|p| p.first()).ok_or("small")?, 0.0, (o.tool / 2.0).max(1.0)));
        text = Some([-half + 4.0, low + 2.0, half - 4.0, top - 2.0]);
    }
    let b = bounds(&ring);
    let area = plate(area_of(ring), &[area_of(circle([0.0; 2], r))])?;
    if area.len() != 1 {
        return Err("small".into());
    }
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let across = (o.n as f64).sqrt().ceil() as usize;
    let pieces = (0..o.n).map(|i| {
        let at = [(i % across) as f64 * (w + 12.0), ((o.n - 1) / across - i / across) as f64 * (h + 12.0)];
        Piece::new("npkRing", area.clone(), vec![Place::front([at[0], o.t, at[1] - b[1]])])
    }).collect();
    Ok(Made { pieces, text, size: [w, h, o.t] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;

    #[test]
    fn every_form_makes_a_ring() {
        for id in crate::contours::ALL.iter().chain(&["round"]) {
            for (hole, rim, band, t, tool) in [(38.0, 10.0, 0.0, 4.0, 0.0), (38.0, 10.0, 14.0, 4.0, 3.0), (30.0, 7.2, 12.0, 6.0, 2.0), (60.0, 20.0, 25.0, 9.0, 6.0)] {
                let form = crate::contours::around(id, hole / 2.0 + rim).unwrap_or_else(|| circle([0.0; 2], hole / 2.0 + rim));
                let m = build(&Opts { form, hole, rim, n: 5, band, t, tool }).unwrap_or_else(|e| panic!("{id} {hole}: {e}"));
                assert_eq!((m.pieces.len(), m.text.is_some()), (5, band > 0.0));
                assert_eq!(m.pieces[0].area.len(), 1);
                let th = thinnest(&m.pieces[0].area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.0, "{id} {hole} {band}: {th:?}");
            }
        }
    }
    /// von Hand: Kreis mit 19 + 10 = 29 Halbmesser; das Band reicht von −22 bis −36 und ist 2 · 34 breit
    #[test]
    fn sizes_by_hand() {
        let o = Opts { form: circle([0.0; 2], 29.0), hole: 38.0, rim: 10.0, n: 1, band: 14.0, t: 4.0, tool: 0.0 };
        let m = build(&o).unwrap();
        assert!((m.size[0] - 68.0).abs() < 0.1 && (m.size[1] - 65.0).abs() < 0.1, "{:?}", m.size);
        assert!(build(&Opts { rim: 3.0, ..o }).is_err());
    }
}
