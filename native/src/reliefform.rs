//! 3D-FORMEN AUS LINIEN für „Relief zusammensetzen“ (Teil dort: reliefmix.rs `Src::Form`) – nur Rechnung, ohne Oberfläche.
//!  - `Rail`:   ein Querschnitt läuft an einer Linie entlang (Leiste, Seil, Zopf, Ranke)
//!  - `Two`:    ein Querschnitt füllt den Raum zwischen zwei Linien (Blatt, Zierrahmen mit wechselnder Breite)
//!  - `Column`: ein Umriss, um seine Längsachse gedreht (Säule, Vase), davon die obere Hälfte
//!  - `Bowl`:   eine Linie, um ihre linke Seite gedreht (Schale, Rosette)
//! Die Linien stehen auf ein Feld von 1 × 1 gebracht in der Form, Breite und Höhe kommen vom Teil. 0 = hier ist nichts.
use crate::relief::{HeightField, VPt};
use serde_json::{json, Value};
use std::f64::consts::PI;

const SAMPLES: usize = 400;
const MAX_POINTS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Rail,
    Two,
    Column,
    Bowl,
}
pub const KINDS: [(Kind, &str); 4] = [(Kind::Rail, "rail"), (Kind::Two, "two"), (Kind::Column, "column"), (Kind::Bowl, "bowl")];
pub const SECTIONS: [&str; 6] = ["round", "roof", "flat", "cove", "ogee", "own"];
pub const ENDS: [&str; 3] = ["flat", "round", "point"];
pub const PATTERNS: [&str; 3] = ["none", "rope", "braid"];

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pts: Vec<VPt>,
    pub closed: bool,
}

/// Was sich nach dem Hinzufügen nicht mehr ändert
#[derive(Debug)]
pub struct Form {
    pub kind: Kind,
    rails: Vec<Line>,
    /// Rail/Two: eigener Querschnitt (leer = keiner), Column: halbe Dicke entlang der Achse, Bowl: Höhe von der Mitte zum Rand
    line: Vec<f64>,
}

/// Was man am Teil einstellt
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub section: String,
    pub ends: String,
    pub pattern: String,
    /// Länge einer Windung (mm)
    pub pitch: f64,
    /// Two: schmale Stellen sind auch niedriger
    pub follow: bool,
    pub swap: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { section: "round".into(), ends: "flat".into(), pattern: "none".into(), pitch: 20.0, follow: true, swap: false }
    }
}

/// Neue Form: Maße des Teils, Drehung und ein Vorschlag für die Höhe (alles mm bzw. Grad)
#[derive(Debug)]
pub struct Made {
    pub form: Form,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub height: Option<f64>,
}

fn len(a: &VPt, b: &VPt) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}
fn bounds(p: &[VPt]) -> [f64; 4] {
    p.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)])
}
impl Line {
    /// Punkte mit Länge bis dorthin; geschlossen: der erste Punkt steht am Ende noch einmal
    fn walk(&self) -> (Vec<VPt>, Vec<f64>) {
        let mut p: Vec<VPt> = Vec::with_capacity(self.pts.len() + 1);
        for q in self.pts.iter().chain(self.closed.then(|| &self.pts[0])) {
            if p.last().is_none_or(|l| len(l, q) > 1e-9) {
                p.push(VPt { x: q.x, y: q.y });
            }
        }
        let mut s = vec![0.0];
        for w in p.windows(2) {
            s.push(s[s.len() - 1] + len(&w[0], &w[1]));
        }
        (p, s)
    }
    fn length(&self) -> f64 {
        self.walk().1.last().copied().unwrap_or(0.0)
    }
    /// n + 1 Punkte in gleichen Abständen
    fn even(&self, n: usize) -> Vec<VPt> {
        let (p, s) = self.walk();
        let all = s[s.len() - 1];
        let mut i = 0;
        (0..=n)
            .map(|k| {
                let at = all * k as f64 / n as f64;
                while i + 2 < p.len() && s[i + 1] < at {
                    i += 1;
                }
                let t = ((at - s[i]) / (s[i + 1] - s[i])).clamp(0.0, 1.0);
                VPt { x: p[i].x + (p[i + 1].x - p[i].x) * t, y: p[i].y + (p[i + 1].y - p[i].y) * t }
            })
            .collect()
    }
    fn map(&self, f: impl Fn(&VPt) -> VPt) -> Line {
        Line { pts: self.pts.iter().map(f).collect(), closed: self.closed }
    }
}

