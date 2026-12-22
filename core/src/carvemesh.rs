//! FRÄSERGEBNIS ALS NETZ, MIT GLATTEM RAND (3D-Ansicht: Entwurf „3D“, Fenster „3D-Ansicht“ und „3D-Fräsen“).
//!
//! Gleiches Netz wie carveMesh.ts (carveSurface): ein Eckpunkt je Rasterpunkt, ebene Flächen zu großen Rechtecken
//! zusammengefasst, jedes Viereck an der Diagonale mit ähnlich hohen Ecken geteilt, durchgefräste Dreiecke fehlen.
//! Ohne Glätten kommt Zahl für Zahl dasselbe heraus wie dort (Zwilling-Test in tests/carveView.test.ts).
//!
//! Mit Glätten (wie die Simulation auf der Grafikkarte, src-ui/simmat.rs EDGE_FS / EDGE2_FS): Rasterpunkte an einer Stufe
//! (Loch-, Taschen-, Konturrand) rücken auf eine glatte Kante, statt der Treppe des Rasters zu folgen.
//! Schritt 1 sucht je Punkt den Kantenpunkt in der Nähe (Rand der eigenen Höhe, weichgezeichnet über 9 × 9 Zellen),
//! Schritt 2 legt durch die Kantenpunkte der Nachbarn (gleiche Richtung, ±8 Zellen) eine Parabel und setzt den Punkt
//! quer zur Kante darauf. Die Wände bekommen eigene Eckpunkte mit waagrechtem Licht weg vom Material; flache Böden und
//! Oberseiten bleiben flach. Hänge (V-Fräser, Kuppel) bleiben, wie sie sind. Nur Rechnen.

use std::f64::consts::PI;

pub struct Surface {
    /// je Eckpunkt 8 Werte: x, y, z, Normale x, y, z, Bild u, v
    pub data: Vec<f32>,
    pub index: Vec<u32>,
}

struct Grid<'a> {
    h: &'a [f32],
    nx: usize,
    ny: usize,
}

impl Grid<'_> {
    /// Höhe am Rasterpunkt, außerhalb: der nächste Randpunkt
    fn at(&self, i: i64, j: i64) -> f64 {
        let i = i.clamp(0, self.nx as i64 - 1) as usize;
        let j = j.clamp(0, self.ny as i64 - 1) as usize;
        self.h[j * self.nx + i] as f64
    }
}

