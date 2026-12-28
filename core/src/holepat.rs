//! LOCHMUSTER FÜR PLATTEN – Sterne, Schuppen, Voronoi-Zellen und Bilder aus verschieden großen Löchern (Generator
//! „Lüftungsgitter“, native/src/gens/vent.rs). Waben, runde Löcher, Quadrate und Langlöcher rechnet weiter generators.rs.
//!
//! Der eingestellte Steg gilt überall, nicht nur im Mittel:
//!   star     Sterne im Wabenraster, ihr Umkreis ist `size` – zwei Umkreise haben immer `web` Abstand
//!   scales   Schuppen, die die Fläche lückenlos füllen, jede um `web / 2` kleiner gerechnet (Kreisbögen, keine Näherung)
//!   voronoi  zufällige Zellen (Startwert `seed`, dreimal geglättet), jede Kante um `web / 2` nach innen, Ecken rund
//!   image    runde Löcher im Wabenraster, dunkle Stelle = großes Loch, höchstens `size`; Fläche des Lochs ~ Schwärze
//!
//! Das Bild steckt klein gerechnet (16 Graustufen, höchstens `PIC_MAX` Punkte) als Text in den Einstellungen.

use crate::generators::{in_field, mount_spots, staggered, VentOptions};
use crate::landscape::Rng;
use std::f64::consts::{PI, TAU};

type XY = [f64; 2];

pub const PATTERNS: [&str; 4] = ["star", "scales", "voronoi", "image"];
/// woher die Lochgrößen kommen: drei gerechnete Verläufe oder ein eigenes Bild
pub const SOURCES: [&str; 4] = ["ball", "fade", "wave", "own"];
/// ein Wandbild braucht etwa 100 × 80 Löcher; mit mehr als dem hier würde das Programm zäh
pub const MAX_HOLES: usize = 8000;
/// Bildpunkte des gespeicherten Bilds: zwei Zeichen für drei Punkte, damit bleibt der Text unter 4000 Zeichen
/// (Grenze für Texte in den Einstellungen, genrun.rs)
const PIC_MAX: f64 = 5600.0;
const PIC_SIDE: f64 = 160.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Extra {
    /// Zacken der Sterne (4 bis 8)
    pub points: f64,
    /// Startwert der Voronoi-Zellen
    pub seed: f64,
    pub source: String,
    pub pic: Pic,
    /// ganzes Bild zeigen (sonst füllt es das Lochfeld, was übersteht, fällt weg)
    pub whole: bool,
    pub invert: bool,
    /// −100 (dunkler, mehr Loch) bis 100 (heller)
    pub bright: f64,
    /// kleinstes Loch; was kleiner würde, bleibt zu
    pub min: f64,
}
impl Default for Extra {
    fn default() -> Self {
        Extra { points: 5.0, seed: 1.0, source: "ball".into(), pic: Pic::default(), whole: false, invert: false, bright: 0.0, min: 1.5 }
    }
}

/// kleines Graustufen-Bild, Zeile 0 = oben, 0 = schwarz … 15 = weiß
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    px: Vec<u8>,
}

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

impl Pic {
    pub fn is_empty(&self) -> bool {
        self.px.is_empty()
    }
    /// Bild (RGBA, 8 Bit) verkleinern: durchsichtig = weiß, Helligkeit gestreckt (dunkelstes Hundertstel = schwarz,
    /// hellstes = weiß), damit auch ein flaues Foto die ganze Spanne der Lochgrößen nutzt
    pub fn from_rgba(w: usize, h: usize, rgba: &[u8]) -> Option<Pic> {
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return None;
        }
        let k = (PIC_MAX / (w as f64 * h as f64)).sqrt().min(PIC_SIDE / w.max(h) as f64).min(1.0);
        let (nw, nh) = (((w as f64 * k) as usize).max(1), ((h as f64 * k) as usize).max(1));
        let (mut sum, mut cnt) = (vec![0.0; nw * nh], vec![0.0; nw * nh]);
        for y in 0..h {
            let ty = y * nh / h;
            for x in 0..w {
                let p = &rgba[(y * w + x) * 4..][..4];
                let g = 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
                let a = p[3] as f64 / 255.0;
                let t = ty * nw + x * nw / w;
                sum[t] += g * a + 255.0 * (1.0 - a);
                cnt[t] += 1.0;
            }
        }
        let v: Vec<f64> = sum.iter().zip(&cnt).map(|(s, c)| s / f64::max(*c, 1.0)).collect();
        let mut sorted = v.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize];
        let (mut lo, mut hi) = (at(0.01), at(0.99));
        // ein Strich in einem fast leeren Bild kann weniger als ein Hundertstel sein
        if hi - lo < 24.0 {
            (lo, hi) = (sorted[0], sorted[sorted.len() - 1]);
        }
        if hi - lo < 8.0 {
            (lo, hi) = (0.0, 255.0);
        }
        Some(Pic { w: nw, h: nh, px: v.iter().map(|g| (((g - lo) / (hi - lo)).clamp(0.0, 1.0) * 15.0).round() as u8).collect() })
    }
    /// Text für die Einstellungen: „Breite x Höhe : Punkte“
    pub fn text(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut s = format!("{}x{}:", self.w, self.h);
        for c in self.px.chunks(3) {
            let v = c.iter().fold(0usize, |a, p| a << 4 | (*p as usize & 15)) << (4 * (3 - c.len()));
            s.push(ABC[v >> 6] as char);
            s.push(ABC[v & 63] as char);
        }
        s
    }
    /// zurück aus dem Text; alles, was nicht genau passt, ergibt kein Bild
    pub fn parse(s: &str) -> Option<Pic> {
        let (size, data) = s.split_once(':')?;
        let (w, h) = size.split_once('x')?;
        let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
        let n = w.checked_mul(h).filter(|n| *n > 0 && *n as f64 <= PIC_MAX)?;
        if data.len() != n.div_ceil(3) * 2 {
            return None;
        }
        let mut px = Vec::with_capacity(n + 2);
        for c in data.as_bytes().chunks(2) {
            let v = ABC.iter().position(|a| *a == c[0])? << 6 | ABC.iter().position(|a| *a == c[1])?;
            px.extend([(v >> 8) as u8 & 15, (v >> 4) as u8 & 15, v as u8 & 15]);
        }
        px.truncate(n);
        Some(Pic { w, h, px })
    }
    /// mittlere Helligkeit (0 … 1) im Quadrat um `u`/`v` (Bildpunkte, V nach unten), halbe Seite `r`; außerhalb weiß
    fn light(&self, u: f64, v: f64, r: f64) -> f64 {
        let r = r.max(0.5);
        let part = |a: f64, i: i64| ((a + r).min(i as f64 + 1.0) - (a - r).max(i as f64)).max(0.0);
        let mut sum = 0.0;
        for y in (v - r).floor() as i64..(v + r).ceil() as i64 {
            for x in (u - r).floor() as i64..(u + r).ceil() as i64 {
                let inside = x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h;
                let g = if inside { self.px[y as usize * self.w + x as usize] as f64 / 15.0 } else { 1.0 };
                sum += g * part(u, x) * part(v, y);
            }
        }
        sum / (4.0 * r * r)
    }
}

