//! ECKIGE ROHRE ZUSCHNEIDEN: dieselben Schnitte wie bei runden Rohren (tubecut.rs) für quadratische und rechteckige. Abgewickelt
//! wird genau wie die Drehachse es mit „Schnitte um die Ecken“ erwartet (rotarystock.rs `faces`): Y 0 = Anfang des ebenen Teils
//! von Fläche 1, dann der Bogen der Ecke, Fläche 2 … Der Strahl steht senkrecht zur Oberfläche, an der Ecke dreht er mit.
//!
//! Querschnitt: Fläche 1 liegt oben, Fläche 2 auf der Seite, zu der Y wächst. `turn` = 0 heißt oben, 90 heißt Fläche 2.
use crate::tubecut::{inset, inside, sin_cos, Bad, End, Flat};
use std::f64::consts::PI;

const LAYERS: usize = 9;

/// Öffnung auf einer Fläche: für ein rundes oder eckiges Teil, das hindurchgeht
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub x: f64,
    /// Fläche 0 … 3 und Versatz neben ihre Mitte (zur nächsten Fläche hin)
    pub face: usize,
    pub off: f64,
    /// Maß des Teils längs und quer zum Rohr; `round` = Durchmesser `along`
    pub along: f64,
    pub across: f64,
    pub round: bool,
    /// Winkel zwischen den Achsen
    pub angle: f64,
    pub play: f64,
    pub through: bool,
}

#[derive(Clone, Debug)]
pub struct BoxTube {
    /// außen: Breite von Fläche 1 und Höhe
    pub w: f64,
    pub h: f64,
    /// äußerer Eckenradius
    pub r: f64,
    pub wall: f64,
    /// Länge von Mitte zu Mitte wie bei runden Rohren
    pub len: f64,
    pub start: End,
    pub end: End,
    pub holes: Vec<Hole>,
    pub kerf: f64,
}

