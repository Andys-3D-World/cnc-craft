//! MOTIVE IN EINER BELIEBIGEN FORM VERTEILEN: Abstand zum Rand, die breiteste Stelle einer Form und kleine Formen im Raster.
//! Formen sind Ringe ohne doppelten Endpunkt, wie sie `boxpattern::tile` liefert (Mitte 0, Ø 1).
use crate::flatkit::{round_rect, XY};
use std::f64::consts::PI;

/// obere Kante einer stehenden Platte
pub const TOPS: [&str; 3] = ["arch", "house", "flat"];

/// Abstand zum Umriss, innen größer als 0
pub fn gap(ring: &[XY], q: XY) -> f64 {
    let n = ring.len();
    let (mut d, mut inside) = (f64::MAX, false);
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let k = (((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
        d = d.min((a[0] + e[0] * k - q[0]).hypot(a[1] + e[1] * k - q[1]));
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    if inside { d } else { -d }
}
pub fn bounds(ring: &[XY]) -> [f64; 4] {
    ring.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
/// Mitte und Halbmesser des größten Kreises in der Form: grobes Raster, dann immer feiner um die beste Stelle
pub fn widest(ring: &[XY]) -> (XY, f64) {
    let b = bounds(ring);
    let mut at = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let mut best = gap(ring, at);
    let mut step = [(b[2] - b[0]) / 24.0, (b[3] - b[1]) / 24.0];
    let mut half = 12i32;
    while step[0].max(step[1]) > 1e-4 * (b[2] - b[0]).max(b[3] - b[1]) {
        let c = at;
        for i in -half..=half {
            for j in -half..=half {
                let q = [c[0] + i as f64 * step[0], c[1] + j as f64 * step[1]];
                let g = gap(ring, q);
                // bei Gleichstand bleibt die Mitte
                if g > best + 1e-9 {
                    (best, at) = (g, q);
                }
            }
        }
        step = step.map(|s| s / 3.0);
        half = 4;
    }
    (at, best)
}
/// eine Form (Ø 1) an ihren Platz: Ø `d`, um `turn` gedreht (0 = aufrecht)
pub fn put(tile: &[XY], at: XY, d: f64, turn: f64) -> Vec<XY> {
    let (s, c) = turn.sin_cos();
    tile.iter().map(|q| [at[0] + d * (q[0] * c - q[1] * s), at[1] + d * (q[0] * s + q[1] * c)]).collect()
}
/// Kleine Formen im Dreiecksraster um die Mitte (0, `cy`): `margin` vom Rand weg, `web` voneinander und von den Kreisen `keep`
pub fn scatter(ring: &[XY], cy: f64, margin: f64, size: f64, web: f64, tiles: &[Vec<XY>], keep: &[(XY, f64)]) -> Vec<Vec<XY>> {
    if tiles.is_empty() || !(size > 0.0) {
        return vec![];
    }
    let b = bounds(ring);
    let (p, r) = (size + web, size / 2.0);
    let row = p * 3f64.sqrt() / 2.0;
    let (ni, nj) = (((b[2] - b[0]) / p).ceil() as i64 + 1, ((b[3] - b[1]) / row).ceil() as i64 + 1);
    let mut out = vec![];
    for j in -nj..=nj {
        for i in -ni..=ni {
            let c = [i as f64 * p + if j.rem_euclid(2) == 1 { p / 2.0 } else { 0.0 }, cy + j as f64 * row];
            if gap(ring, c) >= r + margin - 1e-9 && keep.iter().all(|k| (c[0] - k.0[0]).hypot(c[1] - k.0[1]) >= k.1 + r + web - 1e-9) {
                out.push(put(&tiles[(i + 2 * j).rem_euclid(tiles.len() as i64) as usize], c, size, 0.0));
            }
        }
    }
    out
}
/// Formen nebeneinander in einem Rechteck, so hoch wie das Rechteck; so viele, wie hineinpassen, in der Mitte
pub fn row(b: [f64; 4], tiles: &[Vec<XY>]) -> Vec<Vec<XY>> {
    let (w, d) = (b[2] - b[0], (b[3] - b[1]).min(b[2] - b[0]));
    if tiles.is_empty() || !(d > 1.0) {
        return vec![];
    }
    let step = 1.35 * d;
    let n = ((w - d) / step + 1e-9).floor() as usize + 1;
    let x0 = (b[0] + b[2]) / 2.0 - (n - 1) as f64 * step / 2.0;
    (0..n).map(|i| put(&tiles[i % tiles.len()], [x0 + i as f64 * step, (b[1] + b[3]) / 2.0], d, 0.0)).collect()
}
/// Runde Stellen feiner: jede Kante zwischen zwei flachen Knicken (unter 25°) wird zu einem Bogen aus `n` Stücken. Echte Ecken
/// und gerade Seiten bleiben. Für kleine Vorlagen, die groß geschnitten werden
pub fn finer(ring: &[XY], n: usize) -> Vec<XY> {
    let k = ring.len();
    if k < 3 {
        return ring.to_vec();
    }
    let at = |i: usize| ring[i % k];
    let dir = |a: XY, b: XY| { let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12); [(b[0] - a[0]) / l, (b[1] - a[1]) / l] };
    let flat = 25f64.to_radians().cos();
    let mut out = vec![];
    for i in 0..k {
        let (p, a, b, c) = (at(i + k - 1), at(i), at(i + 1), at(i + 2));
        let (d0, d, d1) = (dir(p, a), dir(a, b), dir(b, c));
        out.push(a);
        let soft = |u: XY, v: XY| { let q = u[0] * v[0] + u[1] * v[1]; q > flat && q < 1.0 - 1e-7 };
        let (s0, s1) = (soft(d0, d), soft(d, d1));
        if !s0 && !s1 {
            continue;
        }
        // Richtung an einem flachen Knick = Mitte der beiden Kanten, an einer Ecke die Kante selbst
        let mid = |u: XY, v: XY| dir([0.0; 2], [u[0] + v[0], u[1] + v[1]]);
        let (t0, t1) = (if s0 { mid(d0, d) } else { d }, if s1 { mid(d, d1) } else { d });
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        for j in 1..n {
            let s = j as f64 / n as f64;
            let (h0, h1, g0, g1) = (2.0 * s.powi(3) - 3.0 * s * s + 1.0, 3.0 * s * s - 2.0 * s.powi(3), s.powi(3) - 2.0 * s * s + s, s.powi(3) - s * s);
            out.push([0, 1].map(|m| h0 * a[m] + h1 * b[m] + l * (g0 * t0[m] + g1 * t1[m])));
        }
    }
    out
}
/// Umriss der Platte, unten in der Mitte bei (0, 0)
pub fn panel(top: &str, w: f64, h: f64) -> Vec<XY> {
    let r = w / 2.0;
    match top {
        "house" => vec![[-r, 0.0], [r, 0.0], [r, (h - 0.45 * w).max(0.3 * h)], [0.0, h], [-r, (h - 0.45 * w).max(0.3 * h)]],
        "flat" => {
            let mut p = vec![[-r, 0.0], [r, 0.0]];
            p.extend(round_rect(-r, 0.0, r, h, (0.12 * w).min(0.4 * h)).into_iter().filter(|q| q[1] > h * 0.5));
            p
        }
        _ => {
            // Halbkreis, bei einer niedrigen Platte flacher
            let k = r.min(0.8 * h);
            let mut p = vec![[-r, 0.0], [r, 0.0]];
            p.extend((0..=72).map(|i| PI * i as f64 / 72.0).map(|a| [r * a.cos(), h - k + k * a.sin()]));
            p
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// von Hand: Höhe 10, Breite 40: Schritt 13,5, drei Stück von 13 bis 40 … Mitte 20
    #[test]
    fn a_row_fills_the_strip() {
        let sq = vec![vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]];
        let r = row([0.0, 5.0, 40.0, 15.0], &sq);
        assert_eq!(r.len(), 3);
        assert_eq!((bounds(&r[0]), bounds(&r[2])), ([1.5, 5.0, 11.5, 15.0], [28.5, 5.0, 38.5, 15.0]));
        // schmaler als hoch: eine, so breit wie der Platz
        assert_eq!(bounds(&row([0.0, 0.0, 6.0, 20.0], &sq)[0]), [0.0, 7.0, 6.0, 13.0]);
        assert!(row([0.0, 0.0, 0.0, 20.0], &sq).is_empty() && row([0.0, 0.0, 9.0, 9.0], &[]).is_empty());
    }

    /// aus einem 48-Eck wird fast ein Kreis, ein Quadrat bleibt ein Quadrat
    #[test]
    fn round_places_get_finer() {
        let c: Vec<XY> = (0..48).map(|i| PI * i as f64 / 24.0).map(|a| [100.0 * a.cos(), 100.0 * a.sin()]).collect();
        let far = |p: &[XY]| (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); (100.0 - ((a[0] + b[0]) / 2.0).hypot((a[1] + b[1]) / 2.0)).abs() }).fold(0.0, f64::max);
        assert!(far(&c) > 0.2 && far(&finer(&c, 4)) < 0.015, "{}", far(&finer(&c, 4)));
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(finer(&sq, 4), sq);
    }

    /// von Hand: Quadrat 10 × 10, Dreieck 3-4-5 mit Inkreis 1, Muster in einem 40er-Quadrat
    #[test]
    fn distances_and_the_widest_place() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!((gap(&sq, [5.0, 2.0]), gap(&sq, [-3.0, 5.0]), gap(&sq, [13.0, 14.0])), (2.0, -3.0, -5.0));
        let (c, r) = widest(&[[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]]);
        assert!((r - 1.0).abs() < 1e-3 && (c[0] - 1.0).abs() < 3e-3 && (c[1] - 1.0).abs() < 3e-3, "{c:?} {r}");
        let up = put(&[[0.0, 0.5]], [10.0, 0.0], 4.0, std::f64::consts::FRAC_PI_2);
        assert!((up[0][0] - 8.0).abs() < 1e-9 && up[0][1].abs() < 1e-9);
        let big = [[-20.0, 0.0], [20.0, 0.0], [20.0, 40.0], [-20.0, 40.0]];
        let dot = vec![crate::flatkit::circle([0.0, 0.0], 0.5)];
        // Ø 8, Steg 2: Mitten alle 10, Rand 5 → Reihe um x = 0 mit drei, versetzte Reihen (±5) mit zwei; Reihen alle 8,66
        assert_eq!(scatter(&big, 20.0, 5.0, 8.0, 2.0, &dot, &[]).len(), 3 + 2 + 2);
        assert_eq!(scatter(&big, 20.0, 5.0, 8.0, 2.0, &dot, &[([0.0, 20.0], 4.0)]).len(), 6);
        assert!(scatter(&big, 20.0, 17.0, 8.0, 2.0, &dot, &[]).is_empty());
    }
}