/// Größtes y über der Breite, SAMPLES + 1 Stellen von links nach rechts
fn over_x(p: &[VPt]) -> Vec<f64> {
    let b = bounds(p);
    let w = (b[2] - b[0]).max(1e-9);
    let mut out = vec![f64::NEG_INFINITY; SAMPLES + 1];
    let pos = |x: f64| (x - b[0]) / w * SAMPLES as f64;
    for s in p.windows(2) {
        let (a, c) = if s[0].x <= s[1].x { (&s[0], &s[1]) } else { (&s[1], &s[0]) };
        let (i, j) = (pos(a.x), pos(c.x));
        for (k, o) in out.iter_mut().enumerate().take((j + 1e-6).floor() as usize + 1).skip((i - 1e-6).ceil().max(0.0) as usize) {
            let y = if j - i < 1e-9 { a.y.max(c.y) } else { a.y + (c.y - a.y) * ((k as f64 - i) / (j - i)).clamp(0.0, 1.0) };
            *o = o.max(y);
        }
    }
    for k in 1..out.len() {
        if !out[k].is_finite() {
            out[k] = out[k - 1];
        }
    }
    out
}
/// auf 0 … 1 bringen; None = überall gleich
fn unit(mut v: Vec<f64>, low: f64) -> Option<(Vec<f64>, f64)> {
    let top = v.iter().copied().fold(f64::NEG_INFINITY, f64::max) - low;
    if !(top > 1e-6) || !top.is_finite() {
        return None;
    }
    v.iter_mut().for_each(|x| *x = r6(((*x - low) / top).clamp(0.0, 1.0)));
    Some((v, top))
}
fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Aus den gewählten Linien (mm). Rail: die längste ist der Weg, eine kürzere dazu der eigene Querschnitt; Two genauso mit
/// zwei Wegen. Err = Text-Schlüssel, was fehlt
pub fn make(kind: Kind, lines: &[Line], band: f64) -> Result<Made, &'static str> {
    let mut l: Vec<Line> = lines.iter().filter(|q| q.pts.len() >= 2 && q.pts.iter().all(|p| p.x.is_finite() && p.y.is_finite()) && q.length() > 1e-3).cloned().collect();
    if l.iter().map(|q| q.pts.len()).sum::<usize>() > MAX_POINTS {
        return Err("rmx.f.points");
    }
    l.sort_by(|a, b| b.length().total_cmp(&a.length()));
    let need = match kind {
        Kind::Rail => (1, 2, "rmx.f.needRail"),
        Kind::Two => (2, 3, "rmx.f.needTwo"),
        Kind::Column => (1, 1, "rmx.f.needColumn"),
        Kind::Bowl => (1, 1, "rmx.f.needBowl"),
    };
    if l.len() < need.0 || l.len() > need.1 {
        return Err(need.2);
    }
    let made = |rails, line, w, h, rot, height: Option<f64>| Made { form: Form { kind, rails, line }, w: r6(w), h: r6(h), rot: r6(rot), height: height.map(r6) };
    match kind {
        Kind::Rail | Kind::Two => {
            let n = need.0;
            let own = match l.get(n) {
                Some(s) if s.closed => return Err("rmx.f.secOpen"),
                Some(s) => unit(over_x(&s.pts), bounds(&s.pts)[1]).ok_or("rmx.f.secOpen")?.0,
                None => vec![],
            };
            l.truncate(n);
            if n == 2 {
                if l[0].closed != l[1].closed {
                    return Err("rmx.f.sameKind");
                }
                let b = std::mem::replace(&mut l[1], Line { pts: vec![], closed: false });
                l[1] = side_by_side(&l[0], b);
            }
            let all: Vec<VPt> = l.iter().flat_map(|q| q.pts.iter().map(|p| VPt { x: p.x, y: p.y })).collect();
            let b = bounds(&all);
            let (w, h) = (b[2] - b[0], b[3] - b[1]);
            let at = |v: f64, lo: f64, d: f64| if d > 1e-6 { r6((v - lo) / d) } else { 0.5 };
            let rails = l.iter().map(|q| q.map(|p| VPt { x: at(p.x, b[0], w), y: at(p.y, b[1], h) })).collect();
            let m = if kind == Kind::Rail { band } else { 0.0 };
            Ok(made(rails, own, w + m, h + m, 0.0, None))
        }
        Kind::Column => {
            let q = &l[0];
            let (a, z) = (&q.pts[0], &q.pts[q.pts.len() - 1]);
            // offen: gedreht wird um die Verbindung von Anfang und Ende; geschlossen: um die lange Seite
            let b = bounds(&q.pts);
            let rot = if !q.closed {
                (z.y - a.y).atan2(z.x - a.x)
            } else if b[3] - b[1] > b[2] - b[0] {
                PI / 2.0
            } else {
                0.0
            };
            let (s, c) = rot.sin_cos();
            let flat: Vec<VPt> = q.walk().0.iter().map(|p| VPt { x: (p.x - a.x) * c + (p.y - a.y) * s, y: (p.y - a.y) * c - (p.x - a.x) * s }).collect();
            let up = over_x(&flat);
            let down = over_x(&flat.iter().map(|p| VPt { x: p.x, y: -p.y }).collect::<Vec<_>>());
            let r = up.iter().zip(&down).map(|(u, d)| if q.closed { (u + d) / 2.0 } else { u.max(*d) }).collect();
            let (line, top) = unit(r, 0.0).ok_or("rmx.f.needColumn")?;
            let f = bounds(&flat);
            Ok(made(vec![], line, f[2] - f[0], 2.0 * top, rot.to_degrees(), Some(top)))
        }
        Kind::Bowl => {
            let q = &l[0];
            let b = bounds(&q.pts);
            if q.closed || b[2] - b[0] < 1e-3 {
                return Err("rmx.f.needBowl");
            }
            let (line, top) = unit(over_x(&q.pts), b[1]).ok_or("rmx.f.needBowl")?;
            let d = 2.0 * (b[2] - b[0]);
            Ok(made(vec![], line, d, d, 0.0, Some(top)))
        }
    }
}

