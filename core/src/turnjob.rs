//! SCHIEF LIEGENDES TEIL AUSGLEICHEN – Rechnung ohne Fenster: Winkel aus zwei Punkten an einer geraden Kante, Ecke und Winkel
//! aus drei angetasteten Punkten (xyprobe.rs), und das Mitdrehen des fertigen G-Codes beim Start (run.rs). Gedreht wird
//! um den Nullpunkt; Z, Vorschub, Drehzahl und Laserleistung bleiben, wie sie sind.
//!
//! SICHERHEIT: Was sich nicht sicher drehen lässt, wird abgelehnt (Err mit Zeile) – nie halb gedreht gesendet. Alle Winkel in
//! Grad, positiv = gegen den Uhrzeigersinn (von oben gesehen, X nach rechts, Y nach hinten).

use crate::heightmap::{number_after, parens_to_space, strip_semicolon};
use crate::jsmath::to_fixed;

/// darüber war fast sicher die falsche Stelle angefahren
pub const MAX_DEG: f64 = 20.0;
/// zwei Punkte näher beieinander geben keinen brauchbaren Winkel
pub const MIN_DIST: f64 = 20.0;
/// darunter liegt das Teil gerade (0,1 mm auf 300 mm)
pub const STRAIGHT: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bad {
    /// Abstand der Punkte (mm) zu klein
    Close(f64),
    /// Winkel zu groß
    Far(f64),
}

/// Winkel aus zwei Punkten an derselben geraden Kante; die Kante darf entlang X oder Y liegen, die Reihenfolge ist egal
pub fn from_points(a: (f64, f64), b: (f64, f64)) -> Result<f64, Bad> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let d = dx.hypot(dy);
    if !(d >= MIN_DIST) {
        return Err(Bad::Close(d));
    }
    let w = dy.atan2(dx).to_degrees();
    let w = w - (w / 90.0).round() * 90.0;
    if w.abs() > MAX_DEG {
        return Err(Bad::Far(w));
    }
    Ok(w)
}

/// Punkt um (cx, cy) drehen
pub fn turned(p: (f64, f64), deg: f64, about: [f64; 2]) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    let (x, y) = (p.0 - about[0], p.1 - about[1]);
    (about[0] + x * c - y * s, about[1] + x * s + y * c)
}

/// Winkel und Ecke aus drei Berührungen einer Kugel mit Radius `r` (Lage der Mitte beim Kontakt): `a` und `b` an der Kante
/// entlang X (b weiter von der Ecke weg), `c` an der Kante entlang Y. `cx`/`cy` = welche Ecke (−1 links/vorne, 1 rechts/hinten)
pub fn corner(cx: f64, cy: f64, r: f64, a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> (f64, f64, f64) {
    // von der Ecke ins Teil hinein
    let (ix, iy) = (-cx, -cy);
    let w = ((b.1 - a.1) * ix).atan2((b.0 - a.0) * ix);
    let (s, k) = w.sin_cos();
    // Richtung, in die getastet wurde: quer zu jeder Kante
    let (ny, nx) = ((-s * iy, k * iy), (k * ix, s * ix));
    let dy = a.0 * ny.0 + a.1 * ny.1 + r;
    let dx = c.0 * nx.0 + c.1 * nx.1 + r;
    (w.to_degrees(), dy * ny.0 + dx * nx.0, dy * ny.1 + dx * nx.1)
}

/// Zahl ohne überflüssige Nullen; −0 = 0
fn num(v: f64, d: usize) -> String {
    let t = to_fixed(v, d);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" || t.is_empty() {
        "0".into()
    } else {
        t.to_string()
    }
}

/// Wörter mit ihrem Text; ein Achsbuchstabe ohne Zahl (Variable, Formel) = None
fn words(code: &str) -> Option<Vec<(char, f64, String)>> {
    let c: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_uppercase() {
            if let Some((v, e)) = number_after(&c, i + 1) {
                out.push((c[i], v, c[i..e].iter().filter(|x| !x.is_whitespace()).collect()));
                i = e;
                continue;
            }
            if matches!(c[i], 'X' | 'Y' | 'I' | 'J') {
                return None;
            }
        }
        i += 1;
    }
    Some(out)
}