impl BoxTube {
    /// ebene Breite von Fläche `k`, Abstand der Fläche zur Achse
    pub fn face(&self, k: usize) -> [f64; 2] {
        if k % 2 == 0 { [self.w - 2.0 * self.r, self.h / 2.0] } else { [self.h - 2.0 * self.r, self.w / 2.0] }
    }
    pub fn arc(&self) -> f64 {
        self.r * PI / 2.0
    }
    pub fn around(&self) -> f64 {
        (0..4).map(|k| self.face(k)[0] + self.arc()).sum()
    }
    /// Y, bei dem der ebene Teil von Fläche `k` anfängt
    pub fn from(&self, k: usize) -> f64 {
        (0..k).map(|k| self.face(k)[0] + self.arc()).sum()
    }
    /// Stelle `u` der Abwicklung: Punkt der Oberfläche im Querschnitt (Seite, hoch) und die Richtung nach außen
    pub fn spot(&self, u: f64) -> ([f64; 2], [f64; 2]) {
        let mut u = u.rem_euclid(self.around());
        for k in 0..4 {
            let ([flat, far], (s, c)) = (self.face(k), sin_cos(90.0 * k as f64));
            // Fläche k liegt um k · 90° verdreht
            let turn = |p: [f64; 2]| [p[0] * c + p[1] * s, p[1] * c - p[0] * s];
            if u <= flat {
                return (turn([u - flat / 2.0, far]), turn([0.0, 1.0]));
            }
            u -= flat;
            if u <= self.arc() || k == 3 {
                let (s, c) = (u / self.r.max(1e-9)).min(PI / 2.0).sin_cos();
                return (turn([flat / 2.0 + self.r * s, far - self.r + self.r * c]), turn([s, c]));
            }
            u -= self.arc();
        }
        unreachable!()
    }
    /// Abstand vom Bezugspunkt an der Stelle `u`, über die ganze Wand; `flip` = von der anderen Seite gesehen
    fn cut(&self, e: &End, u: f64, flip: bool) -> Option<f64> {
        let ((q, n), (s, c)) = (self.spot(u), sin_cos(e.turn()));
        let mut top = f64::MIN;
        for k in 0..LAYERS {
            let d = self.wall * k as f64 / (LAYERS - 1) as f64;
            let (y, z) = (q[0] - n[0] * d, q[1] - n[1] * d);
            let up = y * s + z * c;
            top = top.max(e.cut(y * c - z * s, if flip { -up } else { up })?);
        }
        Some(top)
    }
    /// Stellen rundherum, an denen gerechnet wird: jede Kante genau, dazwischen fein
    fn steps(&self) -> Vec<f64> {
        let mut out = vec![0.0];
        for k in 0..4 {
            let (a, flat, arc) = (self.from(k), self.face(k)[0], self.arc());
            let n = (flat / 0.8).ceil().clamp(1.0, 1000.0);
            out.extend((1..=n as usize).map(|i| a + flat * i as f64 / n));
            let n = if arc > 0.0 { (arc / 0.3).ceil().clamp(12.0, 200.0) } else { 0.0 };
            out.extend((1..=n as usize).map(|i| a + flat + arc * i as f64 / n));
        }
        let all = self.around();
        *out.last_mut().unwrap() = all;
        out
    }
    /// Umriss einer Öffnung in der Abwicklung; die ganze Wand ist frei, auch wenn das Teil schräg hindurchgeht
    fn hole(&self, h: &Hole, far: bool) -> Option<Vec<[f64; 2]>> {
        let k = (h.face + 2 * far as usize) % 4;
        let ([flat, up], (st, ct)) = (self.face(k), sin_cos(h.angle));
        let (along, across) = (h.along / 2.0 + h.play, if h.round { h.along } else { h.across } / 2.0 + h.play);
        // gegenüber läuft die Abwicklung andersherum
        let off = if far { -h.off } else { h.off };
        // die Öffnung bleibt im ebenen Teil und neben den Wänden links und rechts
        if off.abs() + across > flat / 2.0 + self.r - self.r.max(self.wall) + 1e-9 || !(along > 0.0 && across > 0.0) {
            return None;
        }
        // Mitte an der Innen- und an der Außenseite der Wand
        let [a, b] = [up - self.wall, up].map(|z| if far { -z } else { z } * ct / st);
        let (lo, hi) = (h.x + a.min(b), h.x + a.max(b));
        let mid = self.from(k) + flat / 2.0 + off;
        if !h.round {
            let (x, y) = (along / st - self.kerf / 2.0, across - self.kerf / 2.0);
            if y <= 0.0 || hi - lo + 2.0 * x <= 0.0 {
                return None;
            }
            return Some(vec![[lo - x, mid - y], [hi + x, mid - y], [hi + x, mid + y], [lo - x, mid + y]]);
        }
        if along <= self.kerf / 2.0 {
            return None;
        }
        let n = ((along * 2.0 * PI / 0.6).ceil() as usize).clamp(48, 480) / 4 * 4;
        let ring = |c: f64, s: f64, m: f64| [m + along * c / st, mid + along * s];
        let mut out = vec![];
        for i in 0..=n {
            // rechte Hälfte an der weitesten, linke an der nächsten Stelle: dazwischen gerade
            let (s, c) = sin_cos(-90.0 + 180.0 * i as f64 / n as f64);
            out.push(ring(c, s, hi));
        }
        for i in 0..=n {
            let (s, c) = sin_cos(90.0 + 180.0 * i as f64 / n as f64);
            out.push(ring(c, s, lo));
        }
        out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
        if (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-6 {
            out.pop();
        }
        Some(inset(&out, self.kerf / 2.0))
    }

    pub fn flat(&self) -> Result<Flat, Bad> {
        let small = self.w.min(self.h);
        let all = [self.w, self.h, self.r, self.wall, self.len, self.kerf];
        if all.iter().any(|v| !v.is_finite()) || !(small > 0.0 && self.wall > 0.0 && 2.0 * self.wall <= small && self.r >= 0.0 && 2.0 * self.r <= small && self.len > 0.0 && self.kerf >= 0.0) {
            return Err(Bad::Size);
        }
        let (around, steps, half) = (self.around(), self.steps(), self.kerf / 2.0);
        let mut ends = [vec![], vec![]];
        for (k, e) in [self.start, self.end].iter().enumerate() {
            let side = if k == 0 { -1.0 } else { 1.0 };
            let edge = |u: f64| self.cut(e, u, k == 1).map(|s| if k == 0 { s } else { self.len - s }).ok_or(Bad::Wide(k));
            for &y in &steps {
                // Hülle eines Kreises mit halber Schnittbreite, auf der Abfallseite
                let mut x = f64::NAN;
                for j in -8i32..=8 {
                    let d = half * j as f64 / 8.0;
                    let s = edge(y + d)? + side * (half * half - d * d).max(0.0).sqrt();
                    x = if x.is_nan() || (s - x) * side > 0.0 { s } else { x };
                    if half == 0.0 {
                        break;
                    }
                }
                ends[k].push([x, y]);
            }
        }
        let gap: Vec<f64> = ends[0].iter().zip(&ends[1]).map(|(a, b)| b[0] - a[0] - self.kerf).collect();
        let (short, long) = gap.iter().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
        if short < 1.0 {
            return Err(Bad::Short);
        }
        let ends = ends.map(|e| straight(&e));
        let mut holes: Vec<(usize, Vec<[f64; 2]>)> = vec![];
        for (i, h) in self.holes.iter().enumerate() {
            for far in [false, true].into_iter().take(1 + h.through as usize) {
                let pts = self.hole(h, far).ok_or(Bad::HoleWide(i))?;
                // auch zwischen den Ecken einer eckigen Öffnung prüfen
                let edge = (0..pts.len()).flat_map(|k| (0..8).map(move |j| (k, j as f64 / 8.0))).map(|(k, t)| {
                    let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
                });
                if edge.into_iter().any(|p| p[0] < x_at(&ends[0], p[1]) + 0.5 || p[0] > x_at(&ends[1], p[1]) - 0.5) {
                    return Err(Bad::HoleEnd(i));
                }
                holes.push((i, pts));
            }
        }
        for (k, a) in holes.iter().enumerate() {
            for b in &holes[k + 1..] {
                if meet(&a.1, &b.1) {
                    return Err(Bad::HoleHole(a.0.min(b.0), a.0.max(b.0)));
                }
            }
        }
        Ok(Flat { around, ends, holes: holes.into_iter().map(|h| h.1).collect(), zero_y: self.face(0)[0] / 2.0, short, long })
    }
}

/// berühren oder überdecken sich zwei Umrisse (auch wenn keiner eine Ecke im anderen hat)?
fn meet(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let cross = |i: usize, j: usize| {
        let (p, q, r, s) = (a[i], a[(i + 1) % a.len()], b[j], b[(j + 1) % b.len()]);
        side(p, q, r) * side(p, q, s) <= 0.0 && side(r, s, p) * side(r, s, q) <= 0.0 && p[0].max(q[0]) >= r[0].min(s[0]) && r[0].max(s[0]) >= p[0].min(q[0])
            && p[1].max(q[1]) >= r[1].min(s[1]) && r[1].max(s[1]) >= p[1].min(q[1])
    };
    inside(b, a[0]) || inside(a, b[0]) || (0..a.len()).any(|i| (0..b.len()).any(|j| cross(i, j)))
}

/// X einer Endlinie an der Stelle `y` (Punkte nach Y geordnet)
pub fn x_at(end: &[[f64; 2]], y: f64) -> f64 {
    let k = end.partition_point(|p| p[1] <= y).clamp(1, end.len() - 1);
    let (a, b) = (end[k - 1], end[k]);
    a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0)
}
/// Punkte, die auf einer Geraden liegen (0,001 mm), fallen weg: auf einer Fläche fährt die Maschine dann in einem Zug
fn straight(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = vec![p[0]];
    let mut from = 0;
    for to in 2..p.len() {
        let on = |i: usize| (p[from][0] + (p[to][0] - p[from][0]) * (p[i][1] - p[from][1]) / (p[to][1] - p[from][1]) - p[i][0]).abs() < 0.001;
        if !(from + 1..to).all(on) {
            from = to - 1;
            out.push(p[from]);
        }
    }
    out.push(p[p.len() - 1]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 60 × 40, Wand 3, Ecke 5: ebene Teile 50 und 30, Bögen 7,854, Umfang 191,416
    fn tube() -> BoxTube {
        BoxTube { w: 60.0, h: 40.0, r: 5.0, wall: 3.0, len: 300.0, start: End::Straight, end: End::Straight, holes: vec![], kerf: 0.0 }
    }
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 2e-3
    }

    #[test]
    fn the_band_is_the_one_of_the_rotary_axis() {
        use crate::rotarystock::{bend, faces, perimeter, RotaryStock};
        let t = tube();
        let s = RotaryStock { around: true, corner: Some(5.0), ..serde_json::from_value(serde_json::json!({ "shape": "rect", "width": 60, "height": 40 })).unwrap() };
        assert!(near(t.around(), 191.416) && near(perimeter(&s), t.around()) && bend(&s) == 5.0);
        for (k, f) in faces(&s).iter().enumerate() {
            assert!(near(f.start, t.from(k)) && near(f.center, t.from(k) + t.face(k)[0] / 2.0) && f.apothem == t.face(k)[1]);
        }
        // Mitten der Flächen und die Mitte der ersten Ecke
        for (k, w) in [[0.0, 20.0], [30.0, 0.0], [0.0, -20.0], [-30.0, 0.0]].into_iter().enumerate() {
            let (q, n) = t.spot(t.from(k) + t.face(k)[0] / 2.0);
            assert!(near(q[0], w[0]) && near(q[1], w[1]) && near(n[0] * t.face(k)[1], w[0]) && near(n[1] * t.face(k)[1], w[1]), "{k}");
        }
        let (q, n) = t.spot(50.0 + t.arc() / 2.0);
        assert!(near(q[0], 25.0 + 5.0 * 0.70711) && near(q[1], 15.0 + 5.0 * 0.70711) && near(n[0], n[1]));
    }

    #[test]
    fn straight_ends_are_one_line() {
        let f = tube().flat().unwrap();
        assert_eq!(f.ends[0], [[0.0, 0.0], [0.0, f.around]]);
        assert_eq!((f.ends[1][0], f.short, f.long, f.zero_y), ([300.0, 0.0], 300.0, 300.0, 25.0));
        // Schnittbreite 2: beide Linien 1 mm ins Abfallstück
        let f = BoxTube { kerf: 2.0, ..tube() }.flat().unwrap();
        assert!(near(f.ends[0][0][0], -1.0) && near(f.ends[1][0][0], 301.0) && near(f.short, 300.0));
    }

    /// Gehrung 45° für einen Rahmen: oben außen 20 → +20, unten zählt die Innenseite der Wand (−17), die Seiten sind schräge Geraden
    #[test]
    fn miters_for_a_frame() {
        let m = |turn| End::Miter { angle: 45.0, turn };
        let t = BoxTube { start: m(0.0), end: m(180.0), ..tube() };
        let f = t.flat().unwrap();
        let at = |k: usize, u: f64| x_at(&f.ends[k], u);
        assert!(near(at(0, 25.0), 20.0) && near(at(0, 3.0), 20.0) && near(at(0, t.from(2) + 9.0), -17.0));
        assert!(near(at(0, t.from(1) + 15.0), 0.0) && near(at(0, t.from(1) + 5.0), 10.0) && near(at(0, t.from(3) + 5.0), -10.0));
        assert!(near(at(1, 25.0), 280.0) && near(at(1, t.from(2) + 9.0), 317.0));
        assert!(near(f.short, 260.0) && near(f.long, 334.0));
        // auf den Flächen reichen die Kanten: nur die Bögen haben Zwischenpunkte
        for k in 0..4 {
            let (a, b) = (t.from(k) + 0.01, t.from(k) + t.face(k)[0] - 0.01);
            assert!(!f.ends[0].iter().any(|p| p[1] > a && p[1] < b), "{k}");
        }
        // über Fläche 2 gekippt: oben gerade schräg, Seite 30 außen
        let f = BoxTube { start: m(90.0), ..tube() }.flat().unwrap();
        assert!(near(x_at(&f.ends[0], 25.0), 0.0) && near(x_at(&f.ends[0], 35.0), 10.0) && near(x_at(&f.ends[0], t.from(1) + 15.0), 30.0));
    }

    /// Gegenprobe im Raum: Sattel und Gehrung – kein Punkt der Wand steckt im anderen Teil, und überall berührt es
    #[test]
    fn nothing_sticks_into_the_other_part() {
        let ends = [
            End::Saddle { dia: 80.0, angle: 90.0, off: 0.0, turn: 0.0 },
            End::Saddle { dia: 90.0, angle: 60.0, off: 4.0, turn: 90.0 },
            End::Miter { angle: 30.0, turn: 37.0 },
        ];
        for e in ends {
            for k in 0..2 {
                let t = if k == 0 { BoxTube { start: e, ..tube() } } else { BoxTube { end: e, ..tube() } };
                let f = t.flat().unwrap();
                for i in 0..400 {
                    let u = f.around * i as f64 / 400.0;
                    let (q, n) = t.spot(u);
                    let x = if k == 0 { x_at(&f.ends[0], u) } else { t.len - x_at(&f.ends[1], u) };
                    let (s, c) = e.turn().to_radians().sin_cos();
                    let close = (0..=30).map(|j| 0.1 * j as f64).map(|d| {
                        let (y, z) = (q[0] - n[0] * d, q[1] - n[1] * d);
                        let (side, up) = (y * c - z * s, (y * s + z * c) * if k == 0 { 1.0 } else { -1.0 });
                        match e {
                            End::Saddle { dia, angle, off, .. } => {
                                let (st, ct) = angle.to_radians().sin_cos();
                                (x * st - up * ct).hypot(side - off) - dia / 2.0
                            }
                            End::Miter { angle, .. } => (x - up * angle.to_radians().tan()) * angle.to_radians().cos(),
                            End::Straight => x,
                        }
                    });
                    let d = close.fold(f64::MAX, f64::min);
                    assert!(d.abs() < 0.02, "{e:?} {k} at {u}: {d}");
                }
            }
        }
        // die Ecke steht über das runde Rohr hinaus
        assert_eq!(BoxTube { end: End::Saddle { dia: 59.0, angle: 90.0, off: 0.0, turn: 0.0 }, ..tube() }.flat().unwrap_err(), Bad::Wide(1));
    }

    #[test]
    fn openings_on_a_face() {
        let h = Hole { x: 100.0, face: 0, off: 5.0, along: 20.0, across: 10.0, round: true, angle: 90.0, play: 0.0, through: true };
        let b = |p: &[[f64; 2]]| p.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        let t = BoxTube { holes: vec![h], ..tube() };
        let f = t.flat().unwrap();
        // oben 5 mm neben der Mitte (25) zu Fläche 2 hin, unten spiegelbildlich
        for (g, w) in f.holes.iter().zip([[90.0, 110.0, 20.0, 40.0], [90.0, 110.0, t.from(2) + 10.0, t.from(2) + 30.0]]) {
            assert!(b(g).iter().zip(w).all(|(a, b)| near(*a, b)), "{:?} {w:?}", b(g));
        }
        assert_eq!(f.holes.len(), 2);
        // beide Öffnungen liegen im Raum übereinander
        assert!(near(t.spot(30.0).0[0], t.spot(t.from(2) + 20.0).0[0]));
        // eckig, 60° schräg: längs 20 / sin 60° = 23,094, dazu die Wand 3 / tan 60° = 1,732; oben um 20 / tan 60° versetzt
        let slant = Hole { round: false, angle: 60.0, off: 0.0, ..h };
        let f = BoxTube { holes: vec![slant], kerf: 1.0, ..tube() }.flat().unwrap();
        assert_eq!((f.holes[0].len(), f.holes.len()), (4, 2));
        let top = 100.0 + 20.0 / 3f64.sqrt();
        assert!(b(&f.holes[0]).iter().zip([top - 1.732 - 11.547 + 0.5, top + 11.547 - 0.5, 20.5, 29.5]).all(|(a, b)| near(*a, b)), "{:?}", b(&f.holes[0]));
        // rund und schräg: überall Platz für das runde Teil, innen wie außen, und nirgends unnötig groß
        let f = BoxTube { holes: vec![Hole { angle: 50.0, play: 0.2, ..h }], ..tube() }.flat().unwrap();
        let (st, ct) = 50f64.to_radians().sin_cos();
        for (g, (mid, sign)) in f.holes.iter().zip([(30.0, 1.0), (t.from(2) + 20.0, -1.0)]) {
            for p in g {
                let d = [17.0, 18.5, 20.0].map(|z| ((p[0] - 100.0) * st - sign * z * ct).hypot(p[1] - mid)).into_iter().fold(f64::MAX, f64::min);
                assert!((10.19..10.3).contains(&d), "{d}");
            }
        }
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        let h = Hole { x: 100.0, face: 1, off: 0.0, along: 20.0, across: 10.0, round: true, angle: 90.0, play: 0.0, through: false };
        for (t, bad) in [
            (BoxTube { wall: 20.1, ..tube() }, Bad::Size),
            (BoxTube { r: 20.1, ..tube() }, Bad::Size),
            (BoxTube { len: 20.5, start: End::Miter { angle: 45.0, turn: 0.0 }, ..tube() }, Bad::Short),
            // Fläche 2 ist 30 mm eben
            (BoxTube { holes: vec![Hole { along: 30.2, ..h }], ..tube() }, Bad::HoleWide(0)),
            (BoxTube { holes: vec![h, Hole { x: 295.0, ..h }], ..tube() }, Bad::HoleEnd(1)),
            (BoxTube { holes: vec![h, Hole { x: 119.0, ..h }], ..tube() }, Bad::HoleHole(0, 1)),
            // ein Kreuz: keine Ecke liegt im anderen
            (BoxTube { holes: vec![Hole { round: false, across: 4.0, ..h }, Hole { round: false, along: 4.0, across: 20.0, ..h }], ..tube() }, Bad::HoleHole(0, 1)),
        ] {
            assert_eq!(t.flat().unwrap_err(), bad);
        }
        // dieselbe Stelle auf einer anderen Fläche geht; scharfe Ecken und volle Rundung auch
        assert!(BoxTube { holes: vec![h, Hole { face: 3, ..h }], r: 0.0, ..tube() }.flat().is_ok());
        assert!(BoxTube { h: 60.0, r: 30.0, start: End::Miter { angle: 45.0, turn: 0.0 }, ..tube() }.flat().is_ok());
    }
}
