//! NOCHMAL MIT DEM GENERATOR BEARBEITEN – Zwilling von `src/editor/genRun.ts`: Einstellungen prüfen (sanitizeSettings),
//! `gen` einer Form lesen (readGen), Rolle, Punktzahl + Länge und Bezugspunkte (roleOf, signature, anchors), einen Lauf
//! kennzeichnen (tagRun), prüfen, wie stark er von Hand verändert wurde (checkRun mit rigidFit), Einstellungen auf die
//! neuen Formen übertragen (carrySettings) und die alten durch die neuen ersetzen (replaceRun).
//!
//! Die Kennung eines Laufs macht im Fenster `newId()` – das Fenster gibt sie mit. Nur Vergleich beim Einfügen, beim
//! Öffnen zum Bearbeiten und beim OK (genEdit.ts); benutzt wird weiter das Ergebnis des Fensters.
//! Fälle: `tests/fixtures/genrun-cases.json.gz`.

use crate::gcodesim::{hypot2, mx};
use crate::jsmath::{self, js_round};
use crate::linkedcopies::js_json;
use crate::shapes::{group_bounds, rotate_shape, shape_to_paths, translate_shape};
use crate::twosided::{js_string, js_to_number};
use serde::Deserialize;
use serde_json::{json, Map, Value};

const MAX_SETTINGS: usize = 32_000;
const MAX_DEPTH: usize = 5;
const BAD_KEYS: [&str; 3] = ["__proto__", "constructor", "prototype"];
const KEEP: [&str; 12] = ["millingMode", "millingDepth", "toolId", "laserLayerId", "plasmaCutId", "tabN", "tabLen", "tabH", "skinH", "skinCut", "skinFeed", "millStart"];

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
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
fn round2(v: f64) -> f64 {
    js_round(v * 100.0) / 100.0
}
/// JavaScript `a + b` für Feldwerte (Text hängt an, sonst Zahl)
fn js_add(a: Option<&Value>, b: Option<&Value>) -> f64 {
    let is_str = |v: Option<&Value>| matches!(v, Some(Value::String(_)) | Some(Value::Array(_)) | Some(Value::Object(_)));
    if is_str(a) || is_str(b) {
        let s = |v: Option<&Value>| match v {
            None => "undefined".to_string(),
            Some(Value::Null) => "null".to_string(),
            Some(Value::Object(_)) => "[object Object]".to_string(),
            Some(x) => js_string(x),
        };
        return js_to_number(Some(&json!(format!("{}{}", s(a), s(b)))));
    }
    js_to_number(a) + js_to_number(b)
}

/// sanitizeSettings: nur einfache JSON-Werte; None = unbrauchbar
pub fn sanitize_settings(v: &Value) -> Option<Value> {
    fn clean(x: &Value, depth: usize) -> Option<Value> {
        match x {
            Value::Bool(_) | Value::Number(_) => Some(x.clone()),
            Value::String(s) => Some(json!(slice16(s, 4000))),
            _ if depth >= MAX_DEPTH => None,
            Value::Null => None,
            Value::Array(a) => Some(Value::Array(a.iter().take(1000).filter_map(|q| clean(q, depth + 1)).collect())),
            Value::Object(o) => {
                let mut out = Map::new();
                for (k, v) in o.iter().take(200) {
                    if BAD_KEYS.contains(&k.as_str()) {
                        continue;
                    }
                    if let Some(c) = clean(v, depth + 1) {
                        out.insert(k.clone(), c);
                    }
                }
                Some(Value::Object(out))
            }
        }
    }
    if !v.is_object() {
        return None;
    }
    let out = clean(v, 0)?;
    if js_json(&out).encode_utf16().count() <= MAX_SETTINGS {
        Some(out)
    } else {
        None
    }
}

/// matchDefaults: nur Felder, die es in den Startwerten gibt, und nur mit deren Datentyp
pub fn match_defaults(def: &Value, raw: &Value) -> Value {
    let mut out = Map::new();
    for (k, d) in def.as_object().into_iter().flatten() {
        let Some(v) = raw.as_object().and_then(|o| o.get(k)) else { continue };
        match (d, v) {
            (Value::String(_), Value::String(s)) => out.insert(k.clone(), json!(slice16(s, 4000))),
            (Value::Number(_), Value::Number(_)) | (Value::Bool(_), Value::Bool(_)) | (Value::Array(_), Value::Array(_)) => out.insert(k.clone(), v.clone()),
            _ => None,
        };
    }
    Value::Object(out)
}