/// Ergebnis: Löcher (geschlossen, erster Punkt am Ende noch einmal) und zu jedem der größte Kreis, der hineinpasst
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub holes: Vec<Vec<XY>>,
    pub inner: Vec<f64>,
    /// so viele wären es ungefähr – mehr als `MAX_HOLES`, deshalb keine gerechnet
    pub too_many: Option<f64>,
}

pub fn holes(o: &VentOptions, e: &Extra) -> Found {
    let (size, web) = (o.size.max(0.3), o.web.max(0.0));
    let pitch = size + web;
    let (hw, hh) = half(o);
    let own = own_field(o);
    let area = if let Some(r) = &own { area2(r).abs() / 2.0 } else if o.shape == "circle" { PI * hw.max(0.0).powi(2) } else { 4.0 * hw.max(0.0) * hh.max(0.0) };
    let cell = if o.pattern == "scales" { pitch * pitch / 2.0 } else { pitch * pitch * 3f64.sqrt() / 2.0 };
    let want = area / cell;
    if want > MAX_HOLES as f64 {
        return Found { too_many: Some(want), ..Default::default() };
    }
    if hw <= 0.0 || hh <= 0.0 {
        return Found::default();
    }
    // Befestigungslöcher: so weit bleibt jedes Loch von ihrer Mitte weg
    let keep = o.mount_d / 2.0 + web.max(1.0) + 1e-6;
    let mounts: Vec<XY> = if o.mount_d > 0.0 { mount_spots(o) } else { vec![] };
    let mut f = match o.pattern.as_str() {
        "voronoi" => return voronoi(o, e, pitch, want, &mounts, keep, own),
        "star" => repeat(o, star(size, e.points), |c| staggered(hw.max(hh) + pitch, pitch, pitch * 3f64.sqrt() / 2.0, c)),
        "scales" => repeat(o, scale(size, web), |c| staggered(hw.max(hh) + pitch, pitch, pitch / 2.0, c)),
        _ => image(o, e, size, pitch),
    };
    let mut k = 0;
    let free: Vec<bool> = f.holes.iter().map(|h| mounts.iter().all(|m| !inside(h, *m) && edge_dist(h, *m) >= keep)).collect();
    f.inner.retain(|_| {
        k += 1;
        free[k - 1]
    });
    k = 0;
    f.holes.retain(|_| {
        k += 1;
        free[k - 1]
    });
    f
}

/// Lochfeld bei Formen wie Herz oder Stern: der Umriss um den Rand kleiner
fn own_field(o: &VentOptions) -> Option<Vec<XY>> {
    let r = crate::contours::centred(&o.shape, o.width, o.height)?;
    // ein Hauch kleiner: so bleiben auch die gerundeten Ecken sicher im Feld
    let r = crate::polyoffset::offset_polygon(&r, -(o.margin + 0.01), 0.005).into_iter().max_by(|a, b| area2(a).abs().total_cmp(&area2(b).abs())).unwrap_or_default();
    Some(crate::flatkit::tidy(r))
}

/// halbe Breite und Höhe des Lochfelds
fn half(o: &VentOptions) -> (f64, f64) {
    let h = if o.shape == "circle" { o.width } else { o.height };
    (o.width / 2.0 - o.margin, h / 2.0 - o.margin)
}

