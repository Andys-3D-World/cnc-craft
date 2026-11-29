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

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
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
