//! GEDREHTER STAB – Stab mit gewundenem Querschnitt (Seil, Rillen, Vieleck, Stern) als geschlossenes 3D-Modell, liegend
//! entlang X, Achse bei Y = Z = 0. Gefräst wird er mit der vorhandenen 3D-Rechnung an der Drehachse (modelrot.rs).
//!
//! Jeder Querschnitt ist vom Mittelpunkt aus sternförmig: zu jedem Winkel gehört genau EIN Radius (`Rod::radius`). Darum
//! kommt der Fräser von außen überall hin, und das Netz ist ein einfaches Gitter aus Länge × Winkel.
//! An beiden Enden bleibt der Stab rund (zum Einspannen und als Zapfen), der Übergang läuft weich aus.
use std::f64::consts::PI;

pub const SHAPES: [&str; 5] = ["rope", "flute", "groove", "poly", "star"];
/// so viele Stränge, Rillen oder Ecken braucht die Form mindestens
pub fn fewest(shape: &str) -> usize {
    match shape {
        "groove" => 1,
        "rope" | "flute" => 2,
        _ => 3,
    }
}
pub const DIRS: [&str; 3] = ["right", "left", "both"];

#[derive(Clone, Debug, PartialEq)]
pub struct Rod {
    /// ganze Länge und Durchmesser am Anfang und am Ende
    pub len: f64,
    pub d0: f64,
    pub d1: f64,
    /// Seil, Hohlkehlen dicht an dicht, einzelne Rillen, Vieleck, Stern
    pub shape: String,
    /// Anzahl Stränge, Rillen, Ecken
    pub n: usize,
    /// Tiefe in % vom Radius (nicht beim Vieleck)
    pub depth: f64,
    /// Breite einer Rille in % ihres Platzes (nur „groove“)
    pub width: f64,
    /// Umdrehungen über den gewundenen Teil
    pub turns: f64,
    pub dir: String,
    /// rund bleibende Enden und die Länge des Übergangs
    pub end0: f64,
    pub end1: f64,
    pub run: f64,
}

/// glatter Übergang 0 … 1
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Stelle, an der die steigende Funktion f null wird
fn root(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..60 {
        let m = (lo + hi) / 2.0;
        if f(m) < 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo + hi) / 2.0
}

/// Querschnitt mit Radius 1: aus dem Winkel wird der Radius
#[derive(Clone, Copy, Debug)]
enum Section {
    /// Kreise (Radius s, Mitte bei c) nebeneinander
    Rope { c: f64, s: f64, half: f64 },
    /// kreisrunde Rille (Radius g, Mitte bei m), außerhalb bleibt der Stab rund
    Groove { m: f64, g: f64, edge: f64, half: f64 },
    Poly { flat: f64, half: f64 },
    Star { low: f64, half: f64 },
}

impl Section {
    fn of(r: &Rod) -> Section {
        let half = PI / r.n.max(fewest(&r.shape)) as f64;
        let low = 1.0 - (r.depth / 100.0).clamp(0.01, 0.9);
        match r.shape.as_str() {
            "poly" => Section::Poly { flat: half.cos(), half },
            "star" => Section::Star { low, half },
            "rope" => {
                // Tal zwischen zwei Strängen auf dem Radius `low`: je dicker der Strang, desto flacher das Tal. Der tiefste
                // mögliche Strang berührt gerade noch seinen Nachbarn (c·sin(half) = s)
                let valley = |s: f64| {
                    let c = 1.0 - s;
                    c * half.cos() + (s * s - (c * half.sin()).powi(2)).max(0.0).sqrt()
                };
                let min = half.sin() / (1.0 + half.sin());
                let s = root(min, 1.0, |s| valley(s) - low);
                Section::Rope { c: 1.0 - s, s, half }
            }
            _ => {
                // Hohlkehlen füllen den Umfang ganz (ohne den letzten Hauch, sonst wären die Stege null breit)
                let edge = (half * if r.shape == "flute" { 0.98 } else { (r.width / 100.0).clamp(0.05, 0.98) }).min(1.4);
                // Kreis durch den Rillengrund und die beiden Kanten auf dem Umfang
                let circle = |low: f64| {
                    let (ex, ey) = (edge.cos() - low, edge.sin());
                    (ex * ex + ey * ey) / (2.0 * ex).max(1e-6)
                };
                // tiefer geht es nicht, sonst hinge die Kante über und der Fräser käme von außen nicht mehr darunter
                let low = if (low + circle(low)) * edge.cos() < 1.0 { root(low, 1.0, |l| (l + circle(l)) * edge.cos() - 1.0) } else { low };
                let g = circle(low);
                Section::Groove { m: low + g, g, edge, half }
            }
        }
    }
    /// Radius beim Winkel phi (die Mitte einer Rille bzw. eine Ecke liegt bei 0)
    fn at(&self, phi: f64) -> f64 {
        let fold = |half: f64| ((phi + half).rem_euclid(2.0 * half) - half).abs();
        match *self {
            Section::Rope { c, s, half } => {
                let a = fold(half);
                c * a.cos() + (s * s - (c * a.sin()).powi(2)).max(0.0).sqrt()
            }
            Section::Groove { m, g, edge, half } => {
                let a = fold(half);
                if a >= edge {
                    return 1.0;
                }
                let q = g * g - (m * a.sin()).powi(2);
                if q <= 0.0 { 1.0 } else { (m * a.cos() - q.sqrt()).clamp(0.0, 1.0) }
            }
            Section::Poly { flat, half } => flat / (half - fold(half)).cos(),
            Section::Star { low, half } => {
                // gerade Flanken von der Spitze (Radius 1) zum Tal (Radius low)
                let a = fold(half);
                low * half.sin() / (a.sin() + low * (half - a).sin())
            }
        }
    }
}