/// dieselbe Form an jede Stelle des Rasters, nur ganze Löcher; danach das Ganze in die Mitte, wo das Feld es zulässt
fn repeat(o: &VentOptions, (shape, inner): (Vec<XY>, f64), lay: impl Fn(&mut Vec<XY>)) -> Found {
    let mut at = vec![];
    lay(&mut at);
    let fits = |c: XY| shape.iter().all(|p| in_field(o, p[0] + c[0], p[1] + c[1]));
    at.retain(|c| fits(*c));
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for c in &at {
        for p in &shape {
            let q = [p[0] + c[0], p[1] + c[1]];
            b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
        }
    }
    if !at.is_empty() {
        let d = [-(b[0] + b[2]) / 2.0, -(b[1] + b[3]) / 2.0];
        let moved: Vec<XY> = at.iter().map(|c| [c[0] + d[0], c[1] + d[1]]).collect();
        if moved.iter().all(|c| fits(*c)) {
            at = moved;
        }
    }
    let inner = vec![inner; at.len()];
    Found { holes: at.iter().map(|c| shape.iter().map(|p| [p[0] + c[0], p[1] + c[1]]).collect()).collect(), inner, too_many: None }
}

/// Stern mit Umkreis Ø `size`, Spitze oben; innere Ecken wie beim gezeichneten Stern (Linien von Spitze zu Spitze)
fn star(size: f64, points: f64) -> (Vec<XY>, f64) {
    let n = points.round().clamp(4.0, 8.0);
    let ro = size / 2.0;
    let ri = ro * if n < 5.0 { 0.42 } else { (TAU / n).cos() / (PI / n).cos() };
    let mut p = crate::seasonshapes::star_points(0.0, 0.0, n as usize, ro, ri);
    p.push(p[0]);
    let d = 2.0 * edge_dist(&p, [0.0, 0.0]);
    (p, d)
}

fn arc(out: &mut Vec<XY>, c: XY, r: f64, a0: f64, a1: f64) {
    let n = ((a1 - a0).abs() / arc_step(r)).ceil().max(2.0);
    for i in 0..=n as usize {
        let a = a0 + (a1 - a0) * i as f64 / n;
        out.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
    }
}
/// Winkel je Teilstück: höchstens 0,02 mm neben dem echten Bogen und nie gröber als 15°
fn arc_step(r: f64) -> f64 {
    (2.0 * (1.0 - 0.02 / r.max(0.021)).acos()).min(PI / 12.0)
}

/// Schuppe, unten rund. Die volle Schuppe ist ein Kreis mit R = halber Teilung ohne die zwei Kreise der Reihe darüber
/// (Mitten bei ±R, R). Steg: der eigene Kreis wird um `web / 2` kleiner, die beiden anderen um `web / 2` größer
fn scale(size: f64, web: f64) -> (Vec<XY>, f64) {
    let rr = (size + web) / 2.0;
    let r1 = rr - web / 2.0;
    // die hohlen Bögen aus geraden Stücken würden in den Steg ragen: Punkte so weit hinaus, dass die Stücke den Kreis berühren
    let r2 = rr + web / 2.0;
    let r2 = r2 / (arc_step(r2) / 2.0).cos();
    // Schnittpunkt der Kreise um (0,0) mit r1 und um (R,R) mit r2, der rechte untere von beiden
    let d = rr * 2f64.sqrt();
    let a = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let s = 0.5f64.sqrt();
    let right = [a * s + h * s, a * s - h * s];
    let top = rr - (r2 * r2 - rr * rr).max(0.0).sqrt();
    let mut p = vec![];
    let end = right[1].atan2(right[0]);
    arc(&mut p, [0.0, 0.0], r1, -PI - end, end);
    let ang = |c: XY, q: XY| (q[1] - c[1]).atan2(q[0] - c[0]);
    let (cr, cl) = ([rr, rr], [-rr, rr]);
    let (a0, a1) = (ang(cr, right), ang(cr, [0.0, top]));
    p.pop();
    // rechts hinauf zur Spitze: von unten (−90°) im Uhrzeigersinn nach links (−180°)
    arc(&mut p, cr, r2, a0, if a1 > a0 { a1 - TAU } else { a1 });
    p.pop();
    let left = [-right[0], right[1]];
    let (b0, b1) = (ang(cl, [0.0, top]), ang(cl, left));
    arc(&mut p, cl, r2, b0, if b1 > b0 { b1 - TAU } else { b1 });
    let last = p.len() - 1;
    p[last] = p[0];
    let best = (0..=60).map(|i| edge_dist(&p, [0.0, -r1 + (top + r1) * i as f64 / 60.0])).fold(0.0, f64::max);
    (p, 2.0 * best)
}

// ------------------------------------------------------------------ Bild aus Löchern

fn image(o: &VentOptions, e: &Extra, size: f64, pitch: f64) -> Found {
    let (hw, hh) = half(o);
    let mut at = vec![];
    staggered(hw.max(hh) + pitch, pitch, pitch * 3f64.sqrt() / 2.0, &mut at);
    let mut f = Found::default();
    for c in at {
        let d = size * dark(e, c, hw, hh, pitch).clamp(0.0, 1.0).sqrt();
        if d < e.min.max(0.3) {
            continue;
        }
        let r = d / 2.0;
        // feste Punktzahl je Größe wie die runden Löcher in generators.rs
        let n = (TAU * r / 0.4).ceil().clamp(16.0, 96.0) as usize;
        let mut h: Vec<XY> = (0..n).map(|i| [c[0] + r * (TAU * i as f64 / n as f64).cos(), c[1] + r * (TAU * i as f64 / n as f64).sin()]).collect();
        h.push(h[0]);
        if h.iter().all(|p| in_field(o, p[0], p[1])) {
            f.holes.push(h);
            f.inner.push(d);
        }
    }
    f
}

