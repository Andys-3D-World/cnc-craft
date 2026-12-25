//! 3D-MODELL ALS FALTNETZ (Bastelbogen) – Bauart „Faltnetz“ im Fenster „3D-Modell in Schichten“:
//!
//! 1. Das Modell wird auf höchstens so viele Dreiecke vereinfacht, wie gewünscht (Kanten zusammenlegen, wo der
//!    Fehler am kleinsten ist – Quadrik-Verfahren nach Garland/Heckbert, eigene Umsetzung).
//! 2. Die Dreiecke werden flach aufgefaltet: von einem großen Dreieck aus wird über gemeinsame Kanten weiter
//!    angelegt (erst flache Nachbarn, dann lange Kanten), solange sich nichts überlappt. Passt nichts mehr, beginnt
//!    ein neues Netz.
//! 3. Jede aufgeschnittene Kante bekommt eine Nummer auf beiden Seiten und an einer Seite eine Klebelasche.
//!    Gefaltete Kanten werden Anreiß-Linien (Falz).
//!
//! Für die 3D-Vorschau kommt jedes Dreieck mit seiner Lage im Modell zurück (wie bei den Steckmodellen).
//! Nur Rechnung, keine Oberfläche (die ist native/src/stllay.rs).

use crate::meshlayers::{arrange, label_spot, number_lines, Layers, Opts, Sheet};
use crate::meshweave::{Part3, Place, WOpts, Weave, V3};
use crate::polyclip::{self, Multi, Op};
use crate::stlslice::{View, Welded};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// höchstens so viele Flächen (mehr ergibt keinen sinnvollen Bastelbogen)
pub const MAX_FACES: usize = 2000;
/// fast flach: so wenig geknickte Kanten (Grad) bekommen keine Falzlinie
const FLAT_DEG: f64 = 1.0;

type P2 = [f64; 2];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-15 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 0.0]
    }
}

// ---------------------------------------------------------------- 1. vereinfachen

/// symmetrische 4×4-Matrix als 10 Zahlen
type Quad = [f64; 10];

fn plane_quad(n: V3, d: f64, w: f64) -> Quad {
    let (a, b, c) = (n[0], n[1], n[2]);
    [a * a * w, a * b * w, a * c * w, a * d * w, b * b * w, b * c * w, b * d * w, c * c * w, c * d * w, d * d * w]
}
fn add_q(a: &mut Quad, b: &Quad) {
    for i in 0..10 {
        a[i] += b[i];
    }
}
fn q_err(q: &Quad, p: V3) -> f64 {
    let (x, y, z) = (p[0], p[1], p[2]);
    q[0] * x * x + 2.0 * q[1] * x * y + 2.0 * q[2] * x * z + 2.0 * q[3] * x + q[4] * y * y + 2.0 * q[5] * y * z + 2.0 * q[6] * y + q[7] * z * z + 2.0 * q[8] * z + q[9]
}

#[derive(PartialEq)]
struct Cand {
    cost: f64,
    a: usize,
    b: usize,
    stamp: (u32, u32),
}
impl Eq for Cand {}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cand {
    // kleinster Fehler zuerst; bei Gleichstand nach den Punkten (immer gleiches Ergebnis)
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.total_cmp(&self.cost).then_with(|| (o.a, o.b).cmp(&(self.a, self.b)))
    }
}

