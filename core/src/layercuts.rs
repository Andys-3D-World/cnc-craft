//! LASER-EBENEN UND PLASMA-SCHNITTE – Zwilling von `sanitize` in `src/laserLayers.ts` und `src/plasmaCuts.ts` (gespeicherte
//! oder eingelesene Einträge in Grenzen bringen, mit `cleanZStep` aus `src/zPerPass.ts` und den Sync-Feldern) und von
//! `effectiveLayer` (eigene Werte einer Form, z. B. Felder des Material-Testrasters und der Testkarte: Leistung,
//! Geschwindigkeit, Linienabstand, Luft, Reihenfolge, Versatz, Fokus-Höhe – und die Kennung des G-Code-Blocks).
//!
//! Nur Vergleich beim Laden der Listen und beim Erzeugen des Laser-G-Codes (höchstens einmal pro Sekunde); benutzt wird
//! weiter, was das Fenster rechnet. Fälle: `tests/fixtures/layercuts-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_num, js_round};
use crate::twosided::{js_string, js_to_number};
use serde::Deserialize;
use serde_json::{json, Map, Value};

const LAYER_COLOR0: &str = "#ff4040";
const FILL_KINDS: [&str; 3] = ["lines", "cross", "rings"];

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `num(v, d, min, max)`: `+v` endlich → in die Grenzen, sonst d
fn num(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    let n = js_to_number(v);
    if n.is_finite() {
        mn(hi, mx(lo, n))
    } else {
        d
    }
}
fn js_str(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(x) => js_string(x),
    }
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
/// Kennung: nur harmlose Zeichen (je UTF-16-Einheit ein „_“), höchstens 64; leer = "x?" (im Fenster aus der Uhrzeit)
fn clean_id(v: Option<&Value>) -> String {
    let mut out = String::new();
    for c in js_str(v).chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('_');
            }
        }
    }
    let id: String = out.chars().take(64).collect();
    if id.is_empty() {
        "x?".into()
    } else {
        id
    }
}
/// `/^#[0-9a-f]{6}$/i.test(x.color) ? x.color : LAYER_COLORS[0]`
fn color(v: Option<&Value>) -> Value {
    let s = js_str(v);
    let b = s.as_bytes();
    if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit()) {
        v.cloned().unwrap_or(Value::Null)
    } else {
        json!(LAYER_COLOR0)
    }
}
fn text(v: Option<&Value>, n: usize) -> String {
    v.and_then(|x| x.as_str()).map(|s| slice16(s, n)).unwrap_or_default()
}
fn name(v: Option<&Value>) -> String {
    slice16(&(if truthy(v) { js_string(v.unwrap()) } else { "?".into() }), 120)
}
/// syncFields: letzte Änderung (ganze ms > 0) und Rechner
fn sync_fields(m: &mut Map<String, Value>, x: &Value) {
    let up = js_round(js_to_number(x.get("updated")));
    m.insert("updated".into(), json!(if up.is_finite() && up > 0.0 { up } else { 0.0 }));
    let dev = x.get("device").and_then(|v| v.as_str()).map(|s| s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).collect::<String>()).unwrap_or_default();
    m.insert("device".into(), json!(slice16(&dev, 40)));
}
/// cleanZStep: 0 … 2 mm auf 0,01 gerundet
pub fn clean_z_step(v: Option<&Value>) -> f64 {
    let n = js_to_number(v);
    if n.is_finite() {
        js_round(mn(2.0, mx(0.0, n)) * 100.0) / 100.0
    } else {
        0.0
    }
}

