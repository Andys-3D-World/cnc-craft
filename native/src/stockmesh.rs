//! NETZ DES MATERIALS IN DER SIMULATION – wie STOCK_VS/EDGE_FS/EDGE2_FS/STOCK_FS in src-ui/simmat.rs der App, hier auf
//! dem Prozessor gerechnet (im Rechen-Faden von simmatview.rs) und mit mesh3d.rs gezeichnet:
//! - Ecke = Rasterpunkt (Mitte einer Zelle) mit seiner Höhe; Licht aus den geglätteten Höhen (3 × 3) wie HS() der App,
//! - Ränder glätten (Fräse, flach): Punkte an einer Stufe rücken auf die geglättete Kante (Schritt 1: Kante der eigenen
//!   Höhe, Schritt 2: Parabel durch die Kantenpunkte der Nachbarn) – so stehen Wände senkrecht und glatt statt als Treppe,
//!   Licht an der Wand waagrecht vom Material weg,
//! - durchgefräst (Fräse) bzw. durchgeschnitten (Laser/Plasma): Dreiecke an der Schwelle abgeschnitten,
//! - Seitenwände des Rohteils bis zur Unterseite, bei der Drehachse Deckel an den Enden,
//! - große flache Stücke (8 × 8 Zellen gleicher Höhe) als ein Viereck (wie carveChunks.ts).
//! Farbe: Fräse flach nach Höhe im Shader (Look wie STOCK_FS: Kernfarbe, dunkler nach Tiefe, Sperrholz-Lagen), sonst je
//! Ecke (Brandspur, Anlauffarbe). Abweichung von der App: die Schwelle „Stufe“ ist höchstens 0,5 mm (die App rechnet auf
//! dem vollen Raster, hier ist es verkleinert). Nur Anzeige – nichts geht an die Maschine.
use crate::cutedge::Cuts;
use crate::simmatview::{Look, Snap};
use eframe::egui::{self, epaint::Vertex, Color32, Pos2, Rect};
use std::f64::consts::TAU;
use std::sync::Arc;

const LIGHT: [f32; 3] = [-0.45 / 1.0782, -0.6 / 1.0782, 0.75 / 1.0782];
/// so viele Zellen fasst ein flaches Stück
const BLOCK: usize = 8;

type P3 = [f32; 3];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(v: P3) -> P3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-12 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
fn mix(a: P3, b: P3, t: f32) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Rasterpunkt (fi, fj = Mitte der Zelle ohne +0,5) mit Höhe z → Welt; Drehachse: um den Zylinder wie P() in simmat.rs
pub fn world(s: &Snap, fi: f64, fj: f64, z: f64) -> P3 {
    let u = s.x0 + (fi + 0.5) * s.cell;
    let v = s.y0 + (fj + 0.5) * s.cell;
    let Some(c) = &s.cyl else { return [u as f32, v as f32, z as f32] };
    let (qx, qy) = if z <= -1e5 {
        (0.0, 0.0)
    } else if c.body == 2 {
        let w = v.rem_euclid(c.per);
        let mut f = c.faces[0];
        for k in &c.faces {
            f = *k;
            if w < k[1] {
                break;
            }
        }
        // ebener Teil, dahinter der Bogen der Ecke (bend = 0: scharfe Kante)
        let half = (f[1] - f[0] - c.bend * TAU / 4.0) * 0.5;
        let mut t = w - f[0] - half;
        let mut rr = (f[2] + z).max(0.0);
        if c.bend > 0.0 && t > half {
            let (s, k) = ((t - half) / c.bend).sin_cos();
            let deep = (c.bend + z).max(0.0);
            (t, rr) = (half + deep * s, f[2] - c.bend + deep * k);
        }
        let (cs, sn) = (f[3].cos(), f[3].sin());
        ((t * cs + rr * sn) * if c.along_y { -1.0 } else { 1.0 }, -t * sn + rr * cs)
    } else {
        let r = c.rev[0] + (c.rev[1] - c.rev[0]) * (u / c.rev[2]).clamp(0.0, 1.0);
        let a = v / c.rev[3];
        let rr = (r + z).max(0.0);
        (rr * a.sin(), rr * a.cos())
    };
    let pz = qy - c.r;
    if c.along_y {
        [-qx as f32, u as f32, pz as f32]
    } else {
        [u as f32, qx as f32, pz as f32]
    }
}

// ------------------------------------------------------------------ Ränder glätten (EDGE_FS, EDGE2_FS)

/// Ergebnis von Schritt 1 je Punkt: Verschiebung zum Kantenpunkt (Zellen, ±1), Richtung bergauf (0…1 = eine Umdrehung),
/// Art: 0 keine Stufe, 0,25 Stufe am Hang, 0,5 Stufe ohne sicheren Kantenpunkt, 1 mit
#[derive(Clone, Copy, Default)]
struct E1 {
    sh: [f64; 2],
    ang: f64,
    a: f64,
}

