//! SEITE „ANSCHLÜSSE“ (Anschlusspläne) ALS RUST-TEIL (Schalter „Rust“) – wie `initWiringPage` in `src/ui/wiringPage.ts`:
//! Board/Stufe/Bauteil/Treiber/Sensor laden und merken (cnc_craft_wiring_*), Bauteile um das Board legen, den ganzen
//! Anschlussplan (SVG: Platine, Stecker, Optik, Bauteile, Kabel) rechnen, die rechte Spalte füllen, Klicks und das
//! Hervorheben der Kabel. Den Rahmen zeichnet weiter `wiringw.rs` (mount_wiring_page).
//! Die Board- und Treiber-Daten stehen in `boards.rs`; vom Fenster kommt nur `t`. Zahlen im SVG genau wie String(x) im Browser.
use crate::boards;
use js_sys::{Array, Function, Object, Reflect};
use serde::Deserialize;
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const KEY_BOARD: &str = "cnc_craft_wiring_board";
const KEY_LEVEL: &str = "cnc_craft_wiring_level";
const KEY_COMP: &str = "cnc_craft_wiring_comp";
const KEY_MS: &str = "cnc_craft_wiring_ms"; // Treiber, Mikroschritte, A-Klon (Shield) – {drv, div, clone}
const KEY_SEN: &str = "cnc_craft_wiring_sensor"; // Endschalter/Längensensor: {type: mech|npn|pnp, volt: 5|12|24}

const BX: f64 = 260.0; // linke obere Ecke der Board-Fläche in der Zeichnung
const BY: f64 = 170.0;
const GAP: f64 = 86.0; // Abstand Bauteile <-> Board
const PIN: f64 = 13.0;

fn comp_color(c: &str) -> &'static str {
    match c {
        "psu" => "#e5484d",
        "motors" => "#3e7bfa",
        "extdrv" => "#7c8cff",
        "limits" => "#f5c518",
        "dualY" => "#5b9bd5",
        "probe" => "#f08c00",
        "laser" => "#ff5db1",
        "rotary" => "#ffa94d",
        "spindle" => "#9b5de5",
        "vevorSp" => "#7b61ff",
        "modbus" => "#b388ff",
        "plasma" => "#00b4d8",
        "air" => "#30a46c",
        "estop" => "#ff3b3b",
        "door" => "#a3a3a3",
        "display" => "#7dd3fc",
        "io" => "#2dd4bf",
        "latheAxes" => "#8fb4e8",
        "lathe" => "#c4a484",
        "latheHand" => "#d9b38c",
        "atc" => "#4cc38a",
        "atcDiy" => "#86d8ae",
        _ => "undefined",
    }
}
fn comp_icon(c: &str) -> &'static str {
    match c {
        "psu" => "🔌",
        "motors" => "⚙️",
        "extdrv" => "🎛️",
        "limits" => "🛑",
        "dualY" => "📐",
        "probe" => "📍",
        "laser" => "🔦",
        "rotary" => "🔄",
        "spindle" => "🌀",
        "vevorSp" => "〰️",
        "modbus" => "🔗",
        "plasma" => "⚡",
        "air" => "💨",
        "estop" => "🚨",
        "door" => "🚪",
        "display" => "🖥️",
        "io" => "🔘",
        "latheAxes" => "⚙️",
        "lathe" => "🔩",
        "latheHand" => "✋",
        "atc" => "🔧",
        "atcDiy" => "🛠️",
        _ => "undefined",
    }
}

/// Funktions-Texte der Pins (in boards.rs deutsch) -> Übersetzungs-Schlüssel
const FN_KEYS: [(&str, &str); 34] = [
    ("Spindel-Richtung", "wr.fn.spdir"),
    ("Spindel/Laser PWM (GRBL 1.1)", "wr.fn.pwm11"),
    ("Taster", "wr.fn.probe"),
    ("Taster (Probe)", "wr.fn.probe"),
    ("Tür", "wr.fn.door"),
    ("Flammen-Sensor", "wr.fn.flame"),
    ("Kühlung M8", "wr.fn.cool"),
    ("Spindel (MOSFET)", "wr.fn.spmos"),
    ("Reset/Abbruch", "wr.fn.abort"),
    ("Nebel M7 (Option)", "wr.fn.mist"),
    ("Arduino-Reset", "wr.fn.ardreset"),
    ("Z-Limit (GRBL 1.1)", "wr.fn.zlim11"),
    ("Eingang oder Relais (Brücke)", "wr.fn.inOrRelay"),
    ("Optokoppler (Vorwärts)", "wr.fn.optoFwd"),
    ("Optokoppler (Rückwärts)", "wr.fn.optoRev"),
    ("Relais (Brücke ⑬)", "wr.fn.relay13"),
    ("Längensensor (Brücke ⑩)", "wr.fn.tls10"),
    ("Nebel M7 / MOSFET", "wr.fn.mistMos"),
    ("Kühlung M8 / MOSFET", "wr.fn.coolMos"),
    ("Spindel PWM", "wr.fn.spPwm"),
    ("Laserleistung analog", "wr.fn.lasAna"),
    ("Wasserschutz (24 V)", "wr.fn.water"),
    ("Laserleistung PWM", "wr.fn.lasPwm"),
    ("Laser ein (aktiv low)", "wr.fn.lasOn"),
    ("Puls (OC)", "wr.fn.pulse"),
    ("Richtung (OC)", "wr.fn.dirOc"),
    ("Läuft (OC)", "wr.fn.runOc"),
    ("Luft/Gebläse (OC)", "wr.fn.airOc"),
    ("Fußschalter Start/Pause", "wr.fn.foot"),
    ("Tür-Schutz", "wr.fn.doorGuard"),
    ("Laser von Hand", "wr.fn.lasHand"),
    ("Spindel ein", "wr.fn.spOn"),
    ("Spindel-Rückmeldung", "wr.fn.spFb"),
    ("MOSFET-Ausgang", "wr.fn.mosOut"),
];

// ---------------------------------------------------------------------------------------------------------------------
// Helfer (wie in vfdw.rs / tcdlgw.rs)
// ---------------------------------------------------------------------------------------------------------------------

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        global_fn("Object").call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
/// String(v) wie im TypeScript
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
fn mtry(o: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return Ok(JsValue::UNDEFINED);
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a)
}
fn json_str(v: &JsValue) -> Option<String> {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string())
}
/// Object.assign({}, a, b, …) = {...a, ...b}
fn assign(parts: &[JsValue]) -> JsValue {
    let target: JsValue = Object::new().into();
    for p in parts {
        if p.is_null() || p.is_undefined() {
            continue;
        }
        let src = if p.is_object() || p.is_function() {
            p.clone()
        } else {
            global_fn("Object").call1(&JsValue::NULL, p).unwrap_or(JsValue::UNDEFINED)
        };
        let _ = Object::assign(target.unchecked_ref::<Object>(), src.unchecked_ref::<Object>());
    }
    target
}
fn store_get(k: &str) -> Option<String> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(k).ok().flatten())
}
/// get(k, d) aus wiringPage.ts: localStorage.getItem(k) || d
fn lget(k: &str, d: &str) -> String {
    store_get(k).filter(|s| !s.is_empty()).unwrap_or_else(|| d.to_string())
}
fn put(k: &str, v: &str) {
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = ls.set_item(k, v);
    }
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
/// parseInt(s, 10)
fn parse_int(s: &str) -> f64 {
    global_fn("parseInt")
        .call2(&JsValue::NULL, &s.into(), &JsValue::from_f64(10.0))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(f64::NAN)
}

/// esc() aus wiringPage.ts: nur & < > "
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
/// String(x) einer Zahl wie in JavaScript
fn fs(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e15 {
        return format!("{}", x as i64);
    }
    jstr(&JsValue::from_f64(x))
}
/// n(v) = Math.round(v * 10) / 10, als Text
fn n(v: f64) -> String {
    fs(js_sys::Math::round(v * 10.0) / 10.0)
}
/// Math.max / Math.min (NaN gewinnt) – ohne Browser, damit die Anordnung auch in `cargo test` läuft
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}
/// Wahrheitswert eines (optionalen) Textes wie in JavaScript
fn tr(o: &Option<String>) -> bool {
    o.as_deref().is_some_and(|s| !s.is_empty())
}
fn ulen(s: &str) -> f64 {
    s.encode_utf16().count() as f64
}