/// sanitize (laserLayers.ts)
pub fn laser_sanitize(x: &Value) -> Value {
    let g = |k: &str| x.get(k);
    let mut m = Map::new();
    m.insert("id".into(), json!(clean_id(g("id"))));
    m.insert("name".into(), json!(name(g("name"))));
    m.insert("color".into(), color(g("color")));
    let mode = match g("mode").and_then(|v| v.as_str()) {
        Some(s @ ("fill" | "fill+line")) => s.to_string(),
        _ => "line".into(),
    };
    m.insert("mode".into(), json!(mode));
    let power = num(g("power"), 50.0, 0.0, 100.0);
    let speed = num(g("speed"), 1000.0, 1.0, 100000.0);
    m.insert("power".into(), json!(power));
    m.insert("speed".into(), json!(speed));
    m.insert("fillPower".into(), json!(num(g("fillPower"), power, 0.0, 100.0)));
    m.insert("fillSpeed".into(), json!(num(g("fillSpeed"), speed, 1.0, 100000.0)));
    m.insert("passes".into(), json!(js_round(num(g("passes"), 1.0, 1.0, 100.0))));
    m.insert("interval".into(), json!(num(g("interval"), 0.1, 0.01, 10.0)));
    m.insert("angle".into(), json!(num(g("angle"), 0.0, -180.0, 180.0)));
    let fk = g("fillKind").and_then(|v| v.as_str()).filter(|s| FILL_KINDS.contains(s)).unwrap_or("lines");
    m.insert("fillKind".into(), json!(fk));
    m.insert("air".into(), json!(truthy(g("air"))));
    m.insert("leadIn".into(), json!(num(g("leadIn"), 0.0, 0.0, 20.0)));
    m.insert("overcut".into(), json!(num(g("overcut"), 0.0, 0.0, 20.0)));
    m.insert("zStep".into(), json!(clean_z_step(g("zStep"))));
    // Ausgleich der Schnittbreite: nur gespeichert, wenn er an ist
    let k = js_round(num(g("kerfOff"), 0.0, -2.0, 2.0) * 1000.0) / 1000.0;
    if k != 0.0 {
        m.insert("kerfOff".into(), json!(k));
    }
    m.insert("material".into(), json!(text(g("material"), 60)));
    m.insert("thickness".into(), json!(num(g("thickness"), 0.0, 0.0, 200.0)));
    m.insert("notes".into(), json!(text(g("notes"), 500)));
    sync_fields(&mut m, x);
    Value::Object(m)
}

/// sanitize (plasmaCuts.ts)
pub fn plasma_sanitize(x: &Value) -> Value {
    let g = |k: &str| x.get(k);
    let mut m = Map::new();
    m.insert("id".into(), json!(clean_id(g("id"))));
    m.insert("name".into(), json!(name(g("name"))));
    m.insert("color".into(), color(g("color")));
    for (k, d, lo, hi) in [
        ("speed", 1500.0, 1.0, 50000.0),
        ("kerf", 1.5, 0.0, 20.0),
        ("pierceHeight", 3.8, 0.0, 50.0),
        ("pierceDelay", 0.5, 0.0, 30.0),
        ("cutHeight", 1.5, 0.0, 50.0),
        ("leadIn", 3.0, 0.0, 50.0),
        ("leadOut", 0.0, 0.0, 50.0),
    ] {
        m.insert(k.into(), json!(num(g(k), d, lo, hi)));
    }
    // nur gespeichert, wenn eingestellt: Spalt kleiner Löcher, in Bewegung einstechen (Strecke, Warten davor)
    for (k, hi) in [("holeKerf", 20.0), ("pierceMove", 50.0), ("pierceWait", 30.0)] {
        let v = num(g(k), 0.0, 0.0, hi);
        if v > 0.0 {
            m.insert(k.into(), json!(v));
        }
    }
    m.insert("material".into(), json!(text(g("material"), 60)));
    m.insert("thickness".into(), json!(num(g("thickness"), 0.0, 0.0, 200.0)));
    m.insert("amps".into(), json!(num(g("amps"), 0.0, 0.0, 1000.0)));
    m.insert("notes".into(), json!(text(g("notes"), 500)));
    sync_fields(&mut m, x);
    Value::Object(m)
}

/// sanitizeList: nur Einträge mit Text-Kennung
fn sanitize_list(list: &Value, f: fn(&Value) -> Value) -> Vec<Value> {
    list.as_array().map(|a| a.iter().filter(|x| truthy(Some(x)) && x.get("id").is_some_and(|i| i.is_string())).map(f).collect()).unwrap_or_default()
}

