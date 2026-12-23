//! RELIEF MIT DEM PINSEL NACHARBEITEN – Rechnung und Speichern, ohne Oberfläche (Bedienung: reliefbrushui.rs).
//!
//! Gespeichert werden die Striche (Werkzeug, Breite, Punkte in mm), nicht die fertige Fläche. Sie werden auf jedes Raster
//! neu gerechnet, darum passen Vorschau und volles Raster zusammen, und jeder Strich lässt sich zurücknehmen. Ein Strich
//! besteht aus Tupfern im Abstand von `STEP` Radien; `share` sorgt dafür, dass einmal Entlangfahren genau die eingestellte
//! Höhe oder Stärke ergibt. Mehrmals über dieselbe Stelle wirkt mehrmals.
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// auftragen, abtragen (mm)
    Raise,
    Lower,
    /// glätten, auf die Höhe am Anfang des Strichs bringen, mitziehen, wieder wie ohne Pinsel (Anteil)
    Smooth,
    Level,
    Smudge,
    Reset,
}
pub const TOOLS: [(Tool, &str); 6] =
    [(Tool::Raise, "raise"), (Tool::Lower, "lower"), (Tool::Smooth, "smooth"), (Tool::Level, "level"), (Tool::Smudge, "smudge"), (Tool::Reset, "reset")];

/// Grenzen: Radius, weicher Rand (Anteil), Höhe je Strich, Stärke (Anteil)
pub const RADIUS: (f64, f64) = (0.1, 1000.0);
pub const SOFT: (f64, f64) = (0.1, 1.0);
pub const HEIGHT: (f64, f64) = (0.01, 50.0);
pub const POWER: (f64, f64) = (0.05, 1.0);
pub const MAX_STROKES: usize = 3000;
pub const MAX_POINTS: usize = 4000;
const ALL_POINTS: usize = 400_000;
/// so weit neben der Fläche darf ein Punkt liegen (mm)
const FAR: f64 = 10_000.0;
/// so oft darf die ganze Fläche überstrichen werden (`work`); so weit kommt man von Hand nicht
const MAX_WORK: f64 = 1000.0;
/// Abstand der Tupfer in Radien
const STEP: f64 = 0.25;
/// beim Verwischen enger, sonst bliebe an steilen Kanten jeder Tupfer als Welle stehen
const STEP_SMUDGE: f64 = 0.08;
/// halbe Breite des Mittelwerts beim Glätten in Radien
const WINDOW: f64 = 0.35;

#[derive(Clone, Debug)]
pub struct Stroke {
    /// Kennung für Vergleiche (steht nicht in der Datei)
    pub id: u64,
    pub tool: Tool,
    pub r: f64,
    pub soft: f64,
    /// Raise und Lower: mm, sonst Anteil 0 … 1
    pub amount: f64,
    /// nicht höher als die höchste und nicht tiefer als die tiefste Stelle ohne Pinsel
    pub bound: bool,
    pub pts: Vec<[f64; 2]>,
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl Tool {
    pub fn is_height(self) -> bool {
        matches!(self, Tool::Raise | Tool::Lower)
    }
    pub fn key(self) -> &'static str {
        TOOLS.iter().find(|t| t.0 == self).map_or("raise", |t| t.1)
    }
}

