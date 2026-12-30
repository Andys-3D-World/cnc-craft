//! VERZIEREN: Muster, Zierlinie, Löcher und Nummern auf einem fertigen Teil, egal welcher Generator es gebaut hat.
//! Gerechnet wird nur mit Abständen (`Guard`), nicht mit Flächen: eine Form liegt auf dem Teil, wenn ihre Mitte weit genug vom
//! Rand, von Löchern und von allem weg ist, was schon darauf ist. So kann nichts über den Rand ragen, und es bleibt schnell.
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;
use std::collections::HashMap;
use std::f64::consts::PI;

type XY = [f64; 2];

/// Muster aus Linien (nur zum Gravieren). Kennungen werden gespeichert – nie umbenennen
pub const LINES: [&str; 20] = [
    "stripes", "grid", "triangles", "waves", "zigzag", "herring", "bricks", "scales", "honey", "rays", "rings", "weave", "cubes", "petals", "fans", "plusses", "confetti", "wood", "topo", "spiral",
];
/// Arten der Zierlinie
pub const BORDERS: [&str; 12] = ["line", "double", "dash", "dots", "wave", "teeth", "scallop", "rope", "ticks", "chainheart", "chainstar", "chainleaf"];
/// Löcher: oben Mitte, oben links und rechts, alle vier Ecken, links und rechts in der Mitte, oben und unten, unten Mitte
pub const HOLES: [&str; 6] = ["top", "two", "four", "sides", "ends", "bottom"];

/// Kanten in einem Raster: schnell fragen, ob ein Punkt innen liegt und ob eine Kante nah ist
#[derive(Clone, Default)]
struct Index {
    seg: Vec<(XY, XY)>,
    cell: f64,
    cells: HashMap<(i32, i32), Vec<u32>>,
    rows: HashMap<i32, Vec<u32>>,
}
impl Index {
    fn new(seg: Vec<(XY, XY)>) -> Index {
        let seg: Vec<(XY, XY)> = seg.into_iter().filter(|s| s.0 != s.1 && [s.0, s.1].iter().flatten().all(|v| v.is_finite())).collect();
        let b = seg.iter().flat_map(|s| [s.0, s.1]).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        let mut x = Index { cell: ((b[2] - b[0]).max(b[3] - b[1]) / 150.0).max(3.0), seg, ..Default::default() };
        let c = |v: f64| (v / x.cell).floor() as i32;
        let (mut cells, mut rows): (HashMap<(i32, i32), Vec<u32>>, HashMap<i32, Vec<u32>>) = Default::default();
        for (k, (p, q)) in x.seg.iter().enumerate() {
            let (a, b) = if p[0] <= q[0] { (p, q) } else { (q, p) };
            for i in c(a[0])..=c(b[0]) {
                // Höhe der Kante in dieser Spalte
                let at = |v: f64| if b[0] - a[0] < 1e-12 { None } else { Some(a[1] + (b[1] - a[1]) * ((v - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0)) };
                let (y0, y1) = (at(i as f64 * x.cell).unwrap_or(a[1]), at((i + 1) as f64 * x.cell).unwrap_or(b[1]));
                for j in c(y0.min(y1))..=c(y0.max(y1)) {
                    cells.entry((i, j)).or_default().push(k as u32);
                }
            }
            for j in c(p[1].min(q[1]))..=c(p[1].max(q[1])) {
                rows.entry(j).or_default().push(k as u32);
            }
        }
        (x.cells, x.rows) = (cells, rows);
        x
    }
    fn inside(&self, q: XY) -> bool {
        let Some(l) = self.rows.get(&((q[1] / self.cell).floor() as i32)) else { return false };
        l.iter().map(|k| self.seg[*k as usize]).filter(|(a, b)| (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])).count() % 2 == 1
    }
    /// kommt eine Kante näher als `r`?
    fn near(&self, q: XY, r: f64) -> bool {
        if self.seg.is_empty() || r <= 0.0 {
            return false;
        }
        let c = |v: f64| (v / self.cell).floor() as i32;
        let close = |k: &u32| {
            let (a, b) = self.seg[*k as usize];
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
            (q[0] - a[0] - d[0] * t).hypot(q[1] - a[1] - d[1] * t) < r - 1e-9
        };
        (c(q[0] - r)..=c(q[0] + r)).any(|i| (c(q[1] - r)..=c(q[1] + r)).any(|j| self.cells.get(&(i, j)).is_some_and(|l| l.iter().any(close))))
    }
}
fn edges(r: &[XY], closed: bool) -> impl Iterator<Item = (XY, XY)> + '_ {
    (0..if closed { r.len() } else { r.len().saturating_sub(1) }).map(|i| (r[i], r[(i + 1) % r.len()]))
}