/// Dreiecke auf höchstens `target` vereinfachen. Antwort: Punkte und Dreiecke (gleich umlaufend wie vorher)
pub fn simplify(pts: &[V3], tris: &[[usize; 3]], target: usize) -> (Vec<V3>, Vec<[usize; 3]>) {
    let mut p = pts.to_vec();
    let mut t: Vec<[usize; 3]> = tris.to_vec();
    if t.len() <= target {
        return (p, t);
    }
    let n = p.len();
    let mut alive_t = vec![true; t.len()];
    let mut alive_v = vec![true; n];
    let mut ver = vec![0u32; n];
    let mut vt: Vec<Vec<usize>> = vec![vec![]; n];
    let mut q: Vec<Quad> = vec![[0.0; 10]; n];
    for (i, f) in t.iter().enumerate() {
        let nr = cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]]));
        let area = len(nr) / 2.0;
        let nu = unit(nr);
        let pq = plane_quad(nu, -dot(nu, p[f[0]]), area.max(1e-9));
        for &v in f {
            vt[v].push(i);
            add_q(&mut q[v], &pq);
        }
    }
    // Ränder (offene Modelle) festhalten: eine senkrechte Ebene durch jede Randkante, stark gewichtet
    let mut ecount: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for (i, f) in t.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            let e = ecount.entry((a.min(b), a.max(b))).or_insert((0, i));
            e.0 += 1;
        }
    }
    let mut keys: Vec<(usize, usize)> = ecount.keys().copied().collect();
    keys.sort_unstable();
    for &(a, b) in &keys {
        let (c, ti) = ecount[&(a, b)];
        if c == 1 {
            let f = t[ti];
            let nr = unit(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]])));
            let side = unit(cross(sub(p[b], p[a]), nr));
            let l = len(sub(p[b], p[a]));
            let pq = plane_quad(side, -dot(side, p[a]), 1000.0 * l * l);
            add_q(&mut q[a], &pq);
            add_q(&mut q[b], &pq);
        }
    }
    let best = |q: &[Quad], p: &[V3], a: usize, b: usize| -> (f64, V3) {
        let mut qq = q[a];
        add_q(&mut qq, &q[b]);
        let m = [(p[a][0] + p[b][0]) / 2.0, (p[a][1] + p[b][1]) / 2.0, (p[a][2] + p[b][2]) / 2.0];
        [p[a], p[b], m].into_iter().map(|x| (q_err(&qq, x), x)).min_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((0.0, m))
    };
    let mut heap = BinaryHeap::new();
    for &(a, b) in &keys {
        let (c, _) = best(&q, &p, a, b);
        heap.push(Cand { cost: c, a, b, stamp: (ver[a], ver[b]) });
    }
    let mut count = t.len();
    let neighbours = |vt: &[Vec<usize>], t: &[[usize; 3]], alive_t: &[bool], v: usize| -> Vec<usize> {
        let mut out: Vec<usize> = vt[v].iter().filter(|i| alive_t[**i]).flat_map(|i| t[*i]).filter(|x| *x != v).collect();
        out.sort_unstable();
        out.dedup();
        out
    };
    while count > target {
        let Some(c) = heap.pop() else { break };
        let (a, b) = (c.a, c.b);
        if !alive_v[a] || !alive_v[b] || (ver[a], ver[b]) != c.stamp {
            continue;
        }
        let shared: Vec<usize> = vt[a].iter().copied().filter(|i| alive_t[*i] && t[*i].contains(&b)).collect();
        if shared.is_empty() {
            continue;
        }
        // Verbindung bleibt eine saubere Fläche: gemeinsame Nachbarn nur die Spitzen der beiden Dreiecke an der Kante
        let na = neighbours(&vt, &t, &alive_t, a);
        let nb = neighbours(&vt, &t, &alive_t, b);
        let common = na.iter().filter(|x| nb.binary_search(x).is_ok()).count();
        if common != shared.len() {
            continue;
        }
        let (_, np) = best(&q, &p, a, b);
        // kein Dreieck darf umklappen oder zur Nadel werden
        let mut ok = true;
        for &i in vt[a].iter().chain(vt[b].iter()) {
            if !alive_t[i] || shared.contains(&i) {
                continue;
            }
            let f = t[i];
            let old = cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]]));
            let g = f.map(|v| if v == a || v == b { np } else { p[v] });
            let new = cross(sub(g[1], g[0]), sub(g[2], g[0]));
            if dot(unit(old), unit(new)) < 0.3 {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        for &i in &shared {
            alive_t[i] = false;
            count -= 1;
        }
        p[a] = np;
        let qb = q[b];
        add_q(&mut q[a], &qb);
        alive_v[b] = false;
        let moved = std::mem::take(&mut vt[b]);
        for i in moved {
            if !alive_t[i] {
                continue;
            }
            for v in t[i].iter_mut() {
                if *v == b {
                    *v = a;
                }
            }
            vt[a].push(i);
        }
        vt[a].retain(|i| alive_t[*i]);
        ver[a] += 1;
        for x in neighbours(&vt, &t, &alive_t, a) {
            let (c, _) = best(&q, &p, a, x);
            let (lo, hi) = (a.min(x), a.max(x));
            heap.push(Cand { cost: c, a: lo, b: hi, stamp: (ver[lo], ver[hi]) });
        }
    }
    // neu durchnummerieren
    let mut map = vec![usize::MAX; n];
    let mut out_p = vec![];
    let mut out_t = vec![];
    for (i, f) in t.iter().enumerate() {
        if !alive_t[i] {
            continue;
        }
        let g = f.map(|v| {
            if map[v] == usize::MAX {
                map[v] = out_p.len();
                out_p.push(p[v]);
            }
            map[v]
        });
        out_t.push(g);
    }
    (out_p, out_t)
}

// ---------------------------------------------------------------- 2. auffalten

/// Umrisskasten [x0, y0, x1, y1]
fn bbox(a: &[P2]) -> [f64; 4] {
    a.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}
/// Kästen überlappen (mit derselben Toleranz wie `overlap`)
fn boxes_meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    let eps = 1e-6;
    a[0] < b[2] - eps && b[0] < a[2] - eps && a[1] < b[3] - eps && b[1] < a[3] - eps
}

/// zwei konvexe Vielecke überlappen innen (Trennachsen-Test; Berührung an Kanten zählt nicht)
fn overlap(a: &[P2], b: &[P2]) -> bool {
    let eps = 1e-6;
    for poly in [a, b] {
        let n = poly.len();
        for i in 0..n {
            let (p, q) = (poly[i], poly[(i + 1) % n]);
            let ax = [-(q[1] - p[1]), q[0] - p[0]];
            let l = ax[0].hypot(ax[1]);
            if l < 1e-12 {
                continue;
            }
            let pr = |s: &[P2]| s.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                let d = (v[0] * ax[0] + v[1] * ax[1]) / l;
                (lo.min(d), hi.max(d))
            });
            let (a0, a1) = pr(a);
            let (b0, b1) = pr(b);
            if a1 <= b0 + eps || b1 <= a0 + eps {
                return false;
            }
        }
    }
    true
}

/// Lasche an der Kante p→q, nach außen (weg vom Punkt `inside`): Trapez mit 45°-Schrägen
fn tab_at(p: P2, q: P2, inside: P2, h: f64) -> Vec<P2> {
    let d = [q[0] - p[0], q[1] - p[1]];
    let l = d[0].hypot(d[1]);
    let u = [d[0] / l, d[1] / l];
    let mut nrm = [-u[1], u[0]];
    if (inside[0] - p[0]) * nrm[0] + (inside[1] - p[1]) * nrm[1] > 0.0 {
        nrm = [-nrm[0], -nrm[1]];
    }
    let h = h.min(l / 2.5);
    vec![p, [p[0] + u[0] * h + nrm[0] * h, p[1] + u[1] * h + nrm[1] * h], [q[0] - u[0] * h + nrm[0] * h, q[1] - u[1] * h + nrm[1] * h], q]
}

#[derive(Clone, Debug, Default)]
pub struct Unfold {
    /// Netz jedes Dreiecks und seine drei Punkte flach
    pub net: Vec<usize>,
    pub flat: Vec<[P2; 3]>,
    pub nets: usize,
    /// Kanten: (Dreieck a, Dreieck b, Kante in a als Punkt-Nummern) – gefaltet oder aufgeschnitten
    pub folds: Vec<(usize, usize, usize, usize)>,
    pub cuts: Vec<(usize, usize, usize, usize)>,
    /// Kanten mit nur einem Dreieck (offenes Modell) oder mehr als zwei (nicht sauber)
    pub open: usize,
}

