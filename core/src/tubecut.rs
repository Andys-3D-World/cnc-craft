//! ROHRE ZUSCHNEIDEN: die abgewickelten Schnittlinien für runde Rohre (eckige: boxtube.rs) – gerades Ende, Gehrung, Sattel (Rohr stößt auf Rohr)
//! und Löcher für ein kreuzendes Rohr. X = entlang des Rohrs, Y = rundherum (0 … Umfang), wie die Drehachse es erwartet;
//! dieselben Linien taugen als Papierschablone.
//!
//! Der Strahl steht immer senkrecht zum Rohr und schneidet gerade durch die Wand. Darum zählt an jeder Stelle die ganze
//! Wandstärke: Am Ende bleibt so wenig stehen, dass innen und außen nichts im anderen Rohr steckt, ein Loch wird so groß,
//! dass das andere Rohr durch die ganze Wand passt. Die Bögen dazwischen füllt die Schweißnaht.
//!
//! Winkel `a` um das Rohr in Grad, 0 = Bezugslinie. Maße in mm.
use std::f64::consts::PI;

/// so viele Schichten der Wand werden verglichen
const LAYERS: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Straight,
    /// Schnittebene `angle` Grad schräg (0 = gerade)
    Miter { angle: f64, turn: f64 },
    /// stößt auf ein Rohr mit Durchmesser `dia`; `angle` zwischen den Achsen, `off` = seitlich versetzt
    Saddle { dia: f64, angle: f64, off: f64, turn: f64 },
}

/// Loch für ein kreuzendes Rohr (Außen-Ø `dia`), Mitte bei `x` auf der Rohrachse
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub x: f64,
    pub dia: f64,
    pub angle: f64,
    pub off: f64,
    pub turn: f64,
    /// Spiel rundherum
    pub play: f64,
    /// durch beide Wände
    pub through: bool,
}

#[derive(Clone, Debug)]
pub struct Tube {
    pub dia: f64,
    pub wall: f64,
    /// Mitte bis Mitte: beim Sattel zählt die Achse des anderen Rohrs, sonst die Mitte des Schnitts
    pub len: f64,
    pub start: End,
    pub end: End,
    pub holes: Vec<Hole>,
    /// Schnittbreite; die Linien rücken um die Hälfte ins Abfallstück
    pub kerf: f64,
}

#[derive(Debug, PartialEq)]
pub enum Bad {
    /// Maße ergeben kein Rohr
    Size,
    /// das Rohr ist breiter als das, auf das es stößt (Ende 0 oder 1)
    Wide(usize),
    /// die Enden schneiden sich
    Short,
    /// Loch (ab 0) breiter als das Rohr
    HoleWide(usize),
    /// Loch läuft über ein Ende
    HoleEnd(usize),
    /// zwei Löcher berühren sich
    HoleHole(usize, usize),
}

#[derive(Debug, Clone)]
pub struct Flat {
    /// Umfang
    pub around: f64,
    /// Schnittlinien der beiden Enden, je von Y 0 bis Umfang
    pub ends: [Vec<[f64; 2]>; 2],
    /// Löcher als geschlossene Umrisse (letzter Punkt ≠ erster)
    pub holes: Vec<Vec<[f64; 2]>>,
    /// Bezugslinie (0°) liegt bei diesem Y: Die Naht ist dorthin gedreht, wo kein Loch ist
    pub zero_y: f64,
    /// kürzeste und längste Stelle des fertigen Rohrs
    pub short: f64,
    pub long: f64,
}

pub fn sin_cos(deg: f64) -> (f64, f64) {
    // ganze rechte Winkel genau, damit gerade Schnitte gerade bleiben
    match deg.rem_euclid(360.0) {
        d if d == 0.0 => (0.0, 1.0),
        d if d == 90.0 => (1.0, 0.0),
        d if d == 180.0 => (0.0, -1.0),
        d if d == 270.0 => (-1.0, 0.0),
        _ => deg.to_radians().sin_cos(),
    }
}

