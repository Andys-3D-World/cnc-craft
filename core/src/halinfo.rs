//! grblHAL-EINSTELLUNGEN LESEN – Zwilling von `parseHalLine`/`flushHal` in `src/grblhalInfo.ts`: die Antworten auf `$EG`
//! (Gruppen), `$ES` (Einstellungen mit Art, Auswahl-Texten, Grenzen, Neustart) und `$ESG` (Beschreibungen, auch über
//! mehrere Zeilen). Die regulären Ausdrücke des Fensters sind hier von Hand nachgebaut (gierig/genügsam wie in JavaScript,
//! `.` ohne Zeilenenden), Kürzen in UTF-16-Einheiten.
//!
//! Nur Vergleich: Das Fenster merkt sich alle Zeilen zwischen dem Zurücksetzen und dem Abschluss (settingsPage.ts) und
//! lässt Rust dieselben lesen. Benutzt wird weiter, was das Fenster gelesen hat. Fälle: `tests/fixtures/halinfo-cases.json.gz`.

use crate::gcodelint::js_trim;
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_SETTINGS: usize = 2000;

#[derive(Clone)]
struct Pending {
    id: f64,
    name: String,
    unit: String,
    desc: String,
    lines: usize,
}
#[derive(Clone)]
struct Setting {
    id: f64,
    group: f64,
    name: String,
    unit: String,
    ty: f64,
    labels: Vec<String>,
    min: String,
    max: String,
    reboot: bool,
    desc: String,
}

#[derive(Default, Clone)]
pub struct Hal {
    settings: Vec<Setting>,
    groups: Vec<(f64, String)>,
    pending: Option<Pending>,
}

/// `s.slice(0, n)` in UTF-16-Einheiten (ein Zeichen über der Grenze fällt ganz weg)
fn slice16(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in s.chars() {
        len += c.len_utf16();
        if len > n {
            break;
        }
        out.push(c);
    }
    out
}
/// Zeilenende im Sinne von `.` in JavaScript
fn terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// `parseInt(s, 10)`: Leerraum, Vorzeichen, Ziffern; NaN ohne Ziffern
fn parse_int(s: Option<&str>) -> f64 {
    let Some(s) = s else { return f64::NAN };
    let t = js_trim(s);
    let (neg, rest) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v: f64 = digits.parse().unwrap_or(f64::NAN);
    if neg {
        -v
    } else {
        v
    }
}
/// `/^(.*)",?$/` → die Gruppe
fn quote_end(line: &str) -> Option<&str> {
    let body = line.strip_suffix("\",").or_else(|| line.strip_suffix('"'))?;
    if body.chars().any(terminator) {
        return None;
    }
    Some(body)
}
/// `/^"(\d+)","(.*?)","(.*?)","(.*)$/`
fn esg(line: &str) -> Option<(&str, &str, &str, &str)> {
    if line.chars().any(terminator) {
        return None;
    }
    let rest = line.strip_prefix('"')?;
    let n = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    let (id, rest) = rest.split_at(n);
    let rest = rest.strip_prefix("\",\"")?;
    // genügsam: Name bis zum ersten "," , nach dem noch ein "," kommt
    let p1 = rest.find("\",\"")?;
    let after = &rest[p1 + 3..];
    let p2 = after.find("\",\"")?;
    Some((id, &rest[..p1], &after[..p2], &after[p2 + 3..]))
}

