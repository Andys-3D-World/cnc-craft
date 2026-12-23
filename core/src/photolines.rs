//! FOTO ALS LINIEN: aus einem Graubild werden echte Linien, die Laser, Fräse und Stift nachfahren können.
//!
//! - `Waves`   Zeilen, die um so stärker und enger schwingen, je dunkler das Bild ist
//! - `Circles` dasselbe als Kreise um die Mitte
//! - `Spiral`  dasselbe als eine einzige Spirale von innen nach außen
//! - `Single`  eine einzige Linie durch viele Punkte, die im Dunkeln dichter liegen (kurzer Weg, ohne Kreuzungen)
//!
//! Zwei Nachbarlinien berühren sich nie: Die Schwingung bleibt unter dem halben Abstand, abzüglich der Strichbreite.
//! Ergebnis in mm, Nullpunkt links unten. Kein Zufall ohne festen Anfang: gleiches Bild, gleiche Linien.
use crate::gcodesim::hypot2;
use std::f64::consts::{PI, TAU};

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Waves,
    Circles,
    Spiral,
    Single,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: Kind,
    /// Größe in mm
    pub w: f64,
    pub h: f64,
    /// Abstand der Zeilen oder Windungen, mm
    pub gap: f64,
    /// Breite des Strichs (Laserpunkt, Stift, Nut), mm
    pub pen: f64,
    /// Länge einer Schwingung an der dunkelsten Stelle, mm
    pub wave: f64,
    /// Winkel der Zeilen in Grad (nur Waves)
    pub angle: f64,
    /// Anzahl Punkte (nur Single)
    pub dots: usize,
    /// heller als das (0…1 Dunkelheit): hier keine Linie; 0 = Linien laufen durch
    pub white: f64,
    /// rund ausschneiden (Circles und Spiral füllen sonst das Rechteck)
    pub round: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lines {
    pub paths: Vec<(Vec<P>, bool)>,
    /// Länge aller Linien, mm
    pub length: f64,
    /// es wurden so viele Punkte, dass aufgehört wurde
    pub cut_off: bool,
}

pub const MAX_POINTS: usize = 1_500_000;
pub const MAX_DOTS: usize = 12_000;

/// Dunkelheit 0…1 an der Stelle x (von links), y (von unten) in mm
pub type Dark<'a> = &'a (dyn Fn(f64, f64) -> f64 + Sync);

/// Abtaster für ein Graubild (Zeile 0 oben, 1 = schwarz), bilinear
pub fn sampler<'a>(g: &'a [f32], nx: usize, ny: usize, w: f64, h: f64) -> impl Fn(f64, f64) -> f64 + Sync + 'a {
    move |x, y| {
        let u = (x / w * nx as f64 - 0.5).clamp(0.0, (nx - 1) as f64);
        let v = ((1.0 - y / h) * ny as f64 - 0.5).clamp(0.0, (ny - 1) as f64);
        let (i, j) = (u as usize, v as usize);
        let (i1, j1) = ((i + 1).min(nx - 1), (j + 1).min(ny - 1));
        let (a, b) = (u - i as f64, v - j as f64);
        let at = |i: usize, j: usize| g[j * nx + i] as f64;
        (at(i, j) * (1.0 - a) + at(i1, j) * a) * (1.0 - b) + (at(i, j1) * (1.0 - a) + at(i1, j1) * a) * b
    }
}

/// größter Ausschlag, bei dem sich zwei Nachbarn nicht berühren
pub fn swing(o: &Opts) -> f64 {
    ((o.gap - o.pen) / 2.0 * 0.95).max(0.0)
}

struct Run<'a> {
    o: &'a Opts,
    dark: Dark<'a>,
    out: Lines,
    n: usize,
}

