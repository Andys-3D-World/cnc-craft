//! ZEICHNUNG PRÜFEN, bevor daraus G-Code wird – nur die Rechnung, gezeigt wird es im Fenster „Auftrag prüfen“ (checkwin.rs).
//! Gesucht werden Stellen, an denen ein Teil zwar gerechnet, aber nicht gut gefertigt werden kann:
//!
//! - `hole`  Loch kleiner, als es sauber wird (Laser halbe Dicke, Plasma 1,5 × Dicke, Fräse Durchmesser des Fräsers)
//! - `web`   Steg zwischen zwei Schnitten oder schmale Stelle in einem Teil
//! - `near`  zwei Teile so dicht, dass der Fräser das Nachbarteil anschneidet
//! - `cross` Umrisse, die sich selbst oder einander kreuzen
//! - `open`  Umriss mit einer kleinen Lücke: das Teil fällt nicht heraus
//! - `twice` dieselbe Linie zweimal
//! - `speck` Krümel
//! - `size`  Maße, die nach einer Umrechnung (72/96 Punkte je Zoll, Zoll) glatt wären
//!
//! Alles in mm. Es sind Hinweise zum Ansehen: Nichts wird geändert und nichts gesperrt.
use std::collections::HashMap;

pub type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Mill,
    Laser,
    Plasma,
}

/// Was aus der Linie wird
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Schnitt durch das Material, Seite noch offen (Laser, Plasma: innen und außen aus der Lage)
    Cut,
    /// Fräse außen bzw. innen
    Outer,
    Inner,
    /// Gravur, Linie, Tasche: nur Lücken, Doppelte und Krümel
    Mark,
}

#[derive(Clone, Debug)]
pub struct Ring {
    /// Nummer der Form
    pub shape: usize,
    pub pts: Vec<P>,
    pub closed: bool,
    pub role: Role,
    /// Durchmesser des Fräsers (0 = keiner)
    pub tool: f64,
    /// Dicke des Materials, wenn bekannt
    pub thick: Option<f64>,
    /// Bearbeitung (Ebene, Fräs-Art): dieselbe Linie mit zwei Bearbeitungen ist Absicht
    pub work: String,
}

/// Alles, was aus einer Datei kam: Name und Maße
#[derive(Clone, Debug)]
pub struct Import {
    pub shapes: Vec<usize>,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug)]
