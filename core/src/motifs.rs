//! MOTIVE IN EINER BELIEBIGEN FORM VERTEILEN: Abstand zum Rand, die breiteste Stelle einer Form und kleine Formen im Raster.
//! Formen sind Ringe ohne doppelten Endpunkt, wie sie `boxpattern::tile` liefert (Mitte 0, Ø 1).
use crate::flatkit::{round_rect, XY};
use std::f64::consts::PI;

/// obere Kante einer stehenden Platte; ab `gothic` aus `ridge`
pub const TOPS: [&str; 9] = ["arch", "house", "flat", "gothic", "wave", "steps", "castle", "cat", "bear"];

/// Abstand zum Umriss, innen größer als 0
pub fn gap(ring: &[XY], q: XY) -> f64 {
    let n = ring.len();
    let (mut d, mut inside) = (f64::MAX, false);
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        d = d.min(reach(a, b, q));
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    if inside { d } else { -d }
}
/// Schnelle Frage statt der ganzen Messung: None = näher als `rim` am Umriss, sonst Some(liegt innen). Gleiches Ergebnis wie
/// der Vergleich mit `gap`, aber Kanten weit weg werden übersprungen, und die erste zu nahe Kante beendet die Suche
pub fn side(ring: &[XY], q: XY, rim: f64) -> Option<bool> {
    let n = ring.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if a[1].min(b[1]) > q[1] + rim || a[1].max(b[1]) < q[1] - rim {
            continue;
        }
        if a[0].min(b[0]) <= q[0] + rim && a[0].max(b[0]) >= q[0] - rim && reach(a, b, q) < rim {
            return None;
        }
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    Some(inside)
}
/// Abstand eines Punkts zur Strecke a–b
fn reach(a: XY, b: XY, q: XY) -> f64 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let k = (((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
    (a[0] + e[0] * k - q[0]).hypot(a[1] + e[1] * k - q[1])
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
    let (mut half, mut near) = (12i32, 0);
    while step[0].max(step[1]) > 1e-4 * (b[2] - b[0]).max(b[3] - b[1]) {
        let c = at;
        for i in -half..=half {
            for j in -half..=half {
                let q = [c[0] + i as f64 * step[0], c[1] + j as f64 * step[1]];
                // schon die Kante, die eben im Weg war, ist oft zu nah: dann ist diese Stelle nicht besser
                if best > 0.0 && reach(ring[near], ring[(near + 1) % ring.len()], q) <= best {
                    continue;
                }
                if let Some(k) = (0..ring.len()).find(|&k| best > 0.0 && reach(ring[k], ring[(k + 1) % ring.len()], q) <= best) {
                    near = k;
                    continue;
                }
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
/// Aufsatz mit eigener Oberkante: `w` breit und `k` hoch, von rechts (w / 2) nach links, y = 0 ist die Höhe, auf der die Platte darunter endet
pub fn ridge(top: &str, w: f64, k: f64) -> Option<Vec<XY>> {
    let r = w / 2.0;
    let half: Vec<XY> = match top {
        // Spitzbogen aus zwei Kreisbögen
        "gothic" => (0..=36).map(|i| PI / 3.0 * i as f64 / 36.0).map(|a| [w * a.cos() - r, k * a.sin() / (PI / 3.0).sin()]).collect(),
        "wave" => (0..=36).map(|i| i as f64 / 36.0).map(|q| [r * (1.0 - q), k * (0.5 - 0.5 * (PI * q).cos())]).collect(),
        "steps" => vec![[r, k / 3.0], [0.68 * r, k / 3.0], [0.68 * r, 2.0 * k / 3.0], [0.36 * r, 2.0 * k / 3.0], [0.36 * r, k]],
        "castle" => vec![[r, k], [0.6 * r, k], [0.6 * r, 0.0], [0.2 * r, 0.0], [0.2 * r, k]],
        // zwei spitze Ohren, dazwischen ein flacher Bogen
        "cat" => {
            let mut p = vec![[r, 0.3 * k], [0.975 * r, 0.9 * k], [0.9 * r, k], [0.82 * r, 0.96 * k]];
            p.extend((0..=12).map(|i| i as f64 / 12.0).map(|q| [0.42 * r * (1.0 - q), k * (0.46 + 0.1 * (PI / 2.0 * q).sin())]));
            p
        }
        // Bogen mit zwei runden Ohren: von der Mitte unten aus gesehen gilt, was weiter außen liegt
        "bear" => {
            let (e, b) = (0.34 * r.min(k), 0.84 * k);
            let c = [0.68 * r, k - e];
            let p: Vec<XY> = (0..=90).map(|i| PI / 2.0 * i as f64 / 90.0).map(|a| (a.cos(), a.sin())).map(|(x, y)| {
                let arch = 1.0 / (x / r).hypot(y / b);
                let (along, side) = (c[0] * x + c[1] * y, c[0] * y - c[1] * x);
                let ear = if side.abs() < e { along + (e * e - side * side).sqrt() } else { 0.0 };
                [x * arch.max(ear), y * arch.max(ear)]
            }).collect();
            let high = p.iter().map(|q| q[1]).fold(0.0, f64::max);
            p.into_iter().map(|q| [q[0], q[1] * k / high]).collect()
        }
        _ => return None,
    };
    let left: Vec<XY> = half.iter().rev().filter(|q| q[0] > 1e-9).map(|q| [-q[0], q[1]]).collect();
    Some(half.into_iter().chain(left).collect())
}
/// so hoch ist der Aufsatz im Verhältnis zur Breite
pub fn ridge_high(top: &str) -> f64 {
    match top {
        "gothic" => 0.55,
        "castle" => 0.16,
        "bear" => 0.46,
        "steps" => 0.4,
        _ => 0.34,
    }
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
        _ if ridge(top, w, 1.0).is_some() => {
            let k = (ridge_high(top) * w).min(0.6 * h);
            let mut p = vec![[-r, 0.0], [r, 0.0]];
            p.extend(ridge(top, w, k).unwrap_or_default().into_iter().map(|q| [q[0], h - k + q[1]]));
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

    /// the quick answers are the same as the full measurement, on outlines with corners, curves and dents
    #[test]
    fn shortcuts_give_the_same_answer() {
        for id in ["star5", "cat", "cloud", "fish", "heart"] {
            let Some(r) = crate::contours::contour(id, 120.0) else { continue };
            for i in 0..60 {
                for j in 0..60 {
                    let q = [i as f64 * 2.7 - 80.0, j as f64 * 2.7 - 80.0];
                    for rim in [0.5, 6.0, 25.0] {
                        let g = gap(&r, q);
                        assert_eq!(side(&r, q, rim), if g.abs() < rim { None } else { Some(g > 0.0) }, "{id} {q:?} {rim} {g}");
                    }
                }
            }
            // dieselbe Suche ohne Abkürzung
            let b = bounds(&r);
            let mut at = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
            let (mut best, mut step, mut half) = (gap(&r, at), [(b[2] - b[0]) / 24.0, (b[3] - b[1]) / 24.0], 12);
            while step[0].max(step[1]) > 1e-4 * (b[2] - b[0]).max(b[3] - b[1]) {
                let c = at;
                for i in -half..=half {
                    for j in -half..=half {
                        let q = [c[0] + i as f64 * step[0], c[1] + j as f64 * step[1]];
                        if gap(&r, q) > best + 1e-9 {
                            (best, at) = (gap(&r, q), q);
                        }
                    }
                }
                (step, half) = (step.map(|s| s / 3.0), 4);
            }
            assert_eq!(widest(&r), (at, best), "{id}");
        }
    }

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

    /// jede Platte ist genau `w` × `h` groß, links und rechts gleich und nirgends dünn
    #[test]
    fn every_top_fills_its_size() {
        for top in TOPS {
            for (w, h) in [(60.0, 160.0), (150.0, 130.0), (260.0, 80.0)] {
                let p = panel(top, w, h);
                let b = bounds(&p);
                assert!((b[0] + w / 2.0).abs() < 1e-6 && (b[2] - w / 2.0).abs() < 1e-6 && b[1].abs() < 1e-6 && (b[3] - h).abs() < 1e-6, "{top} {w} {h}: {b:?}");
                assert!(p.iter().all(|q| gap(&p, [-q[0], q[1]]).abs() < 1e-6), "{top} {w} {h}");
                let th = crate::flatkit::thinnest(&crate::flatkit::area_of(p)).map_or(99.0, |t| t.0);
                assert!(th > 0.04 * w, "{top} {w} {h}: {th}");
            }
        }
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
        assert_eq!((side(&sq, [5.0, 2.0], 2.0), side(&sq, [5.0, 2.0], 2.1), side(&sq, [-3.0, 5.0], 3.0)), (Some(true), None, Some(false)));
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
