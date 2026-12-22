//! HINTERSCHNITT: Stellen des Modells, an die ein Fräser von oben nicht kommt, weil über ihnen noch Modell liegt
//! (Unterseite eines Pilzhuts, untere Hälfte einer Kugel, Höhle unter einer Decke). Beim Fräsen von oben bleibt dort
//! Material stehen – das 3D-Fenster warnt. Idee aus dem Vergleich mit Millwise, kein Code übernommen. Nur Rechnen, ohne
//! Abhängigkeiten (läuft in der App und im Fenster).

type P3 = [f64; 3];

/// Dreiecke (Nummer), die von oben verdeckt sind: nicht senkrecht, Mitte über dem Boden des Modells und ein anderes
/// Dreieck liegt über ihrer Mitte. `pos`: 9 Zahlen je Dreieck, z nach oben; `k`: Maßstab je Achse (Modell → mm)
pub fn hidden(pos: &[f64], k: [f64; 3]) -> Vec<u32> {
    let tris: Vec<[P3; 3]> = pos
        .chunks_exact(9)
        .map(|t| [0, 3, 6].map(|i| [t[i] * k[0], t[i + 1] * k[1], t[i + 2] * k[2]]))
        .filter(|t| t.iter().flatten().all(|v| v.is_finite()))
        .collect();
    let n = tris.len();
    if n == 0 {
        return vec![];
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.iter().flatten() {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]).max(1e-9);
    let eps = span * 1e-6;
    // Raster über XY: jedes Dreieck in die Zellen, die sein Umriss berührt
    let side = ((n as f64).sqrt().ceil() as usize).clamp(1, 1024);
    let (cw, ch) = (((hi[0] - lo[0]) / side as f64).max(1e-9), ((hi[1] - lo[1]) / side as f64).max(1e-9));
    let cell = |x: f64, y: f64| -> (usize, usize) {
        (((x - lo[0]) / cw).floor().clamp(0.0, (side - 1) as f64) as usize, ((y - lo[1]) / ch).floor().clamp(0.0, (side - 1) as f64) as usize)
    };
    let mut grid: Vec<Vec<u32>> = vec![vec![]; side * side];
    for (i, t) in tris.iter().enumerate() {
        let (a, b) = (cell(t.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), t.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min)), cell(t.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), t.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)));
        for j in a.1..=b.1 {
            for c in a.0..=b.0 {
                grid[j * side + c].push(i as u32);
            }
        }
    }
    // Höhe des Dreiecks t über (x, y), wenn (x, y) in seinem Umriss liegt
    let z_at = |t: &[P3; 3], x: f64, y: f64| -> Option<f64> {
        let d = (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]);
        if d.abs() < 1e-18 {
            return None;
        }
        let u = ((x - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (y - t[0][1])) / d;
        let v = ((t[1][0] - t[0][0]) * (y - t[0][1]) - (x - t[0][0]) * (t[1][1] - t[0][1])) / d;
        (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9).then(|| t[0][2] + u * (t[1][2] - t[0][2]) + v * (t[2][2] - t[0][2]))
    };
    let mut out = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let nrm = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
        if len <= 0.0 || nrm[2].abs() / len < 0.02 {
            continue;
        }
        let c = [0, 1, 2].map(|a| (t[0][a] + t[1][a] + t[2][a]) / 3.0);
        if c[2] <= lo[2] + eps * 10.0 {
            continue;
        }
        let (gx, gy) = cell(c[0], c[1]);
        if grid[gy * side + gx].iter().any(|&j| j as usize != i && z_at(&tris[j as usize], c[0], c[1]).is_some_and(|z| z > c[2] + eps)) {
            out.push(i as u32);
        }
    }
    out
}

/// Maßstab je Achse, damit das Modell `size` groß ist (X, Y, Höhe in mm)
pub fn scale_of(pos: &[f64], size: [f64; 3]) -> [f64; 3] {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in pos.chunks_exact(3) {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    [0, 1, 2].map(|a| if hi[a] - lo[a] > 1e-9 && size[a].is_finite() && size[a] > 0.0 { size[a] / (hi[a] - lo[a]) } else { 1.0 })
}

/// Fläche (mm²) der Dreiecke `idx` im Maßstab `k`
pub fn area_of(pos: &[f64], idx: &[u32], k: [f64; 3]) -> f64 {
    idx.iter()
        .filter_map(|&i| pos.get(i as usize * 9..i as usize * 9 + 9))
        .map(|t| {
            let p = |j: usize| [t[j * 3] * k[0], t[j * 3 + 1] * k[1], t[j * 3 + 2] * k[2]];
            let (a, b, c) = (p(0), p(1), p(2));
            let (e1, e2) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
            (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.0
        })
        .filter(|v| v.is_finite())
        .sum()
}

/// Fläche der verdeckten Stellen in mm². `size`: Größe des Modells auf dem Bett (X, Y, Höhe)
#[cfg(test)]
pub fn area(pos: &[f64], size: [f64; 3]) -> f64 {
    let k = scale_of(pos, size);
    area_of(pos, &hidden(pos, k), k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(out: &mut Vec<f64>, a: P3, b: P3, c: P3, d: P3) {
        for t in [[a, b, c], [a, c, d]] {
            out.extend(t.iter().flatten());
        }
    }
    /// Quader von lo bis hi (alle 6 Seiten)
    fn cuboid(out: &mut Vec<f64>, lo: P3, hi: P3) {
        let p = |x: usize, y: usize, z: usize| [[lo[0], hi[0]][x], [lo[1], hi[1]][y], [lo[2], hi[2]][z]];
        quad(out, p(0, 0, 0), p(0, 1, 0), p(1, 1, 0), p(1, 0, 0));
        quad(out, p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1));
        quad(out, p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1));
        quad(out, p(0, 1, 0), p(0, 1, 1), p(1, 1, 1), p(1, 1, 0));
        quad(out, p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0));
        quad(out, p(1, 0, 0), p(1, 1, 0), p(1, 1, 1), p(1, 0, 1));
    }

    #[test]
    fn a_box_has_no_undercut() {
        let mut b = Vec::new();
        cuboid(&mut b, [0.0, 0.0, 0.0], [20.0, 10.0, 5.0]);
        assert!(hidden(&b, [1.0; 3]).is_empty());
        assert_eq!(area(&b, [20.0, 10.0, 5.0]), 0.0);
    }

    #[test]
    fn a_mushroom_has_its_cap_underside_hidden() {
        // Stiel 4 × 4 × 10, darauf Hut 20 × 20 × 4: Unterseite des Huts (400 mm²) und Oberseite des Stiels (16 mm²) liegen
        // unter dem Hut
        let mut m = Vec::new();
        cuboid(&mut m, [8.0, 8.0, 0.0], [12.0, 12.0, 10.0]);
        cuboid(&mut m, [0.0, 0.0, 10.0], [20.0, 20.0, 14.0]);
        let a = area(&m, [20.0, 20.0, 14.0]);
        assert!((a - 416.0).abs() < 1e-6, "{a}");
        // doppelt so groß gedruckt: vierfache Fläche
        let a2 = area(&m, [40.0, 40.0, 28.0]);
        assert!((a2 / a - 4.0).abs() < 1e-9, "{a2}");
    }

    #[test]
    fn broken_numbers_are_skipped() {
        let mut m = vec![f64::NAN; 9];
        cuboid(&mut m, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        assert!(hidden(&m, [1.0; 3]).is_empty());
        assert!(hidden(&[], [1.0; 3]).is_empty());
    }
}
