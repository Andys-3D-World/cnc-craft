//! V-CARVE AUF DER MITTELLINIE (Issue #26): eine durchgehende Bahn in der Mitte der Form, deren Tiefe der Breite folgt
//!
//! Die Mittellinie ist die Menge aller Punkte, die von zwei Rändern gleich weit weg sind (mediale Achse). Dort berührt der
//! Kegel beide Ränder zugleich: Tiefe = (Abstand zum Rand − Spitzenradius) / tan(halber Spitzenwinkel). In breiten Stellen
//! taucht der Stichel ein, in Ecken und Strich-Enden steigt er bis zur Oberfläche – so werden sie ganz spitz.
//!
//! Ablauf: Konturen auf ein feines Ganzzahl-Raster legen und an Kreuzungen teilen (gerade/ungerade-Regel) → Voronoi-Diagramm
//! der Kanten (Paket boostvoronoi) → nur die Linien im Inneren → Äste, die nichts bringen, weglassen (die Ecken eines
//! Vielecks, das einen Bogen annähert) → wo die Tiefe begrenzt ist: Ring um den flachen Boden und Ringe darin
//! (aus demselben Diagramm) → alles zu wenigen langen Zügen verbinden.
//!
//! Geht etwas schief (kein Diagramm, Kanten fehlen), ist die Antwort None; der G-Code nimmt dann die Ringe aus vcarve.rs.
//! Im WebAssembly-Fenster der alten App gibt es das Paket nicht: dort immer None.
#![allow(dead_code)]

use crate::gcodesim::hypot2;
use crate::jsmath;
use crate::polyoffset::P;
use crate::vcarve::{Reach, VOptions, CLEAR_OVERLAP};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// [x, y, z] – in der Mittellinie selbst ist das dritte der Abstand zum Rand
pub type P3 = [f64; 3];

/// Schritte je mm im Ganzzahl-Raster
const GRID: f64 = 10_000.0;
/// so weit darf ein weggelassener Ast über das Übrige hinausstehen (mm): die Knicke angenäherter Bögen
const PRUNE: f64 = 0.015;
/// Genauigkeit der Punkte auf den Bahnen (mm)
const FINE: f64 = 0.003;
/// Boden: liegt die Mitte nur so wenig über der Grenze, genügt die Mittellinie ohne Ringe
const SLIVER: f64 = 0.05;
/// Boden: kleinere Bahnen (mm) lohnen sich nicht – der Grat darunter wäre nur so hoch wie ein Haar
const CRUMB: f64 = 0.06;

/// Ein Zug ohne Abheben
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub pts: Vec<P3>,
    /// je Punkt: der Weg dorthin ist neu (false = noch einmal durch die schon gefräste Rille)
    pub fresh: Vec<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Center {
    /// je Zustellung die Züge
    pub passes: Vec<Vec<Run>>,
    /// tiefste Stelle (negativ)
    pub deepest: f64,
    /// Teile der Form sind breiter als die Tiefe zulässt
    pub flat: bool,
}

// ---------------------------------------------------------------------------------------------------------------- Graph

#[derive(Clone, Debug)]
struct Edge {
    a: usize,
    b: usize,
    pts: Vec<P3>,
}

#[derive(Clone, Debug, Default)]
struct Graph {
    nodes: Vec<P3>,
    edges: Vec<Edge>,
    /// Knoten ohne Linie, an denen trotzdem eingetaucht wird (ein Kreis ist nur ein Punkt)
    dots: Vec<usize>,
}

