//! MATERIAL-OBERFLÄCHE UND PLATTEN-BILD IN RUST – vorher tile() in src/materialView.ts und usedImage()/
//! drawStockPreview() in src/stock.ts.
//!
//! Kachel: 512 × 512 Punkte (= 200 mm), weiches Muster aus Sinus-Wellen (kachelbar, alle Perioden gehen in 512 auf)
//! plus Körnung aus einem Zufallszahlen-Strom, der mit der Material-Kennung startet – jedes Material sieht also immer
//! gleich aus. Winkel über Math.sin des Fensters und Zwischenwerte in f32 wie die Float32Array-Felder früher, damit
//! jeder Bildpunkt genau wie früher herauskommt. Platten-Bild: verbrauchte Zellen rot gestreift. Nur Anzeige.
use crate::edcmd::jnum;
use js_sys::{Math, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

const N: usize = 512;
const G: usize = 128;
const M31: f64 = 2147483647.0;

fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}

/// Bildpunkte der Kachel (RGBA, Zeile 0 = oben) für Kennung, Art und Grundfarbe
pub fn tile_pixels(id: &str, kind: &str, base: [f64; 3]) -> Vec<u8> {
    let nf = N as f64;
    let wave = |x: f64, y: f64, fx: f64, fy: f64, ph: f64| {
        Math::sin(((x * fx + y * fy) / nf) * 2.0 * std::f64::consts::PI + ph)
    };
    let mut seed = 0.0f64;
    for ch in id.encode_utf16() {
        seed = (seed * 31.0 + ch as f64) % M31;
    }
    if seed == 0.0 {
        seed = 9973.0;
    }
    let mut rnd = || {
        seed = (seed * 16807.0) % M31;
        seed / M31
    };
    // gebürstet: jede Zeile etwas heller/dunkler (weich, kachelbar über die Zeilen)
    let mut rows = vec![0f32; N];
    for r in rows.iter_mut() {
        *r = (rnd() - 0.5) as f32;
    }
    let mut streak = vec![0f32; N];
    for y in 0..N {
        streak[y] = (0.5 * rows[y] as f64
            + 0.25 * rows[(y + 1) % N] as f64
            + 0.25 * rows[(y + N - 1) % N] as f64) as f32;
    }
    // Flecken (Kork, Granit): Wert je Pixel aus einem groben Raster
    let mut blob = vec![0f32; G * G];
    for b in blob.iter_mut() {
        *b = rnd() as f32;
    }
    let blob_at = |x: usize, y: usize| blob[((y >> 2) % G) * G + ((x >> 2) % G)] as f64;
    let mut out = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let (xf, yf) = (x as f64, y as f64);
            let v: f64 = match kind {
                "wood" | "plywood" => {
                    // Maserung: gestreckte, leicht gewellte Jahresringe
                    let ring = wave(
                        xf,
                        yf,
                        0.0,
                        22.0,
                        0.9 * wave(xf, yf, 2.0, 1.0, 0.0) + 0.35 * wave(xf, yf, 5.0, 3.0, 1.0),
                    );
                    let v = 0.28 * ring * ring.abs()
                        + 0.18 * wave(xf, yf, 1.0, 40.0, 0.5)
                        + 0.06 * (rnd() - 0.5);
                    if kind == "plywood" {
                        v * 0.7
                    } else {
                        v
                    }
                }
                "mdf" => 0.035 * wave(xf, yf, 2.0, 3.0, 0.4) + 0.07 * (rnd() - 0.5),
                "cork" => {
                    let b = blob_at(x, y);
                    (if b > 0.85 {
                        -0.22
                    } else if b < 0.12 {
                        0.12
                    } else {
                        0.0
                    }) + 0.16 * (rnd() - 0.5)
                }
                "stone" => {
                    let b = blob_at(x, y);
                    (if b > 0.8 {
                        0.55
                    } else if b < 0.18 {
                        -0.35
                    } else {
                        0.0
                    }) + 0.2 * (rnd() - 0.5)
                }
                "foam" => {
                    0.05 * wave(xf, yf, 23.0, 37.0, 0.0) * wave(xf, yf, 41.0, 19.0, 2.0)
                        + 0.06 * (rnd() - 0.5)
                }
                "plastic" | "laminate" => 0.02 * wave(xf, yf, 1.0, 2.0, 0.3) + 0.02 * (rnd() - 0.5),
                // gebürstet: feine Längsstriche + leichte Wolken
                "brushed" => {
                    0.11 * streak[y] as f64
                        + 0.03 * (rnd() - 0.5)
                        + 0.03 * wave(xf, yf, 2.0, 1.0, 0.7)
                }
                // eloxiert: samtig matt, ganz leicht gebürstet
                "anodized" => 0.035 * streak[y] as f64 + 0.035 * (rnd() - 0.5),
                "pcb" => 0.05 * wave(xf, yf, 3.0, 2.0, 0.2) + 0.04 * (rnd() - 0.5),
                "leather" => {
                    0.22 * wave(xf, yf, 31.0, 17.0, 0.0) * wave(xf, yf, 13.0, 29.0, 1.0)
                        + 0.18 * (rnd() - 0.5)
                }
                "slate" => {
                    0.16 * wave(xf, yf, 3.0, 1.0, 0.0)
                        + 0.1 * wave(xf, yf, 1.0, 7.0, 2.0)
                        + 0.12 * (rnd() - 0.5)
                }
                "card" => 0.08 * wave(xf, yf, 0.0, 64.0, 0.0) + 0.14 * (rnd() - 0.5),
                // Walzhaut: Wolken + feines Korn
                "metal" => {
                    0.07 * wave(xf, yf, 3.0, 2.0, 0.0) * wave(xf, yf, 1.0, 4.0, 1.3)
                        + 0.05 * (rnd() - 0.5)
                }
                // Acryl: glatt, nur ein weicher, sich wiederholender Glanz
                _ => 0.05 * wave(xf, yf, 1.0, 1.0, 0.8),
            };
            let k = (y * N + x) * 4;
            for ch in 0..3 {
                out[k + ch] = clamp_u8(base[ch] * (1.0 + v));
            }
            out[k + 3] = 255;
        }
    }
    out
}

