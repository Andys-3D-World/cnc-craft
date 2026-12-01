//! ZWIEBELHAUT (Fräse) – die Regeln je Form, nur in Rust (früher `src/onionSkin.ts`):
//! - `settings`: Angaben einer Form gesäubert (skinH, skinCut, skinFeed; können aus einer Projektdatei kommen)
//! - `fits`: kann die Form überhaupt mit Haut ausgeschnitten werden (geschlossen, außen/innen, auch als weitere Bearbeitung)
//! - `role`: bekommt dieser Schnitt die Haut ("skin"), fräst er wie immer ("plain"), oder ist eine Haut gesetzt, die nichts
//!   nutzen kann ("ignored", eine Warnung wert). Nur der tiefste Außen-/Innenschnitt einer Form bekommt sie
//! - `plan`, `feed`, `passes`: Zustellungen mit Haut und Vorschub des letzten Gangs – dieselbe Rechnung, die der G-Code
//!   benutzt (millgcode.rs)
//! Aufrufe [Name, Argumente …], wie das Fenster sie schickt (onionSkin.ts). Fälle: `tests/fixtures/skin-cases.json.gz`.
use crate::gcodesim::mn;
use crate::millgcode::{depth_passes_from, skin_feed, skin_plan, Skin, SkinSettings};
use crate::twosided::js_to_number;
use serde_json::{json, Value};

pub const SKIN_MIN: f64 = 0.05;
pub const SKIN_MAX: f64 = 3.0;
/// langsamster Vorschub des letzten Gangs (mm/min)
pub const SKIN_FEED_MIN: f64 = 10.0;

/// JavaScript-Wahrheit (`x ? … : …`)
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}
/// `shape.feld` (bei allem, was kein Objekt ist: undefined)
fn get<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(|x| x.as_object()).and_then(|o| o.get(k))
}
/// Zahl oder Text mit einer endlichen Zahl, sonst NaN (leerer Text zählt nicht)
fn fin(v: Option<&Value>) -> f64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(s @ Value::String(t)) if !t.is_empty() => js_to_number(Some(s)),
        _ => f64::NAN,
    };
    if n.is_finite() { n } else { f64::NAN }
}

/// Angaben einer Form, gesäubert. None = keine Zwiebelhaut
pub fn settings(shape: Option<&Value>) -> Option<SkinSettings> {
    let h = fin(get(shape, "skinH"));
    if !(h > 0.0) {
        return None;
    }
    let f = fin(get(shape, "skinFeed"));
    Some(SkinSettings {
        h: SKIN_MAX.min(SKIN_MIN.max(h)),
        cut: get(shape, "skinCut") == Some(&Value::Bool(true)),
        feed: if f > 0.0 { SKIN_FEED_MIN.max(f) } else { 0.0 },
    })
}
fn settings_json(s: &Option<SkinSettings>) -> Value {
    s.as_ref().map_or(Value::Null, |s| json!({ "h": s.h, "cut": s.cut, "feed": s.feed }))
}

/// erste Bearbeitung: ohne Art heißt "outside"
fn is_contour(mode: Option<&Value>) -> bool {
    if !truthy(mode) {
        return true;
    }
    matches!(mode, Some(Value::String(m)) if m == "outside" || m == "inside")
}
/// weitere Bearbeitung (shape.ops): nennt ihre Art immer
fn is_contour_op(o: &Value) -> bool {
    truthy(Some(o)) && matches!(get(Some(o), "kind"), Some(Value::String(k)) if k == "outside" || k == "inside")
}
fn is_closed(s: Option<&Value>) -> bool {
    match get(s, "type").and_then(|t| t.as_str()) {
        Some("circle") => true,
        Some("polyline") => get(s, "closed") == Some(&Value::Bool(true)) && get(s, "points").and_then(|p| p.as_array()).is_some_and(|p| p.len() >= 3),
        _ => false,
    }
}
fn depth_of(v: Option<&Value>) -> f64 {
    let n = fin(v);
    if n.is_nan() { f64::NAN } else { mn(0.0, n) }
}

