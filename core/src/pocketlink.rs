//! TASCHE: UNTEN BLEIBEN STATT ABHEBEN (Issue #36)
//!
//! `pocket_paths` (pocket.rs) liefert einzelne Bahnen; früher wurde vor jeder abgehoben. Hier wird entschieden, wann der
//! Fräser unten bleiben darf: Der Weg zur nächsten Bahn muss ganz im erlaubten Bereich des Fräsermittelpunkts liegen
//! (Werkzeugradius von Wand und Inseln weg) – gerade, oder wenn das nicht geht, ein Stück an der Wand entlang.
//! Sonst wird wie bisher abgehoben. Dafür dürfen
//!  - bei „Parallel“ die Zickzack-Stücke in anderer Reihenfolge und rückwärts gefahren werden (ein Bereich nach dem anderen),
//!  - geschlossene Ringe an einem anderen Punkt anfangen (nie in anderer Richtung: Gleich-/Gegenlauf bleibt).
//!  - bei „Kontur“ ein Bereich fertig werden, bevor der nächste kommt; jeder Ring bleibt nach denen, die innen an ihm liegen.
//! „Adaptiv“ behält Reihenfolge und Helix; dort nur durch schon freies Material, damit die Umschlingung klein bleibt.
use crate::gcodesim::{hypot2, mn, mx};
use crate::pocket::{Edge, PocketPath, Zone};
use crate::polyoffset::P;
use std::collections::HashMap;

/// mm – so weit darf ein Punkt rechnerisch neben der Grenze liegen (die Bahnen selbst enden auf ihr)
const TOL: f64 = 0.003;
/// so viele der nächstgelegenen Bahnen werden als Nachfolger geprüft
const NEAR: usize = 8;

fn dist(a: P, b: P) -> f64 {
    hypot2(b[0] - a[0], b[1] - a[1])
}
fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
/// Anteil auf a→b, der p am nächsten liegt, und der Abstand dorthin
fn nearest(p: P, a: P, b: P) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 1e-18 { mx(0.0, mn(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) } else { 0.0 };
    (t, dist(p, lerp(a, b, t)))
}
pub fn length(from: P, pts: &[P]) -> f64 {
    let mut l = 0.0;
    let mut a = from;
    for &b in pts {
        l += dist(a, b);
        a = b;
    }
    l
}

/// eine Kreuzung der Strecke mit der Grenze: Anteil t auf der Strecke, Ring, Kante im Ring
#[derive(Clone, Copy)]
struct Hit {
    t: f64,
    ring: usize,
    edge: usize,
}

/// Bereich, in dem der Fräsermittelpunkt sein darf; Kanten nach Höhe sortiert (schnelle Fragen auch bei vielen Punkten)
pub struct Region {
    rings: Vec<Vec<P>>,
    /// die ersten `walls` Ringe sind Wände, die übrigen Inseln
    walls: usize,
    bands: Vec<Vec<(usize, usize)>>,
    y0: f64,
    h: f64,
}