/// Programm um `deg` um den Punkt `about` (mm) drehen: gleich viele Zeilen, jede an ihrer Stelle. Kommentare in gedrehten Zeilen
/// fallen weg. Err = (Text-Schlüssel, Zeile 0-basiert)
pub fn turn(src: &[String], deg: f64, about: [f64; 2]) -> Result<Vec<String>, (&'static str, usize)> {
    let (s, c) = deg.to_radians().sin_cos();
    let mut out: Vec<String> = Vec::with_capacity(src.len());
    let (mut abs, mut inch, mut flat, mut arc) = (true, false, true, false);
    let (mut x, mut y): (Option<f64>, Option<f64>) = (None, None);
    for (li, raw) in src.iter().enumerate() {
        let code = strip_semicolon(&parens_to_space(raw)).to_uppercase();
        let t = code.trim();
        if t.starts_with("$J") {
            return Err(("turn.errJog", li));
        }
        // Einstellungen, [ESP…] und die Text-Befehle von Marlin (Anzeige, Dateiname) sind keine Fahrten
        let text = ["M117", "M118", "M23", "M28", "M30", "M32"].iter().any(|m| t.strip_prefix(m).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit())));
        if t.is_empty() || t.starts_with(['$', '[', '%']) || text {
            if t.starts_with("$H") {
                (x, y) = (None, None);
            }
            out.push(raw.clone());
            continue;
        }
        // Schleifen und Unterprogramme: die Reihenfolge der Zeilen ist nicht die Reihenfolge der Fahrten
        if t.starts_with('O') && ["CALL", "WHILE", "REPEAT", "SUB", "IF", "DO"].iter().any(|w| t.contains(w)) {
            return Err(("turn.errFlow", li));
        }
        let Some(ws) = words(&code) else { return Err(("turn.errWord", li)) };
        let g = |v: f64| ws.iter().any(|w| w.0 == 'G' && w.1 == v);
        let get = |l: char| ws.iter().find(|w| w.0 == l).map(|w| w.1);
        if ws.iter().any(|w| w.0 == 'M' && (w.1 == 98.0 || w.1 == 99.0)) {
            return Err(("turn.errFlow", li));
        }
        if ws.iter().any(|w| matches!(w.0, 'A' | 'B' | 'C')) {
            return Err(("turn.errRotary", li));
        }
        for w in ws.iter().filter(|w| w.0 == 'G') {
            match w.1 {
                90.0 => abs = true,
                91.0 => abs = false,
                20.0 => inch = true,
                21.0 => inch = false,
                17.0 => flat = true,
                18.0 | 19.0 => flat = false,
                0.0 | 1.0 | 80.0 => arc = false,
                2.0 | 3.0 => arc = true,
                // Kreismitte absolut, gedrehte Achsen, Vergrößerung, Splines
                90.1 | 68.0 | 51.0 | 5.0 | 5.1 | 5.2 => return Err(("turn.errCode", li)),
                // anderes Koordinatensystem: wo die Maschine darin steht, ist hier nicht bekannt
                54.0 | 55.0 | 56.0 | 57.0 | 58.0 | 59.0 | 59.1 | 59.2 | 59.3 => (x, y) = (None, None),
                _ => {}
            }
        }
        let (gx, gy) = (get('X'), get('Y'));
        // Maschinenkoordinaten und Referenzfahrt: bleiben, danach ist die Lage unbekannt
        if g(53.0) || g(28.0) || g(30.0) {
            if g(28.0) || g(30.0) || gx.is_some() || gy.is_some() {
                (x, y) = (None, None);
            }
            out.push(raw.clone());
            continue;
        }
        let shifts = ws.iter().any(|w| w.0 == 'G' && (w.1 == 10.0 || (92.0..93.0).contains(&w.1)));
        let probes = ws.iter().any(|w| w.0 == 'G' && (38.0..39.0).contains(&w.1));
        if gx.is_some() || gy.is_some() {
            if shifts {
                return Err(("turn.errOffset", li));
            }
            if probes {
                return Err(("turn.errProbe", li));
            }
        } else if shifts && ws.iter().any(|w| w.0 == 'G' && w.1 > 92.0) {
            (x, y) = (None, None);
        }
        let round = arc && (get('I').is_some() || get('J').is_some());
        if gx.is_none() && gy.is_none() && !round {
            out.push(raw.clone());
            continue;
        }
        if arc && !flat {
            return Err(("turn.errPlane", li));
        }
        let place = if gx.is_none() && gy.is_none() {
            None
        } else if abs {
            let (Some(px), Some(py)) = (gx.or(x), gy.or(y)) else { return Err(("turn.errStart", li)) };
            (x, y) = (Some(px), Some(py));
            let k = if inch { 25.4 } else { 1.0 };
            Some(turned((px, py), deg, [about[0] / k, about[1] / k]))
        } else {
            let (dx, dy) = (gx.unwrap_or(0.0), gy.unwrap_or(0.0));
            (x, y) = (x.map(|v| v + dx), y.map(|v| v + dy));
            Some((dx * c - dy * s, dx * s + dy * c))
        };
        let mid = round.then(|| {
            let (i, j) = (get('I').unwrap_or(0.0), get('J').unwrap_or(0.0));
            (i * c - j * s, i * s + j * c)
        });
        let d = if inch { 5 } else { 3 };
        let (mut place, mut mid) = (place, mid);
        let mut parts: Vec<String> = Vec::with_capacity(ws.len() + 2);
        for (l, _, t) in &ws {
            match l {
                'X' | 'Y' => {
                    if let Some(p) = place.take() {
                        parts.push(format!("X{} Y{}", num(p.0, d), num(p.1, d)));
                    }
                }
                'I' | 'J' if round => {
                    if let Some(m) = mid.take() {
                        // eine Stelle mehr: so bleibt der Radius am Anfang und am Ende gleich
                        parts.push(format!("I{} J{}", num(m.0, d + 1), num(m.1, d + 1)));
                    }
                }
                _ => parts.push(t.clone()),
            }
        }
        out.push(parts.join(" "));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }
    fn go(s: &str, deg: f64) -> Vec<String> {
        turn(&v(s), deg, [0.0, 0.0]).unwrap()
    }
    #[track_caller]
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }

    #[test]
    fn angle_from_two_points_on_an_edge() {
        // 200 mm nach rechts und dabei 10 mm nach hinten: 2,8624°
        near(from_points((5.0, 7.0), (205.0, 17.0)).unwrap(), 2.862405226);
        near(from_points((205.0, 17.0), (5.0, 7.0)).unwrap(), 2.862405226);
        // dieselbe Lage an der linken Kante gemessen: 200 nach hinten, 10 nach links
        near(from_points((0.0, 0.0), (-10.0, 200.0)).unwrap(), 2.862405226);
        near(from_points((0.0, 0.0), (10.0, 200.0)).unwrap(), -2.862405226);
        near(from_points((0.0, 0.0), (100.0, 0.0)).unwrap(), 0.0);
        assert_eq!(from_points((0.0, 0.0), (10.0, 0.0)), Err(Bad::Close(10.0)));
        assert!(matches!(from_points((0.0, 0.0), (100.0, 60.0)), Err(Bad::Far(w)) if (w - 30.963756).abs() < 1e-5));
        assert!(from_points((f64::NAN, 0.0), (100.0, 0.0)).is_err());
    }

    /// Ein gedrehtes Rechteck, Ecke bei (50, 40): die Kugel berührt es genau dort, wo der Abstand zur Kante = Radius ist
    #[test]
    fn corner_from_three_touches() {
        for deg in [0.0, 3.0, -7.5, 15.0] {
            for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (s, k) = f64::to_radians(deg).sin_cos();
                let (ix, iy, r) = (-cx, -cy, 1.5);
                // Punkt `t` mm von der Ecke an der Kante, Mitte der Kugel r davor
                let on_x = |t: f64| (50.0 + t * ix * k + r * s * iy, 40.0 + t * ix * s - r * k * iy);
                let on_y = |t: f64| (50.0 - t * iy * s - r * k * ix, 40.0 + t * iy * k - r * s * ix);
                let (w, x, y) = corner(cx, cy, r, on_x(12.0), on_x(80.0), on_y(9.0));
                near(w, deg);
                near(x, 50.0);
                near(y, 40.0);
            }
        }
    }

    #[test]
    fn lines_turned_by_hand() {
        // 90°: (x, y) → (−y, x)
        let g = "G21 G90\nG0 Z5\nG0 X10 Y0\nM3 S1000\nG1 Z-2 F300 (tief)\nG1 X20 F800\nY5\nG2 X30 Y15 I10 J0\nG3 X20 Y5 R10 F400\nG0 Z5\nG91\nG0 X5\nG90\nM5\nG53 G0 Z-1\nM30";
        let want = "G21 G90\nG0 Z5\nG0 X0 Y10\nM3 S1000\nG1 Z-2 F300 (tief)\nG1 X0 Y20 F800\nX-5 Y20\nG2 X-15 Y30 I0 J10\nG3 X-5 Y20 R10 F400\nG0 Z5\nG91\nG0 X0 Y5\nG90\nM5\nG53 G0 Z-1\nM30";
        assert_eq!(go(g, 90.0), v(want));
        // 0° ändert nur die Schreibweise
        assert_eq!(go("G0X10Y20Z3\nG1 X11", 0.0), v("G0 X10 Y20 Z3\nG1 X11 Y20"));
        // 30°: cos 0,866, sin 0,5
        assert_eq!(go("G0 X100 Y0\nG1 X100 Y100 S500", 30.0), v("G0 X86.603 Y50\nG1 X36.603 Y136.603 S500"));
        // nach G91 zählt die gefahrene Lage: 10 + 5 = 15
        assert_eq!(go("G0 X10 Y0\nG91 G0 X5\nG90 G1 Y2", 90.0), v("G0 X0 Y10\nG91 G0 X0 Y5\nG90 G1 X-2 Y15"));
        // voller Kreis ohne X/Y
        assert_eq!(go("G0 X10 Y0\nG2 I-10", 90.0), v("G0 X0 Y10\nG2 I0 J-10"));
        // Zoll: der feste Punkt ist in mm angegeben
        assert_eq!(turn(&v("G20\nG0 X2 Y0"), 90.0, [25.4, 0.0]).unwrap(), v("G20\nG0 X1 Y1"));
        // um den Laser-Punkt neben der Spindel: (−40, −2,5) bleibt, wo er ist
        assert_eq!(turn(&v("G0 X-40 Y-2.5\nG1 X-30 Y-2.5"), 90.0, [-40.0, -2.5]).unwrap(), v("G0 X-40 Y-2.5\nG1 X-40 Y7.5"));
    }

    #[test]
    fn lines_that_are_no_moves_stay() {
        let g = "%\n(X5 Y6)\n; X7\n$32=1\n[ESP800]\nM117 X-Achse Y\nG4 P2\nG10 L20 P1 Z0\nG38.2 Z-10 F50\nT1 M6\nM0 (MSG, X)\nS500\nG92 Z0\nG0 X1 Y1";
        let r = go(g, 45.0);
        assert_eq!(r[..13], v(g)[..13]);
        assert_eq!(r[13], "G0 X0 Y1.414");
    }

    #[test]
    fn what_cannot_be_turned_is_refused() {
        for (g, key, line) in [
            ("G0 X10", "turn.errStart", 0),
            ("G0 X0 Y0\nG53 G0 X0\nG0 X5", "turn.errStart", 2),
            ("G0 X0 Y0\nG28\nG0 Y5", "turn.errStart", 2),
            ("G0 X0 Y0\nG55\nG0 X5", "turn.errStart", 2),
            ("G0 X0 Y0 A90", "turn.errRotary", 0),
            ("G92 X0 Y0", "turn.errOffset", 0),
            ("G10 L20 P1 X0", "turn.errOffset", 0),
            ("G38.2 X10 F50", "turn.errProbe", 0),
            ("G0 X0 Y0\nG18\nG2 X5 Z5 I2.5 K2.5", "turn.errPlane", 2),
            ("G0 X#1 Y0", "turn.errWord", 0),
            ("G0 X[1+2] Y0", "turn.errWord", 0),
            ("O100 WHILE [#1 LT 5]", "turn.errFlow", 0),
            ("G0 X0 Y0\nM98 P100", "turn.errFlow", 1),
            ("$J=G91 X5 F100", "turn.errJog", 0),
            ("G68 X0 Y0 R30", "turn.errCode", 0),
        ] {
            assert_eq!(turn(&v(g), 5.0, [0.0; 2]), Err((key, line)), "{g}");
        }
        // nur eine Programm-Nummer
        assert!(turn(&v("O1234\nG0 X0 Y0"), 5.0, [0.0; 2]).is_ok());
    }

    /// Bögen: Anfang und Ende gleich weit von der Mitte (GRBL lehnt sonst ab), Länge und Fläche bleiben
    #[test]
    fn arcs_keep_their_radius() {
        let g = "G21 G90\nG0 X12.345 Y6.789\nG2 X22.345 Y16.789 I10 J0\nG3 X12.345 Y6.789 I0 J-10";
        for deg in [0.7, -3.33, 11.11] {
            let r = go(g, deg);
            let n = |l: &str, c: char| crate::heightmap::words(l).into_iter().find(|w| w.0 == c).unwrap().1;
            let mut at = (n(&r[1], 'X'), n(&r[1], 'Y'));
            for l in &r[2..] {
                let mid = (at.0 + n(l, 'I'), at.1 + n(l, 'J'));
                let end = (n(l, 'X'), n(l, 'Y'));
                let (a, b) = ((at.0 - mid.0).hypot(at.1 - mid.1), (end.0 - mid.0).hypot(end.1 - mid.1));
                assert!((a - b).abs() < 0.002 && (a - 10.0).abs() < 0.002, "{deg}: {a} {b}");
                at = end;
            }
        }
    }
}
