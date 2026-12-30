//! OBERES ENDE DER MESSLATTE: Umriss über der Breite `w`, von rechts nach links (ohne die beiden Ecken), dazu Linien zum Ritzen.
//! y = 0 ist die Oberkante der geraden Leiste.
use crate::flatkit::XY;
use std::f64::consts::PI;

#[cfg(test)]
const MORE: [&str; 8] = ["pencil", "rocket", "castle", "cat", "gothic", "wave", "steps", "bear"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crown {
    pub high: f64,
    pub ring: Vec<XY>,
    pub lines: Vec<Vec<XY>>,
}
fn smooth(from: XY, to: XY, n: usize, f: impl Fn(f64) -> f64) -> Vec<XY> {
    (0..=n).map(|i| i as f64 / n as f64).map(|k| [from[0] + (to[0] - from[0]) * k, f(k)]).collect()
}
/// `tool` = Fräser: innere Ecken werden so weit gerundet
pub fn crown(top: &str, w: f64, tool: f64) -> Option<Crown> {
    let mirror = |half: &[XY]| -> Vec<XY> { half.iter().copied().chain(half.iter().rev().map(|q| [w - q[0], q[1]])).collect() };
    Some(match top {
        // Bleistift: Holzkegel mit stumpfer Mine
        "pencil" => {
            let (h, b) = (0.85 * w, 0.055 * w);
            let slope = |y: f64| w / 2.0 + b + (w / 2.0 - b) * (1.0 - y / h);
            let ring = mirror(&[[slope(h - 0.02 * w), h - 0.02 * w], [w / 2.0 + 0.6 * b, h]]);
            // Grenze zwischen Lack und Holz in drei Bögen, darüber die Mine
            let y = 0.7 * h;
            let wave: Vec<XY> = (0..=36).map(|i| i as f64 / 36.0).map(|k| [1.0 + (w - 2.0) * k, 0.0 - 0.05 * w * (3.0 * PI * k).sin().abs()]).collect();
            let lead: Vec<XY> = smooth([slope(y) - 0.5, 0.0], [w - slope(y) + 0.5, 0.0], 12, |k| y - 0.03 * w * (PI * k).sin());
            Crown { high: h, ring, lines: vec![wave, lead] }
        }
        // Rakete: runde Spitze, unten ein Ring
        "rocket" => {
            let h = 0.95 * w;
            // Kreisbogen, der unten senkrecht beginnt und oben in der Mitte endet
            let r = (h * h + w * w / 4.0) / w;
            let half: Vec<XY> = (1..40).map(|i| h * i as f64 / 40.0).map(|y| [w - r + (r * r - y * y).sqrt(), y]).collect();
            // stumpf statt nadelspitz
            let half: Vec<XY> = half.into_iter().filter(|q| q[0] > w / 2.0 + 0.03 * w).collect();
            let high = half.last().map_or(h, |q| q[1]) + 0.02 * w;
            let mut ring = half.clone();
            ring.push([w / 2.0, high]);
            ring.extend(half.iter().rev().map(|q| [w - q[0], q[1]]));
            let at = |y: f64| w - r + (r * r - y * y).sqrt();
            let line = |y: f64| vec![[at(y) - 1.0, y], [w - at(y) + 1.0, y]];
            Crown { high, ring, lines: vec![line(0.02 * w), line(0.08 * w)] }
        }
        // Burg: drei Zinnen, die Lücken breit genug für den Fräser
        "castle" => {
            let h = 0.22 * w;
            let g = (0.2 * w).max(tool + 0.5);
            let m = (w - 2.0 * g) / 3.0;
            let mut ring = vec![[w, h], [w - m, h]];
            ring.extend([[w - m, 0.0], [w - m - g, 0.0], [w - m - g, h], [m + g, h], [m + g, 0.0], [m, 0.0], [m, h], [0.0, h]]);
            Crown { high: h, ring, lines: vec![vec![[1.0, -0.04 * w], [w - 1.0, -0.04 * w]]] }
        }
        // Katze: zwei Ohren, dazwischen ein flacher Bogen
        "cat" => {
            let h = 0.42 * w;
            let half = [[w, 0.3 * h], [0.985 * w, 0.9 * h], [0.95 * w, h], [0.9 * w, 0.97 * h], [0.68 * w, 0.42 * h]];
            let mut ring: Vec<XY> = half.to_vec();
            ring.extend((1..12).map(|i| i as f64 / 12.0).map(|k| [w * (0.68 - 0.36 * k), h * (0.42 + 0.1 * (PI * k).sin())]));
            ring.extend(half.iter().rev().map(|q| [w - q[0], q[1]]));
            let ear = vec![[0.93 * w, 0.42 * h], [0.92 * w, 0.8 * h], [0.79 * w, 0.52 * h]];
            Crown { high: h, ring, lines: vec![ear.clone(), ear.iter().map(|q| [w - q[0], q[1]]).collect()] }
        }
        id => {
            let high = crate::motifs::ridge_high(id) * w;
            let ring = crate::motifs::ridge(id, w, high)?.into_iter().map(|q| [q[0] + w / 2.0, q[1]]).filter(|q| q[1] > 0.0 || (q[0] > 0.0 && q[0] < w)).collect();
            Crown { high, ring, lines: vec![] }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{area_of, thinnest};

    #[test]
    fn every_crown_closes_the_board() {
        for top in MORE {
            for (w, tool) in [(120.0, 0.0), (60.0, 0.0), (180.0, 6.0), (90.0, 3.0)] {
                let c = crown(top, w, tool).unwrap();
                let max = c.ring.iter().map(|q| q[1]).fold(0.0, f64::max);
                assert!((max - c.high).abs() < 1e-9, "{top} {max} {}", c.high);
                // spiegelgleich und im Uhrzeigersinn: x läuft von rechts nach links
                for (a, b) in c.ring.iter().zip(c.ring.iter().rev()) {
                    assert!((a[0] + b[0] - w).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9, "{top}: {a:?} {b:?}");
                }
                let mut ring = vec![[0.0, -100.0], [w, -100.0], [w, 0.0]];
                ring.extend(c.ring.iter().copied());
                ring.push([0.0, 0.0]);
                let area = area_of(ring.clone());
                let th = thinnest(&area).map_or(99.0, |q| q.0);
                assert!(th > 0.05 * w, "{top} {w}: {th}");
                // Linien liegen auf dem Holz
                let q = crate::motifs::finer(&ring, 400);
                for p in c.lines.iter().flatten() {
                    assert!(crate::motifs::gap(&q, *p) > 0.1, "{top} {w}: {p:?}");
                }
            }
        }
        assert!(crown("round", 100.0, 0.0).is_none());
    }
}
