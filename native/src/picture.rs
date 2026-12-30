//! BILDER im Probestück – dasselbe wie src/raster/imageShape.ts + dither.ts + burnImage.ts der App, ohne Browser:
//! - Datei lesen (PNG, JPG, BMP, GIF, WebP, TIFF) mit dem `image`-Paket statt der Webansicht; EXIF-Drehung wird angewandt
//!   (wie im Browser), Durchsichtiges kommt auf Weiß (Zeichenfläche mit weißem Grund), verkleinert auf höchstens 1600 Punkte
//! - Bild-Form wie createImageShape: vier Ecken (img_geo „load“/„place“ aus core/src/imgextra.rs), `img` mit `src` als
//!   Daten-URL (PNG bis 1 Mio. Punkte, sonst JPEG 92 %), Gravurtyp „Foto“, automatisch verbessert (imgextra::auto_adjust)
//! - Rastern genau wie die App: Graustufen (imgextra::to_gray) → imgraster::run (core/src/imgraster.rs) → Maske
//! Gleich wie die App: alles ab den Bildpunkten (Graustufen, Raster, Einstellungen, Felder der Form). Abweichen kann nur,
//! was der Browser selbst macht: Verkleinern beim Einfügen (hier Dreiecksfilter), JPEG-Entschlüsselung (±1 an
//! einzelnen Punkten), Farbprofile (ICC wird hier nicht umgerechnet), Kantenpunkte der Maske (hier Mitte des Punkts).
//! Fremde Dateien: Größe wird vor dem Entpacken geprüft (MAX_SIDE, MAX_PIXELS), Fehler sind Text, nie ein Absturz.
use crate::{imgextra, imgraster, shapes};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::io::Cursor;

/// längste Seite, die das Probestück entpackt (der Browser hat eigene Grenzen; das hier schützt vor Speicherüberlauf)
pub const MAX_SIDE: u32 = 20_000;
/// höchstens so viele Bildpunkte (64 Mio. = 256 MB als RGBA)
pub const MAX_PIXELS: u64 = 64_000_000;
/// größte Bild-Form (createImageShape: maxPx)
pub const MAX_PX: f64 = 1600.0;
/// Bildpunkte, bis zu denen `src` als PNG gespeichert wird (darüber JPEG 92 %)
const PNG_MAX: u64 = 1_000_000;

/// Warum ein Bild nicht geht
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// zu groß (Breite, Höhe in Punkten)
    TooBig(u32, u32),
    /// keine lesbare Bilddatei
    Broken,
    /// AVIF kann das Probestück nicht lesen
    Avif,
    /// diese Art TIFF (z. B. JPEG im TIFF, Farbtabelle) geht nicht
    TiffKind,
}

impl Fail {
    pub fn text(&self, tx: &crate::texts::Texts) -> String {
        match self {
            Fail::TooBig(w, h) => tx.tv("nat.img.tooBig", &[("w", w.to_string()), ("h", h.to_string()), ("max", (MAX_PIXELS / 1_000_000).to_string())]),
            Fail::Broken => tx.t("nat.img.broken"),
            Fail::Avif => tx.t("imp.avifNo"),
            Fail::TiffKind => tx.t("nat.img.tiffKind"),
        }
    }
}

/// Bildpunkte RGBA (8 Bit, Zeile 0 = oben)
#[derive(Clone, Debug, PartialEq)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Datei entschlüsseln, EXIF-Drehung anwenden. Größe wird vor dem Entpacken geprüft.
pub fn decode(bytes: &[u8]) -> Result<Rgba, Fail> {
    let rgba = open(bytes)?.into_rgba8();
    Ok(Rgba { w: rgba.width(), h: rgba.height(), px: rgba.into_raw() })
}

/// Wie `decode`, aber mit allen Bits der Datei (16 Bit je Punkt für Tiefenkarten, depthimg.rs)
pub fn open(bytes: &[u8]) -> Result<image::DynamicImage, Fail> {
    use image::ImageDecoder;
    // AVIF (ftyp…avif) kann das Probestück nicht lesen (der AVIF-Teil des Pakets braucht eine C-Bibliothek)
    if bytes.get(4..12).is_some_and(|b| b == b"ftypavif" || b == b"ftypavis") {
        return Err(Fail::Avif);
    }
    let mut r = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| Fail::Broken)?;
    let Some(format) = r.format() else { return Err(Fail::Broken) };
    let tiff = format == image::ImageFormat::Tiff;
    // Höhen als Kommazahlen oder mit Vorzeichen kennt das image-Paket nicht
    if tiff {
        if let Some(h) = crate::depthimg::tiff_heights(bytes)? {
            return Ok(h);
        }
    }
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(MAX_SIDE);
    lim.max_image_height = Some(MAX_SIDE);
    lim.max_alloc = Some(MAX_PIXELS * 4 + (64 << 20));
    r.limits(lim);
    let fail = |e: &image::ImageError, wh| match e {
        image::ImageError::Unsupported(_) if tiff => Fail::TiffKind,
        _ => too_big_or_broken(e, wh),
    };
    let mut dec = r.into_decoder().map_err(|e| fail(&e, None))?;
    let (w, h) = dec.dimensions();
    if w == 0 || h == 0 {
        return Err(Fail::Broken);
    }
    if w > MAX_SIDE || h > MAX_SIDE || w as u64 * h as u64 > MAX_PIXELS {
        return Err(Fail::TooBig(w, h));
    }
    let mut orient = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    if tiff {
        orient = crate::depthimg::tiff_turn(bytes);
    }
    let mut img = image::DynamicImage::from_decoder(dec).map_err(|e| fail(&e, Some((w, h))))?;
    img.apply_orientation(orient);
    Ok(img)
}