/// Punkt nach dem Glätten: Verschiebung (Zellen) und Richtung bergauf (0…1)
#[derive(Clone, Copy)]
pub struct Edge {
    pub sh: [f64; 2],
    pub ang: f64,
    /// sitzt genau auf einer spitzen Ecke: das Licht bleibt dort hart
    pub tip: bool,
    /// senkrechte Wand (sonst Oberkante einer Schräge)
    pub wall: bool,
    /// genaue Höhe am Fuß der Wand und Richtung der Fläche davor
    pub z: Option<f64>,
    pub n: Option<P3>,
    /// auf der Linie, an der eine Schräge anfängt oder aufhört: Licht je Dreieck von seiner Seite
    pub fold: bool,
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Beide Schritte für das ganze Raster; h = Höhen (schon ≥ −T), step = Schwelle „Stufe“ (mm)
pub fn edges(h: &[f32], nx: usize, ny: usize, cell: f64, step: f64) -> Vec<Option<Edge>> {
    let at = |i: i64, j: i64| -> f64 { h[(j.clamp(0, ny as i64 - 1) as usize) * nx + i.clamp(0, nx as i64 - 1) as usize] as f64 };
    let tol_s = 0.35 * cell;
    const W: [f64; 9] = [1.0, 8.0, 28.0, 56.0, 70.0, 56.0, 28.0, 8.0, 1.0];
    const D: [f64; 9] = [-1.0, -6.0, -14.0, -14.0, 0.0, 14.0, 14.0, 6.0, 1.0];
    let mut e1 = vec![E1::default(); nx * ny];
    for j in 0..ny as i64 {
        for i in 0..nx as i64 {
            let z0 = at(i, j);
            let (mut is_step, mut slope, mut nd) = (false, false, 0.0f64);
            for b in -1..=1 {
                for a in -1..=1 {
                    let dd = at(i + a, j + b) - z0;
                    let d = dd.abs();
                    if d > step {
                        is_step = true;
                        if d > nd.abs() {
                            nd = dd;
                        }
                    } else if d > tol_s {
                        slope = true;
                    }
                }
            }
            if !is_step {
                continue;
            }
            let k = j as usize * nx + i as usize;
            if slope {
                e1[k].a = 0.25;
                continue;
            }
            let (mut s, mut g) = (0.0, [0.0, 0.0]);
            for b in 0..9 {
                for a in 0..9 {
                    let x = if (at(i + a as i64 - 4, j + b as i64 - 4) - z0).abs() <= tol_s { 1.0 } else { 0.0 };
                    s += W[a] * W[b] * x;
                    g[0] += D[a] * W[b] * x;
                    g[1] += W[a] * D[b] * x;
                }
            }
            s /= 65536.0;
            g = [g[0] / 32768.0, g[1] / 32768.0];
            let g2 = g[0] * g[0] + g[1] * g[1];
            if g2 < 1e-12 {
                continue;
            }
            let sh = [-(s - 0.5) / g2 * g[0], -(s - 0.5) / g2 * g[1]];
            let l = sh[0].hypot(sh[1]);
            let ang = (g[1].atan2(g[0] + 1e-12) / TAU + if nd > 0.0 { 1.0 } else { 0.5 }).rem_euclid(1.0);
            e1[k] = E1 { sh: [sh[0].clamp(-1.0, 1.0), sh[1].clamp(-1.0, 1.0)], ang, a: if l < 0.95 { 1.0 } else { 0.5 } };
        }
    }
    let get = |i: i64, j: i64| -> E1 {
        if i < 0 || j < 0 || i >= nx as i64 || j >= ny as i64 {
            E1::default()
        } else {
            e1[j as usize * nx + i as usize]
        }
    };
    let mut out = vec![None; nx * ny];
    for j in 0..ny as i64 {
        for i in 0..nx as i64 {
            let e = get(i, j);
            if e.a < 0.375 {
                continue;
            }
            let a0 = (e.ang - 0.5) * TAU;
            let nn = [a0.cos(), a0.sin()];
            let tt = [-nn[1], nn[0]];
            let (mut s0, mut s1, mut s2, mut s3, mut s4, mut u0, mut u1, mut u2, mut dj) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 99.0f64);
            for b in -8i64..=8 {
                for a in -8i64..=8 {
                    let q = get(i + a, j + b);
                    if q.a > 0.1 && q.a < 0.375 {
                        dj = dj.min((a as f64).hypot(b as f64));
                    }
                    if q.a < 0.75 || ((q.ang - 0.5) * TAU - a0).cos() < 0.8 {
                        continue;
                    }
                    let c = [a as f64 + q.sh[0], b as f64 + q.sh[1]];
                    let s = c[0] * tt[0] + c[1] * tt[1];
                    let u = c[0] * nn[0] + c[1] * nn[1];
                    if u.abs() > 2.5 {
                        continue;
                    }
                    let w = (-s * s / 40.0).exp();
                    let ws = w * s;
                    let ws2 = ws * s;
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
            let mut aa;
            if s0 < 1.5 {
                if e.a < 0.75 {
                    continue;
                }
                aa = own;
            } else {
                let m = (s1 / s0).abs();
                let det = s0 * (s2 * s4 - s3 * s3) - s1 * (s1 * s4 - s3 * s2) + s2 * (s1 * s3 - s2 * s2);
                let d2 = s0 * s2 - s1 * s1;
                aa = if m < 1.5 && det > 1e-3 * s0 * s2 * s4 {
                    (u0 * (s2 * s4 - s3 * s3) - s1 * (u1 * s4 - s3 * u2) + s2 * (u1 * s3 - s2 * u2)) / det
                } else if m < 3.0 && d2 > 1e-3 * s0 * s2 {
                    (u0 * s2 - s1 * u1) / d2
                } else {
                    u0 / s0
                };
                if e.a > 0.75 {
                    aa = aa.clamp(own - 0.5, own + 0.5);
                }
            }
            aa *= smoothstep(2.0, 7.0, dj);
            let mut sh = [aa * nn[0], aa * nn[1]];
            let l = sh[0].hypot(sh[1]);
            if l > 1.0 {
                sh = [sh[0] / l, sh[1] / l];
            }
            out[j as usize * nx + i as usize] = Some(Edge { sh, ang: e.ang, tip: false, wall: true, z: None, n: None, fold: false });
        }
    }
    out
}

/// Das verkleinerte Raster nennt je Zelle die tiefste Stelle. An einer Schräge (V-Fräser, Kugel) liegt die bis zu eine Zelle
/// daneben, und die Kante wird zur Säge (Issue #36): dort gilt die genaue Höhe in der Mitte der Zelle. Löcher und Böden, die
/// schmaler als das Raster sind, behalten ihre Tiefe, sonst fehlen sie stellenweise
fn true_heights(s: &Snap, h: &[f32], q: &Cuts) -> Vec<f32> {
    let (nx, ny) = (s.nx, s.ny);
    let rows = ny.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8)).max(1);
    let all = |f: &(dyn Fn(usize) -> f32 + Sync)| {
        let mut out = vec![0f32; nx * ny];
        std::thread::scope(|sc| {
            for (b, part) in out.chunks_mut(rows * nx).enumerate() {
                sc.spawn(move || part.iter_mut().enumerate().for_each(|(k, v)| *v = f(b * rows * nx + k)));
            }
        });
        out
    };
    let around = |k: usize| {
        let (i, j) = (k % nx, k / nx);
        (j.saturating_sub(1)..(j + 2).min(ny)).flat_map(move |b| (i.saturating_sub(1)..(i + 2).min(nx)).map(move |a| b * nx + a))
    };
    let under = (-s.t + 0.02) as f32;
    let exact = all(&|k| {
        let z = h[k];
        if z >= 0.0 || z <= under || around(k).all(|n| h[n] == z) {
            return z;
        }
        let (x, y) = (s.x0 + ((k % nx) as f64 + 0.5) * s.cell, s.y0 + ((k / nx) as f64 + 0.5) * s.cell);
        if q.busy(x, y) { z } else { (q.height(x, y).unwrap_or(0.0).min(0.0) as f32).max(z) }
    });
    all(&|k| {
        let z = h[k];
        if exact[k] <= z + 1e-3 {
            return z;
        }
        // von hier zum Rand des Bodens und eineinhalb Zellen weiter: steigt es dort wieder an, ist der Boden schmal
        let (x, y) = (s.x0 + ((k % nx) as f64 + 0.5) * s.cell, s.y0 + ((k / nx) as f64 + 0.5) * s.cell);
        let rises = |d: f64, sh: [f64; 2], n: [f64; 2]| q.height(x + sh[0] - n[0] * d, y + sh[1] - n[1] * d).unwrap_or(0.0) - z as f64;
        let narrow = around(k).any(|n| h[n] - z < 1e-3 && n != k)
            && !q.busy(x, y)
            && q.snap(x, y, z as f64 + 0.03, 1.45 * s.cell).is_some_and(|(sh, n)| rises(0.1, sh, n).abs() < 0.01 && rises(1.5 * s.cell, sh, n) > 0.01);
        if narrow { z } else { exact[k] }
    })
}

