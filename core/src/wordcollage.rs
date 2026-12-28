//! WÖRTER-BILD: Wörter füllen eine Form, das wichtigste groß in der Mitte, die anderen kleiner darum. Entweder als Gravur
//! auf einer Platte oder als ein Stück zum Ausschneiden: Dann bekommt jeder Buchstabe kurze Stege zu seinen Nachbarn und
//! zum Rahmen, damit nichts herausfällt.
//!
//! Gepackt wird auf einem Raster (ein Bit je Zelle) mit den echten Umrissen der Wörter, darum passt ein kleines Wort auch
//! neben ein „L“. Die Umrisse kommen von außen (Großbuchstaben 10 mm hoch), hier ist keine Schrift nötig.
use crate::nameconnect::{bounds, clean_ring, union_many, Bounds, XY};
use crate::polyclip::Multi;

pub const SHAPES: [&str; 7] = ["rect", "circle", "heart", "cloud", "house", "star", "arch"];
/// weitere Umrisse aus contours.rs (Blume, Ei und Baum wie beim Deko-Aufsteller)
pub const MORE: [&str; 12] = ["flower", "clover", "sun", "leaf", "drop", "egg", "apple", "shield", "tree", "cat", "bear", "hexagon"];
pub const KINDS: [&str; 2] = ["joined", "engrave"];
/// Zellen entlang der längeren Seite
const GRID: usize = 320;
/// so viele Wörter kommen höchstens ins Bild (mit den wiederholten)
pub const MAX_PLACED: usize = 90;
pub const MAX_WORDS: usize = 40;
/// Schrifthöhe, in der die Umrisse kommen
pub const UNIT: f64 = 10.0;

#[derive(Clone, Debug, PartialEq)]
pub struct CollageOptions {
    pub shape: String,
    pub w: f64,
    pub h: f64,
    pub kind: String,
    /// Rahmen (ein Stück) bzw. freier Rand (Gravur)
    pub frame: f64,
    /// Abstand zwischen den Wörtern
    pub gap: f64,
    /// kleinste Höhe der Großbuchstaben
    pub min: f64,
    pub bridge: f64,
    /// Unterschied der Größen, 0 … 100
    pub mix: f64,
    /// Wörter auch senkrecht
    pub upright: bool,
    /// Lücken mit denselben Wörtern in klein füllen
    pub fill: bool,
    pub seed: u32,
}

/// ein Wort im Bild: linke untere Ecke seines Umrisses, Schrifthöhe, um 90° gedreht?
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub word: usize,
    pub at: XY,
    pub size: f64,
    pub up: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Collage {
    /// äußerer Umriss
    pub plate: Multi,
    pub words: Vec<Placed>,
    /// das ganze Stück (verbunden) bzw. alle Buchstaben (Gravur)
    pub area: Multi,
    /// Wörter, die nicht mehr hineinpassen
    pub left_out: Vec<usize>,
    pub links: usize,
    /// dünnster Strich der Buchstaben (geschätzt aus Fläche und Rand)
    pub thin: f64,
}

// ------------------------------------------------------------------ Raster

