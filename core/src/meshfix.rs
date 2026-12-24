//! 3D-MODELLE REPARIEREN UND BEARBEITEN – auf einer Dreiecksliste (9 Zahlen je Dreieck, mm):
//!   prüfen (Löcher, verdrehte Dreiecke), reparieren (Punkte verschweißen, kaputte Dreiecke weg, gleiche Drehrichtung,
//!   Löcher schließen), in zwei Teile schneiden, zwei Modelle verbinden / abziehen / Schnittmenge, drehen, spiegeln,
//!   aufs Bett stellen, einfache Körper (Quader, Zylinder, Kegel, Kugel) und als STL schreiben.
//!
//! Verbinden/Abziehen: Dreiecke, die das andere Modell treffen, werden an den Schnittlinien in Stücke geteilt; jedes
//! Stück liegt danach ganz innen, ganz außen oder genau auf der Oberfläche des anderen (Strahl nach oben, im Raster).
//! Nur Rechnung, keine Oberfläche (die ist src-ui/mesheditw.rs).

use crate::earcut::earcut;
use std::collections::HashMap;

pub type V = [f64; 3];
pub type T = [V; 3];

/// Punkte, die näher beieinander liegen, sind derselbe (mm): beim Reparieren fremder Dateien …
const WELD: f64 = 1e-3;
/// … und bei selbst gerechneten Schnitten (die stimmen viel genauer)
const FINE: f64 = 2e-6;
const EPS: f64 = 1e-7;

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn normal(t: &T) -> V {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}
fn unit(a: V) -> V {
    let l = len(a);
    if l > 0.0 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}

pub fn tris_of(pos: &[f32]) -> Vec<T> {
    pos.chunks_exact(9)
        .filter(|c| c.iter().all(|v| v.is_finite()))
        .map(|c| {
            let v = |i: usize| [c[i] as f64, c[i + 1] as f64, c[i + 2] as f64];
            [v(0), v(3), v(6)]
        })
        .collect()
}
pub fn pos_of(tris: &[T]) -> Vec<f32> {
    tris.iter().flat_map(|t| t.iter().flat_map(|p| p.iter().map(|v| *v as f32))).collect()
}
pub fn bounds(tris: &[T]) -> (V, V) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}
/// Rauminhalt (mm³); negativ = Dreiecke zeigen nach innen
pub fn volume(tris: &[T]) -> f64 {
    tris.iter().map(|t| dot(t[0], cross(t[1], t[2]))).sum::<f64>() / 6.0
}
/// STL-Datei (binär)
pub fn stl(tris: &[T]) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..9].copy_from_slice(b"CNC Craft");
    b.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        let n = unit(normal(t));
        for v in n.iter().chain(t.iter().flatten()) {
            b.extend((*v as f32).to_le_bytes());
        }
        b.extend([0, 0]);
    }
    b
}

// =====================================================================
// 1. NETZ: verschweißte Punkte + Nummern
// =====================================================================

