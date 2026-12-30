//! WEGWEISER UND STECKFIGUREN FÜR DEN GARTEN: ein Pfosten mit Spitze und je Name ein Pfeil, abwechselnd nach rechts und links; oder eine
//! Figur aus zwei Teilen über Kreuz, die von allen Seiten zu sehen ist. x = 0 ist die Mitte des Pfostens, y = 0 der Boden.
use crate::contours::{all_but, ALL};
use crate::flatkit::{area_of, circle, cut, moved, slot, soften, span, union, XY};
use crate::kit::{Piece, Place};
use crate::letterstencil::hold;
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    /// Pfosten: Breite, frei unter dem untersten Pfeil, so tief in der Erde
    pub sw: f64,
    pub pole: f64,
    pub spike: f64,
    /// Rand um die Schrift, Abstand der Pfeile
    pub margin: f64,
    pub gap: f64,
    pub screw: f64,
    pub open: bool,
    pub link: f64,
    pub t: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub size: XY,
    /// durchgeschnittene Buchstaben, deren Mitte nicht gehalten wird
    pub loose: usize,
}

/// Stab mit Spitze, von `top` bis `-deep`
fn rod(sw: f64, top: f64, deep: f64) -> Vec<XY> {
    let tip = (sw * 0.18).clamp(1.0, 4.0);
    let k = -deep * 0.55;
    vec![[-sw / 2.0, top], [-sw / 2.0, k], [-tip / 2.0, -deep], [tip / 2.0, -deep], [sw / 2.0, k], [sw / 2.0, top]]
}
/// `texts` = Flächen der Schrift (schon in der richtigen Größe), `wide`, `high` = Feld für alle
pub fn signpost(o: &Post, texts: &[Multi], wide: f64, high: f64) -> Result<Made, String> {
    let (sw, t) = (o.sw.max(3.0 * o.tool), o.t);
    let tall = high + 2.0 * o.margin;
    let s = o.screw.max(o.tool) / 2.0;
    let n = texts.len();
    // hinten steht der Pfeil etwas über den Pfosten, dort sitzen die Schrauben; dann kommt die Schrift, dann die Spitze
    let tail = sw / 2.0 + (0.35 * sw).max(6.0);
    let (x0, x1) = (sw / 2.0 + o.margin, sw / 2.0 + o.margin + wide + 0.5 * o.margin);
    let nose = 0.5 * tall;
    let top = o.pole + n as f64 * (tall + o.gap) - o.gap + (0.4 * sw).max(8.0);
    let mut holes: Vec<Multi> = vec![];
    let mut out = Made { size: [2.0 * (x1 + nose), top + o.spike], ..Default::default() };
    if n < 2 {
        out.size[0] = tail + x1 + nose;
    }
    for (i, text) in texts.iter().enumerate() {
        // der erste Name steht oben und zeigt nach rechts
        let y = o.pole + (n - 1 - i) as f64 * (tall + o.gap) + tall / 2.0;
        let k = if i % 2 == 0 { 1.0 } else { -1.0 };
        let b = tall / 2.0;
        let mut ring: Vec<XY> = vec![[-tail, -b], [x1, -b], [x1 + nose, 0.0], [x1, b], [-tail, b], [-tail + 0.18 * tall, 0.0]];
        if k < 0.0 {
            ring = ring.iter().rev().map(|q| [-q[0], q[1]]).collect();
        }
        let mut area = area_of(soften(&ring, (0.08 * tall).max(1.0), o.tool / 2.0));
        let screws: Vec<XY> = if s > 0.0 { vec![[0.0, -0.25 * tall], [0.0, 0.25 * tall]] } else { vec![] };
        let own: Vec<Multi> = screws.iter().map(|c| area_of(circle(*c, s))).collect();
        area = cut(area, &own)?;
        let mut marks = vec![];
        if !text.is_empty() {
            let q = span(text);
            let c = k * (x0 + wide / 2.0);
            let put = moved(text, [c - (q[0] + q[2]) / 2.0, -(q[1] + q[3]) / 2.0]);
            if o.open {
                area = cut(area, &[put])?;
                let loose;
                (area, _, loose) = hold(area, o.link, true, high.max(1.0))?;
                out.loose += loose;
            } else {
                marks = put;
            }
        }
        holes.extend(screws.iter().map(|c| area_of(circle([c[0], c[1] + y], s))));
        let mut p = Piece::new("stakeArrow", area, vec![Place::front([0.0, 0.0, y])]);
        p.marks = marks;
        out.pieces.push(p);
    }
    let post = cut(area_of(soften(&rod(sw, top, o.spike), (0.1 * sw).max(0.6), 0.0)), &holes)?;
    out.pieces.insert(0, Piece::new("stakePost", post, vec![Place::front([0.0, t, 0.0])]));
    Ok(out)
}

