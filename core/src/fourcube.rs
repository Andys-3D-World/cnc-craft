//! VIER GEWINNT IN 3D: 4 × 4 Rundstäbe auf einem Brett, auf jeden passen vier Steine mit Loch. Wer zuerst vier in einer Reihe hat –
//! gerade, schräg, senkrecht oder quer durch den Raum –, gewinnt. Die eine Sorte Steine ist rund, die andere achteckig, so
//! braucht es keine Farbe. Das Brett ist aus zwei Lagen: oben mit Löchern, unten zu.
//! Welt: x nach rechts, y nach hinten, z nach oben; das Brett liegt um (0, 0) auf dem Tisch.
use crate::flatkit::{area_of, circle, round_rect, soften, XY};
use crate::kit::{plate, Piece, Place, V3};
use std::f64::consts::PI;

pub const N: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Ø der Steine und der Stäbe
    pub d: f64,
    pub rod: f64,
    pub t: f64,
    /// Spiel der Stäbe im Brett; auf den Stäben haben die Steine 1 mm Luft
    pub play: f64,
    pub men: bool,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Cube {
    pub pieces: Vec<Piece>,
    /// Mitte der Stäbe unten (sie stehen auf der unteren Lage) und ihre Länge
    pub rods: Vec<Place>,
    pub long: f64,
    pub count: [usize; 2],
    pub size: V3,
    /// Feld für den Namen auf dem Brett
    pub text: Option<(usize, [f64; 4])>,
}

pub fn cube(o: &Opts) -> Result<Cube, String> {
    let (t, d, hole) = (o.t, o.d, (o.rod + 1.0).max(o.tool));
    // Holz zwischen Loch und Rand des Steins
    if (d - hole) / 2.0 < (1.2 * t).clamp(4.0, 6.0) {
        return Err("small".into());
    }
    let pitch = d + 6.0;
    let edge = d / 2.0 + 8.0;
    let half = 1.5 * pitch + edge;
    // vorn ein Streifen für den Namen
    let front = 16.0;
    let at = |i: usize, j: usize| -> XY { [(i as f64 - 1.5) * pitch, (j as f64 - 1.5) * pitch] };
    let body = area_of(round_rect(-half, -half - front, half, half, 10.0));
    let holes: Vec<_> = (0..N * N).map(|k| area_of(circle(at(k % N, k / N), ((o.rod + o.play) / 2.0).max(o.tool / 2.0)))).collect();
    let deck = plate(body.clone(), &holes)?;
    // die Stäbe schauen etwas über den obersten Stein, damit man sie sieht
    let long = t + N as f64 * t + (0.6 * t).max(4.0);
    let mut out = Cube { long, size: [2.0 * half, 2.0 * half + front, t + long], text: Some((0, [-half + 12.0, -half - front + 6.0, half - 12.0, -half + 3.0])), ..Default::default() };
    out.rods = (0..N * N).map(|k| at(k % N, k / N)).map(|q| Place::flat([q[0], q[1], t])).collect();
    out.pieces = vec![Piece::new("frwDeck", deck, vec![Place::flat([0.0, 0.0, t])]), Piece::new("frwFloor", body, vec![Place::flat([0.0; 3])])];
    if o.men {
        let eight: Vec<XY> = (0..8).map(|k| (PI / 8.0 + k as f64 * PI / 4.0).sin_cos()).map(|(s, c)| [c * d / 2.0 / (PI / 8.0).cos(), s * d / 2.0 / (PI / 8.0).cos()]).collect();
        let bore = [area_of(circle([0.0; 2], hole / 2.0))];
        let mut men = [Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new("frwManA", plate(area_of(circle([0.0; 2], d / 2.0)), &bore)?, vec![]) }, Piece::new("frwManB", plate(area_of(soften(&eight, 1.0, 0.0)), &bore)?, vec![])];
        // ein angefangenes Spiel auf den Stäben, der Rest liegt gestapelt davor
        const PLAY: [&str; 16] = ["ab", "b", "", "a", "a", "ba", "bab", "", "", "abba", "a", "b", "b", "", "ab", "a"];
        for (k, s) in PLAY.iter().enumerate() {
            let q = at(k % N, k / N);
            for (i, c) in s.bytes().enumerate() {
                men[(c == b'b') as usize].at.push(Place::flat([q[0], q[1], 2.0 * t + i as f64 * t]));
            }
        }
        for (who, q) in men.iter_mut().enumerate() {
            let left = N * N * N / 2 - q.at.len();
            for k in 0..left {
                let (col, row) = ((k / 6) % 2, (k / 6) / 2);
                q.at.push(Place::flat([(who as f64 - 0.5) * half * 1.05 + (col as f64 - 0.5) * (d + 5.0), -half - front - 0.8 * d - 8.0 - row as f64 * (d + 5.0), (k % 6) as f64 * t]));
            }
            out.count[who] = q.at.len();
        }
        out.pieces.extend(men);
    }
    Ok(out)
}
#[cfg(test)]
pub fn preset() -> Opts {
    Opts { d: 28.0, rod: 6.0, t: 8.0, play: 0.1, men: true, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    #[test]
    fn every_cube_goes_together() {
        for (d, rod, t, tool) in [(28.0, 6.0, 8.0, 0.0), (22.0, 4.0, 4.0, 0.0), (45.0, 10.0, 12.0, 6.0), (30.0, 6.0, 10.0, 3.0)] {
            let s = cube(&Opts { d, rod, t, tool, ..preset() }).unwrap();
            let name = format!("{d} {rod} {t}");
            assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
            for p in &s.pieces {
                assert_eq!(p.area.len(), 1);
                assert!(thinnest(&p.area).map_or(99.0, |v| v.0) > 3.9, "{name} {}", p.name);
            }
            // 64 Steine, je Sorte 32; jeder Stab steht im Loch und in jedem Stein
            assert_eq!(s.count, [32, 32]);
            for r in &s.rods {
                assert!(!inside(&s.pieces[0].area, r.o[0], r.o[1]) && inside(&s.pieces[1].area, r.o[0], r.o[1]));
            }
            assert!(!inside(&s.pieces[2].area, 0.0, 0.0) && !inside(&s.pieces[3].area, 0.0, 0.0));
            let (_, b) = s.text.unwrap();
            assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[0].area, b[k[0]], b[k[1]])), "{name}: {b:?}");
        }
        assert!(cube(&Opts { d: 14.0, ..preset() }).is_err());
    }
    /// von Hand: Abstand 28 + 6 = 34, Brett 3 · 34 + 2 · (14 + 8) = 146 breit; Stab 8 im Brett + 4 · 8 + 4,8 = 44,8 lang
    #[test]
    fn sizes_by_hand() {
        let s = cube(&preset()).unwrap();
        assert!((s.size[0] - 146.0).abs() < 1e-9 && (s.long - 44.8).abs() < 1e-9, "{:?} {}", s.size, s.long);
        assert_eq!(s.rods.len(), 16);
    }
}
