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
