//! KAMERA-MATHEMATIK – Zwilling von `src/camera/cameraMath.ts`: Linsen-Verzeichnung, Gleichungssystem, Homographie aus
//! 4 Punktpaaren, Prüfung des Vierecks, Positionen und G-Code der Laser-Kreuze zum Ausrichten.
//!
//! Folgt dem TypeScript Zeile für Zeile. Gespeichert und gebrannt wird, was diese Datei rechnet: im Assistenten aus Rust
//! (src-ui/camalign.rs) direkt, im bisherigen (cameraAlign.ts) über camera_check. Gemeinsame Fälle:
//! `tests/fixtures/cameramath-cases.json.gz`.
//!
//! Koordinaten:
//!   Bild (u, v)        0…1 von links oben, so wie das Bild angezeigt wird (nach Drehen/Spiegeln)
//!   normiert (nx, ny)  Bildmitte = 0, ny = -1 … +1 (oben … unten), nx = -ar … +ar (ar = Breite/Höhe)
//!   Bett (x, y)        mm, Nullpunkt links unten wie auf der Arbeitsfläche
//! Linse: radiale Verzeichnung mit k1 (verzerrt = unverzerrt · (1 + k1 · r²); k1 < 0 Tonne, k1 > 0 Kissen).
//! Perspektive: Homographie H (3×3), bildet Bett-mm auf unverzerrte normierte Bildpunkte ab (aus 4 Punktpaaren).

use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_num, js_round};
use serde::Deserialize;
use serde_json::{json, Value};

pub fn to_norm(u: f64, v: f64, ar: f64) -> [f64; 2] {
    [(u - 0.5) * 2.0 * ar, (v - 0.5) * 2.0]
}
pub fn from_norm(nx: f64, ny: f64, ar: f64) -> [f64; 2] {
    [nx / (2.0 * ar) + 0.5, ny / 2.0 + 0.5]
}
pub fn distort(nx: f64, ny: f64, k1: f64) -> [f64; 2] {
    let f = 1.0 + k1 * (nx * nx + ny * ny);
    [nx * f, ny * f]
}
/// Umkehrung von distort (iterativ)
pub fn undistort(dx: f64, dy: f64, k1: f64) -> [f64; 2] {
    let (mut x, mut y) = (dx, dy);
    for _ in 0..30 {
        let f = 1.0 + k1 * (x * x + y * y);
        if f.abs() < 1e-6 {
            break;
        }
        x = dx / f;
        y = dy / f;
    }
    [x, y]
}

/// Lineares Gleichungssystem lösen (Gauß mit Pivotsuche). None = nicht lösbar
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a.iter().zip(b).map(|(row, &bi)| row.iter().copied().chain(std::iter::once(bi)).collect()).collect();
    for c in 0..n {
        let mut p = c;
        for r in c + 1..n {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        // `Math.abs(x) < 1e-12` ist bei NaN falsch: dann geht es weiter wie im TypeScript
        if m[p][c].abs() < 1e-12 {
            return None;
        }
        m.swap(c, p);
        for r in 0..n {
            if r == c {
                continue;
            }
            let f = m[r][c] / m[c][c];
            for k in c..=n {
                m[r][k] -= f * m[c][k];
            }
        }
    }
    Some((0..n).map(|i| m[i][n] / m[i][i]).collect())
}

/// Homographie aus 4 Punktpaaren: src[i] -> dst[i]. None bei ungünstiger Lage
pub fn homography(src: &[[f64; 2]], dst: &[[f64; 2]]) -> Option<Vec<f64>> {
    if src.len() != 4 || dst.len() != 4 {
        return None;
    }
    let mut a: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<f64> = Vec::new();
    for i in 0..4 {
        let ([x, y], [xx, yy]) = (src[i], dst[i]);
        a.push(vec![x, y, 1.0, 0.0, 0.0, 0.0, -xx * x, -xx * y]);
        b.push(xx);
        a.push(vec![0.0, 0.0, 0.0, x, y, 1.0, -yy * x, -yy * y]);
        b.push(yy);
    }
    let h = solve(&a, &b)?;
    if h.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut out = h;
    out.push(1.0);
    Some(out)
}

pub fn apply_h(h: &[f64], x: f64, y: f64) -> [f64; 2] {
    let w = h[6] * x + h[7] * y + h[8];
    [(h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w]
}

/// Math.sign: 1, -1, 0 (auch -0) oder NaN
fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else if v == 0.0 {
        0.0
    } else {
        f64::NAN
    }
}

