//! SCHNITTWERTE – Zwilling der Rechnungen in `src/toolLibrary.ts` (calcCutData, Material-Liste aus dem Speicher,
//! sanitize der Werkzeuge) und `src/millProfiles.ts` (Profile prüfen, Werte an Maschine und Werkzeug anpassen, Werte an
//! einer Form bauen, prüfen und für den G-Code auflösen). Werte kommen wie in JavaScript an (`+v`, `String(v)`, `||`).
//!
//! Nur Vergleich: beim Laden der Listen, beim Rechner im Werkzeug-Fenster, beim Anwenden eines Profils und beim Auflösen
//! der Werte für den G-Code (höchstens alle 2 Sekunden). Benutzt werden weiter die Werte des Fensters.
//! Fälle: `tests/fixtures/cutdata-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath::js_round;
use crate::twosided::{js_string, js_to_number};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

const TOOL_TYPES: [&str; 15] = ["endmill", "ball", "bullnose", "vbit", "chamfer", "roundover", "tslot", "countersink", "drill", "spotdrill", "reamer", "facemill", "threadmill", "taper", "dragknife"];
const HELIX: [&str; 4] = ["up", "down", "compression", "straight"];
const COATINGS: [&str; 8] = ["none", "tin", "tialn", "altin", "alcrn", "crn", "zrn", "dlc"];
const DEFAULT_PLUNGE: f64 = 300.0;
const MAX_PROFILES: usize = 200;
/// T-Nut- und Schlüsselloch-Fräser: übliche Höhe des Kopfs (mm)
const HEAD_H: f64 = 4.5;

/// TYPE_DEFAULTS: Ø, Schaft, Schneidenlänge, Länge, Schneiden, Drall, Winkel, Spitze, Eckradius, (Steigung, Hals)
struct Def {
    diameter: f64,
    shank: f64,
    flute_len: f64,
    length: f64,
    flutes: f64,
    helix: &'static str,
    angle: f64,
    tip: f64,
    corner: f64,
    pitch: Option<f64>,
    neck: Option<f64>,
}
const fn def(diameter: f64, shank: f64, flute_len: f64, length: f64, flutes: f64, helix: &'static str, angle: f64, tip: f64, corner: f64) -> Def {
    Def { diameter, shank, flute_len, length, flutes, helix, angle, tip, corner, pitch: None, neck: None }
}
fn type_default(t: &str) -> Def {
    match t {
        "ball" => def(3.0, 3.175, 12.0, 38.0, 2.0, "up", 0.0, 0.0, 0.0),
        "bullnose" => def(6.0, 6.0, 15.0, 50.0, 4.0, "up", 0.0, 0.0, 1.0),
        "vbit" => def(6.0, 6.0, 0.0, 40.0, 2.0, "straight", 60.0, 0.2, 0.0),
        "chamfer" => def(12.0, 6.0, 0.0, 50.0, 2.0, "straight", 90.0, 1.0, 0.0),
        // spitz mit Viertelkreis wie im Issue #37; mit kleinerem Radius ergibt sich die flache Spitze von selbst
        "roundover" => def(12.0, 6.0, 0.0, 45.0, 2.0, "straight", 0.0, 0.0, 6.0),
        // gewöhnlicher Schlüsselloch-Fräser für Holz; die Maße stehen am Fräser oder auf der Packung
        "tslot" => Def { neck: Some(4.8), ..def(9.5, 6.0, 11.0, 45.0, 2.0, "straight", 0.0, 0.0, 0.0) },
        "countersink" => def(12.0, 6.0, 0.0, 45.0, 3.0, "straight", 90.0, 0.0, 0.0),
        "drill" => def(3.0, 3.0, 20.0, 61.0, 2.0, "up", 118.0, 0.0, 0.0),
        "spotdrill" => def(6.0, 6.0, 10.0, 50.0, 2.0, "straight", 90.0, 0.0, 0.0),
        "reamer" => def(6.0, 6.0, 26.0, 93.0, 6.0, "straight", 0.0, 0.0, 0.0),
        "facemill" => def(25.0, 8.0, 3.0, 45.0, 2.0, "straight", 0.0, 0.0, 0.0),
        "threadmill" => Def { pitch: Some(1.25), neck: Some(4.7), ..def(6.5, 8.0, 24.0, 60.0, 3.0, "straight", 60.0, 0.0, 0.0) },
        "taper" => def(3.175, 3.175, 0.0, 38.0, 2.0, "up", 8.0, 1.0, 0.0),
        // Schleppmesser: „Ø“ ist nur die Dicke der Klinge (Bild und Simulation)
        "dragknife" => def(1.0, 6.0, 5.0, 45.0, 1.0, "straight", 45.0, 0.0, 0.0),
        _ => def(3.0, 3.175, 12.0, 38.0, 2.0, "up", 0.0, 0.0, 0.0),
    }
}

/// Typische Maße je Art für neue Werkzeuge und die Bilder auf den Art-Knöpfen: { art: { diameter, … } }
fn type_defaults() -> Value {
    let all = TOOL_TYPES.iter().map(|t| {
        let d = type_default(t);
        let mut m = json!({ "diameter": d.diameter, "shankDia": d.shank, "fluteLen": d.flute_len, "length": d.length, "flutes": d.flutes, "helix": d.helix, "angle": d.angle, "tipDia": d.tip, "cornerR": d.corner });
        // Gewindefräser: Einzahn für M8 (schneidet jede Steigung); pitch zählt nur bei mehrzahnigen
        if let (Some(p), Some(n)) = (d.pitch, d.neck) {
            m["pitch"] = json!(p);
            m["threadSingle"] = json!(true);
            m["neckDia"] = json!(n);
        }
        if *t == "tslot" {
            m["neckDia"] = json!(d.neck);
            m["headH"] = json!(HEAD_H);
            m["neckCuts"] = json!(true);
        }
        if *t == "dragknife" {
            m["knifeOff"] = json!(1);
            m["knifeLift"] = json!(0.3);
        }
        (t.to_string(), m)
    });
    Value::Object(all.collect())
}

