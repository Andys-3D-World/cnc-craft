//! BILD FARBIG NACHZEICHNEN – aus jeder Farbe eines Bildes wird eine eigene Form (Logo, Zeichnung, Aufkleber).
//!
//! 1. `prepare`: Farben des Bildes sammeln (k-means über ein grobes Farbraster, Lab). Gezählt werden nur ruhige Stellen; die
//!    weichgezeichneten Ränder zwischen zwei Farben wären sonst eigene Farben.
//! 2. `segment`: auf die gewünschte Anzahl zusammenlegen, jeden Bildpunkt einer Farbe zuordnen (Randpunkte nur einer Farbe,
//!    die direkt daneben liegt), kleine Flecken an den Nachbarn geben.
//! 3. `Net`: Grenzen zwischen den Farben als Linien-Netz. Jede Grenze wird EINMAL geglättet und von beiden Seiten benutzt:
//!    So passen die Formen ohne Lücke und ohne Überdeckung aneinander.
//! 4. `Net::rings`: geschlossene Umrisse einer Farbe oder mehrerer Farben zusammen (für Schichten übereinander).
//!
//! Bildpunkte mit Y nach unten; Durchsichtiges gehört zu keiner Farbe (`NONE`).
use crate::imagetrace::{dp, simplify_closed};
use crate::importplt::Pt;
use std::collections::{HashMap, HashSet};

pub const NONE: u8 = 255;
pub const MAX_COLORS: usize = 12;
/// so viele Farben werden höchstens gesammelt, bevor zusammengelegt wird
const SEEDS: usize = 32;
/// Farbabstand (Lab): ab hier ist eine Stelle ein Übergang und keine ruhige Fläche
const FLAT: f32 = 8.0;
/// ab diesem Abstand sind zwei Farben für die Automatik verschieden
const DIFFERENT: f64 = 15.0;
/// kleinere Anteile zählen für die Automatik nicht als eigene Farbe
const TINY: f64 = 0.002;

type V3 = [f32; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Color {
    pub rgb: [u8; 3],
    /// Anteil am ganzen Bild (0 … 1)
    pub share: f64,
}

#[derive(Clone, Copy, Debug)]
struct Cluster {
    lab: [f64; 3],
    rgb: [f64; 3],
    n: f64,
}

/// Bild mit seinen Farben; einmal je Bild gerechnet
pub struct Prep {
    pub w: usize,
    pub h: usize,
    rgb: Vec<[u8; 3]>,
    lab: Vec<V3>,
    clear: Vec<bool>,
    flat: Vec<bool>,
    clusters: Vec<Cluster>,
    /// vorgeschlagene Anzahl Farben
    pub auto: usize,
}

pub struct Labels {
    pub w: usize,
    pub h: usize,
    pub of: Vec<u8>,
    pub colors: Vec<Color>,
    /// Farbe, die fast den ganzen Bildrand einnimmt
    pub background: Option<usize>,
}

fn lab(c: [f64; 3]) -> [f64; 3] {
    let l = c.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let f = |t: f64| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    let x = f((0.4124 * l[0] + 0.3576 * l[1] + 0.1805 * l[2]) / 0.95047);
    let y = f(0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]);
    let z = f((0.0193 * l[0] + 0.1192 * l[1] + 0.9505 * l[2]) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}
fn d2(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}
fn d2f(a: &V3, b: &V3) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// RGBA-Bild (je Punkt 4 Bytes) vorbereiten
pub fn prepare(px: &[u8], w: usize, h: usize) -> Prep {
    let n = w * h;
    let mut p = Prep { w, h, rgb: vec![[0; 3]; n], lab: vec![[0.0; 3]; n], clear: vec![false; n], flat: vec![false; n], clusters: vec![], auto: 1 };
    let mut last = ([1u8, 2, 3], lab([1.0, 2.0, 3.0]).map(|v| v as f32));
    for (i, q) in px.chunks_exact(4).take(n).enumerate() {
        p.clear[i] = q[3] < 128;
        let c = [q[0], q[1], q[2]];
        if c != last.0 {
            last = (c, lab(c.map(f64::from)).map(|v| v as f32));
        }
        (p.rgb[i], p.lab[i]) = last;
    }
    let mut calm = 0;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let near = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)];
            p.flat[i] = !p.clear[i] && near.into_iter().flatten().all(|j| p.clear[j] || d2f(&p.lab[i], &p.lab[j]) < FLAT * FLAT);
            calm += usize::from(p.flat[i]);
        }
    }
    let solid = p.clear.iter().filter(|c| !**c).count();
    // stark gekörntes Foto: fast nichts ist ruhig, dann zählt alles
    if calm * 7 < solid {
        for i in 0..n {
            p.flat[i] = !p.clear[i];
        }
    }
    p.clusters = collect(&p);
    p.auto = auto(&p.clusters);
    p
}