/// Zweite Linie so drehen, dass sie neben der ersten herläuft (gleiche Richtung, Ringe auch gleicher Anfang)
fn side_by_side(a: &Line, mut b: Line) -> Line {
    let p = a.even(48);
    let cost = |q: &Line| p.iter().zip(q.even(48)).map(|(u, v)| len(u, &v).powi(2)).sum::<f64>();
    let mut best = (f64::INFINITY, 0, false);
    if b.closed {
        b.pts = b.even(720.max(b.pts.len()))[..720.max(b.pts.len())].to_vec();
    }
    let n = b.pts.len();
    let starts: Vec<usize> = if b.closed { (0..72).map(|k| k * n / 72).collect() } else { vec![0] };
    let turned = |b: &Line, k: usize, back: bool| {
        let mut q = b.pts.clone();
        if back {
            q.reverse();
        }
        q.rotate_left(k);
        Line { pts: q, closed: b.closed }
    };
    for back in [false, true] {
        for &k in &starts {
            let c = cost(&turned(&b, k, back));
            if c < best.0 {
                best = (c, k, back);
            }
        }
    }
    turned(&b, best.1, best.2)
}

fn bump(t: f64) -> f64 {
    (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt()
}
fn lerp(v: &[f64], t: f64) -> f64 {
    let a = t.clamp(0.0, 1.0) * (v.len() - 1) as f64;
    let i = (a as usize).min(v.len() - 2);
    v[i] + (v[i + 1] - v[i]) * (a - i as f64)
}

impl Form {
    /// offene Wege haben zwei Enden
    pub fn has_ends(&self) -> bool {
        self.rails.first().is_some_and(|l| !l.closed)
    }
    pub fn has_own(&self) -> bool {
        matches!(self.kind, Kind::Rail | Kind::Two) && !self.line.is_empty()
    }
    fn section(&self, o: &Opts, t: f64) -> f64 {
        let t = if o.swap { 1.0 - t } else { t };
        match o.section.as_str() {
            "roof" => 1.0 - (2.0 * t - 1.0).abs(),
            "flat" => 1.0,
            "cove" => 1.0 - 0.75 * bump(t),
            "ogee" => 0.15 + 0.85 * t * t * (3.0 - 2.0 * t),
            "own" if self.has_own() => lerp(&self.line, t),
            _ => bump(t),
        }
    }
    /// Höhe 0 … 1 an der Stelle s (mm entlang) und t (0 … 1 quer)
    fn at(&self, o: &Opts, s: f64, t: f64, pitch: f64) -> f64 {
        match o.pattern.as_str() {
            "rope" => {
                let t2 = if o.swap { 1.0 - t } else { t };
                self.section(o, t) * (0.5 + 0.5 * bump((s / pitch + t2).rem_euclid(1.0)))
            }
            // drei Stränge, jeder abwechselnd oben und unten
            "braid" => (0..3)
                .map(|i| {
                    let a = 2.0 * PI * (s / pitch + i as f64 / 3.0);
                    let x = (t - 0.5 - 0.3 * a.sin()) / 0.2;
                    (0.7 + 0.3 * (2.0 * a).sin()) * (1.0 - x * x).max(0.0).sqrt()
                })
                .fold(0.0, f64::max),
            _ => self.section(o, t),
        }
    }

    /// Höhenfeld für ein Teil von w × h; dazu die linke untere Ecke von der Mitte aus
    pub fn field(&self, o: &Opts, w: f64, h: f64, height: f64, band: f64, cell: f64) -> Option<(HeightField, f64, f64)> {
        let band = band.min(w).min(h);
        let pad = 1.5 * cell + if self.kind == Kind::Rail { band / 2.0 } else { 0.0 };
        let (fw, fh) = (w + 2.0 * pad, h + 2.0 * pad);
        let (nx, ny) = crate::relief::grid_for(fw, fh, fw.max(fh) / cell);
        let g = Grid { nx, ny, dx: fw / (nx - 1) as f64, dy: fh / (ny - 1) as f64, x0: -fw / 2.0, y0: -fh / 2.0 };
        let mut z = vec![0f32; nx * ny];
        let scale = |l: &Line, w: f64, h: f64| l.map(|p| VPt { x: (p.x - 0.5) * w, y: (p.y - 0.5) * h });
        match self.kind {
            Kind::Rail => self.along(o, &scale(self.rails.first()?, w - band, h - band), band, &g, &mut z),
            Kind::Two => self.between(o, &scale(self.rails.first()?, w, h), &scale(self.rails.get(1)?, w, h), &g, &mut z),
            Kind::Column | Kind::Bowl => {
                for (k, z) in z.iter_mut().enumerate() {
                    let (x, y) = g.pos(k % nx, k / nx);
                    let (u, v) = (x / w + 0.5, y / (h / 2.0));
                    *z = if self.kind == Kind::Bowl {
                        let q = (2.0 * x / w).hypot(v);
                        if q <= 1.0 { lerp(&self.line, if o.swap { 1.0 - q } else { q }) } else { 0.0 }
                    } else if (0.0..=1.0).contains(&u) {
                        let r = lerp(&self.line, if o.swap { 1.0 - u } else { u });
                        if v.abs() < r {
                            // Windungen laufen um den runden Körper herum
                            let turn = if o.pattern == "none" { 1.0 } else { 0.8 + 0.2 * bump(((x + w / 2.0) / o.pitch.max(0.5) + (v / r).asin() / PI).rem_euclid(1.0)) };
                            (r * r - v * v).sqrt() * turn
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    } as f32;
                }
            }
        }
        z.iter_mut().for_each(|v| *v *= height as f32);
        z.iter().any(|v| *v > 0.0).then_some((HeightField { nx, ny, w: fw, h: fh, z }, g.x0, g.y0))
    }

    fn along(&self, o: &Opts, rail: &Line, band: f64, g: &Grid, z: &mut [f32]) {
        let (p, _) = rail.walk();
        if p.len() < 2 {
            return;
        }
        let (p, s) = thin(p, g.dx.min(g.dy) * 0.1);
        let n = p.len() - 1;
        let all = s[n];
        let half = band / 2.0;
        // bis hierher reicht eine spitze Ecke
        let far = half * 1.6 + g.dx.max(g.dy);
        let mut near = vec![(f64::INFINITY, 0u32, 0f64); z.len()];
        for i in 0..n {
            let (a, b) = (&p[i], &p[i + 1]);
            let l = s[i + 1] - s[i];
            let (ex, ey) = ((b.x - a.x) / l, (b.y - a.y) / l);
            g.each([a.x.min(b.x) - far, a.y.min(b.y) - far, a.x.max(b.x) + far, a.y.max(b.y) + far], |k, x, y| {
                let t = (x - a.x) * ex + (y - a.y) * ey;
                let c = t.clamp(0.0, l);
                let d = (x - a.x - ex * c).hypot(y - a.y - ey * c);
                if d < near[k].0 && d <= far {
                    near[k] = (d, i as u32, t);
                }
            });
        }
        let pitch = whole(o.pitch, all, rail.closed);
        for (k, &(d, i, t)) in near.iter().enumerate() {
            if !d.is_finite() {
                continue;
            }
            let i = i as usize;
            let (x, y) = g.pos(k % g.nx, k / g.nx);
            let off = |i: usize| {
                let (a, b) = (&p[i], &p[i + 1]);
                ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / (s[i + 1] - s[i])
            };
            let l = s[i + 1] - s[i];
            let mut side = off(i);
            if t < 0.0 || t > l {
                let first = t < 0.0;
                let j = if first { i.checked_sub(1).or(rail.closed.then_some(n - 1)) } else if i + 1 < n { Some(i + 1) } else { rail.closed.then_some(0) };
                match j {
                    Some(j) => {
                        // Ecke: spitz wie auf Gehrung gesägt, bei sehr scharfen Knicken rund
                        let dir = |i: usize| (p[i + 1].y - p[i].y).atan2(p[i + 1].x - p[i].x);
                        let turn = (dir(j) - dir(i) + 3.0 * PI).rem_euclid(2.0 * PI) - PI;
                        let e = off(j);
                        if e.abs() > side.abs() {
                            side = e;
                        }
                        if !(0.25..1.75).contains(&turn.abs()) {
                            side = d.copysign(side);
                        }
                    }
                    None if o.ends == "round" => side = d.copysign(side),
                    None => continue,
                }
            }
            let at = s[i] + t.clamp(0.0, l);
            let k2 = if rail.closed || o.ends != "point" { 1.0 } else { taper(at, all, 3.0 * band) };
            let hw = half * k2;
            if hw > 0.0 && side.abs() <= hw {
                z[k] = (k2 * self.at(o, at, (side / hw + 1.0) / 2.0, pitch)) as f32;
            }
        }
    }

    fn between(&self, o: &Opts, a: &Line, b: &Line, g: &Grid, z: &mut [f32]) {
        let all = (a.length() + b.length()) / 2.0;
        let n = ((a.length().max(b.length()) / g.dx.min(g.dy)).ceil() as usize).clamp(16, 1500);
        let (p, q) = (a.even(n), b.even(n));
        let wide: Vec<f64> = p.iter().zip(&q).map(|(u, v)| len(u, v)).collect();
        let max = wide.iter().copied().fold(1e-9, f64::max);
        let pitch = whole(o.pitch, all, a.closed);
        let k: Vec<f64> = (0..=n)
            .map(|i| {
                let at = all * i as f64 / n as f64;
                let e = match o.ends.as_str() {
                    _ if a.closed => 1.0,
                    "point" => taper(at, all, 3.0 * max),
                    "round" => {
                        let t = taper(at, all, max / 2.0);
                        (1.0 - (1.0 - t).powi(2)).sqrt()
                    }
                    _ => 1.0,
                };
                e * if o.follow { wide[i] / max } else { 1.0 }
            })
            .collect();
        for i in 0..n {
            let c = [(&p[i], i, 0.0), (&p[i + 1], i + 1, 0.0), (&q[i + 1], i + 1, 1.0), (&q[i], i, 1.0)];
            for t in [[0, 1, 2], [0, 2, 3]] {
                let [u, v, w] = t.map(|j: usize| c[j]);
                let det = (v.0.x - u.0.x) * (w.0.y - u.0.y) - (w.0.x - u.0.x) * (v.0.y - u.0.y);
                if det.abs() < 1e-12 {
                    continue;
                }
                let xs = [u.0.x, v.0.x, w.0.x];
                let ys = [u.0.y, v.0.y, w.0.y];
                let lo = |a: [f64; 3]| a.into_iter().fold(f64::INFINITY, f64::min);
                let hi = |a: [f64; 3]| a.into_iter().fold(f64::NEG_INFINITY, f64::max);
                g.each([lo(xs), lo(ys), hi(xs), hi(ys)], |m, x, y| {
                    let e = ((x - u.0.x) * (w.0.y - u.0.y) - (w.0.x - u.0.x) * (y - u.0.y)) / det;
                    let f = ((v.0.x - u.0.x) * (y - u.0.y) - (x - u.0.x) * (v.0.y - u.0.y)) / det;
                    let d = 1.0 - e - f;
                    if e < -1e-9 || f < -1e-9 || d < -1e-9 {
                        return;
                    }
                    let mix = |a: f64, b: f64, c: f64| a * d + b * e + c * f;
                    let s = mix(u.1 as f64, v.1 as f64, w.1 as f64) / n as f64;
                    let h = mix(k[u.1], k[v.1], k[w.1]) * self.at(o, s * all, mix(u.2, v.2, w.2).clamp(0.0, 1.0), pitch);
                    // liegen Stücke übereinander, gilt das höhere
                    z[m] = z[m].max(h as f32);
                });
            }
        }
    }

    pub fn save(&self) -> Value {
        json!({
            "kind": KINDS.iter().find(|k| k.0 == self.kind).map(|k| k.1), "line": self.line,
            "rails": self.rails.iter().map(|l| json!({ "closed": l.closed, "pts": l.pts.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<_>>() })).collect::<Vec<_>>()
        })
    }
    /// Aus einer Projektdatei; None = passt nicht
    pub fn load(v: &Value) -> Option<Form> {
        let kind = KINDS.iter().find(|k| v["kind"] == k.1)?.0;
        let nums = |v: &Value, lo: f64, hi: f64| v.as_array()?.iter().map(|x| x.as_f64().filter(|x| (lo..=hi).contains(x))).collect::<Option<Vec<f64>>>();
        let line = nums(&v["line"], 0.0, 1.0)?;
        let mut rails = vec![];
        for l in v["rails"].as_array()? {
            let q = nums(&l["pts"], -0.001, 1.001)?;
            if q.len() < 4 || q.len() % 2 != 0 || q.len() > 2 * MAX_POINTS {
                return None;
            }
            let l = Line { pts: q.chunks_exact(2).map(|c| VPt { x: c[0], y: c[1] }).collect(), closed: l["closed"] == true };
            if l.walk().0.len() < 2 {
                return None;
            }
            rails.push(l);
        }
        let (r, own) = match kind {
            Kind::Rail => (1, false),
            Kind::Two => (2, false),
            _ => (0, true),
        };
        let fits = rails.len() == r && (line.len() == SAMPLES + 1 || (line.is_empty() && !own)) && (r != 2 || rails[0].closed == rails[1].closed);
        fits.then_some(Form { kind, rails, line })
    }
}

/// 0 am Ende … 1 ab `l` davor
fn taper(at: f64, all: f64, l: f64) -> f64 {
    (at.min(all - at) / l.min(all / 2.0).max(1e-9)).clamp(0.0, 1.0)
}
/// Ringe: die Windungen gehen genau auf
fn whole(pitch: f64, all: f64, closed: bool) -> f64 {
    let p = pitch.max(0.5);
    if closed {
        all / (all / p).round().max(1.0)
    } else {
        p
    }
}
/// Punkte weglassen, die weniger als `tol` von der Geraden abweichen; dazu die Längen
fn thin(p: Vec<VPt>, tol: f64) -> (Vec<VPt>, Vec<f64>) {
    let mut keep = vec![false; p.len()];
    (keep[0], keep[p.len() - 1]) = (true, true);
    let mut todo = vec![(0, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (u, v) = (&p[a], &p[b]);
        let l = len(u, v);
        let far = (a + 1..b)
            .map(|i| (i, if l > 1e-9 { ((v.x - u.x) * (p[i].y - u.y) - (v.y - u.y) * (p[i].x - u.x)).abs() / l } else { len(u, &p[i]) }))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = far.filter(|f| f.1 > tol) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    let q: Vec<VPt> = p.into_iter().zip(&keep).filter(|x| *x.1).map(|x| x.0).collect();
    let mut c = vec![0.0];
    for w in q.windows(2) {
        c.push(c[c.len() - 1] + len(&w[0], &w[1]));
    }
    (q, c)
}

struct Grid {
    nx: usize,
    ny: usize,
    dx: f64,
    dy: f64,
    x0: f64,
    y0: f64,
}
impl Grid {
    fn pos(&self, i: usize, j: usize) -> (f64, f64) {
        (self.x0 + i as f64 * self.dx, self.y0 + j as f64 * self.dy)
    }
    /// alle Knoten im Rahmen [x0, y0, x1, y1]
    fn each(&self, b: [f64; 4], mut f: impl FnMut(usize, f64, f64)) {
        let span = |lo: f64, hi: f64, o: f64, d: f64, n: usize| ((lo - o) / d).ceil().max(0.0) as usize..(((hi - o) / d).floor() + 1.0).clamp(0.0, n as f64) as usize;
        for j in span(b[1], b[3], self.y0, self.dy, self.ny) {
            for i in span(b[0], b[2], self.x0, self.dx, self.nx) {
                let (x, y) = self.pos(i, j);
                f(j * self.nx + i, x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(p: &[(f64, f64)], closed: bool) -> Line {
        Line { pts: p.iter().map(|q| VPt { x: q.0, y: q.1 }).collect(), closed }
    }
    fn ring(r: f64, n: usize) -> Line {
        Line { pts: (0..n).map(|i| i as f64 / n as f64 * 2.0 * PI).map(|a| VPt { x: r * a.cos(), y: r * a.sin() }).collect(), closed: true }
    }
    /// Höhe an einer Stelle, von der Mitte des Teils aus
    fn at(m: &Made, o: &Opts, height: f64, band: f64, x: f64, y: f64) -> f64 {
        let (f, x0, y0) = m.form.field(o, m.w, m.h, height, band, 0.25).unwrap();
        let i = ((x - x0) / f.w * (f.nx - 1) as f64).round() as usize;
        let j = ((y - y0) / f.h * (f.ny - 1) as f64).round() as usize;
        f.z[j * f.nx + i] as f64
    }
    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} instead of {b}");
    }
    fn opts(section: &str, ends: &str) -> Opts {
        Opts { section: section.into(), ends: ends.into(), ..Default::default() }
    }

    #[test]
    fn a_section_runs_along_a_line() {
        let m = make(Kind::Rail, &[line(&[(10.0, 5.0), (70.0, 5.0)], false)], 10.0).unwrap();
        assert_eq!((m.w, m.h), (70.0, 10.0));
        // halbrund: Mitte voll, halb zur Seite Wurzel(0,75), daneben nichts
        let o = opts("round", "flat");
        near(at(&m, &o, 4.0, 10.0, 0.0, 0.0), 4.0, 0.02);
        near(at(&m, &o, 4.0, 10.0, 10.0, 2.5), 4.0 * 0.75f64.sqrt(), 0.1);
        near(at(&m, &o, 4.0, 10.0, 0.0, 5.5), 0.0, 1e-9);
        // Enden: gerade abgeschnitten, rund, spitz
        near(at(&m, &o, 4.0, 10.0, 33.0, 0.0), 0.0, 1e-9);
        near(at(&m, &opts("round", "round"), 4.0, 10.0, 32.5, 0.0), 4.0 * 0.75f64.sqrt(), 0.1);
        near(at(&m, &opts("round", "point"), 4.0, 10.0, 15.0, 0.0), 2.0, 0.1);
        near(at(&m, &opts("roof", "flat"), 4.0, 10.0, 0.0, 2.5), 2.0, 0.15);
    }

    #[test]
    fn corners_are_mitred() {
        // Rahmen 60 × 40, Leiste 10 breit: außen 70 × 50 mit spitzen Ecken
        let m = make(Kind::Rail, &[line(&[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)], true)], 10.0).unwrap();
        assert_eq!((m.w, m.h), (70.0, 50.0));
        let o = opts("flat", "flat");
        for (x, y) in [(34.0, 24.0), (-34.0, -24.0), (34.0, -24.0), (-34.0, 24.0), (0.0, 20.0), (26.0, 0.0)] {
            near(at(&m, &o, 3.0, 10.0, x, y), 3.0, 1e-6);
        }
        for (x, y) in [(0.0, 0.0), (24.0, 14.0), (36.0, 0.0)] {
            near(at(&m, &o, 3.0, 10.0, x, y), 0.0, 1e-9);
        }
        // schräger Querschnitt: auf der Gehrung gleich hoch wie auf beiden Seiten
        let o = opts("ogee", "flat");
        let (a, b) = (at(&m, &o, 3.0, 10.0, 33.0, 0.0), at(&m, &o, 3.0, 10.0, 33.0, 23.0));
        near(a, b, 0.05);
        near(a, at(&m, &o, 3.0, 10.0, 0.0, 23.0), 0.05);
        // und gespiegelt: innen hoch statt außen
        assert!((at(&m, &Opts { swap: true, ..o.clone() }, 3.0, 10.0, 33.0, 0.0) - a).abs() > 1.0);
    }

    #[test]
    fn between_two_lines() {
        // Keil: 20 breit → 10 breit; die zweite Linie ist verkehrt herum gezeichnet
        let l = [line(&[(0.0, 0.0), (80.0, 5.0)], false), line(&[(80.0, 15.0), (0.0, 20.0)], false)];
        let m = make(Kind::Two, &l, 0.0).unwrap();
        assert_eq!((m.w, m.h), (80.0, 20.0));
        let mut o = opts("round", "flat");
        near(at(&m, &o, 4.0, 0.0, -39.5, 0.0), 4.0, 0.1);
        near(at(&m, &o, 4.0, 0.0, 39.5, 0.0), 2.0, 0.1);
        o.follow = false;
        near(at(&m, &o, 4.0, 0.0, 39.5, 0.0), 4.0, 0.1);
        near(at(&m, &o, 4.0, 0.0, 39.5, 8.0), 0.0, 1e-9);
        // zwei Kreise, verschieden gezeichnet: überall ein gleichmäßiger Ring
        let mut b = ring(12.0, 90);
        b.pts.reverse();
        b.pts.rotate_left(31);
        let m = make(Kind::Two, &[ring(20.0, 100), b], 0.0).unwrap();
        for k in 0..12 {
            let a = k as f64 * 0.5;
            near(at(&m, &opts("round", "flat"), 4.0, 0.0, 16.0 * a.cos(), 16.0 * a.sin()), 4.0, 0.1);
        }
        near(at(&m, &opts("flat", "flat"), 4.0, 0.0, 0.0, 0.0), 0.0, 1e-9);
    }

    #[test]
    fn own_section_from_the_shortest_line() {
        // Stufe: links hoch, rechts halb so hoch
        let sec = line(&[(100.0, 104.0), (105.0, 104.0), (105.0, 102.0), (110.0, 102.0), (110.0, 100.0)], false);
        let m = make(Kind::Rail, &[sec, line(&[(0.0, 0.0), (60.0, 0.0)], false)], 10.0).unwrap();
        assert!(m.form.has_own());
        let o = opts("own", "flat");
        // vom Anfang der Linie aus gesehen: t = 0 rechts, 1 links
        near(at(&m, &o, 4.0, 10.0, 0.0, -2.5), 4.0, 0.05);
        near(at(&m, &o, 4.0, 10.0, 0.0, 2.5), 2.0, 0.05);
        near(at(&m, &Opts { swap: true, ..o }, 4.0, 10.0, 0.0, 2.5), 4.0, 0.05);
    }

    #[test]
    fn column_and_bowl() {
        // Zylinder: geschlossener Umriss, hochkant gezeichnet
        let m = make(Kind::Column, &[line(&[(0.0, 0.0), (20.0, 0.0), (20.0, 60.0), (0.0, 60.0)], true)], 0.0).unwrap();
        assert_eq!((m.w, m.h, m.rot, m.height), (60.0, 20.0, 90.0, Some(10.0)));
        let o = Opts::default();
        near(at(&m, &o, 10.0, 0.0, 10.0, 0.0), 10.0, 0.05);
        near(at(&m, &o, 10.0, 0.0, 10.0, 6.0), 8.0, 0.2);
        near(at(&m, &o, 10.0, 0.0, 10.0, 10.4), 0.0, 1e-9);
        // Kegel aus einer offenen Linie: gedreht um Anfang–Ende
        let m = make(Kind::Column, &[line(&[(0.0, 0.0), (0.0, 10.0), (40.0, 0.0)], false)], 0.0).unwrap();
        assert_eq!((m.w, m.h, m.rot), (40.0, 20.0, 0.0));
        near(at(&m, &o, 10.0, 0.0, 0.0, 0.0), 5.0, 0.1);
        near(at(&m, &Opts { swap: true, ..o.clone() }, 10.0, 0.0, 10.0, 0.0), 7.5, 0.1);
        // Schale: innen 0, am Rand 6 hoch
        let m = make(Kind::Bowl, &[line(&[(5.0, 1.0), (35.0, 7.0)], false)], 0.0).unwrap();
        assert_eq!((m.w, m.h, m.height), (60.0, 60.0, Some(6.0)));
        near(at(&m, &o, 6.0, 0.0, 15.0, 0.0), 3.0, 0.1);
        near(at(&m, &o, 6.0, 0.0, 0.0, -29.0), 5.8, 0.1);
        near(at(&m, &o, 6.0, 0.0, 29.0, 29.0), 0.0, 1e-9);
    }

    #[test]
    fn rope_and_braid_stay_inside_and_close() {
        let m = make(Kind::Rail, &[ring(30.0, 180)], 10.0).unwrap();
        for p in ["rope", "braid"] {
            let o = Opts { pattern: p.into(), pitch: 17.0, ..Default::default() };
            let (f, ..) = m.form.field(&o, m.w, m.h, 4.0, 10.0, 0.3).unwrap();
            let top = f.z.iter().copied().fold(0f32, f32::max);
            assert!(top > 3.5 && top <= 4.0, "{p} {top}");
            // rund herum schwankt die Höhe, und an der Naht (Winkel 0) springt sie nicht
            let h = |a: f64| at(&m, &o, 4.0, 10.0, 30.0 * f64::cos(a), 30.0 * f64::sin(a));
            let v: Vec<f64> = (0..200).map(|i| h(i as f64 * PI / 100.0)).collect();
            assert!(v.iter().any(|x| *x < 3.0), "{p}");
            assert!((h(0.004) - h(-0.004)).abs() < 0.8, "{p}");
        }
        assert_eq!(whole(17.0, 100.0, true), 100.0 / 6.0);
        assert_eq!(whole(17.0, 100.0, false), 17.0);
    }

    #[test]
    fn wrong_lines_are_named() {
        let l = line(&[(0.0, 0.0), (10.0, 0.0)], false);
        for (k, v, e) in [
            (Kind::Rail, vec![], "rmx.f.needRail"),
            (Kind::Two, vec![l.clone()], "rmx.f.needTwo"),
            (Kind::Two, vec![l.clone(), ring(9.0, 20)], "rmx.f.sameKind"),
            (Kind::Column, vec![l.clone()], "rmx.f.needColumn"),
            (Kind::Bowl, vec![ring(9.0, 20)], "rmx.f.needBowl"),
            (Kind::Rail, vec![ring(9.0, 20), ring(3.0, 20)], "rmx.f.secOpen"),
            (Kind::Rail, vec![line(&[(1.0, 1.0), (1.0, 1.0)], false)], "rmx.f.needRail"),
        ] {
            assert_eq!(make(k, &v, 5.0).unwrap_err(), e);
        }
    }

    #[test]
    fn saved_and_broken() {
        for (k, l) in [(Kind::Rail, vec![ring(20.0, 40)]), (Kind::Two, vec![ring(20.0, 40), ring(10.0, 30)]), (Kind::Column, vec![ring(20.0, 40)]), (Kind::Bowl, vec![line(&[(0.0, 0.0), (9.0, 4.0)], false)])] {
            let m = make(k, &l, 5.0).unwrap();
            let text = m.form.save().to_string();
            let f = Form::load(&serde_json::from_str(&text).unwrap()).unwrap();
            assert_eq!(f.save().to_string(), text);
            let z = |f: &Form| f.field(&Opts::default(), m.w, m.h, 3.0, 5.0, 0.5).unwrap().0.z;
            assert_eq!(z(&f), z(&m.form));
        }
        for v in [json!(7), json!({ "kind": "rail", "line": [], "rails": [] }), json!({ "kind": "rail", "line": [], "rails": [{ "pts": [0, 0, 9, 9] }] }), json!({ "kind": "bowl", "line": [1], "rails": [] }), json!({ "kind": "rail", "line": [], "rails": [{ "pts": [0.5, 0.5, 0.5, 0.5] }] })] {
            assert!(Form::load(&v).is_none(), "{v}");
        }
    }
}
