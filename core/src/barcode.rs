//! BARCODES – Zwilling von `src/editor/barcode.ts`: Code 128 (Text, Ziffern paarweise) und EAN-13.
//! Ergebnis: Lage der Striche in Modulen von links (ohne Ruhezonen). Folgt dem TypeScript Zeile für Zeile.
//! Nur Vergleich: eingefügt werden weiter die Striche des Fensters (qrTool.ts). Fälle: `tests/fixtures/barcode-cases.json.gz`.

use serde::Deserialize;
use serde_json::{json, Value};

/// Breiten Strich/Lücke/… je Zeichen; 103–105 = Start A/B/C, 106 = Stopp (7 Breiten)
const CODE128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312", "231212", "112232",
    "122132", "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122",
    "321221", "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311",
    "211313", "231113", "231311", "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113",
    "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422",
    "121124", "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111",
    "241112", "134111", "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141", "214121",
    "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141", "114131", "311141", "411131", "211412",
    "211214", "211232", "2331112",
];

/// Breiten, die mit einem Strich beginnen → Striche
fn from_widths(widths: &[u32], text: &str) -> Value {
    let mut bars = Vec::new();
    let mut x = 0u32;
    for (i, &w) in widths.iter().enumerate() {
        if i % 2 == 0 {
            bars.push(json!({ "x": x, "w": w }));
        }
        x += w;
    }
    json!({ "width": x, "bars": bars, "text": text })
}

/// Zeichenwerte mit Start- und Prüfzeichen, ohne Stopp. None = geht nicht (leer, nicht ASCII 32–126, zu lang)
pub fn code128_values(text: &str) -> Option<Vec<u32>> {
    let b: Vec<u8> = text.bytes().collect();
    if b.is_empty() || b.len() > 60 || text.chars().any(|c| !('\u{20}'..='\u{7e}').contains(&c)) {
        return None;
    }
    let digits = |i: usize| b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut out: Vec<u32> = Vec::new();
    let mut i = 0;
    let mut c_set = digits(0) >= 4 || (b.len() == 2 && digits(0) == 2);
    out.push(if c_set { 105 } else { 104 });
    while i < b.len() {
        let run = digits(i);
        if !c_set && run >= 4 && (run >= 6 || i + run == b.len()) {
            if run % 2 == 1 {
                // ungerade Folge: eine Ziffer in B, dann paarweise
                out.push(b[i] as u32 - 32);
                i += 1;
                continue;
            }
            out.push(99);
            c_set = true;
            continue;
        }
        if c_set {
            if run >= 2 {
                out.push(((b[i] - b'0') * 10 + (b[i + 1] - b'0')) as u32);
                i += 2;
                continue;
            }
            out.push(100);
            c_set = false;
            continue;
        }
        out.push(b[i] as u32 - 32);
        i += 1;
    }
    let check = out.iter().enumerate().map(|(k, &v)| v * (k.max(1) as u32)).sum::<u32>() % 103;
    out.push(check);
    Some(out)
}

pub fn code128(text: &str) -> Value {
    match code128_values(text) {
        Some(mut v) => {
            v.push(106);
            let widths: Vec<u32> = v.iter().flat_map(|&k| CODE128[k as usize].chars().map(|c| c.to_digit(10).unwrap_or(0))).collect();
            from_widths(&widths, text)
        }
        None => Value::Null,
    }
}

const EAN_L: [&str; 10] = ["3211", "2221", "2122", "1411", "1132", "1231", "1114", "1312", "1213", "3112"];
const EAN_PARITY: [&str; 10] = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];

pub fn ean_check(d12: &str) -> u32 {
    let s: u32 = d12.bytes().enumerate().map(|(i, c)| (c - b'0') as u32 * if i % 2 == 1 { 3 } else { 1 }).sum();
    (10 - s % 10) % 10
}

/// Leerraum wie `\s` in JavaScript
fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

/// 12 Ziffern (die Prüfziffer kommt dazu) oder 13 Ziffern mit richtiger Prüfziffer. null = falsch
pub fn ean13(text: &str) -> Value {
    let d: String = text.chars().filter(|&c| !js_space(c) && c != '-').collect();
    if !(d.len() == 12 || d.len() == 13) || !d.bytes().all(|c| c.is_ascii_digit()) {
        return Value::Null;
    }
    let full = format!("{}{}", &d[..12], ean_check(&d[..12]));
    if d.len() == 13 && d != full {
        return Value::Null;
    }
    let fb = full.as_bytes();
    let par = EAN_PARITY[(fb[0] - b'0') as usize].as_bytes();
    let mut code = String::from("111");
    for i in 0..6 {
        let l = EAN_L[(fb[1 + i] - b'0') as usize];
        if par[i] == b'L' {
            code.push_str(l);
        } else {
            code.extend(l.chars().rev());
        }
    }
    code.push_str("11111");
    for &c in &fb[7..] {
        code.push_str(EAN_L[(c - b'0') as usize]);
    }
    code.push_str("111");
    let widths: Vec<u32> = code.chars().map(|c| c.to_digit(10).unwrap_or(0)).collect();
    from_widths(&widths, &full)
}

#[derive(Deserialize)]
pub struct Job {
    kind: String,
    text: String,
}

pub fn run(job: &Job) -> Value {
    if job.kind == "ean13" {
        ean13(&job.text)
    } else {
        code128(&job.text)
    }
}

/// Für das Fenster (WebAssembly) und die Tests: op "bars" ({ code: Striche oder null = Text passt nicht }), "values"
/// (Code-128-Zeichenwerte), "eanCheck" (Prüfziffer), "table" (die 107 Code-128-Muster)
#[allow(dead_code)]
pub fn parts(a: &Value) -> Result<Value, String> {
    let st = |k: &str| a.get(k).and_then(|v| v.as_str()).map(String::from).ok_or_else(|| k.to_string());
    match a.get("op").and_then(|v| v.as_str()) {
        Some("bars") => Ok(json!({ "code": run(&Job { kind: st("kind")?, text: st("text")? }) })),
        Some("values") => Ok(json!({ "values": code128_values(&st("text")?) })),
        Some("eanCheck") => Ok(json!(ean_check(&st("d12")?))),
        Some("table") => Ok(json!(CODE128.to_vec())),
        _ => Err("op".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn parts_wrap_the_answer() {
        assert_eq!(parts(&json!({ "op": "table" })).unwrap().as_array().unwrap().len(), 107);
        assert_eq!(parts(&json!({ "op": "bars", "kind": "ean13", "text": "123" })).unwrap(), json!({ "code": null }));
        assert_eq!(parts(&json!({ "op": "eanCheck", "d12": "400638133393" })).unwrap(), json!(1));
        assert_eq!(parts(&json!({ "op": "values", "text": "123456" })).unwrap()["values"][0], json!(105));
    }
    #[test]
    fn same_barcodes_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/barcode-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 20, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
