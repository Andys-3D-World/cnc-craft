//! HÖHENKARTE – Zwilling von `heightAt` und `compensate` in `src/heightMap.ts`: jede Z-Angabe um die gemessene Höhe an
//! dieser Stelle verschieben, lange Strecken in kurze Stücke teilen, Bögen in kurze Geraden; was nicht sicher umzurechnen
//! ist (G20, G92/G10, Antasten, Bohrzyklen, Drehachse, G91, andere Ebenen, kaputte Bögen), wird mit demselben Grund
//! abgelehnt. Die regulären Ausdrücke sind von Hand nachgebaut.
//!
//! SICHERHEIT: nur Vergleich, und nie beim Jobstart. Das Fenster vergleicht, wenn kein Job läuft (Höhenkarte geändert oder
//! eingeschaltet, kleine Programme), gesendet wird immer, was das Fenster umgerechnet hat. Rust schickt nichts an die
//! Maschine. Fälle: `tests/fixtures/heightmap-cases.json.gz`.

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
}

/// heightAt: bilinear zwischen den 4 Nachbarpunkten; außerhalb der Karte der nächste Rand
pub fn height_at(m: &HeightMap, x: f64, y: f64) -> f64 {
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
        // übrige Wörter (F, S, M …) bleiben am ersten Stück
        let extra = ws
            .iter()
            .filter(|w| !"GXYZIJKRN".contains(w.0))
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
mod tests {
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

    #[test]
    fn same_height_map_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/heightmap-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 15, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&run(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