// ---- JavaScript-Regeln ----

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `+v`
fn plus(v: Option<&Value>) -> f64 {
    js_to_number(v)
}
fn str_in(v: Option<&Value>, list: &[&str]) -> Option<String> {
    v.and_then(|x| x.as_str()).filter(|x| list.contains(x)).map(str::to_string)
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
/// `String(v).replace(/[^A-Za-z0-9_.-]/g, "_").slice(0, 64)` – je UTF-16-Einheit ein „_“
fn clean_id_str(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
        } else {
            for _ in 0..c.len_utf16() {
                out.push('_');
            }
        }
    }
    out.chars().take(64).collect()
}
fn js_str(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(x) => js_string(x),
    }
}

// =====================================================================
// Werkzeuge (toolLibrary.sanitize)
// =====================================================================

/// sanitize: ein Werkzeug aus Speicher/Datei in sinnvolle Grenzen bringen. Eine leere Kennung bekommt im Fenster eine aus
/// der Uhrzeit – hier "x?" (der Vergleich setzt dort dasselbe ein)
pub fn sanitize_tool(x: &Value) -> Value {
    let num = |v: Option<&Value>, d: f64| {
        let n = plus(v);
        if n.is_finite() && n > 0.0 {
            n
        } else {
            d
        }
    };
    let num0 = |v: Option<&Value>, d: f64| {
        let n = plus(v);
        if n.is_finite() && n >= 0.0 {
            n
        } else {
            d
        }
    };
    let g = |k: &str| x.get(k);
    let ty = str_in(g("type"), &TOOL_TYPES).unwrap_or_else(|| "endmill".into());
    let d = type_default(&ty);
    let diameter = num(g("diameter"), d.diameter);
    let helix = str_in(g("helix"), &HELIX).unwrap_or_else(|| d.helix.to_string());
    let id = clean_id_str(&js_str(g("id")));
    let mut t = Map::new();
    t.insert("id".into(), json!(if id.is_empty() { "x?".to_string() } else { id }));
    t.insert("name".into(), json!(slice16(&(if truthy(g("name")) { js_string(g("name").unwrap()) } else { "?".into() }), 120)));
    t.insert("type".into(), json!(ty));
    t.insert("diameter".into(), json!(diameter));
    t.insert("shankDia".into(), json!(num(g("shankDia"), if truthy(g("type")) { d.shank } else { diameter })));
    t.insert("fluteLen".into(), json!(num0(g("fluteLen"), d.flute_len)));
    t.insert("length".into(), json!(num(g("length"), d.length)));
    t.insert("flutes".into(), json!(mx(1.0, mn(12.0, js_round(num(g("flutes"), d.flutes))))));
    t.insert("helix".into(), json!(helix));
    t.insert("angle".into(), json!(mx(0.0, mn(179.0, num0(g("angle"), d.angle)))));
    t.insert("tipDia".into(), json!(mn(num0(g("tipDia"), d.tip), diameter)));
    // der Bogen eines Abrundfräsers kann flacher sein als ein Viertelkreis: Radius größer als der halbe Ø
    let corner_max = if ty == "roundover" { diameter * 5.0 } else { diameter / 2.0 };
    t.insert("cornerR".into(), json!(mn(num0(g("cornerR"), d.corner), corner_max)));
    // Höhe der Rundung: nur, wenn eingetragen
    let round_h = num0(g("roundH"), 0.0);
    if round_h > 0.0 && ty == "roundover" {
        t.insert("roundH".into(), json!(mn(round_h, diameter * 5.0)));
    }
    if ty == "threadmill" {
        t.insert("pitch".into(), json!(mn(10.0, mx(0.2, num(g("pitch"), d.pitch.unwrap_or(1.0))))));
        let single = if g("type").and_then(|v| v.as_str()) == Some("threadmill") { g("threadSingle") == Some(&Value::Bool(true)) } else { true };
        t.insert("threadSingle".into(), json!(single));
        t.insert("neckDia".into(), json!(mn(diameter, num(g("neckDia"), mn(diameter, d.neck.unwrap_or(diameter * 0.7))))));
    }
    if ty == "tslot" {
        let own = g("type").and_then(|v| v.as_str()) == Some("tslot");
        t.insert("neckDia".into(), json!(mn(diameter, num(g("neckDia"), d.neck.unwrap_or(diameter * 0.5)))));
        t.insert("headH".into(), json!(mn(100.0, num(g("headH"), HEAD_H))));
        t.insert("neckCuts".into(), json!(if own { g("neckCuts") == Some(&Value::Bool(true)) } else { true }));
    }
    if ty == "dragknife" {
        t.insert("knifeOff".into(), json!(mn(30.0, num0(g("knifeOff"), 1.0))));
        t.insert("knifeLift".into(), json!(mn(5.0, num0(g("knifeLift"), 0.3))));
    }
    // Überstand aus der Spannzange: nur, wenn eingetragen
    let out = num0(g("stickout"), 0.0);
    if out > 0.0 && ty != "dragknife" {
        t.insert("stickout".into(), json!(mn(300.0, out)));
    }
    t.insert("stepZ".into(), json!(num(g("stepZ"), 1.5).abs()));
    t.insert("feedrate".into(), json!(num(g("feedrate"), 1000.0)));
    let rpm = plus(g("rpm"));
    t.insert("rpm".into(), json!(if rpm.is_finite() && rpm >= 0.0 { rpm } else { 12000.0 }));
    t.insert("plungeFeed".into(), json!(num(g("plungeFeed"), DEFAULT_PLUNGE)));
    t.insert("rampAngle".into(), json!(mn(45.0, num0(g("rampAngle"), 0.0))));
    let wo = plus(g("wearOffset"));
    t.insert("wearOffset".into(), json!(if wo.is_finite() { mx(-1.0, mn(mn(1.0, diameter / 2.0), wo)) } else { 0.0 }));
    t.insert("toolMat".into(), json!(if g("toolMat").and_then(|v| v.as_str()) == Some("hss") { "hss" } else { "carbide" }));
    t.insert("coating".into(), json!(str_in(g("coating"), &COATINGS).unwrap_or_else(|| "none".into())));
    // Haken „Geeignet für“ (toolmats.rs): nur, wenn einer gesetzt ist
    let mats = crate::toolmats::clean(g("mats"));
    if !mats.is_empty() {
        t.insert("mats".into(), json!(mats));
    }
    t.insert("notes".into(), json!(g("notes").and_then(|v| v.as_str()).map(|s| slice16(s, 500)).unwrap_or_default()));
    // syncFields
    let up = js_round(plus(g("updated")));
    t.insert("updated".into(), json!(if up.is_finite() && up > 0.0 { up } else { 0.0 }));
    let dev = g("device").and_then(|v| v.as_str()).map(|s| s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).collect::<String>()).unwrap_or_default();
    t.insert("device".into(), json!(slice16(&dev, 40)));
    Value::Object(t)
}

