//! EINRICHTEBLATT – Zwilling der Rechnungen in `src/setupSheet.ts`: `summarizeJob` (Bearbeitungen aus den Kommentaren
//! `(--- Name ---)`, tiefstes Z und größter Vorschub je Bearbeitung, Werkzeugwechsel und Pausen M6/M0/M1 mit ihrer Notiz,
//! G20/G21) und `zeroPosition` (wo X0 Y0 am Teil liegt). Die regulären Ausdrücke sind von Hand nachgebaut.
//!
//! Das Blatt selbst (HTML, Bilder) schreibt sheetpage.rs.
//! Fälle: `tests/fixtures/setupsheet-cases.json.gz`.

use crate::gcodelint::{js_space, js_trim};
use crate::jsmath::js_num;
use crate::sheetpage;
use serde::Deserialize;
use serde_json::{json, Value};

fn terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `/^\(-{2,}\s*(.*?)\s*-*\)$/` → Name der Bearbeitung
pub(crate) fn mark(t: &str) -> Option<String> {
    let body = t.strip_prefix('(')?.strip_suffix(')')?;
    let dashes = body.chars().take_while(|&c| c == '-').count();
    if dashes < 2 {
        return None;
    }
    let rest = &body[dashes..];
    let rest = rest.trim_start_matches(js_space);
    if rest.chars().any(terminator) {
        return None;
    }
    // genügsam: hinten so viele Striche und davor Leerraum wie möglich weg
    let label = rest.trim_end_matches('-').trim_end_matches(js_space);
    Some(label.to_string())
}

/// erste `(…)` einer Zeile
fn note(t: &str) -> String {
    let Some(a) = t.find('(') else { return String::new() };
    match t[a + 1..].find(')') {
        Some(b) => t[a + 1..a + 1 + b].to_string(),
        None => String::new(),
    }
}

