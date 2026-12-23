//! KANTHOLZ RUND FRÄSEN: aus einer eckigen Leiste wird an der Drehachse ein Rundstab. Rechnung zum Fenster native/src/roundwin.rs.
//!
//! Der Fräser steht genau über der Achse, die Leiste dreht sich darunter. Zuerst fallen die Ecken: Es geht von der Ecke
//! (halbe Diagonale) in gleichen Schritten bis zum Radius des Rundstabs. Zwei Wege:
//! - „spiral“: die Leiste dreht sich ohne Pause, der Fräser wandert je Umdrehung ein Stück weiter
//! - „along“: der Fräser fährt die Länge entlang, dazwischen dreht die Achse ein Stück; Zeilen ohne Holz fallen weg
//!
//! Höhen: Z 0 = oben auf der Leiste, eine flache Seite liegt oben (A 0) – dort wird angetastet. Die Ecken ragen darüber hinaus;
//! seitlich und drehend wird im Eilgang deshalb nur über der ECKE gefahren (`safe_z`), nicht 5 mm über Z 0.
//! Der Rand des Fräsers bleibt in X immer zwischen `start` und `start + len`: Futter und Spitze stehen außerhalb.
//! Jeder zweite Durchgang läuft in X und in der Drehung rückwärts: So bleibt die Schnittrichtung gleich (alles um 180° gedreht),
//! und die Achse steht am Ende nicht hunderte Umdrehungen weiter. „spiral“ hat deshalb immer eine gerade Zahl von Durchgängen
//! und endet genau bei A 0 – sonst müsste der nächste Auftrag alles zurückdrehen.

use std::f64::consts::PI;

pub const WAYS: [&str; 2] = ["spiral", "along"];
/// so weit über der Ecke wird im Eilgang gefahren, so weit über dem letzten Durchgang endet der Eilgang nach unten
pub const CLEAR: f64 = 5.0;
const NEAR: f64 = 1.0;
/// flachste Rampe beim Eintauchen entlang der Leiste
const RAMP: f64 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// Leiste: Breite und Höhe (die Höhe zeigt nach oben)
    pub w: f64,
    pub h: f64,
    /// Rundstab
    pub d: f64,
    /// runder Teil entlang der Achse
    pub start: f64,
    pub len: f64,
    /// Fräser: Durchmesser und flacher Teil der Stirn (Radiusfräser: ohne die Rundung)
    pub tool: f64,
    pub flat: f64,
    /// Tiefe je Durchgang und Versatz der Bahnen
    pub step: f64,
    pub over: f64,
    pub way: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bad {
    /// der Rundstab ist dicker als die Leiste
    Thick,
    /// kürzer als der Fräser breit ist
    Short,
}

/// Ein Zug des Fräsers ohne Abheben: Punkte (X, Winkel in Grad, Abstand der Fräserspitze von der Achse)
#[derive(Clone, Debug, PartialEq)]
pub struct Pass {
    pub level: usize,
    /// bis hierhin steht noch Holz (Radius nach dem Durchgang davor)
    pub top: f64,
    pub pts: Vec<[f64; 3]>,
}

