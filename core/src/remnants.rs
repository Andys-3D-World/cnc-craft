//! RESTSTÜCKE: gespeicherte Material-Platten samt dem, was schon herausgeschnitten ist – wie `src/remnants.ts`
//! (nur die Liste, keine Seite, kein Speicher). Datum prüfen und Namen sortieren gibt der Aufrufer mit (im Fenster
//! `Date.parse` und `localeCompare` des Browsers), damit es genau wie bisher bleibt. Gespeichert wird als JSON in der
//! Reihenfolge und Zahlenschreibweise von `JSON.stringify` (`to_json`).
use crate::jsmath::js_num;
use serde_json::Value;
use std::cmp::Ordering;

pub const MAX_REMNANTS: usize = 60;
/// höchstens so viele UTF-16-Zeichen im Namen (wie `slice(0, 60)` in JS)
pub const MAX_NAME: usize = 60;
const MODES: [&str; 3] = ["mill", "laser", "plasma"];
/// größtes Raster eines Reststücks (Zellen)
const MAX_CELLS: f64 = 8_000_000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Remnant {
    pub name: String,
    pub mode: String,
    pub w: f64,
    pub h: f64,
    pub thick: Option<f64>,
    pub cell: f64,
    pub used: String,
    pub percent: f64,
    pub date: String,
}