impl Graph {
    fn around(&self) -> Vec<Vec<usize>> {
        let mut at = vec![Vec::new(); self.nodes.len()];
        for (i, e) in self.edges.iter().enumerate() {
            at[e.a].push(i);
            if e.b != e.a {
                at[e.b].push(i);
            }
        }
        at
    }
    /// Nummer des Teils, zu dem jeder Knoten gehört
    fn parts(&self) -> Vec<usize> {
        let mut up: Vec<usize> = (0..self.nodes.len()).collect();
        fn root(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        for e in &self.edges {
            let (a, b) = (root(&mut up, e.a), root(&mut up, e.b));
            up[a] = b;
        }
        (0..up.len()).map(|i| root(&mut up, i)).collect()
    }
}

fn dist3(a: P3, b: P3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
fn length(pts: &[P3]) -> f64 {
    pts.windows(2).map(|w| dist3(w[0], w[1])).sum()
}
fn mix(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

// ------------------------------------------------------------------------------------------- Kanten auf dem Ganzzahl-Raster

type I2 = [i64; 2];

fn side(a: I2, b: I2, c: I2) -> i128 {
    (b[0] - a[0]) as i128 * (c[1] - a[1]) as i128 - (b[1] - a[1]) as i128 * (c[0] - a[0]) as i128
}
fn between(a: I2, b: I2, c: I2) -> bool {
    c != a && c != b && c[0] >= a[0].min(b[0]) && c[0] <= a[0].max(b[0]) && c[1] >= a[1].min(b[1]) && c[1] <= a[1].max(b[1])
}

/// Konturen als Kanten, die sich nur noch an ihren Enden berühren. Doppelte Kanten heben sich paarweise auf (gerade/ungerade)
fn flat_segments(loops: &[Vec<P>]) -> Option<Vec<[I2; 2]>> {
    let snap = |p: &P| -> Option<I2> {
        let q = [(p[0] * GRID).round(), (p[1] * GRID).round()];
        (q[0].abs() < 1e9 && q[1].abs() < 1e9).then_some([q[0] as i64, q[1] as i64])
    };
    let mut segs: Vec<[I2; 2]> = Vec::new();
    for l in loops.iter().filter(|l| l.len() >= 3) {
        let q: Vec<I2> = l.iter().map(snap).collect::<Option<_>>()?;
        for i in 0..q.len() {
            segs.push([q[i], q[(i + 1) % q.len()]]);
        }
    }
    for _ in 0..12 {
        // Anfang immer der kleinere Punkt; gerade Anzahl derselben Kante = keine Kante
        for s in &mut segs {
            s.sort();
        }
        segs.retain(|s| s[0] != s[1]);
        segs.sort();
        let mut single: Vec<[I2; 2]> = Vec::with_capacity(segs.len());
        for s in segs {
            if single.last() == Some(&s) {
                single.pop();
            } else {
                single.push(s);
            }
        }
        segs = single;
        if segs.is_empty() {
            return Some(segs);
        }
        // Raster: etwa eine Kante je Feld
        let total: f64 = segs.iter().map(|s| ((s[1][0] - s[0][0]).abs() + (s[1][1] - s[0][1]).abs()) as f64).sum();
        let cell = ((total / segs.len() as f64) as i64).max(GRID as i64 / 5);
        let mut map: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
        for (k, s) in segs.iter().enumerate() {
            for x in s[0][0].div_euclid(cell)..=s[1][0].div_euclid(cell) {
                for y in s[0][1].min(s[1][1]).div_euclid(cell)..=s[0][1].max(s[1][1]).div_euclid(cell) {
                    map.entry((x, y)).or_default().push(k as u32);
                }
            }
        }
        let mut cuts: Vec<Vec<I2>> = vec![Vec::new(); segs.len()];
        let mut any = false;
        for list in map.values() {
            for (n, &i) in list.iter().enumerate() {
                for &j in &list[n + 1..] {
                    let (i, j) = (i as usize, j as usize);
                    let ([a, b], [c, d]) = (segs[i], segs[j]);
                    if b[0] < c[0] || d[0] < a[0] || a[1].max(b[1]) < c[1].min(d[1]) || c[1].max(d[1]) < a[1].min(b[1]) {
                        continue;
                    }
                    let (s1, s2, s3, s4) = (side(a, b, c), side(a, b, d), side(c, d, a), side(c, d, b));
                    let mut cut = |k: usize, p: I2| {
                        if p != segs[k][0] && p != segs[k][1] && !cuts[k].contains(&p) {
                            cuts[k].push(p);
                            any = true;
                        }
                    };
                    // ein Ende liegt auf der anderen Kante
                    for (s, p) in [(s1, c), (s2, d)] {
                        if s == 0 && between(a, b, p) {
                            cut(i, p);
                        }
                    }
                    for (s, p) in [(s3, a), (s4, b)] {
                        if s == 0 && between(c, d, p) {
                            cut(j, p);
                        }
                    }
                    if s1 != 0 && s2 != 0 && s3 != 0 && s4 != 0 && (s1 > 0) != (s2 > 0) && (s3 > 0) != (s4 > 0) {
                        let t = s3 as f64 / (s3 - s4) as f64;
                        let p = [a[0] + ((b[0] - a[0]) as f64 * t).round() as i64, a[1] + ((b[1] - a[1]) as f64 * t).round() as i64];
                        cut(i, p);
                        cut(j, p);
                    }
                }
            }
        }
        if !any {
            return Some(segs);
        }
        let mut next = Vec::with_capacity(segs.len() * 2);
        for (s, mut c) in segs.iter().zip(cuts) {
            let far = |p: &I2| (p[0] - s[0][0]).pow(2) + (p[1] - s[0][1]).pow(2);
            c.sort_by_key(far);
            let mut from = s[0];
            for p in c {
                next.push([from, p]);
                from = p;
            }
            next.push([from, s[1]]);
        }
        segs = next;
    }
    None
}

/// gerade/ungerade: liegt ein Punkt (Raster-Einheiten) in der Fläche? Kanten nach Zeilen sortiert, damit es auch bei
/// vielen Kanten schnell geht
struct Inside {
    y0: f64,
    h: f64,
    rows: Vec<Vec<[P; 2]>>,
}
impl Inside {
    fn new(segs: &[[I2; 2]]) -> Inside {
        let ys = segs.iter().flatten().map(|p| p[1]);
        let (y0, y1) = (ys.clone().min().unwrap_or(0) as f64, ys.max().unwrap_or(0) as f64);
        let n = segs.len().clamp(1, 4000);
        let h = ((y1 - y0) / n as f64).max(1.0);
        let mut rows = vec![Vec::new(); n + 2];
        for [a, b] in segs {
            let row = |y: i64| ((y as f64 - y0) / h) as usize;
            let e = [[a[0] as f64, a[1] as f64], [b[0] as f64, b[1] as f64]];
            rows[row(a[1].min(b[1]))..=row(a[1].max(b[1]))].iter_mut().for_each(|r| r.push(e));
        }
        Inside { y0, h, rows }
    }
    fn has(&self, p: P) -> bool {
        let row = (p[1] - self.y0) / self.h;
        if !(row >= 0.0) {
            return false;
        }
        let hit = |[a, b]: &&[P; 2]| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0];
        self.rows.get(row as usize).is_some_and(|r| r.iter().filter(hit).count() % 2 == 1)
    }
}

// ------------------------------------------------------------------------------------------------------------- Mittellinie

/// Mittellinie der Fläche mit dem Abstand zum Rand (mm); None = kein brauchbares Diagramm. Dazu
/// alle Zellen des Diagramms für die Ringe am Boden
#[cfg(target_arch = "wasm32")]
fn medial_axis(_loops: &[Vec<P>], _tan: f64) -> Option<(Graph, Cells)> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn medial_axis(loops: &[Vec<P>], tan: f64) -> Option<(Graph, Cells)> {
    use boostvoronoi::prelude::{Builder, CellIndex, SourceCategory};
    let segs = flat_segments(loops)?;
    if segs.is_empty() {
        return Some((Graph::default(), Cells::default()));
    }
    let int = |v: i64| v as i32;
    let input: Vec<[i32; 4]> = segs.iter().map(|[a, b]| [int(a[0]), int(a[1]), int(b[0]), int(b[1])]).collect();
    // das Paket soll Fehler melden; bricht es doch ab, bleiben die Ringe
    let d = std::panic::catch_unwind(|| Builder::<i32>::default().with_segments(input.iter()).ok()?.build().ok()).ok()??;

    let f = |q: I2| -> P { [q[0] as f64, q[1] as f64] };
    let site = |c: CellIndex| -> Option<(usize, Site)> {
        let (i, cat) = d.cell(c).ok()?.source_index_2();
        let i = i.usize();
        let [a, b] = *segs.get(i)?;
        Some((i, match cat {
            SourceCategory::SegmentStart => Site::Point(f(a)),
            SourceCategory::SegmentEnd => Site::Point(f(b)),
            _ => Site::Line(f(a), f(b)),
        }))
    };
    let dist = |s: &Site, p: P| match *s {
        Site::Point(q) => hypot2(p[0] - q[0], p[1] - q[1]),
        Site::Line(a, b) => ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs() / hypot2(b[0] - a[0], b[1] - a[1]),
    };
    let mut g = Graph { nodes: d.vertices().iter().map(|v| [v.x(), v.y(), 0.0]).collect(), ..Graph::default() };
    let tol = FINE * GRID;
    // Fehler im Abstand zählt als Fehler in der Tiefe (spitzer Stichel: mehr)
    let tol_r = tol * tan.clamp(0.1, 1.0);
    // je Linie: die beiden Zellen daneben, und ob sie zur Mittellinie gehört (sonst nur Grenze zwischen Kante und ihrem Ende)
    let mut sides: Vec<([usize; 2], bool)> = Vec::new();
    let mut cells = Cells { sites: vec![None; d.cells().len()], ..Cells::default() };
    let mut source = vec![None; d.cells().len()];
    for e in d.edges() {
        let twin = e.twin().ok()?;
        if e.id().usize() > twin.usize() {
            continue;
        }
        let (Some(v0), Some(v1)) = (e.vertex0(), d.edge_get_vertex1(e.id()).ok()?) else { continue };
        let (a, b) = (v0.usize(), v1.usize());
        let (c0, c1) = (e.cell().ok()?, d.edge(twin).ok()?.cell().ok()?);
        let ((i0, s0), (i1, s1)) = (site(c0)?, site(c1)?);
        let (pa, pb): (P, P) = ([g.nodes[a][0], g.nodes[a][1]], [g.nodes[b][0], g.nodes[b][1]]);
        if pa == pb {
            continue;
        }
        // Punkt auf der Linie zum Anteil t: Parabel zwischen Punkt und Kante, sonst gerade
        let bow = match (&s0, &s1) {
            (Site::Point(q), Site::Line(l, m)) | (Site::Line(l, m), Site::Point(q)) if e.is_curved() => {
                let len = hypot2(m[0] - l[0], m[1] - l[1]);
                let u = [(m[0] - l[0]) / len, (m[1] - l[1]) / len];
                let local = |p: P| [(p[0] - l[0]) * u[0] + (p[1] - l[1]) * u[1], (p[1] - l[1]) * u[0] - (p[0] - l[0]) * u[1]];
                let (lq, la, lb) = (local(*q), local(pa), local(pb));
                (lq[1].abs() > 1.0).then_some((*l, u, lq, la[0], lb[0]))
            }
            _ => None,
        };
        let at = |t: f64| -> P3 {
            let p = match &bow {
                Some((l, u, lq, x0, x1)) if t > 0.0 && t < 1.0 => {
                    let x = x0 + (x1 - x0) * t;
                    let y = ((x - lq[0]).powi(2) + lq[1] * lq[1]) / (2.0 * lq[1]);
                    [l[0] + u[0] * x - u[1] * y, l[1] + u[1] * x + u[0] * y]
                }
                _ => [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t],
            };
            [p[0], p[1], dist(&s0, p)]
        };
        // Probe: beide Ränder müssen gleich weit weg sein
        for p in [pa, pb] {
            if (dist(&s0, p) - dist(&s1, p)).abs() > 20.0 {
                return None;
            }
        }
        let mut pts = vec![at(0.0)];
        fn split(at: &dyn Fn(f64) -> P3, t0: f64, t1: f64, a: P3, b: P3, tol: f64, tol_r: f64, deep: u32, out: &mut Vec<P3>) {
            if deep < 12 {
                let tm = (t0 + t1) / 2.0;
                let (m, s) = (at(tm), mix(a, b, 0.5));
                if hypot2(m[0] - s[0], m[1] - s[1]) > tol || (m[2] - s[2]).abs() > tol_r {
                    split(at, t0, tm, a, m, tol, tol_r, deep + 1, out);
                    split(at, tm, t1, m, b, tol, tol_r, deep + 1, out);
                    return;
                }
            }
            out.push(b);
        }
        // in Vierteln beginnen: genau in der Mitte kann der Fehler 0 sein
        for k in 0..4 {
            let (t0, t1) = (k as f64 / 4.0, (k + 1) as f64 / 4.0);
            let (p, q) = (at(t0), at(t1));
            split(&at, t0, t1, p, q, tol, tol_r, 0, &mut pts);
        }
        g.edges.push(Edge { a, b, pts });
        sides.push(([c0.usize(), c1.usize()], e.is_primary()));
        for (c, i, s) in [(c0, i0, s0), (c1, i1, s1)] {
            cells.sites[c.usize()] = Some(s);
            source[c.usize()] = Some(i);
        }
    }
    // innen oder außen: an der breitesten Stelle jeder Linie nachsehen
    let area = Inside::new(&segs);
    let keep: Vec<bool> = g
        .edges
        .iter()
        .map(|e| {
            let m = e.pts.iter().fold(e.pts[0], |a, p| if p[2] > a[2] { *p } else { a });
            // steht die breiteste Stelle am Ende (Ecke → Mitte), zählt die Mitte der Linie: sie liegt sicher nicht am Rand
            let h = e.pts[e.pts.len() / 2];
            let q = if h[2] > m[2] * 0.2 { h } else { m };
            q[2] > 0.5 && area.has([q[0], q[1]])
        })
        .collect();
    // jede Kante hat auf einer Seite die Fläche, also auch Linien dort
    let mut used = vec![false; segs.len()];
    for ((c, _), _) in sides.iter().zip(&keep).filter(|x| *x.1) {
        for i in c.iter().filter_map(|&c| source[c]) {
            used[i] = true;
        }
    }
    let long = |s: &[I2; 2]| hypot2((s[1][0] - s[0][0]) as f64, (s[1][1] - s[0][1]) as f64) > 100.0;
    if segs.iter().zip(&used).any(|(s, u)| !u && long(s)) {
        return None;
    }
    let mm = |q: P| [q[0] / GRID, q[1] / GRID];
    for s in cells.sites.iter_mut().flatten() {
        *s = match *s {
            Site::Point(q) => Site::Point(mm(q)),
            Site::Line(a, b) => Site::Line(mm(a), mm(b)),
        };
    }
    for ((mut e, (side, primary)), _) in std::mem::take(&mut g.edges).into_iter().zip(sides).zip(keep).filter(|x| x.1) {
        for p in &mut e.pts {
            *p = [p[0] / GRID, p[1] / GRID, p[2] / GRID];
        }
        g.nodes[e.a] = e.pts[0];
        g.nodes[e.b] = e.pts[e.pts.len() - 1];
        cells.edges.push((e.pts.clone(), side));
        if primary {
            g.edges.push(e);
        }
    }
    Some((g, cells))
}

/// Erzeuger einer Zelle: eine Kante der Form oder ein Ende davon
#[derive(Clone, Copy, Debug)]
enum Site {
    Point(P),
    Line(P, P),
}

/// Das Diagramm im Inneren: Grenzen [x, y, Abstand zum Rand] mit den Nummern der beiden Zellen daneben
#[derive(Default)]
struct Cells {
    sites: Vec<Option<Site>>,
    edges: Vec<(Vec<P3>, [usize; 2])>,
}

impl Cells {
    /// Ringe im Abstand r vom Rand. In jeder Zelle ist der Ring eine Parallele zur Kante bzw. ein Bogen um die Ecke, von
    /// einer Grenze der Zelle zur nächsten. Leer = so weit drinnen ist nichts mehr; None = geht nicht auf
    fn rings(&self, r: f64) -> Option<Vec<Vec<P>>> {
        let mut at: Vec<P> = Vec::new();
        let mut per: Vec<Vec<(f64, usize)>> = vec![Vec::new(); self.sites.len()];
        for (pts, side) in &self.edges {
            for w in pts.windows(2).filter(|w| (w[0][2] > r) != (w[1][2] > r)) {
                let m = mix(w[0], w[1], (r - w[0][2]) / (w[1][2] - w[0][2]));
                for &c in side {
                    let key = match self.sites[c]? {
                        Site::Line(a, b) => (m[0] - a[0]) * (b[0] - a[0]) + (m[1] - a[1]) * (b[1] - a[1]),
                        Site::Point(q) => jsmath::atan2(m[1] - q[1], m[0] - q[0]),
                    };
                    per[c].push((key, at.len()));
                }
                at.push([m[0], m[1]]);
            }
        }
        // je Punkt die zwei Stücke, die dort enden: (anderer Punkt, Punkte dazwischen)
        let mut link: Vec<Vec<(usize, Vec<P>)>> = vec![Vec::new(); at.len()];
        for (c, mut l) in per.into_iter().enumerate().filter(|x| !x.1.is_empty()) {
            if l.len() % 2 != 0 {
                return None;
            }
            l.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
            let corner = match self.sites[c]? {
                Site::Point(q) => Some(q),
                Site::Line(..) => None,
            };
            let turn = 2.0 * std::f64::consts::PI;
            if corner.is_some() {
                // bei der größten Lücke anfangen: dort ist die Zelle zu Ende
                let gap = |i: usize| if i == 0 { l[0].0 + turn - l[l.len() - 1].0 } else { l[i].0 - l[i - 1].0 };
                let i = (0..l.len()).max_by(|&i, &j| gap(i).partial_cmp(&gap(j)).unwrap_or(Ordering::Equal))?;
                l.rotate_left(i);
            }
            for w in l.chunks(2) {
                let (i, j) = (w[0].1, w[1].1);
                let mut mid = Vec::new();
                if let Some(q) = corner {
                    let sweep = (w[1].0 - w[0].0).rem_euclid(turn);
                    let n = (sweep / (2.0 * jsmath::acos(1.0 - (FINE / r).min(1.0)))).ceil().max(1.0) as usize;
                    for k in 1..n {
                        let a = w[0].0 + sweep * k as f64 / n as f64;
                        mid.push([q[0] + r * jsmath::cos(a), q[1] + r * jsmath::sin(a)]);
                    }
                }
                link[j].push((i, mid.iter().rev().copied().collect()));
                link[i].push((j, mid));
            }
        }
        let mut out = Vec::new();
        for i in 0..at.len() {
            let (mut cur, mut ring) = (i, Vec::new());
            while let Some((next, mid)) = link[cur].pop() {
                ring.push(at[cur]);
                ring.extend(&mid);
                // dasselbe Stück vom anderen Ende her
                let k = link[next].iter().position(|l| l.0 == cur && l.1.len() == mid.len())?;
                link[next].swap_remove(k);
                cur = next;
            }
            if cur != i {
                return None;
            }
            ring.dedup();
            if ring.len() >= 3 {
                out.push(ring);
            }
        }
        Some(out)
    }
}

/// Abstand zum Rand der Form, gesucht nur in der Nähe (`reach`)
struct Near2 {
    cell: f64,
    map: HashMap<(i64, i64), Vec<(P, P)>>,
}
impl Near2 {
    fn new(loops: &[Vec<P>], reach: f64) -> Near2 {
        let cell = reach.max(0.5);
        let mut map: HashMap<(i64, i64), Vec<(P, P)>> = HashMap::new();
        let i = |v: f64| (v / cell).floor() as i64;
        for l in loops.iter().filter(|l| l.len() >= 3) {
            for k in 0..l.len() {
                let (a, b) = (l[k], l[(k + 1) % l.len()]);
                for x in i(a[0].min(b[0]))..=i(a[0].max(b[0])) {
                    for y in i(a[1].min(b[1]))..=i(a[1].max(b[1])) {
                        map.entry((x, y)).or_default().push((a, b));
                    }
                }
            }
        }
        Near2 { cell, map }
    }
    fn far(&self, p: P, d: f64) -> bool {
        let (x, y) = ((p[0] / self.cell).floor() as i64, (p[1] / self.cell).floor() as i64);
        (x - 1..=x + 1).all(|x| (y - 1..=y + 1).all(|y| self.map.get(&(x, y)).into_iter().flatten().all(|(a, b)| to_seg(p, *a, *b).0 >= d)))
    }
}
impl Near2 {
    /// Berührt die Strecke a–b den Rand?
    fn crosses(&self, a: P, b: P) -> bool {
        let i = |v: f64| (v / self.cell).floor() as i64;
        let turn = |p: P, q: P, r: P| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        (i(a[0].min(b[0]))..=i(a[0].max(b[0]))).any(|x| {
            (i(a[1].min(b[1]))..=i(a[1].max(b[1]))).any(|y| {
                self.map.get(&(x, y)).into_iter().flatten().any(|&(c, d)| {
                    turn(a, b, c) * turn(a, b, d) <= 1e-9 && turn(c, d, a) * turn(c, d, b) <= 1e-9
                        && a[0].min(b[0]) <= c[0].max(d[0]) && c[0].min(d[0]) <= a[0].max(b[0]) && a[1].min(b[1]) <= c[1].max(d[1]) && c[1].min(d[1]) <= a[1].max(b[1])
                })
            })
        })
    }
}
/// Abstand zur Strecke und die Stelle darauf (0..1)
fn to_seg(p: P, a: P, b: P) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (hypot2(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy), t)
}

/// Äste weglassen, deren Kreise kaum über den Kreis am Abzweig hinausstehen, und Linien ohne Abzweig zusammenfassen
fn tidy(g: Graph, tan: f64) -> Graph {
    let at = g.around();
    let mut gone = vec![false; g.edges.len()];
    let mut deg: Vec<usize> = at.iter().enumerate().map(|(n, l)| l.iter().map(|&e| 1 + (g.edges[e].a == n && g.edges[e].b == n) as usize).sum()).collect();
    // Kreise, die an diesem Knoten schon weggelassen sind
    let mut tips: HashMap<usize, Vec<P3>> = HashMap::new();
    let other = |e: usize, n: usize| if g.edges[e].a == n { g.edges[e].b } else { g.edges[e].a };
    let covered = |t: &P3, b: &P3| hypot2(t[0] - b[0], t[1] - b[1]) + t[2] - b[2] <= PRUNE;
    let mut dots = Vec::new();
    let mut todo: Vec<usize> = (0..deg.len()).rev().filter(|&n| deg[n] == 1).collect();
    // Weg von einem Ende bis zum nächsten Abzweig oder Ende
    let chain = |n: usize, gone: &[bool], deg: &[usize]| -> (Vec<usize>, Vec<usize>) {
        let (mut nodes, mut edges) = (vec![n], Vec::new());
        let mut cur = n;
        while let Some(&e) = at[cur].iter().find(|&&e| !gone[e] && edges.last() != Some(&e)) {
            edges.push(e);
            cur = other(e, cur);
            nodes.push(cur);
            if deg[cur] != 2 {
                break;
            }
        }
        (nodes, edges)
    };
    while let Some(n) = todo.pop() {
        if deg[n] != 1 {
            continue;
        }
        let (nodes, edges) = chain(n, &gone, &deg);
        let mut base = *nodes.last().unwrap();
        let alone = deg[base] == 1;
        if alone {
            // nur noch eine Linie: schrumpft sie ganz auf einen Punkt?
            base = *nodes.iter().max_by(|a, b| g.nodes[**a][2].partial_cmp(&g.nodes[**b][2]).unwrap_or(Ordering::Equal)).unwrap();
        }
        let b = g.nodes[base];
        let mut mine: Vec<P3> = edges.iter().flat_map(|&e| g.edges[e].pts.iter().copied()).collect();
        for k in nodes.iter().filter(|k| **k != base) {
            mine.extend(tips.get(k).into_iter().flatten());
        }
        if !mine.iter().all(|t| covered(t, &b)) {
            continue;
        }
        for &e in &edges {
            gone[e] = true;
            deg[g.edges[e].a] -= 1;
            deg[g.edges[e].b] -= 1;
        }
        mine.retain(|t| hypot2(t[0] - b[0], t[1] - b[1]) + t[2] - b[2] > 1e-6);
        tips.entry(base).or_default().extend(mine);
        match deg[base] {
            0 => dots.push(base),
            1 => todo.push(base),
            // der Weg geht jetzt hier durch: die Enden dahinter noch einmal ansehen
            2 => {
                for &e in at[base].iter().filter(|&&e| !gone[e]) {
                    let (mut cur, mut last, mut guard) = (other(e, base), e, 0);
                    while deg[cur] == 2 && cur != base && guard < g.edges.len() {
                        guard += 1;
                        let Some(&next) = at[cur].iter().find(|&&x| !gone[x] && x != last) else { break };
                        cur = other(next, cur);
                        last = next;
                    }
                    if deg[cur] == 1 {
                        todo.push(cur);
                    }
                }
            }
            _ => {}
        }
    }
    // zusammenfassen
    let mut out = Graph { nodes: g.nodes.clone(), edges: vec![], dots };
    let mut done = gone;
    let mut from: Vec<usize> = (0..deg.len()).filter(|&n| deg[n] != 2 && deg[n] > 0).collect();
    // zuletzt reine Ringe ohne Abzweig: irgendwo anfangen
    from.extend((0..deg.len()).filter(|&n| deg[n] == 2));
    for n in from {
        for &e0 in &at[n] {
            if done[e0] {
                continue;
            }
            let (mut cur, mut e, mut pts): (_, _, Vec<P3>) = (n, e0, vec![g.nodes[n]]);
            loop {
                done[e] = true;
                let ed = &g.edges[e];
                if ed.a == cur {
                    pts.extend(&ed.pts[1..]);
                } else {
                    pts.extend(ed.pts[..ed.pts.len() - 1].iter().rev());
                }
                cur = other(e, cur);
                if deg[cur] != 2 || cur == n {
                    break;
                }
                let Some(&next) = at[cur].iter().find(|&&x| !done[x]) else { break };
                e = next;
            }
            // Ende an einer fast geraden Stelle (Knick eines angenäherten Bogens, keine Ecke): der Rest des Astes bringt nichts
            for (end, flip) in [(n, false), (cur, true)] {
                if deg[end] != 1 || pts.len() < 3 {
                    continue;
                }
                if flip {
                    pts.reverse();
                }
                let s = hypot2(pts[1][0] - pts[0][0], pts[1][1] - pts[0][1]);
                if pts[0][2] < 1e-6 && s > 0.0 && pts[1][2] / s > 0.966 {
                    let cut = (1..pts.len()).take_while(|&k| pts[..k].iter().all(|t| covered(t, &pts[k]))).last();
                    if let Some(k) = cut.filter(|k| *k + 1 < pts.len()) {
                        pts.drain(..k);
                        out.nodes[end] = pts[0];
                    }
                }
                if flip {
                    pts.reverse();
                }
            }
            out.edges.push(Edge { a: n, b: cur, pts: simplify(&pts, tan) });
        }
    }
    out
}

/// Punkte weglassen, die auf FINE genau auf der Geraden liegen (x, y und Tiefe)
fn simplify(pts: &[P3], tan: f64) -> Vec<P3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let q = |p: P3| [p[0], p[1], p[2] / tan];
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut todo = vec![(0, pts.len() - 1)];
    while let Some((i, j)) = todo.pop() {
        if j <= i + 1 {
            continue;
        }
        let (a, b) = (q(pts[i]), q(pts[j]));
        let l2 = dist3(a, b).powi(2);
        let (mut far, mut k) = (FINE, 0);
        for (m, p) in pts.iter().enumerate().take(j).skip(i + 1) {
            let p = q(*p);
            let t = if l2 > 0.0 { ((0..3).map(|c| (p[c] - a[c]) * (b[c] - a[c])).sum::<f64>() / l2).clamp(0.0, 1.0) } else { 0.0 };
            let d = dist3(p, mix(a, b, t));
            if d > far {
                (far, k) = (d, m);
            }
        }
        if k > 0 {
            keep[k] = true;
            todo.push((i, k));
            todo.push((k, j));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Linien an der Höhe `at` (drittes Feld) teilen: Stücke darüber und darunter; die neuen Knoten liegen genau auf `at`.
/// Antwort: der Graph und je Kante, ob sie über `at` liegt
fn split_at(g: &Graph, at: f64) -> (Graph, Vec<bool>) {
    let mut out = Graph { nodes: g.nodes.clone(), edges: vec![], dots: g.dots.clone() };
    let mut above = Vec::new();
    for e in &g.edges {
        let mut from = e.a;
        let mut cur = vec![e.pts[0]];
        let up = |p: &P3| p[2] > at + 1e-9;
        let down = |p: &P3| p[2] < at - 1e-9;
        let flush = |out: &mut Graph, above: &mut Vec<bool>, a: usize, b: usize, pts: Vec<P3>| {
            above.push(pts.iter().any(up));
            out.edges.push(Edge { a, b, pts });
        };
        for (i, w) in e.pts.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            if up(&p) && down(&q) || down(&p) && up(&q) {
                let mut m = mix(p, q, (at - p[2]) / (q[2] - p[2]));
                m[2] = at;
                out.nodes.push(m);
                let n = out.nodes.len() - 1;
                cur.push(m);
                flush(&mut out, &mut above, from, n, std::mem::replace(&mut cur, vec![m]));
                from = n;
            }
            cur.push(q);
            // genau auf der Höhe und dahinter auf die andere Seite: dort teilen
            if i + 2 < e.pts.len() && !up(&q) && !down(&q) && cur.iter().any(|x| up(x) || down(x)) {
                out.nodes.push(q);
                let n = out.nodes.len() - 1;
                flush(&mut out, &mut above, from, n, std::mem::replace(&mut cur, vec![q]));
                from = n;
            }
        }
        flush(&mut out, &mut above, from, e.b, cur);
    }
    (out, above)
}

// ------------------------------------------------------------------------------------------------------------ flacher Boden

/// Ring als Kanten in den Graph: an den Stellen geteilt, an denen Mittellinien aus den Ecken ankommen
fn add_ring(g: &mut Graph, ring: &[P], r: f64, ends: &[usize]) {
    let n = ring.len();
    let mut on: Vec<(usize, f64, usize)> = Vec::new();
    for &e in ends {
        let p = [g.nodes[e][0], g.nodes[e][1]];
        let (mut best, mut at) = (0.05, None);
        for i in 0..n {
            let (d, t) = to_seg(p, ring[i], ring[(i + 1) % n]);
            if d < best {
                (best, at) = (d, Some((i, t)));
            }
        }
        if let Some((i, t)) = at {
            on.push((i, t, e));
        }
    }
    on.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal)));
    let p3 = |p: P| [p[0], p[1], r];
    let start = g.nodes.len();
    g.nodes.push(p3(ring[0]));
    let (mut from, mut cur) = (start, vec![p3(ring[0])]);
    let mut k = 0;
    for i in 0..n {
        while k < on.len() && on[k].0 == i {
            let node = on[k].2;
            cur.push(g.nodes[node]);
            g.edges.push(Edge { a: from, b: node, pts: std::mem::replace(&mut cur, vec![g.nodes[node]]) });
            from = node;
            k += 1;
        }
        cur.push(p3(ring[(i + 1) % n]));
    }
    g.edges.push(Edge { a: from, b: start, pts: cur });
}