struct Bits {
    w: usize,
    h: usize,
    /// Wörter je Zeile
    n: usize,
    b: Vec<u64>,
}
impl Bits {
    fn new(w: usize, h: usize) -> Bits {
        let n = w / 64 + 1;
        Bits { w, h, n, b: vec![0; n * h] }
    }
    fn get(&self, x: usize, y: usize) -> bool {
        self.b[y * self.n + x / 64] >> (x % 64) & 1 == 1
    }
    /// Zellen x0 … x1 (einschließlich, außerhalb abgeschnitten) setzen
    fn span(&mut self, x0: isize, x1: isize, y: isize) {
        if y < 0 || y >= self.h as isize || x1 < 0 || x0 >= self.w as isize || x1 < x0 {
            return;
        }
        let (a, b) = (x0.max(0) as usize, (x1 as usize).min(self.w - 1));
        let row = y as usize * self.n;
        for k in a / 64..=b / 64 {
            let lo = if k == a / 64 { u64::MAX << (a % 64) } else { u64::MAX };
            let hi = if k == b / 64 { u64::MAX >> (63 - b % 64) } else { u64::MAX };
            self.b[row + k] |= lo & hi;
        }
    }
    /// Kreis aus Zellen
    fn dot(&mut self, x: isize, y: isize, r: isize) {
        for dy in -r..=r {
            let dx = ((r * r - dy * dy) as f64).sqrt() as isize;
            self.span(x - dx, x + dx, y + dy);
        }
    }
    /// liegt `m` mit seiner Ecke auf (x, y) ganz auf freien Zellen?
    fn free(&self, m: &Bits, order: &[usize], x: usize, y: usize) -> bool {
        if x + m.w > self.w || y + m.h > self.h {
            return false;
        }
        let (k0, s) = (x / 64, x % 64);
        order.iter().all(|&r| {
            let (mine, row) = (&m.b[r * m.n..(r + 1) * m.n], (y + r) * self.n + k0);
            let mut carry = 0;
            for (k, &v) in mine.iter().enumerate() {
                let part = v << s | carry;
                carry = if s > 0 { v >> (64 - s) } else { 0 };
                if part != 0 && self.b[row + k] & part != 0 {
                    return false;
                }
            }
            carry == 0 || self.b[row + mine.len()] & carry == 0
        })
    }
}

/// Fläche auf Zellen der Größe `c`: jede Zelle, die sie berührt. Zweiter Wert: nur die Zellen auf dem Rand
fn raster(m: &Multi, o: XY, c: f64, w: usize, h: usize) -> (Bits, Vec<(usize, usize)>) {
    let mut b = Bits::new(w, h);
    let mut edge = vec![];
    let mut hits: Vec<Vec<f64>> = vec![vec![]; h];
    for r in m.iter().flatten() {
        for i in 0..r.len() {
            let (p, q) = (r[i], r[(i + 1) % r.len()]);
            let (p, q) = ([(p[0] - o[0]) / c, (p[1] - o[1]) / c], [(q[0] - o[0]) / c, (q[1] - o[1]) / c]);
            // Mitte der Zeile y liegt bei y + 0,5
            let (lo, hi) = (p[1].min(q[1]), p[1].max(q[1]));
            let mut y = (lo - 0.5).ceil().max(0.0) as usize;
            while (y as f64 + 0.5) < hi && y < h {
                hits[y].push(p[0] + (q[0] - p[0]) * (y as f64 + 0.5 - p[1]) / (q[1] - p[1]));
                y += 1;
            }
            let n = ((q[0] - p[0]).hypot(q[1] - p[1]) * 2.0).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                let (x, y) = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
                if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
                    edge.push((x as usize, y as usize));
                }
            }
        }
    }
    for (y, l) in hits.iter_mut().enumerate() {
        l.sort_by(f64::total_cmp);
        for s in l.chunks_exact(2) {
            b.span((s[0] - 0.5).ceil() as isize, (s[1] - 0.5).floor() as isize, y as isize);
        }
    }
    edge.sort_unstable();
    edge.dedup();
    for &(x, y) in &edge {
        b.span(x as isize, x as isize, y as isize);
    }
    (b, edge)
}

/// kleiner Zufall, überall gleich (Startwert im Projekt gespeichert)
struct Rand(u32);
impl Rand {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ t >> 15).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ t >> 7).wrapping_mul(t | 61));
        (t ^ t >> 14) as f64 / 4_294_967_296.0
    }
}

