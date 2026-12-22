//! SPINDEL-START BEIM FRÄSEN für eine Spindel am Frequenzumrichter: Ein/Aus über den Kühlmittel-Ausgang (M8/M9) und
//! Wartezeit nach dem Einschalten. Für Boards, bei denen Ein/Aus und Drehzahl aus demselben Ausgang kommen (Anschlussplan
//! „VEVOR-Spindel“: das Koppelrelais hängt dann am Kühlmittel-Ausgang). Ein Umrichter braucht oft viele Sekunden bis zur
//! vollen Drehzahl – sonst fährt der Fräser in das Material, bevor er dreht.
//!
//! Einstellung `cnc_craft_mill_spindle` = {"m8": bool, "wait": Sekunden} (Fenster: Spindel-Feld, src-ui/spindlew.rs).
//! Fehlt sie oder steht sie auf dem Standard (kein M8, 2 s), bleibt der G-Code genau wie vorher.
//! Eingesetzt wird in fertigen Fräs-G-Code (gcodefinish.rs, vor den eigenen Zeilen):
//! - nach jedem Einschalten (M3/M4 bei stehender Spindel) M8, falls der Ausgang nicht schon an ist
//! - vor jedem M5 ein M9, solange der Ausgang an ist – sonst bliebe der Umrichter auf „Lauf“
//! - nach jedem M3/M4 (Einschalten und neue Drehzahl) wartet G4 mindestens `wait` Sekunden; eine kürzere Wartezeit
//!   direkt dahinter wird verlängert, fehlt sie, kommt eine dazu
//!
//! Zweimal angewendet ändert nichts mehr (M8 nur, wenn der Ausgang aus ist; M9 nur, wenn er an ist).

use crate::jsmath::js_num;
use serde::{Deserialize, Serialize};

/// Schlüssel im Speicher des Fensters
pub const KEY: &str = "cnc_craft_mill_spindle";
/// so lange wartet der erzeugte G-Code bisher nach einem Drehzahl-Wechsel (G4 P2)
pub const WAIT_DEFAULT: f64 = 2.0;
/// mehr Wartezeit lässt das Feld nicht zu
pub const WAIT_MAX: f64 = 60.0;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    /// Ein/Aus des Umrichters hängt am Kühlmittel-Ausgang (M8 an, M9 aus)
    #[serde(default)]
    pub m8: bool,
    /// Sekunden nach dem Einschalten und nach jeder neuen Drehzahl
    #[serde(default = "wait_default")]
    pub wait: f64,
}
fn wait_default() -> f64 {
    WAIT_DEFAULT
}
impl Default for Setting {
    fn default() -> Self {
        Setting { m8: false, wait: WAIT_DEFAULT }
    }
}
impl Setting {
    /// nichts anders als bisher → kein Schritt
    pub fn is_default(&self) -> bool {
        !self.m8 && self.wait == WAIT_DEFAULT
    }
}

/// Wartezeit für das Feld: 0 … 60 s, auf 0,5 s gerundet; keine Zahl = Standard
pub fn clean_wait(v: f64) -> f64 {
    if !v.is_finite() {
        return WAIT_DEFAULT;
    }
    (v.clamp(0.0, WAIT_MAX) * 2.0).round() / 2.0
}

/// gespeicherter Text → Einstellung (fehlt oder kaputt: Standard)
pub fn stored(raw: Option<&str>) -> Setting {
    let mut s: Setting = raw.and_then(|r| serde_json::from_str(r).ok()).unwrap_or_default();
    s.wait = clean_wait(s.wait);
    s
}

/// Schritt für gcodefinish.rs: die gespeicherte Einstellung (roh) und die Kommentare in der Sprache des G-Codes
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// Text unter `cnc_craft_mill_spindle`, so wie gespeichert
    #[serde(default)]
    pub raw: Option<String>,
    #[serde(default)]
    pub on: String,
    #[serde(default)]
    pub off: String,
    #[serde(default)]
    pub spin_up: String,
}
impl Step {
    pub fn run(&self, gcode: &str) -> String {
        apply(gcode, &stored(self.raw.as_deref()), &self.on, &self.off, &self.spin_up)
    }
}

