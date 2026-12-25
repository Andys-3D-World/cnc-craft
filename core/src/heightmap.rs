//! HÖHENKARTE – Zwilling von `heightAt` und `compensate` in `src/heightMap.ts`: jede Z-Angabe um die gemessene Höhe an
//! dieser Stelle verschieben, lange Strecken in kurze Stücke teilen, Bögen in kurze Geraden; was nicht sicher umzurechnen
//! ist (G20, G92/G10, Antasten, Bohrzyklen, Drehachse, G91, andere Ebenen, kaputte Bögen), wird mit demselben Grund
//! abgelehnt. Die regulären Ausdrücke sind von Hand nachgebaut.
//!
//! SICHERHEIT: nur Vergleich, und nie beim Jobstart. Das Fenster vergleicht, wenn kein Job läuft (Höhenkarte geändert oder
//! eingeschaltet, kleine Programme), gesendet wird immer, was das Fenster umgerechnet hat. Rust schickt nichts an die
//! Maschine. Fälle: `tests/fixtures/heightmap-cases.json.gz`.
//!
//! Dazu, neuer als die TypeScript-Fassung:
//!  - `smooth`: eine Kurve durch die Messpunkte statt gerader Stücke (`smooth_at`). Karten ohne diese Angabe rechnen wie immer
//!  - `doubts`: Messpunkte, die nicht zu ihren Nachbarn passen (Span, schlechter Kontakt)

use crate::gcodelint::js_space;
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_num, to_fixed};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

#[derive(Deserialize, Clone, Debug)]
pub struct HeightMap {
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
    pub nx: f64,
    pub ny: f64,
    pub z: Vec<f64>,
    /// runde Fläche durch die Messpunkte; fehlt = gerade Stücke wie bisher
    #[serde(default)]
    pub smooth: bool,
}

/// heightAt: bilinear zwischen den 4 Nachbarpunkten; außerhalb der Karte der nächste Rand
pub fn height_at(m: &HeightMap, x: f64, y: f64) -> f64 {
    if m.smooth {
        return smooth_at(m, x, y);
    }
    let fx = mn(m.nx - 1.0, mx(0.0, (x - m.x0) / m.dx));
    let fy = mn(m.ny - 1.0, mx(0.0, (y - m.y0) / m.dy));
    let i = mn(m.nx - 2.0, fx.floor());
    let j = mn(m.ny - 2.0, fy.floor());
    let (u, v) = (fx - i, fy - j);
    // m.z[NaN] oder hinter dem Ende ist in JavaScript undefined → NaN
    let z = |a: f64, b: f64| {
        let k = b * m.nx + a;
        if k >= 0.0 && k.fract() == 0.0 {
            m.z.get(k as usize).copied().unwrap_or(f64::NAN)
        } else {
            f64::NAN
        }
    };
    (z(i, j) * (1.0 - u) + z(i + 1.0, j) * u) * (1.0 - v) + (z(i, j + 1.0) * (1.0 - u) + z(i + 1.0, j + 1.0) * u) * v
}

/// Kurve durch die Werte z(0) … z(n − 1), Stelle u (0 … 1) zwischen i und i + 1. Sie geht genau durch jeden Wert, hat keinen
/// Knick und trifft Geraden und Parabeln genau (am Rand Steigung der Parabel durch die drei Randwerte). Zwischen zwei
/// Werten schwingt sie höchstens um ein Achtel des Unterschieds zu den Nachbarn über
fn curve(n: usize, i: usize, u: f64, z: impl Fn(usize) -> f64) -> f64 {
    let (a, b) = (z(i), z(i + 1));
    let before = (i > 0).then(|| z(i - 1));
    let after = (i + 2 < n).then(|| z(i + 2));
    let m0 = match (before, after) {
        (Some(p), _) => (b - p) / 2.0,
        (None, Some(q)) => 2.0 * (b - a) - (q - a) / 2.0,
        (None, None) => b - a,
    };
    let m1 = match (after, before) {
        (Some(q), _) => (q - a) / 2.0,
        (None, Some(p)) => 2.0 * (b - a) - (b - p) / 2.0,
        (None, None) => b - a,
    };
    let (u2, u3) = (u * u, u * u * u);
    a + (b - a) * (3.0 * u2 - 2.0 * u3) + m0 * (u3 - 2.0 * u2 + u) + m1 * (u3 - u2)
}

