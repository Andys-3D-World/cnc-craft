//! SCHNITTMASKEN beim Einlesen (PDF, EPS, SVG): Was eine Zeichnung mit einer Maske verdeckt, zeigt kein Programm – also soll
//! es auch nicht geschnitten werden.
//!
//! `Clip` = alle Masken, die an einer Stelle gelten (jede engt weiter ein). `cut` schneidet einen gemalten Pfad daran ab:
//! Flächen bekommen eine neue Kante entlang der Maske, Striche hören dort auf. Liegt alles innerhalb (oder höchstens `TOL`
//! daneben, denn Programme runden), kommt None zurück und die Punkte bleiben genau, wie sie in der Datei stehen.

use crate::importplt::Pt;
use crate::polyclip::{self, Multi, Op};
use std::cell::Cell;
use std::rc::Rc;

/// so weit darf etwas über den Rand der Maske stehen (mm), ohne dass es als abgeschnitten gilt
const TOL: f64 = 0.05;
/// Flächen, die beim Abschneiden übrig bleiben und kleiner sind (mm²), sind Rechenreste
const CRUMB: f64 = 0.005;
/// Grenze für alles zusammen (geprüfte Kanten), danach bleibt der Rest der Datei unbeschnitten
const WORK: u64 = 400_000_000;
/// so viele Punkte höchstens in einer Flächen-Rechnung
const MAX_AREA: usize = 200_000;

/// Wie der Pfad gemalt wird
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paint {
    Line,
    /// Fläche; true = gerade/ungerade (`f*`, `evenodd`)
    Fill(bool),
}
/// Punkte und ob geschlossen
pub type Shape = (Vec<Pt>, bool);