impl End {
    pub fn turn(&self) -> f64 {
        match *self {
            End::Straight => 0.0,
            End::Miter { turn, .. } | End::Saddle { turn, .. } => turn,
        }
    }
    /// Abstand vom Bezugspunkt, ab dem Material bleibt: für den Punkt im Querschnitt, von der Drehung des Endes aus gesehen
    pub fn cut(&self, side: f64, up: f64) -> Option<f64> {
        Some(match *self {
            End::Straight => 0.0,
            End::Miter { angle, .. } => up * angle.to_radians().tan(),
            End::Saddle { dia, angle, off, .. } => {
                let ((st, ct), big, side) = (sin_cos(angle), dia / 2.0, side - off);
                if side.abs() > big + 1e-9 {
                    return None;
                }
                ((big * big - side * side).max(0.0).sqrt() + up * ct) / st
            }
        })
    }
    /// dasselbe am Winkel `a` für das Anfangsende, über die ganze Wand
    fn at(&self, a: f64, r: [f64; 2]) -> Option<f64> {
        let layers = (0..LAYERS).map(|k| r[0] + (r[1] - r[0]) * k as f64 / (LAYERS - 1) as f64);
        let mut top = f64::MIN;
        let (s, c) = sin_cos(a - self.turn());
        for p in layers {
            top = top.max(self.cut(p * s, p * c)?);
        }
        Some(top)
    }
}

