//! WERKZEUGWECHSEL-KOMMENTAR ERKENNEN – wie parseToolNoteTs in src/toolNote.ts bisher (vorher parseToolNote in
//! toolChange.ts), Zeichen für Zeichen (tests/toolNoteRust.test.ts vergleicht beide).
//!
//! WICHTIG: Das Ergebnis entscheidet an der Maschine, ob ein M0 mit diesem Kommentar einen Werkzeugwechsel startet
//! (sonst ist es eine gewöhnliche Pause). Deshalb genau die Regeln des Fensters: der Kommentar muss GANZ zu einem
//! der Muster „WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm …“ (eingebaute Sprachen, in ASCII) passen,
//! Groß-/Kleinschreibung egal (nur ASCII, wie /…/i in JavaScript), {i} = Ziffern, {d} = Ziffern und Punkte,
//! {name} = mindestens ein Zeichen (so kurz wie möglich).

use serde_json::{json, Value};

enum Tok {
    Lit(char),
    /// `(\d+)`
    Digits(usize),
    /// `([\d.]+)`
    DigDot(usize),
    /// `(.+?)`
    Name(usize),
}

fn is_lt(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// Muster zerlegen; keys = Reihenfolge der Platzhalter (wie im Fenster)
fn parse(tpl: &str) -> (Vec<Tok>, Vec<&'static str>) {
    let mut toks = vec![];
    let mut keys = vec![];
    let mut rest = tpl;
    while !rest.is_empty() {
        let hit = [("{i}", "i"), ("{name}", "name"), ("{d}", "d")]
            .into_iter()
            .find(|(p, _)| rest.starts_with(p));
        if let Some((p, k)) = hit {
            let g = keys.len();
            keys.push(k);
            toks.push(match k {
                "i" => Tok::Digits(g),
                "d" => Tok::DigDot(g),
                _ => Tok::Name(g),
            });
            rest = &rest[p.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            toks.push(Tok::Lit(c));
            rest = &rest[c.len_utf8()..];
        }
    }
    (toks, keys)
}

/// Zeichen gleich bei /i ohne u-Schalter: die Muster sind ASCII, ein Zeichen über ASCII passt nie auf ASCII
fn same(a: char, b: char) -> bool {
    a == b || (a.is_ascii() && b.is_ascii() && a.eq_ignore_ascii_case(&b))
}

fn m(toks: &[Tok], t: &[char], pos: usize, caps: &mut Vec<Option<(usize, usize)>>) -> bool {
    let Some(tok) = toks.first() else {
        return pos == t.len();
    };
    let rest = &toks[1..];
    let try_end = |g: usize, end: usize, caps: &mut Vec<Option<(usize, usize)>>| {
        if m(rest, t, end, caps) {
            caps[g] = Some((pos, end));
            return true;
        }
        false
    };
    match tok {
        Tok::Lit(c) => pos < t.len() && same(*c, t[pos]) && m(rest, t, pos + 1, caps),
        Tok::Digits(g) | Tok::DigDot(g) => {
            let dot = matches!(tok, Tok::DigDot(_));
            let mut e = pos;
            while e < t.len() && (t[e].is_ascii_digit() || (dot && t[e] == '.')) {
                e += 1;
            }
            (pos + 1..=e).rev().any(|end| try_end(*g, end, caps))
        }
        Tok::Name(g) => {
            let mut end = pos + 1;
            while end <= t.len() && !is_lt(t[end - 1]) {
                if try_end(*g, end, caps) {
                    return true;
                }
                end += 1;
            }
            false
        }
    }
}

/// parseFloat für Ziffern und Punkte
fn parse_float(s: &str) -> f64 {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int = i;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if int == 0 && i <= 1 {
        return f64::NAN;
    }
    s[..i].parse().unwrap_or(f64::NAN)
}

/// Kommentar → (Name, Durchmesser); None = kein Werkzeugwechsel. tpls: Muster in ASCII
pub fn parse_note(note: &str, tpls: &[&str]) -> Option<(String, Option<f64>)> {
    let t: Vec<char> = note.chars().collect();
    for tpl in tpls {
        let (toks, keys) = parse(tpl);
        let mut caps = vec![None; keys.len()];
        if !m(&toks, &t, 0, &mut caps) {
            continue;
        }
        // fehlt ein Platzhalter im Muster, nimmt das Fenster den ganzen Treffer (m[0])
        let g = |k: &str| -> String {
            match keys.iter().position(|x| *x == k) {
                Some(j) => caps[j].map(|(a, b)| t[a..b].iter().collect()).unwrap_or_default(),
                None => note.to_string(),
            }
        };
        let d = parse_float(&g("d"));
        return Some((g("name"), d.is_finite().then_some(d)));
    }
    None
}

/// Befehl "tool_note": {note, tpls} → {r: null | {name, d}}
pub fn run(a: &Value) -> Result<Value, String> {
    let note = a.get("note").and_then(|v| v.as_str()).ok_or("tool_note: note")?;
    let tpls: Vec<&str> = a
        .get("tpls")
        .and_then(|v| v.as_array())
        .ok_or("tool_note: tpls")?
        .iter()
        .map(|v| v.as_str().ok_or("tool_note: tpls"))
        .collect::<Result<_, _>>()?;
    Ok(json!({ "r": parse_note(note, &tpls).map(|(name, d)| json!({ "name": name, "d": d })) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: &str = "WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm einsetzen, Z neu nullen";
    const EN: &str = "TOOL CHANGE {i}: insert {name}, diameter {d} mm, re-zero Z";

    #[test]
    fn whole_note_must_match_any_language() {
        let r = parse_note("tool change 2: insert V-Bit 60, 4mm, diameter 6.35 mm, re-zero z", &[DE, EN]).unwrap();
        assert_eq!(r, ("V-Bit 60, 4mm".to_string(), Some(6.35)));
        let r = parse_note(
            "WERKZEUGWECHSEL 3: Fraeser, Durchmesser 1.2.3 mm einsetzen, Z neu nullen",
            &[DE, EN],
        )
        .unwrap();
        assert_eq!(r, ("Fraeser".to_string(), Some(1.2)));
        assert!(parse_note("TOOL CHANGE 2: insert x, diameter 6 mm, re-zero Z!", &[EN]).is_none());
        assert!(parse_note("TOOL CHANGE : insert x, diameter 6 mm, re-zero Z", &[EN]).is_none());
        assert!(parse_note("TOOL CHANGE 1: insert , diameter 6 mm, re-zero Z", &[EN]).is_none());
        assert!(parse_note("Pause", &[DE, EN]).is_none());
        let r = parse_note("TOOL CHANGE 1: insert a, diameter . mm, re-zero Z", &[EN]).unwrap();
        assert_eq!(r, ("a".to_string(), None));
    }
}