pub struct Input {
    pub mode: Mode,
    pub rings: Vec<Ring>,
    pub imports: Vec<Import>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Find {
    pub id: &'static str,
    pub shapes: Vec<usize>,
    pub at: P,
    /// gemessen und gewünscht (mm; bei `size`: Breite, Höhe)
    pub is: f64,
    pub want: f64,
    /// nur `size`: Faktor in Prozent
    pub scale: f64,
}

pub const IDS: [&str; 8] = ["size", "open", "cross", "hole", "web", "near", "twice", "speck"];
/// mehr Stücke werden nicht untersucht
const MAX_SEGS: usize = 400_000;
/// so weit dürfen Punkte auseinander liegen und gelten doch als derselbe
const SAME: f64 = 0.005;
/// Lücken bis dahin gelten als Versehen
const GAP: f64 = 1.0;
const SPECK: f64 = 0.3;

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn frame(p: &[P]) -> [f64; 4] {
    p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
fn area(p: &[P]) -> f64 {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}
fn length(p: &[P]) -> f64 {
    (0..p.len()).map(|i| dist(p[i], p[(i + 1) % p.len()])).sum()
}
fn inside(q: P, p: &[P]) -> bool {
    let mut c = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// nächster Punkt auf der Strecke
fn foot(p: P, a: P, b: P) -> P {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + d[0] * t, a[1] + d[1] * t]
}
fn cross(a: P, b: P, c: P, d: P) -> Option<P> {
    let s = |a: P, b: P, c: P| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let (e, f, g, h) = (s(a, b, c), s(a, b, d), s(c, d, a), s(c, d, b));
    // Berühren zählt nicht: mindestens SAME auf jeder Seite
    let (l, m) = (dist(a, b) * SAME, dist(c, d) * SAME);
    let over = |x: f64, y: f64, t: f64| (x > t && y < -t) || (x < -t && y > t);
    if over(e, f, l) && over(g, h, m) {
        let t = g / (g - h);
        return Some([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
    None
}
/// Abstand zweier Strecken und die beiden Punkte
fn apart(a: P, b: P, c: P, d: P) -> (f64, P, P) {
    if let Some(x) = cross(a, b, c, d) {
        return (0.0, x, x);
    }
    let l = [(a, foot(a, c, d)), (b, foot(b, c, d)), (foot(c, a, b), c), (foot(d, a, b), d)];
    let k = l.iter().map(|(p, q)| dist(*p, *q)).enumerate().min_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((0, 0.0));
    (k.1, l[k.0].0, l[k.0].1)
}

struct Seg {
    ring: usize,
    a: P,
    b: P,
    /// die ganze Strecke, zu der das Stück gehört
    whole: (P, P),
    /// Weg vom Anfang des Umrisses bis zur Mitte
    at: f64,
}

/// Umriss für die Suche: lange Strecken geteilt, dazu Fläche und Weg bis zu jeder Stelle
struct Form<'a> {
    r: &'a Ring,
    frame: [f64; 4],
    len: f64,
    /// liegt in so vielen anderen
    depth: usize,
}

fn hole(f: &Form) -> bool {
    match f.r.role {
        Role::Inner => true,
        Role::Outer | Role::Mark => false,
        Role::Cut => f.depth % 2 == 1,
    }
}

/// kleinstes Loch, das noch sauber wird
fn hole_limit(i: &Input, r: &Ring) -> Option<f64> {
    match i.mode {
        Mode::Mill => (r.tool > 0.0).then_some(r.tool),
        Mode::Laser => r.thick.map(|t| t / 2.0),
        Mode::Plasma => r.thick.map(|t| t * 1.5),
    }
}
/// schmalster Steg
fn web_limit(i: &Input, r: &Ring) -> f64 {
    match i.mode {
        Mode::Mill => r.tool.clamp(1.0, 6.0),
        Mode::Laser => 1.0,
        Mode::Plasma => r.thick.unwrap_or(0.0).max(2.0),
    }
}

/// Lage der Naht eines Halses: Fläche auf beiden Seiten der Verbindung zweier Stellen des Umrisses
fn halves(p: &[P], a: &Seg, b: &Seg, at: &[f64], sum: &[f64]) -> (f64, f64) {
    // Punkte zwischen den Stellen a und b (nach Weg)
    let (lo, hi) = if a.at < b.at { (a, b) } else { (b, a) };
    let (i, j) = (at.partition_point(|v| *v <= lo.at), at.partition_point(|v| *v <= hi.at));
    let mid = |s: &Seg| [(s.a[0] + s.b[0]) / 2.0, (s.a[1] + s.b[1]) / 2.0];
    let (q, r) = (mid(lo), mid(hi));
    let c = |a: P, b: P| a[0] * b[1] - b[0] * a[1];
    let all = sum[p.len()];
    if i >= j || j > p.len() {
        return (0.0, (all / 2.0).abs());
    }
    // q → p[i] … p[j−1] → r → q
    let one = (c(q, p[i]) + (sum[j - 1] - sum[i]) + c(p[j - 1], r) + c(r, q)) / 2.0;
    (one.abs(), (all / 2.0 - one).abs())
}

/// Fläche eines Umrisses bzw. Länge einer offenen Linie
fn measure(r: &Ring) -> f64 {
    if r.closed {
        area(&r.pts).abs()
    } else {
        length(&r.pts) - dist(r.pts[0], r.pts[r.pts.len() - 1])
    }
}
/// liegt der Punkt auf der Linie?
fn on(p: P, r: &Ring) -> bool {
    let n = r.pts.len();
    (0..if r.closed { n } else { n - 1 }).any(|k| dist(p, foot(p, r.pts[k], r.pts[(k + 1) % n])) <= SAME * 2.0)
}

/// Lücken: Enden offener Linien, die sich fast treffen
fn gaps(i: &Input, out: &mut Vec<Find>) {
    let ends: Vec<(usize, P)> = i.rings.iter().enumerate().filter(|r| !r.1.closed && r.1.pts.len() > 1).flat_map(|(k, r)| [(k, r.pts[0]), (k, r.pts[r.pts.len() - 1])]).collect();
    let cell = |p: P| ((p[0] / GAP).floor() as i64, (p[1] / GAP).floor() as i64);
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    ends.iter().enumerate().for_each(|(k, e)| at.entry(cell(e.1)).or_default().push(k));
    let mut done = vec![false; ends.len()];
    for (k, e) in ends.iter().enumerate() {
        let c = cell(e.1);
        let mut best: Option<(f64, usize)> = None;
        for o in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y))).filter_map(|c| at.get(&c)).flatten() {
            if *o != k {
                let d = dist(e.1, ends[*o].1);
                // die zwei Enden einer sehr kurzen Linie sind keine Lücke
                let short = ends[*o].0 == e.0 && length(&i.rings[e.0].pts) - d < 3.0 * GAP;
                if !short && best.is_none_or(|b| d < b.0) {
                    best = Some((d, *o));
                }
            }
        }
        if let Some((d, o)) = best.filter(|b| b.0 > SAME && b.0 <= GAP) {
            if !done[k] && !done[o] {
                (done[k], done[o]) = (true, true);
                let q = ends[o].1;
                out.push(Find { id: "open", shapes: pair(i.rings[e.0].shape, i.rings[ends[o].0].shape), at: [(e.1[0] + q[0]) / 2.0, (e.1[1] + q[1]) / 2.0], is: d, want: 0.0, scale: 0.0 });
            }
        }
    }
}

fn pair(a: usize, b: usize) -> Vec<usize> {
    if a == b {
        vec![a]
    } else {
        vec![a.min(b), a.max(b)]
    }
}

/// Maße, die mit einem üblichen Umrechnungsfehler glatte Millimeter ergeben
pub fn odd_scale(w: f64, h: f64) -> Option<f64> {
    let whole = |v: f64| (v - v.round()).abs() < 0.02;
    if w < 8.0 && h < 8.0 && w > 0.0 && h > 0.0 {
        // winzig: Zoll als Millimeter gelesen
        if w > 0.2 && h > 0.2 {
            return Some(25.4);
        }
        return None;
    }
    if w < 10.0 || h < 10.0 || (whole(w) && whole(h)) {
        return None;
    }
    [96.0 / 72.0, 72.0 / 96.0, 96.0 / 90.0, 90.0 / 96.0].into_iter().find(|f| whole(w * f) && whole(h * f))
}

/// `None` = zu viele Punkte
pub fn run(i: &Input) -> Option<Vec<Find>> {
    let mut out: Vec<Find> = Vec::new();
    for m in &i.imports {
        if let Some(f) = odd_scale(m.w, m.h) {
            out.push(Find { id: "size", shapes: m.shapes.clone(), at: [0.0; 2], is: m.w, want: m.h, scale: f * 100.0 });
        }
    }
    gaps(i, &mut out);
    for r in &i.rings {
        let b = frame(&r.pts);
        if r.pts.len() > 1 && b[2] - b[0] < SPECK && b[3] - b[1] < SPECK {
            out.push(Find { id: "speck", shapes: vec![r.shape], at: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], is: (b[2] - b[0]).max(b[3] - b[1]), want: SPECK, scale: 0.0 });
        }
    }
    // dieselbe Linie zweimal
    let mut order: Vec<(usize, [f64; 4], f64)> = i.rings.iter().enumerate().filter(|r| r.1.pts.len() > 1).map(|(k, r)| (k, frame(&r.pts), measure(r))).collect();
    order.retain(|o| o.1[2] - o.1[0] >= SPECK || o.1[3] - o.1[1] >= SPECK);
    order.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let mut twin = vec![false; i.rings.len()];
    for a in 0..order.len() {
        let (ka, fa, ma) = order[a];
        for &(kb, fb, mb) in order[..a].iter().rev().take_while(|o| fa[0] - o.1[0] <= SAME * 2.0) {
            let (x, y) = (&i.rings[ka], &i.rings[kb]);
            let near = (0..4).all(|k| (fa[k] - fb[k]).abs() <= SAME * 2.0) && (ma - mb).abs() <= SAME * 4.0 * (1.0 + fa[2] - fa[0] + fa[3] - fa[1]);
            // ein Kreuz aus zwei Linien hat denselben Rahmen: ein Punkt der einen muss auf der anderen liegen
            if !twin[kb] && near && x.closed == y.closed && x.work == y.work && x.pts.iter().take(3).all(|p| on(*p, y)) {
                twin[ka] = true;
                out.push(Find { id: "twice", shapes: pair(x.shape, y.shape), at: [(fa[0] + fa[2]) / 2.0, (fa[1] + fa[3]) / 2.0], is: 0.0, want: 0.0, scale: 0.0 });
                break;
            }
        }
    }
    // Umrisse, die schneiden, ohne Krümel und ohne doppelte
    let mut forms: Vec<Form> = Vec::new();
    for (_, r) in i.rings.iter().enumerate().filter(|(k, r)| !twin[*k] && r.closed && r.pts.len() > 2 && r.role != Role::Mark) {
        let f = frame(&r.pts);
        if f[2] - f[0] >= SPECK || f[3] - f[1] >= SPECK {
            forms.push(Form { r, frame: f, len: length(&r.pts), depth: 0 });
        }
    }
    forms.sort_by(|a, b| a.frame[0].total_cmp(&b.frame[0]));
    for a in 0..forms.len() {
        let f = forms[a].frame;
        let q = forms[a].r.pts[0];
        forms[a].depth = forms
            .iter()
            .enumerate()
            .take_while(|(_, o)| o.frame[0] <= f[0])
            .filter(|(b, o)| *b != a && o.frame[1] <= f[1] && o.frame[2] >= f[2] && o.frame[3] >= f[3] && (o.frame != f) && inside(q, &o.r.pts))
            .count();
    }
    for f in forms.iter().filter(|f| hole(f)) {
        let size = (f.frame[2] - f.frame[0]).min(f.frame[3] - f.frame[1]).min(4.0 * area(&f.r.pts).abs() / f.len.max(1e-9));
        if let Some(l) = hole_limit(i, f.r).filter(|l| size < l - 0.01) {
            out.push(Find { id: "hole", shapes: vec![f.r.shape], at: [(f.frame[0] + f.frame[2]) / 2.0, (f.frame[1] + f.frame[3]) / 2.0], is: size, want: l, scale: 0.0 });
        }
    }
    // Stücke in ein Raster legen
    let reach = forms.iter().map(|f| web_limit(i, f.r).max(f.r.tool)).fold(1.0, f64::max);
    let piece = reach;
    let mut segs: Vec<Seg> = Vec::new();
    for (k, f) in forms.iter().enumerate() {
        let p = &f.r.pts;
        let mut way = 0.0;
        for n in 0..p.len() {
            let (a, b) = (p[n], p[(n + 1) % p.len()]);
            let l = dist(a, b);
            let m = (l / piece).ceil().max(1.0);
            if segs.len() as f64 + m > MAX_SEGS as f64 {
                return None;
            }
            for t in 0..m as usize {
                let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let (s, e) = (t as f64 / m, (t + 1) as f64 / m);
                segs.push(Seg { ring: k, a: at(s), b: at(e), whole: (a, b), at: way + l * (s + e) / 2.0 });
            }
            way += l;
        }
    }
    let cell = |v: f64| (v / reach).floor() as i64;
    let mut grid: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
    for (k, s) in segs.iter().enumerate() {
        for x in cell(s.a[0].min(s.b[0]))..=cell(s.a[0].max(s.b[0])) {
            for y in cell(s.a[1].min(s.b[1]))..=cell(s.a[1].max(s.b[1])) {
                grid.entry((x, y)).or_default().push(k as u32);
            }
        }
    }
    // Weg und Fläche bis zu jedem Punkt, für die Hälften eines Halses
    let sums: Vec<(Vec<f64>, Vec<f64>)> = forms
        .iter()
        .map(|f| {
            let p = &f.r.pts;
            let (mut at, mut sum) = (vec![0.0; p.len()], vec![0.0; p.len() + 1]);
            for n in 0..p.len() {
                let b = p[(n + 1) % p.len()];
                if n + 1 < p.len() {
                    at[n + 1] = at[n] + dist(p[n], b);
                }
                sum[n + 1] = sum[n] + p[n][0] * b[1] - b[0] * p[n][1];
            }
            (at, sum)
        })
        .collect();
    let mut close: HashMap<(usize, usize), (f64, P)> = HashMap::new();
    let mut crossed: HashMap<(usize, usize), P> = HashMap::new();
    for (k, s) in segs.iter().enumerate() {
        let (x0, x1) = (cell(s.a[0].min(s.b[0])) - 1, cell(s.a[0].max(s.b[0])) + 1);
        let (y0, y1) = (cell(s.a[1].min(s.b[1])) - 1, cell(s.a[1].max(s.b[1])) + 1);
        for o in (x0..=x1).flat_map(|x| (y0..=y1).map(move |y| (x, y))).filter_map(|c| grid.get(&c)).flatten().map(|o| *o as usize).filter(|o| *o > k) {
            let q = &segs[o];
            let key = (s.ring.min(q.ring), s.ring.max(q.ring));
            let (d, a, b) = apart(s.a, s.b, q.a, q.b);
            if d >= reach {
                continue;
            }
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if d <= SAME {
                // an den ganzen Strecken: Die Kreuzung kann genau auf der Grenze zweier Stücke liegen
                if let Some(x) = cross(s.whole.0, s.whole.1, q.whole.0, q.whole.1) {
                    crossed.entry(key).or_insert(x);
                }
                if d == 0.0 {
                    continue;
                }
            }
            if close.get(&key).is_some_and(|c| c.0 <= d) {
                continue;
            }
            if key.0 == key.1 {
                let f = &forms[key.0];
                let way = (s.at - q.at).abs();
                let lim = web_limit(i, f.r);
                // Nachbarn am selben Bogen, und nur dort, wo wirklich Material dazwischen ist
                if way.min(f.len - way) < 3.0 * lim || d >= lim || inside(mid, &f.r.pts) == hole(f) {
                    continue;
                }
                // eine Spitze darf dünn sein: Auf beiden Seiten muss noch ein Stück Teil hängen
                let (one, two) = halves(&f.r.pts, s, q, &sums[key.0].0, &sums[key.0].1);
                if !hole(f) && one.min(two) < 9.0 * lim * lim {
                    continue;
                }
            }
            close.insert(key, (d, mid));
        }
    }
    for (key, at) in &crossed {
        out.push(Find { id: "cross", shapes: pair(forms[key.0].r.shape, forms[key.1].r.shape), at: *at, is: 0.0, want: 0.0, scale: 0.0 });
    }
    for (key, (d, at)) in &close {
        let (a, b) = (&forms[key.0], &forms[key.1]);
        if crossed.contains_key(key) || *d <= SAME {
            continue;
        }
        let find = |id, want| Find { id, shapes: pair(a.r.shape, b.r.shape), at: *at, is: *d, want, scale: 0.0 };
        let lim = web_limit(i, a.r).max(web_limit(i, b.r));
        let (ha, hb) = (hole(a), hole(b));
        if key.0 == key.1 {
            out.push(find("web", lim));
        } else if ha || hb {
            // Loch und Außenkante oder zwei Löcher: dazwischen bleibt ein Steg. Ein Teil in einem Loch ist kein Steg
            let part_in_hole = ha != hb && {
                let (h, o) = if ha { (a, b) } else { (b, a) };
                inside(o.r.pts[0], &h.r.pts)
            };
            if part_in_hole {
                if i.mode == Mode::Mill && *d < a.r.tool.max(b.r.tool) - 0.01 {
                    out.push(find("near", a.r.tool.max(b.r.tool)));
                }
            } else if *d < lim - 0.01 {
                out.push(find("web", lim));
            }
        } else if i.mode == Mode::Mill && *d < a.r.tool.max(b.r.tool) - 0.01 {
            out.push(find("near", a.r.tool.max(b.r.tool)));
        }
    }
    let rank = |f: &Find| IDS.iter().position(|i| *i == f.id).unwrap_or(9);
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.is.total_cmp(&b.is)).then(a.shapes.cmp(&b.shapes)).then(a.at[0].total_cmp(&b.at[0])));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(shape: usize, x: f64, y: f64, w: f64, h: f64, role: Role) -> Ring {
        Ring { shape, pts: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]], closed: true, role, tool: 3.0, thick: None, work: String::new() }
    }
    fn round(shape: usize, x: f64, y: f64, d: f64) -> Ring {
        let pts = (0..64).map(|k| (k as f64 / 64.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [x + c * d / 2.0, y + s * d / 2.0]).collect();
        Ring { shape, pts, closed: true, role: Role::Cut, tool: 0.0, thick: None, work: String::new() }
    }
    fn input(mode: Mode, rings: Vec<Ring>) -> Input {
        Input { mode, rings: rings.into_iter().map(|r| Ring { thick: Some(4.0), ..r }).collect(), imports: vec![] }
    }
    fn found(i: &Input) -> Vec<(&'static str, Vec<usize>, f64)> {
        run(i).unwrap().into_iter().map(|f| (f.id, f.shapes, (f.is * 100.0).round() / 100.0)).collect()
    }

    #[test]
    fn a_good_part_has_no_findings() {
        // Platte 100 × 60 mit 5-mm-Löchern 8 mm vom Rand und ein zweites Teil 5 mm daneben
        let l = vec![rect(0, 0.0, 0.0, 100.0, 60.0, Role::Cut), round(1, 8.0, 8.0, 5.0), round(2, 92.0, 8.0, 5.0), rect(3, 105.0, 0.0, 40.0, 60.0, Role::Cut)];
        assert_eq!(found(&input(Mode::Laser, l)), []);
        let mut hole = rect(1, 10.0, 10.0, 20.0, 20.0, Role::Inner);
        hole.tool = 6.0;
        assert_eq!(found(&input(Mode::Mill, vec![rect(0, 0.0, 0.0, 100.0, 60.0, Role::Outer), hole])), []);
    }

    #[test]
    fn small_holes_by_machine() {
        // Dicke 4: Laser ab 2 mm, Plasma ab 6 mm, Fräser 3 mm
        let l = |d: f64| vec![rect(0, 0.0, 0.0, 100.0, 60.0, Role::Cut), round(1, 50.0, 30.0, d)];
        assert_eq!(found(&input(Mode::Laser, l(1.8))).len(), 1);
        assert_eq!(found(&input(Mode::Laser, l(2.1))), []);
        assert_eq!(found(&input(Mode::Plasma, l(5.0)))[0].0, "hole");
        assert_eq!(found(&input(Mode::Plasma, l(6.1))), []);
        let m = |w: f64| vec![rect(0, 0.0, 0.0, 100.0, 60.0, Role::Outer), rect(1, 40.0, 20.0, w, w, Role::Inner)];
        assert_eq!(found(&input(Mode::Mill, m(2.5))), [("hole", vec![1], 2.5)]);
        assert_eq!(found(&input(Mode::Mill, m(3.0))), []);
        // ohne Dicke gibt es beim Laser keine Grenze
        assert_eq!(found(&Input { mode: Mode::Laser, rings: l(0.8), imports: vec![] }), []);
    }

    #[test]
    fn thin_webs_between_cuts_and_in_a_part() {
        // Loch 0,6 mm von der Kante; zwei Löcher 0,5 mm auseinander
        let l = vec![rect(0, 0.0, 0.0, 100.0, 60.0, Role::Cut), rect(1, 0.6, 20.0, 10.0, 10.0, Role::Cut), rect(2, 11.1, 20.0, 10.0, 10.0, Role::Cut)];
        assert_eq!(found(&input(Mode::Laser, l)), [("web", vec![1, 2], 0.5), ("web", vec![0, 1], 0.6)]);
        // Hantel: zwei Quadrate 20 × 20, dazwischen ein Hals von 0,8 mm
        let neck = |t: f64| Ring { shape: 7, closed: true, role: Role::Cut, tool: 0.0, thick: None, work: String::new(), pts: vec![[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [30.0, 10.0], [30.0, 0.0], [50.0, 0.0], [50.0, 20.0], [30.0, 20.0], [30.0, 10.0 + t], [20.0, 10.0 + t], [20.0, 20.0], [0.0, 20.0]] };
        assert_eq!(found(&input(Mode::Laser, vec![neck(0.8)])), [("web", vec![7], 0.8)]);
        assert_eq!(found(&input(Mode::Laser, vec![neck(1.2)])), []);
        // eine scharfe Spitze ist kein Steg
        let tip = Ring { shape: 0, closed: true, role: Role::Cut, tool: 0.0, thick: None, work: String::new(), pts: vec![[0.0, 0.0], [60.0, 5.0], [0.0, 10.0]] };
        assert_eq!(found(&input(Mode::Laser, vec![tip])), []);
        // ein Schlitz im Teil (Luft zwischen den Kanten) auch nicht
        let slit = Ring { shape: 0, closed: true, role: Role::Cut, tool: 0.0, thick: None, work: String::new(), pts: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [20.3, 40.0], [20.3, 10.0], [19.7, 10.0], [19.7, 40.0], [0.0, 40.0]] };
        assert_eq!(found(&input(Mode::Laser, vec![slit])), []);
    }

    #[test]
    fn parts_too_close_for_the_cutter() {
        let l = |gap: f64| vec![rect(0, 0.0, 0.0, 40.0, 40.0, Role::Outer), rect(1, 40.0 + gap, 0.0, 40.0, 40.0, Role::Outer)];
        assert_eq!(found(&input(Mode::Mill, l(2.0))), [("near", vec![0, 1], 2.0)]);
        assert_eq!(found(&input(Mode::Mill, l(3.0))), []);
        let laser = l(2.0).into_iter().map(|r| Ring { role: Role::Cut, tool: 0.0, ..r }).collect();
        assert_eq!(found(&input(Mode::Laser, laser)), []);
        // Teil im Ausschnitt eines anderen
        let nest = |gap: f64| vec![rect(0, 0.0, 0.0, 80.0, 80.0, Role::Outer), rect(1, 10.0, 10.0, 60.0, 60.0, Role::Inner), rect(2, 10.0 + gap, 20.0, 30.0, 30.0, Role::Outer)];
        assert_eq!(found(&input(Mode::Mill, nest(1.0))), [("near", vec![1, 2], 1.0)]);
        assert_eq!(found(&input(Mode::Mill, nest(4.0))), []);
    }

    #[test]
    fn crossings_doubles_gaps_and_specks() {
        let l = vec![rect(0, 0.0, 0.0, 40.0, 40.0, Role::Cut), rect(1, 30.0, 10.0, 40.0, 10.0, Role::Cut)];
        assert_eq!(found(&input(Mode::Laser, l)), [("cross", vec![0, 1], 0.0)]);
        // Kreuzung genau dort, wo die lange Strecke geteilt wird (jeden Millimeter)
        let l = [(0, 160.0, 40.0, 50.0, 50.0), (1, 190.0, 60.0, 60.0, 20.0)].map(|(k, x, y, w, h)| Ring { tool: 0.0, ..rect(k, x, y, w, h, Role::Cut) });
        assert_eq!(found(&input(Mode::Laser, l.to_vec())), [("cross", vec![0, 1], 0.0)]);
        // zwei Teile Kante an Kante kreuzen sich nicht
        let l = [(0, 0.0, 0.0, 50.0, 50.0), (1, 50.0, 0.0, 60.0, 50.0)].map(|(k, x, y, w, h)| Ring { tool: 0.0, ..rect(k, x, y, w, h, Role::Cut) });
        assert_eq!(found(&input(Mode::Laser, l.to_vec())), []);
        let eight = Ring { shape: 4, closed: true, role: Role::Cut, tool: 0.0, thick: None, work: String::new(), pts: vec![[0.0, 0.0], [30.0, 30.0], [30.0, 0.0], [0.0, 30.0]] };
        assert_eq!(found(&input(Mode::Laser, vec![eight])), [("cross", vec![4], 0.0)]);
        let l = vec![rect(0, 0.0, 0.0, 40.0, 40.0, Role::Cut), rect(1, 0.0, 0.0, 40.0, 40.0, Role::Cut)];
        assert_eq!(found(&input(Mode::Laser, l.clone())), [("twice", vec![0, 1], 0.0)]);
        // Gravieren und Ausschneiden auf derselben Linie ist Absicht
        let mut two = l;
        (two[1].work, two[1].role) = ("L2".into(), Role::Mark);
        assert_eq!(found(&input(Mode::Laser, two)), []);
        // Umriss mit 0,4 mm Lücke; zwei Linien, die sich genau treffen, sind in Ordnung
        let open = |shape, pts| Ring { shape, pts, closed: false, role: Role::Cut, tool: 0.0, thick: None, work: String::new() };
        let l = vec![open(0, vec![[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 0.4]]), open(1, vec![[50.0, 0.0], [60.0, 0.0]]), open(2, vec![[60.0, 0.0], [60.0, 9.0]])];
        assert_eq!(found(&input(Mode::Laser, l)), [("open", vec![0], 0.4)]);
        // Linie rückwärts noch einmal; ein Kreuz hat denselben Rahmen, ist aber nicht doppelt
        let l = vec![open(0, vec![[0.0, 0.0], [30.0, 20.0]]), open(1, vec![[30.0, 20.0], [0.0, 0.0]]), open(2, vec![[0.0, 20.0], [30.0, 0.0]])];
        assert_eq!(found(&input(Mode::Laser, l)), [("twice", vec![0, 1], 0.0)]);
        assert_eq!(found(&input(Mode::Laser, vec![open(3, vec![[5.0, 5.0], [5.1, 5.1]])])), [("speck", vec![3], 0.1)]);
    }

    #[test]
    fn wrong_scale_after_import() {
        // 100 × 50 mm, mit 72 statt 96 Punkten gelesen: 133,33 × 66,67
        assert_eq!(odd_scale(100.0 * 96.0 / 72.0, 50.0 * 96.0 / 72.0), Some(0.75));
        assert_eq!(odd_scale(75.0 * 0.75, 45.0 * 0.75), Some(96.0 / 72.0));
        // Zoll als Millimeter
        assert_eq!(odd_scale(4.0, 2.5), Some(25.4));
        for (w, h) in [(100.0, 50.0), (123.4, 56.7), (99.99, 50.01), (400.0, 7.5)] {
            assert_eq!(odd_scale(w, h), None, "{w} × {h}");
        }
        let mut i = input(Mode::Laser, vec![]);
        i.imports = vec![Import { shapes: vec![3, 4], w: 133.33, h: 66.67 }];
        assert_eq!(found(&i), [("size", vec![3, 4], 133.33)]);
    }
}
