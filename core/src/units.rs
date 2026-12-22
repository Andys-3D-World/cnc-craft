//! LÄNGEN UND EINHEITEN – Zwilling des Rechen-Kerns von `src/units.ts`: getippte Längen lesen (`parseLen`: Punkt oder
//! Komma, Brüche wie `1 1/2`, Einheit dahinter `mm`/`cm`/`in`/`inch`/`zoll`/`"`/`″`/`''`), Längen als Text (`fmtLen`,
//! `fmtLenShort`, `mmText`, `fmtDia`, `fmtLong`, `fmtFeed`), Felder in Zoll (`mmToField`, `fieldToMm`), Pfeiltasten-Schritt
//! in Zoll (`inchStep`), `$13` (`reportsInches`), Jog-Knopf nach dem Umschalten (`jogStepIndex`) und fertige mm-Zahlen in
//! Zoll (`convertNumberText`). Die regulären Ausdrücke sind von Hand nachgebaut.
//!
//! Nur Vergleich, wenn ein Feld im Zoll-Modus gelesen oder geschrieben wird (unitFields.ts, höchstens einmal pro Sekunde).
//! Fälle: `tests/fixtures/units-cases.json.gz`.

use crate::gcodelint::{js_space, js_trim};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::twosided::{js_string, js_to_number};
use serde_json::{json, Value};

pub const MM_PER_IN: f64 = 25.4;

/// Auf 6 Stellen runden, -0 wird 0
fn round6(v: f64) -> f64 {
    let r = js_round(v * 1e6) / 1e6;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}
/// `Number(s)` für Text
fn number(s: &str) -> f64 {
    js_to_number(Some(&json!(s)))
}

pub fn inch_decimals(mm_decimals: f64) -> f64 {
    crate::gcodesim::mx(0.0, crate::gcodesim::mn(5.0, js_round(mm_decimals) + 2.0))
}

/// `toFixed(d)` (d ganzzahlig 0…100); ab 1e21 schreibt JavaScript die Zahl wie String(v)
fn fixed(v: f64, d: f64) -> String {
    if !(v.abs() < 1e21) {
        return js_num(v);
    }
    to_fixed(v, d as usize)
}

/// fmtLen: Länge als Zahl; Zoll bekommt zwei Stellen mehr
pub fn fmt_len(mm: f64, decimals: f64, inch: bool) -> String {
    if !mm.is_finite() {
        return js_num(mm);
    }
    if inch {
        fixed(mm / MM_PER_IN, inch_decimals(decimals))
    } else {
        fixed(mm, decimals)
    }
}
/// fmtLenShort: ohne überflüssige Nullen
pub fn fmt_len_short(mm: f64, decimals: f64, inch: bool) -> String {
    if !mm.is_finite() {
        return js_num(mm);
    }
    js_num(number(&fmt_len(mm, decimals, inch)))
}
pub fn fmt_dia(mm: f64, inch: bool) -> String {
    if inch {
        format!("Ø{} in", fmt_len_short(mm, 2.0, true))
    } else {
        format!("Ø{}", js_num(js_round(mm * 100.0) / 100.0))
    }
}
pub fn fmt_long(mm: f64, inch: bool) -> String {
    if inch {
        format!("{} ft", fixed(mm / 304.8, 2.0))
    } else {
        format!("{} m", fixed(mm / 1000.0, 2.0))
    }
}
pub fn fmt_feed(mm_per_min: f64, decimals: f64, inch: bool) -> String {
    format!("{} {}", fmt_len(mm_per_min, decimals, inch), if inch { "in/min" } else { "mm/min" })
}

fn digits(c: &[char], i: usize) -> usize {
    c[i..].iter().take_while(|ch| ch.is_ascii_digit()).count()
}
/// RE_PLAIN: `^([+-]?)((?:\d+(?:[.,]\d*)?|[.,]\d+))$` → (Vorzeichen minus?, Zahl als Text)
fn plain(c: &[char]) -> Option<(bool, String)> {
    let mut i = 0;
    let neg = c.first() == Some(&'-');
    if matches!(c.first(), Some('+') | Some('-')) {
        i = 1;
    }
    let st = i;
    let n = digits(c, i);
    if n > 0 {
        i += n;
        if i < c.len() && matches!(c[i], '.' | ',') {
            i += 1;
            i += digits(c, i);
        }
    } else {
        if i >= c.len() || !matches!(c[i], '.' | ',') {
            return None;
        }
        i += 1;
        let m = digits(c, i);
        if m == 0 {
            return None;
        }
        i += m;
    }
    if i != c.len() {
        return None;
    }
    Some((neg, c[st..].iter().collect()))
}
/// RE_FRAC: `^([+-]?)(?:(\d+)[ -]+)?(\d+)\s*/\s*(\d+)$` → (minus?, ganzer Teil, Zähler, Nenner)
fn frac(c: &[char]) -> Option<(bool, Option<String>, String, String)> {
    let neg = c.first() == Some(&'-');
    let s0 = usize::from(matches!(c.first(), Some('+') | Some('-')));
    let tail = |i: usize| -> Option<(String, String)> {
        // (\d+)\s*/\s*(\d+)$
        let n = digits(c, i);
        if n == 0 {
            return None;
        }
        let mut j = i + n;
        while j < c.len() && js_space(c[j]) {
            j += 1;
        }
        if j >= c.len() || c[j] != '/' {
            return None;
        }
        j += 1;
        while j < c.len() && js_space(c[j]) {
            j += 1;
        }
        let m = digits(c, j);
        if m == 0 || j + m != c.len() {
            return None;
        }
        Some((c[i..i + n].iter().collect(), c[j..j + m].iter().collect()))
    };
    // mit ganzem Teil: (\d+)[ -]+ – die Trenner-Reihe ist so lang wie möglich, danach muss eine Ziffer kommen
    let w = digits(c, s0);
    if w > 0 {
        let mut k = s0 + w;
        let sep = c[k..].iter().take_while(|ch| matches!(ch, ' ' | '-')).count();
        if sep > 0 {
            k += sep;
            if let Some((a, b)) = tail(k) {
                return Some((neg, Some(c[s0..s0 + w].iter().collect()), a, b));
            }
        }
    }
    tail(s0).map(|(a, b)| (neg, None, a, b))
}