/// `.replace(/\([^)]*\)/g, "")` – Klammern ohne Ende bleiben stehen
fn strip_parens(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(a) = rest.find('(') {
        match rest[a + 1..].find(')') {
            Some(b) => {
                out.push_str(&rest[..a]);
                rest = &rest[a + 1 + b + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// `.replace(/;.*$/, "")`: ab dem ersten „;“, hinter dem kein Zeilenende mehr kommt
fn strip_semicolon(t: &str) -> String {
    let mut from = 0;
    while let Some(p) = t[from..].find(';') {
        let at = from + p;
        if !t[at..].chars().any(terminator) {
            return t[..at].to_string();
        }
        from = at + 1;
    }
    t.to_string()
}

/// Wörter `/([A-Z])\s*([-+]?\d*\.?\d+)/g` → (Buchstabe, Zahl)
fn words(code: &str) -> Vec<(char, f64)> {
    let c: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && js_space(c[j]) {
            j += 1;
        }
        let st = j;
        if j < c.len() && matches!(c[j], '+' | '-') {
            j += 1;
        }
        let d1 = c[j..].iter().take_while(|ch| ch.is_ascii_digit()).count();
        let end = if j + d1 < c.len() && c[j + d1] == '.' && c.get(j + d1 + 1).is_some_and(|ch| ch.is_ascii_digit()) {
            let d2 = c[j + d1 + 1..].iter().take_while(|ch| ch.is_ascii_digit()).count();
            Some(j + d1 + 1 + d2)
        } else if d1 > 0 {
            Some(j + d1)
        } else {
            None
        };
        match end {
            Some(e) => {
                let txt: String = c[st..e].iter().collect();
                out.push((c[i], txt.parse::<f64>().unwrap_or(f64::NAN)));
                i = e;
            }
            None => i += 1,
        }
    }
    out
}

/// „Form 3: … Z-3.00 2/4“ (Ebene für Ebene, `by_level` in millgcode.rs) -> der Name ohne die Ebene
pub(crate) fn without_level(label: &str) -> Option<&str> {
    let num = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (rest, part) = label.rsplit_once(' ')?;
    let (i, of) = part.split_once('/')?;
    let (name, z) = rest.rsplit_once(' ')?;
    (num(i) && num(of) && z.strip_prefix('Z').is_some_and(|z| z.parse::<f64>().is_ok())).then_some(name)
}

/// „Teil 2/5“ (partorder.rs, Texte lgc.part): Überschrift eines Teils, keine Bearbeitung
pub(crate) fn part_number(label: &str) -> bool {
    let num = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let word = |t: &str| !t.is_empty() && !t.contains(':') && !t.contains(' ');
    label.rsplit_once(' ').is_some_and(|(name, n)| word(name) && n.split_once('/').is_some_and(|(i, of)| num(i) && num(of)))
}

/// summarizeJob: Bearbeitungen und Werkzeugwechsel aus dem G-Code
pub fn summarize_job(lines: &[String]) -> Value {
    struct Op {
        label: String,
        depth: Option<f64>,
        feed: Option<f64>,
        line: usize,
    }
    let mut ops: Vec<Op> = Vec::new();
    let mut changes: Vec<Value> = Vec::new();
    let mut cur: Option<usize> = None;
    let (mut motion, mut feed, mut k) = (0.0, None::<f64>, 1.0);
    let mut by_part = false;
    for (i, raw) in lines.iter().enumerate() {
        let trimmed = js_trim(raw);
        if let Some(mut label) = mark(trimmed) {
            // Teil für Teil (Laser): Jede Ebene kommt bei jedem Teil wieder, im Blatt ist sie eine Zeile
            if part_number(&label) {
                (by_part, cur) = (true, None);
                continue;
            }
            if let Some(o) = ops.iter().position(|o| by_part && o.label == label) {
                cur = Some(o);
                continue;
            }
            // Ebene für Ebene: alle Zustellungen einer Form sind eine Zeile
            if let Some(name) = without_level(&label).map(String::from) {
                if let Some(o) = ops.iter().position(|o| o.label == name) {
                    cur = Some(o);
                    continue;
                }
                label = name;
            }
            ops.push(Op { label, depth: None, feed: None, line: i });
            cur = Some(ops.len() - 1);
            continue;
        }
        let nt = note(trimmed);
        let code_s = strip_semicolon(&strip_parens(trimmed)).to_uppercase();
        let code = js_trim(&code_s);
        if code.is_empty() || code.starts_with('$') {
            continue;
        }
        let (mut z, mut xy) = (None, false);
        for (l, v) in words(code) {
            match l {
                'G' => {
                    if v == 0.0 || v == 1.0 || v == 2.0 || v == 3.0 {
                        motion = v;
                    } else if v == 33.0 {
                        motion = 1.0; // Gewindeschnitt
                    } else if v == 20.0 {
                        k = 25.4;
                    } else if v == 21.0 {
                        k = 1.0;
                    }
                }
                'F' => feed = Some(v * k),
                'Z' => z = Some(v * k),
                'X' | 'Y' => xy = true,
                'M' if v == 6.0 || v == 0.0 || v == 1.0 => changes.push(json!({ "line": i, "code": format!("M{}", js_num(v)), "note": nt })),
                _ => {}
            }
        }
        if motion == 0.0 {
            continue;
        }
        let c = match cur {
            Some(c) => c,
            None => {
                ops.push(Op { label: String::new(), depth: None, feed: None, line: i });
                cur = Some(ops.len() - 1);
                ops.len() - 1
            }
        };
        if let Some(z) = z {
            if ops[c].depth.is_none_or(|d| z < d) {
                ops[c].depth = Some(z);
            }
        }
        if xy {
            if let Some(f) = feed {
                if ops[c].feed.is_none_or(|d| f > d) {
                    ops[c].feed = Some(f);
                }
            }
        }
    }
    let ops: Vec<Value> = ops.iter().filter(|o| o.depth.is_some() || o.feed.is_some()).map(|o| json!({ "label": o.label, "depth": o.depth, "feed": o.feed, "line": o.line })).collect();
    json!({ "ops": ops, "changes": changes })
}

/// zeroPosition: wo liegt X0 Y0 am Teil (tol mm zählen noch als Ecke/Mitte)
pub fn zero_position(min_x: f64, min_y: f64, max_x: f64, max_y: f64, tol: f64) -> &'static str {
    let at = |v: f64| v.abs() <= tol;
    if at((min_x + max_x) / 2.0) && at((min_y + max_y) / 2.0) {
        "center"
    } else if at(min_x) && at(min_y) {
        "bl"
    } else if at(max_x) && at(min_y) {
        "br"
    } else if at(min_x) && at(max_y) {
        "tl"
    } else if at(max_x) && at(max_y) {
        "tr"
    } else {
        "other"
    }
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "summarize")]
    Summarize { lines: Vec<String> },
    #[serde(rename = "zero")]
    Zero {
        #[serde(rename = "minX")]
        min_x: f64,
        #[serde(rename = "minY")]
        min_y: f64,
        #[serde(rename = "maxX")]
        max_x: f64,
        #[serde(rename = "maxY")]
        max_y: f64,
        #[serde(default = "two")]
        tol: f64,
    },
    /// Bild der Schnitte (segs: je Schnitt x0, y0, x1, y1)
    #[serde(rename = "picture")]
    Picture {
        segs: Vec<[f64; 4]>,
        #[serde(default)]
        zones: Vec<sheetpage::Zone>,
        #[serde(rename = "maxSegs")]
        max_segs: f64,
        marks: Option<sheetpage::Marks>,
    },
    /// Bild „Zusammenbau“ eines geteilten Teils
    #[serde(rename = "assembly")]
    Assembly { pieces: Vec<sheetpage::AsmPiece>, current: Option<String> },
    /// Die Seite (data wie SheetData, texts sheet.*) und als ganze Datei
    #[serde(rename = "page")]
    Page { data: Box<sheetpage::Data>, texts: sheetpage::Texts },
    #[serde(rename = "document")]
    Document { body: String, title: String },
}
fn two() -> f64 {
    2.0
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Summarize { lines } => summarize_job(lines),
        Job::Zero { min_x, min_y, max_x, max_y, tol } => json!(zero_position(*min_x, *min_y, *max_x, *max_y, *tol)),
        Job::Picture { segs, zones, max_segs, marks } => json!(sheetpage::job_svg(segs, zones, *max_segs, marks.as_ref())),
        Job::Assembly { pieces, current } => json!(sheetpage::assembly_svg(pieces, current.as_deref())),
        Job::Page { data, texts } => json!(sheetpage::html(data, texts)),
        Job::Document { body, title } => json!(sheetpage::document(body, title)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// level by level: the passes of one shape are one row again
    #[test]
    fn passes_of_one_shape_are_one_row() {
        assert_eq!(without_level("Form 3: POLYLINE outside Z-3.00 2/4"), Some("Form 3: POLYLINE outside"));
        assert_eq!(without_level("Side 1/2"), None);
        assert_eq!(without_level("Form 3: POLYLINE outside"), None);
        let g = "(--- Form 1: A Z-1.00 1/2 ---)\nG1 Z-1 F300\nG1 X5 F800\n(--- Form 2: B Z-1.00 1/2 ---)\nG1 Z-1 F300\nG1 X9 F700\n(--- Form 1: A Z-2.00 2/2 ---)\nG1 Z-2 F300\nG1 X0 F800\n(--- Form 2: B Z-2.00 2/2 ---)\nG1 Z-2 F300\nG1 X4 F700";
        let r = summarize_job(&g.split('\n').map(String::from).collect::<Vec<_>>());
        let rows: Vec<(&str, f64, f64)> = r["ops"].as_array().unwrap().iter().map(|o| (o["label"].as_str().unwrap(), o["depth"].as_f64().unwrap(), o["feed"].as_f64().unwrap())).collect();
        assert_eq!(rows, [("Form 1: A", -2.0, 800.0), ("Form 2: B", -2.0, 700.0)]);
    }

    /// part by part on the laser: every layer is one row, the headings of the parts are none
    #[test]
    fn layers_of_all_parts_are_one_row_each() {
        assert!(part_number("Teil 2/5") && part_number("? 12/40"));
        assert!(!part_number("Side one 1/2") && !part_number("Teil 2") && !part_number("Form 1: A 1/2") && !part_number("2/5"));
        let g = "(--- Teil 1/2 ---)\n(--- Ebene 1: A ---)\nG1 X5 F800\n(--- Ebene 2: B ---)\nG1 X5 F300\n(--- Teil 2/2 ---)\n(--- Ebene 1: A ---)\nG1 X9 F800\n(--- Ebene 2: B ---)\nG1 X9 F300";
        let r = summarize_job(&g.split('\n').map(String::from).collect::<Vec<_>>());
        let rows: Vec<(&str, f64)> = r["ops"].as_array().unwrap().iter().map(|o| (o["label"].as_str().unwrap(), o["feed"].as_f64().unwrap())).collect();
        assert_eq!(rows, [("Ebene 1: A", 800.0), ("Ebene 2: B", 300.0)]);
    }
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
    fn same_setup_sheet_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/setupsheet-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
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
