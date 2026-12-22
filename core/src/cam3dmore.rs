//! MEHR 3D-ARTEN (Teil von cam3d.rs; Ideen aus dem Vergleich mit Millwise, kein Code übernommen):
//!  - Schlichten als Spirale oder Strahlen von der Mitte, mit gleichem Abstand auf der Fläche (gleiche Rautiefe) oder
//!    nur in Ecken und Kehlen (Bleistift)
//!  - Neigungsbereich: nur Stellen von … bis … Grad schlichten
//!  - Restbearbeitung: nur dort, wo ein größerer Fräser vorher nicht hinkam (Schruppen und Schlichten)
//!  - adaptives Schruppen: Schleifen statt voller Breite, wo der Fräser sonst zu viel Material fasst
//!  - Gravieren auf der Modellfläche: Linien folgen der Oberfläche, Tiefe ab der Fläche
//!
//! Jeder Punkt einer Schlichtbahn kommt aus dem Drop-Cutter (wie beim Zeilen-Schlichten): der Fräser berührt das Modell
//! höchstens und schneidet nie hinein. Nur das Gravieren geht absichtlich um die Tiefe unter die Fläche.
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::TAU;

/// Form eines Fräsers (wie ToolOp: Kugel, Schaft oder Kegel mit Kugelspitze)
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    pub ball: bool,
    pub diameter: f64,
    #[serde(default)]
    pub taper_angle: f64,
    #[serde(default)]
    pub tip_dia: f64,
}
impl Shape {
    pub fn cutter(&self) -> Cutter {
        ToolOp { ball: self.ball, diameter: self.diameter, taper_angle: self.taper_angle, tip_dia: self.tip_dia, ..Default::default() }.cutter()
    }
    pub fn ok(&self) -> bool {
        self.diameter.is_finite() && self.diameter > 0.0
    }
}

/// Gravieren auf der Modellfläche: Linienzüge (mm auf dem Bett), Fräser, Tiefe ab der Fläche
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Engrave {
    #[serde(flatten)]
    pub tool: Shape,
    pub depth: f64,
    /// Zustellung je Durchgang (0 = alles auf einmal)
    #[serde(default)]
    pub step_down: f64,
    #[serde(default)]
    pub tolerance: f64,
    pub paths: Vec<Vec<P2>>,
}

/// neue Schlicht-Arten, die hier gerechnet werden
pub fn is_more(dir: &str) -> bool {
    matches!(dir, "spiral" | "radial" | "scallop" | "pencil")
}

// =====================================================================
// Hilfen
// =====================================================================

/// Höhe der Schneide über der Spitze im Abstand rho von der Mitte
fn prof(c: Cutter, rho: f64) -> f64 {
    match c {
        Cutter::Flat(_) => 0.0,
        Cutter::Ball(r) => r - (r * r - rho * rho).max(0.0).sqrt(),
        Cutter::Taper { tip, k, .. } => taper_h(rho, tip, k),
    }
}

/// Bereich, in dem alles erlaubt ist (zum Verbinden von Bahnstücken ohne weitere Grenze)
fn all_zone(b: [f64; 4]) -> Zone {
    let g = Grid::over(b, ((b[2] - b[0]).max(b[3] - b[1]) / 4.0).max(0.01), 64.0);
    let ok = vec![true; g.nx * g.ny];
    Zone { g, ok, area: b }
}

/// Punkte entlang des Linienzugs höchstens `sample` auseinander, Höhe vom Drop-Cutter, steile Stellen nachgerechnet
fn along(m: &Model, c: Cutter, sc: &mut Scratch, xy: &[P2], sample: f64, tol: f64) -> Vec<P3> {
    let mut row: Vec<P3> = Vec::with_capacity(xy.len() * 2);
    for (k, p) in xy.iter().enumerate() {
        if k > 0 {
            let q = xy[k - 1];
            let n = ((p[0] - q[0]).hypot(p[1] - q[1]) / sample).ceil().max(1.0) as usize;
            for i in 1..n {
                let t = i as f64 / n as f64;
                let (x, y) = (q[0] + (p[0] - q[0]) * t, q[1] + (p[1] - q[1]) * t);
                row.push([x, y, m.drop(x, y, c, sc)]);
            }
        }
        row.push([p[0], p[1], m.drop(p[0], p[1], c, sc)]);
    }
    refine_row(m, c, sc, row, tol)
}

/// lange Linienzüge in Stücken nebeneinander rechnen (gleiches Ergebnis wie `along` am Stück)
#[allow(clippy::too_many_arguments)]
fn along_par(m: &Model, c: Cutter, xy: &[P2], sample: f64, tol: f64, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<Vec<P3>, String> {
    const PART: usize = 256;
    if xy.len() < 2 {
        return Ok(vec![]);
    }
    let parts: Vec<&[P2]> = (0..xy.len() - 1).step_by(PART).map(|s| &xy[s..(s + PART + 1).min(xy.len())]).collect();
    let n = parts.len();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let res: Vec<Option<Vec<P3>>> = parts
        .into_par_iter()
        .map_init(
            || m.scratch(),
            |sc, p| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let r = along(m, c, sc, p, sample, tol);
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d % 16 == 0 {
                    prog(d as f64 / n as f64);
                }
                Some(r)
            },
        )
        .collect();
    let mut out: Vec<P3> = Vec::new();
    for (i, r) in res.into_iter().enumerate() {
        let r = r.ok_or(CANCELLED)?;
        out.extend(if i == 0 { &r[..] } else { &r[1..] });
    }
    Ok(out)
}

