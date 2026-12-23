//! FLÜGELRIPPEN – Rippen und Holme für Modellflugzeuge und Deko-Flügel. Das Profil kommt aus der NACA-Formel mit vier
//! Ziffern (Wölbung, ihre Lage, Dicke) oder aus einer Profildatei (.dat). Jede Rippe ist das Profil in ihrer Tiefe, mit
//! Ausschnitten für Holme, Löchern zum Leichtermachen und auf Wunsch Füßen, damit alle auf einem Brett gerade stehen.
//!
//! Maße in mm. Rippe: x von der Nase nach hinten, y nach oben, die Sehne liegt auf y = 0. Der Hauptholm steht senkrecht zu
//! den Rippen; ein zweiter Holm läuft bei einem zugespitzten Flügel leicht schräg, seine Schlitze sind so viel breiter.
//! Festigkeit und Flugverhalten sind nicht gerechnet.
use crate::nameconnect::{bounds, edge_dist, in_region, XY};
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub const FOILS: [&str; 7] = ["2412", "4412", "6409", "0009", "0012", "own", "file"];
pub const SPARS: [&str; 4] = ["board", "strips", "tube", "none"];
pub const HOLES: [&str; 3] = ["round", "frame", "none"];
/// so viel Holz soll am Holm mindestens stehen bleiben
pub const MIN_LEFT: f64 = 2.0;
/// dünner darf die Rippe hinten nicht enden
pub const MIN_TAIL: f64 = 1.5;
/// kleinstes Loch (Radius)
const MIN_R: f64 = 2.5;

#[derive(Clone, Debug, PartialEq)]
pub struct WingOptions {
    /// Profil mit Tiefe 1, gegen den Uhrzeigersinn, ohne doppelten Schluss-Punkt
    pub foil: Vec<XY>,
    /// Tiefe an der Wurzel und an der Spitze
    pub root: f64,
    pub tip: f64,
    /// Länge der Flügelhälfte über die äußeren Rippen
    pub span: f64,
    pub n: usize,
    pub spar: String,
    /// Lage der Holme in Anteilen der Tiefe; der zweite nur, wenn es ihn gibt
    pub at: Vec<f64>,
    /// Leisten: Breite und Höhe; Rohr: Durchmesser
    pub strip: [f64; 2],
    pub tube: f64,
    /// Dicke der Platte (Rippen und Holm-Bretter)
    pub t: f64,
    pub play: f64,
    /// Beplankung: um so viel wird die Rippe rundum kleiner
    pub skin: f64,
    /// vorne und hinten abgeschnitten (Nasen- und Endleiste)
    pub le: f64,
    pub te: f64,
    pub holes: String,
    /// Stegbreite um die Löcher
    pub web: f64,
    pub feet: bool,
    pub numbers: bool,
    /// Fräser-Ø für Dogbones, 0 = keine
    pub tool: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Rib {
    /// Nummer ab 0, 0 = Wurzel
    pub no: usize,
    /// Tiefe des ganzen Profils
    pub chord: f64,
    /// Mitte der Rippe entlang des Flügels, Lage der Nase in Flugrichtung
    pub z: f64,
    pub nose: f64,
    pub area: Multi,
    /// Linien zum Abbrechen der Füße
    pub score: Vec<[XY; 2]>,
    /// Platz für die Nummer: x, y (linke untere Ecke), Höhe
    pub label: Option<[f64; 3]>,
    /// dickste Stelle des Holzes, Rest am Holm und Dicke am hinteren Ende
    pub height: f64,
    pub left: f64,
    pub tail: f64,
}

/// ein Holm-Brett: x entlang des Flügels, y nach oben
#[derive(Clone, Debug)]
pub struct Spar {
    pub area: Multi,
    /// Anfang und Richtung von oben gesehen (Flügel-Länge, Flugrichtung)
    pub from: XY,
    pub dir: XY,
}

/// gekaufte Leiste oder Rohr, nur für die Ansicht: Querschnitt um die Mitte und die Mitte an beiden Enden (Flügel-Länge,
/// Flugrichtung, Höhe)
#[derive(Clone, Debug)]
pub struct Rod {
    pub shape: Vec<XY>,
    pub from: [f64; 3],
    pub to: [f64; 3],
}

#[derive(Clone, Debug, Default)]
pub struct Wing {
    pub ribs: Vec<Rib>,
    pub spars: Vec<Spar>,
    pub rods: Vec<Rod>,
    /// Abstand der Rippen (Mitte zu Mitte)
    pub gap: f64,
}

// ------------------------------------------------------------------ Profile

/// NACA-Profil mit vier Ziffern: Wölbung und ihre Lage in % der Tiefe, Dicke in %; `n` Punkte je Seite, vorne dichter
pub fn naca(camber: f64, at: f64, thick: f64, n: usize) -> Vec<XY> {
    let (m, p, t) = (camber / 100.0, (at / 100.0).clamp(0.05, 0.95), thick / 100.0);
    let side = |k: usize, up: bool| {
        let x = 0.5 - 0.5 * (PI * k as f64 / n as f64).cos();
        let y = 5.0 * t * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1015 * x.powi(4));
        let (yc, slope) = if x < p { (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x)) } else { (m / ((1.0 - p) * (1.0 - p)) * (1.0 - 2.0 * p + 2.0 * p * x - x * x), 2.0 * m / ((1.0 - p) * (1.0 - p)) * (p - x)) };
        let (s, c) = slope.atan().sin_cos();
        if up { [x - y * s, yc + y * c] } else { [x + y * s, yc - y * c] }
    };
    // oben von hinten nach vorne, unten zurück
    let mut v: Vec<XY> = (0..=n).rev().map(|k| side(k, true)).collect();
    v.extend((1..=n).map(|k| side(k, false)));
    v
}

