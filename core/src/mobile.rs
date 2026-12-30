//! MOBILE: Figuren an Schnüren. „cloud" = ein stehendes Schild (Wolke, Mond, Regenbogen), darunter die Figuren; „ring" = ein
//! liegender Ring an drei Schnüren; „cross" = zwei Stäbe über Kreuz; „beams" = Waagebalken untereinander: Jeder Balken hängt
//! genau an seinem Schwerpunkt, den die Rechnung aus den Flächen der Teile findet.
//! Welt: x nach rechts, y nach hinten, z nach oben; das unterste Teil hängt bei z = 0.
use crate::flatkit::{area_of, circle, cut, material, ribbon, slot, soften, span, tidy_by, union, XY};
use crate::kit::{plate, Piece, Place, V3};
use crate::motifs::{gap, put};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 4] = ["cloud", "ring", "cross", "beams"];
/// eigene Schilder und alle übrigen Figuren aus contours.rs
const OWN: [&str; 4] = ["cloud", "moon", "rainbow", "plain"];
pub const SHAPES: [&str; crate::contours::ALL.len() + 3] = crate::contours::join(&OWN, &["cloud"]);

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub shape: String,
    /// Breite des Schilds, Ø des Rings oder Länge der Stäbe (bei den Waagebalken: des untersten)
    pub w: f64,
    /// Breite des Rings und der Stäbe
    pub bar: f64,
    pub n: usize,
    pub size: f64,
    /// größere Figur in der Mitte (Ring und Kreuz)
    pub middle: bool,
    /// kürzeste Schnur und wie viel länger die nächste ist
    pub drop: f64,
    pub step: f64,
    /// Ø der Löcher für die Schnur
    pub hole: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Mobile {
    pub pieces: Vec<Piece>,
    pub strings: Vec<[V3; 2]>,
    /// Feld für den Text auf dem Schild (Teil 0)
    pub text: Option<[f64; 4]>,
    /// ganze Breite und Höhe
    pub size: XY,
    /// so weit liegt der Schwerpunkt neben der Mitte (Ring und Kreuz)
    pub off: f64,
    /// Figuren stoßen aneinander
    pub tight: bool,
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Schwerpunkt einer Fläche
pub fn centre(m: &Multi) -> XY {
    let (mut a, mut c) = (0.0, [0.0; 2]);
    for p in m {
        for (i, r) in p.iter().enumerate() {
            let s = if (crate::polyoffset::polygon_area(r) > 0.0) == (i == 0) { 1.0 } else { -1.0 };
            for k in 0..r.len() {
                let (u, v) = (r[k], r[(k + 1) % r.len()]);
                let q = s * (u[0] * v[1] - v[0] * u[1]);
                a += q / 2.0;
                c = [c[0] + (u[0] + v[0]) * q / 6.0, c[1] + (u[1] + v[1]) * q / 6.0];
            }
        }
    }
    c.map(|v| v / a.max(1e-9))
}
/// Stelle für ein Loch auf der Linie x: von oben (oder unten) so weit hinein, dass ringsum `need` Holz bleibt
fn spot(ring: &[XY], x: f64, top: bool, need: f64) -> Option<XY> {
    let b = crate::motifs::bounds(ring);
    let n = ((b[3] - b[1]) / 0.1) as usize;
    (0..=n).map(|i| [x, if top { b[3] - 0.1 * i as f64 } else { b[1] + 0.1 * i as f64 }]).find(|q| gap(ring, *q) >= need)
}
/// Ring mit Loch für die Schnur: Umriss, Stelle des Lochs. Das Loch sitzt über dem Schwerpunkt; ist dort zu wenig Holz (Mond),
/// kommt es daneben und die Figur wird so gedreht, wie sie dann hängt
fn holed(ring: Vec<XY>, hole: f64, web: f64) -> Result<(Multi, XY), String> {
    let c = centre(&area_of(ring.clone()));
    let b = crate::motifs::bounds(&ring);
    let step = (b[2] - b[0]) / 80.0;
    let found = (0..60).map(|i| c[0] + step * ((i + 1) / 2) as f64 * if i % 2 == 0 { 1.0 } else { -1.0 }).find_map(|x| spot(&ring, x, true, hole / 2.0 + web).filter(|q| q[1] > c[1]));
    let Some(q) = found else { return small() };
    // Winkel vom Loch zum Schwerpunkt: soll genau nach unten zeigen
    let a = if (q[0] - c[0]).abs() < 1e-9 { 0.0 } else { (q[0] - c[0]).atan2(q[1] - c[1]) };
    let ring = if a == 0.0 { ring } else { crate::flatkit::turned(ring.iter().map(|p| [p[0] - q[0], p[1] - q[1]]).collect(), a, q) };
    Ok((cut(area_of(ring), &[area_of(circle(q, hole / 2.0))])?, q))
}
/// Figur so groß wie `size`
fn figure(tile: &[XY], size: f64, hole: f64) -> Result<(Multi, XY), String> {
    let soft = |r: &[XY]| tidy_by(soften(r, 0.0, (0.012 * size).max(0.4)), 0.3);
    let mut ring = soft(&put(tile, [0.0; 2], size, 0.0));
    // kleine Figuren mit dünnen Stellen (Schmetterling): ringsum etwas dicker, bis sie halten
    let thin = crate::flatkit::thinnest(&area_of(ring.clone())).map_or(9.0, |q| q.0);
    if thin < 1.6 {
        if let Some(q) = crate::flatkit::shifted(&area_of(ring.clone()), (1.65 - thin) / 2.0)?.into_iter().next().and_then(|p| p.into_iter().next()) {
            ring = soft(&q);
            // wieder so groß wie vorher
            let (a, b) = (crate::motifs::bounds(&put(tile, [0.0; 2], size, 0.0)), crate::motifs::bounds(&ring));
            let k = (a[2] - a[0]) / (b[2] - b[0]);
            ring = ring.into_iter().map(|q| [q[0] * k, q[1] * k]).collect();
        }
    }
    holed(ring, hole, (0.035 * size).clamp(1.8, 3.0))
}
/// Welche Figur an welcher Stelle hängt; von der Mitte aus gezählt ist links und rechts gleich
fn mirror_index(i: usize, n: usize) -> usize {
    let far = (2 * i).abs_diff(n - 1) / 2;
    (n - 1) / 2 - far.min((n - 1) / 2)
}

struct Build<'a> {
    o: &'a Opts,
    figs: Vec<(Multi, XY)>,
    out: Mobile,
    /// Lagen je Figur
    at: Vec<Vec<Place>>,
    /// Umkreis der Figuren zum Prüfen: Ort des Lochs, Halbmesser, oben und unten
    seen: Vec<(V3, f64)>,
}
impl Build<'_> {
    /// eine Figur unter den Punkt `p` hängen, gedreht um `a`
    fn hang(&mut self, k: usize, p: V3, len: f64, a: f64) {
        let k = k % self.figs.len();
        let q = self.figs[k].1;
        let end = [p[0], p[1], p[2] - len];
        let u = [a.cos(), a.sin(), 0.0];
        // die Dicke geht nach −y: um die halbe Dicke zurück
        let n = crate::kit::cross(u, [0.0, 0.0, 1.0]);
        let o = [0, 1, 2].map(|i| end[i] - u[i] * q[0] - n[i] * self.o.t / 2.0 - if i == 2 { q[1] } else { 0.0 });
        self.at[k].push(Place { o, u, v: [0.0, 0.0, 1.0] });
        self.out.strings.push([p, end]);
        self.seen.push((end, self.o.size / 2.0));
    }
    fn finish(mut self) -> Result<Mobile, String> {
        for (i, a) in self.at.iter().enumerate().filter(|a| !a.1.is_empty()) {
            self.out.pieces.push(Piece::new("mblFigure", self.figs[i].0.clone(), a.clone()));
        }
        if self.out.pieces.iter().any(|p| p.area.len() != 1) {
            return small();
        }
        // Figuren drehen sich: Zwei auf gleicher Höhe brauchen den Abstand ihrer Größe
        let s = self.o.size;
        for (i, a) in self.seen.iter().enumerate() {
            for b in &self.seen[i + 1..] {
                let flat = (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]);
                let up = (a.0[2] - b.0[2]).abs();
                // die Schnur der tieferen Figur läuft neben der höheren vorbei
                self.out.tight |= if up < s { flat < s + 2.0 } else { flat < s / 2.0 + 2.0 };
            }
        }
        // alles so weit nach oben, dass das unterste Teil bei 0 hängt
        let mut b = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for p in &self.out.pieces {
            for a in &p.at {
                for q in p.area.iter().flatten().flatten() {
                    let v = [0, 2].map(|k| a.o[k] + a.u[k] * q[0] + a.v[k] * q[1]);
                    b = [b[0].min(v[0]), b[1].max(v[0]), b[2].min(v[1]), b[3].max(v[1])];
                }
            }
        }
        let top = self.out.strings.iter().flatten().fold(b[3], |m, p| m.max(p[2]));
        self.out.pieces.iter_mut().flat_map(|p| &mut p.at).for_each(|a| *a = a.plus([0.0, 0.0, -b[2]]));
        self.out.strings.iter_mut().flatten().for_each(|p| p[2] -= b[2]);
        self.out.size = [self.out.size[0].max(b[1] - b[0]), top - b[2]];
        Ok(self.out)
    }
}