impl Region {
    pub fn new(z: Zone) -> Region {
        let mut rings: Vec<Vec<P>> = z.wall.into_iter().filter(|r| r.len() >= 3).collect();
        let walls = rings.len();
        rings.extend(z.isl.into_iter().filter(|r| r.len() >= 3));
        let (mut y0, mut y1, mut n) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
        for p in rings.iter().flatten() {
            y0 = mn(y0, p[1]);
            y1 = mx(y1, p[1]);
            n += 1;
        }
        let count = (n / 4).clamp(1, 4000);
        let h = if n > 0 { mx((y1 - y0) / count as f64, 1e-6) } else { 1.0 };
        let mut r = Region { rings, walls, bands: vec![vec![]; count + 1], y0: if n > 0 { y0 } else { 0.0 }, h };
        for ring in 0..r.rings.len() {
            for edge in 0..r.rings[ring].len() {
                let (a, b) = r.edge(ring, edge);
                let (lo, hi) = (r.band(mn(a[1], b[1]) - TOL), r.band(mx(a[1], b[1]) + TOL));
                r.bands[lo..=hi].iter_mut().for_each(|v| v.push((ring, edge)));
            }
        }
        r
    }
    fn band(&self, y: f64) -> usize {
        let k = ((y - self.y0) / self.h).floor();
        if k > 0.0 { (k as usize).min(self.bands.len() - 1) } else { 0 }
    }
    fn edge(&self, ring: usize, edge: usize) -> Edge {
        let r = &self.rings[ring];
        (r[edge], r[(edge + 1) % r.len()])
    }
    /// im Bereich oder auf seiner Grenze: in (oder auf) einer Wand und in keiner Insel (ihr Rand ist erlaubt)
    fn allows(&self, p: P) -> bool {
        // je Ring: innen? auf dem Rand?
        let mut seen: Vec<(usize, bool, bool)> = Vec::new();
        for &(ring, edge) in &self.bands[self.band(p[1])] {
            let (a, b) = self.edge(ring, edge);
            let on = nearest(p, a, b).1 <= TOL;
            let flips = (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
            if !on && !flips {
                continue;
            }
            match seen.iter_mut().find(|s| s.0 == ring) {
                Some(s) => (s.1, s.2) = (s.1 != flips, s.2 || on),
                None => seen.push((ring, flips, on)),
            }
        }
        seen.iter().any(|&(r, inside, on)| r < self.walls && (inside || on)) && !seen.iter().any(|&(r, inside, on)| r >= self.walls && inside && !on)
    }
    /// alle Berührungen der Strecke a→b mit der Grenze, nach t sortiert
    fn hits(&self, a: P, b: P) -> Vec<Hit> {
        let len = dist(a, b);
        let (rx, ry) = (b[0] - a[0], b[1] - a[1]);
        let mut out: Vec<Hit> = Vec::new();
        let (lo, hi) = (self.band(mn(a[1], b[1]) - TOL), self.band(mx(a[1], b[1]) + TOL));
        for (k, band) in self.bands[lo..=hi].iter().enumerate() {
            for &(ring, edge) in band {
                let (c, d) = self.edge(ring, edge);
                // jede Kante nur einmal: im ersten Band, in dem beide vorkommen
                if self.band(mn(c[1], d[1]) - TOL).max(lo) != lo + k {
                    continue;
                }
                let mut add = |t: f64| out.push(Hit { t: mx(0.0, mn(1.0, t)), ring, edge });
                let (sx, sy) = (d[0] - c[0], d[1] - c[1]);
                let den = rx * sy - ry * sx;
                if den.abs() > 1e-12 {
                    let t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
                    let u = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
                    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                        add(t);
                    }
                }
                // Enden der einen Strecke auf der anderen (auch, wenn beide aufeinander liegen)
                if nearest(a, c, d).1 <= TOL {
                    add(0.0);
                }
                if nearest(b, c, d).1 <= TOL {
                    add(1.0);
                }
                if len > 1e-9 {
                    for q in [c, d] {
                        let (t, off) = nearest(q, a, b);
                        if off <= TOL {
                            add(t);
                        }
                    }
                }
            }
        }
        out.sort_by(|x, y| x.t.total_cmp(&y.t));
        out
    }
    /// erste Stelle (Anteil t), an der die Strecke den Bereich verlässt; None = der ganze Weg ist frei
    fn blocked_at(&self, a: P, b: P, hits: &[Hit]) -> Option<f64> {
        let len = dist(a, b);
        let mut from = 0.0;
        for to in hits.iter().map(|h| h.t).chain([1.0]) {
            if (to - from) * len > 2.0 * TOL {
                if [0.25, 0.5, 0.75].iter().any(|f| !self.allows(lerp(a, b, from + (to - from) * f))) {
                    return Some(from);
                }
            }
            from = mx(from, to);
        }
        None
    }
    /// Abstand zur Grenze
    fn clearance(&self, p: P) -> f64 {
        let mut d = f64::INFINITY;
        for ring in 0..self.rings.len() {
            for edge in 0..self.rings[ring].len() {
                let (a, b) = self.edge(ring, edge);
                d = mn(d, nearest(p, a, b).1);
            }
        }
        d
    }
    fn free(&self, a: P, b: P) -> bool {
        self.blocked_at(a, b, &self.hits(a, b)).is_none()
    }