/// Wo auf einem Teil noch Platz ist
#[derive(Clone, Default)]
pub struct Guard {
    solid: Index,
    /// gravierte Flächen und alle Linien darauf
    area: Index,
    line: Index,
    busy: Vec<(XY, XY)>,
    /// Rahmen des Holzes
    pub b: [f64; 4],
}
impl Guard {
    /// `solid` = Holz mit seinen Löchern, `areas` = Ränder gravierter Flächen, `lines` = Linien (offen oder geschlossen)
    pub fn new(solid: &Multi, areas: &[Vec<XY>], lines: &[(Vec<XY>, bool)]) -> Guard {
        let mut g = Guard { solid: Index::new(solid.iter().flatten().flat_map(|r| edges(r, true)).collect()), b: crate::flatkit::span(solid), ..Default::default() };
        g.area = Index::new(areas.iter().flat_map(|r| edges(r, true)).collect());
        g.busy = lines.iter().flat_map(|(l, c)| edges(l, *c)).collect();
        g.line = Index::new(g.busy.clone());
        g
    }
    /// noch etwas dazu, dem alles Weitere ausweicht
    pub fn block(&mut self, lines: &[(Vec<XY>, bool)]) {
        self.busy.extend(lines.iter().flat_map(|(l, c)| edges(l, *c)));
        self.line = Index::new(self.busy.clone());
    }
    /// Holz, `rim` weg vom Rand und von Löchern, `web` weg von allem darauf
    pub fn free(&self, q: XY, rim: f64, web: f64) -> bool {
        self.solid.inside(q) && !self.area.inside(q) && !self.solid.near(q, rim) && !self.area.near(q, web) && !self.line.near(q, web)
    }
    /// Linien, nur soweit sie auf dem Holz liegen
    pub fn clipped(&self, l: &[ScoreLine]) -> Vec<ScoreLine> {
        l.iter().flat_map(|l| self.clip(l, 0.0, 0.0, 0.0)).collect()
    }
    /// die Stücke der Linie, die frei liegen; kürzere als `min` fallen weg
    pub fn clip(&self, l: &ScoreLine, rim: f64, web: f64, min: f64) -> Vec<ScoreLine> {
        const STEP: f64 = 0.5;
        // ein einzelner Punkt ist keine Linie
        if l.pts.len() < 2 {
            return vec![];
        }
        let ok = |q: XY| self.free(q, rim, web);
        let mix = |a: XY, b: XY, t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        // die Grenze zwischen frei (`a`) und nicht frei (`b`) auf 0,01 mm
        let border = |mut a: XY, mut b: XY| {
            while (a[0] - b[0]).hypot(a[1] - b[1]) > 0.01 {
                let m = mix(a, b, 0.5);
                if ok(m) { a = m } else { b = m }
            }
            a
        };
        let mut out: Vec<Vec<XY>> = vec![];
        let mut run: Vec<XY> = vec![];
        let (mut last, mut whole): (Option<(XY, bool)>, bool) = (None, true);
        for (a, b) in edges(&l.pts, l.closed) {
            let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / STEP).ceil().max(1.0) as usize;
            for k in 0..=n {
                let q = mix(a, b, k as f64 / n as f64);
                let on = ok(q);
                whole &= on;
                match (last, on) {
                    (Some((p, false)), true) => run = vec![border(q, p), q],
                    (Some((p, true)), false) => {
                        run.push(border(p, q));
                        out.push(std::mem::take(&mut run));
                    }
                    (_, true) if k == 0 || k == n || run.is_empty() => run.push(q),
                    _ => {}
                }
                last = Some((q, on));
            }
        }
        if whole {
            return vec![l.clone()];
        }
        if !run.is_empty() {
            // ein Ring, der mitten im Freien anfängt: Ende und Anfang gehören zusammen
            let joins = |f: &Vec<XY>| (f[0][0] - run[run.len() - 1][0]).hypot(f[0][1] - run[run.len() - 1][1]) < 1e-6;
            if l.closed && out.first().is_some_and(joins) {
                let f = out.remove(0);
                run.extend_from_slice(&f[1..]);
            }
            out.push(run);
        }
        let len = |p: &[XY]| p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>();
        out.into_iter()
            .map(|mut p| {
                p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-4);
                ScoreLine { pts: p, closed: false }
            })
            .filter(|p| p.pts.len() > 1 && len(&p.pts) >= min)
            .collect()
    }
}

/// Mitten für kleine Formen (jede passt in einen Kreis mit Ø `size`) in versetzten Reihen mit ihrer Nummer im Wechsel (`kinds`);
/// dazwischen bleibt `web` stehen, zum Rand `rim`. Höchstens `max`, sonst nichts (zweiter Wert `true`)
pub fn spots(g: &Guard, size: f64, web: f64, rim: f64, kinds: usize, max: usize) -> (Vec<(XY, usize)>, bool) {
    let (p, r) = (size + web, size / 2.0);
    if !(size > 0.0 && web >= 0.0 && g.b[2] > g.b[0]) || kinds == 0 {
        return (vec![], false);
    }
    let rs = p * 3f64.sqrt() / 2.0;
    let c = [(g.b[0] + g.b[2]) / 2.0, (g.b[1] + g.b[3]) / 2.0];
    let (ni, nj) = (((g.b[2] - g.b[0]) / p / 2.0).ceil() as i64 + 1, ((g.b[3] - g.b[1]) / rs / 2.0).ceil() as i64 + 1);
    if (2 * ni + 1).saturating_mul(2 * nj + 1) > 40 * max as i64 {
        return (vec![], true);
    }
    let mut out = vec![];
    for j in -nj..=nj {
        for i in -ni..=ni {
            let q = [c[0] + i as f64 * p + if j.rem_euclid(2) == 1 { p / 2.0 } else { 0.0 }, c[1] + j as f64 * rs];
            if g.free(q, r + rim, r + web) {
                out.push((q, (i + j).rem_euclid(kinds as i64) as usize));
                if out.len() > max {
                    return (vec![], true);
                }
            }
        }
    }
    (out, false)
}