/// Mitte des Bodens: wo der nächste Ring (Abstand `next`) keinen Platz mehr hat, aber noch mehr als ein halber Ring-
/// Abstand übrig ist (Abstand > `half`), bliebe ein Grat stehen – dort die Mittellinie als offene Bahn.
/// Antwort: was weiter drinnen liegt
fn middles(g: Graph, half: f64, next: f64, add: &mut dyn FnMut(Piece)) -> Graph {
    let (g, above) = split_at(&g, next);
    let (mut inner, mut band) = (Graph { nodes: g.nodes.clone(), ..Graph::default() }, Graph { nodes: g.nodes.clone(), ..Graph::default() });
    for (e, up) in g.edges.into_iter().zip(&above) {
        if *up { &mut inner } else { &mut band }.edges.push(e);
    }
    let (mut band, above) = split_at(&band, half);
    let mut up = above.into_iter();
    band.edges.retain(|_| up.next().unwrap());
    // Stücke, die weiter drinnen weitergehen, hat der nächste Ring
    let part = band.parts();
    let goes_on: std::collections::HashSet<usize> = inner.edges.iter().flat_map(|e| [part[e.a], part[e.b]]).collect();
    for e in band.edges.iter().filter(|e| !goes_on.contains(&part[e.a])) {
        add(Piece { pts: e.pts.iter().map(|p| [p[0], p[1]]).collect(), closed: false });
    }
    for n in g.dots {
        let p = g.nodes[n];
        if p[2] > next {
            inner.dots.push(n);
        } else if p[2] > half {
            add(Piece { pts: vec![[p[0], p[1]]], closed: false });
        }
    }
    inner
}

