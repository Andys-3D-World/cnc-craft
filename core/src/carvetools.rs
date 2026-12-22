//! SIMULATION: WELCHER FRÄSER IN WELCHEM ABSCHNITT – wie carveHitsTs in src/sim/carveToolsCalc.ts bisher (vorher
//! carveTools in simulation.ts), Zeichen für Zeichen (tests/carveToolsRust.test.ts vergleicht beide).
//!
//! Das Programm wird an Werkzeugwechseln und Halten (M0, M1, M6) in Abschnitte geteilt. In jedem Abschnitt zählt der
//! erste Kommentar, der einen Fräser nennt: ein Name aus der Werkzeug-Bibliothek (der längste zuerst), sonst
//! „D=6.35“ (andere CAM-Programme) oder der eigene Kommentar „Werkzeug: …, Durchmesser 6.0 mm“ in einer der
//! eingebauten Sprachen. Der Kommentar eines Werkzeugwechsels nennt schon den nächsten Fräser.
//! Die Muster sind die regulären Ausdrücke des Fensters, von Hand nachgebaut (gleiche Reihenfolge beim Suchen).

use crate::wifiplan::js_ws;
use serde_json::{json, Value};

/// Wortzeichen für `\b` (ohne u-Schalter nur ASCII)
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Zeilenende für `.` in JavaScript
fn is_lt(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `l.replace(/\([^)]*\)/g, "")`
fn strip_comments(l: &[char]) -> Vec<char> {
    let mut out = vec![];
    let mut i = 0;
    while i < l.len() {
        if l[i] == '(' {
            if let Some(k) = l[i + 1..].iter().position(|&c| c == ')') {
                i += k + 2;
                continue;
            }
        }
        out.push(l[i]);
        i += 1;
    }
    out
}

/// `/^\s*M0?[016]\b/i` auf die Zeile ohne Klammer-Kommentare: Werkzeugwechsel oder Halt
fn is_stop(l: &str) -> bool {
    // schnell: ohne M kein Wechsel, ohne Klammer nichts zu entfernen
    if !l.contains(['M', 'm']) {
        return false;
    }
    let cs: Vec<char> = if l.contains('(') {
        strip_comments(&l.chars().collect::<Vec<_>>())
    } else {
        l.chars().collect()
    };
    let mut i = 0;
    while i < cs.len() && js_ws(cs[i]) {
        i += 1;
    }
    if !(i < cs.len() && (cs[i] == 'M' || cs[i] == 'm')) {
        return false;
    }
    i += 1;
    let ok = |j: usize| j < cs.len() && matches!(cs[j], '0' | '1' | '6') && !(j + 1 < cs.len() && is_word(cs[j + 1]));
    (i < cs.len() && cs[i] == '0' && ok(i + 1)) || ok(i)
}

/// Abschnitt jeder Zeile (wie toolSections in simCarve.ts); ein Eintrag mehr am Ende
pub fn sections(lines: &[&str]) -> Vec<usize> {
    let mut out = Vec::with_capacity(lines.len() + 1);
    let mut k = 0;
    for l in lines {
        out.push(k);
        if is_stop(l) {
            k += 1;
        }
    }
    out.push(k);
    out
}

/// `/\(([^)]*)\)|;(.*)$/` – der erste Kommentar der Zeile
fn comment(l: &[char]) -> Option<String> {
    for p in 0..l.len() {
        if l[p] == '(' {
            if let Some(k) = l[p + 1..].iter().position(|&c| c == ')') {
                return Some(l[p + 1..p + 1 + k].iter().collect());
            }
        }
        if l[p] == ';' && !l[p + 1..].iter().any(|&c| is_lt(c)) {
            return Some(l[p + 1..].iter().collect());
        }
    }
    None
}

/// `/\bd\s*=\s*(\d+(?:\.\d+)?)/` – die Zahl
fn d_equals(t: &[char]) -> Option<String> {
    for p in 0..t.len() {
        if t[p] != 'd' || (p > 0 && is_word(t[p - 1])) {
            continue;
        }
        let mut i = p + 1;
        while i < t.len() && js_ws(t[i]) {
            i += 1;
        }
        if i >= t.len() || t[i] != '=' {
            continue;
        }
        i += 1;
        while i < t.len() && js_ws(t[i]) {
            i += 1;
        }
        let s = i;
        while i < t.len() && t[i].is_ascii_digit() {
            i += 1;
        }
        if i == s {
            continue;
        }
        if i + 1 < t.len() && t[i] == '.' && t[i + 1].is_ascii_digit() {
            i += 1;
            while i < t.len() && t[i].is_ascii_digit() {
                i += 1;
            }
        }
        return Some(t[s..i].iter().collect());
    }
    None
}

/// Teile eines Musters aus einem Kommentar-Text: Zeichen, `{d}` = Zahl `(\d+(?:\.\d+)?)`, andere `{name}` = `.*?`
enum Tok {
    Lit(char),
    Lazy,
    Num { first: bool },
}

fn parse_tpl(s: &str) -> Vec<Tok> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut nums = 0;
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '{' {
            let mut j = i + 1;
            while j < cs.len() && is_word(cs[j]) {
                j += 1;
            }
            if j > i + 1 && j < cs.len() && cs[j] == '}' {
                if j == i + 2 && cs[i + 1] == 'd' {
                    out.push(Tok::Num { first: nums == 0 });
                    nums += 1;
                } else {
                    out.push(Tok::Lazy);
                }
                i = j + 1;
                continue;
            }
        }
        out.push(Tok::Lit(cs[i]));
        i += 1;
    }
    out
}

