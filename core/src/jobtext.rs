//! Kleine Helfer für die Aufträge an die G-Code-Rechnung (plasmajob.rs, später Laser und Fräse):
//! Text in G-Code-Kommentaren (`ascii`, früher `ascii` in src/i18n/i18n.ts), Platzhalter einsetzen wie `tMm`
//! und Zahlen/Texte so lesen, wie JavaScript sie umwandelt (`Number(v)`, `String(v)`).

use crate::jsmath::js_num;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

/// Text für einen G-Code-Kommentar: Umlaute umschreiben, Akzente weg, alles andere außer druckbarem ASCII wird „?“
/// (je UTF-16-Zeichen eins, wie im Fenster), Klammern fallen weg
pub fn ascii(s: &str) -> String {
    let mut a = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'ä' => a.push_str("ae"),
            'ö' => a.push_str("oe"),
            'ü' => a.push_str("ue"),
            'Ä' => a.push_str("Ae"),
            'Ö' => a.push_str("Oe"),
            'Ü' => a.push_str("Ue"),
            'ß' => a.push_str("ss"),
            '°' => a.push_str("deg"),
            'Ø' | 'ø' | '⌀' => a.push('D'),
            '×' => a.push('x'),
            '·' | '•' | '–' | '—' => a.push('-'),
            '„' | '“' | '”' | '«' | '»' | '‚' | '‘' | '’' => a.push('\''),
            'ł' => a.push('l'),
            'Ł' => a.push('L'),
            'đ' => a.push('d'),
            'ı' => a.push('i'),
            'Đ' => a.push('D'),
            'æ' => a.push_str("ae"),
            'œ' => a.push_str("oe"),
            _ => a.push(c),
        }
    }
    let mut out = String::with_capacity(a.len());
    for c in a.nfd() {
        if ('\u{300}'..='\u{36f}').contains(&c) || c == '(' || c == ')' {
            continue;
        }
        if (' '..='~').contains(&c) {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('?');
            }
        }
    }
    out
}

/// Platzhalter `{name}` der Reihe nach ersetzen (wie tMm/t mit Werten)
pub fn fill(tpl: &str, params: &[(&str, String)]) -> String {
    let mut s = tpl.to_string();
    for (k, v) in params {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

/// `Number(v)` in JavaScript (fehlt = NaN)
pub fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => str_number(s),
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => match &a[0] {
                Value::Array(_) | Value::Object(_) => f64::NAN,
                x => js_number(Some(x)),
            },
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}

fn str_number(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (p, radix) in [("0x", 16), ("0X", 16), ("0o", 8), ("0O", 8), ("0b", 2), ("0B", 2)] {
        if let Some(d) = t.strip_prefix(p) {
            return if d.is_empty() {
                f64::NAN
            } else {
                u128::from_str_radix(d, radix).map(|x| x as f64).unwrap_or(f64::NAN)
            };
        }
    }
    // nur Ziffern, Punkt, Vorzeichen, Exponent – kein „inf“, „nan“ oder Unterstrich wie in Rust
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E')) {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// `String(v)` in JavaScript für einfache Werte
pub fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ascii_like_the_window() {
        assert_eq!(ascii("Größe (außen) 3×4 mm"), "Groesse aussen 3x4 mm");
        assert_eq!(ascii("Ø 6 – „gut“ 45°"), "D 6 - 'gut' 45deg");
        assert_eq!(ascii("Łódź Café œuvre"), "Lodz Cafe oeuvre");
        assert_eq!(ascii("Příliš žluťoučký kůň, ďábelské ódy"), "Prilis zlutoucky kun, dabelske ody");
        assert_eq!(ascii("Işık İğne ağaç şablonu, gravação à mão"), "Isik Igne agac sablonu, gravacao a mao");
        // ein Zeichen außerhalb der Grundebene zählt in JavaScript doppelt
        assert_eq!(ascii("a😀b"), "a??b");
        assert_eq!(ascii("日本"), "??");
        assert_eq!(ascii("Tab\there"), "Tab?here");
    }

    #[test]
    fn number_and_string_like_javascript() {
        assert_eq!(js_number(Some(&json!("0.75"))), 0.75);
        assert_eq!(js_number(Some(&json!(" 12 "))), 12.0);
        assert_eq!(js_number(Some(&json!(""))), 0.0);
        assert_eq!(js_number(Some(&json!(null))), 0.0);
        assert_eq!(js_number(Some(&json!(true))), 1.0);
        assert_eq!(js_number(Some(&json!("0x10"))), 16.0);
        assert!(js_number(Some(&json!("abc"))).is_nan());
        assert!(js_number(Some(&json!("inf"))).is_nan());
        assert!(js_number(None).is_nan());
        assert_eq!(js_number(Some(&json!([5]))), 5.0);
        assert_eq!(js_string(&json!(3)), "3");
        assert_eq!(js_string(&json!(1.5)), "1.5");
        assert_eq!(js_string(&json!(true)), "true");
        assert_eq!(
            fill("{i}. {name} {f}", &[("i", "1".into()), ("name", "A{f}".into()), ("f", "9".into())]),
            "1. A9 9"
        );
    }
}