/// Profildatei: Name in der ersten Zeile, dann x y je Zeile. Entweder einmal rundum (hinten – oben – vorne – unten –
/// hinten) oder erst die Zahl der Punkte und dann oben und unten je von vorne nach hinten. Auf Tiefe 1 gebracht
pub fn parse_dat(text: &str) -> Option<(String, Vec<XY>)> {
    let two = |l: &str| -> Option<XY> {
        let v: Vec<f64> = l.split([' ', '\t', ',', ';']).filter(|s| !s.is_empty()).map(|s| s.parse::<f64>()).collect::<Result<_, _>>().ok()?;
        (v.len() == 2 && v.iter().all(|x| x.is_finite() && x.abs() < 1e4)).then(|| [v[0], v[1]])
    };
    let mut name = String::new();
    let mut p: Vec<XY> = vec![];
    for (i, l) in text.lines().map(str::trim).filter(|l| !l.is_empty()).take(2100).enumerate() {
        match two(l) {
            Some(q) => p.push(q),
            None if i == 0 => name = l.chars().filter(|c| !c.is_control()).take(60).collect(),
            // Bemerkungen zwischen den Zahlen
            None if l.starts_with(['#', '!', '%']) => {}
            None => return None,
        }
    }
    // Zahl der Punkte oben und unten
    if p.first().is_some_and(|q| q[0] > 2.0 && q[1] > 2.0 && q[0].fract() == 0.0 && q[1].fract() == 0.0 && (q[0] + q[1]) as usize == p.len() - 1) {
        let k = p[0][0] as usize;
        let (up, low) = (p[1..=k].to_vec(), p[k + 1..].to_vec());
        p = up.into_iter().rev().chain(low.into_iter().skip(1)).collect();
    }
    p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
    if p.len() > 1 && (p[0][0] - p[p.len() - 1][0]).hypot(p[0][1] - p[p.len() - 1][1]) < 1e-9 {
        p.pop();
    }
    if !(8..=2000).contains(&p.len()) {
        return None;
    }
    let (x0, x1) = p.iter().fold((f64::MAX, f64::MIN), |b, q| (b.0.min(q[0]), b.1.max(q[0])));
    let k = 1.0 / (x1 - x0);
    if !k.is_finite() {
        return None;
    }
    // die Nase liegt auf der Sehne
    let nose = p.iter().find(|q| q[0] == x0)?[1];
    let mut p: Vec<XY> = p.iter().map(|q| [(q[0] - x0) * k, (q[1] - nose) * k]).collect();
    if polygon_area(&p) < 0.0 {
        p.reverse();
    }
    check_foil(p).map(|p| (name, p))
}
/// taugt das als Profil (Tiefe 1)? Nicht, wenn sich die Linie kreuzt oder die Dicke nicht passt
pub fn check_foil(p: Vec<XY>) -> Option<Vec<XY>> {
    let fold = |k: usize| p.iter().fold((f64::MAX, f64::MIN), |b, q| (b.0.min(q[k]), b.1.max(q[k])));
    let ((x0, x1), (y0, y1)) = (fold(0), fold(1));
    ((8..=2000).contains(&p.len()) && (0.99..=1.01).contains(&(x1 - x0)) && (0.02..=0.6).contains(&(y1 - y0)) && simple(&p) && polygon_area(&p) > 0.0).then_some(p)
}
/// kreuzt sich der Ring nirgends?
fn simple(p: &[XY]) -> bool {
    let n = p.len();
    let side = |a: XY, b: XY, c: XY| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    (0..n).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % n]);
        (i + 2..n).filter(|j| (j + 1) % n != i).all(|j| {
            let (c, d) = (p[j], p[(j + 1) % n]);
            !(side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0)
        })
    })
}

// ------------------------------------------------------------------ kleine Helfer

