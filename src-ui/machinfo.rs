//! MASCHINE: BOARD-INFOS UND OVERRIDE-SCHRITTE IN RUST – vorher in src/machine.ts (parseInfoLine, overrideBytes,
//! fmtBuildDate, lastBoardInfo; gleiche Ergebnisse, gleiche Befehle).
//!
//! In machine.ts bleibt alles, woran ein Stopp hängt: Ereignisse der Maschine empfangen (Status, Alarm, Verbindung weg,
//! Job), Antworten den gesendeten Zeilen zuordnen, senden, Echtzeit-Bytes (Halt, Reset, Jog-Abbruch), Maschinenwechsel.
//! Hier nur Auswertung: was das Board über sich verrät ($I, [ESP800], Hostname) und welche Echtzeit-Bytes einen
//! Override (Vorschub / Spindel) auf einen Wert bringen.
use crate::fixw::{get, Host};
use js_sys::{Array, Function, JsString, Object, Reflect, RegExp, JSON};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const INFO_KEY: &str = "cnc_craft_board_info";
/// Override-Grenzen von GRBL (unter 10 % geht nicht – "aus" ist M5 bzw. Spindel-Stopp)
const OV_MIN: f64 = 10.0;
const OV_MAX: f64 = 200.0;
const FEED: [u8; 5] = [0x90, 0x91, 0x92, 0x93, 0x94]; // 100 %, +10, −10, +1, −1
const SPINDLE: [u8; 5] = [0x99, 0x9a, 0x9b, 0x9c, 0x9d];

/// Echtzeit-Bytes, um einen Override von `cur` auf `target` % zu bringen. GRBL kennt nur "100 %", ±10 % und ±1 % und
/// schneidet bei 10 / 200 % ab. Gesucht wird die kürzeste Folge (Breitensuche über die 191 möglichen Werte, mit genau
/// diesem Verhalten – auch das Abschneiden an den Grenzen wird genutzt). Kein gültiger Wert: nichts.
#[wasm_bindgen]
pub fn mi_override_bytes(kind: &str, cur: f64, target: f64) -> Array {
    override_bytes(kind, cur, target)
        .into_iter()
        .map(|b| JsValue::from(b as f64))
        .collect()
}
fn override_bytes(kind: &str, cur: f64, target: f64) -> Vec<u8> {
    let c = if kind == "feed" { FEED } else { SPINDLE };
    let clamp = |v: f64| OV_MIN.max(OV_MAX.min(js_sys::Math::round(v)));
    let (from, tgt) = (clamp(cur), clamp(target));
    if !from.is_finite() || !tgt.is_finite() || from == tgt {
        return vec![];
    }
    let step = |k: usize, v: f64| match k {
        0 => 100.0,
        1 => clamp(v + 10.0),
        2 => clamp(v - 10.0),
        3 => clamp(v + 1.0),
        _ => clamp(v - 1.0),
    };
    let key = |v: f64| v as i64;
    let mut prev: HashMap<i64, (f64, usize)> = HashMap::new(); // Wert -> (Vorgänger, Byte-Index)
    prev.insert(key(from), (from, usize::MAX));
    let mut q = vec![from];
    let mut i = 0;
    while i < q.len() {
        let v = q[i];
        i += 1;
        for k in 0..5 {
            let n = step(k, v);
            if prev.contains_key(&key(n)) {
                continue;
            }
            prev.insert(key(n), (v, k));
            if n == tgt {
                let mut out = vec![];
                let mut x = n;
                while x != from {
                    let (p, b) = prev[&key(x)];
                    out.insert(0, c[b]);
                    x = p;
                }
                return out;
            }
            q.push(n);
        }
    }
    vec![]
}

fn call_method(o: &JsValue, k: &str, args: &[JsValue]) -> JsValue {
    get(o, k)
        .dyn_into::<Function>()
        .ok()
        .and_then(|f| f.apply(o, &args.iter().collect::<Array>()).ok())
        .unwrap_or(JsValue::UNDEFINED)
}

