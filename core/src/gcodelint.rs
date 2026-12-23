//! G-CODE-PRÜFER – Zwilling von `src/gcodeLint.ts`: liest fertigen G-Code und meldet, was an der Maschine gefährlich
//! oder falsch wäre (kaputte Zahlen, Kommentare, Vorschub, Werkzeug an/aus, Eilfahrten im Material, Laser-Züge mit S0,
//! Bett, Ende des Programms).
//!
//! Folgt dem TypeScript Zeile für Zeile, auch bei den Eigenheiten von JavaScript (Länge in UTF-16-Einheiten,
//! `toUpperCase`, `trim`, die regulären Ausdrücke). Nur Vergleich: gewarnt wird weiter mit dem Ergebnis des Fensters
//! (jobFlow.ts, fileCheck.ts). Gemeinsame Fälle: `tests/fixtures/gcodelint-cases.json.gz`.

use crate::gcodesim::hypot2;
use crate::jsmath::to_fixed;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// mm – so weit darf ein Punkt einer Gravurzeile neben ihrer Geraden liegen
const STRAIGHT_TOL: f64 = 0.01;

#[derive(Deserialize)]
pub struct LintOptions {
    kind: String,
    #[serde(rename = "bedW", default)]
    bed_w: Option<f64>,
    #[serde(rename = "bedH", default)]
    bed_h: Option<f64>,
    #[serde(rename = "sMax", default)]
    s_max: Option<f64>,
    #[serde(rename = "maxLine", default)]
    max_line: Option<f64>,
    /// Kommentar, der im Programm vor einem Schleppmesser steht (gc.knife über ascii): ab da bleibt die Spindel mit Absicht
    /// aus, bis sie wieder eingeschaltet oder das Werkzeug gewechselt wird. Ohne Angabe wie im TypeScript
    #[serde(default)]
    knife: Option<String>,
}

struct Issue {
    rule: &'static str,
    line: usize,
    text: String,
}

// ---- JavaScript nachbilden ----

/// Zeilenende im Sinn von `.` in regulären Ausdrücken (ohne Schalter s): \n \r
pub(crate) fn is_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// Leerraum wie `\s` und `trim()` in JavaScript
pub(crate) fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}
/// `s.replace(/\([^)]*\)/g, "")`
fn strip_parens(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '(' {
            if let Some(j) = (i + 1..c.len()).find(|&j| c[j] == ')') {
                i = j + 1;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}
/// `s.replace(/;.*$/, "")`: das erste `;`, hinter dem bis zum Ende kein Zeilenende mehr kommt
pub(crate) fn strip_semicolon(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    // ab dem letzten Zeilenende kann `.*$` bis zum Schluss laufen
    let from = c.iter().rposition(|&ch| is_line_term(ch)).map(|p| p + 1).unwrap_or(0);
    match (from..c.len()).find(|&i| c[i] == ';') {
        Some(p) => c[..p].iter().collect(),
        None => s.to_string(),
    }
}
pub(crate) fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}
pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
/// `text.slice(0, 80)` (UTF-16-Einheiten; ein halbes Zeichen am Schnitt wird zu U+FFFD)
fn slice80(s: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().take(80).collect();
    String::from_utf16_lossy(&u)
}

/// Die Wörter einer Zeile wie `/([A-Z])\s*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)/g`
fn words(text: &str) -> Vec<(char, f64)> {
    let c: Vec<char> = text.chars().collect();
    let digit = |i: usize| i < c.len() && c[i].is_ascii_digit();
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
        let start = j;
        if j < c.len() && (c[j] == '-' || c[j] == '+') {
            j += 1;
        }
        let ok = if digit(j) {
            while digit(j) {
                j += 1;
            }
            if j < c.len() && c[j] == '.' {
                j += 1;
                while digit(j) {
                    j += 1;
                }
            }
            true
        } else if j < c.len() && c[j] == '.' && digit(j + 1) {
            j += 1;
            while digit(j) {
                j += 1;
            }
            true
        } else {
            false
        };
        if !ok {
            i += 1;
            continue;
        }
        // Exponent nur, wenn wirklich Ziffern folgen
        if j < c.len() && (c[j] == 'e' || c[j] == 'E') {
            let mut k = j + 1;
            if k < c.len() && (c[k] == '-' || c[k] == '+') {
                k += 1;
            }
            if digit(k) {
                while digit(k) {
                    k += 1;
                }
                j = k;
            }
        }
        let num: String = c[start..j].iter().collect();
        out.push((c[i], num.parse::<f64>().unwrap_or(f64::NAN)));
        i = j;
    }
    out
}

