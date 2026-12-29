//! ZOLL IN MELDUNGEN – wie unitTemplate in src/units.ts der App (t() in src/i18n/i18n.ts ruft es bei Zoll auf).
//!
//! "{w} × {h} mm" wird mit Zahlen zu "23.62 × 15.75 in". Umgestellt wird nur, wo Platzhalter direkt vor der Einheit
//! stehen und alle Werte schlichte Zahlen sind – sonst bleibt die ganze Stelle in mm. Feste Zahlen im Text bleiben mm.
//! Die App nimmt dafür einen regulären Ausdruck (RE_GROUP); hier ist er von Hand nachgebaut, mit derselben Reihenfolge
//! beim Zurückgehen (gierig, die erste passende Stelle von links gewinnt).
use crate::units;
use serde_json::Value;

/// JavaScript `\s`
fn ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}
/// JavaScript `\w` (ohne u-Schalter: nur ASCII)
fn word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn spaces(c: &[char], i: usize) -> usize {
    c[i..].iter().take_while(|&&ch| ws(ch)).count()
}

/// `\{\w+\}` ab i → Ende
fn brace(c: &[char], i: usize) -> Option<usize> {
    if c.get(i) != Some(&'{') {
        return None;
    }
    let n = c[i + 1..].iter().take_while(|&&ch| word(ch)).count();
    (n > 0 && c.get(i + 1 + n) == Some(&'}')).then_some(i + n + 2)
}

/// PART = `(?:[A-Za-zØ⌀]{1,2}\s*)?\{\w+\}` – mögliche Enden in der Reihenfolge des Ausdrucks
fn part(c: &[char], i: usize) -> Vec<usize> {
    let mut out = vec![];
    let lead = |ch: &char| ch.is_ascii_alphabetic() || *ch == 'Ø' || *ch == '⌀';
    let l = c[i..].iter().take(2).take_while(|ch| lead(ch)).count();
    for n in (1..=l).rev() {
        let s = spaces(c, i + n);
        for k in (0..=s).rev() {
            if let Some(e) = brace(c, i + n + k) {
                out.push(e);
            }
        }
    }
    if let Some(e) = brace(c, i) {
        out.push(e);
    }
    out
}

/// SEP = `\s*×\s*|\s+x\s+|\s*…\s*|[–-]` – mögliche Enden
fn sep(c: &[char], i: usize) -> Vec<usize> {
    let mut out = vec![];
    let s = spaces(c, i);
    for (mark, need) in [('×', false), ('x', true), ('…', false)] {
        for k in (0..=s).rev() {
            if need && k == 0 {
                continue;
            }
            if c.get(i + k) == Some(&mark) {
                let t = spaces(c, i + k + 1);
                for m in (0..=t).rev() {
                    if need && m == 0 {
                        continue;
                    }
                    out.push(i + k + 1 + m);
                }
            }
        }
    }
    if matches!(c.get(i), Some('–') | Some('-')) {
        out.push(i + 1);
    }
    out
}

/// PART(?:SEP PART)* – mögliche Enden, gierig
fn chain(c: &[char], i: usize, out: &mut Vec<usize>) {
    for e in part(c, i) {
        for s in sep(c, e) {
            chain_more(c, s, out);
        }
        out.push(e);
    }
}
fn chain_more(c: &[char], i: usize, out: &mut Vec<usize>) {
    chain(c, i, out)
}

struct Hit {
    start: usize,
    group_end: usize,
    gap_end: usize,
    suffix_end: usize,
    end: usize,
}