/// Umrisse aus contours.rs, die in der Mitte von unten bis oben voll sind
pub const FIGURES: [&str; ALL.len() - 8] = all_but(&["leaf", "apple", "badge", "acorn", "pear", "bunny", "owl", "penguin"]);
#[derive(Clone, Debug, PartialEq)]
pub struct Cross {
    /// Umriss, 1 hoch oder breit; Größe
    pub form: Vec<XY>,
    pub size: f64,
    /// Stab: frei über der Erde, in der Erde, Breite
    pub pole: f64,
    pub spike: f64,
    pub sw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
/// zwei Teile: das erste mit Stab und Schlitz von oben, das zweite mit Schlitz von unten
pub fn crossed(o: &Cross) -> Result<Made, String> {
    let sw = o.sw.max(3.0 * o.tool).max(2.0 * o.t);
    let ring: Vec<XY> = o.form.iter().map(|q| [q[0] * o.size, q[1] * o.size]).collect();
    let ring = if o.tool > 0.0 { soften(&ring, 0.0, o.tool / 2.0) } else { ring };
    let b = span(&area_of(ring.clone()));
    // Unterkante der Form genau auf dem Stab
    let ring: Vec<XY> = ring.iter().map(|q| [q[0] - (b[0] + b[2]) / 2.0, q[1] - b[1] + o.pole]).collect();
    // Holz in der Mitte: von wo bis wo
    let at: Vec<f64> = (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).filter(|(a, b)| (a[0] > 0.0) != (b[0] > 0.0)).map(|(a, b)| a[1] + (b[1] - a[1]) * -a[0] / (b[0] - a[0])).collect();
    let (lo, hi) = (at.iter().copied().fold(f64::MAX, f64::min), at.iter().copied().fold(f64::MIN, f64::max));
    if at.len() != 2 || hi - lo < 6.0 * o.t {
        return Err("small".into());
    }
    let (s, mid, top) = ((o.t + o.play) / 2.0, (lo + hi) / 2.0, o.pole + b[3] - b[1]);
    let fig = area_of(ring);
    let body = union(fig.clone(), &[area_of(soften(&rod(sw, lo + 0.25 * (hi - lo), o.spike), (0.06 * sw).max(0.4), 0.0))])?;
    // Hohlkehle, wo der Stab in die Figur läuft
    let outer = body.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    let body = area_of(soften(&outer, 0.0, (0.3 * sw).max(o.tool / 2.0 + 0.1)));
    let a = cut(body, &[area_of(slot(-s, mid - o.play / 2.0, s, top + 5.0, o.tool, [true, true, false, false]))])?;
    let c = cut(fig, &[area_of(slot(-s, o.pole - 5.0, s, mid + o.play / 2.0, o.tool, [false, false, true, true]))])?;
    if a.len() != 1 || c.len() != 1 {
        return Err("shape".into());
    }
    Ok(Made {
        pieces: vec![Piece::new("stakeFig", a, vec![Place::front([0.0, o.t / 2.0, 0.0])]), Piece::new("stakeHalf", c, vec![Place::side([-o.t / 2.0, 0.0, 0.0])])],
        size: [b[2] - b[0], top + o.spike],
        loose: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{rect, thinnest};
    use crate::kit::clash;

    fn post() -> Post {
        Post { sw: 40.0, pole: 300.0, spike: 200.0, margin: 9.0, gap: 10.0, screw: 4.0, open: false, link: 3.0, t: 8.0, tool: 0.0 }
    }
    #[test]
    fn a_signpost_has_one_arrow_per_name() {
        let texts: Vec<Multi> = [90.0, 60.0, 120.0].iter().map(|w| rect(0.0, 0.0, *w, 25.0)).collect();
        for (tool, open) in [(0.0, false), (3.0, false), (0.0, true)] {
            let o = Post { tool, open, ..post() };
            let m = signpost(&o, &texts, 120.0, 25.0).unwrap();
            assert_eq!(m.pieces.len(), 4);
            assert_eq!(clash(&m.pieces, o.t, 0.05), None);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{}", p.name);
                // zwei Schrauben je Pfeil, im Pfosten alle sechs
                let holes = p.area[0].len() - 1;
                assert_eq!(holes, if p.name == "stakePost" { 6 } else { 2 + open as usize }, "{} {tool}", p.name);
            }
        }
        // von Hand: 300 + 3 · (25 + 18) + 2 · 10 + 16 + 200 = 665
        assert!((signpost(&post(), &texts, 120.0, 25.0).unwrap().size[1] - 665.0).abs() < 1e-9);
    }
    #[test]
    fn every_figure_can_be_crossed() {
        for id in FIGURES {
            let form = crate::contours::contour(id, 1.0).unwrap();
            for (size, t, tool) in [(120.0, 3.0, 0.0), (250.0, 10.0, 4.0)] {
                let o = Cross { form: form.clone(), size, pole: 150.0, spike: 120.0, sw: 16.0, t, play: 0.15, tool };
                let m = crossed(&o).unwrap_or_else(|e| panic!("{id} {size}: {e}"));
                assert_eq!(clash(&m.pieces, t, 0.05), None, "{id} {size}");
                for p in &m.pieces {
                    // am dünnsten ist die Spitze im Boden
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 1.4 || th.1[1] < -0.4 * o.spike, "{id} {size} {}: {th:?}", p.name);
                }
            }
        }
    }
}