impl Run<'_> {
    fn inside(&self, p: P) -> bool {
        let o = self.o;
        if o.round {
            hypot2(p[0] - o.w / 2.0, p[1] - o.h / 2.0) <= o.w.min(o.h) / 2.0 + 1e-9
        } else {
            p[0] >= -1e-9 && p[1] >= -1e-9 && p[0] <= o.w + 1e-9 && p[1] <= o.h + 1e-9
        }
    }

    /// Dunkelheit nach der Weiß-Grenze; None = hier keine Linie
    fn tone(&self, p: P) -> Option<f64> {
        let d = (self.dark)(p[0].clamp(0.0, self.o.w), p[1].clamp(0.0, self.o.h)).clamp(0.0, 1.0);
        if self.o.white > 0.0 {
            (d >= self.o.white).then_some(d)
        } else {
            Some(d)
        }
    }

    fn add(&mut self, p: Vec<P>, closed: bool) {
        if p.len() < 2 {
            return;
        }
        self.n += p.len();
        self.out.length += p.windows(2).map(|w| hypot2(w[1][0] - w[0][0], w[1][1] - w[0][1])).sum::<f64>();
        if closed {
            let (a, b) = (p[0], p[p.len() - 1]);
            self.out.length += hypot2(b[0] - a[0], b[1] - a[1]);
        }
        self.out.paths.push((p, closed));
    }

    fn full(&mut self) -> bool {
        self.out.cut_off |= self.n > MAX_POINTS;
        self.out.cut_off
    }

    /// Eine Leitlinie der Länge `len` mit Schwingung. `at(s)` = Punkt und Richtung nach außen; `close`: Kreis, der sich
    /// wieder trifft. Wo es zu hell oder außerhalb ist, reißt die Linie ab
    fn wobble(&mut self, len: f64, at: &dyn Fn(f64) -> (P, P), close: bool, back: bool) {
        let a = swing(self.o);
        // dunkel: eine Schwingung je `wave`, hell: viermal so lang
        let rate = |d: f64| TAU / self.o.wave * (0.25 + 0.75 * d);
        let step = (self.o.wave / 10.0).clamp(0.02, 0.5);
        let n = ((len / step).ceil() as usize).clamp(8, 400_000);
        let ds = len / n as f64;
        let mut phase = vec![0.0; n + 1];
        for i in 0..n {
            let d = self.tone(at((i as f64 + 0.5) * ds).0).unwrap_or(0.0);
            phase[i + 1] = phase[i] + rate(d) * ds;
        }
        // Kreis: ganze Zahl an Schwingungen, sonst hätte er an der Naht einen Sprung
        if close {
            let k = ((phase[n] / TAU).round().max(1.0) * TAU) / phase[n];
            phase.iter_mut().for_each(|p| *p *= k);
        }
        let mut parts: Vec<Vec<P>> = vec![Vec::new()];
        for (i, ph) in phase.iter().enumerate() {
            let (p, out) = at(i as f64 * ds);
            let q = self.tone(p).filter(|_| self.inside(p)).map(|d| {
                let r = a * d * ph.sin();
                [p[0] + out[0] * r, p[1] + out[1] * r]
            });
            match q {
                Some(mut q) => {
                    if !self.o.round {
                        q = [q[0].clamp(0.0, self.o.w), q[1].clamp(0.0, self.o.h)];
                    }
                    if let Some(l) = parts.last_mut() {
                        l.push(q);
                    }
                }
                None if parts.last().is_some_and(|l| !l.is_empty()) => parts.push(Vec::new()),
                None => {}
            }
        }
        parts.retain(|l| l.len() > 1);
        if close && parts.len() == 1 && parts[0].len() == n + 1 {
            parts[0].pop();
            let l = thin(&parts[0], TOL);
            return self.add(l, true);
        }
        // Kreis mit Lücken: das Stück über der Naht gehört zusammen
        if close && parts.len() > 1 {
            let first = parts[0][0];
            let (p0, _) = at(0.0);
            if hypot2(first[0] - p0[0], first[1] - p0[1]) <= a + 1e-9 {
                let end = parts.last().and_then(|l| l.last()).copied().unwrap_or(first);
                if hypot2(end[0] - first[0], end[1] - first[1]) < 1e-6 {
                    let head = parts.remove(0);
                    if let Some(l) = parts.last_mut() {
                        l.extend(head.into_iter().skip(1));
                    }
                }
            }
        }
        if back {
            parts.reverse();
            parts.iter_mut().for_each(|l| l.reverse());
        }
        for l in parts {
            let l = thin(&l, TOL);
            self.add(l, false);
        }
    }

    fn waves(&mut self) {
        let o = self.o;
        let (s, c) = (o.angle * PI / 180.0).sin_cos();
        let (u, v) = ([c, s], [-s, c]);
        let mid = [o.w / 2.0, o.h / 2.0];
        let across = (o.w * s.abs() + o.h * c.abs()) / 2.0;
        let n = ((2.0 * across - o.pen) / o.gap).floor().max(0.0) as usize + 1;
        let first = -((n - 1) as f64) * o.gap / 2.0;
        for k in 0..n {
            let t = first + k as f64 * o.gap;
            let m = [mid[0] + v[0] * t, mid[1] + v[1] * t];
            // Stück der Zeile im Rechteck
            let (mut a, mut b) = (f64::NEG_INFINITY, f64::INFINITY);
            for (p, d, size) in [(m[0], u[0], o.w), (m[1], u[1], o.h)] {
                if d.abs() > 1e-12 {
                    let (x, y) = (-p / d, (size - p) / d);
                    a = a.max(x.min(y));
                    b = b.min(x.max(y));
                } else if p < 0.0 || p > size {
                    b = f64::NEG_INFINITY;
                }
            }
            if b - a > o.wave / 4.0 {
                self.wobble(b - a, &|s| ([m[0] + u[0] * (a + s), m[1] + u[1] * (a + s)], v), false, k % 2 == 1);
            }
            if self.full() {
                return;
            }
        }
    }

    fn reach(&self) -> f64 {
        let o = self.o;
        if o.round {
            o.w.min(o.h) / 2.0
        } else {
            hypot2(o.w, o.h) / 2.0
        }
    }

    fn circles(&mut self) {
        let mid = [self.o.w / 2.0, self.o.h / 2.0];
        // bei „rund“ bleibt der äußerste Kreis samt Schwingung und Strich innen
        let last = self.reach() - if self.o.round { self.o.gap / 2.0 } else { 0.0 };
        let mut r = self.o.gap;
        while r <= last && !self.full() {
            let at = |s: f64| {
                let (y, x) = (s / r).sin_cos();
                ([mid[0] + x * r, mid[1] + y * r], [x, y])
            };
            self.wobble(TAU * r, &at, true, false);
            r += self.o.gap;
        }
    }

    fn spiral(&mut self) {
        let mid = [self.o.w / 2.0, self.o.h / 2.0];
        let last = self.reach() - if self.o.round { self.o.gap / 2.0 } else { 0.0 };
        let b = self.o.gap / TAU;
        // Länge → Winkel: r = b·θ, Länge ≈ b·θ²/2 (ab der ersten Windung auf weniger als 1 % genau, das genügt der Schwingung)
        let (t0, t1) = (PI, last / b);
        if t1 <= t0 {
            return;
        }
        let len = b * (t1 * t1 - t0 * t0) / 2.0;
        let at = |s: f64| {
            let t = (t0 * t0 + 2.0 * s / b).sqrt();
            let (y, x) = t.sin_cos();
            ([mid[0] + x * b * t, mid[1] + y * b * t], [x, y])
        };
        // in Stücken, damit auch eine lange Spirale fein genug ist
        self.wobble_long(len, &at);
    }

    /// wie `wobble`, für sehr lange Leitlinien: eine Linie, so weit es geht
    fn wobble_long(&mut self, len: f64, at: &dyn Fn(f64) -> (P, P)) {
        let a = swing(self.o);
        let step = (self.o.wave / 10.0).clamp(0.02, 0.5);
        let ds = len / (len / step).ceil().max(8.0);
        let (mut s, mut ph) = (0.0, 0.0f64);
        let mut cur: Vec<P> = Vec::new();
        while s <= len + ds / 2.0 {
            let (p, out) = at(s);
            let d = self.tone(p).filter(|_| self.inside(p));
            match d {
                Some(d) => {
                    let r = a * d * ph.sin();
                    let mut q = [p[0] + out[0] * r, p[1] + out[1] * r];
                    if !self.o.round {
                        q = [q[0].clamp(0.0, self.o.w), q[1].clamp(0.0, self.o.h)];
                    }
                    cur.push(q);
                }
                None => {
                    let l = thin(&std::mem::take(&mut cur), TOL);
                    self.add(l, false);
                }
            }
            if self.n + cur.len() / 2 > MAX_POINTS {
                self.out.cut_off = true;
                break;
            }
            ph += TAU / self.o.wave * (0.25 + 0.75 * d.unwrap_or(0.0)) * ds;
            s += ds;
        }
        let l = thin(&cur, TOL);
        self.add(l, false);
    }

    fn single(&mut self) {
        let dots = stipple(self);
        if dots.len() < 2 {
            return;
        }
        let tour = tour(&dots);
        self.add(tour.into_iter().map(|i| dots[i]).collect(), false);
    }
}