fn closed(mut r: Vec<XY>) -> Vec<XY> {
    if let Some(&f) = r.first() {
        r.push(f);
    }
    r
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    vec![vec![closed(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]])]]
}
fn disk(x: f64, y: f64, r: f64) -> Multi {
    // Sehne höchstens 0,01 mm neben dem Kreis
    let n = (PI / (1.0 - 0.01 / r.max(0.05)).max(0.0).acos()).ceil().clamp(16.0, 360.0) as usize;
    vec![vec![closed((0..n).map(|k| 2.0 * PI * k as f64 / n as f64).map(|a| [x + r * a.cos(), y + r * a.sin()]).collect())]]
}
/// so tief reicht der Kreis für einen Fräser mit Radius `r` unter den Grund des Schlitzes
fn bone(r: f64) -> f64 {
    r * (1.0 - std::f64::consts::FRAC_1_SQRT_2)
}
/// Schlitz der Breite `w` um x mit dem Grund bei `y`, nach oben (oder unten) offen. Mit `r` (links, rechts) bekommen die
/// Ecken Platz für einen runden Fräser: ein Kreis durch die Ecke. Gleich als eine Form gebaut, denn Kreis und Schlitz haben
/// die Ecke gemeinsam, und mit fast gleichen Punkten kommt die Flächen-Rechnung nicht zurecht
fn notch(x: f64, w: f64, y: f64, up: bool, r: [f64; 2]) -> Multi {
    let h = w / 2.0;
    // rechte Hälfte von oben nach unten bis zur Mitte, relativ zum Grund
    let half = |r: f64| -> Vec<XY> {
        let mut out = vec![[h, 1e4]];
        if r <= 0.0 {
            out.push([h, 0.0]);
            return out;
        }
        let a = r * std::f64::consts::FRAC_1_SQRT_2;
        let end = if h >= 2.0 * a { PI * 0.75 } else { (-(h - a) / r).clamp(-1.0, 1.0).acos() };
        let n = ((end + PI / 4.0) / (2.0 * (1.0 - 0.005 / r.max(0.05)).max(0.0).acos())).ceil().clamp(6.0, 90.0) as usize;
        out.extend((0..=n).map(|k| PI / 4.0 - (end + PI / 4.0) * k as f64 / n as f64).map(|t| [h - a + r * t.cos(), a + r * t.sin()]));
        out
    };
    let mut ring = half(r[1]);
    let left: Vec<XY> = half(r[0]).iter().rev().map(|q| [-q[0], q[1]]).collect();
    // treffen sich beide Bögen in der Mitte, gibt es diesen Punkt nur einmal
    let last = ring[ring.len() - 1];
    let skip = usize::from((last[0] - left[0][0]).hypot(last[1] - left[0][1]) < 1e-6);
    ring.extend_from_slice(&left[skip..]);
    let f = if up { 1.0 } else { -1.0 };
    let mut ring: Vec<XY> = ring.iter().map(|q| [x + q[0], y + f * q[1]]).collect();
    if polygon_area(&ring) < 0.0 {
        ring.reverse();
    }
    vec![vec![closed(ring)]]
}
fn cut(a: Multi, b: &[Multi]) -> Result<Multi, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(a);
    }
    let mut last = Err(String::new());
    // fast gleiche Punkte können die Rechnung abbrechen: dann mit um ein paar Zehntausendstel mm verschobenen Ausschnitten
    for k in 0..4 {
        let d = [k as f64 * 2.3e-4, k as f64 * 1.7e-4];
        let mut g = vec![a.clone()];
        g.extend(b.iter().map(|m| m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()).collect()).collect::<Multi>()));
        last = polyclip::run(Op::Difference, &g);
        if last.is_ok() {
            break;
        }
    }
    last
}
/// Höhe unten und oben auf der senkrechten Linie bei x
fn span_at(m: &Multi, x: f64) -> Option<[f64; 2]> {
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for r in m.iter().filter_map(|p| p.first()) {
        for s in r.windows(2) {
            let (a, b) = (s[0], s[1]);
            if (a[0] <= x && x <= b[0]) || (b[0] <= x && x <= a[0]) {
                for y in if (b[0] - a[0]).abs() < 1e-12 { [a[1], b[1]] } else { [a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]); 2] } {
                    (lo, hi) = (lo.min(y), hi.max(y));
                }
            }
        }
    }
    (hi >= lo).then_some([lo, hi])
}
/// was zwischen x − w/2 und x + w/2 überall im Holz liegt
fn clear_at(m: &Multi, x: f64, w: f64) -> Option<[f64; 2]> {
    let mut b = [f64::MIN, f64::MAX];
    for k in 0..=6 {
        let s = span_at(m, x - w / 2.0 + w * k as f64 / 6.0)?;
        b = [b[0].max(s[0]), b[1].min(s[1])];
    }
    Some(b)
}
fn ring_of(m: &Multi) -> Vec<XY> {
    let mut r = m.iter().filter_map(|p| p.first()).max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).cloned().unwrap_or_default();
    if r.len() > 1 && r[0] == r[r.len() - 1] {
        r.pop();
    }
    r
}

/// Ausschnitt eines Holms in der Rippe
struct Notch {
    x: f64,
    w: f64,
    /// Höhe der Mitte von Leisten und Rohr
    mid: Vec<f64>,
}

impl WingOptions {
    fn chord(&self, i: usize) -> f64 {
        self.root + (self.tip - self.root) * i as f64 / (self.n - 1) as f64
    }
    /// Neigung des Holms Nummer k gegen den ersten: (cos, |tan|, Versatz je mm Flügel)
    fn lean(&self, k: usize) -> (f64, f64, f64) {
        let dx = (self.at[k] - self.at[0]) * (self.tip - self.root) / (self.span - self.t).max(1.0);
        (1.0 / 1f64.hypot(dx), dx.abs(), dx)
    }
    /// so breit wird ein Schlitz für ein `w` breites Teil, das schräg durch eine `t` dicke Platte geht
    fn slot(&self, k: usize, w: f64) -> f64 {
        let (c, t, _) = self.lean(k);
        w / c + self.t * t + self.play
    }
}