/// häufige Farben des Bildes: grobes Raster (5 Bit je Kanal), dann k-means
fn collect(p: &Prep) -> Vec<Cluster> {
    let mut bins: Vec<Cluster> = vec![Cluster { lab: [0.0; 3], rgb: [0.0; 3], n: 0.0 }; 1 << 15];
    for i in (0..p.rgb.len()).filter(|&i| p.flat[i]) {
        let c = p.rgb[i];
        let b = &mut bins[(c[0] as usize >> 3) << 10 | (c[1] as usize >> 3) << 5 | c[2] as usize >> 3];
        b.n += 1.0;
        for k in 0..3 {
            b.rgb[k] += c[k] as f64;
            b.lab[k] += p.lab[i][k] as f64;
        }
    }
    bins.retain(|b| b.n > 0.0);
    for b in &mut bins {
        b.rgb = b.rgb.map(|v| v / b.n);
        b.lab = b.lab.map(|v| v / b.n);
    }
    let Some(first) = bins.iter().copied().reduce(|a, b| if b.n > a.n { b } else { a }) else { return vec![] };
    // Anfang: häufigste Farbe, danach immer die, die weit weg und häufig ist
    let mut seeds = vec![first.lab];
    let mut far: Vec<f64> = bins.iter().map(|b| d2(&b.lab, &first.lab)).collect();
    while seeds.len() < SEEDS {
        let (mut best, mut at) = (0.0, 0);
        for (i, b) in bins.iter().enumerate() {
            let v = far[i] * b.n.sqrt();
            if v > best {
                (best, at) = (v, i);
            }
        }
        if best <= 0.0 || far[at] < 9.0 && seeds.len() > MAX_COLORS {
            break;
        }
        let s = bins[at].lab;
        seeds.push(s);
        for (f, b) in far.iter_mut().zip(&bins) {
            *f = f.min(d2(&b.lab, &s));
        }
    }
    let mut out: Vec<Cluster> = vec![];
    for _ in 0..10 {
        let mut sum = vec![Cluster { lab: [0.0; 3], rgb: [0.0; 3], n: 0.0 }; seeds.len()];
        for b in &bins {
            let k = (0..seeds.len()).min_by(|&a, &c| d2(&b.lab, &seeds[a]).total_cmp(&d2(&b.lab, &seeds[c]))).unwrap_or(0);
            sum[k].n += b.n;
            for i in 0..3 {
                sum[k].lab[i] += b.lab[i] * b.n;
                sum[k].rgb[i] += b.rgb[i] * b.n;
            }
        }
        out = sum.into_iter().filter(|c| c.n > 0.0).map(|c| Cluster { lab: c.lab.map(|v| v / c.n), rgb: c.rgb.map(|v| v / c.n), n: c.n }).collect();
        seeds = out.iter().map(|c| c.lab).collect();
    }
    out
}

/// das Paar, das beim Zusammenlegen am wenigsten ändert (Ward)
fn cheapest(c: &[Cluster]) -> Option<(usize, usize)> {
    let mut best = (f64::MAX, None);
    for a in 0..c.len() {
        for b in a + 1..c.len() {
            let v = c[a].n * c[b].n / (c[a].n + c[b].n) * d2(&c[a].lab, &c[b].lab);
            if v < best.0 {
                best = (v, Some((a, b)));
            }
        }
    }
    best.1
}
fn merge(c: &mut Vec<Cluster>, a: usize, b: usize) {
    let (x, y) = (c[a], c.remove(b));
    let n = x.n + y.n;
    let mix = |p: [f64; 3], q: [f64; 3]| [0, 1, 2].map(|i| (p[i] * x.n + q[i] * y.n) / n);
    c[a] = Cluster { lab: mix(x.lab, y.lab), rgb: mix(x.rgb, y.rgb), n };
}
fn auto(all: &[Cluster]) -> usize {
    let mut c = all.to_vec();
    let total: f64 = c.iter().map(|q| q.n).sum();
    while let Some((a, b)) = cheapest(&c) {
        if c.len() <= MAX_COLORS && d2(&c[a].lab, &c[b].lab).sqrt() >= DIFFERENT && c[a].n.min(c[b].n) >= TINY * total {
            break;
        }
        merge(&mut c, a, b);
    }
    c.len().max(1)
}

/// Abstand (RGB) eines Punktes zur Strecke zwischen zwei Farben, dazu welche näher ist
fn on_mix(p: &V3, a: &V3, b: &V3) -> (f32, bool) {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = ab.iter().map(|v| v * v).sum::<f32>();
    let t = if l > 0.0 { ((0..3).map(|i| (p[i] - a[i]) * ab[i]).sum::<f32>() / l).clamp(0.0, 1.0) } else { 0.0 };
    let q = [a[0] + ab[0] * t, a[1] + ab[1] * t, a[2] + ab[2] * t];
    (d2f(p, &q).sqrt(), t > 0.5)
}