/// Kann die Form mit Haut ausgeschnitten werden? Geschlossen, außen oder innen (auch als weitere Bearbeitung)
pub fn fits(shape: Option<&Value>) -> bool {
    if !is_closed(shape) {
        return false;
    }
    if is_contour(get(shape, "millingMode")) {
        return true;
    }
    get(shape, "ops").and_then(|o| o.as_array()).is_some_and(|ops| ops.iter().any(is_contour_op))
}

/// Was die Haut für einen Schnitt heißt ("skin" | "plain" | "ignored"). `shape` = Form oder Kopie für eine weitere
/// Bearbeitung (opOf = Original)
pub fn role(shape: Option<&Value>) -> &'static str {
    // shape?.opOf ?? shape
    let base = match get(shape, "opOf") {
        None | Some(Value::Null) => shape,
        b => b,
    };
    if settings(base).is_none() || truthy(get(shape, "restOf")) {
        return "plain";
    }
    if !fits(base) {
        return if truthy(get(shape, "opOf")) { "plain" } else { "ignored" };
    }
    if !is_contour(get(shape, "millingMode")) {
        return "plain";
    }
    // Tiefen aller Außen-/Innenschnitte der Form: der tiefste (und gleich tiefe) bekommt die Haut
    let mut depths = Vec::new();
    if is_contour(get(base, "millingMode")) {
        depths.push(depth_of(get(base, "millingDepth")));
    }
    if let Some(ops) = get(base, "ops").and_then(|o| o.as_array()) {
        for o in ops.iter().filter(|o| is_contour_op(o)) {
            let d = match get(Some(o), "depth") {
                None | Some(Value::Null) => -1.0,
                v => depth_of(v),
            };
            depths.push(d);
        }
    }
    let known: Vec<f64> = depths.into_iter().filter(|d| !d.is_nan()).collect();
    let own = depth_of(get(shape, "millingDepth"));
    if known.is_empty() || own.is_nan() {
        return "skin";
    }
    let least = known.iter().copied().fold(f64::INFINITY, f64::min);
    if own <= least + 1e-9 { "skin" } else { "plain" }
}

/// Zustellungen mit Haut: { plan: {floor, through, stock, skin, passes, final} | null, problem }
pub fn plan_json(depth: f64, step_z: f64, s: &SkinSettings, stock_under: Option<f64>) -> Value {
    match skin_plan(depth, step_z, s, stock_under) {
        Skin::TooThick => json!({ "plan": null, "problem": "tooThick" }),
        Skin::NotThrough => json!({ "plan": null, "problem": "notThrough" }),
        Skin::Plan(p) => {
            let step = 0.05f64.max(step_z.abs());
            json!({
                "plan": { "floor": p.floor, "through": p.through, "stock": p.stock, "skin": p.skin, "passes": p.passes, "final": p.last },
                "problem": if s.h > step + 1e-9 { json!("thick") } else { Value::Null },
            })
        }
    }
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(|x| x.as_f64())
}
fn set(v: Option<&Value>) -> Option<SkinSettings> {
    v.and_then(|x| serde_json::from_value(x.clone()).ok())
}

// ---------------- Hinweise im fertigen Programm ----------------
// Der G-Code trägt je Form „Zwiebelhaut {h} mm, Material {t} mm“ und je letztem Gang eine Überschrift (Texte aller
// eingebauten Sprachen, schon in einfachem ASCII). Daraus liest die Simulation die Materialdicke und das Einrichteblatt
// die Häute. Die Muster verhalten sich wie die früheren regulären Ausdrücke: {t}/{h} = Zahl \d+(\.\d+)? (längste zuerst),
// andere {…} im Hinweis = beliebiger Text (kürzester zuerst), in der Überschrift = Zahl; gesucht wird ab jeder Stelle.

