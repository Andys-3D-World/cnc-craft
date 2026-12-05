//! BILDGRAVUR – DER REST AUS DEM FENSTER: Graustufen aus RGBA, „Automatisch verbessern“ und die Kennzahlen vorher/nachher.
//! Wie toGray(), autoAdjust() und stats() in src/raster/dither.ts bisher, Zahl für Zahl (tests/imgRasterRust.test.ts
//! vergleicht mit der früheren TypeScript-Rechnung). Die Bildkurven-Tabelle kommt aus imgraster::curve_lut.

use crate::jsmath::{js_round, to_fixed};

/// RGBA → Grau 0…1 (durchsichtig = weiß, also kein Laser)
pub fn to_gray(rgba: &[u8]) -> Vec<f32> {
    rgba.chunks_exact(4)
        .map(|p| {
            let a = p[3] as f64 / 255.0;
            let y = (0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64) / 255.0;
            (y * a + (1.0 - a)) as f32
        })
        .collect()
}

/// Werte für „Automatisch verbessern“ (strong = kräftig): Schwarzpunkt, Weißpunkt, Gamma, lokaler Kontrast
pub struct Auto {
    pub black: f64,
    pub white: f64,
    pub gamma: f64,
    pub local: f64,
}

fn fixed(v: f64, d: usize) -> f64 {
    to_fixed(v, d).parse().unwrap_or(v)
}

pub fn auto_adjust(g: &[f32], strong: bool) -> Auto {
    let mut hist = [0u32; 256];
    for &v in g {
        let k = js_round(v as f64 * 255.0);
        if k.is_nan() {
            continue; // wie im Fenster: hist[NaN]++ zählt nichts
        }
        hist[(if k > 0.0 { k } else { 0.0 }).min(255.0) as usize] += 1;
    }
    let n = g.len() as f64;
    let pct = |p: f64| {
        let (mut c, want) = (0.0, p * n);
        for (i, &h) in hist.iter().enumerate() {
            c += h as f64;
            if c >= want {
                return i as f64 / 255.0;
            }
        }
        1.0
    };
    // kräftig: mehr abschneiden (ganz dunkle/helle Ränder des Histogramms), behutsam: fast nichts
    let (mut black, mut white) = (pct(if strong { 0.012 } else { 0.005 }), pct(if strong { 0.992 } else { 0.997 }));
    if white - black < 0.1 {
        black = 0.0;
        white = 1.0;
    }
    let m = 0.95f64.min(0.05f64.max((pct(0.5) - black) / 0.02f64.max(white - black)));
    // Mittelton auf etwa 0,55 bringen (eine Laser-Gravur wirkt sonst schnell zu dunkel)
    let gamma = 2.2f64.min(0.5f64.max(libm::log(m) / libm::log(0.55)));
    // flache Bilder (wenig Streuung) bekommen mehr lokalen Kontrast
    let (mut s, mut s2) = (0.0f64, 0.0f64);
    for &v in g {
        let v = v as f64;
        s += v;
        s2 += v * v;
    }
    let sd = (0f64.max(s2 / n - (s / n).powi(2))).sqrt();
    let flat = 1f64.min(0f64.max((0.25 - sd) / 0.15));
    let local = js_round(if strong { 35.0 + 25.0 * flat } else { 15.0 + 15.0 * flat });
    Auto {
        black: fixed(black, 3),
        white: fixed(white, 3),
        gamma: fixed(gamma, 2),
        local,
    }
}

/// Kennzahlen für die Bewertung vorher/nachher: Mittel, Streuung, Detail (mittlerer Unterschied zum Nachbarn), Anteil ganz schwarz/weiß
pub fn stats(g: &[f32], w: usize, h: usize) -> [f64; 4] {
    let (mut s, mut s2, mut clip, mut grad) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for &v in g {
        let v = v as f64;
        s += v;
        s2 += v * v;
        if v < 0.02 || v > 0.98 {
            clip += 1.0;
        }
    }
    if w * h <= g.len() {
        for y in 0..h.saturating_sub(1) {
            for x in 0..w.saturating_sub(1) {
                let i = y * w + x;
                grad += (g[i + 1] as f64 - g[i] as f64).abs() + (g[i + w] as f64 - g[i] as f64).abs();
            }
        }
    }
    let n = g.len() as f64;
    let mean = s / n;
    let cells = (w.saturating_sub(1) * h.saturating_sub(1)).max(1) as f64;
    [mean, (0f64.max(s2 / n - mean * mean)).sqrt(), grad / cells, clip / n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gray_weights_and_transparent_is_white() {
        let g = to_gray(&[255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!(g, vec![0.299f32, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn auto_spreads_a_dull_image_and_leaves_a_flat_one_alone() {
        // dumpfes Bild 0,3 … 0,7
        let g: Vec<f32> = (0..1000).map(|i| (0.3 + 0.4 * (i as f64 / 999.0)) as f32).collect();
        let a = auto_adjust(&g, false);
        assert!(
            a.black > 0.29 && a.black < 0.31 && a.white > 0.69 && a.white < 0.71,
            "{} {}",
            a.black,
            a.white
        );
        assert!(a.gamma >= 0.5 && a.gamma <= 2.2);
        // Streuung 0,4/√12 ≈ 0,115 → flach zu 0,897 → 15 + 13,45 → 28
        assert_eq!(a.local, 28.0);
        // einfarbig: Spreizung unmöglich → 0 … 1
        let f = vec![0.5f32; 100];
        let b = auto_adjust(&f, true);
        assert_eq!((b.black, b.white), (0.0, 1.0));
        assert_eq!(b.local, 60.0);
    }

    #[test]
    fn stats_of_a_checkerboard() {
        let g: Vec<f32> = (0..16).map(|i| if (i % 4 + i / 4) % 2 == 0 { 0.0 } else { 1.0 }).collect();
        let s = stats(&g, 4, 4);
        assert_eq!(s, [0.5, 0.5, 2.0, 1.0]);
    }
}