/// Linien eines Musters über den Rahmen `b` und etwas darüber hinaus, `p` = Abstand, `turn` = Drehung in Grad
fn pattern(kind: &str, b: [f64; 4], p: f64, turn: f64) -> Vec<ScoreLine> {
    let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let r = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + p;
    let n = (r / p).ceil() as i64;
    let mut out: Vec<Vec<XY>> = vec![];
    let row = |f: &dyn Fn(f64) -> f64, y: f64, step: f64| -> Vec<XY> {
        let m = (r / step).ceil() as i64;
        (-m..=m).map(|i| [i as f64 * step, y + f(i as f64 * step)]).collect()
    };
    match kind {
        "grid" => {
            for k in -n..=n {
                let y = k as f64 * p;
                out.extend([vec![[-r, y], [r, y]], vec![[y, -r], [y, r]]]);
            }
        }
        "triangles" => {
            for a in 0..3 {
                let (s, co) = (a as f64 * PI / 3.0).sin_cos();
                for k in -n..=n {
                    let y = k as f64 * p;
                    out.push([[-r, y], [r, y]].iter().map(|q| [q[0] * co - q[1] * s, q[0] * s + q[1] * co]).collect());
                }
            }
        }
        "waves" => (-n - 1..=n + 1).for_each(|k| out.push(row(&|x| 0.32 * p * (x * PI / p).sin(), k as f64 * p, p / 10.0))),
        "zigzag" => (-n - 1..=n + 1).for_each(|k| out.push(row(&|x| if (x / p).round() as i64 % 2 == 0 { 0.0 } else { 0.8 * p }, k as f64 * p, p))),
        "herring" => {
            // Fischgrät: schräge Striche, Spalte für Spalte gespiegelt
            let w = 2.0 * p;
            let m = (r / w).ceil() as i64;
            for i in -m - 1..=m {
                let up = if i.rem_euclid(2) == 0 { w } else { -w };
                for k in -n - 2..=n + 2 {
                    out.push(vec![[i as f64 * w, k as f64 * p], [(i + 1) as f64 * w, k as f64 * p + up]]);
                }
            }
            (-m - 1..=m + 1).for_each(|i| out.push(vec![[i as f64 * w, -r], [i as f64 * w, r]]));
        }
        "bricks" => {
            let w = 2.2 * p;
            let m = (r / w).ceil() as i64 + 1;
            for k in -n..=n {
                let y = k as f64 * p;
                out.push(vec![[-r, y], [r, y]]);
                out.extend((-m..=m).map(|i| (i as f64 + if k.rem_euclid(2) == 0 { 0.0 } else { 0.5 }) * w).map(|x| vec![[x, y], [x, y + p]]));
            }
        }
        "scales" => {
            // jede Reihe Bögen sitzt auf den Spitzen der Reihe darunter
            let h = p / 2.0;
            for k in -2 * n - 1..=2 * n + 1 {
                let dx = if k.rem_euclid(2) == 0 { 0.0 } else { h };
                out.extend((-n - 1..=n + 1).map(|i| (0..=16).map(|s| PI + s as f64 * PI / 16.0).map(|a| [i as f64 * p + dx + h * a.cos(), k as f64 * h + h + h * a.sin()]).collect()));
            }
        }
        "honey" => {
            let s = p / 3f64.sqrt();
            let m = (r / (1.5 * s)).ceil() as i64;
            for k in -m - 1..=m + 1 {
                let (y, dx) = (k as f64 * 1.5 * s, if k.rem_euclid(2) == 0 { 0.0 } else { p / 2.0 });
                // Dachlinie der Reihe und die senkrechten Kanten darunter
                out.push((-2 * n - 2..=2 * n + 2).map(|i| [i as f64 * p / 2.0 + dx, y + if i.rem_euclid(2) == 0 { s / 2.0 } else { 0.0 }]).collect());
                out.extend((-n - 1..=n).map(|i| (i as f64 + 0.5) * p + dx).map(|x| vec![[x, y], [x, y - s]]));
            }
        }
        "rays" => {
            // nur jeder vierte Strahl reicht fast bis zur Mitte, die anderen fangen erst dort an, wo wieder Platz ist
            let k = ((PI * r / p).round() as i64).clamp(8, 360) / 4 * 4;
            for i in 0..k {
                let (s, co) = (i as f64 * 2.0 * PI / k as f64).sin_cos();
                let from = k as f64 * p * [0.03, 0.13, 0.065, 0.13][i as usize % 4];
                if from < r {
                    out.push(vec![[from * co, from * s], [r * co, r * s]]);
                }
            }
        }
        "weave" => {
            // Korbgeflecht: je drei Striche im Wechsel waagerecht und senkrecht
            let w = 3.0 * p;
            let m = (r / w).ceil() as i64;
            for i in -m - 1..=m {
                for j in -m - 1..=m {
                    for k in 0..3 {
                        let (a, b, c) = (i as f64 * w, j as f64 * w, (k as f64 + 0.5) * p);
                        out.push(if (i + j).rem_euclid(2) == 0 { vec![[a + 0.2 * p, b + c], [a + w - 0.2 * p, b + c]] } else { vec![[a + c, b + 0.2 * p], [a + c, b + w - 0.2 * p]] });
                    }
                }
            }
        }
        "cubes" => {
            // Sechsecke mit drei Kanten in der Mitte sehen aus wie gestapelte Würfel
            let w = 2.0 * p;
            let s = w / 3f64.sqrt();
            let (m, k) = ((r / w).ceil() as i64 + 1, (r / (1.5 * s)).ceil() as i64 + 1);
            let v = |c: XY, a: f64| [c[0] + s * a.to_radians().cos(), c[1] + s * a.to_radians().sin()];
            for j in -k..=k {
                for i in -m..=m {
                    let c = [(i as f64 + if j.rem_euclid(2) == 0 { 0.0 } else { 0.5 }) * w, j as f64 * 1.5 * s];
                    out.extend([vec![v(c, -30.0), v(c, 30.0), v(c, 90.0), v(c, 150.0)], vec![v(c, 30.0), c, v(c, 150.0)], vec![c, v(c, 270.0)]]);
                }
            }
        }
        "petals" => {
            // Kreise, die sich in ihren Mitten schneiden: Blüten aus sechs Blättern
            let w = 2.0 * p;
            let h = w * 3f64.sqrt() / 2.0;
            let (m, k) = ((r / w).ceil() as i64 + 1, (r / h).ceil() as i64 + 1);
            for j in -k..=k {
                for i in -m..=m {
                    let c = [(i as f64 + if j.rem_euclid(2) == 0 { 0.0 } else { 0.5 }) * w, j as f64 * h];
                    out.push((0..=36).map(|q| q as f64 * PI / 18.0).map(|a| [c[0] + w * a.cos(), c[1] + w * a.sin()]).collect());
                }
            }
        }
        "fans" => {
            // Fächer: drei Bögen ineinander, die Reihen davor verdecken den unteren Teil
            let w = 1.5 * p;
            let (m, k) = ((r / (2.0 * w)).ceil() as i64 + 1, (2.0 * r / w).ceil() as i64 + 2);
            let front = |q: XY| [[w, -w / 2.0], [-w, -w / 2.0], [0.0, -w]].iter().any(|c| len(q, *c) < w - 1e-6);
            // bei jedem Fächer gleich: die sichtbaren Stücke einmal
            let mut seen: Vec<Vec<XY>> = vec![];
            for f in [1.0, 0.7, 0.4] {
                let mut cur = vec![];
                for q in (0..=48).map(|i| PI * i as f64 / 48.0).map(|a| [f * w * a.cos(), f * w * a.sin()]) {
                    if !front(q) {
                        cur.push(q);
                    } else if !cur.is_empty() {
                        seen.push(std::mem::take(&mut cur));
                    }
                }
                seen.push(cur);
            }
            for j in -k..=k {
                for i in -m..=m {
                    let c = [(2 * i + j.rem_euclid(2)) as f64 * w, j as f64 * w / 2.0];
                    out.extend(seen.iter().filter(|s| s.len() > 1).map(|s| s.iter().map(|q| [q[0] + c[0], q[1] + c[1]]).collect()));
                }
            }
        }
        "plusses" | "confetti" => {
            let w = if kind == "plusses" { 1.7 * p } else { 1.25 * p };
            let h = w * 3f64.sqrt() / 2.0;
            let (m, k) = ((r / w).ceil() as i64 + 1, (r / h).ceil() as i64 + 1);
            for j in -k..=k {
                for i in -m..=m {
                    let c = [(i as f64 + if j.rem_euclid(2) == 0 { 0.0 } else { 0.5 }) * w, j as f64 * h];
                    let bar = |c: XY, a: f64, l: f64| vec![[c[0] - l * a.cos(), c[1] - l * a.sin()], [c[0] + l * a.cos(), c[1] + l * a.sin()]];
                    if kind == "plusses" {
                        out.extend([bar(c, 0.0, 0.42 * p), bar(c, PI / 2.0, 0.42 * p)]);
                    } else {
                        // Zufall, der bei gleichem Platz immer gleich ausfällt
                        let x = (i.wrapping_mul(7919) ^ j.wrapping_mul(104729)).wrapping_mul(2654435761).rem_euclid(1 << 32) as f64 / (1u64 << 32) as f64;
                        let y = (x * 97.0).fract();
                        out.push(bar([c[0] + 0.25 * p * (x - 0.5), c[1] + 0.25 * p * (y - 0.5)], x * PI, (0.28 + 0.14 * y) * p));
                    }
                }
            }
        }
        "wood" => {
            // Maserung: die Linien weichen den Ästen aus, jeder Ast ist ein kleiner Ring
            let (gx, gy) = (13.0 * p, 7.0 * p);
            let (m, k) = ((r / gx).ceil() as i64 + 1, (r / gy).ceil() as i64 + 1);
            let knots: Vec<XY> = (-k..=k).flat_map(|j| (-m..=m).map(move |i| [(i as f64 + 0.37 * j.rem_euclid(3) as f64) * gx + 3.0 * p, ((j as f64 * gy / p).round() + 0.5) * p])).collect();
            for i in -n - 1..=n + 1 {
                let y = i as f64 * p;
                let line = |x: f64| y + knots.iter().filter(|q| (q[0] - x).abs() < 9.0 * p && (q[1] - y).abs() < 12.0 * p).map(|q| {
                    let d = y - q[1];
                    d.signum() * 1.15 * p * (-((x - q[0]) / (2.4 * p)).powi(2)).exp() * (-d.abs() / (2.6 * p)).exp()
                }).sum::<f64>() + 0.2 * p * (x / (6.0 * p) + 0.2 * i as f64).sin();
                let c = (2.0 * r / (0.4 * p)).ceil() as i64;
                out.push((0..=c).map(|q| -r + q as f64 * 0.4 * p).map(|x| [x, line(x)]).collect());
            }
            for q in &knots {
                out.push((0..=32).map(|a| a as f64 * PI / 16.0).map(|a| [q[0] + 1.3 * p * a.cos(), q[1] + 0.55 * p * a.sin()]).collect());
            }
        }
        "topo" => {
            // Höhenlinien: Ringe, die langsam ihre Form ändern
            for k in 1..=2 * n {
                let z = k as f64;
                let c = crate::flatkit::steps(z * p).max(48);
                out.push((0..=c).map(|i| (i % c) as f64 * 2.0 * PI / c as f64).map(|a| {
                    let q = z * p * (1.0 + 0.16 * (2.0 * a + 0.05 * z).sin() + 0.1 * (3.0 * a - 0.04 * z).sin() + 0.05 * (5.0 * a + 0.03 * z).sin());
                    [q * a.cos(), q * a.sin()]
                }).collect());
            }
        }
        "spiral" => {
            let (mut a, mut l) = (0.0f64, vec![]);
            while a * p / (2.0 * PI) < r {
                let q = a * p / (2.0 * PI);
                l.push([q * a.cos(), q * a.sin()]);
                a += 2.0 * PI / crate::flatkit::steps(q).max(24) as f64;
            }
            out.push(l);
        }
        "rings" => {
            return (1..=n)
                .map(|k| ScoreLine { pts: crate::flatkit::circle(c, k as f64 * p), closed: true })
                .collect();
        }
        _ => (-n..=n).for_each(|k| out.push(vec![[-r, k as f64 * p], [r, k as f64 * p]])),
    }
    let (s, co) = turn.to_radians().sin_cos();
    out.into_iter().map(|l| ScoreLine { pts: l.into_iter().map(|q| [c[0] + q[0] * co - q[1] * s, c[1] + q[0] * s + q[1] * co]).collect(), closed: false }).collect()
}
/// Linien-Muster auf dem freien Holz
pub fn lines(g: &Guard, kind: &str, p: f64, turn: f64, rim: f64, web: f64) -> Vec<ScoreLine> {
    if !(p >= 0.5 && g.b[2] > g.b[0]) {
        return vec![];
    }
    // bei kurzen Strichen bliebe am Rand sonst nur ein Punkt stehen
    let min = if ["weave", "plusses", "confetti"].contains(&kind) { 0.4 } else { 0.15 };
    pattern(kind, g.b, p, turn).iter().flat_map(|l| g.clip(l, rim, web, (min * p).max(0.6))).collect()
}

