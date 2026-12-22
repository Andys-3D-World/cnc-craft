//! FAHREN MIT GAMEPAD UND GEDRÜCKT HALTEN – Zwilling von `src/gamepadLogic.ts` und `src/holdJogLogic.ts`: Einstellungen
//! säubern, Knöpfe belegen, Totzone, Geschwindigkeit, Grenzen der Maschine und des Betts, die kurzen `$J=`-Schritte, und
//! die Regeln, wann gefahren, angehalten oder der Abbruch wiederholt wird.
//!
//! SICHERHEIT: nur Vergleich, und nie während gefahren wird. Das Fenster merkt sich während der Fahrt höchstens einen
//! Aufruf je Rechnung alle 2 s und schickt sie erst zum Vergleich, wenn die Maschine wieder steht (jogRulesRust.ts).
//! Gefahren wird immer mit den Schritten des Fensters; Rust schickt nichts an die Maschine. Loslassen, Abbruch (0x85) und
//! Stopp laufen ganz ohne diesen Vergleich. Fälle: `tests/fixtures/jogrules-cases.json.gz`.

use crate::cameraoffset::clamp_jog;
use crate::gcodelint::js_space;
use crate::gcodesim::{hypot2, hypot3, mn, mx, to_int32};
use crate::heightmap::fixed;
use crate::jsmath::{js_num, js_round};
use crate::softlimits::axis_range;
use crate::twosided::js_to_number;
use serde_json::{json, Map, Value};

pub const STEP_S: f64 = 0.1;
pub const SETTLE_MS: f64 = 150.0;
pub const SPEED_LEVELS: [f64; 4] = [0.1, 0.25, 0.5, 1.0];
pub const DEFAULT_LEVEL: usize = 1;
pub const ACTIONS: [&str; 9] = ["startPause", "stop", "home", "zeroXY", "zeroZ", "speedUp", "speedDown", "zUp", "zDown"];
pub const BUTTON_NAMES: [&str; 17] = ["A / ✕", "B / ○", "X / □", "Y / △", "LB / L1", "RB / R1", "LT / L2", "RT / R2", "Back / Share", "Start / Options", "LS / L3", "RS / R3", "↑", "↓", "←", "→", "Home"];
pub const BUTTON_COUNT: f64 = 20.0;
pub const TRAVEL_MARGIN: f64 = 0.2;
pub const Z_FALLBACK_MAX: f64 = 600.0;
pub const LEVELS: [&str; 3] = ["slow", "medium", "fast"];
pub const FEED_MIN: f64 = 50.0;
pub const FEED_MAX: f64 = 5000.0;

/// JavaScript-Wahrheit
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `x && typeof x === "object"` (auch Felder)
fn is_object_like(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_)) | Some(Value::Array(_)))
}
/// Feld eines Objekts (Felder haben keine benannten Felder)
fn prop<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(|x| x.as_object()).and_then(|o| o.get(k))
}
/// Zahl aus JSON; null steht für eine Zahl, die das Fenster nicht schicken konnte (NaN/±Unendlich)
fn nf(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        None | Some(Value::Null) => f64::NAN,
        x => js_to_number(x),
    }
}
fn arr(v: Option<&Value>) -> Vec<Value> {
    v.and_then(|x| x.as_array()).cloned().unwrap_or_default()
}
/// a[i] als Zahl wie in JavaScript (fehlt = undefined = NaN)
fn at(a: &[Value], i: usize) -> f64 {
    nf(a.get(i))
}
fn r3(v: f64) -> f64 {
    fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN)
}

// ---------------- Gamepad: Einstellungen ----------------

pub fn button_label(i: f64) -> String {
    let name = if i >= 0.0 && i.fract() == 0.0 { BUTTON_NAMES.get(i as usize) } else { None };
    match name {
        Some(n) => format!("{} · {n}", js_num(i)),
        None => js_num(i),
    }
}

pub fn default_config() -> Value {
    json!({
        "enabled": false, "deadman": 4, "deadzone": 0.15, "maxFeed": 2000, "maxFeedZ": 500,
        "buttons": { "startPause": 9, "stop": 1, "home": 3, "zeroXY": 2, "zeroZ": 0, "speedUp": 12, "speedDown": 13, "zUp": -1, "zDown": -1 }
    })
}