/// Dreiecke auffalten (Punkte p, Dreiecke t gegen den Uhrzeigersinn von außen gesehen)
pub fn unfold(p: &[V3], t: &[[usize; 3]]) -> Unfold {
    let nt = t.len();
    let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, f) in t.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut out = Unfold { net: vec![usize::MAX; nt], flat: vec![[[0.0; 2]; 3]; nt], ..Default::default() };
    let mut adj: Vec<Vec<(usize, usize, usize)>> = vec![vec![]; nt];
    let mut ekeys: Vec<(usize, usize)> = edges.keys().copied().collect();
    ekeys.sort_unstable();
    for &(a, b) in &ekeys {
        let list = &edges[&(a, b)];
        if list.len() == 2 {
            adj[list[0]].push((list[1], a, b));
            adj[list[1]].push((list[0], a, b));
        } else {
            out.open += 1;
        }
    }
    let normal = |i: usize| {
        let f = t[i];
        unit(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]])))
    };
    let area = |i: usize| {
        let f = t[i];
        len(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]])))
    };
    let mut order: Vec<usize> = (0..nt).collect();
    order.sort_by(|a, b| area(*b).total_cmp(&area(*a)));
    let mut placed_in: Vec<Vec<usize>> = vec![];
    // gemerkte Kante je Dreieckspaar: gefaltet?
    let mut tree: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    for &start in &order {
        if out.net[start] != usize::MAX {
            continue;
        }
        let net = out.nets;
        out.nets += 1;
        // erstes Dreieck flach hinlegen: Punkt 0 im Ursprung, Kante 0→1 nach rechts
        let f = t[start];
        let e = unit(sub(p[f[1]], p[f[0]]));
        let nr = normal(start);
        let v = cross(nr, e);
        let flat = |x: V3| [dot(sub(x, p[f[0]]), e), dot(sub(x, p[f[0]]), v)];
        out.flat[start] = [flat(p[f[0]]), flat(p[f[1]]), flat(p[f[2]])];
        out.net[start] = net;
        let mut members = vec![start];
        // Kandidaten: (Rang, Kantenlänge, von, nach, a, b); flache Nachbarn zuerst, dann lange Kanten
        let mut queue: BinaryHeap<(u8, i64, usize, usize, usize, usize)> = BinaryHeap::new();
        let push = |queue: &mut BinaryHeap<_>, from: usize, out: &Unfold| {
            for &(to, a, b) in &adj[from] {
                if out.net[to] == usize::MAX {
                    let flatish = dot(normal(from), normal(to)) > FLAT_DEG.to_radians().cos();
                    let l = len(sub(p[a], p[b]));
                    queue.push((flatish as u8, (l * 1000.0) as i64, from, to, a, b));
                }
            }
        };
        push(&mut queue, start, &out);
        while let Some((_, _, from, to, a, b)) = queue.pop() {
            if out.net[to] != usize::MAX {
                continue;
            }
            // Kante a–b liegt in `from` schon flach; dritter Punkt von `to` auf der anderen Seite
            let ff = t[from];
            let at = |x: usize| out.flat[from][ff.iter().position(|y| *y == x).unwrap_or(0)];
            let (pa, pb) = (at(a), at(b));
            let other_from = ff.iter().copied().find(|x| *x != a && *x != b).unwrap_or(a);
            let po = at(other_from);
            let ft = t[to];
            let c = ft.iter().copied().find(|x| *x != a && *x != b).unwrap_or(a);
            let ab = sub(p[b], p[a]);
            let lab = len(ab);
            if lab < 1e-12 {
                continue;
            }
            let along = dot(sub(p[c], p[a]), ab) / lab;
            let height = len(cross(sub(p[c], p[a]), ab)) / lab;
            let d2 = [(pb[0] - pa[0]) / lab, (pb[1] - pa[1]) / lab];
            let mut n2 = [-d2[1], d2[0]];
            if (po[0] - pa[0]) * n2[0] + (po[1] - pa[1]) * n2[1] > 0.0 {
                n2 = [-n2[0], -n2[1]];
            }
            let pc = [pa[0] + d2[0] * along + n2[0] * height, pa[1] + d2[1] * along + n2[1] * height];
            let tri: [P2; 3] = ft.map(|x| if x == a { pa } else if x == b { pb } else { pc });
            if members.iter().any(|m| overlap(&out.flat[*m], &tri)) {
                continue;
            }
            out.flat[to] = tri;
            out.net[to] = net;
            members.push(to);
            tree.insert((from.min(to), from.max(to)));
            push(&mut queue, to, &out);
        }
        placed_in.push(members);
    }
    for &(a, b) in &ekeys {
        let list = &edges[&(a, b)];
        if list.len() != 2 {
            continue;
        }
        let (x, y) = (list[0], list[1]);
        if tree.contains(&(x.min(y), x.max(y))) {
            out.folds.push((x, y, a, b));
        } else {
            out.cuts.push((x, y, a, b));
        }
    }
    // feste Reihenfolge (HashMap ist ungeordnet)
    out.folds.sort_unstable();
    out.cuts.sort_unstable();
    out
}