impl Bar {
    /// Abstand Achse – Ecke
    pub fn corner(&self) -> f64 {
        (self.w / 2.0).hypot(self.h / 2.0)
    }
    /// Abstand Achse – Oberseite (Z 0)
    pub fn zero(&self) -> f64 {
        self.h / 2.0
    }
    pub fn safe_z(&self) -> f64 {
        self.corner() - self.zero() + CLEAR
    }
    /// Wege der Fräsermitte in X
    pub fn span(&self) -> [f64; 2] {
        [self.start + self.tool / 2.0, self.start + self.len - self.tool / 2.0]
    }
    pub fn check(&self) -> Option<Bad> {
        if self.d > self.w.min(self.h) + 1e-9 {
            Some(Bad::Thick)
        } else if self.len < self.tool + 1.0 {
            Some(Bad::Short)
        } else {
            None
        }
    }
    /// Radius nach jedem Durchgang, von außen nach innen
    pub fn levels(&self) -> Vec<f64> {
        let (top, r) = (self.corner(), self.d / 2.0);
        let mut n = ((top - r) / self.step.max(0.05) - 1e-9).ceil().max(1.0) as usize;
        if self.way != "along" {
            n += n % 2;
        }
        (1..=n).map(|k| top - (top - r) * k as f64 / n as f64).collect()
    }
    /// Radius der eckigen Leiste in Richtung `deg` (0 = oben)
    pub fn blank(&self, deg: f64) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let to = |half: f64, k: f64| if k.abs() < 1e-12 { f64::INFINITY } else { half / k.abs() };
        to(self.h / 2.0, c).min(to(self.w / 2.0, s))
    }
    /// Zeilen rundherum beim Fräsen entlang der Leiste
    fn lines(&self, rho: f64) -> usize {
        (2.0 * PI * rho / self.shift()).ceil().max(12.0) as usize
    }
    /// Versatz der Bahnen: nie so breit wie die flache Stirn, sonst bliebe dazwischen etwas stehen
    pub fn shift(&self) -> f64 {
        self.over.min(self.flat * 0.8).max(0.05)
    }
    /// so weit ragen die Kanten zwischen den Zeilen über den Rundstab hinaus („entlang“: ein feines Vieleck)
    pub fn facet(&self) -> f64 {
        let r = self.d / 2.0;
        if self.way == "along" { r / (PI / self.lines(r) as f64).cos() - r } else { 0.0 }
    }
    /// Steht unter der Stirn des Fräsers bei diesem Winkel noch Holz? `before` = Radius nach dem Durchgang davor
    fn wood(&self, deg: f64, rho: f64, before: f64) -> bool {
        (-90..=90).any(|k| {
            let a = k as f64;
            let r = self.blank(deg + a).min(before * 1.01);
            let (s, c) = a.to_radians().sin_cos();
            r * c > rho + 1e-6 && (r * s).abs() <= self.flat / 2.0 + 0.5
        })
    }

    /// Umdrehungen am Stück beim Weg „spiral“
    pub fn turns(&self) -> usize {
        let [x0, x1] = self.span();
        ((x1 - x0) / self.shift()).ceil().max(1.0) as usize + 3
    }

    pub fn passes(&self) -> Vec<Pass> {
        if self.way == "along" { self.along() } else { self.spiral() }
    }

    fn spiral(&self) -> Vec<Pass> {
        let [x0, x1] = self.span();
        let turns = self.turns() - 3;
        let mut before = self.corner();
        let mut out = vec![];
        for (level, rho) in self.levels().into_iter().enumerate() {
            let there = level % 2 == 0;
            let (a, b) = if there { (x0, x1) } else { (x1, x0) };
            let deg = |k: usize| 360.0 * if there { k } else { turns + 3 - k } as f64;
            // eine Umdrehung lang hinein, eine auf der Tiefe, dann weiter, am Ende noch einmal rundherum
            let mut pts = vec![[a, deg(0), before], [a, deg(1), rho], [a, deg(2), rho]];
            pts.extend((1..=turns).map(|k| [a + (b - a) * k as f64 / turns as f64, deg(k + 2), rho]));
            pts.push([b, deg(turns + 3), rho]);
            out.push(Pass { level, top: before, pts });
            before = rho;
        }
        out
    }

    fn along(&self) -> Vec<Pass> {
        let [x0, x1] = self.span();
        let mut before = self.corner();
        let mut out = vec![];
        for (level, rho) in self.levels().into_iter().enumerate() {
            let n = self.lines(rho);
            // hin 0 → 360°, im nächsten Durchgang zurück
            let at = |j: usize| if level % 2 == 0 { j } else { n - j } as f64 * 360.0 / n as f64;
            let mut run: Vec<[f64; 3]> = vec![];
            let mut left = true;
            for j in 0..n {
                if !self.wood(at(j), rho, before) {
                    if !run.is_empty() {
                        out.push(Pass { level, top: before, pts: std::mem::take(&mut run) });
                    }
                    continue;
                }
                let deg = at(j);
                let (a, b) = if left { (x0, x1) } else { (x1, x0) };
                if run.is_empty() {
                    // schräg hinein, zurück zum Rand, dann die ganze Zeile
                    let slope = ((before - rho) / RAMP.to_radians().tan()).min(x1 - x0);
                    run.extend([[a, deg, before], [a + (b - a).signum() * slope, deg, rho], [a, deg, rho]]);
                } else {
                    run.push([a, deg, rho]);
                }
                run.push([b, deg, rho]);
                left = !left;
            }
            if !run.is_empty() {
                out.push(Pass { level, top: before, pts: run });
            }
            before = rho;
        }
        out
    }

    /// Dreiecke zum Ansehen: der Stab nach `done` Durchgängen, an beiden Enden bleibt er eckig. Achse = X, Mitte = 0
    pub fn mesh(&self, done: usize) -> Vec<[[f64; 3]; 3]> {
        let lv = self.levels();
        let rho = if done == 0 { f64::INFINITY } else { lv[done.min(lv.len()) - 1] };
        let edge = self.w.atan2(self.h).to_degrees();
        let mut degs: Vec<f64> = (0..180).map(|k| k as f64 * 2.0).chain([edge, 180.0 - edge, 180.0 + edge, 360.0 - edge]).collect();
        degs.sort_by(f64::total_cmp);
        degs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let ring = |x: f64, cap: f64| -> Vec<[f64; 3]> {
            degs.iter().map(|&a| { let (s, c) = a.to_radians().sin_cos(); let r = self.blank(a).min(cap); [x, r * s, r * c] }).collect()
        };
        let more = (self.len * 0.12).clamp(8.0, 60.0);
        let (a, b) = (self.start, self.start + self.len);
        let rings = [ring(a - more, f64::INFINITY), ring(a, f64::INFINITY), ring(a, rho), ring(b, rho), ring(b, f64::INFINITY), ring(b + more, f64::INFINITY)];
        let n = degs.len();
        let mut out = vec![];
        for pair in rings.windows(2) {
            for i in 0..n {
                let j = (i + 1) % n;
                let (p, q, r, s) = (pair[0][i], pair[0][j], pair[1][i], pair[1][j]);
                out.extend([[p, r, q], [q, r, s]]);
            }
        }
        for (r, back) in [(&rings[0], true), (&rings[5], false)] {
            let c = [r[0][0], 0.0, 0.0];
            for i in 0..n {
                let j = (i + 1) % n;
                out.push(if back { [c, r[i], r[j]] } else { [c, r[j], r[i]] });
            }
        }
        out
    }
}