impl Stroke {
    pub fn new(tool: Tool, r: f64, soft: f64, amount: f64, bound: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let a = if tool.is_height() { HEIGHT } else { POWER };
        Stroke {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            tool,
            r: r2(r).clamp(RADIUS.0, RADIUS.1),
            soft: r2(soft).clamp(SOFT.0, SOFT.1),
            amount: r2(amount).clamp(a.0, a.1),
            bound,
            pts: vec![],
        }
    }
    /// Punkt anhängen, auf 0,01 mm gerundet wie in der Datei. false = zu nah am letzten, kaputt oder der Strich ist voll
    pub fn push(&mut self, p: [f64; 2]) -> bool {
        if !p.iter().all(|v| v.is_finite()) || self.pts.len() >= MAX_POINTS {
            return false;
        }
        let p = p.map(|v| r2(v.clamp(-FAR, FAR)));
        if let Some(l) = self.pts.last() {
            if (p[0] - l[0]).hypot(p[1] - l[1]) < (self.r * STEP * 0.5).max(0.02) {
                return false;
            }
        }
        self.pts.push(p);
        true
    }
    fn len(&self) -> f64 {
        self.pts.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
    }
    /// Rechenaufwand: überstrichene Fläche im Verhältnis zu einem Feld von `side` × `side`
    fn work(&self, side: f64) -> f64 {
        (self.len() * (self.r + 0.1 * side) + self.r * self.r) / (side * side)
    }
}

/// Gewicht im Abstand `d` (in Radien): innen 1, zum Rand weich auf 0
fn weight(d: f64, soft: f64) -> f64 {
    let t = (d - (1.0 - soft)) / soft;
    if t <= 0.0 {
        1.0
    } else if t >= 1.0 {
        0.0
    } else {
        (1.0 - t * t) * (1.0 - t * t)
    }
}

/// Anteil eines Tupfers, wenn der Strich aus `n` besteht: in der Mitte eines geraden Strichs ergibt die Summe 1
fn share(n: usize, soft: f64) -> f64 {
    let n = n.min(FULL);
    1.0 / (0..n).map(|i| weight(i.abs_diff(n / 2) as f64 * STEP, soft)).sum::<f64>().max(1.0)
}
/// ab so vielen Tupfern ändert sich der Anteil nicht mehr
const FULL: usize = (2.0 / STEP) as usize + 2;

/// Fläche, auf der gemalt wird: Zeile 0 unten, mm ab links unten
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub nx: usize,
    pub ny: usize,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn cell(&self) -> (f64, f64) {
        (self.w / (self.nx - 1) as f64, self.h / (self.ny - 1) as f64)
    }
    /// Höhe an einer Stelle; außerhalb zählt der Rand
    pub fn at(&self, z: &[f32], x: f64, y: f64) -> f64 {
        let (dx, dy) = self.cell();
        let (a, b) = ((x / dx).clamp(0.0, (self.nx - 1) as f64), (y / dy).clamp(0.0, (self.ny - 1) as f64));
        let (i, j) = ((a as usize).min(self.nx - 2), (b as usize).min(self.ny - 2));
        let (s, t) = (a - i as f64, b - j as f64);
        let q = |i: usize, j: usize| z[j * self.nx + i] as f64;
        (q(i, j) * (1.0 - s) + q(i + 1, j) * s) * (1.0 - t) + (q(i, j + 1) * (1.0 - s) + q(i + 1, j + 1) * s) * t
    }
}

/// Fläche ohne Pinsel und ihre Grenzen
pub struct Ground {
    pub a: Area,
    pub z: Vec<f32>,
    lim: Option<(f64, f64)>,
}

impl Ground {
    pub fn new(a: Area, z: Vec<f32>) -> Self {
        let (lo, hi) = z.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
        // eine ebene Fläche hat keine Grenzen, sonst ließe sich dort nichts formen
        let lim = (hi - lo > 1e-4).then_some((lo as f64, hi as f64));
        Ground { a, z, lim }
    }
}

/// Ein Strich, der gerade gerechnet wird; `done` = so viele Tupfer sind schon drauf
pub struct Run {
    /// Fläche davor, nur beim Malen: bis `FULL` Tupfer ändert sich ihr Anteil noch, dann geht es von vorn los
    before: Option<Vec<f32>>,
    done: usize,
    level: f64,
    buf: Vec<f64>,
    old: Vec<f32>,
    /// Wirkung eines Tupfers nach dem Abstand (`table`) und der Anteil, zu dem sie gehört
    tab: Vec<f64>,
    share: f64,
}