    /// Weg auf Frästiefe von a nach b (ohne a, mit b): gerade, sonst um das Hindernis an seinem Rand entlang.
    /// `extra` = so viel länger (mm) als die gerade Strecke darf er sein
    pub fn link(&self, a: P, b: P, extra: f64) -> Option<Vec<P>> {
        let max = dist(a, b) + extra;
        let mut out: Vec<P> = Vec::new();
        let mut at = a;
        for _ in 0..6 {
            let hits = self.hits(at, b);
            let Some(t) = self.blocked_at(at, b, &hits) else {
                out.push(b);
                return (length(a, &out) <= max + 1e-9).then_some(out);
            };
            let eps = 2.0 * TOL / mx(dist(at, b), 1e-9);
            // der Ring, an dem es nicht weitergeht, und wo die Strecke ihn zuletzt berührt
            let mut way: Option<Vec<P>> = None;
            for s in hits.iter().filter(|h| (h.t - t).abs() <= eps) {
                let Some(e) = hits.iter().rev().find(|h| h.ring == s.ring && h.t > t + eps) else { continue };
                if let Some(w) = self.along(s, e, lerp(at, b, s.t), lerp(at, b, e.t), max) {
                    if way.as_ref().is_none_or(|o| length(at, &w) < length(at, o)) {
                        way = Some(w);
                    }
                }
            }
            let way = way?;
            at = *way.last()?;
            out.extend(way);
            if length(a, &out) > max {
                return None;
            }
        }
        None
    }
    /// am Ring entlang von s nach e, der kürzere freie Weg (mit beiden Punkten)
    fn along(&self, s: &Hit, e: &Hit, from: P, to: P, max: f64) -> Option<Vec<P>> {
        let r = &self.rings[s.ring];
        let n = r.len();
        let ahead = s.edge == e.edge && dist(r[s.edge], to) >= dist(r[s.edge], from);
        let walk = |forward: bool| -> Vec<P> {
            let mut w = vec![from];
            let steps = if forward { (e.edge + n - s.edge) % n } else { (s.edge + n - e.edge) % n };
            // dieselbe Kante: in der einen Richtung direkt, in der anderen einmal ganz herum
            let steps = if steps == 0 && ahead != forward { n } else { steps };
            for k in 0..steps {
                w.push(if forward { r[(s.edge + 1 + k) % n] } else { r[(s.edge + 2 * n - k) % n] });
            }
            w.push(to);
            w
        };
        let mut both = [walk(true), walk(false)];
        if length(from, &both[1]) < length(from, &both[0]) {
            both.swap(0, 1);
        }
        both.into_iter().find(|w| length(from, w) <= max && w.windows(2).all(|q| self.free(q[0], q[1])))
    }
}

/// Eine Bahn in Fräs-Reihenfolge
#[derive(Clone, Debug)]
pub struct Step {
    pub path: PocketPath,
    /// Weg auf Frästiefe vom Ende der Bahn davor bis zum Anfang dieser (mit Anfang); None = abheben
    pub link: Option<Vec<P>>,
}

pub struct Plan {
    pub steps: Vec<Step>,
    /// Weg vom Ende der letzten zum Anfang der ersten Bahn: die nächste Tiefe fängt an, ohne abzuheben
    pub again: Option<Vec<P>>,
}

/// wo der Fräser nach der Bahn steht
fn end_of(p: &PocketPath) -> P {
    if p.closed { p.pts[0] } else { p.pts[p.pts.len() - 1] }
}

/// Ring am Punkt anfangen lassen, der `at` am nächsten liegt (Richtung bleibt)
pub fn start_near(p: &PocketPath, at: P) -> PocketPath {
    let mut p = p.clone();
    if p.closed {
        let k = (0..p.pts.len()).min_by(|&i, &j| dist(p.pts[i], at).total_cmp(&dist(p.pts[j], at))).unwrap_or(0);
        p.pts.rotate_left(k);
    }
    p
}

/// schon gefräste Bahnen in einem Raster (nur „Adaptiv“)
struct Cut {
    cell: f64,
    grid: HashMap<(i64, i64), Vec<Edge>>,
}

impl Cut {
    fn key(&self, v: f64) -> i64 {
        (v / self.cell).floor() as i64
    }
    fn add(&mut self, p: &PocketPath) {
        let n = p.pts.len();
        for i in 0..if p.closed { n } else { n - 1 } {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            for gx in self.key(mn(a[0], b[0]))..=self.key(mx(a[0], b[0])) {
                for gy in self.key(mn(a[1], b[1]))..=self.key(mx(a[1], b[1])) {
                    self.grid.entry((gx, gy)).or_default().push((a, b));
                }
            }
        }
    }
    /// liegt der ganze Weg höchstens `cell` neben gefrästen Bahnen?
    fn covers(&self, from: P, way: &[P]) -> bool {
        let mut a = from;
        for &b in way {
            let n = mx(1.0, (dist(a, b) / (self.cell / 2.0)).ceil()) as usize;
            for k in 0..=n {
                let p = lerp(a, b, k as f64 / n as f64);
                let (gx, gy) = (self.key(p[0]), self.key(p[1]));
                let near = (gx - 1..=gx + 1).any(|x| (gy - 1..=gy + 1).any(|y| self.grid.get(&(x, y)).is_some_and(|l| l.iter().any(|&(c, d)| nearest(p, c, d).1 <= self.cell))));
                if !near {
                    return false;
                }
            }
            a = b;
        }
        true
    }
}

