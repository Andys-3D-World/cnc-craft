//! TEIL FÜR TEIL – welche Formen gehören beim Laser zu einem Teil, und in welcher Reihenfolge kommen die Teile dran?
//! (Schalter „Teil für Teil fertig machen“, Issue #44; laserjob.rs teilt danach die Ebenen auf)
//!
//! Regeln:
//!   - Eine Gruppe ist ein Teil. Ohne Gruppe gehört zusammen, was im selben ausgeschnittenen Umriss liegt.
//!   - Eine Gruppe, die in einem anderen Umriss liegt, gehört dazu (Schraubenlöcher). Nur wenn sie selbst ein ganzes Teil ist
//!     (Umriss mit etwas darin, z. B. ein kleines Teil im Ausschnitt eines großen), bleibt sie eines und kommt vor dem äußeren.
//!   - Schnitte, die sich kreuzen, bleiben zusammen, ebenso Flächen einer Füll-Ebene, die übereinander liegen (gerade/ungerade),
//!     und zwei Teile, wenn eine Gravur des einen auf dem anderen liegt.
//!   - Was in oder auf einem Umriss liegt, ist also immer fertig, bevor (oder während) dieses Teil ausgeschnitten wird.
//!   - Was graviert wird und über mehrere Teile geht oder auf keinem liegt, kommt vor allen Teilen: Danach wäre der Grund schon lose.
//!   - Alles ist eine einzige Gruppe: Dann zählen nur die Umrisse.

use crate::cutorder::{self, Item};
use crate::gcodesim::{hypot2, mn, mx};
use crate::polyoffset::point_in_poly;
use std::collections::{BTreeMap, HashMap, HashSet};

type P = [f64; 2];

/// Eine Bahn der Zeichnung (mm)
#[derive(Clone, Debug, Default)]
pub struct Line {
    /// Nummer der Form
    pub shape: usize,
    pub group: Option<String>,
    pub pts: Vec<P>,
    pub closed: bool,
    /// wird durchgeschnitten (sonst: graviert)
    pub cut: bool,
    /// Füll-Ebene, auf der die Fläche liegt (gerade/ungerade mit den anderen Flächen der Ebene)
    pub fill: Option<usize>,
}

/// so nah am Umriss (mm) gilt ein Punkt weder als innen noch als außen: Nachbarn dürfen sich berühren
const EDGE: f64 = 0.1;
/// offene Schnitte, deren Enden so nah beieinander liegen (mm), bilden einen Umriss
const JOIN: f64 = 0.1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Rel {
    /// berührt höchstens den Rand
    Apart,
    /// liegt ganz darin
    In,
    /// liegt zum Teil darin oder verdeckt den Umriss
    Over,
    /// läuft genau auf dem Umriss
    Same,
}

type Frame = [f64; 4];

fn frame(pts: &[P]) -> Frame {
    pts.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [mn(b[0], p[0]), mn(b[1], p[1]), mx(b[2], p[0]), mx(b[3], p[1])])
}
fn near(a: &Frame, b: &Frame, d: f64) -> bool {
    a[0] <= b[2] + d && b[0] <= a[2] + d && a[1] <= b[3] + d && b[1] <= a[3] + d
}
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
    let l2 = ex * ex + ey * ey;
    let t = if l2 > 0.0 { mx(0.0, mn(1.0, ((p[0] - a[0]) * ex + (p[1] - a[1]) * ey) / l2)) } else { 0.0 };
    hypot2(p[0] - a[0] - ex * t, p[1] - a[1] - ey * t)
}
fn segs(pts: &[P], closed: bool) -> impl Iterator<Item = (P, P)> + '_ {
    let n = pts.len();
    (0..if closed { n } else { n.saturating_sub(1) }).map(move |i| (pts[i], pts[(i + 1) % n]))
}
fn off_edge(p: P, poly: &[P]) -> bool {
    segs(poly, true).all(|(a, b)| seg_dist(p, a, b) > EDGE)
}