/// der ganze Ausdruck ab `start`
fn match_at(c: &[char], start: usize) -> Option<Hit> {
    let mut ends = vec![];
    chain(c, start, &mut ends);
    for g in ends {
        let s = spaces(c, g);
        for k in (0..=s).rev() {
            let m = g + k;
            if c.get(m) != Some(&'m') || c.get(m + 1) != Some(&'m') {
                continue;
            }
            let after = m + 2;
            // (\/Buchstaben)? gierig, dann ohne; auch „mm/ząb“ und „mm/diş“, aber keine chinesischen Zeichen
            let mut tails = vec![];
            if c.get(after) == Some(&'/') {
                let n = c[after + 1..].iter().take_while(|&&ch| ch.is_ascii_alphabetic() || ('À'..='ɏ').contains(&ch)).count();
                for l in (1..=n).rev() {
                    tails.push(after + 1 + l);
                }
            }
            tails.push(after);
            for e in tails {
                let bad = c.get(e).is_some_and(|&ch| word(ch) || ch == '²' || ch == '³' || ch == '/');
                if !bad {
                    return Some(Hit { start, group_end: g, gap_end: m, suffix_end: e, end: e });
                }
            }
        }
    }
    None
}

/// Meldungs-Vorlage für Zoll umstellen (`inch` = false: unverändert)
pub fn unit_template(tpl: &str, params: &[(&str, String)], inch: bool) -> String {
    if !inch || params.is_empty() || !tpl.contains("mm") {
        return tpl.to_string();
    }
    let c: Vec<char> = tpl.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut last = 0;
    while i < c.len() {
        let Some(h) = match_at(&c, i) else {
            i += 1;
            continue;
        };
        out.extend(&c[last..h.start]);
        out.push_str(&replace(&c, &h, params));
        last = h.end;
        i = h.end;
    }
    out.extend(&c[last..]);
    out
}

fn replace(c: &[char], h: &Hit, params: &[(&str, String)]) -> String {
    let all: String = c[h.start..h.end].iter().collect();
    // links geht die Kette mit etwas weiter, das wir nicht verstehen: nichts umstellen
    let before = &c[..h.start];
    let trimmed = before.iter().rposition(|&ch| !ws(ch)).map(|p| &before[..=p]).unwrap_or(&[]);
    if trimmed.last() == Some(&'×') {
        return all;
    }
    if before.len() >= 2 && matches!(before[before.len() - 1], '–' | '-') {
        let p = before[before.len() - 2];
        if p == '}' || p.is_ascii_digit() {
            return all;
        }
    }
    let group = &c[h.start..h.group_end];
    let mut res = String::new();
    let mut j = 0;
    while j < group.len() {
        if let Some(e) = brace(group, j) {
            let name: String = group[j + 1..e - 1].iter().collect();
            let Some((_, v)) = params.iter().find(|(k, _)| *k == name) else { return all };
            let Some(conv) = units::convert_number_text(&Value::String(v.clone())) else { return all };
            res.push_str(&conv);
            j = e;
        } else {
            res.push(group[j]);
            j += 1;
        }
    }
    res.extend(&c[h.group_end..h.gap_end]);
    res.push_str("in");
    res.extend(&c[h.gap_end + 2..h.suffix_end]);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unittpl_twins_from_the_app() {
        let txt = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/unittpl-twins.json")).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&txt).unwrap();
        assert!(cases.len() > 2000);
        let mut bad = vec![];
        for c in &cases {
            let tpl = c["tpl"].as_str().unwrap();
            let params: Vec<(String, String)> =
                c["params"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string())).collect();
            let p: Vec<(&str, String)> = params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            let got = unit_template(tpl, &p, true);
            if got != c["inch"].as_str().unwrap() {
                bad.push(format!("{tpl:?}\n  app:    {:?}\n  native: {got:?}", c["inch"].as_str().unwrap()));
            }
            assert_eq!(unit_template(tpl, &p, false), tpl);
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad[..bad.len().min(8)].join("\n"));
    }

    #[test]
    fn simple_cases() {
        let p = [("w", "600".to_string()), ("h", "400".to_string())];
        assert_eq!(unit_template("{w} × {h} mm", &p, true), "23.62 × 15.75 in");
        assert_eq!(unit_template("z. B. 0,2 mm", &p, true), "z. B. 0,2 mm");
    }
}
