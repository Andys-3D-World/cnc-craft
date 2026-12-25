//! 3D-FRÄSEN aus einem STL-Modell (Schild mit Relief, Schale, Freiform)
//!
//!  1. STL lesen (binär oder Text) und aufs Bett legen: Lage, Größe, Modellhöhe – Oberkante = Z 0
//!  2. Raster über XY: jedes Feld kennt die Dreiecke darüber (schnelle Suche)
//!  3. Drop-Cutter: den Fräser über (x, y) von oben absenken, bis er das Modell berührt.
//!     Kugelfräser: Kugel gegen Fläche, Kante und Ecke · Schaftfräser: flache Scheibe.
//!     Andere Arten (Radius, V …) rechnen wie ein Schaftfräser: das lässt eher etwas stehen, fräst nie zu tief.
//!  4. Schruppen: Z-Schichten. In jeder Schicht darf der Fräser überall hin, wo die Drop-Cutter-Höhe
//!     (mit Aufmaß) unter der Schicht liegt. Diese Fläche wird in Ringen ausgeräumt (Abstandsfeld).
//!  5. Schlichten: Zeilen in X und/oder Y, Punkte auf geraden Stücken ausgedünnt.
//!
//! Alles auf allen Kernen (rayon), abbrechbar, mit Fortschritt. Ergebnis: Bahnen mit XYZ (der G-Code
//! entsteht im Frontend, src/cam3d.ts – dort sitzen Werkzeugwechsel, Drehzahl und Vorschub).

use rayon::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "cam3dwater.rs"]
mod water;
#[path = "cam3dmore.rs"]
mod more;
#[path = "cam3dcut.rs"]
mod cut;
#[allow(unused_imports)] // nur das Programm ohne Tauri holt den Umriss in die Zeichnung
pub use cut::{outline, Ring};

pub type Tri = [[f64; 3]; 3];
type P2 = [f64; 2];
type P3 = [f64; 3];

const CANCELLED: &str = "cancelled";

// =====================================================================
// 1. STL EINLESEN
// =====================================================================

pub fn parse_stl(data: &[u8]) -> Result<Vec<Tri>, String> {
    if data.len() < 15 {
        return Err("STL file too small".into());
    }
    let mut binary = false;
    if data.len() >= 84 {
        let count = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
        let expected = count.saturating_mul(50).saturating_add(84);
        // exakt passende Größe = sicher binär (auch wenn der Kopf mit "solid" beginnt)
        if expected == data.len() || (count > 0 && expected < data.len() && !starts_with_solid(data)) {
            binary = true;
        }
    }
    let tris: Vec<Tri> = if binary { parse_binary(data) } else { parse_ascii(data) }
        .into_iter()
        .filter(|t| t.iter().all(|p| p.iter().all(|v| v.is_finite())))
        .collect();
    if tris.is_empty() {
        return Err("STL file has no triangles".into());
    }
    Ok(tris)
}

fn starts_with_solid(data: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&data[..data.len().min(300)]).to_ascii_lowercase();
    let head = head.trim_start();
    head.starts_with("solid") && head.contains("facet")
}

fn parse_binary(data: &[u8]) -> Vec<Tri> {
    let declared = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
    let count = declared.min((data.len() - 84) / 50);
    let f = |o: usize| f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f64;
    (0..count)
        .map(|i| {
            // 12 Bytes Normale überspringen, dann 3 Eckpunkte à 3 Floats
            let o = 84 + i * 50 + 12;
            let v = |k: usize| [f(o + k * 12), f(o + k * 12 + 4), f(o + k * 12 + 8)];
            [v(0), v(1), v(2)]
        })
        .collect()
}

fn parse_ascii(data: &[u8]) -> Vec<Tri> {
    let text = String::from_utf8_lossy(data);
    let mut it = text.split_whitespace();
    let mut pts: Vec<P3> = Vec::new();
    while let Some(tok) = it.next() {
        if tok.eq_ignore_ascii_case("vertex") {
            let mut v = [0.0; 3];
            for c in v.iter_mut() {
                *c = it.next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(f64::NAN);
            }
            pts.push(v);
        }
    }
    pts.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

// =====================================================================
// 2. AUFS BETT LEGEN + SUCHRASTER
// =====================================================================

/// Lage auf dem Bett: linke untere Ecke (x0, y0), Größe in X/Y und Modellhöhe (alles mm).
/// Die Oberkante des Modells liegt auf Z 0 (= Material-Oberkante), der Boden auf -height.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub x0: f64,
    pub y0: f64,
    pub size_x: f64,
    pub size_y: f64,
    pub height: f64,
}

pub fn place(src: &[Tri], p: &Place) -> Vec<Tri> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in src {
        for v in t {
            for a in 0..3 {
                lo[a] = lo[a].min(v[a]);
                hi[a] = hi[a].max(v[a]);
            }
        }
    }
    let k = |want: f64, a: usize| if hi[a] - lo[a] > 1e-9 { want / (hi[a] - lo[a]) } else { 1.0 };
    let (kx, ky, kz) = (k(p.size_x, 0), k(p.size_y, 1), k(p.height, 2));
    src.iter()
        .map(|t| t.map(|v| [(v[0] - lo[0]) * kx + p.x0, (v[1] - lo[1]) * ky + p.y0, (v[2] - hi[2]) * kz]))
        .collect()
}

struct Facet {
    p: Tri,
    /// Einheits-Normale, immer nach oben gedreht (nz ≥ 0)
    n: P3,
    lo: P2,
    hi: P2,
    zmax: f64,
}

/// Modell mit Suchraster. `floor` = Boden: dort, wo kein Dreieck ist, darf der Fräser bis hierhin.
pub struct Model {
    facets: Vec<Facet>,
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    start: Vec<u32>,
    items: Vec<u32>,
    pub floor: f64,
    /// Material-Oberkante über dem Modell (Drehachse, mehrere Seiten: rundes Rohteil ragt über das Modell)
    pub top: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum Cutter {
    Flat(f64),
    Ball(f64),
    /// Konischer Fräser: Kugelspitze (Radius tip), dann Kegel mit der Steigung k = dz/dr bis zum Radius r
    Taper { tip: f64, k: f64, r: f64 },
}

impl Cutter {
    /// Kegel mit Kugelspitze; angle = ganzer Kegelwinkel in Grad (beide Seiten zusammen)
    pub fn taper(tip: f64, angle: f64, r: f64) -> Cutter {
        let half = (angle.clamp(0.5, 170.0) / 2.0).to_radians();
        Cutter::Taper { tip: tip.clamp(0.0, r), k: 1.0 / half.tan(), r }
    }
    pub fn r(self) -> f64 {
        match self {
            Cutter::Flat(r) | Cutter::Ball(r) | Cutter::Taper { r, .. } => r,
        }
    }
    fn grown(self, a: f64) -> Cutter {
        match self {
            Cutter::Flat(r) => Cutter::Flat(r + a),
            Cutter::Ball(r) => Cutter::Ball(r + a),
            Cutter::Taper { tip, k, r } => Cutter::Taper { tip: tip + a, k, r: r + a },
        }
    }
}

/// Merkzettel je Rechen-Faden: welche Dreiecke bei dieser Abfrage schon geprüft wurden
pub struct Scratch {
    seen: Vec<u32>,
    stamp: u32,
}

impl Model {
    pub fn new(tris: Vec<Tri>, floor: f64) -> Model {
        let facets: Vec<Facet> = tris
            .into_iter()
            .map(|p| {
                let u = sub(p[1], p[0]);
                let v = sub(p[2], p[0]);
                let mut n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if l > 1e-300 {
                    n = [n[0] / l, n[1] / l, n[2] / l];
                }
                if n[2] < 0.0 {
                    n = [-n[0], -n[1], -n[2]];
                }
                let lo = [p[0][0].min(p[1][0]).min(p[2][0]), p[0][1].min(p[1][1]).min(p[2][1])];
                let hi = [p[0][0].max(p[1][0]).max(p[2][0]), p[0][1].max(p[1][1]).max(p[2][1])];
                Facet { p, n, lo, hi, zmax: p[0][2].max(p[1][2]).max(p[2][2]) }
            })
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for f in &facets {
            x0 = x0.min(f.lo[0]);
            y0 = y0.min(f.lo[1]);
            x1 = x1.max(f.hi[0]);
            y1 = y1.max(f.hi[1]);
        }
        if facets.is_empty() {
            (x0, y0, x1, y1) = (0.0, 0.0, 1.0, 1.0);
        }
        let area = ((x1 - x0) * (y1 - y0)).max(1e-6);
        // etwa 2 Dreiecke je Feld, höchstens 1 Mio. Felder
        let cell = (area / (facets.len().max(1) as f64 / 2.0)).sqrt().max((area / 1e6).sqrt()).max(0.05);
        let nx = ((x1 - x0) / cell).floor() as usize + 1;
        let ny = ((y1 - y0) / cell).floor() as usize + 1;
        let span = |f: &Facet| {
            let i0 = ((f.lo[0] - x0) / cell).floor().max(0.0) as usize;
            let i1 = (((f.hi[0] - x0) / cell).floor().max(0.0) as usize).min(nx - 1);
            let j0 = ((f.lo[1] - y0) / cell).floor().max(0.0) as usize;
            let j1 = (((f.hi[1] - y0) / cell).floor().max(0.0) as usize).min(ny - 1);
            (i0.min(nx - 1), i1, j0.min(ny - 1), j1)
        };
        let mut count = vec![0u32; nx * ny + 1];
        for f in &facets {
            let (i0, i1, j0, j1) = span(f);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    count[j * nx + i + 1] += 1;
                }
            }
        }
        for k in 1..count.len() {
            count[k] += count[k - 1];
        }
        let start = count.clone();
        let mut items = vec![0u32; *count.last().unwrap() as usize];
        let mut fill = count;
        for (id, f) in facets.iter().enumerate() {
            let (i0, i1, j0, j1) = span(f);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let c = j * nx + i;
                    items[fill[c] as usize] = id as u32;
                    fill[c] += 1;
                }
            }
        }
        Model { facets, x0, y0, cell, nx, ny, start, items, floor, top: 0.0 }
    }

    pub fn scratch(&self) -> Scratch {
        Scratch { seen: vec![0; self.facets.len()], stamp: 0 }
    }

    /// Drop-Cutter: Höhe der Fräserspitze über (x, y), wenn der Fräser von oben das Modell berührt
    pub fn drop(&self, x: f64, y: f64, c: Cutter, s: &mut Scratch) -> f64 {
        let r = c.r();
        let mut best = self.floor;
        let fi = |v: f64, o: f64, n: usize| -> Option<usize> {
            let k = ((v - o) / self.cell).floor();
            if k < 0.0 {
                None
            } else {
                Some((k as usize).min(n - 1))
            }
        };
        // Bereich [x-r, x+r] × [y-r, y+r] im Suchraster
        let (Some(i1), Some(j1)) = (fi(x + r, self.x0, self.nx), fi(y + r, self.y0, self.ny)) else { return best };
        let i0 = fi(x - r, self.x0, self.nx).unwrap_or(0);
        let j0 = fi(y - r, self.y0, self.ny).unwrap_or(0);
        if i0 > i1 || j0 > j1 || x - r > self.x0 + self.nx as f64 * self.cell || y - r > self.y0 + self.ny as f64 * self.cell {
            return best;
        }
        s.stamp = s.stamp.wrapping_add(1);
        if s.stamp == 0 {
            s.seen.iter_mut().for_each(|v| *v = 0);
            s.stamp = 1;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                let c0 = j * self.nx + i;
                for &id in &self.items[self.start[c0] as usize..self.start[c0 + 1] as usize] {
                    if s.seen[id as usize] == s.stamp {
                        continue;
                    }
                    s.seen[id as usize] = s.stamp;
                    let f = &self.facets[id as usize];
                    // Spitze liegt nie höher als der höchste Punkt des Dreiecks
                    if f.zmax <= best || f.lo[0] > x + r || f.hi[0] < x - r || f.lo[1] > y + r || f.hi[1] < y - r {
                        continue;
                    }
                    let h = match c {
                        Cutter::Flat(r) => flat_tri(f, x, y, r),
                        Cutter::Ball(r) => ball_tri(f, x, y, r),
                        Cutter::Taper { tip, k, r } => taper_tri(f, x, y, tip, k, r),
                    };
                    if h > best {
                        best = h;
                    }
                }
            }
        }
        best
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Liegt (x, y) im Dreieck (von oben gesehen)?
fn inside_xy(t: &Tri, x: f64, y: f64) -> bool {
    let d = |a: P3, b: P3| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    let (d0, d1, d2) = (d(t[0], t[1]), d(t[1], t[2]), d(t[2], t[0]));
    let e = 1e-12;
    (d0 >= -e && d1 >= -e && d2 >= -e) || (d0 <= e && d1 <= e && d2 <= e)
}

fn plane_z(f: &Facet, x: f64, y: f64) -> f64 {
    let p = f.p[0];
    p[2] - (f.n[0] * (x - p[0]) + f.n[1] * (y - p[1])) / f.n[2]
}

/// Schaftfräser (flache Scheibe, Radius r) gegen ein Dreieck: Ecken, Fläche, Kanten
fn flat_tri(f: &Facet, cx: f64, cy: f64, r: f64) -> f64 {
    let mut best = f64::NEG_INFINITY;
    let r2 = r * r;
    for v in &f.p {
        if (v[0] - cx).powi(2) + (v[1] - cy).powi(2) <= r2 && v[2] > best {
            best = v[2];
        }
    }
    // Fläche: höchster Punkt der Scheibe auf der schrägen Ebene liegt am Rand, bergauf
    if f.n[2] > 1e-9 {
        let nxy = f.n[0].hypot(f.n[1]);
        let (px, py) = if nxy > 1e-12 { (cx - r * f.n[0] / nxy, cy - r * f.n[1] / nxy) } else { (cx, cy) };
        if inside_xy(&f.p, px, py) {
            best = best.max(plane_z(f, px, py));
        }
    }
    // Kanten: Stück der Kante innerhalb der Scheibe, höchstes Ende zählt
    for k in 0..3 {
        let (p, q) = (f.p[k], f.p[(k + 1) % 3]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let a = dx * dx + dy * dy;
        if a < 1e-18 {
            continue;
        }
        let (fx, fy) = (p[0] - cx, p[1] - cy);
        let b = 2.0 * (fx * dx + fy * dy);
        let c = fx * fx + fy * fy - r2;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            continue;
        }
        let sq = disc.sqrt();
        for t in [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] {
            if (0.0..=1.0).contains(&t) {
                best = best.max(p[2] + t * (q[2] - p[2]));
            }
        }
    }
    best
}

