//! PLATINE: FLÄCHEN GANZ WEGFRÄSEN
//! - `clear`: alles Kupfer, das zu keiner Leiterbahn gehört. Zuerst ein größerer Fräser, wo er hinkommt, danach der feine
//!   Stichel nur noch dort, wo der große nicht hineinpasst. Die Isolationsbahnen (pcbiso.rs) liegen schon um jede Bahn.
//! - `open_areas`: Flächen von innen ausräumen (Öffnungen im Lötstopp über den Lötaugen).
//!
//! Gerechnet wird wie bei den Isolationsbahnen mit dem Abstand zum Kupfer auf einem feinen Raster: Die Fräsermitte fährt auf
//! Höhenlinien dieses Abstands und kann dem Kupfer so nie näher kommen als vorgesehen. Was die Bahnen wirklich erreichen,
//! wird nachgemessen; nur an übrigen Stellen kommen Bahnen dazu. Nachbar-Bahnen werden verbunden, damit der Fräser nicht
//! nach jeder Runde abhebt.
use crate::gcodesim::{hypot2, mn, mx};
use crate::pcbiso::{add_objects, contours, grid_step, make_grid, pass_levels, redistance, BoxR, GObj, Grid, P};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

type Pt2 = [f64; 2];

#[derive(Deserialize, Clone, Debug)]
pub struct ClearJob {
    /// Kupfer
    pub objs: Vec<GObj>,
    /// Rand der Platine
    #[serde(rename = "box")]
    pub bx: BoxR,
    /// Umrisse der Platine (außen, dann Ausschnitte); leer = der ganze Rand
    #[serde(default)]
    pub rings: Vec<Vec<Pt2>>,
    /// feiner Stichel: Schnittbreite, Runden und Überlappung (0 … 0,9) der Isolation
    pub width: f64,
    pub passes: f64,
    pub overlap: f64,
    /// Ø des Fräsers für die großen Flächen; fehlt er, macht der Stichel alles
    #[serde(default)]
    pub big: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Line {
    pub pts: Vec<P>,
    pub closed: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Cleared {
    /// Bahnen des großen Fräsers und des Stichels
    pub big: Vec<Line>,
    pub fine: Vec<Line>,
    /// Länge aller Bahnen in mm
    #[serde(rename = "bigLen")]
    pub big_len: f64,
    #[serde(rename = "fineLen")]
    pub fine_len: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Opened {
    /// Bahnen in den Öffnungen und ihre Umrisse (für den Laser)
    pub lines: Vec<Line>,
    pub edges: Vec<Vec<P>>,
    pub len: f64,
    /// Öffnungen, in die das Werkzeug nicht hineinpasst
    pub tight: usize,
}

/// Der große Fräser bleibt mindestens so weit vom Kupfer weg: Rundlauf und Spiel sollen keine Leiterbahn anritzen
const KEEP: f64 = 0.12;

/// Abstand jedes Punktes zum nächsten markierten (mm); ohne einen einzigen: unendlich. Zwei Durchgänge: erst in der Zeile,
/// dann über die Spalten (untere Hülle der Parabeln)
fn distance(nx: usize, ny: usize, h: f64, seed: impl Fn(usize) -> bool) -> Vec<f32> {
    const FAR: f32 = 1e9;
    let mut d = vec![FAR; nx * ny];
    for (j, row) in d.chunks_mut(nx).enumerate() {
        let mut last = FAR;
        for (i, v) in row.iter_mut().enumerate() {
            last = if seed(j * nx + i) { 0.0 } else { last + 1.0 };
            *v = last;
        }
        last = FAR;
        for v in row.iter_mut().rev() {
            last = if *v == 0.0 { 0.0 } else { last + 1.0 };
            *v = v.min(last);
        }
    }
    // Spalten nebeneinander in kleinen Gruppen: so bleibt der Zugriff auf den Speicher zusammen
    let (mut g, mut v, mut z) = (vec![0f32; ny], vec![0usize; ny], vec![0f32; ny + 1]);
    const WIDE: usize = 16;
    let mut buf = vec![0f32; WIDE * ny];
    for c0 in (0..nx).step_by(WIDE) {
        let n = WIDE.min(nx - c0);
        for j in 0..ny {
            for c in 0..n {
                buf[c * ny + j] = d[j * nx + c0 + c];
            }
        }
        for c in 0..n {
            let col = &mut buf[c * ny..(c + 1) * ny];
            let mut k = 0usize;
            let mut any = false;
            for (q, x) in col.iter().enumerate() {
                if *x >= FAR {
                    continue;
                }
                g[q] = x * x;
                if !any {
                    (v[0], z[0], z[1], any) = (q, f32::NEG_INFINITY, f32::INFINITY, true);
                    continue;
                }
                loop {
                    let p = v[k];
                    let s = ((g[q] - g[p]) + (q * q) as f32 - (p * p) as f32) / (2.0 * (q as f32 - p as f32));
                    if s <= z[k] && k > 0 {
                        k -= 1;
                        continue;
                    }
                    k += 1;
                    (v[k], z[k], z[k + 1]) = (q, s, f32::INFINITY);
                    break;
                }
            }
            if !any {
                col.fill(f32::INFINITY);
                continue;
            }
            let mut k = 0;
            for (q, x) in col.iter_mut().enumerate() {
                while z[k + 1] < q as f32 {
                    k += 1;
                }
                let t = q as f32 - v[k] as f32;
                *x = (t * t + g[v[k]]).sqrt() * h as f32;
            }
        }
        for j in 0..ny {
            for c in 0..n {
                d[j * nx + c0 + c] = buf[c * ny + j];
            }
        }
    }
    d
}

/// Nah am Rand ist der Abstand genau; weiter weg steht nur „mindestens cap“. Hier kommt er dazu (auf etwa ein Rasterfeld
/// genau, und so weit weg vom Kupfer reicht das)
fn reach_out(g: &mut Grid) {
    let near = g.cap - 2.0 * g.h;
    let d = {
        let f = &g.f;
        distance(g.nx, g.ny, g.h, |k| (f[k] as f64) < near)
    };
    for (v, d) in g.f.iter_mut().zip(d) {
        if *v as f64 >= g.cap - 1e-6 {
            *v = near as f32 + d;
        }
    }
}

/// gerade/ungerade: liegt jeder Rasterpunkt in den Umrissen? Ohne Umriss gilt das Rechteck
fn mask(g: &Grid, bx: &BoxR, rings: &[Vec<Pt2>]) -> Vec<bool> {
    let mut m = vec![false; g.nx * g.ny];
    let mut xs: Vec<f64> = vec![];
    for (j, row) in m.chunks_mut(g.nx).enumerate() {
        let y = g.y0 + j as f64 * g.h;
        xs.clear();
        if rings.is_empty() {
            if y >= bx.y0 && y <= bx.y1 {
                xs.extend([bx.x0, bx.x1]);
            }
        }
        for r in rings.iter().filter(|r| r.len() > 2) {
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                if (a[1] > y) != (b[1] > y) {
                    xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for w in xs.chunks_exact(2) {
            let i0 = mx(0.0, ((w[0] - g.x0) / g.h).ceil()) as usize;
            let i1 = mn(g.nx as f64 - 1.0, ((w[1] - g.x0) / g.h).floor());
            if i1 >= 0.0 && i0 <= i1 as usize {
                row[i0..=i1 as usize].fill(true);
            }
        }
    }
    m
}

/// nächster Rasterpunkt
fn node(g: &Grid, x: f64, y: f64) -> Option<usize> {
    let (i, j) = (((x - g.x0) / g.h).round(), ((y - g.y0) / g.h).round());
    (i >= 0.0 && j >= 0.0 && i < g.nx as f64 && j < g.ny as f64).then(|| j as usize * g.nx + i as usize)
}

/// Punkte einer Linie, höchstens `step` auseinander (Anfang dabei, Ende nur bei offenen)
fn walk(p: &[P], closed: bool, step: f64) -> Vec<P> {
    let n = p.len();
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..if closed { n } else { n.saturating_sub(1) } {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let k = mx(1.0, (hypot2(b.x - a.x, b.y - a.y) / step).ceil());
        for t in 0..k as usize {
            let t = t as f64 / k;
            out.push(P { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
        }
    }
    if let (false, Some(&e)) = (closed, p.last()) {
        out.push(e);
    }
    out
}

fn length(p: &[P], closed: bool) -> f64 {
    let n = p.len();
    (0..if closed { n } else { n.saturating_sub(1) }).map(|i| hypot2(p[(i + 1) % n].x - p[i].x, p[(i + 1) % n].y - p[i].y)).sum()
}

/// Stücke einer geschlossenen Linie, die in `ok` liegen. Kurze Lücken (`gap`) werden überfahren: dort ist schon frei,
/// abheben und neu eintauchen dauert länger
fn pieces(l: &[P], h: f64, gap: f64, ok: &dyn Fn(&P) -> bool, may: &dyn Fn(&P) -> bool) -> Vec<Line> {
    let w = walk(l, true, h);
    let n = w.len();
    let mut on: Vec<bool> = w.iter().map(ok).collect();
    if !on.contains(&true) {
        return vec![];
    }
    if let Some(s) = on.iter().position(|o| *o) {
        // von einem Treffer aus einmal herum: Lücken zwischen zwei Treffern
        let mut i = 0;
        while i < n {
            if on[(s + i) % n] {
                i += 1;
                continue;
            }
            let from = i;
            while i < n && !on[(s + i) % n] {
                i += 1;
            }
            if (i - from) as f64 * h <= gap && (from..i).all(|k| may(&w[(s + k) % n])) {
                (from..i).for_each(|k| on[(s + k) % n] = true);
            }
        }
    }
    let Some(first) = on.iter().position(|o| !*o) else { return vec![Line { pts: l.to_vec(), closed: true }] };
    let mut out = vec![];
    let mut cur: Vec<P> = vec![];
    for i in 1..=n {
        let k = (first + i) % n;
        if on[k] {
            cur.push(w[k]);
        } else if cur.len() > 1 {
            out.push(Line { pts: straighten(&std::mem::take(&mut cur)), closed: false });
        } else {
            cur.clear();
        }
    }
    out
}

/// Zwischenpunkte auf einer Geraden wieder weglassen
fn straighten(p: &[P]) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for &q in p {
        if let [.., a, b] = out[..] {
            let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, q.x - b.x, q.y - b.y);
            if (ux * vy - uy * vx).abs() <= 1e-9 * mx(1.0, hypot2(ux, uy) * hypot2(vx, vy)) + 1e-12 && ux * vx + uy * vy >= 0.0 {
                out.pop();
            }
        }
        out.push(q);
    }
    out
}

/// Höhenlinien aller `levels`, auf mehreren Kernen; je Linie die Nummer ihrer Höhe
fn rings_at(g: &Grid, levels: &[f64]) -> Vec<(usize, Vec<P>)> {
    let all = crate::par::each(levels.len(), |k| contours(g, levels[k], mn(g.h * 0.3, 0.01)));
    all.into_iter().enumerate().flat_map(|(k, l)| l.into_iter().map(move |r| (k, r))).collect()
}

/// Was die Bahnen mit dem Radius r sicher erreichen
fn covered(g: &Grid, lines: &[(usize, Line)], r: f64) -> Vec<bool> {
    let mut seed = vec![false; g.nx * g.ny];
    for (_, l) in lines {
        for q in walk(&l.pts, l.closed, g.h * 0.5) {
            if let Some(k) = node(g, q.x, q.y) {
                seed[k] = true;
            }
        }
    }
    let d = distance(g.nx, g.ny, g.h, |k| seed[k]);
    let lim = (r - 0.7 * g.h) as f32;
    d.into_iter().map(|d| d <= lim).collect()
}

/// Flecken kleiner als `area` mm² vergessen: lose Krümel, die keine eigene Fahrt wert sind. Gibt die Zahl der übrigen
fn drop_specks(g: &Grid, m: &mut [bool], area: f64) -> usize {
    let least = mx(3.0, area / (g.h * g.h)) as usize;
    let mut seen = vec![false; m.len()];
    let (mut stack, mut blob, mut left) = (vec![], vec![], 0);
    for s in 0..m.len() {
        if !m[s] || seen[s] {
            continue;
        }
        seen[s] = true;
        stack.push(s);
        blob.clear();
        while let Some(k) = stack.pop() {
            blob.push(k);
            let i = k % g.nx;
            for q in [(i > 0).then(|| k - 1), (i + 1 < g.nx).then(|| k + 1), k.checked_sub(g.nx), Some(k + g.nx).filter(|q| *q < m.len())].into_iter().flatten() {
                if m[q] && !seen[q] {
                    seen[q] = true;
                    stack.push(q);
                }
            }
        }
        if blob.len() < least {
            blob.iter().for_each(|&k| m[k] = false);
        } else {
            left += 1;
        }
    }
    left
}

/// Nachbar-Bahnen zu langen Zügen verbinden: vom Ende einer Runde geht es auf kürzestem Weg (höchstens `gap`) in die
/// nächste, solange der Weg dahin überall frei ist. Liegt dort keine, fährt er auf seiner Runde noch ein Stück weiter
/// (höchstens `RIDE`) bis zu einer Stelle mit Nachbarin: das geht schneller als abheben und neu eintauchen
fn chain(lines: Vec<(usize, Line)>, gap: f64, free: &dyn Fn(&P) -> bool) -> Vec<Line> {
    const RIDE: f64 = 12.0;
    let cell = |p: &P| ((p.x / gap).floor() as i64, (p.y / gap).floor() as i64);
    // je Linie ihre Anlaufstellen: geschlossene überall, offene nur an den Enden
    let spots: Vec<Vec<P>> = lines.iter().map(|(_, l)| if l.closed { walk(&l.pts, true, gap * 0.25) } else { vec![l.pts[0], l.pts[l.pts.len() - 1]] }).collect();
    let mut at: HashMap<(i64, i64), Vec<(u32, u32)>> = HashMap::new();
    for (i, s) in spots.iter().enumerate() {
        for (k, p) in s.iter().enumerate() {
            at.entry(cell(p)).or_default().push((i as u32, k as u32));
        }
    }
    let mut used = vec![false; lines.len()];
    // nächste freie Linie an dieser Stelle: (Linie, Anlaufstelle)
    let find = |e: P, used: &[bool]| -> Option<(usize, usize)> {
        let (cx, cy) = cell(&e);
        let mut best: Option<(usize, usize, f64)> = None;
        for c in (cx - 1..=cx + 1).flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y))) {
            for &(n, k) in at.get(&c).into_iter().flatten() {
                let (n, k) = (n as usize, k as usize);
                if used[n] {
                    continue;
                }
                let q = spots[n][k];
                let d = hypot2(q.x - e.x, q.y - e.y);
                if d <= gap && best.is_none_or(|b| d < b.2) && walk(&[e, q], false, gap * 0.1).iter().all(free) {
                    best = Some((n, k, d));
                }
            }
        }
        best.map(|b| (b.0, b.1))
    };
    // einmal die ganze Linie ab Anlaufstelle k
    let run = |i: usize, k: usize| -> Vec<P> {
        let (l, s) = (&lines[i].1, &spots[i]);
        match (l.closed, k) {
            (true, _) => (0..=s.len()).map(|t| s[(k + t) % s.len()]).collect(),
            (false, 0) => l.pts.clone(),
            _ => l.pts.iter().rev().copied().collect(),
        }
    };
    let mut out: Vec<Line> = vec![];
    for i in 0..lines.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        // eine geschlossene fängt dort an, wo eine Nachbarin liegt
        let k = if lines[i].1.closed { spots[i].iter().position(|p| find(*p, &used).is_some()) } else { Some(0) };
        let Some(k) = k else {
            out.push(lines[i].1.clone());
            continue;
        };
        let mut pts = run(i, k);
        let (mut on, mut k) = (i, k);
        loop {
            let s = &spots[on];
            let mut hit = pts.last().and_then(|e| find(*e, &used));
            if hit.is_none() && lines[on].1.closed {
                let (mut way, mut gone) = (0.0, vec![]);
                for t in 1..s.len() {
                    let (a, b) = (s[(k + t - 1) % s.len()], s[(k + t) % s.len()]);
                    way += hypot2(b.x - a.x, b.y - a.y);
                    if way > RIDE {
                        break;
                    }
                    gone.push(b);
                    hit = find(b, &used);
                    if hit.is_some() {
                        pts.append(&mut gone);
                        break;
                    }
                }
            }
            let Some((n, at)) = hit else { break };
            used[n] = true;
            pts.extend(run(n, at));
            (on, k) = (n, at);
        }
        out.push(Line { pts: straighten(&pts), closed: false });
    }
    out
}

fn total(l: &[Line]) -> f64 {
    l.iter().fold(0.0, |a, l| a + length(&l.pts, l.closed))
}

/// Bahnen auf den Höhen `levels`, aber nur in der Nähe von `todo` (näher als `near`)
fn near_lines(g: &Grid, levels: &[f64], todo: &[bool], near: f64, gap: f64, may: &dyn Fn(&P) -> bool) -> Vec<(usize, Line)> {
    if levels.is_empty() || !todo.contains(&true) {
        return vec![];
    }
    let d = distance(g.nx, g.ny, g.h, |k| todo[k]);
    let ok = |p: &P| node(g, p.x, p.y).is_some_and(|k| (d[k] as f64) <= near) && may(p);
    rings_at(g, levels).into_iter().flat_map(|(k, l)| pieces(&l, g.h, gap, &ok, may).into_iter().map(move |p| (k, p))).filter(|(_, l)| length(&l.pts, l.closed) > g.h * 3.0).collect()
}

fn levels(from: f64, step: f64, to: f64) -> Vec<f64> {
    (0..).map(|k| from + f64::from(k) * step).take_while(|l| *l <= to).collect()
}

pub fn clear(j: &ClearJob) -> Cleared {
    let b = j.bx;
    let lv = pass_levels(j.width, j.passes, j.overlap);
    let (last, rf) = (lv[lv.len() - 1], j.width / 2.0);
    // schon frei durch die Isolationsbahnen: bis hierhin
    let done = last + rf;
    let big = j.big.filter(|d| d.is_finite() && *d > j.width);
    let keep = mx(last, KEEP);
    let first = big.map_or(last + rf, |d| keep + d / 2.0);
    let want = j.step.unwrap_or_else(|| mx(0.02, mn(0.04, j.width / 4.0)));
    let (w0, h0) = (b.x1 - b.x0, b.y1 - b.y0);
    let m0 = first + j.width + 1.0;
    let h = grid_step(w0 + 2.0 * m0, h0 + 2.0 * m0, want);
    let cap = first + j.width + 6.0 * h;
    let m = mx(cap, 1.0) + 2.0 * h;
    let mut g = make_grid(b.x0 - m, b.y0 - m, b.x1 + m, b.y1 + m, h, cap);
    if add_objects(&mut g, &j.objs) {
        redistance(&mut g);
    }
    if !g.f.iter().any(|v| *v <= 0.0) {
        return Cleared::default();
    }
    reach_out(&mut g);
    let board = mask(&g, &b, &j.rings);
    // ein Rasterfeld Luft: was genau auf dem Rand liegt, zählt dazu
    let at = |p: &P| node(&g, p.x, p.y);
    let on_board = |p: &P| at(p).is_some_and(|k| board[k]);
    let mut todo: Vec<bool> = g.f.iter().zip(&board).map(|(v, b)| *b && *v as f64 > done - 0.5 * h).collect();
    let far = |todo: &[bool]| g.f.iter().zip(todo).filter(|(_, t)| **t).fold(0f32, |a, (v, _)| a.max(*v)) as f64;
    let mut out = Cleared::default();
    if let Some(d) = big {
        let r = d / 2.0;
        // erst mit großem Abstand, dann nur an den stehengebliebenen Graten noch eine Runde dazwischen
        let step = 1.6 * r;
        let top = far(&todo);
        let mut lines = near_lines(&g, &levels(first, step, top), &todo, r + h, 4.0 * r, &on_board);
        let got = covered(&g, &lines, r);
        todo.iter_mut().zip(got).for_each(|(t, c)| *t &= !c);
        let can: Vec<f32> = distance(g.nx, g.ny, h, |k| board[k] && g.f[k] as f64 >= first - 0.5 * h);
        let mut ridge: Vec<bool> = todo.iter().zip(&can).map(|(t, c)| *t && *c as f64 <= r - h).collect();
        drop_specks(&g, &mut ridge, (0.2 * r) * (0.2 * r));
        let more = near_lines(&g, &levels(first + step / 2.0, step, top), &ridge, r, 4.0 * r, &on_board);
        if !more.is_empty() {
            let got = covered(&g, &more, r);
            todo.iter_mut().zip(got).for_each(|(t, c)| *t &= !c);
            // die Runden dazwischen zählen zur Höhe darunter: beim Verbinden sind sie Nachbarn
            lines.extend(more);
        }
        let free = |p: &P| at(p).is_some_and(|k| board[k] && g.f[k] as f64 >= first - h);
        out.big = chain(lines, step * 3.0, &free);
        drop_specks(&g, &mut todo, j.width * j.width);
    }
    let step = mn(j.width * (1.0 - mx(0.0, mn(0.9, j.overlap))), 0.96 * rf);
    let lines = near_lines(&g, &levels(last + step, step, far(&todo)), &todo, rf + h, 6.0 * j.width, &on_board);
    let free = |p: &P| at(p).is_some_and(|k| board[k] && g.f[k] as f64 >= last - 0.5 * h);
    out.fine = chain(lines, mx(step * 8.0, 1.0), &free);
    (out.big_len, out.fine_len) = (total(&out.big), total(&out.fine));
    out
}

/// Öffnungen (Lötstopp) von innen ausräumen: `width` = Schnittbreite (0 = nur die Umrisse), `overlap` 0 … 0,9
pub fn open_areas(objs: &[GObj], bx: &BoxR, width: f64, overlap: f64) -> Opened {
    let want = if width > 0.0 { mx(0.015, mn(0.03, width / 5.0)) } else { 0.03 };
    let m = 0.3;
    let h = grid_step(bx.x1 - bx.x0 + 2.0 * m, bx.y1 - bx.y0 + 2.0 * m, want);
    let cap = mx(0.1, width) + 6.0 * h;
    let mut g = make_grid(bx.x0 - m, bx.y0 - m, bx.x1 + m, bx.y1 + m, h, cap);
    add_objects(&mut g, objs);
    // mehrere Teile übereinander: innen stimmt der Abstand erst nach dem Nachmessen
    redistance(&mut g);
    let edges = contours(&g, 0.0, h * 0.06);
    // für den Laser reichen die Umrisse
    if !(width > 0.0) {
        return Opened { edges, ..Default::default() };
    }
    g.f.iter_mut().for_each(|v| *v = -*v);
    reach_out(&mut g);
    let rf = width / 2.0;
    let mut out = Opened { edges, ..Default::default() };
    let mut area: Vec<bool> = g.f.iter().map(|v| *v > 0.0).collect();
    let all = drop_specks(&g, &mut area, 0.0);
    // erreichbar ist eine Öffnung, in die die Schnittbreite wenigstens an einer Stelle passt
    let mut fits = 0;
    let mut seen = vec![false; area.len()];
    for s in 0..area.len() {
        if !area[s] || seen[s] {
            continue;
        }
        let (mut stack, mut best) = (vec![s], 0f32);
        seen[s] = true;
        while let Some(k) = stack.pop() {
            best = best.max(g.f[k]);
            let i = k % g.nx;
            for q in [(i > 0).then(|| k - 1), (i + 1 < g.nx).then(|| k + 1), k.checked_sub(g.nx), Some(k + g.nx).filter(|q| *q < area.len())].into_iter().flatten() {
                if area[q] && !seen[q] {
                    seen[q] = true;
                    stack.push(q);
                }
            }
        }
        fits += usize::from(best as f64 > rf + 0.5 * h);
    }
    out.tight = all - fits;
    let step = mn(width * (1.0 - mx(0.0, mn(0.9, overlap))), 0.96 * rf);
    let top = g.f.iter().fold(0f32, |a, v| a.max(*v)) as f64;
    // Höhenlinien laufen um alles unter der Höhe herum: hier ist das Außen, die Linie bleibt dieselbe
    let lines: Vec<(usize, Line)> = rings_at(&g, &levels(rf, step, top)).into_iter().map(|(k, pts)| (k, Line { pts, closed: true })).filter(|(_, l)| length(&l.pts, true) > h * 2.0).collect();
    let inside = |p: &P| node(&g, p.x, p.y).is_some_and(|k| g.f[k] as f64 >= rf - 0.7 * h);
    let lines = lines.into_iter().filter(|(_, l)| l.pts.iter().all(inside)).collect();
    out.lines = chain(lines, mx(step * 8.0, 1.0), &inside);
    out.len = total(&out.lines);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcbiso::Part;

    fn track(a: Pt2, b: Pt2, r: f64) -> GObj {
        GObj { k: "stroke".into(), dark: true, a: Some(a), b: Some(b), r: Some(r), p: None, parts: None }
    }
    fn pad(x: f64, y: f64, r: f64) -> GObj {
        GObj { k: "flash".into(), dark: true, a: None, b: None, r: None, p: None, parts: Some(vec![Part { on: true, c: Some([x, y, r]), p: None }]) }
    }
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> GObj {
        GObj { k: "poly".into(), dark: true, a: None, b: None, r: None, p: Some(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]), parts: None }
    }
    /// distance to a track or pad, worked out directly
    fn to_copper(objs: &[GObj], p: &P) -> f64 {
        objs.iter()
            .map(|o| match (o.a, o.b) {
                (Some(a), Some(b)) => {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let t = (((p.x - a[0]) * dx + (p.y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    hypot2(p.x - a[0] - t * dx, p.y - a[1] - t * dy) - o.r.unwrap()
                }
                _ => {
                    let c = o.parts.as_ref().unwrap()[0].c.unwrap();
                    hypot2(p.x - c[0], p.y - c[1]) - c[2]
                }
            })
            .fold(f64::INFINITY, f64::min)
    }
    fn near(lines: &[Line], p: &P) -> f64 {
        let mut d = f64::INFINITY;
        for l in lines {
            let n = l.pts.len();
            for i in 0..if l.closed { n } else { n - 1 } {
                let (a, b) = (l.pts[i], l.pts[(i + 1) % n]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let l2 = dx * dx + dy * dy;
                let t = if l2 > 0.0 { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                d = d.min(hypot2(p.x - a.x - t * dx, p.y - a.y - t * dy));
            }
        }
        d
    }
    /// two tracks, close together at one place, and pads: wide areas, a narrow gap and edges
    fn board() -> (Vec<GObj>, BoxR) {
        let objs = vec![track([3.0, 3.0], [12.0, 3.0], 0.3), track([12.0, 3.0], [16.0, 7.0], 0.3), track([3.0, 4.1], [10.0, 4.1], 0.25), pad(3.0, 9.0, 0.9), pad(5.54, 9.0, 0.9), pad(16.0, 11.0, 1.2)];
        (objs, BoxR { x0: 0.0, y0: 0.0, x1: 20.0, y1: 14.0 })
    }
    fn job(big: Option<f64>) -> ClearJob {
        let (objs, bx) = board();
        ClearJob { objs, bx, rings: vec![], width: 0.16, passes: 2.0, overlap: 0.4, big, step: None }
    }

    /// Every spot of the board is either copper, or cleared by one of the paths – and no path comes too close to copper
    #[test]
    fn nothing_is_left_and_no_track_is_touched() {
        for big in [Some(1.0), Some(2.0), None] {
            let j = job(big);
            let c = clear(&j);
            let lv = pass_levels(j.width, j.passes, j.overlap);
            let done = lv[lv.len() - 1] + j.width / 2.0;
            assert_eq!(c.big.is_empty(), big.is_none());
            assert!(!c.fine.is_empty(), "{big:?}: the fine cutter goes where the other does not fit");
            for (lines, r, keep) in [(&c.big, big.unwrap_or(0.0) / 2.0, KEEP), (&c.fine, 0.08, lv[1] - 0.08)] {
                for l in lines.iter() {
                    for q in walk(&l.pts, l.closed, 0.05) {
                        let d = to_copper(&j.objs, &q);
                        assert!(d >= r + keep - 0.045, "{big:?}: {q:?} is {d} from copper, cutter radius {r}");
                        assert!(q.x > -0.05 && q.y > -0.05 && q.x < 20.05 && q.y < 14.05, "{q:?} off the board");
                    }
                }
            }
            let (mut left, mut all) = (0, 0);
            for j2 in 0..280 {
                for i in 0..400 {
                    let p = P { x: 0.025 + f64::from(i) * 0.05, y: 0.025 + f64::from(j2) * 0.05 };
                    if to_copper(&j.objs, &p) < done {
                        continue;
                    }
                    all += 1;
                    left += usize::from(near(&c.big, &p) > big.unwrap_or(0.0) / 2.0 && near(&c.fine, &p) > 0.08);
                }
            }
            assert!(left * 2000 < all, "{big:?}: {left} of {all} spots are still copper");
        }
    }

    /// The bigger cutter does most of the work, and neighbouring rounds are one path: few lifts
    #[test]
    fn a_bigger_cutter_saves_way_and_lifts() {
        let (a, b) = (clear(&job(Some(1.0))), clear(&job(None)));
        println!("1 mm: {:.0} mm in {} + {:.0} mm in {}; fine only: {:.0} mm in {}", a.big_len, a.big.len(), a.fine_len, a.fine.len(), b.fine_len, b.fine.len());
        assert!(a.big_len + a.fine_len < b.fine_len * 0.5);
        assert!(a.big.len() < 12 && b.fine.len() < 60, "{} {}", a.big.len(), b.fine.len());
    }

    /// Only inside the outline of the board, and not in its cut-outs
    #[test]
    fn stays_inside_the_outline() {
        let mut j = job(Some(1.0));
        j.rings = vec![vec![[0.0, 0.0], [20.0, 0.0], [20.0, 14.0], [10.0, 14.0]], vec![[11.0, 8.0], [13.0, 8.0], [13.0, 10.0], [11.0, 10.0]]];
        let c = clear(&j);
        assert!(!c.big.is_empty());
        for q in c.big.iter().chain(&c.fine).flat_map(|l| walk(&l.pts, l.closed, 0.05)) {
            assert!(q.y <= q.x * 1.4 + 0.2, "{q:?} beyond the slanted edge");
            assert!(!(q.x > 11.1 && q.x < 12.9 && q.y > 8.1 && q.y < 9.9), "{q:?} in the cut-out");
        }
    }

    /// Openings in the solder mask are emptied from the inside, up to the edge and not beyond it
    #[test]
    fn openings_are_emptied_up_to_their_edge() {
        let objs = vec![rect(2.0, 2.0, 4.0, 3.0), rect(3.0, 2.5, 5.0, 4.0), pad(8.0, 3.0, 0.8), rect(10.0, 2.0, 10.12, 4.0)];
        let bx = BoxR { x0: 0.0, y0: 0.0, x1: 12.0, y1: 6.0 };
        let o = open_areas(&objs, &bx, 0.2, 0.4);
        assert_eq!((o.edges.len(), o.tight), (3, 1), "two that overlap are one; the thin one is too narrow");
        let inside = |p: &P| (p.x > 2.0 && p.x < 4.0 && p.y > 2.0 && p.y < 3.0) || (p.x > 3.0 && p.x < 5.0 && p.y > 2.5 && p.y < 4.0) || hypot2(p.x - 8.0, p.y - 3.0) < 0.8;
        for q in o.lines.iter().flat_map(|l| walk(&l.pts, l.closed, 0.02)) {
            for (dx, dy) in [(0.08, 0.0), (-0.08, 0.0), (0.0, 0.08), (0.0, -0.08)] {
                assert!(inside(&P { x: q.x + dx, y: q.y + dy }), "{q:?} cuts over the edge");
            }
        }
        for (x, y) in [(2.2, 2.2), (3.0, 2.5), (3.5, 2.75), (4.8, 3.8), (8.0, 3.0), (8.6, 3.0), (7.5, 2.6), (4.0, 3.3)] {
            assert!(near(&o.lines, &P { x, y }) <= 0.1, "{x} {y} is still covered");
        }
    }

    #[test]
    fn distances_are_right() {
        let (nx, ny) = (37, 23);
        let seeds = [(3usize, 4usize), (30, 2), (18, 20), (18, 21)];
        let d = distance(nx, ny, 0.5, |k| seeds.contains(&(k % nx, k / nx)));
        for k in 0..nx * ny {
            let want = seeds.iter().map(|s| hypot2((k % nx) as f64 - s.0 as f64, (k / nx) as f64 - s.1 as f64) * 0.5).fold(f64::INFINITY, f64::min);
            assert!((d[k] as f64 - want).abs() < 1e-4, "{k}: {} instead of {want}", d[k]);
        }
        assert!(distance(5, 4, 1.0, |_| false).iter().all(|d| d.is_infinite()));
    }
}