// ------------------------------------------------------------------------------------------------------------------ Züge

#[derive(PartialEq)]
struct Near(f64, usize);
impl Eq for Near {}
impl Ord for Near {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.partial_cmp(&self.0).unwrap_or(Ordering::Equal).then(o.1.cmp(&self.1))
    }
}
impl PartialOrd for Near {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Alle Linien des Graphen mit möglichst wenig Abheben: kurze Äste hin und zurück, der längste zuletzt. `back` = so weit
/// (mm) lohnt sich der Rückweg durch die eigene Rille statt abzuheben
fn walk(g: &Graph, pos: &mut P, back: f64) -> Vec<Run> {
    let at = g.around();
    let part = g.parts();
    let len: Vec<f64> = g.edges.iter().map(|e| length(&e.pts)).collect();
    let mut done = vec![false; g.edges.len()];
    let mut left: Vec<usize> = at.iter().map(|l| l.len()).collect();
    let mut has_end: HashMap<usize, bool> = HashMap::new();
    for n in 0..at.len() {
        if !at[n].is_empty() {
            *has_end.entry(part[n]).or_insert(false) |= at[n].len() == 1 && g.edges[at[n][0]].a != g.edges[at[n][0]].b;
        }
    }
    let mut begun: HashMap<usize, bool> = HashMap::new();
    let mut runs = Vec::new();
    let mut dots = g.dots.clone();
    let other = |e: usize, n: usize| if g.edges[e].a == n { g.edges[e].b } else { g.edges[e].a };
    // Was hängt an diesem Ast? (Länge, führt von selbst hierher zurück)
    let branch = |n: usize, e: usize, done: &[bool]| -> (f64, bool) {
        let mut seen = vec![e];
        let mut todo = vec![other(e, n)];
        let mut sum = len[e];
        while let Some(v) = todo.pop() {
            if v == n {
                return (0.0, true);
            }
            if seen.len() > 300 {
                return (f64::INFINITY, false);
            }
            for &x in &at[v] {
                if !done[x] && !seen.contains(&x) {
                    seen.push(x);
                    sum += len[x];
                    todo.push(other(x, v));
                }
            }
        }
        (sum, false)
    };
    loop {
        // nächster Anfang: am liebsten ein Ende der Linien (dort ist die Bahn an der Oberfläche)
        let mut best: Option<(f64, usize, bool)> = None;
        for n in 0..at.len() {
            if left[n] == 0 || (!begun.contains_key(&part[n]) && has_end[&part[n]] && at[n].len() != 1) {
                continue;
            }
            let d = hypot2(g.nodes[n][0] - pos[0], g.nodes[n][1] - pos[1]);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, n, false));
            }
        }
        for (i, &n) in dots.iter().enumerate() {
            let d = hypot2(g.nodes[n][0] - pos[0], g.nodes[n][1] - pos[1]);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, i, true));
            }
        }
        let Some((_, n, dot)) = best else { break };
        if dot {
            let p = g.nodes[dots.swap_remove(n)];
            *pos = [p[0], p[1]];
            runs.push(Run { pts: vec![p], fresh: vec![true] });
            continue;
        }
        begun.insert(part[n], true);
        let mut run = Run { pts: vec![g.nodes[n]], fresh: vec![true] };
        let mut cur = n;
        let go = |run: &mut Run, e: usize, from: usize, fresh: bool| {
            let ed = &g.edges[e];
            let mut add = |p: &P3| {
                if run.pts.last() != Some(p) {
                    run.pts.push(*p);
                    run.fresh.push(fresh);
                }
            };
            if ed.a == from {
                ed.pts[1..].iter().for_each(&mut add);
            } else {
                ed.pts[..ed.pts.len() - 1].iter().rev().for_each(&mut add);
            }
        };
        loop {
            let open: Vec<usize> = at[cur].iter().copied().filter(|&e| !done[e]).collect();
            if !open.is_empty() {
                let e = if open.len() == 1 {
                    open[0]
                } else {
                    let b: Vec<(f64, bool)> = open.iter().map(|&e| branch(cur, e, &done)).collect();
                    let spurs = b.iter().filter(|x| !x.1).count();
                    // Äste, kürzeste zuerst; der letzte erst nach den Runden, die von selbst zurückkommen
                    let pick = (0..open.len()).filter(|&i| b[i].1 == (spurs < 2 && b.iter().any(|x| x.1)));
                    open[pick.min_by(|&i, &j| b[i].0.partial_cmp(&b[j].0).unwrap_or(Ordering::Equal)).unwrap_or(0)]
                };
                done[e] = true;
                left[g.edges[e].a] -= 1;
                if g.edges[e].b != g.edges[e].a {
                    left[g.edges[e].b] -= 1;
                }
                go(&mut run, e, cur, true);
                cur = other(e, cur);
                continue;
            }
            // Sackgasse: durch die eigene Rille zurück zum nächsten Abzweig, an dem noch etwas fehlt
            let mut cost: HashMap<usize, (f64, Option<usize>)> = HashMap::from([(cur, (0.0, None))]);
            let mut heap = BinaryHeap::from([Near(0.0, cur)]);
            let mut goal = None;
            while let Some(Near(c, v)) = heap.pop() {
                if c > cost[&v].0 {
                    continue;
                }
                if left[v] > 0 {
                    goal = Some(v);
                    break;
                }
                for &e in at[v].iter().filter(|&&e| done[e]) {
                    let (w, c2) = (other(e, v), c + len[e]);
                    if c2 <= back && cost.get(&w).is_none_or(|x| c2 < x.0) {
                        cost.insert(w, (c2, Some(e)));
                        heap.push(Near(c2, w));
                    }
                }
            }
            let Some(goal) = goal else { break };
            let mut way = Vec::new();
            let mut v = goal;
            while let Some(e) = cost[&v].1 {
                way.push(e);
                v = other(e, v);
            }
            for e in way.into_iter().rev() {
                go(&mut run, e, cur, false);
                cur = other(e, cur);
            }
        }
        let p = run.pts[run.pts.len() - 1];
        *pos = [p[0], p[1]];
        runs.push(run);
    }
    runs
}

