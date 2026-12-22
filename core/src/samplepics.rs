//! BEISPIELBILDER ZUM AUSPROBIEREN – vier selbst gezeichnete Bilder, mit denen man die Bild-Werkzeuge sofort testen kann,
//! ohne ein eigenes Bild zu haben (Idee aus HoruCNC, die Bilder sind eigene Zeichnungen aus Formeln):
//!
//!  flower  Strichzeichnung einer Blume (schwarze Linien)  → Nachzeichnen mit Mittellinie
//!  mug     bunte Tasse ohne Umrisslinien                  → Kanten finden
//!  dome    Höhenbild einer Rosette (hell = hoch)          → Relief
//!  star    schattierter Stern auf einer Medaille           → Gravur / V-Stichel
//!
//! Alles in Bildkoordinaten 0…1 (Y nach unten); Flächen mit 3 × 3 Unterabtastung geglättet.

use std::f64::consts::{PI, TAU};

pub const SAMPLES: [&str; 4] = ["flower", "mug", "dome", "star"];

/// Bild als RGBA (size × size Punkte); unbekannte Art = weiß
pub fn render(kind: &str, size: u32) -> Vec<u8> {
    let n = size.max(8) as usize;
    let mut px = vec![255u8; n * n * 4];
    let px_w = 1.0 / n as f64;
    for y in 0..n {
        for x in 0..n {
            let c = match kind {
                "dome" => {
                    let g = (dome((x as f64 + 0.5) * px_w, (y as f64 + 0.5) * px_w) * 255.0).round() as u8;
                    [g, g, g]
                }
                "flower" | "mug" | "star" => {
                    // 3 × 3 Unterabtastung
                    let mut acc = [0.0; 3];
                    for sy in 0..3 {
                        for sx in 0..3 {
                            let u = (x as f64 + (sx as f64 + 0.5) / 3.0) * px_w;
                            let v = (y as f64 + (sy as f64 + 0.5) / 3.0) * px_w;
                            let c = match kind {
                                "flower" => flower(u, v),
                                "mug" => mug(u, v),
                                _ => star(u, v),
                            };
                            for i in 0..3 {
                                acc[i] += c[i];
                            }
                        }
                    }
                    [(acc[0] / 9.0).round() as u8, (acc[1] / 9.0).round() as u8, (acc[2] / 9.0).round() as u8]
                }
                _ => [255, 255, 255],
            };
            let i = (y * n + x) * 4;
            px[i..i + 3].copy_from_slice(&c);
        }
    }
    px
}