/// liegt (x, y) im Rechteck?
fn in_rect(p: P2, b: [f64; 4]) -> bool {
    p[0] >= b[0] - 1e-9 && p[0] <= b[2] + 1e-9 && p[1] >= b[1] - 1e-9 && p[1] <= b[3] + 1e-9
}
/// Stelle, an der die Strecke a → p den Rand des Rechtecks kreuzt (genau eines der Enden liegt drin)
fn edge_hit(a: P2, p: P2, b: [f64; 4]) -> P2 {
    let a_in = in_rect(a, b);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..40 {
        let t = (lo + hi) / 2.0;
        if in_rect([a[0] + (p[0] - a[0]) * t, a[1] + (p[1] - a[1]) * t], b) == a_in {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = if a_in { lo } else { hi };
    [(a[0] + (p[0] - a[0]) * t).clamp(b[0], b[2]), (a[1] + (p[1] - a[1]) * t).clamp(b[1], b[3])]
}
/// Stelle auf dem Rand als Länge gegen den Uhrzeiger ab der Ecke links unten
fn perim(p: P2, b: [f64; 4]) -> f64 {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let e = 1e-7 * (w + h);
    if (p[1] - b[1]).abs() <= e {
        p[0] - b[0]
    } else if (p[0] - b[2]).abs() <= e {
        w + (p[1] - b[1])
    } else if (p[1] - b[3]).abs() <= e {
        w + h + (b[2] - p[0])
    } else {
        2.0 * w + h + (b[3] - p[1])
    }
}
/// Linienzug, der gegen den Uhrzeiger um die Mitte läuft, auf das Rechteck kürzen: wo er hinausläuft, am Rand entlang
/// (gegen den Uhrzeiger) bis zur Stelle, an der er wieder hereinkommt
fn clip_walk(raw: &[P2], b: [f64; 4]) -> Vec<P2> {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let per = 2.0 * (w + h);
    let corners = [([b[2], b[1]], w), ([b[2], b[3]], w + h), ([b[0], b[3]], 2.0 * w + h), ([b[0], b[1]], per)];
    let mut out: Vec<P2> = Vec::with_capacity(raw.len());
    let mut exit: Option<P2> = None;
    for k in 0..raw.len() {
        let p = raw[k];
        if in_rect(p, b) {
            if let Some(e) = exit.take() {
                let q = edge_hit(raw[k - 1], p, b);
                let (te, mut tq) = (perim(e, b), perim(q, b));
                if tq < te {
                    tq += per;
                }
                // Ecken dazwischen (eine Runde reicht immer)
                for lap in [0.0, per] {
                    for &(c, t) in &corners {
                        let t = t + lap - if t >= per { per } else { 0.0 };
                        if t > te + 1e-9 && t < tq - 1e-9 {
                            out.push(c);
                        }
                    }
                }
                out.push(q);
            }
            out.push(p);
        } else if k > 0 && in_rect(raw[k - 1], b) {
            let e = edge_hit(raw[k - 1], p, b);
            out.push(e);
            exit = Some(e);
        }
    }
    // zuletzt einmal ganz am Rand herum (sonst bleiben die Ecken weiter weg als der Bahnabstand)
    if let Some(e) = exit {
        let te = perim(e, b);
        let mut cs: Vec<(f64, P2)> = corners.iter().map(|&(c, t)| ((t - te).rem_euclid(per), c)).collect();
        cs.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(cs.into_iter().filter(|c| c.0 > 1e-9).map(|c| c.1));
        out.push(e);
    }
    out
}

// =====================================================================
// 1. SCHLICHT-ARTEN
// =====================================================================

/// Spirale von der Mitte nach außen (gegen den Uhrzeiger), Bahnabstand s, auf das Rechteck gekürzt
fn spiral_xy(b: [f64; 4], s: f64, sample: f64) -> Vec<P2> {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let rmax = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0;
    let mut raw = Vec::new();
    let mut th = 0.0f64;
    loop {
        let rho = s * th / TAU;
        raw.push([cx + rho * th.cos(), cy + rho * th.sin()]);
        if rho > rmax + s {
            break;
        }
        th += (sample / rho.max(sample)).min(0.25);
    }
    clip_walk(&raw, b)
}

/// Strahlen von der Mitte zum Rand, abwechselnd hinaus und herein. Außen höchstens s auseinander; innen fangen nur so
/// viele Strahlen an, wie für den Abstand s nötig sind (sonst liegen an der Mitte alle übereinander)
fn radial_xy(b: [f64; 4], s: f64) -> Vec<P2> {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let rmax = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0;
    let n = ((TAU * rmax / s).ceil().clamp(8.0, 65536.0) as usize).next_power_of_two();
    let reach = |a: f64| -> f64 {
        let (sn, cs) = a.sin_cos();
        let mut t = f64::INFINITY;
        if cs > 1e-12 {
            t = t.min((b[2] - cx) / cs);
        } else if cs < -1e-12 {
            t = t.min((b[0] - cx) / cs);
        }
        if sn > 1e-12 {
            t = t.min((b[3] - cy) / sn);
        } else if sn < -1e-12 {
            t = t.min((b[1] - cy) / sn);
        }
        t
    };
    let mut out = Vec::new();
    let mut odd = false;
    for k in 0..n {
        let level = if k == 0 { n } else { 1usize << k.trailing_zeros() };
        let start = if k == 0 { 0.0 } else { s * n as f64 / (2.0 * TAU * level as f64) };
        let a = k as f64 * TAU / n as f64;
        let end = reach(a);
        if start >= end - 1e-9 {
            continue;
        }
        let (sn, cs) = a.sin_cos();
        let p0 = [cx + start * cs, cy + start * sn];
        let p1 = [(cx + end * cs).clamp(b[0], b[2]), (cy + end * sn).clamp(b[1], b[3])];
        if odd {
            out.extend([p1, p0]);
        } else {
            out.extend([p0, p1]);
        }
        odd = !odd;
    }
    out
}

/// Abstand auf der Fläche (Höhenraster d) vom Rand des Rasters, Dijkstra mit 16 Nachbarn (Fehler unter 3 %)
fn surface_dist(g: &Grid, d: &[f64]) -> Vec<f64> {
    let (nx, ny) = (g.nx, g.ny);
    let mut dist = vec![f64::INFINITY; nx * ny];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    for j in 0..ny {
        for i in 0..nx {
            if g.border(i, j) {
                dist[j * nx + i] = 0.0;
                heap.push(Reverse((0f64.to_bits(), j * nx + i)));
            }
        }
    }
    const STEPS: [(i32, i32); 16] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1), (2, 1), (2, -1), (-2, 1), (-2, -1), (1, 2), (1, -2), (-1, 2), (-1, -2)];
    while let Some(Reverse((bits, k))) = heap.pop() {
        let dk = f64::from_bits(bits);
        if dk > dist[k] {
            continue;
        }
        let (i, j) = ((k % nx) as i32, (k / nx) as i32);
        for (di, dj) in STEPS {
            let (a, c) = (i + di, j + dj);
            if a < 0 || c < 0 || a as usize >= nx || c as usize >= ny {
                continue;
            }
            let q = c as usize * nx + a as usize;
            let l = g.cell * ((di * di + dj * dj) as f64).sqrt();
            let dz = if d[k] < BLOCKED / 2.0 && d[q] < BLOCKED / 2.0 { d[q] - d[k] } else { 0.0 };
            let nd = dk + l.hypot(dz);
            if nd < dist[q] {
                dist[q] = nd;
                heap.push(Reverse((nd.to_bits(), q)));
            }
        }
    }
    dist
}

/// GLEICHER ABSTAND AUF DER FLÄCHE: Ringe vom Rand nach innen, je s auf der Fläche gemessen (an Hängen dichter)
#[allow(clippy::too_many_arguments)]
fn scallop(m: &Model, c: Cutter, b: [f64; 4], s: f64, sample: f64, tol: f64, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<Vec<Vec<P3>>, String> {
    let r = c.r();
    let g = Grid::over(b, (s / 3.0).min(r / 4.0).clamp(0.05, 0.5), 1e6);
    let d = height_field(m, &g, c, 0.0, cancel, &|f| prog(f * 0.3))?;
    let dist = surface_dist(&g, &d);
    let dmax = dist.iter().copied().filter(|v| v.is_finite()).fold(0.0, f64::max);
    let mut rings: Vec<Vec<P2>> = Vec::new();
    let mut lvl = 0.5 * s;
    while lvl < dmax {
        for mut lp in contours(&dist, &g, lvl, &mut |_, _, t| t) {
            orient(&mut lp, &dist, &g);
            lp.push(lp[0]);
            rings.push(lp);
        }
        lvl += s;
    }
    let n = rings.len().max(1);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let res: Vec<Option<Vec<P3>>> = rings
        .into_par_iter()
        .map_init(
            || m.scratch(),
            |sc, lp| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let r = along(m, c, sc, &lp, sample, tol);
                let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                if k % 8 == 0 {
                    prog(0.3 + 0.7 * k as f64 / n as f64);
                }
                Some(r)
            },
        )
        .collect();
    res.into_iter().map(|r| r.ok_or_else(|| CANCELLED.to_string())).collect()
}