/// Drehachse der Maschine (Einstellungen des Programms)
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// eigene A-Achse in Grad; sonst steckt sie am Anschluss einer Linearachse
    pub a: bool,
    pub mm_per_rot: f64,
    /// sie liegt entlang Y
    pub along_y: bool,
    pub reverse: bool,
}

/// Fräser und Texte für das Programm. Texte kommen schon ohne Klammern und Umlaute
pub struct Head<'a> {
    pub title: String,
    /// fertige Kommentarzeilen über dem Programm
    pub notes: Vec<String>,
    pub tool: String,
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
    /// M3 oder M4
    pub spindle: &'a str,
    /// Zeile zum Werkzeug laden (Steuerung mit Werkzeugtabelle), sonst leer
    pub load: String,
    pub t: &'a dyn Fn(&str) -> String,
}

fn n(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.to_string() }
}

/// Minuten: Weg an der Schneide durch den Vorschub, dazu 3 s je Anfahrt
pub fn minutes(list: &[Pass], feed: f64) -> f64 {
    let way: f64 = list.iter().flat_map(|p| p.pts.windows(2)).map(|w| surface(w[0], w[1])).sum();
    way / feed.max(1.0) + list.len() as f64 * 0.05
}
fn surface(a: [f64; 3], b: [f64; 3]) -> f64 {
    let round = (b[1] - a[1]).to_radians() * (a[2] + b[2]) / 2.0;
    ((b[0] - a[0]).powi(2) + round.powi(2) + (b[2] - a[2]).powi(2)).sqrt()
}

