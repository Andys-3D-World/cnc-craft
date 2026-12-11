//! TEXT MIT FESTER BREITE – Zeilen an den Leerzeichen umbrechen (reine Rechnung, für das Text-Werkzeug und die
//! Einzellinien-Schrift). Wie breit ein Stück Text ist, sagt der Aufrufer: im Fenster misst das die Zeichenfläche.

/// Eine Zeile in Stücke, die höchstens `max` breit sind. Ein Wort, das allein schon breiter ist, bleibt ganz.
/// max ≤ 0 (oder keine Zahl) = kein Umbruch.
pub fn wrap(line: &str, max: f64, width: &mut dyn FnMut(&str) -> f64) -> Vec<String> {
    if max.is_nan() || max <= 0.0 || line.trim().is_empty() {
        return vec![line.to_string()];
    }
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for word in line.split(' ').filter(|w| !w.is_empty()) {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        // ein winziger Rest, damit eine genau passende Zeile nicht wegen der letzten Nachkommastelle umbricht
        if !cur.is_empty() && width(&next) > max + 1e-6 {
            out.push(std::mem::replace(&mut cur, word.to_string()));
        } else {
            cur = next;
        }
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// jedes Zeichen 1 breit
    fn w(s: &str) -> f64 {
        s.chars().count() as f64
    }

    #[test]
    fn breaks_at_spaces() {
        assert_eq!(wrap("aa bbb cc d", 6.0, &mut w), vec!["aa bbb", "cc d"]);
        assert_eq!(wrap("aa bbb cc d", 5.0, &mut w), vec!["aa", "bbb", "cc d"]);
        assert_eq!(wrap("  aa   bb  ", 3.0, &mut w), vec!["aa", "bb"]);
    }

    #[test]
    fn a_long_word_stays_whole() {
        assert_eq!(wrap("a Donaudampfschiff b", 5.0, &mut w), vec!["a", "Donaudampfschiff", "b"]);
    }

    #[test]
    fn off_changes_nothing() {
        for m in [0.0, -3.0, f64::NAN] {
            assert_eq!(wrap("  aa   bb ", m, &mut w), vec!["  aa   bb "]);
        }
        assert_eq!(wrap("", 5.0, &mut w), vec![""]);
        assert_eq!(wrap("   ", 5.0, &mut w), vec!["   "]);
    }
}