fn too_big_or_broken(e: &image::ImageError, wh: Option<(u32, u32)>) -> Fail {
    match (e, wh) {
        (image::ImageError::Limits(_), Some((w, h))) => Fail::TooBig(w, h),
        (image::ImageError::Limits(_), None) => Fail::TooBig(0, 0),
        _ => Fail::Broken,
    }
}

/// auf weißen Grund (fillRect weiß, dann drawImage): Ergebnis deckend
pub fn over_white(img: &Rgba) -> Rgba {
    let mut px = img.px.clone();
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a != 255 {
            for c in p.iter_mut().take(3) {
                *c = ((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            p[3] = 255;
        }
    }
    Rgba { w: img.w, h: img.h, px }
}

/// auf nw × nh bringen (drawImage(im, 0, 0, nw, nh)); gleiche Größe = unverändert
pub fn resize(img: &Rgba, nw: u32, nh: u32) -> Rgba {
    if (nw, nh) == (img.w, img.h) {
        return img.clone();
    }
    let Some(buf) = image::RgbaImage::from_raw(img.w, img.h, img.px.clone()) else { return img.clone() };
    let out = image::imageops::resize(&buf, nw.max(1), nh.max(1), image::imageops::FilterType::Triangle);
    Rgba { w: out.width(), h: out.height(), px: out.into_raw() }
}

/// Bild als Daten-URL wie c.toDataURL: bis 1 Mio. Punkte PNG, sonst JPEG mit Güte 92
pub fn data_url(img: &Rgba) -> String {
    let mut buf = Vec::new();
    let png = img.w as u64 * img.h as u64 <= PNG_MAX;
    let ok = if png {
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut buf).write_image(&img.px, img.w, img.h, image::ExtendedColorType::Rgba8).is_ok()
    } else {
        let rgb: Vec<u8> = img.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92).encode(&rgb, img.w, img.h, image::ExtendedColorType::Rgb8).is_ok()
    };
    if !ok {
        return String::new();
    }
    let mime = if png { "image/png" } else { "image/jpeg" };
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf))
}

/// Graustufen des Quellbilds (sourceGray der App): 0 = schwarz, 1 = weiß
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub gray: Vec<f32>,
    pub w: usize,
    pub h: usize,
}

impl Source {
    pub fn of(img: &Rgba) -> Source {
        Source { gray: imgextra::to_gray(&over_white(img).px), w: img.w as usize, h: img.h as usize }
    }
}

/// `src` einer Bild-Form (Daten-URL) lesen: Bytes der Datei
pub fn src_bytes(src: &str) -> Result<Vec<u8>, Fail> {
    let rest = src.strip_prefix("data:").ok_or(Fail::Broken)?;
    let (head, data) = rest.split_once(',').ok_or(Fail::Broken)?;
    if !head.ends_with(";base64") {
        return Err(Fail::Broken);
    }
    if data.len() as u64 > crate::import::MAX_FILE * 4 / 3 {
        return Err(Fail::TooBig(0, 0));
    }
    base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| Fail::Broken)
}

/// Quellbild einer Bild-Form (wie sourceGray: in voller Größe auf Weiß, Graustufen)
pub fn source_of_src(src: &str) -> Result<Source, Fail> {
    Ok(Source::of(&decode(&src_bytes(src)?)?))
}

// ---------------------------------------------------------------------
// Einstellungen (dither.ts)
// ---------------------------------------------------------------------

pub const RASTER_METHODS: [&str; 14] =
    ["jarvis", "floyd", "stucki", "atkinson", "sierra", "bayer", "halftone", "lines", "threshold", "gray", "stipple", "spiral", "waves", "crosshatch"];
/// Verfahren mit Zellgröße + Winkel
pub const CELL_METHODS: [&str; 6] = ["halftone", "lines", "stipple", "spiral", "waves", "crosshatch"];
pub const ENGRAVE_PRESETS: [&str; 6] = ["photo", "graphic", "bw", "lines", "dots", "newspaper"];
/// Bildeffekte als eigene Knöpfe (Verfahren, Zellgröße) – FX in src-ui/engw.rs
pub const FX: [(&str, f64); 4] = [("stipple", 5.0), ("spiral", 5.0), ("waves", 6.0), ("crosshatch", 6.0)];

