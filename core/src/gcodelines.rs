//! EIGENE G-CODE-ZEILEN im Auftrag: am Anfang, zwischen zwei Arbeitsgängen (Werkzeugwechsel bzw. Laser-Ebenen) und am
//! Ende. Gespeichert je Maschinen-Art (cnc_craft_gcode_lines), hier geprüft und eingesetzt. Was den Auftrag kaputt
//! machen oder Werkzeug/Laser ungewollt einschalten würde, wird abgelehnt. Fenster: src-ui/ownlines.rs.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// GRBL liest höchstens 80 Zeichen je Zeile, ältere Stände 70
pub const MAX_LEN: usize = 70;
/// so viele Zeilen je Feld
pub const MAX_LINES: usize = 50;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Own {
    #[serde(default)]
    pub start: Vec<String>,
    #[serde(default)]
    pub between: Vec<String>,
    #[serde(default)]
    pub end: Vec<String>,
    /// Kommentarzeilen davor und danach (fertig, mit Klammern)
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Zeile (ab 1) und warum sie nicht geht (glines.err.*)
#[derive(Clone, Debug, PartialEq)]
pub struct Bad {
    pub line: usize,
    pub why: &'static str,
}

/// Text eines Feldes → Zeilen ohne Leerzeilen; die Zahl ist die Zeile im Feld (ab 1)
fn lines_of(text: &str) -> Vec<(usize, String)> {
    text.lines().enumerate().map(|(i, l)| (i + 1, l.trim().to_string())).filter(|(_, l)| !l.is_empty()).collect()
}

/// Zeile ohne Kommentare; None = Klammern passen nicht
fn code_of(line: &str) -> Option<String> {
    let mut out = String::new();
    let mut open = false;
    for c in line.chars() {
        match (c, open) {
            ('(', true) | (')', false) => return None,
            ('(', false) => open = true,
            (')', true) => open = false,
            (';', false) => return Some(out),
            (_, false) => out.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    if open {
        None
    } else {
        Some(out)
    }
}

/// Wörter einer Zeile (Buchstabe + Zahl); None = etwas ist kein Wort
fn words(code: &str) -> Option<Vec<(char, f64)>> {
    let c: Vec<char> = code.chars().filter(|c| !c.is_whitespace()).collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_uppercase() {
            return None;
        }
        let mut j = i + 1;
        while j < c.len() && (c[j].is_ascii_digit() || matches!(c[j], '.' | '+' | '-')) {
            j += 1;
        }
        out.push((c[i], c[i + 1..j].iter().collect::<String>().parse().ok()?));
        i = j;
    }
    Some(out)
}

/// Ein Feld prüfen. mode: mill, laser, plasma, lathe; place: start, between, end.
/// Antwort: was nicht geht, und die Zeilen, die die Maschine bewegen oder den Nullpunkt ändern (nur Hinweis)
pub fn check(mode: &str, place: &str, text: &str) -> (Vec<Bad>, Vec<usize>) {
    let (mut bad, mut moves) = (vec![], vec![]);
    let beam = mode == "laser" || mode == "plasma";
    let list = lines_of(text);
    let mut relative = None;
    'line: for (k, (n, l)) in list.iter().enumerate() {
        let why = 'why: {
            if k >= MAX_LINES {
                break 'why "many";
            }
            if l.chars().any(|c| !(' '..='\u{7e}').contains(&c) && c != '\t') {
                break 'why "ascii";
            }
            // diese Zeichen fängt GRBL auch mitten in einem Kommentar ab
            if l.contains(['!', '~', '?', '$', '%']) || l.starts_with('[') {
                break 'why "char";
            }
            if l.len() > MAX_LEN {
                break 'why "long";
            }
            let Some(code) = code_of(l) else { break 'why "paren" };
            let Some(w) = words(&code) else { break 'why "word" };
            let mut moving = false;
            for &(c, v) in &w {
                let is = |list: &[f64]| list.contains(&v);
                match c {
                    'M' if is(&[2.0, 30.0, 98.0, 99.0]) => break 'why "end",
                    'M' if is(&[0.0, 1.0, 6.0, 60.0]) => break 'why "pause",
                    'T' => break 'why "pause",
                    // Laser: danach bliebe der Strahl für alle weiteren Ebenen aus
                    'M' if v == 5.0 && mode == "laser" && place == "between" => break 'why "tool",
                    'M' if is(&[3.0, 4.0]) && !(mode == "mill" && place == "start") => break 'why "tool",
                    // an der Drehbank kann am Kühlmittel-Ausgang der Motor hängen
                    'M' if is(&[7.0, 8.0]) && mode == "lathe" => break 'why "tool",
                    'S' if beam => break 'why "tool",
                    'G' if is(&[7.0, 8.0, 18.0, 19.0, 20.0, 41.0, 42.0, 93.0, 95.0]) => break 'why "modal",
                    'G' if v == 91.0 => relative = Some(*n),
                    'G' if v == 90.0 => relative = None,
                    'G' if is(&[0.0, 1.0, 2.0, 3.0, 10.0, 28.0, 30.0, 33.0, 53.0, 92.0]) || (38.0..39.0).contains(&v) || (54.0..60.0).contains(&v) || (73.0..90.0).contains(&v) => moving = true,
                    'X' | 'Y' | 'Z' | 'A' | 'B' | 'C' | 'U' | 'V' | 'W' => moving = true,
                    'F' if place == "between" => moving = true,
                    'O' => break 'why "word",
                    _ => {}
                }
            }
            if moving {
                if place == "between" {
                    break 'why "moves";
                }
                moves.push(*n);
            }
            continue 'line;
        };
        bad.push(Bad { line: *n, why });
    }
    if let Some(line) = relative {
        bad.push(Bad { line, why: "g91" });
    }
    (bad, moves)
}

/// Gibt es das Feld „zwischen“ bei dieser Maschinen-Art?
pub fn has_between(mode: &str) -> bool {
    mode != "plasma"
}

/// Gespeichertes ({ mill: { start, between, end }, … }) für eine Maschinen-Art. Ok(None) = nichts eingetragen,
/// Err = die Zeilen bestehen die Prüfung nicht (von Hand geänderte Einstellungen)
pub fn stored(raw: &str, mode: &str) -> Result<Option<Own>, ()> {
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return Ok(None) };
    let get = |place: &str| -> Result<Vec<String>, ()> {
        let text = v[mode][place].as_str().unwrap_or("");
        if place == "between" && !has_between(mode) {
            return Ok(vec![]);
        }
        if !check(mode, place, text).0.is_empty() {
            return Err(());
        }
        Ok(lines_of(text).into_iter().map(|x| x.1).collect())
    };
    let own = Own { start: get("start")?, between: get("between")?, end: get("end")?, notes: vec![] };
    Ok(if own.start.is_empty() && own.between.is_empty() && own.end.is_empty() { None } else { Some(own) })
}

/// Wörter einer Zeile des fertigen Programms (ohne Kommentare)
fn prog_words(l: &str) -> Vec<(char, f64)> {
    code_of(l.trim()).and_then(|c| words(&c)).unwrap_or_default()
}

/// Zeilen einsetzen: Anfang = hinter G90 (vor der ersten Bewegung), zwischen = vor jedem Werkzeugwechsel (M0/M6 hinter
/// M5, Spindel aus), Ende = vor M30
pub fn insert(gcode: &str, own: &Own) -> String {
    let lines: Vec<&str> = gcode.split('\n').collect();
    let w: Vec<Vec<(char, f64)>> = lines.iter().map(|l| prog_words(l)).collect();
    let has = |i: usize, c: char, v: f64| w[i].contains(&(c, v));
    let start = match (0..lines.len()).find(|&i| has(i, 'G', 90.0)) {
        Some(mut i) => {
            i += 1;
            while i < lines.len() && !w[i].is_empty() && w[i].iter().all(|x| matches!(x, ('G', v) if [94.0, 7.0, 8.0].contains(v)) || *x == ('M', 5.0)) {
                i += 1;
            }
            i
        }
        None => 0,
    };
    let end = (0..lines.len()).rev().find(|&i| has(i, 'M', 30.0) || has(i, 'M', 2.0));
    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + 16);
    fn put<'a>(list: &'a [String], notes: &'a [String], out: &mut Vec<&'a str>) {
        if list.is_empty() {
            return;
        }
        out.extend(notes.first().map(String::as_str));
        out.extend(list.iter().map(String::as_str));
        out.extend(notes.get(1).map(String::as_str));
    }
    // letzte Zeile mit Code vor der aktuellen: steht dort M5?
    let mut off = false;
    for (i, l) in lines.iter().enumerate() {
        if i == start {
            put(&own.start, &own.notes, &mut out);
        }
        if off && (has(i, 'M', 0.0) || has(i, 'M', 6.0)) {
            put(&own.between, &own.notes, &mut out);
        }
        if Some(i) == end {
            put(&own.end, &own.notes, &mut out);
        }
        if !w[i].is_empty() {
            off = has(i, 'M', 5.0);
        }
        out.push(l);
    }
    if end.is_none() {
        put(&own.end, &own.notes, &mut out);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(mode: &str, place: &str, text: &str) -> Vec<(usize, &'static str)> {
        check(mode, place, text).0.into_iter().map(|b| (b.line, b.why)).collect()
    }

    #[test]
    fn good_lines_pass() {
        for (m, p, t) in [
            ("mill", "start", "M7\nG4 P2 (wait for the pump)\nM64 P0"),
            ("mill", "start", "m3 s8000 ; warm up\nG4 P30\nM5"),
            ("mill", "between", "M9\nM65 P1"),
            ("laser", "between", "M8\nG4 P1"),
            ("laser", "end", "M9"),
            ("lathe", "end", "M65 P0"),
            ("mill", "end", "G91\nG0 Z5\nG90"),
            ("mill", "start", "\n\n"),
        ] {
            assert_eq!(why(m, p, t), vec![], "{m} {p} {t}");
        }
    }

    #[test]
    fn dangerous_lines_are_refused() {
        for (m, p, t, w) in [
            ("mill", "start", "M7\n\nM30", (3, "end")),
            ("mill", "end", "M2", (1, "end")),
            ("mill", "start", "M0", (1, "pause")),
            ("mill", "between", "T2 M6", (1, "pause")),
            ("mill", "between", "M3 S1000", (1, "tool")),
            ("mill", "end", "M03 S1000", (1, "tool")),
            ("laser", "start", "M4 S0", (1, "tool")),
            ("laser", "between", "S500", (1, "tool")),
            ("laser", "between", "M9\nM5", (2, "tool")),
            ("plasma", "start", "M3", (1, "tool")),
            ("lathe", "start", "M8", (1, "tool")),
            ("mill", "start", "G20", (1, "modal")),
            ("mill", "start", "G91\nG0 Z5", (1, "g91")),
            ("mill", "between", "G0 Z20", (1, "moves")),
            ("mill", "between", "F100", (1, "moves")),
            ("mill", "start", "$H", (1, "char")),
            ("mill", "start", "(really?)", (1, "char")),
            ("mill", "start", "[ESP444]", (1, "char")),
            ("mill", "start", "(Kühlung)", (1, "ascii")),
            ("mill", "start", "(open", (1, "paren")),
            ("mill", "start", "M7)", (1, "paren")),
            ("mill", "start", "pump on", (1, "word")),
            ("mill", "start", "G4 P", (1, "word")),
            ("mill", "start", "#1=5", (1, "word")),
            ("mill", "start", "O100", (1, "word")),
        ] {
            assert_eq!(why(m, p, t), vec![w], "{m} {p} {t}");
        }
        assert_eq!(why("mill", "start", &format!("({})", "a".repeat(80))), vec![(1, "long")]);
        assert_eq!(why("mill", "start", &"M7\n".repeat(52)), vec![(51, "many"), (52, "many")]);
    }

    #[test]
    fn moving_lines_are_named() {
        assert_eq!(check("mill", "start", "M7\nG0 Z20\nG55").1, vec![2, 3]);
        assert_eq!(check("mill", "end", "G53 G0 Z-2\nM9").1, vec![1]);
    }

    fn own() -> Own {
        Own { start: vec!["M7".into(), "G4 P2".into()], between: vec!["M9".into()], end: vec!["M65 P0".into()], notes: vec!["(own)".into(), "(own end)".into()] }
    }

    #[test]
    fn lines_land_at_the_right_place() {
        let g = "(job)\nG21 (mm)\nG90 (absolute)\nG0 Z5.00 (safe)\nM3 S1000\nG1 X1\nM0 (measure)\nG0 Z5.00\nM5 (off)\nM0 (change)\n\nM3 S500\nG1 X2\n\nG0 Z5.00\nM5 (off)\nG0 X0 Y0\nM30 (end)\n";
        assert_eq!(
            insert(g, &own()),
            "(job)\nG21 (mm)\nG90 (absolute)\n(own)\nM7\nG4 P2\n(own end)\nG0 Z5.00 (safe)\nM3 S1000\nG1 X1\nM0 (measure)\nG0 Z5.00\nM5 (off)\n(own)\nM9\n(own end)\nM0 (change)\n\nM3 S500\nG1 X2\n\nG0 Z5.00\nM5 (off)\nG0 X0 Y0\n(own)\nM65 P0\n(own end)\nM30 (end)\n"
        );
    }

    #[test]
    fn lathe_and_plasma_heads() {
        let o = Own { start: vec!["M7".into()], ..Own::default() };
        assert_eq!(insert("(t)\nG21\nG90\nG94\nG7\nM0 (hand)\nM30\n", &o), "(t)\nG21\nG90\nG94\nG7\nM7\nM0 (hand)\nM30\n");
        assert_eq!(insert("G21\nG90\nM5 (off)\nG0 X1\nM30", &o), "G21\nG90\nM5 (off)\nM7\nG0 X1\nM30");
        // ohne Kopf und Ende
        let o = Own { start: vec!["M7".into()], end: vec!["M9".into()], ..Own::default() };
        assert_eq!(insert("G1 X1", &o), "M7\nG1 X1\nM9");
        assert_eq!(insert("G1 X1", &Own::default()), "G1 X1");
    }

    #[test]
    fn saved_lines() {
        let raw = r#"{"mill":{"start":" M7 \n\nG4 P1","between":"","end":""},"laser":{"start":"S100"},"plasma":{"between":"M9"}}"#;
        assert_eq!(stored(raw, "mill").unwrap().unwrap().start, vec!["M7", "G4 P1"]);
        assert_eq!(stored(raw, "laser"), Err(()));
        assert_eq!(stored(raw, "lathe"), Ok(None));
        assert_eq!(stored(raw, "plasma"), Ok(None));
        assert_eq!(stored("broken", "mill"), Ok(None));
    }
}