/// readGen: `gen` einer Form prüfen
pub fn read_gen(shape: &Value) -> Option<Value> {
    let g = shape.get("gen").filter(|g| g.is_object() || g.is_array())?;
    let s16 = |k: &str| g.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty() && s.encode_utf16().count() <= 40);
    let id = s16("id")?;
    let ty = s16("type")?;
    let int = |k: &str| g.get(k).and_then(|v| v.as_f64()).filter(|x| x.is_finite() && x.fract() == 0.0);
    let (i, n) = (int("i")?, int("n")?);
    if i < 0.0 || n < 1.0 || n > 200_000.0 {
        return None;
    }
    let s = sanitize_settings(g.get("s").unwrap_or(&Value::Null))?;
    let nums = |k: &str| -> Vec<f64> { g.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default() };
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("type".into(), json!(ty));
    m.insert("i".into(), json!(i));
    m.insert("n".into(), json!(n));
    m.insert("s".into(), s);
    if let Some(gg) = g.get("g").and_then(|v| v.as_str()) {
        m.insert("g".into(), json!(gg));
    }
    m.insert("r".into(), json!(g.get("r").and_then(|v| v.as_str()).unwrap_or("")));
    m.insert("f".into(), json!(nums("f")));
    m.insert("p".into(), json!(nums("p")));
    Some(Value::Object(m))
}

/// roleOf: Rolle, so wie der Generator die Form gemacht hat
pub fn role_of(s: &Value) -> String {
    let part = |k: &str| match s.get(k) {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    };
    format!("{}|{}|{}|{}", part("type"), part("millingMode"), if truthy(s.get("isScore")) { 1 } else { 0 }, if truthy(s.get("closed")) { 1 } else { 0 })
}

/// signature: Punktzahl + Länge (Err: ein Bild ohne Punkte – im Fenster bricht das ab)
fn signature(s: &Value) -> Result<[f64; 2], String> {
    let paths: Vec<(Vec<(f64, f64)>, bool)> = if s.get("type").and_then(|t| t.as_str()) == Some("image") {
        let pts = s.get("points").and_then(|p| p.as_array()).ok_or("image without points")?;
        vec![(pts.iter().map(|q| (crate::shapes::num(q, "x"), crate::shapes::num(q, "y"))).collect(), true)]
    } else {
        shape_to_paths(s).into_iter().map(|p| (p.pts.iter().map(|q| (q.x, q.y)).collect(), p.closed)).collect()
    };
    let (mut n, mut len) = (0.0, 0.0);
    for (pts, closed) in &paths {
        n += pts.len() as f64;
        for i in 1..pts.len() {
            len += hypot2(pts[i].0 - pts[i - 1].0, pts[i].1 - pts[i - 1].1);
        }
        if *closed && pts.len() > 1 {
            len += hypot2(pts[0].0 - pts[pts.len() - 1].0, pts[0].1 - pts[pts.len() - 1].1);
        }
    }
    Ok([n, round2(len)])
}

/// anchors: Bezugspunkte x, y, (x, y)
fn anchors(s: &Value) -> Vec<f64> {
    if let Some(pts) = s.get("points").and_then(|p| p.as_array()).filter(|a| !a.is_empty()) {
        let (a, b) = (&pts[0], &pts[pts.len() / 2]);
        return [a.get("x"), a.get("y"), b.get("x"), b.get("y")].iter().map(|v| round2(js_to_number(*v))).collect();
    }
    if s.get("type").and_then(|t| t.as_str()) == Some("circle") {
        return vec![round2(js_to_number(s.get("x"))), round2(js_to_number(s.get("y")))];
    }
    vec![round2(js_to_number(s.get("x"))), round2(js_to_number(s.get("y"))), round2(js_add(s.get("x"), s.get("w"))), round2(js_add(s.get("y"), s.get("h")))]
}

