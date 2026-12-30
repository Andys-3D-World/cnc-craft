//! BILDGRAVUR IM G-CODE des Probestücks – wie laserJob() in src/laserJob.ts mit processed() aus src/raster/imageShape.ts:
//! Quellbild in Graustufen, Raster-Größe (img_geo „grid“), Rastern in Rust (imgraster.rs, wie rasterNow), dann die
//! Bildpunkte als Rohdaten für lasergcode::generate (laserBody).
//!
//! Was in der App die Zeichenfläche des Browsers macht, geht hier nur, wo das Ergebnis genau feststeht:
//! - Quellbild: nur PNG mit 8 Bit, ganz deckend und ohne Farbprofil (iCCP, gAMA/cHRM ohne sRGB) und ohne Drehung in
//!   eXIf – dann liefert jeder richtige PNG-Leser dieselben Punkte wie `drawImage` + `getImageData` im Fenster. So
//!   speichert die App Bilder bis 1 Million Punkte. JPEG (größere Bilder) entschlüsselt jeder Browser etwas anders,
//!   durchsichtige Punkte mischt die Zeichenfläche mit eigener Rundung auf Weiß – diese liest `near` so nah wie möglich.
//! - Bildmaske: füllt in der App die Zeichenfläche mit Kantenglättung (burnImage.ts) – hier zählt die Punkt-Mitte.
use crate::{imgextra, imgraster, imgscan, jobtext};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Graustufen eines Quellbilds (sourceGray)
pub struct Source {
    gray: Vec<f32>,
    w: usize,
    h: usize,
}

/// Quellbilder der Bild-Formen, nach `img.src` (wie `sources` in imageShape.ts)
pub type Sources = HashMap<String, Source>;

/// Warum ein Bild hier nicht geht (nur für Tests und Meldungen)
#[derive(Debug, PartialEq)]
pub enum Why {
    NotPng,
    Broken,
    Depth,
    ColorProfile,
    Turned,
    SeeThrough,
}

const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Chunks einer PNG-Datei: (Art, Daten)
fn chunks(b: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
    if !b.starts_with(PNG_HEAD) {
        return None;
    }
    let mut out = vec![];
    let mut i = PNG_HEAD.len();
    while i + 8 <= b.len() {
        let n = u32::from_be_bytes(b[i..i + 4].try_into().ok()?) as usize;
        let kind = &b[i + 4..i + 8];
        let data = b.get(i + 8..i + 8 + n)?;
        out.push((kind, data));
        if kind == b"IEND" {
            break;
        }
        i += 12 + n;
    }
    Some(out)
}

/// Dreht die eXIf-Angabe das Bild (Orientation ≠ 1)? Der Browser würde es gedreht zeichnen
fn exif_turns(e: &[u8]) -> bool {
    let le = match e.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return false,
    };
    let u16_at = |i: usize| e.get(i..i + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |i: usize| e.get(i..i + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) });
    let Some(ifd) = u32_at(4).map(|v| v as usize) else { return true };
    let Some(n) = u16_at(ifd) else { return true };
    (0..n as usize).any(|k| {
        let at = ifd + 2 + k * 12;
        u16_at(at) == Some(0x0112) && u16_at(at + 8).is_some_and(|v| v != 1)
    })
}

/// Quellbild aus der Daten-URL lesen: genau wie das Fenster, wo das feststeht (exact), sonst so nah wie möglich (near)
pub fn decode(src: &str) -> Result<Source, Why> {
    match exact(src) {
        Err(Why::NotPng | Why::Depth | Why::ColorProfile | Why::Turned | Why::SeeThrough) => near(src),
        r => r,
    }
}

