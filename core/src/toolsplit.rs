//! EINE DATEI JE WERKZEUG beim Speichern von Fräs-G-Code (Post-Prozessor „Werkzeugwechsel: eine Datei je Werkzeug“).
//! Für Maschinen ohne Werkzeugwechsel im Programm: jedes Werkzeug bekommt ein eigenes, vollständiges Programm.
//!
//! Zerlegt wird der fertige neutrale Fräs-G-Code (vor dem Post-Prozessor, cam.ts → millgcode.rs/gcodefinish.rs), dessen
//! Aufbau bekannt ist:
//! - Kopf: G21, G90, eigene Start-Zeilen, `G0 Z… (safe height)`, Liste der Werkzeuge (Kommentare)
//! - je Werkzeug: Kommentar `(tool: …)` (+ Wählrad), `M3/M4 S…` (+ M8 und G4 vom Spindel-Start), `F…`, die Formen
//! - Werkzeugwechsel: `G0 Z…`, (M9), `M5`, eigene Zeilen „zwischen“, `M0`/`M6 T…` – Spindel steht dabei
//! - Ende: `G0 Z…`, (M9), `M5`, Parkposition, eigene End-Zeilen, `M30`
//! Ein M0 bei laufender Spindel ist ein Messpunkt gegen Wärme-Drift (kein Werkzeugwechsel) und bleibt, wo er ist.
//!
//! Datei k = Kopf + Kommentar des Werkzeugs + Abschnitt k (ab dem Einschalten der Spindel bis zur letzten Bewegung, die
//! auf sicherer Höhe endet) + Ende des Programms. Hat Abschnitt k andere Modi als der Kopf (G17–G19, G90/G91, G93/G94,
//! G54–G59, G90.1/G91.1, G20/G21), steht eine Zeile mit diesen Modi hinter dem Kopf. Jede Datei wird geprüft: kein
//! Werkzeugwechsel darin, Spindel an vor dem ersten Schnitt, sichere Höhe vor der ersten Fahrt in X/Y, am Ende Spindel aus
//! und M30. Passt etwas nicht, gibt es einen Fehler und keine Dateien.
use crate::jobtext::ascii;
use serde::Deserialize;
use serde_json::{json, Value};

/// Werkzeug eines Abschnitts: Nummer in der Werkzeugliste (0 = keins / Standard) und Name
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ToolInfo {
    #[serde(default)]
    pub num: u32,
    #[serde(default)]
    pub name: String,
}

/// Eine fertige Datei: Name (ohne Ordner) und Inhalt
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub file: String,
    pub gcode: String,
}

