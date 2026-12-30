//! BILDGRAVUR – DER REST AUS DEM FENSTER: Graustufen aus RGBA, „Automatisch verbessern“ und die Kennzahlen vorher/nachher.
//! Wie toGray(), autoAdjust() und stats() in src/raster/dither.ts bisher, Zahl für Zahl (tests/imgRasterRust.test.ts
//! vergleicht mit der früheren TypeScript-Rechnung). Die Bildkurven-Tabelle kommt aus imgraster::curve_lut.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{js_round, to_fixed};
use serde_json::{json, Value};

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
    pub contrast: f64,
    pub sharpen: f64,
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
        contrast: if strong { 5.0 } else { 0.0 },
        sharpen: if strong { 35.0 } else { 20.0 },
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

// ---------------------------------------------------------------------
// Bild als Form (früher in src/raster/imageShape.ts): Größe, Raster, Ausschnitte; Vorschau-Punkte (burnImage.ts)
// ---------------------------------------------------------------------

/// Ecken einer Bild-Form: unten links, unten rechts, oben rechts, oben links (Welt-Pixel)
pub fn corners(a: &Value) -> Option<[[f64; 2]; 4]> {
    let p = a.get("points")?.as_array()?;
    let mut out = [[0.0; 2]; 4];
    for (k, o) in out.iter_mut().enumerate() {
        let q = p.get(k)?;
        *o = [q.get("x")?.as_f64()?, q.get("y")?.as_f64()?];
    }
    Some(out)
}
const MM_TO_PIXEL: f64 = 2.0;
/// höchstens so viele Raster-Punkte (sonst wird der Linienabstand für die Rechnung gröber)
pub const MAX_CELLS: f64 = 12_000_000.0;

