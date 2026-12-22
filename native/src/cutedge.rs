//! GENAUE KANTEN BEIM FRÄSEN IN DER SIMULATION: Das Höhenraster aus simcarve.rs weiß je Zelle nur „weg“ oder „nicht weg“, die
//! Kante einer Nut ist darin eine Treppe. Hier liegen die gefahrenen Bahnen mit dem Radius des Fräsers, damit stockmesh.rs
//! jeden Punkt an einer Stufe genau auf den Rand der Fräserspur setzen kann – rund bleibt rund, auch neben Haltestegen und
//! Schrägen (cutfield.rs macht dasselbe für Laser und Plasma). Nur Anzeige – nichts geht an die Maschine.
use crate::carvesim::Profile;
use crate::simcarve::{Live, Prog};
use std::collections::HashMap;

/// Größe eines Feldes im Verzeichnis (mm), bei großen Platten mehr
const FIELD: f64 = 2.0;
/// so viele Einträge hat das Verzeichnis höchstens (Speicher); darüber wird wie früher geschätzt
const MOST: usize = 12_000_000;

/// gefahrenes Stück: Anfang, Ende (x, y, z) und Fräser
#[derive(Clone, Copy)]
struct Seg {
    a: [f64; 3],
    b: [f64; 3],
    tool: u16,
}

struct Cutter {
    f: Profile,
    r: f64,
}