fn len(a: XY, b: XY) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn turn_at(r: &[XY], i: usize) -> f64 {
    let n = r.len();
    let (a, b, c) = (r[(i + n - 1) % n], r[i % n], r[(i + 1) % n]);
    ((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])) / (len(a, b) * len(b, c)).max(1e-12)
}
/// ohne Punkte, die mitten auf einer geraden Kante liegen
fn straight(mut r: Vec<XY>) -> Vec<XY> {
    let mut i = 0;
    while r.len() > 3 && i < r.len() {
        let n = r.len();
        let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
        let on = turn_at(&r, i).abs() < 1e-6 && (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) >= 0.0;
        if len(a, b) < 1e-6 || on {
            r.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    r
}
/// Umriss ohne die Zinken einer Steckverbindung (gleich hohe Stufen mit rechten Winkeln): eine Linie daran entlang soll gerade sein.
/// Alles andere bleibt, wie es ist
pub fn without_teeth(ring: &[XY]) -> Vec<XY> {
    let mut r = ring.to_vec();
    if r.len() > 1 && r[0] == r[r.len() - 1] {
        r.pop();
    }
    if crate::polyoffset::polygon_area(&r) < 0.0 {
        r.reverse();
    }
    let mut r = straight(r);
    let (left, right) = (|r: &[XY], i: usize| turn_at(r, i) > 0.99, |r: &[XY], i: usize| turn_at(r, i) < -0.99);
    // Stufe von Punkt i zum nächsten: außen links herum, innen rechts herum
    let step = |r: &[XY], i: usize| -> Option<f64> {
        let j = (i + 1) % r.len();
        let l = len(r[i], r[j]);
        (l <= 30.0 && (left(r, i) && right(r, j) || right(r, i) && left(r, j))).then_some(l)
    };
    let all: Vec<f64> = (0..r.len()).filter_map(|i| step(&r, i)).collect();
    let Some(t) = all.iter().copied().max_by_key(|t| all.iter().filter(|o| (*o - t).abs() < 0.05).count()) else { return r };
    if all.iter().filter(|o| (*o - t).abs() < 0.05).count() < 4 {
        return r;
    }
    let is = |r: &[XY], i: usize| step(r, i).is_some_and(|l| (l - t).abs() < 0.05);
    for _ in 0..4 * r.len() {
        let n = r.len();
        if n < 6 {
            break;
        }
        let at = |k: usize| k % n;
        // ganzer Zinken: rechts, links, links, rechts
        if let Some(i) = (0..n).find(|&i| right(&r, i) && is(&r, i) && is(&r, at(i + 2)) && left(&r, at(i + 2)) && len(r[at(i + 1)], r[at(i + 2)]) <= 80.0) {
            let gone = [at(i + 1), at(i + 2)];
            r = r.iter().enumerate().filter(|(k, _)| !gone.contains(k)).map(|(_, q)| *q).collect();
            r = straight(r);
            continue;
        }
        // halber Zinken an einer Ecke, davor oder dahinter
        let found = (0..n).find_map(|i| {
            if right(&r, i) && is(&r, i) && left(&r, at(i + 2)) && len(r[at(i + 1)], r[at(i + 2)]) <= 80.0 {
                let (a, b, c) = (r[i], r[at(i + 1)], r[at(i + 2)]);
                return Some((at(i + 1), at(i + 2), [c[0] + a[0] - b[0], c[1] + a[1] - b[1]]));
            }
            if left(&r, i) && is(&r, i) && left(&r, at(i + n - 1)) && len(r[at(i + n - 1)], r[i]) <= 80.0 {
                let (c, d, e) = (r[at(i + n - 1)], r[i], r[at(i + 1)]);
                return Some((i, at(i + n - 1), [c[0] + e[0] - d[0], c[1] + e[1] - d[1]]));
            }
            None
        });
        let Some((gone, corner, to)) = found else { break };
        r[corner] = to;
        r.remove(gone);
        r = straight(r);
    }
    r
}

/// Punkte im Abstand `step` auf einem Ring (so geändert, dass es aufgeht), dazu die Ecken; mit der Länge bis dorthin
fn walk(r: &[XY], step: f64) -> (Vec<(XY, f64, bool)>, f64) {
    let (mut out, mut s) = (vec![], 0.0);
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let l = len(a, b);
        let n = (l / step).ceil().max(1.0) as usize;
        let sharp = turn_at(r, i).abs() > 0.35;
        out.extend((0..n).map(|k| k as f64 / n as f64).map(|t| ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], s + l * t, sharp && t == 0.0)));
        s += l;
    }
    (out, s)
}
/// Zierlinie im Abstand `gap` innen am Umriss entlang: Linien und (bei Punkten) kleine gefüllte Kreise.
/// `outer` = Umrisse ohne Löcher; an Löchern und Gravuren hört sie auf
pub fn border(g: &Guard, outer: &[Vec<XY>], style: &str, gap: f64) -> (Vec<ScoreLine>, Vec<Vec<XY>>) {
    let (mut out, mut dots) = (vec![], vec![]);
    let web = 1.0;
    let rings = |d: f64| -> Vec<Vec<XY>> {
        outer.iter().flat_map(|o| crate::polyoffset::offset_polygon(&without_teeth(o), -d, 0.02)).map(|r| crate::polyoffset::simplify_polygon(&r, 0.02)).filter(|r| r.len() > 2).collect()
    };
    let rim = (gap * 0.9).min(2.0);
    let mut put = |pts: Vec<XY>, closed: bool, min: f64| out.extend(g.clip(&ScoreLine { pts, closed }, rim, web, min));
    for r in rings(gap) {
        match style {
            "dash" => {
                // Strich und Lücke gehen am Ring genau auf
                let (pts, all) = walk(&r, 0.5);
                let n = (all / 6.0).round().max(2.0);
                let mut cur: Vec<XY> = vec![];
                for (q, s, _) in &pts {
                    if (s / all * n).fract() < 0.64 {
                        cur.push(*q);
                    } else if !cur.is_empty() {
                        put(crate::polyoffset::simplify_polyline(&std::mem::take(&mut cur), 0.01), false, 1.0);
                    }
                }
                if !cur.is_empty() {
                    put(crate::polyoffset::simplify_polyline(&cur, 0.01), false, 1.0);
                }
            }
            "dots" => {
                let (pts, all) = walk(&r, 0.25);
                let n = (all / 4.5).round().max(3.0);
                let mut next = 0.0;
                for (q, s, _) in &pts {
                    if s / all * n >= next && next < n {
                        next += 1.0;
                        if g.free(*q, 0.6 + rim * 0.5, 0.6 + web) {
                            dots.push((0..16).map(|i| i as f64 * PI / 8.0).map(|a| [q[0] + 0.6 * a.cos(), q[1] + 0.6 * a.sin()]).collect());
                        }
                    }
                }
            }
            "ticks" => {
                let (pts, all) = walk(&r, 0.25);
                let n = (all / gap.clamp(2.0, 6.0)).round().max(8.0);
                let mut next = 0.0;
                for (i, (q, s, _)) in pts.iter().enumerate() {
                    if s / all * n >= next && next < n {
                        next += 1.0;
                        let (a, b) = (pts[(i + pts.len() - 1) % pts.len()].0, pts[(i + 1) % pts.len()].0);
                        let l = len(a, b).max(1e-9);
                        let h = (0.3 * gap).min(2.0);
                        let d = [-(b[1] - a[1]) / l * h, (b[0] - a[0]) / l * h];
                        put(vec![[q[0] - d[0], q[1] - d[1]], [q[0] + d[0], q[1] + d[1]]], false, h);
                    }
                }
            }
            "chainheart" | "chainstar" | "chainleaf" => {
                let d = (0.64 * gap).clamp(1.6, 9.0);
                let Some(tile) = crate::boxpattern::tile(&style[5..]) else { continue };
                let (pts, all) = walk(&r, 0.25);
                let n = (all / (1.7 * d)).round().max(4.0);
                let mut next = 0.0;
                for (i, (q, s, _)) in pts.iter().enumerate() {
                    if s / all * n >= next && next < n {
                        next += 1.0;
                        // Herzen und Sterne stehen aufrecht, Blätter folgen dem Rand
                        let (a, b) = (pts[(i + pts.len() - 1) % pts.len()].0, pts[(i + 1) % pts.len()].0);
                        let turn = if style == "chainleaf" { (b[1] - a[1]).atan2(b[0] - a[0]) - PI / 2.0 } else { 0.0 };
                        if g.free(*q, d / 2.0 + rim * 0.5, d / 2.0 + web) {
                            dots.push(crate::motifs::put(&tile, *q, d, turn));
                        }
                    }
                }
            }
            "wave" | "teeth" | "scallop" | "rope" => {
                let (pts, all) = walk(&r, 0.5);
                let n = (all / (if style == "rope" { 3.0 } else { 4.0 } * gap.clamp(2.0, 6.0))).round().max(4.0);
                let a = (gap * 0.35).min(2.0);
                let corners: Vec<f64> = pts.iter().filter(|p| p.2).map(|p| p.1).collect();
                let k = pts.len();
                let up = |u: f64| match style {
                    "teeth" => 4.0 * (u.fract() - 0.5).abs() - 1.0,
                    "scallop" => 2.0 * (PI * u).sin().abs() - 1.0,
                    _ => (u * 2.0 * PI).sin(),
                };
                let make = |side: f64| (0..k)
                    .map(|i| {
                        let ((p, _, _), (q, s, _), (e, _, _)) = (pts[(i + k - 1) % k], pts[i], pts[(i + 1) % k]);
                        // an einer Ecke wird die Welle flach, sonst springt sie dort
                        let calm = corners.iter().map(|c| (c - s).abs().min(all - (c - s).abs())).fold(f64::MAX, f64::min).min(4.0) / 4.0;
                        let (d, l) = ([e[0] - p[0], e[1] - p[1]], len(p, e).max(1e-9));
                        let h = side * a * calm * up(s / all * n);
                        [q[0] - d[1] / l * h, q[1] + d[0] / l * h]
                    })
                    .collect::<Vec<_>>();
                // Kordel: zwei Wellen gegeneinander
                for side in if style == "rope" { &[1.0, -1.0][..] } else { &[1.0] } {
                    put(crate::polyoffset::simplify_polygon(&make(*side), 0.02), true, 3.0);
                }
            }
            _ => put(r, true, 3.0),
        }
    }
    if style == "double" {
        rings(gap + (gap * 0.4).clamp(1.2, 4.0)).into_iter().for_each(|r| put(r, true, 3.0));
    }
    (out, dots)
}