/// Jeden Bildpunkt einer von `n` Farben zuordnen; Flecken unter `min_area` Punkten gehen an den Nachbarn
pub fn segment(p: &Prep, n: usize, min_area: usize) -> Labels {
    let mut c = p.clusters.clone();
    while c.len() > n.clamp(1, MAX_COLORS) {
        let Some((a, b)) = cheapest(&c) else { break };
        merge(&mut c, a, b);
    }
    c.sort_by(|a, b| b.n.total_cmp(&a.n));
    let (w, h) = (p.w, p.h);
    let labs: Vec<V3> = c.iter().map(|q| q.lab.map(|v| v as f32)).collect();
    let rgbs: Vec<V3> = c.iter().map(|q| q.rgb.map(|v| v as f32)).collect();
    let nearest = |i: usize| (0..labs.len()).min_by(|&a, &b| d2f(&p.lab[i], &labs[a]).total_cmp(&d2f(&p.lab[i], &labs[b]))).map_or(NONE, |k| k as u8);
    let mut of: Vec<u8> = (0..w * h).map(|i| if p.clear[i] { NONE } else if p.flat[i] { nearest(i) } else { NONE - 1 }).collect();
    let calm = of.clone();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if of[i] != NONE - 1 {
                continue;
            }
            // Randpunkt: Mischung aus zwei Farben, die gleich daneben liegen? Dann gehört er zur näheren
            let mut near = [false; MAX_COLORS];
            for v in y.saturating_sub(2)..(y + 3).min(h) {
                for u in x.saturating_sub(2)..(x + 3).min(w) {
                    if let Some(k) = near.get_mut(calm[v * w + u] as usize) {
                        *k = true;
                    }
                }
            }
            let me = p.rgb[i].map(f32::from);
            let mut best = (40.0f32, None);
            for a in (0..rgbs.len()).filter(|&a| near[a]) {
                for b in (a..rgbs.len()).filter(|&b| near[b]) {
                    let (d, second) = on_mix(&me, &rgbs[a], &rgbs[b]);
                    if d < best.0 {
                        best = (d, Some(if second { b } else { a }));
                    }
                }
            }
            of[i] = best.1.map_or_else(|| nearest(i), |k| k as u8);
        }
    }
    drop_specks(&mut of, w, h, min_area);
    let total = (w * h).max(1) as f64;
    let mut count = vec![0usize; c.len()];
    of.iter().for_each(|&k| {
        if let Some(q) = count.get_mut(k as usize) {
            *q += 1;
        }
    });
    let mut rim = vec![0usize; c.len()];
    let mut len = 0usize;
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                len += 1;
                if let Some(q) = rim.get_mut(of[y * w + x] as usize) {
                    *q += 1;
                }
            }
        }
    }
    let background = (0..c.len()).find(|&k| rim[k] * 2 > len);
    let colors = c.iter().zip(&count).map(|(c, n)| Color { rgb: c.rgb.map(|v| v.round().clamp(0.0, 255.0) as u8), share: *n as f64 / total }).collect();
    Labels { w, h, of, colors, background }
}

/// Kleines Bild: wie viele feine Punkte je Bildpunkt sinnvoll sind (1 = groß genug)
pub fn fine_steps(w: usize, h: usize) -> usize {
    1000usize.div_ceil(w.max(h).max(1)).clamp(1, 6)
}

/// Grenzen in kleinen Bildern genauer legen: Jeder Bildpunkt wird in k × k Punkte geteilt. Wie viel ein weicher Randpunkt von
/// beiden Farben hat, verrät, wo die Kante in ihm liegt. Das Ergebnis ist k-mal so breit und hoch
pub fn refine(p: &Prep, l: &Labels, k: usize) -> Labels {
    let (w, h) = (l.w * k, l.h * k);
    let rgbs: Vec<V3> = l.colors.iter().map(|c| c.rgb.map(f32::from)).collect();
    let mut of = vec![NONE; w * h];
    for y in 0..l.h {
        for x in 0..l.w {
            let me = l.of[y * l.w + x];
            let mut near = [false; MAX_COLORS];
            let (mut clear, mut same) = (false, true);
            for v in y.saturating_sub(1)..(y + 2).min(l.h) {
                for u in x.saturating_sub(1)..(x + 2).min(l.w) {
                    let q = l.of[v * l.w + u];
                    same &= q == me;
                    clear |= q == NONE;
                    if let Some(n) = near.get_mut(q as usize) {
                        *n = true;
                    }
                }
            }
            for j in 0..k {
                for i in 0..k {
                    let at = (y * k + j) * w + x * k + i;
                    if same {
                        of[at] = me;
                        continue;
                    }
                    // Farbe an dieser Stelle zwischen den vier nächsten Bildpunkt-Mitten
                    let f = |v: usize, q: usize, m: usize| {
                        let c = (v as f32 + (q as f32 + 0.5) / k as f32 - 0.5).clamp(0.0, (m - 1) as f32);
                        let a = c.floor() as usize;
                        (a, (a + 1).min(m - 1), c - a as f32)
                    };
                    let ((x0, x1, fx), (y0, y1, fy)) = (f(x, i, l.w), f(y, j, l.h));
                    let (mut sum, mut full) = ([0f32; 3], 0f32);
                    for (u, v, g) in [(x0, y0, (1.0 - fx) * (1.0 - fy)), (x1, y0, fx * (1.0 - fy)), (x0, y1, (1.0 - fx) * fy), (x1, y1, fx * fy)] {
                        let n = v * l.w + u;
                        if !p.clear[n] {
                            full += g;
                            (0..3).for_each(|c| sum[c] += g * p.rgb[n][c] as f32);
                        }
                    }
                    if clear && full < 0.5 || full <= 0.0 {
                        of[at] = if clear { NONE } else { me };
                        continue;
                    }
                    let c = sum.map(|v| v / full);
                    let mut best = (f32::MAX, me);
                    for a in (0..rgbs.len()).filter(|&a| near[a]) {
                        for b in (a..rgbs.len()).filter(|&b| near[b]) {
                            let (d, second) = on_mix(&c, &rgbs[a], &rgbs[b]);
                            if d < best.0 {
                                best = (d, if second { b } else { a } as u8);
                            }
                        }
                    }
                    of[at] = best.1;
                }
            }
        }
    }
    // einzelne feine Punkte an Ecken, an denen drei Farben zusammenkommen
    drop_specks(&mut of, w, h, k * k);
    Labels { w, h, of, colors: l.colors.clone(), background: l.background }
}