/// Punkte entlang der Bahn: alle Ecken (bei sehr vielen eine Auswahl) und dazwischen höchstens `step` mm
fn samples(pts: &[P], closed: bool, step: f64, max: usize) -> Vec<P> {
    let skip = (pts.len() / max).max(1);
    let few: Vec<P> = pts.iter().step_by(skip).copied().collect();
    let mut out = Vec::with_capacity(few.len() * 2);
    let len: f64 = segs(&few, closed).map(|(a, b)| hypot2(b[0] - a[0], b[1] - a[1])).sum();
    let step = mx(step, len / max as f64).max(1e-3);
    for (a, b) in segs(&few, closed) {
        let n = (hypot2(b[0] - a[0], b[1] - a[1]) / step).ceil().clamp(1.0, max as f64) as usize;
        out.extend((0..n).map(|k| [a[0] + (b[0] - a[0]) * k as f64 / n as f64, a[1] + (b[1] - a[1]) * k as f64 / n as f64]));
    }
    if !closed {
        out.extend(few.last());
    }
    out
}

struct Geo<'a> {
    l: &'a [Line],
    b: Vec<Frame>,
}

impl Geo<'_> {
    /// Lage der Bahn `s` zum geschlossenen Umriss `o`
    fn rel(&self, o: usize, s: usize) -> Rel {
        let (bo, bs) = (&self.b[o], &self.b[s]);
        if !near(bo, bs, 0.0) {
            return Rel::Apart;
        }
        let (po, ls) = (&self.l[o].pts, &self.l[s]);
        let small = mn(bo[2] - bo[0], bo[3] - bo[1]);
        let q = samples(&ls.pts, ls.closed, mx(small / 4.0, 0.2), if ls.cut { 200 } else { 48 });
        let (inn, out): (Vec<P>, Vec<P>) = q.into_iter().partition(|p| point_in_poly(p[0], p[1], po));
        if out.is_empty() {
            return Rel::In;
        }
        let deep_in = inn.iter().any(|p| off_edge(*p, po));
        let deep_out = out.iter().any(|p| off_edge(*p, po));
        match (deep_in, deep_out) {
            (true, true) => return Rel::Over,
            (true, false) => return Rel::In,
            (false, false) => return if (0..4).all(|i| (bo[i] - bs[i]).abs() <= EDGE) || !ls.closed { Rel::Same } else { Rel::In },
            _ => {}
        }
        // der Umriss liegt in der Fläche (Bild über dem ganzen Teil)
        let small = mn(bs[2] - bs[0], bs[3] - bs[1]);
        if ls.closed && samples(po, true, mx(small / 4.0, 0.2), 200).iter().any(|p| point_in_poly(p[0], p[1], &ls.pts) && off_edge(*p, &ls.pts)) {
            return Rel::Over;
        }
        Rel::Apart
    }

    /// Berühren oder kreuzen sich zwei offene Bahnen?
    fn touch(&self, a: usize, b: usize) -> bool {
        let pick = |i: usize, f: &Frame| -> Vec<(P, P)> { segs(&self.l[i].pts, false).filter(|(p, q)| near(&frame(&[*p, *q]), f, JOIN)).collect() };
        let (sa, sb) = (pick(a, &self.b[b]), pick(b, &self.b[a]));
        let side = |a: P, b: P, p: P| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        sa.iter().any(|&(p, q)| {
            sb.iter().any(|&(r, s)| {
                let cross = side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0;
                cross || seg_dist(r, p, q) <= JOIN || seg_dist(s, p, q) <= JOIN || seg_dist(p, r, s) <= JOIN || seg_dist(q, r, s) <= JOIN
            })
        })
    }

    /// alle Paare aus `ids`, deren Rahmen sich berühren
    fn pairs(&self, ids: impl Iterator<Item = usize>, mut f: impl FnMut(usize, usize)) {
        let mut ids: Vec<usize> = ids.collect();
        ids.sort_by(|&a, &b| self.b[a][0].total_cmp(&self.b[b][0]).then(a.cmp(&b)));
        let mut open: Vec<usize> = vec![];
        for &i in &ids {
            open.retain(|&o| self.b[o][2] + JOIN >= self.b[i][0]);
            for &o in &open {
                if near(&self.b[o], &self.b[i], JOIN) {
                    f(o, i);
                }
            }
            open.push(i);
        }
    }
}

/// Mengen, die zusammenwachsen
struct Sets(Vec<usize>);
impl Sets {
    fn of(&mut self, i: usize) -> usize {
        let mut r = i;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut k = i;
        while self.0[k] != r {
            k = std::mem::replace(&mut self.0[k], r);
        }
        r
    }
    /// true = waren noch getrennt
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.of(a), self.of(b));
        self.0[mx(a as f64, b as f64) as usize] = a.min(b);
        a != b
    }
}

/// Teile in ihrer Reihenfolge, je Teil die Nummern seiner Formen. `first`: das erste Stück ist kein Teil, sondern was vor
/// allen Teilen kommt
#[derive(Debug, PartialEq, Default)]
pub struct Parts {
    pub list: Vec<Vec<usize>>,
    pub first: bool,
}