/// Schwärze (0 … 1) an einer Stelle des Felds
fn dark(e: &Extra, c: XY, hw: f64, hh: f64, pitch: f64) -> f64 {
    let light = match e.source.as_str() {
        // von unten (zu) nach oben (offen)
        "fade" => 0.5 - c[1] / (2.0 * hh),
        "wave" => 0.5 + 0.5 * (TAU * (c[0] / hh * 0.75 + 0.22 * (PI * c[1] / hh).sin())).sin(),
        "own" => {
            if e.pic.is_empty() {
                return 0.0;
            }
            let (kx, ky) = (2.0 * hw / e.pic.w as f64, 2.0 * hh / e.pic.h as f64);
            let k = if e.whole { kx.min(ky) } else { kx.max(ky) };
            let (u, v) = (e.pic.w as f64 / 2.0 + c[0] / k, e.pic.h as f64 / 2.0 - c[1] / k);
            // neben dem Bild ist nichts, auch umgekehrt
            if u < 0.0 || v < 0.0 || u > e.pic.w as f64 || v > e.pic.h as f64 {
                return 0.0;
            }
            e.pic.light(u, v, pitch / 2.0 / k)
        }
        // Kugel mit Licht von links oben
        _ => {
            // etwas kleiner als das Feld: sonst fehlen am Rand die Löcher, die nicht mehr ganz hineinpassen
            let r = (hw.min(hh) - pitch / 2.0).max(1.0);
            let (x, y) = (c[0] / r, c[1] / r);
            let z2 = 1.0 - x * x - y * y;
            if z2 < 0.0 {
                return 0.0;
            }
            let l = [-0.48, 0.52, 0.707];
            (0.06 + 0.98 * (x * l[0] + y * l[1] + z2.sqrt() * l[2]).max(0.0)).min(1.0)
        }
    };
    let d = if e.invert { light } else { 1.0 - light };
    d.clamp(0.0, 1.0).powf(2f64.powf(e.bright.clamp(-100.0, 100.0) / 50.0))
}

// ------------------------------------------------------------------ Voronoi

/// Lochfeld als Vieleck (gegen den Uhrzeigersinn, nicht wiederholt), nie größer als das Feld selbst
fn field(o: &VentOptions) -> Vec<XY> {
    let (hw, hh) = half(o);
    let mut p = vec![];
    if o.shape == "circle" {
        arc(&mut p, [0.0, 0.0], hw, 0.0, TAU);
        p.pop();
        return p;
    }
    let r = (o.radius - o.margin).clamp(0.0, hw.min(hh));
    for (i, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
        let c = [sx * (hw - r), sy * (hh - r)];
        if r < 1e-6 {
            p.push(c);
        } else {
            let a = -PI / 2.0 + i as f64 * PI / 2.0;
            arc(&mut p, c, r, a, a + PI / 2.0);
        }
    }
    p
}