/// zusammenhängende Flecken unter `min` Punkten bekommen die Farbe, an die sie am meisten grenzen
fn drop_specks(of: &mut [u8], w: usize, h: usize, min: usize) {
    for _ in 0..4 {
        let mut comp = vec![u32::MAX; of.len()];
        let mut todo: Vec<usize> = vec![];
        let mut small: Vec<Vec<usize>> = vec![];
        let mut id = 0u32;
        for s in 0..of.len() {
            if comp[s] != u32::MAX {
                continue;
            }
            comp[s] = id;
            todo.push(s);
            let (mut size, mut cells) = (0usize, vec![]);
            while let Some(i) = todo.pop() {
                size += 1;
                if size < min {
                    cells.push(i);
                }
                for j in around(i, w, h).into_iter().flatten() {
                    if comp[j] == u32::MAX && of[j] == of[i] {
                        comp[j] = id;
                        todo.push(j);
                    }
                }
            }
            if size < min {
                small.push(cells);
            }
            id += 1;
        }
        if small.is_empty() {
            return;
        }
        small.sort_by_key(Vec::len);
        for cells in small {
            let mut touch = [0u32; 256];
            for &i in &cells {
                for j in around(i, w, h).into_iter().flatten().filter(|&j| comp[j] != comp[i]) {
                    touch[of[j] as usize] += 1;
                }
            }
            // bei Gleichstand die kleinere Nummer: immer dasselbe Ergebnis
            let Some(k) = (0..256usize).filter(|&k| touch[k] > 0).max_by_key(|&k| (touch[k], 256 - k)) else { continue };
            for i in cells {
                of[i] = k as u8;
            }
        }
    }
}
fn around(i: usize, w: usize, h: usize) -> [Option<usize>; 4] {
    let (x, y) = (i % w, i / w);
    [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), (y > 0).then(|| i - w), (y + 1 < h).then_some(i + w)]
}

// ------------------------------------------------------------------ Netz der Grenzen

/// Grenze zwischen zwei Knoten; in Laufrichtung liegt `left` links und `right` rechts
struct Arc {
    pts: Vec<Pt>,
    left: u8,
    right: u8,
    /// Knoten am Anfang und Ende; bei einem geschlossenen Ring ohne Knoten None
    ends: Option<(usize, usize)>,
    /// erste und letzte Richtung (0 rechts, 1 unten, 2 links, 3 oben)
    dirs: (usize, usize),
}

pub struct Net {
    arcs: Vec<Arc>,
}