/// "20250113" -> lokales Datum (wie `new Date(y, m − 1, d).toLocaleDateString()`)
#[wasm_bindgen]
pub fn mi_build_date(d: &str) -> String {
    let Some(m) = RegExp::new(r"^(\d{4})(\d{2})(\d{2})$", "").exec(d) else {
        return d.to_string();
    };
    // `+m[i]`
    let number: Function = Reflect::get(&js_sys::global(), &"Number".into())
        .unwrap_or(JsValue::UNDEFINED)
        .unchecked_into();
    let n = |i: u32| {
        number
            .call1(&JsValue::NULL, &m.get(i))
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::NAN)
    };
    let ctor: Function = Reflect::get(&js_sys::global(), &"Date".into())
        .unwrap_or(JsValue::UNDEFINED)
        .unchecked_into();
    let args = Array::of3(&n(1).into(), &(n(2) - 1.0).into(), &n(3).into());
    let date = Reflect::construct(&ctor, &args).unwrap_or(JsValue::UNDEFINED);
    call_method(&date, "toLocaleDateString", &[]).as_string().unwrap_or_default()
}

/// Zuletzt gesehene Board-Infos (auch ohne Verbindung, z. B. für "Board flashen"); null = keine
#[wasm_bindgen]
pub fn mi_last_board_info() -> JsValue {
    let raw = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(INFO_KEY).ok().flatten());
    match raw {
        Some(r) if !r.is_empty() => JSON::parse(&r).unwrap_or(JsValue::NULL),
        _ => JsValue::NULL,
    }
}

/// `s.trim()` wie in JS
fn trim(s: &str) -> String {
    JsString::from(s).trim().into()
}
/// `text.match(re)` ohne g: Treffer-Gruppen als Texte (None = kein Treffer)
fn matches(pat: &str, flags: &str, text: &str) -> Option<Vec<Option<String>>> {
    let m = RegExp::new(pat, flags).exec(text)?;
    Some(m.iter().map(|v| v.as_string()).collect())
}
fn test(pat: &str, flags: &str, text: &str) -> bool {
    RegExp::new(pat, flags).test(text)
}
fn set(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(o, &k.into(), &v.into());
}
fn gstr(o: &JsValue, k: &str) -> String {
    get(o, k).as_string().unwrap_or_default()
}