/// tagRun: Formen eines Laufs kennzeichnen (id = die Kennung, die das Fenster benutzt hat)
pub fn tag_run(made: &mut [Value], ty: &str, settings: &Value, roles: Option<&[Value]>, id: &Value) -> Result<Value, String> {
    let Some(s) = sanitize_settings(settings) else { return Ok(Value::Null) };
    if made.is_empty() {
        return Ok(Value::Null);
    }
    let n = made.len();
    for i in 0..n {
        let q = &made[i];
        let mut g = Map::new();
        g.insert("id".into(), id.clone());
        g.insert("type".into(), json!(ty));
        g.insert("i".into(), json!(i));
        g.insert("n".into(), json!(n));
        g.insert("s".into(), s.clone());
        if truthy(q.get("groupId")) {
            g.insert("g".into(), q["groupId"].clone());
        }
        let r = roles.and_then(|r| r.get(i)).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| json!(role_of(q)));
        g.insert("r".into(), r);
        g.insert("f".into(), json!(signature(q)?));
        g.insert("p".into(), json!(anchors(q)));
        made[i]["gen"] = Value::Object(g);
    }
    Ok(id.clone())
}

/// rigidFit: passen alle Punkte zu einer Verschiebung + Drehung?
fn rigid_fit(pairs: &[[f64; 4]]) -> (bool, f64) {
    if pairs.len() < 2 {
        return (false, 0.0);
    }
    let a = pairs[0];
    let (mut far, mut best) = (a, 0.0);
    for q in pairs {
        let d = hypot2(q[0] - a[0], q[1] - a[1]);
        if d > best {
            best = d;
            far = *q;
        }
    }
    let mut angle = 0.0;
    if best > 1.0 {
        angle = jsmath::atan2(far[3] - a[3], far[2] - a[2]) - jsmath::atan2(far[1] - a[1], far[0] - a[0]);
        angle = jsmath::atan2(jsmath::sin(angle), jsmath::cos(angle));
        if angle.abs() < 1e-3 {
            angle = 0.0;
        }
    }
    let (c, sn) = (jsmath::cos(angle), jsmath::sin(angle));
    for q in pairs {
        let (dx, dy) = (q[0] - a[0], q[1] - a[1]);
        let (x, y) = (a[2] + dx * c - dy * sn, a[3] + dx * sn + dy * c);
        if hypot2(x - q[2], y - q[3]) > 0.3 {
            return (true, 0.0);
        }
    }
    (false, angle)
}

