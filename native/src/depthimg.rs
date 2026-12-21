//! TIEFENKARTEN fürs Relief: hell = hoch, mit allen Stufen der Datei. Ein Bild mit 8 Bit hat höchstens 256 Höhen; auf einem
//! tiefen Relief sieht man sie als Treppe. PNG und TIFF mit 16 Bit haben bis zu 65536, TIFF aus Blender oder mit
//! Geländehöhen Kommazahlen oder ganze Zahlen in beliebigem Bereich (auch unter null).
//!  - 8 Bit: genau wie bisher (imgwin::trace_gray), Zwillinge zur alten Fassung
//!  - mehr: Grauwerte 0 … 1 als f32, auf Weiß, höchstens `imgwin::TRACE_SIDE` Punkte lang
//! Welche Höhe daraus wird, rechnet relief.rs. Hier nur Lesen, ohne Oberfläche.
use crate::picture::{self, Fail, MAX_PIXELS, MAX_SIDE};
use image::{DynamicImage, ImageBuffer, Luma};
use std::io::Cursor;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

/// Grauwerte 0 … 1, Zeile 0 = oben
#[derive(Debug)]
pub struct Depth {
    pub gray: Vec<f32>,
    pub w: usize,
    pub h: usize,
    /// so viele verschiedene Helligkeiten hat die Datei
    pub tones: usize,
    /// wirklich mehr als 8 Bit
    pub fine: bool,
}

pub fn read(bytes: &[u8]) -> Result<Depth, Fail> {
    let img = picture::open(bytes)?;
    let deep = !matches!(img, DynamicImage::ImageLuma8(_) | DynamicImage::ImageLumaA8(_) | DynamicImage::ImageRgb8(_) | DynamicImage::ImageRgba8(_));
    if deep {
        let (gray, w, h) = gray_of(&img);
        let tones = tones(gray.iter().map(|v| (*v * 65535.0).round() as u16));
        // 8 Bit, nur in einer 16-Bit-Datei gespeichert: ohne neue Stufen wie ein gewöhnliches Bild
        if tones > 256 {
            let (gray, w, h) = shrink(gray, w, h);
            return Ok(Depth { gray, w, h, tones, fine: true });
        }
    }
    let rgba = img.into_rgba8();
    let img = picture::Rgba { w: rgba.width(), h: rgba.height(), px: rgba.into_raw() };
    let tones = tones(img.px.chunks_exact(4).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).round() as u16));
    let (g, w, h, _) = crate::imgwin::trace_gray(&img);
    Ok(Depth { gray: g.iter().map(|v| (*v as f64 / 255.0) as f32).collect(), w, h, tones, fine: false })
}

fn tones(v: impl Iterator<Item = u16>) -> usize {
    let mut seen = vec![false; 65536];
    v.for_each(|k| seen[k as usize] = true);
    seen.iter().filter(|s| **s).count()
}

/// Graustufen wie sonst (0,299 / 0,587 / 0,114), Durchsichtiges auf Weiß
fn gray_of(img: &DynamicImage) -> (Vec<f32>, u32, u32) {
    let px = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let gray = match img {
        DynamicImage::ImageLuma16(g) => g.as_raw().iter().map(|v| *v as f32 / 65535.0).collect(),
        _ => {
            let c = img.to_rgba32f();
            c.pixels()
                .map(|p| {
                    let [r, g, b, a] = p.0.map(px);
                    // alle drei gleich: genau dieser Wert, ohne Rundung der drei Faktoren
                    let y = if r == g && g == b { r } else { 0.299 * r + 0.587 * g + 0.114 * b };
                    y * a + (1.0 - a)
                })
                .collect()
        }
    };
    (gray, img.width(), img.height())
}

fn shrink(gray: Vec<f32>, w: u32, h: u32) -> (Vec<f32>, usize, usize) {
    let k = crate::imgwin::TRACE_SIDE / w.max(h) as f64;
    if k >= 1.0 {
        return (gray, w as usize, h as usize);
    }
    let to = |v: u32| (v as f64 * k).round().max(1.0) as u32;
    let Some(buf) = ImageBuffer::<Luma<f32>, _>::from_raw(w, h, gray) else { return (vec![], 0, 0) };
    let out = image::imageops::resize(&buf, to(w), to(h), image::imageops::FilterType::Triangle);
    let (w, h) = (out.width() as usize, out.height() as usize);
    (out.into_raw(), w, h)
}

/// Drehung eines TIFF (steht nicht in EXIF, sondern im TIFF selbst)
pub fn tiff_turn(bytes: &[u8]) -> image::metadata::Orientation {
    let turn = Decoder::new(Cursor::new(bytes)).ok().and_then(|mut d| d.find_tag_unsigned::<u8>(Tag::Orientation).ok().flatten());
    turn.and_then(image::metadata::Orientation::from_exif).unwrap_or(image::metadata::Orientation::NoTransforms)
}