/// LOOSE (Andreas 15.12.2026: Bildgravur soll auch mit JPEG gehen): Bilder, die nur der Browser genau so liest – JPEG,
/// 16 Bit, Farbprofil, gedreht, durchsichtig. Wie sourceGray: Drehung aus EXIF anwenden, auf Weiß legen, Graustufen.
/// JPEG-Leser runden einzelne Punkte etwas anders als der Browser, ein Farbprofil wird nicht umgerechnet
fn near(src: &str) -> Result<Source, Why> {
    use image::ImageDecoder;
    let (head, data) = src.split_once(',').ok_or(Why::Broken)?;
    if !head.starts_with("data:image/") || !head.ends_with(";base64") {
        return Err(Why::Broken);
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| Why::Broken)?;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|_| Why::Broken)?.into_decoder().map_err(|_| Why::Broken)?;
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).map_err(|_| Why::Broken)?;
    img.apply_orientation(turn);
    let mut px = img.to_rgba8();
    for p in px.pixels_mut() {
        let a = p.0[3] as f32 / 255.0;
        for c in 0..3 {
            p.0[c] = (p.0[c] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        }
        p.0[3] = 255;
    }
    let (w, h) = (px.width() as usize, px.height() as usize);
    if w == 0 || h == 0 {
        return Err(Why::Broken);
    }
    Ok(Source { gray: imgextra::to_gray(px.as_raw()), w, h })
}

/// Bildmaske wie maskBurn (burnImage.ts): Punkte außerhalb der Konturen (Gerade/Ungerade) löschen. Die Zeichenfläche
/// des Browsers glättet die Kante und löscht unter 50 % Deckung – hier zählt die Mitte des Punkts (LOOSE an der Kante)
fn mask_burn(burn: &mut [f32], gw: usize, gh: usize, rings: &[Vec<(f64, f64)>]) {
    let edges: Vec<(f64, f64, f64, f64)> = rings
        .iter()
        .flat_map(|r| {
            let n = r.len();
            let at = move |i: usize| (r[i].0 * gw as f64, (1.0 - r[i].1) * gh as f64);
            (0..n).map(move |i| {
                let ((ax, ay), (bx, by)) = (at(i), at((i + n - 1) % n));
                (ax, ay, bx, by)
            })
        })
        .collect();
    let mut cross: Vec<f64> = Vec::new();
    for (y, row) in burn.chunks_exact_mut(gw.max(1)).take(gh).enumerate() {
        // Wo die Konturen diese Zeile kreuzen, ist für alle Punkte der Zeile gleich. Innen ist, wer eine ungerade Zahl davon rechts hat
        let py = y as f64 + 0.5;
        cross.clear();
        cross.extend(edges.iter().filter(|e| (e.1 > py) != (e.3 > py)).map(|&(ax, ay, bx, by)| (bx - ax) * (py - ay) / (by - ay) + ax));
        cross.sort_by(f64::total_cmp);
        let mut k = 0;
        for (x, v) in row.iter_mut().enumerate() {
            let px = x as f64 + 0.5;
            while k < cross.len() && cross[k] <= px {
                k += 1;
            }
            if (cross.len() - k) % 2 == 0 {
                *v = 0.0;
            }
        }
    }
}

fn rings_of(m: &Value) -> Vec<Vec<(f64, f64)>> {
    m.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|r| r.as_array())
                .map(|r| r.iter().filter_map(|q| Some((q.get("u")?.as_f64()?, q.get("v")?.as_f64()?))).collect::<Vec<_>>())
                .filter(|r| r.len() >= 3)
                .collect()
        })
        .unwrap_or_default()
}

/// Quellbild aus der Daten-URL lesen – nur, wenn das Ergebnis dem des Fensters genau gleicht (siehe oben)
fn exact(src: &str) -> Result<Source, Why> {
    let data = src.strip_prefix("data:image/png;base64,").ok_or(Why::NotPng)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| Why::Broken)?;
    let list = chunks(&bytes).ok_or(Why::Broken)?;
    let ihdr = list.iter().find(|(k, _)| *k == b"IHDR").map(|(_, d)| *d).filter(|d| d.len() >= 13).ok_or(Why::Broken)?;
    // nur 8 Bit (Paletten auch kleiner): wie der Browser 16 Bit kürzt oder 1–4 Bit Grau streckt, steht nicht fest
    if ihdr[8] != 8 && !(ihdr[9] == 3 && ihdr[8] < 8) {
        return Err(Why::Depth);
    }
    let has = |k: &[u8]| list.iter().any(|(c, _)| *c == k);
    if has(b"iCCP") || ((has(b"gAMA") || has(b"cHRM")) && !has(b"sRGB")) {
        return Err(Why::ColorProfile);
    }
    if list.iter().any(|(c, d)| *c == b"eXIf" && exif_turns(d)) {
        return Err(Why::Turned);
    }
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).map_err(|_| Why::Broken)?.to_rgba8();
    if img.pixels().any(|p| p.0[3] != 255) {
        return Err(Why::SeeThrough);
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    Ok(Source { gray: imgextra::to_gray(img.as_raw()), w, h })
}