impl Tube {
    fn radii(&self) -> [f64; 2] {
        [self.dia / 2.0 - self.wall, self.dia / 2.0]
    }
    /// Umriss eines Lochs um seine Mitte: (x, Winkel in Grad). `far` = gegenüberliegende Wand
    fn hole(&self, h: &Hole, far: bool, n: usize) -> Option<Vec<[f64; 2]>> {
        let (r, q) = (self.radii(), h.dia / 2.0 + h.play);
        let ((st, ct), sign) = (sin_cos(h.angle), if far { -1.0 } else { 1.0 });
        let ro = r[1];
        let mut rings: Vec<Vec<[f64; 2]>> = vec![];
        for k in 0..LAYERS {
            let p = r[0] + (r[1] - r[0]) * k as f64 / (LAYERS - 1) as f64;
            let mut ring = vec![];
            for i in 0..n {
                let (s, c) = sin_cos(360.0 * i as f64 / n as f64);
                let side = (h.off + q * s) / p;
                if side.abs() > 0.999 {
                    return None;
                }
                let a = side.asin();
                // auf der Außenseite abgewickelt
                ring.push([(q * c + sign * p * a.cos() * ct) / st, a * ro]);
            }
            rings.push(ring);
        }
        // alle Schichten zusammen: von der Mitte aus die jeweils weiteste
        let m = rings.iter().flatten().fold([0.0; 2], |m, p| [m[0] + p[0], m[1] + p[1]]).map(|v| v / (n * LAYERS) as f64);
        let mut out: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let (s, c) = sin_cos(360.0 * i as f64 / n as f64);
                let far = rings.iter().filter_map(|g| ray(g, m, [c, s])).fold(0.0, f64::max);
                [m[0] + c * far, m[1] + s * far]
            })
            .collect();
        out = inset(&out, self.kerf / 2.0);
        let base = if far { 180.0 } else { 0.0 };
        Some(out.into_iter().map(|p| [h.x + p[0], h.turn + base + sign * (p[1] / ro).to_degrees()]).collect())
    }

    pub fn flat(&self) -> Result<Flat, Bad> {
        let r = self.radii();
        let fine = |v: f64| v.is_finite();
        if !(self.dia > 0.0 && self.wall > 0.0 && r[0] >= 0.0 && self.len > 0.0 && self.kerf >= 0.0) || ![self.dia, self.wall, self.len, self.kerf].into_iter().all(fine) {
            return Err(Bad::Size);
        }
        let around = PI * self.dia;
        let n = ((around / 0.8).ceil() as usize).clamp(90, 1440).div_ceil(4) * 4;
        // Löcher zuerst: Danach richtet sich, wo die Naht liegt
        let mut holes = vec![];
        for (i, h) in self.holes.iter().enumerate() {
            for far in [false, true].into_iter().take(1 + h.through as usize) {
                holes.push((i, self.hole(h, far, ((h.dia * PI / 0.6).ceil() as usize).clamp(48, 480) / 4 * 4).ok_or(Bad::HoleWide(i))?));
            }
        }
        let seam = seam(&holes);
        // Enden: Hülle eines Kreises mit halber Schnittbreite, auf der Abfallseite
        let mut ends = [vec![], vec![]];
        // das andere Ende ist dasselbe, von der anderen Seite gesehen: Drehung und Versatz behalten ihre Richtung
        let edge = |e: &End, k: usize, a: f64| if k == 0 { e.at(a, r) } else { e.at(180.0 - a + 2.0 * e.turn(), r).map(|s| self.len - s) };
        for (k, e) in [self.start, self.end].iter().enumerate() {
            let side = if k == 0 { -1.0 } else { 1.0 };
            for i in 0..=n {
                let y = around * i as f64 / n as f64;
                let half = self.kerf / 2.0;
                let mut x = f64::NAN;
                for j in -8i32..=8 {
                    let d = half * j as f64 / 8.0;
                    let s = edge(e, k, seam + (y + d) / around * 360.0).ok_or(Bad::Wide(k))? + side * (half * half - d * d).max(0.0).sqrt();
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
        // Löcher auf dieselbe Naht drehen
        let mut flat = vec![];
        for (i, h) in &holes {
            let mid = h.iter().map(|p| p[1]).sum::<f64>() / h.len() as f64;
            let shift = ((mid - seam).rem_euclid(360.0) + seam) - mid;
            let pts: Vec<[f64; 2]> = h.iter().map(|p| [p[0], (p[1] + shift - seam) / 360.0 * around]).collect();
            let at = |e: &Vec<[f64; 2]>, y: f64| {
                let u = (y / around * n as f64).clamp(0.0, n as f64);
                let k = (u as usize).min(n - 1);
                e[k][0] + (e[k + 1][0] - e[k][0]) * (u - k as f64)
            };
            if pts.iter().any(|p| p[0] < at(&ends[0], p[1]) + 0.5 || p[0] > at(&ends[1], p[1]) - 0.5) {
                return Err(Bad::HoleEnd(*i));
            }
            flat.push((*i, pts));
        }
        for (k, a) in flat.iter().enumerate() {
            for b in &flat[k + 1..] {
                if a.1.iter().any(|p| inside(&b.1, *p)) || b.1.iter().any(|p| inside(&a.1, *p)) {
                    return Err(Bad::HoleHole(a.0.min(b.0), a.0.max(b.0)));
                }
            }
        }
        Ok(Flat { around, ends, holes: flat.into_iter().map(|h| h.1).collect(), zero_y: (-seam).rem_euclid(360.0) / 360.0 * around, short, long })
    }
}

/// Naht (Grad) in die Mitte der größten Lücke zwischen den Löchern; ohne Löcher auf die Bezugslinie
fn seam(holes: &[(usize, Vec<[f64; 2]>)]) -> f64 {
    let mut spans: Vec<(f64, f64)> = holes
        .iter()
        .map(|(_, h)| {
            let (a, b) = h.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
            let s = a.rem_euclid(360.0);
            (s, s + b - a)
        })
        .collect();
    if spans.is_empty() {
        return 0.0;
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut best, mut at, mut end) = (f64::MIN, 0.0, spans.iter().map(|s| s.1 - 360.0).fold(f64::MIN, f64::max));
    for s in &spans {
        if s.0 - end > best {
            (best, at) = (s.0 - end, (s.0 + end) / 2.0);
        }
        end = end.max(s.1);
    }
    // die Bezugslinie, wenn sie frei liegt
    let free = spans.iter().all(|s| s.0 > 2.0 && s.1 < 358.0);
    if free { 0.0 } else { at.rem_euclid(360.0) }
}

/// Strahl von `m` in Richtung `d`: weitester Schnitt mit dem Ring
fn ray(ring: &[[f64; 2]], m: [f64; 2], d: [f64; 2]) -> Option<f64> {
    let mut best = None;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (ax, ay, bx, by) = (a[0] - m[0], a[1] - m[1], b[0] - m[0], b[1] - m[1]);
        let (ca, cb) = (d[0] * ay - d[1] * ax, d[0] * by - d[1] * bx);
        if (ca > 0.0) == (cb > 0.0) {
            continue;
        }
        let u = ca / (ca - cb);
        let t = (ax + (bx - ax) * u) * d[0] + (ay + (by - ay) * u) * d[1];
        if t > 0.0 {
            best = Some(best.map_or(t, |v: f64| v.max(t)));
        }
    }
    best
}
/// Umriss (gegen den Uhrzeigersinn) um `by` nach innen
pub fn inset(p: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    if by <= 0.0 {
        return p.to_vec();
    }
    let n = p.len();
    (0..n)
        .map(|i| {
            let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-12);
            [p[i][0] - dy / l * by, p[i][1] + dx / l * by]
        })
        .collect()
}
pub fn inside(p: &[[f64; 2]], q: [f64; 2]) -> bool {
    let mut on = false;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            on = !on;
        }
    }
    on
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tube() -> Tube {
        Tube { dia: 40.0, wall: 2.0, len: 200.0, start: End::Straight, end: End::Straight, holes: vec![], kerf: 0.0 }
    }
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }
    /// X einer Endlinie beim Winkel (ohne Naht-Drehung)
    fn at(f: &Flat, k: usize, deg: f64) -> f64 {
        let e = &f.ends[k];
        let u = (deg / 360.0 * f.around + f.zero_y).rem_euclid(f.around) / f.around * (e.len() - 1) as f64;
        let i = (u as usize).min(e.len() - 2);
        e[i][0] + (e[i + 1][0] - e[i][0]) * (u - i as f64)
    }

    #[test]
    fn straight_ends() {
        let f = tube().flat().unwrap();
        assert!(near(f.around, 125.6637) && near(f.short, 200.0) && near(f.long, 200.0));
        assert!(f.ends[0].iter().all(|p| p[0] == 0.0) && f.ends[1].iter().all(|p| p[0] == 200.0));
        assert_eq!((f.ends[0][0][1], f.ends[0].last().unwrap()[1]), (0.0, f.around));
        // Schnittbreite 1: beide Linien 0,5 ins Abfallstück, das Rohr bleibt 200
        let f = Tube { kerf: 1.0, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 0, 77.0), -0.5) && near(at(&f, 1, 77.0), 200.5) && near(f.short, 200.0));
    }

    #[test]
    fn miter() {
        // 45°: außen Radius 20 → ±20; auf der langen Seite zählt innen (Radius 18), damit die Wand nicht übersteht
        let m = End::Miter { angle: 45.0, turn: 0.0 };
        let f = Tube { start: m, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 0, 0.0), 20.0) && near(at(&f, 0, 180.0), -18.0) && near(at(&f, 0, 90.0), 0.0));
        // gleiche Werte an beiden Enden = parallele Schnitte, um 180° verdreht = Rahmen
        let f = Tube { start: m, end: m, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 1, 0.0), 218.0) && near(at(&f, 1, 180.0), 180.0));
        let f = Tube { start: m, end: End::Miter { angle: 45.0, turn: 180.0 }, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 1, 0.0), 180.0) && near(at(&f, 1, 180.0), 218.0));
        assert!(near(f.short, 160.0) && near(f.long, 236.0));
    }

    /// Gleiche Werte an beiden Enden sind bei jeder Drehung parallele Schnitte: überall gleich lang (bis auf die Wand)
    #[test]
    fn the_same_turn_at_both_ends_stays_parallel() {
        for turn in [0.0, 37.0, 90.0, 215.0] {
            let m = End::Miter { angle: 30.0, turn };
            let f = Tube { start: m, end: m, ..tube() }.flat().unwrap();
            // 2 mm Wand · tan 30° = 1,155
            assert!(f.long - f.short < 1.156 && f.long <= 200.0 + 1e-6, "{turn}: {} {}", f.short, f.long);
            let s = End::Saddle { dia: 60.0, angle: 60.0, off: 4.0, turn };
            let f = Tube { start: s, end: s, ..tube() }.flat().unwrap();
            // Mitte der Schnitte: beide Achsen laufen gleich schräg → Summe aus gegenüberliegenden Stellen gleich
            let g = |a: f64| at(&f, 0, turn + a) - (200.0 - at(&f, 1, turn + 180.0 - a));
            assert!([0.0, 45.0, 90.0, 160.0, 270.0].iter().all(|a| g(*a).abs() < 0.02), "{turn}");
        }
    }

    #[test]
    fn saddle_on_a_tube() {
        // gleich dick, 90°: bei 0° sitzt es 20 vor der Achse; seitlich außen läuft es bis an die Achse, innen (18) zählt √(400 − 324)
        let s = End::Saddle { dia: 40.0, angle: 90.0, off: 0.0, turn: 0.0 };
        let f = Tube { start: s, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 0, 0.0), 20.0) && near(at(&f, 0, 180.0), 20.0));
        assert!((at(&f, 0, 90.0) - 8.7178).abs() < 0.1, "{}", at(&f, 0, 90.0));
        // 60° auf Ø 60: (30 + 20 · cos 60°) / sin 60° = 46,188 auf der spitzen Seite, gegenüber innen (30 − 18 · 0,5) / sin 60° = 24,249
        let s = End::Saddle { dia: 60.0, angle: 60.0, off: 0.0, turn: 0.0 };
        let f = Tube { start: s, end: s, ..tube() }.flat().unwrap();
        assert!(near(at(&f, 0, 0.0), 46.188) && near(at(&f, 0, 180.0), 24.249));
        // dasselbe am anderen Ende: parallele Hauptrohre
        assert!(near(at(&f, 1, 0.0), 200.0 - 24.249) && near(at(&f, 1, 180.0), 200.0 - 46.188));
        // breiter als das Hauptrohr
        assert_eq!(Tube { end: End::Saddle { dia: 39.0, angle: 90.0, off: 0.0, turn: 0.0 }, ..tube() }.flat().unwrap_err(), Bad::Wide(1));
        assert_eq!(Tube { start: End::Saddle { dia: 60.0, angle: 90.0, off: 11.0, turn: 0.0 }, ..tube() }.flat().unwrap_err(), Bad::Wide(0));
    }

    /// Gegenprobe im Raum: Kein Punkt der Wand steckt im anderen Rohr, und an jeder Stelle berührt es
    #[test]
    fn nothing_sticks_into_the_other_tube() {
        for (dia, angle, off, turn) in [(50.0, 90.0, 0.0, 0.0), (48.3, 45.0, 0.0, 30.0), (60.3, 60.0, 5.0, 200.0), (41.0, 75.0, 0.4, 90.0)] {
            let t = Tube { start: End::Saddle { dia, angle, off, turn }, ..tube() };
            let f = t.flat().unwrap();
            let (st, ct) = f64::to_radians(angle).sin_cos();
            for i in 0..f.ends[0].len() {
                let a = (f.ends[0][i][1] - f.zero_y) / f.around * 360.0 - turn;
                let (sa, ca) = a.to_radians().sin_cos();
                let d = (0..=20).map(|k| 18.0 + 0.1 * k as f64).map(|p| (f.ends[0][i][0] * st - p * ca * ct).hypot(p * sa - off) - dia / 2.0).fold(f64::MAX, f64::min);
                assert!(d > -0.02 && d < 0.02, "Ø {dia} {angle}° at {a}: {d}");
            }
        }
    }

    #[test]
    fn a_hole_for_a_tube_going_through() {
        // Ø 20 quer durch Ø 40, ohne Spiel: entlang ±10; rundherum zählt innen: asin(10/18) = 33,749° → 11,781 außen
        let h = Hole { x: 100.0, dia: 20.0, angle: 90.0, off: 0.0, turn: 90.0, play: 0.0, through: true };
        let f = Tube { holes: vec![h], ..tube() }.flat().unwrap();
        assert_eq!(f.holes.len(), 2);
        assert_eq!(f.zero_y, 0.0);
        let b = |k: usize| f.holes[k].iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        let (q, one, two) = (f.around / 4.0, b(0), b(1));
        for (v, w) in one.iter().zip([90.0, 110.0, q - 11.781, q + 11.781]) {
            assert!((v - w).abs() < 0.02, "{one:?}");
        }
        assert!((two[2] - (3.0 * q - 11.781)).abs() < 0.02 && (two[0] - 90.0).abs() < 0.02, "{two:?}");
        // auf der Bezugslinie: die Naht weicht aus, kein Umriss läuft über den Rand
        let f = Tube { holes: vec![Hole { turn: 0.0, ..h }], ..tube() }.flat().unwrap();
        assert!(f.holes.iter().flatten().all(|p| p[1] > 1.0 && p[1] < f.around - 1.0));
        assert!((f.zero_y - f.around / 4.0).abs() < 0.02 || (f.zero_y - 3.0 * f.around / 4.0).abs() < 0.02, "{}", f.zero_y);
    }

    /// Schräges Loch: Alles, was das andere Rohr braucht, ist frei, und das Loch ist nirgends unnötig groß
    #[test]
    fn a_slanted_hole_clears_the_whole_wall() {
        let h = Hole { x: 100.0, dia: 20.0, angle: 55.0, off: 3.0, turn: 180.0, play: 0.2, through: false };
        let f = Tube { holes: vec![h], ..tube() }.flat().unwrap();
        let (st, ct) = f64::to_radians(55.0).sin_cos();
        for p in &f.holes[0] {
            let a = ((p[1] - f.zero_y) / f.around * 360.0 - 180.0).to_radians();
            // Abstand von der Achse des anderen Rohrs in jeder Schicht der Wand: die engste liegt auf seiner Oberfläche
            let d = (0..=20).map(|k| 18.0 + 0.1 * k as f64).map(|r| ((p[0] - 100.0) * st - r * a.cos() * ct).hypot(r * a.sin() - 3.0)).fold(f64::MAX, f64::min);
            assert!((d - 10.2).abs() < 0.03, "{d}");
        }
    }

    #[test]
    fn what_does_not_fit_is_refused() {
        assert_eq!(Tube { wall: 21.0, ..tube() }.flat().unwrap_err(), Bad::Size);
        assert_eq!(Tube { len: 30.0, start: End::Miter { angle: 45.0, turn: 0.0 }, end: End::Miter { angle: 45.0, turn: 180.0 }, ..tube() }.flat().unwrap_err(), Bad::Short);
        let h = Hole { x: 100.0, dia: 20.0, angle: 90.0, off: 0.0, turn: 90.0, play: 0.1, through: false };
        assert_eq!(Tube { holes: vec![Hole { dia: 36.0, ..h }], ..tube() }.flat().unwrap_err(), Bad::HoleWide(0));
        assert_eq!(Tube { holes: vec![h, Hole { x: 195.0, ..h }], ..tube() }.flat().unwrap_err(), Bad::HoleEnd(1));
        assert_eq!(Tube { holes: vec![h, Hole { x: 112.0, ..h }], ..tube() }.flat().unwrap_err(), Bad::HoleHole(0, 1));
    }
}
