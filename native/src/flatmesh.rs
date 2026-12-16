//! PLATTE BEIM LASER- UND PLASMASCHNEIDEN – Netz aus dem Abstands-Raster (cutfield.rs): Ober- und Unterseite am Rand des
//! Schnitts abgeschnitten, dazwischen richtige Schnittwände bis zur Unterseite mit runder Richtung fürs Licht, und die vier
//! Außenseiten. Große Flächen ohne Schnitt sind ein Viereck. Nur Anzeige – nichts geht an die Maschine.
use crate::cutfield::Field;

/// so viele Felder fasst ein Stück ohne Schnitt
const BLOCK: usize = 16;

pub type P3 = [f32; 3];
/// Ecke: Lage und Richtung der Fläche
pub type C = (P3, P3);

#[derive(Default)]
pub struct Plate {
    pub top: Vec<[C; 3]>,
    /// Schnittwände
    pub walls: Vec<[C; 3]>,
    /// Außenseiten
    pub sides: Vec<[C; 3]>,
}

/// vom Material weg zeigende Richtung an (x, y) aus dem Abstand (Felder, nicht mm)
fn out_dir(f: &Field, u: f64, v: f64) -> [f32; 2] {
    let at = |u: f64, v: f64| {
        let (u, v) = (u.clamp(0.0, (f.nx - 1) as f64), v.clamp(0.0, (f.ny - 1) as f64));
        let (i, j) = ((u as usize).min(f.nx - 2), (v as usize).min(f.ny - 2));
        let (a, b) = (u - i as f64, v - j as f64);
        let d = |i: usize, j: usize| f.d[j * f.nx + i] as f64;
        (d(i, j) * (1.0 - a) + d(i + 1, j) * a) * (1.0 - b) + (d(i, j + 1) * (1.0 - a) + d(i + 1, j + 1) * a) * b
    };
    let gx = (at(u + 0.7, v) - at(u - 0.7, v)) / f.cell[0];
    let gy = (at(u, v + 0.7) - at(u, v - 0.7)) / f.cell[1];
    let l = gx.hypot(gy);
    if l < 1e-9 {
        return [0.0, 0.0];
    }
    [(-gx / l) as f32, (-gy / l) as f32]
}