/// Rippe ohne Löcher, Füße und Nummer; dazu die Holm-Ausschnitte
fn body(o: &WingOptions, i: usize) -> Result<Option<(Multi, Vec<Notch>, Rib)>, String> {
    let c = o.chord(i);
    let mut ring: Vec<XY> = o.foil.iter().map(|q| [q[0] * c, q[1] * c]).collect();
    if o.skin > 0.0 {
        ring = ring_of(&offset_polygon(&ring, -o.skin, 0.01).into_iter().map(|r| vec![closed(r)]).collect());
    }
    if ring.len() < 3 {
        return Ok(None);
    }
    let mut m = vec![vec![closed(ring)]];
    if o.le > 0.0 || o.te > 0.0 {
        if o.le + o.te >= c - 5.0 {
            return Ok(None);
        }
        m = polyclip::run(Op::Intersection, &[m, rect(o.le, -c, c - o.te, c)])?;
    }
    if m.is_empty() {
        return Ok(None);
    }
    let b = bounds(&m);
    let mut rib = Rib { no: i, chord: c, ..Default::default() };
    let spans: Vec<f64> = (1..60).filter_map(|k| span_at(&m, b.x0 + (b.x1 - b.x0) * k as f64 / 60.0)).map(|s| s[1] - s[0]).collect();
    rib.height = spans.iter().copied().fold(0.0, f64::max);
    rib.tail = span_at(&m, b.x1 - 0.5).map_or(0.0, |s| s[1] - s[0]);
    rib.left = f64::MAX;
    let mut cuts = vec![];
    let mut notches = vec![];
    if o.spar != "none" {
        for (k, p) in o.at.iter().enumerate() {
            let x = p * c;
            let r = o.tool / 2.0;
            let (w, left, mid) = match o.spar.as_str() {
                "strips" => {
                    let w = o.slot(k, o.strip[0]);
                    let Some(s) = clear_at(&m, x, w) else { rib.left = 0.0; continue };
                    cuts.push(notch(x, w, s[1] - o.strip[1], true, [r; 2]));
                    cuts.push(notch(x, w, s[0] + o.strip[1], false, [r; 2]));
                    (w, s[1] - s[0] - 2.0 * (o.strip[1] + bone(r)), vec![s[1] - o.strip[1] / 2.0, s[0] + o.strip[1] / 2.0])
                }
                "tube" => {
                    let w = o.slot(k, o.tube);
                    let Some(s) = span_at(&m, x) else { rib.left = 0.0; continue };
                    let y = (s[0] + s[1]) / 2.0;
                    cuts.push(disk(x, y, w / 2.0));
                    (w, edge_dist(&m, x, y) - w / 2.0, vec![y])
                }
                _ => {
                    let w = o.slot(k, o.t);
                    let Some(s) = clear_at(&m, x, w) else { rib.left = 0.0; continue };
                    let y = (s[0] + s[1]) / 2.0;
                    cuts.push(notch(x, w, y - o.play / 2.0, true, [r; 2]));
                    (w, y - o.play / 2.0 - bone(r) - s[0], vec![])
                }
            };
            rib.left = rib.left.min(left);
            notches.push(Notch { x, w, mid });
        }
    }
    Ok(Some((cut(m, &cuts)?, notches, rib)))
}

/// Platz für die Nummer: möglichst weit vorne, mit 1,2 mm Luft zum Rand
fn label_at(m: &Multi, digits: usize) -> Option<[f64; 3]> {
    let b = bounds(m);
    [6.0, 5.0, 4.0, 3.0].iter().find_map(|&h| {
        let w = label_w(digits, h);
        let mut x = b.x0 + 1.5;
        while x + w < b.x1 {
            if let Some(s) = span_at(m, x + w / 2.0) {
                let y = (s[0] + s[1]) / 2.0 - h / 2.0;
                let ok = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x + w / 2.0, y], [x + w / 2.0, y + h], [x + w / 2.0, y + h / 2.0]].iter().all(|q| in_region(m, q[0], q[1]) && edge_dist(m, q[0], q[1]) >= 1.2);
                if ok {
                    return Some([x, y, h]);
                }
            }
            x += 1.0;
        }
        None
    })
}
/// Breite, die eine Nummer höchstens braucht
pub fn label_w(digits: usize, h: f64) -> f64 {
    h * 0.85 * digits as f64
}

/// runde Löcher auf der Mittellinie: immer das größte zuerst, überall bleibt `web` stehen
fn round_holes(m: &Multi, plain: &Multi, label: Option<[f64; 4]>, web: f64) -> Vec<[f64; 3]> {
    let b = bounds(plain);
    let step = ((b.x1 - b.x0) / 800.0).max(0.25);
    let to_label = |x: f64, y: f64| label.map_or(f64::MAX, |l| (l[0] - x).max(x - l[2]).max(0.0).hypot((l[1] - y).max(y - l[3]).max(0.0)) - 1.0);
    let mut list: Vec<[f64; 3]> = vec![];
    let mut x = b.x0 + step;
    while x < b.x1 {
        if let Some(s) = span_at(plain, x) {
            let y = (s[0] + s[1]) / 2.0;
            if in_region(m, x, y) {
                list.push([x, y, edge_dist(m, x, y).min(to_label(x, y)) - web]);
            }
        }
        x += step;
    }
    let mut out: Vec<[f64; 3]> = vec![];
    while out.len() < 40 {
        let Some(best) = list.iter().copied().max_by(|a, b| a[2].total_cmp(&b[2])).filter(|b| b[2] >= MIN_R) else { break };
        for q in &mut list {
            q[2] = q[2].min((q[0] - best[0]).hypot(q[1] - best[1]) - best[2] - web);
        }
        out.push(best);
    }
    out
}