/// true = Diagonale von Ecke 00 nach 11, false = von 10 nach 01 (wie diagonal00to11 in carveMesh.ts)
fn diagonal00to11(h00: f64, h10: f64, h01: f64, h11: f64) -> bool {
    (h00 - h11).abs() <= (h10 - h01).abs()
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Schritt 1 an einem Punkt. kind: 0,25 = Stufe an einem Hang (bleibt stehen), 0,5 = Stufe ohne sicheren Kantenpunkt,
/// 1 = mit. sh = Kantenpunkt − Punkt (Zellen, je Richtung höchstens ±1), up = Richtung bergauf (0..1 = eine Umdrehung)
#[derive(Clone, Copy)]
struct Edge {
    kind: f64,
    sh: [f64; 2],
    up: f64,
}

fn edge_point(g: &Grid, i: i64, j: i64, cell: f64) -> Option<Edge> {
    let z0 = g.at(i, j);
    let tol = 0.35 * cell;
    let (mut step, mut slope, mut nd) = (false, false, 0.0f64);
    for b in -1..=1 {
        for a in -1..=1 {
            let dd = g.at(i + a, j + b) - z0;
            let d = dd.abs();
            if d > 3.0 * cell {
                step = true;
                if d > nd.abs() {
                    nd = dd;
                }
            } else if d > tol {
                slope = true;
            }
        }
    }
    if !step {
        return None;
    }
    if slope {
        return Some(Edge {
            kind: 0.25,
            sh: [0.0; 2],
            up: 0.0,
        });
    }
    // Kante = Rand der eigenen Höhe (1 = gleiche Höhe, 0 = alles andere): so passt es auch, wo drei Höhen zusammenkommen
    const W: [f64; 9] = [1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0];
    const D: [f64; 9] = [-1.0, -6.0, -14.0, -14.0, 0.0, 14.0, 14.0, 6.0, 1.0];
    let (mut s, mut gx, mut gy) = (0.0, 0.0, 0.0);
    for b in 0..9 {
        for a in 0..9 {
            if (g.at(i + a as i64 - 4, j + b as i64 - 4) - z0).abs() <= tol {
                s += W[a] * W[b];
                gx += D[a] * W[b];
                gy += W[a] * D[b];
            }
        }
    }
    s /= 65536.0;
    gx /= 32768.0;
    gy /= 32768.0;
    let g2 = gx * gx + gy * gy;
    if g2 < 1e-12 {
        return None;
    }
    let k = -(s - 0.5) / g2;
    let sh = [k * gx, k * gy];
    let l = sh[0].hypot(sh[1]);
    let ang = gy.atan2(gx + 1e-12) / (2.0 * PI) + if nd > 0.0 { 1.0 } else { 0.5 };
    Some(Edge {
        kind: if l < 0.95 { 1.0 } else { 0.5 },
        sh: [sh[0].clamp(-1.0, 1.0), sh[1].clamp(-1.0, 1.0)],
        up: ang - ang.floor(),
    })
}

/// Schritt 2 an einem Punkt: Verschiebung (Zellen, höchstens 1) quer zur Kante und die Richtung bergauf, quer zur
/// geglätteten Kante (aus der Steigung der Parabel – die Richtung aus Schritt 1 springt von Punkt zu Punkt um einige Grad,
/// das gäbe feine Streifen im Licht der Wand). None = bleibt
fn fit_point(e: &Edge, near: impl Fn(i64, i64) -> Option<Edge>) -> Option<([f64; 2], [f64; 2])> {
    let a0 = (e.up - 0.5) * 2.0 * PI;
    let nn = [a0.cos(), a0.sin()];
    let tt = [-nn[1], nn[0]];
    let (mut s0, mut s1, mut s2, mut s3, mut s4, mut u0, mut u1, mut u2, mut dj) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 99.0f64);
    for b in -8..=8i64 {
        for a in -8..=8i64 {
            let Some(q) = near(a, b) else { continue };
            if q.kind > 0.1 && q.kind < 0.375 {
                dj = dj.min((a as f64).hypot(b as f64));
            }
            if q.kind < 0.75 || ((q.up - 0.5) * 2.0 * PI - a0).cos() < 0.8 {
                continue;
            }
            let c = [a as f64 + q.sh[0], b as f64 + q.sh[1]];
            let s = c[0] * tt[0] + c[1] * tt[1];
            let u = c[0] * nn[0] + c[1] * nn[1];
            if u.abs() > 2.5 {
                continue;
            }
            let w = (-s * s / 40.0).exp();
            let (ws, ws2) = (w * s, w * s * s);
            s0 += w;
            s1 += ws;
            s2 += ws2;
            s3 += ws2 * s;
            s4 += ws2 * s * s;
            u0 += w * u;
            u1 += ws * u;
            u2 += ws2 * u;
        }
    }
    let own = e.sh[0] * nn[0] + e.sh[1] * nn[1];
    // Steigung der Kurve quer zur Kante (0 = wie Schritt 1)
    let mut slope = 0.0;
    let mut a = if s0 < 1.5 {
        if e.kind < 0.75 {
            return None;
        }
        own
    } else {
        // Parabel nur mit Punkten auf beiden Seiten; am Ende einer Kante (nur eine Seite) gerade oder Mittel
        let m = (s1 / s0).abs();
        let det = s0 * (s2 * s4 - s3 * s3) - s1 * (s1 * s4 - s3 * s2) + s2 * (s1 * s3 - s2 * s2);
        let d2 = s0 * s2 - s1 * s1;
        let mut a = if m < 1.5 && det > 1e-3 * s0 * s2 * s4 {
            slope = (s0 * (u1 * s4 - s3 * u2) - u0 * (s1 * s4 - s3 * s2)
                + s2 * (s1 * u2 - u1 * s2))
                / det;
            (u0 * (s2 * s4 - s3 * s3) - s1 * (u1 * s4 - s3 * u2) + s2 * (u1 * s3 - s2 * u2)) / det
        } else if m < 3.0 && d2 > 1e-3 * s0 * s2 {
            slope = (s0 * u1 - s1 * u0) / d2;
            (u0 * s2 - s1 * u1) / d2
        } else {
            u0 / s0
        };
        // nicht weit weg vom eigenen Kantenpunkt: sonst klappen Dreiecke über ihre Nachbarn
        if e.kind > 0.75 {
            a = a.clamp(own - 0.5, own + 0.5);
        }
        a
    };
    // zu einer Stufe am Hang hin (bleibt stehen) sanft auslaufen: sonst klappen dort Dreiecke um
    a *= smoothstep(2.0, 7.0, dj);
    let mut sh = [a * nn[0], a * nn[1]];
    let l = sh[0].hypot(sh[1]);
    if l > 1.0 {
        sh = [sh[0] / l, sh[1] / l];
    }
    // Richtung bergauf quer zur Kurve s·tt + u(s)·nn bei s = 0; unsichere Steigung: wie Schritt 1
    let slope = if slope.is_finite() && slope.abs() <= 1.0 {
        slope
    } else {
        0.0
    };
    let up = [nn[0] - slope * tt[0], nn[1] - slope * tt[1]];
    let ul = up[0].hypot(up[1]);
    Some((sh, [up[0] / ul, up[1] / ul]))
}

/// geglätteter Punkt: Verschiebung (Zellen) und waagrechte Richtung weg vom Material (Licht der Wand)
#[derive(Clone, Copy)]
struct Moved {
    sh: [f64; 2],
    out: [f64; 2],
}