pub fn build(f: &Field, t: f64) -> Plate {
    let mut o = Plate::default();
    let (nx, ny) = (f.nx, f.ny);
    if nx < 2 || ny < 2 {
        return o;
    }
    let low = -t as f32;
    let d = |q: (usize, usize)| f.d[q.1 * nx + q.0];
    let xy = |u: f64, v: f64| [(f.x0 + u * f.cell[0]) as f32, (f.y0 + v * f.cell[1]) as f32];
    let (up, down) = ([0.0, 0.0, 1.0], [0.0, 0.0, -1.0]);
    // Stück der Ober- und Unterseite (Vieleck in Feldern)
    let face = |o: &mut Plate, poly: &[[f64; 2]]| {
        for k in 1..poly.len().saturating_sub(1) {
            let q = [poly[0], poly[k], poly[k + 1]].map(|p| xy(p[0], p[1]));
            o.top.push(q.map(|p| ([p[0], p[1], 0.0], up)));
            o.top.push([q[0], q[2], q[1]].map(|p| ([p[0], p[1], low], down)));
        }
    };
    let quad = |out: &mut Vec<[C; 3]>, a: [f32; 2], na: P3, b: [f32; 2], nb: P3| {
        let (a1, b1) = (([a[0], a[1], 0.0], na), ([b[0], b[1], 0.0], nb));
        let (a0, b0) = (([a[0], a[1], low], na), ([b[0], b[1], low], nb));
        out.push([a0, b0, b1]);
        out.push([a0, b1, a1]);
    };
    for bj in (0..ny - 1).step_by(BLOCK) {
        let ej = (bj + BLOCK).min(ny - 1);
        for bi in (0..nx - 1).step_by(BLOCK) {
            let ei = (bi + BLOCK).min(nx - 1);
            if (bj..=ej).all(|j| f.d[j * nx + bi..=j * nx + ei].iter().all(|v| *v > 0.0)) {
                face(&mut o, &[[bi as f64, bj as f64], [ei as f64, bj as f64], [ei as f64, ej as f64], [bi as f64, ej as f64]]);
                continue;
            }
            for j in bj..ej {
                // Felder ohne Schnitt nebeneinander zusammenfassen
                let mut i = bi;
                while i < ei {
                    let whole = |i: usize| d((i, j)) > 0.0 && d((i + 1, j)) > 0.0 && d((i, j + 1)) > 0.0 && d((i + 1, j + 1)) > 0.0;
                    if whole(i) {
                        let a = i;
                        while i < ei && whole(i) {
                            i += 1;
                        }
                        let (a, b, j) = (a as f64, i as f64, j as f64);
                        face(&mut o, &[[a, j], [b, j], [b, j + 1.0], [a, j + 1.0]]);
                        continue;
                    }
                    let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                    i += 1;
                    if c.iter().all(|&q| d(q) <= 0.0) {
                        continue;
                    }
                    for tri in [[c[0], c[1], c[2]], [c[0], c[2], c[3]]] {
                        let mut poly: Vec<[f64; 2]> = Vec::with_capacity(4);
                        let mut cut: Vec<[f64; 2]> = Vec::with_capacity(2);
                        for k in 0..3 {
                            let (a, b) = (tri[k], tri[(k + 1) % 3]);
                            let (da, db) = (d(a) as f64, d(b) as f64);
                            let pa = [a.0 as f64, a.1 as f64];
                            if da > 0.0 {
                                poly.push(pa);
                            }
                            if (da > 0.0) != (db > 0.0) {
                                let s = da / (da - db);
                                let p = [pa[0] + (b.0 as f64 - pa[0]) * s, pa[1] + (b.1 as f64 - pa[1]) * s];
                                poly.push(p);
                                cut.push(p);
                            }
                        }
                        face(&mut o, &poly);
                        if let [a, b] = cut[..] {
                            let n = |p: [f64; 2]| {
                                let q = out_dir(f, p[0], p[1]);
                                [q[0], q[1], 0.0]
                            };
                            quad(&mut o.walls, xy(a[0], a[1]), n(a), xy(b[0], b[1]), n(b));
                        }
                    }
                }
            }
        }
    }
    // Außenseiten, am Schnitt unterbrochen
    let mut edge = |len: usize, at: &dyn Fn(usize) -> (usize, usize), n: P3| {
        let mut k = 0;
        while k < len {
            let (a, b) = (at(k), at(k + 1));
            let (da, db) = (d(a) as f64, d(b) as f64);
            if da <= 0.0 && db <= 0.0 {
                k += 1;
                continue;
            }
            let lerp = |s: f64| xy(a.0 as f64 + (b.0 as f64 - a.0 as f64) * s, a.1 as f64 + (b.1 as f64 - a.1 as f64) * s);
            if da > 0.0 && db > 0.0 {
                let mut e = k + 1;
                while e < len && d(at(e + 1)) > 0.0 {
                    e += 1;
                }
                let q = at(e);
                quad(&mut o.sides, lerp(0.0), n, xy(q.0 as f64, q.1 as f64), n);
                k = e;
                continue;
            }
            let s = da / (da - db);
            if da > 0.0 {
                quad(&mut o.sides, lerp(0.0), n, lerp(s), n);
            } else {
                quad(&mut o.sides, lerp(s), n, lerp(1.0), n);
            }
            k += 1;
        }
    };
    edge(nx - 1, &|k| (k, 0), [0.0, -1.0, 0.0]);
    edge(nx - 1, &|k| (k, ny - 1), [0.0, 1.0, 0.0]);
    edge(ny - 1, &|k| (0, k), [-1.0, 0.0, 0.0]);
    edge(ny - 1, &|k| (nx - 1, k), [1.0, 0.0, 0.0]);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(t: &[C; 3]) -> f64 {
        let (a, b, c) = (t[0].0, t[1].0, t[2].0);
        ((b[0] - a[0]) as f64 * (c[1] - a[1]) as f64 - (b[1] - a[1]) as f64 * (c[0] - a[0]) as f64) / 2.0
    }

    /// Kreis geschnitten: Fläche, Lage der Wände (genau auf dem Rand des Spalts, rund) und Richtung stimmen
    #[test]
    fn a_round_cut_is_round() {
        let mut f = Field::flat(201, 201, 0.2, 0.6);
        let (cx, cy, r) = (20.0, 20.0, 12.0);
        let p = |k: usize| {
            let a = k as f64 / 360.0 * std::f64::consts::TAU;
            [cx + r * a.cos(), cy + r * a.sin()]
        };
        for k in 0..360 {
            f.line(p(k), p(k + 1));
        }
        let m = build(&f, 2.0);
        let top: f64 = m.top.iter().filter(|t| t[0].0[2] == 0.0).map(area).sum();
        let gap = std::f64::consts::PI * (12.6f64.powi(2) - 11.4f64.powi(2));
        assert!((top - (1600.0 - gap)).abs() < 1.0, "{top} {}", 1600.0 - gap);
        assert!(!m.walls.is_empty());
        for (q, n) in m.walls.iter().flatten() {
            let (x, y) = (q[0] as f64 - cx, q[1] as f64 - cy);
            let l = x.hypot(y);
            assert!((l - 12.6).abs() < 0.02 || (l - 11.4).abs() < 0.02, "{l}");
            // vom Material weg: außen nach innen, innen nach außen
            let out = (x * n[0] as f64 + y * n[1] as f64) / l;
            assert!(if l > 12.0 { out < -0.98 } else { out > 0.98 }, "{l} {out}");
            assert!(q[2] == 0.0 || q[2] == -2.0);
        }
    }

    #[test]
    fn a_plate_without_cuts_is_few_triangles_and_a_cut_opens_the_side() {
        let mut f = Field::flat(161, 81, 0.5, 0.75);
        let m = build(&f, 3.0);
        assert_eq!((m.top.len(), m.walls.len(), m.sides.len()), (10 * 5 * 4, 0, 8));
        f.line([40.0, -5.0], [40.0, 20.0]);
        let m = build(&f, 3.0);
        let front: Vec<f32> = m.sides.iter().flatten().filter(|v| v.0[1] == 0.0 && v.1[1] < 0.0).map(|v| v.0[0]).collect();
        assert!(front.iter().all(|x| (x - 40.0).abs() >= 0.749));
        assert!(front.iter().any(|x| (x - 39.25).abs() < 0.01) && front.iter().any(|x| (x - 40.75).abs() < 0.01));
    }
}