/// sanitizeList: nur Einträge mit Text-Kennung
pub fn sanitize_tools(list: &Value) -> Vec<Value> {
    list.as_array()
        .map(|a| a.iter().filter(|x| truthy(Some(x)) && x.get("id").is_some_and(|i| i.is_string())).map(sanitize_tool).collect())
        .unwrap_or_default()
}

/// Werkzeuge eines neuen Programms; ramp = Eintauchwinkel (°)
fn default_tools(names: &[String; 2], ramp: f64) -> Vec<Value> {
    [
        json!({ "id": "t1", "name": names[0], "type": "endmill", "diameter": 3, "shankDia": 3.175, "flutes": 1, "stepZ": 1.5, "feedrate": 1200, "rpm": 18000, "plungeFeed": 300, "rampAngle": ramp }),
        json!({ "id": "t2", "name": names[1], "type": "endmill", "diameter": 6, "shankDia": 6, "flutes": 2, "fluteLen": 22, "length": 50, "stepZ": 2, "feedrate": 1500, "rpm": 12000, "plungeFeed": 400, "rampAngle": ramp }),
    ]
    .iter()
    .map(sanitize_tool)
    .collect()
}

/// Änderungen an den Werkzeug-Einstellungen in Grenzen – nur die Felder, die übernommen werden (materials = Kennungen)
fn tool_settings(s: &Value, materials: &[Value]) -> Value {
    let mut m = Map::new();
    for (k, lo, hi) in [("minRpm", 0.0, 100000.0), ("maxRpm", 100.0, 100000.0), ("maxFeed", 10.0, 100000.0), ("spindleW", 0.0, 30000.0)] {
        let n = plus(s.get(k));
        if n.is_finite() {
            m.insert(k.into(), json!(mn(hi, mx(lo, n))));
        }
    }
    for (k, list) in [("rigid", ["weak", "light", "normal", "stiff"]), ("router", ["none", "makita", "dewalt", "own"])] {
        if let Some(v) = str_in(s.get(k), &list) {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(v) = s.get("dial") {
        m.insert("dial".into(), json!(slice16(&js_str(Some(v)), 120)));
    }
    if let Some(v) = s.get("material").filter(|v| materials.contains(v)) {
        m.insert("material".into(), v.clone());
    }
    Value::Object(m)
}

// =====================================================================
// Materialien (loadMaterials, cleanValues)
// =====================================================================

const BUILTIN: [(&str, f64, f64, f64, f64); 16] = [
    ("softwood", 600.0, 0.025, 0.25, 1.0),
    ("hardwood", 500.0, 0.018, 0.2, 0.5),
    ("mdf", 600.0, 0.022, 0.22, 0.75),
    ("plywood", 500.0, 0.02, 0.2, 0.6),
    ("acrylic", 300.0, 0.015, 0.15, 0.5),
    ("softplastic", 400.0, 0.02, 0.2, 0.75),
    ("pom", 300.0, 0.02, 0.2, 0.75),
    ("hdpe", 400.0, 0.025, 0.25, 1.0),
    ("foam", 800.0, 0.03, 0.3, 2.0),
    ("pcb", 200.0, 0.008, 0.05, 0.3),
    ("alu", 250.0, 0.006, 0.06, 0.2),
    ("brass", 150.0, 0.005, 0.05, 0.15),
    ("steel", 80.0, 0.003, 0.04, 0.1),
    ("copper", 150.0, 0.005, 0.05, 0.15),
    ("stainless", 50.0, 0.0025, 0.03, 0.08),
    ("composite", 200.0, 0.008, 0.08, 0.3),
];

/// cleanValues: Werte in sinnvolle Grenzen, sonst die Vorgabe
fn clean_values(x: Option<&Value>, d: [f64; 4]) -> [f64; 4] {
    let n = |k: &str, def: f64, lo: f64, hi: f64| {
        let v = plus(x.and_then(|o| if o.is_object() || o.is_array() { o.get(k) } else { None }));
        if v.is_finite() && v > 0.0 {
            mn(hi, mx(lo, v))
        } else {
            def
        }
    };
    [n("vc", d[0], 5.0, 3000.0), n("fzK", d[1], 0.0005, 0.2), n("fzMax", d[2], 0.002, 1.0), n("ap", d[3], 0.02, 3.0)]
}
fn mat_json(id: &str, v: [f64; 4]) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("vc".into(), json!(v[0]));
    m.insert("fzK".into(), json!(v[1]));
    m.insert("fzMax".into(), json!(v[2]));
    m.insert("ap".into(), json!(v[3]));
    m
}

/// loadMaterials: eingebaute (mit Änderungen) und eigene Materialien aus dem gespeicherten Stand
pub fn load_materials(data: &Value) -> Vec<Value> {
    let data = if truthy(Some(data)) { data } else { &Value::Null };
    let edits = data.get("edits").filter(|e| truthy(Some(e)) && (e.is_object() || e.is_array()));
    let mut list: Vec<Value> = BUILTIN
        .iter()
        .map(|&(id, vc, fzk, fzmax, ap)| {
            let d = [vc, fzk, fzmax, ap];
            let e = edits.and_then(|e| e.get(id)).filter(|e| truthy(Some(e)));
            Value::Object(mat_json(id, if let Some(e) = e { clean_values(Some(e), d) } else { d }))
        })
        .collect();
    if let Some(custom) = data.get("custom").and_then(|c| c.as_array()) {
        let first = [BUILTIN[0].1, BUILTIN[0].2, BUILTIN[0].3, BUILTIN[0].4];
        for c in custom.iter().take(100) {
            let raw = if truthy(c.get("id")) { js_string(c.get("id").unwrap()) } else { String::new() };
            let id: String = raw.chars().filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-')).collect();
            let id = slice16(&id, 40);
            if !id.starts_with("c_") || list.iter().any(|m| m["id"] == json!(id)) {
                continue;
            }
            let mut m = mat_json(&id, clean_values(Some(c), first));
            let name = if truthy(c.get("name")) { js_string(c.get("name").unwrap()) } else { "?".into() };
            m.insert("name".into(), json!(slice16(&name, 60)));
            m.insert("custom".into(), json!(true));
            list.push(Value::Object(m));
        }
    }
    list
}

// =====================================================================
// Schnittdaten-Rechner (calcCutData)
// =====================================================================

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    #[serde(default)]
    pub min_rpm: Value,
    #[serde(default)]
    pub max_rpm: Value,
    #[serde(default)]
    pub max_feed: Value,
    #[serde(default)]
    pub rigid: Value,
}
impl Limits {
    fn n(v: &Value) -> f64 {
        js_to_number(Some(v))
    }
}

