//! WEITERE MUSTER FÜR FLEX-SCHARNIERE (zu generators.rs `living_hinge`): Zickzack-Schnitte, schmale Rauten und Linsen.
//! Ein Schnitt geht wie bei den anderen Mustern von `a` bis `b` an der Stelle `x`.
use crate::flatkit::XY;
use std::f64::consts::PI;

#[cfg(test)]
const PATTERNS: [&str; 3] = ["zigzag", "diamond", "lens"];

/// Punkte, geschlossen?, Länge des Schnitts. `amp`: Ausschlag des Zickzacks, `wide`: Breite von Raute und Linse
pub fn cut_at(pattern: &str, x: f64, a: f64, b: f64, h: f64, amp: f64, wide: f64) -> Option<(Vec<XY>, bool, f64)> {
    let long = |p: &[XY]| p.windows(2).map(|e| (e[1][0] - e[0][0]).hypot(e[1][1] - e[0][1])).sum::<f64>();
    let w = wide.min(b - a) / 2.0;
    let (pts, closed) = match pattern {
        "zigzag" => {
            // Zacken liegen in jeder Reihe an derselben Stelle, damit die Streifen überall gleich breit sind
            let step = (2.0 * amp).max(1.5);
            let at = |y: f64| {
                let u = ((y - h / 2.0) / step).rem_euclid(2.0);
                x + amp * (if u < 1.0 { 2.0 * u - 1.0 } else { 3.0 - 2.0 * u })
            };
            let mut p = vec![[at(a), a]];
            let first = ((a - h / 2.0) / step).floor() as i64 + 1;
            let mut k = first;
            while h / 2.0 + k as f64 * step < b - 1e-6 {
                let y = h / 2.0 + k as f64 * step;
                if y > a + 1e-6 {
                    p.push([at(y), y]);
                }
                k += 1;
            }
            p.push([at(b), b]);
            (p, false)
        }
        "diamond" => (vec![[x, a], [x + w, (a + b) / 2.0], [x, b], [x - w, (a + b) / 2.0], [x, a]], true),
        "lens" => {
            let n = (((b - a) / 1.0).ceil() as usize).clamp(8, 80);
            let side = |s: f64| (0..n).map(move |i| i as f64 / n as f64).map(move |u| (u, s * (PI * u).sin()));
            let mut p: Vec<XY> = side(w).map(|(u, d)| [x + d, a + (b - a) * u]).collect();
            p.extend(side(-w).map(|(u, d)| [x + d, b - (b - a) * u]));
            p.push(p[0]);
            (p, true)
        }
        _ => return None,
    };
    let l = long(&pts);
    Some((pts, closed, l))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_keep_their_length_and_width() {
        for p in PATTERNS {
            for (a, b) in [(0.0, 20.0), (7.3, 31.0), (40.0, 100.0)] {
                let (pts, closed, l) = cut_at(p, 50.0, a, b, 100.0, 1.0, 1.2).unwrap();
                let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |m, q| (m.0.min(q[1]), m.1.max(q[1])));
                assert!((lo - a).abs() < 1e-9 && (hi - b).abs() < 1e-9, "{p}");
                let side = pts.iter().map(|q| (q[0] - 50.0).abs()).fold(0.0, f64::max);
                assert!(side <= 1.0 + 1e-9 && side > if p == "zigzag" { 0.9 } else { 0.59 }, "{p} {side}");
                assert_eq!(closed, p != "zigzag");
                assert!(l > (b - a) * if closed { 2.0 } else { 1.0 } && l < (b - a) * 2.6, "{p} {l}");
                assert!(pts.windows(2).all(|e| (e[1][0] - e[0][0]).hypot(e[1][1] - e[0][1]) > 0.01), "{p}");
            }
        }
        assert!(cut_at("lines", 0.0, 0.0, 1.0, 1.0, 1.0, 1.0).is_none());
    }
}
