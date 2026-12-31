//! KLEINE HELFER FÜR GENERATOREN AUS PLATTEN: Rechteck, Kreis, runde Ecken, Schlitze mit Platz für runde Fräser und
//! Flächen verbinden oder ausschneiden. Maße in mm, Y nach oben, Ringe geschlossen (erster Punkt = letzter).
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub type XY = [f64; 2];

pub fn closed(mut r: Vec<XY>) -> Vec<XY> {
    if let Some(f) = r.first().copied().filter(|f| r.last() != Some(f)) {
        r.push(f);
    }
    r
}
pub fn area_of(r: Vec<XY>) -> Multi {
    vec![vec![closed(r)]]
}
pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    area_of(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}
/// Punkte eines vollen Kreises: so viele, dass die Ecken höchstens 0,01 mm vom Bogen weg sind
pub fn steps(r: f64) -> usize {
    ((PI / (1.0 - 0.01 / r.max(0.1)).clamp(-1.0, 1.0).acos()).ceil() as usize).clamp(16, 360)
}
pub fn circle(c: XY, r: f64) -> Vec<XY> {
    let n = steps(r).div_ceil(4) * 4;
    (0..n).map(|i| 2.0 * PI * i as f64 / n as f64).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}
/// Rechteck mit runden Ecken (gegen den Uhrzeiger)
pub fn round_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Vec<XY> {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    if r < 1e-6 {
        return vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    }
    let n = steps(r).div_ceil(4);
    let mut out: Vec<XY> = vec![];
    for (k, c) in [[x1 - r, y0 + r], [x1 - r, y1 - r], [x0 + r, y1 - r], [x0 + r, y0 + r]].into_iter().enumerate() {
        out.extend((0..=n).map(|i| (k as f64 - 1.0 + i as f64 / n as f64) * PI / 2.0).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]));
    }
    // bei einem Halbkreis fallen Anfang und Ende zweier Bögen zusammen
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
    if out.len() > 1 && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-9 {
        out.pop();
    }
    out
}
/// Rechteck-Loch; mit `tool` (Fräser-Ø) reicht in jede Ecke mit `true` ein Kreis bis genau in die Ecke.
/// Ecken: unten links, unten rechts, oben rechts, oben links. Passt der Fräser nicht hinein, bleibt es ein Rechteck
pub fn slot(x0: f64, y0: f64, x1: f64, y1: f64, tool: f64, bones: [bool; 4]) -> Vec<XY> {
    let (w, h, r) = (x1 - x0, y1 - y0, tool / 2.0);
    let corner = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    if r <= 0.0 || tool > w.min(h) + 1e-6 {
        return corner.to_vec();
    }
    let a = r * std::f64::consts::FRAC_1_SQRT_2;
    // so weit läuft der Bogen neben der Ecke: 90°, auf einer kurzen Seite nur bis zu deren Mitte
    let part = |len: f64| if len >= 4.0 * a { PI / 2.0 } else { PI / 4.0 + ((len / 2.0 - a) / r).clamp(-1.0, 1.0).asin() };
    let n = steps(r).div_ceil(4).max(5);
    let mut out: Vec<XY> = vec![];
    for (k, q) in corner.iter().enumerate() {
        if !bones[k] {
            out.push(*q);
            continue;
        }
        let mid = PI * 1.25 + k as f64 * PI / 2.0;
        let c = [q[0] - (r * mid.cos()), q[1] - (r * mid.sin())];
        // vor der Ecke liegt die Seite davor (bei Ecke 0 die linke), danach die nächste
        let (before, after) = if k % 2 == 0 { (part(h), part(w)) } else { (part(w), part(h)) };
        for i in 0..=2 * n {
            let t = if i <= n { mid - before * (n - i) as f64 / n as f64 } else { mid + after * (i - n) as f64 / n as f64 };
            out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
        }
    }
    let same = |a: &XY, b: &XY| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    out.dedup_by(|a, b| same(a, b));
    if out.len() > 1 && same(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}
/// Ecken runden: nach außen stehende mit `out`, nach innen zeigende mit `inner`. Das größte Stück bleibt
pub fn soften(ring: &[XY], out: f64, inner: f64) -> Vec<XY> {
    let mut p = ring.to_vec();
    if p.len() > 1 && p[0] == p[p.len() - 1] {
        p.pop();
    }
    let mut step = |d: f64| {
        if d != 0.0 {
            if let Some(b) = offset_polygon(&p, d, 0.005).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())) {
                p = b;
            }
        }
    };
    step(-out);
    step(out + inner);
    step(-inner);
    crate::polyoffset::simplify_polygon(&p, 0.003)
}
/// Flächen-Rechnung wie `polyclip::run`; nur wenn sie abbricht, noch einmal mit winzig verschobenen Teilen
pub fn sure(op: Op, g: &[Multi]) -> Result<Multi, String> {
    match polyclip::run(op, g) {
        Err(e) if g.len() < 2 || g[0].is_empty() => Err(e),
        Err(_) => calc(op, g[0].clone(), &g[1..]),
        ok => ok,
    }
}
/// Rechnung mit Flächen; fast gleiche Punkte können sie abbrechen: dann mit um Zehntausendstel mm verschobenen Teilen
/// (jede Rechnung, die bisher ging, bleibt genau gleich)
fn calc(op: Op, a: Multi, b: &[Multi]) -> Result<Multi, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(a);
    }
    let mut last = Err(String::new());
    for k in 0..4 {
        let d = [k as f64 * 2.3e-4, k as f64 * 1.7e-4];
        let mut g = vec![a.clone()];
        g.extend(b.iter().map(|m| moved(m, d)));
        last = polyclip::run(op, &g);
        if last.is_ok() {
            return last;
        }
    }
    // zuletzt Teil für Teil, jedes notfalls noch etwas verschoben; dann beide auf ein grobes Raster gerundet (eine Kante, die auf
    // 280 mm nur 0,002 mm steigt, bringt die Rechnung sonst bei jeder Verschiebung durcheinander)
    let round = |m: &Multi, g: f64| -> Multi { m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| q.map(|v| (v / g).round() * g)).collect()).collect()).collect() };
    let mut m = a;
    for q in b {
        let near = (0..6).find_map(|k| polyclip::run(op, &[m.clone(), moved(q, [k as f64 * 3.1e-4, k as f64 * 1.3e-4])]).ok());
        m = near.or_else(|| [0.002, 0.005, 0.01, 0.02].into_iter().find_map(|g| polyclip::run(op, &[round(&m, g), round(q, g)]).ok())).ok_or_else(|| last.clone().unwrap_err())?;
    }
    Ok(m)
}
pub fn union(a: Multi, b: &[Multi]) -> Result<Multi, String> {
    calc(Op::Union, a, b)
}
pub fn cut(a: Multi, b: &[Multi]) -> Result<Multi, String> {
    calc(Op::Difference, a, b)
}
/// was beide Flächen gemeinsam haben
pub fn common(a: Multi, b: Multi) -> Result<Multi, String> {
    if b.is_empty() { Ok(b) } else { calc(Op::Intersection, a, &[b]) }
}
/// Streifen gleicher Breite entlang einer Linie mit geraden Enden
pub fn ribbon(p: &[XY], width: f64) -> Multi {
    let n = p.len();
    if n < 2 {
        return vec![];
    }
    let side = |s: f64| {
        (0..n).map(move |i| {
            let (a, b) = (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
            [p[i][0] - (b[1] - a[1]) / l * s, p[i][1] + (b[0] - a[0]) / l * s]
        })
    };
    area_of(side(width / -2.0).chain(side(width / 2.0).collect::<Vec<_>>().into_iter().rev()).collect())
}
/// Die dünnste Wand (mm, Stelle): vom Rand senkrecht ins Material bis zur Wand gegenüber, dazu von jeder Ecke einer Öffnung zum
/// nächsten Rand. Spitzen (Haken am g, Füßchen) zählen nicht: Dort laufen zwei Wände zusammen, es ist kein Steg
pub fn thinnest(m: &Multi) -> Option<(f64, XY)> {
    thin(m, true)
}
/// Kanten nach Feldern eines Rasters: so fragt ein kurzer Strahl nur die Kanten in seiner Nähe
struct Fields {
    at: XY,
    cell: f64,
    n: [usize; 2],
    list: Vec<Vec<u32>>,
}
impl Fields {
    fn new(edges: &[(XY, XY)], b: [f64; 4]) -> Self {
        let cell = ((b[2] - b[0]).max(b[3] - b[1]) / 64.0).max(1e-3);
        let n = [((b[2] - b[0]) / cell) as usize + 1, ((b[3] - b[1]) / cell) as usize + 1];
        let mut f = Self { at: [b[0], b[1]], cell, n, list: vec![vec![]; n[0] * n[1]] };
        for (i, (a, b)) in edges.iter().enumerate() {
            let r = f.range(*a, *b);
            for y in r[1]..=r[3] {
                for x in r[0]..=r[2] {
                    f.list[y * n[0] + x].push(i as u32);
                }
            }
        }
        f
    }
    /// Felder, die das Rechteck um a und b berührt: [x0, y0, x1, y1]
    fn range(&self, a: XY, b: XY) -> [usize; 4] {
        let k = |v: f64, i: usize| (((v - self.at[i]) / self.cell).max(0.0) as usize).min(self.n[i] - 1);
        [k(a[0].min(b[0]) - 1e-6, 0), k(a[1].min(b[1]) - 1e-6, 1), k(a[0].max(b[0]) + 1e-6, 0), k(a[1].max(b[1]) + 1e-6, 1)]
    }
}
/// Strahl von `q` in Richtung `n` gegen die Kante c–d: Entfernung bis zum Treffer
fn hit(q: XY, n: XY, c: XY, d: XY) -> Option<f64> {
    let e = [d[0] - c[0], d[1] - c[1]];
    let det = n[0] * e[1] - n[1] * e[0];
    if det.abs() < 1e-12 {
        return None;
    }
    let g = [c[0] - q[0], c[1] - q[1]];
    let t = (g[0] * e[1] - g[1] * e[0]) / det;
    let v = (g[0] * n[1] - g[1] * n[0]) / det;
    (t > 1e-6 && (0.0..1.0).contains(&v)).then_some(t)
}
/// `quick` = Abkürzungen, die am Ergebnis nichts ändern
fn thin(m: &Multi, quick: bool) -> Option<(f64, XY)> {
    let edges: Vec<(XY, XY)> = m.iter().flatten().flat_map(|r| r.windows(2).map(|w| (w[0], w[1]))).filter(|(a, b)| a != b).collect();
    let mut best: Option<(f64, XY)> = None;
    // große Teile gröber abtasten, jede Kante aber mindestens einmal
    let all = span(m);
    let step = ((all[2] - all[0]).hypot(all[3] - all[1]) / 600.0).max(1.5);
    let fields = (quick && edges.len() > 40).then(|| Fields::new(&edges, all));
    for (a, b) in &edges {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let k = (l / step).ceil().clamp(1.0, 400.0) as usize;
        for i in 0..k {
            let s = (i as f64 + 0.5) / k as f64 * l;
            let q = [a[0] + u[0] * s, a[1] + u[1] * s];
            // welche Seite Material ist, sagt die Zahl der Wände davor (gerade oder ungerade)
            for n in [[-u[1], u[0]], [u[1], -u[0]]] {
                // steht bis zur bisher dünnsten Stelle gar keine Wand im Weg, ist hier nichts zu finden
                if let (Some(f), Some(b)) = (&fields, best) {
                    let r = f.range(q, [q[0] + n[0] * b.0, q[1] + n[1] * b.0]);
                    let near = |i: &u32| hit(q, n, edges[*i as usize].0, edges[*i as usize].1).is_some_and(|t| t < b.0);
                    if (r[2] - r[0] + 1) * (r[3] - r[1] + 1) <= 64 && !(r[1]..=r[3]).any(|y| (r[0]..=r[2]).any(|x| f.list[y * f.n[0] + x].iter().any(near))) {
                        continue;
                    }
                }
                let (mut near, mut face, mut walls) = (f64::MAX, 0.0, 0);
                for (c, d) in &edges {
                    if let Some(t) = hit(q, n, *c, *d) {
                        let e = [d[0] - c[0], d[1] - c[1]];
                        walls += 1;
                        if t < near {
                            (near, face) = (t, (e[0] * u[0] + e[1] * u[1]).abs() / e[0].hypot(e[1]));
                        }
                    }
                }
                if walls % 2 == 1 && face > 0.966 && best.is_none_or(|b| near < b.0) {
                    best = Some((near, [q[0] + n[0] * near / 2.0, q[1] + n[1] * near / 2.0]));
                }
            }
        }
    }
    let ends = corners(m);
    for (v, cone) in &ends {
        let mut near: Option<(f64, XY)> = None;
        for (a, b) in &edges {
            // weiter weg als die bisher dünnste Stelle: zählt nicht
            let far = |r: f64| a[0].min(b[0]) > v[0] + r || a[0].max(b[0]) < v[0] - r || a[1].min(b[1]) > v[1] + r || a[1].max(b[1]) < v[1] - r;
            if quick && best.is_some_and(|b| far(b.0 + 1e-6)) {
                continue;
            }
            let e = [b[0] - a[0], b[1] - a[1]];
            let k = (((v[0] - a[0]) * e[0] + (v[1] - a[1]) * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
            let q = [a[0] + e[0] * k, a[1] + e[1] * k];
            let d = (q[0] - v[0]).hypot(q[1] - v[1]);
            if d < 1e-6 || near.is_some_and(|n| d >= n.0) || !faces(cone, [q[0] - v[0], q[1] - v[1]], d) {
                continue;
            }
            // Ecke gegen Ecke: Auch die andere muss herzeigen, sonst ist es nur die Spitze des Teils
            if (k == 0.0 || k == 1.0) && !ends.iter().any(|(w, c)| *w == q && faces(c, [v[0] - q[0], v[1] - q[1]], d)) {
                continue;
            }
            near = Some((d, [(v[0] + q[0]) / 2.0, (v[1] + q[1]) / 2.0]));
        }
        if let Some(n) = near.filter(|n| best.is_none_or(|b| n.0 < b.0)) {
            best = Some(n);
        }
    }
    best
}
/// Ecken, die ins Material ragen (Öffnungen, Kerben), mit den beiden Richtungen senkrecht ins Material
fn corners(m: &Multi) -> Vec<(XY, [XY; 2])> {
    let mut out = vec![];
    for p in m {
        for (i, r) in p.iter().enumerate() {
            let mut r: Vec<XY> = r.clone();
            r.dedup();
            if r.first() == r.last() {
                r.pop();
            }
            let n = r.len();
            // links vom Rand liegt das Material (+1) oder rechts (−1)
            let turn: f64 = (0..n).map(|k| r[k][0] * r[(k + 1) % n][1] - r[(k + 1) % n][0] * r[k][1]).sum();
            let side = if (turn > 0.0) == (i == 0) { 1.0 } else { -1.0 };
            for k in 0..n {
                let (a, v, b) = (r[(k + n - 1) % n], r[k], r[(k + 1) % n]);
                let into = |a: XY, b: XY| { let l = (b[0] - a[0]).hypot(b[1] - a[1]); [-(b[1] - a[1]) / l * side, (b[0] - a[0]) / l * side] };
                if ((v[0] - a[0]) * (b[1] - v[1]) - (v[1] - a[1]) * (b[0] - v[0])) * side < 0.0 {
                    out.push((v, [into(a, v), into(v, b)]));
                }
            }
        }
    }
    out
}
/// zeigt `d` (Länge `l`) zwischen die beiden Richtungen?
fn faces(cone: &[XY; 2], d: XY, l: f64) -> bool {
    let mid = [cone[0][0] + cone[1][0], cone[0][1] + cone[1][1]];
    let w = mid[0].hypot(mid[1]);
    w > 1e-6 && (d[0] * mid[0] + d[1] * mid[1]) / (l * w) >= (cone[0][0] * mid[0] + cone[0][1] * mid[1]) / w - 1e-6
}
/// Fläche ohne die Löcher in mm²
pub fn material(m: &Multi) -> f64 {
    m.iter().map(|p| p.iter().enumerate().map(|(i, r)| polygon_area(r).abs() * if i == 0 { 1.0 } else { -1.0 }).sum::<f64>()).sum()
}
/// winzige Schritte (vom Abrunden) weglassen, vor und zurück oder unter 0,02 mm, sonst ruckt die Maschine dort
pub fn tidy(p: Vec<XY>) -> Vec<XY> {
    tidy_by(p, 0.1)
}
/// … Haken vor und zurück bis zur Länge `hook`: große Umrisse haben auch etwas größere
pub fn tidy_by(p: Vec<XY>, hook: f64) -> Vec<XY> {
    let mut out: Vec<XY> = vec![];
    for q in p {
        while let [.., a, b] = out[..] {
            let (d, e) = ([b[0] - a[0], b[1] - a[1]], [q[0] - b[0], q[1] - b[1]]);
            if d[0] * e[0] + d[1] * e[1] < 0.0 && d[0].hypot(d[1]).min(e[0].hypot(e[1])) < hook {
                out.pop();
            } else {
                break;
            }
        }
        if out.last().is_none_or(|l| (l[0] - q[0]).hypot(l[1] - q[1]) > 0.02) {
            out.push(q);
        }
    }
    while out.len() > 3 && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) <= 0.02 {
        out.pop();
    }
    out
}
/// Vieleck mit einem eigenen Eckenradius je Punkt (0 = scharf); auf kurzen Kanten wird der Radius kleiner
pub fn filleted(p: &[(XY, f64)]) -> Vec<XY> {
    let n = p.len();
    let mut out: Vec<XY> = vec![];
    for i in 0..n {
        let (a, (v, r), b) = (p[(i + n - 1) % n].0, p[i], p[(i + 1) % n].0);
        let unit = |q: XY| { let l = (q[0] - v[0]).hypot(q[1] - v[1]).max(1e-12); ([(q[0] - v[0]) / l, (q[1] - v[1]) / l], l) };
        let ((e, le), (f, lf)) = (unit(a), unit(b));
        // halber Winkel zwischen den Kanten: so weit von der Ecke beginnt der Bogen
        let half = ((e[0] * f[0] + e[1] * f[1]).clamp(-1.0, 1.0)).acos() / 2.0;
        if r <= 0.0 || half > PI / 2.0 - 1e-3 || half < 1e-3 {
            out.push(v);
            continue;
        }
        let d = (r / half.tan()).min(0.49 * le.min(lf));
        let r = d * half.tan();
        let m = [e[0] + f[0], e[1] + f[1]];
        let l = m[0].hypot(m[1]);
        let c = [v[0] + m[0] / l * r / half.sin(), v[1] + m[1] / l * r / half.sin()];
        let from = [v[0] + e[0] * d - c[0], v[1] + e[1] * d - c[1]];
        let turn = (PI - 2.0 * half) * if e[0] * f[1] - e[1] * f[0] < 0.0 { 1.0 } else { -1.0 };
        let k = ((steps(r) as f64 * turn.abs() / (2.0 * PI)).ceil() as usize).max(3);
        out.extend((0..=k).map(|j| (turn * j as f64 / k as f64).sin_cos()).map(|(s, co)| [c[0] + from[0] * co - from[1] * s, c[1] + from[0] * s + from[1] * co]));
    }
    out
}
/// Ring um den Ursprung drehen (Bogenmaß), dann nach `at` schieben
pub fn turned(ring: Vec<XY>, a: f64, at: XY) -> Vec<XY> {
    let (s, c) = a.sin_cos();
    ring.into_iter().map(|q| [at[0] + q[0] * c - q[1] * s, at[1] + q[0] * s + q[1] * c]).collect()
}
/// links und rechts vertauscht, gespiegelt an x = `w` / 2; der Umlaufsinn bleibt
pub fn mirrored(m: &Multi, w: f64) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().rev().map(|q| [w - q[0], q[1]]).collect()).collect()).collect()
}
pub fn moved(m: &Multi, d: XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()).collect()).collect()
}
/// x0, y0, x1, y1
pub fn span(m: &Multi) -> [f64; 4] {
    m.iter().flatten().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
/// Nur, was hält: Spalten unter `gap` werden zugemacht, Stege unter `web` verschwinden, alle Ecken werden ein wenig rund. Das
/// größte Stück bleibt, und Löcher unter `hole` mm² werden gefüllt
pub fn sturdy(m: &Multi, web: f64, gap: f64, hole: f64) -> Result<Multi, String> {
    let step = |m: Multi, d: f64| shifted(&m, d);
    let big = |m: Multi| -> Multi { m.into_iter().max_by(|a, b| size(a).total_cmp(&size(b))).into_iter().collect() };
    // Erst zumachen (größer und wieder kleiner), dann dreimal öffnen (kleiner und wieder größer): zwei Rundungen, die sich gerade
    // noch berühren, lassen sonst eine schmale Taille stehen. Alle Maße vom Umriss aus gezählt. Kein Schritt nimmt genau zurück, was
    // der vorige gab: sonst fällt jeder Bogen auf einen Punkt zusammen, und die Rechnung wird langsam oder bricht ab
    let g = gap / 2.0;
    let e = (g / 2.0).min(0.1);
    let mut m = step(m.clone(), g)?;
    let mut at = g;
    for (k, back) in [(0.5, e), (0.45, e / 2.0), (0.4, 0.0)] {
        m = big(step(m, -k * web - at)?);
        m = step(m, k * web + back)?;
        at = back;
    }
    let tidied = |mut r: Vec<XY>| { r.pop(); closed(tidy_by(r, 0.3)) };
    Ok(big(m)
        .into_iter()
        .map(|p| {
            let mut p: Vec<Vec<XY>> = p.into_iter().enumerate().filter(|(i, r)| *i == 0 || polygon_area(r).abs() >= hole).map(|(_, r)| tidied(r)).filter(|r| r.len() > 3).collect();
            // liegt ein Loch immer noch zu nah am nächsten, wird das kleinere gefüllt
            p[1..].sort_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
            let mut i = 1;
            while i < p.len() {
                if (0..p.len()).any(|k| (k == 0 || k > i) && near(&p[i], &p[k], 0.85 * web)) {
                    p.remove(i);
                } else {
                    i += 1;
                }
            }
            p
        })
        .collect())
}
/// auf 1/1000 mm gerundet und ohne winzige Schritte: an fast gleichen Punkten scheitert sonst manche Rechnung
fn rounded(r: Vec<XY>) -> Vec<XY> {
    let far = |a: &XY, b: &XY| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.015;
    let mut out: Vec<XY> = vec![];
    for q in r.into_iter().map(|q| q.map(|v| (v * 1000.0).round() / 1000.0)) {
        if out.last().is_none_or(|l| far(l, &q)) {
            out.push(q);
        }
    }
    while out.len() > 3 && !far(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}
/// Fläche um `d` größer (oder kleiner), alle Löcher in einer Rechnung. Jeder Versatz macht viele kurze Bogenstücke; die fallen
/// gleich wieder weg (höchstens 0,01 mm daneben), dann geht der nächste viel schneller
pub fn shifted(m: &Multi, d: f64) -> Result<Multi, String> {
    let plain = |op: Op, a: Multi, b: &[Multi]| if b.is_empty() { Ok(a) } else { polyclip::run(op, &[&[a], b].concat()) };
    // An winzigen Kanten scheitert mancher Umriss: dann etwas gröber noch einmal (nur dieser), das ist viel schneller als die
    // gründliche Suche
    let quick = |r: &[XY], d: f64| [(0.01, 0.01), (0.02, 0.01), (0.03, 0.02), (0.05, 0.02), (0.08, 0.05)].iter().find_map(|(tol, arc)| crate::polyoffset::offset_quick(&crate::polyoffset::simplify_polygon(r, *tol), d, *arc));
    // bricht die Flächen-Rechnung ab: ein Tausendstel mehr oder weniger, erst zuletzt gründlich und Teil für Teil
    [1.0, 1.0007, 0.9992, 1.0016, 0.9983].iter().find_map(|k| shifted_by(m, k * d, &quick, &plain).ok()).map_or_else(|| shifted_by(m, d, &|r, d| Some(offset_polygon(r, d, 0.01)), &|op, a, b| calc(op, a, b)), Ok)
}
type Offset<'a> = &'a dyn Fn(&[XY], f64) -> Option<Vec<Vec<XY>>>;
fn shifted_by(m: &Multi, d: f64, offset: Offset, run: &dyn Fn(Op, Multi, &[Multi]) -> Result<Multi, String>) -> Result<Multi, String> {
    let ring = |r: &[XY], d: f64| -> Result<Vec<Multi>, String> {
        let l = offset(&r[..r.len().saturating_sub(1)], d).ok_or("offset")?;
        Ok(l.into_iter().map(|q| crate::polyoffset::simplify_polygon(&q, 0.01)).filter(|q| q.len() > 2).map(|q| area_of(rounded(q))).collect())
    };
    let mut parts: Vec<Multi> = vec![];
    for p in m {
        let mut outer = ring(&p[0], d)?.into_iter();
        let Some(first) = outer.next() else { continue };
        let body = run(Op::Union, first, &outer.collect::<Vec<_>>())?;
        let holes: Vec<Multi> = p[1..].iter().map(|h| ring(h, -d)).collect::<Result<Vec<_>, _>>()?.concat();
        parts.push(run(Op::Difference, body, &holes)?);
    }
    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else { return Ok(vec![]) };
    run(Op::Union, first, &parts.collect::<Vec<_>>())
}
/// kommen sich zwei Ringe näher als `d`?
fn near(a: &[XY], b: &[XY], d: f64) -> bool {
    let (p, q) = (crate::motifs::bounds(a), crate::motifs::bounds(b));
    if p[0] > q[2] + d || q[0] > p[2] + d || p[1] > q[3] + d || q[1] > p[3] + d {
        return false;
    }
    let one = |a: &[XY], b: &[XY]| {
        a.iter().any(|v| {
            b.windows(2).any(|w| {
                let e = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                let k = (((v[0] - w[0][0]) * e[0] + (v[1] - w[0][1]) * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
                (w[0][0] + e[0] * k - v[0]).hypot(w[0][1] + e[1] * k - v[1]) < d
            })
        })
    };
    one(a, b) || one(b, a)
}
fn size(p: &[Vec<XY>]) -> f64 {
    p.iter().enumerate().map(|(i, r)| polygon_area(r).abs() * if i == 0 { 1.0 } else { -1.0 }).sum()
}
/// Holz ohne die Löcher in mm²
#[cfg(test)]
pub fn wood(m: &Multi) -> f64 {
    m.iter().map(|p| p.iter().enumerate().map(|(i, r)| polygon_area(r).abs() * if i == 0 { 1.0 } else { -1.0 }).sum::<f64>()).sum()
}

/// Flächen mit Gravur nebeneinander in eine SVG-Datei, zum Anschauen
#[cfg(test)]
pub fn sheet(file: &str, list: &[(Multi, Multi)]) {
    let (mut s, mut at, mut high, mut wide): (String, XY, f64, f64) = (String::new(), [0.0; 2], 0.0, 0.0);
    for (a, m) in list {
        let b = span(a);
        if at[0] > 700.0 {
            at = [0.0, at[1] + high + 12.0];
            high = 0.0;
        }
        for (q, c) in [(a, "#e7c793"), (m, "#6b3f1d")] {
            let d: String = q.iter().flatten().map(|r| format!("M{}Z", r.iter().map(|v| format!("{:.2},{:.2}", at[0] + v[0] - b[0], at[1] + b[3] - v[1])).collect::<Vec<_>>().join(" L"))).collect();
            s += &format!(r##"<path d="{d}" fill="{c}" fill-rule="evenodd" stroke="#333" stroke-width=".4"/>"##);
        }
        at[0] += b[2] - b[0] + 12.0;
        wide = wide.max(at[0]);
        high = high.max(b[3] - b[1]);
    }
    let h = at[1] + high + 10.0;
    std::fs::write(file, format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 {} {h}"><rect x="-5" y="-5" width="{}" height="{h}" fill="white"/>{s}</svg>"##, wide + 5.0, wide + 5.0)).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the shortcuts in the search for the thinnest wall do not change the answer
    #[test]
    fn thinnest_is_the_same_with_shortcuts() {
        let mut seen = 0;
        for id in crate::contours::ALL {
            for (n, r) in [(0, 0.0), (5, 7.0), (9, 3.0)] {
                let ring = crate::contours::contour(id, 90.0 + 11.0 * n as f64).unwrap();
                let holes: Vec<Multi> = (0..n).map(|i| i as f64 * 2.4).map(|a| area_of(circle([(6.0 + 3.1 * a) * a.cos(), (6.0 + 2.3 * a) * a.sin()], r))).collect();
                let m = cut(area_of(ring), &holes).unwrap();
                let slow = thin(&m, false);
                assert_eq!(thin(&m, true), slow, "{id} {n}");
                seen += slow.is_some() as usize;
            }
        }
        assert!(seen > 100, "{seen}");
    }

    #[test]
    fn tiny_folds_go_away() {
        let p = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 0.01], [10.0, 5.0], [9.98, 4.97], [10.0, 5.1], [10.0, 9.0], [0.0, 9.0], [0.0, 0.01]];
        assert_eq!(tidy(p), vec![[0.0, 0.0], [10.0, 0.0], [9.98, 4.97], [10.0, 5.1], [10.0, 9.0], [0.0, 9.0]]);
        // echte Spitzen bleiben
        let star = vec![[0.0, 0.0], [5.0, 0.3], [0.0, 0.6]];
        assert_eq!(tidy(star.clone()), star);
    }
    #[test]
    fn every_corner_gets_its_own_radius() {
        // Quadrat 20: unten rechts Radius 5, oben links 100 (geht nur bis fast zur Mitte der Kanten)
        let q = filleted(&[([0.0, 0.0], 0.0), ([20.0, 0.0], 5.0), ([20.0, 20.0], 0.0), ([0.0, 20.0], 100.0)]);
        assert!(q.contains(&[0.0, 0.0]) && q.contains(&[20.0, 20.0]));
        let near = |x: f64, y: f64| q.iter().any(|v| (v[0] - x).hypot(v[1] - y) < 1e-9);
        assert!(near(15.0, 0.0) && near(20.0, 5.0) && near(9.8, 20.0) && near(0.0, 10.2));
        // Quadrat ohne die beiden Ecken: r² · (1 − π/4), etwas mehr wegen der Vieleck-Bögen
        let want = 400.0 - (25.0 + 9.8 * 9.8) * (1.0 - PI / 4.0);
        assert!((polygon_area(&q) - want).abs() < 0.2, "{} {want}", polygon_area(&q));
        // eine Ecke nach innen: der Bogen füllt sie auf
        let l = filleted(&[([0.0, 0.0], 0.0), ([20.0, 0.0], 0.0), ([20.0, 10.0], 0.0), ([10.0, 10.0], 4.0), ([10.0, 20.0], 0.0), ([0.0, 20.0], 0.0)]);
        assert!((polygon_area(&l) - 300.0 - 16.0 * (1.0 - PI / 4.0)).abs() < 0.1, "{}", polygon_area(&l));
    }
    #[test]
    fn the_thinnest_wall() {
        // Rahmen 50 × 40 mit 6 mm rechts und 4 mm sonst
        let f = cut(rect(0.0, 0.0, 50.0, 40.0), &[rect(4.0, 4.0, 44.0, 36.0)]).unwrap();
        let (d, at) = thinnest(&f).unwrap();
        assert!((d - 4.0).abs() < 1e-9 && (at[0] < 4.0 || at[1] < 4.0 || at[1] > 36.0), "{d} {at:?}");
        // Dreieck mit spitzer Ecke: die Spitze ist keine dünne Wand
        assert!(thinnest(&area_of(vec![[0.0, 0.0], [60.0, 0.0], [0.0, 60.0]])).is_none_or(|b| b.0 > 1.0));
        let r = ribbon(&[[0.0, 0.0], [30.0, 0.0]], 5.0);
        assert!((material(&r) - 150.0).abs() < 1e-9 && (thinnest(&r).unwrap().0 - 5.0).abs() < 1e-9);
        // Loch auf der Ecke stehend: 2 mm bis zur geraden Kante; zwei solche Ecken gegeneinander: 1 mm
        let d = |x: f64, y: f64| area_of(vec![[x - 8.0, y], [x, y - 8.0], [x + 8.0, y], [x, y + 8.0]]);
        let one = cut(rect(0.0, 0.0, 60.0, 40.0), &[d(30.0, 10.0)]).unwrap();
        let (w, at) = thinnest(&one).unwrap();
        assert!((w - 2.0).abs() < 1e-9 && (at[1] - 1.0).abs() < 1e-9 && at[0] == 30.0, "{w} {at:?}");
        let two = cut(rect(0.0, 0.0, 60.0, 40.0), &[d(20.0, 20.0), d(37.0, 20.0)]).unwrap();
        assert!((thinnest(&two).unwrap().0 - 1.0).abs() < 1e-9);
        // langer Haken mit 30° Spitze an einem Klotz: zählt nicht
        let hook = union(rect(0.0, 0.0, 20.0, 20.0), &[area_of(vec![[15.0, 5.0], [40.0, 5.0], [15.0, 19.0]])]).unwrap();
        assert!(thinnest(&hook).unwrap().0 > 12.0, "{:?}", thinnest(&hook));
    }

    /// von Hand: Platte 40 × 20 mit einem 1 mm dünnen Arm und einem 1 mm schmalen Schlitz
    #[test]
    fn only_what_holds_stays() {
        let m = cut(union(rect(0.0, 0.0, 40.0, 20.0), &[rect(39.0, 9.0, 60.0, 10.0)]).unwrap(), &[rect(10.0, 5.0, 11.0, 15.0), rect(20.0, 5.0, 30.0, 15.0), rect(33.0, 9.0, 35.5, 11.5)]).unwrap();
        let s = sturdy(&m, 3.0, 2.0, 8.0).unwrap();
        // Arm, Schlitz und das kleine Loch (6 mm²) sind weg; das große Loch bleibt. Außen verliert jede Ecke 1,5² · (1 − π/4)
        assert_eq!((s.len(), s[0].len()), (1, 2));
        let b = span(&s);
        // wo der Arm war, bleibt höchstens ein flacher Buckel
        assert!(b[2] < 40.6, "{b:?}");
        let want = 800.0 - 100.0 - 4.0 * (1.0 - PI / 4.0) * (2.25 - 1.0);
        assert!((wood(&s) - want).abs() < 1.5, "{} {want}", wood(&s));
    }
    #[test]
    fn slots_give_a_round_cutter_room_in_every_corner() {
        assert_eq!(slot(0.0, 0.0, 4.0, 20.0, 0.0, [true; 4]).len(), 4);
        // passt nicht hinein: bleibt ein Rechteck, das Fenster warnt
        assert_eq!(slot(0.0, 0.0, 4.0, 20.0, 5.0, [true; 4]).len(), 4);
        for (w, d) in [(12.0, 3.0), (4.0, 3.0), (3.0, 3.0)] {
            let s = slot(0.0, 0.0, w, 20.0, d, [true; 4]);
            let b = span(&area_of(s.clone()));
            // Kreis durch die Ecke: ragt r·(1 − 1/√2) über jede Seite hinaus
            let more = d / 2.0 * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
            assert!((b[0] + more).abs() < 0.02 && (b[3] - 20.0 - more).abs() < 0.02, "{w} {d}: {b:?}");
            for c in [[0.0, 0.0], [w, 0.0], [w, 20.0], [0.0, 20.0]] {
                assert!(s.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < 1e-6), "{w} {d} {c:?}");
            }
            assert!(polygon_area(&s) > w * 20.0, "gegen den Uhrzeiger und größer als das Rechteck");
            // keine Kreuzung: Vereinigung mit sich selbst ändert die Fläche nicht
            let u = union(area_of(s.clone()), &[area_of(s.clone())]).unwrap();
            assert!((wood(&u) - polygon_area(&s)).abs() < 1e-6 && u.len() == 1, "{w} {d}");
        }
        let one = slot(0.0, 0.0, 10.0, 10.0, 3.0, [true, false, false, false]);
        assert!(one.contains(&[10.0, 0.0]) && one.contains(&[10.0, 10.0]) && one.contains(&[0.0, 10.0]) && one.len() > 10);
    }

    #[test]
    fn corners_get_round_and_the_sides_stay() {
        // L-Form: außen 3, innen 5 gerundet; jede Ecke nimmt oder gibt r²·(1 − π/4)
        let l = [[0.0, 0.0], [40.0, 0.0], [40.0, 15.0], [15.0, 15.0], [15.0, 40.0], [0.0, 40.0]];
        let s = soften(&l, 3.0, 5.0);
        let q = 1.0 - PI / 4.0;
        let want = 40.0 * 15.0 + 15.0 * 25.0 - 5.0 * 9.0 * q + 25.0 * q;
        assert!((polygon_area(&s).abs() - want).abs() < 0.5, "{} {want}", polygon_area(&s));
        let b = span(&area_of(s));
        assert!(b.iter().zip([0.0, 0.0, 40.0, 40.0]).all(|(a, w)| (a - w).abs() < 0.02), "{b:?}");
        assert!((polygon_area(&round_rect(0.0, 0.0, 30.0, 10.0, 5.0)) - (200.0 + PI * 25.0)).abs() < 0.3);
        assert_eq!(round_rect(0.0, 0.0, 30.0, 10.0, 0.0).len(), 4);
    }
}
