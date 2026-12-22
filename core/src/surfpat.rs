//! 3D-OBERFLÄCHENMUSTER: eine ganze Fläche als weiche Höhenlandschaft (Wellen, Rauten, Waben, Seen, Noppen, Ringe).
//! Ergebnis ist ein Höhenbild 0 … 1 (1 = Oberkante des Materials, 0 = tiefste Stelle), das das Relief-Fenster wie ein
//! Graubild weiterverarbeitet (hell = hoch) und mit dem Kugelfräser fräst. Nur die Idee kommt aus anderen Programmen.
//!
//! Maße in mm: `period` = Abstand der Wiederholung, `angle` = Drehung des Musters, `vary` = Unregelmäßigkeit 0 … 1,
//! `seed` = Zufallszahl (gleiche Zahl = gleiches Muster).
#![allow(dead_code)] // nur das Programm ohne Tauri nutzt das Modul

use std::f64::consts::{PI, TAU};

pub const KINDS: [&str; 6] = ["waves", "diamonds", "honeycomb", "lakes", "bumps", "ripples"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub period: f64,
    pub angle: f64,
    pub vary: f64,
    pub seed: u32,
    /// Größe der Fläche (mm)
    pub w: f64,
    pub h: f64,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { kind: "waves".into(), period: 20.0, angle: 0.0, vary: 0.3, seed: 1, w: 200.0, h: 150.0 }
    }
}