/// TIFF mit einem Kanal, den das image-Paket nicht liest (Kommazahlen, Vorzeichen, 32 und 64 Bit): tiefster Punkt = 0,
/// höchster = 1, mit 16 Bit. Punkte ohne Messwert liegen ganz unten. None = gewöhnliches Bild
pub fn tiff_heights(bytes: &[u8]) -> Result<Option<DynamicImage>, Fail> {
    let Ok(d) = Decoder::new(Cursor::new(bytes)) else { return Ok(None) };
    let mut lim = Limits::default();
    lim.decoding_buffer_size = (MAX_PIXELS * 8) as usize;
    lim.intermediate_buffer_size = lim.decoding_buffer_size;
    let mut d = d.with_limits(lim);
    let Ok(tiff::ColorType::Gray(bits)) = d.colortype() else { return Ok(None) };
    let signed = !matches!(d.find_tag_unsigned::<u16>(Tag::SampleFormat), Ok(None | Some(1)));
    if bits <= 16 && !signed {
        return Ok(None);
    }
    let (w, h) = d.dimensions().map_err(|_| Fail::Broken)?;
    if w == 0 || h == 0 {
        return Err(Fail::Broken);
    }
    if w > MAX_SIDE || h > MAX_SIDE || w as u64 * h as u64 > MAX_PIXELS {
        return Err(Fail::TooBig(w, h));
    }
    let none = d.get_tag_ascii_string(Tag::GdalNodata).ok().and_then(|t| t.trim_matches(['\0', ' ']).parse::<f64>().ok());
    let v: Vec<f64> = match d.read_image() {
        Ok(DecodingResult::F16(v)) => v.iter().map(|x| x.to_f64()).collect(),
        Ok(DecodingResult::F32(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::F64(v)) => v,
        Ok(DecodingResult::I8(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::I16(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::I32(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::I64(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::U8(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::U16(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::U32(v)) => v.iter().map(|x| *x as f64).collect(),
        Ok(DecodingResult::U64(v)) => v.iter().map(|x| *x as f64).collect(),
        Err(tiff::TiffError::UnsupportedError(_)) => return Err(Fail::TiffKind),
        Err(tiff::TiffError::LimitsExceeded) => return Err(Fail::TooBig(w, h)),
        Err(_) => return Err(Fail::Broken),
    };
    let px = spread(&v, none);
    let Some(buf) = ImageBuffer::<Luma<u16>, _>::from_raw(w, h, px) else { return Err(Fail::Broken) };
    let mut img = DynamicImage::ImageLuma16(buf);
    img.apply_orientation(tiff_turn(bytes));
    Ok(Some(img))
}

/// auf 0 … 65535 strecken; ohne Messwert (`none`, keine Zahl, riesig) = 0
fn spread(v: &[f64], none: Option<f64>) -> Vec<u16> {
    let ok = |x: f64| x.is_finite() && x.abs() < 1e30 && none.is_none_or(|n| (x - n).abs() > 1e-6 * n.abs().max(1.0));
    let (lo, hi) = v.iter().filter(|x| ok(**x)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    let k = if hi > lo { 65535.0 / (hi - lo) } else { 0.0 };
    v.iter().map(|x| if ok(*x) { ((x - lo) * k).round() as u16 } else { 0 }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reliefcam::{self as rc, ReliefOpts, Src};
    use tiff::encoder::{colortype, TiffEncoder};

    fn png16(w: u32, h: u32, px: Vec<u16>) -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        DynamicImage::ImageLuma16(ImageBuffer::from_raw(w, h, px).unwrap()).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }
    fn tif<C: colortype::ColorType>(w: u32, h: u32, px: &[C::Inner], none: Option<&str>) -> Vec<u8>
    where
        [C::Inner]: tiff::encoder::TiffValue,
    {
        let mut out = Cursor::new(vec![]);
        let mut e = TiffEncoder::new(&mut out).unwrap();
        let mut i = e.new_image::<C>(w, h).unwrap();
        if let Some(n) = none {
            i.encoder().write_tag(Tag::GdalNodata, n).unwrap();
        }
        i.write_data(px).unwrap();
        out.into_inner()
    }

    #[test]
    fn sixteen_bits_stay_sixteen_bits() {
        let ramp: Vec<u16> = (0..64 * 32).map(|i| 1000 + i as u16 * 3).collect();
        for b in [png16(64, 32, ramp.clone()), tif::<colortype::Gray16>(64, 32, &ramp, None)] {
            let d = read(&b).unwrap();
            assert_eq!((d.w, d.h, d.tones, d.fine), (64, 32, 2048, true));
            assert!(d.gray.iter().zip(&ramp).all(|(g, r)| (*g as f64 * 65535.0 - *r as f64).abs() < 0.01));
        }
        // Farbe mit 16 Bit
        let rgb: Vec<u16> = ramp.iter().flat_map(|v| [*v; 3]).collect();
        assert_eq!(read(&tif::<colortype::RGB16>(64, 32, &rgb, None)).unwrap().tones, 2048);
    }

    #[test]
    fn eight_bits_as_before() {
        let px: Vec<u8> = (0..60 * 20).map(|i| (i % 60 * 4) as u8).collect();
        let rgba = picture::Rgba { w: 60, h: 20, px: px.iter().flat_map(|v| [*v, *v, *v, 255]).collect() };
        let old: Vec<f32> = crate::imgwin::trace_gray(&rgba).0.iter().map(|v| (*v as f64 / 255.0) as f32).collect();
        let mut png = Cursor::new(vec![]);
        DynamicImage::ImageLuma8(ImageBuffer::from_raw(60, 20, px.clone()).unwrap()).write_to(&mut png, image::ImageFormat::Png).unwrap();
        for b in [png.into_inner(), tif::<colortype::Gray8>(60, 20, &px, None), png16(60, 20, px.iter().map(|v| *v as u16 * 257).collect())] {
            let d = read(&b).unwrap();
            assert_eq!((d.tones, d.fine), (60, false));
            assert_eq!(d.gray, old);
        }
    }

    /// Höhen in Metern, auch unter null, mit Löchern ohne Messwert
    #[test]
    fn heights_in_any_range() {
        let mut f: Vec<f32> = (0..50 * 40).map(|i| -12.5 + i as f32 * 0.25).collect();
        (f[7], f[8], f[9]) = (f32::NAN, -9999.0, f32::MIN);
        let d = read(&tif::<colortype::Gray32Float>(50, 40, &f, Some("-9999"))).unwrap();
        assert!(d.fine && d.gray[7] == 0.0 && d.gray[8] == 0.0 && d.gray[9] == 0.0 && d.gray[0] == 0.0);
        assert!((d.gray[1000] as f64 - 1000.0 / 1999.0).abs() < 1e-4 && d.gray[1999] == 1.0);
        let i: Vec<i16> = (0..50 * 40).map(|i| i as i16 - 400).collect();
        let d = read(&tif::<colortype::GrayI16>(50, 40, &i, None)).unwrap();
        assert!(d.fine && d.gray[0] == 0.0 && d.gray[1999] == 1.0 && d.tones == 2000);
        // überall gleich hoch: kein Absturz, gewöhnliches (flaches) Bild
        assert!(!read(&tif::<colortype::Gray32Float>(4, 4, &[3.0; 16], None)).unwrap().fine);
        // als Bild zum Gravieren geht dieselbe Datei auch
        assert_eq!(picture::decode(&tif::<colortype::GrayI16>(50, 40, &i, None)).unwrap().px[..4], [0, 0, 0, 255]);
    }

    #[test]
    fn broken_files_are_refused() {
        let b = tif::<colortype::Gray32Float>(50, 40, &[1.0; 2000], None);
        for n in [0, 4, 8, 20, 200, b.len() / 2, b.len() - 3] {
            assert!(read(&b[..n]).is_err(), "{n}");
        }
        for i in 0..b.len().min(400) {
            let mut c = b.clone();
            c[i] ^= 0xff;
            let _ = read(&c);
        }
    }

    /// Spitze bleibt Spitze, und die Höhen sind feiner als mit 8 Bit
    #[test]
    fn the_relief_uses_every_step() {
        let (w, h) = (200usize, 100usize);
        let cone = |x: usize, y: usize| 1.0 - ((x as f64 - 100.0).hypot(y as f64 - 50.0) / 112.0);
        let px: Vec<f64> = (0..w * h).map(|i| cone(i % w, i / w)).collect();
        let heights = |b: &[u8]| {
            let d = read(b).unwrap();
            let src = Src::Image { small: d.gray.clone(), gray: d.gray, w: d.w, h: d.h, pw: d.w, ph: d.h, exact: d.fine };
            let mut o = ReliefOpts::load(None);
            for (k, v) in [("w", 200.0), ("h", 100.0), ("depth", 20.0), ("smooth", 0.0)] {
                o.set(k, serde_json::json!(v));
            }
            rc::build(&o, &src, 201.0, false).unwrap().field.z
        };
        let fine = heights(&png16(200, 100, px.iter().map(|v| (v * 65535.0) as u16).collect()));
        let coarse = heights(&png16(200, 100, px.iter().map(|v| (v * 255.0) as u16 * 257).collect()));
        let top = |z: &[f32]| z.iter().filter(|v| **v > -0.05).count();
        assert!(top(&fine) <= 1 && top(&coarse) > 5, "{} {}", top(&fine), top(&coarse));
        let low = fine.iter().fold(0f32, |a, b| a.min(*b));
        assert!((low + 20.0).abs() < 1e-3, "{low}");
    }
}