/// rigidK: Faktor auf Zustellung und Zahnvorschub
pub fn rigid_k(r: &Value) -> (f64, f64) {
    match r.as_str() {
        Some("weak") => (0.5, 0.8),
        Some("light") => (0.7, 0.9),
        Some("stiff") => (1.25, 1.0),
        _ => (1.0, 1.0),
    }
}

/// Höchster Zahnvorschub laut Anbieter (`millcatalog::max_fz`) für Fräser mit runder Schneide. Nur, solange der
/// Zahnvorschub des Materials die Vorgabe ist: eigene Werte und eigene Materialien gelten so, wie sie eingetragen sind
fn fz_cap(m: Option<&Value>, ty: &str, flutes: f64, d_eff: f64) -> Option<f64> {
    if !matches!(ty, "endmill" | "ball" | "bullnose" | "taper") {
        return None;
    }
    let m = m?;
    let b = BUILTIN.iter().find(|b| m["id"] == b.0)?;
    let same = |k: &str, v: f64| (plus(m.get(k)) - v).abs() < 1e-12;
    if same("fzK", b.2) && same("fzMax", b.3) { crate::millcatalog::max_fz(b.0, flutes, d_eff) } else { None }
}

/// calcCutData: Vorschlag für Drehzahl, Vorschub, Eintauchen, Zustellung und Zahnvorschub
pub fn calc_cut_data(tool: &Value, materials: &[Value], material_id: &Value, st: &Limits) -> Value {
    #[cfg(test)]
    if OLD.get() {
        return calc_with(tool, materials, material_id, st, false);
    }
    calc_with(tool, materials, material_id, st, true)
}
#[cfg(test)]
thread_local!(static OLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Nur für Tests, die Zahl für Zahl mit Aufzeichnungen des alten Programms vergleichen: solange der Rückgabewert lebt, ohne
/// die Höchstwerte des Anbieters rechnen. Was sie ändern, prüft `thin_cutters_stay_below_the_supplier_table`
#[cfg(test)]
#[must_use]
pub fn like_the_old_program() -> OldGuard {
    OLD.set(true);
    OldGuard
}
#[cfg(test)]
pub struct OldGuard;
#[cfg(test)]
impl Drop for OldGuard {
    fn drop(&mut self) {
        OLD.set(false);
    }
}
/// `capped` = false: Rechnung des alten Programms ohne die Höchstwerte des Anbieters (Vorlage der Tests)
fn calc_with(tool: &Value, materials: &[Value], material_id: &Value, st: &Limits, capped: bool) -> Value {
    let m = materials.iter().find(|m| m.get("id") == Some(material_id)).or(materials.first());
    let mv = |k: &str| plus(m.and_then(|m| m.get(k)));
    let tg = |k: &str| tool.get(k);
    let ty = tg("type").and_then(|v| v.as_str()).unwrap_or("");
    let hss = tg("toolMat").and_then(|v| v.as_str()) == Some("hss");
    let conical = matches!(ty, "vbit" | "chamfer" | "countersink" | "roundover");
    let (dia, tip) = (plus(tg("diameter")), plus(tg("tipDia")));
    let d_eff = mx(0.2, if ty == "taper" { (mn(tip, dia) * 2.0 + dia) / 3.0 } else if conical { mx(tip, dia * 0.5) } else { dia });
    let vc = mv("vc") * if hss { 0.35 } else { 1.0 };
    let mut rpm = vc * 1000.0 / (PI * d_eff);
    let (min_rpm, max_rpm0, max_feed0) = (Limits::n(&st.min_rpm), Limits::n(&st.max_rpm), Limits::n(&st.max_feed));
    let max_rpm = if max_rpm0 > 0.0 { max_rpm0 } else { 24000.0 };
    let mut limited = false;
    if rpm > max_rpm {
        rpm = max_rpm;
        limited = true;
    }
    if min_rpm > 0.0 && rpm < min_rpm {
        rpm = min_rpm;
        limited = true;
    }
    let (rk_ap, rk_fz) = rigid_k(&st.rigid);
    let flutes = if truthy(tg("flutes")) { plus(tg("flutes")) } else { 1.0 };
    let z = mx(1.0, js_round(flutes));
    // T-Nut: der dünne Hals bricht zuerst, also zählt sein Ø für den Zahnvorschub – der Kopf bestimmt nur die Drehzahl
    let d_fz = if ty == "tslot" { mx(0.2, mn(dia, plus(tg("neckDia")))) } else { d_eff };
    let own = mn(mv("fzMax"), mx(0.005, mv("fzK") * d_fz));
    let top = if capped { fz_cap(m, ty, z, d_eff) } else { None };
    let real = |v: f64| mx(0.004, v * if hss { 0.8 } else { 1.0 } * rk_fz);
    let (fz, fz_hi) = (real(top.map_or(own, |t| mn(own, t))), real(own));
    let mut feed = rpm * z * fz;
    let max_feed = if max_feed0 > 0.0 { max_feed0 } else { 3000.0 };
    if feed > max_feed {
        feed = max_feed;
        limited = true;
    }
    let ap = mv("ap");
    let mut step_z = ap * d_eff * if conical { 0.5 } else { 1.0 } * rk_ap;
    if ty == "drill" {
        step_z = mx(0.5, d_eff * if ap >= 0.5 { 1.0 } else { 0.5 });
    }
    let flute_len = plus(tg("fluteLen"));
    if ty == "spotdrill" || ty == "reamer" {
        step_z = mx(0.5, flute_len);
    }
    if ty == "reamer" {
        rpm = mx(if min_rpm > 0.0 { min_rpm } else { 0.0 }, rpm * 0.5);
        feed *= 0.5;
    }
    if ty == "tslot" {
        // immer in einem Durchgang und auf voller Breite: halber Vorschub
        step_z = mx(0.5, flute_len);
        feed *= 0.5;
    }
    if ty == "threadmill" {
        feed *= if truthy(tg("threadSingle")) { 0.35 } else { 0.5 };
        let pitch = if truthy(tg("pitch")) { plus(tg("pitch")) } else { 1.0 };
        step_z = mx(0.2, pitch);
    }
    if flute_len > 0.0 && !conical {
        step_z = mn(step_z, flute_len);
    }
    step_z = mx(0.05, step_z);
    let plunge = if matches!(ty, "drill" | "spotdrill" | "reamer") { feed * 0.5 } else { feed * 0.3 };
    let r = |v: f64, s: f64| js_round(v / s) * s;
    let sz = js_round(step_z * 20.0) / 20.0;
    let mut out = json!({
        "rpm": r(rpm, 100.0), "feedrate": mx(10.0, r(feed, 10.0)), "plungeFeed": mx(20.0, r(plunge, 10.0)),
        "stepZ": if sz == 0.0 || sz.is_nan() { 0.05 } else { sz }, "fz": js_round(fz * 10000.0) / 10000.0, "limited": limited
    });
    // Der Vorschlag ist vorsichtig, die Warnung „zu viel Vorschub“ (calcops.rs) bleibt an der Grenze des Materials
    if fz < fz_hi {
        out["fzHi"] = json!(js_round(fz_hi * 10000.0) / 10000.0);
    }
    out
}

// =====================================================================
// Fräs-Profile und Werte an Formen (millProfiles.ts)
// =====================================================================

/// pos: Zahl > 0 in Grenzen, sonst None (nie raten)
fn pos(v: Option<&Value>, max: f64) -> Option<f64> {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(_)) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(x) => {
            let n = js_to_number(Some(x));
            if n.is_finite() && n > 0.0 {
                Some(mn(max, n))
            } else {
                None
            }
        }
    }
}
/// cleanId: `String(v ?? "")` …
fn clean_id(v: Option<&Value>) -> String {
    clean_id_str(&match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js_string(x),
    })
}