/// Rest des Musters ab `pos` – mit dem Zurückgehen von JavaScript (`.*?` erst kurz, Zahlen erst lang)
fn m(toks: &[Tok], t: &[char], pos: usize, cap: &mut Option<(usize, usize)>) -> bool {
    let Some(tok) = toks.first() else {
        return true;
    };
    let rest = &toks[1..];
    match tok {
        Tok::Lit(c) => pos < t.len() && t[pos] == *c && m(rest, t, pos + 1, cap),
        Tok::Lazy => {
            let mut q = pos;
            loop {
                if m(rest, t, q, cap) {
                    return true;
                }
                if q >= t.len() || is_lt(t[q]) {
                    return false;
                }
                q += 1;
            }
        }
        Tok::Num { first } => {
            let mut e = pos;
            while e < t.len() && t[e].is_ascii_digit() {
                e += 1;
            }
            let ok = |end: usize, cap: &mut Option<(usize, usize)>| {
                if m(rest, t, end, cap) {
                    if *first {
                        *cap = Some((pos, end));
                    }
                    return true;
                }
                false
            };
            for a in (pos + 1..=e).rev() {
                if a < t.len() && t[a] == '.' {
                    let mut f = a + 1;
                    while f < t.len() && t[f].is_ascii_digit() {
                        f += 1;
                    }
                    for b in (a + 2..=f).rev() {
                        if ok(b, cap) {
                            return true;
                        }
                    }
                }
                if ok(a, cap) {
                    return true;
                }
            }
            false
        }
    }
}

/// die festen Textstücke eines Musters (zwischen Platzhaltern)
fn literals(toks: &[Tok]) -> Vec<String> {
    let mut out = vec![String::new()];
    for t in toks {
        match t {
            Tok::Lit(c) => out.last_mut().unwrap().push(*c),
            _ => out.push(String::new()),
        }
    }
    out.retain(|x| !x.is_empty());
    out
}

/// `txt.match(re)`: None = kein Treffer, Some(None) = Treffer ohne Zahl
fn search(toks: &[Tok], t: &[char]) -> Option<Option<String>> {
    for start in 0..=t.len() {
        let mut cap = None;
        if m(toks, t, start, &mut cap) {
            return Some(cap.map(|(a, b)| t[a..b].iter().collect()));
        }
    }
    None
}

