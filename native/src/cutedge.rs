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
        Cuts { x0: l.x0, y0: l.y0, size, nx, ny, around: 3.0 * cell, fields: vec![vec![]; nx * ny], segs: vec![], same: HashMap::new(), tail: None, tools, entries: 0, flat_only }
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

    /// Abstand zum Rand von allem, was auf Höhe z weggefräst ist (über 0 = Material), und die Richtung ins Material
    fn dist(&self, x: f64, y: f64, z: f64) -> Option<(f64, [f64; 2])> {
        let (i, j) = ((x - self.x0) / self.size, (y - self.y0) / self.size);
        let i = i.clamp(0.0, (self.nx - 1) as f64) as usize;
        let j = j.clamp(0.0, (self.ny - 1) as f64) as usize;
        let mut best: Option<(f64, [f64; 2])> = None;
        for s in self.fields[j * self.nx + i].iter().map(|&k| &self.segs[k as usize]).chain(&self.tail) {
            let (za, zb) = (s.a[2], s.b[2]);
            if za.min(zb) > z {
                continue;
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
            if best.is_some_and(|b| l - c.r >= b.0) {
                continue;
            }
            let up = z - (za + (zb - za) * (u0 + (u1 - u0) * t));
            let r = c.radius(up.max(0.0));
            if l < 1e-9 || best.is_some_and(|b| l - r >= b.0) {
                continue;
            }
            best = Some((l - r, [v[0] / l, v[1] / l]));
        }
        best
    }

    /// nächster Punkt am Rand der Spur auf Höhe z: Verschiebung (mm) und Richtung ins Material; None = weiter als `most` weg
    pub fn snap(&self, x: f64, y: f64, z: f64, most: f64) -> Option<([f64; 2], [f64; 2])> {
        let (mut px, mut py) = (x, y);
        let mut dir = [0.0, 0.0];
        // in Ecken liegt der nächste Rand an einer anderen Bahn: ein paar Mal nachrücken
        for k in 0..4 {
            let (d, n) = self.dist(px, py, z)?;
            if d.abs() > most {
                return None;
            }
            if k > 0 && d.abs() < 1e-4 {
                break;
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
        let p = Arc::new(crate::simmatview::carve_prog(&p, &t, None));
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
}
