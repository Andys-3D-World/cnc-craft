//! LASER-TESTKARTE ABLESEN – die Rechnungen (wie readCells, presetName, presetFromCell in src/testCard.ts und
//! formatScanText in src/scanOffset.ts). Gilt im Rechen-WebAssembly (Befehl "tc_read", für den Zwillings-Test
//! tests/tcReadRust.test.ts) und im Fenster src-ui/tcw.rs (dort über #[path] eingebunden).
//!
//! Die Felder kommen nur aus den Formen der Karte, die auch aus fremden Dateien stammen können: Zahlen werden
//! gelesen wie `Number()` in JavaScript. Das Fenster schickt NaN/Infinity als Text ("NaN"), Number() liest das gleich.
//! Namen werden in UTF-16 gerechnet (slice/trim wie JavaScript), damit auch ein halbes Emoji am Ende gleich ist.

use crate::jsmath::{js_num, to_fixed};
use serde_json::{json, Value};

/// Ein Feld der Karte (ReadCell)
#[derive(Clone, Debug, PartialEq)]
pub struct ReadCell {
    pub r: f64,
    pub c: f64,
    pub power: f64,
    pub speed: f64,
    pub interval: f64,
    pub air: bool,
    pub v: Option<f64>,
    pub scan_mm: Option<f64>,
    pub z_off: Option<f64>,
}

// ---------------------------------------------------------------- Number() wie JavaScript

