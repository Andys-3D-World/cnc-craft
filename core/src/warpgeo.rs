//! VERBIEGEN – Schrift und Formen wölben, wellen, verdrehen, in eine Form ziehen oder an einer Linie entlang biegen.
//! Idee aus dem Vergleich mit Vectric („Distort“), eigene Rechnung. Alles in mm, Y nach oben.
//!
//! Jede Art ist eine Abbildung der Fläche: Punkt im Rahmen (Umriss-Box aller Formen zusammen) → neuer Punkt.
//! - arc    echter Kreisbogen, die Linie in der Mitte behält ihre Länge
//! - arch   Kante oben, unten oder beide als flacher Bogen
//! - wave   dasselbe als Welle
//! - wedge  Keil: oben schmaler, oder von links nach rechts größer
//! - bulge  Lupe: die Mitte wird breiter und höher (negativ: kleiner)
//! - twist  Strudel um die Mitte
//! - fill   füllt eine geschlossene Form oder den Raum zwischen zwei Linien
//! - along  läuft an einer Linie entlang
//!
//! Gerade Kanten werden dabei krumm: `outline` setzt so viele Zwischenpunkte, dass die Linie höchstens `TOL` abweicht.
//! Runde Linien kommen als kurze Strecken an; beim Vergrößern sähe man die Ecken, deshalb läuft zwischen fast geraden
//! Übergängen eine glatte Kurve (nur innerhalb der Genauigkeit, mit der solche Linien ohnehin gezeichnet sind).
use crate::gcodesim::hypot2;
use crate::jsmath;
use crate::polyoffset::{offset_polygon, polygon_area, simplify_polyline};
use serde_json::{json, Value};
use std::f64::consts::PI;

pub use crate::polyoffset::P;

pub const KINDS: [&str; 8] = ["arc", "arch", "wave", "wedge", "bulge", "twist", "fill", "along"];
/// welche Kante sich bewegt: beide gleich, nur oben, nur unten, gegeneinander
pub const EDGES: [&str; 4] = ["both", "top", "bottom", "mirror"];
/// Keil: oben schmaler, nach rechts größer (mittig), nach rechts größer mit gerader Unterkante
pub const DIRS: [&str; 3] = ["up", "side", "base"];
/// Lage zur Linie: darauf, mittig, darunter
pub const SITS: [&str; 3] = ["on", "mid", "under"];
pub const ALIGNS: [&str; 3] = ["start", "center", "end"];

/// größte Abweichung der neuen Linien (mm)
pub const TOL: f64 = 0.01;
/// so weit darf die glatte Kurve höchstens neben der gezeichneten Strecke liegen (mm)
const SMOOTH: f64 = 0.05;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Kreisbogen: ganzer Winkel in Grad, positiv = Mitte oben
    pub angle: f64,
    /// Wölbung in % der Höhe
    pub arch: f64,
    pub arch_edge: String,
    /// Welle in % der Höhe, Anzahl, Verschiebung in % einer Welle
    pub wave: f64,
    pub waves: f64,
    pub shift: f64,
    pub wave_edge: String,
    pub wedge: f64,
    pub dir: String,
    pub bulge: f64,
    /// Strudel in Grad
    pub twist: f64,
    /// Rand zur Form (mm)
    pub margin: f64,
    /// Enden der Form weglassen, die niedriger sind als so viel % der höchsten Stelle
    pub ends: f64,
    pub sit: String,
    pub align: String,
    /// Abstand zur Linie (mm)
    pub gap: f64,
    /// auf die ganze Länge der Linie ziehen
    pub fit: bool,
    /// andere Seite und Richtung der Linie
    pub flip: bool,
    /// Text: läuft er ganz herum, bleibt zwischen Ende und Anfang eine Lücke wie zwischen zwei Wörtern
    pub seam: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            kind: "arc".into(),
            angle: 120.0,
            arch: 50.0,
            arch_edge: "top".into(),
            wave: 25.0,
            waves: 1.0,
            shift: 0.0,
            wave_edge: "both".into(),
            wedge: 40.0,
            dir: "up".into(),
            bulge: 60.0,
            twist: 60.0,
            margin: 2.0,
            ends: 30.0,
            sit: "on".into(),
            align: "center".into(),
            gap: 0.0,
            fit: false,
            flip: false,
            seam: false,
        }
    }
}

/// Zahlenfelder mit Grenzen: Name in der Datei, kleinster und größter Wert
pub const LIMITS: [(&str, f64, f64); 11] = [
    ("angle", -360.0, 360.0),
    ("arch", -90.0, 300.0),
    ("wave", -200.0, 200.0),
    ("waves", 0.5, 20.0),
    ("shift", 0.0, 100.0),
    ("wedge", -95.0, 95.0),
    ("bulge", -70.0, 200.0),
    ("twist", -720.0, 720.0),
    ("margin", 0.0, 1000.0),
    ("ends", 5.0, 95.0),
    ("gap", -1000.0, 1000.0),
];

pub fn limit(k: &str) -> (f64, f64) {
    LIMITS.iter().find(|l| l.0 == k).map(|l| (l.1, l.2)).unwrap_or((-1e6, 1e6))
}