/// num(v, def, min, max) in gamepadLogic.ts
fn num_in(v: Option<&Value>, def: f64, min: f64, max: f64) -> f64 {
    let n = js_to_number(v);
    if matches!(v, Some(Value::Null)) || matches!(v, Some(Value::String(s)) if s.is_empty()) || !n.is_finite() {
        def
    } else {
        mn(max, mx(min, n))
    }
}
fn button_nr(v: Option<&Value>, def: f64, min: f64) -> f64 {
    let n = js_to_number(v);
    if matches!(v, Some(Value::Null)) || matches!(v, Some(Value::String(s)) if s.is_empty()) || !(n.is_finite() && n.fract() == 0.0) || n < min || n >= BUTTON_COUNT {
        def
    } else {
        n
    }
}

pub fn normalize_config(raw: Option<&Value>) -> Value {
    let def = default_config();
    let r = if is_object_like(raw) { raw } else { None };
    let b = prop(r, "buttons").filter(|x| is_object_like(Some(x)));
    let mut cfg = json!({
        "enabled": prop(r, "enabled") == Some(&Value::Bool(true)),
        "deadman": button_nr(prop(r, "deadman"), 4.0, 0.0),
        "deadzone": num_in(prop(r, "deadzone"), 0.15, 0.05, 0.5),
        "maxFeed": num_in(prop(r, "maxFeed"), 2000.0, 10.0, 50000.0),
        "maxFeedZ": num_in(prop(r, "maxFeedZ"), 500.0, 10.0, 50000.0),
        "buttons": def["buttons"].clone(),
    });
    // der Reihe nach über assignButton: keine Doppelbelegung, auch nicht aus einer von Hand geänderten Datei
    for a in ACTIONS {
        cfg["buttons"][a] = json!(-1);
    }
    for a in ACTIONS {
        let d = def["buttons"][a].as_f64().unwrap_or(-1.0);
        let btn = button_nr(prop(b, a), d, -1.0);
        let next = assign_button(&cfg, a, btn);
        cfg["buttons"] = next["buttons"].clone();
    }
    cfg
}

/// assignButton: ein Knopf hat nur eine Aufgabe; der Totmann-Knopf bleibt belegt
pub fn assign_button(cfg: &Value, target: &str, btn: f64) -> Value {
    let mut out = match cfg {
        Value::Object(o) => o.clone(),
        _ => Map::new(),
    };
    let mut buttons = match cfg.get("buttons") {
        Some(Value::Object(o)) => o.clone(),
        _ => Map::new(),
    };
    let same = |v: Option<&Value>, b: f64| v.and_then(|x| x.as_f64()) == Some(b);
    if target == "deadman" {
        if btn < 0.0 {
            out.insert("buttons".into(), Value::Object(buttons));
            return Value::Object(out);
        }
        out.insert("deadman".into(), json!(btn));
    } else {
        if same(cfg.get("deadman"), btn) {
            buttons.insert(target.into(), json!(-1));
            out.insert("buttons".into(), Value::Object(buttons));
            return Value::Object(out);
        }
        buttons.insert(target.into(), json!(btn));
    }
    if btn >= 0.0 {
        for a in ACTIONS {
            if a != target && same(buttons.get(a), btn) {
                buttons.insert(a.into(), json!(-1));
            }
        }
    }
    out.insert("buttons".into(), Value::Object(buttons));
    Value::Object(out)
}

// ---------------- Gamepad: Stick und Schritte ----------------

pub fn stick_value(v: f64, deadzone: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let a = v.abs();
    if a <= deadzone {
        return 0.0;
    }
    let x = mn(1.0, (a - deadzone) / (1.0 - deadzone));
    // Math.sign
    let s = if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { v };
    s * x * x
}

pub fn update_armed(armed: &[Value], values: &[Value], deadman: bool) -> Vec<bool> {
    values.iter().enumerate().map(|(i, v)| deadman && (armed.get(i) == Some(&Value::Bool(true)) || nf(Some(v)) == 0.0)).collect()
}

pub fn velocity(stick: &[Value], max_feed: f64, max_feed_z: f64, level: f64) -> Vec<f64> {
    let f = if level >= 0.0 && level.fract() == 0.0 { SPEED_LEVELS.get(level as usize).copied() } else { None }.unwrap_or(SPEED_LEVELS[DEFAULT_LEVEL]);
    let (s0, s1, s2) = (at(stick, 0), at(stick, 1), at(stick, 2));
    let xy = hypot2(s0, s1);
    let k = if xy > 1.0 { 1.0 / xy } else { 1.0 };
    vec![s0 * k * max_feed * f, s1 * k * max_feed * f, s2 * max_feed_z * f]
}