/// Ausdünnen eines Rasters auf Linien von einem Punkt Breite (Zhang-Suen)
fn skeleton(mask: &mut [bool], nx: usize, ny: usize) {
    let at = |m: &[bool], i: usize, j: usize| m[j * nx + i] as u8;
    loop {
        let mut changed = false;
        for step in 0..2 {
            let mut del = Vec::new();
            for j in 1..ny - 1 {
                for i in 1..nx - 1 {
                    if !mask[j * nx + i] {
                        continue;
                    }
                    // Nachbarn im Uhrzeigersinn ab oben
                    let p = [
                        at(mask, i, j + 1),
                        at(mask, i + 1, j + 1),
                        at(mask, i + 1, j),
                        at(mask, i + 1, j - 1),
                        at(mask, i, j - 1),
                        at(mask, i - 1, j - 1),
                        at(mask, i - 1, j),
                        at(mask, i - 1, j + 1),
                    ];
                    let b: u8 = p.iter().sum();
                    let a = (0..8).filter(|&k| p[k] == 0 && p[(k + 1) % 8] == 1).count();
                    let ok = if step == 0 { p[0] * p[2] * p[4] == 0 && p[2] * p[4] * p[6] == 0 } else { p[0] * p[2] * p[6] == 0 && p[0] * p[4] * p[6] == 0 };
                    if (2..=6).contains(&b) && a == 1 && ok {
                        del.push(j * nx + i);
                    }
                }
            }
            changed |= !del.is_empty();
            for k in del {
                mask[k] = false;
            }
        }
        if !changed {
            break;
        }
    }
}
/// Linien aus einem ausgedünnten Raster: erst ab den Enden, dann geschlossene Runden
fn trace(mask: &mut [bool], nx: usize, ny: usize) -> Vec<Vec<usize>> {
    const NB: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
    let next = |m: &[bool], k: usize| -> Vec<usize> {
        let (i, j) = ((k % nx) as i32, (k / nx) as i32);
        NB.iter()
            .filter_map(|&(di, dj)| {
                let (a, c) = (i + di, j + dj);
                (a >= 0 && c >= 0 && (a as usize) < nx && (c as usize) < ny && m[c as usize * nx + a as usize]).then_some(c as usize * nx + a as usize)
            })
            .collect()
    };
    let mut out = Vec::new();
    for pass in 0..2 {
        for k in 0..nx * ny {
            if !mask[k] || (pass == 0 && next(mask, k).len() != 1) {
                continue;
            }
            mask[k] = false;
            let mut chain = vec![k];
            let mut cur = k;
            while let Some(&n) = next(mask, cur).first() {
                mask[n] = false;
                chain.push(n);
                cur = n;
            }
            out.push(chain);
        }
    }
    out
}

/// ab diesem Knick (Änderung der Steigung) liegt eine Kehle oder Ecke
const KINK: f64 = 0.5;