/// so weit darf eine Linie beim Weglassen von Punkten abweichen, mm
const TOL: f64 = 0.01;

/// Punkte weglassen, die fast auf der Geraden liegen (Douglas-Peucker)
fn thin(p: &[P], tol: f64) -> Vec<P> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut keep = vec![false; p.len()];
    keep[0] = true;
    keep[p.len() - 1] = true;
    // in Blöcken: sonst wird es bei einer Linie mit hunderttausend Punkten langsam
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < p.len() - 1 {
        let j = (i + 256).min(p.len() - 1);
        keep[j] = true;
        stack.push((i, j));
        i = j;
    }
    while let Some((i, j)) = stack.pop() {
        let (a, b) = (p[i], p[j]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = hypot2(dx, dy);
        let (mut worst, mut at) = (tol, 0);
        for (k, q) in p.iter().enumerate().take(j).skip(i + 1) {
            let e = if l < 1e-12 { hypot2(q[0] - a[0], q[1] - a[1]) } else { ((q[0] - a[0]) * dy - (q[1] - a[1]) * dx).abs() / l };
            if e > worst {
                (worst, at) = (e, k);
            }
        }
        if at > 0 {
            keep[at] = true;
            stack.push((i, at));
            stack.push((at, j));
        }
    }
    p.iter().zip(keep).filter(|x| x.1).map(|x| *x.0).collect()
}