/// Info-Zeilen des Boards auswerten. true = etwas Neues erkannt.
/// host: machine, fl {espInfoRequested, welcomeRaw}, send(line, quiet), fire(type, data)
#[wasm_bindgen]
pub fn mi_parse_info(host: JsValue, text: &str) -> bool {
    let h = Host(host);
    let machine = get(&h.0, "machine");
    let fl = get(&h.0, "fl");
    let info = get(&machine, "info");
    let mut hit = false;
    if let Some(ver) = matches(r"^\[VER:(.*)\]$", "", text) {
        let body = ver[1].clone().unwrap_or_default();
        let parts: Vec<&str> = body.split(':').collect();
        let first = trim(parts[0]);
        let rest = trim(&parts[1..].join(":"));
        if first.contains(',') {
            // MKS: "1.0.10,20250113"
            let mut it = first.split(',');
            let v = it.next().unwrap_or("");
            let d = it.next().unwrap_or("");
            set(&info, "version", trim(v));
            set(&info, "date", trim(d));
        } else if let Some(m) = matches(r"^(.*)\.(\d{8})$", "", &first) {
            // GRBL: "1.1h.20190825"
            set(&info, "version", m[1].clone().unwrap_or_default());
            set(&info, "date", m[2].clone().unwrap_or_default());
        } else {
            set(&info, "version", first);
        }
        if !rest.is_empty() {
            set(&info, "name", rest);
        }
        hit = true;
    }
    if let Some(opt) = matches(r"^\[OPT:(.*)\]$", "", text) {
        let body = opt[1].clone().unwrap_or_default();
        let p: Vec<&str> = body.split(',').collect();
        set(&info, "options", p[0]);
        if let Some(rx) = p.get(2).filter(|s| !s.is_empty()) {
            let n = js_sys::parse_int(rx, 10);
            set(&info, "rx", if n.is_nan() || n == 0.0 { 0.0 } else { n });
        }
        hit = true;
    }
    if let Some(mks) = matches(r"MKS[ _]DLC32[ A-Za-z0-9_]*", "", text) {
        if gstr(&info, "name").is_empty() {
            set(&info, "name", trim(&mks[0].clone().unwrap_or_default().replace('_', " ")));
            hit = true;
        }
    }
    if let Some(fw) = matches(r"FW version:\s*([^,#\]]+)", "i", text) {
        set(&info, "fw", trim(&fw[1].clone().unwrap_or_default()));
        hit = true;
    }
    let host_m = matches(r"hostname:\s*([A-Za-z0-9_.-]+)", "i", text)
        .or_else(|| matches(r"^\$(?:System\/Hostname|ESP112|Hostname|300|320)=([A-Za-z0-9_.-]+)\s*$", "", text));
    if let Some(hm) = host_m {
        set(&info, "host", hm[1].clone().unwrap_or_default());
        hit = true;
    }
    if hit || test(r"^\[(VER|OPT|ESP|MSG:.*(MKS|Version))", "i", text) || test(r"FW (version|target|HW)", "i", text) {
        let raw: Array = get(&info, "raw").unchecked_into();
        if !raw.includes(&text.into(), 0) && raw.length() < 40 {
            raw.push(&text.into());
        }
    }
    if hit {
        let firmware = gstr(&machine, "firmware");
        if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let copy = Object::assign(&Object::new(), info.unchecked_ref::<Object>());
            set(&copy, "firmware", trim(&format!("{} {}", firmware, gstr(&machine, "version"))));
            set(&copy, "port", get(&machine, "port"));
            set(&copy, "seen", call_method(&js_sys::Date::new_0().into(), "toISOString", &[]));
            if let Ok(s) = JSON::stringify(&copy) {
                let _ = ls.set_item(INFO_KEY, &String::from(s));
            }
        }
        // ESP32-Boards (MKS, Grbl_ESP32, FluidNC) kennen zusätzlich [ESP800] mit Firmware-Details
        // (nicht grblHAL: auch mit grblHAL heißt eine MKS-Platine noch „MKS DLC32 …“ – [ESP800] gäbe dort Fehler 1)
        // FluidNC kennt [ESP800] nur in der WLAN-Fassung ("esp32-wifi", in 3.x "(wifi)", in der Startmeldung und in $I).
        // Die Bluetooth- und Funk-losen Fassungen antworten mit Fehler 3 – das sah bei jedem Verbinden wie ein Fehler aus.
        let name = gstr(&info, "name");
        let fluid_wifi = firmware == "FluidNC"
            && test(
                "wifi",
                "i",
                &format!("{} {} {}", gstr(&fl, "welcomeRaw"), gstr(&info, "version"), name),
            );
        let esp = firmware != "grblHAL" && (test("MKS", "i", &name) || firmware == "Grbl_ESP32" || fluid_wifi);
        if esp && !get(&fl, "espInfoRequested").is_truthy() && get(&machine, "connected").is_truthy() {
            set(&fl, "espInfoRequested", true);
            let send = get(&h.0, "send");
            let cb = Closure::once_into_js(move || {
                if let Some(f) = send.dyn_ref::<Function>() {
                    if let Ok(p) = f.call2(&JsValue::NULL, &"[ESP800]".into(), &true.into()) {
                        let noop = Closure::once_into_js(|| {});
                        call_method(&p, "catch", &[noop]);
                    }
                }
            });
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 100);
            }
        }
        h.call("fire", &["info".into(), info]);
    }
    hit
}
