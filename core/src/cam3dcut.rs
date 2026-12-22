//! AUSSCHNEIDEN EINES 3D-TEILS (Teil von cam3d.rs): Nach dem Schruppen und Schlichten hängt das Teil noch in der Platte.
//! Hier fährt ein Schaftfräser einmal um den Umriss von oben (Schattenriss) herum, bis unter das Material. Haltestege
//! lassen unten kleine Brücken stehen, damit sich das Teil nicht löst. Öffnungen im Modell auf Wunsch auch.
//!
//! Wie: Raster „kommt der Fräser dem Modell hier zu nahe?“ → Grenzlinie (Marching Squares), jeder Punkt mit dem echten
//! Drop-Cutter eingegabelt, Ecken wieder spitz gemacht. Der Fräser berührt den Umriss also und schneidet nicht hinein.
//! In die Tiefe geht es schräg entlang der Linie (nie senkrecht ins volle Material), nach jeder Stufe eine Runde tiefer.
use super::*;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Cutout {
    pub diameter: f64,
    /// Zustellung je Runde
    pub step_down: f64,
    /// bis hierhin unter der Modell-Oberkante (mm, positiv): Materialdicke + ein wenig
    pub depth: f64,
    /// Materialdicke: ab hier zählt die Höhe der Stege
    pub thick: f64,
    /// Haltestege je Umriss (0 = keine), Breite der stehenden Brücke und Höhe ab der Material-Unterseite
    #[serde(default)]
    pub tabs: u32,
    #[serde(default)]
    pub tab_w: f64,
    #[serde(default)]
    pub tab_h: f64,
    /// Öffnungen im Modell auch ausschneiden
    #[serde(default)]
    pub inner: bool,
    /// Gefälle beim Eintauchen (mm tiefer je mm Weg)
    pub slope: f64,
}