type Box4 = [f64; 4];
fn bounds<'a>(p: impl Iterator<Item = &'a Pt>) -> Box4 {
    p.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)])
}
fn holds(b: &Box4, i: &Box4, tol: f64) -> bool {
    i[0] >= b[0] - tol && i[1] >= b[1] - tol && i[2] <= b[2] + tol && i[3] <= b[3] + tol
}
/// ohne doppelte Punkte hintereinander, auch nicht am Schluss
fn tidy(p: &[Pt]) -> Vec<Pt> {
    let near = |a: &Pt, b: &Pt| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9;
    let mut out: Vec<Pt> = Vec::with_capacity(p.len());
    for q in p {
        if !out.last().is_some_and(|l| near(l, q)) {
            out.push(Pt { x: q.x, y: q.y });
        }
    }
    while out.len() > 1 && near(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}
fn area2(p: &[Pt]) -> f64 {
    (0..p.len()).map(|i| (&p[i], &p[(i + 1) % p.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum()
}
/// Rechteck längs der Achsen?
fn as_box(p: &[Pt]) -> Option<Box4> {
    let b = bounds(p.iter());
    let corner = |q: &Pt| ((q.x - b[0]).abs() < 1e-6 || (q.x - b[2]).abs() < 1e-6) && ((q.y - b[1]).abs() < 1e-6 || (q.y - b[3]).abs() < 1e-6);
    let side = |a: &Pt, c: &Pt| (a.x - c.x).abs() < 1e-6 || (a.y - c.y).abs() < 1e-6;
    (p.len() == 4 && p.iter().all(corner) && (0..4).all(|i| side(&p[i], &p[(i + 1) % 4])) && (area2(p).abs() / 2.0 - (b[2] - b[0]) * (b[3] - b[1])).abs() < 1e-6).then_some(b)
}
fn box_ring(b: &Box4) -> Vec<Pt> {
    [(0, 1), (2, 1), (2, 3), (0, 3)].map(|(x, y)| Pt { x: b[x], y: b[y] }).to_vec()
}

/// Eine Maske: geschlossene Ringe. Ein Gitter merkt sich, welche Kanten wo liegen: Feld ohne Kante = überall innen oder überall außen
struct Region {
    rings: Vec<Vec<Pt>>,
    even_odd: bool,
    bb: Box4,
    edges: Vec<[f64; 4]>,
    /// Felder je Seite
    n: usize,
    rows: Vec<Vec<u32>>,
    cells: Vec<Vec<u32>>,
    /// Feld ohne Kante: 0 noch nicht gefragt, 1 außen, 2 innen
    known: Vec<Cell<u8>>,
}
impl Region {
    fn new(rings: Vec<Vec<Pt>>, even_odd: bool) -> Region {
        let bb = bounds(rings.iter().flatten());
        let edges: Vec<[f64; 4]> = rings.iter().flat_map(|r| (0..r.len()).map(|i| (&r[i], &r[(i + 1) % r.len()])).map(|(a, b)| [a.x, a.y, b.x, b.y])).collect();
        let n = (((edges.len() as f64).sqrt() * 1.5) as usize).clamp(1, 256);
        let mut r = Region { rings, even_odd, bb, edges, n, rows: vec![vec![]; n], cells: vec![vec![]; n * n], known: vec![Cell::new(0); n * n] };
        for k in 0..r.edges.len() {
            let [x0, y0, x1, y1] = r.edges[k];
            for row in r.at(y0.min(y1), 1)..=r.at(y0.max(y1), 1) {
                r.rows[row].push(k as u32);
            }
            for c in r.along(x0, y0, x1, y1) {
                r.cells[c].push(k as u32);
            }
        }
        r
    }
    /// Zeile oder Spalte im Gitter
    fn at(&self, v: f64, axis: usize) -> usize {
        let l = self.bb[axis + 2] - self.bb[axis];
        if l > 0.0 { (((v - self.bb[axis]) / l * self.n as f64).max(0.0) as usize).min(self.n - 1) } else { 0 }
    }
    /// Felder, durch die eine Strecke geht (lieber eins mehr)
    fn along(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<usize> {
        let (r0, r1) = (self.at(y0.min(y1), 1), self.at(y0.max(y1), 1));
        let mut out = vec![];
        for row in r0..=r1 {
            let (mut a, mut b) = (x0.min(x1), x0.max(x1));
            if r0 != r1 {
                let h = (self.bb[3] - self.bb[1]) / self.n as f64;
                let y = |k: usize| self.bb[1] + h * k as f64;
                let x = |y: f64| x0 + ((y - y0) / (y1 - y0)).clamp(0.0, 1.0) * (x1 - x0);
                // außerhalb des Gitters gehört alles zur ersten und letzten Zeile
                let (p, q) = (x(if row == 0 { f64::MIN } else { y(row) - h * 1e-6 }), x(if row == self.n - 1 { f64::MAX } else { y(row + 1) + h * 1e-6 }));
                (a, b) = (p.min(q), p.max(q));
            }
            out.extend((self.at(a, 0)..=self.at(b, 0)).map(|c| row * self.n + c));
        }
        out
    }
    fn inside(&self, x: f64, y: f64, work: &mut u64) -> bool {
        if x < self.bb[0] || x > self.bb[2] || y < self.bb[1] || y > self.bb[3] {
            return false;
        }
        let row = self.at(y, 1);
        let cell = row * self.n + self.at(x, 0);
        *work += 1;
        if self.known[cell].get() > 0 {
            return self.known[cell].get() == 2;
        }
        *work += self.rows[row].len() as u64;
        let (mut wind, mut count) = (0, 0);
        for e in self.rows[row].iter().map(|&k| &self.edges[k as usize]) {
            if (e[1] <= y) != (e[3] <= y) && e[0] + (y - e[1]) / (e[3] - e[1]) * (e[2] - e[0]) > x {
                wind += if e[3] > e[1] { 1 } else { -1 };
                count += 1;
            }
        }
        let is = if self.even_odd { count % 2 == 1 } else { wind != 0 };
        if self.cells[cell].is_empty() {
            self.known[cell].set(1 + u8::from(is));
        }
        is
    }
    /// höchstens `TOL` neben einer Kante?
    fn near(&self, x: f64, y: f64, work: &mut u64) -> bool {
        let mut found = false;
        for row in self.at(y - TOL, 1)..=self.at(y + TOL, 1) {
            for col in self.at(x - TOL, 0)..=self.at(x + TOL, 0) {
                let list = &self.cells[row * self.n + col];
                *work += list.len() as u64 + 1;
                found |= list.iter().map(|&k| &self.edges[k as usize]).any(|e| {
                    let (dx, dy) = (e[2] - e[0], e[3] - e[1]);
                    let l = dx * dx + dy * dy;
                    let t = if l > 0.0 { (((x - e[0]) * dx + (y - e[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
                    let (px, py) = (e[0] + t * dx - x, e[1] + t * dy - y);
                    px * px + py * py <= TOL * TOL
                });
            }
        }
        found
    }
    /// Loch oder zweiter Teil der Maske mitten in der Fläche? Dann reicht es nicht, dass deren Rand zu sehen ist
    fn reaches_into(&self, rings: &[Vec<Pt>], even_odd: bool, work: &mut u64) -> bool {
        if self.rings.len() < 2 || rings.is_empty() {
            return false;
        }
        let shape = Region::new(rings.to_vec(), even_odd);
        self.edges.iter().any(|e| {
            let (x, y) = ((e[0] + e[2]) / 2.0, (e[1] + e[3]) / 2.0);
            shape.inside(x, y, work) && !shape.near(x, y, work)
        })
    }
    /// Stücke des Linienzugs, die in der Maske liegen, und ob das alles ist
    fn split(&self, pts: &[Pt], closed: bool, work: &mut u64) -> (Vec<Vec<Pt>>, bool) {
        let n = pts.len();
        let mut runs: Vec<Vec<Pt>> = vec![];
        let (mut open, mut all) = (false, true);
        let mut cuts: Vec<f64> = vec![];
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (&pts[i], &pts[(i + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            cuts.clear();
            let fields = self.along(a.x, a.y, b.x, b.y);
            *work += fields.iter().map(|c| self.cells[*c].len() as u64 + 1).sum::<u64>();
            for e in fields.iter().flat_map(|c| &self.cells[*c]).map(|&k| &self.edges[k as usize]) {
                let (ex, ey) = (e[2] - e[0], e[3] - e[1]);
                let d = dx * ey - dy * ex;
                if d == 0.0 {
                    continue;
                }
                let t = ((e[0] - a.x) * ey - (e[1] - a.y) * ex) / d;
                let u = ((e[0] - a.x) * dy - (e[1] - a.y) * dx) / d;
                if t > 1e-9 && t < 1.0 - 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                    cuts.push(t);
                }
            }
            cuts.push(1.0);
            cuts.sort_by(f64::total_cmp);
            let mut from = 0.0;
            for &to in &cuts {
                if to - from < 1e-9 {
                    continue;
                }
                let at = |t: f64| if t == 1.0 { Pt { x: b.x, y: b.y } } else { Pt { x: a.x + t * dx, y: a.y + t * dy } };
                let mid = at((from + to) / 2.0);
                if self.inside(mid.x, mid.y, work) || self.near(mid.x, mid.y, work) {
                    if !open {
                        runs.push(vec![at(from)]);
                    }
                    open = true;
                    if let Some(r) = runs.last_mut() {
                        r.push(at(to));
                    }
                } else {
                    (open, all) = (false, false);
                }
                from = to;
            }
        }
        // geschlossen: Das letzte Stück läuft am Anfang weiter
        if closed && open && !all && runs.len() > 1 && runs[0][0].x == pts[0].x && runs[0][0].y == pts[0].y {
            let first = runs.remove(0);
            if let Some(l) = runs.last_mut() {
                l.extend(first.into_iter().skip(1));
            }
        }
        (runs, all)
    }
}

fn to_ring(p: &[Pt]) -> polyclip::Ring {
    // auf 1e-6 gerundet: Kanten, die sich nur um Rechenreste unterscheiden, fallen zusammen
    p.iter().map(|q| [(q.x * 1e6).round() / 1e6, (q.y * 1e6).round() / 1e6]).collect()
}
/// Fläche aus Ringen; `even_odd` oder nach Umlauf (dann zählt nur, wo die Fläche wirklich wechselt)
fn area(rings: &[Vec<Pt>], even_odd: bool) -> Result<Multi, String> {
    let sign: Vec<i32> = rings.iter().map(|r| if area2(r) < 0.0 { -1 } else { 1 }).collect();
    let one = |r: &Vec<Pt>| vec![vec![to_ring(r)]];
    if rings.len() == 1 {
        return Ok(one(&rings[0]));
    }
    if !even_odd && sign.iter().all(|s| *s == sign[0]) {
        return polyclip::run(Op::Union, &rings.iter().map(one).collect::<Vec<_>>());
    }
    let regions: Vec<Region> = if even_odd { vec![] } else { rings.iter().map(|r| Region::new(vec![r.clone()], true)).collect() };
    let shows = |k: usize| {
        if even_odd {
            return true;
        }
        let (a, b) = (&rings[k][0], &rings[k][1]);
        let around: i32 = (0..rings.len()).filter(|&o| o != k && regions[o].inside((a.x + b.x) / 2.0, (a.y + b.y) / 2.0, &mut 0)).map(|o| sign[o]).sum();
        (around == 0) != (around + sign[k] == 0)
    };
    polyclip::run(Op::Xor, &(0..rings.len()).filter(|k| shows(*k)).map(|k| one(&rings[k])).collect::<Vec<_>>())
}
fn outlines(m: Multi) -> Vec<Vec<Pt>> {
    let rings = m.into_iter().flatten().map(|r| tidy(&r.iter().map(|p| Pt { x: p[0], y: p[1] }).collect::<Vec<_>>()));
    rings.filter(|r| r.len() > 2 && area2(r).abs() / 2.0 > CRUMB).collect()
}
fn length(p: &[Pt]) -> f64 {
    p.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum()
}

/// Alle Masken, die gerade gelten
#[derive(Clone, Default)]
pub struct Clip {
    /// Rechtecke längs der Achsen fallen zu einem zusammen; verkehrt herum = alles ist verdeckt
    rect: Option<Box4>,
    rest: Vec<Rc<Region>>,
    work: Rc<Cell<u64>>,
}
impl Clip {
    pub fn is_none(&self) -> bool {
        self.rect.is_none() && self.rest.is_empty()
    }
    /// Eine Maske mehr. Offene Ringe gelten als geschlossen, ohne Fläche verdeckt sie alles
    pub fn and(&self, rings: &[Vec<Pt>], even_odd: bool) -> Clip {
        let mut out = self.clone();
        let mut rings: Vec<Vec<Pt>> = rings.iter().map(|r| tidy(r)).filter(|r| r.len() > 2).collect();
        if rings.iter().flatten().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return out; // kaputte Zahlen: keine Maske
        }
        let boxed = if rings.len() == 1 { as_box(&rings[0]) } else { None };
        if rings.is_empty() || boxed.is_some() {
            let b = boxed.unwrap_or([0.0, 0.0, -1.0, -1.0]);
            out.rect = Some(self.rect.map_or(b, |r| [r[0].max(b[0]), r[1].max(b[1]), r[2].min(b[2]), r[3].min(b[3])]));
        } else {
            let same = |r: &Region| r.even_odd == even_odd && r.rings.len() == rings.len() && r.rings.iter().zip(&rings).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.x == q.x && p.y == q.y));
            if !self.rest.iter().any(|r| same(r)) {
                self.work.set(self.work.get() + rings.iter().map(|r| r.len() as u64 * 4).sum::<u64>());
                out.rest.push(Rc::new(Region::new(std::mem::take(&mut rings), even_odd)));
            }
        }
        out
    }
    fn hides_all(&self) -> bool {
        self.rect.is_some_and(|r| r[2] <= r[0] || r[3] <= r[1])
    }
    /// Pfad eines Malbefehls an den Masken abschneiden. None = es bleibt alles, wie es ist
    pub fn cut(&self, paths: &[Shape], paint: Paint) -> Option<Vec<Shape>> {
        if self.is_none() || paths.is_empty() || self.work.get() > WORK {
            return None;
        }
        if self.hides_all() {
            return Some(vec![]);
        }
        let mut now: Option<Vec<Shape>> = None;
        let rect = self.rect.filter(|r| !holds(r, &bounds(paths.iter().flat_map(|p| &p.0)), TOL)).map(|r| Rc::new(Region::new(vec![box_ring(&r)], true)));
        for region in rect.iter().chain(&self.rest) {
            let mut work = 0;
            if let Some(next) = one_mask(region, now.as_deref().unwrap_or(paths), paint, &mut work) {
                now = Some(next);
            }
            self.work.set(self.work.get() + work);
        }
        now
    }
    /// Rand der Masken: was ein Farbverlauf (`sh`) ausfüllt. Leer ohne Maske oder wenn sie die ganze Seite zeigt
    pub fn outline(&self, page: Option<&Vec<Pt>>) -> Vec<Vec<Pt>> {
        if self.is_none() || self.hides_all() {
            return vec![];
        }
        let covers = |r: &Box4| page.is_some_and(|p| holds(r, &bounds(p.iter()), TOL));
        let rect = self.rect.filter(|r| !covers(r) && !(self.rest.len() == 1 && holds(r, &self.rest[0].bb, TOL)));
        match (&rect, self.rest.as_slice()) {
            (None, []) => vec![],
            (Some(r), []) => vec![box_ring(r)],
            (None, [r]) => r.rings.clone(),
            (_, rest) => {
                let mut list: Vec<Result<Multi, String>> = rest.iter().map(|r| area(&r.rings, r.even_odd)).collect();
                list.extend(rect.map(|r| area(&[box_ring(&r)], true)));
                if rest.iter().map(|r| r.edges.len()).sum::<usize>() > MAX_AREA {
                    return vec![];
                }
                let all: Result<Vec<Multi>, String> = list.into_iter().collect();
                all.and_then(|l| polyclip::run(Op::Intersection, &l)).map(outlines).unwrap_or_default()
            }
        }
    }
}

/// eine Maske anwenden; None = nichts davon ist verdeckt
fn one_mask(region: &Region, paths: &[Shape], paint: Paint, work: &mut u64) -> Option<Vec<Shape>> {
    let fill = paint != Paint::Line;
    let parts: Vec<(Vec<Vec<Pt>>, bool)> = paths.iter().map(|(p, closed)| if p.len() < 2 { (vec![], true) } else { region.split(p, *closed || fill, work) }).collect();
    let rings: Vec<Vec<Pt>> = if fill && region.rings.len() > 1 { paths.iter().map(|p| tidy(&p.0)).filter(|r| r.len() > 2).collect() } else { vec![] };
    let into = region.reaches_into(&rings, paint == Paint::Fill(true), work);
    if parts.iter().all(|p| p.1) && !into {
        return None;
    }
    let keep = |k: usize| (paths[k].0.iter().map(|p| Pt { x: p.x, y: p.y }).collect::<Vec<_>>(), paths[k].1);
    let pieces = || {
        let mut out = vec![];
        for (k, (runs, all)) in parts.iter().enumerate() {
            if *all {
                out.push(keep(k));
            } else {
                out.extend(runs.iter().filter(|r| length(r) > 2.0 * TOL).map(|r| (r.iter().map(|p| Pt { x: p.x, y: p.y }).collect(), false)));
            }
        }
        out
    };
    let Paint::Fill(even_odd) = paint else { return Some(pieces()) };
    // keine Kante geht durch den Rand: ganz innen bleibt, ganz außen fällt weg – außer etwas liegt rund um die Maske
    let around = |k: usize| holds(&bounds(paths[k].0.iter()), &region.bb, 0.0);
    if !into && (0..paths.len()).all(|k| parts[k].1 || (parts[k].0.is_empty() && !around(k))) {
        return Some((0..paths.len()).filter(|k| parts[*k].1).map(keep).collect());
    }
    let rings: Vec<Vec<Pt>> = paths.iter().map(|p| tidy(&p.0)).filter(|r| r.len() > 2).collect();
    let size = rings.iter().map(Vec::len).sum::<usize>() + region.edges.len();
    if rings.is_empty() {
        return Some(vec![]);
    }
    if size > MAX_AREA {
        return Some(pieces());
    }
    *work += size as u64 * 200;
    let cut = area(&rings, even_odd).and_then(|a| Ok((a, area(&region.rings, region.even_odd)?))).and_then(|(a, b)| polyclip::run(Op::Intersection, &[a, b]));
    Some(match cut {
        Ok(m) => outlines(m).into_iter().map(|r| (r, true)).collect(),
        Err(_) => pieces(),
    })
}

/// mehrere Flächen zu einer Maske vereinen (clipPath mit mehreren Formen): Ringe nach der Regel gerade/ungerade
pub fn join(list: &[(Vec<Vec<Pt>>, bool)]) -> Vec<Vec<Pt>> {
    let clean: Vec<(Vec<Vec<Pt>>, bool)> = list.iter().map(|(r, e)| (r.iter().map(|r| tidy(r)).filter(|r| r.len() > 2).collect::<Vec<_>>(), *e)).filter(|l| !l.0.is_empty()).collect();
    let all: Result<Vec<Multi>, String> = clean.iter().map(|(r, e)| area(r, *e)).collect();
    match all.and_then(|l| if l.is_empty() { Ok(vec![]) } else { polyclip::run(Op::Union, &l) }) {
        Ok(m) => outlines(m),
        Err(_) => clean.into_iter().flat_map(|l| l.0).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(p: &[(f64, f64)]) -> Vec<Pt> {
        p.iter().map(|q| Pt { x: q.0, y: q.1 }).collect()
    }
    fn sq(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt> {
        box_ring(&[x0, y0, x1, y1])
    }
    fn back(mut r: Vec<Pt>) -> Vec<Pt> {
        r.reverse();
        r
    }
    fn size(l: &[Shape]) -> f64 {
        // Löcher laufen andersherum
        (l.iter().map(|p| area2(&p.0)).sum::<f64>() / 2.0 * 1e6).round() / 1e6
    }
    const EVEN: Paint = Paint::Fill(true);
    const WIND: Paint = Paint::Fill(false);

    #[test]
    fn inside_stays_untouched() {
        let c = Clip::default().and(&[sq(0.0, 0.0, 100.0, 50.0)], false);
        for p in [Paint::Line, EVEN, WIND] {
            assert!(c.cut(&[(sq(0.0, 0.0, 100.0, 50.0), true)], p).is_none());
            // gerundet: 0,04 mm über dem Rand ist noch innen
            assert!(c.cut(&[(sq(-0.04, 0.0, 100.04, 50.0), true)], p).is_none());
            assert!(Clip::default().cut(&[(sq(-9.0, 0.0, 900.0, 50.0), true)], p).is_none());
        }
        // eine schräge Maske und genau dieselbe Form
        let tri = ring(&[(0.0, 0.0), (90.0, 10.0), (30.0, 70.0)]);
        assert!(Clip::default().and(&[tri.clone()], false).cut(&[(back(tri), true)], WIND).is_none());
    }

    #[test]
    fn areas_get_a_new_edge_and_lines_end() {
        let c = Clip::default().and(&[sq(0.0, 0.0, 10.0, 10.0)], false);
        let half = c.cut(&[(sq(5.0, 5.0, 25.0, 8.0), true)], WIND).unwrap();
        assert_eq!((half.len(), half[0].1, size(&half)), (1, true, 15.0));
        // der Rahmen derselben Form als Strich: ein offenes U
        let line = c.cut(&[(sq(5.0, 5.0, 25.0, 8.0), true)], Paint::Line).unwrap();
        assert_eq!((line.len(), line[0].1, length(&line[0].0)), (1, false, 13.0));
        // quer durch: nur der Teil in der Mitte; ganz daneben: nichts
        let across = c.cut(&[(ring(&[(-5.0, 5.0), (15.0, 5.0)]), false)], Paint::Line).unwrap();
        assert_eq!((across[0].0[0].x, across[0].0[1].x), (0.0, 10.0));
        assert!(c.cut(&[(sq(20.0, 0.0, 30.0, 9.0), true)], WIND).unwrap().is_empty() && c.cut(&[(sq(20.0, 0.0, 30.0, 9.0), true)], Paint::Line).unwrap().is_empty());
        // ein Hintergrund rundherum wird so groß wie die Maske, als Strich ist er nicht zu sehen
        assert_eq!(size(&c.cut(&[(sq(-9.0, -9.0, 30.0, 30.0), true)], EVEN).unwrap()), 100.0);
        assert!(c.cut(&[(sq(-9.0, -9.0, 30.0, 30.0), true)], Paint::Line).unwrap().is_empty());
        // zwei Teile, eins bleibt ganz, das andere fällt weg: Punkte wie in der Datei
        let two = c.cut(&[(sq(1.0, 1.0, 2.0, 2.0), true), (sq(20.0, 1.0, 21.0, 2.0), true)], WIND).unwrap();
        assert_eq!((two.len(), two[0].0[2].x), (1, 2.0));
    }

    #[test]
    fn holes_and_both_rules() {
        let c = Clip::default().and(&[sq(0.0, 0.0, 10.0, 10.0)], false);
        // Ring, halb verdeckt: 5 × 10 außen, 2 × 4 Loch
        let frame = [(sq(5.0, 0.0, 15.0, 10.0), true), (sq(8.0, 3.0, 12.0, 7.0), true)];
        assert_eq!(size(&c.cut(&frame, EVEN).unwrap()), 42.0);
        // gleicher Umlauf: ohne gerade/ungerade ist das kein Loch, anders herum schon
        assert_eq!(size(&c.cut(&frame, WIND).unwrap()), 50.0);
        let hole = [(sq(5.0, 0.0, 15.0, 10.0), true), (back(sq(8.0, 3.0, 12.0, 7.0)), true)];
        let cut = c.cut(&hole, WIND).unwrap();
        assert_eq!((size(&cut), cut.len()), (42.0, 1));
        // Insel im Loch
        let island = [hole[0].clone(), hole[1].clone(), (sq(9.0, 4.0, 11.0, 6.0), true)];
        let cut = c.cut(&island, WIND).unwrap();
        assert_eq!((size(&cut), cut.len()), (44.0, 2));
        // Maske mit Loch: was im Loch liegt, ist verdeckt
        let m = Clip::default().and(&[sq(0.0, 0.0, 10.0, 10.0), sq(4.0, 4.0, 6.0, 6.0)], true);
        assert_eq!(size(&m.cut(&[(sq(0.0, 0.0, 10.0, 10.0), true)], WIND).unwrap()), 96.0);
        assert!(m.cut(&[(sq(4.5, 4.5, 5.5, 5.5), true)], WIND).unwrap().is_empty());
    }

    #[test]
    fn masks_in_masks() {
        let c = Clip::default().and(&[sq(0.0, 0.0, 10.0, 10.0)], false).and(&[sq(5.0, -5.0, 20.0, 5.0)], false);
        assert_eq!(size(&c.cut(&[(sq(0.0, 0.0, 30.0, 30.0), true)], WIND).unwrap()), 25.0);
        let tri = ring(&[(0.0, 0.0), (10.0, 0.0), (0.0, 10.0)]);
        let d = Clip::default().and(&[sq(0.0, 0.0, 10.0, 5.0)], false).and(&[tri], false);
        assert_eq!(size(&d.cut(&[(sq(-1.0, -1.0, 30.0, 30.0), true)], WIND).unwrap()), 37.5);
        assert_eq!(size(&d.outline(None).into_iter().map(|r| (r, true)).collect::<Vec<_>>()), 37.5);
        // getrennte Masken oder eine ohne Fläche: alles verdeckt
        for e in [c.and(&[sq(50.0, 0.0, 60.0, 5.0)], false), c.and(&[], false), c.and(&[ring(&[(0.0, 0.0), (5.0, 5.0)])], false)] {
            assert!(e.cut(&[(sq(1.0, 1.0, 2.0, 2.0), true)], Paint::Line).unwrap().is_empty() && e.outline(None).is_empty());
        }
        // Rand für Farbverläufe: die ganze Seite ist keine Form
        let page = sq(0.0, 0.0, 10.0, 10.0);
        let c = Clip::default().and(&[page.clone()], false);
        assert!(c.outline(Some(&page)).is_empty() && c.outline(None).len() == 1 && Clip::default().outline(None).is_empty());
        assert_eq!(c.and(&[sq(2.0, 2.0, 5.0, 5.0)], false).outline(Some(&page)).len(), 1);
        // mehrere Formen in einer Maske, die sich überlappen
        let l = join(&[(vec![sq(0.0, 0.0, 6.0, 6.0)], false), (vec![sq(4.0, 0.0, 10.0, 6.0)], false)]);
        assert_eq!(size(&l.into_iter().map(|r| (r, true)).collect::<Vec<_>>()), 60.0);
    }

    #[test]
    fn a_circle_as_mask_and_closed_lines_that_start_inside() {
        let n = 400;
        let circle: Vec<Pt> = (0..n).map(|i| f64::from(i) / f64::from(n) * std::f64::consts::TAU).map(|a| Pt { x: 10.0 * a.cos(), y: 10.0 * a.sin() }).collect();
        let c = Clip::default().and(&[circle], false);
        let cut = c.cut(&[(sq(0.0, 0.0, 20.0, 20.0), true)], WIND).unwrap();
        assert!((size(&cut) - 78.54).abs() < 0.02, "{}", size(&cut));
        // fängt innen an, geht hinaus und kommt zurück: ein Stück, kein Schnitt am Anfangspunkt
        let line = c.cut(&[(sq(0.0, -3.0, 20.0, 3.0), true)], Paint::Line).unwrap();
        assert_eq!((line.len(), line[0].1), (1, false));
        assert!((length(&line[0].0) - (6.0 + 2.0 * 91f64.sqrt())).abs() < 0.01);
    }

    #[test]
    fn big_drawings_are_quick() {
        // 200 000 Punkte gegen eine Maske mit 20 000
        let star = |n: usize, r: f64| -> Vec<Pt> {
            (0..n).map(|i| (i as f64 / n as f64 * std::f64::consts::TAU, if i % 2 == 0 { r } else { r * 0.99 })).map(|(a, r)| Pt { x: r * a.cos(), y: r * a.sin() }).collect()
        };
        let c = Clip::default().and(&[star(20_000, 100.0)], false);
        let t = std::time::Instant::now();
        assert!(c.cut(&[(star(200_000, 90.0), true)], WIND).is_none());
        assert!(!c.cut(&[(star(200_000, 100.5), true)], Paint::Line).unwrap().is_empty());
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
}
