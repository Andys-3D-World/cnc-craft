//! SERIENNUMMERN: CSV LESEN UND PLATZHALTER FÜLLEN – wie parseCsv / fillIn / varsFor / placeholdersOf in
//! src/editor/serialText.ts bisher, Zeichen für Zeichen (tests/serialTextRust.test.ts vergleicht mit der
//! TypeScript-Fassung). Das Bauen der Kopien (Text nachzeichnen, QR-Codes, neue Kennungen) bleibt im Fenster.
//!
//! Platzhalter: `{` + 1 bis 40 Zeichen (in UTF-16 gezählt, wie in JavaScript) ohne `{`, `}` und Zeilenumbruch + `}`.
//! Unbekannte bleiben stehen; Groß-/Kleinschreibung zählt nur, wenn es den Namen genau so gibt.

use crate::jsmath::js_num;
use crate::wifiplan::js_trim;
use serde_json::{json, Map, Value};

pub struct Csv {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// CSV lesen: Trennzeichen ; , oder Tab (das häufigste in der ersten Zeile, bei Gleichstand in dieser Reihenfolge),
/// Anführungszeichen wie in Excel/LibreOffice, leere Zeilen fallen weg
pub fn parse_csv(text: &str) -> Csv {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = match text.find('\n') {
        Some(k) => text[..k].strip_suffix('\r').unwrap_or(&text[..k]),
        None => text,
    };
    let mut sep = ';';
    let mut best = 0;
    for c in [';', ',', '\t'] {
        let n = first.matches(c).count();
        if n > best {
            best = n;
            sep = c;
        }
    }
    let cs: Vec<char> = text.chars().collect();
    let blank = |row: &Vec<String>| row.iter().all(|x| js_trim(x).is_empty());
    let mut rows: Vec<Vec<String>> = vec![];
    let (mut row, mut cell, mut quoted) = (Vec::<String>::new(), String::new(), false);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        let next = cs.get(i + 1).copied();
        if quoted {
            if c == '"' && next == Some('"') {
                cell.push('"');
                i += 1;
            } else if c == '"' {
                quoted = false;
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && next == Some('\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut cell));
            if !blank(&row) {
                rows.push(std::mem::take(&mut row));
            }
            row.clear();
        } else {
            cell.push(c);
        }
        i += 1;
    }
    row.push(cell);
    if !blank(&row) {
        rows.push(row);
    }
    let header = if rows.is_empty() {
        vec![]
    } else {
        rows.remove(0).iter().map(|h| js_trim(h).to_string()).collect()
    };
    Csv { header, rows }
}

/// Werte suchen: erst genau, dann ohne Groß-/Kleinschreibung (der erste passende Name in der Reihenfolge von
/// Object.keys – Zahlen-Namen kommen dort zwar zuerst, passen aber nie nur ohne Groß-/Kleinschreibung)
fn lookup<'a>(vars: &'a [(String, String)], key: &str) -> Option<&'a str> {
    if let Some((_, v)) = vars.iter().find(|(k, _)| k == key) {
        return Some(v);
    }
    let low = key.to_lowercase();
    vars.iter().find(|(k, _)| k.to_lowercase() == low).map(|(_, v)| v.as_str())
}