/// Bahn am flachen Boden (geschlossen: der erste Punkt steht am Ende nicht noch einmal)
struct Piece {
    pts: Vec<P>,
    closed: bool,
}

/// Winzige Bahnen am Boden (kleiner als CRUMB) werden ein Punkt, und der fällt weg, wenn dort schon eine Bahn vorbeigeht
fn no_crumbs(floor: Vec<(usize, Piece)>) -> Vec<(usize, Piece)> {
    let size = |q: &Piece| {
        let (mut lo, mut hi) = (q.pts[0], q.pts[0]);
        for p in &q.pts {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (hypot2(hi[0] - lo[0], hi[1] - lo[1]), [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0])
    };
    let (crumbs, mut out): (Vec<_>, Vec<_>) = floor.into_iter().filter(|q| !q.1.pts.is_empty()).partition(|q| size(&q.1).0 < CRUMB);
    for (level, q) in crumbs {
        let c = size(&q).1;
        let passes_by = |o: &Piece| {
            let n = o.pts.len();
            (0..if o.closed || n < 2 { n } else { n - 1 }).any(|i| to_seg(c, o.pts[i], o.pts[(i + 1) % n]).0 < CRUMB)
        };
        if !out.iter().any(|(_, o)| passes_by(o)) {
            out.push((level, Piece { pts: vec![c], closed: false }));
        }
    }
    // stabil: außen vor innen
    out.sort_by_key(|q| q.0);
    out
}

/// Ringe des Bodens, außen nach innen, der nächste immer zuerst
fn floor_runs(rings: &[(usize, Piece)], z: f64, runs: &mut Vec<Run>, pos: &mut P) {
    let near = |q: &Piece, p: P| -> (f64, usize) {
        let ends = [0, q.pts.len() - 1];
        let mut all = 0..q.pts.len();
        let mut two = ends.into_iter();
        let list: &mut dyn Iterator<Item = usize> = if q.closed { &mut all } else { &mut two };
        list.map(|i| (hypot2(q.pts[i][0] - p[0], q.pts[i][1] - p[1]), i)).fold((f64::INFINITY, 0), |a, b| if b.0 < a.0 { b } else { a })
    };
    // Ring weiter außen, der zu diesem gehört: erst danach ist er dran
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); rings.len()];
    let mut ready: Vec<usize> = Vec::new();
    for (i, (level, q)) in rings.iter().enumerate() {
        let outer = rings[..i].iter().enumerate().filter(|(_, o)| o.0 + 1 == *level);
        match outer.map(|(k, o)| (near(&Piece { pts: o.1.pts.clone(), closed: true }, q.pts[0]).0, k)).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal)) {
            Some((_, k)) => kids[k].push(i),
            None => ready.push(i),
        }
    }
    while !ready.is_empty() {
        let (k, at) = (0..ready.len()).map(|k| (k, near(&rings[ready[k]].1, *pos))).min_by(|a, b| a.1 .0.partial_cmp(&b.1 .0).unwrap_or(Ordering::Equal)).unwrap();
        let i = ready.swap_remove(k);
        ready.extend(&kids[i]);
        let q = &rings[i].1;
        let mut pts: Vec<P3> = q.pts.iter().map(|p| [p[0], p[1], z]).collect();
        if q.closed {
            pts.rotate_left(at.1);
            pts.push(pts[0]);
        } else if at.1 > 0 {
            pts.reverse();
        }
        let e = pts[pts.len() - 1];
        *pos = [e[0], e[1]];
        runs.push(Run { fresh: vec![true; pts.len()], pts });
    }
}