/// Laschen für alle aufgeschnittenen Kanten suchen: je Kante (Netz, Lasche, Fuß von, Fuß bis) oder None
fn place_tabs(u: &Unfold, t: &[[usize; 3]], tab_h: f64) -> Vec<Option<(usize, Vec<P2>, P2, P2)>> {
    place_tabs_up_to(u, t, tab_h, usize::MAX).unwrap_or_default()
}
/// wie `place_tabs`; None, sobald mehr als `most` Kanten ohne Lasche bleiben (merge_small probiert das sehr oft)
#[allow(clippy::type_complexity)]
fn place_tabs_up_to(u: &Unfold, t: &[[usize; 3]], tab_h: f64, most: usize) -> Option<Vec<Option<(usize, Vec<P2>, P2, P2)>>> {
    let mut miss = 0;
    let pos = |tri: usize, v: usize| u.flat[tri][t[tri].iter().position(|x| *x == v).unwrap_or(0)];
    let third = |tri: usize, a: usize, b: usize| u.flat[tri][t[tri].iter().position(|x| *x != a && *x != b).unwrap_or(0)];
    let mut members: Vec<Vec<usize>> = vec![vec![]; u.nets];
    for (i, n) in u.net.iter().enumerate() {
        members[*n].push(i);
    }
    let boxes: Vec<[f64; 4]> = u.flat.iter().map(|f| bbox(f)).collect();
    // je Netz nach dem linken Rand geordnet: nur Flächen, deren Breite bis zur Lasche reicht, werden verglichen
    members.iter_mut().for_each(|l| l.sort_by(|a, b| boxes[*a][0].total_cmp(&boxes[*b][0])));
    let widest: Vec<f64> = members.iter().map(|l| l.iter().map(|i| boxes[*i][2] - boxes[*i][0]).fold(0.0, f64::max)).collect();
    let mut tabs: Vec<Vec<(Vec<P2>, [f64; 4])>> = vec![vec![]; u.nets];
    let mut out = vec![];
    for &(x, y, a, b) in &u.cuts {
        let mut found = None;
        // Lasche an einer Seite; überlappt sie etwas, die andere Seite, dann schmaler; dann nur über ein Stück an
        // einem Ende (in einer engen Kerbe ist am offenen Ende noch Platz)
        'try_all: for (f, t0, t1) in [(1.0, 0.0, 1.0), (0.6, 0.0, 1.0), (1.0, 0.45, 1.0), (1.0, 0.0, 0.55), (0.6, 0.45, 1.0), (0.6, 0.0, 0.55), (0.35, 0.0, 1.0), (0.35, 0.5, 1.0), (0.35, 0.0, 0.5)] {
            for tri in [x, y] {
                let n = u.net[tri];
                let (pa, pb) = (pos(tri, a), pos(tri, b));
                let at = |s: f64| [pa[0] + (pb[0] - pa[0]) * s, pa[1] + (pb[1] - pa[1]) * s];
                let (pa, pb) = (at(t0), at(t1));
                let tab = tab_at(pa, pb, third(tri, a, b), tab_h * f);
                let tb = bbox(&tab);
                let near = &members[n][members[n].partition_point(|i| boxes[*i][0] < tb[0] - widest[n] - 1e-6)..];
                let hits = near.iter().take_while(|i| boxes[**i][0] <= tb[2]).any(|i| *i != tri && boxes_meet(&boxes[*i], &tb) && overlap(&u.flat[*i], &tab)) || tabs[n].iter().any(|(q, qb)| boxes_meet(qb, &tb) && overlap(q, &tab));
                if !hits {
                    tabs[n].push((tab.clone(), tb));
                    found = Some((n, tab, pa, pb));
                    break 'try_all;
                }
            }
        }
        miss += found.is_none() as usize;
        if miss > most {
            return None;
        }
        out.push(found);
    }
    Some(out)
}

/// Kante x–y liegt im selben Netz in einer zu engen Kerbe: das kleinere Teilstück, das nur eine der beiden Seiten
/// enthält, wird ein eigenes Netz (die Falzkante zu ihm wird aufgeschnitten). Antwort: abgetrennt?
fn detach(u: &mut Unfold, x: usize, y: usize) -> bool {
    let n = u.net[x];
    if u.net[y] != n {
        return false;
    }
    let mut adj: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for (k, f) in u.folds.iter().enumerate() {
        if u.net[f.0] == n {
            adj.entry(f.0).or_default().push((f.1, k));
            adj.entry(f.1).or_default().push((f.0, k));
        }
    }
    // Baum ab der kleinsten Nummer im Netz
    let Some(root) = (0..u.net.len()).find(|i| u.net[*i] == n) else { return false };
    let mut parent: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut seen = vec![false; u.net.len()];
    seen[root] = true;
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        let mut next = adj.get(&v).cloned().unwrap_or_default();
        next.sort_unstable();
        for (w, k) in next {
            if !seen[w] {
                seen[w] = true;
                parent.insert(w, (v, k));
                children.entry(v).or_default().push(w);
                stack.push(w);
            }
        }
    }
    let subtree = |top: usize| -> Vec<usize> {
        let mut out = vec![top];
        let mut i = 0;
        while i < out.len() {
            if let Some(c) = children.get(&out[i]) {
                out.extend(c.iter().copied());
            }
            i += 1;
        }
        out
    };
    let mut best: Option<(usize, Vec<usize>)> = None;
    for (v, other) in [(x, y), (y, x)] {
        if v == root {
            continue;
        }
        let sub = subtree(v);
        if sub.contains(&other) {
            continue;
        }
        if best.as_ref().is_none_or(|b| sub.len() < b.1.len()) {
            best = Some((v, sub));
        }
    }
    let Some((top, sub)) = best else { return false };
    let Some(&(_, k)) = parent.get(&top) else { return false };
    let id = u.nets;
    u.nets += 1;
    for v in sub {
        u.net[v] = id;
    }
    let f = u.folds.remove(k);
    u.cuts.push(f);
    u.cuts.sort_unstable();
    true
}

/// Netze neu durchnummerieren (ohne Lücken, Reihenfolge wie das erste Dreieck)
fn compact(u: &mut Unfold) {
    let mut map: HashMap<usize, usize> = HashMap::new();
    for n in u.net.iter_mut() {
        let k = map.len();
        *n = *map.entry(*n).or_insert(k);
    }
    u.nets = map.len();
}