/// Kugelfräser (Radius r) gegen ein Dreieck: Höhe der Spitze (Kugelmitte − r)
fn ball_tri(f: &Facet, cx: f64, cy: f64, r: f64) -> f64 {
    let mut best = f64::NEG_INFINITY;
    let r2 = r * r;
    // Ecken
    for v in &f.p {
        let d2 = (v[0] - cx).powi(2) + (v[1] - cy).powi(2);
        if d2 <= r2 {
            best = best.max(v[2] + (r2 - d2).sqrt() - r);
        }
    }
    // Fläche: Berührpunkt = Kugelmitte − r·n
    if f.n[2] > 1e-9 {
        let (px, py) = (cx - r * f.n[0], cy - r * f.n[1]);
        if inside_xy(&f.p, px, py) {
            best = best.max(plane_z(f, px, py) + r * f.n[2] - r);
        }
    }
    // Kanten: Schnitt der Kugel mit der senkrechten Ebene durch die Kante ist ein Kreis (Radius rr)
    for k in 0..3 {
        let (p, q) = (f.p[k], f.p[(k + 1) % 3]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let l = dx.hypot(dy);
        if l < 1e-9 {
            continue;
        }
        let (ux, uy) = (dx / l, dy / l);
        let (wx, wy) = (cx - p[0], cy - p[1]);
        let sc = wx * ux + wy * uy;
        let dp = wx * uy - wy * ux;
        if dp.abs() > r {
            continue;
        }
        let rr = (r2 - dp * dp).sqrt();
        let slope = (q[2] - p[2]) / l;
        let kk = (1.0 + slope * slope).sqrt();
        // Kreis liegt auf der Geraden z = p.z + slope·s; Berührpunkt muss auf der Kante liegen
        let st = sc + rr * slope / kk;
        if (0.0..=l).contains(&st) {
            best = best.max(p[2] + slope * sc + rr * kk - r);
        }
    }
    best
}

/// Höhe der Schneide über der Spitze im Abstand d von der Mitte (Kugelspitze, dann Kegel); wächst und ist konvex
fn taper_h(d: f64, tip: f64, k: f64) -> f64 {
    // Übergang Kugel → Kegel: dort ist die Kugel so steil wie der Kegel
    let s = (1.0 + k * k).sqrt();
    let dt = tip * k / s;
    if d <= dt {
        tip - (tip * tip - d * d).max(0.0).sqrt()
    } else {
        tip - tip / s + (d - dt) * k
    }
}

/// Konischer Fräser (Kugelspitze + Kegel, Radius r oben) gegen ein Dreieck: Höhe der Spitze
fn taper_tri(f: &Facet, cx: f64, cy: f64, tip: f64, k: f64, r: f64) -> f64 {
    let mut best = f64::NEG_INFINITY;
    let r2 = r * r;
    for v in &f.p {
        let d2 = (v[0] - cx).powi(2) + (v[1] - cy).powi(2);
        if d2 <= r2 {
            best = best.max(v[2] - taper_h(d2.sqrt(), tip, k));
        }
    }
    // Fläche: Berührpunkt bergauf dort, wo die Schneide so steil ist wie die Fläche – sonst am Rand
    if f.n[2] > 1e-9 {
        let nxy = f.n[0].hypot(f.n[1]);
        let g = nxy / f.n[2];
        let d = if g > k { r } else { (tip * g / (1.0 + g * g).sqrt()).min(r) };
        let (px, py) = if nxy > 1e-12 { (cx - d * f.n[0] / nxy, cy - d * f.n[1] / nxy) } else { (cx, cy) };
        if inside_xy(&f.p, px, py) {
            best = best.max(plane_z(f, px, py) - taper_h(d, tip, k));
        }
    }
    // Kanten: z(t) − h(Abstand) ist entlang der Kante konkav → Höchstwert durch Eingrenzen
    for e in 0..3 {
        let (p, q) = (f.p[e], f.p[(e + 1) % 3]);
        if p[2].max(q[2]) <= best {
            continue;
        }
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let a = dx * dx + dy * dy;
        if a < 1e-18 {
            continue;
        }
        let (fx, fy) = (p[0] - cx, p[1] - cy);
        let b = 2.0 * (fx * dx + fy * dy);
        let c = fx * fx + fy * fy - r2;
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            continue;
        }
        let sq = disc.sqrt();
        let (mut lo, mut hi) = (((-b - sq) / (2.0 * a)).max(0.0), ((-b + sq) / (2.0 * a)).min(1.0));
        if lo > hi {
            continue;
        }
        let val = |t: f64| {
            let d = ((fx + t * dx).powi(2) + (fy + t * dy).powi(2)).sqrt().min(r);
            p[2] + t * (q[2] - p[2]) - taper_h(d, tip, k)
        };
        best = best.max(val(lo)).max(val(hi));
        // goldener Schnitt: bis das Stück kürzer als ein Tausendstel mm ist
        const G: f64 = 0.618_033_988_749_894_9;
        let len = a.sqrt();
        let (mut t1, mut t2) = (hi - G * (hi - lo), lo + G * (hi - lo));
        let (mut v1, mut v2) = (val(t1), val(t2));
        for _ in 0..40 {
            if (hi - lo) * len < 1e-3 {
                break;
            }
            if v1 < v2 {
                lo = t1;
                t1 = t2;
                v1 = v2;
                t2 = lo + G * (hi - lo);
                v2 = val(t2);
            } else {
                hi = t2;
                t2 = t1;
                v2 = v1;
                t1 = hi - G * (hi - lo);
                v1 = val(t1);
            }
        }
        // die Grenzen mitnehmen: an einem Knick (spitze Kegelspitze über der Kante) liegt der Höchstwert genau dort
        best = best.max(v1).max(v2).max(val(lo)).max(val(hi));
        // Lot auf die Kante: bei einem spitzen Kegel der Höchstwert
        let tn = (-b / (2.0 * a)).clamp(0.0, 1.0);
        if (fx + tn * dx).powi(2) + (fy + tn * dy).powi(2) <= r2 {
            best = best.max(val(tn));
        }
    }
    best
}

// =====================================================================
// 3. HILFEN: Höhenraster, Abstandsfeld, Konturen, Ausdünnen
// =====================================================================

/// Rasterpunkte (x0 + i·cell, y0 + j·cell); Rand (äußerster Ring) = gesperrt
struct Grid {
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    /// Raster über das Rechteck [bx0, bx1] × [by0, by1] mit einem gesperrten Ring außen herum
    fn over(b: [f64; 4], want: f64, max_cells: f64) -> Grid {
        let (w, h) = ((b[2] - b[0]).max(1e-6), (b[3] - b[1]).max(1e-6));
        let cell = want.max((w * h / max_cells).sqrt());
        let ix = (w / cell).ceil().max(1.0) as usize;
        let iy = (h / cell).ceil().max(1.0) as usize;
        // genau auf die Ränder des Rechtecks legen (Abstand leicht angepasst)
        let cell = (w / ix as f64).max(h / iy as f64);
        Grid { x0: b[0] - cell, y0: b[1] - cell, cell, nx: ix + 3, ny: iy + 3 }
    }
    fn xy(&self, i: usize, j: usize) -> P2 {
        [self.x0 + i as f64 * self.cell, self.y0 + j as f64 * self.cell]
    }
    fn border(&self, i: usize, j: usize) -> bool {
        i == 0 || j == 0 || i + 1 >= self.nx || j + 1 >= self.ny
    }
}

const BLOCKED: f64 = 1e9;

/// Drop-Cutter-Höhe an allen Rasterpunkten (parallel), Rand = gesperrt
fn height_field(m: &Model, g: &Grid, c: Cutter, add: f64, cancel: &AtomicBool, prog: &(dyn Fn(f64) + Sync)) -> Result<Vec<f64>, String> {
    let done = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<Option<Vec<f64>>> = (0..g.ny)
        .into_par_iter()
        .map_init(
            || m.scratch(),
            |s, j| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let row = (0..g.nx)
                    .map(|i| {
                        if g.border(i, j) {
                            return BLOCKED;
                        }
                        let [x, y] = g.xy(i, j);
                        m.drop(x, y, c, s) + add
                    })
                    .collect();
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d % 16 == 0 {
                    prog(d as f64 / g.ny as f64);
                }
                Some(row)
            },
        )
        .collect();
    let mut out = Vec::with_capacity(g.nx * g.ny);
    for r in rows {
        out.extend(r.ok_or(CANCELLED)?);
    }
    Ok(out)
}

/// Euklidischer Abstand (in Rasterschritten) jedes Innen-Punktes zum nächsten Außen-Punkt (Felzenszwalb)
fn distance_field(inside: &[bool], nx: usize, ny: usize) -> Vec<f64> {
    const INF: f64 = 1e20;
    let mut d: Vec<f64> = inside.iter().map(|&b| if b { INF } else { 0.0 }).collect();
    let n = nx.max(ny);
    let (mut f, mut out, mut v, mut z) = (vec![0.0; n], vec![0.0; n], vec![0usize; n], vec![0.0; n + 1]);
    for i in 0..nx {
        for j in 0..ny {
            f[j] = d[j * nx + i];
        }
        edt_1d(&f[..ny], &mut out[..ny], &mut v, &mut z);
        for j in 0..ny {
            d[j * nx + i] = out[j];
        }
    }
    for j in 0..ny {
        f[..nx].copy_from_slice(&d[j * nx..(j + 1) * nx]);
        edt_1d(&f[..nx], &mut out[..nx], &mut v, &mut z);
        d[j * nx..(j + 1) * nx].copy_from_slice(&out[..nx]);
    }
    d.iter_mut().for_each(|x| *x = x.sqrt());
    d
}

fn edt_1d(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0: ersetzen
                v[0] = q;
                z[0] = f64::NEG_INFINITY;
                z[1] = f64::INFINITY;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = f64::INFINITY;
            }
            break;
        }
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        d[q] = (q as f64 - p as f64).powi(2) + f[p];
    }
}