/// beide Schritte über das ganze Raster; Ergebnis je Rasterpunkt (None = bleibt)
fn smooth_rim(g: &Grid, cell: f64) -> Vec<Option<Moved>> {
    let (nx, ny) = (g.nx, g.ny);
    let mut slot = vec![u32::MAX; nx * ny];
    let mut edges: Vec<Edge> = vec![];
    for j in 0..ny {
        for i in 0..nx {
            if let Some(e) = edge_point(g, i as i64, j as i64, cell) {
                slot[j * nx + i] = edges.len() as u32;
                edges.push(e);
            }
        }
    }
    let mut moved = vec![None; nx * ny];
    for j in 0..ny as i64 {
        for i in 0..nx as i64 {
            let s = slot[j as usize * nx + i as usize];
            if s == u32::MAX || edges[s as usize].kind < 0.375 {
                continue;
            }
            let e = edges[s as usize];
            let near = |a: i64, b: i64| {
                let (x, y) = (i + a, j + b);
                if x < 0 || y < 0 || x >= nx as i64 || y >= ny as i64 {
                    return None;
                }
                let s = slot[y as usize * nx + x as usize];
                (s != u32::MAX).then(|| edges[s as usize])
            };
            if let Some((sh, up)) = fit_point(&e, near) {
                moved[j as usize * nx + i as usize] = Some(Moved {
                    sh,
                    out: [-up[0], -up[1]],
                });
            }
        }
    }
    moved
}

fn norm3(v: [f64; 3]) -> Option<[f64; 3]> {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (l > 1e-12).then(|| [v[0] / l, v[1] / l, v[2] / l])
}

/// Netz aus dem Höhenraster. h[j * nx + i] = Höhe (0 = Oberkante, nie tiefer als −t), x0/y0 = Lage des ersten Punkts,
/// cs = Abstand, t = Materialdicke (Oberkante bei z = t). smooth = Rand glätten
pub fn carve_surface(
    h: &[f32],
    nx: usize,
    ny: usize,
    x0: f64,
    y0: f64,
    cs: f64,
    t: f64,
    smooth: bool,
) -> Surface {
    carve_surface_rows(h, nx, ny, x0, y0, cs, t, smooth, usize::MAX)
}