/// Platzhalter in `text` der Reihe nach: (Anfang, Ende nach `}`, Inhalt) – Stellen in Zeichen
fn placeholders(cs: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '{' {
            let mut j = i + 1;
            let mut units = 0;
            while j < cs.len() && !matches!(cs[j], '{' | '}' | '\n') {
                units += cs[j].len_utf16();
                j += 1;
            }
            if j < cs.len() && cs[j] == '}' && (1..=40).contains(&units) {
                out.push((i, j + 1, cs[i + 1..j].iter().collect()));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Platzhalter ersetzen; unbekannte bleiben stehen
pub fn fill_in(text: &str, vars: &[(String, String)]) -> String {
    let cs: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    for (a, b, inner) in placeholders(&cs) {
        out.extend(&cs[at..a]);
        match lookup(vars, js_trim(&inner)) {
            Some(v) => out.push_str(v),
            None => out.extend(&cs[a..b]),
        }
        at = b;
    }
    out.extend(&cs[at..]);
    out
}

/// Alle Platzhalter-Namen der Vorlage (ohne Leerraum am Rand, jeder einmal, in der Reihenfolge des Auftretens)
pub fn names(texts: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in texts {
        let cs: Vec<char> = t.chars().collect();
        for (_, _, inner) in placeholders(&cs) {
            let k = js_trim(&inner).to_string();
            if !out.contains(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Werte der Kopie Nummer i: {n} (Start + i·Schritt, mit führenden Nullen), CSV-Spalten nach Name und als 1, 2 …
pub fn vars_for(i: f64, start: f64, step: f64, digits: usize, header: &[String], row: Option<&[String]>) -> Vec<(String, String)> {
    let num = start + i * step;
    let mut digs = js_num(num.abs());
    let len = digs.encode_utf16().count();
    if len < digits {
        digs = "0".repeat(digits - len) + &digs;
    }
    let mut v: Vec<(String, String)> = vec![("n".into(), format!("{}{digs}", if num < 0.0 { "-" } else { "" }))];
    let mut set = |k: String, x: String| {
        // wie die Zuweisung an ein Objekt in JavaScript: „__proto__“ wird dort nicht zum Namen
        if k == "__proto__" {
            return;
        }
        match v.iter_mut().find(|(a, _)| *a == k) {
            Some(e) => e.1 = x,
            None => v.push((k, x)),
        }
    };
    let row = row.unwrap_or(&[]);
    for (j, h) in header.iter().enumerate() {
        if !h.is_empty() {
            set(h.clone(), js_trim(row.get(j).map(|s| s.as_str()).unwrap_or("")).to_string());
        }
    }
    for (j, x) in row.iter().enumerate() {
        set((j + 1).to_string(), js_trim(x).to_string());
    }
    v
}

fn strings(v: Option<&Value>) -> Result<Vec<String>, String> {
    v.and_then(|x| x.as_array())
        .ok_or("Liste fehlt")?
        .iter()
        .map(|s| s.as_str().map(String::from).ok_or_else(|| "kein Text".to_string()))
        .collect()
}

/// Befehl "serial_text": op = csv {text} | fill {text, vars} | names {texts} | vars {i, start, step, digits, header, row?}
pub fn run(a: &Value) -> Result<Value, String> {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("serial_text: {k}"));
    let f = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("serial_text: {k}"));
    match s("op")? {
        "csv" => {
            let c = parse_csv(s("text")?);
            Ok(json!({ "header": c.header, "rows": c.rows }))
        }
        "fill" => {
            let vars = a
                .get("vars")
                .and_then(|v| v.as_object())
                .ok_or("serial_text: vars")?
                .iter()
                .map(|(k, v)| {
                    v.as_str()
                        .map(|x| (k.clone(), x.to_string()))
                        .ok_or_else(|| "serial_text: Wert ist kein Text".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(json!({ "s": fill_in(s("text")?, &vars) }))
        }
        "names" => {
            let t = strings(a.get("texts"))?;
            Ok(json!(names(&t.iter().map(|x| x.as_str()).collect::<Vec<_>>())))
        }
        "vars" => {
            let header = strings(a.get("header"))?;
            let row = match a.get("row") {
                None | Some(Value::Null) => None,
                r => Some(strings(r)?),
            };
            let digits = f("digits")?;
            if !(0.0..=1000.0).contains(&digits) {
                return Err("serial_text: digits".into());
            }
            let v = vars_for(f("i")?, f("start")?, f("step")?, digits as usize, &header, row.as_deref());
            let mut m = Map::new();
            for (k, x) in v {
                m.insert(k, Value::String(x));
            }
            Ok(Value::Object(m))
        }
        _ => Err("serial_text: op".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn csv_picks_the_separator_and_reads_quotes() {
        let c = parse_csv("\u{feff}Name;Ort\r\n\"Müller; Hans\";\"Bad \"\"Kissingen\"\"\"\n\n  ;  \nEva;Köln");
        assert_eq!(c.header, ["Name", "Ort"]);
        assert_eq!(c.rows, vec![vec!["Müller; Hans", "Bad \"Kissingen\""], vec!["Eva", "Köln"]]);
        let c = parse_csv("a,b\tc\n1,2\t3");
        assert_eq!(c.header, ["a", "b\tc"]);
        assert!(parse_csv("").header.is_empty());
    }

    #[test]
    fn placeholders_are_filled_and_unknown_ones_stay() {
        let v = vars(&[("n", "007"), ("Name", "Eva"), ("1", "x")]);
        assert_eq!(
            fill_in("Nr. {n} – { name } {1} {Ort} {} {{n}}", &v),
            "Nr. 007 – Eva x {Ort} {} {007}"
        );
        let long = format!("{{{}}}", "a".repeat(41));
        assert_eq!(fill_in(&long, &v), long);
        assert_eq!(names(&["{ n }{Name}\n{n}", "{a\nb}"]), ["n", "Name"]);
    }

    #[test]
    fn numbers_get_leading_zeros_and_csv_columns() {
        let h = vec!["Name".to_string(), "".into(), "n".into()];
        let r = vec![" Eva ".to_string(), "x".into()];
        let v = vars_for(2.0, -5.0, 1.0, 3, &h, Some(&r));
        assert_eq!(v, vars(&[("n", ""), ("Name", "Eva"), ("1", "Eva"), ("2", "x")]));
        assert_eq!(vars_for(0.0, -5.0, 1.0, 3, &[], None)[0].1, "-005");
    }
}