/// Leerraum, den JavaScript bei trim() und Number() wegnimmt (WhiteSpace + LineTerminator)
pub fn js_space(c: u16) -> bool {
    matches!(c, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}

/// String.prototype.trim auf UTF-16
pub fn js_trim(s: &[u16]) -> &[u16] {
    let a = s.iter().position(|&c| !js_space(c)).unwrap_or(s.len());
    let b = s.iter().rposition(|&c| !js_space(c)).map_or(a, |i| i + 1);
    &s[a..b.max(a)]
}

/// StringToNumber: leer = 0, Infinity, 0x/0o/0b, sonst eine Dezimalzahl – sonst NaN
pub fn string_to_number(s: &str) -> f64 {
    let u: Vec<u16> = s.encode_utf16().collect();
    let t = String::from_utf16_lossy(js_trim(&u));
    if t.is_empty() {
        return 0.0;
    }
    let b = t.as_bytes();
    if b.len() >= 2 && b[0] == b'0' && matches!(b[1], b'x' | b'X' | b'o' | b'O' | b'b' | b'B') {
        let radix = match b[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            _ => 2,
        };
        if b.len() == 2 {
            return f64::NAN;
        }
        let mut v = 0.0f64;
        for &c in &b[2..] {
            match (c as char).to_digit(radix) {
                Some(d) => v = v * radix as f64 + d as f64,
                None => return f64::NAN,
            }
        }
        return v;
    }
    let (neg, rest) = match b[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, &t[..]),
    };
    if rest == "Infinity" {
        return if neg {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    // [Ziffern][.Ziffern][e[+-]Ziffern], mindestens eine Ziffer vor dem e
    let r = rest.as_bytes();
    let mut i = 0;
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < r.len() && r[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - s
    };
    let mut n = digits(&mut i);
    if i < r.len() && r[i] == b'.' {
        i += 1;
        n += digits(&mut i);
    }
    if n == 0 {
        return f64::NAN;
    }
    if i < r.len() && (r[i] == b'e' || r[i] == b'E') {
        i += 1;
        if i < r.len() && (r[i] == b'+' || r[i] == b'-') {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return f64::NAN;
        }
    }
    if i != r.len() {
        return f64::NAN;
    }
    match t.parse::<f64>() {
        Ok(v) => v,
        Err(_) => f64::NAN,
    }
}

/// Nicht-endliche Zahl: JSON kennt NaN/Infinity nicht, darum kommen sie als {"__n": "NaN"} (so schreibt sie auch
/// src-ui/jsval.rs, wenn Rust Werte direkt aus dem Fenster liest)
pub fn tagged(v: Option<&Value>) -> Option<f64> {
    let o = v?.as_object()?;
    if o.len() != 1 {
        return None;
    }
    match o.get("__n")?.as_str()? {
        "NaN" => Some(f64::NAN),
        "Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}

/// Text eines Werts wie String(v) – nur für Number([…]) gebraucht
fn to_str(v: &Value) -> String {
    if let Some(x) = tagged(Some(v)) {
        return js_num(x);
    }
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(to_str).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// Number(v); fehlt der Wert (undefined), ist es NaN
pub fn js_number(v: Option<&Value>) -> f64 {
    if let Some(x) = tagged(v) {
        return x;
    }
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => string_to_number(s),
        Some(a @ Value::Array(_)) => string_to_number(&to_str(a)),
        Some(Value::Object(_)) => f64::NAN,
    }
}

// ---------------------------------------------------------------- Felder lesen

/// Felder eines Bereichs aus den Formen der Karte. cards: je Form {cardCell, laserOverride}. Gleiche Stelle (r, c):
/// die spätere Form gilt. Sortiert nach Zeile, dann Spalte
pub fn read_cells(cards: &[Value], panel: &str) -> Vec<ReadCell> {
    let n = |v: Option<&Value>, min: f64, max: f64| {
        let x = js_number(v);
        if x.is_finite() && x >= min && x <= max {
            x
        } else {
            f64::NAN
        }
    };
    let mut seen: Vec<(String, ReadCell)> = Vec::new();
    for s in cards {
        let (Some(c @ Value::Object(_)), Some(o @ Value::Object(_))) =
            (s.get("cardCell"), s.get("laserOverride"))
        else {
            continue;
        };
        if c.get("p").and_then(|p| p.as_str()) != Some(panel) {
            continue;
        }
        let power = n(o.get("power"), 0.0, 100.0);
        let speed = n(o.get("speed"), 1.0, 100000.0);
        let interval = n(o.get("interval"), 0.01, 10.0);
        let r = n(c.get("r"), 0.0, 99.0);
        let col = n(c.get("c"), 0.0, 99.0);
        if [power, speed, interval, r, col].iter().any(|x| x.is_nan()) {
            continue;
        }
        let fin = |x: f64| if x.is_finite() { Some(x) } else { None };
        let cell = ReadCell {
            r,
            c: col,
            power,
            speed,
            interval,
            air: o.get("air") == Some(&Value::Bool(true)),
            v: fin(js_number(c.get("v"))),
            scan_mm: fin(js_number(o.get("scanMm"))),
            z_off: fin(js_number(o.get("zOff"))),
        };
        let key = format!("{}|{}", js_num(r), js_num(col));
        match seen.iter_mut().find(|(k, _)| *k == key) {
            Some(x) => x.1 = cell,
            None => seen.push((key, cell)),
        }
    }
    let mut out: Vec<ReadCell> = seen.into_iter().map(|(_, c)| c).collect();
    out.sort_by(|a, b| {
        (a.r - b.r)
            .partial_cmp(&0.0)
            .unwrap()
            .then((a.c - b.c).partial_cmp(&0.0).unwrap())
    });
    out
}

/// Aufschrift, Zeilenkopf (leer = keiner) und Tönung eines Felds je Art der Tabelle (wie tc_table in smalldlg.rs)
pub fn label(kind: &str, c: &ReadCell) -> (String, String, String) {
    let (text, head, tint) = match kind {
        "grid" => (
            js_num(c.power),
            js_num(c.speed),
            0.1 + 0.8 * c.power / 100.0,
        ),
        "interval" => (js_num(c.v.unwrap_or(c.interval)), String::new(), 0.45),
        "kerf" => (
            c.v.map_or_else(|| "undefined".into(), js_num),
            String::new(),
            0.3,
        ),
        _ => (
            c.scan_mm.map_or_else(|| "undefined".into(), js_num),
            js_num(c.speed),
            0.3,
        ),
    };
    (text, head, to_fixed(tint, 2))
}

// ---------------------------------------------------------------- Vorlage

fn u16s(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Name der Vorlage: `${m} ${dicke + " mm "}${art} ${leistung} % ${geschw.} mm/min`, höchstens 120 Zeichen (UTF-16)
pub fn preset_name(
    material: &[u16],
    thickness: f64,
    kind_text: &[u16],
    cell: &ReadCell,
) -> Vec<u16> {
    let m = js_trim(material);
    let mut o: Vec<u16> = if m.is_empty() { u16s("?") } else { m.to_vec() };
    o.extend(u16s(" "));
    if thickness > 0.0 {
        o.extend(u16s(&format!("{} mm ", js_num(thickness))));
    }
    o.extend_from_slice(kind_text);
    o.extend(u16s(&format!(
        " {} % {} mm/min",
        js_num(cell.power),
        js_num(cell.speed)
    )));
    o.truncate(120);
    o
}

/// Material der Vorlage: getrimmt, höchstens 60 Zeichen (UTF-16)
pub fn preset_material(material: &[u16]) -> Vec<u16> {
    let m = js_trim(material);
    m[..m.len().min(60)].to_vec()
}

/// Linienabstand der Vorlage: aus dem Linienabstand-Bereich, falls dort ein Feld mit Wert gewählt ist
pub fn preset_interval(cell: &ReadCell, interval: Option<&ReadCell>) -> f64 {
    interval.and_then(|i| i.v).unwrap_or(cell.interval)
}

/// Versatz hin/zurück als Text: "Geschwindigkeit:mm, …" (mm auf drei Stellen, Nullen weg)
pub fn format_scan_text(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .map(|&(speed, mm)| {
            format!(
                "{}:{}",
                js_num(speed),
                js_num(to_fixed(mm, 3).parse::<f64>().unwrap_or(f64::NAN))
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn cell_json(c: &ReadCell) -> Value {
    let mut o = json!({ "r": c.r, "c": c.c, "power": c.power, "speed": c.speed, "interval": c.interval, "air": c.air });
    if let Some(v) = c.v {
        o["v"] = json!(v);
    }
    if let Some(v) = c.scan_mm {
        o["scanMm"] = json!(v);
    }
    if let Some(v) = c.z_off {
        o["zOff"] = json!(v);
    }
    o
}
fn cell_from(v: &Value) -> Result<ReadCell, String> {
    let f = |k: &str| {
        v.get(k)
            .and_then(|x| x.as_f64())
            .ok_or_else(|| format!("tc_read: {k}"))
    };
    Ok(ReadCell {
        r: f("r")?,
        c: f("c")?,
        power: f("power")?,
        speed: f("speed")?,
        interval: f("interval")?,
        air: v.get("air") == Some(&Value::Bool(true)),
        v: v.get("v").and_then(|x| x.as_f64()),
        scan_mm: v.get("scanMm").and_then(|x| x.as_f64()),
        z_off: v.get("zOff").and_then(|x| x.as_f64()),
    })
}
fn codes(a: &Value, k: &str) -> Result<Vec<u16>, String> {
    a.get(k)
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("tc_read: {k}"))?
        .iter()
        .map(|x| {
            x.as_u64()
                .filter(|&n| n <= 0xFFFF)
                .map(|n| n as u16)
                .ok_or_else(|| format!("tc_read: {k}"))
        })
        .collect()
}

/// Befehl "tc_read" (für den Zwillings-Test):
/// {cards, panel} → {cells}; {name: {m, t, k, cell}} → {name} (UTF-16-Zahlen); {mat: [u16]} → {mat};
/// {scan: [[speed, mm]]} → {text}; {label: kind, cell} → {text, head, tint}
pub fn run(a: &Value) -> Result<Value, String> {
    if let Some(cards) = a.get("cards") {
        let cards = cards.as_array().ok_or("tc_read: cards")?;
        let panel = a
            .get("panel")
            .and_then(|p| p.as_str())
            .ok_or("tc_read: panel")?;
        return Ok(
            json!({ "cells": read_cells(cards, panel).iter().map(cell_json).collect::<Vec<_>>() }),
        );
    }
    if let Some(n) = a.get("name") {
        let t = n.get("t").and_then(|x| x.as_f64()).ok_or("tc_read: t")?;
        let cell = cell_from(n.get("cell").ok_or("tc_read: cell")?)?;
        return Ok(json!({ "name": preset_name(&codes(n, "m")?, t, &codes(n, "k")?, &cell) }));
    }
    if a.get("mat").is_some() {
        return Ok(json!({ "mat": preset_material(&codes(a, "mat")?) }));
    }
    if let Some(s) = a.get("scan") {
        let pts = s
            .as_array()
            .ok_or("tc_read: scan")?
            .iter()
            .map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))
            .collect::<Option<Vec<_>>>()
            .ok_or("tc_read: scan")?;
        return Ok(json!({ "text": format_scan_text(&pts) }));
    }
    if let Some(k) = a.get("label").and_then(|x| x.as_str()) {
        let (text, head, tint) = label(k, &cell_from(a.get("cell").ok_or("tc_read: cell")?)?);
        return Ok(json!({ "text": text, "head": head, "tint": tint }));
    }
    Err("tc_read: what".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_like_javascript() {
        for (s, want) in [
            ("", 0.0),
            ("  12 ", 12.0),
            ("0x1A", 26.0),
            ("0b11", 3.0),
            ("1e3", 1000.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("-Infinity", f64::NEG_INFINITY),
            ("\u{FEFF}7", 7.0),
        ] {
            assert_eq!(string_to_number(s), want, "{s}");
        }
        for s in [
            "abc", "1,2", "inf", "nan", "0x", "1e", "e5", ".", "+-1", "\u{85}1", "NaN", "12px",
        ] {
            assert!(string_to_number(s).is_nan(), "{s}");
        }
        assert_eq!(js_number(Some(&json!([]))), 0.0);
        assert_eq!(js_number(Some(&json!([" 5 "]))), 5.0);
        assert!(js_number(Some(&json!([1, 2]))).is_nan());
        assert!(js_number(Some(&json!({}))).is_nan());
        assert!(js_number(None).is_nan());
        assert_eq!(js_number(Some(&Value::Null)), 0.0);
        assert!(js_number(Some(&json!({ "__n": "NaN" }))).is_nan());
        assert_eq!(js_number(Some(&json!([{ "__n": "Infinity" }]))), f64::INFINITY);
    }

    #[test]
    fn cells_names_and_scan() {
        let cards = vec![
            json!({ "cardCell": { "p": "engrave", "r": 1, "c": 0 }, "laserOverride": { "power": 50, "speed": 1000, "interval": 0.1 } }),
            json!({ "cardCell": { "p": "engrave", "r": 0, "c": 1 }, "laserOverride": { "power": "30", "speed": 800, "interval": 0.1, "air": true } }),
            json!({ "cardCell": { "p": "engrave", "r": 0, "c": 1 }, "laserOverride": { "power": 31, "speed": 800, "interval": 0.1 } }),
            json!({ "cardCell": { "p": "engrave", "r": 0, "c": 0 }, "laserOverride": { "power": 101, "speed": 800, "interval": 0.1 } }),
            json!({ "cardCell": { "p": "cut", "r": 0, "c": 0 }, "laserOverride": { "power": 10, "speed": 800, "interval": 0.1 } }),
            json!({ "cardCell": { "p": "engrave", "r": 0, "c": 2 }, "laserOverride": "x" }),
        ];
        let cells = read_cells(&cards, "engrave");
        assert_eq!(cells.len(), 2);
        assert_eq!(
            (cells[0].r, cells[0].c, cells[0].power, cells[0].air),
            (0.0, 1.0, 31.0, false)
        );
        assert_eq!((cells[1].r, cells[1].power), (1.0, 50.0));
        let name = preset_name(&u16s("  Pappel "), 3.0, &u16s("Gravur"), &cells[1]);
        assert_eq!(
            String::from_utf16(&name).unwrap(),
            "Pappel 3 mm Gravur 50 % 1000 mm/min"
        );
        let name = preset_name(&u16s(""), 0.0, &u16s("Cut"), &cells[1]);
        assert_eq!(String::from_utf16(&name).unwrap(), "? Cut 50 % 1000 mm/min");
        // halbes Emoji am Ende bleibt wie in JavaScript stehen
        let long: String = "a".repeat(119) + "😀";
        assert_eq!(
            preset_name(&u16s(&long), 0.0, &u16s("x"), &cells[1]).len(),
            120
        );
        assert_eq!(
            *preset_name(&u16s(&long), 0.0, &u16s("x"), &cells[1])
                .last()
                .unwrap(),
            0xD83D
        );
        assert_eq!(
            format_scan_text(&[(1000.0, 0.12345), (3000.0, -0.0001)]),
            "1000:0.123, 3000:0"
        );
        assert_eq!(
            label("grid", &cells[1]),
            ("50".into(), "1000".into(), "0.50".into())
        );
    }
}