/// Wie carve_surface; ebene Rechtecke höchstens `max_rows` Zeilen hoch (rundes Teil: 1 – um die Achse gewickelt wäre
/// ein hohes Rechteck eine gerade Sehne quer durchs Teil; entlang der Achse bleibt es gerade)
#[allow(clippy::too_many_arguments)]
pub fn carve_surface_rows(
    h: &[f32],
    nx: usize,
    ny: usize,
    x0: f64,
    y0: f64,
    cs: f64,
    t: f64,
    smooth: bool,
    max_rows: usize,
) -> Surface {
    let mut out = Surface {
        data: vec![],
        index: vec![],
    };
    if nx == 0 || ny == 0 || h.len() < nx * ny {
        return out;
    }
    let g = Grid { h, nx, ny };
    let hv = |k: usize| h[k] as f64;
    // Punkt liegt in der Ebene: alle vier Nachbarn gleich hoch
    let mut level = vec![false; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let v = hv(j * nx + i);
            let (ii, jj) = (i as i64, j as i64);
            level[j * nx + i] = g.at(ii - 1, jj) == v
                && g.at(ii + 1, jj) == v
                && g.at(ii, jj - 1) == v
                && g.at(ii, jj + 1) == v;
        }
    }
    let flat_cell = |i: usize, j: usize| {
        let a = j * nx + i;
        level[a]
            && level[a + 1]
            && level[a + nx]
            && level[a + nx + 1]
            && h[a] == h[a + 1]
            && h[a] == h[a + nx]
    };
    let gone = -t + 1e-3;
    let mut tris: Vec<[u32; 3]> = vec![];
    let mut tri = |a: usize, b: usize, c: usize| {
        if hv(a) <= gone && hv(b) <= gone && hv(c) <= gone {
            return; // durchgefräst: offen
        }
        tris.push([a as u32, b as u32, c as u32]);
    };
    let mut done = vec![false; nx * ny];
    // Punkte, an denen Dreiecke ansetzen (Ecken unebener Zellen und der Rechtecke)
    let mut hit = vec![false; nx * ny];
    let mut rects: Vec<(usize, usize, usize, usize)> = vec![];
    for j in 0..ny.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            if done[j * nx + i] {
                continue;
            }
            if !flat_cell(i, j) {
                let a = j * nx + i;
                let (b, c, d) = (a + 1, a + nx, a + nx + 1); // a = 00, b = 10, c = 01, d = 11
                for k in [a, b, c, d] {
                    hit[k] = true;
                }
                if diagonal00to11(hv(a), hv(b), hv(c), hv(d)) {
                    tri(a, b, d);
                    tri(a, d, c);
                } else {
                    tri(a, b, c);
                    tri(b, d, c);
                }
                continue;
            }
            // ebene Fläche: so großes Rechteck wie möglich (zwei Dreiecke statt Tausende)
            let v = h[j * nx + i];
            let mut w = 1;
            while i + w + 1 < nx
                && !done[j * nx + i + w]
                && flat_cell(i + w, j)
                && h[j * nx + i + w] == v
            {
                w += 1;
            }
            let mut hh = 1;
            while j + hh + 1 < ny && hh < max_rows {
                let ok = (0..w).all(|q| {
                    let id = (j + hh) * nx + i + q;
                    !done[id] && flat_cell(i + q, j + hh) && h[id] == v
                });
                if !ok {
                    break;
                }
                hh += 1;
            }
            for b in 0..hh {
                done[(j + b) * nx + i..(j + b) * nx + i + w].fill(true);
            }
            let a = j * nx + i;
            for k in [a, a + w, a + hh * nx, a + hh * nx + w] {
                hit[k] = true;
            }
            rects.push((i, j, w, hh));
        }
    }
    // Rechtecke erst jetzt: jedes nimmt die Randpunkte mit, an denen ein Nachbar (Zelle, anderes Rechteck) eine Ecke hat.
    // Nur zwei große Dreiecke ließen an diesen „T-Stößen“ haarfeine Spalten (dunkle Linien quer übers Holz)
    let p = |x: usize, y: usize| y * nx + x;
    for &(i, j, w, hh) in &rects {
        let on = |k: &usize| hit[*k];
        let bottom: Vec<usize> = (0..=w).map(|q| p(i + q, j)).filter(on).collect();
        let top: Vec<usize> = (0..=w).map(|q| p(i + q, j + hh)).filter(on).collect();
        let left: Vec<usize> = (0..=hh).map(|r| p(i, j + r)).filter(on).collect();
        let right: Vec<usize> = (0..=hh).map(|r| p(i + w, j + r)).filter(on).collect();
        let a = p(i, j);
        if bottom.len() == 2 && top.len() == 2 && left.len() == 2 && right.len() == 2 {
            tri(a, a + w, a + hh * nx + w);
            tri(a, a + hh * nx + w, a + hh * nx);
        } else if w >= 2 && hh >= 2 {
            // Fächer um einen Rasterpunkt in der Mitte über alle Randpunkte
            let c = p(i + w / 2, j + hh / 2);
            let mut ring: Vec<usize> = vec![];
            ring.extend(&bottom[..bottom.len() - 1]);
            ring.extend(&right[..right.len() - 1]);
            ring.extend(top[1..].iter().rev());
            ring.extend(left[1..].iter().rev());
            ring.push(ring[0]);
            for e in ring.windows(2) {
                tri(c, e[0], e[1]);
            }
        } else if hh == 1 {
            // eine Zelle hoch: Reißverschluss zwischen unterer und oberer Kante
            let (mut s, mut u) = (0, 0);
            while s + 1 < bottom.len() || u + 1 < top.len() {
                if u + 1 >= top.len()
                    || (s + 1 < bottom.len() && bottom[s + 1] % nx <= top[u + 1] % nx)
                {
                    tri(bottom[s], bottom[s + 1], top[u]);
                    s += 1;
                } else {
                    tri(bottom[s], top[u + 1], top[u]);
                    u += 1;
                }
            }
        } else {
            // eine Zelle breit: Reißverschluss zwischen linker und rechter Kante
            let (mut s, mut u) = (0, 0);
            while s + 1 < left.len() || u + 1 < right.len() {
                if s + 1 >= left.len()
                    || (u + 1 < right.len() && right[u + 1] / nx <= left[s + 1] / nx)
                {
                    tri(left[s], right[u], right[u + 1]);
                    u += 1;
                } else {
                    tri(left[s], right[u], left[s + 1]);
                    s += 1;
                }
            }
        }
    }

    let moved = if smooth { smooth_rim(&g, cs) } else { vec![] };
    let mv = |k: u32| moved.get(k as usize).copied().flatten();
    let pos = |k: u32| {
        let (i, j) = ((k as usize % nx) as f64, (k as usize / nx) as f64);
        let s = mv(k).map_or([0.0; 2], |m| m.sh);
        [
            x0 + (i + s[0]) * cs,
            y0 + (j + s[1]) * cs,
            t + hv(k as usize),
        ]
    };
    let uv = |k: u32| {
        let (i, j) = (k as usize % nx, k as usize / nx);
        [
            (i as f64 + 0.5) / nx as f64,
            1.0 - (j as f64 + 0.5) / ny as f64,
        ]
    };
    // Licht je Eckpunkt. Ohne Glätten wie carveMesh.ts; mit Glätten wie die Simulation: Höhe 3 × 3 weichgezeichnet, und
    // Punkte jenseits eines geglätteten Rands zählen wie die eigene Höhe (sonst bekommt das Licht die Treppe des Rasters)
    let normal = |k: u32| -> [f64; 3] {
        let (i, j) = ((k as usize % nx) as i64, (k as usize / nx) as i64);
        // Ebener Punkt (alle vier Nachbarn gleich hoch): Licht gerade nach oben. Weichgezeichnet bekäme er nahe einer Wand
        // eine schräge Richtung, und die zöge sich über die langen Dreiecke der ebenen Rechtecke als dunkle Linie quer übers Holz
        if smooth && level[k as usize] {
            return [0.0, 0.0, 1.0];
        }
        let (dx, dy) = if !smooth {
            (
                (g.at(i + 1, j) - g.at(i - 1, j)) / (2.0 * cs),
                (g.at(i, j + 1) - g.at(i, j - 1)) / (2.0 * cs),
            )
        } else {
            let z0 = g.at(i, j);
            let own = mv(k).is_some();
            let hn = |a: i64, b: i64| {
                let v = g.at(a, b);
                if (v - z0).abs() > 3.0 * cs {
                    let (ca, cb) = (
                        a.clamp(0, nx as i64 - 1) as usize,
                        b.clamp(0, ny as i64 - 1) as usize,
                    );
                    if own || moved[cb * nx + ca].is_some() {
                        return z0;
                    }
                }
                v
            };
            let hs = |a: i64, b: i64| {
                (4.0 * hn(a, b)
                    + 2.0 * (hn(a + 1, b) + hn(a - 1, b) + hn(a, b + 1) + hn(a, b - 1))
                    + hn(a + 1, b + 1)
                    + hn(a - 1, b + 1)
                    + hn(a + 1, b - 1)
                    + hn(a - 1, b - 1))
                    / 16.0
            };
            (
                (hs(i + 1, j) - hs(i - 1, j)) / (2.0 * cs),
                (hs(i, j + 1) - hs(i, j - 1)) / (2.0 * cs),
            )
        };
        let l = (dx * dx + dy * dy + 1.0).sqrt();
        [-dx / l, -dy / l, 1.0 / l]
    };

    // Wände am geglätteten Rand bekommen eigene Eckpunkte (Licht waagrecht weg vom Material); der Rest teilt sich die Punkte
    let mut own: Vec<([u32; 3], [[f64; 3]; 3])> = vec![];
    if smooth {
        tris.retain(|tr| {
            let set: Vec<Option<Moved>> = tr.iter().map(|&k| mv(k)).collect();
            let count = set.iter().filter(|m| m.is_some()).count();
            if count == 0 {
                return true;
            }
            let (p0, p1, p2) = (pos(tr[0]), pos(tr[1]), pos(tr[2]));
            let (u, v) = (
                [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]],
                [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]],
            );
            let fc = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let wsum = set
                .iter()
                .flatten()
                .fold([0.0, 0.0], |s, m| [s[0] + m.out[0], s[1] + m.out[1]]);
            let fnn = norm3(fc);
            let steep = fnn.map_or(true, |f| f[2].abs() < 0.7);
            if !steep && count < 3 {
                return true;
            }
            let face = match fnn {
                Some(f) if steep => {
                    if f[0] * wsum[0] + f[1] * wsum[1] < 0.0 {
                        [-f[0], -f[1], -f[2]]
                    } else {
                        f
                    }
                }
                Some(f) => {
                    if f[2] < 0.0 {
                        [-f[0], -f[1], -f[2]]
                    } else {
                        f
                    }
                }
                None => match norm3([wsum[0], wsum[1], 0.0]) {
                    Some(w) => w,
                    None => return true,
                },
            };
            let n = [0, 1, 2].map(|q| match set[q] {
                Some(m) if steep => [m.out[0], m.out[1], 0.0],
                _ => face,
            });
            own.push((*tr, n));
            false
        });
    }

    // nur benutzte Punkte in die Liste (Reihenfolge wie carveMesh.ts)
    let mut map = vec![-1i64; nx * ny];
    let mut order: Vec<u32> = vec![];
    out.index.reserve(tris.len() * 3 + own.len() * 3);
    for tr in &tris {
        for &k in tr {
            if map[k as usize] < 0 {
                map[k as usize] = order.len() as i64;
                order.push(k);
            }
            out.index.push(map[k as usize] as u32);
        }
    }
    // Punkte in Rasterfolge geschrieben (wie carveMesh.ts), Nummern aus der ersten Verwendung
    out.data = vec![0.0; (order.len() + own.len() * 3) * 8];
    for &k in &order {
        let m = map[k as usize] as usize;
        let (p, n, t2) = (pos(k), normal(k), uv(k));
        let o = &mut out.data[m * 8..m * 8 + 8];
        o.copy_from_slice(&[
            p[0] as f32,
            p[1] as f32,
            p[2] as f32,
            n[0] as f32,
            n[1] as f32,
            n[2] as f32,
            t2[0] as f32,
            t2[1] as f32,
        ]);
    }
    // Bild der Wand: entlang der glatten Kante, ein Feld weit im gefrästen Bereich. Sonst trifft jeder Wand-Punkt ein
    // anderes Feld des Bildes (mal oben, mal unten, mal ein anderes Holzkorn) und die Wand bekommt senkrechte Streifen
    let wall_uv = |k: u32, n: [f64; 3]| {
        let s = mv(k).map_or([0.0; 2], |m| m.sh);
        let fi = ((k as usize % nx) as f64 + s[0] + n[0]).clamp(0.0, nx as f64 - 1.0);
        let fj = ((k as usize / nx) as f64 + s[1] + n[1]).clamp(0.0, ny as f64 - 1.0);
        [(fi + 0.5) / nx as f64, 1.0 - (fj + 0.5) / ny as f64]
    };
    let mut next = order.len();
    for (tr, n) in &own {
        for q in 0..3 {
            let p = pos(tr[q]);
            let t2 = if n[q][2].abs() < 0.3 && mv(tr[q]).is_some() {
                wall_uv(tr[q], n[q])
            } else {
                uv(tr[q])
            };
            let o = &mut out.data[next * 8..next * 8 + 8];
            o.copy_from_slice(&[
                p[0] as f32,
                p[1] as f32,
                p[2] as f32,
                n[q][0] as f32,
                n[q][1] as f32,
                n[q][2] as f32,
                t2[0] as f32,
                t2[1] as f32,
            ]);
            out.index.push(next as u32);
            next += 1;
        }
    }
    out
}