/// Punkte, die im Dunkeln dichter liegen: gewichtete Voronoi-Zellen auf einem Raster (Lloyd), wie bei Punktierungen
fn stipple(r: &Run) -> Vec<P> {
    let o = r.o;
    let n = o.dots.clamp(10, MAX_DOTS);
    // Raster mit etwa 40 Zellen je Punkt, höchstens 600 000
    let cells = (n as f64 * 40.0).clamp(20_000.0, 600_000.0);
    let nx = ((cells * o.w / o.h).sqrt().round() as usize).clamp(16, 4000);
    let ny = ((cells * o.h / o.w).sqrt().round() as usize).clamp(16, 4000);
    let (cx, cy) = (o.w / nx as f64, o.h / ny as f64);
    let mut ink = vec![0.0f64; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let p = [(i as f64 + 0.5) * cx, (j as f64 + 0.5) * cy];
            if r.inside(p) {
                // Linien decken stärker als Punkte: mit dem Quadrat bleiben helle Flächen hell
                ink[j * nx + i] = r.tone(p).map_or(0.0, |d| d * d);
            }
        }
    }
    let sum: f64 = ink.iter().sum();
    if sum < 1e-9 {
        return Vec::new();
    }
    // Start: Fehlerverteilung über das Raster, damit gleich ungefähr richtig viele da sind
    let per = sum / n as f64;
    let mut pts: Vec<P> = Vec::with_capacity(n + 16);
    let mut err = vec![0.0f64; nx + 2];
    let mut next = vec![0.0f64; nx + 2];
    for j in 0..ny {
        let mut carry = 0.0;
        for t in 0..nx {
            let i = if j % 2 == 0 { t } else { nx - 1 - t };
            let v = ink[j * nx + i] / per + carry + err[i + 1];
            let on = v >= 0.5;
            let e = v - if on { 1.0 } else { 0.0 };
            if on && pts.len() < MAX_DOTS {
                pts.push([(i as f64 + 0.5) * cx, (j as f64 + 0.5) * cy]);
            }
            carry = e * 0.45;
            next[i + 1] += e * 0.35;
            let side = if j % 2 == 0 { i } else { i + 2 };
            next[side] += e * 0.2;
        }
        std::mem::swap(&mut err, &mut next);
        next.fill(0.0);
    }
    for _ in 0..12 {
        let g = Grid::new(&pts, o.w, o.h);
        let mut acc = vec![[0.0f64; 3]; pts.len()];
        let mut near = 0usize;
        for j in 0..ny {
            for i in 0..nx {
                let k = ink[j * nx + i];
                if k <= 0.0 {
                    continue;
                }
                let p = [(i as f64 + 0.5) * cx, (j as f64 + 0.5) * cy];
                near = g.nearest(&pts, p, near);
                let a = &mut acc[near];
                a[0] += p[0] * k;
                a[1] += p[1] * k;
                a[2] += k;
            }
        }
        for (p, a) in pts.iter_mut().zip(&acc) {
            if a[2] > 0.0 {
                *p = [a[0] / a[2], a[1] / a[2]];
            }
        }
    }
    pts.dedup();
    pts
}