fn map(m: &Multi, f: impl Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| f(*q)).collect()).collect()).collect()
}
fn ring_area(r: &[XY]) -> f64 {
    (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0
}
/// Umriss eines Worts in seiner Größe, gedreht, linke untere Ecke auf 0,0
fn shaped(m: &Multi, size: f64, up: bool) -> Multi {
    let k = size / UNIT;
    let t = map(m, |q| if up { [-q[1] * k, q[0] * k] } else { [q[0] * k, q[1] * k] });
    let b = bounds(&t);
    map(&t, |q| [q[0] - b.x0, q[1] - b.y0])
}

/// ein gefundener Platz: Schrifthöhe, gedreht, linke untere Zelle
type Spot = (f64, bool, usize, usize);

struct Packer<'a> {
    words: &'a [Multi],
    c: f64,
    occ: Bits,
    /// Versätze zur Wunsch-Mitte, der nächste zuerst
    rings: Vec<(i16, i16)>,
    mid: XY,
    grow: isize,
}
impl Packer<'_> {
    fn mask(&self, w: usize, size: f64, up: bool) -> (Bits, Vec<(usize, usize)>) {
        let m = shaped(&self.words[w], size, up);
        let b = bounds(&m);
        raster(&m, [0.0, 0.0], self.c, (b.x1 / self.c) as usize + 1, (b.y1 / self.c) as usize + 1)
    }
    fn spot(&self, w: usize, size: f64, up: bool, near: XY) -> Option<Spot> {
        let (m, _) = self.mask(w, size, up);
        if m.w > self.occ.w || m.h > self.occ.h {
            return None;
        }
        // die Zeilen durch die Mitte der Buchstaben stoßen am ehesten an
        let mut order: Vec<usize> = [m.h / 2, m.h / 4, m.h * 3 / 4, 0, m.h - 1].to_vec();
        order.extend(0..m.h);
        let (cx, cy) = (near[0] / self.c - m.w as f64 / 2.0, near[1] / self.c - m.h as f64 / 2.0);
        self.rings.iter().find_map(|&(dx, dy)| {
            let (x, y) = ((cx + dx as f64).round(), (cy + dy as f64).round());
            (x >= 0.0 && y >= 0.0 && self.occ.free(&m, &order, x as usize, y as usize)).then_some((size, up, x as usize, y as usize))
        })
    }
    /// größte Schrift zwischen `min` und `max`, die noch Platz findet
    fn largest(&self, w: usize, min: f64, max: f64, up: bool, near: XY) -> Option<Spot> {
        if let Some(s) = self.spot(w, max, up, near) {
            return Some(s);
        }
        let mut best = self.spot(w, min, up, near)?;
        let (mut lo, mut hi) = (min, max);
        for _ in 0..6 {
            let mid = (lo * hi).sqrt();
            match self.spot(w, mid, up, near) {
                Some(s) => (best, lo) = (s, mid),
                None => hi = mid,
            }
        }
        Some(best)
    }
    fn put(&mut self, w: usize, s: Spot) {
        let (_, edge) = self.mask(w, s.0, s.1);
        let (m, _) = self.mask(w, s.0, s.1);
        for y in 0..m.h {
            for x in 0..m.w {
                if m.get(x, y) {
                    self.occ.span((s.2 + x) as isize, (s.2 + x) as isize, (s.3 + y) as isize);
                }
            }
        }
        for (x, y) in edge {
            self.occ.dot((s.2 + x) as isize, (s.3 + y) as isize, self.grow);
        }
    }
}