/// Schlüssel je Punkt (auf 0,01 mm); bleibt X/Y gleich, wird der letzte wiederverwendet
fn here(a: Option<f64>, b: Option<f64>, key_x: &mut Option<f64>, key_y: &mut Option<f64>, key: &mut String) -> String {
    if ne(a, *key_x) || ne(b, *key_y) {
        *key_x = a;
        *key_y = b;
        *key = format!("{},{}", to_fixed(a.unwrap_or(0.0), 2), to_fixed(b.unwrap_or(0.0), 2));
    }
    key.clone()
}

/// `a !== b` für Zahl oder null
fn ne(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(x), Some(y)) => x != y,
        _ => true,
    }
}

// das letzte end_stroke! setzt Werte zurück, die danach niemand mehr liest
#[allow(unused_assignments)]
pub fn lint_gcode(code: &str, o: &LintOptions) -> Value {
    let mut out: Vec<Issue> = Vec::new();
    let add = |out: &mut Vec<Issue>, rule: &'static str, line: usize, text: &str| {
        if out.len() < 200 {
            out.push(Issue { rule, line, text: slice80(text) });
        }
    };
    let max_line = o.max_line.unwrap_or(80.0);
    let s_max = o.s_max.unwrap_or(1000.0);
    let kind = o.kind.as_str();
    let knife = o.knife.as_deref().filter(|k| !k.trim().is_empty());
    let mut blade = false;
    let (mut x, mut y, mut z): (Option<f64>, Option<f64>, Option<f64>) = (None, None, None);
    let mut motion = "";
    let (mut feed, mut on, mut s, mut relative, mut cut, mut ever_on, mut ended, mut inch) = (0.0, false, 0.0, false, false, false, false, false);
    let mut cut_at: HashMap<String, f64> = HashMap::new();
    let (mut key_x, mut key_y, mut key): (Option<f64>, Option<f64>, String) = (Some(f64::NAN), Some(f64::NAN), String::new());
    // `code.split(/\r?\n/)`: ein \r fällt nur vor einem \n weg, nicht am Ende der letzten Zeile
    let mut lines: Vec<&str> = code.split('\n').collect();
    let last = lines.len() - 1;
    for l in lines.iter_mut().take(last) {
        *l = l.strip_suffix('\r').unwrap_or(l);
    }

    // Laser: der laufende Zug
    let (mut sx, mut sy): (Option<f64>, Option<f64>) = (None, None);
    let (mut powered, mut late) = (false, false);
    let (mut px, mut py, mut zero): (Vec<f64>, Vec<f64>, Vec<usize>) = (Vec::new(), Vec::new(), Vec::new());
    let straight = |sx: Option<f64>, sy: Option<f64>, px: &[f64], py: &[f64]| -> bool {
        let (Some(sx), Some(sy)) = (sx, sy) else { return false };
        let k = px.len() - 1;
        let (dx, dy) = (px[k] - sx, py[k] - sy);
        let len = hypot2(dx, dy);
        if !(len > STRAIGHT_TOL) {
            return false;
        }
        let mut before = 0.0;
        for i in 0..=k {
            let (ax, ay) = (px[i] - sx, py[i] - sy);
            if (ax * dy - ay * dx).abs() / len > STRAIGHT_TOL {
                return false;
            }
            let along = (ax * dx + ay * dy) / len;
            if along < before - STRAIGHT_TOL {
                return false;
            }
            before = along;
        }
        true
    };
    macro_rules! end_stroke {
        () => {
            if !px.is_empty() {
                if !zero.is_empty() && !(powered && straight(sx, sy, &px, &py)) {
                    for &ln in &zero {
                        add(&mut out, "cut-power-zero", ln, lines[ln - 1]);
                    }
                    late = true;
                }
                px.clear();
                py.clear();
                zero.clear();
                powered = false;
            }
        };
    }

    for (idx, &raw) in lines.iter().enumerate() {
        let n = idx + 1;
        if raw.chars().any(|c| !(('\u{20}'..='\u{7e}').contains(&c) || c == '\t')) {
            add(&mut out, "not-ascii", n, raw);
        }
        let paren = raw.contains('(') || raw.contains(')');
        if knife.is_some_and(|k| raw.contains(k)) {
            blade = true;
        }
        let bare = strip_semicolon(&strip_parens(raw)).to_ascii_lowercase();
        if raw.contains("undefined") || raw.contains("NaN") || raw.contains("Infinity") || raw.contains("[object")
            || bare.contains("undefined") || bare.contains("nan") || bare.contains("infinity") || bare.contains("null")
        {
            add(&mut out, "broken-value", n, raw);
        }
        if paren {
            let opens = raw.matches('(').count();
            let closes = raw.matches(')').count();
            let (mut depth, mut nested) = (0i64, false);
            for ch in raw.chars() {
                if ch == '(' {
                    depth += 1;
                    if depth > 1 {
                        nested = true;
                    }
                } else if ch == ')' {
                    depth -= 1;
                }
            }
            if opens != closes || nested {
                add(&mut out, "bad-comment", n, raw);
            }
        }
        let mut text = if paren { strip_parens(raw) } else { raw.to_string() };
        if text.contains(';') {
            text = strip_semicolon(&text);
        }
        let upper = text.to_uppercase();
        let text = js_trim(&upper);
        if text.is_empty() || text.starts_with('%') {
            continue;
        }
        if utf16_len(text) as f64 >= max_line {
            add(&mut out, "line-too-long", n, raw);
        }
        if ended {
            add(&mut out, "after-end", n, raw);
        }

        // Wörter lesen: G und M alle, sonst gilt der erste Wert eines Buchstabens
        let (mut g, mut m): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
        let (mut w_f, mut w_s, mut w_x, mut w_y, mut w_z): (Option<f64>, Option<f64>, Option<f64>, Option<f64>, Option<f64>) = (None, None, None, None, None);
        for (l, v) in words(text) {
            match l {
                'G' => g.push(v),
                'M' => m.push(v),
                'F' if w_f.is_none() => w_f = Some(v),
                'S' if w_s.is_none() => w_s = Some(v),
                'X' if w_x.is_none() => w_x = Some(v),
                'Y' if w_y.is_none() => w_y = Some(v),
                'Z' if w_z.is_none() => w_z = Some(v),
                _ => {}
            }
        }
        let has_g = |v: f64| g.contains(&v);
        let has_m = |v: f64| m.contains(&v);

        if !g.is_empty() {
            if has_g(20.0) {
                inch = true;
            }
            if has_g(21.0) {
                inch = false;
            }
            if has_g(91.0) {
                relative = true;
            }
            if has_g(90.0) {
                relative = false;
            }
        }
        if inch {
            w_x = w_x.map(|v| v * 25.4);
            w_y = w_y.map(|v| v * 25.4);
            w_z = w_z.map(|v| v * 25.4);
        }
        if let Some(f) = w_f {
            feed = f;
            if !(feed > 0.0) {
                add(&mut out, "bad-feed", n, raw);
            }
        }
        if let Some(v) = w_s {
            s = v;
            if s < 0.0 || (kind == "laser" && s > s_max) {
                add(&mut out, "s-out-of-range", n, raw);
            }
        }
        if !m.is_empty() {
            end_stroke!();
            if has_m(3.0) || has_m(4.0) {
                on = true;
                ever_on = true;
                blade = false;
            }
            if has_m(6.0) {
                blade = false;
            }
            if has_m(5.0) {
                on = false;
            }
            if has_m(2.0) || has_m(30.0) {
                if on {
                    add(&mut out, "end-tool-on", n, raw);
                }
                ended = true;
            }
        }
        let mut special = false;
        if !g.is_empty() {
            special = has_g(53.0) || has_g(10.0) || has_g(92.0) || has_g(28.0) || has_g(30.0);
            if has_g(3.0) {
                motion = "G3";
            } else if has_g(2.0) {
                motion = "G2";
            } else if has_g(1.0) {
                motion = "G1";
            } else if has_g(0.0) {
                motion = "G0";
            } else if has_g(33.0) {
                motion = "G33"; // Gewindeschnitt: der Vorschub kommt aus K und der Drehzahl
            }
        }
        let moves = (w_x.is_some() || w_y.is_some() || w_z.is_some()) && !special;
        if !moves || motion.is_empty() || relative {
            if moves {
                end_stroke!();
            }
            if moves && motion.is_empty() {
                add(&mut out, "move-without-mode", n, raw);
            }
            continue;
        }
        let nx = if w_x.is_some() { w_x } else { x };
        let ny = if w_y.is_some() { w_y } else { y };
        let nz = if w_z.is_some() { w_z } else { z };
        let xy_moves = (w_x.is_some() && ne(w_x, x)) || (w_y.is_some() && ne(w_y, y));

        if motion != "G0" {
            if !(feed > 0.0) && motion != "G33" {
                add(&mut out, "cut-without-feed", n, raw);
            }
            if kind == "mill" {
                if nz.is_some_and(|v| v < 0.0) && !on && !blade {
                    add(&mut out, "cut-spindle-off", n, raw);
                }
            } else if kind == "lathe" {
                if ever_on && !on && (xy_moves || ne(nz, z)) {
                    add(&mut out, "cut-spindle-off", n, raw);
                }
            } else if xy_moves {
                if !on {
                    add(&mut out, "cut-tool-off", n, raw);
                } else if kind == "laser" {
                    if motion != "G1" || ne(nz, z) || nx.is_none() || ny.is_none() {
                        end_stroke!();
                        if s <= 0.0 {
                            add(&mut out, "cut-power-zero", n, raw);
                        }
                    } else {
                        if px.is_empty() {
                            sx = x;
                            sy = y;
                        }
                        px.push(nx.unwrap());
                        py.push(ny.unwrap());
                        if s > 0.0 {
                            powered = true;
                        } else {
                            zero.push(n);
                        }
                    }
                }
                cut = true;
            }
            if kind == "laser" && (!xy_moves || !on) {
                end_stroke!();
            }
        } else if kind == "mill" {
            if xy_moves && z.is_some_and(|v| v < -1e-6) {
                add(&mut out, "rapid-in-material", n, raw);
            }
            if let Some(v) = nz {
                if v < -1e-6 {
                    let k = here(nx, ny, &mut key_x, &mut key_y, &mut key);
                    if !(v >= cut_at.get(&k).copied().unwrap_or(f64::INFINITY) - 1e-6) {
                        add(&mut out, "rapid-into-material", n, raw);
                    }
                }
            }
        } else if kind == "plasma" && on && xy_moves {
            add(&mut out, "rapid-torch-on", n, raw);
        } else if kind == "laser" {
            end_stroke!();
        }
        // `o.bedW && …`: 0 und NaN schalten die Prüfung ab
        if let (Some(bw), Some(vx)) = (o.bed_w.filter(|v| *v != 0.0 && !v.is_nan()), nx) {
            if vx < -0.01 || vx > bw + 0.01 {
                add(&mut out, "off-bed", n, raw);
            }
        }
        if let (Some(bh), Some(vy)) = (o.bed_h.filter(|v| *v != 0.0 && !v.is_nan()), ny) {
            if vy < -0.01 || vy > bh + 0.01 {
                add(&mut out, "off-bed", n, raw);
            }
        }
        if motion != "G0" {
            if let Some(v) = nz {
                let k = here(nx, ny, &mut key_x, &mut key_y, &mut key);
                if v < cut_at.get(&k).copied().unwrap_or(f64::INFINITY) {
                    cut_at.insert(k, v);
                }
            }
        }
        x = nx;
        y = ny;
        z = nz;
    }

    end_stroke!();
    if late {
        out.sort_by_key(|i| i.line); // stabil wie im TypeScript
    }
    if !ended {
        add(&mut out, "no-end", lines.len(), "(no M2/M30)");
    }
    if on && !ended {
        add(&mut out, "end-tool-on", lines.len(), "(tool still on)");
    }
    if !ever_on && kind != "lathe" && (kind != "mill" || cut) {
        add(&mut out, "tool-never-on", 1, "(no M3/M4)");
    }
    json!(out.iter().map(|i| json!({ "rule": i.rule, "line": i.line, "text": i.text })).collect::<Vec<_>>())
}