struct Net {
    /// Fangweite beim Verschweißen
    w: f64,
    p: Vec<V>,
    t: Vec<[usize; 3]>,
}
/// Punkte, die näher als `w` beieinander liegen, zusammenlegen; zusammengefallene und doppelte Dreiecke fallen weg
fn net(tris: &[T], w: f64) -> Net {
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut p: Vec<V> = vec![];
    // Raster achtmal so grob wie die Fangweite: die Nachbarzelle zählt nur, wenn der Punkt nah an ihrer Grenze liegt
    let c8 = w * 8.0;
    let mut id = |v: V| -> usize {
        let c = [(v[0] / c8).floor() as i64, (v[1] / c8).floor() as i64, (v[2] / c8).floor() as i64];
        let mut lo = [0i64; 3];
        let mut hi = [0i64; 3];
        for k in 0..3 {
            let f = v[k] - c[k] as f64 * c8;
            lo[k] = if f < w { -1 } else { 0 };
            hi[k] = if f > c8 - w { 1 } else { 0 };
        }
        for dx in lo[0]..=hi[0] {
            for dy in lo[1]..=hi[1] {
                for dz in lo[2]..=hi[2] {
                    if let Some(l) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        if let Some(&k) = l.iter().find(|&&k| len(sub(p[k], v)) < w) {
                            return k;
                        }
                    }
                }
            }
        }
        p.push(v);
        grid.entry(c).or_default().push(p.len() - 1);
        p.len() - 1
    };
    let mut t = vec![];
    for x in tris {
        let q = [id(x[0]), id(x[1]), id(x[2])];
        if q[0] != q[1] && q[1] != q[2] && q[0] != q[2] {
            t.push(q);
        }
    }
    // doppelte: gleich herum bleibt eins, gegeneinander heben sie sich auf
    let mut sum: HashMap<[usize; 3], i32> = HashMap::new();
    let key = |q: &[usize; 3]| -> ([usize; 3], i32) {
        let mut k = *q;
        k.sort_unstable();
        let even = [q[0], q[1], q[2]] == k || [q[1], q[2], q[0]] == k || [q[2], q[0], q[1]] == k;
        (k, if even { 1 } else { -1 })
    };
    for q in &t {
        let (k, d) = key(q);
        *sum.entry(k).or_insert(0) += d;
    }
    t.retain(|q| {
        let (k, d) = key(q);
        let n = sum.get_mut(&k);
        match n {
            Some(n) if *n * d > 0 => {
                *n = 0;
                true
            }
            _ => false,
        }
    });
    Net { w, p, t }
}
impl Net {
    fn tris(&self) -> Vec<T> {
        self.t.iter().map(|q| [self.p[q[0]], self.p[q[1]], self.p[q[2]]]).collect()
    }
    fn edges(&self) -> HashMap<(usize, usize), Vec<usize>> {
        let mut e: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, q) in self.t.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (q[k], q[(k + 1) % 3]);
                e.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        e
    }
    /// offene Kanten in Laufrichtung des (fehlenden) Nachbarn, geordnet
    fn open(&self) -> Vec<(usize, usize)> {
        let e = self.edges();
        let mut out = vec![];
        for q in &self.t {
            for k in 0..3 {
                let (a, b) = (q[k], q[(k + 1) % 3]);
                if e[&(a.min(b), a.max(b))].len() == 1 {
                    out.push((b, a));
                }
            }
        }
        out
    }
    /// Ecken, die auf einer offenen Kante eines anderen Dreiecks liegen, dort einsetzen (Kante teilen)
    fn t_points(&mut self) {
        for _ in 0..6 {
            let open = self.open();
            if open.is_empty() {
                return;
            }
            let mut rim: Vec<usize> = open.iter().flat_map(|e| [e.0, e.1]).collect();
            rim.sort_unstable();
            rim.dedup();
            // Raster über die Randpunkte
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for &i in &rim {
                for k in 0..3 {
                    lo[k] = lo[k].min(self.p[i][k]);
                    hi[k] = hi[k].max(self.p[i][k]);
                }
            }
            let span = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max).max(1e-6);
            let n = (rim.len() as f64).cbrt().ceil().clamp(1.0, 64.0) * 2.0;
            let c = span / n;
            let cell = |v: V| [((v[0] - lo[0]) / c).floor() as i64, ((v[1] - lo[1]) / c).floor() as i64, ((v[2] - lo[2]) / c).floor() as i64];
            let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
            for &i in &rim {
                grid.entry(cell(self.p[i])).or_default().push(i);
            }
            let mut at: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
            for (a, b) in &open {
                let (pa, pb) = (self.p[*a], self.p[*b]);
                let d = sub(pb, pa);
                let l2 = dot(d, d);
                let (ca, cb) = (cell(pa), cell(pb));
                let mut hits: Vec<(f64, usize)> = vec![];
                for x in ca[0].min(cb[0]) - 1..=ca[0].max(cb[0]) + 1 {
                    for y in ca[1].min(cb[1]) - 1..=ca[1].max(cb[1]) + 1 {
                        for z in ca[2].min(cb[2]) - 1..=ca[2].max(cb[2]) + 1 {
                            for &i in grid.get(&[x, y, z]).map(|v| v.as_slice()).unwrap_or(&[]) {
                                if i == *a || i == *b {
                                    continue;
                                }
                                let t = dot(sub(self.p[i], pa), d) / l2;
                                if t <= 0.0 || t >= 1.0 {
                                    continue;
                                }
                                if len(sub(self.p[i], add(pa, mul(d, t)))) < self.w * 2.0 {
                                    hits.push((t, i));
                                }
                            }
                        }
                    }
                }
                if !hits.is_empty() {
                    hits.sort_by(|x, y| x.0.total_cmp(&y.0));
                    at.insert((*b, *a), hits.iter().rev().map(|h| h.1).collect());
                }
            }
            if at.is_empty() {
                return;
            }
            let mut out = vec![];
            for q in &self.t {
                // Rand des Dreiecks mit den neuen Ecken, dann fächern
                let mut ring = vec![];
                for k in 0..3 {
                    let (a, b) = (q[k], q[(k + 1) % 3]);
                    ring.push(a);
                    if let Some(l) = at.get(&(a, b)) {
                        ring.extend(l.iter().filter(|i| !q.contains(i)));
                    }
                }
                if ring.len() == 3 {
                    out.push(*q);
                } else {
                    out.extend(fan(&self.p, &ring));
                }
            }
            self.t = out;
        }
    }
    /// alle Dreiecke eines Stücks gleich herum, jedes Stück nach außen
    fn orient(&mut self) -> usize {
        let e = self.edges();
        let mut done = vec![false; self.t.len()];
        let mut turned = vec![false; self.t.len()];
        for s in 0..self.t.len() {
            if done[s] {
                continue;
            }
            done[s] = true;
            let (mut part, mut i) = (vec![s], 0);
            while i < part.len() {
                let q = self.t[part[i]];
                i += 1;
                for k in 0..3 {
                    let (a, b) = (q[k], q[(k + 1) % 3]);
                    let l = &e[&(a.min(b), a.max(b))];
                    // nur saubere Kanten (genau zwei Dreiecke)
                    if l.len() != 2 {
                        continue;
                    }
                    for &n in l {
                        if done[n] {
                            continue;
                        }
                        let r = self.t[n];
                        let same = (0..3).any(|j| r[j] == a && r[(j + 1) % 3] == b);
                        if same {
                            self.t[n] = [r[0], r[2], r[1]];
                            turned[n] = !turned[n];
                        }
                        done[n] = true;
                        part.push(n);
                    }
                }
            }
            // ganzes Stück umdrehen, wenn es nach innen zeigt
            let vol: f64 = part.iter().map(|&x| dot(self.p[self.t[x][0]], cross(self.p[self.t[x][1]], self.p[self.t[x][2]]))).sum();
            if vol < 0.0 {
                for &x in &part {
                    let r = self.t[x];
                    self.t[x] = [r[0], r[2], r[1]];
                    turned[x] = !turned[x];
                }
            }
        }
        // Hohlräume: ein Stück, das ganz in einem anderen liegt, zeigt nach innen
        self.cavities(&mut turned);
        turned.iter().filter(|x| **x).count()
    }
    fn parts(&self) -> Vec<Vec<usize>> {
        let mut root: Vec<usize> = (0..self.p.len()).collect();
        fn find(r: &mut [usize], mut i: usize) -> usize {
            while r[i] != i {
                r[i] = r[r[i]];
                i = r[i];
            }
            i
        }
        for q in &self.t {
            let (a, b, c) = (find(&mut root, q[0]), find(&mut root, q[1]), find(&mut root, q[2]));
            root[b] = a;
            let c = find(&mut root, c);
            root[c] = a;
        }
        let mut by: HashMap<usize, usize> = HashMap::new();
        let mut out: Vec<Vec<usize>> = vec![];
        for (i, q) in self.t.iter().enumerate() {
            let r = find(&mut root, q[0]);
            let k = *by.entry(r).or_insert_with(|| {
                out.push(vec![]);
                out.len() - 1
            });
            out[k].push(i);
        }
        out
    }
    fn cavities(&mut self, turned: &mut [bool]) {
        let parts = self.parts();
        if parts.len() < 2 || parts.len() > 200 {
            return;
        }
        let meshes: Vec<Vec<T>> = parts.iter().map(|l| l.iter().map(|&i| [self.p[self.t[i][0]], self.p[self.t[i][1]], self.p[self.t[i][2]]]).collect()).collect();
        let b: Vec<(V, V)> = meshes.iter().map(|m| bounds(m)).collect();
        for i in 0..parts.len() {
            let mut inside = 0;
            for j in 0..parts.len() {
                if i == j || (0..3).any(|k| b[i].0[k] < b[j].0[k] || b[i].1[k] > b[j].1[k]) {
                    continue;
                }
                let g = Columns::new(&meshes[j]);
                if g.inside(meshes[i][0][0]) {
                    inside += 1;
                }
            }
            if inside % 2 == 1 {
                for &x in &parts[i] {
                    let r = self.t[x];
                    self.t[x] = [r[0], r[2], r[1]];
                    turned[x] = !turned[x];
                }
            }
        }
    }
    /// offene Ränder als Ringe (Punktnummern); was sich nicht schließt, bleibt weg
    fn rings(&self) -> Vec<Vec<usize>> {
        let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
        let open = self.open();
        for (a, b) in &open {
            next.entry(*a).or_default().push(*b);
        }
        let mut out = vec![];
        for (a, _) in &open {
            while next.get(a).is_some_and(|l| !l.is_empty()) {
                let (mut ring, mut at) = (vec![*a], *a);
                let mut pos: HashMap<usize, usize> = HashMap::from([(*a, 0)]);
                loop {
                    let Some(n) = next.get_mut(&at).and_then(|l| l.pop()) else {
                        break;
                    };
                    if let Some(&k) = pos.get(&n) {
                        // Schleife gefunden: abtrennen
                        let lp: Vec<usize> = ring[k..].to_vec();
                        for x in &lp {
                            pos.remove(x);
                        }
                        ring.truncate(k);
                        if lp.len() > 2 {
                            out.push(lp);
                        }
                        if ring.is_empty() {
                            break;
                        }
                        ring.push(n);
                        pos.insert(n, k);
                        at = n;
                        continue;
                    }
                    pos.insert(n, ring.len());
                    ring.push(n);
                    at = n;
                }
            }
        }
        out
    }
}
/// Vieleck (konvex oder mit Punkten auf den Kanten) in Dreiecke: jeweils die Ecke mit dem besten Winkel abschneiden
fn fan(p: &[V], ring: &[usize]) -> Vec<[usize; 3]> {
    let mut r = ring.to_vec();
    let n: V = {
        let mut s = [0.0; 3];
        for i in 1..r.len() - 1 {
            s = add(s, cross(sub(p[r[i]], p[r[0]]), sub(p[r[i + 1]], p[r[0]])));
        }
        unit(s)
    };
    let mut out = vec![];
    while r.len() > 3 {
        let k = r.len();
        let mut best = (f64::NEG_INFINITY, usize::MAX);
        for i in 0..k {
            let (a, b, c) = (p[r[(i + k - 1) % k]], p[r[i]], p[r[(i + 1) % k]]);
            let ar = dot(cross(sub(b, a), sub(c, a)), n);
            if ar <= 1e-12 {
                continue;
            }
            // liegt eine andere Ecke im Dreieck?
            let hit = (0..k).any(|j| {
                if j == i || j == (i + k - 1) % k || j == (i + 1) % k {
                    return false;
                }
                let q = p[r[j]];
                let s = |u: V, v: V| dot(cross(sub(v, u), sub(q, u)), n);
                s(a, b) >= -1e-12 && s(b, c) >= -1e-12 && s(c, a) >= -1e-12 && len(sub(q, a)) > 1e-9 && len(sub(q, b)) > 1e-9 && len(sub(q, c)) > 1e-9
            });
            if hit {
                continue;
            }
            let per = len(sub(b, a)) + len(sub(c, b)) + len(sub(a, c));
            let score = ar / (per * per);
            if score > best.0 {
                best = (score, i);
            }
        }
        let i = if best.1 == usize::MAX { 1 } else { best.1 };
        out.push([r[(i + k - 1) % k], r[i], r[(i + 1) % k]]);
        r.remove(i);
    }
    out.push([r[0], r[1], r[2]]);
    out
}