/// Eine Rechnung, die nur auf eine Art zu lesen ist? Nur Ziffern und „/“ (1/2/3) oder „1-1/2+1/8“ (anderthalb oder
/// minus ein halb?) sind es nicht – lieber keine Länge als eine falsche.
fn is_sum(s: &str) -> bool {
    if !s.starts_with(|c: char| c.is_ascii_digit() || c == '(') || !s.contains(['+', '-', '*', '(', '^', '%']) {
        return false;
    }
    let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    !c.iter().enumerate().any(|(i, ch)| {
        let n = digits(&c, i + 1);
        *ch == '-' && i > 0 && c[i - 1].is_ascii_digit() && n > 0 && c.get(i + 1 + n) == Some(&'/')
    })
}

/// parseLen: getippte Länge → mm (NaN, wenn es keine Zahl ist)
pub fn parse_len(text: &Value, inch: bool) -> f64 {
    let raw = match text {
        Value::Null => String::new(),
        v => js_string(v),
    };
    let mut s = js_trim(&raw).to_string();
    if s.is_empty() {
        return f64::NAN;
    }
    let mut factor = if inch { MM_PER_IN } else { 1.0 };
    // RE_SUFFIX: /\s*(mm|cm|inch|in|zoll|"|″|'')$/i
    let low: String = s.chars().map(|ch| ch.to_ascii_lowercase()).collect();
    for u in ["mm", "cm", "inch", "in", "zoll", "\"", "″", "''"] {
        if low.ends_with(u) {
            let cut = s.len() - u.len();
            factor = match u {
                "mm" => 1.0,
                "cm" => 10.0,
                _ => MM_PER_IN,
            };
            s = js_trim(&s[..cut]).to_string();
            break;
        }
    }
    let c: Vec<char> = s.chars().collect();
    let v = if let Some((neg, n)) = plain(&c) {
        number(&n.replacen(',', ".", 1)) * if neg { -1.0 } else { 1.0 }
    } else if let Some((neg, whole, a, b)) = frac(&c) {
        let den = number(&b);
        if den > 0.0 {
            (whole.map(|w| number(&w)).unwrap_or(0.0) + number(&a) / den) * if neg { -1.0 } else { 1.0 }
        } else {
            f64::NAN
        }
    } else if !is_sum(&s) {
        f64::NAN
    } else {
        // gerechnet: 1/2+1/8, 3*0.25
        crate::calc::eval(&s, &|_| None).unwrap_or(f64::NAN)
    };
    if !v.is_finite() {
        return f64::NAN;
    }
    if factor == 1.0 {
        v
    } else {
        round6(v * factor)
    }
}

