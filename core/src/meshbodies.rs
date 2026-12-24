//! MEHRERE KÖRPER IN EINER DATEI – gehört zu stlslice.rs.
//!
//! Viele Modelle bestehen aus Körpern, die nur ineinander geschoben und nicht verbunden sind (Arm im Rumpf, Flosse im
//! Fisch). Beim Schneiden gibt jeder Körper seinen eigenen Umriss. Wer nur zählt, in wie vielen Umrissen ein Punkt liegt,
//! hält die Überlappung für ein Loch. Deshalb hier zwei Schritte:
//!
//! 1. `shells`: Welches Dreieck gehört zu welchem Körper, und welcher Körper ist in Wahrheit ein Hohlraum (nach innen
//!    gedreht und ganz in einem anderen)? Einmal je Modell.
//! 2. `join`: Überdecken sich auf einer Höhe zwei Umrisse, die beide Material sind, werden sie zu einem vereint.
//!
//! Ohne Überdeckung sagt `join` „nichts zu tun“ (None), der Schnitt bleibt dann Punkt für Punkt wie immer. Körper, die sich
//! nur berühren, bleiben getrennt: Das können auch Teile sein, die genau aneinander passen sollen.

use crate::meshfix::{Columns, T};
use crate::polyclip::{self, Multi, Op, Poly};
use crate::stlslice::{remove_duplicates, signed_area, simplify_closed, Loop, Pt, SIMPLIFY_TOL};

/// So breit (mm, im Mittel) muss eine Überdeckung mindestens sein; darunter ist es Rechenrauschen an einer Berührung
const MIN_WIDTH: f64 = 0.005;
/// So tief (mm) in einem anderen Umriss ist eine Ecke sicher kein Rechenrauschen
const DEEP: f64 = 0.05;
/// Nummer für alle undichten Stücke zusammen
pub const POOL: u32 = u32::MAX;
/// höchstens so viele Körper (die größten) werden als Hülle um andere geprüft
const MAX_HULLS: usize = 200;

// =====================================================================
// 1. KÖRPER IM MODELL
// =====================================================================

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shell {
    /// dicht: an jeder Kante gleich viele Dreiecke in beide Richtungen
    pub closed: bool,
    /// Dreiecke mit verschiedener Drehrichtung: innen und außen sind daran nicht zu erkennen
    pub twisted: bool,
    /// Hohlraum in diesem Körper (POOL = in den undichten Stücken)
    pub void_in: Option<u32>,
}
#[derive(Default, Debug)]
pub struct Shells {
    /// Körper je Dreieck; leer = alles ein Körper
    of: Vec<u32>,
    pub list: Vec<Shell>,
}
impl Shells {
    pub fn of(&self, tri: usize) -> u32 {
        self.of.get(tri).copied().unwrap_or(0)
    }
    pub fn get(&self, s: u32) -> Shell {
        self.list.get(s as usize).copied().unwrap_or_default()
    }
}

fn find(r: &mut [u32], mut i: u32) -> u32 {
    while r[i as usize] != i {
        r[i as usize] = r[r[i as usize] as usize];
        i = r[i as usize];
    }
    i
}
fn unite(r: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(r, a), find(r, b));
    // die kleinere Nummer bleibt: Körper in der Reihenfolge der Datei
    if a < b {
        r[b as usize] = a;
    } else {
        r[a as usize] = b;
    }
}