/// Reihenfolge und Wege für die Bahnen einer Tasche. `finish` = so viele Bahnen am Ende sind die Wand (sie bleiben zuletzt),
/// `step` = seitliche Zustellung, `tool` = Ø des Werkzeugs, `extra` = so viel Umweg (mm) statt Abheben ist in Ordnung
pub fn plan(paths: Vec<PocketPath>, finish: usize, region: &Region, strategy: &str, step: f64, tool: f64, extra: f64) -> Plan {
    let mut paths: Vec<PocketPath> = paths.into_iter().filter(|p| !p.pts.is_empty()).collect();
    let wall = paths.split_off(paths.len().saturating_sub(finish));
    let mut steps: Vec<Step> = Vec::new();
    if strategy == "adaptive" {
        let mut cut = Cut { cell: mx(0.45 * tool, 0.01), grid: HashMap::new() };
        for p in paths.into_iter().chain(wall) {
            let mut step = Step { link: None, path: p };
            if let (Some(last), None) = (steps.last(), step.path.helix) {
                let at = end_of(&last.path);
                let near = start_near(&step.path, at);
                if let Some(l) = region.link(at, near.pts[0], extra).filter(|l| cut.covers(at, l)) {
                    step = Step { path: near, link: Some(l) };
                }
            }
            cut.add(&step.path);
            steps.push(step);
        }
    } else {
        let rows = strategy != "spiral";
        // ein Bereich nach dem anderen, jeder mit seiner Wand: sonst ginge es für die Wand noch einmal zurück
        for (rough, wall) in areas(paths, wall, region) {
            let before = if rows { vec![vec![]; rough.len()] } else { inner_first(&rough, region, step) };
            chain(&mut steps, rough, before, rows, region, extra);
            let none = vec![vec![]; wall.len()];
            chain(&mut steps, wall, none, false, region, extra);
        }
    }
    let again = match (steps.first(), steps.last()) {
        (Some(a), Some(b)) if a.path.helix.is_none() => region.link(end_of(&b.path), a.path.pts[0], extra),
        _ => None,
    };
    Plan { steps, again }
}

/// Bahnen nach Bereichen sortieren, die für diesen Fräser nicht zusammenhängen (Engstelle, Insel bis an die Wand)
fn areas(paths: Vec<PocketPath>, wall: Vec<PocketPath>, region: &Region) -> Vec<(Vec<PocketPath>, Vec<PocketPath>)> {
    // eine Wand, und keine Insel berührt sie: alles hängt zusammen
    if region.walls == 1 && wall.iter().all(|p| p.closed) {
        return vec![(paths, wall)];
    }
    let mut out: Vec<(P, Vec<PocketPath>, Vec<PocketPath>)> = Vec::new();
    for (p, last) in paths.into_iter().map(|p| (p, false)).chain(wall.into_iter().map(|p| (p, true))) {
        let k = out.iter().position(|a| region.link(p.pts[0], a.0, f64::INFINITY).is_some()).unwrap_or_else(|| {
            out.push((p.pts[0], vec![], vec![]));
            out.len() - 1
        });
        if last { out[k].2.push(p) } else { out[k].1.push(p) }
    }
    out.into_iter().map(|(_, r, w)| (r, w)).collect()
}