/// limitToMachine: alle Achsen gleich kürzen, so dass keine schneller als $110–$112 fährt
pub fn limit_to_machine(v: &[f64], caps: &[Value]) -> Vec<f64> {
    let mut k: f64 = 1.0;
    for (i, &s) in v.iter().enumerate() {
        let c = caps.get(i);
        let cv = nf(c);
        if s != 0.0 && !s.is_nan() && truthy(c) && cv > 0.0 && s.abs() > cv {
            k = mn(k, cv / s.abs());
        }
    }
    if k < 1.0 {
        v.iter().map(|s| s * k).collect()
    } else {
        v.to_vec()
    }
}

pub fn lookahead(feed: f64, accel: Option<f64>) -> f64 {
    let a = match accel {
        Some(a) if a != 0.0 && !a.is_nan() && a > 0.0 => a,
        _ => return 0.3,
    };
    let v = feed / 60.0;
    mn(1.0, mx(0.2, v / (2.0 * a) + 0.1))
}

/// Achsen-Text der Schritte, F aus dem (evtl. gekürzten) Weg
fn step_line(delta: &[f64], dt: f64) -> (String, f64) {
    let axes: Vec<String> = delta
        .iter()
        .enumerate()
        .filter(|(_, d)| **d != 0.0 && !d.is_nan())
        .map(|(i, d)| format!("{}{}", ["X", "Y", "Z"].get(i).copied().unwrap_or("undefined"), fixed(*d, 3)))
        .collect();
    let g = |i: usize| delta.get(i).copied().unwrap_or(f64::NAN);
    let feed = mx(1.0, js_round(hypot3(g(0), g(1), g(2)) / dt * 60.0));
    (if axes.is_empty() { String::new() } else { format!("$J=G21 G91 {} F{}", axes.join(" "), js_num(feed)) }, feed)
}

pub fn plan_step(v: &[Value], from: &[Value], bed_w: f64, bed_h: f64, dt: f64) -> Value {
    let want: Vec<f64> = v.iter().map(|s| r3(nf(Some(s)) / 60.0 * dt)).collect();
    let fromv: Vec<f64> = from.iter().map(|p| nf(Some(p))).collect();
    let (delta, clamped) = clamp_jog(&fromv, &want, bed_w, bed_h);
    let end: Vec<f64> = fromv.iter().enumerate().map(|(i, p)| p + delta.get(i).copied().unwrap_or(f64::NAN)).collect();
    let (line, feed) = step_line(&delta, dt);
    json!({ "line": line, "delta": delta, "end": end, "feed": feed, "clamped": clamped })
}

// ---------------- Gamepad: Regeln ----------------

fn s_of<'a>(c: &'a Value, k: &str) -> Option<&'a str> {
    c.get(k).and_then(|x| x.as_str())
}

pub fn block_reason(c: &Value) -> Option<&'static str> {
    let t = |k: &str| truthy(c.get(k));
    let state = s_of(c, "state");
    if !t("connected") {
        return Some("notConnected");
    }
    if s_of(c, "protocol") != Some("grbl") {
        return Some("protocol");
    }
    if state == Some("Alarm") {
        return Some("alarm");
    }
    if t("jobActive") {
        return Some("job");
    }
    if t("busy") {
        return Some("busy");
    }
    if t("dialog") {
        return Some("dialog");
    }
    if !t("focused") {
        return Some("focus");
    }
    if state != Some("Idle") && state != Some("Jog") {
        return Some("state");
    }
    None
}

pub fn is_driving(c: &Value, deadman: bool, stick: &[Value]) -> bool {
    deadman && block_reason(c).is_none() && stick.iter().any(|v| nf(Some(v)) != 0.0)
}

pub fn can_start_drive(state: &str, now: f64, cancel_at: f64) -> bool {
    state == "Idle" && now - cancel_at >= SETTLE_MS
}

pub fn resolve_action(a: &str, c: &Value, deadman: bool) -> Option<String> {
    if a == "speedUp" || a == "speedDown" {
        return Some(a.into());
    }
    if a == "zUp" || a == "zDown" {
        return None;
    }
    let t = |k: &str| truthy(c.get(k));
    if !t("connected") {
        return None;
    }
    if a == "stop" {
        return Some("hold".into());
    }
    let state = s_of(c, "state");
    if a == "startPause" {
        if t("jobActive") && !t("jobPaused") {
            return Some("pause".into());
        }
        let no_other = deadman && !t("busy") && !t("dialog") && t("focused") && state != Some("Alarm");
        if t("jobActive") {
            return no_other.then(|| "resume".into());
        }
        if state == Some("Hold") {
            return no_other.then(|| "resume".into());
        }
        return (no_other && state == Some("Idle") && t("jobLoaded")).then(|| "start".into());
    }
    if !deadman || state != Some("Idle") || block_reason(c).is_some() {
        return None;
    }
    Some(a.into())
}