/// Wörter einer Zeile ohne Kommentare (Buchstabe groß, Zahl)
pub(crate) fn words(line: &str) -> Vec<(char, f64)> {
    let mut code = String::with_capacity(line.len());
    let mut open = false;
    for c in line.chars() {
        match c {
            '(' => open = true,
            ')' if open => open = false,
            ';' if !open => break,
            _ if !open => code.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let mut it = code.chars().filter(|c| !c.is_whitespace()).peekable();
    while let Some(c) = it.next() {
        if !c.is_ascii_alphabetic() {
            continue;
        }
        let mut num = String::new();
        while let Some(&d) = it.peek() {
            if d.is_ascii_digit() || d == '.' || d == '-' || d == '+' {
                num.push(d);
                it.next();
            } else {
                break;
            }
        }
        if let Ok(v) = num.parse::<f64>() {
            out.push((c, v));
        }
    }
    out
}

pub(crate) fn has(w: &[(char, f64)], c: char, v: f64) -> bool {
    w.iter().any(|&(l, x)| l == c && (x - v).abs() < 1e-6)
}
fn axis(w: &[(char, f64)]) -> bool {
    w.iter().any(|&(l, _)| matches!(l, 'X' | 'Y' | 'Z' | 'A' | 'B' | 'C'))
}
/// Fahrt: Achsen-Wort, aber kein G4 (Warten), G10/G92 (Nullpunkte), G28.1/G30.1
pub(crate) fn motion(w: &[(char, f64)]) -> bool {
    axis(w) && !has(w, 'G', 4.0) && !has(w, 'G', 10.0) && !w.iter().any(|&(l, v)| l == 'G' && ((92.0..93.0).contains(&v) || (v - 28.1).abs() < 1e-6 || (v - 30.1).abs() < 1e-6))
}
pub(crate) fn spindle_on(w: &[(char, f64)]) -> bool {
    has(w, 'M', 3.0) || has(w, 'M', 4.0)
}
pub(crate) fn spindle_off(w: &[(char, f64)]) -> bool {
    has(w, 'M', 5.0)
}
pub(crate) fn pause(w: &[(char, f64)]) -> bool {
    has(w, 'M', 0.0) || has(w, 'M', 1.0) || has(w, 'M', 6.0)
}
fn end(w: &[(char, f64)]) -> bool {
    has(w, 'M', 30.0) || has(w, 'M', 2.0)
}
/// nur Kommentar (keine Wörter, nicht leer)
fn comment_only(l: &str) -> bool {
    !l.trim().is_empty() && words(l).is_empty()
}

/// Modi, die über Zeilen hinweg gelten (ohne Bewegungsart): Ebene, Maß, Vorschub-Art, Nullpunkt, Bogenmittelpunkt, Einheit
#[derive(Clone, Debug, Default, PartialEq)]
struct Modes([Option<u32>; 6]);
impl Modes {
    fn read(&mut self, w: &[(char, f64)]) {
        for &(l, v) in w {
            if l != 'G' {
                continue;
            }
            let k = (v * 10.0).round() as u32; // G90.1 → 901
            let g = match k {
                170 | 180 | 190 => 0,
                900 | 910 => 1,
                930 | 940 => 2,
                540..=590 if k % 10 == 0 => 3,
                901 | 911 => 4,
                200 | 210 => 5,
                _ => continue,
            };
            self.0[g] = Some(k);
        }
    }
    /// Zeile, die die Modi `want` herstellt, wo sie von `self` abweichen (None = gleich)
    fn line_to(&self, want: &Modes) -> Option<String> {
        let mut w = Vec::new();
        for g in 0..6 {
            if let Some(k) = want.0[g] {
                if self.0[g] != Some(k) {
                    w.push(if k % 10 == 0 { format!("G{}", k / 10) } else { format!("G{}.{}", k / 10, k % 10) });
                }
            }
        }
        (!w.is_empty()).then(|| w.join(" "))
    }
}
fn modes_of(lines: &[&str]) -> Modes {
    let mut m = Modes::default();
    for l in lines {
        m.read(&words(l));
    }
    m
}

/// Name sicher für eine Datei: ASCII (Umlaute umgeschrieben), nur A–Z a–z 0–9 - _, höchstens `max` Zeichen
pub fn clean_name(s: &str, max: usize) -> String {
    let a = ascii(s);
    let mut out = String::with_capacity(a.len());
    for c in a.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' };
        if c == '_' && (out.is_empty() || out.ends_with('_')) {
            continue;
        }
        out.push(c);
    }
    let mut out: String = out.chars().take(max).collect();
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// `<Name>_<k>_T<Nummer>_<Werkzeug>.<Endung>` (k ab 1)
pub fn file_name(name: &str, k: usize, t: &ToolInfo) -> String {
    let (base, ext) = match name.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() && !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()) => (b, e),
        _ => (name, "gcode"),
    };
    let base = Some(clean_name(base, 60)).filter(|b| !b.is_empty()).unwrap_or_else(|| "job".into());
    let ext = Some(clean_name(ext, 8)).filter(|e| !e.is_empty()).unwrap_or_else(|| "gcode".into());
    let tool = Some(clean_name(&t.name, 40)).filter(|n| !n.is_empty()).unwrap_or_else(|| "tool".into());
    format!("{base}_{k}_T{}_{tool}.{ext}", t.num)
}

