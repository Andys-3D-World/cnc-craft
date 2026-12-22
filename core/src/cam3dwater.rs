//! HÖHENLINIEN-SCHLICHTEN (Teil von cam3d.rs): An steilen Wänden fährt der Fräser in gleicher Höhe rundherum und geht
//! nach jeder Runde eine Stufe tiefer. Zeilen (X, Y …) klettern dort nur rauf und runter und lassen Streifen stehen.
//! Flache Stellen bleiben für die Zeilen: `waterline` gibt sie als Bereich zurück.
//!
//! Wie: Höhenraster der Fräserspitze (Drop-Cutter) → Linien gleicher Höhe. Jeder Punkt wird mit dem echten Drop-Cutter
//! nachgerechnet, also berührt der Fräser das Modell genau und schneidet nie hinein.
use super::*;

/// ab dieser Steigung (45°) ist eine Stelle steil; die Linien beginnen etwas früher, damit nichts übrig bleibt
const STEEP: f64 = 1.0;
const STEEP_LINES: f64 = 0.85;

struct Run {
    z: f64,
    closed: bool,
    pts: Vec<P2>,
}

#[allow(clippy::too_many_arguments)]
pub fn waterline(m: &Model, b: [f64; 4], margin: bool, op: &ToolOp, rough: &ToolOp, zone: Option<&Zone>, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<(Vec<Path>, Zone), String> {
    check(op)?;
    let c = op.cutter();
    let r = c.r();
    let s = op.step_over.max(0.05);
    let tol = if op.tolerance > 0.0 { op.tolerance.clamp(0.001, 1.0) } else { 0.01 };
    let cell = (s / 3.0).min(r / 8.0).clamp(0.05, 0.5);
    // außen freifräsen: die Außenwand liegt genau am Rand, darum das Raster etwas größer
    let area = if margin { expand(b, r + 2.5 * cell) } else { b };
    let g = Grid::over(area, cell, 2e6);
    let cell = g.cell;
    let d = height_field(m, &g, c, 0.0, cancel, &|f| prog(f * 0.4))?;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &h in d.iter().filter(|h| **h < BLOCKED / 2.0) {
        lo = lo.min(h);
        hi = hi.max(h);
    }
    let flat = flat_zone(&g, &d, area, zone);
    if !(hi - lo > 1e-3) {
        return Ok((vec![], flat));
    }
    let zs = heights(m, hi, lo, s);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let levels: Vec<Option<Vec<Run>>> = zs
        .par_iter()
        .map_init(
            || m.scratch(),
            |sc, &z| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let out = level(m, &g, &d, c, z, tol, zone, sc);
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                prog(0.4 + 0.5 * n as f64 / zs.len() as f64);
                Some(out)
            },
        )
        .collect();
    let mut list: Vec<Vec<Run>> = Vec::with_capacity(levels.len());
    for l in levels {
        list.push(l.ok_or(CANCELLED)?);
    }
    Ok((connect(m, c, list, rough, s, cell, cancel)?, flat))
}

/// Höhen der Linien von oben nach unten: alle `s` mm, dazu genau die Höhen der ebenen Flächen (sonst bliebe an der Wand
/// darüber ein Streifen stehen)
fn heights(m: &Model, hi: f64, lo: f64, s: f64) -> Vec<f64> {
    let mut size: HashMap<i64, f64> = HashMap::new();
    for f in m.facets.iter().filter(|f| f.n[2] >= FLAT_NZ) {
        let (u, v) = (sub(f.p[1], f.p[0]), sub(f.p[2], f.p[0]));
        *size.entry((f.p[0][2] * 1000.0).round() as i64).or_insert(0.0) += (u[0] * v[1] - u[1] * v[0]).abs() / 2.0;
    }
    let mut flats: Vec<(f64, f64)> = size.into_iter().map(|(k, a)| (k as f64 / 1000.0, a)).filter(|x| x.0 > lo + 1e-3 && x.0 < hi - 1e-3).collect();
    flats.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0)));
    flats.truncate(MAX_FLATS);
    let mut zs: Vec<f64> = layers(hi, s, lo).into_iter().filter(|z| *z <= lo + 1e-9 || !flats.iter().any(|f| (f.0 - z).abs() < 0.15 * s)).collect();
    zs.extend(flats.iter().map(|f| f.0));
    zs.sort_by(|a, b| b.total_cmp(a));
    zs
}