#[derive(Clone, Copy, PartialEq)]
enum Grab {
    None,
    T,
    H,
}
enum Tok {
    Lit(Vec<char>),
    Num(Grab),
    Any,
}

/// Text mit {name}-Platzhaltern in Teile zerlegen; `note` = {t}/{h} werden gemerkt, andere sind beliebiger Text
fn tokens(template: &str, note: bool) -> Vec<Tok> {
    let c: Vec<char> = template.to_lowercase().chars().collect();
    let mut out = Vec::new();
    let mut lit = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '{' {
            let mut j = i + 1;
            while j < c.len() && (c[j].is_ascii_alphanumeric() || c[j] == '_') {
                j += 1;
            }
            if j > i + 1 && j < c.len() && c[j] == '}' {
                let name: String = c[i + 1..j].iter().collect();
                if !lit.is_empty() {
                    out.push(Tok::Lit(std::mem::take(&mut lit)));
                }
                out.push(match (note, name.as_str()) {
                    (true, "t") => Tok::Num(Grab::T),
                    (true, "h") => Tok::Num(Grab::H),
                    (true, _) => Tok::Any,
                    (false, _) => Tok::Num(Grab::None),
                });
                i = j + 1;
                continue;
            }
        }
        lit.push(c[i]);
        i += 1;
    }
    if !lit.is_empty() {
        out.push(Tok::Lit(lit));
    }
    out
}