/// Punkte in Kästchen, für „welcher ist am nächsten“
struct Grid {
    size: f64,
    nx: usize,
    ny: usize,
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Grid {
    fn new(p: &[P], w: f64, h: f64) -> Self {
        let size = (w * h / p.len().max(1) as f64 * 2.0).sqrt().max(1e-6);
        let nx = ((w / size) as usize + 1).min(4000);
        let ny = ((h / size) as usize + 1).min(4000);
        let mut g = Grid { size, nx, ny, start: vec![0; nx * ny + 1], list: vec![0; p.len()] };
        for q in p {
            let c = g.cell(*q);
            g.start[c.1 * nx + c.0 + 1] += 1;
        }
        for i in 0..nx * ny {
            g.start[i + 1] += g.start[i];
        }
        let mut at = g.start.clone();
        for (i, q) in p.iter().enumerate() {
            let c = g.cell(*q);
            let k = &mut at[c.1 * nx + c.0];
            g.list[*k as usize] = i as u32;
            *k += 1;
        }
        g
    }
    fn cell(&self, p: P) -> (usize, usize) {
        (((p[0] / self.size).max(0.0) as usize).min(self.nx - 1), ((p[1] / self.size).max(0.0) as usize).min(self.ny - 1))
    }
    /// Punkte im Ring `r` um die Zelle
    fn ring(&self, c: (usize, usize), r: usize, f: &mut dyn FnMut(usize)) {
        let (cx, cy, r) = (c.0 as i64, c.1 as i64, r as i64);
        for y in (cy - r).max(0)..=(cy + r).min(self.ny as i64 - 1) {
            let edge = (y - cy).abs() == r;
            let mut x = cx - r;
            while x <= cx + r {
                if x >= 0 && x < self.nx as i64 {
                    let k = y as usize * self.nx + x as usize;
                    for &i in &self.list[self.start[k] as usize..self.start[k + 1] as usize] {
                        f(i as usize);
                    }
                }
                x += if edge || r == 0 { 1 } else { 2 * r };
            }
        }
    }
    fn nearest(&self, p: &[P], q: P, guess: usize) -> usize {
        let d2 = |i: usize| (p[i][0] - q[0]).powi(2) + (p[i][1] - q[1]).powi(2);
        let c = self.cell(q);
        let (mut best, mut at) = (d2(guess), guess);
        for r in 0..self.nx.max(self.ny) {
            // näher als dieser Ring kommt keiner mehr
            if r > 0 && ((r - 1) as f64 * self.size).powi(2) > best {
                break;
            }
            self.ring(c, r, &mut |i| {
                let d = d2(i);
                if d < best || (d == best && i < at) {
                    (best, at) = (d, i);
                }
            });
        }
        at
    }
}

/// kurzer Weg durch alle Punkte: erst immer zum nächsten, dann 2-opt und Or-opt mit den Nachbarn, zuletzt Kreuzungen lösen
fn tour(p: &[P]) -> Vec<usize> {
    let n = p.len();
    let (w, h) = p.iter().fold((0.0f64, 0.0f64), |a, q| (a.0.max(q[0]), a.1.max(q[1])));
    let g = Grid::new(p, w.max(1e-6), h.max(1e-6));
    let d = |a: usize, b: usize| hypot2(p[a][0] - p[b][0], p[a][1] - p[b][1]);
    // zehn nächste Nachbarn je Punkt
    let near: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut l: Vec<(f64, usize)> = Vec::new();
            let c = g.cell(p[i]);
            for r in 0..g.nx.max(g.ny) {
                if l.len() >= 10 {
                    l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                    if r > 0 && (r - 1) as f64 * g.size > l[9].0 {
                        break;
                    }
                }
                g.ring(c, r, &mut |k| {
                    if k != i {
                        l.push((d(i, k), k));
                    }
                });
            }
            l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            l.truncate(10);
            l.into_iter().map(|x| x.1).collect()
        })
        .collect();
    // Start links unten, immer zum nächsten freien
    let mut free = vec![true; n];
    let mut t: Vec<usize> = Vec::with_capacity(n);
    let mut at = (0..n).min_by(|&a, &b| (p[a][0] + p[a][1]).total_cmp(&(p[b][0] + p[b][1]))).unwrap_or(0);
    let mut open: Vec<u32> = g.start.windows(2).map(|w| w[1] - w[0]).collect();
    loop {
        free[at] = false;
        t.push(at);
        let c = g.cell(p[at]);
        open[c.1 * g.nx + c.0] -= 1;
        if t.len() == n {
            break;
        }
        let mut best = near[at].iter().copied().find(|&k| free[k]).map(|k| (d(at, k), k));
        if best.is_none() {
            for r in 0..g.nx.max(g.ny) {
                if let Some((b, _)) = best {
                    if r > 0 && (r - 1) as f64 * g.size > b {
                        break;
                    }
                }
                g.ring(c, r, &mut |k| {
                    if free[k] && best.is_none_or(|b| d(at, k) < b.0) {
                        best = Some((d(at, k), k));
                    }
                });
            }
        }
        match best {
            Some((_, k)) => at = k,
            None => break,
        }
    }
    let mut pos = vec![0usize; n];
    t.iter().enumerate().for_each(|(i, &k)| pos[k] = i);
    let turn = |t: &mut Vec<usize>, pos: &mut Vec<usize>, a: usize, b: usize| {
        t[a..=b].reverse();
        for i in a..=b {
            pos[t[i]] = i;
        }
    };
    let mut better = true;
    let mut rounds = 0;
    while better && rounds < 60 {
        better = false;
        rounds += 1;
        for a in 0..n {
            for &b in &near[a] {
                // Kante a→a' und b→b' durch a→b und a'→b' ersetzen
                let (i, j) = (pos[a].min(pos[b]), pos[a].max(pos[b]));
                if j + 1 < n && j > i + 1 {
                    let gain = d(t[i], t[i + 1]) + d(t[j], t[j + 1]) - d(t[i], t[j]) - d(t[i + 1], t[j + 1]);
                    if gain > 1e-9 {
                        turn(&mut t, &mut pos, i + 1, j);
                        better = true;
                        continue;
                    }
                }
                if i > 0 && j > i + 1 {
                    let gain = d(t[i - 1], t[i]) + d(t[j - 1], t[j]) - d(t[i - 1], t[j - 1]) - d(t[i], t[j]);
                    if gain > 1e-9 {
                        turn(&mut t, &mut pos, i, j - 1);
                        better = true;
                    }
                }
            }
            // einen Punkt an eine bessere Stelle setzen (Or-opt)
            let i = pos[a];
            if i > 0 && i + 1 < n {
                let gain = d(t[i - 1], a) + d(a, t[i + 1]) - d(t[i - 1], t[i + 1]);
                let spot = near[a]
                    .iter()
                    .flat_map(|&b| [pos[b], pos[b].wrapping_sub(1)])
                    .filter(|&k| k < n - 1 && k != i && k + 1 != i)
                    .map(|k| (d(t[k], a) + d(a, t[k + 1]) - d(t[k], t[k + 1]), k))
                    .min_by(|x, y| x.0.total_cmp(&y.0));
                if let Some((cost, k)) = spot.filter(|s| s.0 < gain - 1e-9) {
                    let _ = cost;
                    if k > i {
                        t[i..=k].rotate_left(1);
                    } else {
                        t[k + 1..=i].rotate_right(1);
                    }
                    for x in i.min(k)..=i.max(k) {
                        pos[t[x]] = x;
                    }
                    better = true;
                }
            }
        }
    }
    uncross(p, &mut t);
    t
}