impl Net {
    /// `smooth` 0 … 4: wie stark die Treppen des Bildes geglättet werden; `fine`: so viele Punkte je Bildpunkt (`refine`)
    pub fn new(l: &Labels, smooth: f64, fine: usize) -> Net {
        let (w, h) = (l.w as i64, l.h as i64);
        let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= w || y >= h { NONE } else { l.of[(y * w + x) as usize] };
        // Farben links und rechts der Kante, die in Richtung d aus der Ecke (x, y) läuft
        let sides = |x: i64, y: i64, d: usize| match d {
            0 => (at(x, y - 1), at(x, y)),
            1 => (at(x, y), at(x - 1, y)),
            2 => (at(x - 1, y), at(x - 1, y - 1)),
            _ => (at(x - 1, y - 1), at(x, y - 1)),
        };
        let has = |x: i64, y: i64, d: usize| {
            let s = sides(x, y, d);
            s.0 != s.1
        };
        let (cw, ch) = (w + 1, h + 1);
        let id = |x: i64, y: i64| (y * cw + x) as usize;
        let go = |x: i64, y: i64, d: usize| [(x + 1, y), (x, y + 1), (x - 1, y), (x, y - 1)][d];
        // jede Kante einmal: waagrechte und senkrechte je nach ihrer linken/oberen Ecke
        let edge = |x: i64, y: i64, d: usize| match d {
            0 => 2 * id(x, y),
            1 => 2 * id(x, y) + 1,
            2 => 2 * id(x - 1, y),
            _ => 2 * id(x, y - 1) + 1,
        };
        let node = |x: i64, y: i64| {
            let n = (0..4).filter(|&d| has(x, y, d)).count();
            n > 2 || n > 0 && (x == 0 || x == w) && (y == 0 || y == h)
        };
        let mut seen = vec![false; 2 * (cw * ch) as usize];
        let mut raw: Vec<(Vec<Pt>, Arc)> = vec![];
        let mut run = |sx: i64, sy: i64, d0: usize, open: bool, seen: &mut Vec<bool>| {
            let (left, right) = sides(sx, sy, d0);
            let (mut x, mut y, mut d) = (sx, sy, d0);
            let mut pts = vec![Pt { x: sx as f64, y: sy as f64 }];
            loop {
                seen[edge(x, y, d)] = true;
                (x, y) = go(x, y, d);
                pts.push(Pt { x: x as f64, y: y as f64 });
                if (x, y) == (sx, sy) && !open || node(x, y) {
                    break;
                }
                let Some(next) = (0..4).find(|&e| e != (d + 2) % 4 && has(x, y, e)) else { break };
                d = next;
            }
            raw.push((pts, Arc { pts: vec![], left, right, ends: open.then(|| (id(sx, sy), id(x, y))), dirs: (d0, d) }));
        };
        for y in 0..ch {
            for x in 0..cw {
                if node(x, y) {
                    for d in 0..4 {
                        if has(x, y, d) && !seen[edge(x, y, d)] {
                            run(x, y, d, true, &mut seen);
                        }
                    }
                }
            }
        }
        for y in 0..ch {
            for x in 0..cw {
                for d in 0..2 {
                    if has(x, y, d) && !seen[edge(x, y, d)] {
                        run(x, y, d, false, &mut seen);
                    }
                }
            }
        }
        let mids: Vec<Vec<Pt>> = raw.iter().map(|(p, a)| middles(p, a.ends.is_some())).collect();
        let mut arcs: Vec<Arc> = raw.into_iter().zip(&mids).map(|((_, a), m)| Arc { pts: soften(m, a.ends.is_some(), smooth, fine), ..a }).collect();
        // sehr schmale Stellen: geglättete Grenzen können sich dort schneiden. Diese bleiben wie im Bild
        let mut plain = vec![false; arcs.len()];
        loop {
            let bad: Vec<usize> = crossing(&arcs).into_iter().filter(|&i| !plain[i]).collect();
            if bad.is_empty() {
                break;
            }
            for i in bad {
                plain[i] = true;
                arcs[i].pts = mids[i].clone();
            }
        }
        Net { arcs }
    }

    /// geschlossene Umrisse aller Flächen, deren Farbe in `set` ist: (Punkte ohne doppelten Schluss, ist ein Loch)
    pub fn rings(&self, set: &[bool]) -> Vec<(Vec<Pt>, bool)> {
        let inside = |c: u8| set.get(c as usize).copied().unwrap_or(false);
        // Linien mit der Fläche links: (Nummer, rückwärts)
        let mut out: HashMap<usize, Vec<(usize, bool)>> = HashMap::new();
        let mut todo = vec![];
        let mut rings = vec![];
        for (i, a) in self.arcs.iter().enumerate() {
            let back = match (inside(a.left), inside(a.right)) {
                (true, false) => false,
                (false, true) => true,
                _ => continue,
            };
            match a.ends {
                None => {
                    let mut p = a.pts.clone();
                    if back {
                        p.reverse();
                    }
                    rings.push(p);
                }
                Some((s, e)) => {
                    out.entry(if back { e } else { s }).or_default().push((i, back));
                    todo.push((i, back));
                }
            }
        }
        let mut used = vec![false; self.arcs.len()];
        for (start, start_back) in todo {
            if used[start] {
                continue;
            }
            let (mut i, mut back) = (start, start_back);
            let mut p: Vec<Pt> = vec![];
            loop {
                used[i] = true;
                let a = &self.arcs[i];
                let n = a.pts.len() - 1;
                if back {
                    p.extend(a.pts[1..].iter().rev());
                } else {
                    p.extend(&a.pts[..n]);
                }
                let Some((s, e)) = a.ends else { break };
                let (at, d) = if back { (s, (a.dirs.0 + 2) % 4) } else { (e, a.dirs.1) };
                // möglichst weit links weiter: so bleibt der Umriss an derselben Fläche, auch wo zwei Ecken sich berühren
                let next = out.get(&at).into_iter().flatten().min_by_key(|(j, b)| {
                    let o = &self.arcs[*j].dirs;
                    let go = if *b { (o.1 + 2) % 4 } else { o.0 };
                    (go + 4 - (d + 3) % 4) % 4
                });
                // wieder an der ersten Linie: Umriss fertig
                let Some(&(j, b)) = next.filter(|q| !used[q.0]) else { break };
                (i, back) = (j, b);
            }
            rings.push(p);
        }
        // Fläche links, Y nach unten: außen herum läuft es gegen den Uhrzeiger, die Fläche nach der Formel ist negativ
        rings.into_iter().filter(|p| p.len() >= 3).map(|p| (area(&p) > 0.0, p)).map(|(hole, p)| (p, hole)).collect()
    }
}