/// checkRun: wie stark wurde der Lauf von Hand verändert?
pub fn check_run(parts: &[Value]) -> Result<Value, String> {
    let items: Vec<(&Value, Value)> = parts.iter().filter_map(|s| read_gen(s).map(|g| (s, g))).collect();
    let n = items.first().and_then(|x| x.1["n"].as_f64()).unwrap_or(0.0);
    let mut seen: Vec<f64> = Vec::new();
    let (mut extra, mut edited, mut ungrouped) = (0, 0, 0);
    let mut groups: Vec<(Value, Value)> = Vec::new();
    let mut rigid: Vec<[f64; 4]> = Vec::new();
    for (s, g) in &items {
        let gi = g["i"].as_f64().unwrap_or(f64::NAN);
        if seen.contains(&gi) {
            extra += 1;
        } else {
            seen.push(gi);
        }
        let sig = signature(s)?;
        let f: Vec<f64> = g["f"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
        let changed = f.len() != 2 || sig[0] != f[0] || (sig[1] - f[1]).abs() > 0.1;
        if changed {
            edited += 1;
        }
        // g.g ?? "", s.groupId ?? ""
        let was = g.get("g").cloned().unwrap_or(json!(""));
        let now = match s.get("groupId") {
            None | Some(Value::Null) => json!(""),
            Some(v) => v.clone(),
        };
        if !truthy(Some(&was)) {
            if truthy(Some(&now)) {
                ungrouped += 1;
            }
        } else if !truthy(Some(&now)) || groups.iter().any(|(w, n2)| *w == was && *n2 != now) {
            ungrouped += 1;
        } else {
            match groups.iter_mut().find(|(w, _)| *w == was) {
                Some(e) => e.1 = now,
                None => groups.push((was, now)),
            }
        }
        if !changed {
            let a = anchors(s);
            let p: Vec<f64> = g["p"].as_array().map(|x| x.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default();
            if a.len() == p.len() {
                let mut k = 0;
                while k + 1 < a.len() {
                    rigid.push([p[k], p[k + 1], a[k], a[k + 1]]);
                    k += 2;
                }
            }
        }
    }
    let (moved, angle) = rigid_fit(&rigid);
    let missing = mx(0.0, n - seen.len() as f64);
    Ok(json!({ "missing": missing, "extra": extra, "edited": edited, "moved": moved, "ungrouped": ungrouped, "angle": angle,
        "clean": missing == 0.0 && extra == 0 && edited == 0 && !moved && ungrouped == 0 }))
}

/// carrySettings: Einstellungen von den alten auf die neuen Formen übertragen (made wird geändert)
pub fn carry_settings(old: &[Value], made: &mut [Value]) {
    let olds: Vec<(&Value, Value)> = old.iter().filter_map(|s| read_gen(s).map(|g| (s, g))).collect();
    if olds.is_empty() {
        return;
    }
    let roles: Vec<String> = made.iter().map(role_of).collect();
    let gi = |g: &Value| g["i"].as_f64().map(|x| x as usize).unwrap_or(usize::MAX);
    let gr = |g: &Value| g["r"].as_str().unwrap_or("").to_string();
    let copy = |from: &Value, to: &mut Value, keys: &[&str]| {
        for k in keys {
            if let Some(v) = from.get(*k) {
                to[*k] = v.clone();
            }
        }
        // Gravur-Einstellungen eines Bildes bleiben; das Bild selbst und die Maske kommen vom neuen Lauf
        let img = |v: &Value| v.get("type").and_then(|t| t.as_str()) == Some("image") && truthy(v.get("img"));
        if img(to) && img(from) {
            if let (Some(fi), Some(ti)) = (from["img"].as_object(), to["img"].as_object().cloned()) {
                let mut m = ti;
                for (k, v) in fi {
                    if !matches!(k.as_str(), "src" | "pw" | "ph" | "mask") {
                        m.insert(k.clone(), v.clone());
                    }
                }
                to["img"] = Value::Object(m);
            }
        }
    };
    let same = olds[0].1["n"].as_f64() == Some(made.len() as f64) && olds.len() == made.len() && olds.iter().all(|(_, g)| roles.get(gi(g)).is_some_and(|r| *r == gr(g)));
    if same {
        for (s, g) in &olds {
            let i = gi(g);
            copy(s, &mut made[i], &KEEP);
        }
        return;
    }
    for i in 0..made.len() {
        let list: Vec<&(&Value, Value)> = olds.iter().filter(|(_, g)| gr(g) == roles[i]).collect();
        if list.is_empty() {
            continue;
        }
        let keys: Vec<&str> = KEEP.iter().copied().filter(|k| list.iter().all(|(s, _)| s.get(*k) == list[0].0.get(*k))).collect();
        copy(list[0].0, &mut made[i], &keys);
    }
}

/// replaceRun: alte Formen durch neue ersetzen (gleiche Stelle, gleiche linke untere Ecke, gedreht wie der Lauf)
pub fn replace_run(all: &[Value], old_ids: &[Value], made: &mut [Value], angle: f64) -> Vec<Value> {
    let made_ids: Vec<Value> = made.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect();
    let has = |list: &[Value], s: &Value| list.contains(s.get("id").unwrap_or(&Value::Null));
    let old: Vec<Value> = all.iter().filter(|s| has(old_ids, s)).cloned().collect();
    let old_b = group_bounds(&old);
    if angle != 0.0 && !angle.is_nan() {
        if let Some(b) = group_bounds(made) {
            let (cx, cy) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            for s in made.iter_mut() {
                rotate_shape(s, cx, cy, angle);
            }
        }
    }
    if let (Some(ob), Some(nb)) = (old_b, group_bounds(made)) {
        for s in made.iter_mut() {
            translate_shape(s, ob.min_x - nb.min_x, ob.min_y - nb.min_y);
        }
    }
    let mut out = Vec::new();
    let mut placed = false;
    for s in all {
        if has(&made_ids, s) {
            continue;
        }
        if has(old_ids, s) {
            if !placed {
                out.extend(made.iter().cloned());
                placed = true;
            }
            continue;
        }
        out.push(s.clone());
    }
    if !placed {
        out.extend(made.iter().cloned());
    }
    out
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// roles: Rollen von vor dem Übertragen der Einstellungen (fehlt = die Rolle der Form selbst)
    #[serde(rename = "tag")]
    Tag { made: Vec<Value>, #[serde(rename = "type")] ty: String, settings: Value, id: Value, #[serde(default)] roles: Option<Vec<Value>> },
    #[serde(rename = "check")]
    Check { parts: Vec<Value> },
    /// OK beim Bearbeiten: übertragen, ersetzen, kennzeichnen (settings null = nicht kennzeichnen)
    /// Einstellungen der alten Formen auf die neuen übertragen (Antwort: made)
    #[serde(rename = "carry")]
    Carry { old: Vec<Value>, made: Vec<Value> },
    /// Lauf in der Liste ersetzen, ohne Übertragen und Kennzeichnen (Antwort: { list, made })
    #[serde(rename = "replace")]
    Replace { all: Vec<Value>, #[serde(rename = "oldIds")] old_ids: Vec<Value>, made: Vec<Value>, angle: f64 },
    #[serde(rename = "edit")]
    Edit {
        old: Vec<Value>,
        made: Vec<Value>,
        all: Vec<Value>,
        angle: f64,
        #[serde(rename = "type")]
        ty: String,
        settings: Value,
        /// fehlt = die Rollen von made vor dem Übertragen
        #[serde(default)]
        roles: Option<Vec<Value>>,
        id: Value,
    },
    /// `gen` einer Form prüfen (null = keine oder kaputte Daten)
    #[serde(rename = "read")]
    Read { gen: Value },
    /// Einstellungen prüfen: nur einfache JSON-Werte (null = unbrauchbar)
    #[serde(rename = "sanitize")]
    Sanitize { v: Value },
    /// nur Felder, die es in den Startwerten gibt, und nur mit deren Datentyp
    #[serde(rename = "match")]
    Match { def: Value, raw: Value },
    /// Rolle einer Form
    #[serde(rename = "role")]
    Role { shape: Value },
}

pub fn run(job: &Job) -> Value {
    let r: Result<Value, String> = (|| match job {
        Job::Tag { made, ty, settings, id, roles } => {
            let mut m = made.clone();
            let got = tag_run(&mut m, ty, settings, roles.as_deref(), id)?;
            Ok(json!({ "id": got, "made": m }))
        }
        Job::Check { parts } => check_run(parts),
        Job::Carry { old, made } => {
            let mut m = made.clone();
            carry_settings(old, &mut m);
            Ok(json!(m))
        }
        Job::Replace { all, old_ids, made, angle } => {
            let mut m = made.clone();
            let list = replace_run(all, old_ids, &mut m, *angle);
            Ok(json!({ "list": list, "made": m }))
        }
        Job::Edit { old, made, all, angle, ty, settings, roles, id } => {
            let mut m = made.clone();
            let roles: Vec<Value> = roles.clone().unwrap_or_else(|| made.iter().map(|s| json!(role_of(s))).collect());
            carry_settings(old, &mut m);
            let ids: Vec<Value> = old.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect();
            // replaceRun dreht und schiebt made; gekennzeichnet wird danach (Bezugspunkte an der neuen Stelle)
            let mut out = replace_run(all, &ids, &mut m, *angle);
            let got = if truthy(Some(settings)) { tag_run(&mut m, ty, settings, Some(&roles), id)? } else { Value::Null };
            // die Formen von made in der Liste sind dieselben wie made
            let made_ids: Vec<Value> = m.iter().map(|s| s.get("id").cloned().unwrap_or(Value::Null)).collect();
            for s in out.iter_mut() {
                if let Some(k) = made_ids.iter().position(|id| s.get("id") == Some(id)) {
                    *s = m[k].clone();
                }
            }
            Ok(json!({ "list": out, "made": m, "id": got }))
        }
        Job::Read { gen } => Ok(json!(read_gen(&json!({ "gen": gen })))),
        Job::Sanitize { v } => Ok(json!(sanitize_settings(v))),
        Job::Match { def, raw } => Ok(match_defaults(def, raw)),
        Job::Role { shape } => Ok(json!(role_of(shape))),
    })();
    r.unwrap_or_else(|_| json!({ "error": true }))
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
        job: Value,
        want: Value,
    }

    #[test]
    fn stored_settings() {
        assert_eq!(match_defaults(&json!({ "n": 1, "t": "", "b": true, "l": [], "x": null }), &json!({ "n": "2", "t": "ab", "b": false, "l": [1], "x": 5, "other": 1 })), json!({ "t": "ab", "b": false, "l": [1] }));
        assert_eq!(match_defaults(&json!({ "n": 1 }), &Value::Null), json!({}));
        assert_eq!(sanitize_settings(&json!({ "a": null, "__proto__": { "x": 1 }, "c": [1, null, "x"] })), Some(json!({ "c": [1, "x"] })));
        assert!(read_gen(&json!({ "gen": { "id": "a", "type": "box", "i": 0.5, "n": 1, "s": {} } })).is_none());
        assert_eq!(role_of(&json!({ "type": "circle", "closed": true })), "circle||0|1");
    }

    #[test]
    fn same_generator_runs_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/genrun-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 20, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            if let Some(d) = exact_diff(&run(&job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