fn crosses(a: P, b: P, c: P, d: P) -> bool {
    let s = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    s(a, b, c) * s(a, b, d) < 0.0 && s(c, d, a) * s(c, d, b) < 0.0
}

/// übrige Kreuzungen auflösen: das Stück dazwischen umdrehen, dabei wird der Weg immer kürzer
fn uncross(p: &[P], t: &mut [usize]) {
    for _ in 0..200 {
        let mut any = false;
        // Kanten nach x sortiert: nur überlappende werden verglichen
        let mut e: Vec<(f64, f64, usize)> = (0..t.len() - 1).map(|i| (p[t[i]][0].min(p[t[i + 1]][0]), p[t[i]][0].max(p[t[i + 1]][0]), i)).collect();
        e.sort_by(|a, b| a.0.total_cmp(&b.0));
        'all: for a in 0..e.len() {
            for b in a + 1..e.len() {
                if e[b].0 > e[a].1 {
                    break;
                }
                let (i, j) = (e[a].2.min(e[b].2), e[a].2.max(e[b].2));
                if j > i + 1 && crosses(p[t[i]], p[t[i + 1]], p[t[j]], p[t[j + 1]]) {
                    t[i + 1..=j].reverse();
                    any = true;
                    break 'all;
                }
            }
        }
        if !any {
            return;
        }
    }
}