/// wie das Schreiben in ein Uint8ClampedArray: begrenzen, bei genau ,5 zur geraden Zahl runden, NaN = 0
fn clamp_u8(v: f64) -> u8 {
    if v.is_nan() {
        return 0;
    }
    v.clamp(0.0, 255.0).round_ties_even() as u8
}

fn canvas_with(w: u32, h: u32, px: &[u8]) -> Option<HtmlCanvasElement> {
    let doc = web_sys::window()?.document()?;
    let cv: HtmlCanvasElement = doc.create_element("canvas").ok()?.dyn_into().ok()?;
    cv.set_width(w);
    cv.set_height(h);
    let ctx: CanvasRenderingContext2d = cv.get_context("2d").ok()??.dyn_into().ok()?;
    let img = ImageData::new_with_u8_clamped_array_and_sh(Clamped(px), w, h).ok()?;
    ctx.put_image_data(&img, 0.0, 0.0).ok()?;
    Some(cv)
}

/// Oberflächen-Kachel eines Materials ({ id, kind, base: [r, g, b] }) als Fläche 512 × 512; undefined = ging nicht
#[wasm_bindgen]
pub fn material_tile(m: &JsValue) -> JsValue {
    let id = get(m, "id").as_string().unwrap_or_default();
    let kind = get(m, "kind").as_string().unwrap_or_default();
    let b = get(m, "base");
    let c = |i: u32| jnum(&Reflect::get_u32(&b, i).unwrap_or(JsValue::UNDEFINED));
    let px = tile_pixels(&id, &kind, [c(0), c(1), c(2)]);
    canvas_with(N as u32, N as u32, &px).map_or(JsValue::UNDEFINED, Into::into)
}

/// Bildpunkte der verbrauchten Fläche: cols × rows, Bild-Zeile 0 = oben (Platten-Zeile 0 = unten)
pub fn used_pixels(cols: usize, rows: usize, used: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; cols * rows * 4];
    for r in 0..rows {
        let y_img = rows - 1 - r;
        for c in 0..cols {
            if used.get(r * cols + c).copied().unwrap_or(0) == 0 {
                continue;
            }
            let o = (y_img * cols + c) * 4;
            let stripe = (c + r) % 8 < 3;
            out[o] = 255;
            out[o + 1] = 90;
            out[o + 2] = 60;
            out[o + 3] = if stripe { 120 } else { 50 };
        }
    }
    out
}

/// Verbrauchte Fläche der Material-Platte als kleines Bild (eine Zelle = ein Bildpunkt); undefined = ging nicht
#[wasm_bindgen]
pub fn stock_used_image(cols: u32, rows: u32, used: &[u8]) -> JsValue {
    let (c, r) = (cols.max(1), rows.max(1));
    canvas_with(c, r, &used_pixels(c as usize, r as usize, used))
        .map_or(JsValue::UNDEFINED, Into::into)
}

/// Kleine Vorschau der Platte (Abfrage beim Start): Hintergrund, Platte, verbrauchte Fläche, Rand.
/// img = Bild aus stock_used_image
#[wasm_bindgen]
pub fn stock_preview(
    canvas: &HtmlCanvasElement,
    w: f64,
    h: f64,
    cell: f64,
    cols: f64,
    rows: f64,
    img: &HtmlCanvasElement,
) {
    let Some(ctx) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let (cw, ch) = (canvas.width() as f64, canvas.height() as f64);
    let k = Math::min(cw / w, ch / h);
    let (pw, ph) = (w * k, h * k);
    let (ox, oy) = ((cw - pw) / 2.0, (ch - ph) / 2.0);
    ctx.set_fill_style_str("#16161c");
    ctx.fill_rect(0.0, 0.0, cw, ch);
    ctx.set_fill_style_str("#24242c");
    ctx.fill_rect(ox, oy, pw, ph);
    ctx.set_image_smoothing_enabled(false);
    let _ = ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        img,
        0.0,
        0.0,
        cols,
        rows,
        ox,
        oy + ph - rows * cell * k,
        cols * cell * k,
        rows * cell * k,
    );
    ctx.set_stroke_style_str("#ffb020");
    ctx.stroke_rect(ox + 0.5, oy + 0.5, pw - 1.0, ph - 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamps_like_uint8_clamped_array() {
        assert_eq!(clamp_u8(-3.0), 0);
        assert_eq!(clamp_u8(300.0), 255);
        assert_eq!(clamp_u8(2.5), 2);
        assert_eq!(clamp_u8(3.5), 4);
        assert_eq!(clamp_u8(f64::NAN), 0);
    }
    #[test]
    fn used_rows_are_flipped() {
        let px = used_pixels(2, 2, &[1, 0, 0, 0]);
        assert_eq!(&px[8..12], &[255, 90, 60, 120]);
        assert_eq!(px[3], 0);
    }
}