// ---------------- Gedrückt halten: Einstellungen ----------------

pub fn default_prefs() -> Value {
    json!({ "hold": false, "level": "medium", "feeds": { "slow": 200, "medium": 1000, "fast": 3000 } })
}

/// feedOf: Zahl auf 50 … 5000 mm/min, sonst der Vorgabewert (so wie er ist)
fn feed_of(v: Option<&Value>, def: Option<&Value>) -> Option<Value> {
    let n = js_to_number(v);
    if matches!(v, Some(Value::Null) | Some(Value::Bool(_))) || matches!(v, Some(Value::String(s)) if s.is_empty()) || !n.is_finite() {
        def.cloned()
    } else {
        Some(json!(js_round(mn(FEED_MAX, mx(FEED_MIN, n)))))
    }
}

pub fn normalize_prefs(raw: Option<&Value>) -> Value {
    let r = if is_object_like(raw) { raw } else { None };
    let f = prop(r, "feeds").filter(|x| is_object_like(Some(x)));
    let level = match prop(r, "level") {
        Some(Value::String(s)) if LEVELS.contains(&s.as_str()) => s.clone(),
        _ => "medium".into(),
    };
    json!({
        "hold": prop(r, "hold") == Some(&Value::Bool(true)),
        "level": level,
        "feeds": {
            "slow": feed_of(prop(f, "slow"), Some(&json!(200))),
            "medium": feed_of(prop(f, "medium"), Some(&json!(1000))),
            "fast": feed_of(prop(f, "fast"), Some(&json!(3000))),
        }
    })
}

/// setLevelFeed: der Schieberegler gehört zur gewählten Stufe
pub fn set_level_feed(p: &Value, feed: Option<&Value>) -> Value {
    let mut out = p.as_object().cloned().unwrap_or_default();
    let mut feeds = p.get("feeds").and_then(|x| x.as_object()).cloned().unwrap_or_default();
    let key = match p.get("level") {
        Some(Value::String(s)) => s.clone(),
        Some(x) => crate::twosided::js_string(x),
        None => "undefined".into(),
    };
    let v = feed_of(feed, feeds.get(&key));
    match v {
        // undefined fällt in JSON weg
        Some(v) => {
            feeds.insert(key, v);
        }
        None => {
            feeds.shift_remove(&key);
        }
    }
    out.insert("feeds".into(), Value::Object(feeds));
    Value::Object(out)
}

pub fn hold_supported(protocol: &str, firmware: &str) -> bool {
    protocol == "grbl" && firmware != "Marlin" && firmware != "Smoothieware"
}

fn state_head(c: &Value) -> String {
    let s = c.get("state").and_then(|x| x.as_str()).unwrap_or("");
    s.split(':').next().unwrap_or("").to_string()
}

pub fn hold_block(c: &Value) -> Option<&'static str> {
    let t = |k: &str| truthy(c.get(k));
    if !t("connected") {
        return Some("notConnected");
    }
    if !hold_supported(s_of(c, "protocol").unwrap_or("\u{0}undefined"), s_of(c, "firmware").unwrap_or("\u{0}undefined")) {
        return Some("protocol");
    }
    let s = state_head(c);
    if s == "Alarm" {
        return Some("alarm");
    }
    if t("jobActive") {
        return Some("job");
    }
    if t("busy") {
        return Some("busy");
    }
    if t("dialog") {
        return Some("dialog");
    }
    if !t("focused") {
        return Some("focus");
    }
    if s != "Idle" && s != "Jog" {
        return Some("state");
    }
    None
}

pub fn hold_action(held: bool, block: bool, driving: bool, state: &str, now: f64, cancel_at: f64) -> &'static str {
    if !held || block {
        return if driving { "stop" } else { "idle" };
    }
    if driving {
        return "drive";
    }
    if state == "Idle" && now - cancel_at >= SETTLE_MS {
        "start"
    } else {
        "wait"
    }
}