/// mmText: kurz, mit Punkt, ohne Exponent ("" für keine Zahl)
pub fn mm_text(mm: f64) -> String {
    if mm.is_finite() {
        js_num(round6(mm))
    } else {
        String::new()
    }
}
/// mmToField: Inhalt eines mm-Felds → angezeigter Text
pub fn mm_to_field(mm_str: &Value, inch: bool) -> Value {
    if !inch {
        return mm_str.clone();
    }
    let raw = match mm_str {
        Value::Null => String::new(),
        v => js_string(v),
    };
    let s = js_trim(&raw);
    if s.is_empty() {
        return json!("");
    }
    let v = number(s);
    if !v.is_finite() {
        return mm_str.clone();
    }
    json!(js_num(number(&fixed(v / MM_PER_IN, 4.0))))
}
pub fn field_to_mm(text: &Value, inch: bool) -> String {
    mm_text(parse_len(text, inch))
}
/// inchStep: aus dem mm-Schritt ein runder Zoll-Schritt
pub fn inch_step(step_mm: f64) -> f64 {
    let want = (if step_mm > 0.0 && step_mm.is_finite() { step_mm } else { 1.0 }) / MM_PER_IN * 1.3;
    let mut best = 0.0001;
    for e in -4..=4 {
        for m in [1.0, 2.5, 5.0] {
            let c = m * crate::jsmath::pow(10.0, e as f64);
            if c <= want && c > best {
                best = c;
            }
        }
    }
    // Number(best.toPrecision(3))
    format!("{best:.2e}").parse::<f64>().unwrap_or(best)
}
/// reportsInches: $13 = 1
pub fn reports_inches(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(x) => !js_trim(&js_string(x)).is_empty() && js_to_number(Some(x)) == 1.0,
    }
}
pub fn jog_step_index(prev_mm: f64, inch: bool) -> usize {
    let steps: [f64; 4] = if inch { [0.0254, 0.254, 2.54, 25.4] } else { [0.1, 1.0, 10.0, 100.0] };
    let mut idx = 0;
    for (i, s) in steps.iter().enumerate() {
        if *s <= prev_mm + 1e-9 {
            idx = i;
        }
    }
    idx
}
/// convertNumberText: fertige mm-Zahl ("600", "12,5") nach Zoll, sonst None
pub fn convert_number_text(value: &Value) -> Option<String> {
    let raw = js_string(value);
    let s = js_trim(&raw);
    // /^[+\-−]?\d+(?:[.,]\d+)?$/
    let c: Vec<char> = s.chars().collect();
    let mut i = usize::from(matches!(c.first(), Some('+') | Some('-') | Some('−')));
    let n = digits(&c, i);
    if n == 0 {
        return None;
    }
    i += n;
    if i < c.len() && matches!(c[i], '.' | ',') {
        let m = digits(&c, i + 1);
        if m == 0 {
            return None;
        }
        i += 1 + m;
    }
    if i != c.len() {
        return None;
    }
    let v = number(&s.replacen('−', "-", 1).replacen(',', ".", 1));
    if !v.is_finite() {
        return None;
    }
    let inch = v / MM_PER_IN;
    let dec = s.find(['.', ',']).map(|p| s[..p].encode_utf16().count()).map(|p| s.encode_utf16().count() - p - 1).unwrap_or(0);
    let mut d = inch_decimals(dec as f64);
    if inch != 0.0 {
        d = crate::gcodesim::mx(d, crate::gcodesim::mn(5.0, 2.0 - libm::log10(inch.abs()).floor()));
    }
    let out = js_num(number(&fixed(inch, d)));
    Some(if s.contains(',') { out.replacen('.', ",", 1) } else { out })
}

/// Ein Aufruf wie im Fenster: [Name, Argumente …] → Ergebnis
pub fn call(c: &[Value]) -> Value {
    let name = c.first().and_then(|v| v.as_str()).unwrap_or("");
    let a = |i: usize| c.get(i).cloned().unwrap_or(Value::Null);
    let n = |i: usize| js_to_number(c.get(i));
    let inch = |i: usize| c.get(i).and_then(|v| v.as_str()) == Some("in");
    let f = |v: f64| if v.is_finite() { json!(v) } else { json!(js_num(v)) };
    match name {
        "parseLen" => f(parse_len(&a(1), inch(2))),
        "fmtLen" => json!(fmt_len(n(1), n(2), inch(3))),
        "fmtLenShort" => json!(fmt_len_short(n(1), n(2), inch(3))),
        "fmtDia" => json!(fmt_dia(n(1), inch(2))),
        "fmtLong" => json!(fmt_long(n(1), inch(2))),
        "fmtFeed" => json!(fmt_feed(n(1), n(2), inch(3))),
        "mmText" => json!(mm_text(n(1))),
        "mmToField" => mm_to_field(&a(1), inch(2)),
        "fieldToMm" => json!(field_to_mm(&a(1), inch(2))),
        "inchStep" => f(inch_step(n(1))),
        "reportsInches" => json!(reports_inches(c.get(1))),
        "jogStepIndex" => json!(jog_step_index(n(1), inch(2))),
        "convertNumberText" => convert_number_text(&a(1)).map(Value::String).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn same_units_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/units-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 200, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            let got = call(c);
            if crate::ornament::exact_diff(&got, want, "").is_some() {
                bad.push(format!("{c:?}: {got} vs {want}"));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    #[test]
    fn sums_in_a_length() {
        let v = |t: &str| parse_len(&Value::from(t), true) / MM_PER_IN;
        assert!((v("1/2+1/8") - 0.625).abs() < 1e-12);
        assert!((v("3*0.25") - 0.75).abs() < 1e-12);
        assert!((v("(2+1)/4") - 0.75).abs() < 1e-12);
        assert!((v("5-0.5") - 4.5).abs() < 1e-12);
        assert!((v("1-1/2") - 1.5).abs() < 1e-12);
        for bad in ["1/2/3", "1-1/2+1/8", "1 1/2+1/8", "2*1 - 3/4", "1.234,5", "3+x"] {
            assert!(v(bad).is_nan(), "{bad}");
        }
    }
}