impl Opts {
    fn numbers(&mut self) -> [(&'static str, &mut f64); 11] {
        [
            ("angle", &mut self.angle),
            ("arch", &mut self.arch),
            ("wave", &mut self.wave),
            ("waves", &mut self.waves),
            ("shift", &mut self.shift),
            ("wedge", &mut self.wedge),
            ("bulge", &mut self.bulge),
            ("twist", &mut self.twist),
            ("margin", &mut self.margin),
            ("ends", &mut self.ends),
            ("gap", &mut self.gap),
        ]
    }
    fn words(&mut self) -> [(&'static str, &mut String, &'static [&'static str]); 6] {
        [
            ("kind", &mut self.kind, &KINDS),
            ("archEdge", &mut self.arch_edge, &EDGES),
            ("waveEdge", &mut self.wave_edge, &EDGES),
            ("dir", &mut self.dir, &DIRS),
            ("sit", &mut self.sit, &SITS),
            ("align", &mut self.align, &ALIGNS),
        ]
    }
    pub fn to_json(&self) -> Value {
        let mut c = self.clone();
        let mut out = json!({ "fit": self.fit, "flip": self.flip, "seam": self.seam });
        for (k, v, _) in c.words() {
            out[k] = json!(v);
        }
        for (k, v) in c.numbers() {
            out[k] = json!(v);
        }
        out
    }
    /// Werte aus einer Datei über `self` legen; Unbekanntes und Falsches bleibt, wie es war
    pub fn read(mut self, v: &Value) -> Self {
        for (k, x, all) in self.words() {
            if let Some(w) = v[k].as_str().filter(|w| all.contains(w)) {
                *x = w.into();
            }
        }
        for (k, x) in self.numbers() {
            if let Some(n) = v[k].as_f64().filter(|n| n.is_finite()) {
                let (lo, hi) = limit(k);
                *x = n.clamp(lo, hi);
            }
        }
        self.fit = v["fit"].as_bool().unwrap_or(self.fit);
        self.flip = v["flip"].as_bool().unwrap_or(self.flip);
        self.seam = v["seam"].as_bool().unwrap_or(self.seam);
        self
    }
    /// braucht eine zweite Form?
    pub fn guided(&self) -> bool {
        self.kind == "fill" || self.kind == "along"
    }
}

/// die zweite Form: geschlossen, oder eine bzw. zwei offene Linien
#[derive(Clone, Debug, PartialEq)]
pub enum Guide {
    Area(Vec<P>),
    Line(Vec<P>),
    Rails(Vec<P>, Vec<P>),
}

impl Guide {
    /// passt sie zur Art?
    pub fn fits(&self, kind: &str) -> bool {
        match self {
            Guide::Area(_) => kind == "fill" || kind == "along",
            Guide::Line(_) => kind == "along",
            Guide::Rails(..) => kind == "fill",
        }
    }
    /// Linien zum Zeichnen: Punkte, geschlossen?
    pub fn lines(&self) -> Vec<(&[P], bool)> {
        match self {
            Guide::Area(r) => vec![(r, true)],
            Guide::Line(l) => vec![(l, false)],
            Guide::Rails(a, b) => vec![(a, false), (b, false)],
        }
    }
    pub fn to_json(&self) -> Value {
        match self {
            Guide::Area(r) => json!({ "area": r }),
            Guide::Line(l) => json!({ "line": l }),
            Guide::Rails(a, b) => json!({ "rails": [a, b] }),
        }
    }
    pub fn from_json(v: &Value) -> Option<Guide> {
        let list = |v: &Value, n: usize| serde_json::from_value::<Vec<P>>(v.clone()).ok().filter(|l| l.len() >= n && l.iter().flatten().all(|c| c.is_finite()));
        if let Some(r) = list(&v["area"], 3) {
            return Some(Guide::Area(r));
        }
        if let Some(l) = list(&v["line"], 2) {
            return Some(Guide::Line(l));
        }
        Some(Guide::Rails(list(&v["rails"][0], 2)?, list(&v["rails"][1], 2)?))
    }
}

// ------------------------------------------------------------------ kleine Helfer

fn dist(a: P, b: P) -> f64 {
    hypot2(a[0] - b[0], a[1] - b[1])
}
fn lerp(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn unit(d: P) -> P {
    let l = hypot2(d[0], d[1]);
    if l > 1e-12 {
        [d[0] / l, d[1] / l]
    } else {
        [1.0, 0.0]
    }
}
/// Rahmen um alle Punkte: x0, y0, x1, y1
pub fn frame<'a>(pts: impl Iterator<Item = &'a P>) -> Option<[f64; 4]> {
    let inf = f64::INFINITY;
    let b = pts.fold([inf, inf, -inf, -inf], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
    b.iter().all(|v| v.is_finite()).then_some(b)
}

/// Linie mit Längen; geschlossene haben den Anfang am Ende noch einmal
#[derive(Clone, Debug)]
struct Track {
    p: Vec<P>,
    at: Vec<f64>,
    closed: bool,
}

impl Track {
    fn new(pts: &[P], closed: bool) -> Option<Track> {
        let mut p: Vec<P> = Vec::with_capacity(pts.len() + 1);
        for &q in pts.iter().chain(closed.then(|| &pts[0])) {
            if p.last().is_none_or(|l| dist(*l, q) > 1e-9) {
                p.push(q);
            }
        }
        if p.len() < 2 {
            return None;
        }
        let mut at = vec![0.0];
        for w in p.windows(2) {
            at.push(at[at.len() - 1] + dist(w[0], w[1]));
        }
        Some(Track { p, at, closed })
    }
    fn len(&self) -> f64 {
        self.at[self.at.len() - 1]
    }
    /// Punkt bei der Länge s; offen: gerade über die Enden hinaus, geschlossen: weiter im Kreis
    fn point(&self, s: f64) -> P {
        let l = self.len();
        let s = if self.closed { s.rem_euclid(l) } else { s };
        let i = self.at.partition_point(|a| *a <= s).clamp(1, self.p.len() - 1);
        lerp(self.p[i - 1], self.p[i], (s - self.at[i - 1]) / (self.at[i] - self.at[i - 1]))
    }
    /// Richtung bei s, über ±w gemittelt: an einer Ecke dreht sie sich dort und nicht auf der ganzen Strecke
    fn dir(&self, s: f64, w: f64) -> P {
        let w = if self.closed { w.min(self.len() / 8.0) } else { w };
        let (a, b) = (self.point(s - w), self.point(s + w));
        unit([b[0] - a[0], b[1] - a[1]])
    }
    fn reversed(&self) -> Track {
        let l = self.len();
        Track { p: self.p.iter().rev().copied().collect(), at: self.at.iter().rev().map(|a| l - a).collect(), closed: self.closed }
    }
}

/// geschlossene Form als obere und untere Kante über X
#[derive(Clone, Debug)]
struct Area {
    ring: Vec<P>,
    lo: f64,
    cell: f64,
    /// Kanten je Streifen
    cells: Vec<Vec<u32>>,
    /// genutzter Bereich in X
    x0: f64,
    x1: f64,
    /// Einbuchtung oder Stufe: dort kann etwas über den Rand ragen
    rough: bool,
}

impl Area {
    fn new(ring: &[P], margin: f64, ends: f64) -> Result<Area, &'static str> {
        let big = |l: Vec<Vec<P>>| l.into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
        let ring = if margin > 1e-9 { big(offset_polygon(ring, -margin, 0.01)).ok_or("wp.noRoom")? } else { ring.to_vec() };
        let b = frame(ring.iter()).filter(|b| b[2] - b[0] > 1e-3 && b[3] - b[1] > 1e-3).ok_or("wp.noRoom")?;
        let n = 256;
        let cell = (b[2] - b[0]) / n as f64;
        let mut cells = vec![Vec::new(); n];
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let k = |x: f64| (((x - b[0]) / cell) as usize).min(n - 1);
            for c in &mut cells[k(p[0].min(q[0]))..=k(p[0].max(q[0]))] {
                c.push(i as u32);
            }
        }
        let mut a = Area { ring, lo: b[0], cell, cells, x0: b[0], x1: b[2], rough: false };
        // höchste Stelle, von dort nach beiden Seiten bis zur Mindesthöhe
        let m = 400;
        let x = |i: f64| b[0] + (b[2] - b[0]) * (i + 0.5) / m as f64;
        let h: Vec<(f64, f64, usize)> = (0..m).map(|i| a.span(x(i as f64))).collect();
        let top = (0..m).max_by(|&i, &j| (h[i].1 - h[i].0).total_cmp(&(h[j].1 - h[j].0))).unwrap_or(0);
        let most = h[top].1 - h[top].0;
        let min = most * (ends / 100.0).clamp(0.01, 0.99);
        let ok = |i: usize| h[i].1 - h[i].0 >= min;
        let (mut i, mut j) = (top, top);
        while i > 0 && ok(i - 1) {
            i -= 1;
        }
        while j + 1 < m && ok(j + 1) {
            j += 1;
        }
        // genaue Grenze zwischen der letzten guten und der ersten schlechten Stelle
        let edge = |mut good: f64, mut bad: f64| {
            for _ in 0..30 {
                let c = (good + bad) / 2.0;
                let s = a.span(c);
                if s.1 - s.0 >= min {
                    good = c;
                } else {
                    bad = c;
                }
            }
            good
        };
        let (x0, x1) = (edge(x(i as f64), x(i as f64 - 1.0)), edge(x(j as f64), x(j as f64 + 1.0)));
        let step = |k: usize| (h[k].0 - h[k + 1].0).abs().max((h[k].1 - h[k + 1].1).abs()) > most * 0.15;
        a.rough = (i..=j).any(|k| h[k].2 > 2) || (i..j).any(step);
        (a.x0, a.x1) = (x0, x1);
        if x1 - x0 < 1e-3 {
            return Err("wp.noRoom");
        }
        Ok(a)
    }
    /// unterste und oberste Stelle bei x, Anzahl der Schnitte
    fn span(&self, x: f64) -> (f64, f64, usize) {
        let k = ((x - self.lo) / self.cell).max(0.0) as usize;
        let (mut lo, mut hi, mut n) = (f64::INFINITY, f64::NEG_INFINITY, 0);
        for &i in &self.cells[k.min(self.cells.len() - 1)] {
            let (p, q) = (self.ring[i as usize], self.ring[(i as usize + 1) % self.ring.len()]);
            if (p[0] <= x) != (q[0] <= x) {
                let y = p[1] + (q[1] - p[1]) * (x - p[0]) / (q[0] - p[0]);
                lo = lo.min(y);
                hi = hi.max(y);
                n += 1;
            }
        }
        if n == 0 {
            (0.0, 0.0, 0)
        } else {
            (lo, hi, n)
        }
    }
}

enum How {
    Same,
    Arc { t: f64, r: f64 },
    Arch,
    Wave,
    Wedge,
    Bulge,
    Twist,
    Area(Area),
    Rails { low: Track, high: Track },
    Along { line: Track, start: f64, scale: f64, up: f64, w: f64 },
}

/// fertige Abbildung für einen Rahmen
pub struct Warp {
    o: Opts,
    /// Rahmen (nie ganz flach) und seine Größe
    b: [f64; 4],
    w: f64,
    h: f64,
    how: How,
    /// Hinweis (Text-Schlüssel), z. B. die Linie ist zu kurz
    pub note: Option<&'static str>,
}

/// Linie von links nach rechts; senkrechte von unten nach oben
fn left_to_right(t: Track) -> Track {
    let (a, b) = (t.p[0], t.p[t.p.len() - 1]);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if dx < -0.05 * dy.abs() || (dx.abs() <= 0.05 * dy.abs() && dy < 0.0) {
        t.reversed()
    } else {
        t
    }
}

impl Warp {
    /// Err = Text-Schlüssel, warum es nicht geht
    pub fn new(o: &Opts, frame: [f64; 4], guide: Option<&Guide>) -> Result<Warp, &'static str> {
        let mut b = frame;
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if !(w.max(h) > 1e-9) {
            return Err("wp.noRoom");
        }
        // eine einzelne gerade Linie hat keine Höhe: dann zählt ein Teil der Länge
        for (lo, hi, own, other) in [(1, 3, h, w), (0, 2, w, h)] {
            if own < 0.02 * other {
                let mid = (b[lo] + b[hi]) / 2.0;
                (b[lo], b[hi]) = (mid - 0.1 * other, mid + 0.1 * other);
            }
        }
        let round = match (o.kind.as_str(), guide) {
            ("arc", _) => o.angle.abs().min(360.0),
            ("along", Some(Guide::Area(_))) if o.fit => 360.0,
            _ => 0.0,
        };
        if o.seam && round > 0.0 {
            // so viel breiter, dass die Lücke mindestens ein gutes Drittel der Höhe hat
            let (free, h) = ((360.0 - round) / round, b[3] - b[1]);
            let more = (0.35 * h - free * (b[2] - b[0])).max(0.0) / (1.0 + free);
            (b[0], b[2]) = (b[0] - more / 2.0, b[2] + more / 2.0);
        }
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let mut note = None;
        let how = match o.kind.as_str() {
            "arc" => {
                let t = o.angle.clamp(-360.0, 360.0) / 180.0 * PI;
                // sehr hohe Formen: der innere Rand darf nicht über die Mitte hinaus
                if t.abs() < 1e-6 { How::Same } else { How::Arc { t, r: (w / t.abs()).max(0.55 * h) } }
            }
            "arch" => How::Arch,
            "wave" => How::Wave,
            "wedge" => How::Wedge,
            "bulge" => How::Bulge,
            "twist" => How::Twist,
            "fill" => match guide {
                Some(Guide::Area(r)) => {
                    let a = Area::new(r, o.margin.max(0.0), o.ends)?;
                    note = a.rough.then_some("wp.rough");
                    How::Area(a)
                }
                Some(Guide::Rails(p, q)) => {
                    let (mut p, mut q) = (Track::new(p, false).ok_or("wp.noRoom")?, Track::new(q, false).ok_or("wp.noRoom")?);
                    let end = |t: &Track| (t.p[0], t.p[t.p.len() - 1]);
                    let ((a, b), (c, d)) = (end(&p), end(&q));
                    if dist(a, c) + dist(b, d) > dist(a, d) + dist(b, c) {
                        q = q.reversed();
                    }
                    // beide von links nach rechts (Mittellinie), die höhere Linie wird die obere Kante
                    let ((a, b), (c, d)) = (end(&p), end(&q));
                    let mid = Track::new(&[lerp(a, c, 0.5), lerp(b, d, 0.5)], false).ok_or("wp.noRoom")?;
                    let turned = left_to_right(mid.clone());
                    if turned.p[0] != mid.p[0] {
                        (p, q) = (p.reversed(), q.reversed());
                    }
                    let (mp, mq) = (p.point(p.len() / 2.0), q.point(q.len() / 2.0));
                    let (s, e) = (turned.p[0], turned.p[1]);
                    let side = (e[0] - s[0]) * (mq[1] - mp[1]) - (e[1] - s[1]) * (mq[0] - mp[0]);
                    let (low, high) = if side >= 0.0 { (p, q) } else { (q, p) };
                    How::Rails { low, high }
                }
                _ => return Err("wp.needShape"),
            },
            "along" => {
                let (line, closed) = match guide {
                    Some(Guide::Line(l)) => (l, false),
                    Some(Guide::Area(r)) => (r, true),
                    _ => return Err("wp.needLine"),
                };
                let mut line = Track::new(line, closed).ok_or("wp.noRoom")?;
                if closed {
                    // im Uhrzeigersinn: außen ist oben
                    if polygon_area(&line.p) > 0.0 {
                        line = line.reversed();
                    }
                } else {
                    line = left_to_right(line);
                }
                if o.flip {
                    line = line.reversed();
                }
                let l = line.len();
                let scale = if o.fit { l / w } else { 1.0 };
                let k = match o.align.as_str() {
                    _ if o.fit => 0.5,
                    "start" => 0.0,
                    "end" => 1.0,
                    _ => 0.5,
                };
                let start = if closed {
                    // die Mitte sitzt oben, auf der Innenseite unten
                    let best = |i: &usize| line.p[*i][1] * if o.flip { -1.0 } else { 1.0 };
                    let i = (0..line.p.len()).max_by(|i, j| best(i).total_cmp(&best(j))).unwrap_or(0);
                    line.at[i] - k * w * scale
                } else {
                    k * (l - w * scale)
                };
                if !o.fit && w > l * (1.0 + 1e-6) {
                    note = Some("wp.longer");
                }
                let up = match o.sit.as_str() {
                    "mid" => -(b[1] + b[3]) / 2.0,
                    "under" => -b[3] - o.gap,
                    _ => -b[1] + o.gap,
                };
                How::Along { line, start, scale, up, w: (0.15 * h).max(0.2) }
            }
            _ => How::Same,
        };
        Ok(Warp { o: o.clone(), b, w, h, how, note })
    }

    /// Kanten oben und unten um `d` verschoben (Wölbung, Welle): neue Höhe des Punkts
    fn edges(&self, y: f64, d: f64, edge: &str) -> f64 {
        let (mut lo, mut hi) = match edge {
            "top" => (0.0, d),
            "bottom" => (-d, 0.0),
            "mirror" => (-d, d),
            _ => (d, d),
        };
        // es bleibt immer etwas Höhe übrig
        let least = 0.05 * self.h;
        let now = self.h + hi - lo;
        if now < least {
            let k = (least - now) / 2.0;
            (lo, hi) = (lo - k, hi + k);
        }
        let v = (y - self.b[1]) / self.h;
        self.b[1] + lo + v * (self.h + hi - lo)
    }

    /// neuer Ort eines Punkts
    pub fn at(&self, q: P) -> P {
        let [x0, y0, x1, y1] = self.b;
        let (w, h) = (self.w, self.h);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (x, y) = (q[0], q[1]);
        let (u, v) = ((x - x0) / w, (y - y0) / h);
        // −1 … 1 über die Breite
        let c = 2.0 * u - 1.0;
        match &self.how {
            How::Same => q,
            How::Arc { t, r } => {
                let (a, s) = (t.abs() * (u - 0.5), t.signum());
                let d = r + (y - cy) * s;
                [cx + d * jsmath::sin(a), cy + s * (d * jsmath::cos(a) - r)]
            }
            How::Arch => [x, self.edges(y, self.o.arch / 100.0 * h * (1.0 - c * c), &self.o.arch_edge)],
            How::Wave => {
                let a = 2.0 * PI * (self.o.waves * u + self.o.shift / 100.0);
                [x, self.edges(y, self.o.wave / 100.0 * h * jsmath::sin(a), &self.o.wave_edge)]
            }
            How::Wedge => {
                let p = self.o.wedge.clamp(-95.0, 95.0) / 100.0;
                // das kleine Ende liegt bei t = 1
                let k = |t: f64| 1.0 - p.abs() * if p > 0.0 { t } else { 1.0 - t };
                match self.o.dir.as_str() {
                    "side" => [x, cy + (y - cy) * k(1.0 - u)],
                    "base" => [x, y0 + (y - y0) * k(1.0 - u)],
                    _ => [cx + (x - cx) * k(v), y],
                }
            }
            How::Bulge => {
                let k = self.o.bulge.clamp(-70.0, 200.0) / 100.0;
                let a = (0.4 * k).min(0.8);
                // außerhalb des Rahmens (kommt nur durch Rundung vor) nicht weiter verändern
                let e = c.clamp(-1.0, 1.0);
                [cx + w / 2.0 * (e * (1.0 + a) / (1.0 + a * e * e) + (c - e)), cy + (y - cy) * (1.0 + k * (1.0 - e * e))]
            }
            How::Twist => {
                let (dx, dy) = (x - cx, y - cy);
                let r = (1.0 - hypot2(dx, dy) / (hypot2(w, h) / 2.0)).max(0.0);
                let a = self.o.twist / 180.0 * PI * r * r;
                let (s, k) = (jsmath::sin(a), jsmath::cos(a));
                [cx + dx * k - dy * s, cy + dx * s + dy * k]
            }
            How::Area(a) => {
                let x = a.x0 + (a.x1 - a.x0) * u.clamp(0.0, 1.0);
                let (lo, hi, _) = a.span(x);
                [x, lo + (hi - lo) * v]
            }
            How::Rails { low, high } => {
                let (p, q) = (low.point(u * low.len()), high.point(u * high.len()));
                let l = dist(p, q);
                let m = self.o.margin.max(0.0).min(0.45 * l);
                lerp(p, q, if l > 1e-9 { (m + v * (l - 2.0 * m)) / l } else { 0.5 })
            }
            How::Along { line, start, scale, up, w } => {
                let s = start + (x - x0) * scale;
                let (p, d) = (line.point(s), line.dir(s, *w));
                let off = y + up;
                [p[0] - d[1] * off, p[1] + d[0] * off]
            }
        }
    }

    /// Klappt die Fläche hier um (zu enge Kurve)? Dann überschneiden sich die Linien
    pub fn folds(&self, q: P) -> bool {
        let e = self.w.max(self.h) * 1e-4;
        // am Rand nach innen messen
        let sx = if q[0] + e > self.b[2] { -e } else { e };
        let sy = if q[1] + e > self.b[3] { -e } else { e };
        let (p, a, b) = (self.at(q), self.at([q[0] + sx, q[1]]), self.at([q[0], q[1] + sy]));
        ((a[0] - p[0]) * (b[1] - p[1]) - (a[1] - p[1]) * (b[0] - p[0])) * sx * sy < 0.0
    }

    /// eine Linie verbiegen: Zwischenpunkte, wo sie krumm wird, überflüssige weg
    pub fn outline(&self, pts: &[P], closed: bool, tol: f64) -> Vec<P> {
        let n = pts.len();
        if n < 2 {
            return pts.iter().map(|q| self.at(*q)).collect();
        }
        let tan = tangents(pts, closed);
        let waves = if self.o.kind == "wave" { self.o.waves.max(1.0) } else { 1.0 };
        let step = self.w.max(self.h) / 64.0 / waves;
        let mut out = vec![self.at(pts[0])];
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let l = dist(a, b);
            if l < 1e-12 {
                continue;
            }
            let (ta, tb) = (tan[i], tan[(i + 1) % n]);
            let dir = unit([b[0] - a[0], b[1] - a[1]]);
            let (da, db) = (ta.unwrap_or(dir), tb.unwrap_or(dir));
            let curved = (ta.is_some() || tb.is_some()) && dist(da, db) * l / 8.0 <= SMOOTH && dist(da, dir).max(dist(db, dir)) * l * 0.15 <= SMOOTH;
            let on = |t: f64| -> P {
                if !curved {
                    return lerp(a, b, t);
                }
                let (t2, t3) = (t * t, t * t * t);
                let (h0, h1, h2, h3) = (2.0 * t3 - 3.0 * t2 + 1.0, (t3 - 2.0 * t2 + t) * l, -2.0 * t3 + 3.0 * t2, (t3 - t2) * l);
                [0, 1].map(|k| h0 * a[k] + h1 * da[k] + h2 * b[k] + h3 * db[k])
            };
            let go = |t: f64| self.at(on(t));
            let parts = (l / step).ceil().clamp(1.0, 4096.0) as usize;
            for k in 0..parts {
                let (t0, t1) = (k as f64 / parts as f64, (k + 1) as f64 / parts as f64);
                let from = out[out.len() - 1];
                split(&go, t0, t1, from, go(t1), tol, 9, &mut out);
            }
        }
        // geschlossen: der letzte Punkt ist wieder der erste und fällt nach dem Aufräumen weg
        out.dedup_by(|a, b| dist(*a, *b) < 1e-7);
        // (Anfang = Ende: in zwei Hälften, geteilt am weitesten Punkt)
        let far = (0..out.len()).max_by(|&i, &j| dist(out[0], out[i]).total_cmp(&dist(out[0], out[j]))).unwrap_or(0);
        let mut slim = simplify_polyline(&out[..=far], tol * 0.4);
        slim.pop();
        slim.extend(simplify_polyline(&out[far..], tol * 0.4));
        // was dabei mitten auf einer Geraden stehen bleibt (gleich weit weg wie eine Ecke)
        let mut i = 1;
        while i + 1 < slim.len() {
            let (a, b, c) = (slim[i - 1], slim[i], slim[i + 1]);
            if dist(a, b) + dist(b, c) - dist(a, c) < 1e-9 {
                slim.remove(i);
            } else {
                i += 1;
            }
        }
        if slim.len() < if closed { 4 } else { 2 } {
            slim = out;
        }
        if closed && slim.len() > 1 {
            slim.pop();
        }
        slim
    }
}