/// Zahl so, wie JSON.stringify sie schreibt: ganze Zahlen ohne „.0“
pub fn jn(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.007_199_254_740_992e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

/// NO_ADJUST der App (Reihenfolge der Felder wie dort)
pub fn no_adjust() -> Map<String, Value> {
    let v = json!({ "black": 0, "white": 1, "gamma": 1, "brightness": 0, "contrast": 0, "sharpen": 0, "denoise": 0, "invert": false });
    v.as_object().cloned().unwrap_or_default()
}

/// presetSettings: Rasterverfahren, Verbesserung, „automatisch verbessern“?
pub fn preset_settings(p: &str) -> (Value, Map<String, Value>, bool) {
    let r = |method: &str, cell: f64, angle: f64| json!({ "method": method, "threshold": 0.5, "cell": jn(cell), "angle": jn(angle) });
    let a = |list: &[(&str, f64)]| list.iter().map(|(k, v)| (k.to_string(), jn(*v))).collect::<Map<String, Value>>();
    match p {
        "graphic" => (r("atkinson", 6.0, 0.0), a(&[("contrast", 20.0), ("sharpen", 20.0)]), true),
        "bw" => (r("threshold", 6.0, 0.0), a(&[]), false),
        "lines" => (r("lines", 6.0, 0.0), a(&[("sharpen", 20.0)]), true),
        "dots" => (r("halftone", 5.0, 0.0), a(&[]), true),
        "newspaper" => (r("halftone", 7.0, 45.0), a(&[("contrast", 15.0)]), true),
        _ => (r("jarvis", 6.0, 0.0), a(&[("sharpen", 35.0)]), true),
    }
}

/// `{ ...a, ...b }`: Felder von b überschreiben, neue kommen hinten dran
pub fn spread(a: &Map<String, Value>, b: &Map<String, Value>) -> Map<String, Value> {
    let mut o = a.clone();
    for (k, v) in b {
        o.insert(k.clone(), v.clone());
    }
    o
}

/// autoAdjust(g, base, profile): `{ ...NO_ADJUST, ...auto, ...base }`
pub fn auto_adjust(g: &[f32], base: &Map<String, Value>, strong: bool) -> Map<String, Value> {
    let a = imgextra::auto_adjust(g, strong);
    let auto = json!({ "black": jn(a.black), "white": jn(a.white), "gamma": jn(a.gamma), "local": jn(a.local), "contrast": jn(a.contrast), "sharpen": jn(a.sharpen) });
    spread(&spread(&no_adjust(), auto.as_object().unwrap_or(&Map::new())), base)
}

/// kleine Fassung des Quellbilds (höchstens 320 Punkte) für „automatisch“ und die Bewertung – wie engrave_open
pub fn small(src: &Source) -> (Vec<f32>, usize, usize) {
    let (w, h) = (src.w as f64, src.h as f64);
    let sk = 1f64.min(320.0 / w.max(h));
    let (sw, sh) = (1f64.max(crate::jsmath::js_round(w * sk)) as usize, 1f64.max(crate::jsmath::js_round(h * sk)) as usize);
    (imgraster::resample(&src.gray, src.w, src.h, sw, sh), sw, sh)
}

// ---------------------------------------------------------------------
// Bild-Form anlegen (createImageShape)
// ---------------------------------------------------------------------

fn geo(a: Value) -> Option<Value> {
    imgextra::geo(&a).ok()
}

/// fertig eingelesenes Bild: Bildpunkte (schon verkleinert, auf Weiß) für die Form
#[derive(Debug)]
pub struct Loaded {
    pub img: Rgba,
}

/// Bild-Datei lesen und auf höchstens `max_px` verkleinern (geo „load“), auf Weiß
pub fn load(bytes: &[u8], max_px: f64) -> Result<Loaded, Fail> {
    let raw = decode(bytes)?;
    let size = geo(json!({ "op": "load", "w": raw.w, "h": raw.h, "svg": false, "maxPx": max_px })).ok_or(Fail::Broken)?;
    let (pw, ph) = (size["pw"].as_f64().unwrap_or(1.0) as u32, size["ph"].as_f64().unwrap_or(1.0) as u32);
    Ok(Loaded { img: resize(&over_white(&raw), pw, ph) })
}

/// SVG-Bild (nur Geburtsbuchstabe, wie dort in der App): längste Seite 1600 Punkte (geo „load“ mit svg), auf Weiß
/// gezeichnet mit resvg statt im Browser. Verweise auf fremde Dateien werden nicht geladen.
/// Riesige Zahlen (`rx="9999999999999999999999"`) bringen resvg/tiny-skia zum Absturz („panic“), tausende ineinander steckende
/// Elemente füllen den Stapel: darum ein eigener Faden mit großem Stapel. Stürzt er ab, ist die Datei kaputt, sonst nichts
pub fn load_svg(bytes: &[u8]) -> Result<Loaded, Fail> {
    std::thread::scope(|s| {
        let h = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, || draw_svg(bytes));
        h.ok().and_then(|h| h.join().ok()).unwrap_or(Err(Fail::Broken))
    })
}
fn draw_svg(bytes: &[u8]) -> Result<Loaded, Fail> {
    let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).map_err(|_| Fail::Broken)?;
    let (w, h) = (tree.size().width() as f64, tree.size().height() as f64);
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Err(Fail::Broken);
    }
    let size = geo(json!({ "op": "load", "w": w, "h": h, "svg": true, "maxPx": MAX_PX })).ok_or(Fail::Broken)?;
    let (pw, ph) = (size["pw"].as_f64().unwrap_or(1.0) as u32, size["ph"].as_f64().unwrap_or(1.0) as u32);
    let mut pm = resvg::tiny_skia::Pixmap::new(pw, ph).ok_or(Fail::Broken)?;
    pm.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale((pw as f64 / w) as f32, (ph as f64 / h) as f32), &mut pm.as_mut());
    // auf deckendem Weiß ist alles deckend: vormultipliziert = gerade
    Ok(Loaded { img: Rgba { w: pw, h: ph, px: pm.take() } })
}