/// Felder wie ein Fachwerk: innen überall `web` vom Rand, dazwischen senkrechte Stege, Ecken rund
fn frame_holes(m: &Multi, notches: &[Notch], label: Option<[f64; 4]>, web: f64, height: f64, tool: f64) -> Result<Vec<Vec<XY>>, String> {
    let inner: Multi = offset_polygon(&ring_of(m), -web, 0.01).into_iter().map(|r| vec![closed(r)]).collect();
    if inner.is_empty() {
        return Ok(vec![]);
    }
    let b = bounds(&inner);
    let far = 10.0 * (b.x1 - b.x0);
    let mut bars: Vec<[f64; 2]> = notches.iter().map(|n| [n.x - n.w / 2.0 - web, n.x + n.w / 2.0 + web]).collect();
    if let Some(l) = label {
        bars.push([l[0] - 1.0 - web, l[2] + 1.0 + web]);
    }
    bars.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // lange Felder teilen
    let mut from = b.x0;
    let mut more = vec![];
    for q in bars.iter().copied().chain([[b.x1, b.x1]]) {
        let w = q[0] - from;
        let k = (w / (height * 1.3).max(12.0)).round() as usize;
        for i in 1..k {
            let x = from + w * i as f64 / k as f64;
            more.push([x - web / 2.0, x + web / 2.0]);
        }
        from = from.max(q[1]);
    }
    bars.extend(more);
    let cells = cut(inner, &bars.iter().map(|q| rect(q[0], -far, q[1], far)).collect::<Vec<_>>())?;
    let r = (tool / 2.0).max(1.5);
    let mut out = vec![];
    for p in cells.iter().filter(|p| p.len() == 1) {
        let cell = ring_of(&vec![p.clone()]);
        for small in offset_polygon(&cell, -r, 0.01) {
            for back in offset_polygon(&small, r, 0.01) {
                if polygon_area(&back).abs() > 30.0 {
                    out.push(back);
                }
            }
        }
    }
    Ok(out)
}

/// Flügelhälfte rechnen; Rippen, die so nicht gehen (zu dünn für die Beplankung, zu kurz), fehlen
pub fn wing(o: &WingOptions) -> Result<Wing, String> {
    if o.foil.len() < 3 || o.n < 2 || o.at.is_empty() {
        return Ok(Wing::default());
    }
    let mut out = Wing { gap: (o.span - o.t) / (o.n - 1) as f64, ..Default::default() };
    let mut list = vec![];
    for i in 0..o.n {
        if let Some(b) = body(o, i)? {
            list.push(b);
        }
    }
    // alle Füße enden auf derselben Höhe: 4 mm unter der tiefsten Stelle
    let base = list.iter().map(|b| bounds(&b.0).y0).fold(0.0, f64::min) - 4.0;
    let digits = o.n.to_string().len();
    // Leisten und Rohre laufen gerade von der ersten zur letzten Rippe
    if let (Some(a), Some(b), true) = (list.first(), list.last(), list.len() == o.n) {
        let at = |q: &(Multi, Vec<Notch>, Rib), k: usize, j: usize| Some([q.1.get(k)?.x + o.at[0] * (o.root - q.2.chord), *q.1.get(k)?.mid.get(j)?]);
        let shape = if o.spar == "tube" { disk(0.0, 0.0, o.tube / 2.0) } else { rect(-o.strip[0] / 2.0, -o.strip[1] / 2.0, o.strip[0] / 2.0, o.strip[1] / 2.0) };
        for (k, j) in (0..o.at.len()).flat_map(|k| [(k, 0), (k, 1)]) {
            let (Some(p), Some(q)) = (at(a, k, j), at(b, k, j)) else { continue };
            // eine halbe Plattendicke weiter: bis zur Außenseite der äußeren Rippen
            let e = o.t / 2.0 / (o.span - o.t).max(1.0);
            let on = |f: f64| [o.t / 2.0 + (o.span - o.t) * f, p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f];
            out.rods.push(Rod { shape: ring_of(&shape), from: on(-e), to: on(1.0 + e) });
        }
    }
    for (m, notches, mut rib) in list {
        let plain = m.clone();
        let mut m = m;
        rib.z = o.t / 2.0 + rib.no as f64 * out.gap;
        rib.nose = o.at[0] * (o.root - rib.chord);
        if o.numbers {
            rib.label = label_at(&m, digits);
        }
        let label = rib.label.map(|l| [l[0], l[1], l[0] + label_w(digits, l[2]), l[1] + l[2]]);
        let holes: Vec<Multi> = match o.holes.as_str() {
            "round" => round_holes(&m, &plain, label, o.web).iter().map(|h| disk(h[0], h[1], h[2])).collect(),
            "frame" => frame_holes(&m, &notches, label, o.web, rib.height, o.tool)?.into_iter().map(|r| vec![vec![closed(r)]]).collect(),
            _ => vec![],
        };
        m = cut(m, &holes)?;
        if o.feet {
            let b = bounds(&plain);
            let len = b.x1 - b.x0;
            let w = (len * 0.06).clamp(6.0, 14.0);
            for want in [0.2, 0.75] {
                // nicht dort, wo unten eine Leiste sitzt
                let x = (0..60).flat_map(|k| [k as f64, -(k as f64)]).map(|k| b.x0 + len * want + k).find(|x| *x - w / 2.0 > b.x0 + 1.0 && *x + w / 2.0 < b.x1 - 1.0 && notches.iter().all(|n| o.spar == "tube" || (x - n.x).abs() > (w + n.w) / 2.0 + 2.0));
                let Some((x, [a, e])) = x.and_then(|x| Some((x, [span_at(&plain, x - w / 2.0)?[0], span_at(&plain, x + w / 2.0)?[0]]))) else { continue };
                // unten ist das Profil gewölbt: der Fuß reicht 0,6 mm hinein
                let top = (0..=8).filter_map(|k| span_at(&plain, x - w / 2.0 + w * k as f64 / 8.0)).map(|s| s[0]).fold(f64::MIN, f64::max) + 0.6;
                m = polyclip::run(Op::Union, &[m, rect(x - w / 2.0, base, x + w / 2.0, top)])?;
                rib.score.push([[x - w / 2.0, a], [x + w / 2.0, e]]);
            }
        }
        rib.area = m;
        out.ribs.push(rib);
    }
    if o.spar == "board" && out.ribs.len() == o.n {
        for k in 0..o.at.len() {
            out.spars.push(board(o, k, &out)?);
        }
    }
    Ok(out)
}