/// Körper finden: Dreiecke hängen über gemeinsame Kanten zusammen. Liegen an einer Kante mehr als zwei (zwei Körper mit
/// derselben Kante), gehören die zusammen, die in der Datei in derselben Reihenfolge kommen
pub fn shells(x: &[f64], y: &[f64], z: &[f64], tris: &[u32]) -> Shells {
    let n = tris.len() / 3;
    // Halbkanten nach der kleineren Ecke in Fächer legen (Nummer = Dreieck · 3 + Seite)
    let ends = |h: u32| -> (u32, u32) {
        let (t, k) = (h as usize / 3, h as usize % 3);
        (tris[t * 3 + k], tris[t * 3 + (k + 1) % 3])
    };
    let flat = |t: usize| tris[t * 3] == tris[t * 3 + 1] || tris[t * 3 + 1] == tris[t * 3 + 2] || tris[t * 3] == tris[t * 3 + 2];
    let mut start = vec![0u32; x.len() + 1];
    for t in (0..n).filter(|&t| !flat(t)) {
        for k in 0..3 {
            let (a, b) = ends((t * 3 + k) as u32);
            start[a.min(b) as usize + 1] += 1;
        }
    }
    for i in 0..x.len() {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut half = vec![0u32; start[x.len()] as usize];
    for t in (0..n).filter(|&t| !flat(t)) {
        for k in 0..3 {
            let h = (t * 3 + k) as u32;
            let (a, b) = ends(h);
            let at = &mut fill[a.min(b) as usize];
            half[*at as usize] = h;
            *at += 1;
        }
    }
    drop(fill);
    let mut root: Vec<u32> = (0..n as u32).collect();
    // Dreiecke an einer offenen oder verdrehten Kante; die Eigenschaft geht danach an den ganzen Körper
    let (mut leaky, mut twisted): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
    let (mut fwd, mut bwd): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
    for v in 0..x.len() {
        let l = &mut half[start[v] as usize..start[v + 1] as usize];
        let other = |h: u32| {
            let (a, b) = ends(h);
            a.max(b)
        };
        l.sort_unstable_by_key(|&h| (other(h), h));
        let mut i = 0;
        while i < l.len() {
            let mut j = i + 1;
            while j < l.len() && other(l[j]) == other(l[i]) {
                j += 1;
            }
            fwd.clear();
            bwd.clear();
            for &h in &l[i..j] {
                if ends(h).0 as usize == v {
                    fwd.push(h / 3);
                } else {
                    bwd.push(h / 3);
                }
            }
            if fwd.len() == bwd.len() {
                for (a, b) in fwd.iter().zip(&bwd) {
                    unite(&mut root, *a, *b);
                }
            } else {
                let first = l[i] / 3;
                for &h in &l[i + 1..j] {
                    unite(&mut root, first, h / 3);
                }
                if (j - i) % 2 == 1 {
                    leaky.push(first);
                } else {
                    twisted.push(first);
                }
            }
            i = j;
        }
    }
    drop(half);
    // fortlaufende Nummern
    let mut no = vec![POOL; n];
    let mut list: Vec<Shell> = vec![];
    let mut of = vec![0u32; n];
    for t in 0..n {
        if flat(t) {
            continue;
        }
        let r = find(&mut root, t as u32) as usize;
        if no[r] == POOL {
            no[r] = list.len() as u32;
            list.push(Shell { closed: true, ..Default::default() });
        }
        of[t] = no[r];
    }
    for t in leaky {
        list[of[t as usize] as usize].closed = false;
    }
    let mut turns = vec![0usize; list.len()];
    for t in twisted {
        list[of[t as usize] as usize].twisted = true;
        turns[of[t as usize] as usize] += 1;
    }
    if list.len() < 2 {
        return Shells { of: vec![], list };
    }
    let mut out = Shells { of, list };
    voids(&mut out, &turns, x, y, z, tris);
    out
}

/// Hohlräume finden: Ein Körper, der ganz in einem andersherum gedrehten liegt, ist das Gegenteil von diesem (Hohlraum im
/// Material, Material im Hohlraum). Ein andersherum gedrehter Körper, um den nichts liegt, ist einfach falsch herum
/// gespeichert (gespiegelte Teile) und trotzdem Material. `turns` = verdrehte Kanten je Körper
fn voids(s: &mut Shells, turns: &[usize], x: &[f64], y: &[f64], z: &[f64], tris: &[u32]) {
    let p = |i: u32| [x[i as usize], y[i as usize], z[i as usize]];
    let k = s.list.len();
    // die undichten Stücke zusammen bekommen den letzten Platz
    let slot = |t: usize| {
        let b = s.of[t] as usize;
        if s.list[b].closed {
            b
        } else {
            k
        }
    };
    let n = tris.len() / 3;
    let mut vol = vec![0.0f64; k + 1];
    let mut lo = vec![[f64::INFINITY; 3]; k + 1];
    let mut hi = vec![[f64::NEG_INFINITY; 3]; k + 1];
    let mut count = vec![0usize; k + 1];
    for t in 0..n {
        let b = slot(t);
        let c = [p(tris[t * 3]), p(tris[t * 3 + 1]), p(tris[t * 3 + 2])];
        for q in &c {
            for a in 0..3 {
                lo[b][a] = lo[b][a].min(q[a]);
                hi[b][a] = hi[b][a].max(q[a]);
            }
        }
        count[b] += 1;
    }
    // Rauminhalt um die eigene Mitte: so stören einzelne fehlende oder verdrehte Dreiecke kaum
    for t in 0..n {
        let b = slot(t);
        let d = [0, 1, 2].map(|c| {
            let q = p(tris[t * 3 + c]);
            [0, 1, 2].map(|a| q[a] - (lo[b][a] + hi[b][a]) / 2.0)
        });
        vol[b] += (d[0][0] * (d[1][1] * d[2][2] - d[1][2] * d[2][1]) - d[0][1] * (d[1][0] * d[2][2] - d[1][2] * d[2][0]) + d[0][2] * (d[1][0] * d[2][1] - d[1][1] * d[2][0])) / 6.0;
    }
    // Drehrichtung: 0 = nicht zu erkennen
    let dir = |b: usize| -> i32 {
        if b < k && turns[b] * 20 > count[b] || vol[b] == 0.0 {
            0
        } else if vol[b] > 0.0 {
            1
        } else {
            -1
        }
    };
    let used: Vec<usize> = (0..=k).filter(|&b| count[b] > 0 && (b == k || s.list[b].closed)).collect();
    // alle gleich herum: jeder Körper ist Material
    if used.iter().all(|&b| dir(b) == 1) || used.iter().all(|&b| dir(b) == -1) {
        return;
    }
    let mut order = used.clone();
    order.sort_by(|&a, &b| vol[b].abs().total_cmp(&vol[a].abs()));
    // Hüllen um jeden Körper, von der weitesten zur engsten, und ob jeder geprüfte Punkt darin liegt
    let mut around: Vec<Vec<(usize, bool)>> = vec![vec![]; k + 1];
    // Dreiecke je Körper (nur für die, die als Hülle gebraucht werden)
    let mut start = vec![0usize; k + 2];
    for t in 0..n {
        start[slot(t) + 1] += 1;
    }
    for b in 0..=k {
        start[b + 1] += start[b];
    }
    let mut fill = start.clone();
    let mut by = vec![0u32; n];
    for t in 0..n {
        let b = slot(t);
        by[fill[b]] = t as u32;
        fill[b] += 1;
    }
    let tri = |t: u32| -> T { [p(tris[t as usize * 3]), p(tris[t as usize * 3 + 1]), p(tris[t as usize * 3 + 2])] };
    for (i, &h) in order.iter().enumerate().take(MAX_HULLS) {
        let pad = (0..3).map(|a| hi[h][a] - lo[h][a]).fold(0.0, f64::max) * 1e-6;
        let inner: Vec<usize> = order[i + 1..].iter().copied().filter(|&b| b != k && vol[b].abs() < vol[h].abs() && (0..3).all(|a| lo[b][a] >= lo[h][a] - pad && hi[b][a] <= hi[h][a] + pad)).collect();
        if inner.is_empty() {
            continue;
        }
        let mesh: Vec<T> = by[start[h]..start[h + 1]].iter().map(|&t| tri(t)).collect();
        let c = Columns::new(&mesh);
        for b in inner {
            // Mitte und Ecken vieler Dreiecke, ein wenig in den Körper hinein: Hohlräume dürfen bündig an einer
            // Außenfläche enden
            let l = &by[start[b]..start[b + 1]];
            let step = (l.len() / 200).max(1);
            let deep = (0..3).map(|a| hi[b][a] - lo[b][a]).fold(0.0, f64::max) * 1e-4 * dir(b) as f64;
            let (mut yes, mut all) = (0, 0);
            for &t in l.iter().step_by(step) {
                let q = tri(t);
                let (d, e) = ([0, 1, 2].map(|a| q[1][a] - q[0][a]), [0, 1, 2].map(|a| q[2][a] - q[0][a]));
                let n = [d[1] * e[2] - d[2] * e[1], d[2] * e[0] - d[0] * e[2], d[0] * e[1] - d[1] * e[0]];
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
                let m = [0, 1, 2].map(|a| (q[0][a] + q[1][a] + q[2][a]) / 3.0);
                for p in [m, q[0], q[1], q[2]] {
                    all += 1;
                    if c.inside([0, 1, 2].map(|a| p[a] + (m[a] - p[a]) * 0.02 - n[a] / len * deep)) {
                        yes += 1;
                    }
                }
            }
            // ein Hohlraum liegt ganz in seiner Hülle; ohne Drehrichtung oder mit undichter Hülle ist die Prüfung gröber
            let need = if dir(b) != 0 && h != k { 0.9 } else { 0.5 };
            if yes as f64 > need * all as f64 {
                around[b].push((h, yes == all));
            }
        }
    }
    // Hüllen kommen in `order` immer vor dem, was in ihnen liegt. Eine Hülle mit derselben Drehrichtung sagt nichts
    // (Material in Material), die engste andere entscheidet – am liebsten eine, in der er ganz liegt
    let mut void_in: Vec<Option<usize>> = vec![None; k + 1];
    for &b in &order {
        let says = |all: bool| around[b].iter().rev().find(|(h, full)| *full >= all && (dir(b) == 0 || dir(*h) != dir(b)));
        if let Some(&(h, _)) = says(true).or_else(|| says(false)) {
            void_in[b] = if void_in[h].is_none() { Some(h) } else { None };
        }
    }
    for b in 0..k {
        s.list[b].void_in = void_in[b].map(|h| if h < k { h as u32 } else { POOL });
    }
}

// =====================================================================
// 2. UMRISSE AUF EINER HÖHE
// =====================================================================

/// Kontur mit ihrer Herkunft
pub struct Line {
    pub line: Loop,
    /// Körper (POOL = undichte Stücke)
    pub shell: u32,
    /// Strecken, die mit dem Material links laufen, und solche mit dem Material rechts
    pub votes: (usize, usize),
}

/// +1 = Rand außen um Material, −1 = Rand um ein Loch, 0 = nicht zu erkennen
fn sense(l: &Line) -> f64 {
    let (a, b) = (l.votes.0 as f64, l.votes.1 as f64);
    let way = if a >= (a + b) * 0.9 {
        1.0
    } else if b >= (a + b) * 0.9 {
        -1.0
    } else {
        0.0
    };
    way * l.line.area.signum()
}

fn boxed(p: &[Pt]) -> [f64; 4] {
    p.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q.u), b[1].min(q.v), b[2].max(q.u), b[3].max(q.v)])
}
fn within(u: f64, v: f64, p: &[Pt]) -> bool {
    let mut inside = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[j]);
        if (a.v > v) != (b.v > v) && u < (b.u - a.u) * (v - a.v) / (b.v - a.v) + a.u {
            inside = !inside;
        }
        j = i;
    }
    inside
}
/// Liegt Kontur a in Kontur b? Mehrere Punkte, Mehrheit (einzelne dürfen genau auf dem Rand liegen)
fn encloses(b: &[Pt], bb: &[f64; 4], a: &[Pt], ab: &[f64; 4]) -> bool {
    const PAD: f64 = 1e-6;
    if ab[0] < bb[0] - PAD || ab[1] < bb[1] - PAD || ab[2] > bb[2] + PAD || ab[3] > bb[3] + PAD {
        return false;
    }
    let step = (a.len() / 7).max(1);
    let (mut yes, mut all) = (0, 0);
    for i in (0..a.len()).step_by(step) {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        all += 1;
        if within((p.u + q.u) / 2.0, (p.v + q.v) / 2.0, b) {
            yes += 1;
        }
    }
    yes * 2 > all
}