/// sanitizeProfile
pub fn sanitize_profile(x: &Value) -> Option<Value> {
    if !truthy(Some(x)) || !(x.is_object() || x.is_array()) {
        return None;
    }
    let g = |k: &str| x.get(k);
    let (feedrate, rpm, step_z) = (pos(g("feedrate"), 100000.0)?, pos(g("rpm"), 100000.0)?, pos(g("stepZ"), 100.0)?);
    let id = clean_id(g("id"));
    if id.is_empty() {
        return None;
    }
    let plunge = pos(g("plungeFeed"), 100000.0);
    let diameter = pos(g("diameter"), 1000.0);
    let tool_id = if g("toolId").is_some_and(|v| v.is_string()) { clean_id(g("toolId")) } else { String::new() };
    let raw_name = match g("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    };
    // .replace(/[\r\n\t]+/g, " ").trim().slice(0, 60) || "?"
    let mut spaced = String::new();
    let mut in_run = false;
    for c in raw_name.chars() {
        if matches!(c, '\r' | '\n' | '\t') {
            if !in_run {
                spaced.push(' ');
            }
            in_run = true;
        } else {
            spaced.push(c);
            in_run = false;
        }
    }
    let name = slice16(crate::gcodelint::js_trim(&spaced), 60);
    let mut p = Map::new();
    p.insert("id".into(), json!(id));
    p.insert("name".into(), json!(if name.is_empty() { "?".into() } else { name }));
    p.insert("feedrate".into(), json!(feedrate));
    p.insert("rpm".into(), json!(rpm));
    p.insert("stepZ".into(), json!(step_z));
    if let Some(v) = plunge {
        p.insert("plungeFeed".into(), json!(v));
    }
    if !tool_id.is_empty() {
        p.insert("toolId".into(), json!(tool_id));
    }
    if let Some(v) = diameter {
        p.insert("diameter".into(), json!(v));
    }
    Some(Value::Object(p))
}

/// sanitizeProfiles: höchstens 400 ansehen, 200 behalten, jede Kennung einmal
pub fn sanitize_profiles(list: &Value) -> Vec<Value> {
    let Some(a) = list.as_array() else { return Vec::new() };
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for x in a.iter().take(MAX_PROFILES * 2) {
        let Some(p) = sanitize_profile(x) else { continue };
        let id = p["id"].as_str().unwrap_or("").to_string();
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        out.push(p);
        if out.len() >= MAX_PROFILES {
            break;
        }
    }
    out
}

/// clampCut: Werte in die Grenzen von Maschine und Werkzeug
fn clamp_cut(v: &Value, tool: &Value, st: &Limits) -> (f64, f64, f64, f64, bool) {
    let (min_rpm, max_rpm0, max_feed0) = (Limits::n(&st.min_rpm), Limits::n(&st.max_rpm), Limits::n(&st.max_feed));
    let max_rpm = if max_rpm0 > 0.0 { max_rpm0 } else { 24000.0 };
    let max_feed = if max_feed0 > 0.0 { max_feed0 } else { 3000.0 };
    let mut limited = false;
    let mut rpm = plus(v.get("rpm"));
    if rpm > max_rpm {
        rpm = max_rpm;
        limited = true;
    }
    if min_rpm > 0.0 && rpm < min_rpm {
        rpm = min_rpm;
        limited = true;
    }
    let mut feedrate = plus(v.get("feedrate"));
    if feedrate > max_feed {
        feedrate = max_feed;
        limited = true;
    }
    let mut step_z = mx(0.05, plus(v.get("stepZ")));
    let ty = tool.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let conical = matches!(ty, "vbit" | "chamfer" | "countersink" | "roundover");
    let flute_len = plus(tool.get("fluteLen"));
    if flute_len > 0.0 && !conical && step_z > flute_len {
        step_z = flute_len;
        limited = true;
    }
    let vp = plus(v.get("plungeFeed"));
    let plunge = if truthy(v.get("plungeFeed")) && vp > 0.0 {
        if vp > max_feed {
            limited = true;
            max_feed
        } else {
            vp
        }
    } else {
        let k = if matches!(ty, "drill" | "spotdrill" | "reamer") { 0.5 } else { 0.3 };
        let share = mx(10.0, js_round((feedrate * k) / 10.0) * 10.0);
        let tp = plus(tool.get("plungeFeed"));
        if truthy(tool.get("plungeFeed")) && tp > 0.0 {
            mn(tp, share)
        } else {
            share
        }
    };
    (feedrate, rpm, step_z, plunge, limited)
}

/// makeCutData
pub fn make_cut_data(tool: &Value, v: &Value, label: Option<&Value>, src: Option<&Value>, st: &Limits) -> Value {
    let (feedrate, rpm, step_z, plunge, limited) = clamp_cut(v, tool, st);
    json!({ "toolId": tool.get("id").cloned().unwrap_or(Value::Null), "d": tool.get("diameter").cloned().unwrap_or(Value::Null),
        "label": slice16(&js_str(label), 60), "src": slice16(&js_str(src), 80),
        "feedrate": feedrate, "rpm": rpm, "stepZ": step_z, "plungeFeed": plunge, "limited": limited })
}

/// cleanCutData
pub fn clean_cut_data(x: &Value) -> Option<Value> {
    if !truthy(Some(x)) || !(x.is_object() || x.is_array()) || !x.get("toolId").is_some_and(|v| v.is_string()) {
        return None;
    }
    let g = |k: &str| x.get(k);
    let (feedrate, rpm, step_z, d) = (pos(g("feedrate"), 100000.0)?, pos(g("rpm"), 100000.0)?, pos(g("stepZ"), 100.0)?, pos(g("d"), 1000.0)?);
    let mut c = Map::new();
    c.insert("toolId".into(), g("toolId").cloned().unwrap());
    c.insert("d".into(), json!(d));
    c.insert("feedrate".into(), json!(feedrate));
    c.insert("rpm".into(), json!(rpm));
    c.insert("stepZ".into(), json!(step_z));
    if let Some(p) = pos(g("plungeFeed"), 100000.0) {
        c.insert("plungeFeed".into(), json!(p));
    }
    let label = match g("label") {
        None | Some(Value::Null) => "?".to_string(),
        Some(v) => js_string(v),
    };
    let src = match g("src") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    };
    c.insert("label".into(), json!(slice16(&label, 60)));
    c.insert("src".into(), json!(slice16(&src, 80)));
    Some(Value::Object(c))
}