pub enum Hit {
    /// Nummer in der Namensliste
    Lib(usize),
    /// Fräser nur aus dem Durchmesser: ball, vbit, drill oder endmill
    Geom { d: f64, kind: &'static str },
}

/// Treffer je Abschnitt. names: Bibliotheks-Namen (ASCII, klein, ohne Rand, längste zuerst),
/// tpls: Kommentar-Muster (ASCII, klein), in der Reihenfolge, in der sie probiert werden
pub fn hits(lines: &[&str], names: &[String], tpls: &[String]) -> Vec<Option<Hit>> {
    let sect = sections(lines);
    let count = sect[lines.len()] + 1;
    let toks: Vec<Vec<Tok>> = tpls.iter().map(|s| parse_tpl(s)).collect();
    let lits: Vec<Vec<String>> = toks.iter().map(|t| literals(t)).collect();
    let mut out: Vec<Option<Hit>> = (0..count).map(|_| None).collect();
    for i in 0..lines.len() {
        let k = if sect[i + 1] > sect[i] { sect[i + 1] } else { sect[i] };
        if out[k].is_some() {
            continue;
        }
        // schnell: ohne ( oder ; kein Kommentar
        if !lines[i].contains(['(', ';']) {
            continue;
        }
        let l: Vec<char> = lines[i].chars().collect();
        let Some(c) = comment(&l) else {
            continue;
        };
        let txt = c.to_lowercase();
        if let Some(j) = names.iter().position(|n| txt.contains(n.as_str())) {
            out[k] = Some(Hit::Lib(j));
            continue;
        }
        let tc: Vec<char> = txt.chars().collect();
        let d = match d_equals(&tc) {
            Some(s) => Some(Some(s)),
            // ein Muster passt nur, wenn alle seine festen Textstücke vorkommen (spart das Suchen)
            None => toks
                .iter()
                .zip(&lits)
                .filter(|(_, l)| l.iter().all(|x| txt.contains(x.as_str())))
                .find_map(|(tk, _)| search(tk, &tc)),
        };
        if let Some(Some(s)) = d {
            let v: f64 = s.parse().unwrap_or(f64::NAN);
            if v > 0.0 {
                let has = |w: &[&str]| w.iter().any(|x| txt.contains(x));
                let kind = if has(&["ball"]) {
                    "ball"
                } else if has(&["chamfer", "vbit", "v-bit", "engrav", "spot"]) {
                    "vbit"
                } else if has(&["drill"]) {
                    "drill"
                } else {
                    "endmill"
                };
                out[k] = Some(Hit::Geom { d: v, kind });
            }
        }
    }
    out
}

/// Befehl "carve_tools": Kopf {n, names, tpls}, Inhalt = die n Zeilen mit \n verbunden. Antwort: je Abschnitt
/// null | {lib} | {d, type}
pub fn run(head: &Value, text: &str) -> Result<Value, String> {
    let list = |k: &str| -> Result<Vec<String>, String> {
        head.get(k)
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("carve_tools: {k}"))?
            .iter()
            .map(|s| s.as_str().map(String::from).ok_or_else(|| format!("carve_tools: {k}")))
            .collect()
    };
    let n = head.get("n").and_then(|v| v.as_u64()).ok_or("carve_tools: n")? as usize;
    let lines: Vec<&str> = if n == 0 { vec![] } else { text.split('\n').collect() };
    if lines.len() != n {
        return Err("carve_tools: line count".into());
    }
    let out = hits(&lines, &list("names")?, &list("tpls")?);
    Ok(Value::Array(
        out.into_iter()
            .map(|h| match h {
                None => Value::Null,
                Some(Hit::Lib(j)) => json!({ "lib": j }),
                Some(Hit::Geom { d, kind }) => json!({ "d": d, "type": kind }),
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tpls() -> Vec<String> {
        vec![
            "tool: {name}, diameter {d} mm".into(),
            "tool change {i}: insert {name}, diameter {d} mm, re-zero z".into(),
        ]
    }

    #[test]
    fn sections_split_at_tool_changes_and_stops() {
        assert_eq!(
            sections(&["G0 X1", " m6 T2", "(M6) G1", "M01", "M016", "M00 (x)", "M0x"]),
            vec![0, 0, 1, 1, 2, 2, 3, 3]
        );
    }

    #[test]
    fn library_names_then_d_equals_then_own_comments() {
        let names = vec!["flat 6mm".to_string(), "6mm".into()];
        let lines = [
            "(Flat 6mm endmill)",
            "G1 X1 ; D=99",
            "M6 T2 (T2 D = 3.175 ball)",
            "G0 Z5",
            "M6 (tool change 3: insert V, diameter 0 mm, re-zero Z)",
            "; tool: V-Bit 60, diameter 6.0 mm",
            "M6",
            "(nothing)",
        ];
        let h = hits(&lines, &names, &tpls());
        assert_eq!(h.len(), 4);
        assert!(matches!(h[0], Some(Hit::Lib(0))));
        assert!(matches!(h[1], Some(Hit::Geom { d, kind: "ball" }) if d == 3.175));
        assert!(matches!(h[2], Some(Hit::Geom { d, kind: "vbit" }) if d == 6.0));
        assert!(h[3].is_none());
    }

    #[test]
    fn numbers_backtrack_like_javascript() {
        let t: Vec<char> = "diameter 12.5.3 mm".chars().collect();
        assert_eq!(search(&parse_tpl("diameter {d}"), &t), Some(Some("12.5".into())));
        assert_eq!(search(&parse_tpl("{x}{d}.3 mm"), &t), Some(Some("12.5".into())));
        assert_eq!(search(&parse_tpl("tool {d}"), &t), None);
        assert_eq!(search(&parse_tpl("diam{y}"), &t), Some(None));
    }
}