pub fn should_retry_cancel(o: &Value) -> bool {
    let t = |k: &str| truthy(o.get(k));
    let n = |k: &str| nf(o.get(k));
    // Number.isFinite rechnet nicht um: nur eine echte Zahl zählt
    let cancel_finite = matches!(o.get("cancelAt"), Some(Value::Number(x)) if x.as_f64().is_some_and(f64::is_finite));
    if t("driving") || !t("connected") || n("retries") >= 5.0 || !cancel_finite {
        return false;
    }
    if n("now") - n("cancelAt") > 1000.0 || n("now") - n("lastSent") < 200.0 {
        return false;
    }
    s_of(o, "state").unwrap_or("").split(':').next() == Some("Jog")
}

// ---------------- Gedrückt halten: Tempo und Grenzen ----------------

/// `dir[i] || 0`
fn or0(a: &[Value], i: usize) -> f64 {
    let v = at(a, i);
    if v.is_nan() {
        0.0
    } else {
        v
    }
}

pub fn hold_velocity(dir: &[Value], feed: f64, caps: &[Value]) -> Vec<f64> {
    let len = hypot3(or0(dir, 0), or0(dir, 1), or0(dir, 2));
    if !(len > 0.0) || !(feed > 0.0) {
        return vec![0.0, 0.0, 0.0];
    }
    let v: Vec<f64> = (0..3).map(|i| (or0(dir, i) / len) * feed).collect();
    // caps[2] ?? Z_FALLBACK_MAX
    let z = match caps.get(2) {
        None | Some(Value::Null) => json!(Z_FALLBACK_MAX),
        Some(x) => x.clone(),
    };
    limit_to_machine(&v, &[caps.first().cloned().unwrap_or(Value::Null), caps.get(1).cloned().unwrap_or(Value::Null), z])
}

pub fn ahead_ms(v: &[Value], accels: &[Value]) -> f64 {
    let moving: Vec<usize> = (0..3).filter(|&i| truthy(v.get(i))).collect();
    let a: Vec<Option<&Value>> = moving.iter().map(|&i| accels.get(i)).collect();
    let accel = if !a.is_empty() && a.iter().all(|x| truthy(*x) && nf(*x) > 0.0) {
        Some(a.iter().map(|x| nf(*x)).fold(f64::INFINITY, mn))
    } else {
        None
    };
    lookahead(hypot3(at(v, 0), at(v, 1), at(v, 2)), accel) * 1000.0
}

pub fn travel_box(env: &Value) -> Vec<Option<(f64, f64)>> {
    let travel = arr(env.get("travel"));
    let mpos = arr(env.get("mpos"));
    let wpos = arr(env.get("wpos"));
    let mask = to_int32(nf(env.get("homeDirMask")));
    // axisRange(…, pulloff = 1): fehlt es, gilt 1
    let pulloff = match env.get("pulloff") {
        None => 1.0,
        x => nf(x),
    };
    (0..3)
        .map(|i| {
            if !truthy(env.get("homed")) {
                return None;
            }
            let r = axis_range(at(&travel, i), at(&mpos, i), (mask >> i) & 1 != 0, pulloff)?;
            // Referenzfahrt nur vermutet (FluidNC startet ohne Alarm, Issue #16): nahe 0 kann das der Einschaltpunkt sein – unbekannt
            if truthy(env.get("unsure")) && at(&mpos, i).abs() <= mx(1.0, if pulloff.is_nan() { 0.0 } else { pulloff }) + 0.5 {
                return None;
            }
            let wco = at(&mpos, i) - at(&wpos, i);
            Some((r.0 - wco + TRAVEL_MARGIN, r.1 - wco - TRAVEL_MARGIN))
        })
        .collect()
}

/// clampAxis: gegen einen Bereich kürzen; steht der Wert schon draußen, nur zurück
pub fn clamp_axis(p: f64, d: f64, lo: f64, hi: f64) -> f64 {
    let target = p + d;
    if d > 0.0 && target > hi {
        return r3(mx(p, hi) - p);
    }
    if d < 0.0 && target < lo {
        return r3(mn(p, lo) - p);
    }
    d
}