/// Wörter in die Form packen
fn pack(o: &CollageOptions, words: &[Multi], plate: &Multi) -> (Vec<Placed>, Vec<usize>) {
    let c = o.w.max(o.h) / GRID as f64;
    let (nx, ny) = ((o.w / c).ceil() as usize + 1, (o.h / c).ceil() as usize + 1);
    let cells = |d: f64| (d / c + 1.42).ceil() as isize;
    let (inside, edge) = raster(plate, [0.0, 0.0], c, nx, ny);
    let mut occ = Bits::new(nx, ny);
    let (mut mid, mut n) = ([0.0, 0.0], 0.0f64);
    for y in 0..ny {
        for x in 0..nx {
            if inside.get(x, y) {
                (mid[0], mid[1], n) = (mid[0] + x as f64 + 0.5, mid[1] + y as f64 + 0.5, n + 1.0);
            } else {
                occ.span(x as isize, x as isize, y as isize);
            }
        }
    }
    let margin = cells(o.frame + if o.kind == "joined" && o.frame > 0.0 { o.gap } else { 0.0 });
    for (x, y) in edge {
        occ.dot(x as isize, y as isize, margin);
    }
    let mut rings: Vec<(i16, i16)> = (-(ny as i16)..=ny as i16).flat_map(|y| (-(nx as i16)..=nx as i16).map(move |x| (x, y))).filter(|(x, y)| (x + y) % 2 == 0).collect();
    rings.sort_unstable_by_key(|&(x, y)| x as i32 * x as i32 + y as i32 * y as i32);
    let mut p = Packer { words, c, occ, rings, mid: [mid[0] / n.max(1.0) * c, mid[1] / n.max(1.0) * c], grow: cells(o.gap) };
    let mut rnd = Rand(o.seed);

    // Wunschgröße aus dem Anteil an der Fläche
    let list: Vec<usize> = (0..words.len()).filter(|i| !words[*i].is_empty()).take(MAX_WORDS).collect();
    let total = n * c * c * 0.62;
    let weight = |i: usize| ((i + 1) as f64).powf(-o.mix.clamp(0.0, 100.0) / 100.0 * 1.3);
    let sum: f64 = (0..list.len()).map(weight).sum();
    let mut out: Vec<Placed> = vec![];
    let mut left = vec![];
    let take = |p: &mut Packer, out: &mut Vec<Placed>, w: usize, s: Spot| {
        p.put(w, s);
        out.push(Placed { word: w, at: [s.2 as f64 * c, s.3 as f64 * c], size: s.0, up: s.1 });
    };
    let bigger = |a: Option<Spot>, b: Option<Spot>| match (a, b) {
        (Some(a), Some(b)) => Some(if b.0 > a.0 * 1.15 { b } else { a }),
        (a, b) => a.or(b),
    };
    for (i, &w) in list.iter().enumerate() {
        let b = bounds(&words[w]);
        let (bw, bh) = ((b.x1 - b.x0) / UNIT, (b.y1 - b.y0) / UNIT);
        // ein langes erstes Wort wird durch die Form begrenzt: Die anderen bleiben trotzdem kleiner
        let first = out.first().map_or(f64::MAX, |q| q.size);
        let want = (total * weight(i) / sum / (bw * bh)).sqrt().min(first).max(o.min);
        let near = if i == 0 { p.mid } else { [p.mid[0] + (rnd.next() - 0.5) * o.w * 0.3, p.mid[1] + (rnd.next() - 0.5) * o.h * 0.3] };
        let up = o.upright && i > 0 && rnd.next() < 0.35;
        let mut s = p.largest(w, o.min, want, up, near);
        if o.upright && s.is_none_or(|s| s.0 < want * 0.75) {
            s = bigger(s, p.largest(w, o.min, want, !up, near));
        }
        match s {
            Some(s) => take(&mut p, &mut out, w, s),
            None => left.push(w),
        }
    }
    if o.fill && !out.is_empty() {
        let small = out.iter().map(|q| q.size).fold(f64::MAX, f64::min);
        // Platz wird nur weniger: Was einmal nicht größer ging, geht auch später nicht größer
        let mut cap: Vec<(usize, bool, f64)> = list.iter().flat_map(|w| [(*w, false), (*w, true)]).filter(|c| !c.1 || o.upright).map(|(w, up)| (w, up, (small * 0.8).max(o.min))).collect();
        while !cap.is_empty() && out.len() < MAX_PLACED {
            let k = ((rnd.next() * cap.len() as f64) as usize).min(cap.len() - 1);
            let (w, up, max) = cap[k];
            let near = [rnd.next() * o.w, rnd.next() * o.h];
            match p.largest(w, o.min, max, up, near) {
                Some(s) => {
                    cap[k].2 = s.0.max(o.min);
                    take(&mut p, &mut out, w, s);
                }
                None => drop(cap.swap_remove(k)),
            }
        }
    }
    (out, left)
}