impl Rod {
    /// Länge des gewundenen Teils zwischen den runden Enden
    pub fn worked(&self) -> f64 {
        (self.len - self.end0 - self.end1).max(0.0)
    }
    /// Radius des vollen Stabs an der Stelle x
    pub fn full(&self, x: f64) -> f64 {
        (self.d0 + (self.d1 - self.d0) * (x / self.len.max(1e-9)).clamp(0.0, 1.0)) / 2.0
    }
    /// Verdrehung an der Stelle x
    pub fn angle(&self, x: f64) -> f64 {
        let w = self.worked().max(1e-9);
        let t = ((x - self.end0) / w).clamp(0.0, 1.0);
        // „beide“: bis zur Mitte rechts herum, dann zurück – mit einem weichen Umkehrpunkt statt eines Knicks
        let t = if self.dir == "both" {
            let (q, e) = ((t - 0.5).abs(), 0.04);
            0.5 - if q > e { q } else { (q * q + e * e) / (2.0 * e) }
        } else {
            t
        };
        2.0 * PI * self.turns * t * if self.dir == "left" { -1.0 } else { 1.0 }
    }
    /// wie weit der Querschnitt an der Stelle x schon ausgeprägt ist (0 = rund)
    fn mix(&self, x: f64) -> f64 {
        let run = self.run.min(self.worked() / 2.0).max(1e-6);
        smooth((x - self.end0) / run) * smooth((self.len - self.end1 - x) / run)
    }
    /// Radius bei x und Winkel phi
    #[cfg(test)]
    fn radius(&self, x: f64, phi: f64) -> f64 {
        self.radius_of(&Section::of(self), x, phi)
    }
    fn radius_of(&self, s: &Section, x: f64, phi: f64) -> f64 {
        let k = self.mix(x);
        let r = self.full(x);
        if k <= 0.0 { r } else { r * (1.0 - k * (1.0 - s.at(phi - self.angle(x)))) }
    }
    /// kleinster Radius am ganzen Stab (Kern, der stehen bleibt)
    pub fn core(&self) -> f64 {
        let s = Section::of(self);
        let low = (0..=720).map(|i| s.at(PI * i as f64 / 360.0)).fold(1.0, f64::min);
        low * self.full(self.end0).min(self.full(self.len - self.end1))
    }
    /// Radius der Rille quer zur Windung (mm): so dick darf ein Kugelfräser höchstens sein. None = Kanten innen, da
    /// bleibt immer die Rundung des Fräsers stehen
    pub fn groove_radius(&self) -> Option<f64> {
        let Section::Groove { g, .. } = Section::of(self) else { return None };
        let r = self.full(self.end0).min(self.full(self.len - self.end1));
        // schräg über den Umfang laufende Rillen werden quer gemessen schmaler
        let lead = self.worked() / self.turns.abs().max(1e-9);
        let slope = (2.0 * PI * r / lead).atan();
        Some(g * r * slope.cos())
    }