/// Stufen von `table`; die Wurzel und die Potenzen für jeden Punkt neu zu rechnen, wäre um ein Mehrfaches langsamer
const TAB: usize = 512;

/// Wirkung eines Tupfers über dem Quadrat des Abstands (0 … 1 in Radien): Raise und Lower mm, sonst Anteil
fn table(s: &Stroke, share: f64) -> Vec<f64> {
    // was nach dem ganzen Strich noch vom Alten übrig ist
    let rest = (1.0 - s.amount.min(0.999)).ln() * share;
    let f = |w: f64| match s.tool {
        Tool::Raise | Tool::Lower => s.amount * share * w,
        Tool::Smudge => s.amount * w,
        _ => 1.0 - (rest * w).exp(),
    };
    (0..=TAB + 1).map(|i| f(weight((i as f64 / TAB as f64).sqrt(), s.soft))).collect()
}

/// Mittelpunkte der Tupfer entlang der Punkte
fn dabs(s: &Stroke, r: f64) -> Vec<[f64; 2]> {
    let Some(first) = s.pts.first() else { return vec![] };
    let mut out = vec![*first];
    let gap = r * if s.tool == Tool::Smudge { STEP_SMUDGE } else { STEP };
    // Weg seit dem letzten Tupfer
    let mut since = 0.0;
    for w in s.pts.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = dx.hypot(dy);
        let mut at = gap - since;
        while at <= l {
            out.push([w[0][0] + dx * at / l, w[0][1] + dy * at / l]);
            at += gap;
        }
        since = l - (at - gap);
    }
    out
}

/// die Punkte unter einem Tupfer
struct Spot<'a> {
    i: (usize, usize),
    j: (usize, usize),
    nx: usize,
    d: (f64, f64),
    c: [f64; 2],
    r: f64,
    tab: &'a [f64],
}

impl Spot<'_> {
    /// neue Höhe aus Spalte, Zeile, alter Höhe und Wirkung
    #[inline]
    fn each(&self, z: &mut [f32], f: impl Fn(usize, usize, f64, f64) -> f64) {
        let k = TAB as f64 / (self.r * self.r);
        for j in self.j.0..=self.j.1 {
            let y = j as f64 * self.d.1 - self.c[1];
            let row = &mut z[j * self.nx..(j + 1) * self.nx];
            for i in self.i.0..=self.i.1 {
                let x = i as f64 * self.d.0 - self.c[0];
                let q = (x * x + y * y) * k;
                if q < TAB as f64 {
                    let n = q as usize;
                    let w = self.tab[n] + (self.tab[n + 1] - self.tab[n]) * (q - n as f64);
                    row[i] = f(i, j, row[i] as f64, w) as f32;
                }
            }
        }
    }
}

impl Run {
    fn new(g: &Ground, z: &[f32], s: &Stroke) -> Self {
        Run { before: None, done: 0, level: s.pts.first().map_or(0.0, |p| g.a.at(z, p[0], p[1])), buf: vec![], old: vec![], tab: vec![], share: 0.0 }
    }
    /// für einen Strich, der noch wächst (mit seinem ersten Punkt)
    pub fn live(g: &Ground, z: &[f32], s: &Stroke) -> Self {
        Run { before: Some(z.to_vec()), ..Run::new(g, z, s) }
    }
    /// Hat der gemalte Strich etwas geändert?
    pub fn changed(&self, z: &[f32]) -> bool {
        self.before.as_ref().is_none_or(|b| b != z)
    }
    /// `z` auf den Stand mit allen Punkten von `s` bringen
    pub fn go(&mut self, g: &Ground, z: &mut [f32], s: &Stroke) {
        let (dx, dy) = g.a.cell();
        // feiner als das Raster geht nicht: sonst fiele ein schmaler Pinsel zwischen die Punkte
        let r = s.r.max(0.75 * dx.max(dy));
        let c = dabs(s, r);
        if c.len() == self.done {
            return;
        }
        if let Some(b) = self.before.as_ref().filter(|_| self.done < FULL) {
            z.copy_from_slice(b);
            self.done = 0;
        }
        let k = share(c.len(), s.soft);
        if k != self.share {
            (self.tab, self.share) = (table(s, k), k);
        }
        for i in self.done..c.len() {
            let from = if i > 0 { c[i - 1] } else { c[i] };
            self.dab(g, z, s, r, c[i], [c[i][0] - from[0], c[i][1] - from[1]]);
        }
        self.done = c.len();
    }