/// Kleine Netze an eine aufgeschnittene Kante eines anderen Netzes anlegen, wenn sie dort nichts überdecken und
/// dadurch keine Lasche verloren geht. Kleinste zuerst
fn merge_small(u: &mut Unfold, t: &[[usize; 3]], tab_h: f64, placed: &mut Vec<Option<(usize, Vec<P2>, P2, P2)>>) {
    let missing = |pl: &[Option<(usize, Vec<P2>, P2, P2)>]| pl.iter().filter(|x| x.is_none()).count();
    let mut miss = missing(placed);
    let pos = |u: &Unfold, tri: usize, v: usize| u.flat[tri][t[tri].iter().position(|x| *x == v).unwrap_or(0)];
    let third = |u: &Unfold, tri: usize, a: usize, b: usize| u.flat[tri][t[tri].iter().position(|x| *x != a && *x != b).unwrap_or(0)];
    loop {
        let mut size = vec![0usize; u.nets];
        for n in &u.net {
            size[*n] += 1;
        }
        // Kandidaten: (Größe des kleinen Netzes, Kante)
        let mut cands: Vec<(usize, usize)> = u.cuts.iter().enumerate().filter(|(_, c)| u.net[c.0] != u.net[c.1]).map(|(k, c)| (size[u.net[c.0]].min(size[u.net[c.1]]), k)).collect();
        cands.sort_unstable();
        let mut done = false;
        for (_, k) in cands {
            let (x0, y0, a, b) = u.cuts[k];
            // das kleinere Netz wandert
            let (x, y) = if size[u.net[x0]] <= size[u.net[y0]] { (x0, y0) } else { (y0, x0) };
            let (from, to) = (u.net[x], u.net[y]);
            let (qa, qb, pa, pb) = (pos(u, x, a), pos(u, x, b), pos(u, y, a), pos(u, y, b));
            let (dq, dp) = ([qb[0] - qa[0], qb[1] - qa[1]], [pb[0] - pa[0], pb[1] - pa[1]]);
            let ang = dp[1].atan2(dp[0]) - dq[1].atan2(dq[0]);
            let (sn, cs) = ang.sin_cos();
            let mv = |q: P2| {
                let (dx, dy) = (q[0] - qa[0], q[1] - qa[1]);
                [pa[0] + dx * cs - dy * sn, pa[1] + dx * sn + dy * cs]
            };
            // muss auf der anderen Seite der Kante landen
            let side = |q: P2| (pb[0] - pa[0]) * (q[1] - pa[1]) - (pb[1] - pa[1]) * (q[0] - pa[0]);
            if side(mv(third(u, x, a, b))) * side(third(u, y, a, b)) >= 0.0 {
                continue;
            }
            let moved: Vec<(usize, [P2; 3], [f64; 4])> = (0..t.len()).filter(|i| u.net[*i] == from).map(|i| {
                let m = u.flat[i].map(mv);
                (i, m, bbox(&m))
            }).collect();
            if (0..t.len()).any(|i| u.net[i] == to && {
                let bi = bbox(&u.flat[i]);
                moved.iter().any(|(_, m, mb)| boxes_meet(&bi, mb) && overlap(&u.flat[i], m))
            }) {
                continue;
            }
            let mut v = u.clone();
            for (i, m, _) in &moved {
                v.flat[*i] = *m;
                v.net[*i] = to;
            }
            let c = v.cuts.remove(k);
            v.folds.push(c);
            v.folds.sort_unstable();
            compact(&mut v);
            if let Some(pl) = place_tabs_up_to(&v, t, tab_h, miss) {
                miss = missing(&pl);
                *u = v;
                *placed = pl;
                done = true;
                break;
            }
        }
        if !done {
            break;
        }
    }
}

/// auffalten und Laschen setzen; wo keine Lasche passt, Teilstücke abtrennen und kleine Netze wieder anlegen.
/// Antwort: Netze und je aufgeschnittener Kante ihre Lasche (oder None)
#[allow(clippy::type_complexity)]
fn layout(p: &[V3], t: &[[usize; 3]], tab_h: f64) -> (Unfold, Vec<Option<(usize, Vec<P2>, P2, P2)>>) {
    let mut u = unfold(p, t);
    // Kanten in zu engen Kerben: Teilstücke abtrennen, bis jede Kante eine Lasche hat (oder nichts mehr geht)
    let mut placed = if tab_h > 0.0 { place_tabs(&u, t, tab_h) } else { vec![None; u.cuts.len()] };
    if tab_h > 0.0 {
        for _ in 0..50 {
            let missing: Vec<(usize, usize)> = u.cuts.iter().zip(&placed).filter(|(c, pl)| pl.is_none() && u.net[c.0] == u.net[c.1]).map(|(c, _)| (c.0, c.1)).collect();
            let mut changed = false;
            for (x, y) in missing {
                changed |= detach(&mut u, x, y);
            }
            if !changed {
                break;
            }
            placed = place_tabs(&u, t, tab_h);
        }
        compact(&mut u);
        placed = place_tabs(&u, t, tab_h);
        merge_small(&mut u, t, tab_h, &mut placed);
    }
    (u, placed)
}

// ---------------------------------------------------------------- 3. Bögen