/// Ist der Punkt überall weiter als `d` von der Kontur entfernt?
fn far(q: Pt, p: &[Pt], d: f64) -> bool {
    (0..p.len()).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (x, y) = (b.u - a.u, b.v - a.v);
        let t = (((q.u - a.u) * x + (q.v - a.v) * y) / (x * x + y * y).max(1e-300)).clamp(0.0, 1.0);
        (q.u - a.u - t * x).hypot(q.v - a.v - t * y) > d
    })
}

/// Berühren oder kreuzen sich zwei Konturen?
fn touch(a: &[Pt], ab: &[f64; 4], b: &[Pt], bb: &[f64; 4]) -> bool {
    // nur Strecken im gemeinsamen Kasten, b nach dem linken Ende geordnet
    let cut = [ab[0].max(bb[0]), ab[1].max(bb[1]), ab[2].min(bb[2]), ab[3].min(bb[3])];
    let list = |p: &[Pt]| -> Vec<(Pt, Pt)> {
        (0..p.len())
            .map(|i| (p[i], p[(i + 1) % p.len()]))
            .filter(|(p, q)| p.u.max(q.u) >= cut[0] && p.u.min(q.u) <= cut[2] && p.v.max(q.v) >= cut[1] && p.v.min(q.v) <= cut[3])
            .map(|(p, q)| if p.u <= q.u { (p, q) } else { (q, p) })
            .collect()
    };
    let (sa, mut sb) = (list(a), list(b));
    sb.sort_by(|p, q| p.0.u.total_cmp(&q.0.u));
    let long = sb.iter().map(|s| s.1.u - s.0.u).fold(0.0, f64::max);
    let side = |p: Pt, q: Pt, r: Pt| polyclip::orient2d(p.u, p.v, q.u, q.v, r.u, r.v);
    for (p, q) in sa {
        let from = sb.partition_point(|s| s.0.u < p.u - long);
        for (r, s) in sb[from..].iter().take_while(|s| s.0.u <= q.u) {
            if s.u < p.u || r.v.max(s.v) < p.v.min(q.v) || r.v.min(s.v) > p.v.max(q.v) {
                continue;
            }
            if side(p, q, *r) * side(p, q, *s) <= 0.0 && side(*r, *s, p) * side(*r, *s, q) <= 0.0 {
                return true;
            }
        }
    }
    false
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    (0..r.len()).map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1]).sum::<f64>() / 2.0
}
fn ring_len(r: &[[f64; 2]]) -> f64 {
    (0..r.len()).map(|i| (r[i][0] - r[(i + 1) % r.len()][0]).hypot(r[i][1] - r[(i + 1) % r.len()][1])).sum()
}
fn poly_area(p: &Poly) -> f64 {
    p.iter().enumerate().map(|(i, r)| if i == 0 { ring_area(r).abs() } else { -ring_area(r).abs() }).sum()
}
fn multi_area(m: &Multi) -> f64 {
    m.iter().map(poly_area).sum()
}
/// Flächen verknüpfen. Fast deckungsgleiche Kanten bringen die Rechnung manchmal durcheinander (Fehler oder unmögliche
/// Fläche): dann noch einmal mit gerundeten Punkten
fn clip(op: Op, geoms: &[Multi], fits: impl Fn(f64) -> bool) -> Option<Multi> {
    for grid in [0.0, 1e-5, 1e-4, 1e-3] {
        let r = if grid == 0.0 {
            polyclip::run(op, geoms)
        } else {
            let near = |v: f64| (v / grid).round() * grid;
            let g: Vec<Multi> = geoms.iter().map(|m| m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [near(q[0]), near(q[1])]).collect()).collect()).collect()).collect();
            polyclip::run(op, &g)
        };
        if let Some(m) = r.ok().filter(|m| fits(multi_area(m))) {
            return Some(m);
        }
    }
    None
}