    fn dab(&mut self, g: &Ground, z: &mut [f32], s: &Stroke, r: f64, c: [f64; 2], mv: [f64; 2]) {
        let (nx, ny) = (g.a.nx, g.a.ny);
        let (dx, dy) = g.a.cell();
        // Punkte unter dem Pinsel
        let span = |c: f64, d: f64, n: usize| (((c - r) / d).ceil().max(0.0), ((c + r) / d).floor().min((n - 1) as f64));
        let ((i0, i1), (j0, j1)) = (span(c[0], dx, nx), span(c[1], dy, ny));
        if i0 > i1 || j0 > j1 {
            return;
        }
        let (i0, i1, j0, j1) = (i0 as usize, i1 as usize, j0 as usize, j1 as usize);
        let at = Spot { i: (i0, i1), j: (j0, j1), nx, d: (dx, dy), c, r, tab: &self.tab };
        match s.tool {
            Tool::Raise | Tool::Lower => {
                let up = s.tool == Tool::Raise;
                let lim = g.lim.filter(|_| s.bound);
                at.each(z, |_, _, v, w| match (up, lim) {
                    // was schon höher ist, bleibt
                    (true, Some((_, hi))) => (v + w).min(hi.max(v)),
                    (true, None) => v + w,
                    (false, Some((lo, _))) => (v - w).max(lo.min(v)),
                    (false, None) => v - w,
                });
            }
            Tool::Level => {
                let to = self.level;
                at.each(z, |_, _, v, w| v + (to - v) * w);
            }
            Tool::Reset => at.each(z, |i, j, v, w| v + (g.z[j * nx + i] as f64 - v) * w),
            Tool::Smooth => {
                let b = |d: f64| ((r * WINDOW / d).round() as usize).max(1);
                let (bx, by) = (b(dx), b(dy));
                // Summen über alle Rechtecke ab der Ecke x0, y0: der Mittelwert eines Fensters kostet vier Zugriffe
                let (x0, y0) = (i0.saturating_sub(bx), j0.saturating_sub(by));
                let (x1, y1) = ((i1 + bx).min(nx - 1), (j1 + by).min(ny - 1));
                let row = x1 - x0 + 2;
                self.buf.clear();
                self.buf.resize(row * (y1 - y0 + 2), 0.0);
                for j in y0..=y1 {
                    let mut sum = 0.0;
                    for i in x0..=x1 {
                        sum += z[j * nx + i] as f64;
                        let k = (j - y0 + 1) * row + i - x0 + 1;
                        self.buf[k] = self.buf[k - row] + sum;
                    }
                }
                let sums = &self.buf;
                at.each(z, |i, j, v, w| {
                    let (a, b) = (i.saturating_sub(bx).max(x0) - x0, (i + bx).min(x1) - x0 + 1);
                    let (c, d) = (j.saturating_sub(by).max(y0) - y0, (j + by).min(y1) - y0 + 1);
                    let sum = sums[d * row + b] - sums[c * row + b] - sums[d * row + a] + sums[c * row + a];
                    v + (sum / ((b - a) * (d - c)) as f64 - v) * w
                });
            }
            Tool::Smudge => {
                if mv == [0.0, 0.0] {
                    return;
                }
                // Stand vor dem Tupfer; gelesen wird höchstens so weit daneben, wie sich der Pinsel bewegt hat
                let (px, py) = ((mv[0].abs() / dx).ceil() as usize + 1, (mv[1].abs() / dy).ceil() as usize + 1);
                let (x0, y0) = (i0.saturating_sub(px), j0.saturating_sub(py));
                let (x1, y1) = ((i1 + px).min(nx - 1), (j1 + py).min(ny - 1));
                let row = x1 - x0 + 1;
                self.old.clear();
                for j in y0..=y1 {
                    self.old.extend_from_slice(&z[j * nx + x0..=j * nx + x1]);
                }
                let old = &self.old;
                let q = |i: usize, j: usize| old[(j.clamp(y0, y1) - y0) * row + i.clamp(x0, x1) - x0] as f64;
                at.each(z, |i, j, v, w| {
                    let (a, b) = ((i as f64 - mv[0] / dx).clamp(0.0, (nx - 1) as f64), (j as f64 - mv[1] / dy).clamp(0.0, (ny - 1) as f64));
                    let (k, l) = (a as usize, b as usize);
                    let (s1, t) = (a - k as f64, b - l as f64);
                    let from = (q(k, l) * (1.0 - s1) + q(k + 1, l) * s1) * (1.0 - t) + (q(k, l + 1) * (1.0 - s1) + q(k + 1, l + 1) * s1) * t;
                    v + (from - v) * w
                });
            }
        }
    }
}