pub fn run(dark: Dark, o: &Opts) -> Lines {
    let ok = [o.w, o.h, o.gap, o.wave].iter().all(|v| v.is_finite() && *v > 0.0) && o.pen >= 0.0;
    if !ok || o.w > 5000.0 || o.h > 5000.0 {
        return Lines::default();
    }
    let mut r = Run { o, dark, out: Lines::default(), n: 0 };
    match o.kind {
        Kind::Waves => r.waves(),
        Kind::Circles => r.circles(),
        Kind::Spiral => r.spiral(),
        Kind::Single => r.single(),
    }
    r.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(kind: Kind) -> Opts {
        Opts { kind, w: 80.0, h: 60.0, gap: 2.0, pen: 0.2, wave: 1.5, angle: 0.0, dots: 1500, white: 0.0, round: false }
    }
    /// links weiß, rechts schwarz
    fn ramp(x: f64, _: f64) -> f64 {
        x / 80.0
    }
    fn all(l: &Lines) -> impl Iterator<Item = &P> {
        l.paths.iter().flat_map(|p| &p.0)
    }

    #[test]
    fn neighbours_never_touch_and_dark_swings_more() {
        let o = opts(Kind::Waves);
        let l = run(&ramp, &o);
        // 60 mm hoch, alle 2 mm eine Zeile: 30, die erste 1 mm über dem Rand
        assert_eq!((l.paths.len(), l.paths[0].1), (30, false));
        for (k, (p, _)) in l.paths.iter().enumerate() {
            let y = 1.0 + 2.0 * k as f64;
            let off = |a: f64, b: f64| p.iter().filter(|q| q[0] >= a && q[0] <= b).map(|q| (q[1] - y).abs()).fold(0.0, f64::max);
            // (2 − 0,2) / 2 · 0,95 = 0,855: Abstand zweier Striche mindestens 2 − 2 · 0,855 − 0,2 = 0,09 mm
            assert!(off(0.0, 80.0) <= 0.855 + 1e-9 && off(70.0, 80.0) > 0.75 && off(0.0, 4.0) < 0.25, "{k}");
        }
        // abwechselnd hin und her
        assert!(l.paths[0].0[0][0] < 1.0 && l.paths[1].0[0][0] > 79.0);
        assert!(!l.cut_off && l.length > 30.0 * 80.0);
    }

    #[test]
    fn circles_close_and_the_spiral_is_one_line() {
        let mut o = opts(Kind::Circles);
        o.round = true;
        let l = run(&|_, _| 0.7, &o);
        // Radius 30, Kreise bei 2, 4 … 28 mm
        assert_eq!(l.paths.len(), 14);
        for (k, (p, closed)) in l.paths.iter().enumerate() {
            let r = 2.0 * (k + 1) as f64;
            assert!(*closed && p.iter().all(|q| (hypot2(q[0] - 40.0, q[1] - 30.0) - r).abs() <= 0.856), "{k}");
            // kein Sprung an der Naht
            let (a, b) = (p[0], p[p.len() - 1]);
            assert!(hypot2(a[0] - b[0], a[1] - b[1]) < 0.8, "{k}");
        }
        o.kind = Kind::Spiral;
        let l = run(&|_, _| 0.7, &o);
        assert_eq!(l.paths.len(), 1);
        assert!(all(&l).all(|q| hypot2(q[0] - 40.0, q[1] - 30.0) <= 30.0));
        // ohne „rund“ bis in die Ecken, aber nie über den Rand
        o.round = false;
        let l = run(&|_, _| 0.7, &o);
        assert!(all(&l).all(|q| q[0] >= 0.0 && q[0] <= 80.0 && q[1] >= 0.0 && q[1] <= 60.0) && all(&l).any(|q| q[0] < 2.0 && q[1] < 2.0));
    }

    #[test]
    fn white_stays_empty() {
        for kind in [Kind::Waves, Kind::Circles, Kind::Spiral, Kind::Single] {
            let mut o = opts(kind);
            o.white = 0.25;
            let l = run(&ramp, &o);
            // heller als 25 % heißt links von 20 mm (eine Schrittweite Spiel); die eine Linie hat dort keine Punkte
            assert!(!l.paths.is_empty() && all(&l).all(|q| q[0] > 19.0), "{kind:?}");
        }
        for kind in [Kind::Waves, Kind::Circles, Kind::Spiral, Kind::Single] {
            let mut o = opts(kind);
            o.white = 0.1;
            assert_eq!(run(&|_, _| 0.0, &o), Lines::default());
        }
    }

    #[test]
    fn one_line_follows_the_picture_without_crossing_itself() {
        let o = opts(Kind::Single);
        let l = run(&ramp, &o);
        assert_eq!(l.paths.len(), 1);
        let p = &l.paths[0].0;
        assert!((p.len() as f64 - 1500.0).abs() < 75.0, "{}", p.len());
        // Tinte ~ Dunkelheit²: rechts der Mitte liegen 7/8 der Punkte
        let right = p.iter().filter(|q| q[0] > 40.0).count() as f64 / p.len() as f64;
        assert!((right - 0.875).abs() < 0.02, "{right}");
        for i in 0..p.len() - 1 {
            for j in i + 2..p.len() - 1 {
                assert!(!crosses(p[i], p[i + 1], p[j], p[j + 1]), "{i} {j}");
            }
        }
        assert_eq!(run(&ramp, &o), l);
    }

    #[test]
    fn odd_values_give_nothing_or_stop() {
        for f in [|o: &mut Opts| o.gap = 0.0, |o: &mut Opts| o.w = f64::NAN, |o: &mut Opts| o.wave = -1.0, |o: &mut Opts| o.h = 1e9] {
            let mut o = opts(Kind::Waves);
            f(&mut o);
            assert_eq!(run(&ramp, &o), Lines::default());
        }
        let mut o = opts(Kind::Spiral);
        (o.w, o.h, o.gap, o.wave) = (2000.0, 2000.0, 0.3, 0.2);
        assert!(run(&|_, _| 0.9, &o).cut_off);
    }
}