/// BLEISTIFT: nur in Kehlen und Ecken, in die der Fräser gerade so passt (dort berührt er zwei Flächen zugleich).
/// Die Fräserspitze knickt dort nach oben weg – das findet das Höhenraster.
#[allow(clippy::too_many_arguments)]
fn pencil(m: &Model, c: Cutter, b: [f64; 4], sample: f64, tol: f64, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<Vec<Vec<P3>>, String> {
    let r = c.r();
    let g = Grid::over(b, (r / 6.0).clamp(0.05, 0.3), 1e6);
    let d = height_field(m, &g, c, 0.0, cancel, &|f| prog(f * 0.6))?;
    let (nx, ny) = (g.nx, g.ny);
    let mut mask = vec![false; nx * ny];
    let mut up = vec![(0i32, 0i32); nx * ny];
    for j in 2..ny.saturating_sub(2) {
        for i in 2..nx.saturating_sub(2) {
            let k = j * nx + i;
            let h0 = d[k];
            if h0 >= BLOCKED / 2.0 {
                continue;
            }
            let mut best = KINK;
            for (di, dj) in [(1i32, 0i32), (0, 1), (1, 1), (1, -1)] {
                let off = |s: i32| ((j as i32 + s * dj) as usize) * nx + (i as i32 + s * di) as usize;
                let (a, q) = (d[off(-1)], d[off(1)]);
                if a >= BLOCKED / 2.0 || q >= BLOCKED / 2.0 {
                    continue;
                }
                let v = (a + q - 2.0 * h0) / (g.cell * ((di * di + dj * dj) as f64).sqrt());
                if v > best {
                    best = v;
                    mask[k] = true;
                    up[k] = if q >= a { (di, dj) } else { (-di, -dj) };
                }
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    let dirs = up.clone();
    skeleton(&mut mask, nx, ny);
    let chains = trace(&mut mask, nx, ny);
    let eps = tol.max(0.005);
    let mut sc = m.scratch();
    let mut out = Vec::new();
    for ch in chains.iter().filter(|ch| ch.len() >= 3) {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        // jeden Punkt genau in die Kehle schieben: letzte tiefe Stelle vor dem Anstieg
        let pts: Vec<P2> = ch
            .iter()
            .map(|&k| {
                let p = g.xy(k % nx, k / nx);
                let (di, dj) = dirs[k];
                let l = g.cell * ((di * di + dj * dj) as f64).sqrt();
                if l == 0.0 {
                    return p;
                }
                let u = [di as f64 * g.cell / l, dj as f64 * g.cell / l];
                let at = |t: f64, sc: &mut Scratch| m.drop(p[0] + u[0] * t, p[1] + u[1] * t, c, sc);
                const N: usize = 16;
                let ts: Vec<f64> = (0..=N).map(|q| -l + 2.0 * l * q as f64 / N as f64).collect();
                let hs: Vec<f64> = ts.iter().map(|&t| at(t, &mut sc)).collect();
                let low = hs.iter().copied().fold(f64::INFINITY, f64::min) + eps;
                let Some(last) = (0..=N).rev().find(|&q| hs[q] <= low) else { return p };
                let mut t = ts[last];
                if last < N {
                    let (mut lo, mut hi) = (ts[last], ts[last + 1]);
                    for _ in 0..10 {
                        let mid = (lo + hi) / 2.0;
                        if at(mid, &mut sc) <= low {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    t = lo;
                }
                [p[0] + u[0] * t, p[1] + u[1] * t]
            })
            .collect();
        let pts = thin(&pts, g.cell * 0.3);
        let row = along(m, c, &mut sc, &pts, sample, tol);
        if row.len() >= 2 {
            out.push(row);
        }
    }
    prog(1.0);
    Ok(out)
}

/// Bahnstücke einer neuen Schlicht-Art im Rechteck b; true = Stücke am Ende miteinander verbinden (chain)
#[allow(clippy::too_many_arguments)]
pub fn pieces(m: &Model, c: Cutter, dir: &str, b: [f64; 4], s: f64, sample: f64, tol: f64, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<(Vec<Vec<P3>>, bool), String> {
    Ok(match dir {
        "spiral" => (vec![along_par(m, c, &spiral_xy(b, s, sample), sample, tol, cancel, prog)?], false),
        "radial" => (vec![along_par(m, c, &radial_xy(b, s), sample, tol, cancel, prog)?], false),
        "scallop" => (scallop(m, c, b, s, sample, tol, cancel, prog)?, true),
        _ => (pencil(m, c, b, sample, tol, cancel, prog)?, true),
    })
}

/// Stücke ohne Bereich: mit allem erlaubt verbinden, wo das nächste gleich nebenan anfängt
pub fn join_free(pcs: Vec<Vec<P3>>, m: &Model, c: Cutter, b: [f64; 4], s: f64, sample: f64) -> Vec<Vec<P3>> {
    let z = all_zone(expand(b, c.r() + 1.0));
    chain(pcs.into_iter().filter(|p| p.len() > 1).collect(), m, c, &z, s, sample)
}

// =====================================================================
// 2. NEIGUNGSBEREICH
// =====================================================================

/// (von, bis) in Grad, wenn eingestellt; Fehler bei Unsinn
pub fn slope_range(op: &ToolOp) -> Result<Option<(f64, f64)>, String> {
    let lo = if op.slope_min.is_finite() { op.slope_min.clamp(0.0, 90.0) } else { 0.0 };
    let hi = if op.slope_max.is_finite() && op.slope_max > 0.0 { op.slope_max.clamp(0.0, 90.0) } else { 90.0 };
    if lo <= 0.0 && hi >= 90.0 {
        return Ok(None);
    }
    if hi <= lo {
        return Err("invalid slope range".into());
    }
    Ok(Some((lo, hi)))
}

/// Steigung in Grad je Rasterpunkt aus dem Höhenraster des Fräsers (Kugel: = Neigung der berührten Fläche,
/// Wände = Sprung = 90°)
fn slopes(d: &[f64], g: &Grid) -> Vec<f64> {
    let (nx, ny) = (g.nx, g.ny);
    let h = |i: usize, j: usize| -> Option<f64> { (i < nx && j < ny).then(|| d[j * nx + i]).filter(|v| *v < BLOCKED / 2.0) };
    let mut out = vec![0.0; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let Some(h0) = h(i, j) else { continue };
            let diff = |a: Option<f64>, b: Option<f64>| match (a, b) {
                (Some(a), Some(b)) => (a - b) / (2.0 * g.cell),
                (Some(a), None) => (a - h0) / g.cell,
                (None, Some(b)) => (h0 - b) / g.cell,
                _ => 0.0,
            };
            let dx = diff(h(i + 1, j), i.checked_sub(1).and_then(|a| h(a, j)));
            let dy = diff(h(i, j + 1), j.checked_sub(1).and_then(|c| h(i, c)));
            out[j * nx + i] = dx.hypot(dy).atan().to_degrees();
        }
    }
    out
}

/// Bereich, in dem die Fläche unter dem Fräser zwischen lo und hi Grad steil ist
pub fn slope_zone(m: &Model, area: [f64; 4], c: Cutter, lo: f64, hi: f64, cancel: &AtomicBool) -> Result<Zone, String> {
    let g = Grid::over(area, zone_cell(c.r()), 2e6);
    let d = height_field(m, &g, c, 0.0, cancel, &|_| {})?;
    let a = slopes(&d, &g);
    let ok = (0..g.nx * g.ny).map(|k| !g.border(k % g.nx, k / g.nx) && a[k] >= lo - 1e-9 && a[k] <= hi + 1e-9).collect();
    Ok(Zone { g, ok, area })
}

// =====================================================================
// 3. RESTBEARBEITUNG
// =====================================================================

/// So tief kam ein Fräser überall hin (untere Hülle seiner Bahnen), auf eigenem Raster
pub struct Env {
    g: Grid,
    e: Vec<f64>,
}
impl Env {
    /// zwischen den Rasterpunkten bilinear; wo er nie hinkam: unendlich
    pub fn at(&self, x: f64, y: f64) -> f64 {
        let g = &self.g;
        let fx = ((x - g.x0) / g.cell).clamp(0.0, (g.nx - 1) as f64 - 1e-9);
        let fy = ((y - g.y0) / g.cell).clamp(0.0, (g.ny - 1) as f64 - 1e-9);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (u, v) = (fx - i as f64, fy - j as f64);
        let f = |a: usize, b: usize| self.e[(j + b) * g.nx + i + a];
        let q = [f(0, 0), f(1, 0), f(1, 1), f(0, 1)];
        if q.iter().any(|v| !v.is_finite()) {
            return f64::INFINITY;
        }
        q[0] * (1.0 - u) * (1.0 - v) + q[1] * u * (1.0 - v) + q[2] * u * v + q[3] * (1.0 - u) * v
    }
}

/// Hülle des Fräsers `prev` über dem Rechteck: Spitze per Drop-Cutter (um `add` dicker und höher, wie beim Schruppen
/// mit Aufmaß), darüber seine Schneide
pub fn envelope(m: &Model, area: [f64; 4], prev: Cutter, add: f64, cancel: &AtomicBool) -> Result<Env, String> {
    let rr = prev.r();
    let g = Grid::over(expand(area, rr), (rr / 6.0).clamp(0.05, 1.0), 1e6);
    let tips = height_field(m, &g, prev.grown(add), add, cancel, &|_| {})?;
    let n = (rr / g.cell).ceil() as i64;
    let mut st: Vec<(i64, i64, f64)> = Vec::new();
    for dj in -n..=n {
        for di in -n..=n {
            let rho = ((di * di + dj * dj) as f64).sqrt() * g.cell;
            if rho <= rr + 1e-9 {
                st.push((di, dj, prof(prev, rho)));
            }
        }
    }
    let (nx, ny) = (g.nx as i64, g.ny as i64);
    let mut e = vec![f64::INFINITY; g.nx * g.ny];
    e.par_chunks_mut(g.nx).enumerate().for_each(|(j, row)| {
        for (i, v) in row.iter_mut().enumerate() {
            let mut best = f64::INFINITY;
            for &(di, dj, h) in &st {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a < 0 || b < 0 || a >= nx || b >= ny {
                    continue;
                }
                let t = tips[(b * nx + a) as usize];
                if t < BLOCKED / 2.0 {
                    best = best.min(t + h);
                }
            }
            *v = best;
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    Ok(Env { g, e })
}

/// RESTSCHLICHTEN: nur wo nach dem Fräser `prev` mehr als `lim` mehr Material steht, als dieser Fräser (c) übrig lässt
pub fn rest_zone(m: &Model, area: [f64; 4], c: Cutter, prev: Cutter, lim: f64, cancel: &AtomicBool) -> Result<Zone, String> {
    let env = envelope(m, area, prev, 0.0, cancel)?;
    let own = envelope(m, area, c, 0.0, cancel)?;
    let r = c.r();
    let g = Grid::over(area, zone_cell(r), 2e6);
    let rest: Vec<bool> = (0..g.nx * g.ny)
        .map(|k| {
            let (i, j) = (k % g.nx, k / g.nx);
            if g.border(i, j) {
                return false;
            }
            let [x, y] = g.xy(i, j);
            env.at(x, y) > own.at(x, y) + lim
        })
        .collect();
    let mut ok = dilate(&rest, &g, r + g.cell);
    for j in 0..g.ny {
        for i in 0..g.nx {
            if g.border(i, j) {
                ok[j * g.nx + i] = false;
            }
        }
    }
    Ok(Zone { g, ok, area })
}

/// RESTSCHRUPPEN: in Schicht z nur dort, wo über z noch Material steht (Hülle des größeren Fräsers), das dieser Fräser
/// (Hülle `own`) wegnehmen kann – samt Fräserradius
pub fn rest_layer(env: &Env, own: &Env, g: &Grid, z: f64, r: f64) -> Vec<bool> {
    const LIM: f64 = 0.05;
    let rest: Vec<bool> = (0..g.nx * g.ny)
        .map(|k| {
            let [x, y] = g.xy(k % g.nx, k / g.nx);
            !g.border(k % g.nx, k / g.nx) && env.at(x, y) > z.max(own.at(x, y)) + LIM
        })
        .collect();
    dilate(&rest, g, r + g.cell)
}

// =====================================================================
// 4. ADAPTIVES SCHRUPPEN
// =====================================================================

/// Anteile vom Fräser-Ø: Ringabstand, Schleifenradius, Punktabstand, höchste Umschlingung (wie pocket.rs „Adaptiv“)
const A_RING: f64 = 0.3;
const A_LOOP: f64 = 0.3;
const A_PITCH: f64 = 0.08;
const A_EMAX: f64 = 0.25;
const A_LOOP_PTS: usize = 16;

pub fn adaptive_ring_step(r: f64) -> f64 {
    (A_RING * 2.0 * r).max(0.02)
}

struct Mat<'a> {
    g: &'a Grid,
    m: Vec<bool>,
}
impl Mat<'_> {
    fn idx(&self, x: f64, y: f64) -> Option<usize> {
        let (i, j) = (((x - self.g.x0) / self.g.cell).round(), ((y - self.g.y0) / self.g.cell).round());
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.g.nx && (j as usize) < self.g.ny).then(|| j as usize * self.g.nx + i as usize)
    }
    fn is(&self, x: f64, y: f64) -> bool {
        self.idx(x, y).is_some_and(|k| self.m[k])
    }
    /// Fräser an (x, y): dort ist das Material weg
    fn stamp(&mut self, x: f64, y: f64, rad: f64) {
        let g = self.g;
        let n = (rad / g.cell).ceil() as i64 + 1;
        let (ci, cj) = (((x - g.x0) / g.cell).round() as i64, ((y - g.y0) / g.cell).round() as i64);
        for j in (cj - n).max(0)..=(cj + n).min(g.ny as i64 - 1) {
            for i in (ci - n).max(0)..=(ci + n).min(g.nx as i64 - 1) {
                let [px, py] = g.xy(i as usize, j as usize);
                if (px - x).hypot(py - y) <= rad {
                    self.m[j as usize * g.nx + i as usize] = false;
                }
            }
        }
    }
}

/// Punkte im Abstand h entlang des Linienzugs
fn resample(p: &[P2], h: f64) -> Vec<P2> {
    let mut out = vec![p[0]];
    for w in p.windows(2) {
        let n = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / h).ceil().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            out.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
        }
    }
    out
}

/// Eine Schicht adaptiv: Ringe von innen nach außen; wo der Fräser mehr als ein Viertel seines Umfangs im Material hätte,
/// fährt er kleine Schleifen (nie weiter als bis zum Rand der erlaubten Fläche). `material`: was in dieser Schicht noch
/// wegmuss; `inside`: wo die Fräsermitte hin darf
pub fn adaptive_layer(g: &Grid, inside: &[bool], material: Vec<bool>, mut rings: Vec<Vec<P2>>, r: f64) -> Vec<Vec<P2>> {
    let dia = 2.0 * r;
    let a = A_LOOP * dia;
    let h = (A_PITCH * dia).max(0.01);
    let clear: Vec<f64> = distance_field(inside, g.nx, g.ny).iter().map(|v| v * g.cell).collect();
    let clearance = |p: P2| -> f64 {
        let (i, j) = (((p[0] - g.x0) / g.cell).round(), ((p[1] - g.y0) / g.cell).round());
        if i < 0.0 || j < 0.0 || i as usize >= g.nx || j as usize >= g.ny {
            return 0.0;
        }
        (clear[j as usize * g.nx + i as usize] - 1.5 * g.cell).max(0.0)
    };
    let mut mat = Mat { g, m: material };
    const N: usize = 48;
    let rm = r + g.cell;
    let ring: Vec<P2> = (0..N).map(|k| [(TAU * k as f64 / N as f64).cos() * rm, (TAU * k as f64 / N as f64).sin() * rm]).collect();
    let engage = |mat: &Mat, q: P2, dir: Option<P2>| -> f64 {
        let n = ring.iter().filter(|o| dir.is_none_or(|d| o[0] * d[0] + o[1] * d[1] >= 0.0) && mat.is(q[0] + o[0], q[1] + o[1])).count();
        n as f64 / if dir.is_some() { N as f64 / 2.0 } else { N as f64 }
    };
    let dir_at = |sq: &[P2], k: usize| -> P2 {
        let (p, q) = (sq[k.saturating_sub(1)], sq[k.max(1)]);
        [q[0] - p[0], q[1] - p[1]]
    };
    rings.reverse();
    let mut out = Vec::new();
    for lp in rings {
        if lp.len() < 2 {
            continue;
        }
        let mut closed = lp.clone();
        closed.push(lp[0]);
        let sq = resample(&closed, h);
        let mut pts = vec![sq[0]];
        // Einstieg (Rampe im G-Code entlang des ersten Stücks)
        mat.stamp(sq[0][0], sq[0][1], r);
        // Seite mit weniger Material: dort beginnt jede Schleife
        let side_angle = |mat: &Mat, k: usize, rho: f64| -> f64 {
            let (p, q, o) = (sq[k], sq[(sq.len() - 1).min(k + 1)], sq[k.saturating_sub(1)]);
            let (mut tx, mut ty) = (q[0] - o[0], q[1] - o[1]);
            let tl = tx.hypot(ty);
            let tl = if tl > 0.0 { tl } else { 1.0 };
            tx /= tl;
            ty /= tl;
            let reach = rho + r;
            let count = |sx: f64, sy: f64| [0.4, 0.7, 1.0].iter().filter(|&&f| mat.is(p[0] + sx * reach * f, p[1] + sy * reach * f)).count();
            if count(-ty, tx) <= count(ty, -tx) {
                tx.atan2(-ty)
            } else {
                (-tx).atan2(ty)
            }
        };
        let mut i = 1;
        while i < sq.len() {
            if engage(&mat, sq[i], Some(dir_at(&sq, i))) <= A_EMAX {
                pts.push(sq[i]);
                mat.stamp(sq[i][0], sq[i][1], r);
                i += 1;
                continue;
            }
            let mut k = i - 1;
            let mut rho = a.min(clearance(sq[k]));
            if rho < 0.15 * r {
                // zu eng für Schleifen: gerade weiter
                pts.push(sq[i]);
                mat.stamp(sq[i][0], sq[i][1], r);
                i += 1;
                continue;
            }
            let mut phi = side_angle(&mat, k, rho);
            pts.push([sq[k][0] + rho * phi.cos(), sq[k][1] + rho * phi.sin()]);
            while k < sq.len() - 1 {
                let rho2 = a.min(clearance(sq[k + 1]));
                if rho2 < 0.15 * r {
                    break;
                }
                let phi2 = side_angle(&mat, k + 1, rho2);
                let mut dphi = phi2 - phi;
                while dphi > std::f64::consts::PI {
                    dphi -= TAU;
                }
                while dphi <= -std::f64::consts::PI {
                    dphi += TAU;
                }
                for q in 1..=A_LOOP_PTS {
                    let u = q as f64 / A_LOOP_PTS as f64;
                    let (cx, cy) = (sq[k][0] + (sq[k + 1][0] - sq[k][0]) * u, sq[k][1] + (sq[k + 1][1] - sq[k][1]) * u);
                    let rr = rho + (rho2 - rho) * u;
                    let an = phi + (TAU + dphi) * u;
                    let p = [cx + rr * an.cos(), cy + rr * an.sin()];
                    pts.push(p);
                    mat.stamp(p[0], p[1], r);
                }
                k += 1;
                rho = rho2;
                phi = phi2;
                let ahead = ((rho + r * 0.5) / h).ceil() as usize;
                let look = (sq.len() - 1).min(k + ahead);
                if engage(&mat, sq[look], Some(dir_at(&sq, look))) <= A_EMAX {
                    break;
                }
            }
            if k == i - 1 {
                k = i;
            }
            pts.push(sq[k]);
            mat.stamp(sq[k][0], sq[k][1], r);
            i = k + 1;
        }
        let pts = thin(&pts, (g.cell * 0.2).min(0.01));
        if pts.len() >= 2 {
            out.push(pts);
        }
    }
    out
}

/// Offene Bahnen einer Schicht der Reihe nach (immer die nächste); im Material bleiben, wo die gerade Verbindung frei
/// ist, sonst neue Bahn (= hochfahren). Wie `link`, nur ohne die Bahn zu schließen.
pub fn link_open(paths: Vec<Vec<P2>>, d: &[f64], g: &Grid, z: f64, top: f64, layer: u32) -> Vec<Path> {
    let free = |x: f64, y: f64| -> bool {
        let i = ((x - g.x0) / g.cell).floor();
        let j = ((y - g.y0) / g.cell).floor();
        if i < 0.0 || j < 0.0 || i as usize + 1 >= g.nx || j as usize + 1 >= g.ny {
            return false;
        }
        let (i, j) = (i as usize, j as usize);
        [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|&(a, b)| d[(j + b) * g.nx + i + a] <= z + 1e-9)
    };
    let safe = |p: P2, q: P2| -> bool {
        let l = (q[0] - p[0]).hypot(q[1] - p[1]);
        let n = (l / (g.cell * 0.5)).ceil().max(1.0) as usize;
        (1..n).all(|k| {
            let t = k as f64 / n as f64;
            free(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)
        })
    };
    let mut used = vec![false; paths.len()];
    let mut out = Vec::new();
    let mut path: Vec<P3> = Vec::new();
    let mut cur: Option<P2> = None;
    for _ in 0..paths.len() {
        let mut bi = usize::MAX;
        let mut bd = f64::INFINITY;
        for (i, p) in paths.iter().enumerate() {
            if used[i] {
                continue;
            }
            let dd = cur.map_or(0.0, |c| (p[0][0] - c[0]).powi(2) + (p[0][1] - c[1]).powi(2));
            if dd < bd {
                bd = dd;
                bi = i;
            }
            if cur.is_none() {
                break;
            }
        }
        if bi == usize::MAX {
            break;
        }
        used[bi] = true;
        let p = &paths[bi];
        if !matches!(cur, Some(c) if safe(c, p[0])) && !path.is_empty() {
            out.push(Path { kind: 0, layer, top, pts: std::mem::take(&mut path) });
        }
        path.extend(p.iter().map(|q| [q[0], q[1], z]));
        cur = p.last().copied();
    }
    if !path.is_empty() {
        out.push(Path { kind: 0, layer, top, pts: path });
    }
    out
}

// =====================================================================
// 5. GRAVIEREN AUF DER MODELLFLÄCHE
// =====================================================================

/// Linien auf der Modellfläche, Tiefe ab der Fläche unter dem Fräser. Nur wo Modell ist (daneben wäre der Boden).
/// Art 2; top = Fläche (dort steht nach dem Schlichten das Material)
pub fn engrave(m: &Model, e: &Engrave, cancel: &AtomicBool) -> Result<Vec<Path>, String> {
    if !e.tool.ok() || !(e.depth.is_finite() && e.depth > 0.0) {
        return Err("invalid engrave settings".into());
    }
    let c = e.tool.cutter();
    let tol = if e.tolerance > 0.0 { e.tolerance.clamp(0.001, 1.0) } else { 0.01 };
    let step = if e.step_down.is_finite() && e.step_down > 0.0 { e.step_down } else { e.depth };
    let mut passes = Vec::new();
    let mut dk = step;
    while dk < e.depth - 1e-9 && passes.len() < 1000 {
        passes.push(dk);
        dk += step;
    }
    passes.push(e.depth);
    let sample = 0.2;
    let mut sc = m.scratch();
    let mut out = Vec::new();
    for (n, xy) in e.paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let xy: Vec<P2> = xy.iter().copied().filter(|p| p[0].is_finite() && p[1].is_finite()).collect();
        if xy.len() < 2 {
            continue;
        }
        let row = along(m, c, &mut sc, &xy, sample, tol);
        // nur auf dem Modell (die Stelle selbst, nicht nur der Rand des Fräsers)
        let mut runs: Vec<Vec<P3>> = vec![vec![]];
        for p in row {
            if m.drop(p[0], p[1], Cutter::Flat(1e-3), &mut sc) > m.floor + 1e-6 {
                runs.last_mut().unwrap().push(p);
            } else if !runs.last().unwrap().is_empty() {
                runs.push(vec![]);
            }
        }
        for run in runs.into_iter().filter(|r| r.len() >= 2) {
            for (k, &d) in passes.iter().enumerate() {
                let pts: Vec<P3> = run.iter().map(|p| [p[0], p[1], (p[2] - d).max(m.floor)]).collect();
                out.push(Path { kind: 2, layer: (k * 100_000 + n) as u32, top: run[0][2], pts: thin(&pts, tol) });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(z: f64, s: f64) -> Vec<Tri> {
        vec![[[-s, -s, z], [s, -s, z], [s, s, z]], [[-s, -s, z], [s, s, z], [-s, s, z]]]
    }
    fn quad(a: P3, b: P3, c: P3, d: P3) -> Vec<Tri> {
        vec![[a, b, c], [a, c, d]]
    }
    /// Halbkugel (Radius rs, Mitte im Ursprung)
    fn hemisphere(rs: f64, nu: usize, nv: usize) -> Vec<Tri> {
        let p = |i: usize, j: usize| {
            let th = TAU * i as f64 / nu as f64;
            let ph = std::f64::consts::FRAC_PI_2 * j as f64 / nv as f64;
            [rs * ph.cos() * th.cos(), rs * ph.cos() * th.sin(), rs * ph.sin()]
        };
        let mut t = Vec::new();
        for i in 0..nu {
            for j in 0..nv {
                t.push([p(i, j), p(i + 1, j), p(i + 1, j + 1)]);
                t.push([p(i, j), p(i + 1, j + 1), p(i, j + 1)]);
            }
        }
        t
    }
    /// Tasche 20 × 20, 6 tief, in einer Platte 40 × 40 (Oberkante 0, Taschenboden −6, Plattenboden −10)
    fn pocket_model() -> Vec<Tri> {
        let mut t = Vec::new();
        let (o, i, f) = (0.0, -6.0, -10.0);
        // Oberfläche ringsum (4 Streifen)
        t.extend(quad([0., 0., o], [40., 0., o], [40., 10., o], [0., 10., o]));
        t.extend(quad([0., 30., o], [40., 30., o], [40., 40., o], [0., 40., o]));
        t.extend(quad([0., 10., o], [10., 10., o], [10., 30., o], [0., 30., o]));
        t.extend(quad([30., 10., o], [40., 10., o], [40., 30., o], [30., 30., o]));
        // Boden und Wände der Tasche
        t.extend(quad([10., 10., i], [30., 10., i], [30., 30., i], [10., 30., i]));
        t.extend(quad([10., 10., i], [30., 10., i], [30., 10., o], [10., 10., o]));
        t.extend(quad([10., 30., i], [30., 30., i], [30., 30., o], [10., 30., o]));
        t.extend(quad([10., 10., i], [10., 30., i], [10., 30., o], [10., 10., o]));
        t.extend(quad([30., 10., i], [30., 30., i], [30., 30., o], [30., 10., o]));
        t.extend(quad([0., 0., f], [40., 0., f], [40., 40., f], [0., 40., f]));
        t
    }
    fn place_at(x0: f64, y0: f64, w: f64, h: f64, z: f64) -> Place {
        Place { x0, y0, size_x: w, size_y: h, height: z }
    }
    fn job(rough: Option<ToolOp>, finish: Option<ToolOp>, p: Place) -> Job {
        Job { place: p, margin: false, rough, finish, stock_top: 0.0, floor: None, bounds: None, faces: vec![], faces_more: 0.0, engrave: None, cutout: None }
    }
    fn ball(d: f64, s: f64, dir: &str) -> ToolOp {
        ToolOp { ball: true, diameter: d, step_over: s, dir: dir.into(), tolerance: 0.01, ..Default::default() }
    }
    fn endmill(d: f64, down: f64, s: f64, a: f64) -> ToolOp {
        ToolOp { diameter: d, step_down: down, step_over: s, allowance: a, ..Default::default() }
    }
    fn run(tris: &[Tri], j: &Job) -> Vec<Path> {
        compute(tris, j, &AtomicBool::new(false), &|_, _| {}).unwrap()
    }
    /// kein Punkt und keine Zwischenstelle unter der Drop-Cutter-Höhe (Schruppen mit Aufmaß)
    fn no_gouge(tris: &[Tri], j: &Job, paths: &[Path]) {
        let m = Model::new(place(tris, &j.place), -j.place.height);
        let mut sc = m.scratch();
        for p in paths.iter().filter(|p| p.kind < 2) {
            let (c, a) = if p.kind == 0 {
                let o = j.rough.as_ref().unwrap();
                (o.cutter().grown(o.allowance), o.allowance)
            } else {
                (j.finish.as_ref().unwrap().cutter(), 0.0)
            };
            let c = c.grown(-0.005);
            for w in p.pts.windows(2) {
                for k in 0..=4 {
                    let t = k as f64 / 4.0;
                    let q = [0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                    let h = m.drop(q[0], q[1], c, &mut sc) + a;
                    assert!(q[2] >= h - 0.06, "{q:?} unter {h} (Art {})", p.kind);
                }
            }
        }
    }

    #[test]
    fn spiral_and_radial_cover_the_area_on_the_surface() {
        let tris = hemisphere(15.0, 96, 32);
        let p = place_at(0.0, 0.0, 30.0, 30.0, 15.0);
        for dir in ["spiral", "radial"] {
            let j = job(None, Some(ToolOp { step_down: 0.0, ..ball(3.0, 1.0, dir) }), p.clone());
            let paths = run(&tris, &j);
            assert_eq!(paths.len(), 1, "{dir}: eine durchgehende Bahn");
            no_gouge(&tris, &j, &paths);
            // im Rechteck, und jede Stelle des Rechtecks hat eine Bahn in der Nähe (höchstens Bahnabstand)
            let pts = &paths[0].pts;
            assert!(pts.iter().all(|q| q[0] >= -1e-6 && q[0] <= 30.0 + 1e-6 && q[1] >= -1e-6 && q[1] <= 30.0 + 1e-6), "{dir}");
            for gx in 0..=15 {
                for gy in 0..=15 {
                    let (x, y) = (gx as f64 * 2.0, gy as f64 * 2.0);
                    let near = pts.windows(2).map(|w| seg_dist2(&[x, y], &w[0][..2], &w[1][..2]).sqrt()).fold(f64::INFINITY, f64::min);
                    assert!(near <= 0.75 + 1e-6, "{dir}: Lücke bei {x} {y}: {near}");
                }
            }
        }
        // Spirale ist gekürzt: kein Punkt außerhalb, Rand entlang statt hinaus
        let s = spiral_xy([0.0, 0.0, 10.0, 4.0], 0.5, 0.1);
        assert!(s.iter().all(|p| in_rect(*p, [0.0, 0.0, 10.0, 4.0])));
        assert!(s.iter().any(|p| (p[0] - 10.0).abs() < 1e-9 && (p[1] - 4.0).abs() < 1e-9), "Ecke rechts oben fehlt");
    }

    #[test]
    fn scallop_rings_get_denser_on_slopes() {
        // Rampe: 0…10 eben, 10…20 steigt um 10 mm (45°), 20…30 eben – 60 lang (die Ringe kommen hier vom linken Rand)
        let mut tris = Vec::new();
        let strip = |x0: f64, z0: f64, x1: f64, z1: f64| quad([x0, 0.0, z0], [x1, 0.0, z1], [x1, 60.0, z1], [x0, 60.0, z0]);
        tris.extend(strip(0.0, -10.0, 10.0, -10.0));
        tris.extend(strip(10.0, -10.0, 20.0, 0.0));
        tris.extend(strip(20.0, 0.0, 30.0, 0.0));
        let p = place_at(0.0, 0.0, 30.0, 60.0, 10.0);
        let j = job(None, Some(ball(2.0, 1.0, "scallop")), p);
        let paths = run(&tris, &j);
        assert!(!paths.is_empty());
        no_gouge(&tris, &j, &paths);
        // Linie y = 30: Bahnkreuzungen im Hang (x 11…18) dichter als in der Ebene (x 1…8), etwa √2-mal
        let mut xs: Vec<f64> = Vec::new();
        for p in &paths {
            for w in p.pts.windows(2) {
                if (w[0][1] - 30.0) * (w[1][1] - 30.0) <= 0.0 && (w[1][1] - w[0][1]).abs() > 1e-9 {
                    let t = (30.0 - w[0][1]) / (w[1][1] - w[0][1]);
                    xs.push(w[0][0] + (w[1][0] - w[0][0]) * t);
                }
            }
        }
        let flat = xs.iter().filter(|x| **x > 1.0 && **x < 8.0).count();
        let slope = xs.iter().filter(|x| **x > 11.0 && **x < 18.0).count();
        assert!(slope as f64 >= flat as f64 * 1.25, "Hang {slope}, eben {flat}");
    }

    #[test]
    fn pencil_runs_in_the_pocket_corners() {
        let tris = pocket_model();
        let p = place_at(0.0, 0.0, 40.0, 40.0, 10.0);
        let j = job(None, Some(ball(4.0, 1.0, "pencil")), p);
        let paths = run(&tris, &j);
        assert!(!paths.is_empty());
        no_gouge(&tris, &j, &paths);
        // Bahn liegt in der Kehle unten an der Wand: Mitte r = 2 vor der Wand, Spitze auf dem Taschenboden.
        // In den senkrechten Ecken steigt sie schräg zum Rand hinauf (dort berührt die Kugel beide Wände)
        let mut n = 0;
        for p in &paths {
            for w in p.pts.windows(2) {
                let k = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 0.5).ceil().max(1.0) as usize;
                for i in 0..k {
                let t = i as f64 / k as f64;
                let q = [0, 1, 2].map(|a| w[0][a] + (w[1][a] - w[0][a]) * t);
                let (dx, dy) = ((q[0] - 10.0).abs().min((q[0] - 30.0).abs()), (q[1] - 10.0).abs().min((q[1] - 30.0).abs()));
                let wall = dx.min(dy);
                if dx < 2.8 && dy < 2.8 {
                    continue;
                }
                assert!((wall - 2.0).abs() < 0.3 && (q[2] + 6.0).abs() < 0.3, "{q:?}");
                n += 1;
                }
            }
        }
        assert!(n > 20, "{n}");
        // ebene Fläche ohne Ecken: kein Bleistift
        let flat = job(None, Some(ball(4.0, 1.0, "pencil")), place_at(0.0, 0.0, 40.0, 40.0, 1.0));
        assert!(run(&plane(0.0, 20.0), &flat).is_empty());
    }

    #[test]
    fn slope_range_keeps_only_the_steep_part() {
        let tris = hemisphere(15.0, 96, 32);
        let p = place_at(0.0, 0.0, 30.0, 30.0, 15.0);
        let all = run(&tris, &job(None, Some(ball(2.0, 0.5, "x")), p.clone()));
        let j = job(None, Some(ToolOp { slope_min: 40.0, ..ball(2.0, 0.5, "x") }), p.clone());
        let steep = run(&tris, &j);
        assert!(!steep.is_empty());
        no_gouge(&tris, &j, &steep);
        let len = |ps: &[Path]| ps.iter().map(|p| p.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>()).sum::<f64>();
        assert!(len(&steep) < len(&all) * 0.8);
        // auf der Kuppe (Neigung unter 40°: Abstand von der Mitte < 15 · sin 40° ≈ 9,6) keine Bahn
        for p in &steep {
            for q in &p.pts {
                assert!((q[0] - 15.0).hypot(q[1] - 15.0) > 8.0, "{q:?}");
            }
        }
        // von > bis: Fehler
        let bad = job(None, Some(ToolOp { slope_min: 50.0, slope_max: 20.0, ..ball(2.0, 0.5, "x") }), p);
        assert!(compute(&tris, &bad, &AtomicBool::new(false), &|_, _| {}).is_err());
    }

    #[test]
    fn rest_finishing_only_in_the_corners() {
        let tris = pocket_model();
        let p = place_at(0.0, 0.0, 40.0, 40.0, 10.0);
        let mut f = ball(2.0, 0.5, "x");
        f.rest = Some(Shape { ball: true, diameter: 8.0, ..Default::default() });
        let j = job(None, Some(f), p.clone());
        let paths = run(&tris, &j);
        assert!(!paths.is_empty());
        no_gouge(&tris, &j, &paths);
        // nur an den Wänden der Tasche (dort passte die 8er-Kugel nicht hin), nicht mitten im Boden oder oben
        for p in &paths {
            for q in &p.pts {
                let wall = (q[0] - 10.0).abs().min((q[0] - 30.0).abs()).min((q[1] - 10.0).abs()).min((q[1] - 30.0).abs());
                assert!(wall < 6.5, "{q:?}");
            }
        }
        // gleich großer Fräser vorher: nichts übrig
        let mut f = ball(2.0, 0.5, "x");
        f.rest = Some(Shape { ball: true, diameter: 2.0, ..Default::default() });
        assert!(run(&tris, &job(None, Some(f), p)).is_empty());
    }

    #[test]
    fn rest_roughing_only_where_the_big_tool_did_not_fit() {
        let tris = pocket_model();
        let p = place_at(0.0, 0.0, 40.0, 40.0, 10.0);
        let mut r = endmill(4.0, 2.0, 1.5, 0.3);
        r.rest = Some(Shape { diameter: 16.0, ..Default::default() });
        let j = job(Some(r), None, p.clone());
        let paths = run(&tris, &j);
        assert!(!paths.is_empty());
        no_gouge(&tris, &j, &paths);
        // nur in der Tasche an den Wänden und in den Ecken (der 16er fasst in der 20er-Tasche nur die Mitte nicht ganz)
        for p in &paths {
            for q in &p.pts {
                assert!(q[0] > 10.0 && q[0] < 30.0 && q[1] > 10.0 && q[1] < 30.0, "{q:?}");
            }
        }
        let plain = run(&tris, &job(Some(endmill(4.0, 2.0, 1.5, 0.3)), None, p.clone()));
        let len = |ps: &[Path]| ps.iter().map(|p| p.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>()).sum::<f64>();
        assert!(len(&paths) < len(&plain) * 0.75, "{} {}", len(&paths), len(&plain));
        // die Mitte der Tasche hat der große Fräser geräumt
        assert!(paths.iter().flat_map(|p| &p.pts).all(|q| (q[0] - 20.0).hypot(q[1] - 20.0) > 3.0));
        // gleich großer Fräser vorher: nichts übrig
        let mut same = endmill(4.0, 2.0, 1.5, 0.3);
        same.rest = Some(Shape { diameter: 4.0, ..Default::default() });
        assert!(run(&tris, &job(Some(same), None, p)).is_empty());
    }

    #[test]
    fn adaptive_roughing_never_gouges_and_clears_the_pocket() {
        let tris = pocket_model();
        let p = place_at(0.0, 0.0, 40.0, 40.0, 10.0);
        let mut r = endmill(4.0, 2.85, 1.5, 0.3);
        r.adaptive = true;
        let j = job(Some(r), None, p);
        let paths = run(&tris, &j);
        assert!(!paths.is_empty());
        no_gouge(&tris, &j, &paths);
        // tiefste Schicht: Boden + Aufmaß, alles in der Tasche; die Bahnen räumen die Tasche (Fräser Ø 4) ganz aus
        let bottom: Vec<&Path> = paths.iter().filter(|p| (p.pts[0][2] + 5.7).abs() < 1e-6).collect();
        assert!(!bottom.is_empty());
        for gx in 0..=6 {
            for gy in 0..=6 {
                let (x, y) = (12.3 + gx as f64 * 2.55, 12.3 + gy as f64 * 2.55);
                let near = bottom.iter().flat_map(|p| p.pts.windows(2)).map(|w| seg_dist2(&[x, y], &w[0][..2], &w[1][..2]).sqrt()).fold(f64::INFINITY, f64::min);
                assert!(near < 2.0, "{x} {y}: {near}");
            }
        }
    }

    #[test]
    fn engraving_follows_the_surface_at_depth() {
        let tris = hemisphere(15.0, 128, 48);
        let p = place_at(0.0, 0.0, 30.0, 30.0, 15.0);
        let mut j = job(None, Some(ball(2.0, 0.5, "x")), p);
        j.engrave = Some(Engrave {
            tool: Shape { diameter: 3.0, taper_angle: 60.0, tip_dia: 0.2, ..Default::default() },
            depth: 0.6,
            step_down: 0.25,
            tolerance: 0.01,
            // Linie quer über die Kuppe und hinaus (außerhalb: nicht gravieren)
            paths: vec![vec![[-5.0, 15.0], [35.0, 15.0]]],
        });
        let paths = run(&tris, &j);
        let eng: Vec<&Path> = paths.iter().filter(|p| p.kind == 2).collect();
        assert_eq!(eng.len(), 3, "0,25 / 0,5 / 0,6");
        let m = Model::new(place(&tris, &j.place), -15.0);
        let mut sc = m.scratch();
        let c = Cutter::taper(0.1, 60.0, 1.5);
        let last = eng.last().unwrap();
        for q in &last.pts {
            let s = m.drop(q[0], q[1], c, &mut sc);
            assert!((q[2] - (s - 0.6).max(-15.0)).abs() < 0.05, "{q:?} {s}");
            assert!(q[0] >= -1e-9 && q[0] <= 30.0 + 1e-9, "nur über dem Modell: {q:?}");
        }
        assert!(eng.iter().all(|p| p.top >= p.pts[0][2]));
        // Gravieren gibt es nur nach vollem Schlichten
        let mut no = j.clone();
        no.finish = None;
        assert!(compute(&tris, &no, &AtomicBool::new(false), &|_, _| {}).is_err());
        let mut part = j.clone();
        part.finish.as_mut().unwrap().curved = true;
        assert!(compute(&tris, &part, &AtomicBool::new(false), &|_, _| {}).is_err());
    }

    #[test]
    fn json_with_the_new_fields() {
        let j: Job = serde_json::from_value(serde_json::json!({
            "place": { "x0": 0, "y0": 0, "sizeX": 10, "sizeY": 10, "height": 5 }, "margin": false,
            "rough": { "ball": false, "diameter": 6, "stepDown": 2, "stepOver": 2, "adaptive": true,
                "rest": { "ball": false, "diameter": 12, "taperAngle": 0, "tipDia": 0 } },
            "finish": { "ball": true, "diameter": 2, "stepDown": 0, "stepOver": 0.3, "dir": "spiral", "slopeMin": 10, "slopeMax": 70 },
            "engrave": { "ball": false, "diameter": 3, "taperAngle": 60, "tipDia": 0.2, "depth": 0.5, "paths": [[[1, 1], [2, 2]]] }
        }))
        .unwrap();
        assert!(j.rough.as_ref().unwrap().adaptive);
        assert_eq!(j.rough.as_ref().unwrap().rest.as_ref().unwrap().diameter, 12.0);
        assert_eq!(slope_range(j.finish.as_ref().unwrap()).unwrap(), Some((10.0, 70.0)));
        assert_eq!(j.engrave.as_ref().unwrap().paths[0][1], [2.0, 2.0]);
        assert_eq!(j.engrave.as_ref().unwrap().tool.taper_angle, 60.0);
    }
}