/// Größe in mm (Breite = Kante unten, Höhe = Kante links)
pub fn size_mm(p: &[[f64; 2]; 4]) -> (f64, f64) {
    (hypot2(p[1][0] - p[0][0], p[1][1] - p[0][1]) / MM_TO_PIXEL, hypot2(p[3][0] - p[0][0], p[3][1] - p[0][1]) / MM_TO_PIXEL)
}
/// Raster-Größe in Punkten und Linienabstand; zu groß → gröber
pub fn grid_size(p: &[[f64; 2]; 4], interval: f64) -> (f64, f64, f64) {
    let (w, h) = size_mm(p);
    let mut step = mx(0.02, interval);
    while (w / step) * (h / step) > MAX_CELLS && step.is_finite() {
        step *= 1.25;
    }
    (mx(1.0, js_round(w / step)), mx(1.0, js_round(h / step)), step)
}
/// Welt-Punkt → Bild-Anteile (u nach rechts, v nach oben)
pub fn to_uv(p: &[[f64; 2]; 4], x: f64, y: f64) -> (f64, f64) {
    let (ax, ay) = (p[1][0] - p[0][0], p[1][1] - p[0][1]);
    let (bx, by) = (p[3][0] - p[0][0], p[3][1] - p[0][1]);
    let det = ax * by - ay * bx;
    let det = if det == 0.0 || det.is_nan() { 1e-12 } else { det };
    let (dx, dy) = (x - p[0][0], y - p[0][1]);
    ((dx * by - dy * bx) / det, (ax * dy - ay * dx) / det)
}
fn cuts(list: Vec<f64>) -> Vec<f64> {
    let mut v: Vec<f64> = list.into_iter().filter(|u| *u > 0.01 && *u < 0.99).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v.insert(0, 0.0);
    v.push(1.0);
    v
}
/// Aufträge als JSON { op, … } (src/raster/imageShape.ts): size | grid | uv | crop | cuts | piece | load | place
pub fn geo(a: &Value) -> Result<Value, String> {
    let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or(format!("img_geo: {k}"));
    let nums = |k: &str| -> Vec<f64> { a.get(k).and_then(|v| v.as_array()).map(|l| l.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default() };
    let pts = || corners(a).ok_or("img_geo: points".to_string());
    let xy = |v: &Value| Some((v.get("x")?.as_f64()?, v.get("y")?.as_f64()?));
    Ok(match a.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "size" => {
            let (w, h) = size_mm(&pts()?);
            json!({ "w": w, "h": h })
        }
        "grid" => {
            let (gw, gh, step) = grid_size(&pts()?, num("interval")?);
            json!({ "gw": gw, "gh": gh, "step": step })
        }
        "uv" => {
            let p = pts()?;
            let list = a.get("q").and_then(|v| v.as_array()).ok_or("img_geo: q")?;
            let mut out = Vec::with_capacity(list.len());
            for q in list {
                let (x, y) = xy(q).ok_or("img_geo: q")?;
                let (u, v) = to_uv(&p, x, y);
                out.push(json!({ "u": u, "v": v }));
            }
            json!(out)
        }
        // Rahmen (Welt-Pixel) → Ausschnitt in Anteilen; null = vom Bild liegt dort nichts
        "crop" => {
            let p = pts()?;
            let (au, av) = to_uv(&p, num("minX")?, num("minY")?);
            let (bu, bv) = to_uv(&p, num("maxX")?, num("maxY")?);
            let cl = |v: f64| mx(0.0, mn(1.0, v));
            let (u0, u1, v0, v1) = (cl(mn(au, bu)), cl(mx(au, bu)), cl(mn(av, bv)), cl(mx(av, bv)));
            if u1 - u0 < 1e-4 || v1 - v0 < 1e-4 {
                Value::Null
            } else {
                json!({ "u0": u0, "u1": u1, "v0": v0, "v1": v1 })
            }
        }
        "cuts" => json!({ "us": cuts(nums("u")), "vs": cuts(nums("v")) }),
        // Ausschnitt u0…u1 × v0…v1 eines W × H großen Bilds: Ecken der neuen Form, Stelle im Bild, Maske in Anteilen des Stücks
        "piece" => {
            let p = pts()?;
            let (u0, u1, v0, v1, w, h) = (num("u0")?, num("u1")?, num("v0")?, num("v1")?, num("W")?, num("H")?);
            let at = |u: f64, v: f64| {
                json!({ "x": p[0][0] + u * (p[1][0] - p[0][0]) + v * (p[3][0] - p[0][0]), "y": p[0][1] + u * (p[1][1] - p[0][1]) + v * (p[3][1] - p[0][1]) })
            };
            let (sx, ex) = (js_round(u0 * w), js_round(u1 * w));
            let (sy, ey) = (js_round((1.0 - v1) * h), js_round((1.0 - v0) * h));
            let mut out = json!({ "points": [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)], "sx": sx, "sy": sy, "pw": mx(1.0, ex - sx), "ph": mx(1.0, ey - sy) });
            if let Some(mask) = a.get("mask").and_then(|v| v.as_array()) {
                let mut m = vec![];
                for r in mask {
                    let mut ring = vec![];
                    for q in r.as_array().ok_or("img_geo: mask")? {
                        let g = |k: &str| q.get(k).and_then(|v| v.as_f64()).ok_or("img_geo: mask");
                        ring.push(json!({ "u": (g("u")? - u0) / (u1 - u0), "v": (g("v")? - v0) / (v1 - v0) }));
                    }
                    m.push(Value::Array(ring));
                }
                out["mask"] = Value::Array(m);
            }
            out
        }
        // geladenes Bild verkleinern: SVG immer auf 1600 Punkte (keine feste Größe), sonst höchstens maxPx
        "load" => {
            let (w, h) = (num("w")?, num("h")?);
            let svg = a.get("svg").and_then(|v| v.as_bool()).unwrap_or(false);
            let k = if svg { 1600.0 / mx(1.0, mx(w, h)) } else { mn(1.0, num("maxPx")? / mx(w, h)) };
            json!({ "pw": mx(1.0, js_round(w * k)), "ph": mx(1.0, js_round(h * k)) })
        }
        // neue Bild-Form: Ecken in Welt-Pixeln (Breite in mm, unten links bei x0/y0 mm)
        "place" => {
            let (wmm, pw, ph, x0, y0) = (num("widthMm")?, num("pw")?, num("ph")?, num("x0")?, num("y0")?);
            let (w, h, x, y) = (wmm * MM_TO_PIXEL, (wmm * ph / pw) * MM_TO_PIXEL, x0 * MM_TO_PIXEL, y0 * MM_TO_PIXEL);
            json!([{ "x": x, "y": y }, { "x": x + w, "y": y }, { "x": x + w, "y": y + h }, { "x": x, "y": y + h }])
        }
        _ => return Err("img_geo: op".into()),
    })
}