impl Cutter {
    /// Radius der Spur auf der Höhe `up` über der Spitze (kleiner als 0 = schneidet dort nicht)
    fn radius(&self, up: f64) -> f64 {
        if up < 0.0 {
            return -1.0;
        }
        if matches!(self.f, Profile::Flat { .. }) || self.f.at(self.r) <= up {
            return self.r;
        }
        match self.f {
            Profile::Ball { r } => return (up * (2.0 * r - up)).max(0.0).sqrt(),
            Profile::Cone { tr, k, .. } => return (tr + up / k).min(self.r),
            Profile::Round { bit, .. } => return bit.radius(up),
            _ => {}
        }
        let (mut lo, mut hi) = (0.0, self.r);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if self.f.at(mid) <= up {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

/// alle bisher gefahrenen Bahnen unter der Oberfläche
pub struct Cuts {
    x0: f64,
    y0: f64,
    size: f64,
    nx: usize,
    ny: usize,
    /// so weit neben dem Rand der Spur wird noch gefragt (mm)
    around: f64,
    fields: Vec<Vec<u32>>,
    segs: Vec<Seg>,
    /// dieselbe Bahn in mehreren Tiefen: nur die tiefste zählt
    same: HashMap<[i32; 5], u32>,
    /// angefangene Bewegung
    tail: Option<Seg>,
    tools: Vec<Cutter>,
    entries: usize,
    /// nur gerade Schaftfräser: Schrägen gibt es dann nur beim schrägen Eintauchen
    pub flat_only: bool,
}

impl Cuts {
    /// `cell` = Zelle des gezeigten Rasters
    pub fn new(l: &Live, cell: f64) -> Cuts {
        let (w, h) = (l.nx as f64 * l.cell, l.ny as f64 * l.cell);
        let size = FIELD.max(w.max(h) / 1000.0);
        let (nx, ny) = ((w / size).ceil().max(1.0) as usize, (h / size).ceil().max(1.0) as usize);
        let tools: Vec<Cutter> = l.cutters().into_iter().map(|(f, r)| Cutter { f, r }).collect();
        let flat_only = tools.iter().all(|t| matches!(t.f, Profile::Flat { .. }));
        Cuts { x0: l.x0, y0: l.y0, size, nx, ny, around: 7.0 * cell, fields: vec![vec![]; nx * ny], segs: vec![], same: HashMap::new(), tail: None, tools, entries: 0, flat_only }
    }

    pub fn clear(&mut self) {
        self.fields.iter_mut().for_each(Vec::clear);
        self.segs.clear();
        self.same.clear();
        self.tail = None;
        self.entries = 0;
    }

    /// false: zu viele Bahnen, nichts Genaues bekannt
    pub fn known(&self) -> bool {
        self.entries <= MOST
    }

    /// Bewegungen von Stelle `from` bis `to` (Bewegung, Anteil) eintragen
    pub fn advance(&mut self, l: &Live, p: &Prog, from: (usize, f64), to: (usize, f64)) {
        let seg = |m: usize, u: f64| {
            let a = [p.x0[m] as f64, p.y0[m] as f64, p.z0[m] as f64];
            let b = [p.x1[m] as f64, p.y1[m] as f64, p.z1[m] as f64];
            let b = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * u);
            (a[2].min(b[2]) < 0.0).then(|| Seg { a, b, tool: l.cutter_of(m) as u16 })
        };
        self.tail = None;
        for m in from.0..to.0.min(p.n) {
            if !self.known() {
                return;
            }
            if let Some(s) = seg(m, 1.0) {
                self.add(s);
            }
        }
        if to.0 < p.n && to.1 > 0.0 {
            self.tail = seg(to.0, to.1);
        }
    }

    fn add(&mut self, s: Seg) {
        let level = (s.a[2] - s.b[2]).abs() < 1e-6;
        if level {
            let q = |v: f64| (v * 200.0).round() as i32;
            let (a, b) = ([q(s.a[0]), q(s.a[1])], [q(s.b[0]), q(s.b[1])]);
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            let key = [a[0], a[1], b[0], b[1], s.tool as i32];
            if let Some(&k) = self.same.get(&key) {
                if s.a[2] < self.segs[k as usize].a[2] {
                    self.segs[k as usize] = s;
                }
                return;
            }
            self.same.insert(key, self.segs.len() as u32);
        }
        let id = self.segs.len() as u32;
        self.segs.push(s);
        let reach = self.tools[s.tool as usize].r + self.around;
        let d = [s.b[0] - s.a[0], s.b[1] - s.a[1]];
        // lange schräge Bahnen in Stücken, sonst wird das Rechteck darum riesig
        let n = (d[0].hypot(d[1]) / (2.0 * reach)).ceil().max(1.0);
        let mut k = 0.0;
        while k < n {
            let (u, v) = (k / n, (k + 1.0) / n);
            let (xa, xb) = (s.a[0] + d[0] * u, s.a[0] + d[0] * v);
            let (ya, yb) = (s.a[1] + d[1] * u, s.a[1] + d[1] * v);
            let span = |lo: f64, hi: f64, o: f64, n: usize| {
                let a = ((lo - reach - o) / self.size).floor().max(0.0) as usize;
                let b = ((hi + reach - o) / self.size).floor() + 1.0;
                (a, if b < 0.0 { 0 } else { (b as usize).min(n) })
            };
            let (i0, i1) = span(xa.min(xb), xa.max(xb), self.x0, self.nx);
            let (j0, j1) = span(ya.min(yb), ya.max(yb), self.y0, self.ny);
            for j in j0..j1 {
                for i in i0..i1 {
                    let f = &mut self.fields[j * self.nx + i];
                    if f.last() != Some(&id) {
                        f.push(id);
                        self.entries += 1;
                    }
                }
            }
            k += 1.0;
        }
    }

    /// alle Bahnen, die um (x, y) zählen können
    fn near(&self, x: f64, y: f64) -> impl Iterator<Item = &Seg> {
        let (i, j) = ((x - self.x0) / self.size, (y - self.y0) / self.size);
        let i = i.clamp(0.0, (self.nx - 1) as f64) as usize;
        let j = j.clamp(0.0, (self.ny - 1) as f64) as usize;
        self.fields[j * self.nx + i].iter().map(|&k| &self.segs[k as usize]).chain(&self.tail)
    }

    /// Abstand zum Rand einer Bahn auf Höhe z (über 0 = Material) und die Richtung ins Material; None = schneidet dort
    /// nicht oder liegt weiter weg als `below`
    fn one(&self, s: &Seg, x: f64, y: f64, z: f64, below: f64) -> Option<(f64, [f64; 2])> {
        let (za, zb) = (s.a[2], s.b[2]);
        if za.min(zb) > z {
            return None;
        }
        // nur der Teil der Bahn, der unter z liegt
        let cut = |u: f64| [s.a[0] + (s.b[0] - s.a[0]) * u, s.a[1] + (s.b[1] - s.a[1]) * u];
        let (mut u0, mut u1) = (0.0, 1.0);
        if za > z {
            u0 = (za - z) / (za - zb);
        }
        if zb > z {
            u1 = (z - za) / (zb - za);
        }
        let (a, b) = (cut(u0), cut(u1));
        let d = [b[0] - a[0], b[1] - a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let t = if l2 > 1e-12 { (((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let v = [x - a[0] - d[0] * t, y - a[1] - d[1] * t];
        let l = v[0].hypot(v[1]);
        let c = &self.tools[s.tool as usize];
        if l < 1e-9 || l - c.r >= below {
            return None;
        }
        if (za - zb).abs() > 1e-6 && l2 > 1e-12 && !matches!(c.f, Profile::Flat { .. }) {
            // schräge Bahn mit V-Fräser oder Kugel: tiefer unten ist die Spur breiter, der nächste Rand gehört dann zu einer
            // anderen Stelle der Bahn als der nächste Punkt der Mitte
            if l - c.radius(z - za.min(zb)) >= below {
                return None;
            }
            let at = |t: f64| {
                let v = [x - a[0] - d[0] * t, y - a[1] - d[1] * t];
                let l = v[0].hypot(v[1]);
                (l - c.radius((z - (za + (zb - za) * (u0 + (u1 - u0) * t))).max(0.0)), v, l)
            };
            let (mut t0, mut t1) = (0.0, 1.0);
            let len = l2.sqrt();
            while (t1 - t0) * len > 2e-3 {
                let (p, q) = (t0 + (t1 - t0) / 3.0, t1 - (t1 - t0) / 3.0);
                if at(p).0 < at(q).0 {
                    t1 = q;
                } else {
                    t0 = p;
                }
            }
            let (e, v, l) = at((t0 + t1) / 2.0);
            return (l > 1e-9 && e < below).then(|| (e, [v[0] / l, v[1] / l]));
        }
        let up = z - (za + (zb - za) * (u0 + (u1 - u0) * t));
        let r = c.radius(up.max(0.0));
        (l - r < below).then(|| (l - r, [v[0] / l, v[1] / l]))
    }

    /// Abstand zum Rand von allem, was auf Höhe z weggefräst ist (über 0 = Material), und die Richtung ins Material
    fn dist(&self, x: f64, y: f64, z: f64) -> Option<(f64, [f64; 2])> {
        let mut best: Option<(f64, [f64; 2])> = None;
        for s in self.near(x, y) {
            if let Some(b) = self.one(s, x, y, z, best.map_or(f64::INFINITY, |b| b.0)) {
                best = Some(b);
            }
        }
        best
    }

    /// sehr viele Bahnen übereinander (Relief): dort wäre die ganz genaue Rechnung zu langsam
    pub fn busy(&self, x: f64, y: f64) -> bool {
        self.near(x, y).size_hint().0 > if self.flat_only { 300 } else { 120 }
    }

    /// genaue Höhe der gefrästen Fläche bei (x, y); None = dort hat kein Fräser geschnitten
    pub fn height(&self, x: f64, y: f64) -> Option<f64> {
        self.deepest(x, y).map(|b| b.0)
    }

    /// Höhe bei (x, y) und der Fräser, der sie geschnitten hat
    fn deepest(&self, x: f64, y: f64) -> Option<(f64, u32)> {
        self.deepest_of(x, y, None)
    }

    /// wie oben, mit `only` nur die Bahnen dieses Fräsers
    fn deepest_of(&self, x: f64, y: f64, only: Option<u32>) -> Option<(f64, u32)> {
        let mut best: Option<f64> = None;
        let mut tool = 0;
        for s in self.near(x, y).filter(|s| only.is_none_or(|t| s.tool as u32 == t)) {
            let (za, zb) = (s.a[2], s.b[2]);
            if best.is_some_and(|b| za.min(zb) >= b) {
                continue;
            }
            let c = &self.tools[s.tool as usize];
            let d = [s.b[0] - s.a[0], s.b[1] - s.a[1]];
            let v = [x - s.a[0], y - s.a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let z = if l2 < 1e-12 {
                let l = v[0].hypot(v[1]);
                if l > c.r {
                    continue;
                }
                za.min(zb) + c.f.at(l)
            } else {
                // Stück der Bahn, auf dem der Fräser über dem Punkt steht
                let t = (v[0] * d[0] + v[1] * d[1]) / l2;
                let side2 = (v[0] - d[0] * t).powi(2) + (v[1] - d[1] * t).powi(2);
                if side2 > c.r * c.r {
                    continue;
                }
                // tiefer als so kommt diese Bahn hier nicht
                if best.is_some_and(|b| za.min(zb) + c.f.at((side2 + (t - t.clamp(0.0, 1.0)).powi(2) * l2).sqrt().min(c.r)) >= b) {
                    continue;
                }
                let w = ((c.r * c.r - side2) / l2).sqrt();
                let (mut u0, mut u1) = ((t - w).max(0.0), (t + w).min(1.0));
                if u0 > u1 {
                    continue;
                }
                let at = |u: f64| za + (zb - za) * u + c.f.at((side2 + (u - t).powi(2) * l2).sqrt().min(c.r));
                if (za - zb).abs() < 1e-9 {
                    at(t.clamp(u0, u1))
                } else if matches!(c.f, Profile::Flat { .. }) {
                    at(u0).min(at(u1))
                } else {
                    let len = l2.sqrt();
                    while (u1 - u0) * len > 2e-3 {
                        let (a, b) = (u0 + (u1 - u0) / 3.0, u1 - (u1 - u0) / 3.0);
                        if at(a) < at(b) {
                            u1 = b;
                        } else {
                            u0 = a;
                        }
                    }
                    at((u0 + u1) / 2.0)
                }
            };
            if best.is_none_or(|b| z < b) {
                best = Some(z);
                tool = s.tool as u32;
            }
        }
        best.filter(|z| *z < 0.0).map(|z| (z, tool))
    }

    /// hat hier ein Abrundfräser geschnitten?
    pub fn round(&self, x: f64, y: f64) -> bool {
        self.deepest(x, y).is_some_and(|(_, t)| matches!(self.tools[t as usize].f, Profile::Round { .. }))
    }

    /// Mitte einer Rille mit spitzem Fräser (Spitze schmaler als `tip`): dort treffen sich beide Schrägen. Gibt den Weg dorthin,
    /// die Richtung quer zur Bahn und die Höhe; None = weiter weg als `most` oder ein anderer Fräser war tiefer
    pub fn valley(&self, x: f64, y: f64, tip: f64, most: f64) -> Option<([f64; 2], [f64; 2], f64)> {
        let mut best: Option<(f64, [f64; 2], [f64; 2], f64)> = None;
        for s in self.near(x, y) {
            let sharp = match self.tools[s.tool as usize].f {
                Profile::Cone { tr, .. } => 2.0 * tr < tip,
                Profile::Round { bit, .. } => 2.0 * bit.tip < tip,
                _ => false,
            };
            let d = [s.b[0] - s.a[0], s.b[1] - s.a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            if !sharp || l2 < 1e-12 {
                continue;
            }
            let t = (((x - s.a[0]) * d[0] + (y - s.a[1]) * d[1]) / l2).clamp(0.0, 1.0);
            let (z, sh) = (s.a[2] + (s.b[2] - s.a[2]) * t, [s.a[0] + d[0] * t - x, s.a[1] + d[1] * t - y]);
            let l = sh[0].hypot(sh[1]);
            // mehrere Durchgänge auf derselben Bahn: der tiefste
            if z < 0.0 && l < most && best.is_none_or(|b| l < b.0 - 1e-6 || l < b.0 + 1e-6 && z < b.3) {
                let w = l2.sqrt();
                best = Some((l, sh, [-d[1] / w, d[0] / w], z));
            }
        }
        let (_, sh, n, z) = best?;
        (self.height(x + sh[0], y + sh[1])? > z - 1e-3).then_some((sh, n, z))
    }

    /// genaue Richtung einer Schräge vom V- oder Abrundfräser, bis an ihren Rand; None = dort hat ein anderer Fräser geschnitten.
    /// Kugeln lassen feine Rillen: dafür ist `normal` mit größerem Abstand da
    pub fn face(&self, x: f64, y: f64) -> Option<[f32; 3]> {
        let (z, t) = self.deepest(x, y)?;
        if !matches!(self.tools[t as usize].f, Profile::Cone { .. } | Profile::Round { .. }) {
            return None;
        }
        let d = 0.05;
        // nur die Spur dieses Fräsers: gleich neben einer Wand (ein anderer war tiefer) käme sonst deren Richtung heraus
        let h = |x: f64, y: f64| self.deepest_of(x, y, Some(t)).map_or(0.0, |b| b.0);
        // am Rand nur nach der Seite rechnen, auf der es weitergeht (die steilere)
        let g = |a: f64, b: f64| {
            let (p, m) = (h(x + a, y + b) - z, z - h(x - a, y - b));
            (if p.abs() > m.abs() { p } else { m }) / d
        };
        let g = [g(d, 0.0), g(0.0, d)];
        let l = (g[0] * g[0] + g[1] * g[1] + 1.0).sqrt();
        Some([(-g[0] / l) as f32, (-g[1] / l) as f32, (1.0 / l) as f32])
    }

    /// Richtung der gefrästen Fläche bei (x, y) nach oben
    pub fn normal(&self, x: f64, y: f64, d: f64) -> Option<[f32; 3]> {
        let h = |a: f64, b: f64| self.height(x + a, y + b);
        let g = [(h(d, 0.0)? - h(-d, 0.0)?) / (2.0 * d), (h(0.0, d)? - h(0.0, -d)?) / (2.0 * d)];
        let l = (g[0] * g[0] + g[1] * g[1] + 1.0).sqrt();
        Some([(-g[0] / l) as f32, (-g[1] / l) as f32, (1.0 / l) as f32])
    }

    /// Punkt, an dem beide Abstände 0 sind (Newton); None = keiner in der Nähe oder die Kanten laufen fast gleich
    fn meet(&self, x: f64, y: f64, most: f64, f: impl Fn(f64, f64) -> Option<[(f64, [f64; 2]); 2]>) -> Option<[f64; 2]> {
        let (mut px, mut py) = (x, y);
        for _ in 0..8 {
            let [(d1, n1), (d2, n2)] = f(px, py)?;
            if d1.abs().max(d2.abs()) < 1e-5 {
                return Some([px, py]);
            }
            let det = n1[0] * n2[1] - n1[1] * n2[0];
            if det.abs() < 0.25 {
                return None;
            }
            px -= (d1 * n2[1] - d2 * n1[1]) / det;
            py -= (d2 * n1[0] - d1 * n2[0]) / det;
            if (px - x).hypot(py - y) > most {
                return None;
            }
        }
        None
    }

    /// spitze Ecke des Materials auf Höhe z bei (x, y): dort treffen sich die Ränder zweier Bahnen
    pub fn far_corner(&self, x: f64, y: f64, z: f64, near: f64) -> Option<[f64; 2]> {
        if let Some(c) = self.corner(x, y, z, near) {
            return Some(c);
        }
        // sehr spitz: das Raster hört früher auf. Nur, wenn bis zur Spitze wirklich Material steht
        let c = self.corner(x, y, z, 3.0 * near)?;
        let inside = |u: f64| self.dist(x + (c[0] - x) * u, y + (c[1] - y) * u, z).is_some_and(|d| d.0 > -1e-3);
        (inside(0.1) && inside(0.4) && inside(0.7)).then_some(c)
    }

    /// wie oben, höchstens `most` entfernt
    pub fn corner(&self, x: f64, y: f64, z: f64, most: f64) -> Option<[f64; 2]> {
        // je Richtung (16 Teile) die Bahn, die am weitesten reicht
        let mut dirs: [Option<(f64, [f64; 2], &Seg)>; 16] = [None; 16];
        for s in self.near(x, y) {
            let Some((d, n)) = self.one(s, x, y, z, most) else { continue };
            let k = ((n[1].atan2(n[0]) / std::f64::consts::TAU + 0.5) * 16.0) as usize % 16;
            if d > -most && dirs[k].is_none_or(|b| d < b.0) {
                dirs[k] = Some((d, n, s));
            }
        }
        let mut best: Option<(f64, [f64; 2])> = None;
        for a in 0..16 {
            for b in a + 1..16 {
                let (Some(p), Some(q)) = (dirs[a], dirs[b]) else { continue };
                let c = p.1[0] * q.1[0] + p.1[1] * q.1[1];
                if !(-0.97..0.9).contains(&c) {
                    continue;
                }
                let at = self.meet(x, y, most, |x, y| Some([self.one(p.2, x, y, z, f64::INFINITY)?, self.one(q.2, x, y, z, f64::INFINITY)?]));
                let Some(at) = at else { continue };
                let l = (at[0] - x).hypot(at[1] - y);
                // wirklich am Rand? Sonst hat eine andere Bahn die Ecke schon weggefräst
                if best.is_none_or(|b| l < b.0) && self.dist(at[0], at[1], z).is_some_and(|d| d.0 > -2e-3) {
                    best = Some((l, at));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Stelle, an der sich die Kante auf Höhe `up` (Wand) und die auf Höhe `down` (Ende eines Stegs) treffen
    pub fn crossing(&self, x: f64, y: f64, up: f64, down: f64, most: f64) -> Option<[f64; 2]> {
        self.meet(x, y, most, |x, y| Some([self.dist(x, y, up)?, self.dist(x, y, down)?]))
    }

    /// nächster Punkt am Rand der Spur auf Höhe z: Verschiebung (mm) und Richtung ins Material; None = weiter als `most` weg
    pub fn snap(&self, x: f64, y: f64, z: f64, most: f64) -> Option<([f64; 2], [f64; 2])> {
        let (mut px, mut py) = (x, y);
        let mut dir = [0.0, 0.0];
        // in Ecken liegt der nächste Rand an einer anderen Bahn: ein paar Mal nachrücken
        let (mut k, mut end) = (0, 4);
        while k < end {
            let (d, n) = self.dist(px, py, z)?;
            if d.abs() > most {
                return None;
            }
            if k > 0 && d.abs() < 1e-4 {
                break;
            }
            k += 1;
            // dahinter läuft noch eine Bahn, ihr näherer Rand liegt aber zurück in der ersten Spur (spitzer Fräser genau auf der
            // Wand): weiter in dieselbe Richtung, bis auf ihre andere Seite
            if k > 1 && d < 0.0 && end < 8 && n[0] * dir[0] + n[1] * dir[1] < -0.3 {
                end += 1;
                px -= d * dir[0];
                py -= d * dir[1];
                continue;
            }
            dir = n;
            px -= d * n[0];
            py -= d * n[1];
        }
        let sh = [px - x, py - y];
        (sh[0].hypot(sh[1]) <= most).then_some((sh, dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simcarve::Opts;
    use std::sync::Arc;

    /// Kreisnut (Mitte 20, 20, Bahn Ø 20) mit 4-mm-Fräser in drei Tiefen, in der letzten mit Steg
    fn ring(kind: &str) -> (Live, Arc<Prog>, Cuts) {
        let mut t = String::from("G0 Z5\nG0 X30 Y20\n");
        for z in [1.0, 2.0, 3.0] {
            t += &format!("G1 Z-{z} F300\n");
            for k in 1..=180 {
                let a = k as f64 * 2.0f64.to_radians();
                let zz = if z == 3.0 && (80..100).contains(&k) { -1.5 } else { -z };
                t += &format!("G1 X{:.4} Y{:.4} Z{zz}\n", 20.0 + 10.0 * a.cos(), 20.0 + 10.0 * a.sin());
            }
        }
        let p = crate::gcodesim::parse(&t, &crate::gcodesim::Options::default());
        let p = Arc::new(crate::simmatview::carve_prog(&p, &Arc::new(t.to_string()), None));
        let o: Opts = serde_json::from_value(serde_json::json!({ "kind": "mill", "thickness": 3.0, "tools": [{ "type": kind, "diameter": 4, "angle": 90 }] })).unwrap();
        let mut l = Live::create(p.clone(), &o).unwrap();
        l.set_fine(true);
        l.run_to(p.n, 0.0);
        let mut c = Cuts::new(&l, 0.25);
        c.advance(&l, &p, (0, 0.0), (p.n, 0.0));
        (l, p, c)
    }

    /// überall am Ring liegt die Kante auf dem echten Kreis, auch neben dem Steg
    #[test]
    fn edge_points_lie_on_the_real_circle() {
        let (_, _, c) = ring("endmill");
        assert!(c.flat_only && c.known());
        for k in 0..720 {
            let a = (k as f64 * 0.5).to_radians();
            for (r, want, out) in [(12.3, 12.0, 1.0), (11.8, 12.0, 1.0), (7.8, 8.0, -1.0), (8.2, 8.0, -1.0)] {
                let (x, y) = (20.0 + r * a.cos(), 20.0 + r * a.sin());
                let (sh, n) = c.snap(x, y, -0.7, 0.6).expect("Kante");
                let got = (x + sh[0] - 20.0).hypot(y + sh[1] - 20.0);
                assert!((got - want).abs() < 0.004, "{k} {r} {got}");
                // Richtung zeigt ins Material
                assert!((n[0] * a.cos() + n[1] * a.sin()) * out > 0.99);
            }
        }
        // mitten in der Nut und weit weg gibt es keine Kante
        assert!(c.snap(30.0, 20.0, -0.7, 0.6).is_none());
        assert!(c.snap(3.0, 3.0, -0.7, 0.6).is_none());
    }

    /// dieselbe Bahn in mehreren Tiefen wird nur einmal gemerkt; V-Fräser: Radius nach der Höhe
    #[test]
    fn passes_are_merged_and_a_v_bit_gets_narrower() {
        let (l, p, mut c) = ring("endmill");
        assert!(c.segs.len() < 260, "{}", c.segs.len());
        c.clear();
        assert!(c.snap(32.1, 20.0, -0.7, 0.6).is_none());
        // in Stücken (auch mitten in einer Bewegung) dasselbe Ergebnis
        let mut at = (0, 0.0);
        while at.0 < p.n {
            let to = if at.1 > 0.0 { (at.0 + 1, 0.0) } else { (at.0, 0.5) };
            c.advance(&l, &p, at, to);
            at = to;
        }
        assert!(c.snap(32.1, 20.0, -0.7, 0.6).is_some());
        let (_, _, v) = ring("vbit");
        assert!(!v.flat_only);
        // 90°: Spitze auf −3, auf Höhe −2 ist die Spur 1 mm breit je Seite
        let (sh, _) = v.snap(20.0, 31.2, -2.0, 0.6).unwrap();
        assert!((31.2 + sh[1] - 31.0).abs() < 0.01, "{}", sh[1]);
    }

    /// um ein Rechteck herum: die vier Ecken liegen genau auf der Spitze, an den geraden Seiten gibt es keine
    #[test]
    fn sharp_corners_are_found() {
        let t = "G0 Z5\nG0 X8 Y8\nG1 Z-3 F300\nG1 X32\nG1 Y27\nG1 X8\nG1 Y8\nG0 Z5\n";
        let p = crate::gcodesim::parse(t, &crate::gcodesim::Options::default());
        let p = Arc::new(crate::simmatview::carve_prog(&p, &Arc::new(t.to_string()), None));
        let o: Opts = serde_json::from_value(serde_json::json!({ "kind": "mill", "thickness": 3.0, "tools": [{ "type": "endmill", "diameter": 4 }] })).unwrap();
        let l = Live::create(p.clone(), &o).unwrap();
        let mut c = Cuts::new(&l, 0.25);
        c.advance(&l, &p, (0, 0.0), (p.n, 0.0));
        for (x, y) in [(10.0, 10.0), (30.0, 10.0), (30.0, 25.0), (10.0, 25.0)] {
            for (dx, dy) in [(0.1, 0.2), (-0.2, 0.1), (0.2, -0.15), (-0.1, -0.2)] {
                let q = c.corner(x + dx, y + dy, -1.5, 0.6).expect("Ecke");
                assert!((q[0] - x).hypot(q[1] - y) < 1e-3, "{q:?}");
            }
        }
        assert!(c.corner(20.0, 10.1, -1.5, 0.6).is_none());
        // außen ist die Nut rund: keine Spitze
        assert!(c.corner(8.0 - 1.4, 8.0 - 1.4, -1.5, 0.6).is_none());
        let (_, _, r) = ring("endmill");
        assert!(r.corner(32.1, 20.0, -0.7, 0.6).is_none());
    }

    /// sehr spitze Ecke (40 Grad): auch von weiter innen im Material gefunden
    #[test]
    fn very_sharp_tips_are_found() {
        // Werkstück-Ecke bei (30, 20), 40 Grad, zeigt nach rechts; Bahn 2 mm daneben
        let h = 20f64.to_radians();
        let tip = 30.0 + 2.0 / h.sin();
        let (bx, by) = (tip - 25.0 * h.cos(), 25.0 * h.sin());
        let t = format!("G0 Z5\nG0 X{bx:.4} Y{:.4}\nG1 Z-3 F300\nG1 X{tip:.4} Y20\nG1 X{bx:.4} Y{:.4}\nG0 Z5\n", 20.0 + by, 20.0 - by);
        let p = crate::gcodesim::parse(&t, &crate::gcodesim::Options::default());
        let p = Arc::new(crate::simmatview::carve_prog(&p, &Arc::new(t.to_string()), None));
        let o: Opts = serde_json::from_value(serde_json::json!({ "kind": "mill", "thickness": 3.0, "tools": [{ "type": "endmill", "diameter": 4 }] })).unwrap();
        let l = Live::create(p.clone(), &o).unwrap();
        let mut c = Cuts::new(&l, 0.15);
        c.advance(&l, &p, (0, 0.0), (p.n, 0.0));
        for (dx, dy) in [(-0.2, 0.0), (-0.5, 0.1), (-0.8, -0.15)] {
            let q = c.far_corner(30.0 + dx, 20.0 + dy, -1.5, 0.33).unwrap_or_else(|| panic!("{dx} {dy}"));
            assert!((q[0] - 30.0).hypot(q[1] - 20.0) < 2e-3, "{q:?}");
        }
    }
}