/// Faltnetz rechnen: count_a = Flächen höchstens, band = Breite der Laschen (0 = keine)
pub fn fold(m: &Welded, vc: &View, o: &WOpts) -> Result<Weave, String> {
    if !(o.thickness > 0.0 && o.thickness.is_finite() && o.scale > 0.0) {
        return Err("thickness".into());
    }
    if o.count_a < 4 {
        return Err("count".into());
    }
    let k = o.scale;
    let pts: Vec<V3> = (0..vc.u.len()).map(|i| [vc.u[i] * k, vc.v[i] * k, vc.w[i] * k]).collect();
    let mut tris: Vec<[usize; 3]> = m.tris.chunks_exact(3).map(|c| [c[0] as usize, c[1] as usize, c[2] as usize]).filter(|f| f[0] != f[1] && f[1] != f[2] && f[0] != f[2]).collect();
    if tris.is_empty() || pts.is_empty() {
        return Err("empty".into());
    }
    // Umlaufsinn: von außen gesehen gegen den Uhrzeigersinn (sonst wäre die Außenseite unten)
    let vol: f64 = tris.iter().map(|f| dot(pts[f[0]], cross(pts[f[1]], pts[f[2]]))).sum();
    if vol < 0.0 {
        for f in tris.iter_mut() {
            f.swap(1, 2);
        }
    }
    let (p, t) = simplify(&pts, &tris, o.count_a.min(MAX_FACES));
    // Nadeln (fast keine Fläche) stören beim Auffalten
    let t: Vec<[usize; 3]> = t.into_iter().filter(|f| len(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]]))) > 1e-6).collect();
    if t.is_empty() {
        return Err("empty".into());
    }
    let tab_h = o.band.max(0.0);
    let (u, placed) = layout(&p, &t, tab_h);
    let mut out = Weave::default();
    // 3D-Vorschau: jedes Dreieck an seinem Platz
    for (i, f) in t.iter().enumerate() {
        let e = unit(sub(p[f[1]], p[f[0]]));
        let nr = unit(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]])));
        let v = cross(nr, e);
        let loc = |x: V3| [dot(sub(x, p[f[0]]), e), dot(sub(x, p[f[0]]), v)];
        // nach innen versetzt, so ist die Außenseite der Platte die Oberfläche des Modells
        let o3 = [p[f[0]][0] - nr[0] * o.thickness, p[f[0]][1] - nr[1] * o.thickness, p[f[0]][2] - nr[2] * o.thickness];
        out.parts.push(Part3 { name: format!("{}", u.net[i] + 1), rings: vec![f.iter().map(|x| loc(p[*x])).collect()], at: Place { o: o3, u: e, v, n: nr }, cells: vec![] });
    }
    out.order = {
        let mut ord: Vec<usize> = (0..t.len()).collect();
        ord.sort_by_key(|i| u.net[*i]);
        ord
    };
    out.slots = u.cuts.len();
    // Bögen: Fläche je Netz, Laschen, Falz, Nummern
    let mut sheets: Vec<Sheet> = (0..u.nets).map(|n| Sheet { no: n + 1, name: format!("{}", n + 1), ..Default::default() }).collect();
    let mut faces: Vec<Vec<Multi>> = vec![vec![]; u.nets];
    for i in 0..t.len() {
        faces[u.net[i]].push(vec![vec![u.flat[i].to_vec()]]);
    }
    let pos = |tri: usize, v: usize| u.flat[tri][t[tri].iter().position(|x| *x == v).unwrap_or(0)];
    let third = |tri: usize, a: usize, b: usize| u.flat[tri][t[tri].iter().position(|x| *x != a && *x != b).unwrap_or(0)];
    for &(x, y, a, b) in &u.folds {
        // gerade weitergehende Flächen: keine Falzlinie
        let (nx, ny) = (out.parts[x].at.n, out.parts[y].at.n);
        if dot(nx, ny) > FLAT_DEG.to_radians().cos() {
            continue;
        }
        sheets[u.net[x]].marks.push(vec![pos(x, a), pos(x, b)]);
    }
    let mut tabs: Vec<Vec<Vec<P2>>> = vec![vec![]; u.nets];
    let mut no_tab = 0;
    for (k, &(x, y, a, b)) in u.cuts.iter().enumerate() {
        let label = format!("{}", k + 1);
        // Nummer an beiden Seiten, innen an der Kante
        for tri in [x, y] {
            let (pa, pb, pc) = (pos(tri, a), pos(tri, b), third(tri, a, b));
            let l = (pb[0] - pa[0]).hypot(pb[1] - pa[1]);
            let mid = [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0];
            let (dx, dy) = (pc[0] - mid[0], pc[1] - mid[1]);
            let dl = dx.hypot(dy).max(1e-9);
            let room = (l * 0.12).clamp(0.8, 3.0).min(dl * 0.3);
            let at = [mid[0] + dx / dl * room * 1.6, mid[1] + dy / dl * room * 1.6];
            sheets[u.net[tri]].number.extend(number_lines(&label, at, room));
        }
        if tab_h <= 0.0 {
            continue;
        }
        match &placed[k] {
            Some((n, tab, pa, pb)) => {
                tabs[*n].push(tab.clone());
                // Falzlinie am Fuß der Lasche
                sheets[*n].marks.push(vec![*pa, *pb]);
            }
            None => no_tab += 1,
        }
    }
    for n in 0..u.nets {
        let mut list = std::mem::take(&mut faces[n]);
        list.extend(tabs[n].iter().map(|q| vec![vec![q.clone()]]));
        // auf ein feines Raster runden: Nachbarn haben sonst Punkte, die nur um Rechenrauschen abweichen
        let mut area = Err(String::new());
        for grid in [1e-4, 1e-3, 1e-2] {
            let snapped: Vec<Multi> = list.iter().map(|m| m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [(q[0] / grid).round() * grid, (q[1] / grid).round() * grid]).collect()).collect()).collect()).collect();
            area = polyclip::run(Op::Union, &snapped);
            if area.is_ok() {
                break;
            }
        }
        let area = area.map_err(|_| "clip".to_string())?;
        for poly in area {
            let mut it = poly.into_iter();
            if let Some(o) = it.next() {
                sheets[n].outers.push(o);
            }
            sheets[n].holes.extend(it);
        }
        if o.numbers {
            if let Some((at, room)) = label_spot(&sheets[n]) {
                let nl = number_lines(&sheets[n].name.clone(), at, room.min(6.0));
                sheets[n].number.extend(nl);
            }
        }
    }
    out.weak = no_tab;
    out.loose = 0;
    out.layers = Layers { sheets, open: u.open, ..Default::default() };
    let lay = Opts { thickness: o.thickness, scale: o.scale, bed_w: o.bed_w, gap: o.gap, margin: o.margin, numbers: o.numbers, outline: false, pins: false, pin_dia: 0.0, wall: 0.0, solid_ends: false, space: 0.0, bed_h: 0.0, split: false, hide_pins: false };
    arrange(&mut out.layers, &lay);
    out.finger = None;
    out.faces = t.len();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meshweave::Kind;

    fn cuboid(b: [f64; 6]) -> Welded {
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![], ..Default::default() };
        for i in 0..8 {
            w.x.push(if i & 1 == 0 { b[0] } else { b[3] });
            w.y.push(if i & 2 == 0 { b[1] } else { b[4] });
            w.z.push(if i & 4 == 0 { b[2] } else { b[5] });
        }
        for t in [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
            w.tris.extend(t.iter().map(|k| *k as u32));
        }
        w
    }

    /// ball with points rounded to 1e-6 mm: sin and cos differ in the last digit between macOS, Linux and Windows, and on
    /// a ball many faces are equally large, so that digit would decide which one comes first (another, equally valid net)
    fn ball(r: f64, rows: usize, cols: usize) -> Welded {
        let mut w = Welded { x: vec![0.0], y: vec![0.0], z: vec![-r], tris: vec![], ..Default::default() };
        let pi = std::f64::consts::PI;
        for i in 1..rows {
            let a = pi * i as f64 / rows as f64;
            for j in 0..cols {
                let b = std::f64::consts::TAU * j as f64 / cols as f64;
                let q = [r * a.sin() * b.cos(), r * a.sin() * b.sin(), -r * a.cos()].map(|v| (v * 1e6).round() / 1e6);
                w.x.push(q[0]);
                w.y.push(q[1]);
                w.z.push(q[2]);
            }
        }
        w.x.push(0.0);
        w.y.push(0.0);
        w.z.push(r);
        let top = (w.x.len() - 1) as u32;
        let at = |i: usize, j: usize| (1 + (i - 1) * cols + j % cols) as u32;
        for j in 0..cols {
            w.tris.extend([0, at(1, j + 1), at(1, j)]);
            w.tris.extend([top, at(rows - 1, j), at(rows - 1, j + 1)]);
        }
        for i in 1..rows - 1 {
            for j in 0..cols {
                w.tris.extend([at(i, j), at(i, j + 1), at(i + 1, j)]);
                w.tris.extend([at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
            }
        }
        w
    }

    fn opts(faces: usize, tab: f64) -> WOpts {
        WOpts { kind: Kind::Fold, thickness: 0.5, scale: 1.0, play: 0.0, count_a: faces, count_b: 1, turn: 0.0, grid_turn: 0.0, rod: 0.0, ratio: 0.5, flare: false, bone_dia: 0.0, numbers: true, bed_w: 600.0, gap: 4.0, margin: 10.0, flat: false, border: 0.0, hang: 0.0, branches: 0, hand: vec![], count_c: 0, band: tab }
    }

    fn area(r: &[P2]) -> f64 {
        let n = r.len();
        (0..n).map(|i| r[i][0] * r[(i + 1) % n][1] - r[(i + 1) % n][0] * r[i][1]).sum::<f64>().abs() / 2.0
    }

    #[test]
    fn a_box_unfolds_into_one_cross_with_folds_and_tabs() {
        // 40 × 30 × 20 box: surface 2·(1200 + 800 + 600) = 5200 mm², 12 triangles fit in one net
        let m = cuboid([0.0, 0.0, 0.0, 40.0, 30.0, 20.0]);
        let vc = crate::stlslice::view_coords(&m, "top").unwrap();
        let r = fold(&m, &vc, &opts(100, 0.0)).unwrap();
        assert_eq!(r.layers.sheets.len(), 1);
        let s = &r.layers.sheets[0];
        let a: f64 = s.outers.iter().map(|o| area(o)).sum::<f64>() - s.holes.iter().map(|h| area(h)).sum::<f64>();
        assert!((a - 5200.0).abs() < 0.5, "{a}");
        // 18 edges, 11 kept as folds in the tree; 7 cut. Folds across a face diagonal are flat: 5 real folds
        assert_eq!(r.slots, 7);
        assert_eq!(s.marks.len(), 5);
        assert_eq!(r.layers.open, 0);
        // with tabs the sheet grows, every cut edge gets one tab
        let r = fold(&m, &vc, &opts(100, 5.0)).unwrap();
        let s = &r.layers.sheets[0];
        let b: f64 = s.outers.iter().map(|o| area(o)).sum::<f64>();
        assert!(b > a + 7.0 * 20.0, "{b}");
        assert_eq!(r.weak, 0);
        // the foot of every tab is a fold line too
        assert_eq!(s.marks.len(), 5 + 7);
        // 3D preview: 12 triangles, normals point outwards
        assert_eq!(r.parts.len(), 12);
        for p in &r.parts {
            let c = [p.at.o[0] + p.at.n[0] * 0.5 - 20.0, p.at.o[1] + p.at.n[1] * 0.5 - 15.0, p.at.o[2] + p.at.n[2] * 0.5 - 10.0];
            assert!(dot(c, p.at.n) > 0.0, "{:?}", p.at);
        }
    }

    #[test]
    fn a_ball_is_simplified_to_the_wanted_faces_and_every_face_is_used_once() {
        let m = ball(40.0, 24, 32);
        assert!(m.tris.len() / 3 > 1000);
        let vc = crate::stlslice::view_coords(&m, "top").unwrap();
        let r = fold(&m, &vc, &opts(120, 4.0)).unwrap();
        assert!(r.faces <= 120 && r.faces >= 100, "{}", r.faces);
        assert_eq!(r.parts.len(), r.faces);
        assert_eq!(r.layers.open, 0);
        // flat area equals the surface of the simplified ball (sum of the nets without tabs)
        let r0 = fold(&m, &vc, &opts(120, 0.0)).unwrap();
        let flat: f64 = r0.layers.sheets.iter().flat_map(|s| s.outers.iter()).map(|o| area(o)).sum();
        let surf: f64 = r0.parts.iter().map(|p| area(&p.rings[0])).sum();
        assert!((flat - surf).abs() < surf * 1e-6, "{flat} {surf}");
        // close to a real ball's surface 4πr² ≈ 20106
        assert!(surf > 18000.0 && surf < 20200.0, "{surf}");
    }

    #[test]
    fn no_two_triangles_of_a_net_overlap() {
        let m = ball(30.0, 12, 16);
        let pts: Vec<V3> = (0..m.x.len()).map(|i| [m.x[i], m.y[i], m.z[i]]).collect();
        let t: Vec<[usize; 3]> = m.tris.chunks_exact(3).map(|c| [c[0] as usize, c[1] as usize, c[2] as usize]).collect();
        let u = unfold(&pts, &t);
        for i in 0..t.len() {
            for j in i + 1..t.len() {
                if u.net[i] == u.net[j] {
                    assert!(!overlap(&u.flat[i], &u.flat[j]), "{i} {j}");
                }
            }
        }
        // every edge is either folded or cut, a tree per net: folds = faces − nets
        assert_eq!(u.folds.len(), t.len() - u.nets);
        assert_eq!(u.folds.len() + u.cuts.len(), t.len() * 3 / 2);
        // flat triangles keep their size
        for (i, f) in t.iter().enumerate() {
            let a3 = len(cross(sub(pts[f[1]], pts[f[0]]), sub(pts[f[2]], pts[f[0]]))) / 2.0;
            assert!((area(&u.flat[i]) - a3).abs() < 1e-9);
        }
    }

    #[test]
    fn the_same_model_always_gives_the_same_net() {
        let m = ball(40.0, 20, 28);
        let vc = crate::stlslice::view_coords(&m, "top").unwrap();
        let a = fold(&m, &vc, &opts(90, 5.0)).unwrap();
        for _ in 0..5 {
            let b = fold(&m, &vc, &opts(90, 5.0)).unwrap();
            assert_eq!(a.layers.sheets.len(), b.layers.sheets.len());
            for (x, y) in a.layers.sheets.iter().zip(&b.layers.sheets) {
                assert_eq!(x.outers, y.outers);
                assert_eq!(x.marks, y.marks);
            }
        }
    }

    #[test]
    fn every_cut_edge_gets_a_tab_and_nothing_overlaps() {
        // a ball with many small faces has tight V-notches; small pieces are cut off and laid on again
        let m = ball(40.0, 24, 32);
        let pts: Vec<V3> = (0..m.x.len()).map(|i| [m.x[i], m.y[i], m.z[i]]).collect();
        let tris: Vec<[usize; 3]> = m.tris.chunks_exact(3).map(|c| [c[0] as usize, c[1] as usize, c[2] as usize]).collect();
        for faces in [120, 300] {
            let (p, t) = simplify(&pts, &tris, faces);
            let (u, placed) = layout(&p, &t, 5.0);
            assert!(placed.iter().all(|x| x.is_some()), "{faces}");
            assert_eq!(placed.len(), u.cuts.len());
            // a tree per net, every edge folded or cut once
            assert_eq!(u.folds.len(), t.len() - u.nets);
            assert_eq!(u.folds.len() + u.cuts.len(), t.len() * 3 / 2);
            // no triangle covers another or a tab of its net, no tab covers another
            let tabs: Vec<(usize, &Vec<P2>)> = placed.iter().flatten().map(|(n, q, _, _)| (*n, q)).collect();
            for i in 0..t.len() {
                for j in i + 1..t.len() {
                    if u.net[i] == u.net[j] {
                        assert!(!overlap(&u.flat[i], &u.flat[j]), "{faces}: {i} {j}");
                    }
                }
                for (n, q) in &tabs {
                    if *n == u.net[i] && overlap(&u.flat[i], q) {
                        // only the triangle the tab hangs on may touch it (shares the edge, no area)
                        let shared = u.flat[i].iter().filter(|a| q.iter().any(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6)).count();
                        panic!("{faces}: tab over triangle {i} ({shared} shared points)");
                    }
                }
            }
            for a in 0..tabs.len() {
                for b in a + 1..tabs.len() {
                    assert!(tabs[a].0 != tabs[b].0 || !overlap(tabs[a].1, tabs[b].1), "{faces}: tabs {a} {b}");
                }
            }
            // triangles keep their size after being laid on again
            for (i, f) in t.iter().enumerate() {
                let a3 = len(cross(sub(p[f[1]], p[f[0]]), sub(p[f[2]], p[f[0]]))) / 2.0;
                assert!((area(&u.flat[i]) - a3).abs() < 1e-6);
            }
        }
        // 120 faces of this ball: the pieces cut off for the tabs are laid on again until two nets are left
        let (p, t) = simplify(&pts, &tris, 120);
        assert_eq!(layout(&p, &t, 5.0).0.nets, 2);
    }

    #[test]
    fn refuses_nonsense() {
        let m = cuboid([0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
        let vc = crate::stlslice::view_coords(&m, "top").unwrap();
        assert_eq!(fold(&m, &vc, &opts(3, 0.0)).unwrap_err(), "count");
        assert_eq!(fold(&m, &vc, &WOpts { thickness: 0.0, ..opts(10, 0.0) }).unwrap_err(), "thickness");
    }
}