// =====================================================================
// 2. PRÜFEN UND REPARIEREN
// =====================================================================

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Check {
    pub triangles: usize,
    /// offene Kanten (0 = dicht)
    pub open: usize,
    /// Löcher (geschlossene offene Ränder)
    pub holes: usize,
    /// Kanten mit mehr als zwei Dreiecken
    pub crowded: usize,
    /// benachbarte Dreiecke, die verschieden herum liegen
    pub flipped: usize,
    /// Dreiecke ohne Fläche oder doppelt
    pub bad: usize,
    /// getrennte Stücke
    pub parts: usize,
    pub volume: f64,
}
impl Check {
    pub fn clean(&self) -> bool {
        self.open == 0 && self.crowded == 0 && self.flipped == 0 && self.bad == 0
    }
}
pub fn check(tris: &[T]) -> Check {
    let n = net(tris, FINE);
    let e = n.edges();
    let mut dir: HashMap<(usize, usize), usize> = HashMap::new();
    for q in &n.t {
        for k in 0..3 {
            *dir.entry((q[k], q[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    Check {
        triangles: tris.len(),
        open: e.values().filter(|l| l.len() == 1).count(),
        holes: {
            let mut m = Net { w: n.w, p: n.p.clone(), t: n.t.clone() };
            m.orient();
            m.rings().len()
        },
        crowded: e.values().filter(|l| l.len() > 2).count(),
        flipped: e.iter().filter(|(k, l)| l.len() == 2 && dir.get(*k).copied().unwrap_or(0) == 2).count() + e.iter().filter(|(k, l)| l.len() == 2 && !dir.contains_key(*k)).count(),
        bad: tris.len() - n.t.len(),
        parts: n.parts().len(),
        volume: volume(tris),
    }
}

/// Ring aus Punkten mit Dreiecken füllen (in seiner eigenen Ebene)
fn fill(p: &[V], ring: &[usize]) -> Vec<[usize; 3]> {
    let k = ring.len();
    let mut n = [0.0; 3];
    for i in 0..k {
        let (a, b) = (p[ring[i]], p[ring[(i + 1) % k]]);
        n = add(n, cross(a, b));
    }
    let n = unit(n);
    if len(n) < 0.5 {
        return fan(p, ring);
    }
    let (u, v) = basis(n);
    let flat: Vec<f64> = ring.iter().flat_map(|&i| [dot(p[i], u), dot(p[i], v)]).collect();
    let t = earcut(&flat, &[], 2);
    if t.len() < 3 {
        return fan(p, ring);
    }
    // earcut lässt die Drehrichtung offen – nach dem Ring richten
    let dir: f64 = t
        .chunks_exact(3)
        .map(|c| dot(cross(sub(p[ring[c[1]]], p[ring[c[0]]]), sub(p[ring[c[2]]], p[ring[c[0]]])), n))
        .sum();
    t.chunks_exact(3).map(|c| if dir >= 0.0 { [ring[c[0]], ring[c[1]], ring[c[2]]] } else { [ring[c[0]], ring[c[2]], ring[c[1]]] }).collect()
}
/// zwei Richtungen quer zu n, rechtshändig (u × v = n)
fn basis(n: V) -> (V, V) {
    let a = if n[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(sub(a, mul(n, dot(a, n))));
    (u, cross(n, u))
}

/// Reparieren: verschweißen, kaputte Dreiecke weg, Drehrichtung, Löcher zu. Antwort: neues Modell und was noch offen ist
pub fn repair(tris: &[T]) -> Vec<T> {
    let mut n = net(tris, WELD);
    n.t_points();
    // Kanten mit mehr als zwei Dreiecken: lose Dreiecke (zwei offene Kanten) an solchen Kanten weg
    for _ in 0..3 {
        let e = n.edges();
        let drop: Vec<usize> = (0..n.t.len())
            .filter(|&i| {
                let q = n.t[i];
                let c: Vec<usize> = (0..3).map(|k| e[&(q[k].min(q[(k + 1) % 3]), q[k].max(q[(k + 1) % 3]))].len()).collect();
                c.iter().any(|x| *x > 2) && c.iter().filter(|x| **x == 1).count() >= 1
            })
            .collect();
        if drop.is_empty() {
            break;
        }
        let mut i = 0;
        n.t.retain(|_| {
            i += 1;
            !drop.contains(&(i - 1))
        });
    }
    n.orient();
    for ring in n.rings() {
        let f = fill(&n.p, &ring);
        n.t.extend(f);
    }
    n.t.retain(|q| q[0] != q[1] && q[1] != q[2] && q[0] != q[2]);
    n.orient();
    n.tris()
}

// =====================================================================
// 3. IN ZWEI TEILE SCHNEIDEN (mit Deckel)
// =====================================================================

/// Schnitt bei Achse = Höhe. Antwort: (Teil unterhalb, Teil oberhalb), beide geschlossen
pub fn cut(tris: &[T], axis: usize, at: f64) -> (Vec<T>, Vec<T>) {
    // Punkte fast auf der Ebene genau auf die Ebene legen
    let snap = |p: V| {
        let mut p = p;
        if (p[axis] - at).abs() < 1e-6 {
            p[axis] = at;
        }
        p
    };
    let (mut low, mut high) = (vec![], vec![]);
    for t in tris {
        let t = [snap(t[0]), snap(t[1]), snap(t[2])];
        let d: Vec<f64> = t.iter().map(|p| p[axis] - at).collect();
        if d.iter().all(|x| *x == 0.0) {
            // liegt in der Ebene: gehört dem Teil, dessen Außenseite es ist
            if normal(&t)[axis] > 0.0 {
                low.push(t);
            } else {
                high.push(t);
            }
            continue;
        }
        for (side, out) in [(-1.0, &mut low), (1.0, &mut high)] {
            let mut poly: Vec<V> = vec![];
            for i in 0..3 {
                let (a, b, da, db) = (t[i], t[(i + 1) % 3], d[i] * side, d[(i + 1) % 3] * side);
                if da >= 0.0 {
                    poly.push(a);
                }
                if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                    // immer vom selben Ende aus rechnen: beide Nachbarn bekommen denselben Punkt
                    let (p, q, dp, dq) = if (a[0], a[1], a[2]) < (b[0], b[1], b[2]) { (a, b, da, db) } else { (b, a, db, da) };
                    let mut x = add(p, mul(sub(q, p), dp / (dp - dq)));
                    x[axis] = at;
                    poly.push(x);
                }
            }
            if poly.len() > 2 && poly.iter().any(|p| p[axis] != at) {
                for i in 1..poly.len() - 1 {
                    out.push([poly[0], poly[i], poly[i + 1]]);
                }
            }
        }
    }
    (cap(low, axis, at, 1.0), cap(high, axis, at, -1.0))
}
/// Deckel auf die Schnittfläche: offene Ränder in der Ebene mit Löchern füllen; side = Richtung nach außen
fn cap(tris: Vec<T>, axis: usize, at: f64, side: f64) -> Vec<T> {
    if tris.is_empty() {
        return tris;
    }
    let mut n = net(&tris, FINE);
    n.t_points();
    let on = |p: V| (p[axis] - at).abs() < WELD * 2.0;
    let rings: Vec<Vec<usize>> = n.rings().into_iter().filter(|r| r.iter().all(|&i| on(n.p[i]))).collect();
    if rings.is_empty() {
        return n.tris();
    }
    let mut nn = [0.0; 3];
    nn[axis] = side;
    let (u, v) = basis(nn);
    let flat = |r: &[usize]| -> Vec<[f64; 2]> { r.iter().map(|&i| [dot(n.p[i], u), dot(n.p[i], v)]).collect() };
    let area = |p: &[[f64; 2]]| -> f64 { (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum::<f64>() / 2.0 };
    let inside = |q: [f64; 2], p: &[[f64; 2]]| crate::polyoffset::point_in_poly(q[0], q[1], p);
    let loops: Vec<(Vec<usize>, Vec<[f64; 2]>, f64)> = rings
        .into_iter()
        .map(|r| {
            let f = flat(&r);
            let a = area(&f);
            (r, f, a)
        })
        .filter(|x| x.2.abs() > 1e-9)
        .collect();
    // Tiefe der Verschachtelung: gerade = Fläche, ungerade = Loch
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&j| j != i && loops[j].2.abs() > loops[i].2.abs() && inside(loops[i].1[0], &loops[j].1)).count()).collect();
    let mut add_t: Vec<[usize; 3]> = vec![];
    for i in 0..loops.len() {
        if depth[i] % 2 == 1 {
            continue;
        }
        let holes: Vec<usize> = (0..loops.len()).filter(|&j| depth[j] == depth[i] + 1 && loops[j].2.abs() < loops[i].2.abs() && inside(loops[j].1[0], &loops[i].1)).collect();
        let (mut data, mut ids, mut starts): (Vec<f64>, Vec<usize>, Vec<usize>) = (vec![], vec![], vec![]);
        for (k, &j) in std::iter::once(&i).chain(&holes).enumerate() {
            if k > 0 {
                starts.push(ids.len());
            }
            data.extend(loops[j].1.iter().flatten());
            ids.extend(&loops[j].0);
        }
        for c in earcut(&data, &starts, 2).chunks_exact(3) {
            let t = [ids[c[0]], ids[c[1]], ids[c[2]]];
            let d = dot(cross(sub(n.p[t[1]], n.p[t[0]]), sub(n.p[t[2]], n.p[t[0]])), nn);
            add_t.push(if d >= 0.0 { t } else { [t[0], t[2], t[1]] });
        }
    }
    n.t.extend(add_t);
    n.tris()
}

// =====================================================================
// 4. VERBINDEN, ABZIEHEN, SCHNITTMENGE
// =====================================================================

/// Dreiecke nach x/y in Spalten: Strahl nach oben prüft nur wenige
pub struct Columns<'a> {
    t: &'a [T],
    x0: f64,
    y0: f64,
    c: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
    boxes: Vec<(V, V)>,
}
impl<'a> Columns<'a> {
    pub fn new(t: &'a [T]) -> Columns<'a> {
        let (lo, hi) = bounds(t);
        let (w, h) = ((hi[0] - lo[0]).max(1e-6), (hi[1] - lo[1]).max(1e-6));
        let n = ((t.len() as f64).sqrt().ceil()).clamp(1.0, 256.0);
        let c = (w.max(h) / n).max(1e-6);
        let (nx, ny) = ((w / c).ceil() as usize + 1, (h / c).ceil() as usize + 1);
        let mut cells = vec![vec![]; nx * ny];
        let mut boxes = Vec::with_capacity(t.len());
        for (i, x) in t.iter().enumerate() {
            let b = bounds(std::slice::from_ref(x));
            let at = |v: f64, o: f64, n: usize| (((v - o) / c).floor().max(0.0) as usize).min(n - 1);
            for iy in at(b.0[1], lo[1], ny)..=at(b.1[1], lo[1], ny) {
                for ix in at(b.0[0], lo[0], nx)..=at(b.1[0], lo[0], nx) {
                    cells[iy * nx + ix].push(i as u32);
                }
            }
            boxes.push(b);
        }
        Columns { t, x0: lo[0], y0: lo[1], c, nx, ny, cells, boxes }
    }
    fn cell(&self, x: f64, y: f64) -> Option<&[u32]> {
        let (i, j) = (((x - self.x0) / self.c).floor(), ((y - self.y0) / self.c).floor());
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.ny).then(|| self.cells[j as usize * self.nx + i as usize].as_slice())
    }
    /// Punkt im Körper? Strahl nach oben (leicht versetzt), drei Versuche, Mehrheit
    pub fn inside(&self, p: V) -> bool {
        let mut yes = 0;
        for s in [[1.13e-5, 0.71e-5], [-0.93e-5, 1.37e-5], [0.57e-5, -1.61e-5]] {
            let (x, y) = (p[0] + s[0], p[1] + s[1]);
            let mut n = 0;
            for &i in self.cell(x, y).unwrap_or(&[]) {
                let t = &self.t[i as usize];
                let e = |a: V, b: V| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
                let (w0, w1, w2) = (e(t[1], t[2]), e(t[2], t[0]), e(t[0], t[1]));
                if !((w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0) || (w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0)) {
                    continue;
                }
                let sum = w0 + w1 + w2;
                if sum.abs() < 1e-18 {
                    continue;
                }
                let z = (w0 * t[0][2] + w1 * t[1][2] + w2 * t[2][2]) / sum;
                if z > p[2] {
                    n += 1;
                }
            }
            yes += n % 2;
        }
        yes >= 2
    }
    /// Dreiecke, deren Kasten diesen Kasten berührt
    fn near(&self, b: &(V, V), seen: &mut [u32], stamp: u32, out: &mut Vec<u32>) {
        let pad = 1e-6;
        let at = |v: f64, o: f64, n: usize| (((v - o) / self.c).floor().max(0.0) as usize).min(n - 1);
        if b.1[0] < self.x0 - pad || b.1[1] < self.y0 - pad || b.0[0] > self.x0 + self.c * self.nx as f64 + pad || b.0[1] > self.y0 + self.c * self.ny as f64 + pad {
            return;
        }
        for iy in at(b.0[1] - pad, self.y0, self.ny)..=at(b.1[1] + pad, self.y0, self.ny) {
            for ix in at(b.0[0] - pad, self.x0, self.nx)..=at(b.1[0] + pad, self.x0, self.nx) {
                for &i in &self.cells[iy * self.nx + ix] {
                    if seen[i as usize] == stamp {
                        continue;
                    }
                    seen[i as usize] = stamp;
                    let q = &self.boxes[i as usize];
                    if (0..3).all(|k| q.0[k] <= b.1[k] + pad && q.1[k] >= b.0[k] - pad) {
                        out.push(i);
                    }
                }
            }
        }
    }
}

/// Strecke, an der sich zwei Dreiecke schneiden (None = keine Berührung längs einer Strecke)
fn meet(a: &T, na: V, b: &T, nb: V) -> Option<(V, V)> {
    let ea = len(na);
    let eb = len(nb);
    let db: Vec<f64> = b.iter().map(|p| dot(sub(*p, a[0]), na) / ea).collect();
    if db.iter().all(|d| *d > EPS) || db.iter().all(|d| *d < -EPS) {
        return None;
    }
    let da: Vec<f64> = a.iter().map(|p| dot(sub(*p, b[0]), nb) / eb).collect();
    if da.iter().all(|d| *d > EPS) || da.iter().all(|d| *d < -EPS) {
        return None;
    }
    let dir = cross(mul(na, 1.0 / ea), mul(nb, 1.0 / eb));
    let l = len(dir);
    if l < 1e-9 {
        return None;
    }
    let dir = mul(dir, 1.0 / l);
    let span = |t: &T, d: &[f64]| -> Option<(f64, f64, V, V)> {
        let mut pts: Vec<V> = vec![];
        for i in 0..3 {
            let j = (i + 1) % 3;
            if d[i].abs() <= EPS {
                pts.push(t[i]);
            }
            if (d[i] > EPS && d[j] < -EPS) || (d[i] < -EPS && d[j] > EPS) {
                pts.push(add(t[i], mul(sub(t[j], t[i]), d[i] / (d[i] - d[j]))));
            }
        }
        let mut lo: Option<(f64, V)> = None;
        let mut hi: Option<(f64, V)> = None;
        for p in pts {
            let s = dot(p, dir);
            if lo.is_none_or(|x| s < x.0) {
                lo = Some((s, p));
            }
            if hi.is_none_or(|x| s > x.0) {
                hi = Some((s, p));
            }
        }
        Some((lo?.0, hi?.0, lo?.1, hi?.1))
    };
    let (x, y) = (span(a, &da)?, span(b, &db)?);
    let (lo, hi) = (if x.0 > y.0 { (x.0, x.2) } else { (y.0, y.2) }, if x.1 < y.1 { (x.1, x.3) } else { (y.1, y.3) });
    (hi.0 - lo.0 > EPS).then_some((lo.1, hi.1))
}

/// ein Dreieck an den Strecken teilen (nur die Stücke, durch die eine Strecke wirklich läuft)
fn split(t: &T, n: V, segs: &[(V, V)]) -> Vec<Vec<V>> {
    let n = unit(n);
    let mut parts: Vec<Vec<V>> = vec![t.to_vec()];
    for (a, b) in segs {
        let dir = sub(*b, *a);
        let l = len(dir);
        if l < EPS {
            continue;
        }
        let dir = mul(dir, 1.0 / l);
        // Normale der Trennlinie in der Ebene des Dreiecks
        let m = cross(n, dir);
        let mut next = Vec::with_capacity(parts.len() + 1);
        for poly in parts {
            let d: Vec<f64> = poly.iter().map(|p| dot(sub(*p, *a), m)).collect();
            let (hi, lo) = (d.iter().copied().fold(f64::NEG_INFINITY, f64::max), d.iter().copied().fold(f64::INFINITY, f64::min));
            if hi <= EPS || lo >= -EPS {
                next.push(poly);
                continue;
            }
            // wo die Linie das Stück durchquert – läuft die Strecke dort hindurch?
            let mut cuts: Vec<f64> = vec![];
            let k = poly.len();
            for i in 0..k {
                let (p, q, dp, dq) = (poly[i], poly[(i + 1) % k], d[i], d[(i + 1) % k]);
                if dp.abs() <= EPS {
                    cuts.push(dot(sub(p, *a), dir));
                } else if (dp > 0.0) != (dq > 0.0) && dq.abs() > EPS {
                    cuts.push(dot(sub(add(p, mul(sub(q, p), dp / (dp - dq))), *a), dir));
                }
            }
            let (c0, c1) = (cuts.iter().copied().fold(f64::INFINITY, f64::min), cuts.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            if c1.min(l) - c0.max(0.0) <= EPS {
                next.push(poly);
                continue;
            }
            for side in [1.0, -1.0] {
                let mut out: Vec<V> = vec![];
                for i in 0..k {
                    let j = (i + 1) % k;
                    let (dp, dq) = (d[i] * side, d[j] * side);
                    let on = |x: f64| x.abs() <= EPS;
                    if dp > 0.0 || on(dp) {
                        out.push(poly[i]);
                    }
                    if !on(dp) && !on(dq) && (dp > 0.0) != (dq > 0.0) {
                        out.push(add(poly[i], mul(sub(poly[j], poly[i]), d[i] / (d[i] - d[j]))));
                    }
                }
                if out.len() > 2 {
                    next.push(out);
                }
            }
        }
        parts = next;
    }
    parts
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Join,
    Cut,
    Common,
}
impl Op {
    pub fn parse(s: &str) -> Option<Op> {
        match s {
            "join" => Some(Op::Join),
            "cut" => Some(Op::Cut),
            "common" => Some(Op::Common),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Where {
    In,
    Out,
    /// auf der Oberfläche, gleiche Richtung
    Same,
    /// auf der Oberfläche, Gegenrichtung
    Against,
}

/// alle Dreiecke von `a`, an `b` geteilt, mit ihrer Lage zu `b`
fn pieces(a: &[T], b: &Columns, out: &mut Vec<(T, Where)>) {
    let mut seen = vec![0u32; b.t.len()];
    let mut near = vec![];
    let nb: Vec<V> = b.t.iter().map(normal).collect();
    for (i, t) in a.iter().enumerate() {
        let n = normal(t);
        if len(n) < 1e-12 {
            continue;
        }
        near.clear();
        b.near(&bounds(std::slice::from_ref(t)), &mut seen, i as u32 + 1, &mut near);
        let un = unit(n);
        let mut segs: Vec<(V, V)> = vec![];
        let mut flat: Vec<u32> = vec![];
        for &j in &near {
            let (x, nx) = (&b.t[j as usize], nb[j as usize]);
            if len(nx) < 1e-12 {
                continue;
            }
            // in derselben Ebene: dessen Kanten teilen das Dreieck
            if x.iter().all(|p| dot(sub(*p, t[0]), un).abs() < 1e-6) {
                flat.push(j);
                for k in 0..3 {
                    segs.push((x[k], x[(k + 1) % 3]));
                }
            } else if let Some(s) = meet(t, n, x, nx) {
                segs.push(s);
            }
        }
        for poly in split(t, n, &segs) {
            let mut c = [0.0; 3];
            for p in &poly {
                c = add(c, *p);
            }
            let c = mul(c, 1.0 / poly.len() as f64);
            let on = flat.iter().find(|&&j| {
                let x = &b.t[j as usize];
                let m = unit(nb[j as usize]);
                let s = |u: V, v: V| dot(cross(sub(v, u), sub(c, u)), m);
                s(x[0], x[1]) >= -1e-9 && s(x[1], x[2]) >= -1e-9 && s(x[2], x[0]) >= -1e-9
            });
            let w = match on {
                Some(&j) if dot(nb[j as usize], n) > 0.0 => Where::Same,
                Some(_) => Where::Against,
                None if b.inside(c) => Where::In,
                None => Where::Out,
            };
            for k in 1..poly.len() - 1 {
                out.push(([poly[0], poly[k], poly[k + 1]], w));
            }
        }
    }
}

/// Zwei geschlossene Modelle verrechnen (beide mit Dreiecken nach außen, siehe repair)
pub fn boolean(a: &[T], b: &[T], op: Op) -> Vec<T> {
    if a.is_empty() || b.is_empty() {
        return match op {
            Op::Join => [a, b].concat(),
            Op::Cut => a.to_vec(),
            Op::Common => vec![],
        };
    }
    let (ca, cb) = (Columns::new(a), Columns::new(b));
    let (mut pa, mut pb) = (vec![], vec![]);
    pieces(a, &cb, &mut pa);
    pieces(b, &ca, &mut pb);
    let mut out: Vec<T> = vec![];
    for (t, w) in pa {
        let keep = match op {
            Op::Join => matches!(w, Where::Out | Where::Same),
            Op::Cut => matches!(w, Where::Out | Where::Against),
            Op::Common => matches!(w, Where::In | Where::Same),
        };
        if keep {
            out.push(t);
        }
    }
    for (t, w) in pb {
        match (op, w) {
            (Op::Join, Where::Out) | (Op::Common, Where::In) => out.push(t),
            (Op::Cut, Where::In) => out.push([t[0], t[2], t[1]]),
            _ => {}
        }
    }
    // Stücke benachbarter Dreiecke passen an den Kanten wieder zusammen
    let mut n = net(&out, FINE);
    n.t_points();
    n.tris()
}

// =====================================================================
// 5. LAGE UND EINFACHE KÖRPER
// =====================================================================

/// um 90° drehen: Achse 0/1/2, Vierteldrehungen (gegen den Uhrzeigersinn)
pub fn turn(tris: &mut [T], axis: usize, quarters: i32) {
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    for p in tris.iter_mut().flatten() {
        for _ in 0..quarters.rem_euclid(4) {
            let (a, b) = (p[i], p[j]);
            p[i] = -b;
            p[j] = a;
        }
    }
}
/// um einen beliebigen Winkel drehen (Grad), um die Mitte
pub fn rotate(tris: &mut [T], axis: usize, deg: f64) {
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let (lo, hi) = bounds(tris);
    let (ci, cj) = ((lo[i] + hi[i]) / 2.0, (lo[j] + hi[j]) / 2.0);
    let (s, c) = deg.to_radians().sin_cos();
    for p in tris.iter_mut().flatten() {
        let (a, b) = (p[i] - ci, p[j] - cj);
        p[i] = ci + a * c - b * s;
        p[j] = cj + a * s + b * c;
    }
}
/// spiegeln (Dreiecke bleiben nach außen gerichtet)
pub fn mirror(tris: &mut [T], axis: usize) {
    for t in tris.iter_mut() {
        for p in t.iter_mut() {
            p[axis] = -p[axis];
        }
        t.swap(1, 2);
    }
}
pub fn shift(tris: &mut [T], by: V) {
    for p in tris.iter_mut().flatten() {
        *p = add(*p, by);
    }
}
/// linke untere vordere Ecke auf 0
pub fn to_origin(tris: &mut [T]) {
    if tris.is_empty() {
        return;
    }
    let (lo, _) = bounds(tris);
    shift(tris, mul(lo, -1.0));
}

/// Körper, Mitte unten bei 0/0/0: box (a × b × h), cyl (Ø a, Höhe h), cone (Ø a unten, spitz), ball (Ø a)
pub fn body(kind: &str, a: f64, b: f64, h: f64) -> Vec<T> {
    let ok = |v: f64| v.is_finite() && v > 0.0;
    if !ok(a) || (kind == "box" && !ok(b)) || (kind != "ball" && !ok(h)) {
        return vec![];
    }
    let r = a / 2.0;
    let seg = ((r.sqrt() * 24.0).round() as usize).clamp(32, 160);
    let ring = |r: f64, z: f64| -> Vec<V> {
        (0..seg)
            .map(|i| {
                let w = i as f64 * std::f64::consts::TAU / seg as f64;
                [r * w.cos(), r * w.sin(), z]
            })
            .collect()
    };
    let mut t: Vec<T> = vec![];
    match kind {
        "box" => {
            let (x, y) = (a / 2.0, b / 2.0);
            let c = |i: usize| -> V { [if i & 1 == 0 { -x } else { x }, if i & 2 == 0 { -y } else { y }, if i & 4 == 0 { 0.0 } else { h }] };
            for q in [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
                t.push([c(q[0]), c(q[1]), c(q[2])]);
            }
        }
        "cyl" | "cone" => {
            let lo = ring(r, 0.0);
            let hi = ring(r, h);
            for i in 0..seg {
                let j = (i + 1) % seg;
                t.push([[0.0, 0.0, 0.0], lo[j], lo[i]]);
                if kind == "cone" {
                    t.push([lo[i], lo[j], [0.0, 0.0, h]]);
                } else {
                    t.push([lo[i], lo[j], hi[j]]);
                    t.push([lo[i], hi[j], hi[i]]);
                    t.push([[0.0, 0.0, h], hi[i], hi[j]]);
                }
            }
        }
        "ball" => {
            let rows = seg / 2;
            let at = |k: usize| -> Vec<V> {
                let w = std::f64::consts::PI * (k as f64 / rows as f64) - std::f64::consts::FRAC_PI_2;
                ring(r * w.cos(), r + r * w.sin())
            };
            for k in 0..rows {
                let (lo, hi) = (at(k), at(k + 1));
                for i in 0..seg {
                    let j = (i + 1) % seg;
                    if k > 0 {
                        t.push([lo[i], lo[j], hi[j]]);
                    } else {
                        t.push([[0.0, 0.0, 0.0], hi[j], hi[i]]);
                        continue;
                    }
                    if k < rows - 1 {
                        t.push([lo[i], hi[j], hi[i]]);
                    } else {
                        let n = t.len() - 1;
                        t[n] = [lo[i], lo[j], [0.0, 0.0, 2.0 * r]];
                    }
                }
            }
        }
        _ => {}
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(x: f64, y: f64, z: f64, a: f64, b: f64, c: f64) -> Vec<T> {
        let mut t = body("box", a, b, c);
        shift(&mut t, [x + a / 2.0, y + b / 2.0, z]);
        t
    }
    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn bodies_are_closed_and_point_outwards() {
        for (k, want) in [("box", 2000.0), ("cyl", std::f64::consts::PI * 25.0 * 10.0), ("cone", std::f64::consts::PI * 25.0 * 10.0 / 3.0), ("ball", 4.0 / 3.0 * std::f64::consts::PI * 125.0)] {
            let t = body(k, 10.0, 20.0, 10.0);
            let c = check(&t);
            assert!(c.clean(), "{k}: {c:?}");
            assert_eq!(c.parts, 1, "{k}");
            assert!(near(c.volume, want, want * 0.01), "{k}: {} / {want}", c.volume);
        }
        assert!(body("box", 10.0, 0.0, 10.0).is_empty());
        assert!(body("cyl", -1.0, 1.0, 1.0).is_empty());
    }

    #[test]
    fn repair_closes_holes_and_turns_triangles() {
        let mut t = body("cyl", 20.0, 0.0, 10.0);
        // ganzer Deckel weg, ein paar verdreht, eins doppelt
        let before = volume(&t);
        t.retain(|x| !x.iter().all(|p| p[2] == 10.0));
        t[0].swap(0, 1);
        t[5].swap(0, 1);
        let d = t[8];
        t.push(d);
        let c = check(&t);
        assert!(c.holes == 1 && c.open > 0 && c.flipped > 0 && c.bad == 1, "{c:?}");
        let r = repair(&t);
        let c = check(&r);
        assert!(c.clean(), "{c:?}");
        assert!(near(c.volume, before, 1e-3));
        // alles nach innen gedreht
        let mut inv = body("box", 10.0, 10.0, 10.0);
        inv.iter_mut().for_each(|t| t.swap(1, 2));
        assert!(near(volume(&repair(&inv)), 1000.0, 1e-6));
    }

    #[test]
    fn repair_keeps_a_cavity() {
        // Würfel mit hohlem Würfel innen
        let mut t = bx(0.0, 0.0, 0.0, 20.0, 20.0, 20.0);
        t.extend(bx(5.0, 5.0, 5.0, 10.0, 10.0, 10.0));
        let r = repair(&t);
        assert!(near(volume(&r), 8000.0 - 1000.0, 1e-6));
    }

    #[test]
    fn repair_splits_edges_with_points_on_them() {
        // Deckel aus zwei Dreiecken, Seiten oben in der Mitte geteilt: T-Stoß
        let mut t = bx(0.0, 0.0, 0.0, 10.0, 10.0, 10.0);
        let i = t.iter().position(|x| x.iter().all(|p| p[1] == 0.0) && x.iter().filter(|p| p[2] == 10.0).count() == 2).unwrap();
        let x = t.remove(i);
        let k = (0..3).find(|&k| x[k][2] == 10.0 && x[(k + 1) % 3][2] == 10.0).unwrap();
        let (a, b, c) = (x[k], x[(k + 1) % 3], x[(k + 2) % 3]);
        let m = mul(add(a, b), 0.5);
        t.push([a, m, c]);
        t.push([m, b, c]);
        assert!(check(&t).open > 0);
        let r = repair(&t);
        assert!(check(&r).clean(), "{:?}", check(&r));
        assert!(near(volume(&r), 1000.0, 1e-6));
    }

    #[test]
    fn cut_gives_two_closed_parts() {
        let t = body("ball", 20.0, 0.0, 0.0);
        let (lo, hi) = cut(&t, 2, 10.0);
        for p in [&lo, &hi] {
            assert!(check(p).clean(), "{:?}", check(p));
            assert!(near(volume(p), volume(&t) / 2.0, 1e-6));
        }
        // schief durch die Ecken eines Quaders und mit Loch: Rohr quer geschnitten
        let tube = boolean(&body("cyl", 20.0, 0.0, 30.0), &{
            let mut b = body("cyl", 10.0, 0.0, 40.0);
            shift(&mut b, [0.0, 0.0, -5.0]);
            b
        }, Op::Cut);
        let (lo, hi) = cut(&tube, 2, 12.0);
        assert!(check(&lo).clean(), "{:?}", check(&lo));
        assert!(check(&hi).clean(), "{:?}", check(&hi));
        assert!(near(volume(&lo) / volume(&tube), 0.4, 1e-6));
        // längs: zwei getrennte Flächen
        let (lo, hi) = cut(&tube, 0, 0.0);
        assert!(check(&lo).clean(), "{:?}", check(&lo));
        assert!(near(volume(&lo), volume(&hi), 1e-3));
        // Schnitt daneben
        assert!(cut(&t, 2, 50.0).1.is_empty());
    }

    #[test]
    fn boxes_join_cut_and_common() {
        let a = bx(0.0, 0.0, 0.0, 20.0, 20.0, 20.0);
        let b = bx(10.0, 5.0, 5.0, 20.0, 10.0, 10.0);
        for (op, want) in [(Op::Join, 8000.0 + 1000.0), (Op::Cut, 8000.0 - 1000.0), (Op::Common, 1000.0)] {
            let r = boolean(&a, &b, op);
            let c = check(&r);
            assert!(c.clean(), "{op:?} {c:?}");
            assert!(near(c.volume, want, 1e-3), "{op:?}: {}", c.volume);
        }
    }

    #[test]
    fn faces_in_one_plane() {
        // beide stehen auf dem Boden: Bodenflächen liegen aufeinander
        let a = bx(0.0, 0.0, 0.0, 20.0, 20.0, 10.0);
        let b = bx(10.0, 5.0, 0.0, 20.0, 10.0, 15.0);
        for (op, want) in [(Op::Join, 4000.0 + 3000.0 - 1000.0), (Op::Cut, 3000.0), (Op::Common, 1000.0)] {
            let r = boolean(&a, &b, op);
            let c = check(&r);
            assert!(c.clean(), "{op:?} {c:?}");
            assert!(near(c.volume, want, 1e-3), "{op:?}: {}", c.volume);
        }
        // Seite an Seite: zwei Quader werden einer
        let r = boolean(&bx(0.0, 0.0, 0.0, 10.0, 10.0, 10.0), &bx(10.0, 0.0, 0.0, 10.0, 10.0, 10.0), Op::Join);
        assert!(near(volume(&r), 2000.0, 1e-3));
        assert!(check(&r).clean(), "{:?}", check(&r));
        // genau gleich
        let r = boolean(&a, &a.clone(), Op::Join);
        assert!(near(volume(&r), 4000.0, 1e-3));
        assert!(boolean(&a, &a.clone(), Op::Cut).is_empty());
    }

    #[test]
    fn a_hole_through_a_block() {
        let a = bx(0.0, 0.0, 0.0, 40.0, 40.0, 10.0);
        let mut b = body("cyl", 12.0, 0.0, 30.0);
        shift(&mut b, [20.0, 20.0, -10.0]);
        let v = volume(&body("cyl", 12.0, 0.0, 10.0));
        let r = boolean(&a, &b, Op::Cut);
        let c = check(&r);
        assert!(c.clean(), "{c:?}");
        assert!(near(c.volume, 16000.0 - v, 1e-2), "{}", c.volume);
        // Kugel in Kugel
        let s = body("ball", 30.0, 0.0, 0.0);
        let mut s2 = body("ball", 20.0, 0.0, 0.0);
        shift(&mut s2, [11.3, 2.7, 4.1]);
        let (j, d, k) = (boolean(&s, &s2, Op::Join), boolean(&s, &s2, Op::Cut), boolean(&s, &s2, Op::Common));
        assert!(near(volume(&j), volume(&s) + volume(&s2) - volume(&k), 0.5));
        assert!(near(volume(&d), volume(&s) - volume(&k), 0.5));
        for r in [&j, &d, &k] {
            let c = check(&repair(r));
            assert!(c.open == 0 && c.flipped == 0, "{c:?}");
        }
    }

    #[test]
    fn apart_and_inside() {
        let a = bx(0.0, 0.0, 0.0, 10.0, 10.0, 10.0);
        let far = bx(50.0, 0.0, 0.0, 10.0, 10.0, 10.0);
        assert!(near(volume(&boolean(&a, &far, Op::Join)), 2000.0, 1e-6));
        assert!(near(volume(&boolean(&a, &far, Op::Cut)), 1000.0, 1e-6));
        assert!(boolean(&a, &far, Op::Common).is_empty());
        let small = bx(3.0, 3.0, 3.0, 4.0, 4.0, 4.0);
        assert!(near(volume(&boolean(&a, &small, Op::Join)), 1000.0, 1e-6));
        assert!(near(volume(&boolean(&a, &small, Op::Cut)), 1000.0 - 64.0, 1e-6));
    }

    #[test]
    fn moving_keeps_the_volume() {
        let mut t = bx(1.0, 2.0, 3.0, 10.0, 20.0, 30.0);
        turn(&mut t, 0, 1);
        let (lo, hi) = bounds(&t);
        assert!(near(hi[1] - lo[1], 30.0, 1e-9) && near(hi[2] - lo[2], 20.0, 1e-9));
        mirror(&mut t, 2);
        assert!(near(volume(&t), 6000.0, 1e-6));
        rotate(&mut t, 2, 45.0);
        assert!(near(volume(&t), 6000.0, 1e-6));
        to_origin(&mut t);
        assert!(bounds(&t).0.iter().all(|v| v.abs() < 1e-9));
        let b = stl(&t);
        assert_eq!(b.len(), 84 + 50 * t.len());
    }
}