/// Züge verbinden, deren Weg dazwischen ganz in der Form liegt, und zwar breit genug für die Tiefe dort
fn join(runs: Vec<Run>, reach: f64, near: &Near2, tip_r: f64, tan: f64) -> Vec<Run> {
    let free = |p: P3| near.far([p[0], p[1]], tip_r - p[2] * tan - 0.004);
    let mut out: Vec<Run> = Vec::new();
    for r in runs {
        let b = r.pts[0];
        if let Some(l) = out.last_mut() {
            let a = l.pts[l.pts.len() - 1];
            let d = dist3(a, b);
            let n = (d / 0.2).ceil().max(4.0) as usize;
            if d <= reach && !near.crosses([a[0], a[1]], [b[0], b[1]]) && (1..n).all(|k| free(mix(a, b, k as f64 / n as f64))) {
                l.pts.extend(r.pts);
                l.fresh.extend(r.fresh);
                continue;
            }
        }
        out.push(r);
    }
    out
}

// --------------------------------------------------------------------------------------------------------------- Ergebnis

/// Bahnen auf der Mittellinie. `passes(tiefste Stelle)` nennt die Zustellungen (negativ, von oben nach unten), `from` ist der
/// Ort des Fräsers davor, `back(z)` die Strecke, die in der Tiefe z einmal Abheben wert ist (mm).
/// None = keine Mittellinie (dann die Ringe)
/// Mittellinie der Fläche für den Befehl „Mittellinie“ (centreline.rs): Knoten [x, y, Abstand zum Rand], Linien
/// (von, bis, Punkte) und einzelne Punkte (Kreise); nur die winzigen Äste angenäherter Bögen sind schon weg
pub fn medial_lines(loops: &[Vec<P>]) -> Option<(Vec<P3>, Vec<(usize, usize, Vec<P3>)>, Vec<usize>)> {
    let (g, _) = medial_axis(loops, 1.0)?;
    let g = tidy(g, 1.0);
    Some((g.nodes, g.edges.into_iter().map(|e| (e.a, e.b, e.pts)).collect(), g.dots))
}