/// Linien gleicher Höhe (Marching Squares): geschlossene Ringe, wo das Feld `level` kreuzt.
/// `refine(a, b)`: optional genauer Kreuzungspunkt zwischen zwei Rasterpunkten (Anteil 0…1).
fn contours(field: &[f64], g: &Grid, level: f64, refine: &mut dyn FnMut(P2, P2, f64) -> f64) -> Vec<Vec<P2>> {
    let (nx, ny) = (g.nx, g.ny);
    let ins = |i: usize, j: usize| field[j * nx + i] > level;
    // Kante: waagerecht (i,j)-(i+1,j) = 2·id, senkrecht (i,j)-(i,j+1) = 2·id+1
    let h = |i: usize, j: usize| ((j * nx + i) * 2) as u64;
    let vk = |i: usize, j: usize| ((j * nx + i) * 2 + 1) as u64;
    let mut segs: Vec<(u64, u64)> = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let (b0, b1, b2, b3) = (ins(i, j), ins(i + 1, j), ins(i + 1, j + 1), ins(i, j + 1));
            let case = b0 as u8 | (b1 as u8) << 1 | (b2 as u8) << 2 | (b3 as u8) << 3;
            let (e0, e1, e2, e3) = (h(i, j), vk(i + 1, j), h(i, j + 1), vk(i, j));
            let center = || {
                (field[j * nx + i] + field[j * nx + i + 1] + field[(j + 1) * nx + i + 1] + field[(j + 1) * nx + i]) / 4.0 > level
            };
            match case {
                1 | 14 => segs.push((e3, e0)),
                2 | 13 => segs.push((e0, e1)),
                3 | 12 => segs.push((e3, e1)),
                4 | 11 => segs.push((e1, e2)),
                6 | 9 => segs.push((e0, e2)),
                7 | 8 => segs.push((e3, e2)),
                5 => {
                    if center() {
                        segs.push((e0, e1));
                        segs.push((e2, e3));
                    } else {
                        segs.push((e3, e0));
                        segs.push((e1, e2));
                    }
                }
                10 => {
                    if center() {
                        segs.push((e3, e0));
                        segs.push((e1, e2));
                    } else {
                        segs.push((e0, e1));
                        segs.push((e2, e3));
                    }
                }
                _ => {}
            }
        }
    }
    // Punkt auf einer Kante
    let mut point = |key: u64| -> P2 {
        let id = (key / 2) as usize;
        let (i, j) = (id % nx, id / nx);
        let (i2, j2) = if key % 2 == 0 { (i + 1, j) } else { (i, j + 1) };
        let (fa, fb) = (field[j * nx + i], field[j2 * nx + i2]);
        let mut t = if (fb - fa).abs() > 1e-300 { ((level - fa) / (fb - fa)).clamp(0.0, 1.0) } else { 0.5 };
        let (a, b) = (g.xy(i, j), g.xy(i2, j2));
        t = refine(a, b, t);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    // Stücke zu Ringen verketten (jede Kante gehört zu genau zwei Stücken)
    let mut at: HashMap<u64, [usize; 2]> = HashMap::with_capacity(segs.len() * 2);
    for (k, &(a, b)) in segs.iter().enumerate() {
        for key in [a, b] {
            at.entry(key).and_modify(|e| e[1] = k).or_insert([k, usize::MAX]);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut loops = Vec::new();
    let mut cache: HashMap<u64, P2> = HashMap::new();
    for s0 in 0..segs.len() {
        if used[s0] {
            continue;
        }
        used[s0] = true;
        let first = segs[s0].0;
        let mut keys = vec![first];
        let mut key = segs[s0].1;
        let mut cur = s0;
        while key != first {
            keys.push(key);
            let e = at[&key];
            let next = if e[0] == cur { e[1] } else { e[0] };
            if next == usize::MAX || used[next] {
                break;
            }
            used[next] = true;
            key = if segs[next].0 == key { segs[next].1 } else { segs[next].0 };
            cur = next;
        }
        if keys.len() >= 3 {
            loops.push(keys.iter().map(|&k| *cache.entry(k).or_insert_with(|| point(k))).collect());
        }
    }
    loops
}

/// Wert des Feldes an (x, y), bilinear zwischen den Rasterpunkten
fn sample(field: &[f64], g: &Grid, x: f64, y: f64) -> f64 {
    let fx = ((x - g.x0) / g.cell).clamp(0.0, (g.nx - 1) as f64 - 1e-9);
    let fy = ((y - g.y0) / g.cell).clamp(0.0, (g.ny - 1) as f64 - 1e-9);
    let (i, j) = (fx.floor() as usize, fy.floor() as usize);
    let (u, v) = (fx - i as f64, fy - j as f64);
    let f = |a: usize, b: usize| field[(j + b) * g.nx + i + a];
    f(0, 0) * (1.0 - u) * (1.0 - v) + f(1, 0) * u * (1.0 - v) + f(1, 1) * u * v + f(0, 1) * (1.0 - u) * v
}

/// Ring so drehen, dass die freie Fläche rechts liegt (Gleichlauf bei rechtsdrehender Spindel)
fn orient(lp: &mut [P2], field: &[f64], g: &Grid) {
    if lp.len() < 2 {
        return;
    }
    // längstes Stück nehmen (sicherer als ein winziges)
    let (mut k, mut best) = (0, 0.0);
    for i in 0..lp.len() {
        let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l > best {
            best = l;
            k = i;
        }
    }
    let (a, b) = (lp[k], lp[(k + 1) % lp.len()]);
    if best < 1e-12 {
        return;
    }
    let (mx, my) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
    let e = g.cell * 0.35;
    let (nx, ny) = (-(b[1] - a[1]) / best * e, (b[0] - a[0]) / best * e);
    let left = sample(field, g, mx + nx, my + ny) - sample(field, g, mx - nx, my - ny);
    if left > 0.0 {
        lp.reverse();
    }
}

fn seg_dist2(p: &[f64], a: &[f64], b: &[f64]) -> f64 {
    let n = p.len();
    let (mut ab2, mut t) = (0.0, 0.0);
    for k in 0..n {
        ab2 += (b[k] - a[k]).powi(2);
        t += (p[k] - a[k]) * (b[k] - a[k]);
    }
    let t = if ab2 > 1e-300 { (t / ab2).clamp(0.0, 1.0) } else { 0.0 };
    (0..n).map(|k| (p[k] - a[k] - t * (b[k] - a[k])).powi(2)).sum()
}

/// Punkte auf fast geraden Stücken weglassen (Douglas-Peucker), Abweichung höchstens `tol`
fn thin<const N: usize>(pts: &[[f64; N]], tol: f64) -> Vec<[f64; N]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    let tol2 = tol * tol;
    while let Some((a, b)) = stack.pop() {
        let (mut idx, mut dmax) = (0, tol2);
        for i in a + 1..b {
            let d = seg_dist2(&pts[i], &pts[a], &pts[b]);
            if d > dmax {
                dmax = d;
                idx = i;
            }
        }
        if idx > 0 {
            keep[idx] = true;
            stack.push((a, idx));
            stack.push((idx, b));
        }
    }
    pts.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

// =====================================================================
// 4. AUFTRAG: Schruppen + Schlichten
// =====================================================================

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ToolOp {
    /// true = Kugelfräser, sonst wie ein Schaftfräser gerechnet
    pub ball: bool,
    pub diameter: f64,
    /// Zustellung (Schruppen; beim Schlichten ohne Schruppen: Schichten von oben)
    pub step_down: f64,
    /// seitlicher Bahnabstand
    pub step_over: f64,
    /// Aufmaß (nur Schruppen)
    #[serde(default)]
    pub allowance: f64,
    /// "x", "y", "xy", "angle" oder "z" = Höhenlinien (nur Schlichten)
    #[serde(default)]
    pub dir: String,
    /// Toleranz beim Ausdünnen (mm)
    #[serde(default)]
    pub tolerance: f64,
    /// konischer Fräser: ganzer Kegelwinkel in Grad (0 = keiner) und Ø der Kugelspitze
    #[serde(default)]
    pub taper_angle: f64,
    #[serde(default)]
    pub tip_dia: f64,
    /// Winkel der Zeilen in Grad gegen X (nur Schlichten mit dir "angle")
    #[serde(default)]
    pub angle: f64,
    /// nur Rundungen, Schrägen und Wände schlichten, ebene Flächen auslassen (nur Schlichten)
    #[serde(default)]
    pub curved: bool,
    /// nach den Schichten die ebenen Flächen genau auf Maß räumen (nur Schruppen)
    #[serde(default)]
    pub flats: bool,
    /// nur Stellen schlichten, die so steil sind (Grad; 0 und 0 = alle, nur Schlichten)
    #[serde(default)]
    pub slope_min: f64,
    #[serde(default)]
    pub slope_max: f64,
    /// Restbearbeitung: nur wo dieser (größere) Fräser vorher nicht hinkam
    #[serde(default)]
    pub rest: Option<more::Shape>,
    /// adaptiv schruppen: Schleifen statt voller Breite (nur Schruppen)
    #[serde(default)]
    pub adaptive: bool,
}

impl ToolOp {
    fn cutter(&self) -> Cutter {
        let r = (self.diameter / 2.0).max(0.01);
        if self.taper_angle.is_finite() && self.taper_angle > 0.0 && self.tip_dia.is_finite() {
            Cutter::taper(self.tip_dia / 2.0, self.taper_angle, r)
        } else if self.ball {
            Cutter::Ball(r)
        } else {
            Cutter::Flat(r)
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub place: Place,
    /// Außenkante freifräsen: der Fräser darf eine Fräserbreite um das Modell herum fahren
    pub margin: bool,
    pub rough: Option<ToolOp>,
    pub finish: Option<ToolOp>,
    /// Material steht so weit über der Modell-Oberkante (mm, Drehachse von mehreren Seiten)
    #[serde(default)]
    pub stock_top: f64,
    /// tiefste erlaubte Höhe (unter der Modell-Oberkante, negativ); fehlt = Modell-Unterkante
    #[serde(default)]
    pub floor: Option<f64>,
    /// Fräsbereich [x0, y0, x1, y1]; fehlt = Lage des Modells
    #[serde(default)]
    pub bounds: Option<[f64; 4]>,
    /// nur diese Dreiecke fräsen (Nummern wie im Modell); leer = alles
    #[serde(default)]
    pub faces: Vec<u32>,
    /// so weit über den Rand der gewählten Flächen hinaus (mm)
    #[serde(default)]
    pub faces_more: f64,
    /// zuletzt Linien auf die geschlichtete Modellfläche gravieren (Art 2)
    #[serde(default)]
    pub engrave: Option<more::Engrave>,
    /// ganz zuletzt das Teil aus der Platte schneiden (Art 3)
    #[serde(default)]
    pub cutout: Option<cut::Cutout>,
}

/// Eine zusammenhängende Bahn im Vorschub. kind 0 = Schruppen, 1 = Schlichten.
/// top: bis zu dieser Höhe kann über dem Startpunkt noch Material stehen (Eintauchen von dort aus).
#[derive(Debug, Clone)]
pub struct Path {
    pub kind: u32,
    pub layer: u32,
    pub top: f64,
    pub pts: Vec<P3>,
}

pub type Progress<'a> = &'a (dyn Fn(f64, &str) + Sync);

pub fn compute(src: &[Tri], job: &Job, cancel: &AtomicBool, prog: Progress) -> Result<Vec<Path>, String> {
    let p = &job.place;
    for v in [p.size_x, p.size_y, p.height] {
        if !(v.is_finite() && v > 0.0) {
            return Err("invalid model size".into());
        }
    }
    let mut model = Model::new(place(src, p), job.floor.filter(|f| f.is_finite() && *f < 0.0).unwrap_or(-p.height));
    model.top = if job.stock_top.is_finite() { job.stock_top.max(0.0) } else { 0.0 };
    let bounds = job.bounds.filter(|b| b.iter().all(|v| v.is_finite()) && b[2] > b[0] && b[3] > b[1])
        .unwrap_or([p.x0, p.y0, p.x0 + p.size_x, p.y0 + p.size_y]);
    let mut out = Vec::new();
    let both = job.rough.is_some() && job.finish.is_some();
    // gewählte Flächen: nur über ihnen fräsen; das Schruppen räumt mindestens so weit wie der Schlicht-Fräser braucht
    let radius = |o: &Option<ToolOp>| o.as_ref().map(|o| o.cutter().r());
    let more = if job.faces_more.is_finite() { job.faces_more.clamp(0.0, 1000.0) } else { 0.0 };
    let reach = |o: &ToolOp, plus: f64| -> Result<Option<Zone>, String> {
        if job.faces.is_empty() {
            return Ok(None);
        }
        let r = o.cutter().r();
        let b = if job.margin { expand(bounds, r) } else { bounds };
        let z = face_zone(&model, &job.faces, b, r, more + plus);
        if z.ok.iter().any(|v| *v) {
            Ok(Some(z))
        } else {
            Err("no area".into())
        }
    };
    if let Some(r) = &job.rough {
        check(r)?;
        let plus = match (radius(&job.finish), radius(&job.rough)) {
            (Some(f), Some(r)) => (f - r).max(0.0),
            _ => 0.0,
        };
        let w = if both { 0.6 } else { 1.0 };
        let zone = reach(r, plus)?;
        let (b, margin) = zone.as_ref().map(|z| (z.area, false)).unwrap_or((bounds, job.margin));
        out.extend(rough(&model, b, margin, r, zone.as_ref(), cancel, &|f, s| prog(f * w, s))?);
        if r.flats {
            out.extend(flats(&model, b, margin, r, zone.as_ref(), cancel)?);
        }
    }
    if let Some(f) = &job.finish {
        check(f)?;
        let w0 = if both { 0.6 } else { 0.0 };
        let mut zone = reach(f, 0.0)?;
        let (b, margin) = zone.as_ref().map(|z| (z.area, false)).unwrap_or((bounds, job.margin));
        if f.curved {
            let c = curved_zone(&model, b, if margin { f.cutter().r() } else { 0.0 }, job.margin, f.cutter().r());
            zone = Some(match zone {
                Some(z) => z.and(&c),
                None => c,
            });
        }
        // nur ein Neigungsbereich / nur Reste nach einem größeren Fräser
        let pad = if margin { f.cutter().r() } else { 0.0 };
        if let Some((lo, hi)) = more::slope_range(f)? {
            let c = more::slope_zone(&model, expand(b, pad), f.cutter(), lo, hi, cancel)?;
            zone = Some(match zone {
                Some(z) => z.and(&c),
                None => c,
            });
        }
        if let Some(p) = f.rest.as_ref().filter(|p| p.ok()) {
            let tol = if f.tolerance > 0.0 { f.tolerance.clamp(0.001, 1.0) } else { 0.01 };
            let c = more::rest_zone(&model, expand(b, pad), f.cutter(), p.cutter(), (3.0 * tol).max(0.05), cancel)?;
            zone = Some(match zone {
                Some(z) => z.and(&c),
                None => c,
            });
        }
        if f.dir == "z" {
            // steile Stellen in Höhenlinien, flache in Zeilen. Ohne Schruppen stünde an der Wand noch das ganze Material
            let Some(ro) = &job.rough else { return Err("waterline needs roughing".into()) };
            let (lines, flat) = water::waterline(&model, b, margin, f, ro, zone.as_ref(), cancel, &|x| prog(w0 + x * 0.6 * (1.0 - w0), "finish"))?;
            out.extend(lines);
            if flat.ok.iter().any(|v| *v) {
                let rows = ToolOp { dir: "x".into(), ..f.clone() };
                out.extend(finish(&model, b, margin, &rows, Some(ro), Some(&flat), cancel, &|x, s| prog(w0 + (0.6 + x * 0.4) * (1.0 - w0), s))?);
            }
        } else {
            out.extend(finish(&model, b, margin, f, job.rough.as_ref(), zone.as_ref(), cancel, &|x, s| prog(w0 + x * (1.0 - w0), s))?);
        }
    }
    if let Some(e) = &job.engrave {
        // Gravieren geht von der fertigen Fläche aus: nur nach Schlichten überall (sonst stünde dort noch Material)
        let full = job.finish.as_ref().is_some_and(|f| {
            job.faces.is_empty() && !f.curved && f.dir != "pencil" && f.rest.is_none() && more::slope_range(f).ok().flatten().is_none()
        });
        if !full {
            return Err("engrave needs finishing everywhere".into());
        }
        out.extend(more::engrave(&model, e, cancel)?);
    }
    if let Some(c) = &job.cutout {
        prog(1.0, "cut");
        out.extend(cut::cut(&mut model, p, c, cancel)?);
    }
    prog(1.0, "done");
    Ok(out)
}

// ---------------------------------------------------------------------
// Bereiche: gewählte Flächen, Rundungen, ebene Flächen (von oben gesehen)
// ---------------------------------------------------------------------

/// ab hier zählt eine Fläche als waagerecht
const FLAT_NZ: f64 = 1.0 - 1e-6;
const NO_FACET: u32 = u32::MAX;

/// Wo der Fräser mit seiner Mitte hin darf
pub struct Zone {
    g: Grid,
    ok: Vec<bool>,
    /// Rechteck, in dem der Bereich liegt
    area: [f64; 4],
}
impl Zone {
    fn at(&self, x: f64, y: f64) -> bool {
        let (i, j) = (((x - self.g.x0) / self.g.cell).round(), ((y - self.g.y0) / self.g.cell).round());
        i >= 0.0 && j >= 0.0 && (i as usize) < self.g.nx && (j as usize) < self.g.ny && self.ok[j as usize * self.g.nx + i as usize]
    }
    /// beides zugleich
    fn and(mut self, o: &Zone) -> Zone {
        for j in 0..self.g.ny {
            for i in 0..self.g.nx {
                let [x, y] = self.g.xy(i, j);
                let k = j * self.g.nx + i;
                self.ok[k] = self.ok[k] && o.at(x, y);
            }
        }
        self
    }
}
/// Bereich um `by` mm größer machen
fn dilate(ok: &[bool], g: &Grid, by: f64) -> Vec<bool> {
    if by <= 0.0 {
        return ok.to_vec();
    }
    let out: Vec<bool> = ok.iter().map(|v| !v).collect();
    distance_field(&out, g.nx, g.ny).iter().map(|d| d * g.cell <= by + 1e-9).collect()
}
/// Von oben gesehen: welches Dreieck liegt an jedem Rasterpunkt ganz oben, und wie hoch
fn top_map(m: &Model, g: &Grid) -> (Vec<u32>, Vec<f64>) {
    let (mut id, mut z) = (vec![NO_FACET; g.nx * g.ny], vec![f64::NEG_INFINITY; g.nx * g.ny]);
    for (k, f) in m.facets.iter().enumerate() {
        if f.n[2] < 1e-9 {
            continue;
        }
        let zmin = f.p[0][2].min(f.p[1][2]).min(f.p[2][2]);
        let j0 = ((f.lo[1] - g.y0) / g.cell - 1e-9).ceil().max(0.0) as usize;
        let j1 = ((f.hi[1] - g.y0) / g.cell + 1e-9).floor();
        if j1 < 0.0 {
            continue;
        }
        for j in j0..=(j1 as usize).min(g.ny - 1) {
            let y = g.y0 + j as f64 * g.cell;
            // Stück des Dreiecks auf dieser Zeile
            let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
            for e in 0..3 {
                let (p, q) = (f.p[e], f.p[(e + 1) % 3]);
                let (lo, hi) = (p[1].min(q[1]), p[1].max(q[1]));
                if y < lo - 1e-9 || y > hi + 1e-9 {
                    continue;
                }
                if hi - lo < 1e-9 {
                    a = a.min(p[0].min(q[0]));
                    b = b.max(p[0].max(q[0]));
                } else {
                    let x = p[0] + (q[0] - p[0]) * ((y - p[1]) / (q[1] - p[1])).clamp(0.0, 1.0);
                    a = a.min(x);
                    b = b.max(x);
                }
            }
            let i0 = ((a - g.x0) / g.cell - 1e-6).ceil().max(0.0);
            let i1 = ((b - g.x0) / g.cell + 1e-6).floor();
            if !(i0.is_finite() && i1 >= i0) {
                continue;
            }
            for i in i0 as usize..=(i1 as usize).min(g.nx - 1) {
                let h = plane_z(f, g.x0 + i as f64 * g.cell, y).clamp(zmin, f.zmax);
                let c = j * g.nx + i;
                if h > z[c] {
                    z[c] = h;
                    id[c] = k as u32;
                }
            }
        }
    }
    (id, z)
}
/// Rasterweite der Bereiche: fein genug für den Fräser
fn zone_cell(r: f64) -> f64 {
    (r / 8.0).clamp(0.05, 0.4)
}
/// Bereich über den gewählten Flächen; steile Wände: ein Streifen so breit wie der Fräser auf beiden Seiten
fn face_zone(m: &Model, faces: &[u32], b: [f64; 4], r: f64, more: f64) -> Zone {
    let mut want = vec![false; m.facets.len()];
    for &f in faces {
        if let Some(w) = want.get_mut(f as usize) {
            *w = true;
        }
    }
    // Rechteck um die Auswahl (nie über den Fräsbereich hinaus)
    let mut a = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for (f, _) in m.facets.iter().zip(&want).filter(|x| *x.1) {
        a = [a[0].min(f.lo[0]), a[1].min(f.lo[1]), a[2].max(f.hi[0]), a[3].max(f.hi[1])];
    }
    let a = expand(a, more + r + 0.5);
    let area = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if !(area[2] > area[0] && area[3] > area[1]) {
        return Zone { g: Grid::over(b, 1e9, 4.0), ok: vec![false; 16], area: b };
    }
    let g = Grid::over(area, zone_cell(r), 2e6);
    let (id, _) = top_map(m, &g);
    let flat: Vec<bool> = id.iter().map(|&k| k != NO_FACET && want[k as usize]).collect();
    let mut wall = vec![false; g.nx * g.ny];
    for (f, _) in m.facets.iter().zip(&want).filter(|x| *x.1 && x.0.n[2] < 0.2) {
        for e in 0..3 {
            let (p, q) = (f.p[e], f.p[(e + 1) % 3]);
            let n = ((q[0] - p[0]).hypot(q[1] - p[1]) / g.cell).ceil().max(1.0) as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let (i, j) = (((p[0] + (q[0] - p[0]) * t - g.x0) / g.cell).round(), ((p[1] + (q[1] - p[1]) * t - g.y0) / g.cell).round());
                if i >= 0.0 && j >= 0.0 && (i as usize) < g.nx && (j as usize) < g.ny {
                    wall[j as usize * g.nx + i as usize] = true;
                }
            }
        }
    }
    let mut ok = dilate(&flat, &g, more);
    if wall.iter().any(|v| *v) {
        for (o, w) in ok.iter_mut().zip(dilate(&wall, &g, more + r + 0.1)) {
            *o |= w;
        }
    }
    // der äußere Ring des Rasters liegt schon außerhalb
    for j in 0..g.ny {
        for i in 0..g.nx {
            if g.border(i, j) {
                ok[j * g.nx + i] = false;
            }
        }
    }
    Zone { g, ok, area }
}
/// Alles, was nicht eben ist (Rundungen, Schrägen, Wände), um den Fräserradius größer.
/// out: so weit fährt der Fräser über `b` hinaus; walls_out: zählt die Außenwand des Modells mit
fn curved_zone(m: &Model, b: [f64; 4], out: f64, walls_out: bool, r: f64) -> Zone {
    let area = expand(b, out);
    let g = Grid::over(area, zone_cell(r), 2e6);
    let (id, z) = top_map(m, &g);
    let h = |k: usize| if id[k] == NO_FACET { m.floor } else { z[k] };
    let inner = |i: usize, j: usize| {
        let [x, y] = g.xy(i, j);
        x > b[0] + 1e-9 && x < b[2] - 1e-9 && y > b[1] + 1e-9 && y < b[3] - 1e-9
    };
    let step = (g.cell * 0.5).max(0.05);
    let mut ok = vec![false; g.nx * g.ny];
    for j in 0..g.ny {
        for i in 0..g.nx {
            let k = j * g.nx + i;
            if id[k] != NO_FACET && m.facets[id[k] as usize].n[2] < FLAT_NZ {
                ok[k] = true;
                continue;
            }
            // Sprung zum Nachbarn = Wand
            for (di, dj) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (a, c) = (i as i32 + di, j as i32 + dj);
                if a < 0 || c < 0 || a as usize >= g.nx || c as usize >= g.ny {
                    continue;
                }
                let (a, c) = (a as usize, c as usize);
                let q = c * g.nx + a;
                if !walls_out && ((id[q] == NO_FACET && !inner(a, c)) || (id[k] == NO_FACET && !inner(i, j))) {
                    continue;
                }
                if (h(q) - h(k)).abs() > step {
                    ok[k] = true;
                    break;
                }
            }
        }
    }
    let ok = dilate(&ok, &g, r + g.cell);
    Zone { g, ok, area }
}

/// Raster fürs Ausräumen (Schruppen und ebene Flächen gleich)
fn clear_grid(bounds: [f64; 4], margin: bool, r: f64, s: f64) -> Grid {
    let b = if margin { expand(bounds, r) } else { bounds };
    Grid::over(b, (s / 4.0).min(r / 4.0).max(0.05), 3e6)
}
/// Ringe zum Ausräumen einer Fläche: Rand (Feld f0 = 0, mit refine genau), dann nach innen im Abstand s
fn area_rings(g: &Grid, f0: &[f64], inside: &[bool], s: f64, refine: &mut dyn FnMut(P2, P2, f64) -> f64) -> Vec<Vec<P2>> {
    let mut rings: Vec<Vec<P2>> = Vec::new();
    for mut lp in contours(f0, g, 0.0, refine) {
        orient(&mut lp, f0, g);
        rings.push(lp);
    }
    // weitere Ringe nach innen im Abstand s
    let dist: Vec<f64> = distance_field(inside, g.nx, g.ny).iter().map(|v| v * g.cell).collect();
    let dmax = dist.iter().cloned().fold(0.0, f64::max);
    let mut lvl = s + 0.5 * g.cell;
    while lvl < dmax {
        for mut lp in contours(&dist, g, lvl, &mut |_, _, t| t) {
            orient(&mut lp, &dist, g);
            rings.push(lp);
        }
        lvl += s;
    }
    rings
        .into_iter()
        .map(|mut lp| {
            lp.push(lp[0]);
            let mut t = thin(&lp, (g.cell * 0.2).min(0.02));
            t.pop();
            t
        })
        .filter(|lp| lp.len() >= 2)
        .collect()
}

/// höchstens so viele verschiedene Höhen ebener Flächen (die größten)
const MAX_FLATS: usize = 120;

/// EBENE FLÄCHEN nach dem Schruppen mit demselben Werkzeug genau auf Maß räumen (dort bleibt sonst das Aufmaß stehen)
pub fn flats(m: &Model, bounds: [f64; 4], margin: bool, op: &ToolOp, zone: Option<&Zone>, cancel: &AtomicBool) -> Result<Vec<Path>, String> {
    let r = op.cutter().r();
    let a = op.allowance.max(0.0);
    let s = op.step_over.min(0.9 * r).max(0.01);
    let g = clear_grid(bounds, margin, r, s);
    // eine Spur dicker gerechnet: so weit darf eine Bahn abweichen (Ausdünnen, gerade Stücke um eine Ecke)
    let c = op.cutter().grown(0.025 + g.cell * g.cell / (8.0 * r));
    let d = height_field(m, &g, c, 0.0, cancel, &|_| {})?;
    let (id, z) = top_map(m, &g);
    // Höhe der ebenen Fläche an jedem Rasterpunkt (NaN = keine)
    let flat: Vec<f64> = (0..g.nx * g.ny)
        .map(|k| {
            let [x, y] = g.xy(k % g.nx, k / g.nx);
            if g.border(k % g.nx, k / g.nx) || zone.is_some_and(|q| !q.at(x, y)) {
                f64::NAN
            } else if id[k] == NO_FACET {
                m.floor
            } else if m.facets[id[k] as usize].n[2] >= FLAT_NZ && z[k] >= m.floor - 1e-9 {
                z[k]
            } else {
                f64::NAN
            }
        })
        .collect();
    // gleiche Höhen zusammenfassen: Höhe in Tausendstel → Anzahl Punkte
    let mut count: HashMap<i64, usize> = HashMap::new();
    let key = |v: f64| (v * 200.0).round() as i64;
    for &v in flat.iter().filter(|v| v.is_finite()) {
        *count.entry(key(v)).or_insert(0) += 1;
    }
    let min = (0.25 * r * r / (g.cell * g.cell)).max(1.0) as usize;
    let mut list: Vec<(i64, usize)> = count.into_iter().filter(|x| x.1 >= min).collect();
    list.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    list.truncate(MAX_FLATS);
    list.sort_by(|x, y| y.0.cmp(&x.0));
    let zs = layers(m.top, op.step_down, m.floor + a);
    let mut sc = m.scratch();
    let mut out = Vec::new();
    for (n, &(kk, _)) in list.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        // die genaue Höhe: die höchste dieser Gruppe (nie ins Modell)
        let h = flat.iter().copied().filter(|v| v.is_finite() && key(*v) == kk).fold(f64::NEG_INFINITY, f64::max);
        if h >= m.top - 1e-6 {
            continue;
        }
        let inside: Vec<bool> = flat.iter().zip(&d).map(|(v, d)| v.is_finite() && key(*v) == kk && *d <= h + 1e-6).collect();
        if !inside.iter().any(|b| *b) {
            continue;
        }
        let f0: Vec<f64> = inside.iter().map(|&b| if b { 1.0 } else { -1.0 }).collect();
        let mut refine = |pa: P2, pb: P2, t: f64| -> f64 {
            let ok = |u: f64, sc: &mut Scratch| m.drop(pa[0] + (pb[0] - pa[0]) * u, pa[1] + (pb[1] - pa[1]) * u, c, sc) <= h + 1e-6;
            let a_in = ok(0.0, &mut sc);
            let (mut lo, mut hi) = (0.0, 1.0);
            if a_in == ok(1.0, &mut sc) {
                // Rand der Fläche ohne Wand: auf dem letzten Punkt der Fläche bleiben
                return if t > 0.0 && sample(&f0, &g, pa[0], pa[1]) > 0.0 { 0.0 } else { 1.0 };
            }
            for _ in 0..10 {
                let mid = (lo + hi) / 2.0;
                if ok(mid, &mut sc) == a_in {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if a_in {
                lo
            } else {
                hi
            }
        };
        let rings = area_rings(&g, &f0, &inside, s, &mut refine);
        let dl: Vec<f64> = inside.iter().map(|&b| if b { h } else { BLOCKED }).collect();
        // darüber steht nach dem Schruppen höchstens noch Material bis zur letzten Schicht über dem Aufmaß
        let top = zs.iter().copied().filter(|q| *q >= h + a - 1e-6).fold(m.top, f64::min);
        out.extend(link(rings, &dl, &g, h, top, 10_000 + n as u32));
    }
    Ok(out)
}

fn expand(b: [f64; 4], m: f64) -> [f64; 4] {
    [b[0] - m, b[1] - m, b[2] + m, b[3] + m]
}

fn check(op: &ToolOp) -> Result<(), String> {
    for v in [op.diameter, op.step_over] {
        if !(v.is_finite() && v > 0.0) {
            return Err("invalid tool settings".into());
        }
    }
    Ok(())
}

/// Schrupp-Schichten von der Material-Oberkante (top) nach unten bis zum Boden (+ Aufmaß)
fn layers(top: f64, step: f64, bottom: f64) -> Vec<f64> {
    let mut zs = Vec::new();
    if bottom >= top - 1e-6 {
        return zs;
    }
    let step = step.max(0.05);
    let mut z = top - step;
    while z > bottom + 1e-6 {
        zs.push(z);
        z -= step;
    }
    zs.push(bottom);
    zs
}

/// SCHRUPPEN: je Schicht die erlaubte Fläche (Drop-Cutter mit Aufmaß ≤ Schicht) in Ringen ausräumen
pub fn rough(m: &Model, bounds: [f64; 4], margin: bool, op: &ToolOp, zone: Option<&Zone>, cancel: &AtomicBool, prog: Progress) -> Result<Vec<Path>, String> {
    check(op)?;
    if !(op.step_down.is_finite() && op.step_down > 0.0) {
        return Err("invalid step down".into());
    }
    let c = op.cutter();
    let r = c.r();
    let a = op.allowance.max(0.0);
    // Abstand der Ringe: höchstens 0,9 × Radius, sonst bleiben zwischen den Ringen Reste stehen
    let s = op.step_over.min(0.9 * r).max(0.01);
    let g = clear_grid(bounds, margin, r, s);
    // Aufmaß rundherum: Fräser um a dicker und a höher
    let cg = c.grown(a);
    let mut d = height_field(m, &g, cg, a, cancel, &|f| prog(f * 0.5, "rough"))?;
    if let Some(q) = zone {
        for (k, h) in d.iter_mut().enumerate() {
            let [x, y] = g.xy(k % g.nx, k / g.nx);
            if !q.at(x, y) {
                *h = BLOCKED;
            }
        }
    }
    let zs = layers(m.top, op.step_down, m.floor + a);
    // Restschruppen: wie tief der größere Fräser vorher kam
    // (und wie tief dieser hier kommt: was auch er nicht erreicht, ist kein Rest für ihn)
    let env = match op.rest.as_ref().filter(|p| p.ok()) {
        Some(p) => {
            let area = [g.x0, g.y0, g.x0 + (g.nx - 1) as f64 * g.cell, g.y0 + (g.ny - 1) as f64 * g.cell];
            Some((more::envelope(m, area, p.cutter(), a, cancel)?, more::envelope(m, area, c, a, cancel)?))
        }
        None => None,
    };
    let mut sc = m.scratch();
    let mut out = Vec::new();
    for (k, &z) in zs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        prog(0.5 + 0.5 * k as f64 / zs.len() as f64, "rough");
        // (kleine Zugabe: eine Fläche genau auf Schichthöhe gehört noch dazu)
        let mut f0: Vec<f64> = d.iter().map(|&h| z + 1e-6 - h).collect();
        let mut inside: Vec<bool> = f0.iter().map(|&v| v > 0.0).collect();
        let rest = env.as_ref().map(|(e, own)| more::rest_layer(e, own, &g, z, r));
        if let Some(rest) = &rest {
            for (k, ok) in rest.iter().enumerate() {
                if !ok {
                    inside[k] = false;
                    f0[k] = f0[k].min(-1e-3);
                }
            }
        }
        if !inside.iter().any(|&b| b) {
            continue;
        }
        // Rand der Fläche genau: Kreuzung mit dem echten Drop-Cutter nachrechnen (Halbierung)
        let mut refine = |pa: P2, pb: P2, t: f64| -> f64 {
            let ok = |u: f64, sc: &mut Scratch| m.drop(pa[0] + (pb[0] - pa[0]) * u, pa[1] + (pb[1] - pa[1]) * u, cg, sc) + a <= z + 1e-6;
            let (mut lo, mut hi) = (0.0, 1.0);
            let a_in = ok(0.0, &mut sc);
            if a_in == ok(1.0, &mut sc) {
                return t;
            }
            for _ in 0..8 {
                let mid = (lo + hi) / 2.0;
                if ok(mid, &mut sc) == a_in {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if a_in {
                lo
            } else {
                hi
            }
        };
        // Restschruppen: Das größere Werkzeug lässt Stufen stehen, höher als die Ebene darüber – wie hoch, weiß hier niemand (es
        // hängt an seiner Zustellung). Im Eilgang also nur bis über das Modell, dann mit Vorschub
        let top = if k == 0 || op.rest.is_some() { m.top } else { zs[k - 1] };
        if op.adaptive {
            // Material dieser Schicht: was der Fräser von den erlaubten Stellen aus erreicht (beim Restschruppen nur der Rest)
            let mut mat = dilate(&inside, &g, r);
            if let Some((e, own)) = &env {
                for (q, v) in mat.iter_mut().enumerate() {
                    let [x, y] = g.xy(q % g.nx, q / g.nx);
                    *v = *v && e.at(x, y) > z.max(own.at(x, y)) + 0.05;
                }
            }
            let rings = area_rings(&g, &f0, &inside, more::adaptive_ring_step(r), &mut refine);
            out.extend(more::link_open(more::adaptive_layer(&g, &inside, mat, rings, r), &d, &g, z, top, k as u32));
        } else {
            let rings = area_rings(&g, &f0, &inside, s, &mut refine);
            out.extend(link(rings, &d, &g, z, top, k as u32));
        }
    }
    Ok(out)
}

/// Ringe der Reihe nach verbinden: immer den nächstgelegenen; im Material bleiben, wo die gerade
/// Verbindung frei ist (alle umliegenden Rasterpunkte erlaubt), sonst neue Bahn (= hochfahren)
fn link(rings: Vec<Vec<P2>>, d: &[f64], g: &Grid, z: f64, top: f64, layer: u32) -> Vec<Path> {
    let free = |x: f64, y: f64| -> bool {
        let i = ((x - g.x0) / g.cell).floor();
        let j = ((y - g.y0) / g.cell).floor();
        if i < 0.0 || j < 0.0 || i as usize + 1 >= g.nx || j as usize + 1 >= g.ny {
            return false;
        }
        let (i, j) = (i as usize, j as usize);
        [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|&(a, b)| d[(j + b) * g.nx + i + a] <= z + 1e-9)
    };
    let safe = |p: P2, q: P2| -> bool {
        let l = (q[0] - p[0]).hypot(q[1] - p[1]);
        let n = (l / (g.cell * 0.5)).ceil().max(1.0) as usize;
        (1..n).all(|k| {
            let t = k as f64 / n as f64;
            free(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)
        })
    };
    let mut used = vec![false; rings.len()];
    let mut out = Vec::new();
    let mut path: Vec<P3> = Vec::new();
    let mut cur: Option<P2> = None;
    for _ in 0..rings.len() {
        let (mut bi, mut bv, mut bd) = (usize::MAX, 0, f64::INFINITY);
        for (i, lp) in rings.iter().enumerate() {
            if used[i] {
                continue;
            }
            match cur {
                None => {
                    bi = i;
                    break;
                }
                Some(c) => {
                    for (v, p) in lp.iter().enumerate() {
                        let dd = (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
                        if dd < bd {
                            bd = dd;
                            bi = i;
                            bv = v;
                        }
                    }
                }
            }
        }
        if bi == usize::MAX {
            break;
        }
        used[bi] = true;
        let lp = &rings[bi];
        let start = lp[bv];
        let joined = matches!(cur, Some(c) if safe(c, start));
        if !joined && !path.is_empty() {
            out.push(Path { kind: 0, layer, top, pts: std::mem::take(&mut path) });
        }
        for k in 0..=lp.len() {
            let p = lp[(bv + k) % lp.len()];
            path.push([p[0], p[1], z]);
        }
        cur = Some(start);
    }
    if !path.is_empty() {
        out.push(Path { kind: 0, layer, top, pts: path });
    }
    out
}

/// An steilen Stellen (Kante eines Reliefs) ändert sich die Höhe zwischen zwei Punkten stark: die gerade Verbindung
/// könnte ins Modell schneiden. Dort Zwischenpunkte nachrechnen, bis die Gerade stimmt.
fn refine_row(m: &Model, c: Cutter, sc: &mut Scratch, row: Vec<P3>, tol: f64) -> Vec<P3> {
    fn between(m: &Model, c: Cutter, sc: &mut Scratch, a: P3, b: P3, tol: f64, depth: u32, out: &mut Vec<P3>) {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if depth == 0 || (b[2] - a[2]).abs() <= 0.5 * len {
            return;
        }
        let (x, y) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let z = m.drop(x, y, c, sc);
        if (z - (a[2] + b[2]) / 2.0).abs() <= tol / 2.0 {
            return;
        }
        let mid = [x, y, z];
        between(m, c, sc, a, mid, tol, depth - 1, out);
        out.push(mid);
        between(m, c, sc, mid, b, tol, depth - 1, out);
    }
    let mut out = Vec::with_capacity(row.len());
    for w in row.windows(2) {
        out.push(w[0]);
        between(m, c, sc, w[0], w[1], tol, 6, &mut out);
    }
    if let Some(l) = row.last() {
        out.push(*l);
    }
    out
}

/// Bis hierhin kann nach dem Schruppen über (x, y) noch Material stehen
fn stock_top(m: &Model, ro: &ToolOp, x: f64, y: f64, sc: &mut Scratch) -> f64 {
    // nach dem Restschruppen stehen die Stufen des größeren Werkzeugs, wo es nichts mehr zu tun fand
    if ro.rest.is_some() {
        return m.top;
    }
    let a = ro.allowance.max(0.0);
    let d = m.drop(x, y, ro.cutter().grown(a), sc) + a;
    layers(m.top, ro.step_down, m.floor + a).into_iter().filter(|&z| z >= d - 1e-6).fold(m.top, f64::min)
}

/// SCHLICHTEN: Zeilen über das Modell, Fräser folgt der Oberfläche (Drop-Cutter).
/// Ohne Schruppen in Schichten (Zustellung) von oben, damit der Fräser nie die volle Tiefe auf einmal nimmt.
#[allow(clippy::too_many_arguments)]
pub fn finish(m: &Model, bounds: [f64; 4], margin: bool, op: &ToolOp, rough: Option<&ToolOp>, zone: Option<&Zone>, cancel: &AtomicBool, prog: Progress) -> Result<Vec<Path>, String> {
    check(op)?;
    let c = op.cutter();
    let r = c.r();
    let b = if margin { expand(bounds, r) } else { bounds };
    let s = op.step_over.max(0.01);
    let tol = if op.tolerance > 0.0 { op.tolerance.clamp(0.001, 1.0) } else { 0.01 };
    let sample = (r / 5.0).clamp(0.05, 0.5).min(s.max(0.05));
    let dirs: &[usize] = match op.dir.as_str() {
        "y" => &[1],
        "xy" => &[0, 1],
        "angle" => &[],
        d if more::is_more(d) => &[],
        _ => &[0],
    };
    let mut lines_all: Vec<(usize, Vec<Vec<P3>>)> = Vec::new();
    // Anzahl Zeilen insgesamt (für den Fortschritt)
    let total: f64 = dirs.iter().map(|&a| (if a == 0 { b[3] - b[1] } else { b[2] - b[0] } / s).ceil() + 1.0).sum::<f64>().max(1.0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    for (pass, &axis) in dirs.iter().enumerate() {
        // axis 0: Zeilen entlang X (y fest), axis 1: entlang Y
        let (a0, a1, c0, c1) = if axis == 0 { (b[0], b[2], b[1], b[3]) } else { (b[1], b[3], b[0], b[2]) };
        let nl = ((c1 - c0) / s).ceil().max(0.0) as usize + 1;
        let sl = if nl > 1 { (c1 - c0) / (nl - 1) as f64 } else { 0.0 };
        let ns = ((a1 - a0) / sample).ceil().max(1.0) as usize + 1;
        let sa = (a1 - a0) / (ns - 1) as f64;
        let at = |u: f64, v: f64| if axis == 0 { (u, v) } else { (v, u) };
        let rows: Vec<Option<Vec<P3>>> = (0..nl)
            .into_par_iter()
            .map_init(
                || m.scratch(),
                |sc, k| {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    let v = c0 + k as f64 * sl;
                    let row: Vec<P3> = (0..ns)
                        .map(|i| {
                            let (x, y) = at(a0 + i as f64 * sa, v);
                            [x, y, m.drop(x, y, c, sc)]
                        })
                        .collect();
                    let mut row = refine_row(m, c, sc, row, tol);
                    // Zickzack: jede zweite Zeile rückwärts
                    if k % 2 == 1 {
                        row.reverse();
                    }
                    // Übergang zur nächsten Zeile (quer, ebenfalls auf der Oberfläche)
                    if k + 1 < nl {
                        let u = if k % 2 == 0 { a1 } else { a0 };
                        let nlk = (sl / sample).ceil().max(1.0) as usize;
                        for q in 1..nlk {
                            let (x, y) = at(u, v + sl * q as f64 / nlk as f64);
                            row.push([x, y, m.drop(x, y, c, sc)]);
                        }
                    }
                    let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if d % 8 == 0 {
                        prog(d as f64 / total, "finish");
                    }
                    Some(row)
                },
            )
            .collect();
        let mut lines = Vec::with_capacity(rows.len());
        for r in rows {
            lines.push(r.ok_or(CANCELLED)?);
        }
        lines_all.push((pass, lines));
    }
    // neue Arten (Spirale, Strahlen, gleicher Abstand, Bleistift): einzelne Stücke statt Zeilen am Stück
    let mut sep: Option<(Vec<Vec<P3>>, bool)> = None;
    if more::is_more(&op.dir) {
        sep = Some(more::pieces(m, c, &op.dir, b, s, sample, tol, cancel, &|f| prog(f, "finish"))?);
    } else if dirs.is_empty() {
        lines_all.push((0, angled(m, c, b, s, sample, tol, op.angle, cancel, prog)?));
    }
    let mut out = Vec::new();
    // Nach dem Schruppen steht über (x, y) noch Material bis zur tiefsten Schicht, in der der Schrupp-Fräser
    // dort hin durfte (gleiche Rechnung wie beim Schruppen); kam er nie hin: bis zur Oberkante
    let mut sc = m.scratch();
    let mut rough_top = |x: f64, y: f64| -> Option<f64> { Some(stock_top(m, rough?, x, y, &mut sc)) };
    // Zeilen: alle Zeilen eines Durchgangs sind eine Bahn (mit Übergängen); neue Arten: einzelne Stücke
    let mut passes: Vec<(usize, Vec<Vec<P3>>, bool)> = lines_all.into_iter().map(|(pass, lines)| (pass, vec![lines.into_iter().flatten().collect()], false)).collect();
    if let Some((pcs, join)) = sep {
        passes.push((0, pcs, join));
    }
    for (pass, pieces, join) in passes {
        let pieces: Vec<Vec<P3>> = pieces.into_iter().filter(|p| !p.is_empty()).collect();
        if pieces.is_empty() {
            continue;
        }
        // nur im Bereich: in Stücke teilen und die nächstgelegenen verbinden
        let chains: Vec<Vec<P3>> = match zone {
            None if join => more::join_free(pieces, m, c, b, s, sample),
            None => pieces,
            Some(q) => chain(pieces.iter().flat_map(|p| runs(p, q)).collect(), m, c, q, s, sample),
        };
        // (neue Arten: einzelne Punkte weglassen; Zeilen bleiben wie bisher)
        let chains: Vec<Vec<P3>> = if more::is_more(&op.dir) { chains.into_iter().filter(|p| p.len() > 1).collect() } else { chains };
        let Some(_) = chains.first() else { continue };
        let zmin = chains.iter().flatten().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        // Schichten: mit Schruppen nur eine (die Fläche), sonst von oben in Zustellungen
        let levels: Vec<f64> = match rough {
            Some(_) => vec![f64::NEG_INFINITY],
            None if op.step_down > 0.0 => {
                let mut v = layers(m.top, op.step_down, zmin);
                if let Some(l) = v.last_mut() {
                    *l = f64::NEG_INFINITY;
                }
                v
            }
            None => vec![f64::NEG_INFINITY],
        };
        let mut prev_level = m.top;
        for (li, &lv) in levels.iter().enumerate() {
            for full in &chains {
                let pts: Vec<P3> = full.iter().map(|p| [p[0], p[1], p[2].max(lv)]).collect();
                let pts = thin(&pts, tol);
                let top = rough_top(pts[0][0], pts[0][1]).unwrap_or(prev_level).max(pts[0][2]);
                out.push(Path { kind: 1, layer: (pass * 1000 + li) as u32, top, pts });
            }
            prev_level = lv;
        }
    }
    Ok(out)
}

/// Zeilen in einem beliebigen Winkel (Grad gegen X): jede Zeile auf das Rechteck b gekürzt, Zickzack
#[allow(clippy::too_many_arguments)]
fn angled(m: &Model, c: Cutter, b: [f64; 4], s: f64, sample: f64, tol: f64, deg: f64, cancel: &AtomicBool, prog: Progress) -> Result<Vec<Vec<P3>>, String> {
    let w = if deg.is_finite() { deg } else { 0.0 }.to_radians();
    let (sn, cs) = w.sin_cos();
    // u = entlang der Zeile, v = quer dazu
    let quer = |x: f64, y: f64| -x * sn + y * cs;
    let ends = [quer(b[0], b[1]), quer(b[2], b[1]), quer(b[2], b[3]), quer(b[0], b[3])];
    let (v0, v1) = (ends.iter().copied().fold(f64::INFINITY, f64::min), ends.iter().copied().fold(f64::NEG_INFINITY, f64::max));
    let nl = ((v1 - v0) / s).ceil().max(0.0) as usize + 1;
    let sl = if nl > 1 { (v1 - v0) / (nl - 1) as f64 } else { 0.0 };
    // Anfang und Ende der Zeile k im Rechteck (schon im Zickzack gedreht)
    let line = |k: usize| -> Option<(P2, P2)> {
        let v = v0 + k as f64 * sl;
        let (ox, oy) = (-v * sn, v * cs);
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        for (o, d, lo, hi) in [(ox, cs, b[0], b[2]), (oy, sn, b[1], b[3])] {
            if d.abs() < 1e-12 {
                if o < lo - 1e-9 || o > hi + 1e-9 {
                    return None;
                }
            } else {
                let (a, z) = ((lo - o) / d, (hi - o) / d);
                t0 = t0.max(a.min(z));
                t1 = t1.min(a.max(z));
            }
        }
        if !(t1 - t0 > 1e-6) {
            return None;
        }
        let p = |t: f64| [(ox + t * cs).clamp(b[0], b[2]), (oy + t * sn).clamp(b[1], b[3])];
        Some(if k % 2 == 0 { (p(t0), p(t1)) } else { (p(t1), p(t0)) })
    };
    let done = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<Option<Vec<P3>>> = (0..nl)
        .into_par_iter()
        .map_init(
            || m.scratch(),
            |sc, k| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let Some((p, q)) = line(k) else { return Some(vec![]) };
                let mut along = |p: P2, q: P2, from: usize| -> Vec<P3> {
                    let n = ((q[0] - p[0]).hypot(q[1] - p[1]) / sample).ceil().max(1.0) as usize;
                    let row = (from..=n)
                        .map(|i| {
                            let t = i as f64 / n as f64;
                            let (x, y) = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
                            [x, y, m.drop(x, y, c, sc)]
                        })
                        .collect();
                    refine_row(m, c, sc, row, tol)
                };
                let mut row = along(p, q, 0);
                if let Some((n, _)) = (k + 1 < nl).then(|| line(k + 1)).flatten() {
                    let l = along(q, n, 1);
                    row.extend(l);
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d % 8 == 0 {
                    prog(d as f64 / nl as f64, "finish");
                }
                Some(row)
            },
        )
        .collect();
    rows.into_iter().map(|r| r.ok_or_else(|| CANCELLED.to_string())).collect()
}
/// Bahn am Rand des Bereichs teilen
fn runs(full: &[P3], z: &Zone) -> Vec<Vec<P3>> {
    let mut out: Vec<Vec<P3>> = Vec::new();
    let mut cur: Vec<P3> = Vec::new();
    for p in full {
        if z.at(p[0], p[1]) {
            cur.push(*p);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    out.push(cur);
    out.retain(|r| r.len() > 1);
    out
}
/// Stücke in kurzer Reihenfolge; wo das nächste gleich nebenan anfängt, auf der Oberfläche weiterfahren statt abheben
fn chain(mut runs: Vec<Vec<P3>>, m: &Model, c: Cutter, z: &Zone, s: f64, sample: f64) -> Vec<Vec<P3>> {
    const GREEDY: usize = 6000;
    let near = 2.0 * s + 2.0 * sample;
    let mut sc = m.scratch();
    let mut out: Vec<Vec<P3>> = Vec::new();
    let greedy = runs.len() <= GREEDY;
    if !greedy {
        runs.reverse();
    }
    let d2 = |a: &P3, b: &P3| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    while !runs.is_empty() {
        let next = match out.last().and_then(|r| r.last()) {
            Some(e) if greedy => {
                // nächster Anfang oder nächstes Ende
                let (mut best, mut bi, mut rev) = (f64::INFINITY, 0, false);
                for (i, r) in runs.iter().enumerate() {
                    for (p, back) in [(&r[0], false), (&r[r.len() - 1], true)] {
                        let d = d2(e, p);
                        if d < best - 1e-12 {
                            (best, bi, rev) = (d, i, back);
                        }
                    }
                }
                let mut r = runs.remove(bi);
                if rev {
                    r.reverse();
                }
                r
            }
            _ if greedy => runs.remove(0),
            _ => runs.pop().unwrap(),
        };
        let join = out.last().and_then(|r| r.last()).copied().and_then(|e| {
            let l = d2(&e, &next[0]).sqrt();
            if l > near {
                return None;
            }
            let n = (l / sample).ceil().max(1.0) as usize;
            let mut mid = Vec::new();
            for k in 1..n {
                let t = k as f64 / n as f64;
                let (x, y) = (e[0] + (next[0][0] - e[0]) * t, e[1] + (next[0][1] - e[1]) * t);
                if !z.at(x, y) {
                    return None;
                }
                mid.push([x, y, m.drop(x, y, c, &mut sc)]);
            }
            Some(mid)
        });
        match (join, out.last_mut()) {
            (Some(mid), Some(l)) => {
                // der Übergang selbst: an steilen Stellen genau
                let mut part = vec![*l.last().unwrap()];
                part.extend(mid);
                part.push(next[0]);
                let part = refine_row(m, c, &mut sc, part, 0.01);
                l.extend(&part[1..]);
                l.extend(&next[1..]);
            }
            _ => out.push(next),
        }
    }
    out
}

// =====================================================================
// 5. DREHACHSE RUNDUM: Höhenfeld um die X-Achse
// =====================================================================

/// Rundum-Fräsen (4. Achse gleichzeitig): Das Modell liegt mit seiner Längsachse auf der X-Achse (y = z = 0).
/// Für jeden Drehwinkel wird das Modell gedreht und der Fräser über (x, 0) von oben abgesenkt.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RotaryJob {
    pub ball: bool,
    pub diameter: f64,
    /// Aufmaß (Schruppen): Fräser um so viel dicker und höher
    #[serde(default)]
    pub allowance: f64,
    /// Punkte entlang X: x0 + i · dx, i < nx
    pub x0: f64,
    pub dx: f64,
    pub nx: usize,
    /// Winkel: 360° / nt · j, j < nt
    pub nt: usize,
    /// tiefer als dieser Radius geht der Fräser nie (Kern, der das Teil hält)
    #[serde(default)]
    pub core: f64,
    /// konischer Fräser wie bei ToolOp
    #[serde(default)]
    pub taper_angle: f64,
    #[serde(default)]
    pub tip_dia: f64,
}

/// Radius der Fräserspitze je Winkel und X-Stelle: out[j · nx + i].
/// Drehung um +X (rechte Hand): der Fräser oben (+Z) berührt bei Winkel A die Stelle (y, z) = (sin A, cos A) · r.
pub fn rotary_field(src: &[Tri], job: &RotaryJob, cancel: &AtomicBool, prog: Progress) -> Result<Vec<f32>, String> {
    if !(job.diameter.is_finite() && job.diameter > 0.0 && job.dx.is_finite() && job.dx > 0.0 && job.x0.is_finite()) {
        return Err("invalid tool settings".into());
    }
    if job.nx == 0 || job.nt == 0 || job.nx * job.nt > 8_000_000 {
        return Err("invalid grid".into());
    }
    let a = if job.allowance.is_finite() { job.allowance.max(0.0) } else { 0.0 };
    let r = (job.diameter / 2.0).max(0.01);
    let c = if job.taper_angle.is_finite() && job.taper_angle > 0.0 && job.tip_dia.is_finite() {
        Cutter::taper(job.tip_dia / 2.0, job.taper_angle, r)
    } else if job.ball {
        Cutter::Ball(r)
    } else {
        Cutter::Flat(r)
    }
    .grown(a);
    let reach = c.r() + 1e-9;
    let core = if job.core.is_finite() { job.core.max(0.0) } else { 0.0 };
    let done = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<Option<Vec<f32>>> = (0..job.nt)
        .into_par_iter()
        .map(|j| {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let (sn, cs) = (std::f64::consts::TAU * j as f64 / job.nt as f64).sin_cos();
            // nur Dreiecke, die der Fräser über der Linie y = 0 überhaupt berühren kann
            let tris: Vec<Tri> = src
                .iter()
                .map(|t| t.map(|v| [v[0], v[1] * cs - v[2] * sn, v[1] * sn + v[2] * cs]))
                .filter(|t| {
                    let (lo, hi) = (t[0][1].min(t[1][1]).min(t[2][1]), t[0][1].max(t[1][1]).max(t[2][1]));
                    lo <= reach && hi >= -reach && t.iter().any(|v| v[2] > core)
                })
                .collect();
            let m = Model::new(tris, core);
            let mut sc = m.scratch();
            let row = (0..job.nx).map(|i| (m.drop(job.x0 + i as f64 * job.dx, 0.0, c, &mut sc) + a) as f32).collect();
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            if d % 4 == 0 {
                prog(d as f64 / job.nt as f64, "rotary");
            }
            Some(row)
        })
        .collect();
    let mut out = Vec::with_capacity(job.nx * job.nt);
    for r in rows {
        out.extend(r.ok_or(CANCELLED)?);
    }
    prog(1.0, "done");
    Ok(out)
}

/// Bahnen als Bytes fürs Frontend (alles Little-Endian):
/// u32 Anzahl, je Bahn: u32 kind, u32 layer, f32 top, u32 n, n × (f32 x, f32 y, f32 z)
pub fn encode(paths: &[Path]) -> Vec<u8> {
    let n: usize = paths.iter().map(|p| 16 + p.pts.len() * 12).sum();
    let mut v = Vec::with_capacity(4 + n);
    v.extend((paths.len() as u32).to_le_bytes());
    for p in paths {
        v.extend(p.kind.to_le_bytes());
        v.extend(p.layer.to_le_bytes());
        v.extend((p.top as f32).to_le_bytes());
        v.extend((p.pts.len() as u32).to_le_bytes());
        for q in &p.pts {
            for c in q {
                v.extend((*c as f32).to_le_bytes());
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(z: f64, s: f64) -> Vec<Tri> {
        vec![[[-s, -s, z], [s, -s, z], [s, s, z]], [[-s, -s, z], [s, s, z], [-s, s, z]]]
    }

    /// Halbkugel (Radius rs, Mitte im Ursprung) aus vielen Dreiecken
    fn hemisphere(rs: f64, nu: usize, nv: usize) -> Vec<Tri> {
        let p = |i: usize, j: usize| {
            let th = std::f64::consts::TAU * i as f64 / nu as f64;
            let ph = std::f64::consts::FRAC_PI_2 * j as f64 / nv as f64; // 0 = Äquator, π/2 = Pol
            [rs * ph.cos() * th.cos(), rs * ph.cos() * th.sin(), rs * ph.sin()]
        };
        let mut t = Vec::new();
        for i in 0..nu {
            for j in 0..nv {
                t.push([p(i, j), p(i + 1, j), p(i + 1, j + 1)]);
                t.push([p(i, j), p(i + 1, j + 1), p(i, j + 1)]);
            }
        }
        t
    }

    /// Pyramide: Grundfläche 2a × 2a auf z = 0, Spitze (0, 0, hp)
    fn pyramid(a: f64, hp: f64) -> Vec<Tri> {
        let top = [0.0, 0.0, hp];
        let c = [[-a, -a, 0.0], [a, -a, 0.0], [a, a, 0.0], [-a, a, 0.0]];
        (0..4).map(|k| [c[k], c[(k + 1) % 4], top]).collect()
    }

    /// Zylinder (Radius rc) entlang X von -len bis len
    fn cylinder(rc: f64, len: f64, n: usize) -> Vec<Tri> {
        let p = |x: f64, k: usize| {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            [x, rc * a.sin(), rc * a.cos()]
        };
        let mut t = Vec::new();
        for k in 0..n {
            t.push([p(-len, k), p(len, k), p(len, k + 1)]);
            t.push([p(-len, k), p(len, k + 1), p(-len, k + 1)]);
        }
        t
    }

    #[test]
    fn rotary_cylinder_and_direction() {
        let job = RotaryJob { ball: true, diameter: 4.0, allowance: 0.0, x0: -10.0, dx: 1.0, nx: 21, nt: 36, core: 2.0, taper_angle: 0.0, tip_dia: 0.0 };
        let stop = AtomicBool::new(false);
        let f = rotary_field(&cylinder(10.0, 30.0, 720), &job, &stop, &|_, _| {}).unwrap();
        assert_eq!(f.len(), 21 * 36);
        for v in &f {
            assert!((*v as f64 - 10.0).abs() < 0.01, "{v}");
        }
        // Würfel (Kante 4) bei y = +12: nur um A = 90° sichtbar, sonst bleibt der Fräser auf dem Kern
        let mut cube = Vec::new();
        let c = |x: f64, y: f64, z: f64| [x, 12.0 + y, z];
        for (a, b, cc, d) in [
            (c(-2., -2., -2.), c(2., -2., -2.), c(2., 2., -2.), c(-2., 2., -2.)),
            (c(-2., -2., 2.), c(2., -2., 2.), c(2., 2., 2.), c(-2., 2., 2.)),
            (c(-2., 2., -2.), c(2., 2., -2.), c(2., 2., 2.), c(-2., 2., 2.)),
            (c(-2., -2., -2.), c(2., -2., -2.), c(2., -2., 2.), c(-2., -2., 2.)),
        ] {
            cube.push([a, b, cc]);
            cube.push([a, cc, d]);
        }
        let job = RotaryJob { nx: 1, x0: 0.0, ..job };
        let f = rotary_field(&cube, &job, &stop, &|_, _| {}).unwrap();
        assert!((f[9] as f64 - 14.0).abs() < 0.01, "A=90°: {}", f[9]);
        assert!((f[27] as f64 - 2.0).abs() < 0.01, "A=270°: {}", f[27]);
        assert!((f[0] as f64 - 2.0).abs() < 0.01, "A=0°: {}", f[0]);
    }

    #[test]
    fn stock_above_model_and_floor() {
        // Rohteil 3 mm über dem Modell, Boden bei -4: Schichten beginnen oben am Rohteil
        assert_eq!(layers(3.0, 2.0, -4.0), vec![1.0, -1.0, -3.0, -4.0]);
        assert!(layers(0.0, 1.0, 0.0).is_empty());
    }

    #[test]
    fn index_side_stock_top_floor_bounds() {
        // Halbkugel (Radius 10): Rohteil 4 mm darüber, Boden 6 mm unter der Oberkante, Bereich größer als das Modell
        let mut j = job(true, true);
        j.place = Place { x0: -10.0, y0: -10.0, size_x: 20.0, size_y: 20.0, height: 10.0 };
        j.stock_top = 4.0;
        j.floor = Some(-6.0);
        j.bounds = Some([-15.0, -15.0, 15.0, 15.0]);
        let stop = AtomicBool::new(false);
        let paths = compute(&hemisphere(10.0, 64, 24), &j, &stop, &|_, _| {}).unwrap();
        let rough: Vec<&Path> = paths.iter().filter(|p| p.kind == 0).collect();
        assert!(!rough.is_empty());
        // erste Schicht oben im Rohteil (4 − 3 = 1 mm über der Modell-Oberkante), Bahn-Oberkante = Rohteil
        let z0 = rough.iter().map(|p| p.pts[0][2]).fold(f64::NEG_INFINITY, f64::max);
        assert!((z0 - 1.0).abs() < 1e-6, "{z0}");
        assert!(rough.iter().any(|p| (p.top - 4.0).abs() < 1e-6));
        // nie unter den Boden, nie außerhalb des Bereichs (+ Fräserradius)
        for p in &paths {
            for q in &p.pts {
                assert!(q[2] >= -6.0 - 1e-6, "{q:?}");
                assert!(q[0].abs() <= 15.0 + 3.0 + 1e-6 && q[1].abs() <= 15.0 + 3.0 + 1e-6, "{q:?}");
            }
        }
    }

    #[test]
    fn plane_any_cutter() {
        let m = Model::new(plane(-2.0, 50.0), -10.0);
        let mut s = m.scratch();
        for (x, y) in [(0.0, 0.0), (10.0, -7.3), (-30.0, 22.0)] {
            assert!((m.drop(x, y, Cutter::Flat(3.0), &mut s) + 2.0).abs() < 1e-9);
            assert!((m.drop(x, y, Cutter::Ball(3.0), &mut s) + 2.0).abs() < 1e-9);
        }
        // außerhalb des Modells: Boden
        assert!((m.drop(200.0, 0.0, Cutter::Ball(3.0), &mut s) + 10.0).abs() < 1e-9);
    }

    #[test]
    fn hemisphere_ball_and_flat() {
        let rs = 20.0;
        let m = Model::new(hemisphere(rs, 256, 96), -1.0);
        let mut s = m.scratch();
        // Sehnenfehler der Facetten: rs·(1−cos(Δ/2)) mit Δ = 2π/256 ≈ 0,006 mm
        let tol = 0.02;
        let r = 3.0;
        for rho in [0.0, 4.0, 9.5, 15.0, 19.0] {
            let (x, y) = (rho * 0.6, rho * 0.8);
            // Kugelfräser: Kugelmitte liegt auf einer Kugel mit Radius rs + r
            let want = ((rs + r).powi(2) - rho * rho).sqrt() - r;
            let got = m.drop(x, y, Cutter::Ball(r), &mut s);
            assert!((got - want).abs() < tol, "ball rho={rho}: {got} vs {want}");
            // Schaftfräser: oben flach (Pol unter der Scheibe), sonst nächster Scheibenrand
            let want_f = if rho <= r { rs } else { (rs * rs - (rho - r).powi(2)).sqrt() };
            let got_f = m.drop(x, y, Cutter::Flat(r), &mut s);
            assert!((got_f - want_f).abs() < tol, "flat rho={rho}: {got_f} vs {want_f}");
        }
    }

    #[test]
    fn taper_against_dense_sampling() {
        // zufällige Dreiecke: der abgesenkte konische Fräser darf nie tiefer stehen als die dichte Abtastung erlaubt
        // (sonst schneidet er ins Modell) und kaum höher
        let mut seed = 12345u64;
        let mut rnd = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / ((1u64 << 31) as f64)
        };
        for &(tip, angle, r) in &[(0.25, 10.0, 1.5875), (0.5, 8.0, 1.5875), (0.0, 30.0, 3.0), (1.0, 60.0, 3.0), (3.0, 10.0, 3.0)] {
            let c = Cutter::taper(tip, angle, r);
            let Cutter::Taper { k, .. } = c else { unreachable!() };
            for _ in 0..60 {
                let t: Tri = [0, 1, 2].map(|_| [rnd() * 8.0 - 4.0, rnd() * 8.0 - 4.0, rnd() * 8.0 - 8.0]);
                let m = Model::new(vec![t], -50.0);
                let mut s = m.scratch();
                let got = m.drop(0.0, 0.0, c, &mut s);
                let n = 600;
                let mut brute = -50.0f64;
                for i in 0..=n {
                    for j in 0..=(n - i) {
                        let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                        let w = 1.0 - u - v;
                        let q = [0, 1, 2].map(|e| t[0][e] * u + t[1][e] * v + t[2][e] * w);
                        let d = q[0].hypot(q[1]);
                        if d <= r {
                            brute = brute.max(q[2] - taper_h(d, tip, k));
                        }
                    }
                }
                assert!(got >= brute - 1e-6, "cuts into the model: {got} < {brute} tip={tip} angle={angle} {t:?}");
                assert!(got <= brute + 0.6, "too high: {got} > {brute} tip={tip} angle={angle} {t:?}");
            }
        }
    }

    #[test]
    fn taper_shape_and_hemisphere() {
        // Kugelspitze und Kegel schließen ohne Absatz an, die Höhe passt zu Hand gerechneten Werten
        let half = 5f64.to_radians();
        let (tip, k) = (0.5, 1.0 / half.tan());
        assert!((taper_h(0.0, tip, k)).abs() < 1e-12);
        let dt = tip * half.cos();
        assert!((taper_h(dt, tip, k) - (tip - tip * half.sin())).abs() < 1e-9);
        assert!((taper_h(1.5, tip, k) - (tip - tip * half.sin() + (1.5 - dt) / half.tan())).abs() < 1e-9);
        // oben auf einer Halbkugel und an flachen Flanken berührt nur die Kugelspitze → wie ein Kugelfräser
        let m = Model::new(hemisphere(20.0, 256, 96), -1.0);
        let mut s = m.scratch();
        for x in [0.0, 5.0, 12.0] {
            let want = ((20.0f64 + tip).powi(2) - x * x).sqrt() - tip;
            assert!((m.drop(x, 0.0, Cutter::taper(tip, 10.0, 1.5), &mut s) - want).abs() < 0.02, "x={x}");
            // Aufmaß: Fräser dicker und höher
            let wa = ((20.0f64 + tip + 0.5).powi(2) - x * x).sqrt() - tip - 0.5;
            assert!((m.drop(x, 0.0, Cutter::taper(tip, 10.0, 1.5).grown(0.5), &mut s) - wa).abs() < 0.02);
        }
    }

    #[test]
    fn pyramid_faces_edges_apex() {
        let (a, hp) = (20.0, 10.0);
        let m = Model::new(pyramid(a, hp), -1.0);
        let mut s = m.scratch();
        let r = 2.0;
        let k = hp / a; // Steigung der Seiten
        for x in [5.0, 9.0, 14.0] {
            // Schaftfräser auf der Seite +X: höchster Scheibenpunkt bei x − r
            let want = hp - k * (x - r);
            assert!((m.drop(x, 0.0, Cutter::Flat(r), &mut s) - want).abs() < 1e-9);
            // Kugelfräser: Abstand r senkrecht zur Fläche
            let want_b = hp - k * x + r * (1.0 + k * k).sqrt() - r;
            assert!((m.drop(x, 0.0, Cutter::Ball(r), &mut s) - want_b).abs() < 1e-9, "x={x}");
        }
        // über der Spitze: berührt die Ecke
        assert!((m.drop(0.0, 0.0, Cutter::Ball(r), &mut s) - hp).abs() < 1e-9);
        assert!((m.drop(0.0, 0.0, Cutter::Flat(r), &mut s) - hp).abs() < 1e-9);
        // über dem Grat (Diagonale): Kugel gegen die Kante von (a,a,0) zur Spitze
        let d = 8.0_f64;
        let (x, y) = (d / 2f64.sqrt(), d / 2f64.sqrt());
        let l = a * 2f64.sqrt();
        let slope = -hp / l;
        let kk = (1.0 + slope * slope).sqrt();
        let want = hp + slope * d + r * kk - r;
        assert!((m.drop(x, y, Cutter::Ball(r), &mut s) - want).abs() < 1e-9);
    }

    #[test]
    fn stl_binary_and_ascii() {
        let tris = pyramid(10.0, 5.0);
        let mut bin = vec![0u8; 80];
        bin.extend((tris.len() as u32).to_le_bytes());
        for t in &tris {
            bin.extend([0u8; 12]);
            for v in t {
                for c in v {
                    bin.extend((*c as f32).to_le_bytes());
                }
            }
            bin.extend([0u8; 2]);
        }
        let b = parse_stl(&bin).unwrap();
        assert_eq!(b.len(), 4);
        assert_eq!(b[1][2], [0.0, 0.0, 5.0]);
        let mut txt = String::from("solid test\n");
        for t in &tris {
            txt += "facet normal 0 0 1\nouter loop\n";
            for v in t {
                txt += &format!("vertex {} {} {}\n", v[0], v[1], v[2]);
            }
            txt += "endloop\nendfacet\n";
        }
        txt += "endsolid test\n";
        let a = parse_stl(txt.as_bytes()).unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(a[3][0], [-10.0, 10.0, 0.0]);
    }

    #[test]
    fn distance_field_line() {
        // 1 × 7: Mitte am weitesten weg
        let inside = [false, true, true, true, true, true, false];
        let d = distance_field(&inside, 7, 1);
        assert_eq!(d, vec![0.0, 1.0, 2.0, 3.0, 2.0, 1.0, 0.0]);
    }

    fn job(rough: bool, finish: bool) -> Job {
        Job {
            place: Place { x0: 10.0, y0: 10.0, size_x: 40.0, size_y: 40.0, height: 10.0 },
            margin: true,
            rough: rough.then(|| ToolOp { ball: false, diameter: 6.0, step_down: 3.0, step_over: 2.5, allowance: 0.5, dir: String::new(), tolerance: 0.01, taper_angle: 0.0, tip_dia: 0.0, ..Default::default() }),
            finish: finish.then(|| ToolOp { ball: true, diameter: 3.0, step_down: 2.0, step_over: 0.5, allowance: 0.0, dir: "x".into(), tolerance: 0.01, taper_angle: 0.0, tip_dia: 0.0, ..Default::default() }),
            stock_top: 0.0,
            floor: None,
            bounds: None,
            faces: vec![],
            faces_more: 0.0,
            engrave: None,
            cutout: None,
        }
    }

    #[test]
    fn rough_and_finish_never_gouge() {
        // Halbkugel auf einer Platte: 40 × 40 mm, 10 mm hoch
        let mut tris = hemisphere(20.0, 96, 32);
        tris.extend(plane(0.0, 20.0));
        let cancel = AtomicBool::new(false);
        let j = job(true, true);
        let paths = compute(&tris, &j, &cancel, &|_, _| {}).unwrap();
        let rough: Vec<&Path> = paths.iter().filter(|p| p.kind == 0).collect();
        let fin: Vec<&Path> = paths.iter().filter(|p| p.kind == 1).collect();
        assert!(!rough.is_empty() && !fin.is_empty());
        // Schichten: -3, -6, -9, dann Boden + Aufmaß (-9,5)
        let mut zs: Vec<f64> = rough.iter().map(|p| p.pts[0][2]).collect();
        zs.dedup();
        assert_eq!(zs.first().copied(), Some(-3.0));
        assert!((zs.last().unwrap() + 9.5).abs() < 1e-9);
        // Kein Schrupp-Punkt darf das Modell + Aufmaß verletzen (Toleranz: Facetten + Halbierung)
        let m = Model::new(place(&tris, &j.place), -10.0);
        let mut s = m.scratch();
        let cg = Cutter::Flat(3.5);
        for p in &rough {
            for q in &p.pts {
                let need = m.drop(q[0], q[1], cg, &mut s) + 0.5;
                assert!(q[2] >= need - 0.03, "rough gouge at {:?}: need {}", q, need);
            }
        }
        // Schlichten liegt genau auf der Drop-Cutter-Höhe (ausgedünnt mit 0,01 mm)
        for p in &fin {
            // Eintauchen: von der Höhe, bis zu der nach dem Schruppen noch Material steht
            assert!(p.top <= 0.0 && p.top >= p.pts[0][2] - 1e-9 && p.top <= p.pts[0][2] + 3.5 + 1e-9, "top {}", p.top);
            for q in &p.pts {
                let need = m.drop(q[0], q[1], Cutter::Ball(1.5), &mut s);
                assert!(q[2] >= need - 1e-6, "finish gouge at {:?}", q);
            }
            assert!(p.pts.iter().all(|q| q[0] >= 8.5 - 1e-9 && q[0] <= 51.5 + 1e-9));
        }
        let bytes = encode(&paths);
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize, paths.len());
    }

    /// Relief als Raster: Welle + erhabener Block mit steilen Wänden, nur die Oberfläche (wie src/relief/heightField.ts)
    fn relief_grid(nx: usize, ny: usize, cell: f64, depth: f64) -> (Vec<Tri>, Vec<f64>) {
        let mut z = vec![0.0; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (i as f64 * cell, j as f64 * cell);
                let block = x > 15.0 && x < 30.0 && y > 10.0 && y < 25.0;
                z[j * nx + i] = if block { 0.0 } else { -depth * (0.75 + 0.25 * (x / 4.0).sin() * (y / 5.0).cos()) };
            }
        }
        let mut tris = Vec::new();
        let at = |i: usize, j: usize| [i as f64 * cell, j as f64 * cell, z[j * nx + i]];
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                tris.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                tris.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        (tris, z)
    }

    #[test]
    fn relief_surface_never_gouged_and_never_below_depth() {
        let (cell, depth, r) = (0.25, 5.0, 1.5);
        let (nx, ny) = (181, 141);
        let (tris, z) = relief_grid(nx, ny, cell, depth);
        let (w, h) = ((nx - 1) as f64 * cell, (ny - 1) as f64 * cell);
        let j = Job {
            place: Place { x0: 0.0, y0: 0.0, size_x: w, size_y: h, height: depth },
            margin: false,
            rough: Some(ToolOp { ball: false, diameter: 4.0, step_down: 1.5, step_over: 1.6, allowance: 0.3, dir: String::new(), tolerance: 0.0, taper_angle: 0.0, tip_dia: 0.0, ..Default::default() }),
            finish: Some(ToolOp { ball: true, diameter: 2.0 * r, step_down: 0.0, step_over: 0.4, allowance: 0.0, dir: "x".into(), tolerance: 0.02, taper_angle: 0.0, tip_dia: 0.0, ..Default::default() }),
            stock_top: 0.0,
            floor: None,
            bounds: None,
            faces: vec![],
            faces_more: 0.0,
            engrave: None,
            cutout: None,
        };
        // Wie im Dialog: Oberkante 0, Unterkante wird von place() genau auf `height` gestreckt
        let cancel = AtomicBool::new(false);
        let paths = compute(&tris, &j, &cancel, &|_, _| {}).unwrap();
        assert!(paths.iter().any(|p| p.kind == 0) && paths.iter().any(|p| p.kind == 1));
        // Zielhöhen nach place() (Oberkante 0, Unterkante = height)
        let lo = z.iter().cloned().fold(f64::INFINITY, f64::min);
        let k = depth / -lo;
        let z: Vec<f64> = z.iter().map(|v| v * k).collect();
        let mut sum_gap = 0.0;
        let mut n_gap = 0usize;
        for p in &paths {
            let (rr, ball, allow) = if p.kind == 0 { (2.0, false, 0.3) } else { (r, true, 0.0) };
            for w in p.pts.windows(2) {
                let steps = (((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])) / 0.1).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let u = s as f64 / steps as f64;
                    let q = [w[0][0] + (w[1][0] - w[0][0]) * u, w[0][1] + (w[1][1] - w[0][1]) * u, w[0][2] + (w[1][2] - w[0][2]) * u];
                    assert!(q[2] >= -depth - 1e-6, "below chosen depth: {}", q[2]);
                    assert!(q[2] <= 1e-6, "above top: {}", q[2]);
                    let i0 = (((q[0] - rr) / cell).floor().max(0.0)) as usize;
                    let i1 = (((q[0] + rr) / cell).ceil() as usize).min(nx - 1);
                    let j0 = (((q[1] - rr) / cell).floor().max(0.0)) as usize;
                    let j1 = (((q[1] + rr) / cell).ceil() as usize).min(ny - 1);
                    for jj in j0..=j1 {
                        for ii in i0..=i1 {
                            let d2 = (ii as f64 * cell - q[0]).powi(2) + (jj as f64 * cell - q[1]).powi(2);
                            if d2 > rr * rr {
                                continue;
                            }
                            // Schaftfräser: Höhe unter der Fläche. Kugel: Eindringen senkrecht zur Oberfläche –
                            // an einer steilen Wand wären 0,002 mm seitlich sonst schon 0,05 mm in der Höhe
                            let zn = z[jj * nx + ii] + allow;
                            let gouge = if ball {
                                let up = (zn - (q[2] + rr)).min(0.0);
                                rr - (d2 + up * up).sqrt()
                            } else {
                                zn - q[2]
                            };
                            assert!(gouge <= 0.03, "gouge {gouge} kind {} at {:?}", p.kind, q);
                        }
                    }
                    if p.kind == 1 {
                        let ti = ((q[0] / cell).round() as usize).min(nx - 1);
                        let tj = ((q[1] / cell).round() as usize).min(ny - 1);
                        sum_gap += q[2] - z[tj * nx + ti];
                        n_gap += 1;
                    }
                }
            }
        }
        // und der Schlichtgang bleibt auch nah an der Fläche (nicht einfach zu hoch)
        assert!(sum_gap / n_gap as f64 <= 0.3, "too far above the surface: {}", sum_gap / n_gap as f64);
    }

    #[test]
    fn finish_only_in_layers() {
        let tris = hemisphere(20.0, 64, 24);
        let cancel = AtomicBool::new(false);
        let paths = compute(&tris, &job(false, true), &cancel, &|_, _| {}).unwrap();
        // 10 mm tief, 2 mm Zustellung: 5 Schichten, die erste nie tiefer als -2
        assert_eq!(paths.len(), 5);
        assert!(paths[0].pts.iter().all(|q| q[2] >= -2.0 - 1e-9));
        assert!(paths[4].pts.iter().any(|q| q[2] < -9.0));
    }

    #[test]
    fn cancel_stops() {
        let tris = hemisphere(20.0, 64, 24);
        let cancel = AtomicBool::new(true);
        assert_eq!(compute(&tris, &job(true, true), &cancel, &|_, _| {}).unwrap_err(), CANCELLED);
    }

    // ---- Flächen wählen, Rundungen, ebene Flächen, Winkel

    fn quad(a: P3, b: P3, c: P3, d: P3) -> [Tri; 2] {
        [[a, b, c], [a, c, d]]
    }
    /// Platte 40 × 20: links eben auf 0, in der Mitte (x 15…25) schräg auf −6, rechts eben auf −6; Boden bei −10
    fn ramp_model() -> Vec<Tri> {
        let strip = |x0: f64, z0: f64, x1: f64, z1: f64| quad([x0, 0.0, z0], [x1, 0.0, z1], [x1, 20.0, z1], [x0, 20.0, z0]);
        let mut t = vec![];
        t.extend(strip(0.0, 0.0, 15.0, 0.0)); // 0, 1
        t.extend(strip(15.0, 0.0, 25.0, -6.0)); // 2, 3
        t.extend(strip(25.0, -6.0, 40.0, -6.0)); // 4, 5
        t.extend(strip(0.0, -10.0, 40.0, -10.0)); // 6, 7 Boden
        t
    }
    fn ramp_job() -> Job {
        Job {
            place: Place { x0: 0.0, y0: 0.0, size_x: 40.0, size_y: 20.0, height: 10.0 },
            margin: false,
            rough: Some(ToolOp { diameter: 4.0, step_down: 2.5, step_over: 1.5, allowance: 0.5, ..Default::default() }),
            finish: Some(ToolOp { ball: true, diameter: 3.0, step_over: 0.5, dir: "x".into(), tolerance: 0.01, ..Default::default() }),
            stock_top: 0.0,
            floor: None,
            bounds: None,
            faces: vec![],
            faces_more: 0.0,
            engrave: None,
            cutout: None,
        }
    }
    fn run(j: &Job) -> Vec<Path> {
        compute(&ramp_model(), j, &AtomicBool::new(false), &|_, _| {}).unwrap()
    }
    /// kein Punkt (und keine Zwischenstelle) tiefer als das Modell
    fn no_gouge(paths: &[Path], j: &Job) {
        let m = Model::new(place(&ramp_model(), &j.place), -j.place.height);
        let mut sc = m.scratch();
        for p in paths {
            // eine Spur dünner geprüft: genau am Rand berührt der Fräser eine Wand nur (kein Eingriff)
            let c = if p.kind == 0 { j.rough.as_ref().unwrap().cutter() } else { j.finish.as_ref().unwrap().cutter() }.grown(-0.005);
            for w in p.pts.windows(2) {
                for k in 0..=4 {
                    let t = k as f64 / 4.0;
                    let q = [0, 1, 2].map(|a| w[0][a] + (w[1][a] - w[0][a]) * t);
                    let h = m.drop(q[0], q[1], c, &mut sc);
                    assert!(q[2] >= h - 0.06, "{q:?} unter {h} (Art {})", p.kind);
                }
            }
        }
    }

    /// Von beiden Seiten (twoside3d.rs): jede Seite bleibt über dem Modell und den Stegen, zusammen wird das Teil bis auf
    /// die Stege frei
    #[test]
    fn both_sides_free_the_part() {
        use crate::twoside3d::{side, Two};
        // Doppelpyramide 30 × 20 × 12, breiteste Stelle auf halber Höhe
        let ring = [[0.0, 0.0, 6.0], [30.0, 0.0, 6.0], [30.0, 20.0, 6.0], [0.0, 20.0, 6.0]];
        let (top, low) = ([15.0, 10.0, 12.0], [15.0, 10.0, 0.0]);
        let mut pos = vec![];
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            pos.extend([a, b, top, b, a, low].iter().flatten());
        }
        let at = [100.0, 50.0, 30.0, 20.0, 12.0];
        let (thick, part, over) = (16.0, 8.0, 0.5);
        for lr in [true, false] {
            let two = Two { back: false, lr, thick, under: 2.0, part, overlap: over, tabs: 2, tab_w: 6.0, tab_h: 3.0, reach: 4.0 };
            let mut depth = vec![];
            for back in [false, true] {
                let s = side(&pos, at, &Two { back, ..two.clone() }).unwrap();
                assert_eq!(s.tabs, 2);
                let mut j = ramp_job();
                let p = s.place;
                j.place = Place { x0: p[0], y0: p[1], size_x: p[2], size_y: p[3], height: p[4] };
                (j.margin, j.stock_top, j.floor, j.bounds) = (true, s.stock_top, Some(s.floor), Some(s.bounds));
                let paths = compute(&s.tris, &j, &AtomicBool::new(false), &|_, _| {}).unwrap();
                let m = Model::new(place(&s.tris, &j.place), s.floor);
                let mut sc = m.scratch();
                let (fine, thick_tool) = (Cutter::Ball(1.495), Cutter::Flat(1.995));
                let mut deepest = f64::INFINITY;
                for q in paths.iter().flat_map(|p| p.pts.iter().map(move |q| (p.kind, q))) {
                    let c = if q.0 == 0 { thick_tool } else { fine };
                    assert!(q.1[2] >= m.drop(q.1[0], q.1[1], c, &mut sc) - 0.06, "{q:?}");
                    // höchstens einen Fräser breit neben dem Modell (und etwas Raster)
                    assert!(q.1[0] > 100.0 - 2.3 && q.1[0] < 130.0 + 2.3 && q.1[1] > 50.0 - 2.3 && q.1[1] < 70.0 + 2.3, "{q:?}");
                    deepest = deepest.min(q.1[2] - s.stock_top);
                }
                depth.push(-deepest);
            }
            // beide Seiten zusammen gehen durch das Material
            assert!((depth[0] - (part + over)).abs() < 1e-6 && (depth[1] - (thick - part + over)).abs() < 1e-6, "{depth:?}");
        }
    }

    #[test]
    fn flat_areas_are_cleared_to_size() {
        let mut j = ramp_job();
        let before = run(&j);
        j.rough.as_mut().unwrap().flats = true;
        let after = run(&j);
        let extra: Vec<&Path> = after.iter().filter(|p| p.layer >= 10_000 && p.kind == 0).collect();
        assert!(!extra.is_empty());
        assert_eq!(after.len(), before.len() + extra.len());
        for p in &extra {
            // nur die untere Ebene (die obere liegt auf Z 0 = Material-Oberkante), Fräser bleibt vor der Schräge
            assert!(p.pts.iter().all(|q| (q[2] + 6.0).abs() < 1e-9 && q[0] >= 25.0 && q[0] <= 40.5), "{:?}", p.pts);
            // Schruppen ging bis −5: dort steht noch Material
            assert!((p.top + 5.0).abs() < 1e-9, "{}", p.top);
        }
        let xmin = extra.iter().flat_map(|p| &p.pts).map(|q| q[0]).fold(f64::INFINITY, f64::min);
        // Schaftfräser Ø 4 stößt erst an der Schräge an: Mitte bei 25 + 2
        assert!((xmin - 27.0).abs() < 0.3, "{xmin}");
        no_gouge(&after, &j);
    }

    #[test]
    fn only_the_slope_is_finished() {
        let mut j = ramp_job();
        j.finish.as_mut().unwrap().curved = true;
        let p = run(&j);
        let fin: Vec<&Path> = p.iter().filter(|p| p.kind == 1).collect();
        assert!(!fin.is_empty());
        for q in fin.iter().flat_map(|p| &p.pts) {
            // Schräge 15…25, dazu der Fräserradius 1,5 und etwas Raster
            assert!(q[0] > 15.0 - 1.5 - 0.8 && q[0] < 25.0 + 1.5 + 0.8, "{q:?}");
        }
        // jede Stelle der Schräge kommt dran (Zeilenabstand 0,5)
        let l: f64 = fin.iter().flat_map(|p| p.pts.windows(2)).filter(|w| (w[1][1] - w[0][1]).abs() < 1e-9).map(|w| (w[1][0] - w[0][0]).abs()).sum();
        assert!(l > 41.0 * 10.0, "{l}");
        // wenige Anfahrten: Zeilen hängen zusammen
        assert!(fin.len() < 5, "{}", fin.len());
        no_gouge(&p, &j);
    }

    /// Höhenlinien: quadratischer Turm (senkrechte Wände) neben einem Kegel (60° steil) auf einer Platte
    #[test]
    fn waterline_goes_round_steep_walls() {
        let bx = |x: f64, y: f64, w: f64, z0: f64, z1: f64| -> Vec<Tri> {
            let c = [[x, y], [x + w, y], [x + w, y + w], [x, y + w]];
            let p = |k: usize, z: f64| [c[k % 4][0], c[k % 4][1], z];
            let mut t: Vec<Tri> = (0..4).flat_map(|k| [[p(k, z0), p(k + 1, z0), p(k + 1, z1)], [p(k, z0), p(k + 1, z1), p(k, z1)]]).collect();
            t.extend([[p(0, z1), p(1, z1), p(2, z1)], [p(0, z1), p(2, z1), p(3, z1)]]);
            t
        };
        let mut tris = bx(0.0, 0.0, 60.0, 0.0, 0.0);
        tris.extend(bx(10.0, 20.0, 12.0, 0.0, 10.0));
        let (cx, cy, rc, h) = (42.0, 30.0, 10.0, 10.0);
        for k in 0..72 {
            let a = |k: usize| std::f64::consts::TAU * k as f64 / 72.0;
            let q = |k: usize, r: f64, z: f64| [cx + r * a(k).cos(), cy + r * a(k).sin(), z];
            // Kegelstumpf: unten 10, oben 4 mm Radius, 10 mm hoch (59°)
            tris.push([q(k, rc, 0.0), q(k + 1, rc, 0.0), q(k + 1, 4.0, h)]);
            tris.push([q(k, rc, 0.0), q(k + 1, 4.0, h), q(k, 4.0, h)]);
            tris.push([[cx, cy, h], q(k, 4.0, h), q(k + 1, 4.0, h)]);
        }
        for ball in [true, false] {
            let j = Job {
                place: Place { x0: 0.0, y0: 0.0, size_x: 60.0, size_y: 60.0, height: 10.0 },
                margin: false,
                rough: Some(ToolOp { diameter: 6.0, step_down: 2.0, step_over: 2.5, allowance: 0.4, ..Default::default() }),
                finish: Some(ToolOp { ball, diameter: 3.0, step_over: 0.5, dir: "z".into(), tolerance: 0.01, ..Default::default() }),
                stock_top: 0.0, floor: None, bounds: None, faces: vec![], faces_more: 0.0, engrave: None,
            cutout: None,
            };
            let p = compute(&tris, &j, &AtomicBool::new(false), &|_, _| {}).unwrap();
            let m = Model::new(place(&tris, &j.place), -10.0);
            let mut sc = m.scratch();
            let cut = if ball { Cutter::Ball(1.5) } else { Cutter::Flat(1.5) };
            let fin: Vec<&Path> = p.iter().filter(|p| p.kind == 1).collect();
            // nie ins Modell: überall auf den Bahnen, seitlich auf 0,02 mm genau
            for path in &fin {
                for w in path.pts.windows(2) {
                    let n = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 0.2).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        let q = [0, 1, 2].map(|a| w[0][a] + (w[1][a] - w[0][a]) * t);
                        let free = (0..8).any(|a| {
                            let e = 0.02 * ((a > 0) as u8 as f64);
                            let (sa, ca) = (a as f64 * 0.785).sin_cos();
                            m.drop(q[0] + e * ca, q[1] + e * sa, cut, &mut sc) <= q[2] + 0.02
                        });
                        assert!(free, "gouge at {q:?} ball {ball}");
                    }
                    // Höhe ändert sich nur in kleinen Stufen oder auf der Oberfläche
                    assert!(w[1][2] >= -10.0 - 1e-9 && w[1][2] <= 1e-9);
                }
                assert!(path.top >= path.pts[0][2] - 1e-9);
            }
            // rund um den Turm: in jeder Höhe eine Runde, 1,5 mm neben der Wand
            for z in [-2.0, -5.0, -8.0] {
                let round: f64 = fin
                    .iter()
                    .flat_map(|p| p.pts.windows(2))
                    .filter(|w| w[0][2] == w[1][2] && (w[0][2] - z).abs() < 0.26 && w[0][0] < 25.0)
                    .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                    .sum();
                assert!(round > 4.0 * 12.0, "z {z}: {round}");
            }
            // Wände werden nicht in Zeilen überklettert: ohne abzuheben geht es nie mehr als eine Stufe senkrecht
            let climb = fin.iter().flat_map(|p| p.pts.windows(2)).map(|w| (w[1][2] - w[0][2]).abs()).fold(0.0, f64::max);
            assert!(climb < 1.2, "{climb} ball {ball}");
            // wenige Anfahrten: die Runden hängen zusammen
            assert!(fin.len() < 60, "{} ball {ball}", fin.len());
            // Boden und Deckflächen kommen in Zeilen dran
            let rows: f64 = fin.iter().flat_map(|p| p.pts.windows(2)).filter(|w| w[0][1] == w[1][1]).map(|w| (w[1][0] - w[0][0]).abs()).sum();
            assert!(rows > 60.0 * 60.0 / 0.5 * 0.7, "{rows}");
            // Nichts bleibt stehen: was der Fräser übrig lässt, verglichen mit dem Besten, was dieser Fräser kann
            const N: usize = 240;
            let stamp = |map: &mut Vec<f64>, q: [f64; 3]| {
                let at = |v: f64| ((v / 0.25).round().max(0.0) as usize).min(N);
                for jj in at(q[1] - 1.5)..=at(q[1] + 1.5) {
                    for ii in at(q[0] - 1.5)..=at(q[0] + 1.5) {
                        let d2 = (ii as f64 * 0.25 - q[0]).powi(2) + (jj as f64 * 0.25 - q[1]).powi(2);
                        if d2 <= 2.25 {
                            let z = q[2] + if ball { 1.5 - (2.25 - d2).sqrt() } else { 0.0 };
                            let e = &mut map[jj * (N + 1) + ii];
                            *e = e.min(z);
                        }
                    }
                }
            };
            let (mut got, mut best) = (vec![0.0; (N + 1) * (N + 1)], vec![0.0; (N + 1) * (N + 1)]);
            for w in fin.iter().flat_map(|p| p.pts.windows(2)) {
                let n = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 0.2).ceil().max(1.0) as usize;
                for k in 0..=n {
                    stamp(&mut got, [0, 1, 2].map(|a| w[0][a] + (w[1][a] - w[0][a]) * k as f64 / n as f64));
                }
            }
            for jj in 0..=2 * N {
                for ii in 0..=2 * N {
                    let (x, y) = (ii as f64 * 0.125, jj as f64 * 0.125);
                    stamp(&mut best, [x, y, m.drop(x, y, cut, &mut sc)]);
                }
            }
            let mut left: Vec<(f64, usize)> = got.iter().zip(&best).enumerate().map(|(k, (g, b))| (g - b, k)).collect();
            left.sort_by(|a, b| b.0.total_cmp(&a.0));
            // Kugel: nur die Rillen zwischen den Bahnen; Schaftfräser: Stufen so hoch wie der Abstand
            assert!(left[0].0 < if ball { 0.35 } else { 0.52 }, "{:?}", left[0]);
            // Fräserspitze am Fuß der Turmwand: so nah wie möglich
            let foot = fin.iter().flat_map(|p| &p.pts).filter(|q| q[2] < -9.9 && q[1] > 19.9 && q[1] < 32.1 && q[0] < 10.0).map(|q| q[0]).fold(0.0, f64::max);
            assert!((foot - 8.5).abs() < 0.02, "{foot}");
        }
        // ohne Schruppen geht es nicht
        let mut j = job(false, true);
        j.finish.as_mut().unwrap().dir = "z".into();
        assert!(compute(&tris, &j, &AtomicBool::new(false), &|_, _| {}).unwrap_err().contains("roughing"));
    }

    #[test]
    fn only_selected_faces_are_milled() {
        let mut j = ramp_job();
        j.faces = vec![4, 5];
        let p = run(&j);
        assert!(p.iter().any(|q| q.kind == 0) && p.iter().any(|q| q.kind == 1));
        for q in p.iter().flat_map(|p| &p.pts) {
            assert!(q[0] > 24.5 && q[0] < 40.5 && q[1] > -0.5 && q[1] < 20.5, "{q:?}");
        }
        no_gouge(&p, &j);
        // 3 mm über den Rand hinaus
        j.faces_more = 3.0;
        let x = run(&j).iter().flat_map(|p| p.pts.clone()).map(|q| q[0]).fold(f64::INFINITY, f64::min);
        assert!((x - 22.0).abs() < 0.6, "{x}");
        // größerer Schlicht-Fräser: das Schruppen räumt ihm den Platz frei
        j.faces_more = 0.0;
        j.finish.as_mut().unwrap().diameter = 8.0;
        let p = run(&j);
        let min = |k: u32| p.iter().filter(|p| p.kind == k).flat_map(|p| &p.pts).map(|q| q[0]).fold(f64::INFINITY, f64::min);
        assert!((min(1) - min(0) - 2.0).abs() < 0.6, "{} {}", min(1), min(0));
        // was nicht zu sehen ist (Boden unter dem Modell), geht nicht
        j.faces = vec![6, 7];
        assert_eq!(compute(&ramp_model(), &j, &AtomicBool::new(false), &|_, _| {}).unwrap_err(), "no area");
    }

    #[test]
    fn rows_at_an_angle() {
        let mut j = ramp_job();
        j.finish.as_mut().unwrap().dir = "angle".into();
        for deg in [0.0, 30.0, 90.0, -45.0, 135.0] {
            j.finish.as_mut().unwrap().angle = deg;
            let p = run(&j);
            let f: Vec<&Path> = p.iter().filter(|p| p.kind == 1).collect();
            assert_eq!(f.len(), 1, "{deg}");
            for q in &f[0].pts {
                assert!(q[0] >= -1e-9 && q[0] <= 40.0 + 1e-9 && q[1] >= -1e-9 && q[1] <= 20.0 + 1e-9, "{q:?}");
            }
            // die langen Stücke laufen in der gewünschten Richtung
            let (s, c) = f64::to_radians(deg).sin_cos();
            let (mut along, mut other) = (0.0, 0.0);
            for w in f[0].pts.windows(2) {
                let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                let l = dx.hypot(dy);
                if (dx * s - dy * c).abs() < 1e-6 * l.max(1e-9) + 1e-9 {
                    along += l;
                } else {
                    other += l;
                }
            }
            // 40 × 20 mm bei 0,5 mm Abstand: etwa 1600 mm
            assert!(along > 1500.0 && along < 1750.0, "{deg}: {along}");
            assert!(other < 160.0, "{deg}: {other}");
            no_gouge(&p, &j);
        }
        // 0 Grad = Zeilen in X
        j.finish.as_mut().unwrap().angle = 0.0;
        let a = run(&j);
        j.finish.as_mut().unwrap().dir = "x".into();
        let b = run(&j);
        let len = |p: &[Path]| p.iter().filter(|p| p.kind == 1).flat_map(|p| p.pts.windows(2)).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum::<f64>();
        assert!((len(&a) - len(&b)).abs() < 0.5, "{} {}", len(&a), len(&b));
    }

    #[test]
    fn all_options_together() {
        let mut j = ramp_job();
        j.margin = true;
        j.rough.as_mut().unwrap().flats = true;
        let f = j.finish.as_mut().unwrap();
        f.curved = true;
        f.dir = "angle".into();
        f.angle = 25.0;
        let p = run(&j);
        assert!(p.iter().filter(|p| p.kind == 1).all(|p| p.pts.len() > 1));
        no_gouge(&p, &j);
        // nur Schlichten, in Schichten von oben
        j.rough = None;
        j.finish.as_mut().unwrap().step_down = 2.0;
        let p = run(&j);
        assert!(p.iter().all(|p| p.kind == 1));
        assert!(p.iter().map(|p| p.layer).max().unwrap() >= 2);
    }

    /// Rest roughing: the bigger tool left steps higher than the layer above, so a rapid down may only go to the model's top
    #[test]
    fn rest_roughing_never_drops_fast_into_the_steps() {
        let mut tris = hemisphere(20.0, 48, 16);
        tris.extend(plane(0.0, 20.0));
        let m = Model::new(place(&tris, &job(true, false).place), -10.0);
        let mut op = job(true, false).rough.unwrap();
        op.rest = Some(serde_json::from_value(serde_json::json!({ "ball": false, "diameter": 16.0, "taperAngle": 0.0, "tipDia": 0.0 })).unwrap());
        let cancel = AtomicBool::new(false);
        let paths = rough(&m, [10.0, 10.0, 50.0, 50.0], true, &op, None, &cancel, &|_, _| {}).unwrap();
        assert!(paths.iter().any(|p| p.pts[0][2] < -3.5), "deeper layers are there");
        assert!(paths.iter().all(|p| p.top == m.top), "{:?}", paths.iter().map(|p| p.top).collect::<Vec<_>>());
        let mut sc = m.scratch();
        assert_eq!(stock_top(&m, &op, 12.0, 12.0, &mut sc), m.top);
    }
}