fn digits(s: &[char], from: usize) -> usize {
    s[from.min(s.len())..].iter().take_while(|c| c.is_ascii_digit()).count()
}
/// Passt der Rest ab `pos`? Reihenfolge wie bei regulären Ausdrücken; die gemerkten Zahlen stehen in caps
fn matches(s: &[char], pos: usize, toks: &[Tok], caps: &mut [(usize, usize); 2]) -> bool {
    let Some((t, rest)) = toks.split_first() else { return true };
    match t {
        Tok::Lit(w) => s.len() >= pos + w.len() && s[pos..pos + w.len()] == w[..] && matches(s, pos + w.len(), rest, caps),
        Tok::Any => (pos..=s.len()).take_while(|&e| e == pos || !matches!(s[e - 1], '\n' | '\r' | '\u{2028}' | '\u{2029}')).any(|e| matches(s, e, rest, caps)),
        Tok::Num(g) => {
            let k = digits(s, pos);
            for n in (1..=k).rev() {
                let end = pos + n;
                let mut ends = Vec::new();
                if s.get(end) == Some(&'.') {
                    let f = digits(s, end + 1);
                    ends.extend((1..=f).rev().map(|q| end + 1 + q));
                }
                ends.push(end);
                for e in ends {
                    let keep = *caps;
                    match g {
                        Grab::T => caps[0] = (pos, e),
                        Grab::H => caps[1] = (pos, e),
                        Grab::None => {}
                    }
                    if matches(s, e, rest, caps) {
                        return true;
                    }
                    *caps = keep;
                }
            }
            false
        }
    }
}
/// Erster Treffer ab irgendeiner Stelle: Some((t, h)) als Text (leer, wenn das Muster sie nicht hat)
fn find(s: &[char], toks: &[Tok]) -> Option<(String, String)> {
    (0..=s.len()).find_map(|start| {
        let mut caps = [(0, 0); 2];
        matches(s, start, toks, &mut caps).then(|| (s[caps[0].0..caps[0].1].iter().collect(), s[caps[1].0..caps[1].1].iter().collect()))
    })
}
/// parseFloat für \d+(\.\d+)? (leer = NaN)
fn num_text(t: &str) -> f64 {
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// Was ein Programm über seine Zwiebelhäute sagt (nur Kommentarzeilen, die mit „(“ beginnen). null = keine Haut
pub fn skin_from_gcode(lines: &[Value], note_texts: &[String], cut_texts: &[String]) -> Value {
    let mut seen = std::collections::HashSet::new();
    let notes: Vec<Vec<Tok>> = note_texts.iter().filter(|s| seen.insert((*s).clone())).filter(|s| s.contains("{t}") && s.contains("{h}")).map(|s| tokens(s, true)).collect();
    let mut seen = std::collections::HashSet::new();
    let cuts: Vec<Vec<Tok>> = cut_texts.iter().filter(|s| seen.insert((*s).clone())).map(|s| tokens(s, false)).collect();
    if notes.is_empty() {
        return Value::Null;
    }
    let (mut stock, mut h_min, mut h_max, mut shapes, mut cut) = (0.0f64, f64::INFINITY, 0.0f64, 0u64, 0u64);
    for raw in lines.iter().filter_map(|l| l.as_str()) {
        if !raw.starts_with('(') {
            continue;
        }
        let txt: Vec<char> = raw.to_lowercase().chars().collect();
        let mut hit = false;
        for n in &notes {
            let Some((t, h)) = find(&txt, n) else { continue };
            let (t, h) = (num_text(&t), num_text(&h));
            if !(t > 0.0) || !(h > 0.0) {
                continue;
            }
            shapes += 1;
            stock = stock.max(t);
            h_min = h_min.min(h);
            h_max = h_max.max(h);
            hit = true;
            break;
        }
        if !hit && cuts.iter().any(|c| find(&txt, c).is_some()) {
            cut += 1;
        }
    }
    if shapes == 0 {
        return Value::Null;
    }
    json!({ "stock": stock, "hMin": h_min, "hMax": h_max, "shapes": shapes, "cut": cut })
}

/// Ein Aufruf [Name, Argumente …]; unbekannt oder unbrauchbar = null
pub fn call(c: &[Value]) -> Value {
    let a = |i: usize| c.get(i);
    match c.first().and_then(|n| n.as_str()) {
        Some("settings") => settings_json(&settings(a(1))),
        Some("fits") => json!(fits(a(1))),
        Some("role") => json!(role(a(1))),
        Some("facts") => match a(1).and_then(|l| l.as_array()) {
            Some(list) => json!(list.iter().map(|s| json!({ "role": role(Some(s)), "fits": fits(Some(s)), "settings": settings_json(&settings(Some(s))) })).collect::<Vec<_>>()),
            None => Value::Null,
        },
        Some("plan") => match (num(a(1)), num(a(2)), set(a(3))) {
            (Some(d), Some(st), Some(s)) => plan_json(d, st, &s, num(a(4))),
            _ => Value::Null,
        },
        Some("feed") => match (set(a(1)), num(a(2))) {
            (Some(s), Some(n)) => json!(skin_feed(&s, n)),
            _ => Value::Null,
        },
        Some("gcode") => {
            let texts = |i: usize| -> Vec<String> { a(i).and_then(|l| l.as_array()).map(|l| l.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
            match a(1).and_then(|l| l.as_array()) {
                Some(lines) => skin_from_gcode(lines, &texts(2), &texts(3)),
                None => Value::Null,
            }
        }
        Some("passes") => match (num(a(1)), num(a(2)), num(a(3))) {
            (Some(t), Some(st), from) => json!(depth_passes_from(t, st, from.unwrap_or(0.0))),
            _ => Value::Null,
        },
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn same_skin_notes_as_pinned() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/skinnotes-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 150, "too few cases: {}", cases.len());
        let bad: Vec<String> = cases.iter().filter_map(|(c, want)| exact_diff(&call(c), want, "").map(|d| format!("{}: {d}", serde_json::to_string(c).unwrap().chars().take(200).collect::<String>()))).collect();
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn same_skin_as_pinned() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/skin-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() > 2000, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            if let Some(d) = exact_diff(&call(c), want, "") {
                bad.push(format!("{}: {d}", serde_json::to_string(c).unwrap().chars().take(160).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
    }
}