/// Bild-Datei nach Endung: SVG über resvg, sonst `load`
pub fn load_any(name: &str, bytes: &[u8]) -> Result<Loaded, Fail> {
    if crate::import::ext_of(name) == "svg" {
        load_svg(bytes)
    } else {
        load(bytes, MAX_PX)
    }
}

/// createImageShape(name, bytes, widthMm, x0, y0): neue Bild-Form (Breite in mm, unten links bei x0/y0 mm).
/// Gibt auch das Quellbild zurück (die App rechnet in dieser Sitzung mit den Punkten vor dem Speichern als JPEG).
pub fn create_shape(name: &str, loaded: &Loaded, width_mm: f64, x0: f64, y0: f64, seed: &mut u64) -> Result<(Value, Source), Fail> {
    let (pw, ph) = (loaded.img.w, loaded.img.h);
    let points = geo(json!({ "op": "place", "widthMm": width_mm, "pw": pw, "ph": ph, "x0": x0, "y0": y0 })).ok_or(Fail::Broken)?;
    let src = data_url(&loaded.img);
    if src.is_empty() {
        return Err(Fail::Broken);
    }
    let source = Source::of(&loaded.img);
    let (raster, base, _) = preset_settings("photo");
    let adjust = auto_adjust(&source.gray, &base, false);
    let img = json!({ "src": src, "pw": pw, "ph": ph, "preset": "photo", "raster": raster, "adjust": adjust, "interval": 0.1, "minPower": 0, "overscan": 2 });
    let mut shape = json!({
        "id": crate::edit::new_id(seed), "type": "image", "points": points,
        "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "millingMode": "on-line", "millingDepth": -2, "source": name, "img": img
    });
    shapes::update_polyline_bounds(&mut shape);
    Ok((shape, source))
}

/// Neu eingefügtes Bild: Linienabstand, Winkel und „über Kreuz“ kommen von seiner Laser-Ebene (abschaltbar im Fenster
/// „Bildgravur“). Bilder aus älteren Projekten haben den Schlüssel nicht und behalten ihren eigenen Linienabstand
pub fn follow_layer(shape: &mut Value) {
    shape["img"][crate::imgscan::KEY] = true.into();
}

// ---------------------------------------------------------------------
// Größe, Raster, Rechnung
// ---------------------------------------------------------------------

/// Größe der Form in mm (Breite = Kante unten, Höhe = Kante links)
pub fn size_mm(shape: &Value) -> Option<(f64, f64)> {
    let r = geo(json!({ "op": "size", "points": shape.get("points")? }))?;
    Some((r["w"].as_f64()?, r["h"].as_f64()?))
}

/// Raster-Größe (Punkte) und Linienabstand für Form + Einstellungen; zu groß → gröber (gridSize)
pub fn grid(shape: &Value, img: &Value) -> Option<(usize, usize, f64)> {
    grid_at(shape, own_interval(img))
}