/// Umriss mit Material innen und den Löchern darin
struct Area {
    outer: usize,
    holes: Vec<usize>,
}

/// Umrisse, die sich überdecken und beide Material sind, zu einem vereinen. None = nichts zu tun; mit `always` kommen auch
/// dann die Umrisse zurück (je Körper einzeln)
pub fn join(mut lines: Vec<Line>, shells: &Shells, always: bool) -> Option<Vec<Loop>> {
    lines.retain(|l| l.line.closed);
    let bx: Vec<[f64; 4]> = lines.iter().map(|l| boxed(&l.line.points)).collect();
    let inside = |a: usize, b: usize| encloses(&lines[b].line.points, &bx[b], &lines[a].line.points, &bx[a]);
    let area = |i: usize| lines[i].line.area.abs();
    // --- Material oder Loch? (die undichten Stücke zuletzt: sie dürfen auf die anderen schauen) ---
    let mut by: Vec<usize> = (0..lines.len()).collect();
    by.sort_by_key(|&i| lines[i].shell);
    let mut solid = vec![true; lines.len()];
    for own in by.chunk_by(|&a, &b| lines[a].shell == lines[b].shell) {
        let id = lines[own[0]].shell;
        let sh = shells.get(id);
        // nach außen gedreht ist die Summe der Flächen positiv; sonst sind alle andersherum
        let sum: f64 = own.iter().map(|&i| sense(&lines[i]) * area(i)).sum();
        let clear = !sh.twisted && sum != 0.0 && own.iter().all(|&i| sense(&lines[i]) != 0.0);
        if clear {
            own.iter().for_each(|&i| solid[i] = sense(&lines[i]) * sum > 0.0);
        }
        if id == POOL {
            // undichte Stücke: nur glauben, wenn um jedes Loch auch Material liegt, sonst zählen wie immer
            if !clear || own.iter().any(|&i| !solid[i] && !(0..lines.len()).any(|j| j != i && solid[j] && inside(i, j))) {
                own.iter().for_each(|&i| solid[i] = (0..lines.len()).filter(|&j| j != i && area(j) >= area(i) && inside(i, j)).count() % 2 == 0);
            }
            continue;
        }
        if !clear {
            own.iter().for_each(|&i| solid[i] = own.iter().filter(|&&j| j != i && area(j) >= area(i) && inside(i, j)).count() % 2 == 0);
        }
        if sh.void_in.is_some() {
            own.iter().for_each(|&i| solid[i] = !solid[i]);
        }
    }
    // --- Paare, deren Kästen sich überdecken ---
    let mut outs: Vec<usize> = (0..lines.len()).filter(|&i| solid[i]).collect();
    if outs.len() < 2 && !always {
        return None;
    }
    let pairs_of = |outs: &[usize]| -> Vec<(usize, usize)> {
        let mut l: Vec<usize> = (0..outs.len()).collect();
        l.sort_by(|&a, &b| bx[outs[a]][0].total_cmp(&bx[outs[b]][0]));
        let mut pairs = vec![];
        for (n, &a) in l.iter().enumerate() {
            let p = bx[outs[a]];
            for &b in l[n + 1..].iter().take_while(|&&b| bx[outs[b]][0] < p[2]) {
                let q = bx[outs[b]];
                if q[1] < p[3] && p[1] < q[3] {
                    pairs.push((a.min(b), a.max(b)));
                }
            }
        }
        pairs.sort_unstable();
        pairs
    };
    if pairs_of(&outs).is_empty() && !always {
        return None;
    }
    // --- jedes Loch in den kleinsten Umriss, zu dem es gehört ---
    let mut holes: Vec<(usize, usize)> = vec![];
    for i in 0..lines.len() {
        if solid[i] {
            continue;
        }
        let own = lines[i].shell;
        let hull = shells.get(own).void_in.filter(|_| own != POOL).unwrap_or(own);
        let best = |only: bool| outs.iter().copied().filter(|&o| (!only || lines[o].shell == hull) && area(o) >= area(i) && inside(i, o)).min_by(|&a, &b| area(a).total_cmp(&area(b)));
        match best(true).or_else(|| best(false)) {
            Some(o) => holes.push((o, i)),
            None => solid[i] = true,
        }
    }
    outs = (0..lines.len()).filter(|&i| solid[i]).collect();
    let mut areas: Vec<Area> = outs.iter().map(|&o| Area { outer: o, holes: vec![] }).collect();
    for (o, i) in holes {
        if let Ok(k) = outs.binary_search(&o) {
            areas[k].holes.push(i);
        }
    }
    // --- wer überdeckt wen? ---
    let pts = |i: usize| &lines[i].line.points;
    let ring = |i: usize| -> Vec<[f64; 2]> { pts(i).iter().map(|p| [p.u, p.v]).collect() };
    let poly = |a: &Area| -> Poly { std::iter::once(a.outer).chain(a.holes.iter().copied()).map(ring).collect() };
    let rims = |a: &Area| -> Vec<usize> { std::iter::once(a.outer).chain(a.holes.iter().copied()).collect() };
    // Schnell zu sehen: Eine Ecke von a liegt deutlich in b
    let reaches = |a: &Area, b: &Area| -> bool {
        let bb = &bx[b.outer];
        let deep = |q: &Pt| rims(b).iter().all(|&i| far(*q, pts(i), DEEP));
        pts(a.outer).iter().filter(|q| q.u > bb[0] && q.u < bb[2] && q.v > bb[1] && q.v < bb[3]).take(64).any(|q| within(q.u, q.v, pts(b.outer)) && !b.holes.iter().any(|&h| within(q.u, q.v, pts(h))) && deep(q))
    };
    let covers = |a: &Area, b: &Area| -> bool {
        if rims(a).iter().any(|&i| rims(b).iter().any(|&j| touch(pts(i), &bx[i], pts(j), &bx[j]))) {
            if reaches(a, b) || reaches(b, a) {
                return true;
            }
            let most = poly_area(&poly(a)).min(poly_area(&poly(b)));
            // geht die Rechnung gar nicht auf, gilt die Kreuzung
            return clip(Op::Intersection, &[vec![poly(a)], vec![poly(b)]], |s| s <= most * 1.001 + 1e-3)
                .is_none_or(|m| m.iter().any(|p| 2.0 * poly_area(p) > MIN_WIDTH * p.iter().map(|r| ring_len(r)).sum::<f64>() && poly_area(p) > 1e-4));
        }
        // ohne Berührung liegt einer ganz im anderen oder daneben; ein Punkt sagt es
        let holds = |a: &Area, b: &Area| {
            let q = pts(b.outer)[0];
            within(q.u, q.v, pts(a.outer)) && !a.holes.iter().any(|&h| within(q.u, q.v, pts(h)))
        };
        holds(a, b) || holds(b, a)
    };
    let mut root: Vec<u32> = (0..areas.len() as u32).collect();
    let mut any = false;
    for (a, b) in pairs_of(&outs) {
        // was schon über andere zusammenhängt, muss nicht noch einmal geprüft werden
        if find(&mut root, a as u32) != find(&mut root, b as u32) && covers(&areas[a], &areas[b]) {
            unite(&mut root, a as u32, b as u32);
            any = true;
        }
    }
    if !any && !always {
        return None;
    }
    // --- vereinen ---
    let mut out: Vec<Loop> = vec![];
    let turned = |mut points: Vec<Pt>, is_hole: bool| -> Loop {
        let mut area = signed_area(&points);
        if (area > 0.0) == is_hole {
            points.reverse();
            area = -area;
        }
        Loop { points, closed: true, is_hole, area }
    };
    for k in 0..areas.len() {
        if find(&mut root, k as u32) != k as u32 {
            continue;
        }
        let group: Vec<usize> = (k..areas.len()).filter(|&i| find(&mut root, i as u32) == k as u32).collect();
        let list: Vec<Multi> = group.iter().map(|&i| vec![poly(&areas[i])]).collect();
        let (most, sum) = list.iter().map(multi_area).fold((0.0f64, 0.0), |s, a| (s.0.max(a), s.1 + a));
        let one = if group.len() > 1 { clip(Op::Union, &list, |s| s >= most * 0.999 - 1e-3 && s <= sum * 1.001 + 1e-3) } else { None };
        let Some(one) = one else {
            // allein (oder nicht zu verrechnen): so wie geschnitten
            for &i in &group {
                out.push(turned(pts(areas[i].outer).clone(), false));
                out.extend(areas[i].holes.iter().map(|&h| turned(pts(h).clone(), true)));
            }
            continue;
        };
        for p in &one {
            for (n, r) in p.iter().enumerate() {
                // Spalte, die nur aus Rechenrauschen bestehen, sind keine Löcher
                if n > 0 && 2.0 * ring_area(r).abs() < MIN_WIDTH * ring_len(r) {
                    continue;
                }
                let q: Vec<Pt> = r.iter().map(|q| Pt { u: q[0], v: q[1] }).collect();
                let q = simplify_closed(&remove_duplicates(&q, true), SIMPLIFY_TOL);
                if q.len() < 3 || signed_area(&q).abs() < 1e-4 {
                    if n == 0 {
                        break;
                    }
                    continue;
                }
                out.push(turned(q, n > 0));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meshfix::{body, bounds, mirror, pos_of, shift};
    use crate::stlslice::{slab_index, slice_mesh, view_coords, weld_mesh, Mesh, Slice, Welded};

    fn weld(t: &[T]) -> Welded {
        weld_mesh(&Mesh { positions: pos_of(t), min: [0.0; 3], max: [0.0; 3] })
    }
    fn cut(bodies: &[Vec<T>], view: &str, h: f64) -> Slice {
        let m = weld(&bodies.concat());
        let v = view_coords(&m, view).unwrap();
        slice_mesh(&m, &v, &slab_index(&m, &v), h)
    }
    /// Körper mit der linken unteren vorderen Ecke seines Kastens bei `at`
    fn put(kind: &str, at: [f64; 3], s: [f64; 3]) -> Vec<T> {
        let mut t = body(kind, s[0], s[1], s[2]);
        let (lo, _) = bounds(&t);
        shift(&mut t, [at[0] - lo[0], at[1] - lo[1], at[2] - lo[2]]);
        t
    }
    fn bx(at: [f64; 3], s: [f64; 3]) -> Vec<T> {
        put("box", at, s)
    }
    fn inside_out(mut t: Vec<T>) -> Vec<T> {
        t.iter_mut().for_each(|q| q.swap(1, 2));
        t
    }
    /// (Umrisse, Löcher, Fläche)
    fn sum(s: &Slice) -> (usize, usize, f64) {
        assert_eq!(s.open_count, 0);
        for l in &s.loops {
            assert_eq!(l.area > 0.0, !l.is_hole, "wrong way round");
        }
        (s.outer_count, s.hole_count, (s.loops.iter().map(|l| l.area).sum::<f64>() * 1e3).round() / 1e3)
    }

    #[test]
    fn overlapping_bodies_give_one_outline() {
        // seitlich ineinander: vorher war die Überlappung (und mehr) ein Loch
        let two = [bx([0.0; 3], [40.0, 20.0, 10.0]), bx([30.0, 5.0, 0.0], [40.0, 10.0, 10.0])];
        assert_eq!(sum(&cut(&two, "top", 4.3)), (1, 0, 1100.0));
        assert_eq!(sum(&cut(&two, "front", -8.0)), (1, 0, 700.0));
        // über Kreuz, ein Pfosten im Block, eine gemeinsame Ecke, zweimal derselbe Körper
        assert_eq!(sum(&cut(&[bx([0.0, 40.0, 0.0], [100.0, 10.0, 10.0]), bx([40.0, 0.0, 0.0], [10.0, 100.0, 10.0])], "top", 4.3)), (1, 0, 1900.0));
        let post = [bx([0.0; 3], [20.0, 20.0, 10.0]), bx([5.0, 5.0, 2.0], [5.0, 5.0, 30.0])];
        assert_eq!(sum(&cut(&post, "top", 4.3)), (1, 0, 400.0));
        assert_eq!(sum(&cut(&post, "top", 14.0)), (1, 0, 25.0));
        assert_eq!(sum(&cut(&[bx([0.0; 3], [20.0, 20.0, 10.0]), bx([0.0; 3], [10.0, 30.0, 10.0])], "top", 4.3)), (1, 0, 500.0));
        assert_eq!(sum(&cut(&[bx([0.0; 3], [20.0, 20.0, 10.0]), bx([0.0; 3], [20.0, 20.0, 10.0])], "top", 4.3)), (1, 0, 400.0));
        // vier Balken bilden einen Rahmen: das Fenster darin bleibt ein Loch
        let frame = [bx([0.0; 3], [50.0, 10.0, 10.0]), bx([0.0, 30.0, 0.0], [50.0, 10.0, 10.0]), bx([0.0; 3], [10.0, 40.0, 10.0]), bx([40.0, 0.0, 0.0], [10.0, 40.0, 10.0])];
        assert_eq!(sum(&cut(&frame, "top", 4.3)), (1, 1, 1400.0));
    }

    #[test]
    fn touching_bodies_stay_apart() {
        // genau aneinander: zwei Teile, die zusammenpassen
        assert_eq!(sum(&cut(&[bx([0.0; 3], [20.0, 20.0, 10.0]), bx([20.0, 0.0, 0.0], [20.0, 20.0, 10.0])], "top", 4.3)), (2, 0, 800.0));
        // nur eine senkrechte Kante gemeinsam: die Umrisse verketteten sich zu einer Acht, und beide waren weg
        for (a, b) in [([30.0, 20.0, 5.0], [30.0, 10.0, 5.0]), ([30.0, 10.0, 5.0], [30.0, 20.0, 5.0])] {
            let (sa, sb) = if a[1] > b[1] { ([10.0, 20.0, 10.0], [20.0, 10.0, 10.0]) } else { ([20.0, 10.0, 10.0], [10.0, 20.0, 10.0]) };
            assert_eq!(sum(&cut(&[bx(a, sa), bx(b, sb)], "top", 10.9)), (2, 0, 400.0));
        }
    }

    #[test]
    fn cavities_stay_cavities() {
        let shell = |s: f64| [bx([0.0; 3], [40.0; 3]), inside_out(bx([(40.0 - s) / 2.0; 3], [s; 3]))].concat();
        assert_eq!(sum(&cut(&[shell(20.0)], "top", 21.0)), (1, 1, 1200.0));
        // ein Klotz im Hohlraum, ohne die Wand zu berühren
        assert_eq!(sum(&cut(&[shell(20.0), bx([15.0; 3], [10.0; 3])], "top", 21.0)), (2, 1, 1300.0));
        // eine Stange quer durch: füllt nur ihren Teil
        assert_eq!(sum(&cut(&[shell(20.0), bx([-10.0, 15.0, 15.0], [60.0, 10.0, 10.0])], "top", 21.0)), (1, 2, 1600.0));
        // Hohlraum bis zur Außenfläche (Rohr aus zwei Körpern)
        let tube = [bx([0.0; 3], [40.0; 3]), inside_out(bx([10.0, 10.0, 0.0], [20.0, 20.0, 40.0]))];
        assert_eq!(sum(&cut(&tube, "top", 21.0)), (1, 1, 1200.0));
        // die ganze Datei andersherum gedreht: dasselbe
        assert_eq!(sum(&cut(&[inside_out(tube.concat())], "top", 21.0)), (1, 1, 1200.0));
    }

    #[test]
    fn a_mirrored_body_is_still_a_body() {
        // gespiegelt und dabei falsch herum gespeichert
        let mut arm = put("cyl", [0.0; 3], [12.0, 12.0, 30.0]);
        mirror(&mut arm, 0);
        let arm = inside_out(arm);
        let (lo, _) = bounds(&arm);
        let mut arm = arm;
        shift(&mut arm, [14.0 - lo[0], 4.0 - lo[1], -5.0 - lo[2]]);
        let whole = sum(&cut(&[bx([0.0; 3], [20.0, 20.0, 20.0]), arm], "top", 9.7));
        assert_eq!((whole.0, whole.1), (1, 0));
        assert!((whole.2 - (400.0 + std::f64::consts::PI * 18.0)).abs() < 1.0, "{whole:?}");
    }

    #[test]
    fn damaged_bodies_are_joined_too() {
        // ein Dreieck verdreht, eins fehlt (neben der Schnitthöhe)
        let mut a = put("ball", [0.0; 3], [30.0, 30.0, 30.0]);
        let b = put("ball", [18.0, 0.0, 0.0], [30.0, 30.0, 30.0]);
        let whole = sum(&cut(&[a.clone(), b.clone()], "top", 15.2));
        assert_eq!((whole.0, whole.1), (1, 0));
        a[3].swap(0, 1);
        assert_eq!(sum(&cut(&[a.clone(), b.clone()], "top", 15.2)), whole);
        a[3].swap(0, 1);
        a.remove(0);
        let r = sum(&cut(&[a, b], "top", 15.2));
        assert_eq!((r.0, r.1), (1, 0));
        assert!((r.2 - whole.2).abs() < 0.1, "{r:?} / {whole:?}");
    }

    /// Zufällige Klötze auf einem 5-mm-Raster: die Fläche lässt sich an den Kästchen abzählen
    #[test]
    fn random_blocks_have_the_right_area() {
        let mut seed = 88172645463325252u64;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n) as usize
        };
        for round in 0..1500 {
            let list: Vec<[usize; 6]> = (0..2 + next(5)).map(|_| [next(9), next(9), next(4), 1 + next(8), 1 + next(8), 1 + next(6)]).collect();
            let solid: Vec<Vec<T>> = list.iter().map(|b| bx([0, 1, 2].map(|k| b[k] as f64 * 5.0), [3, 4, 5].map(|k| b[k] as f64 * 5.0))).collect();
            let level = next(9);
            let mut want = 0;
            for x in 0..20 {
                for y in 0..20 {
                    want += list.iter().any(|b| (b[0]..b[0] + b[3]).contains(&x) && (b[1]..b[1] + b[4]).contains(&y) && (b[2]..b[2] + b[5]).contains(&level)) as usize * 25;
                }
            }
            assert_eq!(sum(&cut(&solid, "top", level as f64 * 5.0 + 2.1)).2, want as f64, "round {round}: {list:?} at {level}");
        }
    }
}
