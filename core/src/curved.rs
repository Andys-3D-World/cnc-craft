//! LASER AUF GEWÖLBTEN TEILEN: Z folgt der Oberfläche, damit der Fokus überall stimmt (Schritt in gcodefinish.rs).
//!
//! Die Zeichnung wird von oben auf das Teil projiziert. Jede Bewegung bekommt ein Z, lange Strecken werden so geteilt, dass
//! die Bahn höchstens `TOL` neben der Fläche liegt. Zwei Arten von Flächen:
//!  - berechnet: liegender Zylinder oder Kugel (Z0 = Fokus am höchsten Punkt)
//!  - gemessen: Raster aus Höhen (heightmap.rs), Z0 = Fokus am ersten Punkt
//!
//! SICHERHEIT: Fahrten ohne Laser folgen der Fläche genauso, sonst liefe der Kopf quer durch die Kuppe. Vor der ersten Fahrt
//! geht Z über den höchsten Punkt, und nie geht es tiefer als an der tiefsten Stelle, an der gelasert wird. Stößt der Kopf
//! mit der angegebenen Breite irgendwo an, gibt es kein Programm. Nach dem letzten Schnitt hebt der Kopf zuerst an.
use crate::gcodesim::{hypot2, mn, mx};
use crate::heightmap::{height_at, HeightMap};
use crate::jsmath::to_fixed;
use serde::{Deserialize, Serialize};

/// so weit darf die Bahn neben der Fläche liegen (mm); der Fokus eines Lasers ist um ein Vielfaches länger
const TOL: f64 = 0.03;
/// Abtastweite beim Teilen und kürzestes Stück (mm)
const STEP: f64 = 0.5;
/// vor der ersten Fahrt so weit über den höchsten Punkt
const ABOVE: f64 = 1.0;
const MAX_LINES: usize = 3_000_000;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Surface {
    /// Zylinder liegt entlang X oder Y; `c` = Mittellinie auf der anderen Achse
    Cyl { dia: f64, #[serde(rename = "alongX")] along_x: bool, c: f64 },
    Dome { dia: f64, cx: f64, cy: f64 },
    Points { map: HeightMap },
}

#[derive(Deserialize, Clone, Debug)]
pub struct Step {
    pub surface: Surface,
    /// Abstand Kopf–Teil im Fokus und halbe Breite des Kopfs unten (mm); 0 = nicht prüfen
    #[serde(default)]
    pub gap: f64,
    #[serde(default)]
    pub half: f64,
    /// Kommentarzeilen über dem Programm
    #[serde(default)]
    pub head: Vec<String>,
}

/// Was nicht geht: Textschlüssel, Zeile (ab 0), Zahl dazu
#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct Refused {
    pub error: &'static str,
    pub line: usize,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Followed {
    #[serde(skip)]
    pub lines: Vec<String>,
    /// tiefste und höchste Stelle, an der gelasert wird
    pub min: f64,
    pub max: f64,
    /// steilste gelaserte Stelle in Grad
    pub steep: f64,
}

impl Surface {
    /// Höhe über Z0; None = dort ist kein Teil mehr
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        let ball = |d: f64, dia: f64| {
            let r = dia / 2.0;
            (r > 0.0 && d <= r).then(|| (r * r - d * d).max(0.0).sqrt() - r)
        };
        match self {
            Surface::Cyl { dia, along_x, c } => ball((if *along_x { y } else { x } - c).abs(), *dia),
            Surface::Dome { dia, cx, cy } => ball(hypot2(x - cx, y - cy), *dia),
            Surface::Points { map } => {
                let (w, h) = (map.dx * (map.nx - 1.0), map.dy * (map.ny - 1.0));
                let on = x >= map.x0 - 1e-6 && x <= map.x0 + w + 1e-6 && y >= map.y0 - 1e-6 && y <= map.y0 + h + 1e-6;
                Some(height_at(map, x, y)).filter(|z| on && z.is_finite())
            }
        }
    }
    /// ohne Laser auch daneben: neben einem Messraster gilt die Höhe am Rand (Überlauf einer Rasterzeile), neben einem
    /// Zylinder oder einer Kugel die tiefste erlaubte
    fn near(&self, p: [f64; 2], min: f64) -> f64 {
        let z = if let Surface::Points { map } = self { height_at(map, p[0], p[1]) } else { self.at(p[0], p[1]).unwrap_or(min) };
        if z.is_finite() { mx(min, z) } else { min }
    }
    /// höchster Punkt der ganzen Fläche
    fn top(&self) -> f64 {
        match self {
            Surface::Points { map } => {
                let n = |v: f64| (v as usize).max(2) * 4;
                let (w, h) = (map.dx * (map.nx - 1.0), map.dy * (map.ny - 1.0));
                let (a, b) = (n(map.nx), n(map.ny));
                (0..=a).flat_map(|i| (0..=b).map(move |j| (i, j))).map(|(i, j)| height_at(map, map.x0 + w * i as f64 / a as f64, map.y0 + h * j as f64 / b as f64)).fold(f64::MIN, mx)
            }
            _ => 0.0,
        }
    }
    /// Steigung (mm Höhe je mm Weg) um die Stelle
    fn slope(&self, x: f64, y: f64) -> f64 {
        const D: f64 = 0.25;
        let g = |dx: f64, dy: f64| match (self.at(x - dx, y - dy), self.at(x + dx, y + dy)) {
            (Some(a), Some(b)) => (b - a) / (2.0 * D),
            _ => 0.0,
        };
        hypot2(g(D, 0.0), g(0.0, D))
    }
}