/// Stellen, die flacher als 45° sind (für die Zeilen)
fn flat_zone(g: &Grid, d: &[f64], area: [f64; 4], zone: Option<&Zone>) -> Zone {
    let mut ok = vec![false; g.nx * g.ny];
    for j in 1..g.ny - 1 {
        for i in 1..g.nx - 1 {
            let k = j * g.nx + i;
            let diff = |a: usize, b: usize, c: usize| {
                let (x, y, z) = (d[a], d[b], d[c]);
                // am Rand nur die Seite nehmen, die es gibt
                let lh = if x < BLOCKED / 2.0 { (y - x).abs() } else { 0.0 };
                let rh = if z < BLOCKED / 2.0 { (z - y).abs() } else { 0.0 };
                lh.max(rh) / g.cell
            };
            let (x, y) = (diff(k - 1, k, k + 1), diff(k - g.nx, k, k + g.nx));
            ok[k] = x.hypot(y) < STEEP;
        }
    }
    let z = Zone { g: Grid { ..*g }, ok, area };
    match zone {
        Some(q) => z.and(q),
        None => z,
    }
}

/// Alle Linien einer Höhe: nur die steilen Stücke, freie Seite rechts (Gleichlauf)
#[allow(clippy::too_many_arguments)]
fn level(m: &Model, g: &Grid, d: &[f64], c: Cutter, z: f64, tol: f64, zone: Option<&Zone>, sc: &mut Scratch) -> Vec<Run> {
    let f0: Vec<f64> = d.iter().map(|&h| z + 1e-6 - h).collect();
    let free = |x: f64, y: f64, sc: &mut Scratch| m.drop(x, y, c, sc) <= z + 1e-6;
    let mut refine = |pa: P2, pb: P2, t: f64| -> f64 {
        let at = |u: f64| [pa[0] + (pb[0] - pa[0]) * u, pa[1] + (pb[1] - pa[1]) * u];
        let a_in = free(pa[0], pa[1], sc);
        if a_in == free(pb[0], pb[1], sc) {
            return t;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            let q = at(mid);
            if free(q[0], q[1], sc) == a_in {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        // immer die freie Seite
        if a_in {
            lo
        } else {
            hi
        }
    };
    let loops = contours(&f0, g, 0.0, &mut refine);
    let (x0, y0) = (g.x0 + g.cell + 1e-6, g.y0 + g.cell + 1e-6);
    let (x1, y1) = (g.x0 + (g.nx - 2) as f64 * g.cell - 1e-6, g.y0 + (g.ny - 2) as f64 * g.cell - 1e-6);
    let mut out = Vec::new();
    for mut lp in loops {
        orient(&mut lp, &f0, g);
        let n = lp.len();
        // Richtung zur freien Seite (rechts)
        let right = |k: usize| -> P2 {
            let (a, b) = (lp[(k + n - 1) % n], lp[(k + 1) % n]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
            [(b[1] - a[1]) / l, -(b[0] - a[0]) / l]
        };
        let mut want: Vec<bool> = (0..n)
            .map(|k| {
                let p = lp[k];
                if p[0] <= x0 || p[0] >= x1 || p[1] <= y0 || p[1] >= y1 || zone.is_some_and(|q| !q.at(p[0], p[1])) {
                    return false;
                }
                let q = right(k);
                let e = g.cell;
                let (up, down) = (sample(d, g, p[0] - q[0] * e, p[1] - q[1] * e), sample(d, g, p[0] + q[0] * e, p[1] + q[1] * e));
                // neben der Sperre am Rand: kein Modell, keine Wand
                up < BLOCKED / 2.0 && down < BLOCKED / 2.0 && (up - down) / (2.0 * e) >= STEEP_LINES || (up < 1e3 && down < 1e3 && up - down > g.cell * 2.0)
            })
            .collect();
        // kurze Lücken schließen (Rasterrauschen an der Grenze)
        let gap = 4;
        for k in 0..n {
            if want[k] && !want[(k + 1) % n] {
                if let Some(q) = (2..=gap + 1).find(|q| want[(k + q) % n]) {
                    for t in 1..q {
                        let p = lp[(k + t) % n];
                        want[(k + t) % n] = p[0] > x0 && p[0] < x1 && p[1] > y0 && p[1] < y1 && zone.is_none_or(|z| z.at(p[0], p[1]));
                    }
                }
            }
        }
        // zwischen zwei Punkten genau nachrechnen: wo die Gerade ins Modell ginge, einen Punkt dazwischen weiter außen
        let mut between = |a: P2, b: P2| -> Option<P2> {
            let (x, y) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
            if free(x, y, sc) {
                return None;
            }
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l < 1e-9 {
                return None;
            }
            let q = [(b[1] - a[1]) / l, -(b[0] - a[0]) / l];
            let at = |t: f64| [x + q[0] * t, y + q[1] * t];
            let (mut lo, mut hi) = (0.0, g.cell);
            let e = at(hi);
            if !free(e[0], e[1], sc) {
                return None;
            }
            for _ in 0..10 {
                let mid = (lo + hi) / 2.0;
                let p = at(mid);
                if free(p[0], p[1], sc) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            (hi > tol * 0.25).then(|| at(hi))
        };
        let mut push = |idx: &[usize], closed: bool| {
            let mut pts: Vec<P2> = Vec::with_capacity(idx.len() + 1);
            for (q, &k) in idx.iter().enumerate() {
                if q > 0 {
                    if let Some(p) = between(*pts.last().unwrap(), lp[k]) {
                        pts.push(p);
                    }
                }
                pts.push(lp[k]);
            }
            let len: f64 = pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
            if len < 3.0 * g.cell && !closed {
                return;
            }
            out.push(Run { z, closed, pts: thin(&pts, (tol * 0.5).min(0.02)) });
        };
        if want.iter().all(|v| *v) {
            let mut idx: Vec<usize> = (0..n).collect();
            idx.push(0);
            push(&idx, true);
        } else if let Some(first) = (0..n).find(|&k| !want[k]) {
            let mut idx = Vec::new();
            for k in 1..=n {
                let k = (first + k) % n;
                if want[k] {
                    idx.push(k);
                } else if !idx.is_empty() {
                    push(&idx, false);
                    idx.clear();
                }
            }
        }
    }
    out
}

/// Linien verbinden: an derselben Wand Runde für Runde tiefer (ohne abzuheben), dann die nächste Wand
#[allow(clippy::too_many_arguments)]
fn connect(m: &Model, c: Cutter, levels: Vec<Vec<Run>>, rough: &ToolOp, s: f64, cell: f64, cancel: &AtomicBool) -> Result<Vec<Path>, String> {
    let mut sc = m.scratch();
    let near = 3.0 * (s + cell);
    let mut used: Vec<Vec<bool>> = levels.iter().map(|l| vec![false; l.len()]).collect();
    let total: usize = levels.iter().map(Vec::len).sum();
    let mut out: Vec<Path> = Vec::new();
    let mut cur: Option<(usize, P2, bool)> = None;
    let dist = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]);
    // nächster Anfang in einer Höhe: (Linie, Punkt, Abstand)
    let nearest = |lv: &[Run], used: &[bool], p: Option<P2>| -> Option<(usize, usize, f64)> {
        let mut best: Option<(usize, usize, f64)> = None;
        for (i, run) in lv.iter().enumerate().filter(|x| !used[x.0]) {
            let Some(p) = p else { return Some((i, 0, 0.0)) };
            let ends = if run.closed { run.pts.len() - 1 } else { 1 };
            for (k, q) in run.pts.iter().take(ends).enumerate() {
                let l = dist(*q, p);
                if best.is_none_or(|b| l < b.2) {
                    best = Some((i, k, l));
                }
            }
        }
        best
    };
    for _ in 0..total {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        // eine Stufe tiefer an derselben Wand, sonst die oberste übrige
        let below = cur.filter(|x| x.0 + 1 < levels.len()).and_then(|(l, p, _)| nearest(&levels[l + 1], &used[l + 1], Some(p)).filter(|b| b.2 <= near).map(|b| (l + 1, b)));
        let pick = below.or_else(|| (0..levels.len()).find_map(|l| nearest(&levels[l], &used[l], cur.map(|x| x.1)).map(|b| (l, b))));
        let Some((l, (i, k, _))) = pick else { break };
        used[l][i] = true;
        let run = &levels[l][i];
        let pts: Vec<P2> = if run.closed {
            let n = run.pts.len() - 1;
            (0..=n).map(|q| run.pts[(k + q) % n]).collect()
        } else {
            run.pts.clone()
        };
        let start = pts[0];
        let mut joined = false;
        if let (Some((cl, at, true)), true, Some(path)) = (cur, run.closed, out.last_mut()) {
            let zc = levels[cl][0].z;
            let l2 = dist(at, start);
            let n = (l2 / (cell * 0.5)).ceil().max(1.0) as usize;
            let ok = cl + 1 == l
                && (0..=n).all(|q| {
                    let t = q as f64 / n as f64;
                    m.drop(at[0] + (start[0] - at[0]) * t, at[1] + (start[1] - at[1]) * t, c, &mut sc) <= zc + 1e-6
                });
            if ok {
                // oben hinüber, dann auf der neuen Linie schräg nach unten und am Ende das schräge Stück noch einmal
                path.pts.push([start[0], start[1], zc]);
                let len: f64 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
                let ramp = ((zc - run.z) * 8.0).max(2.0 * cell).min(len * 0.5);
                let (head, tail) = cut_at(&pts, ramp);
                let mut go = 0.0;
                for w in head.windows(2) {
                    go += dist(w[0], w[1]);
                    path.pts.push([w[1][0], w[1][1], zc + (run.z - zc) * (go / ramp).min(1.0)]);
                }
                path.pts.extend(tail.iter().skip(1).map(|p| [p[0], p[1], run.z]));
                path.pts.extend(head.iter().skip(1).map(|p| [p[0], p[1], run.z]));
                cur = Some((l, *head.last().unwrap(), true));
                joined = true;
            }
        }
        if !joined {
            let top = stock_top(m, rough, start[0], start[1], &mut sc).max(run.z);
            out.push(Path { kind: 1, layer: l as u32, top, pts: pts.iter().map(|p| [p[0], p[1], run.z]).collect() });
            cur = Some((l, *pts.last().unwrap(), run.closed));
        }
    }
    Ok(out)
}

/// Linienzug nach `len` mm teilen (der Teilungspunkt gehört zu beiden Stücken)
fn cut_at(pts: &[P2], len: f64) -> (Vec<P2>, Vec<P2>) {
    let mut go = 0.0;
    for k in 1..pts.len() {
        let l = (pts[k][0] - pts[k - 1][0]).hypot(pts[k][1] - pts[k - 1][1]);
        if go + l >= len && l > 1e-12 {
            let t = ((len - go) / l).clamp(0.0, 1.0);
            let q = [pts[k - 1][0] + (pts[k][0] - pts[k - 1][0]) * t, pts[k - 1][1] + (pts[k][1] - pts[k - 1][1]) * t];
            let mut a = pts[..k].to_vec();
            a.push(q);
            let mut b = vec![q];
            b.extend(&pts[k..]);
            return (a, b);
        }
        go += l;
    }
    (pts.to_vec(), vec![*pts.last().unwrap()])
}