/// Holm-Brett: so hoch wie die Rippen an dieser Stelle, von unten bis zur Mitte geschlitzt
fn board(o: &WingOptions, k: usize, w: &Wing) -> Result<Spar, String> {
    let (cos, _, dx) = o.lean(k);
    let wide = o.slot(k, o.t);
    // Höhen ohne den Schlitz, der oben offen ist
    let at = |i: usize| -> Result<[f64; 2], String> {
        let bare = WingOptions { spar: "none".into(), holes: "none".into(), ..o.clone() };
        let m = body(&bare, i)?.map(|b| b.0).unwrap_or_default();
        Ok(clear_at(&m, o.at[k] * o.chord(i), wide).unwrap_or_default())
    };
    let (a, b) = (at(0)?, at(o.n - 1)?);
    let run = (o.n - 1) as f64 * w.gap / cos;
    let end = o.t / 2.0 / cos;
    let y = |s: f64, j: usize| a[j] + (b[j] - a[j]) * s / run;
    let (s0, s1) = (-end, run + end);
    let m = vec![vec![closed(vec![[s0, y(s0, 0)], [s1, y(s1, 0)], [s1, y(s1, 1)], [s0, y(s0, 1)]])]];
    let slots: Vec<Multi> = (0..o.n)
        .map(|i| {
            let s = run * i as f64 / (o.n - 1) as f64;
            // die äußersten Schlitze sind an den Brett-Enden offen: dort gibt es keine Ecke
            let r = [if i == 0 { 0.0 } else { o.tool / 2.0 }, if i + 1 == o.n { 0.0 } else { o.tool / 2.0 }];
            notch(s, wide, (y(s, 0) + y(s, 1)) / 2.0 + o.play / 2.0, false, r)
        })
        .collect();
    let m = cut(m, &slots)?;
    let area = m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] - s0, q[1]]).collect()).collect()).collect();
    Ok(Spar { area, from: [0.0, o.at[k] * o.root - dx * o.t / 2.0], dir: [cos, dx * cos] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> WingOptions {
        WingOptions {
            foil: naca(2.0, 40.0, 12.0, 60),
            root: 200.0,
            tip: 140.0,
            span: 500.0,
            n: 8,
            spar: "board".into(),
            at: vec![0.3],
            strip: [5.0, 3.0],
            tube: 8.0,
            t: 3.0,
            play: 0.1,
            skin: 0.0,
            le: 0.0,
            te: 10.0,
            holes: "round".into(),
            web: 3.5,
            feet: false,
            numbers: true,
            tool: 0.0,
        }
    }
    fn long(s: &Spar) -> f64 {
        let b = bounds(&s.area);
        b.x1 - b.x0
    }
    fn size(m: &Multi) -> f64 {
        m.iter().map(|p| p.iter().enumerate().map(|(i, r)| if i == 0 { polygon_area(&r[1..]).abs() } else { -polygon_area(&r[1..]).abs() }).sum::<f64>()).sum()
    }

    /// NACA 0012 bei 30 %: 0,6 · (0,162619 − 0,0378 − 0,031644 + 0,007676 − 0,000822) = 0,06002; 2412: Mittellinie bei 40 % = 2 %
    #[test]
    fn naca_numbers() {
        let m = |c, p, t| vec![vec![closed(naca(c, p, t, 100))]];
        let s = span_at(&m(0.0, 40.0, 12.0), 0.3).unwrap();
        assert!((s[1] - 0.06002).abs() < 1e-4 && (s[0] + 0.06002).abs() < 1e-4, "{s:?}");
        let s = span_at(&m(2.0, 40.0, 12.0), 0.4).unwrap();
        assert!(((s[0] + s[1]) / 2.0 - 0.02).abs() < 2e-4 && (s[1] - s[0] - 0.1161).abs() < 5e-4, "{s:?}");
        for f in [(2.0, 40.0, 12.0), (6.0, 40.0, 9.0), (0.0, 0.0, 9.0), (9.5, 20.0, 30.0)] {
            let v = naca(f.0, f.1, f.2, 60);
            assert!(polygon_area(&v) > 0.0 && simple(&v), "{f:?}");
        }
    }

    #[test]
    fn profile_files() {
        let v = naca(2.0, 40.0, 12.0, 20);
        // einmal rundum, in Prozent und mit Komma getrennt
        let t = format!("My foil\n{}", v.iter().map(|q| format!("{:.6}, {:.6}\n", q[0] * 100.0, q[1] * 100.0)).collect::<String>());
        let (name, p) = parse_dat(&t).unwrap();
        assert!(name == "My foil" && p.len() == 41 && p.iter().zip(&v).all(|(a, b)| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3));
        // oben und unten getrennt, je von vorne nach hinten
        let up: Vec<XY> = v[..=20].iter().rev().copied().collect();
        let f = |l: &[XY]| l.iter().map(|q| format!("  {:.6}  {:.6}\r\n", q[0], q[1])).collect::<String>();
        let (_, p2) = parse_dat(&format!("Two halves\r\n   21.   21.\r\n\r\n{}\r\n{}", f(&up), f(&v[20..]))).unwrap();
        assert!(p2.len() == 41 && p2.iter().zip(&p).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3));
        for bad in ["", "only a name", "x\n0 0\n1 1\n", "x\n1 2 3\n", "a\nb\nc\n", "x\n0 0\n1 0\n0 1\n1 1\n0 0.5\n2 2\n3 0\n0 3\n1 5\n", "x\nnan nan\ninf 1\n"] {
            assert!(parse_dat(bad).is_none(), "{bad:?}");
        }
    }

    /// Schlitz in der Rippe von oben und im Holm von unten treffen sich in der Mitte
    #[test]
    fn board_and_ribs_fit_into_each_other() {
        let o = WingOptions { holes: "none".into(), numbers: false, ..opts() };
        let w = wing(&o).unwrap();
        assert_eq!((w.ribs.len(), w.spars.len()), (8, 1));
        assert!((w.gap - 497.0 / 7.0).abs() < 1e-9 && (long(&w.spars[0]) - 500.0).abs() < 1e-9);
        assert!((w.ribs[0].z - 1.5).abs() < 1e-9 && (w.ribs[7].z - 498.5).abs() < 1e-9);
        for r in &w.ribs {
            // Tiefe 200 … 140, hinten 10 mm kürzer
            let c = 200.0 - 60.0 * r.no as f64 / 7.0;
            let b = bounds(&r.area);
            assert!((r.chord - c).abs() < 1e-9 && (b.x1 - (c - 10.0)).abs() < 1e-6 && r.area.len() == 1);
            let x = 0.3 * c;
            let rib = span_at(&r.area, x).unwrap();
            let bare = span_at(&vec![vec![closed(o.foil.iter().map(|q| [q[0] * c, q[1] * c]).collect())]], x).unwrap();
            let board = span_at(&w.spars[0].area, r.z).unwrap();
            // Rippe unten + Brett oben = ganze Höhe, dazwischen das Spiel (Toleranz: das Profil ist im Schlitz gewölbt)
            assert!((rib[0] - bare[0]).abs() < 0.05 && (board[1] - bare[1]).abs() < 0.05, "{}: {rib:?} {board:?} {bare:?}", r.no);
            assert!((board[0] - rib[1] - 0.1).abs() < 0.02, "{}: {} {}", r.no, rib[1], board[0]);
            // Schlitz 3,1 mm breit
            assert!(!in_region(&r.area, x - 1.5, bare[1] - 1.0) && in_region(&r.area, x - 1.6, bare[1] - 1.0));
        }
    }

    /// zweiter Holm bei einem zugespitzten Flügel: 0,4 · 60 mm auf 497 mm schräg, Schlitze breiter, Brett länger
    #[test]
    fn a_leaning_second_spar() {
        let o = WingOptions { at: vec![0.3, 0.7], holes: "none".into(), numbers: false, ..opts() };
        let w = wing(&o).unwrap();
        let tan: f64 = 24.0 / 497.0;
        let f = 1f64.hypot(tan);
        assert!((long(&w.spars[1]) - 500.0 * f).abs() < 1e-6);
        assert!((o.slot(1, 3.0) - (3.0 * f + 3.0 * tan + 0.1)).abs() < 1e-9 && (o.slot(0, 3.0) - 3.1).abs() < 1e-12);
        // von oben gesehen liegt die Mitte des Bretts in jeder Rippe auf 70 % ihrer Tiefe
        let s = &w.spars[1];
        for r in &w.ribs {
            let k = r.z / s.dir[0];
            assert!((s.from[1] + k * s.dir[1] - (r.nose + 0.7 * r.chord)).abs() < 1e-6, "{}", r.no);
        }
        // ohne Zuspitzung steht alles gerade
        assert_eq!(WingOptions { tip: 200.0, ..o }.lean(1), (1.0, 0.0, -0.0));
    }

    /// viele Größen: die Flächen-Rechnung bricht nirgends ab, und keine hohe Rippe bleibt ohne Felder
    #[test]
    fn every_size_works() {
        for foil in [naca(2.0, 40.0, 12.0, 60), naca(0.0, 0.0, 12.0, 60), naca(4.0, 40.0, 15.0, 60)] {
            for spar in SPARS {
                for root in [120.0, 160.0, 200.0, 237.0, 300.0] {
                    for (at, tool) in [(vec![0.3, 0.65], 0.0), (vec![0.3, 0.7], 3.0)] {
                        let tubes = if spar == "tube" { at.len() } else { 0 };
                        let o = WingOptions { foil: foil.clone(), root, tip: root * 0.7, spar: spar.into(), at, holes: "frame".into(), tube: 5.0, tool, ..opts() };
                        let w = wing(&o).unwrap_or_else(|e| panic!("{spar} {root} {tool}: {e}"));
                        // bleibt am Holm zu wenig Holz, warnt das Fenster
                        let good = |r: &Rib| r.left < MIN_LEFT || r.area.len() == 1 && (r.height < 14.0 || r.area[0].len() > 1 + tubes);
                        assert!(w.ribs.iter().all(good), "{spar} {root} {tool}");
                    }
                }
            }
        }
    }

    /// überall bleibt genug Holz: jede Rippe ein Stück, jeder Lochrand `web` vom nächsten Rand weg
    #[test]
    fn every_mix_stays_in_one_piece() {
        for foil in [naca(2.0, 40.0, 12.0, 60), naca(6.0, 40.0, 9.0, 60), naca(0.0, 0.0, 12.0, 60), naca(4.0, 40.0, 15.0, 60)] {
            for spar in SPARS {
                for holes in HOLES {
                    for (feet, skin, le) in [(false, 0.0, 0.0), (true, 1.0, 6.0)] {
                        let o = WingOptions { foil: foil.clone(), spar: spar.into(), holes: holes.into(), at: vec![0.3, 0.65], feet, skin, le, tube: 5.0, ..opts() };
                        let w = wing(&o).unwrap();
                        assert_eq!(w.ribs.len(), 8);
                        for r in &w.ribs {
                            let what = format!("{spar} {holes} {feet} rib {}", r.no);
                            assert_eq!(r.area.len(), 1, "{what}");
                            assert_eq!(r.score.len(), if feet { 2 } else { 0 }, "{what}");
                            assert!(r.label.is_some(), "{what}");
                            // Löcher untereinander und zum Rand
                            let tube = if spar == "tube" { 2 } else { 0 };
                            let rings = &r.area[0];
                            // in eine sehr flache Rippe passt mit diesem Rand kein Loch mehr
                            let flat = r.height < 2.0 * (o.web + MIN_R) + 2.0;
                            assert!(holes == "none" || flat || rings.len() > 1 + tube, "{what}: {}", rings.len());
                            for a in 1..rings.len() {
                                for b in 0..a {
                                    let other = vec![vec![rings[b].clone()]];
                                    let d = rings[a].iter().map(|q| edge_dist(&other, q[0], q[1])).fold(f64::MAX, f64::min);
                                    // die beiden Rohr-Löcher selbst dürfen dem Rand näher kommen (dafür gibt es `left`)
                                    let own = bounds(&other);
                                    if b == 0 && holes == "none" || own.x1 - own.x0 < 6.0 && tube > 0 {
                                        continue;
                                    }
                                    assert!(d > o.web - 0.05 || tube > 0 && d > 0.5, "{what}: {d}");
                                }
                            }
                        }
                        // Füße stehen alle auf einer Höhe
                        if feet {
                            let low: Vec<f64> = w.ribs.iter().map(|r| bounds(&r.area).y0).collect();
                            assert!(low.iter().all(|y| (y - low[0]).abs() < 1e-9), "{low:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn strips_sit_flush_and_thin_places_are_measured() {
        let o = WingOptions { spar: "strips".into(), holes: "none".into(), numbers: false, tip: 200.0, n: 2, ..opts() };
        let w = wing(&o).unwrap();
        let bare = vec![vec![closed(o.foil.iter().map(|q| [q[0] * 200.0, q[1] * 200.0]).collect())]];
        let (s, r) = (span_at(&bare, 60.0).unwrap(), span_at(&w.ribs[0].area, 60.0).unwrap());
        assert!((s[1] - r[1] - 3.0).abs() < 0.1 && (r[0] - s[0] - 3.0).abs() < 0.1, "{s:?} {r:?}");
        // 24 mm hoch, zweimal 3 mm weg; das Profil steigt hier um 2,5 %, über 2,55 mm also oben und unten je 0,064
        assert!((w.ribs[0].left - (s[1] - s[0] - 6.13)).abs() < 0.05 && w.ribs[0].left > 17.0);
        // in der Ansicht: zwei Leisten, oben und unten bündig, so lang wie der Flügel
        assert!(w.spars.is_empty() && w.rods.len() == 2);
        let (a, b) = (&w.rods[0], &w.rods[1]);
        assert!((a.from[2] + 1.5 - s[1]).abs() < 0.1 && (b.from[2] - 1.5 - s[0]).abs() < 0.1 && (a.from[1] - 60.0).abs() < 1e-9);
        assert!(a.from[0].abs() < 1e-9 && (a.to[0] - 500.0).abs() < 1e-9 && a.shape.len() == 4);
        // Rohr dicker als das Profil: der Rest ist negativ
        assert!(wing(&WingOptions { spar: "tube".into(), tube: 30.0, ..o.clone() }).unwrap().ribs[0].left < 0.0);
        // Beplankung dicker als die Rippe: keine Rippe statt eines Fehlers
        assert!(wing(&WingOptions { skin: 15.0, ..o.clone() }).unwrap().ribs.is_empty());
        // mit Beplankung wird die Rippe rundum kleiner
        let k = wing(&WingOptions { skin: 2.0, spar: "none".into(), te: 0.0, ..o.clone() }).unwrap();
        assert!((bounds(&k.ribs[0].area).x0 - 2.0).abs() < 0.05 && (k.ribs[0].height - (0.12 * 200.0 - 4.0)).abs() < 0.15, "{}", k.ribs[0].height);
        // leichter durch Löcher
        let full = size(&wing(&WingOptions { spar: "none".into(), ..o.clone() }).unwrap().ribs[0].area);
        for h in ["round", "frame"] {
            let less = size(&wing(&WingOptions { spar: "none".into(), holes: h.into(), ..o.clone() }).unwrap().ribs[0].area);
            assert!(less < full * 0.75 && less > full * 0.3, "{h}: {less} {full}");
        }
    }

    /// Dogbones nur in den Schlitzen, keine an den Füßen. Ein Kreis mit 1 mm Radius durch die Ecke nimmt zusätzlich
    /// 2 · (π/4 − 1/2) = 0,571 mm² weg. Rippe: 2 Ecken = 1,14; Brett: 8 Schlitze, die beiden äußeren sind am Ende offen = 14 Ecken = 7,99
    #[test]
    fn bones_for_the_router() {
        let o = WingOptions { spar: "board".into(), holes: "none".into(), numbers: false, feet: true, ..opts() };
        let (a, b) = (wing(&o).unwrap(), wing(&WingOptions { tool: 2.0, ..o.clone() }).unwrap());
        let d = size(&a.ribs[0].area) - size(&b.ribs[0].area);
        assert!((d - 1.14).abs() < 0.06, "{d}");
        let d = size(&a.spars[0].area) - size(&b.spars[0].area);
        assert!((d - 7.99).abs() < 0.25, "{d}");
        // die Kreise nehmen am Holm Holz weg: 1 mm Radius reicht 0,29 mm unter den Grund
        assert!((a.ribs[0].left - b.ribs[0].left - 0.293).abs() < 0.001);
    }
}