/// Wörter einer Zeile ohne Kommentare
fn words(raw: &str) -> Vec<(char, f64)> {
    let mut text = String::new();
    let mut deep = 0;
    for c in raw.chars() {
        match c {
            ';' if deep == 0 => break,
            '(' => deep += 1,
            ')' => deep = (deep - 1).max(0),
            c if deep == 0 && !c.is_whitespace() => text.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    let mut out = vec![];
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let l = b[i];
        let mut j = i + 1;
        while j < b.len() && (b[j].is_ascii_digit() || matches!(b[j], '.' | '-' | '+')) {
            j += 1;
        }
        if l.is_ascii_alphabetic() {
            if let Ok(v) = b[i + 1..j].iter().collect::<String>().parse::<f64>() {
                out.push((l, v));
            }
        }
        i = j;
    }
    out
}
fn f3(v: f64) -> String {
    let t = to_fixed(v, 3);
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.') } else { &t };
    if t == "-0" { "0".into() } else { t.to_string() }
}

/// Lesestand des Programms
#[derive(Clone)]
struct Pen {
    x: Option<f64>,
    y: Option<f64>,
    /// Z des Programms (Tiefe je Durchgang), 0 = Fokus auf der Fläche
    z: f64,
    motion: f64,
    on: bool,
    s: f64,
    /// G91: so stellt lasergcode.rs die Höhe je Durchgang (nur Z)
    rel: bool,
}
/// Eine Bewegung: Zeile, von, nach, Z des Programms vorher und nachher, brennt der Laser?
struct Move {
    from: Option<[f64; 2]>,
    to: [f64; 2],
    z: [f64; 2],
    burn: bool,
}

/// Zeile lesen. Ok(None) = keine Bewegung in X/Y/Z
fn read(raw: &str, ws: &[(char, f64)], pen: &mut Pen) -> Result<Option<Move>, &'static str> {
    if raw.trim_start().starts_with('$') || ws.is_empty() {
        return Ok(None);
    }
    let get = |l: char| ws.iter().find(|w| w.0 == l).map(|w| w.1);
    for &(l, v) in ws {
        match (l, v) {
            ('G', v) if v == 20.0 => return Err("curve.errInch"),
            ('G', v) if v == 92.0 || v == 10.0 || v == 2.0 || v == 3.0 || v == 18.0 || v == 19.0 || (38.0..39.0).contains(&v) || (81.0..=89.0).contains(&v) => return Err("curve.errCode"),
            ('A' | 'B' | 'C', _) => return Err("curve.errCode"),
            ('G', v) if v == 90.0 || v == 91.0 => pen.rel = v == 91.0,
            ('G', v) if v == 0.0 || v == 1.0 => pen.motion = v,
            ('M', v) if v == 3.0 || v == 4.0 => pen.on = true,
            ('M', v) if v == 5.0 => pen.on = false,
            ('S', v) => pen.s = v,
            _ => {}
        }
    }
    // Maschinenkoordinaten: danach ist die Lage unbekannt
    if ws.iter().any(|w| w.0 == 'G' && (w.1 == 53.0 || w.1 == 28.0 || w.1 == 30.0)) {
        (pen.x, pen.y) = (None, None);
        return Ok(None);
    }
    let (gx, gy, gz) = (get('X'), get('Y'), get('Z'));
    if gx.is_none() && gy.is_none() && gz.is_none() {
        return Ok(None);
    }
    if pen.rel && (gx.is_some() || gy.is_some()) {
        return Err("curve.errCode");
    }
    let from = pen.x.zip(pen.y).map(|(x, y)| [x, y]);
    let was = pen.z;
    (pen.x, pen.y, pen.z) = (gx.or(pen.x), gy.or(pen.y), gz.map_or(pen.z, |z| if pen.rel { pen.z + z } else { z }));
    let Some((x, y)) = pen.x.zip(pen.y) else {
        // erst eine Achse bekannt: so eine Fahrt lässt sich nicht einordnen
        return if gz.is_some() && gx.is_none() && gy.is_none() { Ok(None) } else { Err("curve.errFirst") };
    };
    Ok(Some(Move { from, to: [x, y], z: [was, pen.z], burn: pen.on && pen.s > 0.0 && pen.motion == 1.0 }))
}