/// Leerraum wie String.prototype.trim in JS
fn js_ws(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

/// Zahl aus dem JSON (`typeof v === "number" && isFinite`), sonst NaN
fn fin(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(f64::NAN)
}

/// `[\u0000-\u001f]` → Leerzeichen, trim, die ersten 60 UTF-16-Zeichen
fn clean_name(s: &str) -> String {
    let s: String = s.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
    let mut out = String::new();
    let mut n = 0;
    for c in s.trim_matches(js_ws).chars() {
        let l = c.len_utf16();
        if n + l > MAX_NAME {
            // JS schneidet hier mitten im Zeichen (halbes Ersatzpaar) – das kann Rust nicht abbilden
            if n < MAX_NAME {
                out.push('\u{fffd}');
            }
            break;
        }
        out.push(c);
        n += l;
    }
    out
}

/// `^\d+(,\d+)*$`
fn used_ok(s: &str) -> bool {
    !s.is_empty() && s.split(',').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Ein Eintrag aus dem Speicher, bereinigt. None = nicht brauchbar. date_ok: `!isNaN(Date.parse(s))`
pub fn clean_remnant(raw: &Value, date_ok: &dyn Fn(&str) -> bool) -> Option<Remnant> {
    let o = raw.as_object()?;
    let name = o.get("name").and_then(Value::as_str).map(clean_name).unwrap_or_default();
    let (w, h, cell) = (fin(o.get("w")), fin(o.get("h")), fin(o.get("cell")));
    let mode = o.get("mode").and_then(Value::as_str).filter(|m| MODES.contains(m))?;
    if name.is_empty() || !(w > 0.0) || !(h > 0.0) || !(cell > 0.0) || w > 100000.0 || h > 100000.0 {
        return None;
    }
    if (w / cell).ceil() * (h / cell).ceil() > MAX_CELLS {
        return None;
    }
    let used = o.get("used").and_then(Value::as_str).filter(|u| used_ok(u))?;
    let percent = fin(o.get("percent"));
    let thick = fin(o.get("thick"));
    let date = o.get("date").and_then(Value::as_str).filter(|d| date_ok(d)).unwrap_or("");
    Some(Remnant {
        name,
        mode: mode.to_string(),
        w,
        h,
        thick: (thick > 0.0 && thick <= 1000.0).then_some(thick),
        cell,
        used: used.to_string(),
        percent: if (0.0..=100.0).contains(&percent) { percent } else { 0.0 },
        date: date.to_string(),
    })
}

pub fn clean_remnants(raw: &Value, date_ok: &dyn Fn(&str) -> bool) -> Vec<Remnant> {
    let Some(arr) = raw.as_array() else { return Vec::new() };
    let mut out: Vec<Remnant> = Vec::new();
    for r in arr {
        if let Some(c) = clean_remnant(r, date_ok) {
            if !out.iter().any(|o| o.name == c.name && o.mode == c.mode) {
                out.push(c);
            }
        }
        if out.len() >= MAX_REMNANTS {
            break;
        }
    }
    out
}

/// Hinzufügen oder ersetzen (gleicher Name und gleiche Maschinenart), nach Namen sortiert. None = Liste voll
pub fn put_remnant(
    list: &[Remnant],
    r: &Value,
    date_ok: &dyn Fn(&str) -> bool,
    cmp: &dyn Fn(&str, &str) -> Ordering,
) -> Option<Vec<Remnant>> {
    let c = clean_remnant(r, date_ok)?;
    let mut rest: Vec<Remnant> = list.iter().filter(|o| !(o.name == c.name && o.mode == c.mode)).cloned().collect();
    if rest.len() >= MAX_REMNANTS {
        return None;
    }
    rest.push(c);
    rest.sort_by(|a, b| cmp(&a.name, &b.name));
    Some(rest)
}

pub fn drop_remnant(list: &[Remnant], name: &str, mode: &str) -> Vec<Remnant> {
    list.iter().filter(|o| !(o.name == name && o.mode == mode)).cloned().collect()
}

/// Freie Fläche in m² (für die Liste)
pub fn free_area(r: &Remnant) -> f64 {
    (r.w * r.h * (100.0 - r.percent)) / 100.0 / 1e6
}

impl Remnant {
    /// wie `JSON.stringify` des bereinigten Eintrags (gleiche Reihenfolge, gleiche Zahlen)
    pub fn to_json(&self) -> String {
        let s = |v: &str| serde_json::to_string(v).unwrap_or_default();
        let mut o = format!(
            "{{\"name\":{},\"mode\":{},\"w\":{},\"h\":{}",
            s(&self.name),
            s(&self.mode),
            js_num(self.w),
            js_num(self.h)
        );
        if let Some(t) = self.thick {
            o += &format!(",\"thick\":{}", js_num(t));
        }
        o += &format!(
            ",\"cell\":{},\"used\":{},\"percent\":{},\"date\":{}}}",
            js_num(self.cell),
            s(&self.used),
            js_num(self.percent),
            s(&self.date)
        );
        o
    }
}

pub fn to_json(list: &[Remnant]) -> String {
    format!("[{}]", list.iter().map(Remnant::to_json).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // in den Tests: jedes Datum mit Ziffern gilt, Namen nach Bytes sortiert (die Tests nutzen nur ASCII-Namen)
    fn date_ok(d: &str) -> bool {
        d.starts_with("20")
    }
    fn cmp(a: &str, b: &str) -> Ordering {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
    fn rem(name: &str, extra: Value) -> Value {
        let mut v = json!({ "name": name, "mode": "plasma", "w": 1000, "h": 500, "cell": 0.9, "used": "100,50,200", "percent": 25, "date": "2026-11-24T10:00:00.000Z" });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }

    // wie tests/remnants.test.ts
    #[test]
    fn put_replace_drop_per_machine_type() {
        let mut list = put_remnant(&[], &rem("Stahl 3", json!({})), &date_ok, &cmp).unwrap();
        list = put_remnant(&list, &rem("Alu 2", json!({})), &date_ok, &cmp).unwrap();
        list = put_remnant(&list, &rem("Stahl 3", json!({"mode": "laser"})), &date_ok, &cmp).unwrap();
        let names: Vec<String> = list.iter().map(|r| format!("{}/{}", r.name, r.mode)).collect();
        assert_eq!(names, ["Alu 2/plasma", "Stahl 3/plasma", "Stahl 3/laser"]);
        list = put_remnant(&list, &rem("Stahl 3", json!({"percent": 60})), &date_ok, &cmp).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.iter().find(|r| r.name == "Stahl 3" && r.mode == "plasma").unwrap().percent,
            60.0
        );
        list = drop_remnant(&list, "Stahl 3", "plasma");
        let mut modes: Vec<&str> = list.iter().map(|r| r.mode.as_str()).collect();
        modes.sort();
        assert_eq!(modes, ["laser", "plasma"]);
        let x = clean_remnant(&rem("x", json!({})), &date_ok).unwrap();
        assert!((free_area(&x) - 0.375).abs() < 1e-9);
    }

    #[test]
    fn broken_and_foreign_data_drop_out() {
        let bad = [
            Value::Null,
            json!(5),
            json!({}),
            rem("", json!({})),
            rem("x", json!({"mode": "drucker"})),
            rem("x", json!({"w": -1})),
            rem("x", json!({"cell": 0})),
            rem("x", json!({"used": "1,<img>"})),
            rem("x", json!({"used": ""})),
            rem("x", json!({"w": 1e9})),
            rem("x", json!({"w": 90000, "h": 90000, "cell": 0.5})),
            rem("x", json!({"w": "1000"})),
        ];
        for b in &bad {
            assert_eq!(clean_remnant(b, &date_ok), None, "{b}");
        }
        let long = format!("  <b>Blech</b>\n{}", "x".repeat(200));
        let c = clean_remnant(&rem(&long, json!({"percent": 500, "date": "gestern", "extra": 1})), &date_ok).unwrap();
        assert_eq!(c.name.encode_utf16().count(), MAX_NAME);
        assert!(c.name.starts_with("<b>Blech</b> x"));
        assert_eq!(c.percent, 0.0);
        assert_eq!(c.date, "");
        assert!(!c.to_json().contains("extra"));
        assert!(clean_remnants(&json!("x"), &date_ok).is_empty());
        assert_eq!(
            clean_remnants(
                &json!([rem("a", json!({})), rem("a", json!({})), null, rem("b", json!({}))]),
                &date_ok
            )
            .len(),
            2
        );
    }

    #[test]
    fn list_is_limited() {
        let mut list: Vec<Remnant> = Vec::new();
        for i in 0..MAX_REMNANTS {
            list = put_remnant(&list, &rem(&format!("r{i}"), json!({})), &date_ok, &cmp).unwrap();
        }
        assert_eq!(put_remnant(&list, &rem("noch eins", json!({})), &date_ok, &cmp), None);
        assert!(put_remnant(&list, &rem("r3", json!({"percent": 1})), &date_ok, &cmp).is_some());
        let mut all = serde_json::to_value(
            list.iter()
                .map(|r| serde_json::from_str::<Value>(&r.to_json()).unwrap())
                .collect::<Vec<_>>(),
        )
        .unwrap();
        all.as_array_mut().unwrap().push(rem("zu viel", json!({})));
        assert_eq!(clean_remnants(&all, &date_ok).len(), MAX_REMNANTS);
    }

    #[test]
    fn json_like_js() {
        let c = clean_remnant(&rem("A\u{1}\"b", json!({"thick": 3, "w": 1000.5})), &date_ok).unwrap();
        assert_eq!(
            c.to_json(),
            r#"{"name":"A \"b","mode":"plasma","w":1000.5,"h":500,"thick":3,"cell":0.9,"used":"100,50,200","percent":25,"date":"2026-11-24T10:00:00.000Z"}"#
        );
        let n = clean_remnant(&rem(&"😀".repeat(40), json!({})), &date_ok).unwrap();
        assert_eq!(n.name.encode_utf16().count(), MAX_NAME);
    }
}
