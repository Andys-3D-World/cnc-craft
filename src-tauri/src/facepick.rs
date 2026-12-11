//! FLÄCHEN AN EINEM 3D-MODELL ANKLICKEN: Strahl aus der Kamera, getroffenes Dreieck, zusammenhängende Fläche
//! (Nachbarn, die sich um höchstens einen Winkel neigen). Nur Rechnung – Fenster: src-ui/c3dh.rs.

use std::collections::HashMap;

pub type P3 = [f64; 3];

/// Kamera wie in src-ui/viewer3d.rs: Blick = verschieben(pan, −dist) · drehen um x (pitch) · drehen um z (yaw) · −Mitte,
/// Öffnungswinkel 0,6. nx/ny = Stelle im Bild von −1 bis 1 (ny nach oben), aspect = Breite / Höhe. Antwort: Anfang, Richtung
#[allow(clippy::too_many_arguments)]
pub fn ray(yaw: f64, pitch: f64, dist: f64, pan: [f64; 2], center: P3, aspect: f64, nx: f64, ny: f64) -> (P3, P3) {
    let k = (0.6f64 / 2.0).tan();
    let (sp, cp) = pitch.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    // Drehung rückwärts
    let back = |p: P3| -> P3 {
        let q = [p[0], cp * p[1] + sp * p[2], -sp * p[1] + cp * p[2]];
        [cy * q[0] + sy * q[1], -sy * q[0] + cy * q[1], q[2]]
    };
    let o = back([-pan[0], -pan[1], dist]);
    (std::array::from_fn(|i| o[i] + center[i]), back([nx * k * aspect, ny * k, -1.0]))
}

/// Nummer des vordersten getroffenen Dreiecks (9 Zahlen je Dreieck)
pub fn hit(pos: &[f64], o: P3, d: P3) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, t) in pos.chunks_exact(9).enumerate() {
        let v = |k: usize| [t[k], t[k + 1], t[k + 2]];
        let (a, b, c) = (v(0), v(3), v(6));
        let (e1, e2) = (sub(b, a), sub(c, a));
        let p = cross(d, e2);
        let det = dot(e1, p);
        if det.abs() < 1e-14 {
            continue;
        }
        let s = sub(o, a);
        let u = dot(s, p) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = cross(s, e1);
        let w = dot(d, q) / det;
        if w < 0.0 || u + w > 1.0 {
            continue;
        }
        let z = dot(e2, q) / det;
        if z > 1e-9 && best.is_none_or(|x| z < x.0) {
            best = Some((z, i));
        }
    }
    best.map(|x| x.1)
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Nachbarschaft der Dreiecke (gemeinsame Kante) und ihre Richtung
pub struct Mesh {
    near: Vec<[u32; 3]>,
    n: Vec<P3>,
}
const NONE: u32 = u32::MAX;

