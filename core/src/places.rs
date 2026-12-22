//! FESTE SPANNPLÄTZE – Zwilling von `src/places.ts`: gespeicherte Plätze prüfen (cleanPlace/cleanPlaces), Ecke des
//! Rohteils, X/Y-Nullpunkt aus Platz und Rohteil, umgekehrt die feste Ecke aus einem Nullpunkt, der Text des
//! G10-L20-Befehls, die Abweichung vom gewünschten Nullpunkt, die Backen des Schraubstocks und warum der Nullpunkt gerade
//! nicht gesetzt werden darf.
//!
//! Nur Vergleich beim Laden/Speichern der Liste und beim Anzeigen im Spannplatz-Fenster (placesStore.ts, placesPanel.ts);
//! gesendet wird weiter der Befehl, den das Fenster schreibt. Rust schickt nichts an die Maschine.
//! Fälle: `tests/fixtures/places-cases.json.gz`.

use crate::gcodelint::js_trim;
use crate::jsmath::to_fixed;
use serde::Deserialize;
use serde_json::{json, Map, Value};

pub const MAX_PLACES: usize = 40;
const MAX_PLACE_NAME: usize = 40;
const MODES: [&str; 3] = ["mill", "laser", "plasma"];
const CORNERS: [&str; 4] = ["tl", "tr", "bl", "br"];
const WCS_LIST: [&str; 6] = ["G54", "G55", "G56", "G57", "G58", "G59"];

/// `typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi ? v : d`
fn num(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match v.and_then(|x| x.as_f64()) {
        Some(x) if x.is_finite() && x >= lo && x <= hi => x,
        _ => d,
    }
}

/// `s.slice(0, n)` in UTF-16-Einheiten (ein Zeichen, das über die Grenze reicht, fällt ganz weg – das Fenster ließe dort
/// eine halbe Ersatz-Hälfte stehen, die JSON nicht sauber darstellen kann)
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

fn str_in(v: Option<&Value>, list: &[&str]) -> Option<String> {
    v.and_then(|x| x.as_str()).filter(|x| list.contains(x)).map(str::to_string)
}

/// cleanPlace: ein Eintrag aus dem Speicher, None = unbrauchbar
pub fn clean_place(raw: &Value) -> Option<Value> {
    let o = raw.as_object()?;
    let name = match o.get("name") {
        Some(Value::String(s)) => {
            let spaced: String = s.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }).collect();
            slice16(js_trim(&spaced), MAX_PLACE_NAME)
        }
        _ => String::new(),
    };
    let x = num(o.get("x"), -20000.0, 20000.0, f64::NAN);
    let y = num(o.get("y"), -20000.0, 20000.0, f64::NAN);
    let mode = str_in(o.get("mode"), &MODES);
    let corner = str_in(o.get("corner"), &CORNERS);
    if name.is_empty() || mode.is_none() || !x.is_finite() || !y.is_finite() || corner.is_none() {
        return None;
    }
    let id = o.get("id").and_then(|v| v.as_str()).filter(|s| (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))?;
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("name".into(), json!(name));
    m.insert("mode".into(), json!(mode));
    m.insert("x".into(), json!(x));
    m.insert("y".into(), json!(y));
    m.insert("corner".into(), json!(corner));
    m.insert("machine".into(), json!(o.get("machine").and_then(|v| v.as_str()).map(|s| slice16(s, 200)).unwrap_or_default()));
    m.insert("wcs".into(), json!(str_in(o.get("wcs"), &WCS_LIST).unwrap_or_default()));
    m.insert("kind".into(), json!(if o.get("kind").and_then(|v| v.as_str()) == Some("vise") { "vise" } else { "stop" }));
    m.insert("clamp".into(), json!(if o.get("clamp").and_then(|v| v.as_str()) == Some("x") { "x" } else { "y" }));
    m.insert("jawW".into(), json!(num(o.get("jawW"), 1.0, 2000.0, 100.0)));
    m.insert("jawD".into(), json!(num(o.get("jawD"), 1.0, 500.0, 20.0)));
    m.insert("jawOff".into(), json!(num(o.get("jawOff"), -1000.0, 1000.0, 0.0)));
    m.insert("jawZ".into(), json!(num(o.get("jawZ"), -500.0, 500.0, -5.0)));
    Some(Value::Object(m))
}