pub fn mobile(o: &Opts, tiles: &[Vec<XY>]) -> Result<Mobile, String> {
    if tiles.is_empty() || o.n < 1 || !(o.t > 0.0) {
        return small();
    }
    let figs = tiles.iter().map(|q| figure(q, o.size, o.hole)).collect::<Result<Vec<_>, _>>()?;
    let mut b = Build { o, at: vec![vec![]; figs.len()], figs, out: Mobile::default(), seen: vec![] };
    match o.kind.as_str() {
        "ring" => ring(&mut b)?,
        "cross" => cross(&mut b)?,
        "beams" => beams(&mut b)?,
        _ => sign(&mut b)?,
    }
    b.finish()
}

/// Umriss des Schilds, etwa `w` breit, die Mitte unten bei (0, 0)
pub fn sign_shape(id: &str, w: f64) -> Vec<XY> {
    let ball = |x: f64, y: f64, r: f64| area_of(circle([x * w, y * w], r * w));
    let one = |m: Multi| m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    match id {
        "cloud" => {
            let base = area_of(crate::flatkit::round_rect(-0.5 * w, 0.0, 0.5 * w, 0.24 * w, 0.12 * w));
            let m = union(base, &[ball(-0.27, 0.22, 0.14), ball(-0.03, 0.29, 0.19), ball(0.24, 0.22, 0.15)]).unwrap_or_default();
            tidy_by(soften(&one(m), 0.0, 0.03 * w), 0.5)
        }
        // liegende Sichel, die Spitzen zeigen nach oben
        "moon" => {
            let (r, up) = (0.5 * w, 0.24 * w);
            let m = cut(area_of(circle([0.0, r], r)), &[area_of(circle([0.0, r + up], 0.92 * r))]).unwrap_or_default();
            tidy_by(soften(&one(m), 0.012 * w, 0.0), 0.5)
        }
        "rainbow" => {
            let r = 0.5 * w;
            let mut p: Vec<XY> = (0..=120).map(|i| PI * i as f64 / 120.0).map(|a| [r * a.cos(), 0.035 * w + 0.85 * r * a.sin()]).collect();
            p.extend([[-r, 0.0], [r, 0.0]]);
            tidy_by(soften(&p, 0.02 * w, 0.0), 0.5)
        }
        // eine Figur behält ihre Form; eine sehr hohe (Hase) wird etwas gestaucht, sonst wäre das Schild riesig
        _ if !OWN.contains(&id) => {
            let b = crate::motifs::bounds(&crate::contours::contour(id, 200.0).unwrap_or_else(|| circle([0.0; 2], 100.0)));
            crate::contours::stand(id, w, w * ((b[3] - b[1]) / (b[2] - b[0])).min(1.25)).unwrap_or_default()
        }
        _ => crate::flatkit::round_rect(-0.5 * w, 0.0, 0.5 * w, 0.3 * w, 0.06 * w),
    }
}
fn sign(b: &mut Build) -> Result<(), String> {
    let (o, need) = (b.o, b.o.hole / 2.0 + 2.5_f64.max(0.7 * b.o.t));
    let ring = sign_shape(&o.shape, o.w);
    let body = area_of(ring.clone());
    let s = span(&body);
    let mid = centre(&body)[0];
    // so weit nach außen geht es, wo unten noch Holz ist
    let own = OWN.contains(&o.shape.as_str());
    let wide = if own {
        if o.shape == "moon" { 0.4 * o.w } else { 0.42 * o.w }
    } else {
        // bei einer Figur so weit, wie links und rechts noch Platz für ein Loch ist
        (0..70).map(|i| (0.46 - 0.005 * i as f64) * o.w).find(|x| [-1.0, 1.0].iter().all(|k| spot(&ring, mid + k * x, false, need).is_some())).unwrap_or(0.1 * o.w)
    };
    let mut holes = vec![];
    let mut low: Vec<XY> = vec![];
    for i in 0..o.n {
        let x = mid + if o.n > 1 { wide * (2.0 * i as f64 / (o.n - 1) as f64 - 1.0) } else { 0.0 };
        let Some(q) = spot(&ring, x, false, need) else { return small() };
        low.push(q);
    }
    let hook_over = |y: f64| [mid, 0.0, if own { y + 0.45 * o.w } else { s[3] + 0.35 * o.w }];
    let pair = |f: f64| [-1.0, 1.0].map(|k| spot(&ring, mid + k * f * o.w, true, need));
    // die Schnur soll nicht quer über die Figur laufen: bei einer schmalen Spitze (Birne) rücken die Löcher zusammen
    let clear = |q: &Option<XY>| q.is_some_and(|q| {
        let (h, far) = (hook_over(0.0), 2.5 * need);
        let l = (h[0] - q[0]).hypot(h[2] - q[1]);
        (0..=60).map(|i| far + (l - far) * i as f64 / 60.0).all(|d| gap(&ring, [q[0] + (h[0] - q[0]) * d / l, q[1] + (h[2] - q[1]) * d / l]) < 0.0)
    });
    let f = if own { if o.shape == "moon" { 0.43 } else { 0.25 } } else { (0..21).map(|i| 0.26 - 0.01 * i as f64).find(|f| pair(*f).iter().all(clear)).unwrap_or(0.06) };
    let up = pair(f);
    let [Some(l), Some(r)] = up else { return small() };
    for q in low.iter().chain([&l, &r]) {
        holes.push(area_of(circle(*q, o.hole / 2.0)));
    }
    let mut piece = Piece::new("mblSign", plate(body, &holes)?, vec![Place::front([0.0, o.t / 2.0, 0.0])]);
    if o.shape == "rainbow" {
        // Bögen als Gravur
        for k in [0.4, 0.3, 0.2] {
            let arc: Vec<XY> = (0..=60).map(|i| PI * (0.06 + 0.88 * i as f64 / 60.0)).map(|a| [k * o.w * a.cos(), o.w * (0.035 + 0.85 * k * a.sin())]).collect();
            piece.marks.extend(ribbon(&arc, (0.008 * o.w).max(0.8)));
        }
        piece.marks = piece.marks.iter().filter(|p| p.iter().flatten().all(|q| low.iter().chain([&l, &r]).all(|h| (h[0] - q[0]).hypot(h[1] - q[1]) > o.hole / 2.0 + 1.0))).cloned().collect();
    }
    // Feld für einen Namen: in der Mitte über den Löchern
    let floor = low.iter().map(|q| q[1]).fold(0.0, f64::max) + need;
    b.out.text = match o.shape.as_str() {
        "cloud" => Some([mid - 0.36 * o.w, floor.max(0.09 * o.w), mid + 0.36 * o.w, 0.3 * o.w]),
        "plain" => Some([mid - 0.44 * o.w, floor, mid + 0.44 * o.w, s[3] - (l[1] - s[3]).abs() - need]),
        _ if !own => {
            // Fisch und Wal: das Feld gehört in den Bauch, nicht in die Mitte mit der Flosse
            let (b, c) = (crate::motifs::bounds(&ring), crate::motifs::widest(&ring).0[0]);
            let x = (b[0] + b[2]) / 2.0;
            crate::contours::field_at(&ring, if (c - x).abs() > 0.04 * o.w { c } else { x }, 2.8, need + o.hole / 2.0 + 1.5)
        }
        _ => None,
    }
    .filter(|f| f[3] - f[1] > 6.0);
    b.out.pieces.push(piece);
    // beide Schnüre treffen sich über dem Schild
    let hook = hook_over(l[1].max(r[1]));
    b.out.strings.push([[l[0], 0.0, l[1]], hook]);
    b.out.strings.push([[r[0], 0.0, r[1]], hook]);
    for (i, q) in low.iter().enumerate() {
        let k = mirror_index(i, o.n);
        // außen und innen abwechselnd kurz und lang, die Mitte am längsten
        b.hang(k, [q[0], 0.0, q[1]], o.drop + q[1] + o.step * k as f64, 0.0);
    }
    Ok(())
}
/// Winkel für drei Schnüre, möglichst weit weg von den `n` Löchern der Figuren
fn between(n: usize) -> f64 {
    let step = 2.0 * PI / n as f64;
    let away = |a: f64| (0..3).map(|k| (a + 2.0 * PI * k as f64 / 3.0).rem_euclid(step)).map(|r| r.min(step - r)).fold(f64::MAX, f64::min);
    (0..200).map(|i| step * i as f64 / 200.0).max_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(0.0)
}
fn big_middle(b: &mut Build, p: V3, len: f64) -> Result<(), String> {
    let o = b.o;
    // dieselbe Figur wie außen, nur größer
    let k = b.figs.len() - 1;
    let grow = 1.4;
    let mut ring: Vec<XY> = b.figs[k].0[0][0].iter().map(|q| [q[0] * grow, q[1] * grow]).collect();
    ring.pop();
    let (area, q) = holed(ring, o.hole, 3.0)?;
    let end = [p[0], p[1], p[2] - len];
    b.out.pieces.push(Piece::new("mblMiddle", area, vec![Place::front([end[0] - q[0], end[1] + o.t / 2.0, end[2] - q[1]])]));
    b.out.strings.push([p, end]);
    b.seen.push((end, grow * o.size / 2.0));
    Ok(())
}
fn ring(b: &mut Build) -> Result<(), String> {
    let o = b.o;
    let (r, web) = (o.w / 2.0, 2.0_f64.max(0.5 * o.t));
    let mid = r - o.bar / 2.0;
    let n = o.n;
    let turn = between(n);
    if o.bar < o.hole + 2.0 * web || r - o.bar < 25.0 || n < 3 {
        return small();
    }
    let p = |a: f64, r: f64| [r * a.cos(), r * a.sin()];
    let figs: Vec<XY> = (0..n).map(|i| p(2.0 * PI * i as f64 / n as f64, mid)).collect();
    let cords: Vec<XY> = (0..3).map(|k| p(turn + 2.0 * PI * k as f64 / 3.0, mid)).collect();
    if cords.iter().any(|c| figs.iter().any(|f| (c[0] - f[0]).hypot(c[1] - f[1]) < o.hole + web)) {
        return small();
    }
    let mut holes = vec![area_of(circle([0.0; 2], r - o.bar))];
    holes.extend(figs.iter().chain(&cords).map(|q| area_of(circle(*q, o.hole / 2.0))));
    b.out.pieces.push(Piece::new("mblRing", plate(area_of(circle([0.0; 2], r)), &holes)?, vec![Place::flat([0.0; 3])]));
    // Scheibe, in der sich die drei Schnüre treffen
    let up = 0.8 * o.w;
    let (hr, hc) = (o.hole * 1.5 + 2.0 * web + 4.0, o.hole + web + 3.0);
    let mut holes = vec![area_of(circle([0.0; 2], o.hole / 2.0))];
    holes.extend((0..3).map(|k| area_of(circle(p(turn + 2.0 * PI * k as f64 / 3.0, hc), o.hole / 2.0))));
    b.out.pieces.push(Piece::new("mblHub", plate(area_of(circle([0.0; 2], hr)), &holes)?, vec![Place::flat([0.0, 0.0, up])]));
    for (k, c) in cords.iter().enumerate() {
        let q = p(turn + 2.0 * PI * k as f64 / 3.0, hc);
        b.out.strings.push([[c[0], c[1], o.t], [q[0], q[1], up]]);
    }
    b.out.strings.push([[0.0, 0.0, up + o.t], [0.0, 0.0, up + 0.3 * o.w]]);
    let m = b.figs.len();
    // jede Figur gleichmäßig verteilt hängt gerade; sonst hängen gegenüber gleiche, wenn die Anzahl gerade ist
    let which = |i: usize| if (n % m == 0 && n / m > 1) || n % 2 == 1 { i % m } else { i % (n / 2) % m };
    let mut sum = [0.0; 2];
    let mut all = 0.0;
    for (i, q) in figs.iter().enumerate() {
        // abwechselnd kurz und lang
        let a = material(&b.figs[which(i)].0);
        sum = [sum[0] + a * q[0], sum[1] + a * q[1]];
        all += a;
        b.hang(which(i), [q[0], q[1], 0.0], o.drop + o.step * (i % 2) as f64, 2.0 * PI * i as f64 / n as f64 + PI / 2.0);
    }
    all += material(&b.out.pieces[0].area);
    b.out.off = sum[0].hypot(sum[1]) / all;
    if o.middle {
        big_middle(b, [0.0, 0.0, up], up + o.drop + 0.5 * o.step)?;
    }
    b.out.size[0] = o.w + o.size;
    Ok(())
}
fn cross(b: &mut Build) -> Result<(), String> {
    let (o, web) = (b.o, 2.0_f64.max(0.5 * b.o.t));
    let (l, h) = (o.w / 2.0, o.bar);
    let end = (o.hole / 2.0 + web).max(0.3 * h);
    let eye = o.hole / 2.0 + web.max(3.0);
    if h < 2.5 * o.t.max(3.0) || l < 40.0 || 2.0 * end > h + 1e-6 {
        return small();
    }
    // Stab auf der Kante: in der Mitte hoch, zu den Enden schmaler; Unterkante bei 0. Öse oben (`up`) oder unten
    let bar = |up: bool| -> Result<Multi, String> {
        let right = [([l - end, 0.0], 0.0), ([l - end, 2.0 * end], 0.0), ([0.35 * l, h], 0.4 * l), ([1.6 * eye, h], 0.0)];
        let mut q: Vec<(XY, f64)> = right.to_vec();
        q.extend(right.iter().rev().map(|(v, r)| ([-v[0], v[1]], *r)));
        let mut m = union(area_of(crate::flatkit::filleted(&q)), &[area_of(circle([l - end, end], end)), area_of(circle([end - l, end], end))])?;
        let c = [0.0, if up { h + 0.35 * eye } else { -0.35 * eye }];
        m = union(m, &[area_of(circle(c, eye))])?;
        let ring = tidy_by(soften(&m[0][0], 0.0, 3.0), 0.4);
        let s = (o.t + o.play) / 2.0;
        // die Öse oben bleibt ganz: ihr Schlitz kommt von unten
        let lap = if up { slot(-s, -5.0 - eye, s, h / 2.0, o.tool, [false, false, true, true]) } else { slot(-s, h / 2.0, s, h + eye + 5.0, o.tool, [true, true, false, false]) };
        plate(area_of(ring), &[area_of(lap), area_of(circle(c, o.hole / 2.0)), area_of(circle([l - end, end], o.hole / 2.0)), area_of(circle([end - l, end], o.hole / 2.0))])
    };
    let (a, c) = (bar(true)?, bar(false)?);
    b.out.pieces.push(Piece::new("mblBar", a, vec![Place::front([0.0, o.t / 2.0, 0.0])]));
    b.out.pieces.push(Piece::new("mblCross", c, vec![Place::side([-o.t / 2.0, 0.0, 0.0])]));
    b.out.strings.push([[0.0, 0.0, h + 0.35 * eye], [0.0, 0.0, h + 0.45 * o.w]]);
    let x = l - end;
    for (i, q) in [[x, 0.0], [-x, 0.0], [0.0, x], [0.0, -x]].into_iter().enumerate() {
        // gleiche Figuren gegenüber, dann hängt das Kreuz gerade
        b.hang(i / 2, [q[0], q[1], end], o.drop + end + o.step * (i / 2) as f64, if i < 2 { 0.3 } else { 1.2 });
    }
    if o.middle {
        big_middle(b, [0.0, 0.0, -0.35 * eye], o.drop + 0.5 * o.step)?;
    }
    b.out.size[0] = o.w + o.size;
    Ok(())
}
/// ein Waagebalken: Bogen von (0, 0) bis (l, 0), in der Mitte `up` hoch
fn beam(l: f64, up: f64, wide: f64) -> Result<(Multi, impl Fn(f64) -> f64), String> {
    let y = move |x: f64| 4.0 * up * x / l * (1.0 - x / l);
    let line: Vec<XY> = (0..=60).map(|i| l * i as f64 / 60.0).map(|x| [x, y(x)]).collect();
    let end = 0.58 * wide;
    let m = union(ribbon(&line, wide), &[area_of(circle([0.0; 2], end)), area_of(circle([l, 0.0], end))])?;
    let ring = m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    Ok((area_of(tidy_by(soften(&ring, 0.0, 2.0), 0.3)), y))
}
fn beams(b: &mut Build) -> Result<(), String> {
    let (o, web) = (b.o, 2.0_f64.max(0.5 * b.o.t));
    let n = o.n;
    let wide = o.bar.max(o.hole + 2.0 * web + 1.0);
    if n < 2 || o.w < o.size + 6.0 {
        return small();
    }
    // von unten nach oben: Fläche der Teile darunter und wie weit sie beim Drehen reichen
    struct Beam {
        l: f64,
        /// Aufhängung ab dem linken Ende
        x: f64,
        up: f64,
        area: Multi,
        /// am linken Ende hängt der nächste Balken
        heavy_left: bool,
    }
    let m = b.figs.len();
    let fig = |i: usize| material(&b.figs[i % m].0);
    let (mut list, mut below, mut reach): (Vec<Beam>, f64, f64) = (vec![], fig(0), o.size / 2.0);
    for i in 0..n - 1 {
        let l = if i == 0 { o.w } else { reach + o.size / 2.0 + 8.0 };
        let up = 0.13 * l;
        let (area, y) = beam(l, up, wide)?;
        let heavy_left = i % 2 == 0;
        // Löcher an den Enden, dann der Schwerpunkt: Balken, Figur und alles darunter
        let r = o.hole / 2.0;
        let area = cut(area, &[area_of(circle([0.0; 2], r)), area_of(circle([l, 0.0], r))])?;
        let (wa, wf) = (material(&area), fig(i + 1));
        let c = centre(&area)[0];
        let (left, right) = if heavy_left { (below, wf) } else { (wf, below) };
        let x = (wa * c + right * l) / (wa + left + right);
        if x < o.hole + 2.0 * web || l - x < o.hole + 2.0 * web {
            return small();
        }
        let area = plate(area, &[area_of(circle([x, y(x)], r))])?;
        let (near, far) = if heavy_left { (x, l - x) } else { (l - x, x) };
        reach = (near + reach).max(far + o.size / 2.0);
        below += wa + wf;
        list.push(Beam { l, x, up, area, heavy_left });
    }
    // von oben nach unten aufhängen, jeder Balken etwas gedreht
    let mut p: V3 = [0.0; 3];
    b.out.strings.push([[0.0; 3], [0.0, 0.0, 0.5 * o.w]]);
    for (i, q) in list.iter().enumerate().rev() {
        let a = (n - 2 - i) as f64 * 0.7;
        let u = [a.cos(), a.sin(), 0.0];
        let y = |x: f64| 4.0 * q.up * x / q.l * (1.0 - x / q.l);
        let nn = crate::kit::cross(u, [0.0, 0.0, 1.0]);
        // Ort eines Punkts auf dem Balken
        let at = |x: f64, z: f64| [0, 1, 2].map(|k| p[k] + u[k] * (x - q.x) + if k == 2 { z - y(q.x) } else { 0.0 });
        let start = at(0.0, 0.0);
        b.out.pieces.push(Piece::new("mblBeam", q.area.clone(), vec![Place { o: [0, 1, 2].map(|k| start[k] - nn[k] * o.t / 2.0), u, v: [0.0, 0.0, 1.0] }]));
        let (l, r) = (at(0.0, 0.0), at(q.l, 0.0));
        let (heavy, light) = if q.heavy_left { (l, r) } else { (r, l) };
        b.hang(i + 1, light, o.drop, a + 0.4);
        if i == 0 {
            b.hang(0, heavy, o.drop + o.step, a - 0.3);
        } else {
            // der nächste Balken: Sein höchster Punkt bleibt unter diesem
            let link = o.step.max(list[i - 1].up + wide + 8.0);
            let next = [heavy[0], heavy[1], heavy[2] - link];
            b.out.strings.push([heavy, next]);
            p = next;
        }
    }
    b.out.pieces.reverse();
    b.out.size[0] = 2.0 * reach;
    Ok(())
}

