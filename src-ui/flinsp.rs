//! FIRMWARE-DATEI PRÜFEN (Bytes) – vorher inspectBin/inspectHex/findVersion in src/ui/flashPage.ts.
//!
//! .bin (ESP32-Familie): Chip aus dem Kopf, Komplettdatei oder nur App, Ziel-Adresse, Flash-Größe, Version.
//! .hex (Arduino/GRBL): Größe, Version. Ergebnis als dasselbe Objekt wie vorher (flashpw.rs liest es mit file_from_js).
//! Die Regeln sind Zeichen für Zeichen wie die alten JS-Ausdrücke (Suchmuster, parseInt, trim, Bit-Schieben in 32 Bit).
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::Array;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const MB: f64 = 1048576.0;

fn tr(t: &JsValue, k: &str, kv: &[(&str, JsValue)]) -> R<JsValue> {
    let mut a = vec![JsValue::from(k)];
    if !kv.is_empty() {
        a.push(obj(kv));
    }
    fcall(t, &JsValue::NULL, &a, "t")
}
fn esp_chip(id: i64) -> Option<&'static str> {
    Some(match id {
        0 => "ESP32",
        2 => "ESP32-S2",
        9 => "ESP32-S3",
        5 => "ESP32-C3",
        12 => "ESP32-C2",
        13 => "ESP32-C6",
        16 => "ESP32-H2",
        _ => return None,
    })
}
/// `"0x" + n.toString(16).toUpperCase()`
fn hex(n: i64) -> String {
    format!("0x{n:X}")
}
/// `(n / 1048576).toFixed(n >= 1048576 ? 1 : 2) + " MB"` (n ist hier immer eine ganze Zahl MB)
fn mb(n: f64) -> String {
    let v = n / MB;
    if n >= MB {
        format!("{v:.1} MB")
    } else {
        format!("{v:.2} MB")
    }
}