// ---------------------------------------------------------------------------------------------------------------------
// Daten (aus boards.rs)
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BPin {
    k: String,
    label: String,
    mcu: Option<String>,
    #[serde(rename = "fn")]
    func: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct BConn {
    id: String,
    label: String,
    x: f64,
    y: f64,
    dir: String,
    pins: Vec<BPin>,
    #[serde(rename = "labelPos")]
    label_pos: Option<String>,
    body: Option<String>,
    style: Option<String>,
    #[serde(rename = "pinLbl")]
    pin_lbl: Option<bool>,
    rot: Option<bool>,
    pitch: Option<f64>,
    #[serde(rename = "pinSide")]
    pin_side: Option<String>,
    #[serde(rename = "pinRot")]
    pin_rot: Option<bool>,
}
impl BConn {
    fn style_is(&self, s: &str) -> bool {
        self.style.as_deref() == Some(s)
    }
    fn lp_is(&self, s: &str) -> bool {
        self.label_pos.as_deref() == Some(s)
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Wire {
    from: String,
    to: String,
    color: String,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Part {
    id: String,
    kind: String,
    name: String,
    side: String,
    pins: Vec<String>,
    wires: Vec<Wire>,
    outer: Option<bool>,
    #[serde(rename = "outerPins")]
    outer_pins: Option<Vec<String>>,
}
impl Part {
    fn is_outer(&self) -> bool {
        self.outer == Some(true)
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hookup {
    comp: String,
    parts: Vec<Part>,
    settings: Vec<String>,
    unavailable: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Deco {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    label: String,
    kind: String,
    size: Option<f64>,
    cols: Option<f64>,
    rows: Option<f64>,
    gap: Option<f64>,
    oval: Option<bool>,
    align: Option<String>,
    rot: Option<bool>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Pcb {
    fill: String,
    edge: String,
    light: Option<bool>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Hole {
    x: f64,
    y: f64,
    r: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Board {
    id: String,
    name: String,
    maker: String,
    mcu: String,
    fw: String,
    source: String,
    volt: String,
    w: f64,
    h: f64,
    conns: Vec<BConn>,
    deco: Vec<Deco>,
    pcb: Option<Pcb>,
    outline: Option<Vec<(f64, f64)>>,
    holes: Option<Vec<Hole>>,
    inputs: String,
    only: Option<bool>,
    hookups: HashMap<String, Hookup>,
}
impl Board {
    fn only(&self) -> bool {
        self.only == Some(true)
    }
}

/// Jumper/DIP-Stellung und A-Klon, die gezeichnet werden (Ansicht „Schrittmotoren“)
struct MsView {
    m: [bool; 3],
    /// Wahrheitswert und Text von ms.clone
    clone_on: bool,
    clone: String,
}

fn parse<T: serde::de::DeserializeOwned + Default>(v: &serde_json::Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------------------------------
// Texte über das Fenster
// ---------------------------------------------------------------------------------------------------------------------

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tj(&self, key: &JsValue, p: &JsValue) -> String {
        jstr(&self.call("t", &[key.clone(), p.clone()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
    fn fn_text(&self, f: &str) -> String {
        match FN_KEYS.iter().find(|(k, _)| *k == f) {
            Some((_, key)) => self.t(key),
            None => f.to_string(),
        }
    }
    fn part_name(&self, p: &Part) -> String {
        let base = self.t(&format!("wr.part.{}", p.kind));
        if p.name.is_empty() {
            base
        } else {
            format!("{base} {}", p.name)
        }
    }
    /// Liste von Schritten/Hinweisen ({k, p}) übersetzt
    fn steps(&self, v: &serde_json::Value) -> Vec<String> {
        v.as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|s| {
                let p = if s["p"].is_null() { JsValue::UNDEFINED } else { js_sys::JSON::parse(&s["p"].to_string()).unwrap_or(JsValue::UNDEFINED) };
                self.tj(&s["k"].as_str().unwrap_or("").into(), &p)
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Geometrie
// ---------------------------------------------------------------------------------------------------------------------

fn pin_pos(c: &BConn, i: usize) -> (f64, f64) {
    let p = c.pitch.unwrap_or(PIN);
    if c.dir == "h" {
        (BX + c.x + i as f64 * p, BY + c.y)
    } else {
        (BX + c.x, BY + c.y + i as f64 * p)
    }
}
/// "stecker.pin" -> Lage, Stecker, Pin-Nummer
fn board_pin<'a>(b: &'a Board, r: &str) -> Option<(f64, f64, &'a BConn, usize)> {
    let mut it = r.split('.');
    let cid = it.next()?;
    let pk = it.next()?;
    let c = b.conns.iter().find(|x| x.id == cid)?;
    let i = c.pins.iter().position(|p| p.k == pk)?;
    let (x, y) = pin_pos(c, i);
    Some((x, y, c, i))
}

/// Pins eines Bauteils wie ein JavaScript-Objekt: Ganzzahl-Schlüssel zuerst (aufsteigend), dann in Einfüge-Reihenfolge
#[derive(Default)]
struct PinMap(Vec<(String, (f64, f64))>);
fn array_index(k: &str) -> Option<u64> {
    if k == "0" {
        return Some(0);
    }
    if k.is_empty() || k.len() > 10 || k.starts_with('0') || !k.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    k.parse::<u64>().ok().filter(|v| *v < 4294967295)
}
impl PinMap {
    fn put(&mut self, k: &str, v: (f64, f64)) {
        if let Some(e) = self.0.iter_mut().find(|e| e.0 == k) {
            e.1 = v;
        } else {
            self.0.push((k.to_string(), v));
        }
    }
    fn get(&self, k: &str) -> Option<(f64, f64)> {
        self.0.iter().find(|e| e.0 == k).map(|e| e.1)
    }
    fn entries(&self) -> Vec<(String, (f64, f64))> {
        let mut ints: Vec<(u64, (String, (f64, f64)))> = self.0.iter().filter_map(|e| array_index(&e.0).map(|i| (i, e.clone()))).collect();
        ints.sort_by_key(|e| e.0);
        let mut out: Vec<(String, (f64, f64))> = ints.into_iter().map(|e| e.1).collect();
        out.extend(self.0.iter().filter(|e| array_index(&e.0).is_none()).cloned());
        out
    }
}

struct Placed {
    part: Part,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    pins: PinMap,
    /// zweite Reihe (weiter weg vom Board): Gerät, das nur an anderen Bauteilen hängt; Pins zeigen zum Board
    row2: bool,
}
struct Bx {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// Zusatz-Pins auf der Außenseite (Relais-Kontakte)
fn outer_pins(p: &Part) -> Vec<String> {
    if let Some(o) = &p.outer_pins {
        return o.clone();
    }
    let v: &[&str] = match p.kind.as_str() {
        "relay" => &["COM", "NO"],
        "extdrv" => &["A+", "A−", "B+", "B−", "VCC", "GND"],
        // 0–10-V-Wandler: eigene Versorgung 12–24 V, Ausgang an den Analog-Eingang des Umrichters (AVI/ACM)
        "vfd" => &["+24V", "0V", "AVI", "ACM"],
        // CO2-Laser-Netzteil: Netz (230 V) und Hochspannung zur Röhre (Anode +, Kathode −)
        "lpsu" => &["AC L", "AC N", "Anode", "Kathode"],
        _ => &[],
    };
    v.iter().map(|s| s.to_string()).collect()
}

/// Einkaufsliste: gleiche Bauteile zusammenfassen (Reihenfolge wie im Plan). Motoren, Endschalter, Treiber und Drehachsen
/// heißen nach ihrer Achse und zählen zusammen; sonst unterscheidet der Name (Netzteil 24 V / 5 V, Relais SSR)
fn buy_groups(parts: &[Part]) -> Vec<(Part, usize)> {
    let mut out: Vec<(Part, usize)> = Vec::new();
    for p in parts {
        let mut q = p.clone();
        if matches!(p.kind.as_str(), "motor" | "switch" | "extdrv" | "rotary") {
            q.name.clear();
        }
        match out.iter_mut().find(|(o, _)| o.kind == q.kind && o.name == q.name) {
            Some(e) => e.1 += 1,
            None => out.push((q, 1)),
        }
    }
    out
}

/// Hat das Bauteil einen Draht direkt zum Board?
fn has_board_wire(p: &Part) -> bool {
    p.wires.iter().any(|w| !w.to.starts_with('@'))
}
/// Zweite Reihe (weiter weg vom Board): Gerät außen, das nur an anderen Bauteilen hängt – Umrichter, Drehbank-Regler,
/// Plasmaschneider, Pumpe, Motor am externen Treiber … So laufen seine Drähte kurz und gerade zu Relais/Wandler davor,
/// statt in Bögen außen herum über die anderen Bauteile
fn in_row2(p: &Part) -> bool {
    p.is_outer() && !has_board_wire(p)
}
const GAP2: f64 = 74.0; // Abstand erste <-> zweite Reihe

fn part_size(p: &Part, vertical: bool) -> (f64, f64) {
    let np = jmax(p.pins.len() as f64, outer_pins(p).len() as f64);
    if vertical {
        (150.0, jmax(58.0, np * 16.0 + 26.0))
    } else {
        (jmax(118.0, np * (if p.kind == "selsw" { 42.0 } else { 24.0 }) + 34.0), 62.0)
    }
}

/// Eine Reihe ohne Überlappung verteilen: nach Ziel sortiert, Mitte möglichst beim Ziel; ragt sie hinten raus, nach vorne schieben.
/// Rückgabe: Anfang je Bauteil
fn spread(want: &[f64], len: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..want.len()).collect();
    idx.sort_by(|&a, &c| {
        let d = want[a] - want[c];
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let gap = 10.0;
    let mut pos = vec![0.0; want.len()];
    let mut cur = lo;
    for &i in &idx {
        cur = jmax(cur, want[i] - len[i] / 2.0);
        pos[i] = cur;
        cur += len[i] + gap;
    }
    if cur - gap > hi {
        for k in (0..idx.len()).rev() {
            let i = idx[k];
            let next = if k < idx.len() - 1 { pos[idx[k + 1]] - gap - len[i] } else { hi - len[i] };
            pos[i] = jmax(lo, jmin(pos[i], next));
        }
    }
    pos
}

/// Pins der zweiten Reihe entlang der Kante zum Board: möglichst genau gegenüber ihrem Ziel (gerade Drähte), sonst der Reihe nach,
/// mindestens 22 auseinander. `t` = Ziel je Pin (None: keins), Rückgabe: Lage je Pin zwischen a und z
fn row2_pin_spots(t: &[Option<f64>], a: f64, z: f64) -> Vec<f64> {
    let m = t.len();
    if m == 0 {
        return Vec::new();
    }
    let (lo, hi) = (a + 18.0, z - 18.0);
    let even = |k: usize| if m == 1 { (lo + hi) / 2.0 } else { lo + (hi - lo) * k as f64 / (m as f64 - 1.0) };
    if (m as f64 - 1.0) * 22.0 > hi - lo {
        return (0..m).map(even).collect();
    }
    // nach Ziel sortiert (ohne Ziel ans Ende), dann von links nach rechts mit Mindestabstand
    let mut order: Vec<usize> = (0..m).collect();
    order.sort_by(|&i, &k| {
        let (x, y) = (t[i].unwrap_or(f64::INFINITY), t[k].unwrap_or(f64::INFINITY));
        x.total_cmp(&y).then(i.cmp(&k))
    });
    let mut out = vec![0.0; m];
    let mut prev = f64::NEG_INFINITY;
    for &i in &order {
        let want = t[i].unwrap_or(prev + 22.0);
        let v = jmax(jmax(lo, jmin(hi, want)), prev + 22.0);
        out[i] = v;
        prev = v;
    }
    // hinten übergelaufen: von rechts zurückschieben
    let mut next = f64::INFINITY;
    for &i in order.iter().rev() {
        let v = jmin(jmin(out[i], hi), next - 22.0);
        out[i] = v;
        next = v;
    }
    out
}

fn place_parts(b: &Board, parts: &[Part]) -> Vec<Placed> {
    let svg_w = BX + b.w + GAP + 174.0;
    let svg_h = BY + b.h + GAP + 76.0;
    let board_target = |p: &Part| p.wires.iter().find(|x| !x.to.starts_with('@')).and_then(|w| board_pin(b, &w.to));
    let target = |p: &Part| -> (f64, f64) {
        // ohne eigenen Draht zum Board: neben das Bauteil, an dem es hängt (Trennverstärker neben seinen Wandler)
        let bp = board_target(p).or_else(|| {
            p.wires.iter().filter_map(|w| w.to.strip_prefix('@')).find_map(|t| {
                let id = t.split('.').next().unwrap_or("");
                parts.iter().find(|q| q.id == id).and_then(|q| board_target(q))
            })
        });
        match bp {
            Some((x, y, _, _)) => (x, y),
            None => (BX + b.w / 2.0, BY + b.h / 2.0),
        }
    };
    let mut out = Vec::new();
    for side in ["left", "right", "top", "bottom"] {
        let lst: Vec<&Part> = parts.iter().filter(|p| p.side == side).collect();
        if lst.is_empty() {
            continue;
        }
        let vertical = side == "left" || side == "right";
        // erste Reihe: alles mit Draht zum Board (und Netzteile, Relais …); gibt es keine, bleibt alles in einer Reihe
        let (mut row1, mut row2): (Vec<&Part>, Vec<&Part>) = lst.iter().partition(|p| !in_row2(p));
        if row1.is_empty() {
            row1 = std::mem::take(&mut row2);
        }
        let sizes: Vec<(f64, f64)> = row1.iter().map(|p| part_size(p, vertical)).collect();
        // nach Ziel sortiert, dann ohne Überlappung verteilen
        let tg: Vec<f64> = row1.iter().map(|p| if vertical { target(p).1 } else { target(p).0 }).collect();
        let len: Vec<f64> = sizes.iter().map(|s| if vertical { s.1 } else { s.0 }).collect();
        let hi = if vertical { svg_h - 12.0 } else { svg_w - 12.0 };
        let pos = spread(&tg, &len, 12.0, hi);
        let first = out.len();
        for (i, p) in row1.iter().enumerate() {
            let (sw, sh) = sizes[i];
            let x = if side == "left" {
                BX - GAP - sw
            } else if side == "right" {
                BX + b.w + GAP
            } else {
                pos[i]
            };
            let y = if side == "top" {
                BY - GAP - sh
            } else if side == "bottom" {
                BY + b.h + GAP
            } else {
                pos[i]
            };
            let mut pins = PinMap::default();
            let mut put_pins = |names: &[String], inn: bool| {
                let m = names.len();
                for (k, nm) in names.iter().enumerate() {
                    let f = if m == 1 { 0.5 } else { k as f64 / (m as f64 - 1.0) };
                    if vertical {
                        let py = y + 26.0 + (sh - 30.0) * f * 0.8;
                        let at_board = if side == "left" { x + sw } else { x };
                        let px = if inn {
                            at_board
                        } else if side == "left" {
                            x
                        } else {
                            x + sw
                        };
                        pins.put(nm, (px, py));
                    } else {
                        let px = x + 18.0 + (sw - 36.0) * f;
                        let at_board = if side == "top" { y + sh } else { y };
                        let py = if inn {
                            at_board
                        } else if side == "top" {
                            y
                        } else {
                            y + sh
                        };
                        pins.put(nm, (px, py));
                    }
                }
            };
            put_pins(&p.pins, !p.is_outer());
            put_pins(&outer_pins(p), false);
            out.push(Placed {
                part: (*p).clone(),
                x,
                y,
                w: sw,
                h: sh,
                pins,
                row2: false,
            });
        }
        if row2.is_empty() {
            continue;
        }
        // zweite Reihe: Ziel je Pin = Lage der Pins in der ersten Reihe, mit denen er verbunden ist (in beide Richtungen)
        let along = |q: (f64, f64)| if vertical { q.1 } else { q.0 };
        let r1 = &out[first..];
        let pin_targets = |p: &Part| -> Vec<(String, Option<f64>)> {
            let mut names: Vec<String> = p.pins.clone();
            for o in outer_pins(p) {
                if !names.contains(&o) {
                    names.push(o);
                }
            }
            names
                .into_iter()
                .map(|nm| {
                    let mut v: Vec<f64> = Vec::new();
                    for w in p.wires.iter().filter(|w| w.from == nm) {
                        let mut it = w.to.trim_start_matches('@').split('.');
                        let (pid, pn) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
                        if let Some(q) = r1.iter().rev().find(|q| q.part.id == pid).and_then(|q| q.pins.get(pn)) {
                            v.push(along(q));
                        }
                    }
                    for q in r1 {
                        for w in &q.part.wires {
                            if w.to == format!("@{}.{nm}", p.id) {
                                if let Some(a) = q.pins.get(&w.from) {
                                    v.push(along(a));
                                }
                            }
                        }
                    }
                    let t = if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) };
                    (nm, t)
                })
                .collect()
        };
        let row1_mid = if r1.is_empty() {
            if vertical { BY + b.h / 2.0 } else { BX + b.w / 2.0 }
        } else {
            r1.iter().map(|q| if vertical { q.y + q.h / 2.0 } else { q.x + q.w / 2.0 }).sum::<f64>() / r1.len() as f64
        };
        let pts: Vec<Vec<(String, Option<f64>)>> = row2.iter().map(|p| pin_targets(p)).collect();
        let mut sizes2: Vec<(f64, f64)> = Vec::new();
        let mut want2: Vec<f64> = Vec::new();
        for (i, p) in row2.iter().enumerate() {
            let (mut sw, mut sh) = part_size(p, vertical);
            let ts: Vec<f64> = pts[i].iter().filter_map(|x| x.1).collect();
            let (mn, mx) = ts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |acc, v| (jmin(acc.0, *v), jmax(acc.1, *v)));
            if ts.is_empty() {
                want2.push(row1_mid);
            } else {
                // so breit, dass die Pins genau gegenüber ihren Zielen liegen können
                let span = jmin(480.0, mx - mn + 36.0);
                if vertical {
                    sh = jmax(sh, span);
                } else {
                    sw = jmax(sw, span);
                }
                want2.push((mn + mx) / 2.0);
            }
            sizes2.push((sw, sh));
        }
        let len2: Vec<f64> = sizes2.iter().map(|s| if vertical { s.1 } else { s.0 }).collect();
        let pos2 = spread(&want2, &len2, 12.0, hi);
        for (i, p) in row2.iter().enumerate() {
            let (sw, sh) = sizes2[i];
            let x = match side {
                "left" => BX - GAP - 150.0 - GAP2 - sw,
                "right" => BX + b.w + GAP + 150.0 + GAP2,
                _ => pos2[i],
            };
            let y = match side {
                "top" => BY - GAP - 62.0 - GAP2 - sh,
                "bottom" => BY + b.h + GAP + 62.0 + GAP2,
                _ => pos2[i],
            };
            // Pins an der Kante zum Board
            let t: Vec<Option<f64>> = pts[i].iter().map(|x| x.1).collect();
            let spots = if vertical { row2_pin_spots(&t, y, y + sh) } else { row2_pin_spots(&t, x, x + sw) };
            let mut pins = PinMap::default();
            for (k, (nm, _)) in pts[i].iter().enumerate() {
                let edge = match side {
                    "top" => y + sh,
                    "bottom" => y,
                    "left" => x + sw,
                    _ => x,
                };
                pins.put(nm, if vertical { (edge, spots[k]) } else { (spots[k], edge) });
            }
            out.push(Placed {
                part: (*p).clone(),
                x,
                y,
                w: sw,
                h: sh,
                pins,
                row2: true,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// Zeichnen
// ---------------------------------------------------------------------------------------------------------------------

fn part_glyph(pl: &Placed) -> String {
    let p = &pl.part;
    let cx = pl.x + pl.w / 2.0;
    let cy = pl.y + pl.h / 2.0 + 4.0;
    match p.kind.as_str() {
        "motor" | "rotary" => format!(
            r##"<rect x="{}" y="{}" width="30" height="26" rx="4" fill="#3a3f47" stroke="#8a929c"/><circle cx="{}" cy="{}" r="8" fill="#22262b" stroke="#8a929c"/><circle cx="{}" cy="{}" r="2.5" fill="#cfd5dc"/>"##,
            n(cx - 15.0),
            n(cy - 13.0),
            n(cx),
            n(cy),
            n(cx),
            n(cy)
        ),
        "switch" => format!(
            r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#cfd5dc" stroke-width="2.5"/><circle cx="{}" cy="{}" r="3" fill="#cfd5dc"/><circle cx="{}" cy="{}" r="3" fill="#cfd5dc"/>"##,
            n(cx - 16.0),
            n(cy + 6.0),
            n(cx + 12.0),
            n(cy - 6.0),
            n(cx - 16.0),
            n(cy + 6.0),
            n(cx + 16.0),
            n(cy + 6.0)
        ),
        "estop" => format!(
            r##"<circle cx="{}" cy="{}" r="14" fill="#f5c518"/><circle cx="{}" cy="{}" r="10" fill="#e5484d" stroke="#8b1d20"/>"##,
            n(cx),
            n(cy),
            n(cx),
            n(cy)
        ),
        "prox" => {
            // M12-Sensor: Gewindehülse, schwarze Stirnfläche, orange LED
            let mut s = format!(
                r##"<rect x="{}" y="{}" width="30" height="14" rx="2" fill="#b8bdc4" stroke="#7d828a"/>"##,
                n(cx - 18.0),
                n(cy - 7.0)
            );
            for k in 0..5 {
                let lx = n(cx - 15.0 + k as f64 * 6.0);
                s += &format!(
                    r##"<line x1="{lx}" y1="{}" x2="{lx}" y2="{}" stroke="#7d828a"/>"##,
                    n(cy - 7.0),
                    n(cy + 7.0)
                );
            }
            s += &format!(
                r##"<rect x="{}" y="{}" width="6" height="12" rx="2" fill="#2b2b2b"/><circle cx="{}" cy="{}" r="2.5" fill="#f08c00"/>"##,
                n(cx + 12.0),
                n(cy - 6.0),
                n(cx - 21.0),
                n(cy)
            );
            s
        }
        "opto" => format!(
            r##"<rect x="{}" y="{}" width="32" height="18" rx="2" fill="#1b1d21" stroke="#56606b"/><text x="{}" y="{}" text-anchor="middle" class="wr-glyph" style="font-size:10px">→|</text>"##,
            n(cx - 16.0),
            n(cy - 9.0),
            n(cx),
            n(cy + 4.0)
        ),
        "psu" => format!(
            r#"<text x="{}" y="{}" text-anchor="middle" class="wr-glyph">⎓</text>"#,
            n(cx),
            n(cy + 6.0)
        ),
        k => {
            let g = match k {
                "probe" => "📍",
                "wls" => "🎯",
                "laser" => "🔦",
                "relay" => "🔁",
                "vfd" => "〰",
                "inv" => "〰",
                "plasma" => "⚡",
                "thc" => "↕",
                "pump" => "💨",
                "door" => "🚪",
                "extdrv" => "▤",
                "lpsu" => "⚡",
                "srel" => "🔁",
                "iso" => "⇌",
                "yy" => "⚡",
                "at1" => "〰",
                "spm" => "🌀",
                "bldc" => "⚙",
                "pot" => "◔",
                "rsw" => "⇄",
                "tacho" => "123",
                "nvr" => "⏻",
                "selsw" => "⤨",
                "valve" => "⋈",
                "psw" => "bar",
                "vfr" => "⎓",
                "clamp" => "⊐⊏",
                "runc" => "⎍",
                "flow" => "💧",
                "foot" => "🦶",
                "button" => "🔘",
                "lamp" => "💡",
                "flame" => "🔥",
                "buzzer" => "🔔",
                "pbtn" => "🔘",
                "lcd" => "🖥️",
                "router" => "🌀",
                _ => "■",
            };
            format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="wr-glyph">{g}</text>"#,
                n(cx),
                n(cy + 6.0)
            )
        }
    }
}

/// Gehäuse-Rand eines Steckers je Bauform (Schraubklemme, Hohlstecker … sind größer als die Pins)
fn conn_pad(c: &BConn) -> (f64, f64) {
    let across = if c.style_is("screw") {
        11.0
    } else if c.style_is("barrel") {
        22.0
    } else if c.style_is("xt") {
        6.0
    } else {
        0.0
    };
    let along = if c.style_is("screw") || c.style_is("xt") {
        4.0
    } else if c.style_is("barrel") {
        12.0
    } else {
        0.0
    };
    if c.dir == "h" {
        (along, across)
    } else {
        (across, along)
    }
}

/// Platinen-Optik (Treibersockel, Funkmodul, USB …) – nur Zeichnung, ohne Funktion
fn deco_svg(d: &Deco, ms: Option<&MsView>) -> String {
    let x = BX + d.x;
    let y = BY + d.y;
    let w = d.w;
    let h = d.h;
    let label = |cls: &str, dy: f64| -> String {
        if d.label.is_empty() {
            String::new()
        } else {
            format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="{cls}">{}</text>"#,
                n(x + w / 2.0),
                n(y + h / 2.0 + 4.0 + dy),
                esc(&d.label)
            )
        }
    };
    let (xs, ys, ws, hs) = (fs(x), fs(y), fs(w), fs(h));
    match d.kind.as_str() {
        "socket" => {
            // grüne Stiftleiste links, schwarze rechts, Kondensator, rote DIP-Schalter, Achsbuchstabe
            let mut s = format!(r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="2" fill="#0d0e10" stroke="#2a2d33"/>"##);
            s += &format!(
                r##"<rect x="{}" y="{}" width="11" height="{}" fill="#3fcf7a"/><rect x="{}" y="{}" width="11" height="{}" fill="#1b1d21"/>"##,
                fs(x + 1.0),
                fs(y + 1.0),
                fs(h - 2.0),
                fs(x + w - 12.0),
                fs(y + 1.0),
                fs(h - 2.0)
            );
            let mut py = y + 9.0;
            while py < y + h - 4.0 {
                s += &format!(
                    r##"<rect x="{}" y="{}" width="5" height="5" fill="#0d0e10"/><circle cx="{}" cy="{}" r="2.4" fill="#8a8f96"/>"##,
                    fs(x + 4.0),
                    fs(py - 2.5),
                    fs(x + w - 6.5),
                    fs(py)
                );
                py += 13.0;
            }
            s += &format!(
                r##"<circle cx="{}" cy="{}" r="13" fill="#c9ccd1" stroke="#7d828a"/><path d="M{},{} A13,13 0 0,0 {},{} Z" fill="#2f9e8f"/>"##,
                n(x + w * 0.38),
                fs(y + 26.0),
                n(x + w * 0.38 - 13.0),
                fs(y + 31.0),
                n(x + w * 0.38 + 13.0),
                fs(y + 31.0)
            );
            let dw = w - 38.0;
            let dx = x + 19.0;
            let dy = y + h - 52.0;
            s += &format!(
                r##"<rect x="{}" y="{}" width="{}" height="38" rx="2" fill="#d23a3f"/>"##,
                n(dx),
                n(dy),
                n(dw)
            );
            for k in 0..3 {
                let kf = k as f64;
                let sx = dx + 6.0 + kf * (dw - 12.0) / 3.0;
                let sw = (dw - 12.0) / 3.0 - 5.0;
                let Some(mv) = ms else {
                    s += &format!(
                        r##"<rect x="{}" y="{}" width="{}" height="16" rx="1.5" fill="#f4f4f4"/>"##,
                        n(sx),
                        n(dy + 7.0),
                        n(sw)
                    );
                    continue;
                };
                // Schlitz + weißer Schieber: oben = ON
                s += &format!(
                    r##"<rect x="{}" y="{}" width="{}" height="16" rx="1.5" fill="#7a1418"/>"##,
                    n(sx),
                    n(dy + 7.0),
                    n(sw)
                );
                s += &format!(
                    r#"<rect x="{}" y="{}" width="{}" height="7" rx="1.5" class="wr-dip{}"/>"#,
                    n(sx),
                    n(if mv.m[k] { dy + 7.0 } else { dy + 16.0 }),
                    n(sw),
                    if mv.m[k] { " on" } else { "" }
                );
            }
            s += &format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="wr-silk" style="font-size:8px">ON  1 2 3</text>"#,
                n(dx + dw / 2.0),
                n(dy + 34.0)
            );
            s += &format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="wr-silk" style="font-size:19px">{}</text>"#,
                fs(x + w - 24.0),
                fs(y + 24.0),
                esc(&d.label)
            );
            s
        }
        "esp" => {
            // Funkmodul: silberne Abschirmung, Antenne oben
            let mut s = format!(r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#0f1012" stroke="#3a3e45"/>"##);
            s += &format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="#b8bdc4" stroke="#8b9097"/>"##,
                fs(x + 6.0),
                n(y + h * 0.24),
                fs(w - 12.0),
                n(h * 0.72)
            );
            s += &format!(
                r##"<path d="M{},{} h{} v8 h-{} v8 h{}" fill="none" stroke="#c9a33a" stroke-width="2"/>"##,
                fs(x + 10.0),
                fs(y + 14.0),
                fs(w - 30.0),
                fs(w - 38.0),
                fs(w - 38.0)
            );
            s += &format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="wr-esp-t">{}</text>"#,
                n(x + w / 2.0),
                n(y + h * 0.62),
                esc(&d.label)
            );
            s
        }
        "usb" => {
            format!(
                r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#c3c7cd" stroke="#858a92"/><rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="#3b3f45"/>"##,
                fs(x + w * 0.22),
                fs(y + h * 0.3),
                fs(w * 0.56),
                fs(h * 0.42)
            ) + &label("wr-metal-t", -h * 0.3)
        }
        "sd" => {
            format!(
                r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#c3c7cd" stroke="#858a92"/><rect x="{}" y="{}" width="{}" height="10" rx="2" fill="#6d727a"/>"##,
                fs(x + 8.0),
                fs(y + 6.0),
                fs(w - 16.0)
            ) + &label("wr-metal-t", 8.0)
        }
        "fuse" => format!(
            r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="4" fill="#d8343a" opacity="0.85"/><rect x="{}" y="{}" width="{}" height="{}" rx="2" fill="#f07a7e" opacity="0.7"/>"##,
            fs(x + 7.0),
            fs(y + 10.0),
            fs(w - 14.0),
            fs(h - 20.0)
        ),
        "exp" => {
            let mut s = format!(
                r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#0d0e10" stroke="#3a3e45"/><rect x="{}" y="{}" width="20" height="5" fill="#2a2d33"/>"##,
                n(x + w / 2.0 - 10.0),
                fs(y + h - 5.0)
            );
            for r in 0..2 {
                for k in 0..5 {
                    s += &format!(
                        r##"<circle cx="{}" cy="{}" r="3" fill="#c9a33a"/>"##,
                        n(x + 28.0 + k as f64 * (w - 56.0) / 4.0),
                        n(y + h * 0.36 + r as f64 * 16.0)
                    );
                }
            }
            s + &format!(
                r#"<text x="{}" y="{}" text-anchor="end" class="wr-silk" style="font-size:9px">{}</text>"#,
                fs(x + w - 4.0),
                fs(y - 4.0),
                esc(&d.label)
            )
        }
        "rj" => {
            format!(
                r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#0d0e10" stroke="#4a4e55"/><rect x="{}" y="{}" width="{}" height="12" fill="#8b9097"/>"##,
                fs(x + 8.0),
                fs(y + 6.0),
                fs(w - 16.0)
            ) + &label("wr-silk", 10.0)
        }
        "text" => {
            let al = d.align.as_deref().filter(|s| !s.is_empty());
            let tx = match al {
                Some("start") => x,
                Some("end") => x + w,
                _ => x + w / 2.0,
            };
            let size = d.size.filter(|s| *s != 0.0 && !s.is_nan()).unwrap_or(12.0);
            let ty = y + h / 2.0 + size * 0.35;
            let rot = if d.rot == Some(true) {
                format!(r#" transform="rotate(-90 {} {})""#, n(tx), n(y + h / 2.0))
            } else {
                String::new()
            };
            format!(
                r#"<text x="{}" y="{}" text-anchor="{}"{rot} class="wr-silk" style="font-size:{}px">{}</text>"#,
                n(tx),
                n(ty),
                al.unwrap_or("middle"),
                fs(size),
                esc(&d.label)
            )
        }
        "pins" => {
            // Raster aus Stiften (nur Optik), oval = Lötaugen
            let mut s = String::new();
            let g = d.gap.unwrap_or(PIN);
            let rows = d.rows.unwrap_or(1.0);
            let cols = d.cols.unwrap_or(1.0);
            let mut r = 0.0;
            while r < rows {
                let mut k = 0.0;
                while k < cols {
                    let cx = x + k * g;
                    let cy = y + r * g;
                    s += &if d.oval == Some(true) {
                        format!(
                            r##"<ellipse cx="{}" cy="{}" rx="6" ry="9.5" fill="#e3c25a" stroke="#8a6d1c"/><circle cx="{}" cy="{}" r="2.6" fill="#3a2a10"/>"##,
                            n(cx),
                            n(cy),
                            n(cx),
                            n(cy)
                        )
                    } else {
                        format!(
                            r##"<rect x="{}" y="{}" width="12" height="12" fill="#1b1b1d"/><rect x="{}" y="{}" width="5.2" height="5.2" fill="#d4af37"/>"##,
                            n(cx - 6.0),
                            n(cy - 6.0),
                            n(cx - 2.6),
                            n(cy - 2.6)
                        )
                    };
                    k += 1.0;
                }
                r += 1.0;
            }
            s
        }
        "button" => format!(
            r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="#e9e9e9" stroke="#999"/><rect x="{}" y="{}" width="{}" height="{}" rx="3" fill="#2b2b2d"/><circle cx="{}" cy="{}" r="{}" fill="#111"/>"##,
            fs(x + w * 0.22),
            fs(y + h * 0.18),
            fs(w * 0.56),
            fs(h * 0.64),
            n(x + w / 2.0),
            n(y + h / 2.0),
            n(jmin(w, h) * 0.2)
        ),
        "shsock" => {
            // Treiber-Steckplatz auf dem Shield: gelbe Buchsenleisten, Mikroschritt-Brücken M0 M1 M2
            let mut s =
                format!(r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="2" fill="none" stroke="#f5f5f5" stroke-width="2"/>"##);
            s += &format!(
                r##"<rect x="{}" y="{}" width="14" height="{}" fill="#f2cf1d"/><rect x="{}" y="{}" width="14" height="{}" fill="#f2cf1d"/>"##,
                fs(x + 6.0),
                fs(y + 6.0),
                fs(h - 12.0),
                fs(x + w - 20.0),
                fs(y + 6.0),
                fs(h - 12.0)
            );
            for k in 0..8 {
                let py = y + 16.0 + k as f64 * ((h - 32.0) / 7.0);
                s += &format!(
                    r##"<rect x="{}" y="{}" width="6" height="6" fill="#222"/><rect x="{}" y="{}" width="6" height="6" fill="#222"/>"##,
                    fs(x + 10.0),
                    n(py - 3.0),
                    fs(x + w - 16.0),
                    n(py - 3.0)
                );
            }
            let jx = x + w / 2.0 - 34.0;
            let jy = y + h - 58.0;
            for k in 0..3 {
                let kx = jx + k as f64 * 24.0;
                s += &format!(
                    r##"<rect x="{}" y="{}" width="22" height="44" fill="none" stroke="#ffd2d2" stroke-width="1.6"/>"##,
                    n(kx),
                    n(jy)
                );
                s += &format!(
                    r##"<rect x="{}" y="{}" width="8" height="8" fill="#d4af37"/><rect x="{}" y="{}" width="8" height="8" fill="#d4af37"/>"##,
                    n(kx + 7.0),
                    n(jy + 6.0),
                    n(kx + 7.0),
                    n(jy + 28.0)
                );
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="middle" class="wr-silk" style="font-size:9px">M{k}</text>"#,
                    n(kx + 11.0),
                    n(jy - 4.0)
                );
                if ms.is_some_and(|m| m.m[k]) {
                    s += &format!(
                        r#"<rect x="{}" y="{}" width="16" height="36" rx="3" class="wr-jumper"/>"#,
                        n(kx + 3.0),
                        n(jy + 3.0)
                    );
                }
            }
            s + &format!(
                r#"<text x="{}" y="{}" class="wr-silk" style="font-size:9px">EN</text>"#,
                fs(x + 28.0),
                fs(y + 20.0)
            )
        }
        k => {
            format!(r#"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="4" class="wr-deco wr-deco-{k}"/>"#) + &label("wr-deco-t", 0.0)
        }
    }
}

/// Gehäuse eines Steckers je Bauform
fn conn_body(c: &BConn, x0: f64, y0: f64, w: f64, h: f64, stroke: &str, sw: f64) -> String {
    let (xs, ys, ws, hs, sws) = (fs(x0), fs(y0), fs(w), fs(h), fs(sw));
    if c.style_is("barrel") {
        // Hohlstecker-Buchse: schwarzer Block mit runder Öffnung, Pins darin
        return format!(
            r##"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="4" fill="#111214" stroke="{stroke}" stroke-width="{sws}"/><circle cx="{}" cy="{}" r="9" fill="#2a2d32" stroke="#555a61"/>"##,
            n(x0 + w / 2.0),
            n(y0 + h * 0.3)
        );
    }
    let body = c.body.as_deref().filter(|s| !s.is_empty());
    if c.style_is("screw") {
        return format!(
            r#"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="{}" stroke="{stroke}" stroke-width="{sws}"/>"#,
            body.unwrap_or("#1c1e22")
        );
    }
    if c.style_is("pads") {
        return format!(
            r#"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="7" fill="none" stroke="{stroke}" stroke-width="{sws}" stroke-dasharray="3 2"/>"#
        );
    }
    let fill = if c.style_is("xt") { "#e0a21e" } else { body.unwrap_or("#15181c") };
    format!(r#"<rect x="{xs}" y="{ys}" width="{ws}" height="{hs}" rx="3" fill="{fill}" stroke="{stroke}" stroke-width="{sws}"/>"#)
}

fn board_svg(hs: &Host, b: &Board, active: &[String], conn_comp: Option<&Vec<(String, String)>>, ms: Option<&MsView>) -> String {
    let mut s = match (&b.pcb, &b.outline) {
        (Some(pcb), Some(outline)) => {
            let pts: Vec<String> = outline.iter().map(|(px, py)| format!("{},{}", fs(BX + px), fs(BY + py))).collect();
            format!(
                r#"<path d="M{} Z" fill="{}" stroke="{}" stroke-width="2" stroke-linejoin="round"/>"#,
                pts.join(" L"),
                pcb.fill,
                pcb.edge
            )
        }
        (Some(pcb), None) => format!(
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="16" fill="{}" stroke="{}" stroke-width="2"/>"#,
            fs(BX - 8.0),
            fs(BY - 8.0),
            fs(b.w + 16.0),
            fs(b.h + 16.0),
            pcb.fill,
            pcb.edge
        ),
        _ => format!(
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="14" class="wr-board"/>"#,
            fs(BX - 8.0),
            fs(BY - 8.0),
            fs(b.w + 16.0),
            fs(b.h + 16.0)
        ),
    };
    s += &format!(
        r#"<text x="{}" y="{}" text-anchor="middle" class="wr-board-name">{}</text>"#,
        fs(BX + b.w / 2.0),
        fs(BY + b.h + 34.0),
        esc(&b.name)
    );
    for hl in b.holes.iter().flatten() {
        s += &format!(
            r##"<circle cx="{}" cy="{}" r="{}" fill="#d5d8dc"/><circle cx="{}" cy="{}" r="{}" fill="#0f1215"/>"##,
            fs(BX + hl.x),
            fs(BY + hl.y),
            fs(hl.r),
            fs(BX + hl.x),
            fs(BY + hl.y),
            n(hl.r * 0.55)
        );
    }
    for d in &b.deco {
        s += &deco_svg(d, ms);
    }
    // Shield: Jumper für die A-Achse (klont X/Y/Z): in der Reihe der Achse links A.STP, rechts A.DIR
    if let Some(mv) = ms {
        if mv.clone_on && b.id == "cnc-shield-v3" {
            let blk = b
                .deco
                .iter()
                .find(|d| d.kind == "pins" && d.cols == Some(4.0) && d.rows == Some(4.0));
            let r = "XYZ".find(mv.clone.as_str()).map(|i| i as f64);
            if let (Some(blk), Some(r)) = (blk, r) {
                let g = blk.gap.unwrap_or(PIN);
                let y = BY + blk.y + r * g;
                for c0 in [0.0, 2.0] {
                    s += &format!(
                        r#"<rect x="{}" y="{}" width="{}" height="16" rx="4" class="wr-jumper"/>"#,
                        n(BX + blk.x + c0 * g - 9.0),
                        n(y - 8.0),
                        n(g + 18.0)
                    );
                }
            }
        }
    }
    for c in &b.conns {
        let on = active.iter().any(|a| *a == c.id);
        let cc = conn_comp.and_then(|m| m.iter().find(|e| e.0 == c.id)).map(|e| e.1.as_str());
        let len = (c.pins.len() as f64 - 1.0) * c.pitch.unwrap_or(PIN);
        let (px, py) = conn_pad(c);
        let x0 = BX + c.x - 7.0 - px;
        let y0 = BY + c.y - 7.0 - py;
        let hz = c.dir == "h";
        let w = (if hz { len + 14.0 } else { 14.0 }) + 2.0 * px;
        let h = (if hz { 14.0 } else { len + 14.0 }) + 2.0 * py;
        let mark = match cc {
            Some(cc) => comp_color(cc),
            None if on => "var(--accent-color)",
            None => "",
        };
        // Stecker mit echter Gehäusefarbe: Markierung als Rahmen außen herum, damit die Farbe erkennbar bleibt
        let real = tr(&c.body) || tr(&c.style);
        let stroke = if real {
            "#000a"
        } else if !mark.is_empty() {
            mark
        } else {
            "#56606b"
        };
        let sw = if !real && !mark.is_empty() { 2.0 } else { 1.0 };
        s += &format!(
            r#"<g class="wr-conn{}{}" data-conn="{}"{}>"#,
            if on { " on" } else { "" },
            if conn_comp.is_some() { " pick" } else { "" },
            c.id,
            cc.map(|cc| format!(r#" data-comp="{cc}""#)).unwrap_or_default()
        );
        if real && !mark.is_empty() {
            s += &format!(
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="5" fill="none" stroke="{mark}" stroke-width="2.2" class="wr-mark"/>"#,
                fs(x0 - 3.5),
                fs(y0 - 3.5),
                fs(w + 7.0),
                fs(h + 7.0)
            );
        }
        s += &conn_body(c, x0, y0, w, h, stroke, sw);
        for (i, p) in c.pins.iter().enumerate() {
            let (ppx, ppy) = pin_pos(c, i);
            let mut tip = String::new();
            if !c.label.is_empty() {
                tip += &format!("{} · ", c.label);
            }
            tip += &p.label;
            if tr(&p.mcu) {
                tip += &format!(" · {}", p.mcu.as_deref().unwrap_or(""));
            }
            if tr(&p.func) {
                tip += &format!(" · {}", hs.fn_text(p.func.as_deref().unwrap_or("")));
            }
            let screw = c.style_is("screw");
            s += &format!(
                r#"<circle cx="{}" cy="{}" r="{}" class="wr-pin{}" data-end="b:{}.{}"><title>{}</title></circle>"#,
                fs(ppx),
                fs(ppy),
                if screw { "5.6" } else { "4.3" },
                if screw { " wr-pin-screw" } else { "" },
                esc(&c.id),
                esc(&p.k),
                esc(&tip)
            );
            if screw {
                s += &format!(
                    r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#555" stroke-width="1.4" pointer-events="none"/>"##,
                    fs(ppx - 3.5),
                    fs(ppy),
                    fs(ppx + 3.5),
                    fs(ppy)
                );
            }
            if c.pin_lbl == Some(false) {
                continue;
            }
            // Pin-Beschriftung
            if hz && c.pin_rot == Some(true) {
                // senkrecht, vom Stecker weg in die Platine hinein (Name steht dann außen)
                let below = c.lp_is("above");
                let ty = if below { ppy + 10.0 + py } else { ppy - 10.0 - py };
                let tx = fs(ppx + 3.0);
                s += &format!(
                    r#"<text x="{tx}" y="{}" text-anchor="{}" transform="rotate(-90 {tx} {})" class="wr-pinlbl">{}</text>"#,
                    n(ty),
                    if below { "end" } else { "start" },
                    n(ty),
                    esc(&p.label)
                );
            } else if hz {
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="middle" class="wr-pinlbl">{}</text>"#,
                    fs(ppx),
                    fs(if c.lp_is("above") { ppy + 18.0 + py } else { ppy - 10.0 - py }),
                    esc(&p.label)
                );
            } else {
                let right = if tr(&c.pin_side) {
                    c.pin_side.as_deref() == Some("right")
                } else {
                    !c.lp_is("left") && c.x < b.w / 2.0
                };
                let off = 11.0 + px;
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="{}" class="wr-pinlbl">{}</text>"#,
                    fs(if right { ppx + off } else { ppx - off }),
                    fs(ppy + 3.5),
                    if right { "start" } else { "end" },
                    esc(&p.label)
                );
            }
        }
        // Stecker-Name
        let lp = c.label_pos.as_deref().filter(|s| !s.is_empty()).unwrap_or("above");
        if c.rot == Some(true) {
            // senkrecht am Platinenrand, wie der Aufdruck auf dem Board
            let tx = n(x0 - 7.0);
            let ty = n(y0 + h / 2.0);
            s += &format!(
                r#"<text x="{tx}" y="{ty}" text-anchor="middle" transform="rotate(-90 {tx} {ty})" class="wr-connlbl wr-connlbl-rot">{}</text>"#,
                esc(&c.label)
            );
        } else if c.label.is_empty() {
            // kein Name (Beschriftung steht an den Pins)
        } else if hz && (lp == "left" || lp == "right") {
            s += &format!(
                r#"<text x="{}" y="{}" text-anchor="{}" class="wr-connlbl">{}</text>"#,
                n(if lp == "left" { x0 - 6.0 } else { x0 + w + 6.0 }),
                n(y0 + h / 2.0 + 4.0),
                if lp == "left" { "end" } else { "start" },
                esc(&c.label)
            );
        } else if hz {
            let ty = if lp == "below" {
                y0 + h
                    + (if c.pin_lbl == Some(false) || c.pin_rot == Some(true) {
                        14.0
                    } else {
                        22.0
                    })
            } else {
                y0 - 6.0
            };
            s += &format!(
                r#"<text x="{}" y="{}" text-anchor="middle" class="wr-connlbl">{}</text>"#,
                fs(x0 + w / 2.0),
                fs(ty),
                esc(&c.label)
            );
        } else {
            let right = c.x < b.w / 2.0;
            if lp == "above" {
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="middle" class="wr-connlbl">{}</text>"#,
                    fs(x0 + w / 2.0),
                    fs(y0 - 6.0),
                    esc(&c.label)
                );
            } else if lp == "below" {
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="middle" class="wr-connlbl">{}</text>"#,
                    fs(x0 + w / 2.0),
                    fs(y0 + h + 14.0),
                    esc(&c.label)
                );
            } else {
                // Abstand nach der längsten Pin-Beschriftung, damit nichts übereinander liegt
                let longest = c.pins.iter().fold(f64::NEG_INFINITY, |m, p| jmax(m, ulen(&p.label)));
                let off = 20.0 + longest * 5.8;
                s += &format!(
                    r#"<text x="{}" y="{}" text-anchor="{}" class="wr-connlbl">{}</text>"#,
                    n(if right { x0 + w + off } else { x0 - off }),
                    fs(y0 + h / 2.0 + 4.0),
                    if right { "start" } else { "end" },
                    esc(&c.label)
                );
            }
        }
        s += "</g>";
    }
    s
}

fn draw_hookup(hs: &Host, b: &Board, hk: &Hookup, bx: &mut Bx) -> String {
    let placed = place_parts(b, &hk.parts);
    for pl in &placed {
        bx.x0 = jmin(bx.x0, pl.x - 12.0);
        bx.y0 = jmin(bx.y0, pl.y - 12.0);
        bx.x1 = jmax(bx.x1, pl.x + pl.w + 12.0);
        bx.y1 = jmax(bx.y1, pl.y + pl.h + 12.0);
        // außen herum laufende Drähte brauchen Platz (zweite Reihe: Pins zeigen zum Board, Drähte laufen innen)
        if !pl.row2 && (pl.part.is_outer() || !outer_pins(&pl.part).is_empty()) {
            match pl.part.side.as_str() {
                "right" => bx.x1 = jmax(bx.x1, pl.x + pl.w + 56.0),
                "left" => bx.x0 = jmin(bx.x0, pl.x - 56.0),
                "bottom" => bx.y1 = jmax(bx.y1, pl.y + pl.h + 56.0),
                "top" => bx.y0 = jmin(bx.y0, pl.y - 56.0),
                _ => {}
            }
        }
    }
    // new Map(placed.map(p => [p.part.id, p])): bei gleicher Kennung gilt das letzte
    let by_id = |id: &str| placed.iter().rev().find(|p| p.part.id == id);
    let mut wires = String::new();
    let mut parts = String::new();
    let curve = |a: (f64, f64), z: (f64, f64), side: &str| -> String {
        let d = 60.0;
        let v = side == "left" || side == "right";
        let sx = if side == "left" {
            d
        } else if side == "right" {
            -d
        } else {
            0.0
        };
        let sy = if side == "top" {
            d
        } else if side == "bottom" {
            -d
        } else {
            0.0
        };
        let c1 = if v { (a.0 + sx, a.1) } else { (a.0, a.1 + sy) };
        let c2 = if v { (z.0 - sx * 0.6, z.1) } else { (z.0, z.1 - sy * 0.6) };
        format!(
            "M{},{} C{},{} {},{} {},{}",
            n(a.0),
            n(a.1),
            n(c1.0),
            n(c1.1),
            n(c2.0),
            n(c2.1),
            n(z.0),
            n(z.1)
        )
    };
    // Ein Kabel als Gruppe: unsichtbare breite Linie zum leichteren Treffen mit der Maus, Schatten, Farbe, Tooltip.
    // data-ends = beide Enden („p:teil.pin“ / „b:stecker.pin“) – Maus über Kabel oder Pin hebt es hervor
    let wire = |d: &str, color: &str, ends: &str, tip: &str, dot: &str| -> String {
        format!(
            r##"<g class="wr-w" data-ends="{}"><title>{}</title><path d="{d}" stroke="transparent" stroke-width="14" fill="none" pointer-events="stroke"/><path d="{d}" stroke="#0008" stroke-width="5" fill="none" class="wr-wire-sh"/><path d="{d}" stroke="{color}" stroke-width="3" fill="none" class="wr-wire" style="--wc:{color}"/>{dot}</g>"##,
            esc(ends),
            esc(tip)
        )
    };
    for pl in &placed {
        for w in &pl.part.wires {
            let Some(a) = pl.pins.get(&w.from) else {
                continue;
            };
            let z: Option<(f64, f64)>;
            let end_key: String;
            let end_name: String;
            let at = w.to.starts_with('@');
            if at {
                let rest = &w.to[1..];
                let mut it = rest.split('.');
                let pid = it.next().unwrap_or("");
                let pn = it.next().unwrap_or("undefined");
                let other = by_id(pid);
                z = other.and_then(|o| o.pins.get(pn));
                end_key = format!("p:{pid}.{pn}");
                end_name = match other {
                    Some(o) => format!("{} · {pn}", hs.part_name(&o.part)),
                    None => pn.to_string(),
                };
            } else {
                let bp = board_pin(b, &w.to);
                z = bp.map(|(x, y, _, _)| (x, y));
                end_key = format!("b:{}", w.to);
                end_name = match bp {
                    Some((_, _, c, i)) => {
                        let first = if c.label.is_empty() { &c.pins[i].label } else { &c.label };
                        format!("{first} · {}", c.pins[i].label)
                    }
                    None => w.to.clone(),
                };
            }
            let Some(z) = z else {
                continue;
            };
            let ends = format!("p:{}.{} {end_key}", pl.part.id, w.from);
            let tip = format!("{} · {}  →  {end_name}", hs.part_name(&pl.part), w.from);
            let explicit_outer = pl.part.outer_pins.as_ref().is_some_and(|o| o.contains(&w.from));
            let other_row2 = at && by_id(w.to[1..].split('.').next().unwrap_or("")).is_some_and(|o| o.row2);
            if at && (pl.row2 || other_row2) {
                // zweite Reihe: gerade von Reihe zu Reihe; zwischen zwei Geräten der zweiten Reihe ein Bogen im Spalt davor
                let side = pl.part.side.as_str();
                let (sx, sy) = match side {
                    "top" => (0.0, 1.0),
                    "bottom" => (0.0, -1.0),
                    "left" => (1.0, 0.0),
                    _ => (-1.0, 0.0),
                };
                let d = if pl.row2 && other_row2 {
                    let o = 30.0;
                    format!(
                        "M{},{} C{},{} {},{} {},{}",
                        n(a.0),
                        n(a.1),
                        n(a.0 + sx * o),
                        n(a.1 + sy * o),
                        n(z.0 + sx * o),
                        n(z.1 + sy * o),
                        n(z.0),
                        n(z.1)
                    )
                } else {
                    // p = Pin der zweiten Reihe, q = Pin der ersten; Steuerpunkte senkrecht zur Reihe
                    let (p, q) = if pl.row2 { (a, z) } else { (z, a) };
                    let k = GAP2 * 0.55;
                    format!(
                        "M{},{} C{},{} {},{} {},{}",
                        n(p.0),
                        n(p.1),
                        n(p.0 + sx * k),
                        n(p.1 + sy * k),
                        n(q.0 - sx * k),
                        n(q.1 - sy * k),
                        n(q.0),
                        n(q.1)
                    )
                };
                wires += &wire(&d, &w.color, &ends, &tip, "");
                continue;
            }
            if at && (pl.part.is_outer() || explicit_outer) {
                // zwischen zwei Bauteilen außen herum (z. B. Plasmaschneider/Pumpe an den Relais-Kontakt)
                let side = pl.part.side.as_str();
                let o = 46.0;
                let ox = if side == "left" {
                    -o
                } else if side == "right" {
                    o
                } else {
                    0.0
                };
                let oy = if side == "top" {
                    -o
                } else if side == "bottom" {
                    o
                } else {
                    0.0
                };
                let d = format!(
                    "M{},{} C{},{} {},{} {},{}",
                    n(a.0),
                    n(a.1),
                    n(a.0 + ox),
                    n(a.1 + oy),
                    n(z.0 + ox),
                    n(z.1 + oy),
                    n(z.0),
                    n(z.1)
                );
                wires += &wire(&d, &w.color, &ends, &tip, "");
                continue;
            }
            let dot = if at {
                String::new()
            } else {
                format!(r#"<circle cx="{}" cy="{}" r="3.4" fill="{}"/>"#, n(z.0), n(z.1), w.color)
            };
            wires += &wire(&curve(a, z, &pl.part.side), &w.color, &ends, &tip, &dot);
        }
    }
    for pl in &placed {
        parts += &format!(
            r#"<g class="wr-part"><rect x="{}" y="{}" width="{}" height="{}" rx="9" class="wr-partbox"/>"#,
            fs(pl.x),
            fs(pl.y),
            fs(pl.w),
            fs(pl.h)
        );
        parts += &format!(
            r#"<text x="{}" y="{}" text-anchor="middle" class="wr-partname">{}</text>"#,
            n(pl.x + pl.w / 2.0),
            fs(pl.y + 15.0),
            esc(&hs.part_name(&pl.part))
        );
        parts += &part_glyph(pl);
        let ops = outer_pins(&pl.part);
        for (nm, p) in pl.pins.entries() {
            parts += &format!(
                r#"<circle cx="{}" cy="{}" r="4" class="wr-ppin" data-end="p:{}.{}"/>"#,
                n(p.0),
                n(p.1),
                esc(&pl.part.id),
                esc(&nm)
            );
            let side = pl.part.side.as_str();
            // zweite Reihe: Pins an der Kante zum Board, Beschriftung innen im Kasten
            let outer = !pl.row2 && (ops.contains(&nm) || pl.part.is_outer());
            let (tx, ty, anchor) = if side == "left" || side == "right" {
                let towards_inside = (side == "left") != outer;
                (
                    if towards_inside { p.0 - 8.0 } else { p.0 + 8.0 },
                    p.1 + 3.5,
                    if towards_inside { "end" } else { "start" },
                )
            } else if !pl.row2 && ops.contains(&nm) {
                // Außenklemmen (Netz, Röhre, Umrichter): Beschriftung außerhalb des Kastens, sonst liegt sie oben auf dem Namen
                (p.0, if side == "top" { p.1 - 7.0 } else { p.1 + 14.0 }, "middle")
            } else {
                let below = (side == "top") != outer;
                (p.0, if below { p.1 - 7.0 } else { p.1 + 14.0 }, "middle")
            };
            parts += &format!(
                r#"<text x="{}" y="{}" text-anchor="{anchor}" class="wr-ppinlbl">{}</text>"#,
                n(tx),
                n(ty),
                esc(&nm)
            );
        }
        parts += "</g>";
    }
    wires + &parts
}

// ---------------------------------------------------------------------------------------------------------------------
// Seite
// ---------------------------------------------------------------------------------------------------------------------

struct State {
    board: String,
    level: String,
    comp: String,
    /// {drv, div, clone} als JavaScript-Objekt (Laden wie {...ms, ...JSON.parse(…)}, Merken mit allen Schlüsseln)
    ms: JsValue,
    sen_type: String,
    sen_volt: f64,
}

struct Ctx {
    host: Host,
    root: HtmlElement,
    st: RefCell<State>,
    hl: RefCell<String>,
    zoom: RefCell<Zoom>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Heranzoomen und Verschieben: nur der Ausschnitt (viewBox) ändert sich, die Zeichnung bleibt
// ---------------------------------------------------------------------------------------------------------------------

/// Ausschnitt x, y, Breite, Höhe
type Vb = (f64, f64, f64, f64);
const ZOOM_MAX: f64 = 8.0;

#[derive(Clone, Copy, Default)]
struct Zoom {
    /// ganzer Plan
    base: Vb,
    /// gerade sichtbar
    cur: Vb,
    /// Ziehen: Bildschirmpunkt und Ausschnitt-Ecke beim Anfassen
    drag: Option<(f64, f64, f64, f64)>,
}

/// Ausschnitt im ganzen Plan halten: höchstens ZOOM_MAX-fach, nie kleiner als der ganze Plan, gleiches Seitenverhältnis
fn clamp_vb(v: Vb, base: Vb) -> Vb {
    let w = jmax(base.2 / ZOOM_MAX, jmin(base.2, v.2));
    let h = w * base.3 / base.2;
    let x = jmax(base.0, jmin(base.0 + base.2 - w, v.0));
    let y = jmax(base.1, jmin(base.1 + base.3 - h, v.1));
    (x, y, w, h)
}
/// um den Faktor f zoomen (größer als 1: näher heran); der Punkt (px, py) bleibt, wo er ist
fn zoom_at(cur: Vb, base: Vb, px: f64, py: f64, f: f64) -> Vb {
    let k = 1.0 / f;
    clamp_vb((px - (px - cur.0) * k, py - (py - cur.1) * k, cur.2 * k, cur.3 * k), base)
}

fn svg_el(cx: &Ctx) -> Option<Element> {
    cx.root.query_selector(".wr-svg").ok().flatten()
}
/// Maßstab Bildschirm-Pixel je Plan-Einheit und linke obere Ecke des Plans auf dem Bildschirm (viewBox „meet“: mittig)
fn screen_scale(svg: &Element, cur: Vb) -> Option<(f64, f64, f64)> {
    let r = svg.get_bounding_client_rect();
    let s = jmin(r.width() / cur.2, r.height() / cur.3);
    if !(s > 0.0) || !s.is_finite() {
        return None;
    }
    Some((s, r.left() + (r.width() - cur.2 * s) / 2.0, r.top() + (r.height() - cur.3 * s) / 2.0))
}
fn to_svg(cx: &Ctx, client_x: f64, client_y: f64) -> Option<(f64, f64)> {
    let cur = cx.zoom.borrow().cur;
    let (s, ox, oy) = screen_scale(&svg_el(cx)?, cur)?;
    Some((cur.0 + (client_x - ox) / s, cur.1 + (client_y - oy) / s))
}
fn apply_zoom(cx: &Ctx) {
    let z = *cx.zoom.borrow();
    if let Some(svg) = svg_el(cx) {
        let _ = svg.set_attribute("viewBox", &format!("{} {} {} {}", n(z.cur.0), n(z.cur.1), n(z.cur.2), n(z.cur.3)));
        let _ = svg.class_list().toggle_with_force("wr-zoomed", z.cur.2 < z.base.2 - 1e-6);
    }
}
fn zoom_by(cx: &Ctx, f: f64, at: Option<(f64, f64)>) {
    {
        let mut z = cx.zoom.borrow_mut();
        let (px, py) = at.unwrap_or((z.cur.0 + z.cur.2 / 2.0, z.cur.1 + z.cur.3 / 2.0));
        z.cur = zoom_at(z.cur, z.base, px, py, f);
    }
    apply_zoom(cx);
}
fn zoom_fit(cx: &Ctx) {
    {
        let mut z = cx.zoom.borrow_mut();
        z.cur = z.base;
    }
    apply_zoom(cx);
}

fn sen_json(st: &State) -> String {
    format!(r#"{{"type":"{}","volt":{}}}"#, st.sen_type, fs(st.sen_volt))
}

/// Board aus dem, was das Programm schon weiß (zuletzt verbundenes Board / Flash-Seite)
fn guess_board() -> String {
    let re = |p: &str, s: &str| js_sys::RegExp::new(p, "i").test(s);
    let name = match store_get("cnc_craft_board_info") {
        Some(raw) if !raw.is_empty() => match js_sys::JSON::parse(&raw) {
            Ok(v) if !v.is_null() && !v.is_undefined() => {
                let nm = get(&v, "name");
                if nm.is_truthy() {
                    jstr(&nm)
                } else {
                    String::new()
                }
            }
            _ => return "cnc-shield-v3".into(),
        },
        _ => String::new(),
    };
    if re(r"DLC32\s*MAX", &name) {
        return "mks-dlc32-max".into();
    }
    if re("DLC32", &name) {
        return "mks-dlc32-v21".into();
    }
    let fl = store_get("cnc_craft_flash_board").unwrap_or_default();
    if boards::boards().iter().any(|b| b["id"] == fl) {
        return fl; // gleiche Kennung im Reiter „Board flashen“ (6pack, jackpot, mega-ramps …)
    }
    if fl == "mks-dlc32-max" {
        return "mks-dlc32-max".into();
    }
    if fl == "mks-dlc32" {
        return "mks-dlc32-v21".into();
    }
    if fl == "arduino-nano" {
        return "nano-shield-v4".into();
    }
    if re(r"V5\.?88", &name) || fl == "pibot-v588-ultra" {
        return "pibot-v588-ultra".into();
    }
    if re("PiBot|V49PB", &name) || fl == "pibot-v496-pro" {
        return "pibot-v496-pro".into();
    }
    "cnc-shield-v3".into()
}

fn render(cx: &Ctx) {
    let h = &cx.host;
    let (board_id, level, mut comp, ms, sen_type, sen_volt) = {
        let s = cx.st.borrow();
        (
            s.board.clone(),
            s.level.clone(),
            s.comp.clone(),
            s.ms.clone(),
            s.sen_type.clone(),
            s.sen_volt,
        )
    };
    let comps: Vec<String> = boards::COMPS.iter().map(|s| s.to_string()).collect();
    let optional = boards::OPTIONAL_COMPS;
    let bv = boards::board(&board_id);
    let b: Board = parse(bv);
    if comp != "overview" && !comps.contains(&comp) {
        comp = "overview".into();
        cx.st.borrow_mut().comp = comp.clone();
    }
    // Plan als Daten (leer: Übersicht oder gibt es auf diesem Board nicht)
    let mut hkv = if comp == "overview" { serde_json::Value::Null } else { bv["hookups"][&comp].clone() };
    let mut hk: Option<Hookup> = if hkv.is_null() { None } else { Some(parse(&hkv)) };
    // Endschalter / Längensensor: induktiver Sensor statt Schalter
    let sen_comp = hk.as_ref().is_some_and(|x| !tr(&x.unavailable)) && (comp == "limits" || comp == "probe");
    if sen_comp && sen_type != "mech" {
        hkv = boards::sensor_hookup(bv, &hkv, &sen_type, sen_volt);
        hk = Some(parse(&hkv));
    }
    // Mikroschritte / A-Klon nur in der Ansicht „Schrittmotoren“ zeichnen
    let drv = boards::driver(&jstr(&get(&ms, "drv")));
    let (st_div, st_m) = drv.ms(get(&ms, "div").as_f64().unwrap_or(f64::NAN));
    let st_div = f64::from(st_div);
    let is_shield = b.id == "cnc-shield-v3";
    let has_sockets = b.deco.iter().any(|d| d.kind == "shsock" || d.kind == "socket");
    let ms_clone = get(&ms, "clone");
    let ms_view = if comp == "motors" && has_sockets {
        let (on, txt) = if is_shield {
            (ms_clone.is_truthy(), jstr(&ms_clone))
        } else {
            (false, String::new())
        };
        Some(MsView {
            m: st_m,
            clone_on: on,
            clone: txt,
        })
    } else {
        None
    };

    // aktive Stecker
    let mut active: Vec<String> = Vec::new();
    let mut conn_comp: Option<Vec<(String, String)>> = None;
    if let Some(hk) = &hk {
        for p in &hk.parts {
            for w in &p.wires {
                if !w.to.starts_with('@') {
                    active.push(w.to.split('.').next().unwrap_or("").to_string());
                }
            }
        }
    } else {
        let mut m: Vec<(String, String)> = Vec::new();
        for c in &comps {
            if let Some(hc) = b.hookups.get(c) {
                for p in &hc.parts {
                    for w in &p.wires {
                        if !w.to.starts_with('@') {
                            let id = w.to.split('.').next().unwrap_or("").to_string();
                            if !m.iter().any(|e| e.0 == id) {
                                m.push((id, c.clone()));
                            }
                        }
                    }
                }
            }
        }
        conn_comp = Some(m);
    }

    // Auswahlliste wie beim Board-Flashen – nach Hersteller gruppiert
    let boards = boards::boards();
    let mut makers: Vec<String> = Vec::new();
    for x in boards {
        let mk = x["maker"].as_str().unwrap_or("").to_string();
        if !makers.contains(&mk) {
            makers.push(mk);
        }
    }
    makers.sort_by(|a, c| {
        let r = js_sys::JsString::from(a.as_str()).locale_compare(c, &Array::new(), &Object::new());
        r.cmp(&0)
    });

    // Ausschnitt: Board (+ Beschriftungen) und alle gezeichneten Bauteile
    let mut bx = Bx {
        x0: BX - 40.0,
        y0: BY - 30.0,
        x1: BX + b.w + 40.0,
        y1: BY + b.h + 50.0,
    };
    let mut svg_inner = board_svg(h, &b, &active, conn_comp.as_ref(), ms_view.as_ref());
    if let Some(hk) = &hk {
        if !tr(&hk.unavailable) {
            svg_inner += &draw_hookup(h, &b, hk, &mut bx);
        }
    }
    let vb = format!("{} {} {} {}", n(bx.x0), n(bx.y0), n(bx.x1 - bx.x0), n(bx.y1 - bx.y0));
    let base: Vb = (bx.x0, bx.y0, bx.x1 - bx.x0, bx.y1 - bx.y0);
    *cx.zoom.borrow_mut() = Zoom {
        base,
        cur: base,
        drag: None,
    };
    let light = b.pcb.as_ref().is_some_and(|p| p.light == Some(true));
    // Knöpfe zum Zoomen (oben rechts) und kurzer Hinweis (unten links)
    let zbtn = |z: &str, key: &str, sym: &str| {
        let t = esc(&h.t(key));
        format!(r#"<button type="button" class="wr-zbtn" data-zoom="{z}" title="{t}" aria-label="{t}">{sym}</button>"#)
    };
    let svg = format!(
        r#"<div class="wr-zoom" role="group">{}{}{}</div><div class="wr-zoom-hint">{}</div><svg class="wr-svg{}" viewBox="{vb}" xmlns="http://www.w3.org/2000/svg">{svg_inner}</svg>"#,
        zbtn("in", "wr.zoom.in", "+"),
        zbtn("out", "wr.zoom.out", "−"),
        zbtn("fit", "wr.zoom.fit", "⤢"),
        esc(&h.t("wr.zoom.hint")),
        if light { " wr-light" } else { "" }
    );

    // rechte Spalte
    let sen_data = |c: &str| {
        json!({
            "title": h.t("wr.sen.title"),
            "btns": [
                ["mech", h.t(if c == "probe" { "wr.sen.mechProbe" } else { "wr.sen.mech" }), sen_type == "mech"],
                ["npn", h.t("wr.sen.npn"), sen_type == "npn"],
                ["pnp", h.t("wr.sen.pnp"), sen_type == "pnp"],
            ],
            "volt": if sen_type != "mech" {
                {
                let vs: Vec<serde_json::Value> = [5.0, 12.0, 24.0].iter().map(|v| json!([fs(*v), format!("{} V", fs(*v)), *v == sen_volt])).collect();
                json!([h.t("wr.sen.volt"), vs])
            }
            } else { serde_json::Value::Null },
            "inputs": h.t(&format!("wr.sen.in.{}", b.inputs)),
        })
    };
    let ms_data = || {
        let on: Vec<usize> = (0..3).filter(|k| st_m[*k]).collect();
        let lst = on
            .iter()
            .map(|k| if is_shield { format!("M{k}") } else { (k + 1).to_string() })
            .collect::<Vec<_>>()
            .join(" + ");
        let div_name = |d: f64| if d == 1.0 { h.t("wr.ms.full") } else { format!("1/{}", fs(d)) };
        let drivers: Vec<serde_json::Value> = boards::DRIVERS.iter().map(|d| json!([d.id, d.name, d.id == drv.id])).collect();
        let mut divs: Vec<f64> = drv.steps.iter().map(|x| f64::from(x.0)).collect();
        divs.sort_by(|a, c| (a - c).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let clone = if is_shield {
            let cl: Vec<serde_json::Value> = ["", "X", "Y", "Z"]
                .iter()
                .map(|a| {
                    json!([
                        a,
                        if a.is_empty() {
                            h.t("wr.ms.cloneOff")
                        } else {
                            h.tv("wr.ms.cloneAxis", &[("axis", (*a).into())])
                        },
                        JsValue::from_str(a) == ms_clone
                    ])
                })
                .collect();
            json!([h.t("wr.ms.clone"), cl])
        } else {
            serde_json::Value::Null
        };
        let res = if is_shield {
            if on.is_empty() {
                h.t("wr.ms.noJumpers")
            } else {
                h.tv("wr.ms.jumpers", &[("list", lst.as_str().into())])
            }
        } else if on.is_empty() {
            h.t("wr.ms.noDip")
        } else {
            h.tv("wr.ms.dip", &[("list", lst.as_str().into())])
        };
        json!({
            "title": h.t("wr.ms.title"), "drv_l": h.t("wr.ms.driver"), "drivers": drivers,
            "div_l": h.t("wr.ms.div"),
            "divs": divs.iter().map(|d| json!([fs(*d), div_name(*d), *d == st_div])).collect::<Vec<_>>(),
            "clone": clone,
            "res": res,
            "tmc": if drv.id.starts_with("tmc") { json!(h.t("wr.ms.tmc")) } else { serde_json::Value::Null },
            "clone_on": if is_shield && ms_clone.is_truthy() { json!(h.tv("wr.ms.cloneOn", &[("axis", ms_clone.clone())])) } else { serde_json::Value::Null },
            "steps": h.tv("wr.ms.steps", &[
                ("div", fs(st_div).into()),
                ("belt", fs(200.0 * st_div / 40.0).into()),
                ("screw", fs(200.0 * st_div / 8.0).into()),
            ]),
        })
    };
    let side = match &hk {
        None => json!({
            "kind": "overview", "head": h.t("wr.overview"), "text": h.t("wr.overviewText"),
            "legend": comps.iter()
                .filter(|c| b.hookups.get(*c).is_some_and(|x| !tr(&x.unavailable)))
                .map(|c| json!([comp_color(c), h.t(&format!("wr.comp.{c}"))]))
                .collect::<Vec<_>>(),
            "facts": [[h.t("wr.fact.mcu"), b.mcu.clone()], [h.t("wr.fact.volt"), b.volt.clone()], [h.t("wr.fact.fw"), h.t(&b.fw)]],
            "warn": h.t("wr.safety"),
        }),
        Some(hk) => {
            let head = format!("{} {}", comp_icon(&hk.comp), h.t(&format!("wr.comp.{}", hk.comp)));
            let sen = if sen_comp { sen_data(&hk.comp) } else { serde_json::Value::Null };
            if tr(&hk.unavailable) {
                json!({ "kind": "na", "head": head, "sen": sen, "note": h.t(hk.unavailable.as_deref().unwrap_or("")) })
            } else {
                let mut rows = Vec::new();
                for p in &hk.parts {
                    for w in &p.wires {
                        if w.to.starts_with('@') {
                            continue;
                        }
                        let Some((_, _, c, i)) = board_pin(&b, &w.to) else {
                            continue;
                        };
                        let pin = &c.pins[i];
                        rows.push(json!({
                            "color": w.color,
                            "part": format!("{} · {}", h.part_name(p), w.from),
                            "board": format!("{}{}", if c.label.is_empty() { String::new() } else { format!("{} · ", c.label) }, pin.label),
                            "mcu": pin.mcu.as_deref().filter(|s| !s.is_empty()).unwrap_or("–"),
                            "func": h.fn_text(pin.func.as_deref().unwrap_or("")),
                        }));
                    }
                }
                let test = if b.only() {
                    serde_json::Value::Null
                } else {
                    json!(h.t(if b.maker == "Ruida" { "wr.test.ruida" } else { "wr.test" }))
                };
                // Teile und Einkauf: jedes Bauteil des Plans einmal, mit Anzahl, Kauf-Hinweis und geprüften Beispielen
                let buy: Vec<serde_json::Value> = buy_groups(&hk.parts)
                    .into_iter()
                    .map(|(p, n)| {
                        let eg = boards::buy_examples(&p.kind, &p.name);
                        json!({
                            "n": n, "name": h.part_name(&p), "text": h.t(&boards::buy_key(&p.kind, &p.name)),
                            "eg": eg.iter().map(|e| h.t("wr.buy.eg").replace("{eg}", e)).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                json!({
                    "kind": "full", "head": head, "sen": sen, "notes": h.steps(&hkv["notes"]),
                    "ms": if ms_view.is_some() { ms_data() } else { serde_json::Value::Null },
                    "beginner": level == "beginner", "steps_t": h.t("wr.steps"), "steps": h.steps(&hkv["steps"]),
                    "pin_t": h.t("wr.pinTable"),
                    "cols": [h.t("wr.col.part"), h.t("wr.col.board"), h.t("wr.col.mcu"), h.t("wr.col.fn")], "rows": rows,
                    "pro_t": h.t("wr.proNotes"), "pro": h.steps(&hkv["pro"]), "settings_t": h.t("wr.settings"),
                    "settings": hk.settings,
                    "test": test,
                    "buy_t": h.t("wr.buy"), "buy_intro": h.t("wr.buy.intro"), "buy": buy,
                })
            }
        }
    };

    let chips: Vec<serde_json::Value> = std::iter::once(json!({
        "comp": "overview", "text": format!("🗺️ {}", h.t("wr.overview")), "active": comp == "overview", "na": false, "color": null
    }))
    .chain(
        comps
            .iter()
            .filter(|c| (!optional.contains(&c.as_str()) && !b.only()) || b.hookups.contains_key(*c))
            .map(|c| {
                let hc = b.hookups.get(c);
                json!({
                    "comp": c, "text": format!("{} {}", comp_icon(c), h.t(&format!("wr.comp.{c}"))), "active": comp == *c,
                    "na": hc.is_none_or(|x| tr(&x.unavailable)), "color": comp_color(c),
                })
            }),
    )
    .collect();
    let page = json!({
        "board_l": h.t("wr.board"),
        "makers": makers.iter().map(|mk| json!({
            "group": mk,
            "items": boards.iter().filter(|x| x["maker"] == *mk).map(|x| {
                let s = |k: &str| x[k].as_str().unwrap_or("");
                json!([s("id"), format!("{} – {}", s("name"), s("mcu")), s("id") == b.id])
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "facts": format!("{} · {} · {}", b.mcu, b.volt, h.t(&b.fw)),
        "pro": level == "pro", "beginner_t": h.t("wr.level.beginner"), "pro_t": h.t("wr.level.pro"),
        "chips": chips,
        "svg": svg,
        "side": side,
        "foot": h.t(&b.source),
    });
    if let Err(e) = crate::wiringw::mount_wiring_page(cx.root.clone(), &page.to_string()) {
        web_sys::console::warn_2(&"Rust wiring page".into(), &e);
    }
}

/// Kabel hervorheben zurücknehmen
fn clear_hl(cx: &Ctx) {
    cx.hl.borrow_mut().clear();
    if let Ok(Some(svg)) = cx.root.query_selector(".wr-svg") {
        let _ = svg.class_list().remove_1("wr-hl");
    }
    if let Ok(l) = cx.root.query_selector_all(".wr-w.hl, [data-end].hl") {
        for i in 0..l.length() {
            if let Some(e) = l.item(i).and_then(|x| x.dyn_into::<Element>().ok()) {
                let _ = e.class_list().remove_1("hl");
            }
        }
    }
}

fn css_escape(s: &str) -> String {
    let css = get(&js_sys::global(), "CSS");
    jstr(&mtry(&css, "escape", &[s.into()]).unwrap_or(JsValue::UNDEFINED))
}

/// Maus über ein Kabel oder einen Pin -> dieses Kabel dick und leuchtend, die anderen blass
fn hover(cx: &Ctx, el: &Element) {
    let w = el.closest(".wr-w").ok().flatten();
    let end = if w.is_some() {
        None
    } else {
        el.closest("[data-end]").ok().flatten()
    };
    let key = if let Some(w) = &w {
        format!("w:{}", w.get_attribute("data-ends").unwrap_or_default())
    } else if let Some(e) = &end {
        // "e:" + getAttribute (null -> "null")
        format!("e:{}", e.get_attribute("data-end").unwrap_or_else(|| "null".into()))
    } else {
        String::new()
    };
    if key == *cx.hl.borrow() {
        return;
    }
    clear_hl(cx);
    if key.is_empty() {
        return;
    }
    let svg = cx.root.query_selector(".wr-svg").ok().flatten();
    let groups: Vec<Element> = if let Some(w) = w {
        vec![w]
    } else {
        let want = end.as_ref().and_then(|e| e.get_attribute("data-end")).unwrap_or_default();
        let mut v = Vec::new();
        if let Ok(l) = cx.root.query_selector_all(".wr-w") {
            for i in 0..l.length() {
                if let Some(g) = l.item(i).and_then(|x| x.dyn_into::<Element>().ok()) {
                    if g.get_attribute("data-ends").unwrap_or_default().split(' ').any(|k| k == want) {
                        v.push(g);
                    }
                }
            }
        }
        v
    };
    let Some(svg) = svg else {
        return;
    };
    if groups.is_empty() {
        return;
    }
    *cx.hl.borrow_mut() = key;
    let _ = svg.class_list().add_1("wr-hl");
    for g in &groups {
        let _ = g.class_list().add_1("hl");
        if let Some(p) = g.parent_node() {
            let _ = p.append_child(g); // nach vorne holen
        }
        let ends = g.get_attribute("data-ends").unwrap_or_default();
        for k in ends.split(' ') {
            if let Ok(l) = cx.root.query_selector_all(&format!(r#"[data-end="{}"]"#, css_escape(k))) {
                for i in 0..l.length() {
                    if let Some(e) = l.item(i).and_then(|x| x.dyn_into::<Element>().ok()) {
                        let _ = e.class_list().add_1("hl");
                    }
                }
            }
        }
    }
}

fn on_change(cx: &Ctx, t: &JsValue) {
    let id = jstr(&get(t, "id"));
    let value = || jstr(&get(t, "value"));
    if id == "wr-board" {
        let v = value();
        put(KEY_BOARD, &v);
        cx.st.borrow_mut().board = v;
        render(cx);
    }
    if id == "wr-sen-volt" {
        let v = parse_int(&value());
        let s = {
            let mut st = cx.st.borrow_mut();
            if v == 5.0 || v == 12.0 || v == 24.0 {
                st.sen_volt = v;
            }
            sen_json(&st)
        };
        put(KEY_SEN, &s);
        render(cx);
    }
    if id == "wr-drv" || id == "wr-div" || id == "wr-clone" {
        let ms = cx.st.borrow().ms.clone();
        if id == "wr-drv" {
            let v = value();
            set(&ms, "drv", &v.as_str().into());
            set(&ms, "div", &JsValue::from_f64(f64::from(boards::driver(&v).std)));
        }
        if id == "wr-div" {
            let d = parse_int(&value());
            set(&ms, "div", &JsValue::from_f64(if d.is_nan() || d == 0.0 { 16.0 } else { d }));
        }
        if id == "wr-clone" {
            set(&ms, "clone", &value().into());
        }
        put(KEY_MS, &json_str(&ms).unwrap_or_default());
        render(cx);
    }
}

fn on_click(cx: &Ctx, el: &Element) {
    if let Ok(Some(zb)) = el.closest("[data-zoom]") {
        match zb.get_attribute("data-zoom").as_deref() {
            Some("in") => zoom_by(cx, 1.5, None),
            Some("out") => zoom_by(cx, 1.0 / 1.5, None),
            _ => zoom_fit(cx),
        }
        return;
    }
    if let Ok(Some(lv)) = el.closest("[data-level]") {
        let level = if lv.get_attribute("data-level").as_deref() == Some("pro") {
            "pro"
        } else {
            "beginner"
        };
        cx.st.borrow_mut().level = level.into();
        put(KEY_LEVEL, level);
        render(cx);
        return;
    }
    if let Ok(Some(sb)) = el.closest("[data-sen]") {
        let v = sb.get_attribute("data-sen").unwrap_or_default();
        if v == "mech" || v == "npn" || v == "pnp" {
            let s = {
                let mut st = cx.st.borrow_mut();
                st.sen_type = v;
                sen_json(&st)
            };
            put(KEY_SEN, &s);
            render(cx);
        }
        return;
    }
    if let Ok(Some(cc)) = el.closest("[data-comp]") {
        let c = cc.get_attribute("data-comp").unwrap_or_default();
        put(KEY_COMP, &c);
        cx.st.borrow_mut().comp = c;
        render(cx);
    }
}

/// Seite „Anschlüsse“ einrichten (wie initWiringPage)
#[wasm_bindgen]
pub fn wiring_init(host: JsValue) {
    let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("wiring-page"))
    else {
        return;
    };
    let root: HtmlElement = root.unchecked_into();
    let host = Host(host);
    let mut board = lget(KEY_BOARD, "");
    if !boards::boards().iter().any(|b| b["id"] == board) {
        board = guess_board();
    }
    let level = if lget(KEY_LEVEL, "beginner") == "pro" { "pro" } else { "beginner" };
    let comp = lget(KEY_COMP, "overview");

    let mut ms = js_sys::JSON::parse(r#"{"drv":"a4988","div":16,"clone":""}"#).unwrap_or(JsValue::UNDEFINED);
    if let Ok(v) = js_sys::JSON::parse(&lget(KEY_MS, "{}")) {
        ms = assign(&[ms, v]);
    }
    let mut sen_type = "mech".to_string();
    let mut sen_volt = 24.0;
    if let Ok(v) = js_sys::JSON::parse(&lget(KEY_SEN, "{}")) {
        if !v.is_null() && !v.is_undefined() {
            if let Some(t) = get(&v, "type").as_string() {
                if t == "mech" || t == "npn" || t == "pnp" {
                    sen_type = t;
                }
            }
            if let Some(x) = get(&v, "volt").as_f64() {
                if x == 5.0 || x == 12.0 || x == 24.0 {
                    sen_volt = x;
                }
            }
        }
    }

    let cx = Rc::new(Ctx {
        host,
        root: root.clone(),
        st: RefCell::new(State {
            board,
            level: level.into(),
            comp,
            ms,
            sen_type,
            sen_volt,
        }),
        hl: RefCell::new(String::new()),
        zoom: RefCell::new(Zoom::default()),
    });

    let c = cx.clone();
    listen(&root, "change", move |e| {
        if let Some(t) = e.target() {
            on_change(&c, &t.into());
        }
    });
    let c = cx.clone();
    listen(&root, "click", move |e| {
        if let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) {
            on_click(&c, &el);
        }
    });
    let c = cx.clone();
    listen(&root, "mouseover", move |e| {
        if let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) {
            hover(&c, &el);
        }
    });
    let c = cx.clone();
    listen(&root, "mouseleave", move |_| clear_hl(&c));

    // Zoomen: Strg/⌘ + Mausrad oder zwei Finger auf dem Trackpad (kommt als Mausrad mit Strg); ohne Taste scrollt die Seite wie immer
    let c = cx.clone();
    let wheel = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
        let Some(we) = e.dyn_ref::<web_sys::WheelEvent>() else {
            return;
        };
        let in_svg = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|el| el.closest(".wr-svg").ok().flatten().is_some());
        if !in_svg || !(we.ctrl_key() || we.meta_key()) {
            return;
        }
        e.prevent_default();
        let dy = we.delta_y()
            * match we.delta_mode() {
                1 => 16.0,
                2 => 400.0,
                _ => 1.0,
            };
        let f = (-jmax(-50.0, jmin(50.0, dy)) * 0.01).exp();
        let at = to_svg(&c, f64::from(we.client_x()), f64::from(we.client_y()));
        zoom_by(&c, f, at);
    });
    let o = web_sys::AddEventListenerOptions::new();
    o.set_passive(false);
    let _ = root.add_event_listener_with_callback_and_add_event_listener_options("wheel", wheel.as_ref().unchecked_ref(), &o);
    wheel.forget();
    // Doppelklick: näher heran an der Stelle
    let c = cx.clone();
    listen(&root, "dblclick", move |e| {
        let Some(me) = e.dyn_ref::<web_sys::MouseEvent>() else {
            return;
        };
        let in_svg = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|el| el.closest(".wr-svg").ok().flatten().is_some());
        if in_svg {
            e.prevent_default();
            let at = to_svg(&c, f64::from(me.client_x()), f64::from(me.client_y()));
            zoom_by(&c, 2.0, at);
        }
    });
    // Ziehen verschiebt den Ausschnitt (nur wenn herangezoomt)
    let c = cx.clone();
    listen(&root, "pointerdown", move |e| {
        let Some(pe) = e.dyn_ref::<web_sys::PointerEvent>() else {
            return;
        };
        if pe.button() != 0 {
            return;
        }
        let Some(svg) = e.target().and_then(|t| t.dyn_into::<Element>().ok()).and_then(|el| el.closest(".wr-svg").ok().flatten()) else {
            return;
        };
        let mut z = c.zoom.borrow_mut();
        if z.cur.2 >= z.base.2 - 1e-6 {
            return;
        }
        z.drag = Some((f64::from(pe.client_x()), f64::from(pe.client_y()), z.cur.0, z.cur.1));
        let _ = svg.set_pointer_capture(pe.pointer_id());
        let _ = svg.class_list().add_1("wr-panning");
        e.prevent_default();
    });
    let c = cx.clone();
    listen(&root, "pointermove", move |e| {
        let Some(pe) = e.dyn_ref::<web_sys::PointerEvent>() else {
            return;
        };
        let z = *c.zoom.borrow();
        let Some((sx, sy, x0, y0)) = z.drag else {
            return;
        };
        let Some((s, _, _)) = svg_el(&c).and_then(|svg| screen_scale(&svg, z.cur)) else {
            return;
        };
        c.zoom.borrow_mut().cur = clamp_vb((x0 - (f64::from(pe.client_x()) - sx) / s, y0 - (f64::from(pe.client_y()) - sy) / s, z.cur.2, z.cur.3), z.base);
        apply_zoom(&c);
    });
    for ev in ["pointerup", "pointercancel"] {
        let c = cx.clone();
        listen(&root, ev, move |_| {
            c.zoom.borrow_mut().drag = None;
            if let Some(svg) = svg_el(&c) {
                let _ = svg.class_list().remove_1("wr-panning");
            }
        });
    }
    if let Some(w) = web_sys::window() {
        let c = cx.clone();
        listen(&w, "cnc-language-changed", move |_| render(&c));
    }
    render(&cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(board: &str, comp: &str) -> Vec<Placed> {
        let bv = boards::board(board);
        let b: Board = parse(bv);
        let hk: Hookup = parse(&bv["hookups"][comp]);
        place_parts(&b, &hk.parts)
    }
    fn find<'a>(v: &'a [Placed], id: &str) -> &'a Placed {
        v.iter().find(|p| p.part.id == id).unwrap()
    }

    #[test]
    fn inverter_sits_in_a_second_row_with_straight_wires() {
        let v = placed("6pack", "vevorSp");
        let (at1, srel, iso) = (find(&v, "at1"), find(&v, "srel"), find(&v, "iso"));
        assert!(at1.row2 && !srel.row2 && !iso.row2);
        // oben: weiter weg vom Board als Relais und Wandler, Pins an der unteren Kante
        assert!(at1.y + at1.h + GAP2 - 0.01 <= srel.y);
        for pn in ["X4", "COM", "VL1"] {
            assert_eq!(at1.pins.get(pn).unwrap().1, at1.y + at1.h);
        }
        // genau über ihren Zielen: X4 über Kontakt 14, VL1 über OUT+
        assert_eq!(at1.pins.get("X4").unwrap().0, srel.pins.get("14").unwrap().0);
        assert_eq!(at1.pins.get("VL1").unwrap().0, iso.pins.get("OUT+").unwrap().0);
        // COM zwischen seinen beiden Zielen, und die Reihenfolge der Pins kreuzt keine Drähte
        let com = at1.pins.get("COM").unwrap().0;
        let (a, b) = (iso.pins.get("OUT−").unwrap().0, srel.pins.get("11").unwrap().0);
        assert!(com >= a.min(b) - 0.01 && com <= a.max(b) + 0.01);
        assert!(at1.pins.get("VL1").unwrap().0 < com && com < at1.pins.get("X4").unwrap().0);
    }

    #[test]
    fn parts_with_a_board_wire_stay_in_the_first_row() {
        // Netzteil, Relais, Wandler hängen am Board: erste Reihe wie bisher
        for (board, comp) in [("6pack", "vevorSp"), ("6pack", "lathe"), ("cnc-shield-v3", "plasma"), ("cnc-shield-v3", "extdrv")] {
            for p in placed(board, comp) {
                assert_eq!(p.row2, in_row2(&p.part) && placed(board, comp).iter().any(|q| q.part.side == p.part.side && !in_row2(&q.part)), "{board} {comp} {}", p.part.id);
                if has_board_wire(&p.part) {
                    assert!(!p.row2);
                }
            }
        }
    }

    #[test]
    fn second_row_parts_never_overlap() {
        for b in boards::boards() {
            let id = b["id"].as_str().unwrap();
            for comp in boards::COMPS {
                if b["hookups"][comp].is_null() {
                    continue;
                }
                let v = placed(id, comp);
                for (i, p) in v.iter().enumerate() {
                    for q in &v[i + 1..] {
                        let apart = p.x + p.w <= q.x + 0.01 || q.x + q.w <= p.x + 0.01 || p.y + p.h <= q.y + 0.01 || q.y + q.h <= p.y + 0.01;
                        assert!(apart || !(p.row2 || q.row2), "{id} {comp}: {} / {}", p.part.id, q.part.id);
                    }
                }
            }
        }
    }

    #[test]
    fn pin_spots_follow_targets_and_keep_apart() {
        // genau gegenüber, wenn Platz ist
        assert_eq!(row2_pin_spots(&[Some(100.0), Some(200.0)], 50.0, 300.0), vec![100.0, 200.0]);
        // zu nah: 22 auseinander; Reihenfolge nach Ziel
        let s = row2_pin_spots(&[Some(110.0), Some(100.0)], 50.0, 300.0);
        assert!(s[1] < s[0] && (s[0] - s[1] - 22.0).abs() < 1e-9);
        // außerhalb: an den Rand (18 innen), ohne Ziel ans Ende
        let s = row2_pin_spots(&[None, Some(0.0)], 50.0, 300.0);
        assert_eq!(s, vec![90.0, 68.0]);
        // zu viele für den Platz: gleichmäßig verteilt
        assert_eq!(row2_pin_spots(&[Some(1.0), Some(1.0), Some(1.0)], 0.0, 60.0), vec![18.0, 30.0, 42.0]);
    }

    #[test]
    fn zoom_keeps_the_point_and_stays_inside_the_plan() {
        let base: Vb = (0.0, 0.0, 800.0, 400.0);
        let z = zoom_at(base, base, 200.0, 100.0, 2.0);
        assert_eq!(z, (100.0, 50.0, 400.0, 200.0));
        // nicht weiter weg als der ganze Plan, nicht näher als 8-fach
        assert_eq!(zoom_at(z, base, 0.0, 0.0, 0.1), base);
        let far = zoom_at(base, base, 400.0, 200.0, 100.0);
        assert!((far.2 - 100.0).abs() < 1e-9 && (far.3 - 50.0).abs() < 1e-9);
        // Verschieben bleibt im Plan
        assert_eq!(clamp_vb((-50.0, 900.0, 400.0, 200.0), base), (0.0, 200.0, 400.0, 200.0));
    }
}