/// „Kontur“: für jeden Ring die Ringe, die vorher dran sein müssen – die der nächsten Stufe innen, die an ihm liegen
fn inner_first(paths: &[PocketPath], region: &Region, step: f64) -> Vec<Vec<usize>> {
    // Stufe = Abstand zur Grenze in Zustellungen
    let level: Vec<i64> = paths.iter().map(|p| (region.clearance(p.pts[p.pts.len() / 2]) / step).round() as i64).collect();
    let cell = 1.5 * step;
    let key = |v: f64| (v / cell).floor() as i64;
    let cells = |p: &PocketPath| -> Vec<(i64, i64)> {
        let mut out = Vec::new();
        let n = p.pts.len();
        for i in 0..if p.closed { n } else { n - 1 } {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            let m = mx(1.0, (dist(a, b) / (cell / 2.0)).ceil()) as usize;
            out.extend((0..=m).map(|k| lerp(a, b, k as f64 / m as f64)).map(|q| (key(q[0]), key(q[1]))));
        }
        out.sort_unstable();
        out.dedup();
        out
    };
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut before = Vec::with_capacity(paths.len());
    for (i, p) in paths.iter().enumerate() {
        let mine = cells(p);
        let mut b: Vec<usize> = Vec::new();
        for &(x, y) in &mine {
            for q in (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))) {
                b.extend(grid.get(&q).into_iter().flatten().filter(|&&j| level[j] > level[i]));
            }
        }
        b.sort_unstable();
        b.dedup();
        before.push(b);
        for c in mine {
            grid.entry(c).or_default().push(i);
        }
    }
    before
}