pub fn plan_hold_step(v: &[Value], from: &[Value], bed_w: f64, bed_h: f64, boxes: &[Value], dt: f64) -> Value {
    let want: Vec<f64> = v.iter().map(|s| r3(nf(Some(s)) / 60.0 * dt)).collect();
    let fromv: Vec<f64> = from.iter().map(|p| nf(Some(p))).collect();
    let (mut delta, clamped) = clamp_jog(&fromv, &want, bed_w, bed_h);
    let falsy = |d: f64| d == 0.0 || d.is_nan();
    let mut edges: Vec<(usize, &str, bool)> = clamped.iter().map(|&axis| (axis, "bed", falsy(delta.get(axis).copied().unwrap_or(f64::NAN)))).collect();
    for i in 0..3 {
        let r = boxes.get(i).and_then(|x| x.as_array());
        let di = delta.get(i).copied().unwrap_or(f64::NAN);
        let Some(r) = r else { continue };
        if falsy(di) {
            continue;
        }
        let d = clamp_axis(fromv.get(i).copied().unwrap_or(f64::NAN), di, at(r, 0), at(r, 1));
        if d != di {
            if i < delta.len() {
                delta[i] = d;
            }
            match edges.iter_mut().find(|e| e.0 == i) {
                Some(e) => {
                    e.1 = "travel";
                    e.2 = falsy(d);
                }
                None => edges.push((i, "travel", falsy(d))),
            }
        }
    }
    let end: Vec<f64> = fromv.iter().enumerate().map(|(i, p)| r3(p + delta.get(i).copied().unwrap_or(f64::NAN))).collect();
    let (line, feed) = step_line(&delta, dt);
    let edges: Vec<Value> = edges.iter().map(|e| json!({ "axis": e.0, "why": e.1, "reached": e.2 })).collect();
    json!({ "line": line, "delta": delta, "end": end, "feed": feed, "edges": edges })
}