pub fn preset(kind: &str) -> Opts {
    let (w, bar, n, size, drop, step) = match kind {
        "ring" => (220.0, 16.0, 6, 55.0, 70.0, 60.0),
        "cross" => (240.0, 18.0, 4, 60.0, 60.0, 50.0),
        "beams" => (110.0, 10.0, 5, 55.0, 50.0, 45.0),
        _ => (260.0, 16.0, 5, 45.0, 50.0, 35.0),
    };
    Opts { kind: kind.into(), shape: "cloud".into(), w, bar, n, size, middle: kind == "ring" || kind == "cross", drop, step, hole: 2.0, t: 3.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{sheet, thinnest};
    use crate::kit::clash;

    fn tiles(theme: &str) -> Vec<Vec<XY>> {
        crate::boxpattern::theme(theme).unwrap().0.iter().filter_map(|s| crate::boxpattern::tile(s)).collect()
    }
    #[test]
    fn every_mobile_holds() {
        for (i, (theme, _, _)) in crate::boxpattern::THEMES.iter().enumerate() {
            for kind in KINDS {
                let d = preset(kind);
                let o = Opts { shape: SHAPES[i % SHAPES.len()].into(), t: 3.0 + (i % 3) as f64, tool: if i % 2 == 0 { 0.0 } else { 2.0 }, hole: 2.0 + 0.5 * (i % 3) as f64, ..d };
                let name = format!("{theme} {kind} {} {}", o.shape, o.t);
                let m = mobile(&o, &tiles(theme)).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&m.pieces, o.t, 0.03), None, "{name}");
                assert!(!m.tight, "{name}");
                assert!(m.off < 0.01, "{name}: {}", m.off);
                for p in &m.pieces {
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(p.area.len() == 1 && th.0 > 1.4, "{name} {}: {th:?}", p.name);
                    assert!(p.marks.iter().flatten().flatten().all(|q| crate::kit::inside(&p.area, q[0], q[1])), "{name}");
                }
            }
        }
    }
    /// every sign: holes in the wood, room for a name, strings that do not run across the figure, figures that do not touch
    #[test]
    fn every_sign_holds() {
        let t = tiles("night");
        let one = |i: usize, shape: &str| -> Result<(), String> {
            let o = Opts { shape: shape.into(), n: 3 + i % 3, t: 3.0 + (i % 2) as f64, hole: 2.0 + (i % 3) as f64, ..preset("cloud") };
            let m = mobile(&o, &t)?;
            let sign = &m.pieces.iter().find(|p| p.name == "mblSign").ok_or("sign")?.area;
            let th = thinnest(sign).map_or(99.0, |t| t.0);
            if sign.len() != 1 || sign[0].len() != 3 + o.n || th <= 1.9 || m.tight {
                return Err(format!("{} rings, {th:.2}, tight {}", sign[0].len(), m.tight));
            }
            let b = m.text;
            if b.is_some_and(|b| (0..=20).any(|k| [b[1], (b[1] + b[3]) / 2.0, b[3]].iter().any(|y| !crate::kit::inside(sign, b[0] + (b[2] - b[0]) * k as f64 / 20.0, *y)))) {
                return Err(format!("text {b:?}"));
            }
            if b.is_none() && !["moon", "rainbow"].contains(&shape) {
                return Err("no text".into());
            }
            Ok(())
        };
        let bad: Vec<String> = SHAPES.into_iter().enumerate().filter_map(|(i, s)| one(i, s).err().map(|e| format!("{s}: {e}"))).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// jeder Balken und alles darunter: Der Schwerpunkt liegt genau unter seiner Aufhängung
    #[test]
    fn every_beam_is_in_balance() {
        for n in 2..=7 {
            let o = Opts { n, ..preset("beams") };
            let m = mobile(&o, &tiles("sea")).unwrap();
            // Mitte der Dicke
            let at = |a: &Place, q: XY| a.at(q[0], q[1], o.t / 2.0);
            // Balken von unten nach oben; über jedem endet eine Schnur
            let all: Vec<(V3, f64)> = m.pieces.iter().flat_map(|p| { let (c, w) = (centre(&p.area), material(&p.area)); p.at.iter().map(move |a| (at(a, c), w)) }).collect();
            let beams = m.pieces.iter().filter(|p| p.name == "mblBeam").count();
            assert_eq!((beams, all.len()), (n - 1, 2 * n - 1));
            // ganz oben hängt alles an einer Schnur bei x = 0, y = 0
            let w: f64 = all.iter().map(|q| q.1).sum();
            for k in 0..2 {
                let c = all.iter().map(|q| q.0[k] * q.1).sum::<f64>() / w;
                assert!(c.abs() < 0.05, "{n}: {c}");
            }
            // auch der unterste Balken mit seinen zwei Figuren
            let low = &m.pieces[0].at[0];
            let l = span(&m.pieces[0].area);
            assert!((l[2] - l[0]) > 110.0 && low.u[2] == 0.0);
        }
    }
    #[test]
    fn sizes_by_hand() {
        // Halbkreis r = 30: Schwerpunkt bei 4r / 3π = 12,73; ein Loch verschiebt ihn nicht, wenn es dort sitzt
        let half: Vec<XY> = (0..=90).map(|i| PI * i as f64 / 90.0).map(|a| [30.0 * a.cos(), 30.0 * a.sin()]).collect();
        let c = centre(&area_of(half));
        assert!(c[0].abs() < 1e-6 && (c[1] - 12.73).abs() < 0.01, "{c:?}");
        // jede Figur hängt mit dem Schwerpunkt genau unter dem Loch, auch der Mond
        for id in ["moon", "star", "bat", "fish", "snowflake"] {
            let (a, q) = figure(&crate::boxpattern::tile(id).unwrap(), 45.0, 3.0).unwrap();
            let c = centre(&a);
            assert!((c[0] - q[0]).abs() < 0.03 * (q[1] - c[1]) && q[1] > c[1] + 3.0, "{id}: {c:?} {q:?}");
        }
        assert_eq!((0..5).map(|i| mirror_index(i, 5)).collect::<Vec<_>>(), [0, 1, 2, 1, 0]);
        assert_eq!((0..4).map(|i| mirror_index(i, 4)).collect::<Vec<_>>(), [0, 1, 1, 0]);
        // drei Schnüre zwischen sechs Löchern: genau in der Mitte dazwischen
        assert!((between(6) - PI / 6.0).abs() < 0.01 && (between(3) - PI / 3.0).abs() < 0.02);
        let t = tiles("love");
        assert!(mobile(&Opts { size: 200.0, ..preset("ring") }, &t).unwrap().tight);
        assert!(mobile(&Opts { n: 2, ..preset("ring") }, &t).is_err() && mobile(&preset("ring"), &[]).is_err());
        // drei verschiedene Figuren an vier Stellen: gegenüber hängen gleiche, also gerade
        for n in [4, 6, 8, 10] {
            assert!(mobile(&Opts { n, ..preset("ring") }, &tiles("fruit")).unwrap().off < 0.01, "{n}");
        }
        // ein ungerader Ring mit zwei verschieden schweren Figuren hängt schief
        assert!(mobile(&Opts { n: 5, ..preset("ring") }, &tiles("halloween")).unwrap().off > 0.5);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l = vec![];
        for s in SHAPES {
            // alles, wie es hängt; Schnüre und Feld für den Namen als Striche
            let m = mobile(&Opts { shape: s.into(), ..preset("cloud") }, &tiles("night")).unwrap();
            let (mut a, mut k): (Multi, Multi) = (vec![], vec![]);
            for p in &m.pieces {
                for at in &p.at {
                    a.extend(p.area.iter().map(|q| q.iter().map(|r| r.iter().map(|v| [at.o[0] + v[0], at.o[2] + v[1]]).collect()).collect()));
                }
            }
            for q in &m.strings {
                k.extend(ribbon(&[[q[0][0], q[0][2]], [q[1][0], q[1][2]]], 1.0));
            }
            if let Some(b) = m.text {
                let y = m.pieces[0].at[0].o[2];
                k.extend(ribbon(&[[b[0], b[1] + y], [b[2], b[1] + y], [b[2], b[3] + y], [b[0], b[3] + y], [b[0], b[1] + y]], 1.0));
            }
            let mut p = Piece::new("mblSign", a, vec![]);
            p.marks = k;
            l.push(p);
        }
        for (k, th) in [("ring", "sea"), ("cross", "forest"), ("beams", "autumn")] {
            l.extend(mobile(&preset(k), &tiles(th)).unwrap().pieces);
        }
        sheet("look.svg", &l.into_iter().map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
}