/// resolveCut: Werte für den G-Code oder null (= Werkzeug-Werte)
pub fn resolve_cut(raw: &Value, tool: &Value, st: &Limits) -> Value {
    let Some(cd) = clean_cut_data(raw) else { return Value::Null };
    if !truthy(Some(tool)) {
        return Value::Null;
    }
    // cutDataFits: gleiche Kennung und gleicher Ø
    let fits = tool.get("id") == cd.get("toolId") && (plus(cd.get("d")) - plus(tool.get("diameter"))).abs() < 1e-3;
    if !fits {
        return Value::Null;
    }
    let (feedrate, rpm, step_z, plunge, _) = clamp_cut(&cd, tool, st);
    json!({ "feedrate": feedrate, "rpm": rpm, "stepZ": step_z, "plungeFeed": plunge, "label": cd["label"] })
}

/// profileFitsDiameter
pub fn profile_fits_diameter(p: &Value, diameter: f64) -> bool {
    !truthy(p.get("diameter")) || (plus(p.get("diameter")) - diameter).abs() < 1e-3
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "tools")]
    Tools { raw: Value },
    #[serde(rename = "materials")]
    Materials { data: Value },
    #[serde(rename = "calc")]
    Calc { tool: Value, materials: Vec<Value>, material: Value, st: Limits },
    #[serde(rename = "profiles")]
    Profiles { raw: Value },
    /// label/src roh: ein fehlendes Feld ist `undefined` (wird zu "undefined"), null zu "null"
    #[serde(rename = "make")]
    Make {
        tool: Value,
        v: Value,
        st: Limits,
        #[serde(flatten)]
        rest: Map<String, Value>,
    },
    #[serde(rename = "resolve")]
    Resolve { raw: Value, tool: Value, st: Limits },
    #[serde(rename = "fits")]
    Fits { profile: Value, diameter: f64 },
    /// Werte eines Materials von Hand geändert: x = neue Werte, d = bisherige (vc, fzK, fzMax, ap) für ungültige Felder
    #[serde(rename = "clean")]
    Clean { x: Value, d: [f64; 4] },
    #[serde(rename = "types")]
    Types,
    #[serde(rename = "defaultTools")]
    DefaultTools { names: [String; 2], ramp: f64 },
    #[serde(rename = "toolSet")]
    ToolSet { s: Value, materials: Vec<Value> },
    /// Schnittwerte einer Form prüfen (null = keine brauchbaren)
    #[serde(rename = "cleanCut")]
    CleanCut { x: Value },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Tools { raw } => json!(sanitize_tools(raw)),
        Job::Materials { data } => json!(load_materials(data)),
        Job::Calc { tool, materials, material, st } => calc_cut_data(tool, materials, material, st),
        Job::Profiles { raw } => json!(sanitize_profiles(raw)),
        Job::Make { tool, v, st, rest } => make_cut_data(tool, v, rest.get("label"), rest.get("src"), st),
        Job::Resolve { raw, tool, st } => resolve_cut(raw, tool, st),
        Job::Fits { profile, diameter } => json!(profile_fits_diameter(profile, *diameter)),
        Job::Clean { x, d } => {
            let v = clean_values(Some(x), *d);
            json!({ "vc": v[0], "fzK": v[1], "fzMax": v[2], "ap": v[3] })
        }
        Job::Types => type_defaults(),
        Job::DefaultTools { names, ramp } => json!(default_tools(names, *ramp)),
        Job::ToolSet { s, materials } => tool_settings(s, materials),
        Job::CleanCut { x } => json!(clean_cut_data(x)),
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
    fn stickout_is_kept_only_when_filled_in() {
        let t = |x: Value| sanitize_tool(&json!({ "id": "a", "name": "A", "type": "endmill", "diameter": 6, "stickout": x }));
        assert_eq!(t(json!(18.5))["stickout"], json!(18.5));
        assert_eq!(t(json!(9999))["stickout"], json!(300.0));
        for x in [json!(0), json!(-3), json!("x"), json!(null)] {
            assert!(t(x).get("stickout").is_none());
        }
        assert!(sanitize_tool(&json!({ "type": "dragknife", "stickout": 20 })).get("stickout").is_none());
    }

    #[test]
    fn clean_keeps_good_values_clamps_and_falls_back_to_the_old_ones() {
        let job = |x: Value| serde_json::from_value::<Job>(json!({ "op": "clean", "x": x, "d": [500.0, 0.02, 0.2, 0.6] })).unwrap();
        // gültig: bleibt; zu groß / zu klein: an die Grenze
        assert_eq!(run(&job(json!({ "vc": 700, "fzK": 0.03, "fzMax": 0.3, "ap": 1.2 }))), json!({ "vc": 700.0, "fzK": 0.03, "fzMax": 0.3, "ap": 1.2 }));
        assert_eq!(run(&job(json!({ "vc": 99999, "fzK": 0.0001, "fzMax": "5", "ap": 0.001 }))), json!({ "vc": 3000.0, "fzK": 0.0005, "fzMax": 1.0, "ap": 0.02 }));
        // keine Zahl, 0, negativ, fehlend: der bisherige Wert
        assert_eq!(run(&job(json!({ "vc": "x", "fzK": 0, "fzMax": -1 }))), json!({ "vc": 500.0, "fzK": 0.02, "fzMax": 0.2, "ap": 0.6 }));
        assert_eq!(run(&job(json!(null))), json!({ "vc": 500.0, "fzK": 0.02, "fzMax": 0.2, "ap": 0.6 }));
    }

    /// Höchstwerte des Anbieters: Holz und Kunststoff, nur Fräser mit runder Schneide, nur die Vorgabe des Programms
    #[test]
    fn thin_cutters_stay_below_the_supplier_table() {
        let st = |rigid: &str| Limits { min_rpm: json!(0), max_rpm: json!(24000), max_feed: json!(100000), rigid: json!(rigid) };
        let mats = load_materials(&Value::Null);
        let t = |ty: &str, d: f64, z: u32| json!({ "type": ty, "diameter": d, "tipDia": 0, "flutes": z, "fluteLen": 20 });
        let fz = |t: &Value, m: &[Value], id: &str, r: &str| calc_cut_data(t, m, &json!(id), &st(r))["fz"].as_f64().unwrap();
        // von Hand aus der Tabelle: Ø 3 Weichholz 0,032 (vorher 0,075), 3,175 wie 3, Hartholz Ø 6 0,062 (vorher 0,108)
        assert_eq!(fz(&t("endmill", 3.0, 2), &mats, "softwood", "normal"), 0.032);
        assert_eq!(fz(&t("endmill", 3.175, 2), &mats, "mdf", "normal"), 0.032);
        assert_eq!(fz(&t("ball", 6.0, 2), &mats, "hardwood", "normal"), 0.062);
        // Kunststoff: Einschneider und Mehrschneider haben eigene Tabellen
        assert_eq!((fz(&t("endmill", 3.0, 1), &mats, "pom", "normal"), fz(&t("endmill", 3.0, 2), &mats, "pom", "normal")), (0.03, 0.025));
        // unter 1 mm im gleichen Verhältnis, über 12 mm greift wieder die Vorgabe des Materials
        assert_eq!((fz(&t("endmill", 0.5, 2), &mats, "softwood", "normal"), fz(&t("endmill", 16.0, 2), &mats, "softwood", "normal")), (0.008, 0.25));
        // wenig steife Maschine: noch weniger
        assert_eq!(fz(&t("endmill", 6.0, 2), &mats, "softwood", "weak"), 0.0568);
        // Drehzahl und Zustellung bleiben, der Vorschub ist Drehzahl × Schneiden × Zahnvorschub
        let c = calc_cut_data(&t("endmill", 3.0, 1), &mats, &json!("softwood"), &st("normal"));
        assert_eq!((c["rpm"].as_f64(), c["feedrate"].as_f64(), c["stepZ"].as_f64()), (Some(24000.0), Some(770.0), Some(3.0)));
        // ein dickerer Fräser bekommt nie weniger
        for id in ["softwood", "hardwood", "mdf", "plywood", "acrylic", "softplastic", "pom", "hdpe"] {
            for z in [1, 2] {
                let l: Vec<f64> = (2..80).map(|i| fz(&t("endmill", i as f64 * 0.25, z), &mats, id, "normal")).collect();
                assert!(l.windows(2).all(|w| w[0] <= w[1]), "{id} {z}: {l:?}");
            }
        }
        // die Warnung „zu viel“ kennt weiter die Grenze des Materials; ohne Begrenzung fehlt das Feld
        assert_eq!(calc_cut_data(&t("endmill", 3.0, 2), &mats, &json!("softwood"), &st("normal"))["fzHi"], json!(0.075));
        assert!(calc_cut_data(&t("endmill", 3.0, 2), &mats, &json!("alu"), &st("normal")).get("fzHi").is_none());
        // T-Nut: Zahnvorschub nach dem Hals (4,8), Drehzahl nach dem Kopf, halber Vorschub, in einem Zug
        let k = json!({ "id": "k", "name": "K", "type": "tslot", "diameter": 9.5, "neckDia": 4.8, "headH": 4.5, "fluteLen": 11, "flutes": 2, "toolMat": "carbide" });
        let (slot, thin, wide) = (calc_cut_data(&k, &mats, &json!("softwood"), &st("normal")), calc_with(&t("endmill", 4.8, 2), &mats, &json!("softwood"), &st("normal"), false), calc_cut_data(&t("endmill", 9.5, 2), &mats, &json!("softwood"), &st("normal")));
        assert_eq!((slot["fz"].clone(), slot["rpm"].clone(), slot["stepZ"].clone()), (thin["fz"].clone(), wide["rpm"].clone(), json!(11.0)));
        let feed = slot["rpm"].as_f64().unwrap() * 2.0 * slot["fz"].as_f64().unwrap() * 0.5;
        assert!((slot["feedrate"].as_f64().unwrap() - feed).abs() < 60.0, "{slot} {feed}");
        // unverändert: andere Arten, andere Materialien, eigene Werte
        let old = |t: &Value, m: &[Value], id: &str| calc_with(t, m, &json!(id), &st("normal"), false)["fz"].as_f64().unwrap();
        for ty in ["vbit", "chamfer", "drill", "facemill", "threadmill", "roundover"] {
            assert_eq!(fz(&t(ty, 6.0, 2), &mats, "softwood", "normal"), old(&t(ty, 6.0, 2), &mats, "softwood"), "{ty}");
        }
        for id in ["foam", "pcb", "alu", "brass", "copper", "steel", "stainless", "composite"] {
            assert_eq!(fz(&t("endmill", 3.0, 2), &mats, id, "normal"), old(&t("endmill", 3.0, 2), &mats, id), "{id}");
        }
        let own = load_materials(&json!({ "edits": { "softwood": { "vc": 600, "fzK": 0.03, "fzMax": 0.25, "ap": 1 }, "mdf": { "vc": 300, "fzK": 0.022, "fzMax": 0.22, "ap": 1 } },
            "custom": [{ "id": "c_1", "name": "Oak", "vc": 500, "fzK": 0.02, "fzMax": 0.2, "ap": 0.5 }] }));
        assert_eq!((fz(&t("endmill", 3.0, 2), &own, "softwood", "normal"), fz(&t("endmill", 3.0, 2), &own, "c_1", "normal")), (0.09, 0.06));
        // nur die Schnittgeschwindigkeit geändert: der Zahnvorschub ist noch die Vorgabe, also begrenzt
        assert_eq!(fz(&t("endmill", 3.0, 2), &own, "mdf", "normal"), 0.032);
    }

    #[test]
    fn same_cut_data_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/cutdata-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 50, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            // Rechner: genau die alte Rechnung, und mit den Höchstwerten des Anbieters nie mehr Vorschub als sie
            let got = match &job {
                Job::Calc { tool, materials, material, st } => {
                    let (old, new) = (calc_with(tool, materials, material, st, false), run(&job));
                    let n = |v: &Value, k: &str| v[k].as_f64().unwrap();
                    assert!(["feedrate", "plungeFeed", "fz"].iter().all(|k| n(&new, k) <= n(&old, k)), "{}: {new} / {old}", c.name);
                    assert!(["rpm", "stepZ"].iter().all(|k| new[k] == old[k]), "{}: {new} / {old}", c.name);
                    old
                }
                _ => run(&job),
            };
            if let Some(d) = exact_diff(&got, &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
