//! GEDRÜCKT HALTEN ZUM FAHREN IN RUST – vorher holdPress / tick / drive in src/holdJog.ts (gleiche Schritte, gleiche
//! Reihenfolge, gleiche Meldungen).
//!
//! Hier: beim Drücken prüfen, ob gefahren werden darf, im Takt (50 ms) die kurzen `$J=`-Schritte nachschieben und
//! jeden Takt prüfen, ob etwas die Fahrt sperrt (dann sofort beenden). Die Rechnungen (Tempo, Vorlauf, Verfahrweg,
//! nächster Schritt) laufen wie bisher über jogNow/jogSure: Rust rechnet, das Fenster prüft jede Antwort.
//!
//! Im Fenster (holdJog.ts) bleibt alles, was anhält: Loslassen, Jog-Abbruch (0x85), Stopp-Knöpfe, Maschinenwechsel –
//! die warten nie auf Rust. Der Zustand der Fahrt liegt in einem JS-Objekt (`hs`), das beide Seiten lesen.
use crate::fixw::{get, mcall, num, obj, Host};
use js_sys::{Array, Promise, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn hs() -> JsValue {
    get(&host().0, "hs")
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}
fn machine() -> JsValue {
    get(&host().0, "machine")
}
fn state() -> JsValue {
    get(&get(&machine(), "status"), "state")
}
fn arr3(v: &JsValue) -> JsValue {
    mcall(v, "slice", &[0.into(), 3.into()])
}

#[wasm_bindgen]
pub fn hj_init(host: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host)));
}

/// `parseFloat(machine.settings.get(key) ?? "")`, nur wenn endlich und > 0 (sonst undefined)
pub(crate) fn setting(key: &str) -> JsValue {
    let raw = mcall(&get(&machine(), "settings"), "get", &[key.into()]);
    let s = if raw.is_null() || raw.is_undefined() { String::new() } else { raw.as_string().unwrap_or_default() };
    let v = js_sys::Number::parse_float(&s);
    if v.is_finite() && v > 0.0 {
        v.into()
    } else {
        JsValue::UNDEFINED
    }
}

/// Ist gerade ein Fenster offen? (Das versteckte im DOM zählt nicht.)
pub(crate) fn dialog_open() -> bool {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return false };
    let Ok(list) = doc.query_selector_all(".dlg-overlay") else { return false };
    (0..list.length()).filter_map(|i| list.item(i)).any(|n| {
        let rects = mcall(&n, "getClientRects", &[]);
        num(&rects, "length") > 0.0
    })
}

fn context() -> JsValue {
    let h = host();
    let m = machine();
    let doc = web_sys::window().and_then(|w| w.document());
    let focused = doc.as_ref().map(|d| d.has_focus().unwrap_or(false) && !d.hidden()).unwrap_or(false);
    let job = get(&get(&m, "job"), "active").is_truthy() || get(&get(&h.0, "streamState"), "isRunning").is_truthy();
    let busy = h.call("toolChangeBusy", &[]).is_truthy() || h.call("probeRunning", &[]).is_truthy() || h.call("macroRunning", &[]).is_truthy();
    obj(&[
        ("connected", get(&m, "connected")),
        ("protocol", get(&m, "protocol")),
        ("firmware", get(&m, "firmware")),
        ("state", state()),
        ("jobActive", job.into()),
        ("busy", busy.into()),
        ("dialog", dialog_open().into()),
        ("focused", focused.into()),
    ])
}

fn log_t(k: &str, vars: &[(&str, JsValue)]) {
    let h = host();
    h.log(&if vars.is_empty() { h.t(k) } else { h.tv(k, vars) });
}
fn why_text(block: &JsValue) -> JsValue {
    host().t(&format!("hj.why.{}", block.as_string().unwrap_or_default())).into()
}