/// Kann das Probestück diese Bild-Form genau wie die App gravieren? Liest dabei das Quellbild (einmal je `src`)
pub fn check(s: &Value, sources: &mut Sources) -> Result<(), Why> {
    let img = s.get("img").ok_or(Why::Broken)?;
    if !img.get("raster").is_some_and(Value::is_object) {
        return Err(Why::Broken);
    }
    let src = img.get("src").and_then(Value::as_str).ok_or(Why::NotPng)?;
    if !sources.contains_key(src) {
        sources.insert(src.to_string(), decode(src)?);
    }
    Ok(())
}

fn num(v: Option<&Value>) -> bool {
    v.and_then(Value::as_f64).is_some_and(f64::is_finite)
}
fn size(v: f64) -> bool {
    v.is_finite() && v.fract() == 0.0 && v > 0.0
}

/// rasterJob in rasterRust.ts: der Auftrag für imgraster, None = so nicht übertragbar
fn raster_job(sw: f64, sh: f64, gw: f64, gh: f64, a: &Value, r: &Value, bg_tol: Option<&Value>) -> Option<Value> {
    if ![sw, sh, gw, gh].into_iter().all(size) {
        return None;
    }
    if !["black", "white", "gamma", "brightness", "contrast", "sharpen", "denoise"].iter().all(|k| num(a.get(*k))) {
        return None;
    }
    if a.get("local").is_some_and(|l| !num(Some(l))) {
        return None;
    }
    let curve_ok = |c: &Value| c.as_array().is_some_and(|l| l.iter().all(|p| p.as_array().is_some_and(|p| p.len() >= 2 && p.iter().all(|v| num(Some(v))))));
    if a.get("curve").is_some_and(|c| !curve_ok(c)) {
        return None;
    }
    let method = r.get("method").map_or("undefined".to_string(), jobtext::js_string);
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_lowercase()) || !["threshold", "cell", "angle"].iter().all(|k| num(r.get(*k))) {
        return None;
    }
    if bg_tol.is_some_and(|t| !num(Some(t))) {
        return None;
    }
    let mut adjust = Map::new();
    for k in ["black", "white", "gamma", "brightness", "contrast", "sharpen", "denoise"] {
        adjust.insert(k.into(), a[k].clone());
    }
    adjust.insert("invert".into(), json!(crate::gcode::truthy(a.get("invert"))));
    for k in ["local", "curve"] {
        if let Some(v) = a.get(k) {
            adjust.insert(k.into(), v.clone());
        }
    }
    let mut raster = Map::new();
    for k in ["method", "threshold", "cell", "angle"] {
        if let Some(v) = r.get(k) {
            raster.insert(k.into(), v.clone());
        }
    }
    let mut job = json!({ "sw": sw, "sh": sh, "gw": gw, "gh": gh, "adjust": adjust, "raster": raster });
    if let Some(t) = bg_tol {
        job["bgTol"] = t.clone();
    }
    Some(job)
}