/// Netz auf die Drehachse wickeln (Fräsergebnis auf dem runden Teil; Achse = x). Vorher: y = Bogen auf dem Radius `r`
/// (0 … Umfang), z = Abstand von der Achse (carve_surface mit t = r). Winkel = y / r − shift; wie cylinderCarveScene in
/// scenes.ts liegt der Punkt bei (x, −z·cos, z·sin). Die Normale kippt mit: ihr z-Anteil zeigt nach außen, ihr y-Anteil
/// entlang des Umfangs. Bild-Koordinaten bleiben
pub fn wrap_cylinder(s: &mut Surface, r: f64, shift: f64) {
    if !(r > 0.0) {
        return;
    }
    for v in s.data.chunks_exact_mut(8) {
        let a = v[1] as f64 / r - shift;
        let (sa, ca) = a.sin_cos();
        let rr = v[2] as f64;
        let (ny, nz) = (v[4] as f64, v[5] as f64);
        v[1] = (-rr * ca) as f32;
        v[2] = (rr * sa) as f32;
        v[4] = (-nz * ca + ny * sa) as f32;
        v[5] = (nz * sa + ny * ca) as f32;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn wrapped_plate_is_a_round_bar_lit_from_outside() {
        // ungefräst: jeder Punkt auf dem Radius, Licht nach außen; mit Nut: Punkte darin näher an der Achse
        let (r, nt, nx) = (10.0f64, 64usize, 12usize);
        let ds = 2.0 * PI * r / nt as f64;
        let mut h = vec![0.0f32; nx * (nt + 1)];
        for j in 20..30 {
            for i in 4..8 {
                h[j * nx + i] = -2.0;
            }
        }
        for smooth in [false, true] {
            let mut s = carve_surface_rows(&h, nx, nt + 1, 0.0, 0.0, ds, r, smooth, 1);
            // kein Dreieck reicht über mehr als eine Zeile rundherum (sonst eine Sehne quer durchs Teil)
            for tr in s.index.chunks(3) {
                let ys: Vec<f32> = tr.iter().map(|&k| s.data[k as usize * 8 + 1]).collect();
                let span = ys.iter().cloned().fold(f32::MIN, f32::max) - ys.iter().cloned().fold(f32::MAX, f32::min);
                assert!((span as f64) < ds * 1.5, "Dreieck über {span} mm rundherum");
            }
            let flat: Vec<[f32; 3]> = s.data.chunks(8).map(|o| [o[1], o[2], o[5]]).collect();
            wrap_cylinder(&mut s, r, 0.3);
            for (o, f) in s.data.chunks(8).zip(&flat) {
                let rad = ((o[1] as f64).powi(2) + (o[2] as f64).powi(2)).sqrt();
                assert!((rad - f[1] as f64).abs() < 1e-4, "Abstand zur Achse = Höhe");
                let a = f[0] as f64 / r - 0.3;
                assert!(((o[1] as f64) + rad * a.cos()).abs() < 1e-3 && ((o[2] as f64) - rad * a.sin()).abs() < 1e-3);
                let n = ((o[3] as f64).powi(2) + (o[4] as f64).powi(2) + (o[5] as f64).powi(2)).sqrt();
                assert!((n - 1.0).abs() < 1e-3, "Normale bleibt Länge 1");
                if (f[1] as f64 - r).abs() < 1e-6 && f[2] > 0.999 {
                    // ebener Punkt oben: Normale = radial nach außen
                    assert!(((o[4] as f64) * (o[1] as f64) + (o[5] as f64) * (o[2] as f64)) / rad > 0.999);
                }
            }
            assert!(s.data.chunks(8).any(|o| ((o[1] as f64).powi(2) + (o[2] as f64).powi(2)).sqrt() < r - 1.9));
        }
    }

    use super::*;

    /// rundes Loch (Radius r Zellen) in einer Platte: Höhe 0, im Loch −depth
    fn hole(n: usize, r: f64, depth: f32) -> Vec<f32> {
        let c = (n as f64 - 1.0) / 2.0;
        (0..n * n)
            .map(|k| {
                let (i, j) = ((k % n) as f64, (k / n) as f64);
                if (i - c).hypot(j - c) < r {
                    -depth
                } else {
                    0.0
                }
            })
            .collect()
    }

    fn rim_spread(s: &Surface, n: usize, cs: f64, t: f64) -> (f64, usize) {
        // Punkte auf der Oberkante, die an der Wand liegen: Abstand zur Mitte schwankt wie stark?
        let c = (n as f64 - 1.0) / 2.0 * cs;
        let mut d = vec![];
        let verts = s.data.len() / 8;
        // Wand-Eckpunkte (Normale waagrecht) auf der Oberkante
        for v in 0..verts {
            let o = &s.data[v * 8..v * 8 + 8];
            if (o[2] as f64 - t).abs() < 1e-6 && o[5].abs() < 0.3 {
                d.push((o[0] as f64 - c).hypot(o[1] as f64 - c));
            }
        }
        let m = d.iter().sum::<f64>() / d.len().max(1) as f64;
        let var = d.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / d.len().max(1) as f64;
        (var.sqrt(), d.len())
    }

    #[test]
    fn diagonal_joins_the_corners_of_similar_height() {
        // früher in tests/carveView.test.ts (TypeScript-Rechnung)
        assert!(diagonal00to11(0.0, -5.0, -5.0, 0.0)); // Grat von 00 nach 11 bleibt
        assert!(diagonal00to11(-5.0, 0.0, 0.0, -5.0)); // Tal von 00 nach 11
        assert!(diagonal00to11(0.0, 0.0, -5.0, 0.0)); // Ecke 01 tief: Diagonale bleibt oben
        assert!(!diagonal00to11(-5.0, 0.0, 0.0, 0.0)); // Ecke 00 tief: Diagonale 10–01 bleibt oben
    }

    #[test]
    fn slanted_edge_is_one_flat_wall_and_the_through_cut_stays_open() {
        // diagonale Kante, rechts davon durchgefräst: 9 Wand-Dreiecke statt Stufen, keins im Durchbruch, alle zeigen nach oben
        let (n, t) = (6usize, 8.0f32);
        let mut h = vec![0.0f32; n * n];
        for j in 0..n {
            for i in 0..n {
                if i + j >= 5 {
                    h[j * n + i] = -t;
                }
            }
        }
        let s = carve_surface(&h, n, n, 10.0, 20.0, 0.5, t as f64, false);
        assert!(s.data.len() <= n * n * 8);
        assert!(s.data.chunks(8).any(|o| o[0] == 10.0 && o[1] == 20.0 && o[2] == t));
        let z = |v: u32| s.data[v as usize * 8 + 2];
        let mut wall = 0;
        for tr in s.index.chunks(3) {
            let p = |k: usize| (s.data[tr[k] as usize * 8], s.data[tr[k] as usize * 8 + 1]);
            let (a, b, c) = (p(0), p(1), p(2));
            assert!((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) > 0.0);
            assert!(!(z(tr[0]) == 0.0 && z(tr[1]) == 0.0 && z(tr[2]) == 0.0), "Dreieck im Durchbruch");
            if !(z(tr[0]) == z(tr[1]) && z(tr[1]) == z(tr[2])) {
                wall += 1;
            }
        }
        assert_eq!(wall, 9);
        assert!(s.index.len() < (n - 1) * (n - 1) * 6);
    }

    #[test]
    fn flat_plate_is_two_triangles() {
        let h = vec![0.0f32; 20 * 10];
        for smooth in [false, true] {
            let s = carve_surface(&h, 20, 10, 0.0, 0.0, 0.5, 3.0, smooth);
            assert_eq!(s.index.len(), 6);
            assert_eq!(s.data.len(), 4 * 8);
            assert!(s.data.chunks(8).all(|o| o[2] == 3.0 && o[5] == 1.0));
        }
    }

    /// Kein Eckpunkt liegt mitten auf der Kante eines anderen Dreiecks (sonst haarfeine Spalten beim Zeichnen)
    fn t_junctions(s: &Surface, cs: f64) -> usize {
        let at = |v: u32| {
            let o = &s.data[v as usize * 8..v as usize * 8 + 3];
            (
                (o[0] as f64 / cs).round() as i64,
                (o[1] as f64 / cs).round() as i64,
            )
        };
        let used: std::collections::HashSet<(i64, i64)> = s.index.iter().map(|&v| at(v)).collect();
        let gcd = |mut a: i64, mut b: i64| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a.abs()
        };
        let mut bad = 0;
        for t in s.index.chunks(3) {
            for k in 0..3 {
                let (p, q) = (at(t[k]), at(t[(k + 1) % 3]));
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let g = gcd(dx, dy);
                bad += (1..g)
                    .filter(|m| used.contains(&(p.0 + dx / g * m, p.1 + dy / g * m)))
                    .count();
            }
        }
        bad
    }

    #[test]
    fn flat_points_near_a_hole_light_straight_up() {
        // ebene Punkte (alle vier Nachbarn gleich hoch), auch direkt am Rand: Licht senkrecht (sonst dunkle Streifen über die
        // langen Dreiecke der ebenen Rechtecke). Loch und rechteckige Tasche, damit gerade Ränder dabei sind
        let (n, r, cs) = (60, 9.0, 0.5);
        let mut h = hole(n, r, 2.0);
        for j in 5..12 {
            for i in 8..40 {
                h[j * n + i] = -1.0;
            }
        }
        let s = carve_surface(&h, n, n, 0.0, 0.0, cs, 3.0, true);
        let at = |i: i64, j: i64| {
            h[(j.clamp(0, n as i64 - 1) as usize) * n + i.clamp(0, n as i64 - 1) as usize]
        };
        let mut checked = 0;
        for o in s.data.chunks(8) {
            let (i, j) = (
                (o[0] as f64 / cs).round() as i64,
                (o[1] as f64 / cs).round() as i64,
            );
            let on_grid = ((o[0] as f64 / cs) - i as f64).abs() < 1e-4
                && ((o[1] as f64 / cs) - j as f64).abs() < 1e-4;
            let v = at(i, j);
            if on_grid
                && [at(i - 1, j), at(i + 1, j), at(i, j - 1), at(i, j + 1)]
                    .iter()
                    .all(|&x| x == v)
            {
                assert_eq!([o[3], o[4], o[5]], [0.0, 0.0, 1.0], "at {i} {j}");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn no_t_junctions_around_holes() {
        // Platte mit Loch und Tasche: die großen ebenen Rechtecke stoßen an die kleinen Dreiecke der Ränder
        let n = 60;
        let mut h = hole(n, 9.0, 3.0);
        for j in 5..12 {
            for i in 8..40 {
                h[j * n + i] = -1.0;
            }
        }
        let s = carve_surface(&h, n, n, 0.0, 0.0, 0.5, 3.0, false);
        assert!(s.index.len() > 0);
        assert_eq!(t_junctions(&s, 0.5), 0);
    }

    #[test]
    fn through_cut_stays_open() {
        // ganz durchgefräst: keine Dreiecke
        let h = vec![-3.0f32; 8 * 8];
        assert!(carve_surface(&h, 8, 8, 0.0, 0.0, 0.5, 3.0, true)
            .index
            .is_empty());
    }

    #[test]
    fn hole_rim_becomes_round() {
        let (n, cs, t) = (80, 0.25, 6.0);
        let h = hole(n, 22.3, 2.0);
        let s = carve_surface(&h, n, n, 0.0, 0.0, cs, t, true);
        let (spread, count) = rim_spread(&s, n, cs, t);
        assert!(count > 60, "wall points on the rim: {count}");
        // ohne Glätten: Rasterpunkte der Oberkante neben dem Loch (die Treppe)
        let c0 = (n as f64 - 1.0) / 2.0;
        let stair: Vec<f64> = (0..n * n)
            .filter(|&k| {
                let (i, j) = ((k % n) as i64, (k / n) as i64);
                i > 0
                    && j > 0
                    && i + 1 < n as i64
                    && j + 1 < n as i64
                    && h[k] == 0.0
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(a, b)| h[((j + b) as usize) * n + (i + a) as usize] < 0.0)
            })
            .map(|k| ((k % n) as f64 - c0).hypot((k / n) as f64 - c0) * cs)
            .collect();
        let m = stair.iter().sum::<f64>() / stair.len() as f64;
        let before =
            (stair.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / stair.len() as f64).sqrt();
        // geglättet: weniger als ein Drittel der Treppe
        assert!(
            spread < before / 3.0,
            "rim spread {spread} mm, stair {before} mm (cell {cs})"
        );
        // Radius stimmt (Rand zwischen den Rasterpunkten innen und außen)
        let c = (n as f64 - 1.0) / 2.0 * cs;
        let verts = s.data.len() / 8;
        let mut sum = 0.0;
        let mut k = 0.0;
        for v in 0..verts {
            let o = &s.data[v * 8..v * 8 + 8];
            if (o[2] as f64 - t).abs() < 1e-6 && o[5].abs() < 0.3 {
                sum += (o[0] as f64 - c).hypot(o[1] as f64 - c);
                k += 1.0;
            }
        }
        assert!(
            (sum / k - 22.3 * cs).abs() < 0.6 * cs,
            "mean radius {} want {}",
            sum / k,
            22.3 * cs
        );
    }

    #[test]
    fn wall_light_points_into_the_hole() {
        let (n, cs, t) = (60, 0.25, 6.0);
        let h = hole(n, 15.0, 2.0);
        let s = carve_surface(&h, n, n, 0.0, 0.0, cs, t, true);
        let c = (n as f64 - 1.0) / 2.0 * cs;
        let mut walls = 0;
        for o in s.data.chunks(8) {
            if o[5].abs() < 0.3 {
                walls += 1;
                // waagrecht, zur Mitte des Lochs hin (dort ist kein Material)
                let (dx, dy) = (c - o[0] as f64, c - o[1] as f64);
                assert!(
                    o[3] as f64 * dx + o[4] as f64 * dy > 0.0,
                    "wall normal points into the material at {:?}",
                    &o[..6]
                );
            }
        }
        assert!(walls > 40);
    }

    #[test]
    fn slopes_stay_unchanged() {
        // V-Nut (gleichmäßiger Hang): nichts wird verschoben, gleiche Punkte wie ohne Glätten
        let n = 40;
        let h: Vec<f32> = (0..n * n)
            .map(|k| -(1.0 - ((k % n) as f32 - 20.0).abs() * 0.1).max(0.0))
            .collect();
        let a = carve_surface(&h, n, n, 0.0, 0.0, 0.25, 3.0, false);
        let b = carve_surface(&h, n, n, 0.0, 0.0, 0.25, 3.0, true);
        assert_eq!(a.index, b.index);
        for (p, q) in a.data.chunks(8).zip(b.data.chunks(8)) {
            assert_eq!(&p[..3], &q[..3]);
        }
    }

    #[test]
    fn wall_light_follows_the_round_rim() {
        // Licht der Wand quer zur geglätteten Kante: springt nicht von Punkt zu Punkt (sonst feine Streifen)
        let n = 200;
        let c = (n as f64 - 1.0) / 2.0;
        let h = hole(n, 70.3, 3.0);
        let moved = smooth_rim(
            &Grid {
                h: &h,
                nx: n,
                ny: n,
            },
            0.06,
        );
        let errs: Vec<f64> = (0..n * n)
            .filter_map(|k| {
                let m = moved[k]?;
                let a = ((k / n) as f64 - c).atan2((k % n) as f64 - c);
                Some(
                    (m.out[0] * -a.sin() + m.out[1] * a.cos())
                        .asin()
                        .to_degrees(),
                )
            })
            .collect();
        let mean = errs.iter().sum::<f64>() / errs.len() as f64;
        let sd =
            (errs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / errs.len() as f64).sqrt();
        let max = errs.iter().fold(0.0f64, |a, b| a.max(b.abs()));
        assert!(errs.len() > 1000);
        assert!(
            sd < 1.5 && max < 4.0,
            "wall direction error sd {sd:.2}°, max {max:.2}°"
        );
    }
}