/// Mitten der Löcher mit Ø `d`: `dist` vom Rand, bei runden Ecken so weit nach innen, bis der Abstand stimmt
pub fn holes(g: &Guard, which: &str, d: f64, dist: f64) -> Vec<XY> {
    let b = g.b;
    let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let from: &[(f64, f64)] = match which {
        "top" => &[(0.0, 1.0)],
        "two" => &[(-1.0, 1.0), (1.0, 1.0)],
        "four" => &[(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)],
        "sides" => &[(-1.0, 0.0), (1.0, 0.0)],
        "ends" => &[(0.0, 1.0), (0.0, -1.0)],
        "bottom" => &[(0.0, -1.0)],
        _ => &[],
    };
    let mut out: Vec<XY> = vec![];
    for (x, y) in from {
        let a = [mid[0] + x * ((b[2] - b[0]) / 2.0 - dist), mid[1] + y * ((b[3] - b[1]) / 2.0 - dist)];
        let way = len(a, mid);
        let n = (way / 0.5).ceil().max(1.0) as usize;
        let spot = (0..=n).map(|k| k as f64 / n as f64).map(|t| [a[0] + (mid[0] - a[0]) * t, a[1] + (mid[1] - a[1]) * t]).find(|q| g.free(*q, dist, d / 2.0 + 2.0));
        out.extend(spot.filter(|q| out.iter().all(|o| len(*o, *q) > d + 2.0)));
    }
    out
}