/// cleanPlaces: höchstens 40, jede Kennung einmal (die erste gewinnt)
pub fn clean_places(raw: &Value) -> Vec<Value> {
    let Some(list) = raw.as_array() else { return Vec::new() };
    let mut out: Vec<Value> = Vec::new();
    for r in list {
        if let Some(p) = clean_place(r) {
            if !out.iter().any(|o| o["id"] == p["id"]) {
                out.push(p);
            }
        }
        if out.len() >= MAX_PLACES {
            break;
        }
    }
    out
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct XY {
    pub x: f64,
    pub y: f64,
}
/// die Teile eines Platzes, die die Rechnung braucht
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub corner: String,
    pub kind: String,
    pub clamp: String,
    pub jaw_w: f64,
    pub jaw_d: f64,
    pub jaw_off: f64,
}

fn ch(s: &str, i: usize) -> char {
    s.chars().nth(i).unwrap_or('\0')
}

/// cornerPoint
pub fn corner_point(s: &Rect, c: &str) -> XY {
    XY { x: if ch(c, 1) == 'r' { s.x + s.w } else { s.x }, y: if ch(c, 0) == 't' { s.y + s.h } else { s.y } }
}
/// zeroFor: wo der X/Y-Nullpunkt der Zeichnung in Maschinen-Koordinaten liegen muss
pub fn zero_for(p: &Place, s: &Rect) -> XY {
    let c = corner_point(s, &p.corner);
    XY { x: p.x - c.x, y: p.y - c.y }
}
/// placeFromZero
pub fn place_from_zero(zero: &XY, s: &Rect, c: &str) -> XY {
    let q = corner_point(s, c);
    XY { x: zero.x + q.x, y: zero.y + q.y }
}
/// zeroCommandFor: der Text des Befehls (nur X/Y)
pub fn zero_command_for(mpos: &XY, zero: &XY) -> String {
    let f = |v: f64| to_fixed(if v.abs() < 0.0005 { 0.0 } else { v }, 3);
    format!("G10 L20 P0 X{} Y{}", f(mpos.x - zero.x), f(mpos.y - zero.y))
}
/// zeroOffset
pub fn zero_offset(current: &XY, want: &XY, tol: f64) -> Value {
    let (dx, dy) = (current.x - want.x, current.y - want.y);
    json!({ "ok": dx.abs() <= tol && dy.abs() <= tol, "dx": dx, "dy": dy })
}
fn rect_json(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "x": x, "y": y, "w": w, "h": h })
}
/// jaws: feste Backe auf der Seite der festen Ecke, bewegliche gegenüber (nur Schraubstock)
pub fn jaws(p: &Place, s: &Rect) -> Value {
    if p.kind != "vise" {
        return Value::Null;
    }
    if p.clamp == "y" {
        let x = if ch(&p.corner, 1) == 'l' { s.x - p.jaw_off } else { s.x + s.w + p.jaw_off - p.jaw_w };
        let top = rect_json(x, s.y + s.h, p.jaw_w, p.jaw_d);
        let bottom = rect_json(x, s.y - p.jaw_d, p.jaw_w, p.jaw_d);
        return if ch(&p.corner, 0) == 't' { json!({ "fixed": top, "moving": bottom }) } else { json!({ "fixed": bottom, "moving": top }) };
    }
    let y = if ch(&p.corner, 0) == 'b' { s.y - p.jaw_off } else { s.y + s.h + p.jaw_off - p.jaw_w };
    let left = rect_json(s.x - p.jaw_d, y, p.jaw_d, p.jaw_w);
    let right = rect_json(s.x + s.w, y, p.jaw_d, p.jaw_w);
    if ch(&p.corner, 1) == 'l' {
        json!({ "fixed": left, "moving": right })
    } else {
        json!({ "fixed": right, "moving": left })
    }
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct BlockIn {
    pub connected: bool,
    pub grbl: bool,
    pub rotary: bool,
    pub back: bool,
    pub locked: bool,
    pub homed: bool,
    pub inches: bool,
}
/// zeroBlocked: Grund, warum der Nullpunkt nicht gesetzt werden darf ("" = darf)
pub fn zero_blocked(o: &BlockIn) -> &'static str {
    if !o.connected {
        "connect"
    } else if !o.grbl {
        "grbl"
    } else if o.rotary {
        "rotary"
    } else if o.back {
        "back"
    } else if o.locked {
        "busy"
    } else if !o.homed {
        "home"
    } else if o.inches {
        "inch"
    } else {
        ""
    }
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    /// gespeicherte Liste prüfen
    #[serde(rename = "clean")]
    Clean { raw: Value },
    /// Rechnung für einen Platz, ein Rohteil, den jetzigen Nullpunkt und die Maschinen-Stelle
    #[serde(rename = "calc")]
    Calc { place: Place, stock: Rect, current: XY, mpos: XY, block: BlockIn },
    /// zum Zeichnen: feste Ecke, Nullpunkt und Backen eines Platzes auf einem Rohteil
    #[serde(rename = "view")]
    View { place: Place, stock: Rect },
    /// Grund, warum der Nullpunkt nicht gesetzt werden darf ("" = darf)
    #[serde(rename = "blocked")]
    Blocked { block: BlockIn },
    /// aus einem schon gesetzten Nullpunkt die Stelle einer Ecke (Maschinen-Koordinaten)
    #[serde(rename = "fromZero")]
    FromZero { zero: XY, stock: Rect, corner: String },
}