/// Alle Striche der Reihe nach auf die Fläche rechnen
pub fn apply(z: Vec<f32>, a: Area, strokes: &[Arc<Stroke>]) -> Vec<f32> {
    if strokes.is_empty() {
        return z;
    }
    let g = Ground::new(a, z);
    let mut z = g.z.clone();
    for s in strokes {
        draw(&g, &mut z, s);
    }
    z
}

/// einen fertigen Strich auf `z` rechnen
pub fn draw(g: &Ground, z: &mut [f32], s: &Stroke) {
    Run::new(g, z, s).go(g, z, s);
}

// ---- im Projekt ----

pub fn save(l: &[Arc<Stroke>]) -> Value {
    let hundredths = |s: &Stroke| -> Vec<i64> { s.pts.iter().flatten().map(|v| (v * 100.0).round() as i64).collect() };
    json!(l.iter().map(|s| json!({ "tool": s.tool.key(), "r": s.r, "soft": s.soft, "amount": s.amount, "bound": s.bound, "pts": hundredths(s) })).collect::<Vec<_>>())
}

/// Aus einer Projektdatei: alles geprüft; kaputte Striche und alles über der Grenze fallen weg. Dazu, wie viele das waren
pub fn load(v: Option<&Value>, side: f64) -> (Vec<Arc<Stroke>>, usize) {
    let list = v.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let (mut out, mut points, mut work) = (vec![], 0, 0.0);
    for q in list {
        let Some(s) = read(q) else { continue };
        points += s.pts.len();
        work += s.work(side);
        if out.len() >= MAX_STROKES || points > ALL_POINTS || work > MAX_WORK {
            break;
        }
        out.push(Arc::new(s));
    }
    let lost = list.len() - out.len();
    (out, lost)
}

fn read(q: &Value) -> Option<Stroke> {
    let n = |k: &str| q.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let tool = TOOLS.iter().find(|t| q.get("tool").is_some_and(|x| x == t.1))?.0;
    let mut s = Stroke::new(tool, n("r")?, n("soft")?, n("amount")?, q.get("bound") == Some(&Value::Bool(true)));
    let p = q.get("pts")?.as_array()?;
    if p.is_empty() || p.len() % 2 != 0 || p.len() / 2 > MAX_POINTS {
        return None;
    }
    for c in p.chunks_exact(2) {
        let v = [c[0].as_f64()? / 100.0, c[1].as_f64()? / 100.0];
        if !v.iter().all(|v| v.is_finite() && v.abs() <= FAR) {
            return None;
        }
        s.pts.push(v.map(r2));
    }
    Some(s)
}