/// Punkte einer Strecke in höchstens `STEP` Abstand
fn samples(a: [f64; 2], b: [f64; 2]) -> impl Iterator<Item = [f64; 2]> {
    let n = mn(1e6, mx(1.0, (hypot2(b[0] - a[0], b[1] - a[1]) / STEP).ceil())) as usize;
    (0..=n).map(move |k| {
        let u = k as f64 / n as f64;
        [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
    })
}

pub fn follow(src: &[String], st: &Step) -> Result<Followed, Refused> {
    let start = Pen { x: None, y: None, z: 0.0, motion: 0.0, on: false, s: 0.0, rel: false };
    let no = |error: &'static str, line: usize, value: f64| Refused { error, line, value };
    let sf = &st.surface;
    // 1. wo wird gelasert: tiefste, höchste und steilste Stelle, Platz für den Kopf
    let (mut min, mut max, mut steep) = (f64::MAX, f64::MIN, 0.0f64);
    let (mut pen, mut worst, mut last) = (start.clone(), (0.0f64, 0usize), 0);
    for (i, raw) in src.iter().enumerate() {
        let Some(m) = read(raw, &words(raw), &mut pen).map_err(|e| no(e, i, 0.0))? else { continue };
        let Some(a) = m.from.filter(|_| m.burn) else { continue };
        last = i;
        for p in samples(a, m.to) {
            let z = sf.at(p[0], p[1]).ok_or(no("curve.errOff", i, 0.0))?;
            (min, max, steep) = (mn(min, z), mx(max, z), mx(steep, sf.slope(p[0], p[1])));
            if st.gap > 0.0 && st.half > 0.0 {
                let low = z + mn(m.z[0], m.z[1]) + st.gap;
                let hit = around(sf, p, st.half) - low;
                if hit > worst.0 {
                    worst = (hit, i);
                }
            }
        }
    }
    if worst.0 > 1e-6 {
        return Err(no("curve.errHead", worst.1, worst.0));
    }
    if min > max {
        // nichts zu lasern
        return Ok(Followed { lines: src.to_vec(), min: 0.0, max: 0.0, steep: 0.0 });
    }
    // 2. Z dazu; ohne Laser nie tiefer als an der tiefsten gelaserten Stelle
    let h = |p: [f64; 2]| sf.near(p, min);
    let mut out: Vec<String> = st.head.clone();
    let up = format!("G0 Z{}", f3(sf.top() + ABOVE));
    let (mut pen, mut lifted, mut done) = (start, false, false);
    for (i, raw) in src.iter().enumerate() {
        let ws = words(raw);
        let Some(m) = read(raw, &ws, &mut pen).map_err(|e| no(e, i, 0.0))? else {
            if i > last && !done && ws.iter().any(|w| w.0 == 'M' && (w.1 == 2.0 || w.1 == 30.0)) {
                out.push(up.clone());
                done = true;
            }
            // hier entsteht alles mit festen Koordinaten
            if ws.contains(&('G', 91.0)) {
                continue;
            }
            // ein Z vor der ersten Fahrt gilt ab dort (steht im Lesestand)
            if !ws.iter().any(|w| w.0 == 'Z') || ws.iter().any(|w| w.0 == 'G' && (w.1 == 53.0 || w.1 == 28.0 || w.1 == 30.0)) {
                out.push(raw.clone());
            }
            continue;
        };
        let rest: String = ws.iter().filter(|w| !matches!(w.0, 'X' | 'Y' | 'Z' | 'N') && !(w.0 == 'G' && w.1 < 2.0)).map(|w| format!(" {}{}", w.0, f3(w.1))).collect();
        let g = if pen.motion == 1.0 { "G1" } else { "G0" };
        // fertig: anheben und oben bleiben
        if i > last {
            if !done {
                out.push(up.clone());
                done = true;
            }
            if ws.iter().any(|w| matches!(w.0, 'X' | 'Y')) {
                out.push(format!("{g} X{} Y{}{rest}", f3(m.to[0]), f3(m.to[1])));
            }
            continue;
        }
        let to_z = h(m.to) + m.z[1];
        let Some(a) = m.from else {
            // Lage unbekannt: erst über alles, dann hin, dann auf die Fläche
            out.push(up.clone());
            out.push(format!("{g} X{} Y{}{rest}", f3(m.to[0]), f3(m.to[1])));
            out.push(format!("{g} Z{}", f3(to_z)));
            lifted = true;
            continue;
        };
        if !lifted {
            out.push(up.clone());
            lifted = true;
        }
        let pts: Vec<[f64; 2]> = samples(a, m.to).collect();
        let n = pts.len() - 1;
        let z: Vec<f64> = pts.iter().enumerate().map(|(k, p)| h(*p) + m.z[0] + (m.z[1] - m.z[0]) * k as f64 / n as f64).collect();
        let mut from = 0;
        let mut first = true;
        while from < n {
            let to = reach(&z, from);
            out.push(format!("{g} X{} Y{} Z{}{}", f3(pts[to][0]), f3(pts[to][1]), f3(z[to]), if first { rest.as_str() } else { "" }));
            (from, first) = (to, false);
        }
        if out.len() > MAX_LINES {
            return Err(no("curve.errLong", i, 0.0));
        }
    }
    if !done {
        out.push(up);
    }
    Ok(Followed { lines: out, min, max, steep: steep.atan().to_degrees() })
}

/// Fährt Z beim Lasern mit? Fahrten in X/Y mit eigenem Z, und zwar mit mehr als einem Wert
pub fn rides<S: AsRef<str>>(lines: &[S]) -> bool {
    let mut seen = None;
    lines.iter().any(|l| {
        let l = l.as_ref();
        if !l.contains(['Z', 'z']) {
            return false;
        }
        let w = words(l);
        let Some(z) = w.iter().find(|w| w.0 == 'Z').map(|w| w.1).filter(|_| w.iter().any(|w| matches!(w.0, 'X' | 'Y'))) else { return false };
        *seen.get_or_insert(z) != z
    })
}

/// so weit reicht eine Gerade ab `from`, ohne mehr als TOL neben den Höhen zu liegen
fn reach(z: &[f64], from: usize) -> usize {
    let fits = |to: usize| {
        let d = (z[to] - z[from]) / (to - from) as f64;
        (from + 1..to).all(|k| (z[from] + d * (k - from) as f64 - z[k]).abs() <= TOL)
    };
    // verdoppeln, dann eingrenzen: lange ebene Strecken bleiben schnell
    let last = z.len() - 1;
    let (mut good, mut jump) = (from + 1, 1);
    while good < last {
        let next = (good + jump).min(last);
        if fits(next) {
            good = next;
            jump *= 2;
        } else if jump > 1 {
            jump = 1.max(jump / 4);
        } else {
            break;
        }
    }
    good
}

/// höchste Stelle der Fläche unter dem Kopf (Kreis mit Radius `half`)
fn around(sf: &Surface, p: [f64; 2], half: f64) -> f64 {
    let mut top = f64::MIN;
    for k in 0..16 {
        let (s, c) = (k as f64 * std::f64::consts::PI / 8.0).sin_cos();
        for u in [0.25, 0.5, 0.75, 1.0] {
            if let Some(z) = sf.at(p[0] + c * half * u, p[1] + s * half * u) {
                top = mx(top, z);
            }
        }
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str) -> Vec<String> {
        t.lines().map(|s| s.trim().to_string()).collect()
    }
    fn cyl(dia: f64) -> Step {
        Step { surface: Surface::Cyl { dia, along_x: true, c: 50.0 }, gap: 0.0, half: 0.0, head: vec![] }
    }
    /// alle Ziele des Programms: (G0?, x, y, z)
    fn path(g: &[String]) -> Vec<(bool, f64, f64, f64)> {
        let (mut x, mut y, mut z, mut fast) = (0.0, 0.0, 0.0, true);
        g.iter()
            .filter_map(|r| {
                let w = words(r);
                let mut any = false;
                for (c, v) in w {
                    match c {
                        'G' if v < 2.0 => fast = v == 0.0,
                        'X' => (x, any) = (v, true),
                        'Y' => (y, any) = (v, true),
                        'Z' => (z, any) = (v, true),
                        _ => {}
                    }
                }
                any.then_some((fast, x, y, z))
            })
            .collect()
    }

    #[test]
    fn heights_of_a_lying_cylinder_and_a_ball() {
        let c = Surface::Cyl { dia: 100.0, along_x: true, c: 50.0 };
        // Radius 50: 30 neben der Mitte fehlen 50 − √(2500 − 900) = 10
        assert_eq!((c.at(7.0, 50.0), c.at(-300.0, 80.0), c.at(0.0, 20.0)), (Some(0.0), Some(-10.0), Some(-10.0)));
        assert_eq!(c.at(0.0, 101.0), None);
        let d = Surface::Dome { dia: 100.0, cx: 0.0, cy: 0.0 };
        // 24/18 neben der Mitte sind 30
        assert!((d.at(24.0, 18.0).unwrap() + 10.0).abs() < 1e-9 && d.at(40.0, 40.0).is_none());
    }

    #[test]
    fn a_line_along_the_cylinder_stays_one_line_and_across_it_is_split() {
        let src = l("G21\nG90\nM4 S0\nG0 X10 Y80\nG1 X60 Y80 F1000 S500\nG1 X60 Y20\nS0\nM5");
        let r = follow(&src, &cyl(100.0)).unwrap();
        // erst über den höchsten Punkt (0 + 1), dann hin, dann auf die Fläche
        assert_eq!(&r.lines[..7], &l("G21\nG90\nM4 S0\nG0 Z1\nG0 X10 Y80\nG0 Z-10\nG1 X60 Y80 Z-10 F1000 S500")[..]);
        assert_eq!(&r.lines[r.lines.len() - 3..], &l("S0\nM5\nG0 Z1")[..]);
        assert!((r.min + 10.0).abs() < 1e-9 && r.max.abs() < 1e-3);
        // 30 neben der Mitte bei Radius 50: Winkel asin(0,6) = 36,87°
        assert!((r.steep - 36.87).abs() < 0.2, "{}", r.steep);
        // jeder Punkt liegt auf dem Kreis, dazwischen nirgends mehr als die Toleranz daneben
        let p = path(&r.lines);
        let s = Surface::Cyl { dia: 100.0, along_x: true, c: 50.0 };
        for w in p[..p.len() - 1].windows(2).skip(3) {
            for k in 0..=10 {
                let u = k as f64 / 10.0;
                let (y, z) = (w[0].2 + (w[1].2 - w[0].2) * u, w[0].3 + (w[1].3 - w[0].3) * u);
                assert!((z - s.at(60.0, y).unwrap()).abs() < TOL + 0.005, "{y} {z}");
            }
        }
        assert!(p.len() > 12 && p.len() < 60, "{}", p.len());
        assert_eq!(p[p.len() - 2..].iter().map(|p| (p.1, p.2, p.3)).collect::<Vec<_>>(), [(60.0, 20.0, -10.0), (60.0, 20.0, 1.0)]);
    }

    /// Fahrt ohne Laser über die Kuppe: Z geht mit, sonst liefe der Kopf durch das Teil
    #[test]
    fn travel_follows_the_surface_too() {
        let src = l("M4 S0\nG0 X0 Y25\nG1 X10 S300 F900\nG0 X10 Y75\nG1 X20 S300\nM5\nG0 X0 Y-40");
        let r = follow(&src, &cyl(100.0)).unwrap();
        let p = path(&r.lines);
        let top = p.iter().filter(|p| p.0 && p.1 == 10.0 && p.2 > 40.0 && p.2 < 60.0).map(|p| p.3).fold(f64::MIN, mx);
        assert!(top > -0.2, "over the crown: {top}");
        // 25 neben der Mitte: 50 − √1875 = 6,699
        assert!((r.min + 6.699).abs() < 1e-3 && p.iter().all(|p| p.3 >= r.min - 1e-3));
        // am Ende zuerst anheben, dann weg
        assert_eq!(r.lines[r.lines.len() - 3..], l("M5\nG0 Z1\nG0 X0 Y-40"));
        // neben dem Teil fährt der Kopf ohne Laser nicht tiefer als beim Lasern
        let r = follow(&l("M4 S0\nG0 X0 Y-40\nG0 Y25\nG1 X10 S300 F900"), &cyl(100.0)).unwrap();
        assert_eq!(r.lines[1..4], l("G0 Z1\nG0 X0 Y-40\nG0 Z-6.699"));
    }

    #[test]
    fn depth_of_each_pass_is_kept() {
        let r = follow(&l("M4 S0\nG0 X0 Y80\nG1 X10 S300 F900\nG0 Z-0.5\nG1 X0 S300\nM5"), &cyl(100.0)).unwrap();
        assert_eq!(r.lines, l("M4 S0\nG0 Z1\nG0 X0 Y80\nG0 Z-10\nG1 X10 Y80 Z-10 S300 F900\nG0 X10 Y80 Z-10.5\nG1 X0 Y80 Z-10.5 S300\nM5\nG0 Z1"));
        // so schreibt lasergcode.rs die Durchgänge: Z in G91, am Ende zurück
        let r = follow(&l("M4 S0\nG0 X0 Y80\nG1 X10 S300 F900\nG91\nG0 Z-0.5 S0\nG90\nG1 X0 S300\nG91\nG0 Z0.5 S0\nG90\nS0\nM5 (aus)\nG0 X0 Y0 (weg)\nM30"), &cyl(100.0)).unwrap();
        assert_eq!(r.lines, l("M4 S0\nG0 Z1\nG0 X0 Y80\nG0 Z-10\nG1 X10 Y80 Z-10 S300 F900\nG0 X10 Y80 Z-10.5 S0\nG90\nG1 X0 Y80 Z-10.5 S300\nG0 Z1\nG90\nS0\nM5 (aus)\nG0 X0 Y0\nM30"));
        // Versatz der Ebene vor der ersten Fahrt
        let r = follow(&l("M4 S0\nG91\nG0 Z2 S0\nG90\nG0 X0 Y80\nG1 X10 S300 F900\nM30"), &cyl(100.0)).unwrap();
        assert_eq!(r.lines, l("M4 S0\nG90\nG0 Z1\nG0 X0 Y80\nG0 Z-8\nG1 X10 Y80 Z-8 S300 F900\nG0 Z1\nM30"));
    }

    #[test]
    fn measured_points_and_their_edge() {
        // schiefe Ebene: 0 vorne links, 1 mm höher rechts, 2 mm höher hinten
        let map = HeightMap { x0: 10.0, y0: 20.0, dx: 100.0, dy: 50.0, nx: 2.0, ny: 2.0, z: vec![0.0, 1.0, 2.0, 3.0], smooth: false };
        let st = Step { surface: Surface::Points { map }, gap: 0.0, half: 0.0, head: vec!["(Kopf)".into()] };
        let r = follow(&l("G0 X10 Y20\nM4\nG1 X110 Y70 S100 F800"), &st).unwrap();
        // schräg hinüber wäre das eine Fläche mit z = x/100 + y/25: gerade, also eine Zeile
        assert_eq!(r.lines, l("(Kopf)\nG0 Z4\nG0 X10 Y20\nG0 Z0\nM4\nG1 X110 Y70 Z3 S100 F800\nG0 Z4"));
        let e = follow(&l("G0 X10 Y20\nM4\nG1 X130 S100 F800"), &st).unwrap_err();
        assert_eq!((e.error, e.line), ("curve.errOff", 2));
        // Überlauf ohne Laser über den Rand: dort gilt die Höhe am Rand, kein Sprung
        let r = follow(&l("G0 X5 Y20\nM4 S0\nG1 X10 F800\nG1 X110 S100\nG1 X115 S0"), &st).unwrap();
        assert_eq!(r.lines[1..], l("G0 Z4\nG0 X5 Y20\nG0 Z0\nM4 S0\nG1 X10 Y20 Z0 F800\nG1 X110 Y20 Z1 S100\nG0 Z4\nG1 X115 Y20 S0"));
    }

    #[test]
    fn a_wide_head_that_would_touch_gives_no_program() {
        let src = l("M4 S0\nG0 X0 Y80\nG1 X10 S300 F900");
        // Kopf 10 breit (halb 5), 3 mm über dem Teil. An der Kante innen: 25 neben der Mitte, −6,699; dort bei −10 + 3 = −7
        let st = |gap: f64| Step { gap, half: 5.0, ..cyl(100.0) };
        let e = follow(&src, &st(3.0)).unwrap_err();
        assert_eq!((e.error, e.line), ("curve.errHead", 2));
        assert!((e.value - 0.301).abs() < 1e-3, "{}", e.value);
        assert!(follow(&src, &st(3.4)).is_ok());
    }

    #[test]
    fn what_cannot_be_followed_is_refused() {
        for (g, e) in [("G20\nG0 X0 Y50", "curve.errInch"), ("G91\nG0 X1", "curve.errCode"), ("G0 X0 Y50\nG91\nG1 X1 S5", "curve.errCode"), ("G0 X0 Y50\nM4\nG2 X10 Y50 I5 J0 S5", "curve.errCode"), ("G0 X5", "curve.errFirst"), ("G0 X0 Y50 A5", "curve.errCode")] {
            assert_eq!(follow(&l(g), &cyl(100.0)).unwrap_err().error, e, "{g}");
        }
        // neben dem Teil
        assert_eq!(follow(&l("G0 X0 Y50\nM4\nG1 Y120 S9"), &cyl(100.0)).unwrap_err().error, "curve.errOff");
        // nichts gelasert: unverändert
        assert_eq!(follow(&l("G0 X0 Y50\nG1 X9 F5"), &cyl(100.0)).unwrap().lines, l("G0 X0 Y50\nG1 X9 F5"));
    }

    #[test]
    fn a_program_that_rides_in_z_is_recognised() {
        assert!(rides(&follow(&l("M4 S0\nG0 X0 Y80\nG1 Y20 S300 F900"), &cyl(100.0)).unwrap().lines));
        for g in ["G0 X0 Y0 Z0\nG1 X5 S3\nG0 X0 Y0 Z0", "G0 X1 Y1\nG91\nG0 Z-1 S0\nG90\nG1 X4 (Y3 Z5)\nG0 Z4", "G1 X0 Z2 ; X Z3"] {
            assert!(!rides(&l(g)), "{g}");
        }
    }

    #[test]
    fn long_lines_stay_fast() {
        let mut src = l("M4 S0\nG0 X0 Y50");
        for i in 0..2000 {
            src.push(format!("G1 X{} Y{} S{} F3000", if i % 2 == 0 { 400 } else { 0 }, 50.0 + i as f64 * 0.01, 100 + i % 5));
        }
        let t = std::time::Instant::now();
        let r = follow(&src, &cyl(100.0)).unwrap();
        assert_eq!(r.lines.len(), src.len() + 3);
        assert!(t.elapsed().as_secs_f64() < 5.0);
    }
}