    /// Geschlossenes Netz, 9 Zahlen je Dreieck, mit höchstens etwa `points` Punkten (nie feiner als 0,2 mm)
    pub fn mesh(&self, points: usize) -> Vec<f32> {
        let s = Section::of(self);
        let r = self.d0.max(self.d1) / 2.0;
        let fine = (self.len * 2.0 * PI * r / points.max(1000) as f64).sqrt().max(0.2);
        // Winkel: fein genug für die Kanten, und ein Vielfaches der Ecken, damit sie alle gleich aussehen
        let n = self.n.max(1);
        let nt = ((2.0 * PI * r / fine).ceil() as usize).clamp(96, 720).div_ceil(2 * n) * 2 * n;
        // Länge: ein Schritt dreht den Querschnitt höchstens um zwei Winkel-Schritte
        let steps = (self.len / fine).ceil().max(self.turns.abs() * nt as f64 / 2.0);
        let nx = (steps as usize).clamp(8, (points / nt).max(8));
        // die Enden brauchen nur einen Schritt
        let mut xs = vec![0.0];
        let w = self.worked();
        xs.extend((0..=nx).map(|i| self.end0 + w * i as f64 / nx as f64).filter(|x| *x > 1e-9 && *x < self.len - 1e-9));
        xs.push(self.len);
        // die Punkte drehen sich mit der Windung mit: so laufen die Kanten glatt statt in Stufen
        let ring = |x: f64| -> Vec<[f32; 3]> {
            let a = self.angle(x);
            (0..nt)
                .map(|j| {
                    let p = a + 2.0 * PI * j as f64 / nt as f64;
                    let r = self.radius_of(&s, x, p);
                    [x as f32, (r * p.cos()) as f32, (r * p.sin()) as f32]
                })
                .collect()
        };
        let mut out: Vec<f32> = Vec::with_capacity(xs.len() * nt * 18);
        let mut put = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| out.extend([a, b, c].iter().flatten());
        let mut last = ring(0.0);
        for j in 0..nt {
            put([0.0; 3], last[(j + 1) % nt], last[j]);
        }
        for x in &xs[1..] {
            let now = ring(*x);
            for j in 0..nt {
                let k = (j + 1) % nt;
                put(last[j], last[k], now[k]);
                put(last[j], now[k], now[j]);
            }
            last = now;
        }
        let end = [self.len as f32, 0.0, 0.0];
        for j in 0..nt {
            put(end, last[j], last[(j + 1) % nt]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rod(shape: &str) -> Rod {
        Rod { len: 300.0, d0: 40.0, d1: 40.0, shape: shape.into(), n: 4, depth: 30.0, width: 60.0, turns: 2.0, dir: "right".into(), end0: 30.0, end1: 20.0, run: 10.0 }
    }

    /// jede Kante gehört zu genau zwei Dreiecken und wird dort in beiden Richtungen durchlaufen; Inhalt > 0 = außen ist außen
    fn check_closed(m: &[f32]) -> f64 {
        use std::collections::HashMap;
        let key = |p: &[f32]| [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
        let (mut e, mut vol) = (HashMap::new(), 0.0);
        for t in m.chunks_exact(9) {
            let p = [&t[0..3], &t[3..6], &t[6..9]];
            for i in 0..3 {
                *e.entry((key(p[i]), key(p[(i + 1) % 3]))).or_insert(0) += 1;
            }
            let f = |i: usize, k: usize| p[i][k] as f64;
            vol += (f(0, 0) * (f(1, 1) * f(2, 2) - f(1, 2) * f(2, 1)) - f(0, 1) * (f(1, 0) * f(2, 2) - f(1, 2) * f(2, 0)) + f(0, 2) * (f(1, 0) * f(2, 1) - f(1, 1) * f(2, 0))) / 6.0;
        }
        for ((a, b), n) in &e {
            assert_eq!((*n, e.get(&(*b, *a))), (1, Some(&1)), "{a:?} {b:?}");
        }
        vol
    }

    #[test]
    fn sections_reach_the_edge_and_the_depth() {
        for shape in SHAPES {
            for n in [1usize, 2, 3, 4, 6, 12, 32] {
                if n < fewest(shape) {
                    continue;
                }
                for depth in [5.0, 30.0, 60.0] {
                    let r = Rod { n, depth, ..rod(shape) };
                    let s = Section::of(&r);
                    let v: Vec<f64> = (0..7200).map(|i| s.at(PI * i as f64 / 3600.0)).collect();
                    let (lo, hi) = v.iter().fold((9.0f64, 0.0f64), |b, x| (b.0.min(*x), b.1.max(*x)));
                    assert!(v.iter().all(|x| x.is_finite() && *x > 0.0 && *x <= 1.0 + 1e-9), "{shape} {n} {depth}");
                    assert!((hi - 1.0).abs() < 2e-3, "{shape} {n} {depth}: {hi}");
                    // die Tiefe stimmt; beim Seil kann sie nicht größer werden als sich berührende Stränge, bei Rillen
                    // nicht größer als senkrechte Kanten
                    let deepest = || {
                        let s = Section::of(&Rod { depth: 90.0, ..r.clone() });
                        (0..720).map(|i| s.at(PI * i as f64 / 360.0)).fold(1.0, f64::min)
                    };
                    let want = 1.0 - depth / 100.0;
                    match shape {
                        "poly" => assert!((lo - (PI / n as f64).cos()).abs() < 1e-6),
                        // flache Sterne mit wenig Spitzen sind Vielecke: ihre Seiten liegen tiefer als das Tal
                        "star" => assert!(lo < want + 2e-3 && (s.at(PI / n as f64) - want).abs() < 2e-3, "{n} {depth}: {lo}"),
                        _ => assert!(lo > want - 2e-3 && (lo < want + 2e-3 || deepest() > lo - 2e-3), "{shape} {n} {depth}: {lo}"),
                    }
                    // kein Sprung zwischen zwei Nachbarn (höchstens steile Flanken)
                    let jump = v.windows(2).map(|w| (w[0] - w[1]).abs()).fold(0.0, f64::max);
                    assert!(jump < 0.05, "{shape} {n} {depth}: {jump}");
                }
            }
        }
    }

    #[test]
    fn the_mesh_is_closed_and_keeps_its_ends() {
        for shape in SHAPES {
            for dir in DIRS {
                let r = Rod { dir: dir.into(), d1: 30.0, ..rod(shape) };
                let m = r.mesh(20_000);
                let vol = check_closed(&m);
                // weniger als der volle Kegelstumpf, mehr als sein Kern
                let cone = |k: f64| PI * 300.0 / 3.0 * (400.0 + 300.0 + 225.0) * k * k;
                assert!(vol < cone(1.0) && vol > cone(0.45), "{shape} {dir}: {vol} {}", cone(1.0));
                for p in m.chunks_exact(3) {
                    let (x, rad) = (p[0] as f64, (p[1] as f64).hypot(p[2] as f64));
                    assert!((-1e-6..=300.0 + 1e-4).contains(&x) && rad <= r.full(x) + 1e-4);
                    if rad > 1e-6 && !(30.0..=280.0).contains(&x) {
                        assert!((rad - r.full(x)).abs() < 1e-4, "round end {x} {rad}");
                    }
                }
            }
        }
        // ohne Enden und ohne Windung geht es auch
        check_closed(&Rod { end0: 0.0, end1: 0.0, turns: 0.0, ..rod("poly") }.mesh(5_000));
    }

    #[test]
    fn it_turns_the_right_way() {
        let at = |dir: &str, x: f64| Rod { dir: dir.into(), ..rod("star") }.angle(x) / (2.0 * PI);
        assert_eq!((at("right", 0.0), at("right", 30.0), at("right", 155.0), at("right", 280.0), at("right", 300.0)), (0.0, 0.0, 1.0, 2.0, 2.0));
        assert_eq!(at("left", 155.0), -1.0);
        // beide: hin und zurück, in der Mitte kein Knick
        assert!((at("both", 280.0)).abs() < 1e-9 && at("both", 155.0) > 0.95 && (at("both", 100.0) - at("both", 210.0)).abs() < 1e-9);
        // eine Spitze wandert mit: nach einer Viertel-Umdrehung liegt sie beim vierzähligen Stern wieder oben
        let r = rod("star");
        let x = 30.0 + 250.0 / 8.0;
        assert!((r.radius(x, 0.0) - 20.0).abs() < 1e-6 && (r.radius(x + 250.0 / 16.0, PI / 4.0) - 20.0).abs() < 1e-6);
    }

    #[test]
    fn core_and_biggest_ball() {
        let r = rod("groove");
        assert!((r.core() - 14.0).abs() < 0.01, "{}", r.core());
        // gerade Rillen: der Kreis selbst; schräg gemessen ist er kleiner
        let straight = Rod { turns: 0.0, ..r.clone() }.groove_radius().unwrap();
        assert!(straight > 5.0 && straight < 25.0, "{straight}");
        assert!(r.groove_radius().unwrap() < straight && Rod { turns: 6.0, ..r }.groove_radius().unwrap() < straight / 2.0);
        assert!(rod("rope").groove_radius().is_none());
    }
}