// ------------------------------------------------------------------ Stege

struct Comp {
    /// Wort (0 = Rahmen)
    group: usize,
    rings: Vec<Vec<XY>>,
    b: Bounds,
}
#[derive(Clone, Copy)]
struct Link {
    d: f64,
    i: usize,
    j: usize,
    p: XY,
    q: XY,
}
impl Link {
    fn mid(&self) -> XY {
        [(self.p[0] + self.q[0]) / 2.0, (self.p[1] + self.q[1]) / 2.0]
    }
}

fn box_gap(a: &Bounds, b: &Bounds) -> f64 {
    let (dx, dy) = ((a.x0 - b.x1).max(b.x0 - a.x1).max(0.0), (a.y0 - b.y1).max(b.y0 - a.y1).max(0.0));
    dx.hypot(dy)
}
/// Ecken von `a` gegen Strecken von `b`; Strecken, die weiter weg liegen als der beste Wert, fallen gleich weg
fn nearest(a: &Comp, b: &Comp, best: &mut (f64, XY, XY), swap: bool) {
    for r in &b.rings {
        for k in 0..r.len() {
            let (s, e) = (r[k], r[(k + 1) % r.len()]);
            let seg = Bounds { x0: s[0].min(e[0]), y0: s[1].min(e[1]), x1: s[0].max(e[0]), y1: s[1].max(e[1]) };
            if box_gap(&a.b, &seg) >= best.0 {
                continue;
            }
            let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
            let l = dx * dx + dy * dy;
            for &q in a.rings.iter().flatten() {
                let t = if l > 0.0 { (((q[0] - s[0]) * dx + (q[1] - s[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
                let f = [s[0] + dx * t, s[1] + dy * t];
                let d = (q[0] - f[0]).hypot(q[1] - f[1]);
                if d < best.0 {
                    *best = if swap { (d, f, q) } else { (d, q, f) };
                }
            }
        }
    }
}
fn inside(r: &[XY], p: XY) -> bool {
    let mut c = false;
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + r.len() - 1) % r.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// kürzeste Verbindungen aller Teile, die näher als `reach` beieinander liegen
fn near_pairs(c: &[Comp], reach: f64) -> Vec<Link> {
    let mut out = vec![];
    for i in 0..c.len() {
        for j in i + 1..c.len() {
            if box_gap(&c[i].b, &c[j].b) >= reach {
                continue;
            }
            let mut best = (reach, [0.0; 2], [0.0; 2]);
            nearest(&c[i], &c[j], &mut best, false);
            nearest(&c[j], &c[i], &mut best, true);
            if best.0 < reach {
                out.push(Link { d: best.0, i, j, p: best.1, q: best.2 });
            }
        }
    }
    // führt ein Steg über einen fremden Buchstaben, wäre der kaum zu lesen
    let free = |l: &Link| {
        (1..12).all(|k| {
            let t = k as f64 / 12.0;
            let p = [l.p[0] + (l.q[0] - l.p[0]) * t, l.p[1] + (l.q[1] - l.p[1]) * t];
            !c.iter().enumerate().any(|(n, x)| n != l.i && n != l.j && x.group > 0 && p[0] >= x.b.x0 && p[0] <= x.b.x1 && p[1] >= x.b.y0 && p[1] <= x.b.y1 && inside(&x.rings[0], p))
        })
    };
    out.retain(free);
    out.sort_by(|a, b| a.d.total_cmp(&b.d));
    out
}

/// alle Teile zu einem Netz verbinden: erst so, dass alles zusammenhängt, dann weitere Stege zwischen den Wörtern
fn connect(c: &[Comp], reach: f64, every: f64) -> Vec<Link> {
    fn root(r: &mut [usize], mut i: usize) -> usize {
        while r[i] != i {
            r[i] = r[r[i]];
            i = r[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..c.len()).collect();
    let mut left = c.len();
    let mut out: Vec<Link> = vec![];
    let mut far = reach;
    let mut pairs = near_pairs(c, far);
    while left > 1 {
        for l in &pairs {
            let (a, b) = (root(&mut parent, l.i), root(&mut parent, l.j));
            if a != b {
                parent[a] = b;
                left -= 1;
                out.push(*l);
            }
        }
        if left > 1 {
            if far > 1e5 {
                break;
            }
            far *= 2.0;
            pairs = near_pairs(c, far);
        }
    }
    let groups = |l: &Link| {
        let (a, b) = (c[l.i].group, c[l.j].group);
        (a.min(b), a.max(b))
    };
    let apart = |a: &Link, b: &Link| {
        let (p, q) = (a.mid(), b.mid());
        (p[0] - q[0]).hypot(p[1] - q[1])
    };
    let mut count = vec![0; c.iter().map(|x| x.group).max().unwrap_or(0) + 1];
    for l in &out {
        let g = groups(l);
        if g.0 != g.1 {
            (count[g.0], count[g.1]) = (count[g.0] + 1, count[g.1] + 1);
        }
    }
    // zwischen zwei Nachbarn alle `every` mm ein Steg; wer erst einen hat, bekommt auch einen weiteren etwas weiter weg
    for (limit, step, few) in [(reach, every, false), (reach * 3.0, every / 2.0, true)] {
        for l in near_pairs(c, limit) {
            let g = groups(&l);
            if g.0 == g.1 || few && count[g.0].min(count[g.1]) > 1 || out.iter().any(|x| (groups(x) == g && apart(x, &l) < step) || apart(x, &l) < every / 4.0) {
                continue;
            }
            (count[g.0], count[g.1]) = (count[g.0] + 1, count[g.1] + 1);
            out.push(l);
        }
    }
    out
}

/// Steg als Rechteck, an beiden Enden ein Stück in die Buchstaben hinein
fn bar(l: &Link, w: f64) -> Multi {
    let (dx, dy) = (l.q[0] - l.p[0], l.q[1] - l.p[1]);
    let n = dx.hypot(dy);
    let (ux, uy) = if n > 1e-9 { (dx / n, dy / n) } else { (1.0, 0.0) };
    let (e, h) = (w * 0.5, w / 2.0);
    let (a, b) = ([l.p[0] - ux * e, l.p[1] - uy * e], [l.q[0] + ux * e, l.q[1] + uy * e]);
    let r = [[a[0] - uy * h, a[1] + ux * h], [a[0] + uy * h, a[1] - ux * h], [b[0] + uy * h, b[1] - ux * h], [b[0] - uy * h, b[1] + ux * h]];
    vec![vec![vec![r[0], r[1], r[2], r[3], r[0]]]]
}

/// `words`: Umrisse mit Großbuchstaben von 10 mm; ein leerer Umriss zählt nicht mit
pub fn collage(o: &CollageOptions, words: &[Multi]) -> Collage {
    let plate = crate::standee::outline(&o.shape, o.w, o.h);
    let (placed, left_out) = pack(o, words, &plate);
    let set: Vec<Multi> = placed.iter().map(|p| map(&shaped(&words[p.word], p.size, p.up), |q| [q[0] + p.at[0], q[1] + p.at[1]])).collect();
    // Strichstärke: eine lange schmale Fläche hat 2 · Fläche / Umfang als Breite
    let thin = set
        .iter()
        .map(|m| {
            let a: f64 = m.iter().map(|p| p.iter().enumerate().map(|(i, r)| if i == 0 { ring_area(r) } else { -ring_area(r) }).sum::<f64>()).sum();
            let l: f64 = m.iter().flatten().map(|r| (0..r.len()).map(|i| (r[(i + 1) % r.len()][0] - r[i][0]).hypot(r[(i + 1) % r.len()][1] - r[i][1])).sum::<f64>()).sum();
            2.0 * a / l.max(1e-9)
        })
        .fold(f64::MAX, f64::min);
    let mut out = Collage { plate, words: placed, left_out, thin: if set.is_empty() { 0.0 } else { thin }, ..Default::default() };
    if o.kind != "joined" {
        out.area = set.into_iter().flatten().collect();
        return out;
    }
    let mut parts: Vec<Multi> = vec![];
    let mut comps: Vec<Comp> = vec![];
    if o.frame > 0.0 {
        let hole = crate::standee::inset(&out.plate, o.frame);
        let ring: Multi = out.plate.iter().map(|p| p.iter().take(1).cloned().chain(hole.iter().filter_map(|h| h.first().cloned())).collect()).collect();
        for r in hole.iter().filter_map(|h| h.first()) {
            let r = clean_ring(r, 0.02);
            comps.push(Comp { group: 0, b: bounds(&vec![vec![r.clone()]]), rings: vec![r] });
        }
        parts.push(ring);
    }
    let frames = comps.len();
    for (g, m) in set.iter().enumerate() {
        for p in m {
            let Some(r) = p.first().map(|r| clean_ring(r, 0.02)).filter(|r| r.len() > 2) else { continue };
            comps.push(Comp { group: g + 1, b: bounds(&vec![vec![r.clone()]]), rings: vec![r] });
            parts.push(vec![p.clone()]);
        }
    }
    if comps.len() > frames {
        let cell = o.w.max(o.h) / GRID as f64;
        let links = connect(&comps, o.gap * 2.0 + cell * 4.0, (o.w.max(o.h) / 12.0).max(12.0));
        out.links = links.len();
        parts.extend(links.iter().map(|l| bar(l, o.bridge)));
    }
    out.area = union_many(&parts);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<XY> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]
    }
    /// „Schrift“ für die Prüfungen: je Buchstabe ein Kasten mit Loch, dazwischen 1 mm; „i“ hat einen losen Punkt
    fn word(s: &str) -> Multi {
        s.chars()
            .enumerate()
            .flat_map(|(i, c)| {
                let x = i as f64 * 8.0;
                if c == 'i' {
                    vec![vec![rect(x, 0.0, x + 7.0, 6.0)], vec![rect(x, 7.5, x + 7.0, 10.0)]]
                } else {
                    vec![vec![rect(x, 0.0, x + 7.0, 10.0), rect(x + 2.0, 2.5, x + 5.0, 7.5)]]
                }
            })
            .collect()
    }
    fn opts() -> CollageOptions {
        CollageOptions { shape: "heart".into(), w: 200.0, h: 180.0, kind: "joined".into(), frame: 5.0, gap: 1.5, min: 5.0, bridge: 1.5, mix: 60.0, upright: true, fill: true, seed: 1 }
    }
    fn list() -> Vec<Multi> {
        ["family", "love", "hi", "home", "dream", "together"].map(word).to_vec()
    }

    #[test]
    fn everything_hangs_together_in_every_shape() {
        for s in SHAPES.into_iter().chain(MORE) {
            for seed in [1, 2, 3] {
                let r = collage(&CollageOptions { shape: s.into(), seed, ..opts() }, &list());
                // im Baum ist jede Stufe schmal: das längste Wort darf fehlen (das Fenster sagt es dann)
                assert!(r.left_out.len() <= usize::from(s == "tree") && r.words.len() > 12, "{s}: {} {:?}", r.words.len(), r.left_out);
                assert_eq!(r.area.len(), 1, "{s} {seed}: loose pieces");
                // außen genau die Form
                let (a, b) = (bounds(&r.area), bounds(&r.plate));
                assert!((a.x0 - b.x0).abs() < 0.01 && (a.x1 - b.x1).abs() < 0.01 && (a.y1 - b.y1).abs() < 0.01, "{s}");
                assert!((b.x1 - 200.0).abs() < 1e-6 && (b.y1 - 180.0).abs() < 1e-6 && b.x0.abs() < 1e-6 && b.y0.abs() < 1e-6, "{s}");
            }
        }
        // ohne Rahmen halten sich die Wörter gegenseitig
        let r = collage(&CollageOptions { frame: 0.0, ..opts() }, &list());
        assert_eq!(r.area.len(), 1);
    }

    #[test]
    fn words_keep_their_distance() {
        let o = CollageOptions { kind: "engrave".into(), gap: 2.0, frame: 6.0, ..opts() };
        let r = collage(&o, &list());
        let l = list();
        let sets: Vec<Vec<Comp>> = r
            .words
            .iter()
            .map(|p| map(&shaped(&l[p.word], p.size, p.up), |q| [q[0] + p.at[0], q[1] + p.at[1]]).iter().map(|p| Comp { group: 1, b: bounds(&vec![p.clone()]), rings: vec![clean_ring(&p[0], 0.0)] }).collect())
            .collect();
        for i in 0..sets.len() {
            for j in 0..i {
                for (a, b) in sets[i].iter().flat_map(|a| sets[j].iter().map(move |b| (a, b))) {
                    let mut best = (99.0, [0.0; 2], [0.0; 2]);
                    nearest(a, b, &mut best, false);
                    nearest(b, a, &mut best, true);
                    assert!(best.0 >= 2.0, "{i} {j}: {}", best.0);
                }
            }
        }
        // und zum Rand
        let edge = Comp { group: 0, b: bounds(&r.plate), rings: vec![clean_ring(&r.plate[0][0], 0.0)] };
        for a in sets.iter().flatten() {
            let mut best = (99.0, [0.0; 2], [0.0; 2]);
            nearest(a, &edge, &mut best, false);
            assert!(best.0 >= 6.0 && inside(&edge.rings[0], a.rings[0][0]), "{}", best.0);
        }
        // das erste Wort ist das größte, das kleinste nicht kleiner als erlaubt
        assert!(r.words[1..].iter().all(|w| w.size <= r.words[0].size + 1e-9 && w.size >= 5.0));
        assert!(r.words.iter().any(|w| w.up));
        assert!(collage(&CollageOptions { upright: false, ..o }, &l).words.iter().all(|w| !w.up));
    }

    #[test]
    fn seed_fill_and_no_room() {
        let (o, l) = (opts(), list());
        assert_eq!(collage(&o, &l).words, collage(&o, &l).words);
        assert_ne!(collage(&o, &l).words, collage(&CollageOptions { seed: 7, ..o.clone() }, &l).words);
        let once = collage(&CollageOptions { fill: false, ..o.clone() }, &l);
        assert_eq!(once.words.len(), l.len());
        assert_eq!(once.area.len(), 1);
        // zu klein für alle: es bleibt etwas übrig, und es wird gesagt
        let r = collage(&CollageOptions { w: 60.0, h: 50.0, min: 8.0, ..o.clone() }, &l);
        assert!(!r.left_out.is_empty() && r.words.len() + r.left_out.len() >= l.len());
        // nichts zu setzen: nur der Rahmen
        let r = collage(&o, &[]);
        assert!(r.words.is_empty() && r.area.len() == 1 && r.links == 0);
    }

    /// Strichstärke eines 100 mm langen, 2 mm breiten Balkens: 2 · 200 / 204
    #[test]
    fn thinnest_line() {
        let bar = vec![vec![rect(0.0, 0.0, 100.0, 2.0)]];
        let o = CollageOptions { shape: "rect".into(), w: 300.0, h: 100.0, kind: "engrave".into(), min: 10.0, mix: 0.0, fill: false, ..opts() };
        let r = collage(&o, &[bar]);
        assert!((r.thin - r.words[0].size / 10.0 * 400.0 / 204.0).abs() < 1e-6, "{}", r.thin);
    }
}