/// Bilden 4 Punkte ein brauchbares Viereck (keine 3 auf einer Linie, nicht überkreuzt)?
pub fn good_quad(p: &[[f64; 2]]) -> bool {
    if p.len() != 4 {
        return false;
    }
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let s = [cross(p[0], p[1], p[2]), cross(p[1], p[2], p[3]), cross(p[2], p[3], p[0]), cross(p[3], p[0], p[1])];
    let area = s[0].abs() + s[2].abs();
    if area < 1e-6 {
        return false;
    }
    let sg = sign(s[0]);
    s.iter().all(|&v| sign(v) == sg && v.abs() > area * 0.02)
}

/// Standard-Positionen der Laser-Markierungen: 15 % vom Rand
pub fn mark_positions(bed_w: f64, bed_h: f64, inset: f64) -> Vec<[f64; 2]> {
    let (x0, x1) = (js_round(bed_w * inset), js_round(bed_w * (1.0 - inset)));
    let (y0, y1) = (js_round(bed_h * inset), js_round(bed_h * (1.0 - inset)));
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// G-Code für 4 Kreuze (Laser, geringe Leistung) an den Markierungs-Positionen
pub fn mark_gcode(points: &[[f64; 2]], power: f64, speed: f64, size: f64, s_max: f64, dynamic: bool) -> String {
    let s = mx(1.0, js_round(s_max * mn(100.0, mx(1.0, power)) / 100.0));
    let h = size / 2.0;
    let f = |v: f64| js_num(js_round(v * 1000.0) / 1000.0);
    let on = if dynamic { "M4" } else { "M3" };
    let (ss, sp) = (js_num(s), js_num(js_round(speed)));
    let mut out: Vec<String> = vec!["(CNC Craft – Kamera-Ausrichtung: 4 Kreuze)".into(), "G21".into(), "G90".into(), "M5".into()];
    for (i, &[x, y]) in points.iter().enumerate() {
        out.push(format!("(Kreuz {}: X{} Y{})", i + 1, f(x), f(y)));
        out.push(format!("G0 X{} Y{}", f(x - h), f(y)));
        out.push(format!("{on} S{ss}"));
        out.push(format!("G1 X{} F{sp}", f(x + h)));
        out.push("M5".into());
        out.push(format!("G0 X{} Y{}", f(x), f(y - h)));
        out.push(format!("{on} S{ss}"));
        out.push(format!("G1 Y{} F{sp}", f(y + h)));
        out.push("M5".into());
    }
    out.push("M5".into());
    out.push("G0 X0 Y0".into());
    out.join("\n")
}

// =====================================================================
// AUFTRAG VOM FENSTER
// =====================================================================

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// Ausrichten speichern: H aus den Bett-Punkten und den Klicks, dazu die Viereck-Prüfung beider
    #[serde(rename = "homography")]
    Homography { src: Vec<[f64; 2]>, dst: Vec<[f64; 2]> },
    /// Kreuze brennen: Positionen aus der Bettgröße, G-Code für die gegebenen Punkte
    #[serde(rename = "marks")]
    Marks {
        #[serde(rename = "bedW")]
        bed_w: f64,
        #[serde(rename = "bedH")]
        bed_h: f64,
        points: Vec<[f64; 2]>,
        power: f64,
        speed: f64,
        size: f64,
        #[serde(rename = "sMax")]
        s_max: f64,
        dynamic: bool,
    },
    /// Linse: hin und zurück für eine Liste von Bildpunkten (u, v)
    #[serde(rename = "lens")]
    Lens { pts: Vec<[f64; 2]>, ar: f64, k1: f64 },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Homography { src, dst } => {
            let h = homography(src, dst);
            let back: Option<Vec<[f64; 2]>> = h.as_ref().map(|h| src.iter().map(|&[x, y]| apply_h(h, x, y)).collect());
            json!({ "H": h, "back": back, "goodSrc": good_quad(src), "goodDst": good_quad(dst) })
        }
        Job::Marks { bed_w, bed_h, points, power, speed, size, s_max, dynamic } => {
            json!({ "points": mark_positions(*bed_w, *bed_h, 0.15), "gcode": mark_gcode(points, *power, *speed, *size, *s_max, *dynamic) })
        }
        Job::Lens { pts, ar, k1 } => json!(pts
            .iter()
            .map(|&[u, v]| {
                let n = to_norm(u, v, *ar);
                let d = distort(n[0], n[1], *k1);
                let un = undistort(d[0], d[1], *k1);
                json!({ "norm": n, "dist": d, "undist": un, "back": from_norm(un[0], un[1], *ar) })
            })
            .collect::<Vec<_>>()),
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
        job: Value,
        want: Value,
    }

    #[test]
    fn same_camera_math_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/cameramath-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 15, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