/// Knopf gedrückt. true = die Fahrt läuft an (onEnd kommt, wenn sie endet). false = geht gerade nicht (Meldung steht da)
#[wasm_bindgen]
pub fn hj_press(dir: JsValue, feed: JsValue, on_end: JsValue) -> bool {
    let h = host();
    let s = hs();
    if get(&s, "held").is_truthy() {
        return false; // ein zweiter Finger/Knopf fährt nicht zusätzlich
    }
    let d = Array::from(&dir);
    if !d.iter().any(|v| v.is_truthy()) {
        return false;
    }
    let c = context();
    let block = h.call("holdBlock", &[c.clone()]);
    match block.as_string().as_deref() {
        Some("notConnected") => {
            log_t("hj.demo", &[]);
            return false;
        }
        Some("protocol") => {
            log_t("hj.noProtocol", &[]);
            return false;
        }
        Some("alarm") => {
            log_t("m.unlockFirst", &[]);
            return false;
        }
        Some("job") => {
            log_t("m.why.job running", &[]);
            return false;
        }
        Some("state") => {
            log_t("m.jogNotIdle", &[("s", get(&c, "state"))]);
            return false;
        }
        Some(_) => {
            log_t("hj.blocked", &[("why", why_text(&block))]);
            return false;
        }
        None if block.is_truthy() => {
            log_t("hj.blocked", &[("why", why_text(&block))]);
            return false;
        }
        None => {}
    }
    set(&s, "held", obj(&[("dir", arr3(&dir)), ("feed", feed), ("onEnd", on_end)]));
    h.call("ensureTimer", &[]);
    hj_tick(); // ohne auf den nächsten Takt zu warten
    get(&s, "held").is_truthy()
}

/// Ein Takt: anhalten, anfahren, Schritte nachschieben oder den Abbruch wiederholen
#[wasm_bindgen]
pub fn hj_tick() {
    let h = host();
    let s = hs();
    let t = now();
    let held = get(&s, "held");
    let block = if held.is_truthy() { h.call("holdBlock", &[context()]) } else { JsValue::NULL };
    let action = h.call(
        "holdAction",
        &[held.is_truthy().into(), block.clone(), get(&s, "driving"), state(), t.into(), get(&s, "cancelAt")],
    );
    if action.as_string().as_deref() == Some("stop") || (held.is_truthy() && block.is_truthy()) {
        let why = if block.is_null() || block.is_undefined() { JsValue::UNDEFINED } else { block };
        h.call("endHold", &[why]);
        return;
    }
    if action.as_string().as_deref() == Some("start") {
        set(&s, "driving", true.into());
        set(&s, "jogEnd", arr3(&get(&get(&machine(), "status"), "wpos")));
        set(&s, "queuedUntil", t.into());
        set(&s, "inflight", 0.into());
        set(&s, "edgeSeen", js_sys::Set::new(&JsValue::UNDEFINED).into());
        set(&s, "cancelRetries", 5.into());
    }
    let driving = get(&s, "driving").is_truthy();
    if driving && held.is_truthy() {
        drive(&h, &s, &held, t);
        return;
    }
    if !held.is_truthy() && !driving {
        let o = obj(&[
            ("driving", driving.into()),
            ("connected", get(&machine(), "connected")),
            ("state", state()),
            ("retries", get(&s, "cancelRetries")),
            ("now", t.into()),
            ("lastSent", get(&s, "lastSent")),
            ("cancelAt", get(&s, "cancelAt")),
        ]);
        if h.call("shouldRetryCancel", &[o]).is_truthy() {
            set(&s, "cancelRetries", (num(&s, "cancelRetries") + 1.0).into());
            h.call("sendCancel", &[]);
        }
        // nichts mehr zu tun: Takt aus
        if num(&s, "cancelRetries") >= 5.0 || t - num(&s, "cancelAt") > 1000.0 {
            h.call("stopTimer", &[]);
        }
    }
}

/// Rust (WebAssembly) hat die Fahrt nicht geplant: anhalten, neu drücken nötig
fn no_plan(h: &Host) {
    h.call("endHold", &[]);
    log_t("jog.noRust", &[]);
}