impl Hal {
    fn find(&self, id: f64) -> Option<usize> {
        self.settings.iter().position(|s| s.id == id)
    }
    /// Map.set: vorhandene Kennung behält ihren Platz
    fn set(&mut self, s: Setting) {
        match self.find(s.id) {
            Some(i) => self.settings[i] = s,
            None => self.settings.push(s),
        }
    }
    fn store_desc(&mut self, id: f64, name: &str, unit: &str, desc: &str) {
        let desc = slice16(&desc.replace("\\n", "\n"), 1500);
        if let Some(i) = self.find(id) {
            self.settings[i].desc = desc;
        } else if self.settings.len() < MAX_SETTINGS {
            self.settings.push(Setting {
                id,
                group: 0.0,
                name: slice16(name, 120),
                unit: slice16(unit, 30),
                ty: 5.0,
                labels: Vec::new(),
                min: String::new(),
                max: String::new(),
                reboot: false,
                desc,
            });
        }
    }
    /// flushHal
    pub fn flush(&mut self) {
        if let Some(p) = self.pending.take() {
            self.store_desc(p.id, &p.name, &p.unit, &p.desc);
        }
    }
    /// parseHalLine: true = war eine solche Zeile
    pub fn parse_line(&mut self, raw: &str) -> bool {
        let line = js_trim(raw);
        if self.pending.is_some() {
            let starts = line.starts_with('[') || line.strip_prefix('"').is_some_and(|r| {
                let n = r.bytes().take_while(|b| b.is_ascii_digit()).count();
                n > 0 && r[n..].starts_with("\",\"")
            });
            if !starts {
                let end = quote_end(line);
                let p = self.pending.as_mut().unwrap();
                p.desc.push('\n');
                p.desc.push_str(end.unwrap_or(line));
                p.lines += 1;
                if end.is_some() || p.lines > 40 {
                    self.flush();
                }
                return true;
            }
        }
        self.flush();
        if let Some(body) = line.strip_prefix("[SETTING:").and_then(|r| r.strip_suffix(']')).filter(|b| !b.chars().any(terminator)) {
            let f: Vec<&str> = body.split('|').collect();
            let at = |i: usize| f.get(i).copied();
            let id = parse_int(at(0));
            if !id.is_finite() || self.settings.len() >= MAX_SETTINGS {
                return true;
            }
            let ty = parse_int(at(4));
            let old_desc = self.find(id).map(|i| self.settings[i].desc.clone()).unwrap_or_default();
            let group = parse_int(at(1));
            let labels = if ty >= 1.0 && ty <= 3.0 && at(5).is_some_and(|s| !s.is_empty()) {
                at(5).unwrap().split(',').map(|s| js_trim(s).to_string()).take(32).collect()
            } else {
                Vec::new()
            };
            self.set(Setting {
                id,
                group: if group == 0.0 || group.is_nan() { 0.0 } else { group },
                name: slice16(at(2).unwrap_or(""), 120),
                unit: slice16(at(3).unwrap_or(""), 30),
                ty: if ty.is_finite() { ty } else { 5.0 },
                labels,
                min: slice16(at(6).unwrap_or(""), 30),
                max: slice16(at(7).unwrap_or(""), 30),
                reboot: at(8) == Some("1"),
                desc: old_desc,
            });
            return true;
        }
        if let Some(body) = line.strip_prefix("[SETTINGGROUP:").and_then(|r| r.strip_suffix(']')).filter(|b| !b.chars().any(terminator)) {
            // (\d+)\|(\d+)\|(.*)
            let n1 = body.bytes().take_while(|b| b.is_ascii_digit()).count();
            if n1 > 0 && body[n1..].starts_with('|') {
                let r = &body[n1 + 1..];
                let n2 = r.bytes().take_while(|b| b.is_ascii_digit()).count();
                if n2 > 0 && r[n2..].starts_with('|') {
                    let id = parse_int(Some(&body[..n1]));
                    let name = slice16(&r[n2 + 1..], 80);
                    match self.groups.iter().position(|g| g.0 == id) {
                        Some(i) => self.groups[i].1 = name,
                        None => self.groups.push((id, name)),
                    }
                    return true;
                }
            }
        }
        if let Some((id, name, unit, desc)) = esg(line) {
            let id = parse_int(Some(id));
            match quote_end(desc) {
                Some(end) => self.store_desc(id, name, unit, end),
                None => self.pending = Some(Pending { id, name: name.to_string(), unit: unit.to_string(), desc: desc.to_string(), lines: 0 }),
            }
            return true;
        }
        false
    }

    pub fn summary(&self) -> Value {
        json!({
            "settings": self.settings.iter().map(|s| json!({ "id": s.id, "group": s.group, "name": s.name, "unit": s.unit, "type": s.ty, "labels": s.labels,
                "min": s.min, "max": s.max, "reboot": s.reboot, "desc": s.desc })).collect::<Vec<_>>(),
            "groups": self.groups.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        })
    }
}

#[derive(Deserialize)]
pub struct Job {
    pub lines: Vec<String>,
}

/// Zeilen von einem leeren Stand aus lesen, am Ende abschließen (wie loadHalDetails)
pub fn run(job: &Job) -> Value {
    let mut h = Hal::default();
    let handled: Vec<bool> = job.lines.iter().map(|l| h.parse_line(l)).collect();
    h.flush();
    let mut s = h.summary();
    s["handled"] = json!(handled);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Job,
        want: Value,
    }

    #[test]
    fn same_hal_info_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/halinfo-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 10, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            if let Some(d) = exact_diff(&run(&c.job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