#[derive(Deserialize)]
pub struct Job {
    code: String,
    o: LintOptions,
}

pub fn run(job: &Job) -> Value {
    lint_gcode(&job.code, &job.o)
}

/// Welche Regeln zur Maschinenart passen. Plotter: nichts einzuschalten (keine Spindel, kein Laser, kein Brenner) – wie die
/// Drehbank-Regeln (keine Werkzeug-Prüfungen; Vorschub, Ende und Bett bleiben). Andere Arten unverändert.
#[allow(dead_code)] // nur im Fenster (src-wasm, gcode_lint_kind)
pub fn lint_kind_of(mode: &str) -> &str {
    if mode == "plotter" {
        "lathe"
    } else {
        mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    /// Ein Gewinde braucht keinen Vorschub, aber eine laufende Spindel
    #[test]
    fn a_thread_brings_its_own_feed() {
        let rules = |g: &str| -> Vec<String> { lint_gcode(g, &serde_json::from_value(serde_json::json!({ "kind": "lathe" })).unwrap()).as_array().unwrap().iter().map(|i| i["rule"].as_str().unwrap().to_string()).collect() };
        assert_eq!(rules("G21\nG90\nM3 S300\nG0 X9 Z5\nG33 Z-12 K1.5\nG0 X12\nM5\nM30"), [""; 0]);
        assert_eq!(rules("G21\nG90\nM3 S300\nG0 X9 Z5\nM5\nG33 Z-12 K1.5\nM30"), ["cut-spindle-off"]);
        assert_eq!(rules("G21\nG90\nM3 S300\nG0 X9 Z5\nG1 Z-12\nM5\nM30"), ["cut-without-feed"]);
    }

    /// Schleppmesser (Issue #36): die Spindel bleibt dort mit Absicht aus – kein Hinweis, bis wieder ein Fräser dran ist
    #[test]
    fn drag_knife_cuts_with_the_spindle_off() {
        let rules = |code: &str, knife: &str| -> Vec<String> {
            let o: LintOptions = serde_json::from_value(json!({ "kind": "mill", "knife": knife })).unwrap();
            lint_gcode(code, &o).as_array().unwrap().iter().map(|i| format!("{}:{}", i["rule"].as_str().unwrap(), i["line"])).collect()
        };
        const KNIFE: &str = "drag knife - spindle stays off";
        let cut = "G0 X1 Y1\nG1 Z-0.3 F500\nG1 X20\nG0 Z5\n";
        let only = format!("G21\nG90\nG0 Z5\nM5 (spindle off)\n({KNIFE})\n{cut}M5\nM30");
        assert!(rules(&only, KNIFE).is_empty(), "{:?}", rules(&only, KNIFE));
        // ohne die Angabe wie bisher; ein leerer Text zählt nicht als Schleppmesser
        for k in ["", " "] {
            let r = rules(&only, k);
            assert!(r.len() == 2 && r.contains(&"cut-spindle-off:7".to_string()) && r.contains(&"cut-spindle-off:8".to_string()), "{r:?}");
        }
        // Fräser, dann Messer, dann wieder ein Fräser, bei dem die Spindel fehlt: nur der letzte wird gemeldet
        let mixed = format!("G21\nG90\nG0 Z5\nM3 S9000\n{cut}M5\nM0 (change)\nM5\n({KNIFE})\n{cut}M3 S9000\n{cut}M5\n{cut}M30");
        assert!(rules(&mixed, KNIFE).iter().all(|r| r.starts_with("cut-spindle-off:")) && rules(&mixed, KNIFE).len() == 2, "{:?}", rules(&mixed, KNIFE));
        let m6 = format!("G21\nG90\nG0 Z5\nM3 S9000\n{cut}M5\n({KNIFE})\n{cut}M6 T2\n{cut}M30");
        assert_eq!(rules(&m6, KNIFE).len(), 2);
    }

    #[test]
    fn kind_of_a_machine() {
        assert_eq!(lint_kind_of("plotter"), "lathe");
        for m in ["mill", "laser", "plasma", "lathe"] {
            assert_eq!(lint_kind_of(m), m);
        }
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn same_gcode_lint_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/gcodelint-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 30, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }

    #[test]
    fn words_like_the_regex() {
        let w = words("G1X10.5 Y-.25 Z+3E2 F1. S1e Q");
        assert_eq!(w, vec![('G', 1.0), ('X', 10.5), ('Y', -0.25), ('Z', 300.0), ('F', 1.0), ('S', 1.0)]);
        assert_eq!(strip_parens("a(b)c(d"), "ac(d");
        assert_eq!(strip_semicolon("G1 ; x ; y"), "G1 ");
        assert_eq!(strip_semicolon("G1 ;a\rb;c"), "G1 ;a\rb");
        assert_eq!(words("X1.E2 Y.5"), vec![('X', 100.0), ('Y', 0.5)]);
    }
}