/// Höhe auf der runden Fläche: erst je Zeile die Kurve in X, dann durch diese Werte die Kurve in Y; außerhalb der nächste Rand
fn smooth_at(m: &HeightMap, x: f64, y: f64) -> f64 {
    let (nx, ny) = (m.nx as usize, m.ny as usize);
    if nx < 2 || ny < 2 || m.z.len() < nx * ny {
        return f64::NAN;
    }
    let fx = ((x - m.x0) / m.dx).clamp(0.0, (nx - 1) as f64);
    let fy = ((y - m.y0) / m.dy).clamp(0.0, (ny - 1) as f64);
    let (i, j) = ((fx as usize).min(nx - 2), (fy as usize).min(ny - 2));
    let (u, v) = (fx - i as f64, fy - j as f64);
    curve(ny, j, v, |b| curve(nx, i, u, |a| m.z[b * nx + a]))
}

/// Ein Messpunkt, der nicht zu seinen Nachbarn passt
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doubt {
    /// Stelle in `z` (Zeile · nx + Spalte)
    pub at: usize,
    /// Höhe, die die Nachbarn erwarten lassen
    pub expected: f64,
    /// gemessen − erwartet
    pub off: f64,
}

/// Kleinere Abweichungen (mm) sind nie auffällig: so genau misst ein Taster über Statusberichte nicht
pub const DOUBT_MIN: f64 = 0.05;

/// Wie weit liegt Punkt (i, j) in jeder Richtung (waagrecht, senkrecht, zwei Diagonalen) neben der Geraden durch seine
/// Nachbarn? Je Richtung (erwartete Höhe, Abweichung). Am Rand wird über die zwei Punkte innen verlängert; so eine Schätzung
/// ist halb so sicher und zählt halb. An den Ecken geht nur das, und dort biegt sich Material wirklich oft hoch: noch einmal halb
fn around(nx: usize, ny: usize, z: &[f64], i: usize, j: usize) -> Vec<(f64, f64)> {
    let at = |a: i64, b: i64| (a >= 0 && b >= 0 && a < nx as i64 && b < ny as i64).then(|| z[b as usize * nx + a as usize]);
    let (i, j) = (i as i64, j as i64);
    let me = z[j as usize * nx + i as usize];
    let mut out = Vec::with_capacity(4);
    let corner = (i == 0 || i == nx as i64 - 1) && (j == 0 || j == ny as i64 - 1);
    let part = if corner { 4.0 } else { 2.0 };
    for (a, b) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
        let (p, q) = (at(i + a, j + b), at(i - a, j - b));
        if let (Some(p), Some(q)) = (p, q) {
            let e = (p + q) / 2.0;
            out.push((e, me - e));
            continue;
        }
        let two = |s: i64| Some((at(i + s * a, j + s * b)?, at(i + 2 * s * a, j + 2 * s * b)?));
        if let Some((p, q)) = two(1).or_else(|| two(-1)) {
            let e = 2.0 * p - q;
            out.push((e, (me - e) / part));
        }
    }
    out
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Messpunkte, die in KEINER Richtung zu ihren Nachbarn passen und überall nach derselben Seite abweichen. Eine Kante, eine
/// Stufe oder ein Knick fällt deshalb nicht auf (längs passt es ja). Eine gewölbte oder verdrehte Platte auch nicht: ihre
/// übliche Krümmung (Mittelwert in der Mitte der sortierten Werte, ein falscher Punkt ändert ihn nicht) wird vorher
/// abgezogen, und die Grenze wächst mit der Unruhe, die dann noch bleibt. Der schlimmste Punkt zuerst; er wird für die
/// weitere Suche durch seine erwartete Höhe ersetzt, damit er nicht die Nachbarn verdächtig macht. Unter 3 × 3 Punkten lässt
/// sich nichts sagen; mehr als ein Fünftel der Punkte wird nie gemeldet
pub fn doubts(nx: usize, ny: usize, z: &[f64]) -> Vec<Doubt> {
    if nx < 3 || ny < 3 || z.len() != nx * ny || z.iter().any(|v| !v.is_finite()) {
        return vec![];
    }
    // übliche Krümmung je Richtung und Verdrehung
    let (mut bx, mut by, mut bxy) = (vec![], vec![], vec![]);
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if i > 0 && i + 1 < nx {
                bx.push((z[k - 1] + z[k + 1]) / 2.0 - z[k]);
            }
            if j > 0 && j + 1 < ny {
                by.push((z[k - nx] + z[k + nx]) / 2.0 - z[k]);
            }
            if i > 0 && j > 0 {
                bxy.push(z[k] - z[k - 1] - z[k - nx] + z[k - nx - 1]);
            }
        }
    }
    let (cx, cy, cxy) = (median(&mut bx), median(&mut by), median(&mut bxy));
    let bent: Vec<f64> = (0..nx * ny).map(|k| ((k % nx) as f64, (k / nx) as f64)).map(|(i, j)| cx * i * i + cy * j * j + cxy * i * j).collect();
    let mut usual: Vec<f64> = bx.iter().map(|v| (v - cx).abs()).chain(by.iter().map(|v| (v - cy).abs())).collect();
    let limit = DOUBT_MIN.max(4.0 * median(&mut usual));
    let mut work: Vec<f64> = z.iter().zip(&bent).map(|(a, b)| a - b).collect();
    let mut out: Vec<Doubt> = Vec::new();
    while out.len() < (nx * ny / 5).max(2) {
        let mut worst: Option<(f64, Doubt)> = None;
        for at in 0..nx * ny {
            if out.iter().any(|d| d.at == at) {
                continue;
            }
            let dirs = around(nx, ny, &work, at % nx, at / nx);
            let same = dirs.iter().all(|d| d.1 > 0.0) || dirs.iter().all(|d| d.1 < 0.0);
            if dirs.len() < 2 || !same {
                continue;
            }
            let score = dirs.iter().map(|d| d.1.abs()).fold(f64::INFINITY, f64::min);
            if score > limit && worst.as_ref().is_none_or(|w| score > w.0) {
                let expected = median(&mut dirs.iter().map(|d| d.0).collect::<Vec<_>>());
                worst = Some((score, Doubt { at, expected: expected + bent[at], off: work[at] - expected }));
            }
        }
        let Some((_, d)) = worst else { break };
        work[d.at] = d.expected - bent[d.at];
        out.push(d);
    }
    out
}