/// nur die Seite mit `(q − at) · n <= 0` behalten (konvexes Vieleck)
fn cut(p: &[XY], at: XY, n: XY) -> Vec<XY> {
    let side = |q: &XY| (q[0] - at[0]) * n[0] + (q[1] - at[1]) * n[1];
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (sa, sb) = (side(&a), side(&b));
        if sa <= 0.0 {
            out.push(a);
        }
        if (sa < 0.0 && sb > 0.0) || (sa > 0.0 && sb < 0.0) {
            let t = sa / (sa - sb);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
fn area2(p: &[XY]) -> f64 {
    (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}
fn centre(p: &[XY]) -> XY {
    let a = area2(p);
    let mut c = [0.0, 0.0];
    for i in 0..p.len() {
        let (q, s) = (p[i], p[(i + 1) % p.len()]);
        let k = q[0] * s[1] - s[0] * q[1];
        c = [c[0] + (q[0] + s[0]) * k, c[1] + (q[1] + s[1]) * k];
    }
    [c[0] / (3.0 * a), c[1] / (3.0 * a)]
}
/// konvexes Vieleck überall um `t` kleiner; leer, wenn nichts übrig bleibt
fn shrink(p: &[XY], t: f64) -> Vec<XY> {
    let mut q = p.to_vec();
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        if l < 1e-9 {
            continue;
        }
        let out = [dy / l, -dx / l];
        q = cut(&q, [a[0] - out[0] * t, a[1] - out[1] * t], out);
        if q.len() < 3 {
            return vec![];
        }
    }
    if area2(&q) < 1e-9 {
        return vec![];
    }
    q
}
/// Halbmesser des größten Kreises in einem konvexen Vieleck
fn inradius(p: &[XY]) -> f64 {
    let (mut lo, mut hi) = (0.0, (area2(p) / 2.0 / PI).max(0.0).sqrt() + 1e-6);
    for _ in 0..24 {
        let m = (lo + hi) / 2.0;
        if shrink(p, m).is_empty() {
            hi = m;
        } else {
            lo = m;
        }
    }
    lo
}
/// Ecken mit Halbmesser `r` rund machen – das Vieleck wird dabei nirgends größer
fn round(p: &[XY], r: f64) -> Vec<XY> {
    let q: Vec<XY> = {
        let s = shrink(p, r);
        let n = s.len();
        (0..n).filter(|&i| (s[i][0] - s[(i + 1) % n][0]).hypot(s[i][1] - s[(i + 1) % n][1]) > 1e-6).map(|i| s[i]).collect()
    };
    let n = q.len();
    if n < 3 {
        return p.to_vec();
    }
    let dir = |i: usize| {
        let (a, b) = (q[i % n], q[(i + 1) % n]);
        (b[1] - a[1]).atan2(b[0] - a[0]) - PI / 2.0
    };
    let mut out: Vec<XY> = vec![];
    for i in 0..n {
        let a0 = dir(i + n - 1);
        let turn = (dir(i) - a0).rem_euclid(TAU);
        let k = (turn / arc_step(r)).ceil().max(1.0);
        for j in 0..=k as usize {
            let a = a0 + turn * j as f64 / k;
            out.push([q[i][0] + r * a.cos(), q[i][1] + r * a.sin()]);
        }
    }
    // Punkte fast aufeinander stottern an der Maschine
    let mut slim: Vec<XY> = vec![];
    for s in out {
        if slim.last().is_none_or(|l| (l[0] - s[0]).hypot(l[1] - s[1]) > 0.03) {
            slim.push(s);
        }
    }
    while slim.len() > 3 && (slim[0][0] - slim[slim.len() - 1][0]).hypot(slim[0][1] - slim[slim.len() - 1][1]) <= 0.03 {
        slim.pop();
    }
    slim
}

/// Nachbarn schnell finden: Kästchen mit Seite `g`
struct Grid {
    g: f64,
    cols: i64,
    rows: i64,
    hw: f64,
    hh: f64,
    cell: Vec<Vec<usize>>,
}
impl Grid {
    fn new(s: &[XY], g: f64, hw: f64, hh: f64) -> Grid {
        let (cols, rows) = ((2.0 * hw / g) as i64 + 1, (2.0 * hh / g) as i64 + 1);
        let mut me = Grid { g, cols, rows, hw, hh, cell: vec![vec![]; (cols * rows) as usize] };
        for (i, p) in s.iter().enumerate() {
            let (x, y) = me.of(*p);
            me.cell[(y * cols + x) as usize].push(i);
        }
        me
    }
    fn of(&self, p: XY) -> (i64, i64) {
        ((((p[0] + self.hw) / self.g) as i64).clamp(0, self.cols - 1), (((p[1] + self.hh) / self.g) as i64).clamp(0, self.rows - 1))
    }
    /// Zelle von `s[i]`: näher als an jedem anderen Punkt, zu jeder Nachbar-Grenze noch `inset` Abstand
    fn voronoi(&self, s: &[XY], i: usize, edge: &[XY], inset: f64) -> Vec<XY> {
        let me = s[i];
        let (cx, cy) = self.of(me);
        let mut p = edge.to_vec();
        for ring in 0..self.cols.max(self.rows) {
            let far = p.iter().map(|q| (q[0] - me[0]).hypot(q[1] - me[1])).fold(0.0, f64::max);
            if (ring - 1) as f64 * self.g > 2.0 * (far + inset) {
                break;
            }
            for y in cy - ring..=cy + ring {
                for x in cx - ring..=cx + ring {
                    if (y - cy).abs().max((x - cx).abs()) != ring || x < 0 || y < 0 || x >= self.cols || y >= self.rows {
                        continue;
                    }
                    for &j in &self.cell[(y * self.cols + x) as usize] {
                        let v = [s[j][0] - me[0], s[j][1] - me[1]];
                        let l = v[0].hypot(v[1]);
                        if j == i || l < 1e-9 {
                            continue;
                        }
                        let n = [v[0] / l, v[1] / l];
                        p = cut(&p, [me[0] + n[0] * (l / 2.0 - inset), me[1] + n[1] * (l / 2.0 - inset)], n);
                        if p.len() < 3 {
                            return vec![];
                        }
                    }
                }
            }
        }
        p
    }
}

fn voronoi(o: &VentOptions, e: &Extra, pitch: f64, want: f64, mounts: &[XY], keep: f64, own: Option<Vec<XY>>) -> Found {
    let (hw, hh) = half(o);
    let edge = field(o);
    if own.as_ref().is_some_and(|r| r.len() < 3) {
        return Found::default();
    }
    // Zellen am Rand einer Form wie dem Herz: nur das Stück im Feld
    let trim = |c: Vec<XY>, s: XY| -> Vec<XY> {
        let Some(r) = &own else { return c };
        let far = c.iter().map(|q| (q[0] - s[0]).hypot(q[1] - s[1])).fold(0.0, f64::max);
        if c.len() < 3 || inside(r, s) && edge_dist(r, s) > far {
            return c;
        }
        let m = crate::polyclip::run(crate::polyclip::Op::Intersection, &[crate::flatkit::area_of(c), crate::flatkit::area_of(r.clone())]).unwrap_or_default();
        let mut q = m.into_iter().filter_map(|p| p.into_iter().next()).max_by(|a, b| area2(a).abs().total_cmp(&area2(b).abs())).unwrap_or_default();
        q.pop();
        if area2(&q) < 0.0 {
            q.reverse();
        }
        q
    };
    let mut rng = Rng::new(e.seed.round());
    let mut s: Vec<XY> = vec![];
    let n = want.round().max(1.0) as usize;
    while s.len() < n {
        let p = [(rng.next() * 2.0 - 1.0) * hw, (rng.next() * 2.0 - 1.0) * hh];
        if in_field(o, p[0], p[1]) {
            s.push(p);
        }
    }
    // jede Zelle rückt dreimal in ihre Mitte: aus Splittern werden etwa gleich große Zellen
    for _ in 0..3 {
        let g = Grid::new(&s, pitch, hw, hh);
        s = (0..s.len())
            .map(|i| {
                let c = trim(g.voronoi(&s, i, &edge, 0.0), s[i]);
                if c.len() < 3 || area2(&c) < 1e-9 { return s[i] }
                let q = centre(&c);
                // bei einer Kerbe kann die Mitte neben der Form liegen
                if own.as_ref().is_some_and(|r| !inside(r, q)) { s[i] } else { q }
            })
            .collect();
    }
    let g = Grid::new(&s, pitch, hw, hh);
    let web = o.web.max(0.0);
    let mut f = Found::default();
    for i in 0..s.len() {
        let mut c = trim(g.voronoi(&s, i, &edge, web / 2.0), s[i]);
        for m in mounts {
            if c.len() < 3 || (!inside(&c, *m) && edge_dist(&c, *m) >= keep) {
                continue;
            }
            // gerade abschneiden, so bleibt die Zelle konvex
            let v = [m[0] - s[i][0], m[1] - s[i][1]];
            let l = v[0].hypot(v[1]);
            if l < 1e-6 {
                c.clear();
                continue;
            }
            let k = [v[0] / l, v[1] / l];
            c = cut(&c, [m[0] - k[0] * keep, m[1] - k[1] * keep], k);
        }
        if c.len() < 3 || area2(&c) < 1e-6 {
            continue;
        }
        let ir = inradius(&c);
        // Splitter weglassen: kein Punkt, den man sieht, aber einer, der verbrennt
        if ir * 2.0 < (o.size * 0.15).max(0.3) {
            continue;
        }
        let mut h = round(&c, (o.size * 0.15).min(ir * 0.6));
        h.push(h[0]);
        f.holes.push(h);
        f.inner.push(ir * 2.0);
    }
    f
}

// ------------------------------------------------------------------ Abstände

fn seg_dist(a: XY, b: XY, p: XY) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t)
}
/// Abstand eines Punkts zum Rand eines geschlossenen Zugs
fn edge_dist(h: &[XY], p: XY) -> f64 {
    (0..h.len()).map(|i| seg_dist(h[i], h[(i + 1) % h.len()], p)).fold(f64::MAX, f64::min)
}
fn inside(h: &[XY], p: XY) -> bool {
    let mut c = false;
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::{vent, vent_with};

    fn opts(pattern: &str) -> VentOptions {
        VentOptions {
            shape: "rect".into(),
            width: 120.0,
            height: 80.0,
            radius: 6.0,
            margin: 6.0,
            pattern: pattern.into(),
            size: 8.0,
            web: 2.0,
            slot_length: 20.0,
            plate: true,
            mount_d: 4.0,
            mount_inset: 6.0,
        }
    }
    fn ring_dist(a: &[XY], b: &[XY]) -> f64 {
        a.iter().map(|p| edge_dist(b, *p)).chain(b.iter().map(|p| edge_dist(a, *p))).fold(f64::MAX, f64::min)
    }
    fn cross(a: XY, b: XY, c: XY, d: XY) -> bool {
        let s = |p: XY, q: XY, r: XY| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        s(a, b, c) * s(a, b, d) < -1e-12 && s(c, d, a) * s(c, d, b) < -1e-12
    }
    /// was für jedes Muster gelten muss: im Feld, geschlossen, keine Kreuzung, keine Splitter, Steg überall eingehalten,
    /// Abstand zu den Befestigungslöchern
    fn sound(o: &VentOptions, e: &Extra) -> Found {
        let f = holes(o, e);
        let name = format!("{} {} {}x{} s{} w{}", o.pattern, o.shape, o.width, o.height, o.size, o.web);
        assert_eq!(f.holes.len(), f.inner.len(), "{name}");
        for h in &f.holes {
            assert!(h.len() >= 4 && h[0] == h[h.len() - 1], "{name}: closed");
            assert!(area2(h) > 0.0, "{name}: direction");
            for w in h.windows(2) {
                assert!((w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1]) > 0.004, "{name}: points on top of each other {w:?}");
            }
            assert!(h.iter().all(|p| in_field(o, p[0], p[1])), "{name}: inside the field");
            for i in 0..h.len() - 1 {
                for j in i + 2..h.len() - 1 {
                    assert!(!cross(h[i], h[i + 1], h[j], h[j + 1]), "{name}: crosses itself");
                }
            }
            if o.mount_d > 0.0 {
                for m in mount_spots(o) {
                    assert!(!inside(h, m) && edge_dist(h, m) >= o.mount_d / 2.0 + o.web.max(1.0) - 1e-9, "{name}: mount");
                }
            }
        }
        let boxes: Vec<[f64; 4]> = f.holes.iter().map(|h| h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
        for i in 0..f.holes.len() {
            for j in 0..i {
                let (a, b) = (boxes[i], boxes[j]);
                if a[0] - b[2] < o.web && b[0] - a[2] < o.web && a[1] - b[3] < o.web && b[1] - a[3] < o.web {
                    let d = ring_dist(&f.holes[i], &f.holes[j]);
                    assert!(d >= o.web - 1e-6, "{name}: web {d}");
                }
            }
        }
        f
    }

    #[test]
    fn every_pattern_keeps_its_web() {
        for p in PATTERNS {
            for (shape, w, h) in [("rect", 120.0, 80.0), ("circle", 100.0, 10.0), ("rect", 40.0, 150.0)] {
                for (size, web) in [(8.0, 2.0), (5.0, 0.8), (12.0, 4.0)] {
                    for source in SOURCES {
                        if p != "image" && source != "ball" {
                            continue;
                        }
                        let o = VentOptions { shape: shape.into(), width: w, height: h, size, web, ..opts(p) };
                        let e = Extra { source: source.into(), pic: grey(), ..Default::default() };
                        let f = sound(&o, &e);
                        assert!(f.holes.len() > if p == "image" { 0 } else { 8 }, "{p} {shape} {size} {source}: {}", f.holes.len());
                        assert!(f.inner.iter().all(|d| *d > 0.29 && *d <= size * 1.6), "{p}: {:?}", f.inner);
                    }
                }
            }
        }
    }

    /// ein Bild mit weichem Verlauf von links (schwarz) nach rechts (weiß)
    fn grey() -> Pic {
        let px: Vec<u8> = (0..60 * 40).flat_map(|i| [((i % 60) * 255 / 59) as u8; 3].into_iter().chain([255])).collect();
        Pic::from_rgba(60, 40, &px).unwrap()
    }

    #[test]
    fn a_star_has_its_points_on_the_circle() {
        for n in 4..=8 {
            let (p, d) = star(10.0, n as f64);
            assert_eq!(p.len(), 2 * n + 1);
            let far = p.iter().filter(|q| (q[0].hypot(q[1]) - 5.0).abs() < 1e-9).count();
            assert_eq!(far, n + 1, "{n} points, the first one twice");
            assert!(d > 2.0 && d < 10.0, "{n}: {d}");
        }
        // Fünfstern: innere Ecken bei 0,382 des Umkreises; der größte Kreis berührt genau diese Ecken
        let (p, d) = star(10.0, 5.0);
        assert!((p[1][0].hypot(p[1][1]) - 5.0 * 0.381966).abs() < 1e-4);
        assert!((d - 10.0 * 0.381966).abs() < 1e-4, "{d}");
    }

    #[test]
    fn scales_fill_the_area_and_are_symmetric() {
        // ohne Steg füllen sie alles: Fläche je Schuppe = Teilung × Teilung / 2
        let (p, _) = scale(10.0, 0.0);
        assert!((area2(&p) / 2.0 - 50.0).abs() < 0.5, "{}", area2(&p) / 2.0);
        // mit Steg: fast so breit wie eingestellt (die Ecke liegt etwas unter der Mitte des Kreises), unten rund (tiefster
        // Punkt −4,5), Spitze oben unter der vollen Schuppe
        let (p, d) = scale(9.0, 1.0);
        let w = p.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
        assert!(w > 4.45 && w <= 4.5, "{w}");
        let low = p.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
        assert!((low + 4.5).abs() < 0.02, "{low}");
        let top = p.iter().map(|q| q[1]).fold(f64::MIN, f64::max);
        // die geraden Stücke berühren den Kreis von außen: die Spitze liegt deshalb höchstens etwas tiefer, nie höher
        let exact = 5.0 - (5.5f64 * 5.5 - 25.0).sqrt();
        assert!(top <= exact && top > exact - 0.06, "{top} {exact}");
        assert!(d > 4.0 && d < 9.0, "{d}");
        for q in &p {
            assert!(p.iter().any(|s| (s[0] + q[0]).hypot(s[1] - q[1]) < 1e-6), "mirror of {q:?}");
        }
    }

    #[test]
    fn voronoi_is_the_same_for_the_same_number() {
        let o = opts("voronoi");
        let e = Extra::default();
        assert_eq!(holes(&o, &e), holes(&o, &e));
        assert_ne!(holes(&o, &e), holes(&o, &Extra { seed: 2.0, ..Default::default() }));
        // ungefähr so viele Zellen, wie die Lochgröße verlangt: 108 × 68 / (10² · 0,866) = 85
        let n = holes(&o, &e).holes.len();
        assert!((78..=85).contains(&n), "{n}");
        // die Befestigungslöcher schneiden Zellen an, sie verschwinden nicht einfach
        assert!(holes(&VentOptions { mount_d: 0.0, ..o.clone() }, &e).holes.len() - n <= 4);
        // Ecken rund: kein Knick über 20°
        for h in &holes(&o, &e).holes {
            for i in 0..h.len() - 1 {
                let (a, b, c) = (h[(i + h.len() - 2) % (h.len() - 1)], h[i], h[i + 1]);
                let t = ((c[1] - b[1]).atan2(c[0] - b[0]) - (b[1] - a[1]).atan2(b[0] - a[0]) + PI).rem_euclid(TAU) - PI;
                assert!(t.abs() < 0.4, "corner {t}");
            }
        }
    }

    #[test]
    fn dark_spots_get_the_big_holes() {
        let o = VentOptions { mount_d: 0.0, ..opts("image") };
        let e = Extra { source: "own".into(), pic: grey(), ..Default::default() };
        let mean = |f: &Found, left: bool| {
            let v: Vec<f64> = f.holes.iter().zip(&f.inner).filter(|(h, _)| (h[0][0] < 0.0) == left).map(|(_, d)| *d).collect();
            v.iter().sum::<f64>() / v.len() as f64
        };
        let f = sound(&o, &e);
        assert!(mean(&f, true) > mean(&f, false) + 1.5, "{} {}", mean(&f, true), mean(&f, false));
        assert!(f.inner.iter().all(|d| *d >= 1.5 && *d <= 8.0));
        let g = sound(&o, &Extra { invert: true, ..e.clone() });
        assert!(mean(&g, false) > mean(&g, true) + 1.5);
        // heller = weniger Loch
        let sum = |b: f64| holes(&o, &Extra { bright: b, ..e.clone() }).inner.iter().map(|d| d * d).sum::<f64>();
        assert!(sum(60.0) < sum(0.0) && sum(0.0) < sum(-60.0));
        // Fläche des Lochs ~ Schwärze: Mitte des Verlaufs = halbe Fläche = 0,707 · größtes Loch
        let mid = f.holes.iter().zip(&f.inner).filter(|(h, d)| (h[0][0] - *d / 2.0).abs() < 1.0).map(|(_, d)| *d).fold(0.0, f64::max);
        assert!((mid - 8.0 * 0.5f64.sqrt()).abs() < 0.5, "{mid}");
        // ohne Bild keine Löcher
        assert!(holes(&o, &Extra { source: "own".into(), ..Default::default() }).holes.is_empty());
        // ganzes Bild in einem hohen Feld: oben und unten bleibt es leer
        let tall = VentOptions { width: 60.0, height: 160.0, mount_d: 0.0, ..opts("image") };
        let black = Pic::from_rgba(30, 20, &[0, 0, 0, 255].repeat(600)).unwrap();
        let top = |whole: bool| holes(&tall, &Extra { source: "own".into(), pic: black.clone(), whole, ..Default::default() }).holes.iter().flatten().map(|p| p[1]).fold(f64::MIN, f64::max);
        assert!(top(false) > 60.0 && top(true) < 25.0, "{} {}", top(false), top(true));
    }

    #[test]
    fn the_picture_survives_as_text() {
        let p = grey();
        assert_eq!((p.w, p.h), (60, 40));
        assert_eq!(Pic::parse(&p.text()), Some(p.clone()));
        // große und schmale Bilder: klein genug für die Einstellungen (Texte bis 4000 Zeichen)
        for (w, h) in [(400, 300), (300, 300), (2000, 10), (3, 900), (1, 1), (2, 2)] {
            let px: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
            let p = Pic::from_rgba(w, h, &px).unwrap();
            assert!(p.text().len() < 4000, "{w}x{h}: {}", p.text().len());
            assert_eq!(Pic::parse(&p.text()), Some(p));
        }
        // Falsches aus einer fremden Datei: kein Bild, kein Absturz
        for bad in ["", "x", "3x3:", "3x3:AAAA", "99999999999x9:AA", "4294967296x4294967296:", "0x5:", "3x1:Aä", "3x1:A!", "-3x1:AA", "100x100:AA"] {
            assert_eq!(Pic::parse(bad), None, "{bad}");
        }
        assert_eq!(Pic::from_rgba(4, 4, &[0; 10]), None);
        // flaues Bild wird gestreckt, ein einfarbiges bleibt, wie es ist
        let px: Vec<u8> = (0..200).flat_map(|i| [100 + (i / 4) as u8; 3].into_iter().chain([255])).collect();
        let p = Pic::from_rgba(20, 10, &px).unwrap();
        assert_eq!((p.px[0], p.px[199]), (0, 15));
        assert!(Pic::from_rgba(5, 5, &[128, 128, 128, 255].repeat(25)).unwrap().px.iter().all(|v| *v == 8));
        // durchsichtig = weiß
        assert!(Pic::from_rgba(5, 5, &[0; 100]).unwrap().px.iter().all(|v| *v == 15));
    }

    #[test]
    fn too_many_holes_are_refused_with_a_number() {
        for p in PATTERNS {
            let o = VentOptions { width: 3000.0, height: 3000.0, size: 1.0, web: 0.3, ..opts(p) };
            let f = holes(&o, &Extra::default());
            assert!(f.holes.is_empty() && f.too_many.is_some_and(|n| n > 1e6), "{p}");
            // ganz oben erlaubt: rechnet und bleibt flott
            let o = VentOptions { width: 500.0, height: 500.0, size: 5.0, web: if p == "scales" { 2.8 } else { 1.0 }, ..opts(p) };
            let t = std::time::Instant::now();
            let n = holes(&o, &Extra { source: "wave".into(), ..Default::default() }).holes.len();
            println!("{p}: {n} holes in {:?}", t.elapsed());
            assert!(n > 3000 && n <= MAX_HOLES, "{p}: {n}");
            assert!(t.elapsed().as_secs_f64() < 5.0, "{p}: {:?}", t.elapsed());
        }
        // kein Platz: leer statt Absturz
        for p in PATTERNS {
            assert!(holes(&VentOptions { margin: 100.0, ..opts(p) }, &Extra::default()).holes.is_empty());
        }
    }

    #[test]
    fn the_plate_around_it_is_the_same() {
        let o = opts("star");
        let f = holes(&o, &Extra::default());
        let n = f.holes.len();
        let r = vent_with(&o, f.holes);
        let old = vent(&opts("round"));
        assert_eq!((r.outline, r.mounts), (old.outline, old.mounts));
        assert_eq!(r.holes.len(), n, "nothing more is dropped at the mounting holes");
        assert!(r.open_area > 10.0 && r.open_area < 60.0 && r.warnings.is_empty(), "{} {:?}", r.open_area, r.warnings);
        let v = holes(&opts("voronoi"), &Extra::default()).holes;
        let n = v.len();
        assert_eq!(vent_with(&opts("voronoi"), v).holes.len(), n);
    }
    #[test]
    fn every_other_plate_shape_works_too() {
        for shape in crate::contours::ALL {
            for pattern in PATTERNS {
                let o = VentOptions { shape: shape.into(), width: 150.0, height: 140.0, mount_inset: 8.0, ..opts(pattern) };
                let e = if pattern == "image" { Extra { source: "fade".into(), ..Default::default() } } else { Extra::default() };
                let f = sound(&o, &e);
                assert!(f.holes.len() > 25, "{shape} {pattern}: {}", f.holes.len());
            }
        }
    }
}