/// freie Stelle für ein Feld `w` × `h` (Mitte), möglichst weit unten links
pub fn spot(g: &Guard, w: f64, h: f64, rim: f64, web: f64) -> Option<XY> {
    let b = g.b;
    let step = (w.min(h) / 2.0).max(1.0);
    let ticks = |l: f64| -> Vec<f64> {
        let n = (l / 1.5).ceil().max(1.0) as usize;
        (0..=n).map(|k| l * (k as f64 / n as f64 - 0.5)).collect()
    };
    let (tx, ty) = (ticks(w), ticks(h));
    let range = |lo: f64, hi: f64| -> Vec<f64> { (0..).map(|k| lo + k as f64 * step).take_while(|v| *v <= hi + 1e-9).collect() };
    let (xs, ys) = (range(b[0] + rim + w / 2.0, b[2] - rim - w / 2.0), range(b[1] + rim + h / 2.0, b[3] - rim - h / 2.0));
    ys.iter().flat_map(|y| xs.iter().map(move |x| [*x, *y])).find(|c| g.free(*c, rim, web) && ty.iter().all(|dy| tx.iter().all(|dx| g.free([c[0] + dx, c[1] + dy], rim, web))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{area_of, circle, cut, rect};

    fn plate() -> (Multi, Guard) {
        let m = cut(rect(0.0, 0.0, 120.0, 80.0), &[area_of(circle([90.0, 40.0], 10.0))]).unwrap();
        let g = Guard::new(&m, &[vec![[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]]], &[(vec![[50.0, 5.0], [50.0, 75.0]], false)]);
        (m, g)
    }
    /// Abstand zum Rand der Platte, zum Loch, zur Gravur und zur Linie, von Hand
    fn gaps(q: XY) -> (f64, f64) {
        let rim = q[0].min(120.0 - q[0]).min(q[1]).min(80.0 - q[1]).min(len(q, [90.0, 40.0]) - 10.0);
        let sq = (10.0 - q[0]).max(q[0] - 30.0).max(0.0).hypot((10.0 - q[1]).max(q[1] - 30.0).max(0.0));
        let line = (q[0] - 50.0).hypot((5.0 - q[1]).max(q[1] - 75.0).max(0.0));
        (rim, sq.min(line))
    }

    #[test]
    fn the_guard_knows_where_there_is_room() {
        let (_, g) = plate();
        for i in 0..=130 {
            for j in 0..=90 {
                let q = [i as f64 + 0.013 - 5.0, j as f64 + 0.017 - 5.0];
                let (rim, web) = gaps(q);
                // der Kreis ist ein Vieleck: haarscharf an der Grenze zählt nicht
                if (rim - 3.0).abs() > 0.02 {
                    assert_eq!(g.free(q, 3.0, 2.0), rim >= 3.0 && web >= 2.0, "{q:?}");
                }
            }
        }
    }
    #[test]
    fn shapes_keep_their_distance() {
        let (_, g) = plate();
        let (l, many) = spots(&g, 8.0, 2.0, 3.0, 2, 1000);
        assert!(l.len() > 25 && !many, "{}", l.len());
        assert!(l.iter().any(|s| s.1 == 0) && l.iter().any(|s| s.1 == 1));
        for (k, (q, _)) in l.iter().enumerate() {
            let (rim, web) = gaps(*q);
            assert!(rim >= 7.0 - 0.03 && web >= 6.0 - 1e-6, "{q:?}");
            assert!(l[..k].iter().all(|(o, _)| len(*o, *q) >= 10.0 - 1e-6));
        }
        assert_eq!(spots(&g, 1.0, 0.2, 1.0, 1, 100), (vec![], true));
        assert!(spots(&g, 200.0, 1.0, 1.0, 1, 100).0.is_empty());
    }
    #[test]
    fn line_patterns_end_at_the_rim_and_fill_the_wood() {
        let (_, g) = plate();
        for kind in LINES {
            for turn in [0.0, 30.0] {
                let l = lines(&g, kind, 7.0, turn, 3.0, 2.0);
                let mut total = 0.0;
                for q in &l {
                    assert!(q.pts.len() > 1, "{kind}");
                    total += q.pts.windows(2).map(|w| len(w[0], w[1])).sum::<f64>();
                    for w in q.pts.windows(2) {
                        for t in [0.0, 0.3, 0.5, 0.8, 1.0] {
                            let (rim, web) = gaps([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
                            assert!(rim > 2.95 && web > 1.95, "{kind} {turn}: {rim} {web}");
                        }
                    }
                }
                // etwa 7000 mm² frei, alle 7 mm eine Linie: gegen 1000 mm; dichter gekreuzte Muster mehr, Strahlen weniger
                assert!((400.0..4200.0).contains(&total), "{kind} {turn}: {total}");
                // in jedem Viertel liegt etwas
                for (x, y) in [(0.0, 0.0), (60.0, 0.0), (0.0, 40.0), (60.0, 40.0)] {
                    assert!(l.iter().flat_map(|q| &q.pts).any(|q| q[0] > x && q[0] < x + 60.0 && q[1] > y && q[1] < y + 40.0), "{kind}");
                }
            }
        }
    }
    #[test]
    fn teeth_do_not_show_in_the_border() {
        // Platte 100 × 60 mit 5 mm hohen Zinken oben und unten, 10 breit; die Ecken oben gehören zu ihr
        let mut r: Vec<XY> = vec![];
        for k in 0..5 {
            let x = 20.0 * k as f64;
            r.extend([[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 5.0], [x + 20.0, 5.0]]);
        }
        r.extend([[100.0, 65.0], [90.0, 65.0], [90.0, 60.0]]);
        for k in (0..4).rev() {
            let x = 20.0 * k as f64;
            r.extend([[x + 20.0, 60.0], [x + 20.0, 65.0], [x + 10.0, 65.0], [x + 10.0, 60.0]]);
        }
        r.extend([[0.0, 60.0]]);
        let base = without_teeth(&r);
        let s = crate::motifs::bounds(&base);
        assert_eq!(base.len(), 4, "{base:?}");
        assert_eq!(s, [0.0, 5.0, 100.0, 60.0]);
        // ein Stern, ein L und ein Kreis haben keine Zinken
        let star = crate::seasonshapes::star_points(0.0, 0.0, 5, 40.0, 18.0);
        assert_eq!(without_teeth(&star).len(), star.len());
        let l = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [20.0, 20.0], [20.0, 90.0], [0.0, 90.0]];
        assert_eq!(without_teeth(&l), l);
        let c = circle([0.0, 0.0], 30.0);
        assert_eq!(without_teeth(&c).len(), c.len());
        // und umgekehrt herum aufgezählt dasselbe
        r.reverse();
        assert_eq!(crate::motifs::bounds(&without_teeth(&r)), [0.0, 5.0, 100.0, 60.0]);
    }
    #[test]
    fn borders_run_beside_the_edge() {
        let (m, g) = plate();
        for style in BORDERS {
            let (l, dots) = border(&g, &[m[0][0].clone()], style, 5.0);
            let filled = style == "dots" || style.starts_with("chain");
            assert_eq!((dots.is_empty(), l.is_empty()), (!filled, filled), "{style}");
            let far = if style == "double" { 7.0 } else { 5.0 };
            for q in l.iter().flat_map(|l| &l.pts).chain(dots.iter().flatten()) {
                let rim = q[0].min(120.0 - q[0]).min(q[1]).min(80.0 - q[1]);
                assert!(rim > 5.0 - 1.85 && rim < far + 1.85, "{style} {q:?}");
            }
            let long: f64 = l.iter().map(|q| edges(&q.pts, q.closed).map(|(a, b)| len(a, b)).sum::<f64>()).sum();
            // Umlauf 360 mm; die Linie bei x = 50 unterbricht oben und unten
            let want = match style {
                "line" => 330.0..362.0,
                "double" => 640.0..710.0,
                "dash" => 190.0..250.0,
                "dots" | "chainheart" | "chainstar" | "chainleaf" => 0.0..0.1,
                "rope" => 680.0..800.0,
                "ticks" => 180.0..230.0,
                _ => 330.0..420.0,
            };
            assert!(want.contains(&long), "{style}: {long}");
        }
        // ein schmaler Streifen hat keinen Platz dafür
        let thin = rect(0.0, 0.0, 100.0, 8.0);
        assert!(border(&Guard::new(&thin, &[], &[]), &[thin[0][0].clone()], "line", 5.0).0.is_empty());
    }
    #[test]
    fn holes_sit_in_the_corners_and_move_in_on_round_parts() {
        let m = rect(0.0, 0.0, 120.0, 80.0);
        let g = Guard::new(&m, &[], &[]);
        assert_eq!(holes(&g, "four", 5.0, 8.0), vec![[8.0, 72.0], [112.0, 72.0], [112.0, 8.0], [8.0, 8.0]]);
        assert_eq!(holes(&g, "top", 5.0, 8.0), vec![[60.0, 72.0]]);
        assert_eq!(holes(&g, "sides", 5.0, 8.0), vec![[8.0, 40.0], [112.0, 40.0]]);
        assert_eq!(holes(&g, "ends", 5.0, 8.0), vec![[60.0, 72.0], [60.0, 8.0]]);
        assert_eq!(holes(&g, "bottom", 5.0, 8.0), vec![[60.0, 8.0]]);
        let r = area_of(circle([0.0, 0.0], 50.0));
        let g = Guard::new(&r, &[], &[]);
        for q in holes(&g, "four", 5.0, 8.0) {
            assert!((41.0..42.05).contains(&len(q, [0.0, 0.0])), "{q:?}");
        }
        // zu klein für vier: keins liegt auf dem anderen
        let s = rect(0.0, 0.0, 20.0, 20.0);
        assert!(holes(&Guard::new(&s, &[], &[]), "four", 8.0, 9.0).len() < 4);
    }
    #[test]
    fn a_number_finds_the_lower_left_corner() {
        let (_, g) = plate();
        let q = spot(&g, 6.0, 5.0, 2.0, 1.0).unwrap();
        assert!(q[0] < 7.0 && q[1] < 6.0, "{q:?}");
        assert!(spot(&g, 100.0, 60.0, 2.0, 1.0).is_none());
        // weicht einer vollen Ecke aus
        let mut g = g;
        g.block(&[(vec![[0.0, 0.0], [40.0, 0.0], [40.0, 3.0], [0.0, 3.0]], true)]);
        let q = spot(&g, 6.0, 5.0, 2.0, 1.0).unwrap();
        assert!(q[1] > 6.4 || q[0] > 43.9, "{q:?}");
    }
}
