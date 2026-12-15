//! GEMERKTE ANSICHT wie in der App, unter denselben Schlüsseln, aber nur in der eigenen Datei (natstore.rs):
//! Filter und zugeklappte Gruppen der Werkzeug-Liste (toolh.rs), „Erweitert“ offen (rpwire.rs, gelesen in rpsect.rs),
//! letzter Reiter unter „Einrichten“ (tabsEngine.ts) und das Bild vom leeren Bett der Material-Erkennung (matw.rs).
use crate::matwin::Img;
use crate::setuptab::Sub;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const KEY_FILTER: &str = "cnc_craft_tool_filter";
pub const KEY_CLOSED: &str = "cnc_craft_tool_groups_closed";
pub const KEY_ADV: &str = "cnc_craft_mill_advanced";
pub const KEY_SETUP: &str = "cnc_craft_setup_tab";
pub const KEY_REF: &str = "cnc_craft_camera_ref";

/// gespeicherter Filter; unbekannte Art = alle
pub fn filter(saved: Option<&str>) -> String {
    saved.filter(|s| crate::libdata::TOOL_TYPES.contains(s)).unwrap_or("all").to_string()
}
pub fn closed(saved: Option<&Value>) -> BTreeSet<String> {
    saved.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).filter(|s| crate::libdata::TOOL_TYPES.contains(s)).map(str::to_string).collect()).unwrap_or_default()
}

/// Reiter unter „Einrichten“ mit den Kennungen der App (data-tab in index.html); „Programm“ gibt es nur hier
const TABS: [(Sub, &str); 4] = [(Sub::Calibrate, "tab-calibrate"), (Sub::Flash, "tab-flash"), (Sub::Wiring, "tab-wiring"), (Sub::Program, "nat-program")];
pub fn sub_key(s: Sub) -> &'static str {
    TABS.iter().find(|x| x.0 == s).map_or("", |x| x.1)
}
pub fn sub_of(saved: Option<&str>) -> Sub {
    TABS.iter().find(|x| Some(x.1) == saved).map_or(Sub::Calibrate, |x| x.0)
}

/// Bild vom leeren Bett als Text (JPEG als Daten-URL, Felder wie in der App)
pub fn ref_text(img: &Img, bed: (f64, f64), calib_date: &Value, when: &str) -> Option<String> {
    use base64::Engine;
    let rgb: Vec<u8> = img.data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let pic = image::RgbImage::from_raw(img.w as u32, img.h as u32, rgb)?;
    let mut out = std::io::Cursor::new(vec![]);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&pic).ok()?;
    let jpg = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out.into_inner()));
    Some(json!({ "jpg": jpg, "w": img.w, "h": img.h, "bedW": bed.0, "bedH": bed.1, "calibDate": calib_date, "date": when }).to_string())
}

pub type Ref = (Img, (f64, f64), Value, String);
/// zurück; passt die Größe nicht zum Bild, gilt es nicht
pub fn ref_read(v: &Value) -> Option<Ref> {
    use base64::Engine;
    let b = v["jpg"].as_str()?.strip_prefix("data:image/jpeg;base64,")?;
    if b.len() > 8 * 1024 * 1024 {
        return None;
    }
    let b = base64::engine::general_purpose::STANDARD.decode(b).ok()?;
    let (w, h) = (v["w"].as_u64()? as u32, v["h"].as_u64()? as u32);
    if !(1..=600).contains(&w) || !(1..=600).contains(&h) {
        return None;
    }
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(b), image::ImageFormat::Jpeg);
    let mut lim = image::Limits::default();
    (lim.max_image_width, lim.max_image_height) = (Some(w), Some(h));
    r.limits(lim);
    let pic = r.decode().ok()?.to_rgba8();
    if pic.dimensions() != (w, h) {
        return None;
    }
    let size = |k: &str| v[k].as_f64().filter(|x| x.is_finite() && *x > 0.0);
    Some((Img { w: w as usize, h: h as usize, data: pic.into_raw() }, (size("bedW")?, size("bedH")?), v["calibDate"].clone(), v["date"].as_str().unwrap_or("").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_groups_and_tab_come_back() {
        assert_eq!(filter(Some("vbit")), "vbit");
        assert_eq!(filter(Some("<b>")), "all");
        assert_eq!(filter(None), "all");
        assert_eq!(closed(Some(&json!(["vbit", "x", 3]))).into_iter().collect::<Vec<_>>(), ["vbit"]);
        for (s, k) in TABS {
            assert_eq!(sub_of(Some(sub_key(s))), s);
            if s != Sub::Program {
                assert!(include_str!("../../index.html").contains(&format!("data-tab=\"{k}\"")), "{k}");
            }
        }
        assert_eq!(sub_of(None), Sub::Calibrate);
    }

    #[test]
    fn empty_bed_picture_survives_a_restart() {
        let img = Img { w: 60, h: 40, data: (0..2400).flat_map(|i| [(i / 60 * 5) as u8, 90, 120, 255]).collect() };
        let t = ref_text(&img, (300.0, 200.0), &json!("2026-01-01"), "2026-01-02T03:04").unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        let (b, bed, calib, when) = ref_read(&v).unwrap();
        assert_eq!((b.w, b.h, bed, calib, when.as_str()), (60, 40, (300.0, 200.0), json!("2026-01-01"), "2026-01-02T03:04"));
        assert!(b.data.iter().zip(&img.data).all(|(a, b)| a.abs_diff(*b) < 12));
        let mut wrong = v.clone();
        wrong["w"] = json!(61);
        assert!(ref_read(&wrong).is_none());
        assert!(ref_read(&json!({ "jpg": "data:image/jpeg;base64,AAAA", "w": 1, "h": 1, "bedW": 1, "bedH": 1 })).is_none());
    }
}