/// wie eine Zuweisung in ein Uint8ClampedArray: runden (Mitte zur geraden Zahl), 0…255, NaN = 0
fn clamp8(v: f64) -> u8 {
    if v.is_nan() {
        0
    } else {
        v.clamp(0.0, 255.0).round_ties_even() as u8
    }
}
/// Vorschau-Pixel (RGBA): gebrannt = dunkelbraun, frei = helles Holz. Mit tint: die Farbe, so deckend wie gebrannt
pub fn pixels(burn: &[f32], tint: Option<[f64; 3]>) -> Vec<u8> {
    const L: [f64; 3] = [236.0, 222.0, 196.0];
    const D: [f64; 3] = [52.0, 36.0, 26.0];
    let mut out = Vec::with_capacity(burn.len() * 4);
    match tint {
        None => {
            for &b in burn {
                let b = b as f64;
                let c = |k: usize| clamp8(L[k] + (D[k] - L[k]) * b);
                out.extend_from_slice(&[c(0), c(1), c(2), 255]);
            }
        }
        Some(t) => {
            let c = t.map(clamp8);
            for &b in burn {
                out.extend_from_slice(&[c[0], c[1], c[2], clamp8(js_round(b as f64 * 240.0))]);
            }
        }
    }
    out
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

    #[test]
    fn image_grid_crop_and_piece_worked_by_hand() {
        // 40 × 30 mm, unten links bei 10/20 mm
        let sq = json!([{ "x": 20, "y": 40 }, { "x": 100, "y": 40 }, { "x": 100, "y": 100 }, { "x": 20, "y": 100 }]);
        let run = |mut j: Value| {
            j["points"] = sq.clone();
            geo(&j).unwrap()
        };
        assert_eq!(run(json!({ "op": "size" })), json!({ "w": 40.0, "h": 30.0 }));
        assert_eq!(run(json!({ "op": "grid", "interval": 0.1 })), json!({ "gw": 400.0, "gh": 300.0, "step": 0.1 }));
        // 0,001 wird 0,02 → 3 Mio. Punkte; zu viele Punkte werden gröber
        assert_eq!(run(json!({ "op": "grid", "interval": 0.001 }))["step"], json!(0.02));
        let big = json!({ "op": "grid", "interval": 0.1, "points": [{ "x": 0, "y": 0 }, { "x": 2000, "y": 0 }, { "x": 2000, "y": 2000 }, { "x": 0, "y": 2000 }] });
        assert_eq!(geo(&big).unwrap()["step"], json!(0.1 * 1.25 * 1.25 * 1.25 * 1.25 * 1.25));
        assert_eq!(run(json!({ "op": "uv", "q": [{ "x": 60, "y": 55 }] })), json!([{ "u": 0.5, "v": 0.25 }]));
        assert_eq!(run(json!({ "op": "crop", "minX": 0, "minY": 0, "maxX": 60, "maxY": 70 })), json!({ "u0": 0.0, "u1": 0.5, "v0": 0.0, "v1": 0.5 }));
        assert_eq!(run(json!({ "op": "crop", "minX": 200, "minY": 0, "maxX": 300, "maxY": 70 })), Value::Null);
        assert_eq!(run(json!({ "op": "cuts", "u": [0.7, 0.3, 0.995], "v": [] })), json!({ "us": [0.0, 0.3, 0.7, 1.0], "vs": [0.0, 1.0] }));
        let p = run(json!({ "op": "piece", "u0": 0.5, "u1": 1, "v0": 0, "v1": 0.5, "W": 800, "H": 600, "mask": [[{ "u": 0.75, "v": 0.25 }]] }));
        assert_eq!(p["points"], json!([{ "x": 60.0, "y": 40.0 }, { "x": 100.0, "y": 40.0 }, { "x": 100.0, "y": 70.0 }, { "x": 60.0, "y": 70.0 }]));
        assert_eq!((&p["sx"], &p["sy"], &p["pw"], &p["ph"]), (&json!(400.0), &json!(300.0), &json!(400.0), &json!(300.0)));
        assert_eq!(p["mask"], json!([[{ "u": 0.5, "v": 0.5 }]]));
        assert_eq!(geo(&json!({ "op": "load", "w": 3200, "h": 1600, "maxPx": 1600 })).unwrap(), json!({ "pw": 1600.0, "ph": 800.0 }));
        assert!(geo(&json!({ "op": "grid", "points": [] })).is_err());
    }

    #[test]
    fn preview_pixels() {
        assert_eq!(pixels(&[0.0, 1.0, 0.5], None), [236, 222, 196, 255, 52, 36, 26, 255, 144, 129, 111, 255]);
        assert_eq!(pixels(&[0.0, 1.0, 0.5], Some([10.0, 20.0, 300.0])), [10, 20, 255, 0, 10, 20, 255, 240, 10, 20, 255, 120]);
        // wie im Fenster: die Mitte geht zur geraden Zahl, NaN wird 0
        assert_eq!([clamp8(0.5), clamp8(1.5), clamp8(2.5), clamp8(f64::NAN), clamp8(-3.0), clamp8(300.0)], [0, 2, 2, 0, 0, 255]);
    }
}