/// Zufallszahl 0 … 1 für eine Gitterzelle (immer gleich für gleiche Eingaben)
fn hash(seed: u32, x: i64, y: i64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ (seed as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// weiches Rauschen 0 … 1 (Wert-Rauschen, Zellgröße 1)
fn noise(seed: u32, x: f64, y: f64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let (ix, iy) = (ix as i64, iy as i64);
    let a = hash(seed, ix, iy);
    let b = hash(seed, ix + 1, iy);
    let c = hash(seed, ix, iy + 1);
    let d = hash(seed, ix + 1, iy + 1);
    a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy
}

/// drei Stufen Rauschen übereinander: natürlicher, immer 0 … 1
fn fbm(seed: u32, x: f64, y: f64) -> f64 {
    let (mut s, mut amp, mut f, mut sum) = (0.0, 1.0, 1.0, 0.0);
    for k in 0..3 {
        s += amp * noise(seed.wrapping_add(k * 101), x * f, y * f);
        sum += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    s / sum
}

/// Höhe 0 … 1 an der Stelle (x, y) in mm, gemessen von der linken unteren Ecke der Fläche
pub fn height(o: &Opts, x: f64, y: f64) -> f64 {
    let p = o.period.max(0.5);
    let vary = o.vary.clamp(0.0, 1.0);
    // gedrehtes Koordinatensystem um die Mitte
    let (cx, cy) = (x - o.w / 2.0, y - o.h / 2.0);
    let a = o.angle.to_radians();
    let (u, v) = (cx * a.cos() + cy * a.sin(), -cx * a.sin() + cy * a.cos());
    let h = match o.kind.as_str() {
        // Wellen quer zur Richtung u; „Unregelmäßig“ lässt die Kämme schlängeln
        "waves" => {
            let wob = vary * p * 0.6 * (TAU * u / (p * 2.7)).sin() + vary * p * 0.5 * (fbm(o.seed, u / (p * 3.0), v / (p * 3.0)) - 0.5);
            0.5 + 0.5 * (TAU * (v + wob) / p).cos()
        }
        // Pyramiden im Rautengitter (45° gedreht); Unregelmäßig rundet die Spitzen
        "diamonds" => {
            let r = PI / 4.0;
            let (s, t) = (u * r.cos() + v * r.sin(), -u * r.sin() + v * r.cos());
            let q = p / std::f64::consts::SQRT_2;
            let (fa, fb) = ((s / q).rem_euclid(1.0) - 0.5, (t / q).rem_euclid(1.0) - 0.5);
            let d = 1.0 - 2.0 * fa.abs().max(fb.abs());
            let round = 1.0 - (1.0 - d).powi(2);
            d + (round - d) * vary
        }
        // gewölbte Sechsecke mit Fugen; Unregelmäßig = jede Wabe etwas anders hoch
        "honeycomb" => {
            let (d, cell) = hex(u / p, v / p);
            let dome = (1.0 - (d / 0.5).powi(2)).max(0.0).sqrt();
            dome * (1.0 - vary * 0.6 * hash(o.seed, cell.0, cell.1))
        }
        // natürliche Mulden: wo das Rauschen unter der Schwelle liegt, wird es weich tiefer
        "lakes" => {
            let n = fbm(o.seed, u / p, v / p);
            let t = 0.38 + vary * 0.22;
            if n >= t {
                1.0
            } else {
                1.0 - ((t - n) / 0.22).min(1.0).powf(0.7)
            }
        }
        // Halbkugeln in versetzten Reihen; Unregelmäßig = verschieden groß
        "bumps" => {
            let row = (v / (p * 0.866)).floor();
            let shift = if (row as i64).rem_euclid(2) == 1 { 0.5 } else { 0.0 };
            let col = (u / p - shift).floor();
            let mut best: f64 = 0.0;
            for dr in -1..=1 {
                for dc in -1..=1 {
                    let (r, c) = (row + dr as f64, col + dc as f64);
                    let sh = if (r as i64).rem_euclid(2) == 1 { 0.5 } else { 0.0 };
                    let (px, py) = ((c + sh + 0.5) * p, (r + 0.5) * p * 0.866);
                    let size = 0.46 * p * (1.0 - vary * 0.5 * hash(o.seed, c as i64, r as i64));
                    let d = ((u - px).powi(2) + (v - py).powi(2)).sqrt() / size;
                    if d < 1.0 {
                        best = best.max((1.0 - d * d).sqrt() * size / (0.46 * p));
                    }
                }
            }
            best
        }
        // Ringe um die Mitte der Fläche; Unregelmäßig lässt sie wellig laufen
        "ripples" => {
            let r = (cx * cx + cy * cy).sqrt() + vary * p * 0.8 * (fbm(o.seed, cx / (p * 2.0), cy / (p * 2.0)) - 0.5);
            0.5 + 0.5 * (TAU * r / p).cos()
        }
        _ => 1.0,
    };
    h.clamp(0.0, 1.0)
}

/// Sechseck-Gitter (Spitze oben, Abstand der Mitten 1): Abstand zur nächsten Mitte und welche Zelle
fn hex(x: f64, y: f64) -> (f64, (i64, i64)) {
    let (sx, sy) = (1.0, 3f64.sqrt());
    let a = ((x / sx).round(), (y / sy).round());
    let b = (((x - 0.5) / sx).round(), ((y - sy / 2.0) / sy).round());
    let da = ((x - a.0 * sx).powi(2) + (y - a.1 * sy).powi(2)).sqrt();
    let db = ((x - (b.0 * sx + 0.5)).powi(2) + (y - (b.1 * sy + sy / 2.0)).powi(2)).sqrt();
    // Abstand in der Sechseck-Form (nicht Kreis): größte Projektion auf die drei Richtungen
    let hexd = |dx: f64, dy: f64| {
        let (ax, ay) = (dx.abs(), dy.abs());
        ax.max(ax * 0.5 + ay * 3f64.sqrt() / 2.0)
    };
    if da <= db {
        (hexd(x - a.0 * sx, y - a.1 * sy), (a.0 as i64 * 2, a.1 as i64 * 2))
    } else {
        (hexd(x - (b.0 * sx + 0.5), y - (b.1 * sy + sy / 2.0)), (b.0 as i64 * 2 + 1, b.1 as i64 * 2 + 1))
    }
}

/// Höhenbild mit `px_w` × `px_h` Punkten; Zeile 0 = oben (größtes y) wie ein Bild
pub fn render(o: &Opts, px_w: usize, px_h: usize) -> Vec<f32> {
    let (px_w, px_h) = (px_w.max(2), px_h.max(2));
    let mut out = vec![0f32; px_w * px_h];
    for j in 0..px_h {
        let y = o.h * (1.0 - j as f64 / (px_h - 1) as f64);
        for i in 0..px_w {
            let x = o.w * i as f64 / (px_w - 1) as f64;
            out[j * px_w + i] = height(o, x, y) as f32;
        }
    }
    out
}

/// Bildgröße für das Fräsen: etwa 4 Punkte je mm, die längere Seite höchstens `max` Punkte
pub fn pixels(o: &Opts, max: usize) -> (usize, usize) {
    let k = (4.0f64).min(max as f64 / o.w.max(o.h).max(1.0));
    (((o.w * k).round() as usize).max(2), ((o.h * k).round() as usize).max(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(kind: &str) -> Opts {
        Opts { kind: kind.into(), vary: 0.0, ..Default::default() }
    }

    /// waves without wobble: a crest every period, a trough half a period beside it
    #[test]
    fn waves_have_the_period() {
        let w = o("waves");
        let (cx, cy) = (w.w / 2.0, w.h / 2.0);
        assert!((height(&w, cx, cy) - 1.0).abs() < 1e-9);
        assert!(height(&w, cx, cy + 10.0) < 1e-9);
        assert!((height(&w, cx, cy + 20.0) - 1.0).abs() < 1e-9);
        // turned by 90°: the same along x
        let t = Opts { angle: 90.0, ..w };
        assert!(height(&t, cx + 10.0, cy) < 1e-9);
    }

    /// diamonds: top in the middle of a cell, 0 on the grooves
    #[test]
    fn diamonds_peak_and_groove() {
        let d = o("diamonds");
        let (cx, cy) = (d.w / 2.0, d.h / 2.0);
        // the centre of the area is a corner of the turned grid: a groove
        assert!(height(&d, cx, cy) < 1e-6);
        assert!(height(&d, cx + 10.0, cy) > 0.99, "{}", height(&d, cx + 10.0, cy));
    }

    /// every pattern stays between 0 and 1 and uses most of the depth
    #[test]
    fn all_patterns_in_range() {
        for k in KINDS {
            let p = Opts { kind: k.into(), vary: 0.5, seed: 7, ..Default::default() };
            let img = render(&p, 120, 90);
            assert_eq!(img.len(), 120 * 90);
            let (lo, hi) = img.iter().fold((1f32, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            assert!(lo >= 0.0 && hi <= 1.0, "{k}");
            assert!(hi - lo > 0.5, "{k}: range {lo}..{hi}");
        }
    }

    /// the same seed gives the same lakes, another seed other lakes
    #[test]
    fn seed_repeats_and_changes() {
        let a = Opts { kind: "lakes".into(), seed: 3, ..Default::default() };
        assert_eq!(render(&a, 60, 40), render(&a, 60, 40));
        assert_ne!(render(&a, 60, 40), render(&Opts { seed: 4, ..a.clone() }, 60, 40));
    }

    /// about 4 points per mm, the long side capped
    #[test]
    fn picture_size() {
        assert_eq!(pixels(&Opts::default(), 1200), (800, 600));
        assert_eq!(pixels(&Opts { w: 600.0, h: 300.0, ..Default::default() }, 1200), (1200, 600));
    }
}