/// effectiveLayer: Ebene mit den eigenen Werten der Form (null bleibt null, ohne Werte bleibt die Ebene)
pub fn effective_layer(l: &Value, o: Option<&Value>) -> Value {
    let Some(lm) = l.as_object().filter(|_| truthy(Some(l))) else { return l.clone() };
    let Some(o) = o.filter(|o| truthy(Some(o)) && (o.is_object() || o.is_array())) else { return l.clone() };
    let lf = |k: &str| js_to_number(lm.get(k));
    let power = num(o.get("power"), lf("power"), 0.0, 100.0);
    let speed = num(o.get("speed"), lf("speed"), 1.0, 100000.0);
    let interval = num(o.get("interval"), lf("interval"), 0.01, 10.0);
    let mut m = lm.clone();
    m.insert("power".into(), json!(power));
    m.insert("speed".into(), json!(speed));
    m.insert("fillPower".into(), json!(power));
    m.insert("fillSpeed".into(), json!(speed));
    m.insert("interval".into(), json!(interval));
    m.insert("zStep".into(), json!(0));
    // die Karte misst die Schnittbreite, deshalb ohne Ausgleich
    m.shift_remove("kerfOff");
    // Testkarte: nur, was wirklich gesetzt ist (Number.isFinite ohne Umwandlung)
    let real = |k: &str| o.get(k).and_then(|v| if v.is_number() { v.as_f64() } else { None }).filter(|v| v.is_finite());
    let mut tail = String::new();
    if let Some(Value::Bool(a)) = o.get("air") {
        m.insert("air".into(), json!(a));
        tail += if *a { "_a1" } else { "_a0" };
    }
    if real("stage").is_some() {
        let st = num(o.get("stage"), 0.0, 0.0, 99.0);
        m.insert("cardStage".into(), json!(st));
        tail += &format!("_st{}", js_num(st));
    }
    if real("scanMm").is_some() {
        let sc = num(o.get("scanMm"), 0.0, -2.0, 2.0);
        m.insert("scanMm".into(), json!(sc));
        tail += &format!("_sc{}", js_num(sc));
    }
    if real("zOff").is_some_and(|z| z > 0.0) {
        let z = num(o.get("zOff"), 0.0, 0.0, 5.0);
        m.insert("zOff".into(), json!(z));
        tail += &format!("_z{}", js_num(z));
    }
    m.insert("id".into(), json!(format!("{}~{}_{}_{}{}", js_str(lm.get("id")), js_num(power), js_num(speed), js_num(interval), tail)));
    let has_fill = matches!(lm.get("mode").and_then(|v| v.as_str()), Some("fill" | "fill+line"));
    let nm = js_str(lm.get("name"));
    m.insert("name".into(), json!(if has_fill { format!("{nm} {} mm", js_num(interval)) } else { nm }));
    Value::Object(m)
}

// =====================================================================
// Einstellungen, Vorgaben, „gibt es den Eintrag schon?“ (früher in laserLayers.ts, plasmaCuts.ts, scanOffset.ts)
// =====================================================================

