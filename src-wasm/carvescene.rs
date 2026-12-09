//! FRÄSERGEBNIS FÜR DIE 3D-ANSICHT – das ganze Netz aus dem Höhenraster (wie carveScene / cylinderCarveScene in
//! src/view3d/scenes.ts mit Schalter „Rust“): bei sehr feinem Raster Mittelwerte je Block, beim runden Teil die Tiefe
//! an jeder Stelle der Abwicklung (tiefster Mittelwert im Umkreis einer Zelle, auch über die Naht), dann die Oberfläche
//! mit glattem Rand (carvemesh.rs), die Unterseite, die Seiten bzw. die Stirnseiten. Nur Rechnen.

use crate::carvemesh::{carve_surface_rows, wrap_cylinder, Surface};
use crate::jsmath::{cos, sin};
use std::f64::consts::PI;

/// so viele Vierecke höchstens: Unterseite und rundes Teil (wie MAX_QUADS) und Oberfläche flach (MAX_CARVE_QUADS)
const MAX_QUADS: f64 = 160_000.0;
const MAX_CARVE_QUADS: f64 = 5_200_000.0;

/// Netz der Szene: Oberfläche (Eckpunkte + Nummern) und zwei einfache Dreieck-Listen (je Ecke x, y, z):
/// flach a = Unterseite, b = vier Seiten; rund a = Stirnseiten (links, dann rechts), b leer
pub struct Scene {
    pub surf: Surface,
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    /// Größe der Abwicklung in mm (rundes Teil: so groß kachelt das Material), flach [0, 0]
    pub uvmm: [f64; 2],
}

/// Höhenraster des Fräsergebnisses: nx × ny Zellen ab (x0, y0), Zellgröße cell, Höhe je Zelle ≤ 0
pub struct Carve<'a> {
    pub h: &'a [f32],
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
}

fn push3(o: &mut Vec<f32>, p: [f64; 3]) {
    o.extend([p[0] as f32, p[1] as f32, p[2] as f32]);
}

/// ebene Platte, Dicke thickness (Oberkante z = T)
pub fn flat(r: &Carve, thickness: f64) -> Scene {
    let t = thickness.max(0.2);
    let f = 1f64.max(((r.nx * r.ny) as f64 / MAX_CARVE_QUADS).sqrt().ceil()) as usize;
    let (nx, ny, cs) = (r.nx.div_ceil(f), r.ny.div_ceil(f), r.cell * f as f64);
    let mut h = vec![0f32; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let (mut v, mut n) = (0.0f64, 0usize);
            for b in 0..f {
                for a in 0..f {
                    let (ii, jj) = (i * f + a, j * f + b);
                    if ii < r.nx && jj < r.ny {
                        v += r.h[jj * r.nx + ii] as f64;
                        n += 1;
                    }
                }
            }
            h[j * nx + i] = (-t).max(if n > 0 { v / n as f64 } else { 0.0 }) as f32;
        }
    }
    let x = |i: usize| r.x0 + (i as f64 + 0.5) * cs;
    let y = |j: usize| r.y0 + (j as f64 + 0.5) * cs;
    let at = |i: usize, j: usize| h[j.min(ny - 1) * nx + i.min(nx - 1)] as f64;
    let through = |i: usize, j: usize| at(i, j) <= -t + 1e-3;
    let surf = carve_surface_rows(&h, nx, ny, x(0), y(0), cs, t, true, usize::MAX);
    // Unterseite: gröber reicht (man sieht sie selten), Blöcke mit Durchbruch bleiben offen
    let mut bottom = vec![];
    let bf = 1f64.max(((nx * ny) as f64 / MAX_QUADS).sqrt().ceil()) as usize;
    let mut j = 0;
    while j + 1 < ny {
        let mut i = 0;
        while i + 1 < nx {
            let (i1, j1) = ((nx - 1).min(i + bf), (ny - 1).min(j + bf));
            let open = (j..=j1).any(|b| (i..=i1).any(|a| through(a, b)));
            if !open {
                for p in [
                    [x(i), y(j)],
                    [x(i1), y(j1)],
                    [x(i1), y(j)],
                    [x(i), y(j)],
                    [x(i), y(j1)],
                    [x(i1), y(j1)],
                ] {
                    push3(&mut bottom, [p[0], p[1], 0.0]);
                }
            }
            i += bf;
        }
        j += bf;
    }
    // Seiten des Blocks (am Rand wird nicht gefräst): vorne, rechts, hinten, links
    let mut side = vec![];
    let (xa, xb, ya, yb) = (x(0), x(nx - 1), y(0), y(ny - 1));
    for (ax, ay, bx, by) in [(xa, ya, xb, ya), (xb, ya, xb, yb), (xb, yb, xa, yb), (xa, yb, xa, ya)] {
        for p in [[ax, ay, 0.0], [bx, by, 0.0], [bx, by, t], [ax, ay, 0.0], [bx, by, t], [ax, ay, t]] {
            push3(&mut side, p);
        }
    }
    Scene { surf, a: bottom, b: side, uvmm: [0.0; 2] }
}