/// Kommentar für den G-Code: nur druckbares ASCII, keine Klammern oder Semikolons (wie ascii() im Fenster), in Klammern
pub fn note(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            'ł' => out.push('l'),
            'Ł' => out.push('L'),
            'à' | 'á' | 'â' | 'ã' | 'ą' => out.push('a'),
            'è' | 'é' | 'ê' | 'ë' | 'ę' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' => out.push('o'),
            'ù' | 'ú' | 'û' => out.push('u'),
            'ç' | 'ć' => out.push('c'),
            'ñ' | 'ń' => out.push('n'),
            'ś' => out.push('s'),
            'ź' | 'ż' => out.push('z'),
            'É' => out.push('E'),
            'À' => out.push('A'),
            '–' | '—' | '·' => out.push('-'),
            '(' | ')' | ';' => {}
            c if (' '..='~').contains(&c) => out.push(c),
            _ => out.push('?'),
        }
    }
    let t = out.trim();
    if t.is_empty() {
        String::new()
    } else {
        format!("({t})")
    }
}

/// Die Wörter einer Zeile ohne Kommentare: (Buchstabe, Zahl), z. B. M03 → ('M', 3.0)
fn words(line: &str) -> Vec<(char, f64)> {
    let mut code = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            ';' if depth == 0 => break,
            _ if depth == 0 => code.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    let ch: Vec<char> = code.chars().filter(|c| !c.is_whitespace()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i].is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < ch.len() && (ch[j].is_ascii_digit() || ch[j] == '.' || ch[j] == '-' || ch[j] == '+') {
                j += 1;
            }
            if let Ok(v) = ch[i + 1..j].iter().collect::<String>().parse::<f64>() {
                out.push((ch[i], v));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}
fn has(w: &[(char, f64)], l: char, v: f64) -> bool {
    w.iter().any(|x| x.0 == l && x.1 == v)
}
fn with_note(code: String, note: &str) -> String {
    if note.is_empty() {
        code
    } else {
        format!("{code} {note}")
    }
}

/// In fertigen Fräs-G-Code einsetzen (siehe oben). Ohne Änderung bei der Standard-Einstellung.
/// on/off/spin_up: Kommentare ohne Klammern (leer = keiner)
pub fn apply(gcode: &str, s: &Setting, on: &str, off: &str, spin_up: &str) -> String {
    let (on, off, spin_up) = (note(on), note(off), note(spin_up));
    if s.is_default() {
        return gcode.to_string();
    }
    let lines: Vec<&str> = gcode.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 16);
    let mut flood = false;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let w = words(l);
        let m = |v: f64| has(&w, 'M', v);
        if m(5.0) && s.m8 && flood && !m(9.0) {
            out.push(with_note("M9".into(), &off));
            flood = false;
        }
        out.push(l.to_string());
        if m(8.0) {
            flood = true;
        }
        if m(9.0) {
            flood = false;
        }
        if m(2.0) || m(30.0) {
            // Programmende: GRBL schaltet Spindel und Kühlmittel selbst ab
            flood = false;
        }
        if m(3.0) || m(4.0) {
            // nächste Zeile mit Befehlen (Leerzeilen und reine Kommentare zählen nicht)
            let next_code = |from: usize| (from..lines.len()).find(|&k| !words(lines[k]).is_empty()).unwrap_or(lines.len());
            let mut anchor = i;
            if s.m8 && !flood {
                let k = next_code(i + 1);
                let w2 = lines.get(k).map(|x| words(x)).unwrap_or_default();
                if has(&w2, 'M', 8.0) && !has(&w2, 'M', 9.0) && !has(&w2, 'M', 5.0) {
                    // das Programm schaltet M8 selbst gleich danach ein
                    out.extend(lines[i + 1..=k].iter().map(|x| x.to_string()));
                    anchor = k;
                } else {
                    out.push(with_note("M8".into(), &on));
                }
                flood = true;
            }
            // Wartezeit direkt dahinter: kürzere verlängern, fehlende dazusetzen
            let d = next_code(anchor + 1);
            let next = lines.get(d).map(|x| words(x)).unwrap_or_default();
            let dwell = if has(&next, 'G', 4.0) { next.iter().find(|x| x.0 == 'P').map(|x| x.1) } else { None };
            match dwell {
                Some(p) if p < s.wait => {
                    out.extend(lines[anchor + 1..d].iter().map(|x| x.to_string()));
                    out.push(with_note(format!("G4 P{}", js_num(s.wait)), &spin_up));
                    i = d + 1;
                    continue;
                }
                None if s.wait > 0.0 => out.push(with_note(format!("G4 P{}", js_num(s.wait)), &spin_up)),
                _ => {}
            }
            i = anchor + 1;
            continue;
        }
        i += 1;
    }
    out.join("\n")
}