/// Versatz hin/zurück prüfen: höchstens 50 Werte, Geschwindigkeit 0 … 100 000, Versatz ±2 mm, nach Geschwindigkeit
/// sortiert, jede nur einmal (die letzte gilt)
fn scan_points(raw: impl Iterator<Item = (f64, f64)>) -> Vec<Value> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (speed, mm) in raw.take(50) {
        if !(speed.is_finite() && speed > 0.0 && speed <= 100000.0 && mm.is_finite()) {
            continue;
        }
        let mm = mx(-2.0, mn(2.0, mm));
        match out.iter_mut().find(|p| p.0 == speed) {
            Some(p) => p.1 = mm,
            None => out.push((speed, mm)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.iter().map(|&(speed, mm)| json!({ "speed": speed, "mm": mm })).collect()
}
fn clean_scan(raw: &Value) -> Vec<Value> {
    let list = raw.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    scan_points(list.iter().map(|p| (js_to_number(p.get("speed")), js_to_number(p.get("mm")))))
}
/// `\s` in JavaScript
fn js_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
/// parseFloat eines Textes aus Ziffern und Punkten: bis zum zweiten Punkt
fn digits(s: &str) -> f64 {
    let end = s.match_indices('.').nth(1).map_or(s.len(), |x| x.0);
    s[..end].parse().unwrap_or(f64::NAN)
}
/// Eingabefeld „Geschwindigkeit:mm, …“ lesen; was nicht passt, fällt weg
fn parse_scan(text: &str) -> Vec<Value> {
    let num = |s: &str, minus: bool| {
        let s = s.trim_matches(js_space);
        let d = s.strip_prefix('-').filter(|_| minus).unwrap_or(s);
        let ok = !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        ok.then(|| if d.len() < s.len() { -digits(d) } else { digits(d) })
    };
    scan_points(text.split([',', ';', '\n']).filter_map(|part| {
        let (a, b) = part.split_once([':', '='])?;
        Some((num(a, false)?, num(b, true)?))
    }))
}

/// Änderungen an den Laser-Einstellungen in Grenzen – nur die Felder, die übernommen werden. load = gespeicherter Stand
/// (Ja/Nein nur als echtes Ja/Nein, S-Wert ungerundet)
fn laser_settings(s: &Value, load: bool) -> Value {
    let mut m = Map::new();
    let n = |k: &str, from: f64| Some(js_to_number(s.get(k))).filter(|n| n.is_finite() && *n >= from);
    if let Some(v) = n("sMax", f64::MIN_POSITIVE) {
        m.insert("sMax".into(), json!(if load { v } else { js_round(v) }));
    }
    for k in ["dynamic", "avoidCut", "optimizeOrder", "shareCuts", "partByPart"] {
        match s.get(k) {
            Some(Value::Bool(b)) => m.insert(k.into(), json!(b)),
            Some(v) if !load => m.insert(k.into(), json!(truthy(Some(v)))),
            _ => None,
        };
    }
    if let Some(Value::Bool(b)) = s.get("cornerPower") {
        m.insert("cornerPower".into(), json!(b));
    }
    if let Some(v) = n("cornerAccel", f64::MIN_POSITIVE) {
        m.insert("cornerAccel".into(), json!(mn(50000.0, mx(50.0, v))));
    }
    if let Some(v) = n("cornerMin", 0.0) {
        m.insert("cornerMin".into(), json!(mn(100.0, v)));
    }
    if let Some(v) = n("kerf", 0.0) {
        m.insert("kerf".into(), json!(mn(2.0, v)));
    }
    if let Some(v) = s.get("scanOffsets") {
        m.insert("scanOffsets".into(), json!(clean_scan(v)));
    }
    Value::Object(m)
}

/// Änderungen an den Plasma-Einstellungen in Grenzen – nur die Felder, die übernommen werden
fn plasma_settings(s: &Value) -> Value {
    let mut m = Map::new();
    for (k, lo, hi) in [
        ("safeZ", 0.0, 200.0),
        ("probeOffset", -20.0, 20.0),
        ("probeDist", 5.0, 500.0),
        ("overcut", 0.0, 20.0),
        ("antiDive", 0.0, 100.0),
        ("smallHole", 0.0, 500.0),
        ("holeSpeed", 10.0, 100.0),
        ("spotMax", 0.0, 100.0),
        // ankörnen: unter 20 ms zündet kein Lichtbogen, über 2 s brennt es ein Loch
        ("spotTime", 20.0, 2000.0),
        ("probeSkip", 0.0, 1000.0),
        // sauberer schneiden: Ecken, kleine Löcher, Start am Blechrand
        ("cornerPct", 10.0, 100.0),
        ("cornerDist", 0.5, 50.0),
        ("holeOff", 0.0, 20.0),
        ("pilotUnder", 0.2, 20.0),
        ("edgeMax", 0.0, 200.0),
        ("edgeOut", 0.0, 20.0),
        ("edgeDelay", 0.0, 5.0),
    ] {
        let n = js_to_number(s.get(k));
        if n.is_finite() {
            m.insert(k.into(), json!(mn(hi, mx(lo, n))));
        }
    }
    for k in ["useZ", "probe", "avoidCut", "optimizeOrder", "spread", "shareCuts", "leadArc", "scrapPause"] {
        if let Some(v) = s.get(k) {
            m.insert(k.into(), json!(truthy(Some(v))));
        }
    }
    if let Some(v) = s.get("thc").filter(|v| v.as_str().is_some_and(|x| ["none", "external", "grblhal"].contains(&x))) {
        m.insert("thc".into(), v.clone());
    }
    if let Some(v) = s.get("thcOut") {
        m.insert("thcOut".into(), json!(if v.as_str() == Some("M7") { "M7" } else { "M8" }));
    }
    Value::Object(m)
}

/// Ebenen eines neuen Programms (names: gravieren, markieren, schneiden) – die Reihenfolge ist die Laser-Reihenfolge:
/// erst gravieren, zuletzt ausschneiden
fn laser_defaults(names: &[String; 3]) -> Vec<Value> {
    [
        json!({ "id": "L2", "name": names[0], "color": "#3d8bff", "mode": "fill", "power": 50, "speed": 3000, "passes": 1, "interval": 0.1 }),
        json!({ "id": "L3", "name": names[1], "color": "#2ecc71", "mode": "line", "power": 30, "speed": 1500, "passes": 1 }),
        json!({ "id": "L1", "name": names[2], "color": LAYER_COLOR0, "mode": "line", "power": 100, "speed": 300, "passes": 1, "air": true }),
    ]
    .iter()
    .map(laser_sanitize)
    .collect()
}
/// Schnitte eines neuen Programms: Richtwerte für ein 40-A-Gerät, Baustahl 2, 4 und 6 mm
fn plasma_defaults(names: &[String; 3]) -> Vec<Value> {
    [
        json!({ "id": "P1", "name": names[0], "color": LAYER_COLOR0, "speed": 2500, "kerf": 1.5, "pierceHeight": 3.8, "pierceDelay": 0.3, "cutHeight": 1.5, "leadIn": 3, "thickness": 2, "amps": 40 }),
        json!({ "id": "P2", "name": names[1], "color": "#3d8bff", "speed": 1500, "kerf": 1.7, "pierceHeight": 3.8, "pierceDelay": 0.6, "cutHeight": 1.5, "leadIn": 4, "thickness": 4, "amps": 40 }),
        json!({ "id": "P3", "name": names[2], "color": "#2ecc71", "speed": 900, "kerf": 1.9, "pierceHeight": 4.0, "pierceDelay": 1.0, "cutHeight": 1.5, "leadIn": 5, "thickness": 6, "amps": 40 }),
    ]
    .iter()
    .map(plasma_sanitize)
    .collect()
}

/// Projekt oder Sicherung übernehmen: je neuem Eintrag die Stelle in der Liste, die schon dieselben Werte hat, sonst -1.
/// Ein Eintrag mit -1 hängt danach selbst hinten an der Liste (spätere gleiche Einträge finden ihn dort)
fn same_entries(kind: &str, own: &[Value], inc: &[Value]) -> Vec<i64> {
    // gleich · bis auf 1e-6 gleich · gleich, wobei fehlend und 0 dasselbe sind
    let (exact, near, or_zero): (&[&str], &[&str], &[&str]) = match kind {
        "laser" => (&["name", "mode", "power", "speed", "passes", "fillKind", "overcut", "zStep", "kerfOff"], &[], &[]),
        "plasma" => (&["name", "speed", "kerf", "pierceDelay", "leadOut"], &[], &[]),
        "tools" => (&["name", "type", "flutes", "feedrate", "rpm"], &["diameter", "stepZ"], &[]),
        _ => (&["name", "feedrate", "rpm", "stepZ"], &[], &["plungeFeed", "diameter"]),
    };
    let n = |x: &Value, k: &str| x.get(k).and_then(Value::as_f64);
    let same = |a: &Value, b: &Value| {
        exact.iter().all(|k| match (n(a, k), n(b, k)) {
            (Some(x), Some(y)) => x == y,
            _ => a.get(k) == b.get(k),
        }) && near.iter().all(|k| (n(a, k).unwrap_or(f64::NAN) - n(b, k).unwrap_or(f64::NAN)).abs() < 1e-6)
            && or_zero.iter().all(|k| n(a, k).unwrap_or(0.0) == n(b, k).unwrap_or(0.0))
    };
    let mut list: Vec<&Value> = own.iter().collect();
    inc.iter()
        .map(|x| match list.iter().position(|o| same(o, x)) {
            Some(i) => i as i64,
            None => {
                list.push(x);
                -1
            }
        })
        .collect()
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// Laser-/Plasma-Einstellungen: nur die Felder, die sich ändern
    #[serde(rename = "laserSet")]
    LaserSet {
        s: Value,
        #[serde(default)]
        load: bool,
    },
    #[serde(rename = "plasmaSet")]
    PlasmaSet { s: Value },
    #[serde(rename = "laserDefaults")]
    LaserDefaults { names: [String; 3] },
    #[serde(rename = "plasmaDefaults")]
    PlasmaDefaults { names: [String; 3] },
    #[serde(rename = "scanClean")]
    ScanClean { raw: Value },
    #[serde(rename = "scanParse")]
    ScanParse { text: String },
    #[serde(rename = "same")]
    Same { kind: String, own: Vec<Value>, inc: Vec<Value> },
    #[serde(rename = "laser")]
    Laser { raw: Value },
    #[serde(rename = "plasma")]
    Plasma { raw: Value },
    /// override fehlt = undefined
    #[serde(rename = "effective")]
    Effective {
        layer: Value,
        #[serde(flatten)]
        rest: Map<String, Value>,
    },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::LaserSet { s, load } => laser_settings(s, *load),
        Job::PlasmaSet { s } => plasma_settings(s),
        Job::LaserDefaults { names } => json!(laser_defaults(names)),
        Job::PlasmaDefaults { names } => json!(plasma_defaults(names)),
        Job::ScanClean { raw } => json!(clean_scan(raw)),
        Job::ScanParse { text } => json!(parse_scan(text)),
        Job::Same { kind, own, inc } => json!(same_entries(kind, own, inc)),
        Job::Laser { raw } => json!(sanitize_list(raw, laser_sanitize)),
        Job::Plasma { raw } => json!(sanitize_list(raw, plasma_sanitize)),
        Job::Effective { layer, rest } => effective_layer(layer, rest.get("override")),
    }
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
    fn same_layers_and_cuts_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/layercuts-cases.json.gz")).unwrap();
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