/// Eine Datei prüfen: Err = Grund
pub fn check_part(code: &str) -> Result<(), &'static str> {
    let (mut on, mut cut_mode, mut safe, mut was_on, mut last_end) = (false, false, false, false, false);
    for l in code.split('\n') {
        let w = words(l);
        if w.is_empty() {
            continue;
        }
        last_end = end(&w);
        if pause(&w) && !on {
            return Err("toolchange");
        }
        for &(c, v) in &w {
            if c == 'G' && [0.0, 1.0, 2.0, 3.0].contains(&v) {
                cut_mode = v != 0.0;
            }
        }
        if motion(&w) {
            let xy = w.iter().any(|&(l, _)| matches!(l, 'X' | 'Y' | 'A' | 'B' | 'C'));
            let z = w.iter().find(|&&(l, _)| l == 'Z').map(|&(_, v)| v);
            if !xy && !cut_mode && z.is_some_and(|z| z > 0.0) {
                safe = true;
            }
            if xy && !safe {
                return Err("nosafez");
            }
            if cut_mode && !on {
                return Err("cutoff");
            }
        }
        if spindle_on(&w) {
            on = true;
            was_on = true;
        }
        if spindle_off(&w) {
            on = false;
        }
    }
    if !was_on {
        return Err("noon");
    }
    if on {
        return Err("endon");
    }
    if !last_end {
        return Err("noend");
    }
    Ok(())
}

/// Fertigen Fräs-G-Code in eine Datei je Abschnitt zerlegen. `tools` = Werkzeug je Abschnitt (wie sectionTools),
/// `name` = Dateiname des ganzen Programms (für die Namen der Teile). Err: "structure" (Abschnitte passen nicht zu den
/// Werkzeugen) oder "part:<k>:<Grund>"
pub fn split(gcode: &str, tools: &[ToolInfo], name: &str) -> Result<Vec<Part>, String> {
    let lines: Vec<&str> = gcode.split('\n').collect();
    let w: Vec<Vec<(char, f64)>> = lines.iter().map(|l| words(l)).collect();
    let n = lines.len();
    // Werkzeugwechsel: Pause bei stehender Spindel, nachdem sie schon einmal lief
    let (mut on, mut ran) = (false, false);
    let mut changes = Vec::new();
    for i in 0..n {
        if pause(&w[i]) && !on && ran {
            changes.push(i);
        }
        if spindle_on(&w[i]) {
            on = true;
            ran = true;
        }
        if spindle_off(&w[i]) {
            on = false;
        }
    }
    if tools.len() < 2 || changes.len() + 1 != tools.len() {
        return Err("structure".into());
    }
    let bad = || "structure".to_string();
    // Einschalten je Abschnitt: das erste M3/M4 im Programm bzw. nach dem Wechsel – davor keine Fahrt seit dem Wechsel
    let mut starts = Vec::new();
    for k in 0..tools.len() {
        let from = if k == 0 { 0 } else { changes[k - 1] + 1 };
        let s = (from..n).find(|&i| spindle_on(&w[i])).ok_or_else(bad)?;
        if k > 0 && (from..s).any(|i| motion(&w[i]) || pause(&w[i])) {
            return Err(bad());
        }
        if k + 1 < tools.len() && s > changes[k] {
            return Err(bad());
        }
        starts.push(s);
    }
    // Kommentar direkt vor dem Einschalten ((tool: …), Wählrad)
    let note = |s: usize| {
        let mut c = s;
        while c > 0 && comment_only(lines[c - 1]) {
            c -= 1;
        }
        c
    };
    // Kopf: alles vor dem Kommentar des ersten Werkzeugs, ohne die Liste der Werkzeuge und Leerzeilen davor
    let mut head = note(starts[0]);
    while head > 0 && (lines[head - 1].trim().is_empty() || comment_only(lines[head - 1])) {
        head -= 1;
    }
    // Ende: das letzte M5 samt M9 und Leerzeilen davor bis zum Schluss
    let last_off = (0..n).rev().find(|&i| spindle_off(&w[i])).ok_or_else(bad)?;
    let mut tail = last_off;
    while tail > 0 && !motion(&w[tail - 1]) && !spindle_on(&w[tail - 1]) && !pause(&w[tail - 1]) {
        tail -= 1;
    }
    if tail <= *starts.last().unwrap() || (tail..n).any(|i| pause(&w[i]) || spindle_on(&w[i])) {
        return Err(bad());
    }
    let head_modes = modes_of(&lines[..head]);
    let mut parts = Vec::new();
    for (k, t) in tools.iter().enumerate() {
        let s = starts[k];
        // Abschnitt bis zur letzten Fahrt vor dem Wechsel (endet auf sicherer Höhe) bzw. bis zum Ende des Programms
        let stop = if k + 1 < tools.len() { (s..changes[k]).rev().find(|&i| motion(&w[i])).map(|i| i + 1).ok_or_else(bad)? } else { tail };
        if k > 0 && (changes[k - 1] + 1..note(s)).any(|i| !w[i].is_empty()) {
            return Err(bad());
        }
        let mut out: Vec<String> = lines[..head].iter().map(|l| l.to_string()).collect();
        if let Some(m) = head_modes.line_to(&modes_of(&lines[..s])) {
            out.push(m);
        }
        out.push(String::new());
        out.extend(lines[note(s)..stop].iter().map(|l| l.to_string()));
        out.extend(lines[tail..].iter().map(|l| l.to_string()));
        let code = out.join("\n");
        check_part(&code).map_err(|why| format!("part:{}:{why}", k + 1))?;
        parts.push(Part { file: file_name(name, k + 1, t), gcode: code });
    }
    Ok(parts)
}