fn drive(h: &Host, s: &JsValue, held: &JsValue, t: f64) {
    let feed = mcall(held, "feed", &[]);
    let caps: Array = ["$110", "$111", "$112"].iter().map(|k| setting(k)).collect();
    let accels: Array = ["$120", "$121", "$122"].iter().map(|k| setting(k)).collect();
    let dir = get(held, "dir");
    // nur Rust plant (WebAssembly, jogRulesRust.ts prüft jede Antwort); ohne Plan: anhalten, neu drücken nötig
    let v = h.call("vel", &[dir, feed, caps.into()]);
    if v.is_null() || v.is_undefined() {
        return no_plan(h);
    }
    let ahead = h.call("ahead", &[v.clone(), accels.into()]).as_f64().unwrap_or(f64::NAN);
    let max_inflight = num(&h.0, "MAX_INFLIGHT");
    let step_ms = num(&h.0, "STEP_S") * 1000.0;
    // höchstens 3 Schritte je Takt, damit nach einer Pause des Fensters nichts auf einmal losgeschickt wird
    for _ in 0..3 {
        if !(num(s, "queuedUntil") - t < ahead && num(s, "inflight") < max_inflight) {
            break;
        }
        let m = machine();
        let st = get(&m, "status");
        // eigener Nullpunkt: keine Bett-Grenze (jogLimit.ts)
        // Verfahrweg-Grenzen (Rust); ohne Antwort plant step nichts
        let env = h.call("travelEnv", &[]);
        let bx = h.call("box", &[env]);
        // Liegt der Verfahrweg ganz außerhalb von 0 … Bett, gilt nur er (Issue #16)
        let bed = h.call("jogBed", &[h.call("bedSizeMm", &[]), get(&st, "mpos"), get(&st, "wpos"), bx.clone()]);
        let from = get(s, "jogEnd");
        let step = h.call("step", &[v.clone(), from, bed.clone(), bx]);
        if step.is_null() || step.is_undefined() {
            return no_plan(h);
        }
        let seen = get(s, "edgeSeen");
        for e in Array::from(&get(&step, "edges")).iter() {
            let axis = num(&e, "axis");
            let why = get(&e, "why");
            let key = format!(
                "{}{}{}",
                crate::fixw::js_str(axis),
                why.as_string().unwrap_or_default(),
                if get(&e, "reached").is_truthy() { "true" } else { "false" }
            );
            if mcall(&seen, "has", &[key.clone().into()]).is_truthy() {
                continue;
            }
            mcall(&seen, "add", &[key.into()]);
            let ax: JsValue = ["X", "Y", "Z"].get(axis as usize).map(|a| JsValue::from(*a)).unwrap_or(JsValue::UNDEFINED);
            if why.as_string().as_deref() == Some("travel") {
                log_t("hj.travelEdge", &[("axis", ax)]);
            } else {
                let b = if axis != 0.0 && !axis.is_nan() { get(&bed, "h") } else { get(&bed, "w") };
                log_t(if get(&e, "reached").is_truthy() { "jog.atEdge" } else { "jog.toEdge" }, &[("axis", ax), ("b", b)]);
            }
        }
        let line = get(&step, "line");
        if !line.is_truthy() {
            return; // an der Grenze: nichts schicken, bis losgelassen wird
        }
        set(s, "jogEnd", get(&step, "end"));
        set(s, "queuedUntil", (js_sys::Math::max(num(s, "queuedUntil"), t) + step_ms).into());
        set(s, "inflight", (num(s, "inflight") + 1.0).into());
        let gen = get(s, "generation");
        let p = Promise::resolve(&h.call("sendAndWait", &[line, 3000.into(), true.into()]));
        let s2 = s.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let ack = JsFuture::from(p).await.unwrap_or(JsValue::UNDEFINED);
            if !js_sys::Object::is(&get(&s2, "generation"), &gen) {
                return;
            }
            set(&s2, "inflight", (num(&s2, "inflight") - 1.0).into());
            // Fehler (z. B. Softlimit, „nicht im Leerlauf“) oder keine Antwort: anhalten, neu drücken nötig
            if !get(&ack, "ok").is_truthy() {
                host().call("endHold", &["failed".into()]);
            }
        });
    }
}