/// Leerzeichen wie in JS (trim, parseInt)
pub(crate) fn js_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}
fn line_term(c: u16) -> bool {
    matches!(c, 0x0A | 0x0D | 0x2028 | 0x2029)
}
/// `parseInt(s, 16)` für zwei UTF-16-Einheiten (NaN = None)
fn parse_int16_u16(u: &[u16]) -> Option<f64> {
    let s: Vec<char> = u.iter().map(|&x| char::from_u32(x as u32).unwrap_or('\u{FFFD}')).collect();
    parse_int16(&s)
}
fn parse_int16(s: &[char]) -> Option<f64> {
    let mut i = 0;
    while i < s.len() && js_ws(s[i]) {
        i += 1;
    }
    let mut neg = false;
    if i < s.len() && (s[i] == '-' || s[i] == '+') {
        neg = s[i] == '-';
        i += 1;
    }
    if i + 1 < s.len() && s[i] == '0' && (s[i + 1] == 'x' || s[i + 1] == 'X') {
        i += 2;
    }
    let mut v: f64 = 0.0;
    let mut any = false;
    while i < s.len() {
        let Some(d) = s[i].to_digit(16) else { break };
        v = v * 16.0 + d as f64;
        any = true;
        i += 1;
    }
    if !any {
        return None;
    }
    Some(if neg { -v } else { v })
}
/// JS ToInt32
fn i32_of(v: Option<f64>) -> i32 {
    match v {
        Some(f) if f.is_finite() => {
            let m = f.trunc().rem_euclid(4294967296.0);
            (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i64 as i32
        }
        _ => 0,
    }
}

// ---- Suchmuster der Versionssuche (global, links zuerst, gierig, ohne Überlappung) ----
fn is_d(c: u8) -> bool {
    c.is_ascii_digit()
}
fn digits(t: &[u8], mut i: usize) -> Option<usize> {
    let s = i;
    while i < t.len() && is_d(t[i]) {
        i += 1;
    }
    (i > s).then_some(i)
}
/// /MKS DLC32[ A-Za-z]*/
fn m_mks(t: &[u8], i: usize) -> Option<usize> {
    let p = b"MKS DLC32";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    while j < t.len() && (t[j] == b' ' || t[j].is_ascii_alphabetic()) {
        j += 1;
    }
    Some(j)
}
/// /FluidNC v?\d+\.\d+\.\d+/
fn m_fluid(t: &[u8], i: usize) -> Option<usize> {
    let p = b"FluidNC ";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    if j < t.len() && t[j] == b'v' {
        j += 1;
    }
    let j = digits(t, j)?;
    if t.get(j) != Some(&b'.') {
        return None;
    }
    let j = digits(t, j + 1)?;
    if t.get(j) != Some(&b'.') {
        return None;
    }
    digits(t, j + 1)
}
/// /Grbl[ _]?\d\.\d[a-z]?/
fn m_grbl(t: &[u8], i: usize) -> Option<usize> {
    let p = b"Grbl";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    if j < t.len() && (t[j] == b' ' || t[j] == b'_') {
        j += 1;
    }
    if !(j + 2 < t.len() && is_d(t[j]) && t[j + 1] == b'.' && is_d(t[j + 2])) {
        return None;
    }
    j += 3;
    if j < t.len() && t[j].is_ascii_lowercase() {
        j += 1;
    }
    Some(j)
}
/// /grblHAL[ \d.a-z]*/
fn m_hal(t: &[u8], i: usize) -> Option<usize> {
    let p = b"grblHAL";
    if !t[i..].starts_with(p) {
        return None;
    }
    let mut j = i + p.len();
    while j < t.len() && (t[j] == b' ' || is_d(t[j]) || t[j] == b'.' || t[j].is_ascii_lowercase()) {
        j += 1;
    }
    Some(j)
}
fn all_matches(t: &[u8], m: fn(&[u8], usize) -> Option<usize>) -> Vec<&str> {
    let mut out = vec![];
    let mut i = 0;
    while i < t.len() {
        match m(t, i) {
            Some(e) => {
                out.push(std::str::from_utf8(&t[i..e]).unwrap_or(""));
                i = e.max(i + 1);
            }
            None => i += 1,
        }
    }
    out
}
/// `fileName.match(/V\d+\.\d+(\.\d+)?/i)?.[0] || ""`
fn version_in_name(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    let dig = |mut i: usize| {
        let s = i;
        while i < c.len() && c[i].is_ascii_digit() {
            i += 1;
        }
        (i > s).then_some(i)
    };
    for i in 0..c.len() {
        if c[i] != 'v' && c[i] != 'V' {
            continue;
        }
        let Some(j) = dig(i + 1) else { continue };
        if c.get(j) != Some(&'.') {
            continue;
        }
        let Some(mut k) = dig(j + 1) else { continue };
        if c.get(k) == Some(&'.') {
            if let Some(e) = dig(k + 1) {
                k = e;
            }
        }
        return c[i..k].iter().collect();
    }
    String::new()
}
/// Lesbare Versionsangaben im Binär-Inhalt suchen (z. B. "MKS DLC32 MAX", "V1.0.10", "Grbl 1.1h")
pub(crate) fn find_version(bytes: &[u8], file_name: &str) -> String {
    let from_name = version_in_name(file_name);
    let n = bytes.len().min(4 * 1048576);
    let text: Vec<u8> = bytes[..n].iter().map(|&c| if (32..127).contains(&c) { c } else { b'\n' }).collect();
    let mut hits: Vec<String> = vec![];
    let ms: [fn(&[u8], usize) -> Option<usize>; 4] = [m_mks, m_fluid, m_grbl, m_hal];
    for m in ms {
        for h in all_matches(&text, m) {
            if h.len() < 40 {
                let s = h.trim_matches(js_ws).to_string();
                if !hits.contains(&s) {
                    hits.push(s);
                }
            }
            if hits.len() > 3 {
                break;
            }
        }
    }
    // Version aus dem Dateinamen nur, wenn sie nicht schon im Inhalt steckt
    if !from_name.is_empty() {
        let low = from_name.to_lowercase();
        let want = low.strip_prefix('v').unwrap_or(&low);
        if !hits.iter().any(|h| h.to_lowercase().contains(want)) {
            hits.push(from_name);
        }
    }
    hits.truncate(3);
    hits.join(" · ")
}

fn result(kv: Vec<(&str, JsValue)>) -> JsValue {
    obj(&kv)
}

/// .bin prüfen; t = Übersetzung (Schlüssel, Werte)
#[wasm_bindgen]
pub fn flash_inspect_bin(t: JsValue, bytes: &[u8], name: &str, path: &str) -> Result<JsValue, JsValue> {
    let w = Array::new();
    let at = |i: usize| bytes.get(i).copied().map(|b| b as i64).unwrap_or(0);
    let hdr: i64 = if bytes.first() == Some(&0xe9) {
        0
    } else if bytes.len() > 0x1010 && bytes[0x1000] == 0xe9 {
        0x1000
    } else {
        -1
    };
    if hdr < 0 {
        w.push(&tr(&t, "fl.warn.noHeader", &[])?);
    }
    let chip_id = (hdr >= 0).then(|| at(hdr as usize + 12) | (at(hdr as usize + 13) << 8));
    let chip = match chip_id {
        Some(id) => esp_chip(id).map(String::from).unwrap_or_else(|| format!("ESP ({id})")),
        None => "?".into(),
    };
    // Komplettdatei = Partitionstabelle bei 0x8000
    let merged = bytes.len() > 0x8002 && bytes[0x8000] == 0xaa && bytes[0x8001] == 0x50;
    // Bootloader liegt beim ESP32 bei 0x1000, bei S2/S3/C3 bei 0x0
    let offset: i64 = if merged || (hdr >= 0 && chip_id != Some(0) && bytes.len() < 0x8000) { 0 } else { 0x10000 };
    let fs_code = if hdr >= 0 { at(hdr as usize + 3) >> 4 } else { 2 };
    let flash_size = if (0..8).contains(&fs_code) { (1i64 << fs_code) as f64 * MB } else { 4.0 * MB };
    if !merged {
        w.push(&tr(&t, "fl.warn.appOnly", &[("o", hex(offset).into())])?);
    }
    if bytes.len() as f64 + offset as f64 > flash_size {
        w.push(&tr(&t, "fl.warn.tooBig", &[("s", mb(flash_size).into())])?);
    }
    Ok(result(vec![
        ("path", path.into()),
        ("name", name.into()),
        ("kind", "esp".into()),
        ("size", (bytes.len() as f64).into()),
        ("chip", chip.into()),
        ("chipId", chip_id.map(|v| JsValue::from(v as f64)).unwrap_or(JsValue::NULL)),
        ("merged", merged.into()),
        ("offset", (offset as f64).into()),
        ("flashSize", flash_size.into()),
        ("version", find_version(bytes, name).into()),
        ("warnings", w.into()),
    ]))
}

/// .hex prüfen (Intel-HEX); t = Übersetzung
#[wasm_bindgen]
pub fn flash_inspect_hex(t: JsValue, text: &str, name: &str, path: &str) -> Result<JsValue, JsValue> {
    let w = Array::new();
    let mut max: f64 = 0.0;
    let mut data: HashMap<i64, Option<f64>> = HashMap::new();
    let mut base: i32 = 0;
    // text.split(/\r?\n/)
    for raw0 in text.split('\n') {
        let raw = raw0.strip_suffix('\r').unwrap_or(raw0);
        let l = raw.trim_matches(js_ws);
        let Some(rest) = l.strip_prefix(':') else { continue };
        // l.slice(1).match(/../g)?.map(x => parseInt(x, 16)) || []
        // „.“ passt auf eine UTF-16-Einheit (ohne Zeilenende)
        let ch: Vec<u16> = rest.encode_utf16().collect();
        let mut b: Vec<Option<f64>> = vec![];
        let mut i = 0;
        while i + 1 < ch.len() {
            if !line_term(ch[i]) && !line_term(ch[i + 1]) {
                b.push(parse_int16_u16(&ch[i..i + 2]));
                i += 2;
            } else {
                i += 1;
            }
        }
        if b.len() < 5 {
            continue;
        }
        let g = |k: usize| b.get(k).copied().flatten();
        let addr = (i32_of(g(1)) << 8) | i32_of(g(2));
        let ty = g(3);
        if ty == Some(0.0) {
            let n = g(0).unwrap_or(f64::NAN);
            let mut k = 0.0;
            while k < n {
                let idx = base as i64 + addr as i64 + k as i64;
                // b[4 + i]: fehlt -> undefined
                let v = if 4 + (k as usize) < b.len() { Some(b[4 + k as usize].unwrap_or(f64::NAN)) } else { None };
                data.insert(idx, v);
                k += 1.0;
            }
            let end = base as f64 + addr as f64 + n;
            max = if max.is_nan() || end.is_nan() { f64::NAN } else { max.max(end) };
        } else if ty == Some(2.0) {
            base = ((i32_of(g(4)) << 8) | i32_of(g(5))).wrapping_shl(4);
        } else if ty == Some(4.0) {
            base = ((i32_of(g(4)) << 8) | i32_of(g(5))).wrapping_shl(16);
        }
    }
    // Uint8Array.from({ length: max }, (_, i) => data[i] ?? 0xff) – gelesen werden davon nur die ersten 4 MB
    let len = if max.is_finite() && max > 0.0 { (max as usize).min(4 * 1048576) } else { 0 };
    let mut bytes = vec![0u8; len];
    for (i, slot) in bytes.iter_mut().enumerate() {
        *slot = match data.get(&(i as i64)) {
            Some(Some(v)) => {
                if v.is_finite() {
                    (v.trunc().rem_euclid(256.0)) as u8
                } else {
                    0
                }
            }
            _ => 0xff,
        };
    }
    if !(max != 0.0 && !max.is_nan()) {
        w.push(&tr(&t, "fl.warn.noHex", &[])?);
    }
    Ok(result(vec![
        ("path", path.into()),
        ("name", name.into()),
        ("kind", "avr".into()),
        ("size", max.into()),
        ("chip", "ATmega328P (Arduino Uno/Nano)".into()),
        ("chipId", JsValue::NULL),
        ("merged", false.into()),
        ("offset", 0.into()),
        ("flashSize", 32768.into()),
        ("version", find_version(&bytes, name).into()),
        ("warnings", w.into()),
    ]))
}