/// Vorspann zum Fortsetzen eines Jobs (jobresume.rs: Spindel, G4, dann Kühlung): mit M8 schaltet erst die Kühlung den
/// Umrichter ein – also M8 direkt hinter das M3/M4 holen (fehlt es, dazusetzen) und die Wartezeit auf die Einstellung
/// verlängern. Standard-Einstellung: unverändert.
pub fn fix_resume_pre(pre: &[String], s: &Setting) -> Vec<String> {
    let mut out: Vec<String> = pre.to_vec();
    if s.is_default() {
        return out;
    }
    let Some(i) = out.iter().position(|l| {
        let w = words(l);
        has(&w, 'M', 3.0) || has(&w, 'M', 4.0)
    }) else {
        return out;
    };
    let mut at = i + 1;
    if s.m8 {
        let has_m8 = |l: &String| has(&words(l), 'M', 8.0);
        if !has_m8(&out[i]) {
            match out.iter().skip(i + 1).position(has_m8) {
                Some(k) => {
                    let line = out.remove(i + 1 + k);
                    out.insert(i + 1, line);
                }
                None => out.insert(i + 1, "M8".into()),
            }
            at = i + 2;
        }
    }
    let wait = |l: &String| {
        let w = words(l);
        if has(&w, 'G', 4.0) {
            w.iter().find(|x| x.0 == 'P').map(|x| x.1)
        } else {
            None
        }
    };
    match out.get(at).and_then(wait) {
        Some(p) if p < s.wait => out[at] = format!("G4 P{}", js_num(s.wait)),
        Some(_) => {}
        None if s.wait > 0.0 => out.insert(at, format!("G4 P{}", js_num(s.wait))),
        None => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Step(bool, f64);
    fn step(m8: bool, wait: f64) -> Step {
        Step(m8, wait)
    }
    fn apply(g: &str, s: &Step) -> String {
        super::apply(g, &Setting { m8: s.0, wait: s.1 }, "on", "off", "spin up")
    }
    /// so sieht der Fräs-G-Code von millgcode.rs aus: erster Start ohne Wartezeit, Werkzeugwechsel, neue Drehzahl, Ende
    const MILL: &str = "G21\nG90\nM3 S12000 (spindle on)\nF800\nG0 X0 Y0\nG1 Z-1\n\nG0 Z5.00\nM5 (spindle off)\nM0 (tool change)\n\n(tool 2)\nM3 S18000 (spindle on)\nG4 P2 (spin up)\nG1 Z-1\nG0 Z5.00\nM3 S24000 (spindle on)\nG4 P2 (spin up)\nG1 X5\n\nG0 Z5.00\nM5 (spindle off)\nG0 X0 Y0 (park)\nM30 (end)\n";

    #[test]
    fn default_setting_leaves_the_program_alone() {
        assert_eq!(apply(MILL, &step(false, 2.0)), MILL);
        assert!(Setting::default().is_default());
        assert_eq!(stored(None), Setting::default());
        assert_eq!(stored(Some("kaputt")), Setting::default());
    }

    #[test]
    fn m8_switches_the_inverter_with_the_spindle() {
        let g = apply(MILL, &step(true, 16.0));
        let want = "G21\nG90\nM3 S12000 (spindle on)\nM8 (on)\nG4 P16 (spin up)\nF800\nG0 X0 Y0\nG1 Z-1\n\nG0 Z5.00\nM9 (off)\nM5 (spindle off)\nM0 (tool change)\n\n(tool 2)\nM3 S18000 (spindle on)\nM8 (on)\nG4 P16 (spin up)\nG1 Z-1\nG0 Z5.00\nM3 S24000 (spindle on)\nG4 P16 (spin up)\nG1 X5\n\nG0 Z5.00\nM9 (off)\nM5 (spindle off)\nG0 X0 Y0 (park)\nM30 (end)\n";
        assert_eq!(g, want);
        // zweimal angewendet: nichts Neues
        assert_eq!(apply(&g, &step(true, 16.0)), g);
    }

    #[test]
    fn longer_wait_without_m8() {
        let g = apply(MILL, &step(false, 8.0));
        assert!(!g.contains("M8") && !g.contains("M9"));
        assert_eq!(g.matches("G4 P8 (spin up)").count(), 3);
        assert!(!g.contains("G4 P2"));
        // eine längere Wartezeit im Programm bleibt
        assert_eq!(apply("M3 S1000\nG4 P20\nG1 X1", &step(false, 8.0)), "M3 S1000\nG4 P20\nG1 X1");
        // 0 s: keine neue Wartezeit, vorhandene bleiben
        assert_eq!(apply(MILL, &step(true, 0.0)).matches("G4 P2 (spin up)").count(), 2);
    }

    #[test]
    fn program_with_its_own_coolant_is_respected() {
        // M8 schon da: kein zweites; M9 schon vor M5: kein zweites
        let g = apply("M3 S1000\nM8\nG4 P20\nG1 X1\nM9\nM5\nM30", &step(true, 10.0));
        assert_eq!(g, "M3 S1000\nM8\nG4 P20\nG1 X1\nM9\nM5\nM30");
        // M5 und M9 in einer Zeile
        assert_eq!(apply("M3 S1000 M8\nG4 P20\nM5 M9", &step(true, 10.0)), "M3 S1000 M8\nG4 P20\nM5 M9");
        // M03 / m3 / Kommentare mit M3 darin
        let g = apply("(M3 is spindle)\nm03 s500\nG1 X1\nM05", &step(true, 4.0));
        assert_eq!(g, "(M3 is spindle)\nm03 s500\nM8 (on)\nG4 P4 (spin up)\nG1 X1\nM9 (off)\nM05");
        // M30 ist kein M3
        assert_eq!(apply("G1 X1\nM30", &step(true, 4.0)), "G1 X1\nM30");
    }

    #[test]
    fn stored_values_are_cleaned() {
        assert_eq!(stored(Some(r#"{"m8":true,"wait":16}"#)), Setting { m8: true, wait: 16.0 });
        assert_eq!(stored(Some(r#"{"m8":true}"#)), Setting { m8: true, wait: 2.0 });
        assert_eq!(stored(Some(r#"{"wait":999}"#)).wait, 60.0);
        assert_eq!(stored(Some(r#"{"wait":-3}"#)).wait, 0.0);
        assert_eq!(clean_wait(7.3), 7.5);
        assert_eq!(clean_wait(f64::NAN), 2.0);
    }

    #[test]
    fn resume_starts_the_inverter_before_the_wait() {
        let pre: Vec<String> = ["G21 G90 G17 G94", "G0 Z10", "M3 S12000", "G4 P3", "M8", "G0 X10 Y10", "G1 Z-1 F300"].iter().map(|x| x.to_string()).collect();
        let s = Setting { m8: true, wait: 16.0 };
        assert_eq!(fix_resume_pre(&pre, &s), ["G21 G90 G17 G94", "G0 Z10", "M3 S12000", "M8", "G4 P16", "G0 X10 Y10", "G1 Z-1 F300"]);
        // kein M8 im Programm: dazusetzen
        let no8: Vec<String> = ["G0 Z10", "M3 S12000", "G4 P3", "G0 X1 Y1"].iter().map(|x| x.to_string()).collect();
        assert_eq!(fix_resume_pre(&no8, &s), ["G0 Z10", "M3 S12000", "M8", "G4 P16", "G0 X1 Y1"]);
        // nur längere Wartezeit
        assert_eq!(fix_resume_pre(&no8, &Setting { m8: false, wait: 10.0 }), ["G0 Z10", "M3 S12000", "G4 P10", "G0 X1 Y1"]);
        // kürzere Wartezeit lässt die 3 s stehen; Standard und Spindel aus: unverändert
        assert_eq!(fix_resume_pre(&no8, &Setting { m8: false, wait: 1.0 }), no8);
        assert_eq!(fix_resume_pre(&pre, &Setting::default()), pre);
        let off: Vec<String> = ["G0 Z10", "M8", "G0 X1 Y1"].iter().map(|x| x.to_string()).collect();
        assert_eq!(fix_resume_pre(&off, &s), off);
    }

    #[test]
    fn comments_stay_plain_ascii() {
        assert_eq!(note("Umrichter ein (Kühlmittel-Ausgang); später"), "(Umrichter ein Kuehlmittel-Ausgang spaeter)");
        assert_eq!(note("włącz falownik"), "(wlacz falownik)");
        assert_eq!(note("  "), "");
        let g = super::apply("M3 S1\nM5", &Setting { m8: true, wait: 2.0 }, "an (x)", "", "");
        assert_eq!(g, "M3 S1\nM8 (an x)\nG4 P2\nM9\nM5");
    }

    #[test]
    fn step_reads_the_stored_setting() {
        let st = super::Step { raw: Some(r#"{"m8":true,"wait":5}"#.into()), on: "on".into(), off: "off".into(), spin_up: "spin up".into() };
        assert_eq!(st.run("M3 S1\nG1 X1\nM5"), "M3 S1\nM8 (on)\nG4 P5 (spin up)\nG1 X1\nM9 (off)\nM5");
        let none = super::Step::default();
        assert_eq!(none.run("M3 S1\nM5"), "M3 S1\nM5");
    }
}