/// Passt noch ein Strich dazu?
pub fn room(l: &[Arc<Stroke>], side: f64) -> bool {
    l.len() < MAX_STROKES && l.iter().map(|s| s.pts.len()).sum::<usize>() + MAX_POINTS <= ALL_POINTS && l.iter().map(|s| s.work(side)).sum::<f64>() < MAX_WORK * 0.9
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(n: usize) -> Area {
        Area { nx: n, ny: n, w: 100.0, h: 100.0 }
    }
    fn flat(n: usize) -> Vec<f32> {
        vec![0.0; n * n]
    }
    /// links 0, rechts 4, dazwischen eine Kante bei x = 50
    fn cliff(n: usize) -> Vec<f32> {
        (0..n * n).map(|i| if (i % n) * 2 >= n { 4.0 } else { 0.0 }).collect()
    }
    fn stroke(tool: Tool, amount: f64, pts: &[[f64; 2]]) -> Arc<Stroke> {
        let mut s = Stroke::new(tool, 10.0, 0.6, amount, false);
        for p in pts {
            s.push(*p);
        }
        Arc::new(s)
    }
    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} instead of {b}");
    }

    #[test]
    fn one_pass_gives_the_height_that_was_set() {
        let a = area(201);
        for soft in [0.1, 0.6, 1.0] {
            let mut s = Stroke::new(Tool::Raise, 10.0, soft, 0.5, false);
            s.push([20.0, 50.0]);
            s.push([80.0, 50.0]);
            let z = apply(flat(201), a, &[Arc::new(s)]);
            for x in [40.0, 50.0, 60.0] {
                near(a.at(&z, x, 50.0), 0.5, 0.03);
            }
            // außerhalb des Pinsels bleibt alles, wie es war
            assert_eq!((a.at(&z, 50.0, 60.5), a.at(&z, 50.0, 39.0), a.at(&z, 5.0, 50.0)), (0.0, 0.0, 0.0));
        }
        // ein Klick, ein kurzes Zittern und ein langer Strich: überall dieselbe Höhe; zweimal ergibt das Doppelte
        for pts in [&[[50.0, 50.0]][..], &[[49.0, 50.0], [51.5, 50.0]], &[[45.0, 50.0], [55.0, 50.0]]] {
            near(a.at(&apply(flat(201), a, &[stroke(Tool::Raise, 0.5, pts)]), 50.0, 50.0), 0.5, 0.03);
        }
        let s = stroke(Tool::Lower, 0.5, &[[20.0, 50.0], [80.0, 50.0]]);
        near(a.at(&apply(flat(201), a, &[s.clone(), s]), 50.0, 50.0), -1.0, 0.05);
    }

    #[test]
    fn preview_and_full_grid_agree() {
        let l = [
            stroke(Tool::Raise, 2.0, &[[20.0, 20.0], [50.0, 70.0], [80.0, 30.0]]),
            stroke(Tool::Smooth, 0.8, &[[30.0, 50.0], [70.0, 50.0]]),
            stroke(Tool::Smudge, 0.8, &[[50.0, 70.0], [50.0, 30.0]]),
            stroke(Tool::Level, 0.9, &[[70.0, 40.0], [90.0, 60.0]]),
        ];
        let (a, b) = (area(241), area(961));
        let (p, q) = (apply(cliff(241), a, &l), apply(cliff(961), b, &l));
        let mut worst = 0f64;
        for i in 0..60 {
            for j in 0..60 {
                let (x, y) = (i as f64 * 1.7, j as f64 * 1.7);
                // an der senkrechten Kante selbst liegen die Raster verschieden
                if (x - 50.0).abs() > 2.0 {
                    worst = worst.max((a.at(&p, x, y) - b.at(&q, x, y)).abs());
                }
            }
        }
        assert!(worst < 0.12, "{worst}");
    }

    #[test]
    fn live_drawing_equals_the_finished_stroke() {
        let a = area(161);
        for (tool, _) in TOOLS {
            let mut s = Stroke::new(tool, 8.0, 0.7, 0.6, false);
            let g = Ground::new(a, cliff(161));
            let start = apply(cliff(161), a, &[stroke(Tool::Raise, 1.0, &[[30.0, 30.0], [70.0, 70.0]])]);
            let mut live = start.clone();
            s.push([30.0, 40.0]);
            let mut run = Run::live(&g, &live, &s);
            run.go(&g, &mut live, &s);
            for i in 1..60 {
                let t = i as f64 / 8.0;
                s.push([30.0 + 5.0 * t, 50.0 + 12.0 * t.sin()]);
                run.go(&g, &mut live, &s);
            }
            let mut once = start.clone();
            draw(&g, &mut once, &s);
            assert_eq!(live, once, "{tool:?}");
            assert_ne!(live, start, "{tool:?}");
        }
    }

    #[test]
    fn smooth_level_smudge_and_reset() {
        let a = area(201);
        let along = [[50.0, 20.0], [50.0, 80.0]];
        let steep = |z: &[f32]| (0..99).map(|i| (a.at(z, i as f64 + 1.0, 50.0) - a.at(z, i as f64, 50.0)).abs()).fold(0.0, f64::max);
        let z = apply(cliff(201), a, &[stroke(Tool::Smooth, 0.8, &along)]);
        assert!(steep(&z) < 0.5 * steep(&cliff(201)), "{}", steep(&z));
        // glätten macht nichts höher oder tiefer als vorher
        assert!(z.iter().all(|v| (-1e-4..=4.0001).contains(v)));
        // von der hohen Seite aus einebnen: die Kante wandert, die Höhe ist die vom Anfang
        let z = apply(cliff(201), a, &[stroke(Tool::Level, 1.0, &[[60.0, 50.0], [30.0, 50.0]])]);
        near(a.at(&z, 45.0, 50.0), 4.0, 0.1);
        near(a.at(&z, 45.0, 80.0), 0.0, 1e-6);
        // die hohe Seite nach links ziehen
        let z = apply(cliff(201), a, &[stroke(Tool::Smudge, 1.0, &[[60.0, 50.0], [35.0, 50.0]])]);
        assert!(a.at(&z, 42.0, 50.0) > 3.0, "{}", a.at(&z, 42.0, 50.0));
        // zurückholen: dort wieder wie am Anfang, daneben bleibt der Strich
        let l = [stroke(Tool::Raise, 2.0, &[[20.0, 20.0], [20.0, 80.0]]), stroke(Tool::Reset, 1.0, &[[20.0, 20.0], [20.0, 45.0]])];
        let z = apply(cliff(201), a, &l);
        near(a.at(&z, 20.0, 32.0), 0.0, 0.01);
        near(a.at(&z, 20.0, 65.0), 2.0, 0.05);
    }

    #[test]
    fn bound_strokes_keep_the_thickness() {
        let a = area(201);
        let mut s = Stroke::new(Tool::Raise, 10.0, 0.6, 3.0, true);
        s.push([20.0, 50.0]);
        s.push([80.0, 50.0]);
        let s = Arc::new(s);
        let z = apply(cliff(201), a, &[s.clone(), s.clone()]);
        near(a.at(&z, 35.0, 50.0), 4.0, 1e-6);
        assert!(z.iter().all(|v| *v <= 4.0));
        // auf einer ebenen Fläche gibt es keine Grenze
        near(a.at(&apply(flat(201), a, &[s.clone()]), 50.0, 50.0), 3.0, 0.1);
        // ein begrenzter Strich drückt nichts herunter, was ohne Grenze höher geworden ist
        let z = apply(cliff(201), a, &[stroke(Tool::Raise, 2.0, &[[70.0, 50.0], [90.0, 50.0]]), s]);
        near(a.at(&z, 80.0, 50.0), 6.0, 0.1);
    }

    #[test]
    fn edges_and_small_brushes() {
        let a = area(41);
        // am Rand und weit daneben
        let l = [stroke(Tool::Raise, 1.0, &[[-3.0, -3.0], [103.0, 103.0]]), stroke(Tool::Smooth, 1.0, &[[0.0, 0.0], [0.0, 100.0]]), stroke(Tool::Smudge, 1.0, &[[100.0, 100.0], [300.0, 100.0], [-50.0, 0.0]])];
        assert!(apply(cliff(41), a, &l).iter().all(|v| v.is_finite() && (-0.01..=5.2).contains(v)));
        assert_eq!(apply(flat(41), a, &[stroke(Tool::Raise, 1.0, &[[500.0, 500.0], [600.0, 500.0]])]), flat(41));
        // schmaler als eine Zelle: trotzdem zu sehen
        let mut s = Stroke::new(Tool::Raise, 0.1, 0.5, 1.0, false);
        s.push([11.2, 51.2]);
        s.push([88.0, 51.2]);
        assert!(apply(flat(41), a, &[Arc::new(s)]).iter().any(|v| *v > 0.2));
    }

    /// Verwischen an einer Kante: danach geht es auf der Linie gleichmäßig bergab, ohne Wellen
    #[test]
    fn smudging_leaves_no_ripples() {
        let a = area(401);
        let z = apply(cliff(401), a, &[stroke(Tool::Smudge, 0.9, &[[70.0, 50.0], [25.0, 50.0]])]);
        // in der Mitte und dort, wo der Pinsel nur noch halb wirkt
        for y in [50.0, 55.0, 57.0, 43.0] {
            let up = (0..160).map(|i| a.at(&z, 20.0 + (i + 1) as f64 * 0.25, y) - a.at(&z, 20.0 + i as f64 * 0.25, y)).fold(0.0, f64::min);
            assert!(up > -0.001, "{y}: {up}");
        }
    }

    #[test]
    fn saved_and_read_again() {
        let l = vec![stroke(Tool::Raise, 0.37, &[[1.234, 5.0], [40.0, 41.111], [80.0, 3.0]]), stroke(Tool::Smooth, 0.5, &[[50.0, 50.0]])];
        let text = save(&l).to_string();
        let (n, lost) = load(Some(&serde_json::from_str(&text).unwrap()), 100.0);
        assert_eq!((lost, n.len(), save(&n).to_string()), (0, 2, text));
        assert_eq!(apply(cliff(101), area(101), &l), apply(cliff(101), area(101), &n));
        assert_eq!(load(None, 100.0).0.len(), 0);
    }

    #[test]
    fn broken_files_stay_harmless() {
        let ok = json!({ "tool": "raise", "r": 5, "soft": 0.5, "amount": 1, "pts": [0, 0, 100, 100] });
        let bad = |k: &str, v: Value| {
            let mut q = ok.clone();
            q[k] = v;
            q
        };
        let l = json!([ok, 7, bad("tool", json!("evil")), bad("r", json!("x")), bad("pts", json!([1])), bad("pts", json!([])), bad("pts", json!([1e300, 0])), bad("pts", json!([null, 0]))]);
        let (n, lost) = load(Some(&l), 100.0);
        assert_eq!((n.len(), lost), (1, 7));
        let (n, _) = load(Some(&json!([bad("r", json!(1e30)), bad("amount", json!(-4)), bad("soft", json!(0))])), 100.0);
        assert_eq!((n[0].r, n[1].amount, n[2].soft), (RADIUS.1, HEIGHT.0, SOFT.0));
        // endlos hin und her: nach der Grenze ist Schluss, statt minutenlang zu rechnen
        let zig: Vec<i64> = (0..MAX_POINTS as i64).flat_map(|i| [if i % 2 == 0 { 0 } else { 900_000 }, i]).collect();
        let (n, lost) = load(Some(&json!(vec![bad("pts", json!(zig)); 5])), 100.0);
        assert!(n.is_empty() && lost == 5);
        assert!(room(&[], 100.0));
        assert_eq!(load(Some(&json!(vec![ok; MAX_STROKES + 5])), 100.0).1, 5);
    }
}