pub fn center_paths(loops: &[Vec<P>], o: &VOptions, from: P, passes: &dyn Fn(f64) -> Vec<f64>, back: &dyn Fn(f64) -> f64) -> Option<Center> {
    let half = (o.angle.clamp(10.0, 170.0) / 2.0) * std::f64::consts::PI / 180.0;
    let tan = jsmath::tan(half);
    let tip_r = o.tip_dia.max(0.0) / 2.0;
    let cone_h = ((o.tool_dia.max(o.tip_dia + 0.1) / 2.0 - tip_r) / tan).max(0.1);
    let max_d = o.max_depth.min(cone_h);
    if !(max_d > 0.0) || o.outside {
        return None;
    }
    let (g, cells) = medial_axis(loops, tan)?;
    let g = tidy(g, tan);
    // ab diesem Abstand zum Rand ist die Tiefe begrenzt: flacher Boden
    let r_flat = tip_r + max_d * tan;
    let (mut g, above) = split_at(&g, r_flat);
    let part = {
        let up = Graph { nodes: g.nodes.clone(), edges: g.edges.iter().zip(&above).filter(|x| *x.1).map(|x| x.0.clone()).collect(), dots: vec![] };
        up.parts()
    };
    let mut top: HashMap<usize, f64> = HashMap::new();
    for (e, _) in g.edges.iter().zip(&above).filter(|x| *x.1) {
        let t = top.entry(part[e.a]).or_insert(0.0);
        *t = e.pts.iter().fold(*t, |a, p| a.max(p[2]));
    }
    let wide = |e: &Edge| top[&part[e.a]] > r_flat + SLIVER;
    let mut flat = false;
    let mut ends: Vec<usize> = Vec::new();
    let mut kept = Vec::new();
    let mut middle = Graph { nodes: g.nodes.clone(), ..Graph::default() };
    for (e, up) in g.edges.iter().zip(&above) {
        if *up && wide(e) {
            flat = true;
            middle.edges.push(e.clone());
            ends.extend([e.a, e.b].into_iter().filter(|&n| (g.nodes[n][2] - r_flat).abs() < 1e-9));
        } else {
            kept.push(e.clone());
        }
    }
    ends.sort_unstable();
    ends.dedup();
    g.edges = kept;
    let dots = std::mem::take(&mut g.dots);
    for n in dots {
        if g.nodes[n][2] > r_flat + SLIVER {
            flat = true;
            middle.dots.push(n);
        } else {
            g.dots.push(n);
        }
    }
    // der Boden: ein Ring genau am Fuß der Wände (daran hängen die Ecken), weitere Ringe nach innen
    let mut floor: Vec<(usize, Piece)> = Vec::new();
    if flat {
        for ring in cells.rings(r_flat)? {
            add_ring(&mut g, &ring, r_flat, &ends);
        }
        let gap = o.step.max(0.4 * tan);
        for k in 1..4000 {
            let r = r_flat + gap * k as f64;
            // Boden schon ausgeräumt (Schaftfräser vorher): nur der Streifen am Fuß der Wände
            if o.flat_limit.is_some_and(|l| r > r_flat + l.max(0.0) + 1e-9) {
                break;
            }
            let list = cells.rings(r)?;
            let last = list.is_empty();
            floor.extend(list.into_iter().map(|q| {
                let mut pts: Vec<P> = simplify(&q.iter().chain(&q[..1]).map(|p| [p[0], p[1], 0.0]).collect::<Vec<_>>(), 1.0).iter().map(|p| [p[0], p[1]]).collect();
                pts.pop();
                (k, Piece { pts, closed: true })
            }));
            middle = middles(middle, r - gap / 2.0, r, &mut |q| floor.push((k, q)));
            if last {
                break;
            }
        }
        // Boden schon mit dem Schaftfräser ausgeräumt (Issue #32): nur wo er nicht hinkam – die Ecken
        if let Some(l) = o.flat_limit {
            let zone: Vec<(Vec<P>, bool)> = cells.rings(r_flat + (l - CLEAR_OVERLAP).max(0.0))?.into_iter().map(|q| (q, true)).collect();
            let reach = Reach::new(&zone, (l - 2.0 * CLEAR_OVERLAP).max(0.0));
            floor = floor.into_iter().flat_map(|(k, q)| reach.rest(&q.pts, q.closed).into_iter().map(move |(pts, closed)| (k, Piece { pts, closed }))).collect();
        }
        floor = no_crumbs(floor);
    }
    // Abstand zum Rand -> Tiefe (über der Oberfläche positiv: dort ist der Strich schmaler als die Spitze)
    let z_of = |p: &mut P3| p[2] = ((tip_r - p[2]) / tan).max(-max_d);
    g.nodes.iter_mut().for_each(z_of);
    for e in &mut g.edges {
        e.pts.iter_mut().for_each(z_of);
    }
    let deepest = g.edges.iter().flat_map(|e| &e.pts).map(|p| p[2]).chain(g.dots.iter().map(|&n| g.nodes[n][2])).fold(0.0, f64::min);
    let mut out = Center { passes: vec![], deepest, flat };
    if deepest > -1e-4 {
        return Some(out);
    }
    let near = Near2::new(loops, if flat { r_flat } else { 10.0 });
    let mut pos = from;
    let mut prev = 0.0;
    for lz in passes(deepest) {
        // was schon frei ist, fällt weg; unter der Grenze dieser Zustellung wird erst später gefräst
        let (mut s, up) = split_at(&g, prev);
        let mut k = up.iter().zip(&s.edges).map(|(u, e)| !*u && e.pts.iter().any(|p| p[2] < prev - 1e-6)).collect::<Vec<_>>().into_iter();
        s.edges.retain(|_| k.next().unwrap());
        s.dots.retain(|&n| g.nodes[n][2] < prev - 1e-6);
        let nodes = &mut s.nodes;
        nodes.iter_mut().for_each(|p| p[2] = p[2].max(lz));
        for e in &mut s.edges {
            e.pts = clamp(&e.pts, lz);
        }
        let mut runs = walk(&s, &mut pos, back(lz));
        if flat && prev > -max_d + 1e-6 {
            if lz > -max_d + 1e-6 {
                // Zwischen-Zustellung über dem Boden (Issue #32): ein Ring je `Zustellung · tan` Abstand reicht, der Grat
                // dazwischen (höchstens eine halbe Zustellung) fällt mit der nächsten; Nummern neu, damit innen auf außen folgt
                let m = (((tip_r * 2.0 + (prev - lz) * tan) / o.step.max(0.4 * tan)).floor() as usize).max(1);
                let few: Vec<(usize, Piece)> = floor.iter().filter(|(k, _)| k % m == 0).map(|(k, q)| (k / m, Piece { pts: q.pts.clone(), closed: q.closed })).collect();
                floor_runs(&few, lz, &mut runs, &mut pos);
            } else {
                floor_runs(&floor, lz.max(-max_d), &mut runs, &mut pos);
            }
        }
        out.passes.push(join(runs, back(lz), &near, tip_r, tan));
        prev = lz;
    }
    Some(out)
}

/// SCHLICHTGANG NACH DEN RINGEN (Issue #32): Die Ringe aus vcarve.rs liegen `step` auseinander, jeder auf seiner Tiefe. In
/// der Mitte eines Strichs endet jeder tiefere Ring etwas früher. Bei spitzem Stichel trifft sich der Kegel von beiden
/// Seiten genau auf der richtigen Tiefe, bei flacher Spitze aber bleibt dort, wo die Ringe enden, eine Stufe von bis zu
/// `step / tan` stehen – runde Rippen alle paar Zehntel bis Millimeter. Dieser Gang fährt einmal die Mittellinie mit der
/// richtigen Tiefe ab (nur wo der Strich schmaler als der flache Boden ist; den Boden räumen die Ringe flach) und nimmt
/// die Stufen mit. Er schneidet höchstens diesen Rest, daher ohne Zustellungen. None = keine Mittellinie
pub fn center_finish(loops: &[Vec<P>], o: &VOptions, from: P, back: &dyn Fn(f64) -> f64) -> Option<Vec<Run>> {
    let half = (o.angle.clamp(10.0, 170.0) / 2.0) * std::f64::consts::PI / 180.0;
    let tan = jsmath::tan(half);
    let tip_r = o.tip_dia.max(0.0) / 2.0;
    let cone_h = ((o.tool_dia.max(o.tip_dia + 0.1) / 2.0 - tip_r) / tan).max(0.1);
    let max_d = o.max_depth.min(cone_h);
    if !(max_d > 0.0) || o.outside {
        return None;
    }
    let (g, _) = medial_axis(loops, tan)?;
    let g = tidy(g, tan);
    // nur die Mitte der Striche, die schmaler als der flache Boden sind
    let r_flat = tip_r + max_d * tan;
    let (mut g, above) = split_at(&g, r_flat);
    let mut up = above.into_iter();
    g.edges.retain(|_| !up.next().unwrap_or(true));
    let low: Vec<usize> = g.dots.iter().copied().filter(|&n| g.nodes[n][2] <= r_flat + 1e-9).collect();
    g.dots = low;
    // Abstand zum Rand -> Tiefe; was über der Oberfläche liegt (Strich schmaler als die Spitze), fällt weg
    let z_of = |p: &mut P3| p[2] = ((tip_r - p[2]) / tan).max(-max_d);
    g.nodes.iter_mut().for_each(z_of);
    for e in &mut g.edges {
        e.pts.iter_mut().for_each(z_of);
    }
    let (mut s, up) = split_at(&g, 0.0);
    let mut k = up.iter().zip(&s.edges).map(|(u, e)| !*u && e.pts.iter().any(|p| p[2] < -1e-6)).collect::<Vec<_>>().into_iter();
    s.edges.retain(|_| k.next().unwrap());
    s.dots.retain(|&n| g.nodes[n][2] < -1e-6);
    let deepest = s.edges.iter().flat_map(|e| &e.pts).map(|p| p[2]).chain(s.dots.iter().map(|&n| s.nodes[n][2])).fold(0.0, f64::min);
    if deepest > -1e-4 {
        return Some(vec![]);
    }
    let near = Near2::new(loops, r_flat);
    let mut pos = from;
    let runs = walk(&s, &mut pos, back(deepest));
    Some(join(runs, back(deepest), &near, tip_r, tan))
}