pub fn area(p: &[Pt]) -> f64 {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

/// Mitten der Kanten statt der Ecken: aus Treppen werden schräge Linien. Offene Linien behalten ihre Enden
fn middles(p: &[Pt], open: bool) -> Vec<Pt> {
    let mid = p.windows(2).map(|w| Pt { x: (w[0].x + w[1].x) / 2.0, y: (w[0].y + w[1].y) / 2.0 });
    if open {
        std::iter::once(p[0]).chain(mid).chain(std::iter::once(p[p.len() - 1])).collect()
    } else {
        mid.collect()
    }
}

fn soften(m: &[Pt], open: bool, smooth: f64, fine: usize) -> Vec<Pt> {
    let mut p = m.to_vec();
    let n = p.len();
    let smooth = smooth.clamp(0.0, 4.0);
    for _ in 0..(smooth * 3.0 * fine as f64).round() as usize {
        let q = p.clone();
        for i in 0..n {
            if open && (i == 0 || i + 1 == n) {
                continue;
            }
            let (a, b) = (q[(i + n - 1) % n], q[(i + 1) % n]);
            p[i] = Pt { x: (a.x + 2.0 * q[i].x + b.x) / 4.0, y: (a.y + 2.0 * q[i].y + b.y) / 4.0 };
        }
    }
    let tol = 0.3 + 0.3 * smooth;
    let s = if open { dp(&p, tol) } else { simplify_closed(&p, tol) };
    // eine Insel muss eine Fläche bleiben, und eine Linie, die zum selben Knoten zurückkehrt, auch
    let loops = !open || (m[0].x, m[0].y) == (m[n - 1].x, m[n - 1].y);
    if loops && (s.len() < if open { 4 } else { 3 }) { m.to_vec() } else { s }
}

/// Linien, die sich mit einer anderen (oder sich selbst) schneiden oder genau aufeinander liegen
fn crossing(arcs: &[Arc]) -> Vec<usize> {
    const CELL: f64 = 8.0;
    let mut segs: Vec<(usize, Pt, Pt)> = vec![];
    let mut bad: HashSet<usize> = HashSet::new();
    let mut straight: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, a) in arcs.iter().enumerate() {
        segs.extend(a.pts.windows(2).map(|w| (i, w[0], w[1])));
        match a.ends {
            None => segs.push((i, a.pts[a.pts.len() - 1], a.pts[0])),
            Some((s, e)) if a.pts.len() == 2 => {
                if let Some(o) = straight.insert((s.min(e), s.max(e)), i) {
                    bad.extend([i, o]);
                }
            }
            _ => {}
        }
    }
    let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    let side = |a: Pt, b: Pt, c: Pt| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    for (k, (i, a, b)) in segs.iter().enumerate() {
        let c = |v: f64| (v / CELL).floor() as i32;
        for cy in c(a.y.min(b.y))..=c(a.y.max(b.y)) {
            for cx in c(a.x.min(b.x))..=c(a.x.max(b.x)) {
                // lange schräge Linie: nur Kästchen, durch die sie wirklich läuft
                let (x0, y0) = (cx as f64 * CELL, cy as f64 * CELL);
                let s = [(0.0, 0.0), (CELL, 0.0), (0.0, CELL), (CELL, CELL)].map(|(u, v)| side(*a, *b, Pt { x: x0 + u, y: y0 + v }));
                if s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0) {
                    continue;
                }
                let cell = cells.entry((cx, cy)).or_default();
                for &o in cell.iter() {
                    let (j, p, q) = segs[o as usize];
                    let e = 1e-9;
                    let (s1, s2, s3, s4) = (side(*a, *b, p), side(*a, *b, q), side(p, q, *a), side(p, q, *b));
                    if (s1 > e && s2 < -e || s1 < -e && s2 > e) && (s3 > e && s4 < -e || s3 < -e && s4 > e) {
                        bad.extend([*i, j]);
                    }
                }
                cell.push(k as u32);
            }
        }
    }
    let mut v: Vec<usize> = bad.into_iter().collect();
    v.sort_unstable();
    v
}