fn hyp(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// Abstand zum Rand einer gedrehten Ellipse (Näherung erster Ordnung, genau genug für Striche)
fn ellipse_edge(u: f64, v: f64, cx: f64, cy: f64, a: f64, b: f64, rot: f64) -> f64 {
    let (s, c) = rot.sin_cos();
    let (dx, dy) = (u - cx, v - cy);
    let (qx, qy) = (dx * c + dy * s, -dx * s + dy * c);
    let k = hyp(qx / a, qy / b);
    if k < 1e-9 {
        return a.min(b);
    }
    let g = hyp(qx / (a * a), qy / (b * b)) / k;
    ((k - 1.0) / g).abs()
}

fn seg_dist(u: f64, v: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((u - a.0) * dx + (v - a.1) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    hyp(u - a.0 - t * dx, v - a.1 - t * dy)
}

// ---------------- Blume: schwarze Striche auf Weiß ----------------

fn flower(u: f64, v: f64) -> [f64; 3] {
    const W: f64 = 0.0095; // halbe Strichbreite
    let (cx, cy) = (0.5, 0.38);
    let mut d = f64::INFINITY;
    for i in 0..6 {
        let a = PI / 6.0 + i as f64 * PI / 3.0;
        d = d.min(ellipse_edge(u, v, cx + 0.155 * a.cos(), cy + 0.155 * a.sin(), 0.115, 0.055, a));
    }
    d = d.min((hyp(u - cx, v - cy) - 0.055).abs());
    d = d.min(seg_dist(u, v, (0.5, 0.58), (0.5, 0.94)));
    d = d.min(ellipse_edge(u, v, 0.415, 0.8, 0.085, 0.032, 0.5));
    d = d.min(ellipse_edge(u, v, 0.585, 0.73, 0.085, 0.032, -0.5));
    // Mittelrippe der Blätter
    d = d.min(seg_dist(u, v, (0.5, 0.84), (0.345, 0.76)));
    d = d.min(seg_dist(u, v, (0.5, 0.77), (0.655, 0.69)));
    if d < W { [20.0, 20.0, 20.0] } else { [255.0, 255.0, 255.0] }
}

// ---------------- Tasse: bunte Flächen, keine Linien ----------------

fn in_heart(u: f64, v: f64, cx: f64, cy: f64, s: f64) -> bool {
    let x = (u - cx) / s;
    let y = -(v - cy) / s + 0.25;
    let q = x * x + y * y - 1.0;
    q * q * q - x * x * y * y * y <= 0.0
}

fn mug(u: f64, v: f64) -> [f64; 3] {
    let mut c = [250.0, 236.0, 200.0];
    // Dampf: drei Wellenlinien
    if (0.08..0.33).contains(&v) {
        for k in 0..3 {
            let x0 = 0.38 + 0.09 * k as f64;
            let wx = x0 + 0.018 * (v * 34.0 + k as f64).sin();
            if (u - wx).abs() < 0.011 {
                c = [170.0, 170.0, 175.0];
            }
        }
    }
    // Untertasse
    if ((u - 0.5) / 0.36).powi(2) + ((v - 0.84) / 0.065).powi(2) <= 1.0 {
        c = [60.0, 150.0, 160.0];
    }
    // Henkel (Ring)
    let r = hyp(u - 0.67, v - 0.58);
    if (0.065..0.105).contains(&r) {
        c = [150.0, 40.0, 35.0];
    }
    // Körper: abgerundetes Rechteck
    let (hx, hy, rr) = (0.2, 0.22, 0.05);
    let (qx, qy) = ((u - 0.47).abs() - (hx - rr), (v - 0.6).abs() - (hy - rr));
    if hyp(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) <= rr {
        c = [205.0, 60.0, 50.0];
    }
    // Kaffee oben
    if ((u - 0.47) / 0.185).powi(2) + ((v - 0.385) / 0.036).powi(2) <= 1.0 {
        c = [95.0, 60.0, 40.0];
    }
    if in_heart(u, v, 0.47, 0.6, 0.075) {
        c = [255.0, 250.0, 245.0];
    }
    c
}

// ---------------- Rosette: Höhenbild ----------------

fn dome(u: f64, v: f64) -> f64 {
    let (dx, dy) = (u - 0.5, v - 0.5);
    let r = hyp(dx, dy);
    const R: f64 = 0.43;
    if r >= R {
        return 0.0;
    }
    let t = r / R;
    let base = 0.55 * (1.0 - t * t).sqrt();
    // sechs Blütenblätter in der Mitte des Radius
    let th = dy.atan2(dx);
    let petal = (3.0 * th).cos().abs().powi(3) * (-((t - 0.5) / 0.18).powi(2)).exp() * 0.3;
    // feine Ringe außen
    let rings = if t > 0.75 { 0.12 * (0.5 + 0.5 * (t * 60.0).cos()) * ((t - 0.75) / 0.25).min(1.0) } else { 0.0 };
    // Knopf in der Mitte
    let knob = 0.15 * (-((t / 0.12).powi(2))).exp();
    (base + petal + rings + knob).clamp(0.0, 1.0)
}

// ---------------- Stern-Medaille: Graustufen ----------------

fn star(u: f64, v: f64) -> [f64; 3] {
    let (dx, dy) = (u - 0.5, v - 0.5);
    let r = hyp(dx, dy);
    if r > 0.46 {
        return [255.0, 255.0, 255.0];
    }
    // Medaille: dunkler Verlauf, heller Rand
    let mut g = if r > 0.43 { 200.0 } else { 70.0 + 50.0 * (dy + 0.45) };
    // Winkel ab der oberen Spitze im Uhrzeigersinn
    let th = (dx.atan2(-dy)).rem_euclid(TAU);
    let sector = TAU / 10.0;
    let k = (th / sector).floor();
    let f = th / sector - k;
    // Rand des Sterns zwischen Spitze (außen) und Kerbe (innen)
    let (ro, ri) = (0.37, 0.15);
    // gerade Abschnitte beginnen an einer Spitze, ungerade an einer Kerbe: gespiegelt rechnen
    let local = if k as i64 % 2 == 0 { f } else { 1.0 - f };
    let p0 = (ro, 0.0);
    let p1 = (ri * sector.cos(), ri * sector.sin());
    let ang = local * sector;
    // Strahl im Winkel ang trifft die Kante p0–p1
    let (cx, cy) = (ang.cos(), ang.sin());
    let (ex, ey) = (p1.0 - p0.0, p1.1 - p0.1);
    let den = cx * ey - cy * ex;
    let edge = if den.abs() > 1e-12 { (p0.0 * ey - p0.1 * ex) / den } else { ro };
    if r <= edge {
        // jede Zacke hat zwei Flächen, das Licht kommt von oben links
        let normal = k * sector + sector / 2.0 + if k as i64 % 2 == 0 { -PI / 2.0 } else { PI / 2.0 };
        let light = -PI / 4.0 - PI / 2.0;
        g = 150.0 + 95.0 * (normal - light).cos();
    }
    [g, g, g]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(px: &[u8]) -> Vec<f32> {
        px.chunks_exact(4).map(|p| (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64) as f32).collect()
    }

    #[test]
    fn every_sample_renders_and_is_not_blank() {
        for k in SAMPLES {
            let px = render(k, 64);
            assert_eq!(px.len(), 64 * 64 * 4, "{k}");
            let g = gray(&px);
            let (lo, hi) = g.iter().fold((255f32, 0f32), |(a, b), &v| (a.min(v), b.max(v)));
            assert!(hi - lo > 100.0, "{k}: contrast {lo}..{hi}");
            assert!(px.chunks_exact(4).all(|p| p[3] == 255), "{k}: opaque");
        }
        assert!(render("nothing", 16).iter().all(|&b| b == 255));
    }

    /// what each picture is made for actually works with the picture tools
    #[test]
    fn samples_suit_their_tool() {
        use crate::imagetrace::{trace_all, Opts, EDGE_HI, EDGE_LO};
        let n = 300usize;
        let o = |center: bool, edges: bool| Opts { w: n, h: n, threshold: 128.0, invert: false, blur: 1, smooth: 1.0, min_area: 20.0, center, edges, edge_lo: EDGE_LO, edge_hi: EDGE_HI };
        // flower: thin dark lines (a few per cent of the picture), centre lines give the strokes
        let fl = gray(&render("flower", n as u32));
        let dark = fl.iter().filter(|&&v| v < 128.0).count() as f64 / fl.len() as f64;
        assert!((0.02..0.2).contains(&dark), "flower dark share {dark}");
        let lines = trace_all(&fl, &o(true, false));
        assert!(lines.len() >= 5, "flower lines {}", lines.len());
        // mug: several colours, edges find its outlines
        let mug = render("mug", n as u32);
        let mut colours: Vec<[u8; 3]> = mug.chunks_exact(4).map(|p| [p[0], p[1], p[2]]).collect();
        colours.sort();
        colours.dedup();
        assert!(colours.len() >= 6);
        assert!(trace_all(&gray(&mug), &o(false, true)).len() >= 4);
        // dome: high in the middle, zero at the corner, smooth (no big jumps)
        let d = gray(&render("dome", n as u32));
        assert!(d[n / 2 * n + n / 2] > 150.0 && d[0] == 0.0);
        // star: the medal is round and the star in it has light and dark faces
        let s = gray(&render("star", n as u32));
        let at = |x: f64, y: f64| s[(y * n as f64) as usize * n + (x * n as f64) as usize];
        assert_eq!(at(0.02, 0.02), 255.0);
        let inner: Vec<f32> = (0..36).map(|i| {
            let a = i as f64 * TAU / 36.0;
            at(0.5 + 0.08 * a.cos(), 0.5 + 0.08 * a.sin())
        }).collect();
        let (lo, hi) = inner.iter().fold((255f32, 0f32), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi - lo > 100.0, "faces {lo}..{hi}");
    }
}