fn own_interval(img: &Value) -> f64 {
    img.get("interval").and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// Linienabstand, mit dem dieses Bild gerechnet wird: sein eigener oder der seiner Ebene (imgscan.rs)
pub fn interval_of(shape: &Value, img: &Value, layer: Option<&Value>) -> f64 {
    let fill = crate::imgscan::fill_of(img, layer);
    fill.zip(imgextra::corners(shape)).map_or_else(|| own_interval(img), |(f, q)| crate::imgscan::step_for(&q, &f))
}

/// Ebene einer Bild-Form mit ihren eigenen Werten, wie im Auftrag (gcode.rs laser_lib): ihre, sonst die gewählte, sonst
/// „L1“, sonst die erste der Liste
pub fn layer_of(layers: &[Value], active: Option<&str>, shape: &Value) -> Option<Value> {
    let find = |id: &str| layers.iter().find(|l| l.get("id").and_then(Value::as_str) == Some(id));
    crate::laserjob::layer_of(shape, layers, active.and_then(find).or_else(|| find("L1"))).ok().flatten()
}

/// Kennung der gewählten Laser-Ebene
pub fn active_layer() -> Option<String> {
    crate::settings::Settings::load().get("cnc_craft_active_laser_layer")
}

/// `grid` mit einem bestimmten Linienabstand
pub fn grid_at(shape: &Value, interval: f64) -> Option<(usize, usize, f64)> {
    let r = geo(json!({ "op": "grid", "points": shape.get("points")?, "interval": interval }))?;
    let (gw, gh, step) = (r["gw"].as_f64()?, r["gh"].as_f64()?, r["step"].as_f64()?);
    (gw.is_finite() && gh.is_finite() && gw >= 1.0 && gh >= 1.0).then_some((gw as usize, gh as usize, step))
}

/// Auftrag wie rasterJob in rasterRust.ts: None = so nicht rechenbar (dann zeigt die App kein Bild)
pub fn job(img: &Value, sw: usize, sh: usize, gw: usize, gh: usize) -> Option<imgraster::Job> {
    if sw == 0 || sh == 0 || gw == 0 || gh == 0 {
        return None;
    }
    let adj = img.get("adjust").filter(|a| a.is_object()).cloned().unwrap_or_else(|| Value::Object(no_adjust()));
    let num = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let adjust = adjust_of(&adj)?;
    let r = img.get("raster")?;
    let method = r.get("method").and_then(Value::as_str)?;
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let (threshold, cell, angle) = (num(r, "threshold")?, num(r, "cell")?, num(r, "angle")?);
    let bg = img.get("bg");
    let bg_tol = if bg.and_then(|b| b.get("on")).is_some_and(|v| v.as_bool() == Some(true)) {
        Some(bg.and_then(|b| b.get("tol")).and_then(Value::as_f64).filter(|v| v.is_finite())?)
    } else {
        None
    };
    Some(imgraster::Job { sw, sh, gw, gh, adjust, raster: imgraster::Raster { method: method.into(), threshold, cell, angle }, bg_tol })
}

/// Verbesserung aus `img.adjust` wie rasterJob sie prüft (alle sieben Zahlen nötig; lokaler Kontrast, Kurve, Umkehren frei)
pub fn adjust_of(adj: &Value) -> Option<imgraster::Adjust> {
    let num = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    let mut a = [0.0; 7];
    for (i, k) in ["black", "white", "gamma", "brightness", "contrast", "sharpen", "denoise"].iter().enumerate() {
        a[i] = num(adj, k)?;
    }
    let local = match adj.get("local") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|v| v.is_finite())?),
    };
    let curve = match adj.get("curve") {
        None | Some(Value::Null) => None,
        Some(Value::Array(l)) => {
            let mut c = Vec::new();
            for p in l {
                let p = p.as_array().filter(|p| p.len() >= 2)?;
                c.push(p.iter().map(|v| v.as_f64().filter(|v| v.is_finite())).collect::<Option<Vec<f64>>>()?);
            }
            Some(c)
        }
        Some(_) => return None,
    };
    let invert = match adj.get("invert") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|v| v != 0.0 && !v.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    Some(imgraster::Adjust { black: a[0], white: a[1], gamma: a[2], brightness: a[3], contrast: a[4], sharpen: a[5], denoise: a[6], invert, local, curve })
}

/// gerastertes Bild: burn 0…1 je Punkt (1 = Laser voll an), Zeile 0 = oben
#[derive(Clone, Debug, PartialEq)]
pub struct Burn {
    pub burn: Vec<f32>,
    pub gw: usize,
    pub gh: usize,
    /// Linienabstand in mm, mit dem gerechnet wurde
    pub step: f64,
}

/// processed(s): Hintergrund, umrechnen, verbessern, rastern (imgraster.rs), dann die Maske
pub fn burn_with(src: &Source, shape: &Value) -> Result<Burn, String> {
    let img = shape.get("img").ok_or("image: no settings")?;
    let (gw, gh, step) = grid(shape, img).ok_or("image: size")?;
    let j = job(img, src.w, src.h, gw, gh).ok_or("image engraving: the settings are not usable")?;
    let mut burn = imgraster::run(&src.gray, &j)?;
    if let Some(m) = mask_of(img) {
        mask_burn(&mut burn, gw, gh, &m);
    }
    Ok(Burn { burn, gw, gh, step })
}