/// Eine Bild-Form für laser_job: die Form mit den Maßen des Rasters statt des Bildes, und ihre Bildpunkte – ein Eintrag je
/// Durchgang. `layer` = Ebene der Form: Nimmt das Bild ihre Füll-Einstellungen (imgscan.rs), gelten deren Linienabstand und
/// Winkel, und „über Kreuz“ macht zwei Durchgänge. Err = Text wie die Meldung der App (der G-Code fehlt dann)
pub fn prepare(s: &Value, layer: Option<&Value>, sources: &Sources) -> Result<Option<Vec<(Value, Vec<u8>)>>, String> {
    let img = &s["img"];
    let Some(src) = img.get("src").and_then(Value::as_str).and_then(|k| sources.get(k)) else { return Ok(None) };
    let quad = imgextra::corners(s);
    let fill = imgscan::fill_of(img, layer).zip(quad);
    let interval = fill.map_or(img.get("interval").cloned().unwrap_or(Value::Null), |(f, q)| json!(imgscan::step_for(&q, &f)));
    // Raster-Größe (img_geo „grid“); keine Antwort = kein Bild (wie ein Bild, das noch lädt)
    let grid = crate::gcode::js_roundtrip(json!({ "op": "grid", "points": s.get("points"), "interval": interval }));
    let Ok(g) = imgextra::geo(&grid) else { return Ok(None) };
    let (gw, gh) = (g["gw"].as_f64().unwrap_or(f64::NAN), g["gh"].as_f64().unwrap_or(f64::NAN));
    let no_adjust = json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false });
    let adjust = img.get("adjust").filter(|a| crate::gcode::truthy(Some(a))).unwrap_or(&no_adjust);
    let bg = img.get("bg").filter(|b| crate::gcode::truthy(b.get("on"))).map(|b| b.get("tol").unwrap_or(&Value::Null));
    let job = raster_job(src.w as f64, src.h as f64, gw, gh, adjust, &img["raster"], bg)
        .ok_or("job failed: Error: image engraving: the settings are not usable")?;
    let fail = "job failed: Error: image engraving: no answer from Rust (WebAssembly)";
    // wie JSON im Fenster: ganze Zahlen ohne „.0“ (imgraster liest die Größen als ganze Zahlen)
    let job = crate::gcode::js_roundtrip(json!({ "op": "run", "job": job }));
    let mask = img.get("mask").filter(|m| m.as_array().is_some_and(|l| !l.is_empty())).map(rings_of);
    let Some((f, q)) = fill else {
        return plain(s, &job, src, mask.as_deref(), gw, gh).map(|p| Some(vec![p])).map_err(|_| fail.to_string());
    };
    let step = interval.as_f64().unwrap_or(f64::NAN);
    let mut tones: Option<(imgraster::Job, Vec<f32>)> = None;
    let mut out = vec![];
    for a in imgscan::angles(&f) {
        let Some(t) = imgscan::turn(&q, step, a) else {
            out.push(plain(s, &job, src, mask.as_deref(), gw, gh).map_err(|_| fail.to_string())?);
            continue;
        };
        if tones.is_none() {
            let j: imgraster::Job = serde_json::from_value(job["job"].clone()).map_err(|_| fail.to_string())?;
            let g = imgraster::tones(&src.gray, &j).map_err(|_| fail.to_string())?;
            tones = Some((j, g));
        }
        let Some((j, g)) = &tones else { continue };
        let raster = imgraster::Raster { angle: imgscan::pattern_angle(&q, &t, j.raster.angle), ..j.raster.clone() };
        let mut burn = imgraster::rasterize(&imgscan::turned(g, j.gw, j.gh, &q, &t), t.gw, t.gh, &raster);
        // neben dem Bild brennt nichts: dort liegt im gedrehten Raster nur der Rand der Fehlerverteilung
        let ring = |r: &[(f64, f64)]| r.iter().map(|&(u, v)| imgscan::to_turn(&q, &t, u, v)).collect::<Vec<_>>();
        mask_burn(&mut burn, t.gw, t.gh, &[ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)])]);
        if let Some(m) = &mask {
            mask_burn(&mut burn, t.gw, t.gh, &m.iter().map(|r| ring(r)).collect::<Vec<_>>());
        }
        let mut turned = s.clone();
        turned["points"] = t.quad.iter().map(|p| json!({ "x": p[0], "y": p[1] })).collect();
        out.push(sent(&turned, burn, json!(t.gw), json!(t.gh)));
    }
    Ok(Some(out))
}

/// Zeilen entlang der unteren Bildkante: rastern und maskieren wie immer
fn plain(s: &Value, job: &Value, src: &Source, mask: Option<&[Vec<(f64, f64)>]>, gw: f64, gh: f64) -> Result<(Value, Vec<u8>), String> {
    let mut burn = imgraster::parts(job, &src.gray)?;
    if let Some(m) = mask {
        mask_burn(&mut burn, gw as usize, gh as usize, m);
    }
    Ok(sent(s, burn, json!(gw), json!(gh)))
}

