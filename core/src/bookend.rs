//! BUCHSTÜTZEN: eine Platte liegt unter den Büchern, eine steht daran, zwei Rippen stützen von außen. Alles steckt mit Zapfen zusammen.
//! Die linke Stütze steht mit ihrer Innenseite bei x = 0, die Bücher sind rechts davon; die rechte ist dieselbe, um 180° gedreht.
use crate::flatkit::{area_of, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{gap, panel, put, widest};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const RIBS: [&str; 3] = ["curve", "round", "slant"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Tiefe im Regal, Höhe
    pub d: f64,
    pub h: f64,
    /// so weit reicht die Bodenplatte unter die Bücher, so weit stehen die Rippen nach außen
    pub under: f64,
    pub out: f64,
    pub t: f64,
    pub top: String,
    pub rib: String,
    /// Form (Ø 1) als Ausschnitt in den Rippen und groß in der Platte; leer = keine
    pub in_rib: Vec<XY>,
    pub in_plate: Vec<XY>,
    pub pair: bool,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Ends {
    /// Boden, Rippe, linke Platte, rechte Platte
    pub pieces: Vec<Piece>,
    /// Feld für Text auf der Außenseite der Platten
    pub text: [f64; 4],
    /// Größe der Motive in Rippe und Platte, 0 = keins oder kein Platz
    pub motifs: XY,
}

pub fn ends(o: &Opts) -> Result<Ends, String> {
    let (d, h, t, tool) = (o.d, o.h, o.t, o.tool);
    let e = (1.5 * t).max(8.0);
    let margin = (2.0 * t).max(6.0);
    let mut out = Ends::default();
    let soft = |q: Vec<XY>| area_of(if tool > 0.0 { soften(&q, tool / 2.0, 0.0) } else { q });
    let size = |r: f64| if r >= 6.0f64.max(tool) { 2.0 * r } else { 0.0 };

    // --- Rippe: x von −out bis 0 (dort steht die Platte), y nach oben
    let high = 0.7 * h;
    let tip = (2.0 * t).max(12.0).min(0.4 * o.out);
    let bow: Vec<XY> = (0..=48)
        .map(|i| i as f64 / 48.0)
        .map(|u| (PI / 2.0 * u).sin_cos())
        .map(|(s, c)| match o.rib.as_str() {
            "round" => [-tip - (o.out - tip) * c, tip + (high - tip) * s],
            _ => [-tip - (o.out - tip) * (1.0 - s), tip + (high - tip) * (1.0 - c)],
        })
        .collect();
    let mut ring: Vec<XY> = vec![[-o.out, 0.0], [0.0, 0.0], [0.0, high]];
    if o.rib == "slant" {
        ring.extend([[-tip, high], [-o.out, tip]]);
    } else {
        ring.extend(bow.iter().rev());
    }
    let (low, up) = (tabs(o.out, 80.0, t), tabs(high, 70.0, t));
    let mut tn = tenons([-o.out, 0.0], [0.0, 0.0], &low, t);
    tn.extend(tenons([0.0, 0.0], [0.0, high], &up, t));
    let mut cuts = vec![];
    if o.in_rib.len() > 2 {
        let (c, r) = widest(&ring);
        out.motifs[0] = size(r - margin);
        if out.motifs[0] > 0.0 {
            cuts.push(soft(put(&o.in_rib, c, out.motifs[0], 0.0)));
        }
    }
    let rib = plate(with_tenons(area_of(ring), &tn, tool)?, &cuts)?;
    // Mitte der Rippen von vorn; hinten spiegelgleich
    let ys = [e + t / 2.0, d - e - t / 2.0];

    // --- stehende Platte, von außen gesehen
    let ring: Vec<XY> = panel(&o.top, d, h).iter().map(|q| [q[0] + d / 2.0, q[1]]).collect();
    let foot = tabs(d - 2.0 * (e + t), 60.0, t).iter().map(|q| [q[0] + e + t, q[1] + e + t]).collect::<Vec<_>>();
    let mut cuts: Vec<Multi> = ys.iter().flat_map(|y| mortises([*y, 0.0], true, &up, t, o.play, tool)).collect();
    let free = d / 2.0 - e - t;
    let c = [d / 2.0, 0.52 * h];
    if o.in_plate.len() > 2 {
        out.motifs[1] = size((gap(&ring, c) - margin).min(free - margin / 2.0).min(0.3 * h));
        if out.motifs[1] > 0.0 {
            cuts.push(soft(put(&o.in_plate, c, out.motifs[1], 0.0)));
        }
    }
    out.text = [e + t + 5.0, 0.2 * h, d - e - t - 5.0, (0.75 * h).min(h - 0.4 * d).max(0.45 * h)];
    let back = plate(with_tenons(area_of(ring), &tenons([0.0, 0.0], [d, 0.0], &foot, t), tool)?, &cuts)?;

    // --- Boden: Schlitze für die Platte (bei x = −t … 0) und die Rippen
    let mut cuts = mortises([-t / 2.0, 0.0], true, &foot, t, o.play, tool);
    for y in ys {
        cuts.extend(mortises([-t - o.out, y], false, &low, t, o.play, tool));
    }
    let base = plate(area_of(round_rect(-t - o.out - e, 0.0, o.under, d, (0.1 * d).max(4.0))), &cuts)?;

    // rechte Stütze: um die Mitte zwischen beiden gedreht, 24 mm Abstand
    let s = o.under + 12.0;
    let turned = |p: Place| Place { o: [2.0 * s - p.o[0], d - p.o[1], p.o[2]], u: [-p.u[0], -p.u[1], p.u[2]], v: [-p.v[0], -p.v[1], p.v[2]] };
    let both = |list: Vec<Place>| if o.pair { list.iter().copied().chain(list.iter().map(|p| turned(*p))).collect() } else { list };
    out.pieces.push(Piece::new("bookBase", base, both(vec![Place::flat([0.0; 3])])));
    out.pieces.push(Piece::new("bookRib", rib, both(ys.iter().map(|y| Place::front([-t, y + t / 2.0, t])).collect())));
    // Oberseite nach außen
    let at = Place { o: [0.0, d, t], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] };
    out.pieces.push(Piece::new("bookPlate", back.clone(), vec![at]));
    if o.pair {
        out.pieces.push(Piece::new("bookPlate", back, vec![turned(at)]));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, span, thinnest};
    use crate::kit::{clash, inside};
    use crate::motifs::TOPS;

    fn defaults() -> Opts {
        Opts { d: 140.0, h: 180.0, under: 110.0, out: 60.0, t: 5.0, top: "arch".into(), rib: "round".into(), in_rib: circle([0.0, 0.0], 0.5), in_plate: circle([0.0, 0.0], 0.5), pair: true, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_pair_goes_together() {
        for top in TOPS {
            for rib in RIBS {
                for (d, h, under, out, t, tool, pair) in [(140.0, 180.0, 110.0, 60.0, 5.0, 0.0, true), (120.0, 150.0, 90.0, 45.0, 3.0, 0.0, true), (200.0, 240.0, 150.0, 90.0, 9.0, 6.0, false)] {
                    let o = Opts { top: top.into(), rib: rib.into(), d, h, under, out, t, tool, pair, ..defaults() };
                    let s = ends(&o).unwrap();
                    let name = format!("{top} {rib} {t}");
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), if pair { 8 } else { 4 }, "{name}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 3.0, "{name} {}: {th:?}", p.name);
                    }
                    assert!(s.motifs[1] > 40.0, "{name}: {:?}", s.motifs);
                    let q = s.text;
                    assert!(q[2] - q[0] > 0.4 * d && q[3] - q[1] > 0.2 * h, "{name}: {q:?}");
                }
            }
        }
    }
    /// von Hand: Boden 110 unter den Büchern, außen 5 + 60 + 8; alles steht zwischen Vorder- und Hinterkante, das Schriftfeld
    /// liegt ohne Motiv ganz auf der Platte
    #[test]
    fn sizes_by_hand() {
        let s = ends(&Opts { in_plate: vec![], ..defaults() }).unwrap();
        assert_eq!(span(&s.pieces[0].area), [-73.0, 0.0, 110.0, 140.0]);
        // Platten steht mit der Innenseite bei x = 0, die rechte bei 2 · (110 + 12) = 244
        assert_eq!((s.pieces[2].at[0].at(70.0, 50.0, 0.0), s.pieces[3].at[0].at(70.0, 50.0, 0.0)), ([0.0, 70.0, 55.0], [244.0, 70.0, 55.0]));
        // die gravierte Seite zeigt nach außen
        assert_eq!((s.pieces[2].at[0].n()[0], s.pieces[3].at[0].n()[0]), (-1.0, 1.0));
        let q = s.text;
        assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[2].area, q[k[0]], q[k[1]])));
        assert_eq!(s.motifs[1], 0.0);
    }
}