/// geschlossene Linie (ohne doppelten Anfang); inner = Öffnung im Modell
#[derive(Clone, Debug)]
pub struct Ring {
    pub pts: Vec<P2>,
    pub inner: bool,
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn area(p: &[P2]) -> f64 {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}
fn inside(p: P2, l: &[P2]) -> bool {
    let mut c = false;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// Raster-Grenzlinien schneiden Ecken mit einem kurzen Stück ab: die beiden langen Nachbarn bis zum Schnittpunkt
/// verlängern, wenn `ok` den Punkt erlaubt
fn sharpen(p: Vec<P2>, cell: f64, ok: &mut dyn FnMut(P2) -> bool) -> Vec<P2> {
    let n = p.len();
    if n < 5 {
        return p;
    }
    let mut out: Vec<P2> = Vec::with_capacity(n);
    let mut skip = vec![false; n];
    let mut new = vec![None; n];
    for i in 0..n {
        let (a, b, c, d) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
        if dist(b, c) > 2.0 * cell || dist(a, b) < 3.0 * cell || dist(c, d) < 3.0 * cell {
            continue;
        }
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
        let cr = u[0] * v[1] - u[1] * v[0];
        if cr.abs() < 0.3 * u[0].hypot(u[1]) * v[0].hypot(v[1]) {
            continue;
        }
        let t = ((c[0] - a[0]) * v[1] - (c[1] - a[1]) * v[0]) / cr;
        let q = [a[0] + u[0] * t, a[1] + u[1] * t];
        if dist(q, b) < 2.5 * cell && dist(q, c) < 2.5 * cell && ok(q) {
            new[i] = Some(q);
            skip[(i + 1) % n] = true;
        }
    }
    for i in 0..n {
        match new[i] {
            Some(q) => out.push(q),
            None if !skip[i] => out.push(p[i]),
            None => {}
        }
    }
    out
}

/// Linien im Abstand `r` um den Umriss des Modells von oben (r fast 0 = der Umriss selbst). Das Modell liegt schon an
/// seinem Platz; `m.floor` wird hier unter das Modell gelegt, damit auch der Boden des Modells zählt
pub fn rings(m: &mut Model, at: [f64; 4], bottom: f64, r: f64, want: f64, tol: f64, cancel: &AtomicBool) -> Result<Vec<Ring>, String> {
    m.floor = bottom - 2.0;
    let lim = bottom - 1.0;
    let c = Cutter::Flat(r);
    let g = Grid::over(expand(at, r + want), want, 2e6);
    let h = height_field(m, &g, c, 0.0, cancel, &|_| {})?;
    let near: Vec<f64> = h.iter().map(|z| if *z < BLOCKED / 2.0 && *z > lim { 1.0 } else { 0.0 }).collect();
    let mut sc = m.scratch();
    let mut loops = contours(&near, &g, 0.5, &mut |a, b, _| {
        let mut hit = |t: f64| m.drop(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, c, &mut sc) > lim;
        let first = hit(0.0);
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..14 {
            let t = (lo + hi) / 2.0;
            if hit(t) == first {
                lo = t;
            } else {
                hi = t;
            }
        }
        // die Seite ohne Berührung
        if first {
            hi
        } else {
            lo
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    for l in loops.iter_mut() {
        // am äußersten Punkt anfangen: dort ist eine Ecke, kein Punkt mitten auf einer Geraden
        let k = (0..l.len()).max_by(|a, b| (l[*a][0] + 0.37 * l[*a][1]).total_cmp(&(l[*b][0] + 0.37 * l[*b][1]))).unwrap_or(0);
        l.rotate_left(k);
        l.push(l[0]);
        let mut t = thin(l, tol);
        t.pop();
        *l = sharpen(t, g.cell, &mut |q| {
            if r > 0.1 {
                // Fräserbahn: an der Ecke darf der Fräser das Modell höchstens berühren
                m.drop(q[0], q[1], Cutter::Flat(r - 0.01), &mut sc) <= lim
            } else {
                m.drop(q[0], q[1], Cutter::Flat(0.03), &mut sc) > lim
            }
        });
    }
    loops.retain(|l| l.len() >= 3 && area(l).abs() > 1e-4);
    let deep: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&k| k != i && inside(loops[i][0], &loops[k])).count()).collect();
    Ok(loops.into_iter().zip(deep).map(|(pts, d)| Ring { pts, inner: d % 2 == 1 }).collect())
}

/// Umriss des Modells von oben als Linien (für die Zeichnung)
pub fn outline(src: &[Tri], p: &Place, cancel: &AtomicBool) -> Result<Vec<Ring>, String> {
    let mut m = Model::new(place(src, p), -p.height);
    let want = (p.size_x.max(p.size_y) / 800.0).clamp(0.05, 0.5);
    rings(&mut m, [p.x0, p.y0, p.x0 + p.size_x, p.y0 + p.size_y], -p.height, 0.002, want, 0.02, cancel)
}

/// Stege auf einer Linie: Mitten (Weg ab Anfang), halbe Länge der Fräserbahn darüber, Höhe, Gefälle an den Enden
struct Tabs {
    at: Vec<f64>,
    half: f64,
    z: f64,
    k: f64,
}

impl Tabs {
    /// so tief darf der Fräser an dieser Stelle (0 ≤ s < len)
    fn floor(&self, s: f64, len: f64) -> f64 {
        self.at
            .iter()
            .map(|c| {
                let d = (s - c).abs();
                let d = d.min(len - d);
                self.z - (d - self.half).max(0.0) * self.k
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

struct Walk {
    p: Vec<P2>,
    cum: Vec<f64>,
    len: f64,
}

impl Walk {
    fn new(ring: &[P2]) -> Walk {
        let mut p = ring.to_vec();
        p.push(ring[0]);
        let mut cum = vec![0.0];
        for w in p.windows(2) {
            cum.push(cum[cum.len() - 1] + dist(w[0], w[1]));
        }
        Walk { len: cum[cum.len() - 1], p, cum }
    }
    fn at(&self, s: f64) -> P2 {
        let s = s.rem_euclid(self.len);
        let i = self.cum.partition_point(|c| *c <= s).clamp(1, self.p.len() - 1);
        let (a, b, l) = (self.p[i - 1], self.p[i], self.cum[i] - self.cum[i - 1]);
        let t = if l > 1e-12 { (s - self.cum[i - 1]) / l } else { 0.0 };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

/// Stege verteilen: gleichmäßig, jeder ein Stück hin oder her bis zur geradesten Stelle. Passen nicht alle, dann weniger;
/// None = nicht einmal einer passt
fn place_tabs(w: &Walk, n: u32, half: f64, z: f64, bottom: f64, k: f64) -> Option<Tabs> {
    let need = half + (z - bottom).max(0.0) / k;
    let n = (n as f64).min((w.len / (2.0 * need)).floor()) as usize;
    if n == 0 {
        return None;
    }
    let gap = w.len / n as f64;
    let play = (gap / 4.0).min(gap / 2.0 - need).max(0.0);
    let straight = |s: f64| {
        let (a, c, b) = (w.at(s - half), w.at(s), w.at(s + half));
        dist(a, c) + dist(c, b) - ((a[0] - b[0]).hypot(a[1] - b[1]) - 2.0 * half).abs() * 2.0
    };
    let at = (0..n)
        .map(|i| {
            let c = (i as f64 + 0.5) * gap;
            // von der Mitte nach außen: bei gleich geraden Stellen gewinnt die nähere
            let mut best = (straight(c), c);
            for j in 1..=8 {
                for d in [1.0, -1.0] {
                    let s = c + d * play * j as f64 / 8.0;
                    let v = straight(s);
                    if v > best.0 + 1e-3 {
                        best = (v, s);
                    }
                }
            }
            best.1
        })
        .collect();
    Some(Tabs { at, half, z, k })
}

/// Eine Linie bis zum Boden fräsen: schräg eine Stufe tiefer, eine Runde, wieder schräg …, zuletzt eine ganze Runde unten
fn mill(ring: &[P2], o: &Cutout, bottom: f64, tabs: Option<&Tabs>) -> Vec<P3> {
    let w = Walk::new(ring);
    let n = (-bottom / o.step_down - 1e-9).ceil().max(1.0) as usize;
    // Tiefe über dem Weg: Knickpunkte (Weg, Höhe)
    let mut base = vec![[0.0, 0.0]];
    let (mut s, mut z0) = (0.0, 0.0);
    for i in 1..=n {
        let z = bottom * i as f64 / n as f64;
        let r = (z0 - z) / o.slope;
        base.push([s + r, z]);
        // die nächste Schräge beginnt dort, wo diese begann: so ist das Material vor dem Fräser nie dicker als eine Stufe
        s = if i == n { s + r + w.len } else { s + r.max(w.len) };
        base.push([s, z]);
        z0 = z;
    }
    let end = s;
    let mut stops: Vec<f64> = base.iter().map(|b| b[0]).collect();
    let laps = (end / w.len).ceil() as usize;
    for l in 0..=laps {
        let o0 = l as f64 * w.len;
        stops.extend(w.cum.iter().map(|c| o0 + c));
        if let Some(t) = tabs {
            let ramp = (t.z - bottom).max(0.0) / t.k;
            for c in &t.at {
                stops.extend([-t.half - ramp, -t.half, t.half, t.half + ramp].map(|d| o0 + c + d));
            }
        }
    }
    stops.retain(|v| (0.0..=end).contains(v));
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let mut j = 0;
    let mut own = |s: f64| {
        while j + 2 < base.len() && base[j + 1][0] < s {
            j += 1;
        }
        let (a, b) = (base[j], base[j + 1]);
        if b[0] - a[0] < 1e-12 { b[1] } else { a[1] + (b[1] - a[1]) * ((s - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0) }
    };
    let keep = |s: f64| tabs.map_or(f64::NEG_INFINITY, |t| t.floor(s.rem_euclid(w.len), w.len));
    let mut out: Vec<P3> = vec![];
    let mut last: Option<(f64, f64, f64)> = None;
    for s in stops {
        let (a, b) = (own(s), keep(s));
        // zwischen zwei Haltepunkten sind beide Höhen gerade: an der Kreuzung ein Punkt mehr
        if let Some((s1, a1, b1)) = last.filter(|l| b.is_finite() && (l.1 - l.2) * (a - b) < 0.0) {
            let t = (a1 - b1) / ((a1 - b1) - (a - b));
            let [x, y] = w.at(s1 + (s - s1) * t);
            out.push([x, y, a1 + (a - a1) * t]);
        }
        let [x, y] = w.at(s);
        out.push([x, y, a.max(b)]);
        last = Some((s, a, b));
    }
    out
}

/// Bahnen zum Ausschneiden (Art 3): erst die Öffnungen, dann außen
pub fn cut(m: &mut Model, p: &Place, o: &Cutout, cancel: &AtomicBool) -> Result<Vec<Path>, String> {
    for v in [o.diameter, o.step_down, o.depth, o.thick, o.slope] {
        if !(v.is_finite() && v > 0.0) {
            return Err("invalid cutout".into());
        }
    }
    let r = o.diameter / 2.0;
    let all = rings(m, [p.x0, p.y0, p.x0 + p.size_x, p.y0 + p.size_y], -p.height, r, (r / 5.0).clamp(0.05, 0.5), 0.01, cancel)?;
    let mut todo: Vec<Ring> = all.into_iter().filter(|l| o.inner || !l.inner).collect();
    if todo.is_empty() {
        return Err("no outline".into());
    }
    let mut out = vec![];
    let mut here = [0.0, 0.0];
    while !todo.is_empty() {
        // alle Öffnungen zuerst: solange hängt das Teil noch fest; sonst die nächste Linie
        let k = (0..todo.len()).min_by(|a, b| (!todo[*a].inner, dist(todo[*a].pts[0], here)).partial_cmp(&(!todo[*b].inner, dist(todo[*b].pts[0], here))).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
        let mut l = todo.swap_remove(k);
        // Gleichlauf (Spindel rechtsherum): das Teil liegt rechts vom Fräser – außen im Uhrzeigersinn, innen dagegen
        if (area(&l.pts) > 0.0) != l.inner {
            l.pts.reverse();
        }
        let w = Walk::new(&l.pts);
        if w.len < 0.5 {
            continue;
        }
        let z = -o.thick + o.tab_h;
        // in einer engen Öffnung bleibt kein Stück übrig, das gehalten werden muss
        let core = [0, 1].map(|a| l.pts.iter().map(|q| q[a]).fold(f64::NEG_INFINITY, f64::max) - l.pts.iter().map(|q| q[a]).fold(f64::INFINITY, f64::min));
        let hold = o.tabs > 0 && o.tab_h > 0.0 && (!l.inner || core[0].min(core[1]) > o.diameter + 1.0);
        let tabs = if hold { place_tabs(&w, o.tabs, o.tab_w.max(0.0) / 2.0 + r, z, -o.depth, o.slope) } else { None };
        // kein Platz für einen Steg: rundherum eine Schicht so dick wie die Stege stehen lassen
        let bottom = if hold && tabs.is_none() { z.min(-0.01) } else { -o.depth };
        let pts = mill(&l.pts, o, bottom, tabs.as_ref());
        here = pts.last().map_or(here, |q| [q[0], q[1]]);
        out.push(Path { kind: 3, layer: out.len() as u32, top: 0.0, pts });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quader als Dreiecke
    fn block(a: P3, b: P3) -> Vec<Tri> {
        let c = |i: usize| [if i & 1 == 0 { a[0] } else { b[0] }, if i & 2 == 0 { a[1] } else { b[1] }, if i & 4 == 0 { a[2] } else { b[2] }];
        [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]].iter().flat_map(|q| [[c(q[0]), c(q[1]), c(q[2])], [c(q[0]), c(q[2]), c(q[3])]]).collect()
    }
    /// Rahmen 60 × 40 mit Öffnung 30 × 16, oben auf einer Ecke ein Turm
    fn frame() -> Vec<Tri> {
        let mut t = block([0.0, 0.0, 0.0], [60.0, 12.0, 6.0]);
        t.extend(block([0.0, 28.0, 0.0], [60.0, 40.0, 6.0]));
        t.extend(block([0.0, 12.0, 0.0], [15.0, 28.0, 6.0]));
        t.extend(block([45.0, 12.0, 0.0], [60.0, 28.0, 6.0]));
        t.extend(block([2.0, 2.0, 6.0], [10.0, 10.0, 10.0]));
        t
    }
    fn at() -> Place {
        Place { x0: 10.0, y0: 10.0, size_x: 60.0, size_y: 40.0, height: 10.0 }
    }
    fn opts() -> Cutout {
        Cutout { diameter: 6.0, step_down: 2.0, depth: 12.2, thick: 12.0, tabs: 4, tab_w: 6.0, tab_h: 3.0, inner: true, slope: 0.25 }
    }
    fn go(o: &Cutout) -> Vec<Path> {
        let mut m = Model::new(place(&frame(), &at()), -10.0);
        cut(&mut m, &at(), o, &AtomicBool::new(false)).unwrap()
    }
    /// Abstand eines Punktes zum Rechteck (außen +)
    fn rect_dist(p: P2, b: [f64; 4]) -> f64 {
        let d = [(b[0] - p[0]).max(p[0] - b[2]), (b[1] - p[1]).max(p[1] - b[3])];
        if d[0] > 0.0 && d[1] > 0.0 { d[0].hypot(d[1]) } else { d[0].max(d[1]) }
    }

    #[test]
    fn outline_has_sharp_corners_and_the_opening() {
        let l = outline(&frame(), &at(), &AtomicBool::new(false)).unwrap();
        assert_eq!(l.len(), 2);
        let (o, i) = (l.iter().find(|r| !r.inner).unwrap(), l.iter().find(|r| r.inner).unwrap());
        assert_eq!((o.pts.len(), i.pts.len()), (4, 4), "{l:?}");
        assert!((area(&o.pts).abs() - 2400.0).abs() < 1.0 && (area(&i.pts).abs() - 480.0).abs() < 1.0, "{} {}", area(&o.pts), area(&i.pts));
        assert!(o.pts.iter().all(|p| rect_dist(*p, [10.0, 10.0, 70.0, 50.0]).abs() < 0.03));
    }

    #[test]
    fn cutter_goes_round_the_part_and_never_into_it() {
        let p = go(&opts());
        assert_eq!(p.len(), 2);
        // erst die Öffnung, dann außen
        for q in &p[0].pts {
            assert!((rect_dist([q[0], q[1]], [28.0, 25.0, 52.0, 35.0])).abs() < 0.03, "{q:?}");
        }
        for q in &p[1].pts {
            let d = rect_dist([q[0], q[1]], [10.0, 10.0, 70.0, 50.0]);
            assert!(d > 2.98 && d < 3.05, "{q:?} {d}");
        }
        // Gleichlauf: außen im Uhrzeigersinn
        let round = |p: &Path| area(&p.pts[p.pts.len() - 8..].iter().map(|q| [q[0], q[1]]).collect::<Vec<_>>());
        assert!(round(&p[1]) < 0.0 && round(&p[0]) > 0.0);
    }

    #[test]
    fn goes_down_on_a_slope_and_leaves_the_tabs() {
        let o = opts();
        for p in go(&o) {
            assert_eq!((p.kind, p.pts[0][2]), (3, 0.0));
            for w in p.pts.windows(2) {
                let l = dist([w[0][0], w[0][1]], [w[1][0], w[1][1]]);
                assert!((w[1][2] - w[0][2]).abs() <= l * o.slope + 1e-6, "{w:?}");
            }
            // letzte Runde: Boden unter dem Material, dazwischen Stege 3 mm über der Unterseite, oben Breite + Fräser
            let (mut len, mut i, want) = (0.0, p.pts.len() - 1, Walk::new(&p.pts.iter().map(|q| [q[0], q[1]]).collect::<Vec<_>>()).len);
            let (mut top, mut low, mut runs, mut on) = (0.0, 0.0, 0, false);
            let lap = if p.layer == 0 { 2.0 * (24.0 + 10.0) } else { 2.0 * 100.0 + std::f64::consts::TAU * 3.0 };
            assert!(want > lap * 6.0);
            while len < lap - 0.1 {
                let (a, b) = (p.pts[i - 1], p.pts[i]);
                let l = dist([a[0], a[1]], [b[0], b[1]]);
                len += l;
                if a[2] > -9.0 - 1e-6 && b[2] > -9.0 - 1e-6 {
                    top += l;
                    runs += !on as u32;
                    on = true;
                } else {
                    on = false;
                    if (a[2] + 12.2).abs() < 1e-6 && (b[2] + 12.2).abs() < 1e-6 {
                        low += l;
                    }
                }
                assert!(a[2].max(b[2]) <= -9.0 + 1e-6);
                i -= 1;
            }
            let n = if p.layer == 0 { 1 } else { 4 };
            assert_eq!(runs, n, "ring {}", p.layer);
            assert!((top - 12.0 * n as f64).abs() < 0.05 && low > 1.0, "{top} {low}");
        }
    }

    #[test]
    fn without_tabs_the_last_round_is_all_the_way_through() {
        let o = Cutout { tabs: 0, inner: false, ..opts() };
        let p = go(&o);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].pts.last().unwrap()[2], -12.2);
        // kein Schritt dicker als die Zustellung: gleiche Stelle eine Runde später höchstens 2 mm tiefer
        let w: Vec<P3> = p[0].pts.clone();
        let at = |x: f64| w.windows(2).filter(|s| (s[0][1] - 7.0).abs() < 0.02 && (s[1][1] - 7.0).abs() < 0.02 && s[0][0].max(s[1][0]) >= x && s[0][0].min(s[1][0]) < x).map(|s| s[0][2] + (s[1][2] - s[0][2]) * (x - s[0][0]) / (s[1][0] - s[0][0])).collect::<Vec<_>>();
        for x in [20.0, 37.5, 60.0] {
            let z = at(x);
            assert!(z.len() >= 7 && z.windows(2).all(|q| q[0] - q[1] <= 2.0 + 1e-6) && (z[z.len() - 1] + 12.2).abs() < 1e-6 && z[0] >= -2.04, "{z:?}");
        }
    }

    #[test]
    fn round_and_inside_corners_are_not_cut_into() {
        // L-Form und eine runde Säule mit 48 Ecken daneben (Abstand kleiner als der Fräser: ein gemeinsamer Umriss)
        let mut t = block([0.0, 0.0, 0.0], [50.0, 15.0, 8.0]);
        t.extend(block([0.0, 15.0, 0.0], [15.0, 50.0, 8.0]));
        let q = |i: usize, z: f64| {
            let a = i as f64 * std::f64::consts::TAU / 48.0;
            [40.0 + 10.0 * a.cos(), 40.0 + 10.0 * a.sin(), z]
        };
        for i in 0..48 {
            t.push([q(i, 0.0), q(i + 1, 0.0), [40.0, 40.0, 0.0]]);
            t.push([q(i, 8.0), q(i + 1, 8.0), [40.0, 40.0, 8.0]]);
            t.push([q(i, 0.0), q(i + 1, 0.0), q(i, 8.0)]);
        }
        let pl = Place { x0: 0.0, y0: 0.0, size_x: 50.0, size_y: 50.0, height: 8.0 };
        let mut m = Model::new(place(&t, &pl), -8.0);
        let p = cut(&mut m, &pl, &Cutout { depth: 8.2, thick: 8.0, ..opts() }, &AtomicBool::new(false)).unwrap();
        assert_eq!(p.len(), 2);
        let mut sc = m.scratch();
        let mut close = 0;
        for path in &p {
            for w in path.pts.windows(2) {
                for k in 0..4 {
                    let f = k as f64 / 4.0;
                    let (x, y) = (w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f);
                    assert!(m.drop(x, y, Cutter::Flat(2.96), &mut sc) < -9.0, "in das Teil bei {x} {y}");
                    close += (m.drop(x, y, Cutter::Flat(3.04), &mut sc) > -9.0) as u32;
                }
            }
        }
        let n: usize = p.iter().map(|q| (q.pts.len() - 1) * 4).sum();
        assert!(close as usize * 100 > n * 95, "{close} / {n}");
    }

    #[test]
    fn a_tiny_part_stays_held_by_a_thin_layer() {
        let o = Cutout { tab_w: 40.0, inner: false, ..opts() };
        let mut m = Model::new(place(&block([0.0; 3], [5.0, 5.0, 10.0]), &Place { size_x: 5.0, size_y: 5.0, ..at() }), -10.0);
        let p = cut(&mut m, &Place { size_x: 5.0, size_y: 5.0, ..at() }, &o, &AtomicBool::new(false)).unwrap();
        assert_eq!(p[0].pts.iter().map(|q| q[2]).fold(0.0, f64::min), -9.0);
    }
}