/// None = nichts aufzuteilen (höchstens ein Teil). `short`: kurze Wege statt der Reihenfolge der Zeichnung
pub fn parts(lines: &[Line], short: bool) -> Option<Parts> {
    let some = find(lines, true, short);
    let grouped = || {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        lines.iter().filter_map(|l| l.group.as_deref()).any(|g| {
            let n = seen.entry(g).or_default();
            *n += 1;
            *n > 1
        })
    };
    some.or_else(|| grouped().then(|| find(lines, false, short)).flatten())
}

fn find(lines: &[Line], groups: bool, short: bool) -> Option<Parts> {
    let n = lines.len();
    let geo = Geo { l: lines, b: lines.iter().map(|l| frame(&l.pts)).collect() };
    let mut sets = Sets((0..n).collect());
    // ---- Gruppen (und mehrere Bahnen einer Form) ----
    let (mut by_group, mut by_shape): (HashMap<&str, usize>, HashMap<usize, usize>) = Default::default();
    for (i, l) in lines.iter().enumerate() {
        sets.join(*by_shape.entry(l.shape).or_insert(i), i);
        if let Some(g) = l.group.as_deref().filter(|_| groups) {
            sets.join(*by_group.entry(g).or_insert(i), i);
        }
    }
    let in_group = |i: usize| groups && lines[i].group.is_some();
    let ring = |i: usize| lines[i].closed && lines[i].pts.len() > 2;
    let outline = |i: usize| lines[i].cut && ring(i);

    // ---- Flächen einer Füll-Ebene, die übereinander liegen ----
    let mut fills: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..n).filter(|&i| ring(i)) {
        if let Some(f) = lines[i].fill {
            fills.entry(f).or_default().push(i);
        }
    }
    for ids in fills.into_values() {
        geo.pairs(ids.into_iter(), |a, b| {
            if sets.of(a) != sets.of(b) && geo.rel(a, b) != Rel::Apart {
                sets.join(a, b);
            }
        });
    }

    // ---- Schnitte: was sich kreuzt, bleibt zusammen; was in einem Umriss liegt, wird gemerkt ----
    let mut inside: HashSet<(usize, usize)> = HashSet::new();
    geo.pairs((0..n).filter(|&i| lines[i].cut), |a, b| {
        for (o, s) in [(a, b), (b, a)] {
            if !ring(o) {
                continue;
            }
            match geo.rel(o, s) {
                Rel::In => drop(inside.insert((s, o))),
                // „o liegt in s“ kommt in der anderen Richtung als In
                Rel::Over if ring(s) && geo.rel(s, o) == Rel::In => {}
                Rel::Over | Rel::Same => drop(sets.join(o, s)),
                Rel::Apart => {}
            }
        }
        if !ring(a) && !ring(b) && sets.of(a) != sets.of(b) && geo.touch(a, b) {
            sets.join(a, b);
        }
    });

    // ---- eine Gruppe ist ein ganzes Teil, wenn in ihrem Umriss noch etwas von ihr liegt ----
    let outlines: Vec<usize> = (0..n).filter(|&i| outline(i)).collect();
    let mut whole: HashSet<&str> = HashSet::new();
    if groups {
        let mut of_group: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            if let Some(g) = l.group.as_deref() {
                of_group.entry(g).or_default().push(i);
            }
        }
        for &o in &outlines {
            let Some(g) = lines[o].group.as_deref().filter(|g| !whole.contains(g)) else { continue };
            if of_group[g].iter().any(|&s| s != o && if lines[s].cut { inside.contains(&(s, o)) } else { geo.rel(o, s) == Rel::In }) {
                whole.insert(g);
            }
        }
    }

    // ---- Was in einem anderen Umriss liegt, gehört dazu, außer es ist selbst ein ganzes Teil: Schnitte (true) und Gravuren
    // ---- von Gruppen, die auch schneiden (true = ganz darin) ----
    let mut nested: Vec<(usize, usize, bool)> = inside.iter().map(|&(s, o)| (s, o, true)).collect();
    let cutting: HashSet<usize> = (0..n).filter(|&i| lines[i].cut).map(|i| sets.of(i)).collect();
    for e in (0..n).filter(|&i| !lines[i].cut) {
        if cutting.contains(&sets.of(e)) {
            nested.extend(outlines.iter().filter(|&&o| sets.of(o) != sets.of(e)).filter_map(|&o| match geo.rel(o, e) {
                Rel::Apart => None,
                r => Some((e, o, r == Rel::In)),
            }));
        }
    }
    nested.sort_unstable();
    loop {
        let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in (0..n).filter(|&i| lines[i].cut) {
            members.entry(sets.of(i)).or_default().push(i);
        }
        let mut known: HashMap<(usize, usize), bool> = HashMap::new();
        let mut changed = false;
        for &(s, o, within) in &nested {
            let (u, v) = (sets.of(s), sets.of(o));
            // seit dem Zählen gewachsen: nächste Runde
            if u == v || !members.contains_key(&u) {
                continue;
            }
            let apart = *known.entry((u, o)).or_insert_with(|| {
                let m = &members[&u];
                m.iter().all(|&i| inside.contains(&(i, o))) && m.iter().any(|&i| lines[i].group.as_deref().is_some_and(|g| whole.contains(g)))
            });
            if !(apart && within) {
                changed |= sets.join(u, v);
            }
        }
        if !changed {
            break;
        }
    }
    // v umschließt u
    let around: HashSet<(usize, usize)> = nested.iter().map(|&(s, o, _)| (sets.of(s), sets.of(o))).filter(|(u, v)| u != v).collect();

    // ---- Gravuren: zu dem einen Teil, auf dem sie liegen ----
    let has_cut: HashSet<usize> = (0..n).filter(|&i| lines[i].cut).map(|i| sets.of(i)).collect();
    // Teile aus einzelnen Strichen: ihr Rahmen steht für den Umriss
    let mut loose: BTreeMap<usize, Frame> = BTreeMap::new();
    for i in (0..n).filter(|&i| lines[i].cut) {
        let f = loose.entry(sets.of(i)).or_insert([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY]);
        *f = [mn(f[0], geo.b[i][0]), mn(f[1], geo.b[i][1]), mx(f[2], geo.b[i][2]), mx(f[3], geo.b[i][3])];
    }
    for &o in &outlines {
        loose.remove(&sets.of(o));
    }
    let mut marks: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        let u = sets.of(i);
        if !has_cut.contains(&u) {
            marks.entry(u).or_default().push(i);
        }
    }
    let mut first: Vec<usize> = vec![];
    let mut home: Vec<(usize, usize)> = vec![];
    for (u, m) in &marks {
        // Teil -> (so viele Formen liegen ganz darin, eine ragt hinaus)
        let mut on: BTreeMap<usize, (HashSet<usize>, bool)> = BTreeMap::new();
        for &e in m {
            for &o in &outlines {
                match geo.rel(o, e) {
                    Rel::Apart => {}
                    Rel::In => drop(on.entry(sets.of(o)).or_default().0.insert(e)),
                    Rel::Over | Rel::Same => on.entry(sets.of(o)).or_default().1 = true,
                }
            }
            for (v, f) in &loose {
                if near(f, &geo.b[e], -EDGE) {
                    on.entry(*v).or_default().0.insert(e);
                }
            }
        }
        // ganz in einem inneren Teil: das äußere zählt nicht
        let within = |x: &(HashSet<usize>, bool)| !x.1 && x.0.len() == m.len();
        let inner: Vec<usize> = on.iter().filter(|(_, x)| within(x)).map(|(v, _)| *v).collect();
        let on: Vec<usize> = on.into_keys().filter(|v| !inner.iter().any(|w| around.contains(&(*w, *v)))).collect();
        match on[..] {
            [v] => home.push((*u, v)),
            // eine eigene Gruppe neben allen Teilen ist selbst ein Teil
            [] if m.iter().any(|&i| in_group(i)) => {}
            _ => first.extend(m),
        }
    }
    for (u, v) in home {
        sets.join(u, v);
    }

    // ---- Teile in Reihenfolge der Zeichnung ----
    let gone: HashSet<usize> = first.iter().copied().collect();
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in (0..n).filter(|i| !gone.contains(i)) {
        found.entry(sets.of(i)).or_default().push(i);
    }
    if found.len() < 2 {
        return None;
    }
    let mut units: Vec<Vec<usize>> = found.into_values().collect();
    units.sort_by_key(|u| u.iter().map(|&i| lines[i].shape).min());
    let items: Vec<Item> = units
        .iter()
        .map(|u| {
            let size = |i: usize| (geo.b[i][2] - geo.b[i][0]) * (geo.b[i][3] - geo.b[i][1]);
            let big = |l: &mut dyn Iterator<Item = usize>| l.max_by(|&a, &b| size(a).total_cmp(&size(b)).then(b.cmp(&a)));
            let i = big(&mut u.iter().copied().filter(|&i| outline(i))).or_else(|| big(&mut u.iter().copied())).unwrap_or(u[0]);
            let pts = lines[i].pts.clone();
            Item { entry: pts[0], exit: pts[0], pts, closed: outline(i), free_start: true, reversible: false }
        })
        .collect();
    // kurze Wege oder die Reihenfolge der Zeichnung; Inneres immer vor dem Teil darum herum
    let wish: Vec<usize> = if short { cutorder::optimize(&items, [0.0, 0.0], cutorder::DEFAULT_TIME_MS).into_iter().map(|s| s.index).collect() } else { (0..units.len()).collect() };
    let unit_of: HashMap<usize, usize> = units.iter().enumerate().map(|(k, u)| (sets.of(u[0]), k)).collect();
    let mut before: Vec<Vec<usize>> = vec![vec![]; units.len()];
    for (u, v) in &around {
        if let (Some(&u), Some(&v)) = (unit_of.get(u), unit_of.get(v)) {
            before[v].push(u);
        }
    }
    let rank: HashMap<usize, usize> = wish.iter().enumerate().map(|(r, &k)| (k, r)).collect();
    before.iter_mut().for_each(|b| b.sort_by_key(|k| rank.get(k)));
    let (mut order, mut seen) = (vec![], vec![false; units.len()]);
    // von hinten gelesener Stapel: ein Teil kommt erst heraus, wenn alles in ihm schon dran war
    let mut todo: Vec<(usize, bool)> = wish.iter().rev().map(|&k| (k, false)).collect();
    while let Some((k, ready)) = todo.pop() {
        if ready {
            order.push(k);
        } else if !std::mem::replace(&mut seen[k], true) {
            todo.push((k, true));
            todo.extend(before[k].iter().rev().map(|&b| (b, false)));
        }
    }
    if order.len() != units.len() {
        return None;
    }
    let shapes = |u: &[usize]| {
        let mut s: Vec<usize> = u.iter().map(|&i| lines[i].shape).collect();
        s.sort_unstable();
        s.dedup();
        s
    };
    let mut list: Vec<Vec<usize>> = vec![];
    if !first.is_empty() {
        list.push(shapes(&first));
    }
    list.extend(order.iter().map(|&k| shapes(&units[k])));
    Some(Parts { list, first: !first.is_empty() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<P> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }
    fn cut(pts: Vec<P>) -> Line {
        Line { pts, closed: true, cut: true, ..Default::default() }
    }
    fn mark(pts: Vec<P>) -> Line {
        Line { pts, closed: true, fill: Some(0), ..Default::default() }
    }
    fn open(pts: Vec<P>) -> Line {
        Line { pts, cut: true, ..Default::default() }
    }
    fn g(mut l: Line, name: &str) -> Line {
        l.group = Some(name.into());
        l
    }
    /// Formen der Reihe nach nummeriert, Reihenfolge wie in der Zeichnung
    fn run(l: Vec<Line>) -> Option<Parts> {
        let l: Vec<Line> = l.into_iter().enumerate().map(|(shape, l)| Line { shape, ..l }).collect();
        parts(&l, false)
    }
    fn some(list: &[&[usize]], first: bool) -> Option<Parts> {
        Some(Parts { list: list.iter().map(|l| l.to_vec()).collect(), first })
    }

    #[test]
    fn what_lies_in_an_outline_belongs_to_it() {
        // Gravuren zuerst gezeichnet, dann die Umrisse, dazu ein Loch
        let l = vec![mark(rect(5.0, 5.0, 5.0, 5.0)), mark(rect(45.0, 5.0, 5.0, 5.0)), cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(40.0, 0.0, 30.0, 30.0)), cut(rect(20.0, 20.0, 4.0, 4.0))];
        assert_eq!(run(l), some(&[&[0, 2, 4], &[1, 3]], false));
    }

    #[test]
    fn one_part_or_nothing_to_cut_stays_as_it_is() {
        assert_eq!(run(vec![]), None);
        assert_eq!(run(vec![cut(rect(0.0, 0.0, 30.0, 30.0)), mark(rect(5.0, 5.0, 5.0, 5.0))]), None);
        assert_eq!(run(vec![mark(rect(0.0, 0.0, 5.0, 5.0)), mark(rect(50.0, 0.0, 5.0, 5.0))]), None);
    }

    #[test]
    fn a_group_is_one_part() {
        // zwei Platten in einer Gruppe, eine dritte für sich; Beschriftung neben dem Teil, aber in seiner Gruppe
        let l = vec![g(cut(rect(0.0, 0.0, 20.0, 20.0)), "a"), g(cut(rect(30.0, 0.0, 20.0, 20.0)), "a"), cut(rect(60.0, 0.0, 20.0, 20.0)), g(mark(rect(0.0, 25.0, 9.0, 3.0)), "a")];
        assert_eq!(run(l), some(&[&[0, 1, 3], &[2]], false));
        // alles eine Gruppe: nur die Umrisse zählen
        let l = vec![g(cut(rect(0.0, 0.0, 20.0, 20.0)), "a"), g(cut(rect(30.0, 0.0, 20.0, 20.0)), "a"), g(mark(rect(33.0, 3.0, 5.0, 5.0)), "a")];
        assert_eq!(run(l), some(&[&[0], &[1, 2]], false));
    }

    #[test]
    fn a_group_of_holes_belongs_to_the_part_around_it() {
        let l = vec![
            cut(rect(0.0, 0.0, 30.0, 30.0)),
            g(cut(rect(2.0, 2.0, 3.0, 3.0)), "h"),
            g(cut(rect(25.0, 25.0, 3.0, 3.0)), "h"),
            cut(rect(40.0, 0.0, 30.0, 30.0)),
            g(mark(rect(45.0, 5.0, 3.0, 3.0)), "text"),
            g(mark(rect(50.0, 5.0, 3.0, 3.0)), "text"),
        ];
        assert_eq!(run(l), some(&[&[0, 1, 2], &[3, 4, 5]], false));
    }

    #[test]
    fn a_whole_part_inside_another_one_comes_before_it() {
        // Ring mit großem Loch, darin ein eigenes Teil mit Gravur
        let l = vec![g(cut(rect(0.0, 0.0, 60.0, 60.0)), "ring"), g(cut(rect(10.0, 10.0, 40.0, 40.0)), "ring"), g(cut(rect(20.0, 20.0, 15.0, 15.0)), "in"), g(mark(rect(22.0, 22.0, 5.0, 5.0)), "in"), mark(rect(24.0, 28.0, 2.0, 2.0)), mark(rect(2.0, 2.0, 5.0, 5.0))];
        assert_eq!(run(l), some(&[&[2, 3, 4], &[0, 1, 5]], false));
    }

    #[test]
    fn engraving_across_parts_or_beside_them_comes_first() {
        let two = || vec![cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(32.0, 0.0, 30.0, 30.0))];
        // über beide Teile
        let mut l = two();
        l.push(mark(rect(10.0, 10.0, 40.0, 5.0)));
        assert_eq!(run(l), some(&[&[2], &[0], &[1]], true));
        // ein Bild, das beide ganz verdeckt
        let mut l = two();
        l.push(Line { pts: rect(-5.0, -5.0, 80.0, 40.0), closed: true, ..Default::default() });
        assert_eq!(run(l), some(&[&[2], &[0], &[1]], true));
        // daneben
        let mut l = two();
        l.push(mark(rect(80.0, 10.0, 5.0, 5.0)));
        assert_eq!(run(l), some(&[&[2], &[0], &[1]], true));
        // ragt über den Rand, berührt aber nur dieses eine Teil
        let mut l = two();
        l.push(mark(rect(-5.0, 10.0, 10.0, 5.0)));
        assert_eq!(run(l), some(&[&[0, 2], &[1]], false));
        // Texte beider Teile in einer Gruppe
        let mut l = two();
        l.extend([g(mark(rect(5.0, 5.0, 5.0, 5.0)), "t"), g(mark(rect(40.0, 5.0, 5.0, 5.0)), "t")]);
        assert_eq!(run(l), some(&[&[2, 3], &[0], &[1]], true));
    }

    #[test]
    fn engraving_across_a_part_and_the_one_inside_it_comes_first() {
        let l = vec![g(cut(rect(0.0, 0.0, 60.0, 60.0)), "ring"), g(cut(rect(10.0, 10.0, 40.0, 40.0)), "ring"), g(cut(rect(20.0, 20.0, 15.0, 15.0)), "in"), g(mark(rect(22.0, 22.0, 5.0, 5.0)), "in"), mark(rect(30.0, 28.0, 25.0, 2.0))];
        assert_eq!(run(l), some(&[&[4], &[2, 3], &[0, 1]], true));
    }

    #[test]
    fn neighbours_that_touch_are_two_parts_crossing_cuts_are_one() {
        let e = 0.01;
        assert_eq!(run(vec![cut(rect(0.0, 0.0, 30.0 + e, 30.0)), cut(rect(30.0, -10.0, 30.0, 50.0))]), some(&[&[0], &[1]], false));
        // Kreuz aus zwei schmalen Streifen: keine Ecke liegt im anderen
        assert_eq!(run(vec![cut(rect(0.0, 20.0, 60.0, 4.0)), cut(rect(20.0, 0.0, 4.0, 60.0)), cut(rect(100.0, 0.0, 9.0, 9.0))]), some(&[&[0, 1], &[2]], false));
        // derselbe Umriss liegt zweimal da
        assert_eq!(run(vec![cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(40.0, 0.0, 30.0, 30.0))]), some(&[&[0, 1], &[2]], false));
    }

    #[test]
    fn open_cuts() {
        // Schlitz im Teil, Schlitz über den Rand, und ein Teil aus vier einzelnen Strichen mit Gravur darin
        let l = vec![
            cut(rect(0.0, 0.0, 30.0, 30.0)),
            open(vec![[5.0, 5.0], [20.0, 5.0]]),
            open(vec![[15.0, 15.0], [35.0, 15.0]]),
            open(vec![[50.0, 0.0], [80.0, 0.0]]),
            open(vec![[80.0, 0.0], [80.0, 30.0]]),
            open(vec![[80.0, 30.0], [50.0, 30.0]]),
            open(vec![[50.0, 30.0], [50.0, 0.0]]),
            g(mark(rect(60.0, 10.0, 5.0, 5.0)), "t"),
        ];
        assert_eq!(run(l), some(&[&[0, 1, 2], &[3, 4, 5, 6, 7]], false));
    }

    /// Die Flächen einer Ebene heben sich gegenseitig auf (gerade/ungerade): getrennt würden sie anders gebrannt
    #[test]
    fn filled_shapes_that_knock_each_other_out_stay_together() {
        // großes Feld über beide Teile, in jedem Teil eine Aussparung darin
        let l = vec![cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(32.0, 0.0, 30.0, 30.0)), mark(rect(5.0, 5.0, 50.0, 10.0)), mark(rect(8.0, 8.0, 3.0, 3.0)), mark(rect(40.0, 8.0, 3.0, 3.0))];
        assert_eq!(run(l), some(&[&[2, 3, 4], &[0], &[1]], true));
        // auf verschiedenen Ebenen gehört jede Fläche zu ihrem Teil
        let l = vec![cut(rect(0.0, 0.0, 30.0, 30.0)), cut(rect(32.0, 0.0, 30.0, 30.0)), mark(rect(5.0, 5.0, 50.0, 10.0)), Line { fill: Some(1), ..mark(rect(8.0, 8.0, 3.0, 3.0)) }];
        assert_eq!(run(l), some(&[&[2], &[0, 3], &[1]], true));
    }

    #[test]
    fn groups_that_are_only_engraved_are_parts_of_their_own() {
        let l = vec![g(mark(rect(0.0, 0.0, 5.0, 5.0)), "a"), g(mark(rect(50.0, 0.0, 5.0, 5.0)), "b"), g(mark(rect(0.0, 8.0, 5.0, 5.0)), "a")];
        assert_eq!(run(l), some(&[&[0, 2], &[1]], false));
    }

    #[test]
    fn an_engraving_of_one_group_on_another_part_keeps_both_together() {
        // die Beschriftung von b liegt auf a: Wäre a zuerst fertig, läge sie auf einem losen Teil
        let l = vec![g(cut(rect(0.0, 0.0, 30.0, 30.0)), "a"), g(cut(rect(40.0, 0.0, 30.0, 30.0)), "b"), g(mark(rect(5.0, 5.0, 5.0, 5.0)), "b"), cut(rect(80.0, 0.0, 9.0, 9.0))];
        assert_eq!(run(l), some(&[&[0, 1, 2], &[3]], false));
    }

    #[test]
    fn a_whole_part_in_the_smaller_plate_of_a_group_comes_first() {
        let l = vec![g(cut(rect(0.0, 0.0, 90.0, 90.0)), "a"), g(cut(rect(100.0, 0.0, 40.0, 40.0)), "a"), g(cut(rect(110.0, 10.0, 20.0, 20.0)), "b"), g(cut(rect(115.0, 15.0, 3.0, 3.0)), "b")];
        assert_eq!(run(l), some(&[&[2, 3], &[0, 1]], false));
    }

    /// Zufällige Zeichnungen: Nichts geht verloren, und nichts liegt auf oder in einem Umriss, der schon geschnitten ist
    #[test]
    fn nothing_is_burnt_on_a_part_that_is_already_loose() {
        let mut seed = 12345u32;
        let mut r = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % n
        };
        let mut split = 0;
        for case in 0..4000 {
            let l: Vec<Line> = (0..3 + r(9) as usize)
                .map(|shape| {
                    let (x, y) = (r(20) as f64 * 5.0, r(12) as f64 * 5.0);
                    let (w, h) = ([3.0, 8.0, 15.0, 40.0][r(4) as usize], [3.0, 8.0, 15.0, 40.0][r(4) as usize]);
                    let mut l = match r(5) {
                        0 | 1 => cut(rect(x, y, w, h)),
                        2 => mark(rect(x + 1.0, y + 1.0, w, h)),
                        3 => Line { closed: true, pts: vec![[x, y], [x + w, y], [x + w / 2.0, y + h]], ..Default::default() },
                        _ => open(vec![[x, y], [x + w, y + h]]),
                    };
                    l.group = [None, None, Some("a"), Some("b"), Some("c")][r(5) as usize].map(String::from);
                    Line { shape, ..l }
                })
                .collect();
            for short in [false, true] {
                let Some(p) = parts(&l, short) else { continue };
                split += 1;
                let mut rank = vec![usize::MAX; l.len()];
                for (k, u) in p.list.iter().enumerate() {
                    for &i in u {
                        assert_eq!(std::mem::replace(&mut rank[i], k), usize::MAX, "{case}: twice");
                    }
                }
                assert!(rank.iter().all(|k| *k != usize::MAX) && p.list.len() > 1 + p.first as usize, "{case}");
                assert!(!p.first || p.list[0].iter().all(|&i| !l[i].cut), "{case}");
                let geo = Geo { l: &l, b: l.iter().map(|l| frame(&l.pts)).collect() };
                for o in (0..l.len()).filter(|&o| l[o].cut && l[o].closed) {
                    for s in (0..l.len()).filter(|&s| s != o) {
                        let on = match geo.rel(o, s) {
                            Rel::Apart => false,
                            Rel::Over if l[s].cut && l[s].closed => geo.rel(s, o) != Rel::In,
                            _ => true,
                        };
                        assert!(!on || rank[s] <= rank[o], "{case} {short}: {s} after {o}\n{l:?}\n{p:?}");
                    }
                }
            }
        }
        assert!(split > 3000, "{split}");
    }

    /// Jede Form kommt genau einmal vor, Inneres vor dem Äußeren – auch mit kurzen Wegen
    #[test]
    fn short_ways_lose_nothing() {
        let mut l = vec![];
        for k in 0..60 {
            let (x, y) = ((k * 37 % 60 % 10) as f64 * 25.0, (k * 37 % 60 / 10) as f64 * 25.0);
            l.push(mark(rect(x + 3.0, y + 3.0, 5.0, 5.0)));
            l.push(cut(rect(x, y, 20.0, 20.0)));
        }
        let l: Vec<Line> = l.into_iter().enumerate().map(|(shape, l)| Line { shape, ..l }).collect();
        let p = parts(&l, true).unwrap();
        assert!(!p.first && p.list.len() == 60 && p.list.iter().all(|u| u.len() == 2 && u[0] + 1 == u[1]));
        let mut all: Vec<usize> = p.list.concat();
        all.sort_unstable();
        assert_eq!(all, (0..120).collect::<Vec<_>>());
        // kurze Wege: kaum mehr als der kürzeste (59 Schritte von 25 mm), in der Reihenfolge der Zeichnung wäre es weit mehr
        let at = |u: &Vec<usize>| l[u[1]].pts[0];
        let way = |p: &Parts| p.list.windows(2).map(|w| hypot2(at(&w[0])[0] - at(&w[1])[0], at(&w[0])[1] - at(&w[1])[1])).sum::<f64>();
        let (kurz, wie_gezeichnet) = (way(&p), way(&parts(&l, false).unwrap()));
        assert!(kurz < 59.0 * 25.0 * 1.15 && wie_gezeichnet > 3.0 * kurz, "{kurz} {wie_gezeichnet}");
    }
}