fn inside(m: &HeightMap, x: f64, y: f64) -> bool {
    let tol = 0.5;
    x >= m.x0 - tol && y >= m.y0 - tol && x <= m.x0 + (m.nx - 1.0) * m.dx + tol && y <= m.y0 + (m.ny - 1.0) * m.dy + tol
}

fn terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// `.replace(/\([^)]*\)/g, " ")`
pub(crate) fn parens_to_space(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(a) = rest.find('(') {
        match rest[a + 1..].find(')') {
            Some(b) => {
                out.push_str(&rest[..a]);
                out.push(' ');
                rest = &rest[a + 1 + b + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}
/// `.replace(/;.*$/, "")`
pub(crate) fn strip_semicolon(t: &str) -> String {
    let mut from = 0;
    while let Some(p) = t[from..].find(';') {
        let at = from + p;
        if !t[at..].chars().any(terminator) {
            return t[..at].to_string();
        }
        from = at + 1;
    }
    t.to_string()
}
/// `\s*([-+]?(?:\d+\.?\d*|\.\d+))` ab Stelle j: (Zahl, Ende) oder None
pub(crate) fn number_after(c: &[char], mut j: usize) -> Option<(f64, usize)> {
    while j < c.len() && js_space(c[j]) {
        j += 1;
    }
    let st = j;
    if j < c.len() && matches!(c[j], '+' | '-') {
        j += 1;
    }
    let digits = |k: usize| c[k..].iter().take_while(|ch| ch.is_ascii_digit()).count();
    let d1 = digits(j);
    let e = if d1 > 0 {
        let mut e = j + d1;
        if e < c.len() && c[e] == '.' {
            e += 1;
            e += digits(e);
        }
        e
    } else if j < c.len() && c[j] == '.' && digits(j + 1) > 0 {
        j + 1 + digits(j + 1)
    } else {
        return None;
    };
    let txt: String = c[st..e].iter().collect();
    // parseFloat: "12." = 12
    Some((txt.trim_end_matches('.').parse::<f64>().unwrap_or(f64::NAN), e))
}

/// Wörter `/([A-Z])\s*([-+]?(?:\d+\.?\d*|\.\d+))/g`
pub(crate) fn words(code: &str) -> Vec<(char, f64)> {
    let c: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_uppercase() {
            if let Some((v, e)) = number_after(&c, i + 1) {
                out.push((c[i], v));
                i = e;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// eine Zahl wie JavaScript `${v}`
fn num_text(v: f64) -> String {
    js_num(v)
}
/// toFixed: ab 1e21 schreibt JavaScript die Zahl wie `${v}`
pub(crate) fn fixed(v: f64, d: usize) -> String {
    if v.abs() >= 1e21 {
        js_num(v)
    } else {
        to_fixed(v, d)
    }
}
fn f3(v: f64) -> String {
    if v.abs() < 5e-4 {
        "0".into()
    } else {
        fixed(v, 3)
    }
}

pub struct Compensated {
    pub lines: Vec<String>,
    pub origin: Vec<usize>,
    pub outside: usize,
}

/// Grenzen beim Zerlegen (wie HM_MAX_PIECES/HM_MAX_LINES in heightMap.ts): mehr Stücke für eine Bewegung bzw. Zeilen
/// insgesamt ist kein sinnvoller Job (z. B. eine riesige Koordinate) – ohne Grenze liefe die Schleife endlos
pub const MAX_PIECES: f64 = 200_000.0;
pub const MAX_LINES: usize = 5_000_000;

/// compensate: Err((Übersetzungs-Schlüssel, Zeile 0-basiert)), wenn nicht sicher umzurechnen
pub fn compensate(src: &[String], m: &HeightMap) -> Result<Compensated, (&'static str, usize)> {
    let seg = mn(5.0, mx(0.5, mn(m.dx, m.dy) / 3.0));
    let mut out: Vec<String> = Vec::new();
    let mut origin: Vec<usize> = Vec::new();
    let mut outside = 0;
    let (mut abs, mut plane, mut motion) = (true, 17.0, -1.0);
    let (mut x, mut y, mut z): (Option<f64>, Option<f64>, Option<f64>) = (None, None, None);
    for (li, raw) in src.iter().enumerate() {
        let code = strip_semicolon(&parens_to_space(raw)).to_uppercase();
        let ws = words(&code);
        let gs: Vec<f64> = ws.iter().filter(|w| w.0 == 'G').map(|w| w.1).collect();
        let get = |l: char| ws.iter().find(|w| w.0 == l).map(|w| w.1);
        let dollar = raw.trim_start_matches(js_space).starts_with('$');
        if dollar || ws.is_empty() {
            out.push(raw.clone());
            origin.push(li);
            continue;
        }
        if gs.contains(&20.0) {
            return Err(("hm.errInch", li));
        }
        if gs.iter().any(|&g| g == 92.0 || g == 10.0) {
            return Err(("hm.errOffset", li));
        }
        if gs.iter().any(|&g| (38.0..39.0).contains(&g)) {
            return Err(("hm.errProbe", li));
        }
        if gs.iter().any(|&g| (81.0..=89.0).contains(&g)) {
            return Err(("hm.errCycle", li));
        }
        if ws.iter().any(|w| matches!(w.0, 'A' | 'B' | 'C')) {
            return Err(("hm.errRotary", li));
        }
        if gs.contains(&90.0) {
            abs = true;
        }
        if gs.contains(&91.0) {
            abs = false;
        }
        for p in [17.0, 18.0, 19.0] {
            if gs.contains(&p) {
                plane = p;
            }
        }
        for &g in &gs {
            if g == 0.0 || g == 1.0 || g == 2.0 || g == 3.0 {
                motion = g;
            }
        }
        if gs.contains(&80.0) {
            motion = -1.0;
        }
        // Maschinenkoordinaten oder Referenzfahrt: danach ist die Lage unbekannt
        if gs.iter().any(|&g| g == 53.0 || g == 28.0 || g == 30.0) {
            x = None;
            y = None;
            z = None;
            out.push(raw.clone());
            origin.push(li);
            continue;
        }
        let (gx, gy, gz) = (get('X'), get('Y'), get('Z'));
        // Werkzeuglänge (G43 …, G43.1 Z …): das Z darin ist ein Maß und keine Fahrt. G43 mit H fährt je nach Steuerung auch –
        // beides steht unverändert da, wenn keine Bewegung dabei ist
        if gs.contains(&43.1) || (gs.iter().any(|&g| (43.0..44.0).contains(&g)) && gx.is_none() && gy.is_none() && gz.is_none()) {
            if gx.is_some() || gy.is_some() {
                return Err(("hm.errOffset", li));
            }
            out.push(raw.clone());
            origin.push(li);
            continue;
        }
        if gx.is_none() && gy.is_none() && gz.is_none() {
            out.push(raw.clone());
            origin.push(li);
            continue;
        }
        if !abs {
            return Err(("hm.errRelative", li));
        }
        if motion < 0.0 {
            out.push(raw.clone());
            origin.push(li);
            continue;
        }
        let (tx, ty, tz) = (gx.or(x), gy.or(y), gz.or(z));
        let (Some(tx), Some(ty), Some(tz)) = (tx, ty, tz) else {
            x = tx;
            y = ty;
            z = tz;
            out.push(raw.clone());
            origin.push(li);
            continue;
        };
        if !inside(m, tx, ty) {
            outside += 1;
        }
        // Einstellungen in derselben Zeile (G90, G55, G94 …) gelten für die Bewegung: sie kommen als eigene Zeile davor
        let set: Vec<String> = ws.iter().filter(|w| (w.0 == 'G' && !(0.0..4.0).contains(&w.1)) || (w.0 == 'H' && gs.iter().any(|&g| (43.0..44.0).contains(&g)))).map(|w| format!("{}{}", w.0, num_text(w.1))).collect();
        if !set.is_empty() {
            out.push(set.join(" "));
            origin.push(li);
        }
        // übrige Wörter (F, S, M …) bleiben am ersten Stück
        let extra = ws
            .iter()
            .filter(|w| !"GXYZIJKRN".contains(w.0) && !(w.0 == 'H' && !set.is_empty() && set.iter().any(|t| t.starts_with('H'))))
            .map(|w| format!("{}{}", w.0, if w.1.is_finite() && w.1.fract() == 0.0 { num_text(w.1) } else { num_text(fixed(w.1, 4).parse::<f64>().unwrap_or(f64::NAN)) }))
            .collect::<Vec<_>>()
            .join(" ");
        let emit = |g: f64, px: f64, py: f64, pz: f64, first: bool, out: &mut Vec<String>, origin: &mut Vec<usize>| {
            let tail = if first && !extra.is_empty() { format!(" {extra}") } else { String::new() };
            out.push(format!("G{} X{} Y{} Z{}{}", num_text(g), f3(px), f3(py), f3(pz + height_at(m, px, py)), tail));
            origin.push(li);
        };
        if motion == 2.0 || motion == 3.0 {
            if plane != 17.0 {
                return Err(("hm.errPlane", li));
            }
            // x!: eine unbekannte Lage zählt in JavaScript als 0
            let (sx, sy, sz) = (x.unwrap_or(0.0), y.unwrap_or(0.0), z.unwrap_or(0.0));
            let (cx, cy);
            let (gi, gj, gr) = (get('I'), get('J'), get('R'));
            if let Some(r) = gr {
                let (dxe, dye) = (tx - sx, ty - sy);
                let d = hypot2(dxe, dye);
                if d < 1e-9 || r.abs() < d / 2.0 - 1e-6 {
                    return Err(("hm.errArc", li));
                }
                let hgt = mx(0.0, r * r - (d * d) / 4.0).sqrt() * if (motion == 2.0) != (r < 0.0) { -1.0 } else { 1.0 };
                cx = sx + dxe / 2.0 - (dye / d) * hgt;
                cy = sy + dye / 2.0 + (dxe / d) * hgt;
            } else {
                cx = sx + gi.unwrap_or(0.0);
                cy = sy + gj.unwrap_or(0.0);
            }
            let rad = hypot2(sx - cx, sy - cy);
            if rad < 1e-6 || (rad - hypot2(tx - cx, ty - cy)).abs() > 0.01 {
                return Err(("hm.errArc", li));
            }
            let a0 = jsmath::atan2(sy - cy, sx - cx);
            let a1 = jsmath::atan2(ty - cy, tx - cx);
            let mut sweep = a1 - a0;
            if motion == 2.0 {
                if sweep >= -1e-9 {
                    sweep -= 2.0 * PI;
                }
            } else if sweep <= 1e-9 {
                sweep += 2.0 * PI;
            }
            let n = mx(4.0, ((sweep.abs() * rad) / mn(seg, 1.0)).ceil());
            if !(n <= MAX_PIECES) || out.len() as f64 + n > MAX_LINES as f64 {
                return Err(("hm.errTooLong", li));
            }
            let mut k = 1.0;
            while k <= n {
                let u = k / n;
                let an = a0 + sweep * u;
                let (px, py) = if k == n { (tx, ty) } else { (cx + rad * jsmath::cos(an), cy + rad * jsmath::sin(an)) };
                emit(1.0, px, py, sz + (tz - sz) * u, k == 1.0, &mut out, &mut origin);
                k += 1.0;
            }
        } else if motion == 0.0 || x.is_none() || y.is_none() || z.is_none() {
            emit(motion, tx, ty, tz, true, &mut out, &mut origin);
        } else {
            let (px0, py0, pz0) = (x.unwrap(), y.unwrap(), z.unwrap());
            let len = hypot2(tx - px0, ty - py0);
            let n = mx(1.0, (len / seg).ceil());
            if !(n <= MAX_PIECES) || out.len() as f64 + n > MAX_LINES as f64 {
                return Err(("hm.errTooLong", li));
            }
            let mut k = 1.0;
            while k <= n {
                let u = k / n;
                emit(1.0, px0 + (tx - px0) * u, py0 + (ty - py0) * u, pz0 + (tz - pz0) * u, k == 1.0, &mut out, &mut origin);
                k += 1.0;
            }
        }
        x = Some(tx);
        y = Some(ty);
        z = Some(tz);
    }
    Ok(Compensated { lines: out, origin, outside })
}

#[derive(Deserialize)]
pub struct Job {
    pub lines: Vec<String>,
    pub map: HeightMap,
}

pub fn run(job: &Job) -> Value {
    match compensate(&job.lines, &job.map) {
        Ok(c) => json!({ "lines": c.lines, "origin": c.origin, "outside": c.outside }),
        Err((key, line)) => json!({ "error": key, "line": line }),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Job,
        want: Value,
    }

    fn map(nx: usize, ny: usize, d: f64, smooth: bool, f: impl Fn(f64, f64) -> f64) -> HeightMap {
        let mut z = vec![];
        for j in 0..ny {
            for i in 0..nx {
                z.push(f(i as f64 * d, j as f64 * d));
            }
        }
        HeightMap { x0: 0.0, y0: 0.0, dx: d, dy: d, nx: nx as f64, ny: ny as f64, z, smooth }
    }
    /// größter Fehler zwischen den Punkten
    fn worst(m: &HeightMap, f: &dyn Fn(f64, f64) -> f64) -> f64 {
        let (w, h) = ((m.nx - 1.0) * m.dx, (m.ny - 1.0) * m.dy);
        let mut e = 0.0f64;
        for a in 0..=60 {
            for b in 0..=60 {
                let (x, y) = (w * a as f64 / 60.0, h * b as f64 / 60.0);
                e = e.max((height_at(m, x, y) - f(x, y)).abs());
            }
        }
        e
    }

    /// eine gewölbte Platte (Parabel, 1 mm auf 100 mm) trifft die runde Fläche genau, mit nur 3 × 3 Punkten; gerade Stücke
    /// liegen in der Mitte eines Felds 0,25 mm je Richtung daneben (von Hand: 1 · (25/50)²)
    #[test]
    fn a_bowed_plate_is_met_exactly() {
        let bow = |x: f64, y: f64| 2.0 - ((x - 50.0) / 50.0).powi(2) - ((y - 50.0) / 50.0).powi(2);
        assert!(worst(&map(3, 3, 50.0, true, bow), &bow) < 1e-12);
        assert!((worst(&map(3, 3, 50.0, false, bow), &bow) - 0.5).abs() < 1e-12);
        // 2 × 2 und 2 × 3: nur eine Gerade ist möglich
        let slope = |x: f64, y: f64| 0.01 * x - 0.02 * y;
        assert!(worst(&map(2, 2, 40.0, true, slope), &slope) < 1e-12);
        assert!(worst(&map(2, 3, 40.0, true, slope), &slope) < 1e-12);
        // Welle: deutlich besser als gerade Stücke
        let wave = |x: f64, y: f64| 0.3 * (x / 25.0).sin() * (y / 30.0).cos();
        let (a, b) = (worst(&map(7, 7, 20.0, true, wave), &wave), worst(&map(7, 7, 20.0, false, wave), &wave));
        assert!(a * 3.0 < b, "{a} {b}");
    }

    /// durch jeden Messpunkt, ohne Knick, außerhalb wie am Rand, und nie viel höher oder tiefer als gemessen
    #[test]
    fn the_smooth_surface_goes_through_the_points_without_a_kink() {
        let mut r = 7u64;
        let mut next = || {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (r >> 33) as f64 / (1u64 << 31) as f64
        };
        let z: Vec<f64> = (0..30).map(|_| next()).collect();
        let m = HeightMap { x0: 5.0, y0: -3.0, dx: 10.0, dy: 8.0, nx: 6.0, ny: 5.0, z: z.clone(), smooth: true };
        for j in 0..5 {
            for i in 0..6 {
                let (x, y) = (5.0 + i as f64 * 10.0, -3.0 + j as f64 * 8.0);
                assert!((height_at(&m, x, y) - z[j * 6 + i]).abs() < 1e-12);
                if (1..5).contains(&i) {
                    let e = 1e-6;
                    let (l, k) = ((height_at(&m, x, y) - height_at(&m, x - e, y)) / e, (height_at(&m, x + e, y) - height_at(&m, x, y)) / e);
                    assert!((l - k).abs() < 1e-4, "{l} {k}");
                }
            }
        }
        for a in 0..200 {
            for b in 0..200 {
                let v = height_at(&m, a as f64 * 0.25 + 5.0, b as f64 * 0.16 - 3.0);
                assert!(v > -0.27 && v < 1.27, "{v}");
            }
        }
        assert_eq!(height_at(&m, -50.0, -3.0), z[0]);
        assert_eq!(height_at(&m, 500.0, 500.0), z[29]);
        // G-Code: am Messpunkt steht genau die gemessene Höhe, dazwischen die Kurve
        let bow = map(3, 3, 10.0, true, |x, _| x * (20.0 - x) / 100.0);
        let c = compensate(&["G0 X0 Y0 Z0".to_string(), "G1 X10 Z0 F100".to_string()], &bow).unwrap();
        assert_eq!(c.lines[0], "G0 X0 Y0 Z0");
        assert_eq!(c.lines[1], "G1 X3.333 Y0 Z0.556 F100");
        assert_eq!(c.lines.last().unwrap(), "G1 X10.000 Y0 Z1.000");
    }

    /// ein falscher Messwert fällt auf, an jeder Stelle, nach oben und nach unten, und nur er
    #[test]
    fn one_bad_reading_is_found_everywhere() {
        let shapes: [(&str, &dyn Fn(f64, f64) -> f64); 5] = [
            ("flat", &|_, _| 0.0),
            ("tilted", &|x, y| 0.004 * x - 0.002 * y),
            ("bowed", &|x, y| -((x - 50.0) / 50.0).powi(2) * 0.4 - ((y - 50.0) / 50.0).powi(2) * 0.3),
            ("twisted", &|x, y| (x - 50.0) * (y - 50.0) * 0.0002),
            ("wavy", &|x, y| 0.1 * (x / 30.0).sin() + 0.1 * (y / 35.0).cos()),
        ];
        for (name, f) in shapes {
            for n in [4usize, 5, 8] {
                let m = map(n, n, 100.0 / (n - 1) as f64, false, f);
                assert!(doubts(n, n, &m.z).is_empty(), "{name} {n}: {:?}", doubts(n, n, &m.z));
                for at in 0..n * n {
                    for e in [0.6, -0.6] {
                        let mut z = m.z.clone();
                        z[at] += e;
                        let d = doubts(n, n, &z);
                        assert_eq!(d.iter().map(|d| d.at).collect::<Vec<_>>(), vec![at], "{name} {n} {at} {e}: {d:?}");
                        assert!((d[0].off - e).abs() < 0.2, "{name} {n} {at}: {d:?}");
                    }
                }
            }
        }
        // 3 × 3 flach: auch dort, mit genau der richtigen Höhe
        for at in 0..9 {
            let mut z = vec![0.0; 9];
            z[at] = 0.3;
            assert_eq!(doubts(3, 3, &z), vec![Doubt { at, expected: 0.0, off: 0.3 }]);
        }
    }

    /// was wirklich so sein kann, ist nicht auffällig: Stufe, Kante, hochgebogene Ecke, 3 × 3 gewölbt, Rauschen beim Messen
    #[test]
    fn real_surfaces_raise_no_alarm() {
        let step = map(6, 6, 20.0, false, |x, _| if x > 50.0 { 0.8 } else { 0.0 });
        assert_eq!(doubts(6, 6, &step.z), vec![]);
        let ridge = map(6, 6, 20.0, false, |_, y| if y == 40.0 { 0.5 } else { 0.0 });
        assert_eq!(doubts(6, 6, &ridge.z), vec![]);
        let corner = map(6, 6, 20.0, false, |x, y| ((x + y - 140.0).max(0.0) / 60.0).powi(2) * 0.6);
        assert_eq!(doubts(6, 6, &corner.z), vec![]);
        let bow = map(3, 3, 50.0, false, |x, y| 0.6 - ((x - 50.0) / 50.0).powi(2) * 0.3 - ((y - 50.0) / 50.0).powi(2) * 0.3);
        assert_eq!(doubts(3, 3, &bow.z), vec![]);
        // Rauschen ± 0,03 mm auf gewölbten Platten: 300 Karten, höchstens ganz selten ein Punkt
        let mut r = 3u64;
        let mut next = || {
            r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (r >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut said = 0;
        for k in 0..300 {
            let n = 3 + k % 8;
            let (a, b) = (next() - 0.5, next() - 0.5);
            let mut z = map(n, n, 100.0 / (n - 1) as f64, false, |x, y| a * ((x - 50.0) / 50.0).powi(2) + b * ((y - 40.0) / 50.0).powi(2)).z;
            z.iter_mut().for_each(|v| *v += (next() - 0.5) * 0.06);
            said += doubts(n, n, &z).len();
        }
        assert!(said <= 6, "{said} points of 300 noisy maps");
        // zu klein, kaputt: nichts
        assert!(doubts(2, 5, &[0.0; 10]).is_empty() && doubts(3, 3, &[0.0; 8]).is_empty() && doubts(3, 3, &[f64::NAN; 9]).is_empty());
        // ein schlechter Taster (jeder zweite Wert falsch): höchstens ein Fünftel wird gemeldet, keine Endlosschleife
        let bad: Vec<f64> = (0..100).map(|k| if k % 2 == 0 { (k as f64 * 1.7).sin() } else { 0.0 }).collect();
        assert!(doubts(10, 10, &bad).len() <= 20);
    }

    /// zwei falsche Punkte nebeneinander: beide
    #[test]
    fn two_bad_readings_side_by_side() {
        let mut z = map(6, 6, 20.0, false, |x, y| 0.001 * x + 0.002 * y).z;
        z[14] += 0.5;
        z[15] += 0.5;
        let mut d: Vec<usize> = doubts(6, 6, &z).iter().map(|d| d.at).collect();
        d.sort();
        assert_eq!(d, vec![14, 15]);
    }

    /// Setting words of a move line stand on a line of their own since 25.12.2026; the recorded results still had lost them.
    /// Takes these lines out again (with their origins)
    pub(crate) fn without_own_settings(v: &mut serde_json::Value) {
        let (Some(l), Some(o)) = (v["lines"].as_array().cloned(), v["origin"].as_array().cloned()) else { return };
        let own = |i: usize| i + 1 < l.len() && o[i] == o[i + 1] && l[i].as_str().unwrap().split(' ').all(|w| w.starts_with('G') && !matches!(w, "G0" | "G1"));
        let keep: Vec<usize> = (0..l.len()).filter(|&i| !own(i)).collect();
        (v["lines"], v["origin"]) = (keep.iter().map(|&i| l[i].clone()).collect(), keep.iter().map(|&i| o[i].clone()).collect());
    }

    #[test]
    fn same_height_map_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/heightmap-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 15, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let mut r = run(&c.job);
            without_own_settings(&mut r);
            if let Some(d) = exact_diff(&r, &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    /// Settings on the same line as a move stay in force, and a tool length is no move
    #[test]
    fn settings_on_a_move_line_are_kept() {
        let m = map(3, 3, 10.0, false, |_, _| 0.5);
        let go = |t: &str| compensate(&t.lines().map(String::from).collect::<Vec<_>>(), &m).map(|c| (c.lines, c.origin));
        let (l, o) = go("G21\nG90 G55 G0 X1 Y1 Z5\nG94 G1 X2 F100 M8").unwrap();
        assert_eq!(l, ["G21", "G90 G55", "G0 X1.000 Y1.000 Z5.500", "G94", "G1 X2.000 Y1.000 Z5.500 F100 M8"]);
        assert_eq!(o, [0, 1, 1, 2, 2]);
        let (l, _) = go("G90\nG0 X1 Y1 Z5\nG43.1 Z12.5\nG1 X2 F100").unwrap();
        assert_eq!(l[2], "G43.1 Z12.5");
        assert_eq!(l[3], "G1 X2.000 Y1.000 Z5.500 F100");
        assert!(go("G90\nG0 X1 Y1 Z5\nG43.1 X2 Z12.5").is_err());
    }
}