impl Mesh {
    pub fn new(pos: &[f64]) -> Mesh {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in pos {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        let grid = ((hi - lo).max(1e-6) * 1e-6).max(1e-9);
        let mut ids: HashMap<[i64; 3], u32> = HashMap::with_capacity(pos.len() / 18 + 1);
        let idx: Vec<u32> = pos
            .chunks_exact(3)
            .map(|p| {
                let k = [0, 1, 2].map(|i| (p[i] / grid).round() as i64);
                let n = ids.len() as u32;
                *ids.entry(k).or_insert(n)
            })
            .collect();
        let count = pos.len() / 9;
        let mut near = vec![[NONE; 3]; count];
        let mut edge: HashMap<(u32, u32), (u32, u8)> = HashMap::with_capacity(count * 2);
        for t in 0..count {
            for e in 0..3 {
                let (a, b) = (idx[t * 3 + e], idx[t * 3 + (e + 1) % 3]);
                let key = (a.min(b), a.max(b));
                match edge.get(&key) {
                    Some(&(o, oe)) if o as usize != t => {
                        near[t][e] = o;
                        near[o as usize][oe as usize] = t as u32;
                    }
                    _ => {
                        edge.insert(key, (t as u32, e as u8));
                    }
                }
            }
        }
        let n = pos
            .chunks_exact(9)
            .map(|t| {
                let v = |k: usize| [t[k], t[k + 1], t[k + 2]];
                let c = cross(sub(v(3), v(0)), sub(v(6), v(0)));
                let l = dot(c, c).sqrt();
                if l > 0.0 {
                    c.map(|x| x / l)
                } else {
                    [0.0; 3]
                }
            })
            .collect();
        Mesh { near, n }
    }
    /// alle Dreiecke, die von `start` aus über Kanten mit höchstens `deg` Grad Knick erreichbar sind
    pub fn patch(&self, start: usize, deg: f64) -> Vec<u32> {
        if start >= self.near.len() {
            return vec![];
        }
        let lim = deg.clamp(0.0, 180.0).to_radians().cos() - 1e-9;
        let mut seen = vec![false; self.near.len()];
        seen[start] = true;
        let mut out = vec![start as u32];
        let mut i = 0;
        while i < out.len() {
            let t = out[i] as usize;
            i += 1;
            for &k in &self.near[t] {
                if k == NONE || seen[k as usize] {
                    continue;
                }
                let empty = self.n[k as usize] == [0.0; 3] || self.n[t] == [0.0; 3];
                if empty || dot(self.n[t], self.n[k as usize]) >= lim {
                    seen[k as usize] = true;
                    out.push(k);
                }
            }
        }
        out.sort_unstable();
        out
    }
}

/// Auswahl nach einem Klick: war das getroffene Dreieck schon gewählt, kommt seine Fläche heraus, sonst dazu
pub fn toggle(sel: &mut Vec<u32>, tri: u32, patch: &[u32]) {
    if sel.binary_search(&tri).is_ok() {
        sel.retain(|t| patch.binary_search(t).is_err());
    } else {
        sel.extend_from_slice(patch);
        sel.sort_unstable();
        sel.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Würfel 0…10, 12 Dreiecke (unten 0/1, oben 2/3, vorn 4/5 …)
    fn cube() -> Vec<f64> {
        let c = |i: usize| [if i & 1 == 0 { 0.0 } else { 10.0 }, if i & 2 == 0 { 0.0 } else { 10.0 }, if i & 4 == 0 { 0.0 } else { 10.0 }];
        [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]]
            .iter()
            .flat_map(|q| q.iter().flat_map(|&i| c(i)).collect::<Vec<f64>>())
            .collect()
    }

    #[test]
    fn looking_from_above() {
        // pitch 0: Kamera genau über der Mitte, Blick nach unten
        let (o, d) = ray(0.0, 0.0, 50.0, [0.0, 0.0], [5.0, 5.0, 5.0], 1.5, 0.0, 0.0);
        assert!((o[0] - 5.0).abs() < 1e-9 && (o[1] - 5.0).abs() < 1e-9 && (o[2] - 55.0).abs() < 1e-9);
        assert!(d[2] < -0.99);
        assert!(matches!(hit(&cube(), o, d), Some(2 | 3)));
        // rechts im Bild = rechts am Modell
        let (_, d) = ray(0.0, 0.0, 50.0, [0.0, 0.0], [5.0, 5.0, 5.0], 1.5, 0.2, 0.0);
        assert!(d[0] > 0.0 && d[1].abs() < 1e-9);
        // daneben
        let (o, d) = ray(0.0, 0.0, 50.0, [0.0, 0.0], [5.0, 5.0, 5.0], 1.5, 0.9, 0.0);
        assert_eq!(hit(&cube(), o, d), None);
    }

    #[test]
    fn ray_is_the_inverse_of_the_picture() {
        // Punkt wie in viewer3d.rs ins Bild rechnen, der Strahl muss wieder durch ihn gehen
        let (yaw, pitch, dist, pan, c, asp) = (-0.5f64, -1.0f64, 80.0f64, [3.0, -2.0], [5.0, 4.0, 3.0], 1.6);
        for p in [[0.0, 0.0, 0.0], [10.0, 2.0, 7.0], [5.0, 4.0, 3.0]] {
            let q = sub(p, c);
            let z = [yaw.cos() * q[0] - yaw.sin() * q[1], yaw.sin() * q[0] + yaw.cos() * q[1], q[2]];
            let e = [z[0] + pan[0], pitch.cos() * z[1] - pitch.sin() * z[2] + pan[1], pitch.sin() * z[1] + pitch.cos() * z[2] - dist];
            let f = 1.0 / 0.3f64.tan();
            let (nx, ny) = (f / asp * e[0] / -e[2], f * e[1] / -e[2]);
            let (o, d) = ray(yaw, pitch, dist, pan, c, asp, nx, ny);
            let v = sub(p, o);
            let x = cross(v, d);
            assert!(dot(x, x).sqrt() / dot(d, d).sqrt() < 1e-6, "{p:?}");
            assert!(dot(v, d) > 0.0);
        }
    }

    #[test]
    fn one_side_of_the_cube() {
        let m = Mesh::new(&cube());
        assert_eq!(m.patch(2, 10.0), vec![2, 3]);
        assert_eq!(m.patch(11, 10.0), vec![10, 11]);
        assert_eq!(m.patch(2, 90.0).len(), 12);
        assert!(m.patch(99, 10.0).is_empty());
    }

    #[test]
    fn clicking_twice_removes_again() {
        let m = Mesh::new(&cube());
        let mut s = vec![];
        toggle(&mut s, 2, &m.patch(2, 10.0));
        toggle(&mut s, 10, &m.patch(10, 10.0));
        assert_eq!(s, vec![2, 3, 10, 11]);
        toggle(&mut s, 3, &m.patch(3, 10.0));
        assert_eq!(s, vec![10, 11]);
    }
}