/// Form mit den Maßen des Rasters statt des Bildes, und die Punkte als Rohdaten
fn sent(s: &Value, burn: Vec<f32>, gw: Value, gh: Value) -> (Value, Vec<u8>) {
    let img = &s["img"];
    let gray = img["raster"].get("method").and_then(Value::as_str) == Some("gray");
    // Graustufen: die Helligkeit je Punkt als 32-Bit-Zahl; sonst ein Byte je Punkt (Laser an = 1)
    let blob: Vec<u8> = if gray { burn.iter().flat_map(|v| v.to_le_bytes()).collect() } else { burn.iter().map(|&v| u8::from(v >= 0.5)).collect() };
    let mut small = Map::new();
    small.insert("gw".into(), gw);
    small.insert("gh".into(), gh);
    small.insert("gray".into(), json!(gray));
    small.insert("len".into(), json!(blob.len()));
    for k in ["overscan", "minPower"] {
        if let Some(v) = img.get(k) {
            small.insert(k.into(), v.clone());
        }
    }
    let mut lite = s.clone();
    lite["img"] = Value::Object(small);
    (lite, blob)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// kleines PNG (RGB, 8 Bit) mit beliebigen Chunks davor
    fn png(w: u32, h: u32, color: u8, extra: &[(&[u8], &[u8])], px: &[u8]) -> String {
        use std::io::Write;
        let crc = |kind: &[u8], data: &[u8]| {
            let mut c = 0xffff_ffffu32;
            for &b in kind.iter().chain(data) {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        let mut out = PNG_HEAD.to_vec();
        let mut put = |kind: &[u8], data: &[u8]| {
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(kind);
            out.extend(data);
            out.extend(crc(kind, data).to_be_bytes());
        };
        let mut ihdr = vec![];
        ihdr.extend(w.to_be_bytes());
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8, color, 0, 0, 0]);
        put(b"IHDR", &ihdr);
        for (k, d) in extra {
            put(k, d);
        }
        let bpp = if color == 6 { 4 } else { 3 } as usize;
        let mut raw = vec![];
        for row in px.chunks(w as usize * bpp) {
            raw.push(0);
            raw.extend(row);
        }
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        z.write_all(&raw).unwrap();
        put(b"IDAT", &z.finish().unwrap());
        put(b"IEND", &[]);
        format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out))
    }

    #[test]
    fn only_pictures_the_window_draws_the_same() {
        let rgb = [0u8, 0, 0, 255, 255, 255, 128, 64, 32, 10, 20, 30];
        let s = decode(&png(2, 2, 2, &[(b"sRGB", &[0])], &rgb)).unwrap();
        assert_eq!((s.w, s.h), (2, 2));
        assert_eq!(s.gray[0], 0.0);
        assert_eq!(s.gray[1], 1.0);
        assert_eq!(exact("data:image/jpeg;base64,AAAA").err(), Some(Why::NotPng));
        assert_eq!(decode("data:image/jpeg;base64,AAAA").err(), Some(Why::Broken));
        assert_eq!(exact(&png(2, 2, 2, &[(b"gAMA", &[0, 0, 0xb1, 0x8f])], &rgb)).err(), Some(Why::ColorProfile));
        assert!(decode(&png(2, 2, 2, &[(b"gAMA", &[0, 0, 0xb1, 0x8f]), (b"sRGB", &[0])], &rgb)).is_ok());
        let rgba = [0u8, 0, 0, 255, 9, 9, 9, 254];
        assert_eq!(exact(&png(2, 1, 6, &[], &rgba)).err(), Some(Why::SeeThrough));
        // nah: durchsichtig auf Weiß gelegt (254 von 255 deckend → fast unverändert)
        let n = decode(&png(2, 1, 6, &[], &rgba)).unwrap();
        assert_eq!(n.gray[0], 0.0);
        // eXIf: Orientation 6 (gedreht) gegen 1
        let exif = |o: u8| vec![b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, o, 0, 0, 0, 0, 0, 0];
        assert_eq!(exact(&png(2, 2, 2, &[(b"eXIf", &exif(6))], &rgb)).err(), Some(Why::Turned));
        assert!(decode(&png(2, 2, 2, &[(b"eXIf", &exif(1))], &rgb)).is_ok());
    }

    /// So stand die Maske vorher da: für jeden Punkt alle Kanten
    fn mask_slow(burn: &mut [f32], gw: usize, gh: usize, rings: &[Vec<(f64, f64)>]) {
        for i in 0..gw * gh {
            let (px, py) = ((i % gw) as f64 + 0.5, (i / gw) as f64 + 0.5);
            let mut inside = false;
            for r in rings {
                for i in 0..r.len() {
                    let at = |i: usize| (r[i].0 * gw as f64, (1.0 - r[i].1) * gh as f64);
                    let ((ax, ay), (bx, by)) = (at(i), at((i + r.len() - 1) % r.len()));
                    if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
                        inside = !inside;
                    }
                }
            }
            if !inside {
                burn[i] = 0.0;
            }
        }
    }

    #[test]
    fn the_mask_by_rows_is_the_mask_by_points() {
        // Zacken-Kreise mit Loch, über den Rand hinaus, und Ecken genau auf Punktmitten
        let star = |cx: f64, cy: f64, r: f64, n: usize| -> Vec<(f64, f64)> {
            (0..n).map(|i| (i as f64 * std::f64::consts::TAU / n as f64, if i % 2 == 0 { r } else { r * 0.55 })).map(|(a, r)| (cx + r * a.cos(), cy + r * a.sin())).collect()
        };
        let grid = |v: f64| (v * 40.0).round() / 40.0 + 0.0125;
        let snapped: Vec<(f64, f64)> = star(0.5, 0.5, 0.45, 24).into_iter().map(|(u, v)| (grid(u), grid(v))).collect();
        for rings in [vec![star(0.5, 0.5, 0.48, 60), star(0.5, 0.5, 0.2, 14)], vec![star(0.9, 0.1, 0.5, 31)], vec![snapped], vec![star(2.0, 2.0, 0.1, 8)], vec![]] {
            for (w, h) in [(40, 40), (57, 23), (1, 9)] {
                let (mut a, mut b) = (vec![1.0f32; w * h], vec![1.0f32; w * h]);
                mask_burn(&mut a, w, h, &rings);
                mask_slow(&mut b, w, h, &rings);
                assert_eq!(a, b, "{w} x {h}");
            }
        }
    }

    #[test]
    fn jpeg_and_mask_work_close_to_the_app() {
        // JPEG 4×2, links schwarz, rechts weiß
        let mut im = image::RgbImage::new(4, 2);
        for (x, _, p) in im.enumerate_pixels_mut() {
            *p = image::Rgb(if x < 2 { [0, 0, 0] } else { [255, 255, 255] });
        }
        let mut b = vec![];
        image::DynamicImage::ImageRgb8(im).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg).unwrap();
        let src = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b));
        let s = decode(&src).unwrap();
        assert_eq!((s.w, s.h), (4, 2));
        assert!(s.gray[0] < 0.1 && s.gray[3] > 0.9, "{:?}", s.gray);
        // Maske: Dreieck unten links (u nach rechts, v nach oben) auf 4×4
        let mut burn = vec![1.0f32; 16];
        let ring = vec![(0.0, 0.0), (0.9, 0.0), (0.0, 0.9)];
        mask_burn(&mut burn, 4, 4, &[ring]);
        assert_eq!(burn, vec![0., 0., 0., 0., 1., 0., 0., 0., 1., 1., 0., 0., 1., 1., 1., 0.]);
        assert_eq!(rings_of(&json!([[{"u":0,"v":0},{"u":1,"v":0},{"u":0,"v":1}],[{"u":0,"v":0}]])).len(), 1);
    }

    #[test]
    fn settings_are_checked_like_raster_job() {
        let a = json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0 });
        let r = json!({ "method": "floyd", "threshold": 0.5, "cell": 6, "angle": 0 });
        assert!(raster_job(2.0, 2.0, 4.0, 4.0, &a, &r, None).is_some());
        assert!(raster_job(2.0, 2.0, 4.5, 4.0, &a, &r, None).is_none());
        assert!(raster_job(2.0, 2.0, 4.0, 4.0, &a, &json!({ "method": "Floyd", "threshold": 0.5, "cell": 6, "angle": 0 }), None).is_none());
        assert!(raster_job(2.0, 2.0, 4.0, 4.0, &a, &r, Some(&json!("5"))).is_none());
        let j = raster_job(2.0, 2.0, 4.0, 4.0, &a, &r, Some(&json!(20))).unwrap();
        assert_eq!(j["adjust"]["invert"], json!(false));
        assert_eq!(j["bgTol"], json!(20));
    }
}