/// Für jede Farbe aus `on` (Reihenfolge: größte zuerst) die Umrisse: (Farbe, Ringe). `stacked`: jede Schicht reicht auch unter
/// alle Farben, die darüber liegen
pub fn layers(l: &Labels, net: &Net, on: &[bool], stacked: bool) -> Vec<(usize, Vec<(Vec<Pt>, bool)>)> {
    let mut order: Vec<usize> = (0..l.colors.len()).filter(|&k| on.get(k).copied().unwrap_or(false) && l.colors[k].share > 0.0).collect();
    order.sort_by(|&a, &b| l.colors[b].share.total_cmp(&l.colors[a].share).then(a.cmp(&b)));
    (0..order.len())
        .map(|i| {
            let mut set = vec![false; l.colors.len()];
            order[i..if stacked { order.len() } else { i + 1 }].iter().for_each(|&k| set[k] = true);
            (order[i], net.rings(&set))
        })
        .filter(|q| !q.1.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bild aus einer Funktion (x, y in Punkten), Kanten 4 × 4-fach geglättet wie in einem echten Logo
    fn paint(w: usize, h: usize, f: impl Fn(f64, f64) -> [u8; 4]) -> Vec<u8> {
        let mut out = vec![];
        for y in 0..h {
            for x in 0..w {
                let mut s = [0u32; 4];
                for k in 0..16 {
                    let c = f(x as f64 + (k % 4) as f64 / 4.0 + 0.125, y as f64 + (k / 4) as f64 / 4.0 + 0.125);
                    (0..4).for_each(|i| s[i] += c[i] as u32);
                }
                out.extend(s.map(|v| (v / 16) as u8));
            }
        }
        out
    }
    const W: [u8; 4] = [255, 255, 255, 255];
    const R: [u8; 4] = [210, 30, 30, 255];
    const B: [u8; 4] = [30, 60, 200, 255];
    const Y: [u8; 4] = [250, 210, 20, 255];
    fn total(r: &[(Vec<Pt>, bool)]) -> f64 {
        r.iter().map(|(p, hole)| if *hole { -area(p).abs() } else { area(p).abs() }).sum()
    }
    /// halb rote, halb blaue Scheibe mit gelbem Punkt in der Mitte auf Weiß
    fn logo() -> Vec<u8> {
        paint(300, 200, |x, y| {
            let r = (x - 150.0).hypot(y - 100.0);
            if r < 20.0 { Y } else if r > 80.0 { W } else if x < 150.0 { R } else { B }
        })
    }

    #[test]
    fn a_logo_gives_its_four_colours_without_the_soft_edges() {
        let p = prepare(&logo(), 300, 200);
        assert_eq!(p.auto, 4);
        let l = segment(&p, p.auto, 20);
        assert_eq!(l.background, Some(0));
        for want in [W, R, B, Y] {
            assert!(l.colors.iter().any(|c| (0..3).all(|i| (c.rgb[i] as i32 - want[i] as i32).abs() <= 3)), "{want:?} {:?}", l.colors);
        }
        let net = Net::new(&l, 1.0, 1);
        let v = layers(&l, &net, &[false, true, true, true], false);
        assert_eq!(v.len(), 3);
        // Flächen von Hand: halbe Scheibe (π·80² − π·20²) / 2 = 9425, Punkt π·20² = 1257
        for (k, r) in &v {
            let want = if l.colors[*k].rgb[1] > 150 { 1256.6 } else { 9424.8 };
            assert!((total(r) - want).abs() < want * 0.02, "{} {want}", total(r));
            assert!(r.iter().filter(|q| !q.1).count() == 1);
        }
    }

    #[test]
    fn neighbours_share_every_edge() {
        let p = prepare(&logo(), 300, 200);
        let l = segment(&p, 4, 20);
        let net = Net::new(&l, 1.0, 1);
        // alle Farben zusammen füllen das Bild genau: keine Lücke, keine Überdeckung
        let sum: f64 = layers(&l, &net, &[true; 4], false).iter().map(|q| total(&q.1)).sum();
        assert!((sum - 300.0 * 200.0).abs() < 1e-6, "{sum}");
        // jede Strecke im Inneren kommt genau zweimal vor, einmal je Richtung
        let mut n: HashMap<[u64; 4], i32> = HashMap::new();
        for (_, rings) in layers(&l, &net, &[true; 4], false) {
            for (r, _) in rings {
                for i in 0..r.len() {
                    let (a, b) = (r[i], r[(i + 1) % r.len()]);
                    let rim = |v: f64, m: f64| v == 0.0 || v == m;
                    if (a.x == b.x && rim(a.x, 300.0)) || (a.y == b.y && rim(a.y, 200.0)) {
                        continue;
                    }
                    let (s, e) = ([a.x.to_bits(), a.y.to_bits()], [b.x.to_bits(), b.y.to_bits()]);
                    let (key, v) = if s < e { ([s[0], s[1], e[0], e[1]], 1) } else { ([e[0], e[1], s[0], s[1]], -1) };
                    *n.entry(key).or_default() += v * 1000 + 1;
                }
            }
        }
        assert!(!n.is_empty() && n.values().all(|v| *v == 2), "{n:?}");
    }

    #[test]
    fn stacked_layers_reach_under_the_ones_above() {
        let p = prepare(&logo(), 300, 200);
        let l = segment(&p, 4, 20);
        let net = Net::new(&l, 1.0, 1);
        let v = layers(&l, &net, &[false, true, true, true], true);
        // unten die ganze Scheibe ohne Loch, oben nur der Punkt
        assert!((total(&v[0].1) - 20106.2).abs() < 200.0 && v[0].1.len() == 1);
        assert!((total(&v[2].1) - 1256.6).abs() < 20.0);
    }

    #[test]
    fn transparent_parts_and_thin_lines() {
        // roter Rahmen auf durchsichtig, dazu eine 2 Punkte dünne schwarze Linie auf Gelb
        let px = paint(120, 120, |x, y| {
            if !(20.0..100.0).contains(&x) || !(20.0..100.0).contains(&y) {
                [0, 0, 0, 0]
            } else if !(30.0..90.0).contains(&x) || !(30.0..90.0).contains(&y) {
                R
            } else if (59.0..61.0).contains(&y) {
                [0, 0, 0, 255]
            } else {
                Y
            }
        });
        let p = prepare(&px, 120, 120);
        // die dünne Linie hat keine ruhige Stelle, zählt also nicht als eigene Farbe; sie verschwindet nicht, sondern bekommt
        // die nächste vorhandene
        let l = segment(&p, 12, 5);
        assert_eq!(l.of[0], NONE);
        let (line, field) = (l.of[60 * 120 + 60], l.of[45 * 120 + 45]);
        assert!(line != field && line != NONE);
        let net = Net::new(&l, 1.0, 1);
        let all = layers(&l, &net, &vec![true; l.colors.len()], false);
        let sum = all.iter().map(|q| total(&q.1)).sum::<f64>();
        assert!((sum - 6400.0).abs() < 64.0, "{sum}");
    }

    #[test]
    fn specks_go_and_touching_corners_stay_apart() {
        let mut l = Labels { w: 8, h: 8, of: vec![0; 64], colors: vec![Color { rgb: [0; 3], share: 0.5 }, Color { rgb: [9; 3], share: 0.5 }], background: None };
        // zwei Felder 3 × 3, die sich nur in einer Ecke berühren
        for y in 0..3 {
            for x in 0..3 {
                l.of[(y + 1) * 8 + x + 1] = 1;
                l.of[(y + 4) * 8 + x + 4] = 1;
            }
        }
        let r = Net::new(&l, 0.0, 1).rings(&[false, true]);
        assert_eq!(r.iter().filter(|q| !q.1).count(), 2);
        let mut of = l.of.clone();
        drop_specks(&mut of, 8, 8, 10);
        assert!(of.iter().all(|k| *k == 0));
    }

    #[test]
    fn busy_pictures_never_cross_themselves() {
        // buntes Rauschen aus Wellen: viele schmale Stellen und Knoten
        let px = paint(160, 120, |x, y| {
            let v = (x * 0.31).sin() + (y * 0.27).cos() + ((x + y) * 0.17).sin() + ((x - 2.0 * y) * 0.09).cos();
            [W, R, B, Y][((v + 4.0) / 2.0 * 1.7) as usize % 4]
        });
        let p = prepare(&px, 160, 120);
        for smooth in [0.0, 1.0, 4.0] {
            let l = segment(&p, 6, 8);
            let net = Net::new(&l, smooth, 1);
            assert!(crossing(&net.arcs).is_empty(), "{smooth}");
            let sum: f64 = layers(&l, &net, &[true; 6], false).iter().map(|q| total(&q.1)).sum();
            assert!((sum - 160.0 * 120.0).abs() < 1e-6, "{smooth}: {sum}");
        }
    }

    #[test]
    fn small_pictures_get_finer_edges() {
        // Scheibe mit 12,3 Punkten Radius neben der Mitte: der Umriss darf höchstens ein Fünftel Bildpunkt danebenliegen
        let (cx, cy, rad) = (20.4, 18.7, 12.3);
        let px = paint(40, 40, |x, y| if (x - cx).hypot(y - cy) < rad { B } else { W });
        let p = prepare(&px, 40, 40);
        let k = fine_steps(40, 40);
        assert_eq!((k, fine_steps(1000, 20), fine_steps(400, 300)), (6, 1, 3));
        let l = refine(&p, &segment(&p, 2, 5), k);
        assert_eq!((l.w, l.of.len()), (240, 240 * 240));
        let v = layers(&l, &Net::new(&l, 1.0, k), &[true, true], false);
        let r = &v.iter().find(|q| l.colors[q.0].rgb[0] < 100).unwrap().1;
        assert!(r.len() == 1 && r[0].0.len() >= 16);
        for q in &r[0].0 {
            let d = (q.x / k as f64 - cx).hypot(q.y / k as f64 - cy);
            assert!((d - rad).abs() < 0.2, "{d}");
        }
    }

    #[test]
    fn odd_pictures_do_not_break() {
        for (w, h) in [(1, 1), (1, 9), (2, 2)] {
            let p = prepare(&vec![255; w * h * 4], w, h);
            let l = segment(&p, 5, 20);
            let v = layers(&l, &Net::new(&l, 1.0, 1), &[true; 5], false);
            assert_eq!(v.len(), 1);
            assert!((total(&v[0].1) - (w * h) as f64).abs() < 1e-9);
        }
        let p = prepare(&[0; 400], 10, 10);
        let l = segment(&p, 5, 20);
        assert!(l.colors.is_empty() && layers(&l, &Net::new(&l, 1.0, 1), &[], true).is_empty());
    }
}