/// Für das Fenster (WebAssembly "gcode_split_tools"): { gcode, tools: [{num, name}], name } →
/// { ok: true, parts: [{ file, gcode }] } | { ok: false, why }
pub fn run(a: &Value) -> Value {
    let gcode = a["gcode"].as_str().unwrap_or("");
    let tools: Vec<ToolInfo> = serde_json::from_value(a["tools"].clone()).unwrap_or_default();
    let name = a["name"].as_str().unwrap_or("job.gcode");
    match split(gcode, &tools, name) {
        Ok(p) => json!({ "ok": true, "parts": p.iter().map(|p| json!({ "file": p.file, "gcode": p.gcode })).collect::<Vec<_>>() }),
        Err(why) => json!({ "ok": false, "why": why }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gcodelint::{lint_gcode, LintOptions};
    use std::collections::BTreeSet;

    fn t(num: u32, name: &str) -> ToolInfo {
        ToolInfo { num, name: name.into() }
    }

    /// Aufbau wie millgcode.rs (tests/fixtures/post-drawing.gcode), mit Messpunkt gegen Drift im zweiten Abschnitt
    const TWO: &str = "G21 (units mm)\nG90 (absolute positioning)\nG0 Z5.00 (safe height)\n(tools in this program: 2)\n(  1. 3 mm Flat, diameter 3.0 mm)\n(  2. V-Bit 60, diameter 6.0 mm)\n\n(tool: 3 mm Flat, diameter 3.0 mm)\nM3 S18000 (spindle on, 18000 RPM)\nF1200 (feed 1200 mm/min)\n\n(Shape 1: drill hole)\nG0 Z5.00\nG0 X20.000 Y20.000\nG0 Z0.50\nG1 Z-1.500 F300\nG0 Z5.00\n\nG0 Z5.00\nM5 (spindle off)\nM0 (TOOL CHANGE 2: insert V-Bit 60, diameter 6.0 mm, re-zero Z)\n\n(tool: V-Bit 60, diameter 6.0 mm)\nM3 S12000 (spindle on, 12000 RPM)\nG4 P2 (let the spindle spin up)\nF1500 (feed 1500 mm/min)\n\n(--- shape 2 ---)\nG0 Z5.00\nG0 X25.000 Y83.000\nG1 Z-1.000 F400\nG1 X10.000 Y83.000 F1500\nG0 Z5.00\nM0 (Re-measure tool - thermal drift)\nG0 X30.000 Y83.000\nG1 Z-1.000 F400\nG1 X40.000 F1500\nG0 Z5.00\n\nG0 Z5.00\nM5 (spindle off)\nG0 X0 Y0 (park position)\nM30 (program end)\n";

    fn lint_rules(code: &str) -> BTreeSet<String> {
        let o: LintOptions = serde_json::from_value(json!({ "kind": "mill" })).unwrap();
        lint_gcode(code, &o).as_array().unwrap().iter().map(|i| i["rule"].as_str().unwrap().to_string()).collect()
    }
    /// Regeln, die in keiner Datei vorkommen dürfen
    const NEVER: [&str; 8] = ["cut-spindle-off", "rapid-into-material", "rapid-in-material", "tool-never-on", "end-tool-on", "no-end", "after-end", "cut-without-feed"];

    #[test]
    fn two_tools_make_two_complete_programs() {
        let p = split(TWO, &[t(1, "3 mm Flat"), t(4, "V-Bit 60°")], "Schild Ärger.gcode").unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].file, "Schild_Aerger_1_T1_3_mm_Flat.gcode");
        assert_eq!(p[1].file, "Schild_Aerger_2_T4_V-Bit_60deg.gcode");
        assert_eq!(
            p[0].gcode,
            "G21 (units mm)\nG90 (absolute positioning)\nG0 Z5.00 (safe height)\n\n(tool: 3 mm Flat, diameter 3.0 mm)\nM3 S18000 (spindle on, 18000 RPM)\nF1200 (feed 1200 mm/min)\n\n(Shape 1: drill hole)\nG0 Z5.00\nG0 X20.000 Y20.000\nG0 Z0.50\nG1 Z-1.500 F300\nG0 Z5.00\n\nG0 Z5.00\nM5 (spindle off)\nG0 X0 Y0 (park position)\nM30 (program end)\n"
        );
        assert_eq!(
            p[1].gcode,
            "G21 (units mm)\nG90 (absolute positioning)\nG0 Z5.00 (safe height)\n\n(tool: V-Bit 60, diameter 6.0 mm)\nM3 S12000 (spindle on, 12000 RPM)\nG4 P2 (let the spindle spin up)\nF1500 (feed 1500 mm/min)\n\n(--- shape 2 ---)\nG0 Z5.00\nG0 X25.000 Y83.000\nG1 Z-1.000 F400\nG1 X10.000 Y83.000 F1500\nG0 Z5.00\nM0 (Re-measure tool - thermal drift)\nG0 X30.000 Y83.000\nG1 Z-1.000 F400\nG1 X40.000 F1500\nG0 Z5.00\n\nG0 Z5.00\nM5 (spindle off)\nG0 X0 Y0 (park position)\nM30 (program end)\n"
        );
        for part in &p {
            assert_eq!(check_part(&part.gcode), Ok(()));
            let r = lint_rules(&part.gcode);
            for rule in NEVER {
                assert!(!r.contains(rule), "{}: {rule}", part.file);
            }
        }
    }

    #[test]
    fn spindle_start_own_lines_and_m6_stay_complete() {
        // Umrichter am Kühlmittel-Ausgang (M8/M9, 8 s), eigene Zeilen am Anfang/zwischen/Ende, Werkzeugwechsel mit M6 T…
        let s = crate::spindlestart::stored(Some(r#"{"m8":true,"wait":8}"#));
        let g = crate::spindlestart::apply(&TWO.replace("M0 (TOOL CHANGE 2", "M6 T4 (TOOL CHANGE 2"), &s, "(on)", "(off)", "(spin up)");
        let own = crate::gcodelines::Own { start: vec!["M7".into()], between: vec!["M9".into(), "M65 P1".into()], end: vec!["M65 P0".into()], notes: vec!["(own)".into(), "(own end)".into()] };
        let g = crate::gcodelines::insert(&g, &own);
        let p = split(&g, &[t(1, "a"), t(4, "b")], "x.nc").unwrap();
        assert_eq!(p.iter().map(|p| p.file.as_str()).collect::<Vec<_>>(), ["x_1_T1_a.nc", "x_2_T4_b.nc"]);
        for part in &p {
            let c = &part.gcode;
            assert!(c.contains("M7\n") && c.contains("M65 P0\n"), "{c}");
            assert!(!c.contains("M65 P1") && !c.contains("M6 T4"), "{c}");
            // M8 + Wartezeit hinter dem Einschalten, M9 vor dem M5 am Ende
            assert!(c.contains("M8 (on)\nG4 P8 (spin up)"), "{c}");
            assert!(c.contains("M9 (off)\nM5 (spindle off)\nG0 X0 Y0"), "{c}");
            assert_eq!(check_part(c), Ok(()));
            let r = lint_rules(c);
            for rule in NEVER {
                assert!(!r.contains(rule), "{}: {rule}", part.file);
            }
        }
    }

    #[test]
    fn wrong_structure_gives_no_files() {
        // ein Werkzeug: nichts zu teilen
        assert_eq!(split(TWO, &[t(1, "a")], "x.gcode"), Err("structure".into()));
        // drei Werkzeuge gemeldet, zwei Abschnitte da
        assert_eq!(split(TWO, &[t(1, "a"), t(2, "b"), t(3, "c")], "x.gcode"), Err("structure".into()));
        // Fahrt zwischen Wechsel und Einschalten
        let g = TWO.replace("(tool: V-Bit 60, diameter 6.0 mm)\n", "G0 X1 Y1\n");
        assert_eq!(split(&g, &[t(1, "a"), t(2, "b")], "x.gcode"), Err("structure".into()));
        // ohne M30 am Ende
        let g = TWO.replace("M30 (program end)\n", "");
        assert_eq!(split(&g, &[t(1, "a"), t(2, "b")], "x.gcode"), Err("part:1:noend".into()));
        assert_eq!(run(&json!({ "gcode": TWO, "tools": [{ "num": 1, "name": "a" }], "name": "x.gcode" })), json!({ "ok": false, "why": "structure" }));
    }

    #[test]
    fn modes_of_a_section_are_restored() {
        // Abschnitt 2 rechnet in G91.1 (aus Abschnitt 1): die Datei dafür stellt es hinter dem Kopf her
        let g = TWO.replace("(Shape 1: drill hole)\n", "(Shape 1: drill hole)\nG91.1 G17\n");
        let p = split(&g, &[t(1, "a"), t(2, "b")], "x.gcode").unwrap();
        assert!(p[1].gcode.starts_with("G21 (units mm)\nG90 (absolute positioning)\nG0 Z5.00 (safe height)\nG17 G91.1\n\n(tool: V-Bit"), "{}", p[1].gcode);
        assert!(!p[0].gcode.contains("G17 G91.1\n\n"));
    }

    #[test]
    fn check_part_finds_unsafe_programs() {
        assert_eq!(check_part("G90\nG0 Z5\nM3 S1000\nG0 X1 Y1\nG1 Z-1 F100\nG0 Z5\nM5\nM30"), Ok(()));
        assert_eq!(check_part("G90\nM3 S1000\nG0 X1 Y1\nG0 Z5\nM5\nM30"), Err("nosafez"));
        assert_eq!(check_part("G90\nG0 Z5\nG0 X1 Y1\nG1 Z-1 F100\nM3 S1000\nM5\nM30"), Err("cutoff"));
        assert_eq!(check_part("G90\nG0 Z5\nM3 S1000\nG0 X1\nM5\nM0\nM3 S1000\nM5\nM30"), Err("toolchange"));
        assert_eq!(check_part("G90\nG0 Z5\nM3 S1000\nG0 X1\nM30"), Err("endon"));
        assert_eq!(check_part("G90\nG0 Z5\nM3 S1000\nG0 X1\nM5"), Err("noend"));
        assert_eq!(check_part("G90\nG0 Z5\nG0 X1\nM30"), Err("noon"));
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("cnc-auftrag.gcode", 1, &t(3, "6 mm Fräser (Nut) / ø3")), "cnc-auftrag_1_T3_6_mm_Fraeser_Nut_D3.gcode");
        assert_eq!(file_name("../../etc/passwd", 2, &t(0, "")), "etc_passwd_2_T0_tool.gcode");
        assert_eq!(file_name("Teil.nc", 2, &t(12, "„V-Bit“ 90°")), "Teil_2_T12_V-Bit_90deg.nc");
        assert_eq!(file_name("", 1, &t(1, "x")), "job_1_T1_x.gcode");
        let long = "a".repeat(200);
        assert!(file_name(&long, 1, &t(1, &long)).len() < 120);
        assert_eq!(clean_name("中文", 10), "");
    }

    /// Alle festen Fräs-Fälle (tests/fixtures/millgcode-cases.json.gz) mit mehr als einem Werkzeug: jede Datei ist
    /// vollständig und die Prüfung (gcodelint) findet in keiner etwas, das im ganzen Programm nicht schon war
    #[test]
    fn every_multi_tool_case_splits_into_clean_programs() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/millgcode-cases.json.gz");
        let cases: Value = serde_json::from_reader(flate2::read::GzDecoder::new(std::fs::File::open(&path).unwrap())).unwrap();
        let mut split_cases = 0;
        for c in cases.as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let job: crate::millgcode::Job = serde_json::from_value(c["job"].clone()).unwrap();
            let full = crate::millgcode::generate_full(&job).unwrap();
            if full.section_tools.len() < 2 {
                continue;
            }
            let tools: Vec<ToolInfo> = full.section_tools.iter().map(|s| match s {
                Some(i) => t(*i as u32 + 1, &job.tools[*i].name),
                None => t(0, "Standard"),
            }).collect();
            // mit Werkzeugtabelle (M6 T… schon vor dem ersten Werkzeug) wird nicht zerlegt – „eine Datei je Werkzeug“
            // schaltet die Tabelle ab (activePost in postSetting.ts); kommt so ein Programm doch, gibt es keine Dateien
            if job.tool_table {
                assert!(split(&full.gcode, &tools, "case.gcode").is_err(), "{name}: tool table split");
                continue;
            }
            let parts = split(&full.gcode, &tools, "case.gcode").unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(parts.len(), tools.len());
            let all = lint_rules(&full.gcode);
            for rule in NEVER.iter().filter(|r| all.contains(**r)) {
                println!("already in the whole program: {name}: {rule}");
            }
            // Schnitte: Zeilen mit G1/G2/G3 und einer Achse
            let cut = |code: &str| code.lines().filter(|l| { let w = words(l); axis(&w) && (has(&w, 'G', 1.0) || has(&w, 'G', 2.0) || has(&w, 'G', 3.0)) }).count();
            let mut lines = 0;
            for p in &parts {
                let r = lint_rules(&p.gcode);
                // was das ganze Programm schon hat, kommt vom Fräs-Generator, nicht vom Zerlegen
                for rule in NEVER {
                    assert!(!r.contains(rule) || all.contains(rule), "{name} {}: {rule}", p.file);
                }
                assert!(r.is_subset(&all), "{name} {}: {r:?} vs {all:?}", p.file);
                lines += cut(&p.gcode);
            }
            // kein Schnitt geht verloren, keiner kommt doppelt
            assert_eq!(lines, cut(&full.gcode), "{name}");
            split_cases += 1;
        }
        assert!(split_cases >= 1, "no case with several tools");
        println!("{split_cases} cases with several tools split");
    }
}