/// rundes Teil (Drehachse) mit Durchmesser d: Abwicklung y = mm rundherum, um die x-Achse gewickelt
pub fn cylinder(r: &Carve, d: f64) -> Scene {
    let (rad, circ, margin) = (d / 2.0, PI * d, 3.0);
    let len = r.nx as f64 * r.cell + 2.0 * margin;
    let f = 1f64.max(((len / r.cell) * (circ / r.cell) / MAX_QUADS).sqrt());
    let cs = r.cell * f;
    let xl = r.x0 - margin;
    let cell_h = |i: i64, j: i64| {
        if i >= 0 && j >= 0 && (i as usize) < r.nx && (j as usize) < r.ny {
            r.h[j as usize * r.nx + i as usize] as f64
        } else {
            0.0
        }
    };
    // Tiefe an einer Stelle der Abwicklung (tiefster Mittelwert im Umkreis einer Zelle – so verschwinden feine Nuten nicht)
    let s = 1f64.max((f / 2.0).ceil()) as i64;
    let depth = |x: f64, y: f64| {
        let mut best = 0.0f64;
        for yy in [y, y - circ, y + circ] {
            let (ci, cj) = ((x - r.x0) / r.cell, (yy - r.y0) / r.cell);
            if ci < -f || cj < -f || ci > r.nx as f64 + f || cj > r.ny as f64 + f {
                continue;
            }
            let (i0, j0) = (ci.floor() as i64, cj.floor() as i64);
            let (mut v, mut n) = (0.0f64, 0usize);
            for b in (-s + 1)..s {
                for a in (-s + 1)..s {
                    v += cell_h(i0 + a, j0 + b);
                    n += 1;
                }
            }
            best = best.min(if n > 0 { v / n as f64 } else { 0.0 });
        }
        (-rad * 0.98).max(best)
    };
    // vorne (zum Betrachter) liegt die Mitte des gefrästen Bereichs
    let shift = ((r.y0 + (r.ny as f64 * r.cell) / 2.0) / circ) * PI * 2.0;
    // gleicher Abstand längs und rundherum, eine Zeile mehr (Naht = erste Zeile)
    let nt = 24usize.max((circ / cs).ceil() as usize);
    let ds = circ / nt as f64;
    let nxx = 2usize.max((len / ds).ceil() as usize + 1);
    let mut h = vec![0f32; nxx * (nt + 1)];
    for j in 0..nt {
        for i in 0..nxx {
            h[j * nxx + i] = depth(xl + i as f64 * ds, j as f64 * ds) as f32;
        }
    }
    h.copy_within(0..nxx, nt * nxx);
    let mut surf = carve_surface_rows(&h, nxx, nt + 1, xl, 0.0, ds, rad, true, 1);
    wrap_cylinder(&mut surf, rad, shift);
    // Stirnseiten (am Rand wird nicht gefräst)
    let p = |i: usize, j: usize| {
        let a = (j as f64 * ds) / rad - shift;
        let rr = rad + h[(j % nt) * nxx + i] as f64;
        [xl + i as f64 * ds, -rr * cos(a), rr * sin(a)]
    };
    let mut caps = vec![];
    for i in [0, nxx - 1] {
        for j in 0..nt {
            push3(&mut caps, [xl + i as f64 * ds, 0.0, 0.0]);
            push3(&mut caps, p(i, j));
            push3(&mut caps, p(i, j + 1));
        }
    }
    Scene { surf, a: caps, b: vec![], uvmm: [nxx as f64 * ds, (nt + 1) as f64 * ds] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(nx: usize, ny: usize, hole: bool) -> Vec<f32> {
        let mut h = vec![0f32; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (u, v) = (i as f64 - nx as f64 / 2.0, j as f64 - ny as f64 / 2.0);
                if (u * u + v * v).sqrt() < nx as f64 / 5.0 {
                    h[j * nx + i] = if hole { -10.0 } else { -2.0 };
                }
            }
        }
        h
    }

    #[test]
    fn flat_plate_has_open_bottom_under_a_hole_and_four_walls() {
        let h = plate(60, 40, true);
        let r = Carve {
            h: &h,
            nx: 60,
            ny: 40,
            x0: 0.0,
            y0: 0.0,
            cell: 0.5,
        };
        let s = flat(&r, 6.0);
        assert!(!s.surf.index.is_empty());
        assert_eq!(s.b.len(), 4 * 6 * 3);
        // Unterseite: weniger als ganz voll (Loch bleibt offen), z = 0 überall
        assert!(s.a.len() < 59 * 39 * 18 && !s.a.is_empty());
        assert!(s.a.chunks_exact(3).all(|p| p[2] == 0.0));
        // Wände von z = 0 bis T
        assert_eq!(s.b.chunks_exact(3).map(|p| p[2]).fold(0f32, f32::max), 6.0);
        // ohne Loch: Unterseite ganz zu
        let h2 = plate(60, 40, false);
        let s2 = flat(&Carve { h: &h2, ..r }, 6.0);
        assert_eq!(s2.a.len(), 59 * 39 * 18);
    }

    #[test]
    fn fine_grid_is_averaged_in_blocks() {
        // 3000 × 2000 Zellen > 5,2 Mio. → Blöcke 2 × 2
        let h = vec![-1f32; 3000 * 2000];
        let r = Carve {
            h: &h,
            nx: 3000,
            ny: 2000,
            x0: 0.0,
            y0: 0.0,
            cell: 0.1,
        };
        let s = flat(&r, 4.0);
        // eben bei −1: Oberfläche liegt bei T − 1 = 3
        assert!(s.surf.data.chunks_exact(8).all(|p| (p[2] - 3.0).abs() < 1e-6));
        // Block-Mitte bei (i + 0,5) · 0,2
        let xmin = s.surf.data.chunks_exact(8).map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((xmin - 0.1).abs() < 1e-6, "{xmin}");
    }

    #[test]
    fn round_part_keeps_radius_and_caps_close_at_the_seam() {
        let h = plate(80, 60, false);
        let r = Carve {
            h: &h,
            nx: 80,
            ny: 60,
            x0: 0.0,
            y0: 0.0,
            cell: 0.5,
        };
        let s = cylinder(&r, 30.0);
        // jeder Punkt höchstens auf dem Radius, gefräste Stellen innen (2 mm tiefer)
        let mut rmin = f32::MAX;
        for p in s.surf.data.chunks_exact(8) {
            let rr = (p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!(rr <= 15.0 + 1e-3, "{rr}");
            rmin = rmin.min(rr);
        }
        assert!(rmin < 13.5 && rmin > 12.5, "{rmin}");
        // Stirnseiten: je Seite nt Dreiecke, Mitte auf der Achse
        assert_eq!(s.a.len() % 9, 0);
        assert!(s.a.chunks_exact(9).all(|t| t[1] == 0.0 && t[2] == 0.0));
        assert!(s.b.is_empty());
    }
}