/// Für den G-Code: Quellbild aus `img.src` lesen und rastern (dieselbe Rechnung wie die Anzeige)
#[allow(dead_code)]
pub fn burn_of(shape: &Value) -> Result<Burn, String> {
    let src = shape.get("img").and_then(|i| i.get("src")).and_then(Value::as_str).ok_or("image: no picture")?;
    let s = source_of_src(src).map_err(|e| format!("{e:?}"))?;
    burn_with(&s, shape)
}

/// Bildmaske: Ringe aus Punkten (u nach rechts, v nach oben, Anteile 0…1); keine oder leere Maske = None
pub fn mask_of(img: &Value) -> Option<Vec<Vec<[f64; 2]>>> {
    let list = img.get("mask")?.as_array().filter(|l| !l.is_empty())?;
    Some(
        list.iter()
            .map(|r| {
                r.as_array()
                    .map(|q| q.iter().map(|p| [p.get("u").and_then(Value::as_f64).unwrap_or(f64::NAN), p.get("v").and_then(Value::as_f64).unwrap_or(f64::NAN)]).collect())
                    .unwrap_or_default()
            })
            .collect(),
    )
}

/// maskBurn: alles außerhalb der Maske (Gerade/Ungerade) löschen. Die App füllt die Maske auf einer Zeichenfläche
/// (weiche Kante, Grenze halbe Deckung); hier zählt die Mitte jedes Punkts – an der Kante kann ein Punkt abweichen.
pub fn mask_burn(burn: &mut [f32], gw: usize, gh: usize, rings: &[Vec<[f64; 2]>]) {
    let edges: Vec<([f64; 2], [f64; 2])> = rings
        .iter()
        .filter(|r| r.len() >= 2)
        .flat_map(|r| {
            let pts: Vec<[f64; 2]> = r.iter().map(|q| [q[0] * gw as f64, (1.0 - q[1]) * gh as f64]).collect();
            let n = pts.len();
            (0..n).map(move |i| (pts[i], pts[(i + 1) % n]))
        })
        .filter(|(a, b)| a.iter().chain(b.iter()).all(|v| v.is_finite()))
        .collect();
    let mut xs: Vec<f64> = Vec::new();
    for y in 0..gh {
        let cy = y as f64 + 0.5;
        xs.clear();
        for (a, b) in &edges {
            if (a[1] <= cy) != (b[1] <= cy) {
                xs.push(a[0] + (cy - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        let row = &mut burn[y * gw..(y + 1) * gw];
        let mut k = 0;
        for (x, v) in row.iter_mut().enumerate() {
            let cx = x as f64 + 0.5;
            while k < xs.len() && xs[k] <= cx {
                k += 1;
            }
            if k % 2 == 0 {
                *v = 0.0;
            }
        }
    }
}

/// Vorschau-Punkte (RGBA): gebrannt = dunkelbraun, frei = helles Holz (burnPixels)
pub fn preview_pixels(b: &Burn) -> Vec<u8> {
    imgextra::pixels(&b.burn, None)
}

/// Bild-Formen der Liste
pub fn is_image(s: &Value) -> bool {
    s.get("type").and_then(Value::as_str) == Some("image") && s.get("img").is_some_and(Value::is_object)
}

/// erste Füll-Ebene der Datei (Bilder kommen in die Gravier-Ebene, nicht in die Schneid-Ebene)
pub fn fill_layer(project: &crate::project::Project) -> Option<String> {
    project
        .data
        .get("laserLayers")?
        .as_array()?
        .iter()
        .find(|l| l.get("mode").and_then(Value::as_str) == Some("fill"))?
        .get("id")?
        .as_str()
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// kleines Testbild: Verlauf, halb durchsichtige Ecke (nur Grundrechenarten, immer gleich)
    pub fn test_png(w: u32, h: u32) -> Vec<u8> {
        let mut px = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let a = if x < 2 && y < 2 { 0 } else { 255 };
                px.extend_from_slice(&[(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 90, a]);
            }
        }
        let mut buf = Vec::new();
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut buf).write_image(&px, w, h, image::ExtendedColorType::Rgba8).unwrap();
        buf
    }

    #[test]
    fn decode_puts_transparent_on_white_and_reads_back_from_src() {
        let bytes = test_png(8, 4);
        let raw = decode(&bytes).unwrap();
        assert_eq!((raw.w, raw.h), (8, 4));
        let w = over_white(&raw);
        // durchsichtig = weiß, deckend bleibt
        assert_eq!(&w.px[0..4], &[255, 255, 255, 255]);
        assert_eq!(&w.px[4 * 10..4 * 10 + 4], &raw.px[4 * 10..4 * 10 + 4]);
        let url = data_url(&w);
        assert!(url.starts_with("data:image/png;base64,"));
        // gespeichert und wieder gelesen: dieselben Graustufen
        assert_eq!(source_of_src(&url).unwrap(), Source::of(&w));
        assert_eq!(Source::of(&w).gray[0], 1.0);
    }

    #[test]
    fn broken_and_huge_files_are_refused() {
        assert_eq!(decode(b"not an image"), Err(Fail::Broken));
        assert_eq!(decode(b"\0\0\0\x1cftypavif\0\0\0\0"), Err(Fail::Avif));
        // PNG-Kopf mit 30000 × 30000 Punkten: wird vor dem Entpacken abgelehnt
        let mut png = test_png(1, 1);
        png[16..20].copy_from_slice(&30000u32.to_be_bytes());
        png[20..24].copy_from_slice(&30000u32.to_be_bytes());
        assert!(matches!(decode(&png), Err(Fail::TooBig(_, _)) | Err(Fail::Broken)));
        assert!(src_bytes("data:image/png,abc").is_err());
        assert!(src_bytes("http://example.invalid/a.png").is_err());
    }

    /// Eine SVG-Datei mit unmöglichen Zahlen beendet das Programm nicht
    #[test]
    fn broken_svg_pictures_are_refused() {
        let svg = |inner: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">{inner}</svg>"#);
        let ok = load_svg(svg(r#"<rect width="10" height="10"/>"#).as_bytes()).unwrap().img;
        assert_eq!((ok.w, ok.h, ok.px[0], ok.px[4 * 1599]), (1600, 800, 0, 255));
        assert_eq!(load_svg(b"<svg").err(), Some(Fail::Broken));
        for bad in [r#"<ellipse cx="5" cy="5" rx="9999999999999999999999" ry="3"/>"#, r#"<circle r="1e38" stroke="red" stroke-width="1e38"/>"#, r#"<path d="M-1e38 0L1e38 1e38L0 -1e38Z"/>"#] {
            // auffangen oder malen, beides ist recht
            if let Err(e) = load_svg(svg(bad).as_bytes()) {
                assert_eq!(e, Fail::Broken, "{bad}");
            }
        }
        assert_eq!(load_svg(svg(r#"<ellipse cx="5" cy="5" rx="9999999999999999999999" ry="3"/>"#).as_bytes()).err(), Some(Fail::Broken));
        // verschachtelt: malen oder ablehnen, aber nicht das Programm beenden
        for n in [1000, 50_000] {
            let _ = load_svg(svg(&format!("{}<rect width=\"9\" height=\"9\"/>{}", "<svg>".repeat(n), "</svg>".repeat(n))).as_bytes());
        }
    }

    #[test]
    fn new_image_shape_like_create_image_shape() {
        let bytes = test_png(40, 20);
        let l = load(&bytes, MAX_PX).unwrap();
        let mut seed = 7;
        let (s, src) = create_shape("photo.png", &l, 50.0, 10.0, 10.0, &mut seed).unwrap();
        // Ecken: unten links (10/10 mm), Breite 50 mm, Höhe nach Seitenverhältnis 25 mm (Welt-Pixel = mm × 2)
        assert_eq!(s["points"], json!([{ "x": 20.0, "y": 20.0 }, { "x": 120.0, "y": 20.0 }, { "x": 120.0, "y": 70.0 }, { "x": 20.0, "y": 70.0 }]));
        assert_eq!((s["x"].as_f64(), s["y"].as_f64(), s["w"].as_f64(), s["h"].as_f64()), (Some(20.0), Some(20.0), Some(100.0), Some(50.0)));
        let keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "type", "points", "x", "y", "w", "h", "rotation", "millingMode", "millingDepth", "source", "img"]);
        let img = &s["img"];
        let ik: Vec<&str> = img.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(ik, ["src", "pw", "ph", "preset", "raster", "adjust", "interval", "minPower", "overscan"]);
        assert_eq!((img["pw"].clone(), img["ph"].clone(), img["preset"].clone()), (json!(40), json!(20), json!("photo")));
        assert_eq!(img["raster"], json!({ "method": "jarvis", "threshold": 0.5, "cell": 6, "angle": 0 }));
        let ak: Vec<&str> = img["adjust"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(ak, ["black", "white", "gamma", "brightness", "contrast", "sharpen", "denoise", "invert", "local"]);
        assert_eq!(img["adjust"]["sharpen"], json!(35));
        assert_eq!((src.w, src.h), (40, 20));
        // Rechnung wie die App: Raster 500 × 250 Punkte bei 0,1 mm
        let b = burn_with(&src, &s).unwrap();
        assert_eq!((b.gw, b.gh, b.step), (500, 250, 0.1));
        assert!(b.burn.iter().all(|&v| v == 0.0 || v == 1.0));
        // dasselbe über die gespeicherte Daten-URL (PNG: verlustfrei)
        assert_eq!(burn_of(&s).unwrap(), b);
    }

    #[test]
    fn large_images_are_shrunk_to_1600_and_stored_as_jpeg() {
        let raw = Rgba { w: 3200, h: 800, px: vec![128; 3200 * 800 * 4] };
        let size = geo(json!({ "op": "load", "w": raw.w, "h": raw.h, "svg": false, "maxPx": MAX_PX })).unwrap();
        assert_eq!(size, json!({ "pw": 1600.0, "ph": 400.0 }));
        let r = resize(&over_white(&raw), 1600, 400);
        assert!(data_url(&r).starts_with("data:image/png;base64,"), "640 000 Punkte: noch PNG");
        let big = Rgba { w: 1100, h: 1000, px: vec![200; 1100 * 1000 * 4] };
        assert!(data_url(&big).starts_with("data:image/jpeg;base64,"));
    }

    /// Auftrag wie rasterJob: fehlende oder falsche Werte → keine Rechnung; Hintergrund nur wenn an
    #[test]
    fn job_checks_like_raster_job() {
        let (raster, _, _) = preset_settings("dots");
        let img = json!({ "raster": raster, "adjust": no_adjust(), "bg": { "on": true, "tol": 20 } });
        let j = job(&img, 4, 4, 2, 2).unwrap();
        assert_eq!((j.raster.method.as_str(), j.raster.cell, j.bg_tol), ("halftone", 5.0, Some(20.0)));
        assert!(job(&json!({ "raster": raster, "adjust": { "black": 0 } }), 4, 4, 2, 2).is_none());
        assert!(job(&json!({ "raster": { "method": "Bad!", "threshold": 0.5, "cell": 6, "angle": 0 } }), 4, 4, 2, 2).is_none());
        let off = json!({ "raster": raster, "bg": { "on": false, "tol": "x" } });
        assert_eq!(job(&off, 4, 4, 2, 2).unwrap().bg_tol, None);
        assert!(job(&off, 4, 4, 0, 2).is_none());
    }

    #[test]
    fn presets_and_auto_like_dither_ts() {
        let (r, a, auto) = preset_settings("newspaper");
        assert_eq!(r, json!({ "method": "halftone", "threshold": 0.5, "cell": 7, "angle": 45 }));
        assert_eq!(Value::Object(a.clone()), json!({ "contrast": 15 }));
        assert!(auto && !preset_settings("bw").2);
        let g: Vec<f32> = (0..1000).map(|i| (0.3 + 0.4 * (i as f64 / 999.0)) as f32).collect();
        let m = auto_adjust(&g, &a, false);
        // NO_ADJUST, darüber auto (local hinten dran), darüber die Vorgabe
        let keys: Vec<&str> = m.keys().map(String::as_str).collect();
        assert_eq!(keys, ["black", "white", "gamma", "brightness", "contrast", "sharpen", "denoise", "invert", "local"]);
        assert_eq!((m["contrast"].clone(), m["sharpen"].clone(), m["local"].clone()), (json!(15), json!(20), json!(28)));
    }

    #[test]
    fn mask_keeps_only_the_inside() {
        // Quadrat-Ring in der Mitte (u, v 0,25 … 0,75) mit Loch (0,4 … 0,6): Gerade/Ungerade
        let sq = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
        let mut burn = vec![1.0f32; 20 * 20];
        mask_burn(&mut burn, 20, 20, &[sq(0.25, 0.75), sq(0.4, 0.6)]);
        let at = |x: usize, y: usize| burn[y * 20 + x];
        assert_eq!((at(0, 0), at(6, 6), at(10, 10), at(13, 6)), (0.0, 1.0, 0.0, 1.0));
        assert_eq!(burn.iter().filter(|&&v| v == 1.0).count(), 100 - 16);
        let img = json!({ "mask": [[{ "u": 0.1, "v": 0.2 }]] });
        assert_eq!(mask_of(&img), Some(vec![vec![[0.1, 0.2]]]));
        assert_eq!(mask_of(&json!({ "mask": [] })), None);
    }

    #[test]
    fn svg_pictures_are_drawn_on_white_at_1600() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect x="0" y="0" width="20" height="20" fill="black"/></svg>"#;
        let l = load_any("a.SVG", svg).unwrap();
        assert_eq!((l.img.w, l.img.h), (1600, 800));
        let at = |x: usize, y: usize| &l.img.px[(y * 1600 + x) * 4..(y * 1600 + x) * 4 + 4];
        assert_eq!((at(10, 10), at(1500, 700)), (&[0, 0, 0, 255][..], &[255, 255, 255, 255][..]));
        assert!(matches!(load_any("b.svg", b"<svg"), Err(Fail::Broken)));
    }

    #[test]
    fn numbers_like_json_stringify() {
        assert_eq!((jn(6.0), jn(0.5), jn(-2.0)), (json!(6), json!(0.5), json!(-2)));
        assert_eq!(serde_json::to_string(&jn(28.0)).unwrap(), "28");
    }
}