/// Das ganze Programm. F ist je Fahrt so gerechnet, dass die Schneide mit `feed` über das Holz läuft
pub fn gcode(b: &Bar, ax: &Axis, h: &Head) -> String {
    let t = |k: &str| format!("({})", (h.t)(k));
    let list = b.passes();
    let levels = b.levels();
    let safe = n(b.safe_z());
    // Namen der Achsen: Leiste entlang X (Drehung A oder Y) bzw. entlang Y (Drehung A oder X, dort andersherum)
    let (lin, rot) = if ax.along_y { ("Y", if ax.a { "A" } else { "X" }) } else { ("X", if ax.a { "A" } else { "Y" }) };
    let unit = if ax.a { 1.0 } else { ax.mm_per_rot / 360.0 };
    let sign = if ax.reverse != (ax.along_y && !ax.a) { -1.0 } else { 1.0 };
    let turn = |deg: f64| n(sign * deg * unit);
    let z = |rho: f64| n(rho - b.zero());
    let mut g: Vec<String> = h.notes.clone();
    g.extend([
        format!("({})", h.title),
        format!("G21 {}", t("gc.unitMm")),
        format!("G90 {}", t("gc.absolute")),
        format!("G0 Z{safe} {}", t("gc.safeZ")),
    ]);
    if !h.load.is_empty() {
        g.push(h.load.clone());
    }
    g.extend([String::new(), format!("({})", h.tool), format!("{} S{} {}", h.spindle, n(h.rpm.round()), t("gc.spindleOn").replace("{rpm}", &n(h.rpm.round())))]);
    let mut level = usize::MAX;
    for p in &list {
        if p.level != level {
            level = p.level;
            let text = (h.t)("rnd.gcPass").replace("{i}", &(level + 1).to_string()).replace("{n}", &levels.len().to_string()).replace("{d}", &format!("{:.2}", 2.0 * levels[level]));
            g.push(format!("\n(--- {text} ---)"));
        }
        let first = p.pts[0];
        g.push(format!("G0 Z{safe}"));
        g.push(format!("G0 {lin}{} {rot}{}", n(first[0]), turn(first[1])));
        g.push(format!("G0 Z{}", z(p.top + NEAR)));
        g.push(format!("G1 Z{} F{}", z(first[2]), n(h.plunge.max(1.0).round())));
        let mut sent = String::new();
        for w in p.pts.windows(2) {
            let (a, q) = (w[0], w[1]);
            let mach = ((q[0] - a[0]).powi(2) + ((q[1] - a[1]) * unit).powi(2) + (q[2] - a[2]).powi(2)).sqrt();
            let way = surface(a, q);
            if !(way > 1e-9) {
                continue;
            }
            let mut l = "G1".to_string();
            for (name, old, new) in [(lin, n(a[0]), n(q[0])), (rot, turn(a[1]), turn(q[1])), ("Z", z(a[2]), z(q[2]))] {
                if old != new {
                    l += &format!(" {name}{new}");
                }
            }
            let f = n((h.feed * mach / way).max(1.0).round());
            if f != sent {
                l += &format!(" F{f}");
                sent = f;
            }
            g.push(l);
        }
    }
    g.extend([String::new(), format!("G0 Z{safe}"), format!("M5 {}", t("gc.spindleOff")), format!("G0 {lin}0 {}", t("gc.park")), format!("M30 {}", t("gc.end")), String::new()]);
    g.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(way: &str) -> Bar {
        Bar { w: 40.0, h: 40.0, d: 35.0, start: 10.0, len: 60.0, tool: 6.0, flat: 6.0, step: 2.0, over: 2.4, way: way.into() }
    }
    fn all() -> Vec<Bar> {
        let mut l: Vec<Bar> = WAYS.iter().map(|w| bar(w)).collect();
        for w in WAYS {
            l.push(Bar { w: 30.0, h: 50.0, d: 28.0, step: 3.5, ..bar(w) });
            l.push(Bar { w: 50.0, h: 30.0, d: 12.0, step: 1.0, over: 99.0, flat: 4.0, ..bar(w) });
        }
        l
    }

    /// Holz auf einem Raster (X, Winkel) wirklich abtragen: Stirn des Fräsers = Kreisscheibe in der Höhe rho. Antwort: Radien
    /// je Stelle und die größte Tiefe, die der Fräser auf einmal nehmen musste
    fn cut(b: &Bar, xs: &[f64]) -> (Vec<Vec<f64>>, f64) {
        const N: usize = 720;
        let mut wood: Vec<Vec<f64>> = xs.iter().map(|_| (0..N).map(|k| b.blank(k as f64 * 0.5)).collect()).collect();
        let mut deepest = 0.0f64;
        for p in b.passes() {
            for w in p.pts.windows(2) {
                let (a, q) = (w[0], w[1]);
                let steps = (((q[1] - a[1]).abs() / 1.0).max((q[0] - a[0]).abs() / 0.4)).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let u = s as f64 / steps as f64;
                    let (x, deg, rho) = (a[0] + (q[0] - a[0]) * u, a[1] + (q[1] - a[1]) * u, a[2] + (q[2] - a[2]) * u);
                    for (i, xm) in xs.iter().enumerate() {
                        let off = (xm - x).abs();
                        if off > b.tool / 2.0 {
                            continue;
                        }
                        let half = ((b.tool / 2.0).powi(2) - off * off).sqrt();
                        for k in -170..=170i64 {
                            let (sn, cs) = (k as f64 * 0.5).to_radians().sin_cos();
                            let at = ((deg * 2.0).round() as i64 + k).rem_euclid(N as i64) as usize;
                            let r = wood[i][at];
                            if r * cs > rho && rho / cs * sn.abs() <= half {
                                deepest = deepest.max(r * cs - rho);
                                wood[i][at] = rho / cs;
                            }
                        }
                    }
                }
            }
        }
        (wood, deepest)
    }

    #[test]
    fn a_square_bar_gets_round_and_its_ends_stay_square() {
        for b in all() {
            assert_eq!(b.check(), None);
            let mid = b.start + b.len / 2.0;
            let (e0, e1) = (b.start, b.start + b.len);
            let (wood, deepest) = cut(&b, &[e0 - 0.2, e0 + 1.5, mid, mid + 3.3, e1 - 1.5, e1 + 0.2]);
            for (i, ring) in wood.iter().enumerate() {
                let (lo, hi) = ring.iter().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(*v), m.1.max(*v)));
                if i == 0 || i == 5 {
                    assert!((hi - b.corner()).abs() < 0.05, "the end was cut: {hi} {b:?}");
                } else {
                    assert!(lo >= b.d / 2.0 - 1e-6, "too deep: {lo} {b:?}");
                    assert!(hi <= b.d / 2.0 + b.facet() + 0.03, "wood left at {i}: {hi} {b:?}");
                }
            }
            // nie tiefer als eine Zustellung (die feinen Kanten der Zeilen kommen dazu)
            assert!(deepest <= b.step + 0.35, "{deepest} {b:?}");
        }
    }

    #[test]
    fn levels_go_from_the_corner_to_the_bar() {
        let b = bar("spiral");
        let l = b.levels();
        assert!((b.corner() - 28.284).abs() < 1e-3 && (b.safe_z() - 13.284).abs() < 1e-3);
        // 28,28 → 17,5 in höchstens 2 mm: sechs Durchgänge
        assert_eq!((l.len(), *l.last().unwrap()), (6, 17.5));
        // mit 2,5 mm reichen fünf, „spiral“ nimmt eine gerade Zahl
        assert_eq!((Bar { step: 2.5, ..bar("spiral") }.levels().len(), Bar { step: 2.5, ..bar("along") }.levels().len()), (6, 5));
        assert_eq!(Bar { d: 41.0, ..bar("along") }.check(), Some(Bad::Thick));
        assert_eq!(Bar { len: 5.0, ..bar("along") }.check(), Some(Bad::Short));
        // „entlang“ lässt über den flachen Seiten Zeilen aus: weniger Weg
        let way = |b: &Bar| minutes(&b.passes(), 1000.0);
        assert!(way(&Bar { len: 400.0, ..bar("along") }) < 0.8 * way(&Bar { len: 400.0, ..bar("spiral") }));
    }

    #[test]
    fn mesh_is_closed_and_shrinks() {
        let b = bar("spiral");
        let vol = |m: &[[[f64; 3]; 3]]| m.iter().map(|t| { let [a, b, c] = t; (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0 }).sum::<f64>();
        let v: Vec<f64> = (0..=6).map(|k| vol(&b.mesh(k))).collect();
        assert!(v.windows(2).all(|w| w[1] < w[0]) && v[6] > 0.0, "{v:?}");
        // eckig 40 × 40 über die ganze Länge (60 + 2 × 8)
        assert!((v[0] - 1600.0 * 76.0).abs() < 1.0, "{}", v[0]);
        assert!((v[6] - (1600.0 * 16.0 + PI * 17.5 * 17.5 * 60.0)).abs() < 60.0, "{}", v[6]);
        let mut edges = std::collections::HashMap::new();
        let key = |p: [f64; 3]| p.map(|v| (v * 1e4).round() as i64);
        for t in b.mesh(6) {
            for i in 0..3 {
                let (p, q) = (key(t[i]), key(t[(i + 1) % 3]));
                if p != q {
                    *edges.entry((p, q)).or_insert(0i32) += 1;
                    *edges.entry((q, p)).or_insert(0) -= 1;
                }
            }
        }
        assert!(edges.values().all(|v| *v == 0));
    }

    fn text(b: &Bar, ax: &Axis) -> String {
        let t = |k: &str| k.to_string();
        gcode(b, ax, &Head { title: "bar".into(), notes: vec!["(axis)".into()], tool: "End mill".into(), feed: 1500.0, plunge: 300.0, rpm: 16000.0, spindle: "M3", load: String::new(), t: &t })
    }

    /// Eilgang: seitlich und drehend nur über der Ecke, nach unten nie bis ins Holz. A dreht in einem Durchgang nur in
    /// eine Richtung und steht am Ende wieder bei 0 (spiral), X bleibt zwischen den Enden, die Schneide läuft immer mit dem Vorschub über das Holz
    #[test]
    fn program_is_safe() {
        for b in all() {
            let g = text(&b, &Axis { a: true, mm_per_rot: 0.0, along_y: false, reverse: false });
            let (mut p, mut f) = ([0.0, 0.0, 99.0], 0.0);
            let (mut top, mut level, mut on, mut cuts, mut most) = (b.corner(), 0, false, 0, 0.0f64);
            for l in g.lines() {
                let code = l.split('(').next().unwrap();
                on = (on || code.starts_with("M3 ")) && !code.starts_with("M5");
                if l == "(--- rnd.gcPass ---)" {
                    top = if level == 0 { b.corner() } else { b.levels()[level - 1] };
                    level += 1;
                }
                let v = |c: char| code.split_whitespace().find_map(|w| w.strip_prefix(c)).map(|v| v.parse::<f64>().unwrap());
                let q = [v('X').unwrap_or(p[0]), v('A').unwrap_or(p[1]), v('Z').unwrap_or(p[2])];
                f = v('F').unwrap_or(f);
                if code.starts_with("G0") {
                    assert!(q[0] == p[0] && q[1] == p[1] || p[2].min(q[2]) >= b.safe_z() - 1e-3, "sideways too low: {l}");
                    assert!(q[2] + b.zero() >= top + NEAR - 1e-3, "rapid into the wood: {l}");
                } else if code.starts_with("G1") {
                    assert!(on, "spindle off: {l}");
                    cuts += 1;
                    assert!((q[1] - p[1]) * if level % 2 == 1 { 1.0 } else { -1.0 } >= 0.0, "A turns back: {l}");
                    most = most.max(q[1].abs());
                    assert!(q[0] >= b.span()[0] - 1e-3 && q[0] <= b.span()[1] + 1e-3, "{l}");
                    assert!(q[2] + b.zero() >= b.d / 2.0 - 1e-3, "too deep: {l}");
                    let mach = (0..3).map(|i| (q[i] - p[i]).powi(2)).sum::<f64>().sqrt();
                    let way = surface([p[0], p[1], p[2] + b.zero()], [q[0], q[1], q[2] + b.zero()]);
                    if q[..2] != p[..2] {
                        assert!((way / (mach / f) - 1500.0).abs() < 20.0, "feed {}: {l}", way / (mach / f));
                    }
                }
                p = q;
            }
            assert_eq!(level, b.levels().len());
            assert!(if b.way == "along" { most <= 360.0 } else { p[1] == 0.0 && most == 360.0 * b.turns() as f64 }, "{} {most}", p[1]);
            assert!(cuts > 50 && !on && p[2] >= b.safe_z() - 1e-3, "{g}");
        }
    }

    /// Gleiche Umrechnung wie der Rest des Programms (rotarywrap.rs): Anschluss, Lage und Drehrichtung
    #[test]
    fn axes_like_the_rest_of_the_program() {
        let b = Bar { w: 40.0, h: 40.0, d: 40.0, ..bar("spiral") };
        for (a, along_y, reverse) in [(true, false, false), (true, false, true), (true, true, false), (false, false, false), (false, false, true), (false, true, false), (false, true, true)] {
            let g = text(&b, &Axis { a, mm_per_rot: 80.0, along_y, reverse });
            let o = crate::rotarywrap::Options { axis: if a { "a" } else { "y" }.into(), drive_dia: 40.0, part_dia: 40.0, mm_per_rot: Some(80.0), along: Some(if along_y { "y" } else { "x" }.into()), reverse, input: Some("internal".into()), ..Default::default() };
            // eine Umdrehung am Umfang (125,6637 mm) bei X 13
            let flat = vec!["G90".to_string(), "G0 X13 Y0".into(), "G1 X13 Y125.66371 F1500".into()];
            let w = crate::rotarywrap::wrap_gcode(&flat, &o).unwrap();
            let words = |l: &str| { let mut v: Vec<String> = l.split_whitespace().filter(|w| "XYA".contains(&w[..1])).map(String::from).collect(); v.sort(); v };
            let turn: Vec<String> = words(&w[2]).into_iter().filter(|x| !words(&w[1]).contains(x)).collect();
            assert_eq!(turn.len(), 1, "{w:?}");
            assert!(g.lines().any(|l| l.starts_with("G1") && words(l) == turn), "{turn:?} is missing in\n{}", g.lines().take(24).collect::<Vec<_>>().join("\n"));
        }
    }
}
