//! TORTENPLATTE: eine glatte Platte in allen Formen der Etagere auf einem Kreuzfuß. Der Fuß kommt vom Pflanzenständer (plantstand.rs),
//! seine Zapfen enden bündig in der Platte, damit die Torte eben steht. Gehört zu tierstand.rs.
use crate::flatkit::area_of;
use crate::kit::{plate, Piece};
use crate::plantstand;
use crate::polyclip::Multi;
use crate::tierstand::{outline, rim, Opts, Tier};

/// kleinste Höhe der Platte über dem Tisch
pub fn least(t: f64) -> f64 {
    5.0 * t
}
/// `low` = Breite der Platte, `gap` = ihre Höhe über dem Tisch
pub fn cake(o: &Opts) -> Result<Tier, String> {
    let t = o.t;
    let (ring, inner) = outline(&o.shape, o.low);
    // der Fuß passt in den Kreis, der in die Platte passt; der Pflanzenständer rechnet mit einem Rand und 2 mm Luft um den Topf
    let d = 2.0 * inner;
    let pot = d - 4.0 - 2.0 * (2.0 * t).max(12.0);
    if o.gap < least(t) - 1e-9 || pot < 12.0 * t {
        return Err("small".into());
    }
    let leg = plantstand::Opts { kind: "cross".into(), pot, h: o.gap + t, shape: "round".into(), ring: false, rise: 0.0, n: 1, w: 0.0, motif: vec![], size: 0.0, t, play: o.play, tool: o.tool };
    let mut s = plantstand::stand(&leg)?;
    let top = s.pieces.pop().ok_or("top")?;
    // Schlitze aus der runden Platte übernehmen; außerhalb davon ist Platz für die Motive
    let slots: Vec<Multi> = top.area.first().ok_or("top")?[1..].iter().map(|r| area_of(r[..r.len() - 1].to_vec())).collect();
    let keep = slots.iter().flatten().flatten().flatten().map(|q| q[0].hypot(q[1])).fold(0.0, f64::max) + (1.5 * t).max(6.0);
    let (cuts, marks, motifs) = rim(o, inner, keep);
    let mut deck = Piece::new("tierPlate", plate(area_of(ring), &[slots, cuts].concat())?, top.at.clone());
    deck.marks = marks;
    let mut out = Tier { tall: o.gap + t, plates: vec![[o.low, 0.0]], motifs, ..Default::default() };
    for p in &mut s.pieces {
        p.name = "tierLeg".into();
    }
    out.pieces = s.pieces;
    out.pieces.push(deck);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, thinnest};
    use crate::kit::clash;
    use crate::tierstand::{MORE, SHAPES};

    #[test]
    fn every_plate_stands_on_its_foot() {
        for shape in SHAPES.iter().chain(&MORE) {
            for (low, gap, t, tool, open) in [(300.0, 90.0, 4.0, 0.0, true), (260.0, 60.0, 6.0, 3.0, false), (420.0, 200.0, 9.0, 6.0, true), (300.0, 45.0, 9.0, 0.0, true)] {
                let o = Opts { shape: shape.to_string(), n: 1, low, high: low, gap, t, top: "plain".into(), tiles: vec![circle([0.0, 0.0], 0.5)], size: 14.0, open, cup: 0.0, play: 0.15, tool };
                let name = format!("{shape} {low} {t}");
                let m = cake(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(m.pieces.len(), 3, "{name}");
                assert_eq!(clash(&m.pieces, t, 0.03), None, "{name}");
                // die Platte liegt genau auf der Höhe, die eingestellt ist, und nichts steht darüber hinaus
                assert!((m.pieces[2].at[0].o[2] - gap).abs() < 1e-9 && (m.tall - gap - t).abs() < 1e-9, "{name}");
                for p in &m.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 3.4, "{name} {}: {th:?}", p.name);
                }
                assert!(m.motifs == 0 || m.motifs >= 8, "{name}: {}", m.motifs);
            }
        }
    }
}