/// Bahnen anhängen, als Nächstes immer die mit dem kürzesten Weg. `before` = Nummern, die vorher fertig sein müssen;
/// `back` = offene auch rückwärts. Ist keine erreichbar: abheben und die erste, die dran ist
fn chain(steps: &mut Vec<Step>, paths: Vec<PocketPath>, before: Vec<Vec<usize>>, back: bool, region: &Region, extra: f64) {
    let mut open: Vec<usize> = (0..paths.len()).collect();
    let mut done = vec![false; paths.len()];
    while !open.is_empty() {
        let ready = |i: usize| before[i].iter().all(|&b| done[b]);
        let first = open.iter().copied().find(|&i| ready(i)).unwrap_or(open[0]);
        let mut take = (first, Step { path: paths[first].clone(), link: None });
        if let Some(at) = steps.last().map(|s| end_of(&s.path)) {
            // Kandidaten: (Abstand, Nummer, rückwärts)
            let mut near: Vec<(f64, usize, bool)> = Vec::new();
            for &i in open.iter().filter(|&&i| ready(i)) {
                let p = &paths[i];
                if p.closed {
                    near.push((p.pts.iter().map(|&q| dist(at, q)).fold(f64::INFINITY, mn), i, false));
                } else {
                    near.push((dist(at, p.pts[0]), i, false));
                    if back {
                        near.push((dist(at, end_of(p)), i, true));
                    }
                }
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = f64::INFINITY;
            for &(d, i, turn) in near.iter().take(NEAR) {
                if best <= d {
                    break;
                }
                let mut p = start_near(&paths[i], at);
                if turn {
                    p.pts.reverse();
                }
                if let Some(l) = region.link(at, p.pts[0], extra) {
                    let len = length(at, &l);
                    if len < best {
                        best = len;
                        take = (i, Step { path: p, link: Some(l) });
                    }
                }
            }
        }
        let (i, step) = take;
        done[i] = true;
        open.retain(|&o| o != i);
        steps.push(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pocket::{pocket_paths, zone};

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
    /// „R“ mit Rundung und Loch (Insel), „S“-Bogen, schräges „I“ und ein I mit Serifen
    fn letters() -> Vec<(&'static str, Vec<P>, Vec<Vec<P>>)> {
        let mut r: Vec<P> = vec![[0.0, 0.0], [15.0, 0.0], [15.0, 30.0], [22.0, 30.0], [40.0, 0.0], [57.0, 0.0], [38.0, 32.0]];
        r.extend((0..=30).map(|i| -1.2 + i as f64 / 30.0 * 2.77).map(|a: f64| [32.0 + 22.0 * a.cos(), 56.0 + 24.0 * a.sin()]));
        r.push([0.0, 80.0]);
        let mut hole: Vec<P> = vec![[15.0, 43.0]];
        hole.extend((0..=20).map(|i| -1.57 + i as f64 / 20.0 * 3.14).map(|a: f64| [30.0 + 9.0 * a.cos(), 54.0 + 11.0 * a.sin()]));
        hole.push([15.0, 65.0]);
        let arc = |rad: f64, back: bool| -> Vec<P> {
            let v: Vec<P> = (0..=40).map(|k| k as f64 * 0.1).map(|a: f64| [60.0 + rad * a.cos(), 60.0 + rad * a.sin()]).collect();
            if back { v.into_iter().rev().collect() } else { v }
        };
        let serif = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 15.0], [30.0, 15.0], [30.0, 65.0], [40.0, 65.0], [40.0, 80.0], [0.0, 80.0], [0.0, 65.0], [10.0, 65.0], [10.0, 15.0], [0.0, 15.0]];
        vec![
            ("R", r, vec![hole]),
            ("bow", arc(40.0, false).into_iter().chain(arc(22.0, true)).collect(), vec![]),
            ("slanted I", vec![[0.0, 0.0], [20.0, 0.0], [35.0, 80.0], [15.0, 80.0]], vec![]),
            ("I", rect(0.0, 0.0, 20.0, 80.0), vec![]),
            ("serif I", serif, vec![]),
            ("two islands, one over the edge", rect(0.0, 0.0, 80.0, 50.0), vec![rect(20.0, 15.0, 30.0, 35.0), rect(60.0, 30.0, 90.0, 60.0)]),
            ("islands close together", rect(0.0, 0.0, 80.0, 50.0), vec![rect(20.0, 10.0, 38.0, 40.0), rect(41.0, 10.0, 60.0, 40.0)]),
        ]
    }
    /// Abstand eines Punktes zum Material, das stehen bleiben muss (negativ = darin); unabhängig von `Region` gerechnet
    fn room(p: P, outer: &[P], islands: &[Vec<P>]) -> f64 {
        let edge = |l: &[P]| (0..l.len()).map(|i| nearest(p, l[i], l[(i + 1) % l.len()]).1).fold(f64::INFINITY, f64::min);
        let sign = |inside: bool| if inside { 1.0 } else { -1.0 };
        let mut d = edge(outer) * sign(crate::polyoffset::point_in_poly(p[0], p[1], outer));
        for i in islands {
            d = d.min(edge(i) * sign(!crate::polyoffset::point_in_poly(p[0], p[1], i)));
        }
        d
    }
    fn planned(outer: &[P], isl: &[Vec<P>], r: f64, strategy: &str, dir: &str) -> (Vec<PocketPath>, Plan) {
        let paths = pocket_paths(outer, isl, r, r * 0.8, strategy, dir).0;
        let z = zone(outer, isl, r, dir);
        let walls = z.finish().len();
        (paths.clone(), plan(paths, walls, &Region::new(z), strategy, r * 0.8, 2.0 * r, 40.0))
    }
    /// Strecken einer Bahn auf 1/1000 mm gerundet, ohne Richtung
    fn pieces(p: &PocketPath, out: &mut Vec<[i64; 4]>) {
        let k = |v: f64| (v * 1000.0).round() as i64;
        let n = p.pts.len();
        for i in 0..if p.closed { n } else { n - 1 } {
            let (a, b) = (p.pts[i], p.pts[(i + 1) % n]);
            let (a, b) = ([k(a[0]), k(a[1])], [k(b[0]), k(b[1])]);
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            out.push([a[0], a[1], b[0], b[1]]);
        }
    }

    /// Das Wichtigste: kein Weg kommt Wand oder Insel näher als der Werkzeugradius
    #[test]
    fn links_never_touch_wall_or_island() {
        let mut links = 0;
        for (name, outer, isl) in letters() {
            for r in [0.5, 1.5875, 3.175] {
                for strategy in ["linear", "spiral", "adaptive"] {
                    let (_, pl) = planned(&outer, &isl, r, strategy, "");
                    let mut at = pl.steps.last().map(|s| end_of(&s.path)).unwrap();
                    let all = pl.again.iter().map(|l| (None, l)).chain(pl.steps.iter().enumerate().filter_map(|(i, s)| s.link.as_ref().map(|l| (Some(i), l))));
                    for (i, l) in all {
                        if let Some(i) = i {
                            at = end_of(&pl.steps[i - 1].path);
                        }
                        assert_eq!(*l.last().unwrap(), pl.steps[i.unwrap_or(0)].path.pts[0]);
                        links += 1;
                        for &b in l {
                            let n = (dist(at, b) / 0.05).ceil().max(1.0) as usize;
                            for k in 0..=n {
                                let p = lerp(at, b, k as f64 / n as f64);
                                // Ecken der versetzten Ringe sind Bögen aus kurzen Geraden: bis 0,02 mm näher
                                assert!(room(p, &outer, &isl) >= r - 0.021, "{name} {strategy} r {r}: {p:?} only {} from the wall", room(p, &outer, &isl));
                            }
                            at = b;
                        }
                    }
                }
            }
        }
        assert!(links > 500, "{links}");
    }

    /// Umordnen lässt nichts weg und fügt nichts hinzu; Ringe behalten ihre Richtung
    #[test]
    fn the_same_cuts_in_another_order() {
        for (name, outer, isl) in letters() {
            for strategy in ["linear", "spiral", "adaptive"] {
                for dir in ["", "climb", "conventional"] {
                    let (old, pl) = planned(&outer, &isl, 1.5875, strategy, dir);
                    let (mut a, mut b) = (vec![], vec![]);
                    old.iter().for_each(|p| pieces(p, &mut a));
                    pl.steps.iter().for_each(|s| pieces(&s.path, &mut b));
                    a.sort_unstable();
                    b.sort_unstable();
                    assert_eq!(a, b, "{name} {strategy} {dir}");
                    let turns = |l: &mut dyn Iterator<Item = &PocketPath>| l.filter(|p| p.closed && crate::polyoffset::polygon_area(&p.pts) > 0.0).count();
                    assert_eq!(turns(&mut old.iter()), turns(&mut pl.steps.iter().map(|s| &s.path)), "{name} {strategy} {dir}");
                }
            }
        }
    }

    /// Issue #36: ein Buchstabe wird mit einmal Eintauchen ausgeräumt
    #[test]
    fn letters_need_one_plunge() {
        for (name, outer, isl) in letters() {
            for strategy in ["linear", "spiral"] {
                let (old, pl) = planned(&outer, &isl, 3.175, strategy, "climb");
                let lifts = pl.steps.iter().filter(|s| s.link.is_none()).count();
                println!("{name} {strategy}: {} -> {lifts}", old.len());
                let want = if name == "islands close together" { 3 } else { 1 };
                assert!(lifts <= want, "{name} {strategy}: {lifts} (before: {})", old.len());
            }
        }
    }

    /// Eine Insel teilt die Tasche in zwei Bereiche (das „I“ aus Issue #36): je Bereich einmal eintauchen, mit seiner Wand
    #[test]
    fn a_split_pocket_needs_one_plunge_per_area() {
        for strategy in ["linear", "spiral"] {
            let (_, pl) = planned(&rect(0.0, 0.0, 30.0, 80.0), &[rect(4.0, 35.0, 26.0, 45.0)], 3.0, strategy, "climb");
            let lifts: Vec<usize> = (0..pl.steps.len()).filter(|&i| pl.steps[i].link.is_none()).collect();
            assert_eq!(lifts.len(), 2, "{strategy}");
            let side = |i: usize| pl.steps[i].path.pts[0][1] > 40.0;
            assert!((0..lifts[1]).all(|i| side(i) == side(0)) && (lifts[1]..pl.steps.len()).all(|i| side(i) != side(0)), "{strategy}");
        }
    }

    /// Zwei Taschen-Teile, zwischen denen der Fräser nicht durchpasst: dort wird abgehoben
    #[test]
    fn lifts_where_the_tool_does_not_fit_through() {
        let dumbbell = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 8.0], [40.0, 8.0], [40.0, 0.0], [60.0, 0.0], [60.0, 20.0], [40.0, 20.0], [40.0, 12.0], [20.0, 12.0], [20.0, 20.0], [0.0, 20.0]];
        for strategy in ["linear", "spiral"] {
            // Steg 4 mm hoch, Fräser 6 mm
            let (_, pl) = planned(&dumbbell, &[], 3.0, strategy, "");
            assert!(pl.steps.iter().filter(|s| s.link.is_none()).count() >= 2, "{strategy}");
            // Fräser 3 mm: passt durch
            let (_, pl) = planned(&dumbbell, &[], 1.5, strategy, "");
            assert_eq!(pl.steps.iter().filter(|s| s.link.is_none()).count(), 1, "{strategy}");
        }
    }

    /// „Kontur“: kein Ring kommt vor dem, der innen an ihm liegt
    #[test]
    fn rings_still_go_from_the_inside_out() {
        let (_, pl) = planned(&rect(0.0, 0.0, 60.0, 40.0), &[], 3.0, "spiral", "");
        let size: Vec<f64> = pl.steps.iter().map(|s| crate::polyoffset::polygon_area(&s.path.pts).abs()).collect();
        assert!(size.len() > 3 && size.windows(2).all(|w| w[0] <= w[1]), "{size:?}");
    }
}