/// halbieren, bis Strecke und Kurve höchstens `tol` auseinanderliegen; hängt die Punkte nach t0 an
fn split(go: &dyn Fn(f64) -> P, t0: f64, t1: f64, a: P, b: P, tol: f64, depth: u8, out: &mut Vec<P>) {
    let off = |q: P| {
        let (d, l) = ([b[0] - a[0], b[1] - a[1]], dist(a, b));
        if l < 1e-12 { dist(a, q) } else { ((q[0] - a[0]) * d[1] - (q[1] - a[1]) * d[0]).abs() / l }
    };
    let m = go((t0 + t1) / 2.0);
    let far = |f: f64| off(go(t0 + (t1 - t0) * f)) > tol;
    if depth > 0 && (off(m) > tol || far(0.25) || far(0.75)) {
        let tm = (t0 + t1) / 2.0;
        split(go, t0, tm, a, m, tol, depth - 1, out);
        split(go, tm, t1, m, b, tol, depth - 1, out);
    } else {
        out.push(b);
    }
}

/// Richtung der Kurve in den Punkten, die nur Zwischenpunkte einer runden Linie sind (kleiner Knick, ähnliche Längen)
fn tangents(pts: &[P], closed: bool) -> Vec<Option<P>> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            if n < 3 || (!closed && (i == 0 || i == n - 1)) {
                return None;
            }
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (l1, l2) = (dist(a, b), dist(b, c));
            if l1 < 1e-9 || l2 < 1e-9 || l1 > 4.0 * l2 || l2 > 4.0 * l1 {
                return None;
            }
            let (d, e) = (unit([b[0] - a[0], b[1] - a[1]]), unit([c[0] - b[0], c[1] - b[1]]));
            let turn = jsmath::atan2(d[0] * e[1] - d[1] * e[0], d[0] * e[0] + d[1] * e[1]).abs();
            // Tangente des Kreises durch die drei Punkte
            (1e-6..0.5).contains(&turn).then(|| unit([d[0] * l2 + e[0] * l1, d[1] * l2 + e[1] * l1]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(kind: &str) -> Opts {
        Opts { kind: kind.into(), ..Opts::default() }
    }
    const BOX: [f64; 4] = [0.0, 0.0, 100.0, 20.0];
    fn rect(b: [f64; 4]) -> Vec<P> {
        vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
    }
    fn circle(c: P, r: f64, n: usize) -> Vec<P> {
        (0..n).map(|i| i as f64 / n as f64 * 2.0 * PI).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
    }
    fn heart(k: f64) -> Vec<P> {
        (0..240)
            .map(|i| i as f64 / 240.0 * 2.0 * PI)
            .map(|t| [k * 16.0 * t.sin().powi(3), k * (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())])
            .collect()
    }
    fn near(a: P, b: P, tol: f64) {
        assert!(dist(a, b) <= tol, "{a:?} statt {b:?}");
    }
    /// Abstand zu einem Linienzug
    fn off(line: &[P], closed: bool, q: P) -> f64 {
        let n = line.len();
        (0..if closed { n } else { n - 1 })
            .map(|i| {
                let (a, b) = (line[i], line[(i + 1) % n]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18)).clamp(0.0, 1.0);
                dist(q, lerp(a, b, t))
            })
            .fold(f64::INFINITY, f64::min)
    }
    fn inside(ring: &[P], q: P) -> bool {
        let n = ring.len();
        let mut c = false;
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
                c = !c;
            }
        }
        c
    }

    #[test]
    fn zero_changes_nothing() {
        let o = Opts { angle: 0.0, arch: 0.0, wave: 0.0, wedge: 0.0, bulge: 0.0, twist: 0.0, ..Opts::default() };
        for k in &KINDS[..6] {
            let w = Warp::new(&Opts { kind: k.to_string(), ..o.clone() }, BOX, None).unwrap();
            for q in [[0.0, 0.0], [31.0, 7.0], [100.0, 20.0]] {
                near(w.at(q), q, 1e-9);
            }
            // gerade bleibt gerade: keine unnötigen Punkte
            assert_eq!(w.outline(&rect(BOX), true, TOL).len(), 4, "{k}");
        }
    }

    #[test]
    fn half_circle_keeps_the_length_of_the_middle() {
        let w = Warp::new(&Opts { angle: 180.0, ..opts("arc") }, BOX, None).unwrap();
        let r = 100.0 / PI;
        near(w.at([50.0, 10.0]), [50.0, 10.0], 1e-9);
        near(w.at([0.0, 10.0]), [50.0 - r, 10.0 - r], 1e-9);
        near(w.at([100.0, 10.0]), [50.0 + r, 10.0 - r], 1e-9);
        // oben liegt außen
        near(w.at([50.0, 20.0]), [50.0, 20.0], 1e-9);
        assert!((dist(w.at([0.0, 20.0]), [50.0, 10.0 - r]) - (r + 10.0)).abs() < 1e-9);
        // nach unten gebogen: gespiegelt
        let v = Warp::new(&Opts { angle: -180.0, ..opts("arc") }, BOX, None).unwrap();
        near(v.at([0.0, 10.0]), [50.0 - r, 10.0 + r], 1e-9);
        near(v.at([50.0, 0.0]), [50.0, 0.0], 1e-9);
        // auch ein ganzer Ring aus einem hohen Teil klappt nicht um
        let tall = [0.0, 0.0, 20.0, 60.0];
        let w = Warp::new(&Opts { angle: 360.0, ..opts("arc") }, tall, None).unwrap();
        assert!(!w.folds([10.0, 0.0]) && !w.folds([0.0, 30.0]) && !w.folds([20.0, 60.0]));
    }

    #[test]
    fn edges_move_as_chosen() {
        let at = |kind: &str, edge: &str| {
            let o = Opts { arch_edge: edge.into(), wave_edge: edge.into(), wave: 50.0, waves: 1.0, shift: 25.0, ..opts(kind) };
            let w = Warp::new(&o, BOX, None).unwrap();
            (w.at([50.0, 0.0])[1], w.at([50.0, 20.0])[1], w.at([0.0, 0.0])[1], w.at([0.0, 20.0])[1])
        };
        // 50 % von 20 mm = 10 mm in der Mitte, an den Enden nichts
        assert_eq!(at("arch", "both"), (10.0, 30.0, 0.0, 20.0));
        assert_eq!(at("arch", "top"), (0.0, 30.0, 0.0, 20.0));
        assert_eq!(at("arch", "bottom"), (-10.0, 20.0, 0.0, 20.0));
        assert_eq!(at("arch", "mirror"), (-10.0, 30.0, 0.0, 20.0));
        // eine Viertel-Welle verschoben: am Anfang oben, in der Mitte unten
        let (a, b, c, d) = at("wave", "both");
        for (v, w) in [(a, -10.0), (b, 10.0), (c, 10.0), (d, 30.0)] {
            assert!((v - w).abs() < 1e-9, "{v} {w}");
        }
        // stark eingedrückt bleibt noch etwas Höhe übrig
        let w = Warp::new(&Opts { arch: -90.0, arch_edge: "mirror".into(), ..opts("arch") }, BOX, None).unwrap();
        assert!((w.at([50.0, 20.0])[1] - w.at([50.0, 0.0])[1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn wedge_bulge_and_twist() {
        let w = |o: Opts| Warp::new(&o, BOX, None).unwrap();
        let up = w(Opts { wedge: 40.0, ..opts("wedge") });
        near(up.at([0.0, 0.0]), [0.0, 0.0], 1e-9);
        near(up.at([0.0, 20.0]), [20.0, 20.0], 1e-9);
        // andersherum: unten schmaler
        near(w(Opts { wedge: -40.0, ..opts("wedge") }).at([0.0, 0.0]), [20.0, 0.0], 1e-9);
        let base = w(Opts { wedge: 50.0, dir: "base".into(), ..opts("wedge") });
        near(base.at([0.0, 20.0]), [0.0, 10.0], 1e-9);
        near(base.at([100.0, 20.0]), [100.0, 20.0], 1e-9);
        let side = w(Opts { wedge: 50.0, dir: "side".into(), ..opts("wedge") });
        near(side.at([0.0, 20.0]), [0.0, 15.0], 1e-9);
        // Lupe: Ränder bleiben, Mitte höher und breiter
        let b = w(Opts { bulge: 100.0, ..opts("bulge") });
        near(b.at([0.0, 20.0]), [0.0, 20.0], 1e-9);
        near(b.at([50.0, 20.0]), [50.0, 30.0], 1e-9);
        assert!(b.at([51.0, 10.0])[0] - 50.0 > 1.3);
        // Strudel: Mitte bleibt, Abstand zur Mitte bleibt
        let t = w(opts("twist"));
        near(t.at([50.0, 10.0]), [50.0, 10.0], 1e-9);
        assert!((dist(t.at([60.0, 10.0]), [50.0, 10.0]) - 10.0).abs() < 1e-9);
        near(t.at([100.0, 20.0]), [100.0, 20.0], 1e-9);
    }

    #[test]
    fn new_lines_follow_the_curve() {
        let g = Guide::Area(heart(4.0));
        let l = Guide::Line((0..=60).map(|i| i as f64 * 3.0).map(|x| [x, 20.0 * (x / 40.0).sin()]).collect());
        for k in KINDS {
            let o = Opts { waves: 3.0, twist: 200.0, ..opts(k) };
            let w = Warp::new(&o, BOX, Some(if k == "along" { &l } else { &g })).unwrap();
            let src = rect(BOX);
            let out = w.outline(&src, true, TOL);
            assert!(out.len() < 1500, "{k}: {}", out.len());
            for i in 0..4 {
                for j in 0..=500 {
                    let q = lerp(src[i], src[(i + 1) % 4], j as f64 / 500.0);
                    let d = off(&out, true, w.at(q));
                    // die Spitzen des Herzens sind ein Knick, dort darf es etwas mehr sein
                    assert!(d < if k == "fill" { 0.1 } else { 0.03 }, "{k} {q:?}: {d}");
                }
            }
        }
    }

    #[test]
    fn round_lines_stay_round_when_they_grow() {
        // Kreis Ø 4, wie eine Schrift ihn zeichnet (Abweichung unter 0,02 mm), auf das Zehnfache gezogen
        let c = circle([50.0, 10.0], 2.0, 24);
        let rail = |y: f64| vec![[0.0, y], [1000.0, y]];
        let w = Warp::new(&Opts { margin: 0.0, ..opts("fill") }, BOX, Some(&Guide::Rails(rail(0.0), rail(200.0)))).unwrap();
        near(w.at([50.0, 10.0]), [500.0, 100.0], 1e-9);
        let out = w.outline(&c, true, TOL);
        assert!(out.len() > 60, "{}", out.len());
        for q in &out {
            assert!((dist(*q, [500.0, 100.0]) - 20.0).abs() < 0.02, "{q:?}");
        }
        // ein gezeichnetes Sechseck bleibt eines
        assert_eq!(w.outline(&circle([50.0, 10.0], 8.0, 6), true, TOL).len(), 6);
        assert_eq!(w.outline(&circle([50.0, 10.0], 8.0, 20), true, TOL).len(), 20);
    }

    #[test]
    fn fills_a_circle_and_a_heart() {
        for (ring, margin) in [(circle([200.0, 50.0], 40.0, 120), 0.0), (circle([200.0, 50.0], 40.0, 120), 5.0), (heart(5.0), 3.0)] {
            let w = Warp::new(&Opts { margin, ..opts("fill") }, BOX, Some(&Guide::Area(ring.clone()))).unwrap();
            assert_eq!(w.note, None);
            let out = w.outline(&rect(BOX), true, TOL);
            for q in &out {
                assert!(inside(&ring, *q) || off(&ring, true, *q) < 0.05, "{q:?}");
                assert!(off(&ring, true, *q) > margin - 0.05, "{q:?} {}", off(&ring, true, *q));
            }
            // und nutzt den Platz: oben und unten bis an den Rand
            let b = frame(out.iter()).unwrap();
            let r = frame(ring.iter()).unwrap();
            assert!(r[3] - b[3] < margin + 1.5, "{b:?} {r:?}");
            // unten nur beim Kreis: in der Spitze des Herzens braucht der Rand mehr Platz
            assert!(ring.len() == 240 || b[1] - r[1] < margin + 1.5, "{b:?} {r:?}");
            assert!(!w.folds([0.0, 0.0]) && !w.folds([50.0, 20.0]));
        }
        // kleinere Mindesthöhe = weiter in die Enden hinein
        let wide = |ends: f64| {
            let w = Warp::new(&Opts { margin: 0.0, ends, ..opts("fill") }, BOX, Some(&Guide::Area(circle([0.0, 0.0], 40.0, 120)))).unwrap();
            w.at([100.0, 10.0])[0] - w.at([0.0, 10.0])[0]
        };
        assert!((wide(60.0) - 64.0).abs() < 0.3, "{}", wide(60.0));
        assert!(wide(10.0) > 79.0);
        // Einbuchtung zur Seite wird gemeldet, kein Platz auch
        let c_shape = vec![[0.0, 0.0], [60.0, 0.0], [60.0, 10.0], [10.0, 10.0], [10.0, 30.0], [60.0, 30.0], [60.0, 40.0], [0.0, 40.0]];
        assert_eq!(Warp::new(&opts("fill"), BOX, Some(&Guide::Area(c_shape))).unwrap().note, Some("wp.rough"));
        let tiny = Guide::Area(circle([0.0, 0.0], 1.0, 30));
        assert_eq!(Warp::new(&opts("fill"), BOX, Some(&tiny)).err(), Some("wp.noRoom"));
        assert_eq!(Warp::new(&opts("fill"), BOX, None).err(), Some("wp.needShape"));
        assert_eq!(Warp::new(&opts("along"), BOX, None).err(), Some("wp.needLine"));
    }

    #[test]
    fn between_two_lines_in_any_order_and_direction() {
        let (low, high) = (vec![[0.0, 0.0], [80.0, 0.0]], vec![[0.0, 30.0], [40.0, 50.0], [80.0, 30.0]]);
        let rev = |l: &Vec<P>| l.iter().rev().copied().collect::<Vec<P>>();
        let o = Opts { margin: 0.0, ..opts("fill") };
        for g in [Guide::Rails(low.clone(), high.clone()), Guide::Rails(high.clone(), low.clone()), Guide::Rails(rev(&low), high.clone()), Guide::Rails(rev(&high), rev(&low))] {
            let w = Warp::new(&o, BOX, Some(&g)).unwrap();
            near(w.at([0.0, 0.0]), [0.0, 0.0], 1e-9);
            near(w.at([50.0, 20.0]), [40.0, 50.0], 1e-9);
            near(w.at([100.0, 20.0]), [80.0, 30.0], 1e-9);
        }
        let w = Warp::new(&Opts { margin: 5.0, ..o }, BOX, Some(&Guide::Rails(low, high))).unwrap();
        near(w.at([50.0, 0.0]), [40.0, 5.0], 1e-9);
        near(w.at([50.0, 20.0]), [40.0, 45.0], 1e-9);
    }

    #[test]
    fn along_a_line_and_around_a_circle() {
        let o = Opts { align: "start".into(), ..opts("along") };
        // von rechts nach links gezeichnet: gelesen wird trotzdem von links
        let line = Guide::Line(vec![[200.0, 5.0], [0.0, 5.0]]);
        let w = Warp::new(&o, BOX, Some(&line)).unwrap();
        near(w.at([0.0, 0.0]), [0.0, 5.0], 1e-9);
        near(w.at([30.0, 20.0]), [30.0, 25.0], 1e-9);
        let w = Warp::new(&Opts { align: "center".into(), gap: 2.0, ..o.clone() }, BOX, Some(&line)).unwrap();
        near(w.at([0.0, 0.0]), [50.0, 7.0], 1e-9);
        let w = Warp::new(&Opts { fit: true, sit: "under".into(), ..o.clone() }, BOX, Some(&line)).unwrap();
        near(w.at([100.0, 20.0]), [200.0, 5.0], 1e-9);
        let short = Guide::Line(vec![[0.0, 0.0], [50.0, 0.0]]);
        let w = Warp::new(&o, BOX, Some(&short)).unwrap();
        assert_eq!(w.note, Some("wp.longer"));
        near(w.at([100.0, 0.0]), [100.0, 0.0], 1e-9);
        // Kreis: außen herum, die Mitte sitzt oben; andere Seite: innen, die Mitte unten
        let ring = Guide::Area(circle([0.0, 0.0], 50.0, 720));
        let o = opts("along");
        let w = Warp::new(&o, BOX, Some(&ring)).unwrap();
        near(w.at([50.0, 0.0]), [0.0, 50.0], 0.01);
        near(w.at([50.0, 20.0]), [0.0, 70.0], 0.01);
        assert!(w.at([0.0, 0.0])[0] < -30.0);
        let w = Warp::new(&Opts { flip: true, ..o.clone() }, BOX, Some(&ring)).unwrap();
        near(w.at([50.0, 0.0]), [0.0, -50.0], 0.01);
        near(w.at([50.0, 20.0]), [0.0, -30.0], 0.01);
        assert!(w.at([0.0, 0.0])[0] < -30.0);
        // einmal ganz herum: Anfang und Ende treffen sich
        let w = Warp::new(&Opts { fit: true, ..o }, BOX, Some(&ring)).unwrap();
        near(w.at([0.0, 0.0]), w.at([100.0, 0.0]), 1e-6);
    }

    #[test]
    fn a_corner_bends_only_near_the_corner_and_tight_curves_are_reported() {
        let l = Guide::Line(vec![[0.0, 0.0], [100.0, 0.0], [100.0, -100.0]]);
        let w = Warp::new(&Opts { align: "start".into(), ..opts("along") }, [0.0, 0.0, 200.0, 20.0], Some(&l)).unwrap();
        near(w.at([50.0, 20.0]), [50.0, 20.0], 1e-9);
        near(w.at([150.0, 20.0]), [120.0, -50.0], 1e-9);
        // außen herum geht es, innen herum klappt es um
        assert!(!w.folds([100.0, 20.0]));
        let l = Guide::Line(vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]]);
        let w = Warp::new(&Opts { align: "start".into(), ..opts("along") }, [0.0, 0.0, 200.0, 20.0], Some(&l)).unwrap();
        assert!(w.folds([99.0, 19.0]));
    }

    #[test]
    fn a_straight_line_can_be_bent_too() {
        let flat = [0.0, 5.0, 100.0, 5.0];
        let w = Warp::new(&Opts { angle: 90.0, ..opts("arc") }, flat, None).unwrap();
        let out = w.outline(&[[0.0, 5.0], [100.0, 5.0]], false, TOL);
        assert!(out.len() > 10);
        near(w.at([50.0, 5.0]), [50.0, 5.0], 1e-9);
        let w = Warp::new(&opts("wave"), flat, None).unwrap();
        assert!(w.outline(&[[0.0, 5.0], [100.0, 5.0]], false, TOL).len() > 10);
    }

    #[test]
    fn a_text_ring_has_a_gap() {
        let f = [0.0, 0.0, 100.0, 20.0];
        let ring = Guide::Area((0..90).map(|i| i as f64 / 90.0 * 2.0 * PI).map(|a| [40.0 * a.cos(), 40.0 * a.sin()]).collect());
        let gap = |o: &Opts, g: Option<&Guide>, y: f64| {
            let w = Warp::new(o, f, g).unwrap();
            let (a, b) = (w.at([0.0, y]), w.at([100.0, y]));
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        let arc = |angle: f64, seam: bool| Opts { kind: "arc".into(), angle, seam, ..Opts::default() };
        let along = |seam: bool| Opts { kind: "along".into(), fit: true, seam, ..Opts::default() };
        // ohne Text schließt sich der Ring, mit Text bleiben gut 7 mm frei (gemessen auf der Mitte bzw. der Linie)
        assert!(gap(&arc(360.0, false), None, 10.0) < 1e-6 && gap(&along(false), Some(&ring), 0.0) < 0.01);
        assert!((gap(&arc(360.0, true), None, 10.0) - 7.0).abs() < 0.1 && (gap(&arc(-360.0, true), None, 10.0) - 7.0).abs() < 0.1);
        assert!((gap(&along(true), Some(&ring), 0.0) - 7.0 * 251.3 / 107.0).abs() < 0.3);
        // weniger als ganz herum: die Lücke ist schon da, nichts ändert sich
        assert_eq!(gap(&arc(300.0, true), None, 10.0), gap(&arc(300.0, false), None, 10.0));
        assert!((gap(&arc(350.0, true), None, 10.0) - 7.0).abs() < 0.1);
    }

    #[test]
    fn values_survive_the_file() {
        let o = Opts { kind: "wave".into(), waves: 3.5, wave_edge: "mirror".into(), flip: true, gap: -2.0, ..Opts::default() };
        assert_eq!(Opts::default().read(&o.to_json()), o);
        // Unsinn wird nicht übernommen
        let bad = json!({ "kind": "nix", "waves": 900, "angle": "x", "fit": 1 });
        assert_eq!(Opts::default().read(&bad), Opts { waves: 20.0, ..Opts::default() });
        for g in [Guide::Area(circle([0.0, 0.0], 5.0, 5)), Guide::Line(vec![[0.0, 1.0], [2.0, 3.0]]), Guide::Rails(vec![[0.0, 1.0], [2.0, 3.0]], vec![[4.0, 5.0], [6.0, 7.0]])] {
            assert_eq!(Guide::from_json(&g.to_json()), Some(g));
        }
        assert_eq!(Guide::from_json(&json!({ "area": [[0, 0]] })), None);
    }
}