fn xy(p: XY) -> Value {
    json!({ "x": p.x, "y": p.y })
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Clean { raw } => json!(clean_places(raw)),
        Job::Calc { place, stock, current, mpos, block } => {
            let zero = zero_for(place, stock);
            json!({
                "corners": CORNERS.iter().map(|c| xy(corner_point(stock, c))).collect::<Vec<_>>(),
                "zero": xy(zero),
                "back": CORNERS.iter().map(|c| xy(place_from_zero(current, stock, c))).collect::<Vec<_>>(),
                "command": zero_command_for(mpos, &zero),
                "offset": zero_offset(current, &zero, 0.02),
                "jaws": jaws(place, stock),
                "blocked": zero_blocked(block),
            })
        }
        Job::View { place, stock } => json!({
            "corner": xy(corner_point(stock, &place.corner)),
            "zero": xy(zero_for(place, stock)),
            "jaws": jaws(place, stock),
        }),
        Job::Blocked { block } => json!(zero_blocked(block)),
        Job::FromZero { zero, stock, corner } => xy(place_from_zero(zero, stock, corner)),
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
    fn view_blocked_and_from_zero_agree_with_calc() {
        let place = json!({ "x": -300.0, "y": -100.0, "corner": "tl", "kind": "vise", "clamp": "y", "jawW": 100.0, "jawD": 20.0, "jawOff": 5.0 });
        let stock = json!({ "x": 0.0, "y": 0.0, "w": 80.0, "h": 50.0 });
        let block = json!({ "connected": true, "grbl": true, "rotary": false, "back": false, "locked": false, "homed": false, "inches": false });
        let job = |v: Value| run(&serde_json::from_value::<Job>(v).unwrap());
        let calc = job(json!({ "op": "calc", "place": place, "stock": stock, "current": { "x": -1.0, "y": 2.0 }, "mpos": { "x": 0.0, "y": 0.0 }, "block": block }));
        let view = job(json!({ "op": "view", "place": place, "stock": stock }));
        assert_eq!(view["zero"], calc["zero"]);
        assert_eq!(view["jaws"], calc["jaws"]);
        assert_eq!(view["corner"], calc["corners"][0]);
        assert_eq!(view["zero"], json!({ "x": -300.0, "y": -150.0 }));
        assert_eq!(job(json!({ "op": "blocked", "block": block })), json!("home"));
        for (i, c) in CORNERS.iter().enumerate() {
            let b = job(json!({ "op": "fromZero", "zero": { "x": -1.0, "y": 2.0 }, "stock": stock, "corner": c }));
            assert_eq!(b, calc["back"][i]);
        }
    }

    #[test]
    fn same_places_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/places-cases.json.gz")).unwrap();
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