/// parseInt(s, 10): nur, ob es ±1 ist, zählt
fn parse_int10(s: &str) -> f64 {
    let t = s.trim_start_matches(js_space);
    let (neg, t) = match t.chars().next() {
        Some('-') => (true, &t[1..]),
        Some('+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = digits.parse::<f64>().unwrap_or(f64::NAN);
    if neg {
        -v
    } else {
        v
    }
}

pub fn dir_from_cmd(cmd: &str) -> Vec<f64> {
    let mut d = vec![0.0, 0.0, 0.0];
    let t = crate::gcodelint::js_trim(cmd);
    // split(/\s+/): "" ergibt [""]
    let parts: Vec<&str> = if t.is_empty() { vec![""] } else { t.split(js_space).filter(|p| !p.is_empty()).collect() };
    for p in parts {
        let mut ch = p.chars();
        let i = match ch.next() {
            Some('X') => 0,
            Some('Y') => 1,
            Some('Z') => 2,
            _ => continue,
        };
        let n = parse_int10(ch.as_str());
        if n == 1.0 || n == -1.0 {
            d[i] = n;
        }
    }
    d
}

// ---------------- Aufrufe ----------------

/// jogBed (vorher jogLimit.ts): mit eigenem Nullpunkt (Werkstück ≠ Maschine) gilt die Bett-Grenze nicht (0 = keine).
/// Fehlt eine Lage, zählt sie als 0 (`?? 0`); eine unbekannte (null = NaN) heißt „eigener Nullpunkt“.
/// Liegt der Verfahrweg (boxes, aus travel_box) ganz außerhalb von 0 … Bett – referenzierte Maschine mit −Weg … 0 –,
/// gilt nur er: beide Grenzen zusammen ließen sonst keine Richtung übrig (Issue #16).
pub fn jog_bed(w: f64, h: f64, mpos: &[Value], wpos: &[Value], boxes: &[Value]) -> (f64, f64) {
    let own = |i: usize| {
        let p = |a: &[Value]| if a.len() > i { at(a, i) } else { 0.0 };
        let off = p(mpos) - p(wpos);
        !off.is_finite() || off.abs() > 0.001
    };
    let elsewhere = |i: usize, size: f64| {
        boxes.get(i).and_then(|x| x.as_array()).is_some_and(|r| at(r, 1) <= 0.0 || at(r, 0) >= size)
    };
    (if own(0) || elsewhere(0, w) { 0.0 } else { w }, if own(1) || elsewhere(1, h) { 0.0 } else { h })
}

fn box_json(b: Vec<Option<(f64, f64)>>) -> Value {
    Value::Array(b.into_iter().map(|r| r.map(|(a, b)| json!([a, b])).unwrap_or(Value::Null)).collect())
}

/// Aufruf [Name, Argumente …] wie im Test; das Ergebnis so, wie JSON.stringify es schreiben würde
pub fn call(c: &[Value]) -> Value {
    let name = c.first().and_then(|v| v.as_str()).unwrap_or("");
    let g = |i: usize| c.get(i);
    let a = |i: usize| arr(c.get(i));
    let n = |i: usize| nf(c.get(i));
    let b = |i: usize| truthy(c.get(i));
    let s = |i: usize| c.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let dt = |i: usize| match c.get(i) {
        None | Some(Value::Null) => STEP_S,
        x => nf(x),
    };
    let bed = |i: usize| (nf(prop(c.get(i), "w")), nf(prop(c.get(i), "h")));
    match name {
        "buttonLabel" => json!(button_label(n(1))),
        "defaultConfig" => default_config(),
        "normalizeConfig" => normalize_config(g(1)),
        "assignButton" => assign_button(g(1).unwrap_or(&Value::Null), &s(2), n(3)),
        "stickValue" => json!(stick_value(n(1), n(2))),
        "updateArmed" => json!(update_armed(&a(1), &a(2), b(3))),
        "velocity" => json!(velocity(&a(1), nf(prop(g(2), "maxFeed")), nf(prop(g(2), "maxFeedZ")), n(3))),
        "limitToMachine" => json!(limit_to_machine(&a(1).iter().map(|x| nf(Some(x))).collect::<Vec<_>>(), &a(2))),
        "lookahead" => json!(lookahead(n(1), match g(2) {
            None | Some(Value::Null) => None,
            x => Some(nf(x)),
        })),
        "planStep" => {
            let (w, h) = bed(3);
            plan_step(&a(1), &a(2), w, h, dt(4))
        }
        "blockReason" => json!(block_reason(g(1).unwrap_or(&Value::Null))),
        "isDriving" => json!(is_driving(g(1).unwrap_or(&Value::Null), b(2), &a(3))),
        "canStartDrive" => json!(can_start_drive(&s(1), n(2), n(3))),
        "resolveAction" => json!(resolve_action(&s(1), g(2).unwrap_or(&Value::Null), b(3))),
        "defaultPrefs" => default_prefs(),
        "normalizePrefs" => normalize_prefs(g(1)),
        "setLevelFeed" => set_level_feed(g(1).unwrap_or(&Value::Null), g(2)),
        "holdSupported" => json!(hold_supported(&s(1), &s(2))),
        "holdBlock" => json!(hold_block(g(1).unwrap_or(&Value::Null))),
        "holdAction" => json!(hold_action(b(1), !matches!(g(2), Some(Value::Null)), b(3), &s(4), n(5), n(6))),
        "shouldRetryCancel" => json!(should_retry_cancel(g(1).unwrap_or(&Value::Null))),
        "holdVelocity" => json!(hold_velocity(&a(1), n(2), &a(3))),
        "aheadMs" => json!(ahead_ms(&a(1), &a(2))),
        "travelBox" => box_json(travel_box(g(1).unwrap_or(&Value::Null))),
        "planHoldStep" => {
            let (w, h) = bed(3);
            plan_hold_step(&a(1), &a(2), w, h, &a(4), dt(5))
        }
        "dirFromCmd" => json!(dir_from_cmd(&s(1))),
        "clampAxis" => json!(clamp_axis(n(1), n(2), n(3), n(4))),
        "jogBed" => {
            let (w, h) = bed(1);
            let (w, h) = jog_bed(w, h, &a(2), &a(3), &a(4));
            json!({ "w": w, "h": h })
        }
        // Pfeil-Knöpfe: Schritt im Bett halten (cameraoffset.rs rechnet dasselbe für die Kamera)
        "clampJog" => {
            let nums = |i: usize| a(i).iter().map(|x| nf(Some(x))).collect::<Vec<_>>();
            let (w, h) = bed(3);
            let (delta, clamped) = clamp_jog(&nums(1), &nums(2), w, h);
            json!({ "delta": delta, "clamped": clamped })
        }
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    /// Zahlen vergleichen wie JavaScript (300 = 300.0)
    #[derive(Debug)]
    struct Same(Value);
    impl PartialEq<Value> for Same {
        fn eq(&self, o: &Value) -> bool {
            exact_diff(&self.0, o, "").is_none()
        }
    }

    #[test]
    fn jog_bed_only_without_own_zero() {
        let c = |v: Value| Same(call(v.as_array().unwrap()));
        let bed = json!({ "w": 300, "h": 200 });
        assert_eq!(c(json!(["jogBed", bed, [-300, -200, -5], [-300, -200, -5]])), json!({ "w": 300, "h": 200 }));
        assert_eq!(c(json!(["jogBed", bed, [-300, -200, -5], [-290, -200, 0]])), json!({ "w": 0, "h": 200 }));
        assert_eq!(c(json!(["jogBed", bed, [1, 2.0005], [1, 2]])), json!({ "w": 300, "h": 200 }));
        assert_eq!(c(json!(["jogBed", bed, [null, 2], [1, 2]])), json!({ "w": 0, "h": 200 }));
        assert_eq!(c(json!(["jogBed", bed, [], []])), json!({ "w": 300, "h": 200 }));
    }

    /// Issue #16: bei Y = 0 sperrte der Verfahrweg (−500 … 0) das Plus und das Bett (0 … 500) das Minus
    #[test]
    fn bed_and_travel_never_block_both_ways() {
        let c = |v: Value| call(v.as_array().unwrap());
        let bed = json!({ "w": 500, "h": 500 });
        let env = |y: f64, unsure: bool| json!({ "travel": [500, 500, 80], "homeDirMask": 1, "pulloff": null, "homed": true, "unsure": unsure, "mpos": [0, y, 0], "wpos": [0, y, 0] });
        for y in [-300.0, -1.0, 0.0, 1.0, 200.0] {
            for unsure in [false, true] {
                let bx = c(json!(["travelBox", env(y, unsure)]));
                let b = c(json!(["jogBed", bed, [0, y, 0], [0, y, 0], bx]));
                let step = |v: f64| c(json!(["planHoldStep", [0, v, 0], [0, y, 0], b, bx]))["delta"][1].as_f64().unwrap();
                assert!(step(600.0) > 0.0 || step(-600.0) < 0.0, "Y = {y}, unsure {unsure}");
            }
        }
        // referenziert: nur der Verfahrweg – am oberen Ende geht es weg vom Schalter, nicht hinein
        let bx = c(json!(["travelBox", env(0.0, false)]));
        assert_eq!(c(json!(["jogBed", bed, [0, 0, 0], [0, 0, 0], bx]))["h"], 0.0);
        assert_eq!(bx[1], json!([-499.8, -0.2]));
        // nur vermutet und nahe 0: Verfahrweg unbekannt, das Bett gilt; weiter weg bleibt der Verfahrweg
        let bx = c(json!(["travelBox", env(0.0, true)]));
        assert!(bx[1].is_null());
        assert_eq!(c(json!(["jogBed", bed, [0, 0, 0], [0, 0, 0], bx]))["h"], 500.0);
        assert!(!c(json!(["travelBox", env(-300.0, true)]))[1].is_null());
        // Verfahrweg über dem Bett (0 … 500): das Bett bleibt als engere Grenze
        assert_eq!(c(json!(["jogBed", { "w": 300, "h": 200 }, [9, 9, 0], [9, 9, 0], [[0.2, 499.8], [0.2, 499.8], null]])), json!({ "w": 300.0, "h": 200.0 }));
    }

    #[test]
    fn click_jog_stays_in_the_bed() {
        let c = |v: Value| Same(call(v.as_array().unwrap()));
        let bed = json!({ "w": 300, "h": 200 });
        assert_eq!(c(json!(["clampJog", [295, 10, 0], [10, 0, 0], bed])), json!({ "delta": [5, 0, 0], "clamped": [0] }));
        assert_eq!(c(json!(["clampJog", [10, 1, 0], [0, -10, 0], bed])), json!({ "delta": [0, -1, 0], "clamped": [1] }));
        // schon draußen: nur zurück, nicht weiter weg
        assert_eq!(c(json!(["clampJog", [310, 10, 0], [10, 0, 0], bed])), json!({ "delta": [0, 0, 0], "clamped": [0] }));
        assert_eq!(c(json!(["clampJog", [310, 10, 0], [-10, 0, 0], bed])), json!({ "delta": [-10, 0, 0], "clamped": [] }));
        // Verfahrweg (Pfeil-Knöpfe): kürzen, draußen nur zurück
        assert_eq!(c(json!(["clampAxis", 75, 10, -5, 79.8])), json!(4.8));
        assert_eq!(c(json!(["clampAxis", 82, 10, -5, 79.8])), json!(0));
        assert_eq!(c(json!(["clampAxis", 82, -10, -5, 79.8])), json!(-10));
        assert_eq!(c(json!(["clampAxis", -4, -3, -5, 79.8])), json!(-1));
        // Z und Bett 0 (eigener Nullpunkt): nicht begrenzt
        assert_eq!(c(json!(["clampJog", [10, 10, 0], [500, 0, -50], { "w": 0, "h": 200 }])), json!({ "delta": [500, 0, -50], "clamped": [] }));
    }

    #[test]
    fn same_jog_rules_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/jogrules-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<(Vec<Value>, Value)> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 300, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for (c, want) in &cases {
            if let Some(d) = exact_diff(&call(c), want, "") {
                bad.push(format!("{}: {d}", serde_json::to_string(c).unwrap_or_default().chars().take(200).collect::<String>()));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