/// Kanten aus den gefahrenen Bahnen: jeder Punkt an einer Stufe rückt auf den Rand der Fräserspur in halber Höhe der Stufe.
/// An jeder spitzen Ecke sitzt danach genau ein Punkt oben und einer unten auf der Spitze, ebenso dort, wo ein Steg an der
/// Wand endet – sonst wäre die Ecke abgeschnitten
fn exact_edges(s: &Snap, h: &[f32], step: f64, q: &Cuts) -> Vec<Option<Edge>> {
    let (nx, ny) = (s.nx, s.ny);
    let mut out = vec![None; nx * ny];
    let rows = ny.div_ceil(std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8));
    let most = 2.2 * s.cell;
    let under = -s.t + 0.01;
    let place = |k: usize| [s.x0 + ((k % nx) as f64 + 0.5) * s.cell, s.y0 + ((k / nx) as f64 + 0.5) * s.cell];
    // Ecke, Art (0 oben, 1 unten, 2 Steg an der Wand), Abstand, Punkt
    let mut pins: Vec<([f64; 2], u8, f64, usize)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = out
            .chunks_mut(rows * nx)
            .enumerate()
            .map(|(b, part)| {
                let place = &place;
                sc.spawn(move || {
                    let mut pins = vec![];
                    for (k, e) in part.iter_mut().enumerate() {
                        let k = b * rows * nx + k;
                        let (i, j) = (k % nx, k / nx);
                        let z0 = h[k];
                        let (mut lo, mut hi) = (z0, z0);
                        for jj in j.saturating_sub(1)..(j + 2).min(ny) {
                            for &z in &h[jj * nx + i.saturating_sub(1)..jj * nx + (i + 2).min(nx)] {
                                lo = lo.min(z);
                                hi = hi.max(z);
                            }
                        }
                        let (down, up) = ((z0 - lo) as f64, (hi - z0) as f64);
                        if down.max(up) < 0.011 {
                            continue;
                        }
                        let [x, y] = place(k);
                        if q.busy(x, y) {
                            let far = if down > up { lo } else { hi };
                            if down.max(up) <= step {
                                continue;
                            }
                            if let Some((sh, n)) = q.snap(x, y, (z0 + far) as f64 * 0.5, most) {
                                // steile Schräge (V-Fräser) ist keine Wand: dort springt die Fläche nicht
                                let side = |d: f64| q.height(x + sh[0] + n[0] * d, y + sh[1] + n[1] * d).unwrap_or(0.0);
                                if !q.flat_only && side(1e-3) - side(-1e-3) < 0.3 * down.max(up) {
                                    continue;
                                }
                                *e = Some(Edge { sh: [sh[0] / s.cell, sh[1] / s.cell], ang: (n[1].atan2(n[0]) / TAU + 0.5).rem_euclid(1.0), tip: false, wall: true, z: None, n: None, fold: false });
                            }
                            continue;
                        }
                        // steile Schräge: genaue Höhe und Richtung statt der aus dem Raster
                        let slope = || -> Option<Edge> {
                            if z0 >= 0.0 || z0 as f64 <= under || down.max(up) < 0.6 * s.cell {
                                return None;
                            }
                            let z = q.height(x, y).filter(|z| (z - z0 as f64).abs() < down.max(up))?;
                            Some(Edge { sh: [0.0; 2], ang: 0.0, tip: false, wall: false, fold: false, z: Some(z), n: Some(q.face(x, y).or_else(|| q.normal(x, y, 1.6 * s.cell)).or_else(|| q.normal(x, y, 0.8 * s.cell))?) })
                        };
                        let edge = |sh: [f64; 2], n: [f64; 2], wall: bool, z: Option<f64>, f: Option<P3>| {
                            Some(Edge { sh: [sh[0] / s.cell, sh[1] / s.cell], ang: (n[1].atan2(n[0]) / TAU + 0.5).rem_euclid(1.0), tip: false, wall, z, n: f, fold: !wall })
                        };
                        // ebene Fläche neben einer Schräge (V-Fräser, Kugel): der Punkt rückt auf die Linie, an der die
                        // Schräge anfängt – gleich über der eigenen Höhe (unten) oder gleich darunter (oben). Auf einer
                        // schmalen Stufe dazwischen geht der Fuß der Schräge vor
                        let crease = || -> Option<Edge> {
                            if q.flat_only {
                                return None;
                            }
                            let fold = |gap: f64, dir: f64| -> Option<Edge> {
                                if gap < 0.011 {
                                    return None;
                                }
                                let (sh, n) = q.snap(x, y, z0 as f64 + dir * (0.25 * gap).min(0.03), 1.45 * s.cell)?;
                                let at = |d: f64| [x + sh[0] + n[0] * d * dir, y + sh[1] + n[1] * d * dir];
                                // mitten auf der Schräge gibt es keine solche Linie: davor muss es eben sein
                                let [a, b] = at(-0.1);
                                if (q.height(a, b).unwrap_or(0.0) - z0 as f64).abs() > 0.01 {
                                    return None;
                                }
                                let [a, b] = at(0.3 * s.cell);
                                edge(sh, n, false, None, q.face(a, b).or_else(|| q.normal(a, b, 0.2 * s.cell)))
                            };
                            fold(up, 1.0).or_else(|| fold(down, -1.0))
                        };
                        // spitzer Fräser: in der Mitte der Rille treffen sich beide Schrägen in einer Linie
                        let valley = || -> Option<Edge> {
                            if q.flat_only || z0 >= 0.0 || up < 0.3 * s.cell {
                                return None;
                            }
                            let (sh, n, z) = q.valley(x, y, s.cell, 0.5 * s.cell)?;
                            // genau auf der Linie: ein winziger Weg, damit das Licht weiß, dass hier eine Kante ist
                            let sh = if sh == [0.0; 2] { n.map(|v| v * 1e-6) } else { sh };
                            edge(sh, n, false, Some(z), None)
                        };
                        if down.max(up) <= step {
                            // Loch, das an einer Schräge endet: sein Rand ist die Linie, an der die Schräge unten ankommt
                            if z0 as f64 <= under && up > 0.011 {
                                if let Some((sh, _)) = q.snap(x, y, under + 0.002, 1.3 * s.cell) {
                                    *e = Some(Edge { sh: [sh[0] / s.cell, sh[1] / s.cell], ang: 0.0, tip: false, wall: false, z: Some(under - 1e-4), n: None, fold: true });
                                }
                            } else if !q.flat_only {
                                *e = valley().or_else(crease).or_else(slope);
                            }
                            continue;
                        }
                        let lev = |z: f32, t: f64| z0 as f64 + (z - z0) as f64 * t;
                        let mut pin = |at: Option<[f64; 2]>, kind: u8| {
                            if let Some(at) = at {
                                pins.push((at, kind, (at[0] - x).hypot(at[1] - y), k));
                            }
                        };
                        // Rand gleich unter der Höhe z und die Fläche, die davor liegt
                        let rim = |z: f64, gap: f64| -> Option<([f64; 2], [f64; 2], f64, Option<P3>)> {
                            let (sh, n) = q.snap(x, y, z - (0.25 * gap).min(0.03), most)?;
                            let at = |d: f64| [x + sh[0] - n[0] * d, y + sh[1] - n[1] * d];
                            let [a, b] = at(1e-3);
                            let foot = q.height(a, b)?;
                            let [a, b] = at(0.3 * s.cell);
                            Some((sh, n, foot, q.normal(a, b, 0.2 * s.cell)))
                        };
                        let rd = if down > step { rim(z0 as f64, down) } else { None };
                        let ru = if up > step { rim(hi as f64, up) } else { None };
                        let rd_wall = rd.is_some_and(|r| z0 as f64 - r.2 > 0.6 * step);
                        let ru_wall = ru.is_some_and(|r| hi as f64 - r.2 > 0.6 * step);
                        if rd_wall && (down > up || !ru_wall) || ru_wall {
                            let top = rd_wall && (down > up || !ru_wall);
                            if let Some((sh, n, foot, f)) = if top { rd } else { ru } {
                                *e = edge(sh, n, true, (!top).then_some(foot), f.filter(|_| !top));
                            }
                            let far = if top { lo } else { hi };
                            let m = lev(far, 0.5);
                            pin(if top { q.far_corner(x, y, m, most) } else { q.corner(x, y, m, 2.0 * most) }, u8::from(!top));
                            if rd_wall && ru_wall {
                                pin(q.crossing(x, y, lev(hi, 0.5), lev(lo, 0.5), most), 2);
                            }
                            continue;
                        }
                        // Kante neben einer Schräge: der Rand in halber Höhe, wenn die Fläche dort wirklich springt
                        let jump = |z: f32, gap: f64| -> Option<([f64; 2], [f64; 2], [f64; 2], Option<P3>)> {
                            if gap <= step {
                                return None;
                            }
                            let m = lev(z, 0.5);
                            let (sh, n) = q.snap(x, y, m, most)?;
                            let at = |d: f64| [x + sh[0] - n[0] * d, y + sh[1] - n[1] * d];
                            let [a, b] = at(1e-3);
                            let foot = q.height(a, b)?;
                            let [a, b] = at(-1e-3);
                            let head = q.height(a, b).unwrap_or(0.0);
                            if m - foot < 0.2 * gap || head - m < 0.2 * gap {
                                return None;
                            }
                            let [a, b] = at(0.3 * s.cell);
                            Some((sh, n, [foot, head], q.normal(a, b, 0.2 * s.cell)))
                        };
                        let (wd, wu) = (jump(lo, down), jump(hi, up));
                        if wd.is_some() || wu.is_some() {
                            let top = wd.is_some() && (down > up || wu.is_none());
                            if let Some((sh, n, [foot, head], f)) = if top { wd } else { wu } {
                                // endet oben eine Schräge an der Wand, gilt ihre Höhe dort – nicht die von der Stelle daneben
                                let above = Some(head).filter(|h| (h - z0 as f64).abs() > 0.02);
                                let light = if top { above.and_then(|_| q.face(x + sh[0] + 0.03 * n[0], y + sh[1] + 0.03 * n[1])) } else { f };
                                *e = edge(sh, n, true, if top { above } else { Some(foot) }, light);
                            }
                            pin(q.corner(x, y, lev(if top { lo } else { hi }, 0.5), 2.0 * most), u8::from(!top));
                            if wd.is_some() && wu.is_some() {
                                pin(q.crossing(x, y, lev(hi, 0.5), lev(lo, 0.5), most), 2);
                            }
                        } else if z0 as f64 <= under {
                            if let Some((sh, n)) = q.snap(x, y, under + 0.002, 1.3 * s.cell) {
                                *e = edge(sh, n, false, Some(under - 1e-4), None);
                            }
                        } else if down > step && up < 0.3 * down && !(z0 < 0.0 && q.round(x, y)) {
                            // Oberkante einer Schräge (V-Fräser, Kugel, Rampe): der Rand liegt gleich unter der eigenen Höhe
                            let z = lev(lo, (0.05 / down).min(0.25));
                            if let Some((sh, n)) = q.snap(x, y, z, 1.3 * s.cell) {
                                *e = edge(sh, n, false, None, rd.and_then(|r| r.3));
                            }
                            pin(q.far_corner(x, y, z, most), 0);
                        } else {
                            *e = valley().or_else(crease).or_else(slope);
                        }
                    }
                    pins
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    // je Ecke und Art bekommt der nächste freie Punkt die Spitze; Meldungen derselben Ecke zählen einmal
    pins.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.3.cmp(&b.3)));
    let key = |at: [f64; 2]| ((at[0] / s.cell).floor() as i64, (at[1] / s.cell).floor() as i64);
    let mut done: std::collections::HashMap<(i64, i64), Vec<([f64; 2], u8)>> = Default::default();
    for (at, kind, _, k) in pins {
        let c = key(at);
        let same = |q: &([f64; 2], u8)| q.1 == kind && (q.0[0] - at[0]).hypot(q.0[1] - at[1]) < 0.25 * s.cell;
        if out[k].is_some_and(|e: Edge| e.tip) || (-1..=1).any(|a| (-1..=1).any(|b| done.get(&(c.0 + a, c.1 + b)).is_some_and(|l| l.iter().any(same)))) {
            continue;
        }
        done.entry(c).or_default().push((at, kind));
        let [x, y] = place(k);
        let (ang, z, n) = out[k].map_or((0.0, None, None), |e| (e.ang, e.z, e.n));
        out[k] = Some(Edge { sh: [(at[0] - x) / s.cell, (at[1] - y) / s.cell], ang, tip: true, wall: true, z, n, fold: false });
    }
    out
}

// ------------------------------------------------------------------ Netz

/// eine Ecke vor dem Abschneiden: Lage, Normale, Farbe ohne Licht, Maserung (mm), Wert für die Schwelle (≥ 0 bleibt)
#[derive(Clone, Copy)]
struct V {
    p: P3,
    n: P3,
    c: P3,
    uv: [f32; 2],
    f: f32,
    /// an einer Kante: Weg (mm) zurück auf die eigene Seite, dort wird Licht und Schatten gelesen
    o: [f32; 2],
    /// 1 = eigene Richtung statt der aus der Licht-Karte (am Rand einer Schräge ist die Karte zu grob)
    own: f32,
}

fn lerp_v(a: &V, b: &V, t: f32) -> V {
    V {
        p: mix(a.p, b.p, t),
        n: norm(mix(a.n, b.n, t)),
        c: mix(a.c, b.c, t),
        uv: [a.uv[0] + (b.uv[0] - a.uv[0]) * t, a.uv[1] + (b.uv[1] - a.uv[1]) * t],
        f: a.f + (b.f - a.f) * t,
        o: [a.o[0] + (b.o[0] - a.o[0]) * t, a.o[1] + (b.o[1] - a.o[1]) * t],
        own: a.own + (b.own - a.own) * t,
    }
}

/// Dreieck an f = 0 abschneiden (Teil mit f ≥ 0 bleibt), als Fächer in `out`
fn clip_tri(t: [V; 3], out: &mut Vec<[V; 3]>) {
    if t.iter().all(|v| v.f >= 0.0) {
        out.push(t);
        return;
    }
    if t.iter().all(|v| v.f < 0.0) {
        return;
    }
    let mut poly: Vec<V> = Vec::with_capacity(4);
    for k in 0..3 {
        let (a, b) = (&t[k], &t[(k + 1) % 3]);
        if a.f >= 0.0 {
            poly.push(*a);
        }
        if (a.f >= 0.0) != (b.f >= 0.0) {
            poly.push(lerp_v(a, b, a.f / (a.f - b.f)));
        }
    }
    for k in 1..poly.len().saturating_sub(1) {
        out.push([poly[0], poly[k], poly[k + 1]]);
    }
}

/// fertiges Netz eines Stands: Oberfläche und Seiten (für die Grafikkarte und zum Malen ohne sie)
pub struct Mesh {
    version: u64,
    top: Vec<[V; 3]>,
    side: Vec<[V; 3]>,
    /// Netz, Aussehen je Teil (Oberfläche, Seiten bzw. Schnittwände und Seiten), Rand
    gpu: Option<(Arc<crate::mesh3d::GpuMesh>, Vec<crate::mesh3d::Style>, [f64; 6])>,
    bounds: [f64; 6],
}

impl Mesh {
    /// ohne bekannte Bahnen: Kanten aus dem Raster geschätzt
    #[cfg(test)]
    pub fn build(s: &Snap, lk: &Look) -> Mesh {
        Mesh::build_exact(s, lk, None)
    }

    /// mit den gefahrenen Bahnen: Kanten genau (cutedge.rs)
    pub fn build_exact(s: &Snap, lk: &Look, cuts: Option<&Cuts>) -> Mesh {
        // Laser/Plasma auf der Grafikkarte: Platte mit richtigen Schnittwänden (flatmesh.rs)
        if let (Some(f), Some(m), true) = (&s.plate, lk.mat, crate::mesh3d::ready()) {
            return Mesh::plate(s, f, m);
        }
        let (nx, ny) = (s.nx, s.ny);
        let cyl = s.cyl.is_some();
        let mill = s.kind == 0;
        let t = s.t;
        let mut hgt: Vec<f32> = if mill { s.v.iter().map(|v| v.max(-t as f32)).collect() } else { vec![0.0; nx * ny] };
        let cuts = cuts.filter(|q| mill && !cyl && q.known());
        if let Some(q) = cuts.filter(|q| !q.flat_only) {
            hgt = true_heights(s, &hgt, q);
        }
        let wrap = |j: i64| if cyl { j.rem_euclid(ny as i64) } else { j.clamp(0, ny as i64 - 1) };
        let hat = |i: i64, j: i64| hgt[wrap(j) as usize * nx + i.clamp(0, nx as i64 - 1) as usize] as f64;
        // Schwelle „Stufe“: 3 Zellen wie die App, höchstens 0,5 mm (verkleinertes Raster)
        let mut step = (3.0 * s.cell).min(0.5).max(0.7 * s.cell);
        // nur gerade Schaftfräser: auch die kleinen Stufen der einzelnen Durchgänge sind Kanten
        if cuts.is_some_and(|q| q.flat_only) {
            step = step.min(1.1 * s.cell);
        }
        let ed: Vec<Option<Edge>> = match cuts {
            Some(q) => exact_edges(s, &hgt, step, q),
            None if mill && !cyl => edges(&hgt, nx, ny, s.cell, step),
            None => vec![None; nx * ny],
        };
        let edge_on = mill && !cyl;
        let eat = |i: i64, j: i64| -> Option<Edge> { ed[wrap(j) as usize * nx + i.clamp(0, nx as i64 - 1) as usize] };
        // geglättete Höhe nur fürs Licht (HN/HS)
        let hn = |i: i64, j: i64, z0: f64, fe: bool| -> f64 {
            let v = hat(i, j);
            if edge_on && (v - z0).abs() > step && (fe || eat(i, j).is_some()) {
                return z0;
            }
            v
        };
        let hs = |i: i64, j: i64, z0: f64, fe: bool| -> f64 {
            (4.0 * hn(i, j, z0, fe) + 2.0 * (hn(i + 1, j, z0, fe) + hn(i - 1, j, z0, fe) + hn(i, j + 1, z0, fe) + hn(i, j - 1, z0, fe))
                + hn(i + 1, j + 1, z0, fe)
                + hn(i - 1, j + 1, z0, fe)
                + hn(i + 1, j - 1, z0, fe)
                + hn(i - 1, j - 1, z0, fe))
                / 16.0
        };
        let pl = [0.36f32, 0.27, 0.42];
        let color = |z: f64, d: f32| -> P3 {
            match s.kind {
                0 => {
                    if z < -0.004 {
                        let depth = (-z / t).clamp(0.0, 1.0) as f32;
                        lk.core.map(|c| c * (1.0 - lk.darken * (0.1 + 0.2 * depth)))
                    } else {
                        lk.base
                    }
                }
                2 => mix(lk.base, pl, (d / 0.6).clamp(0.0, 1.0) * 0.75),
                _ => mix(lk.base, lk.burn, 1.0 - (-6.0 * d).exp()),
            }
        };
        let floor = -t + 0.01;
        let cut_at = (s.cut * 0.5) as f32;
        // alle Ecken der Oberfläche
        let mut verts: Vec<V> = Vec::with_capacity(nx * ny);
        let mut is_edge = vec![false; nx * ny];
        let mut wall: Vec<Option<P3>> = vec![None; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let k = j * nx + i;
                let (ii, jj) = (i as i64, j as i64);
                let e = ed[k];
                let z = e.and_then(|e| e.z).map_or(hgt[k] as f64, |z| z.max(-t));
                let sh = e.map_or([0.0, 0.0], |e| e.sh);
                let fe = e.is_some();
                is_edge[k] = fe;
                if let Some(e) = e.filter(|e| e.wall && !e.tip) {
                    let wa = (e.ang - 0.5) * TAU;
                    wall[k] = Some([-wa.cos() as f32, -wa.sin() as f32, 0.0]);
                }
                let p = world(s, i as f64 + sh[0], j as f64 + sh[1], z);
                let ps = |a: i64, b: i64| world(s, a as f64, b as f64, hs(a, b, z, fe));
                let mut n = norm(cross(sub(ps(ii + 1, jj), ps(ii - 1, jj)), sub(ps(ii, jj + 1), ps(ii, jj - 1))));
                if let Some(c) = &s.cyl {
                    if c.body == 2 && c.along_y {
                        n = n.map(|x| -x);
                    }
                }
                let d = s.v[k];
                let f = if mill { if cyl { 1.0 } else { (z - floor) as f32 } } else { cut_at - d };
                // die Maserung bleibt liegen, wenn der Punkt auf die Kante rückt
                let m = if cuts.is_some() { sh } else { [0.0; 2] };
                let uv = [(s.x0 + (i as f64 + m[0]) * s.cell) as f32, (s.y0 + (j as f64 + m[1]) * s.cell) as f32];
                let o = if cuts.is_some() { [(-sh[0] * s.cell) as f32, (-sh[1] * s.cell) as f32] } else { [0.0; 2] };
                verts.push(V { p, n, c: color(z, d), uv, f, o, own: 0.0 });
            }
        }
        // Punkte neben dem Rand einer Schräge: die Licht-Karte mischt dort noch beide Seiten
        let mut beside = vec![false; nx * ny];
        for k in (0..nx * ny).filter(|k| ed[*k].is_some_and(|e| e.fold)) {
            let (i, j) = (k % nx, k / nx);
            for b in j.saturating_sub(1)..(j + 2).min(ny) {
                beside[b * nx + i.saturating_sub(1)..b * nx + (i + 2).min(nx)].fill(true);
            }
        }
        // Dreiecke der Oberfläche; flache Stücke als ein Viereck
        let mut top: Vec<[V; 3]> = Vec::new();
        let cols = if cyl { nx - 1 } else { nx - 1 };
        let rows = if cyl { ny } else { ny - 1 };
        let vid = |i: usize, j: usize| (j % ny) * nx + i;
        let quad = |top: &mut Vec<[V; 3]>, a: usize, b: usize, c: usize, d: usize| {
            let q = [a, b, c, d];
            let vs = q.map(|k| verts[k]);
            let any_edge = q.iter().any(|&k| is_edge[k]);
            // an einer Kante entlang gleicher Höhe teilen, sonst fehlt an einer Ecke das letzte Stück der Oberfläche
            let hd = |m: usize, n: usize| (vs[m].p[2] - vs[n].p[2]).abs();
            let tris = if any_edge && cuts.is_some() && hd(1, 3) + 1e-4 < hd(0, 2) { [[0usize, 1, 3], [1, 2, 3]] } else { [[0, 1, 2], [0, 2, 3]] };
            for tri in tris {
                let mut tv = [vs[tri[0]], vs[tri[1]], vs[tri[2]]];
                let zs = tv.map(|v| v.p[2]);
                // am Rand einer Schräge liest jedes Dreieck das Licht auf seiner eigenen Seite
                if any_edge && cuts.is_some() {
                    let c = [0, 1].map(|a| (tv[0].p[a] + tv[1].p[a] + tv[2].p[a]) / 3.0);
                    let flat = norm(cross(sub(tv[1].p, tv[0].p), sub(tv[2].p, tv[0].p)))[2].abs() > 0.9;
                    for (m, v) in tv.iter_mut().enumerate() {
                        if let Some(e) = ed[q[tri[m]]].filter(|e| e.fold && e.sh != [0.0; 2]) {
                            let (y, x) = ((e.ang - 0.5) * TAU).sin_cos();
                            let side = ((c[0] - v.p[0]) as f64 * x + (c[1] - v.p[1]) as f64 * y).signum();
                            // am Boden geht der Schatten ohne Sprung auf die Schräge über: dort nichts verschieben
                            let side = if flat && side < 0.0 { 0.0 } else { side * 0.7 * s.cell };
                            v.o = [(x * side) as f32, (y * side) as f32];
                            v.own = 1.0;
                        }
                    }
                }
                if !cyl && (zs[0] - zs[1]).abs() < 1e-6 && (zs[0] - zs[2]).abs() < 1e-6 {
                    for (m, v) in tv.iter_mut().enumerate() {
                        v.n = [0.0, 0.0, 1.0];
                        if beside[q[tri[m]]] {
                            v.own = 1.0;
                        }
                    }
                } else if any_edge && tri.iter().any(|&x| is_edge[q[x]]) {
                    let fnv = norm(cross(sub(tv[1].p, tv[0].p), sub(tv[2].p, tv[0].p)));
                    let all = tri.iter().all(|&x| is_edge[q[x]]);
                    let exact = cuts.is_some();
                    // steiles Stück einer Rundung (Abrundfräser): keine Wand, jeder Punkt hat dort seine genaue Richtung
                    let own = |x: usize| ed[q[x]].and_then(|e| e.n).filter(|n| n[2] < 0.95 && n[0] * fnv[0] + n[1] * fnv[1] + n[2] * fnv[2] > 0.6);
                    if let ([Some(a), Some(b), Some(c)], true) = (tri.map(own), exact && fnv[2].abs() < 0.5) {
                        for (v, n) in tv.iter_mut().zip([a, b, c]) {
                            (v.n, v.own) = (n, 1.0);
                        }
                        clip_tri(tv, top);
                        continue;
                    }
                    for (m, v) in tv.iter_mut().enumerate() {
                        // an einer Schräge behalten die Punkte daneben ihr glattes Licht
                        if exact && fnv[2].abs() >= 0.25 {
                            if let Some(e) = ed[q[tri[m]]] {
                                // Schräge und Fläche daneben teilen sich den Punkt, aber nicht das Licht
                                let same = |n: &P3| !e.fold || n[0] * fnv[0] + n[1] * fnv[1] + n[2] * fnv[2] > 0.85;
                                v.n = e.n.filter(same).unwrap_or(fnv);
                            }
                            continue;
                        }
                        if all || fnv[2].abs() < 0.7 {
                            v.n = fnv;
                        }
                        if v.n[2].abs() < 0.7 {
                            if let Some(w) = wall[q[tri[m]]] {
                                v.n = w;
                            }
                        }
                    }
                }
                clip_tri(tv, top);
            }
        };
        let flat_block = |bi: usize, bj: usize, bw: usize, bh: usize| -> bool {
            let k0 = vid(bi, bj);
            let (z0, d0) = (hgt[k0], s.v[k0]);
            for j in bj..=bj + bh {
                for i in bi..=bi + bw {
                    let k = vid(i, j);
                    if hgt[k] != z0 || is_edge[k] || (!mill && s.v[k] != d0) {
                        return false;
                    }
                }
            }
            true
        };
        let mut bj = 0;
        while bj < rows {
            let bh = BLOCK.min(rows - bj);
            let mut bi = 0;
            while bi < cols {
                let bw = BLOCK.min(cols - bi);
                if !cyl && bw == BLOCK && bh == BLOCK && flat_block(bi, bj, bw, bh) {
                    quad(&mut top, vid(bi, bj), vid(bi + bw, bj), vid(bi + bw, bj + bh), vid(bi, bj + bh));
                } else {
                    for j in bj..bj + bh {
                        for i in bi..bi + bw {
                            quad(&mut top, vid(i, j), vid(i + 1, j), vid(i + 1, j + 1), vid(i, j + 1));
                        }
                    }
                }
                bi += bw;
            }
            bj += bh;
        }
        // Seiten: flach alle vier bis zur Unterseite; Drehachse Deckel an beiden Enden
        let mut side: Vec<[V; 3]> = Vec::new();
        let side_c = lk.core.map(|c| c * 0.92);
        let sv = |p: P3, n: P3, uv: [f32; 2]| V { p, n, c: side_c, uv, f: 1.0, o: [0.0; 2], own: 0.0 };
        if let Some(c) = &s.cyl {
            let ax = if c.along_y { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
            for (i, sign) in [(0usize, -1.0f32), (nx - 1, 1.0)] {
                let n = ax.map(|x| x * sign);
                for j in 0..ny {
                    let a = world(s, i as f64, j as f64, hgt[vid(i, j)] as f64);
                    let b = world(s, i as f64, (j + 1) as f64, hgt[vid(i, j + 1)] as f64);
                    let o = world(s, i as f64, j as f64, -1e6);
                    let uv = [0.0, 0.0];
                    side.push([sv(o, n, uv), sv(a, n, uv), sv(b, n, uv)]);
                }
            }
        } else {
            let bottom = -t;
            let mut edge_q = |i0: usize, j0: usize, i1: usize, j1: usize, n: P3| {
                let (za, zb) = (hgt[vid(i0, j0)] as f64, hgt[vid(i1, j1)] as f64);
                if mill && za <= floor && zb <= floor {
                    return;
                }
                let a = world(s, i0 as f64, j0 as f64, za);
                let b = world(s, i1 as f64, j1 as f64, zb);
                let a0 = world(s, i0 as f64, j0 as f64, bottom);
                let b0 = world(s, i1 as f64, j1 as f64, bottom);
                let uva = [a[0], a[1]];
                let uvb = [b[0], b[1]];
                side.push([sv(a0, n, uva), sv(b0, n, uvb), sv(b, n, uvb)]);
                side.push([sv(a0, n, uva), sv(b, n, uvb), sv(a, n, uva)]);
            };
            for i in 0..nx - 1 {
                edge_q(i, 0, i + 1, 0, [0.0, -1.0, 0.0]);
                edge_q(i, ny - 1, i + 1, ny - 1, [0.0, 1.0, 0.0]);
            }
            for j in 0..ny - 1 {
                edge_q(0, j, 0, j + 1, [-1.0, 0.0, 0.0]);
                edge_q(nx - 1, j, nx - 1, j + 1, [1.0, 0.0, 0.0]);
            }
        }
        let mut bounds = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for v in top.iter().chain(&side).flatten() {
            for k in 0..3 {
                bounds[k] = bounds[k].min(v.p[k] as f64);
                bounds[k + 3] = bounds[k + 3].max(v.p[k] as f64);
            }
        }
        let gpu = lk.mat.filter(|_| crate::mesh3d::ready()).map(|m| {
            let mut verts = Vec::with_capacity((top.len() + side.len()) * 3);
            for tr in top.iter().chain(&side) {
                for v in tr {
                    // Fräse flach: die Farbe kommt aus dem Material, der Platz trägt den Weg für die Licht-Karte
                    let c = if mill && !cyl { [v.o[0], v.o[1], v.own] } else { v.c };
                    verts.push(crate::mesh3d::Vtx { p: v.p, n: v.n, c, uv: v.uv });
                }
            }
            let nt = top.len() as u32 * 3;
            let ns = side.len() as u32 * 3;
            let styles = if mill && !cyl {
                let mut a = m;
                a.top = 0.0;
                a.deep = t as f32;
                a.kind = 0.0;
                let mut b = a;
                b.kind = 1.0;
                if let Some(i) = &s.map {
                    a.map = i.rect;
                    a.map_kind = 1.0;
                }
                vec![crate::mesh3d::Style::Look(a), crate::mesh3d::Style::Look(b)]
            } else {
                vec![crate::mesh3d::Style::Tinted(m), crate::mesh3d::Style::Tinted(m)]
            };
            let g = crate::mesh3d::GpuMesh { key: s.version ^ 0x5eed_0000_0000_0000 ^ ((nx as u64) << 40), verts, parts: vec![(0, nt), (nt, ns)], map: s.map.clone() };
            (Arc::new(g), styles, bounds)
        });
        Mesh { version: s.version, top, side, gpu, bounds }
    }

    /// Platte beim Laser/Plasma: Oberfläche, Schnittwände, Außenseiten
    fn plate(s: &Snap, f: &crate::cutfield::Field, m: crate::matlook::Look) -> Mesh {
        let pl = crate::flatmesh::build(f, s.t);
        let mut verts = Vec::with_capacity((pl.top.len() + pl.walls.len() + pl.sides.len()) * 3);
        let mut parts = vec![];
        for tris in [&pl.top, &pl.walls, &pl.sides] {
            let a = verts.len() as u32;
            verts.extend(tris.iter().flatten().map(|(p, n)| crate::mesh3d::Vtx { p: *p, n: *n, c: [1.0; 3], uv: [p[0], p[1]] }));
            parts.push((a, verts.len() as u32 - a));
        }
        let style = |kind: f32| {
            let mut a = m;
            (a.top, a.deep, a.kind) = (0.0, s.t as f32, kind);
            a.map_kind = if s.kind == 2 { 3.0 } else { 2.0 };
            if let Some(i) = &s.map {
                a.map = i.rect;
            }
            crate::mesh3d::Style::Look(a)
        };
        let (w, h) = ((f.nx - 1) as f64 * f.cell[0], (f.ny - 1) as f64 * f.cell[1]);
        let bounds = [f.x0, f.y0, -s.t, f.x0 + w, f.y0 + h, 0.0];
        let key = s.version ^ 0x5eed_0000_0000_0000 ^ ((f.nx as u64) << 40);
        let g = crate::mesh3d::GpuMesh { key, verts, parts, map: s.map.clone() };
        Mesh { version: s.version, top: vec![], side: vec![], gpu: Some((Arc::new(g), vec![style(0.0), style(3.0), style(1.0)], bounds)), bounds }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Rand (x0 y0 z0 x1 y1 z1)
    pub fn bounds(&self) -> [f64; 6] {
        self.bounds
    }

    /// Anzahl der Dreiecke (Oberfläche, Seiten)
    #[allow(dead_code)]
    pub fn counts(&self) -> (usize, usize) {
        (self.top.len(), self.side.len())
    }

    /// für die Grafikkarte: Netz, Aussehen je Teil und Rand
    pub fn gpu(&self) -> Option<&(Arc<crate::mesh3d::GpuMesh>, Vec<crate::mesh3d::Style>, [f64; 6])> {
        self.gpu.as_ref()
    }

    /// ohne Grafikkarte: Dreiecke von hinten nach vorn malen. `at` = Welt → Fläche, `depth` = Tiefe
    pub fn paint(&self, p: &egui::Painter, at: &dyn Fn([f32; 3]) -> Pos2, view: [f32; 3], depth: &dyn Fn([f32; 3]) -> f32, clip: Rect) {
        let all: Vec<&[V; 3]> = self.top.iter().chain(&self.side).collect();
        let mut order: Vec<(f32, u32)> = Vec::with_capacity(all.len());
        for (k, t) in all.iter().enumerate() {
            let c = [(t[0].p[0] + t[1].p[0] + t[2].p[0]) / 3.0, (t[0].p[1] + t[1].p[1] + t[2].p[1]) / 3.0, (t[0].p[2] + t[1].p[2] + t[2].p[2]) / 3.0];
            order.push((depth(c), k as u32));
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        for chunk in order.chunks(20000) {
            let mut m = egui::Mesh::default();
            for &(_, k) in chunk {
                let t = all[k as usize];
                let base = m.vertices.len() as u32;
                let mut any = false;
                for v in t {
                    let mut n = v.n;
                    if n[0] * view[0] + n[1] * view[1] + n[2] * view[2] < 0.0 {
                        n = n.map(|x| -x);
                    }
                    let l = 0.4 + 0.62 * (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]).max(0.0);
                    let f = |x: f32| ((x * l).clamp(0.0, 1.0) * 255.0) as u8;
                    let s = at(v.p);
                    any |= clip.expand(50.0).contains(s);
                    m.vertices.push(Vertex { pos: s, uv: egui::epaint::WHITE_UV, color: Color32::from_rgb(f(v.c[0]), f(v.c[1]), f(v.c[2])) });
                }
                if !any {
                    m.vertices.truncate(base as usize);
                    continue;
                }
                m.indices.extend_from_slice(&[base, base + 1, base + 2]);
            }
            p.add(egui::Shape::mesh(m));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn snap(nx: usize, ny: usize, v: Vec<f32>, kind: u8) -> Snap {
        Snap { kind, nx, ny, x0: 0.0, y0: 0.0, cell: 0.25, t: 3.0, cut: 1.5, v, full: (nx, ny, 0.25), warnings: vec![], cyl: None, plate: None, map: None, version: 1 }
    }

    /// Tasche mit gerader Wand: geglättet steht die Wand senkrecht (oben und unten dieselbe Lage quer zur Wand)
    #[test]
    fn step_walls_become_vertical() {
        let (nx, ny) = (40, 40);
        let v: Vec<f32> = (0..nx * ny).map(|k| if k % nx >= 20 { -2.0 } else { 0.0 }).collect();
        let e = edges(&v, nx, ny, 0.25, 0.5);
        let (a, b) = (e[20 * nx + 19].expect("oben"), e[20 * nx + 20].expect("unten"));
        let xa = 19.0 + a.sh[0];
        let xb = 20.0 + b.sh[0];
        assert!((xa - xb).abs() < 0.05, "{xa} {xb}");
        assert!(a.sh[1].abs() < 1e-6 && b.sh[1].abs() < 1e-6);
        // weit weg: nichts
        assert!(e[20 * nx + 5].is_none());
    }

    #[test]
    fn flat_stock_is_a_few_quads_and_holes_are_cut_out() {
        let lk = crate::simmatview::look(None, false);
        let (nx, ny) = (33, 33);
        let m = Mesh::build(&snap(nx, ny, vec![0.0; nx * ny], 0), &lk);
        // 4 × 4 Stücke mit je zwei Dreiecken
        assert_eq!(m.counts().0, 32);
        assert_eq!(m.counts().1, 4 * 32 * 2);
        // durchgefräst in der Mitte: keine Oberfläche unter der Schwelle
        let v: Vec<f32> = (0..nx * ny).map(|k| if (10..20).contains(&(k % nx)) && (10..20).contains(&(k / nx)) { -3.0 } else { 0.0 }).collect();
        let m = Mesh::build(&snap(nx, ny, v, 0), &lk);
        assert!(m.top.iter().flatten().all(|v| v.p[2] >= -3.0 + 0.0099));
        // Laser: Ecken über der Schwelle fallen weg
        let v: Vec<f32> = (0..nx * ny).map(|k| if k % nx == 16 { 5.0 } else { 0.0 }).collect();
        let m = Mesh::build(&snap(nx, ny, v, 1), &lk);
        let x16 = 16.5 * 0.25;
        assert!(m.top.iter().flatten().all(|v| (v.p[0] - x16 as f32).abs() > 0.05));
    }

    /// G-Code auf einer Platte 630 mm × `h` fertig gefräst: gezeigtes Raster, Netz und Bahnen
    fn big_plate(tools: Value, code: &str, h: u32) -> (Snap, Mesh, Cuts) {
        let p = crate::gcodesim::parse(code, &crate::gcodesim::Options::default());
        let p = Arc::new(crate::simmatview::carve_prog(&p, &Arc::new(code.to_string()), None));
        let o = serde_json::from_value(json!({ "kind": "mill", "thickness": 6.0, "stock": { "x": 0, "y": 0, "w": 630, "h": h }, "tools": tools })).unwrap();
        let mut l = crate::simcarve::Live::create(p.clone(), &o).unwrap();
        l.set_fine(true);
        l.run_to(p.n, 0.0);
        let s = crate::simmatview::downsample(&l, 0, None, None, 1);
        let mut q = Cuts::new(&l, s.cell);
        q.advance(&l, &p, (0, 0.0), (p.n, 0.0));
        let m = Mesh::build_exact(&s, &crate::simmatview::look(None, false), Some(&q));
        (s, m, q)
    }

    /// größter und mittlerer Abstand (mm) zwischen gezeigter und echter Fläche neben schrägen Nuten auf einer großen Platte
    fn bevel_error(tools: Value, code: &str) -> (f64, f64) {
        let (s, m, q) = big_plate(tools, code, 630);
        assert!(s.cell > 0.5 && s.nx * s.ny < 1_100_000, "{}", s.cell);
        let (mut most, mut sum, mut n) = (0.0f64, 0.0, 0.0);
        for t in &m.top {
            let p = t.map(|v| v.p.map(f64::from));
            let area = ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0])).abs() / 2.0;
            if area > 4.0 {
                continue;
            }
            for w in [[1.0 / 3.0; 3], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]] {
                let at = [0, 1, 2].map(|k| w[0] * p[0][k] + w[1] * p[1][k] + w[2] * p[2][k]);
                let e = (at[2] - q.height(at[0], at[1]).unwrap_or(0.0)).abs();
                most = most.max(e);
                sum += e * area;
                n += area;
            }
        }
        (most, sum / n)
    }

    /// Issue #36: schräge Nuten mit dem V-Fräser waren auf großen Platten zackig (Zelle 0,8 mm)
    #[test]
    fn bevels_on_a_big_plate_are_smooth() {
        let v = json!([{ "type": "vbit", "diameter": 6.35, "angle": 60, "tipDia": 0.94 }]);
        for (a, z) in [(23.0f64, 2.9), (0.0, 2.9), (53.0, 2.9), (66.5, 1.5), (45.0, 0.8)] {
            let (s, c) = a.to_radians().sin_cos();
            let code = format!("M3 S1000\nG0 Z5\nG0 X5 Y5\nG1 Z-1 F300\nG0 Z5\nG0 X625 Y190\nG1 Z-1\nG0 Z5\nG0 X100.3 Y40.2\nG1 Z-{z} F300\nG1 X{:.3} Y{:.3}\nG0 Z5\n", 100.3 + 100.0 * c, 40.2 + 100.0 * s);
            let e = bevel_error(v.clone(), &code);
            assert!(e.0 < 0.34 && e.1 < 0.003, "{a} {z}: {e:?}");
        }
    }

    /// Tasche und danach der V-Fräser auf ihrem Rand, 0,1 mm flacher (Logo aus Issue #36): die Schräge hat überall ihr
    /// eigenes Licht (sonst sieht man Ringe), und ihr Fuß ist eine gerade Linie
    #[test]
    fn a_bevelled_pocket_has_even_light_and_a_straight_foot() {
        let (a, z) = (23.0f64.to_radians(), 2.93);
        let (sn, cs) = a.sin_cos();
        let at = |u: f64, v: f64| format!("X{:.4} Y{:.4}", 150.0 + u * sn + v * cs, 60.0 + u * cs - v * sn);
        let mut code = format!("M3 S1000\nG0 Z5\nG0 {}\nG1 Z-3.048 F300\n", at(0.0, 3.175));
        for k in 0..6 {
            let v = 3.175 + 3.0 * k as f64;
            let (p, q) = if k % 2 == 0 { (0.0, 100.0) } else { (100.0, 0.0) };
            code += &format!("G1 {}\nG1 {}\n", at(p, v), at(q, v));
        }
        code += &format!("G0 Z5\nM5\nM6 T2\nM3 S1000\nG0 {}\nG1 Z-{z}\nG1 {}\nG0 Z5\n", at(0.0, 0.0), at(100.0, 0.0));
        let (s, m, _) = big_plate(json!([{ "type": "endmill", "diameter": 6.35 }, { "type": "vbit", "diameter": 6.35, "angle": 60, "tipDia": 0.94 }]), &code, 195);
        assert!(s.cell < 0.45);
        let (mut slopes, mut feet) = (0, 0);
        for t in &m.top {
            // Lage entlang und quer zur Kante; nur die Mitte, die Enden sind rund
            let uv = t.map(|p| [(p.p[0] as f64 - 150.0) * sn + (p.p[1] as f64 - 60.0) * cs, (p.p[0] as f64 - 150.0) * cs - (p.p[1] as f64 - 60.0) * sn]);
            if uv.iter().any(|p| !(10.0..90.0).contains(&p[0]) || !(-2.6..2.0).contains(&p[1])) {
                continue;
            }
            let f = norm(cross(sub(t[1].p, t[0].p), sub(t[2].p, t[0].p)));
            if (0.4..0.6).contains(&f[2]) {
                slopes += 1;
                for v in t {
                    assert!(v.n[0] * f[0] + v.n[1] * f[1] + v.n[2] * f[2] > 0.99, "{:?} {f:?} {:?}", v.n, v.p);
                }
                for (p, v) in uv.iter().zip(t).filter(|(_, v)| (v.p[2] as f64 + z).abs() < 0.002) {
                    feet += 1;
                    assert!((p[1] + 0.47).abs() < 0.03, "{p:?} {:?}", v.p);
                }
            }
        }
        assert!(slopes > 1000 && feet > 300, "{slopes} {feet}");
    }

    /// Abrundfräser (Issue #37): die gezeigte Fläche liegt auf dem Viertelkreis, spitz wie mit flacher Spitze
    #[test]
    fn a_rounded_edge_lies_on_the_circle() {
        for (tool, cut) in [(json!({ "type": "roundover", "diameter": 12, "cornerR": 3, "tipDia": 6 }), 3.0), (json!({ "type": "roundover", "diameter": 9, "cornerR": 5, "tipDia": 0 }), 2.0)] {
            for a in [0.0f64, 23.0, 53.0] {
                let (s, c) = a.to_radians().sin_cos();
                let code = format!("M3 S1000\nG0 Z5\nG0 X5 Y5\nG1 Z-1 F300\nG0 Z5\nG0 X625 Y190\nG1 Z-1\nG0 Z5\nG0 X100.3 Y40.2\nG1 Z-{cut} F300\nG1 X{:.3} Y{:.3}\nG0 Z5\n", 100.3 + 100.0 * c, 40.2 + 100.0 * s);
                // grobe Zellen (0,8 mm): am steilen Fuß ist die gezeigte Fläche eine Sehne, im Mittel stimmt sie
                let e = bevel_error(json!([tool.clone()]), &code);
                assert!(e.0 < 0.8 && e.1 < 0.02, "{tool} {a}: {e:?}");
                // die Rechnung selbst: genau auf dem Bogen
                let (_, _, q) = big_plate(json!([tool.clone()]), &code, 630);
                let b = crate::roundbit::RoundBit::of(&tool).unwrap();
                for k in 0..=20 {
                    let d = b.r * k as f64 / 20.0 * 0.999;
                    let (x, y) = (100.3 + 50.0 * c - d * s, 40.2 + 50.0 * s + d * c);
                    let z = q.height(x, y).unwrap_or(0.0);
                    assert!((z - (b.height(d) - cut).min(0.0)).abs() < 0.01, "{tool} {a} {d}: {z}");
                }
            }
        }
    }

    /// Rille mit spitzem Fräser: die tiefste Linie ist gerade und liegt auf der Bahn (vorher ein Zickzack im Raster)
    #[test]
    fn the_middle_of_a_pointed_groove_is_a_line() {
        for tool in [json!({ "type": "vbit", "diameter": 12, "angle": 90, "tipDia": 0 }), json!({ "type": "roundover", "diameter": 12, "cornerR": 6.6, "tipDia": 0 })] {
            for a in [0.0f64, 23.0, 45.0, 66.5] {
                let (sn, cs) = a.to_radians().sin_cos();
                let code = format!("M3 S1000\nG0 Z5\nG0 X100.3 Y40.2\nG1 Z-2.5 F300\nG1 X{:.4} Y{:.4}\nG0 Z5\n", 100.3 + 100.0 * cs, 40.2 + 100.0 * sn);
                let (s, m, _) = big_plate(json!([tool.clone()]), &code, 195);
                let (mut on, mut deep) = (0, 0);
                for v in m.top.iter().flatten() {
                    let (x, y) = (v.p[0] as f64 - 100.3, v.p[1] as f64 - 40.2);
                    let (u, w) = (x * cs + y * sn, y * cs - x * sn);
                    if (5.0..95.0).contains(&u) && w.abs() < 0.3 * s.cell {
                        deep += 1;
                        on += i32::from(w.abs() < 1e-3 && (v.p[2] as f64 + 2.5).abs() < 1e-3);
                    }
                }
                assert!(on > 300 && on == deep, "{tool} {a}: {on} of {deep}");
            }
        }
    }

    /// Rundung oben, darunter eine senkrechte Wand: die Oberkante der Wand liegt überall gleich hoch (vorher gezackt)
    #[test]
    fn a_rounding_above_a_wall_ends_in_a_straight_edge() {
        // Rundung R3 mit Spitze Ø 6, danach der Fräser Ø 4 an derselben Wand bis durch
        let (sn, cs) = 23.0f64.to_radians().sin_cos();
        let at = |u: f64, v: f64| format!("X{:.4} Y{:.4}", 150.0 + u * cs - v * sn, 40.0 + u * sn + v * cs);
        let code = format!("M3 S1000\nG0 Z5\nG0 {}\nG1 Z-3 F300\nG1 {}\nG0 Z5\nM5\nM6 T2\nM3 S1000\nG0 {}\nG1 Z-5.5\nG1 {}\nG0 Z5\n", at(0.0, 3.0), at(100.0, 3.0), at(0.0, 2.0), at(100.0, 2.0));
        let (_, m, _) = big_plate(json!([{ "type": "roundover", "diameter": 12, "cornerR": 3, "tipDia": 6 }, { "type": "endmill", "diameter": 4 }]), &code, 195);
        let mut n = 0;
        for v in m.top.iter().flatten() {
            let (x, y) = (v.p[0] as f64 - 150.0, v.p[1] as f64 - 40.0);
            let (u, w) = (x * cs + y * sn, y * cs - x * sn);
            if (5.0..95.0).contains(&u) && w.abs() < 5e-3 && v.p[2] > -5.0 {
                n += 1;
                assert!((v.p[2] + 3.0).abs() < 0.15, "{u} {w} {}", v.p[2]);
            }
        }
        assert!(n > 100, "{n}");
    }

    /// Punkte der gezeigten Fläche, die neben der echten liegen: näher als `near` mm kommt dort keine Höhe in Frage, die passt.
    /// An einer Wand passt alles zwischen oben und unten
    fn stray(m: &Mesh, q: &Cuts, t: f64, near: f64, tol: f64) -> Vec<[f64; 3]> {
        let mut out = vec![];
        for v in m.top.iter().flatten() {
            let p = v.p.map(f64::from);
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for (r, k) in [(0.0, 1), (near / 2.0, 8), (near, 16)] {
                for i in 0..k {
                    let a = TAU * i as f64 / k as f64;
                    let z = q.height(p[0] + r * a.cos(), p[1] + r * a.sin()).unwrap_or(0.0).max(-t);
                    lo = lo.min(z);
                    hi = hi.max(z);
                }
            }
            if p[2] < lo - tol || p[2] > hi + tol {
                out.push([p[0], p[1], p[2]]);
            }
        }
        out
    }

    /// Spitzer Fräser fährt genau auf der Wand entlang („Kante abrunden“ an einem Loch, Issue #37): keine Zacken, keine Stifte
    #[test]
    fn a_pointed_bit_right_on_the_wall_leaves_a_clean_edge() {
        let ring = |r: f64, z: f64| format!("G0 X{:.4} Y100.2\nG1 Z-{z} F300\nG2 X{:.4} Y100.2 I-{r:.4} J0\nG0 Z5\n", 300.3 + r, 300.3 + r);
        for tool in [json!({ "type": "roundover", "diameter": 12.7, "cornerR": 6.35, "roundH": 4, "tipDia": 0 }), json!({ "type": "vbit", "diameter": 12, "angle": 90, "tipDia": 0 })] {
            let code = format!("M3 S1000\nG0 Z5\n{}{}M5\nM6 T2\nM3 S1000\nG0 Z5\n{}", ring(16.0, 3.0), ring(16.0, 6.5), ring(18.0, 4.0));
            let (s, m, q) = big_plate(json!([{ "type": "endmill", "diameter": 4 }, tool.clone()]), &code, 195);
            assert!(s.cell < 0.1);
            let bad = stray(&m, &q, 6.0, 0.03, 0.1);
            assert!(bad.is_empty(), "{tool}: {} {:?}", bad.len(), &bad[..bad.len().min(5)]);
            // Licht: die Wand des Lochs schaut zur Mitte, die des Kerns nach außen (vorher über 900 Stück verkehrt herum)
            let (mut walls, mut wrong) = (0, 0);
            for t in &m.top {
                let g = [0, 1].map(|k| f64::from(t[0].p[k] + t[1].p[k] + t[2].p[k]) / 3.0 - [300.3, 100.2][k]);
                let r = g[0].hypot(g[1]);
                let out = if (r - 18.0).abs() < 0.12 { -1.0 } else { 1.0 };
                let f = norm(cross(sub(t[1].p, t[0].p), sub(t[2].p, t[0].p)));
                if ((r - 18.0).abs() < 0.12 || (r - 14.0).abs() < 0.12) && f[2].abs() < 0.3 {
                    walls += 1;
                    wrong += i32::from(t.iter().any(|v| out * (f64::from(v.n[0]) * g[0] + f64::from(v.n[1]) * g[1]) / r < 0.7));
                }
            }
            assert!(walls > 5000 && wrong < 5, "{tool}: {wrong} of {walls}");
            // die Fläche gleich neben der Wand hat ihr eigenes Licht, nicht das der Wand (sonst ein dunkler, gezackter Rand)
            for (a, b) in [(18.0, 18.35), (13.65, 13.95)] {
                let (mut all, mut wrong) = (0, 0);
                for t in &m.top {
                    let r = (f64::from(t[0].p[0] + t[1].p[0] + t[2].p[0]) / 3.0 - 300.3).hypot(f64::from(t[0].p[1] + t[1].p[1] + t[2].p[1]) / 3.0 - 100.2);
                    if r > a && r < b {
                        let f = norm(cross(sub(t[1].p, t[0].p), sub(t[2].p, t[0].p)));
                        all += 1;
                        wrong += i32::from(t.iter().any(|v| (v.n[2] - f[2]).abs() > 0.2));
                    }
                }
                assert!(all > 1000 && wrong < 5, "{tool} {a}: {wrong} of {all}");
            }
        }
    }
}