/// nicht tiefer als z: wo die Linie darunter geht, läuft sie auf z weiter (ohne überflüssige Punkte)
fn clamp(pts: &[P3], z: f64) -> Vec<P3> {
    if pts.iter().all(|p| p[2] >= z) {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for w in pts.windows(2) {
        if (w[0][2] < z) != (w[1][2] < z) && w[0][2] != z && w[1][2] != z {
            out.push(mix(w[0], w[1], (z - w[0][2]) / (w[1][2] - w[0][2])));
        }
        out.push(w[1]);
    }
    for p in &mut out {
        p[2] = p[2].max(z);
    }
    simplify(&out, 1.0)
}

// ---------------------------------------------------------------------------------------------------------------- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn o(angle: f64, tip: f64, max_depth: f64) -> VOptions {
        VOptions { angle, tip_dia: tip, tool_dia: 30.0, max_depth, start: 0.0, step: 0.12, outside: false, outside_limit: None, flat_limit: None }
    }
    fn sq(a: f64, b: f64) -> Vec<P> {
        vec![[a, a], [b, a], [b, b], [a, b]]
    }
    fn slot(w: f64, h: f64) -> Vec<P> {
        vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
    }
    fn steps(deepest: f64, step: f64) -> Vec<f64> {
        let n = (-deepest / step - 1e-9).ceil().max(1.0) as usize;
        (1..=n).map(|i| (-(i as f64) * step).max(deepest)).collect()
    }
    fn line(loops: &[Vec<P>], o: &VOptions, step: f64) -> Center {
        center_paths(loops, o, [0.0, 0.0], &|d| steps(d, step), &|_| 20.0).expect("a centre line")
    }
    /// (innen?, Abstand zum Rand)
    fn info(loops: &[Vec<P>], p: P) -> (bool, f64) {
        let (mut ins, mut d) = (false, f64::INFINITY);
        for l in loops {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                    ins = !ins;
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                d = d.min(hypot2(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy));
            }
        }
        (ins, d)
    }
    /// viele Punkte auf allen Wegen
    fn dense(c: &Center) -> Vec<P3> {
        let mut out = vec![];
        for r in c.passes.iter().flatten() {
            assert_eq!(r.pts.len(), r.fresh.len());
            for w in r.pts.windows(2) {
                let n = (hypot2(w[1][0] - w[0][0], w[1][1] - w[0][1]) / 0.05).ceil().max(1.0) as usize;
                out.extend((0..=n).map(|i| mix(w[0], w[1], i as f64 / n as f64)));
            }
            out.extend(r.pts.last());
        }
        out
    }
    /// Der Kegel ragt nie über den Rand, und jede Stelle innen ist so tief, wie sie sein soll.
    /// Gibt den größten Rest zurück (mm über der Soll-Tiefe)
    fn check(loops: &[Vec<P>], o: &VOptions, c: &Center) -> f64 {
        let (tan, tip) = ((o.angle.to_radians() / 2.0).tan(), o.tip_dia / 2.0);
        let pts = dense(c);
        for p in &pts {
            let (ins, d) = info(loops, [p[0], p[1]]);
            let room = if ins { d } else { -d };
            assert!(p[2] <= 1e-9 && p[2] >= -o.max_depth - 1e-9);
            assert!(p[2] > -1e-6 || tip - p[2] * tan <= room + 0.008, "too wide at {p:?}: room {room}");
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in loops.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut rest = 0.0f64;
        for i in 1..60 {
            for j in 1..60 {
                let p = [lo[0] + (hi[0] - lo[0]) * i as f64 / 60.0, lo[1] + (hi[1] - lo[1]) * j as f64 / 60.0];
                let (ins, d) = info(loops, p);
                if ins {
                    let got = pts.iter().map(|q| q[2] + (hypot2(q[0] - p[0], q[1] - p[1]) - tip).max(0.0) / tan).fold(0.0, f64::min);
                    rest = rest.max(got + (d / tan).min(o.max_depth));
                }
            }
        }
        rest
    }
    fn touches(c: &Center, p: P) -> bool {
        c.passes.iter().flatten().flat_map(|r| &r.pts).any(|q| hypot2(q[0] - p[0], q[1] - p[1]) < 0.01 && q[2].abs() < 0.01)
    }

    /// Quadrat 10 × 10, 90°: ein Zug, in der Mitte 5 mm tief, in allen vier Ecken bis zur Oberfläche
    #[test]
    fn a_square_climbs_to_the_surface_in_all_corners() {
        let l = [sq(0.0, 10.0)];
        let o = o(90.0, 0.0, 50.0);
        let c = line(&l, &o, 50.0);
        assert!((c.deepest + 5.0).abs() < 1e-3 && !c.flat);
        assert_eq!((c.passes.len(), c.passes[0].len()), (1, 1));
        for p in &l[0] {
            assert!(touches(&c, *p), "corner {p:?}");
        }
        assert!(check(&l, &o, &c) < 0.02);
        // die vier Diagonalen, davon höchstens drei zweimal gefahren
        let len: f64 = c.passes[0][0].pts.windows(2).map(|w| hypot2(w[1][0] - w[0][0], w[1][1] - w[0][1])).sum();
        assert!(len < 8.0 * 50.0f64.sqrt() + 0.1, "{len}");
    }

    /// Buchstabe mit Insel (ein O und ein A): der innere Rand zählt wie der äußere, die Insel bleibt unberührt
    #[test]
    fn a_letter_with_an_island_keeps_the_island() {
        let ring = [sq(0.0, 30.0), sq(6.0, 24.0)];
        let a = [vec![[0.0, 0.0], [5.0, 0.0], [8.0, 8.0], [18.0, 8.0], [21.0, 0.0], [26.0, 0.0], [16.0, 30.0], [10.0, 30.0]], vec![[9.5, 12.0], [16.5, 12.0], [13.0, 24.0]]];
        for l in [&ring, &a] {
            for (angle, tip) in [(60.0, 0.0), (90.0, 0.2)] {
                let o = o(angle, tip, 50.0);
                let c = line(l, &o, 50.0);
                assert!(!c.flat && c.passes.len() == 1);
                assert!(check(l, &o, &c) < 0.03 + tip);
                for p in dense(&c) {
                    assert!(!info(&l[1..], [p[0], p[1]]).0, "on the island: {p:?}");
                }
            }
        }
        // außen am Ring: vier Ecken bis oben; innen am Ring sind es keine Ecken für den Stichel (er fährt außen herum)
        let c = line(&ring, &o(60.0, 0.0, 50.0), 50.0);
        assert!(ring[0].iter().all(|p| touches(&c, *p)));
        assert!(c.deepest < -5.0);
    }

    /// Breiter als die Tiefe zulässt: flacher Boden in genau dieser Tiefe, die Ecken steigen trotzdem bis oben
    #[test]
    fn a_wide_shape_gets_a_flat_floor_and_sharp_corners() {
        let l = [sq(0.0, 20.0)];
        for step in [5.0, 0.7] {
            let o = o(90.0, 0.0, 2.0);
            let c = line(&l, &o, step);
            assert!(c.flat && c.deepest == -2.0);
            assert_eq!(c.passes.len(), steps(-2.0, step).len());
            for p in &l[0] {
                assert!(touches(&c, *p), "corner {p:?}");
            }
            let rest = check(&l, &o, &c);
            assert!(rest < 0.25, "ridges on the floor {rest}");
        }
    }

    /// Schmaler Strich: nur so tief, wie er breit ist
    #[test]
    fn a_narrow_stroke_stays_shallow() {
        let l = [slot(30.0, 1.0)];
        let o = o(60.0, 0.0, 5.0);
        let c = line(&l, &o, 5.0);
        assert!((c.deepest + 0.5 / 30f64.to_radians().tan()).abs() < 1e-3 && !c.flat);
        assert_eq!(c.passes[0].len(), 1);
        assert!(check(&l, &o, &c) < 0.02);
    }

    /// Zustellung: kein Durchgang nimmt mehr als einen Schritt, der letzte geht bis zur Soll-Tiefe
    #[test]
    fn passes_go_down_step_by_step() {
        let l = [sq(0.0, 10.0)];
        let o = o(90.0, 0.0, 50.0);
        let c = line(&l, &o, 1.5);
        assert_eq!(c.passes.len(), 4);
        for (i, p) in c.passes.iter().enumerate() {
            let low = p.iter().flat_map(|r| &r.pts).map(|p| p[2]).fold(0.0, f64::min);
            assert!((low - (-1.5 * (i + 1) as f64).max(-5.0)).abs() < 1e-3, "pass {i}: {low}");
        }
        assert!(check(&l, &o, &c) < 0.02);
    }

    /// Spitze mit Durchmesser: sie ist überall abgezogen, und wo die Form schmaler ist als die Spitze, wird nicht gefräst
    #[test]
    fn the_tip_diameter_is_taken_off() {
        let l = [sq(0.0, 10.0)];
        let wide = o(60.0, 0.4, 50.0);
        let c = line(&l, &wide, 50.0);
        assert!((c.deepest + (5.0 - 0.2) / 30f64.to_radians().tan()).abs() < 1e-3);
        check(&l, &wide, &c);
        let thin = center_paths(&[slot(20.0, 0.3)], &wide, [0.0, 0.0], &|d| steps(d, 50.0), &|_| 8.0);
        assert!(thin.is_none_or(|c| c.passes.iter().all(|p| p.is_empty())));
    }

    /// Konturen, die sich kreuzen (gerade/ungerade): die Stelle doppelt innen bleibt stehen
    #[test]
    fn crossing_outlines_follow_the_even_odd_rule() {
        let l = [sq(0.0, 10.0), sq(6.0, 16.0)];
        let o = o(90.0, 0.0, 50.0);
        let c = line(&l, &o, 50.0);
        assert!(check(&l, &o, &c) < 0.03);
        assert!(dense(&c).iter().all(|p| p[2] > -1e-6 || !(p[0] > 6.01 && p[0] < 9.99 && p[1] > 6.01 && p[1] < 9.99)));
    }

    /// Stecker (außen) und leere Konturen: keine Mittellinie
    #[test]
    fn no_centre_line_for_the_plug() {
        let mut p = o(60.0, 0.0, 5.0);
        p.outside = true;
        assert!(center_paths(&[sq(0.0, 10.0)], &p, [0.0, 0.0], &|d| vec![d], &|_| 8.0).is_none());
        let none = center_paths(&[], &o(60.0, 0.0, 5.0), [0.0, 0.0], &|d| vec![d], &|_| 8.0);
        assert!(none.is_none_or(|c| c.passes.iter().all(|p| p.is_empty())));
    }
}
