//! GAMEPAD IN RUST – vorher tick / drive / run / readPad in src/gamepad.ts (gleiche Schritte, gleiche Reihenfolge,
//! gleiche Meldungen).
//!
//! Hier: das Gamepad lesen (Rust-Abfrage gamepad_read, sonst die Gamepad-Schnittstelle des Fensters), Knöpfe beim
//! Herunterdrücken auswerten, Sticks mit Totmann und „erst zurück in die Mitte“ und die kurzen `$J=`-Schritte
//! nachschieben. Regeln und Rechnungen wie bisher aus gamepadLogic.ts; Tempo und Schritte über jogNow/jogSure
//! (Rust rechnet, das Fenster prüft jede Antwort).
//!
//! Im Fenster (gamepad.ts) bleibt alles, was anhält: stopDrive (0x85), der Stopp-Knopf (stopNow), Fokus weg, Alarm,
//! Maschinenwechsel. Wirft dieser Takt einen Fehler, hält das Fenster die Fahrt selbst an. Der Zustand liegt in einem
//! JS-Objekt (`gs`), das beide Seiten lesen.
use crate::fixw::{arr, get, js_str, mcall, num, obj, Host};
use js_sys::{Array, Function, Promise, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const RUST_MAX_AGE_MS: f64 = 300.0; // ältere Antworten von Rust gelten nicht mehr (zählt wie „Gamepad weg“)

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn gs() -> JsValue {
    get(&host().0, "gs")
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
fn cfg() -> JsValue {
    host().call("cfg", &[])
}
fn stream() -> JsValue {
    get(&host().0, "streamState")
}
fn no_arm() -> JsValue {
    Array::of3(&false.into(), &false.into(), &false.into()).into()
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
/// `p.catch(e => log(`${t("log.error")} ${e}`))`
fn guard(p: JsValue) {
    let p = Promise::resolve(&p);
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(e) = JsFuture::from(p).await {
            let h = host();
            h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
        }
    });
}

#[wasm_bindgen]
pub fn gpad_init(host: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host)));
}

/// `parseFloat(machine.settings.get(key) ?? "")`, nur wenn endlich und > 0 (sonst undefined)
fn setting(key: &str) -> JsValue {
    let raw = mcall(&get(&machine(), "settings"), "get", &[key.into()]);
    let s = if raw.is_null() || raw.is_undefined() { String::new() } else { raw.as_string().unwrap_or_default() };
    let v = js_sys::Number::parse_float(&s);
    if v.is_finite() && v > 0.0 {
        v.into()
    } else {
        JsValue::UNDEFINED
    }
}

/// Rust fragen (nie zwei Anfragen gleichzeitig); die Antwort gilt beim nächsten Lesen
fn poll_rust() {
    let h = host();
    let s = gs();
    if !get(&h.0, "IN_TAURI").is_truthy() || get(&s, "rustBusy").is_truthy() {
        return;
    }
    set(&s, "rustBusy", true.into());
    let p = Promise::resolve(&h.call("readRust", &[]));
    wasm_bindgen_futures::spawn_local(async move {
        match JsFuture::from(p).await {
            Ok(pad) => {
                set(&s, "rustPad", pad);
                set(&s, "rustAt", now().into());
            }
            Err(_) => set(&s, "rustPad", JsValue::NULL),
        }
        set(&s, "rustBusy", false.into());
    });
}

fn read_pad(t: f64) -> JsValue {
    poll_rust();
    let s = gs();
    let rp = get(&s, "rustPad");
    if rp.is_truthy() && t - num(&s, "rustAt") <= RUST_MAX_AGE_MS {
        return rp;
    }
    // Gamepad-Schnittstelle des Fensters (Fehler = gesperrt: kein Gamepad)
    let nav = get(&js_sys::global(), "navigator");
    if let Ok(f) = get(&nav, "getGamepads").dyn_into::<Function>() {
        if let Ok(list) = f.call0(&nav) {
            if !list.is_null() && !list.is_undefined() {
                let it = js_sys::try_iter(&list).ok().flatten();
                for p in it.into_iter().flatten().flatten() {
                    if p.is_truthy() && get(&p, "connected").is_truthy() {
                        let buttons: Array = js_sys::Array::from(&get(&p, "buttons")).iter().map(|b| get(&b, "pressed")).collect();
                        let axes = js_sys::Array::from(&get(&p, "axes"));
                        return obj(&[
                            ("key", format!("web:{}", js_str(num(&p, "index"))).into()),
                            ("id", get(&p, "id")),
                            ("standard", (get(&p, "mapping").as_string().as_deref() == Some("standard")).into()),
                            ("buttons", buttons.into()),
                            ("axes", axes.into()),
                        ]);
                    }
                }
            }
        }
    }
    JsValue::NULL
}

fn context() -> JsValue {
    let h = host();
    let m = machine();
    let st = stream();
    let job = get(&m, "job");
    let doc = web_sys::window().and_then(|w| w.document());
    let focused = doc.as_ref().map(|d| d.has_focus().unwrap_or(false) && !d.hidden()).unwrap_or(false);
    let job_active = get(&job, "active").is_truthy();
    let busy = h.call("toolChangeBusy", &[]).is_truthy() || h.call("probeRunning", &[]).is_truthy() || h.call("macroRunning", &[]).is_truthy();
    let dialog = get(&gs(), "confirming").is_truthy() || crate::hjog::dialog_open();
    obj(&[
        ("connected", get(&m, "connected")),
        ("protocol", get(&m, "protocol")),
        ("state", get(&get(&m, "status"), "state")),
        ("jobActive", (job_active || get(&st, "isRunning").is_truthy()).into()),
        ("jobPaused", if job_active { get(&job, "paused") } else { get(&st, "isPaused") }),
        ("jobLoaded", (num(&get(&st, "loadedLines"), "length") > 0.0).into()),
        ("busy", busy.into()),
        ("dialog", dialog.into()),
        ("focused", focused.into()),
    ])
}

/// Ein Schritt, der schon unterwegs war, kann NACH dem 0x85 ankommen: meldet die Maschine kurz danach weiter „Jog“,
/// den Abbruch wiederholen (höchstens 5-mal)
fn retry_cancel(t: f64) {
    let s = gs();
    if get(&s, "driving").is_truthy() || num(&s, "cancelRetries") >= 5.0 || num(&s, "cancelAt") < 0.0 || t - num(&s, "lastRetry") < 200.0 {
        return;
    }
    let m = machine();
    if get(&m, "connected").is_truthy() && get(&get(&m, "status"), "state").as_string().as_deref() == Some("Jog") {
        set(&s, "cancelRetries", (num(&s, "cancelRetries") + 1.0).into());
        host().call("sendCancel", &[]);
    } else if t - num(&s, "cancelAt") > 1000.0 {
        set(&s, "cancelRetries", 5.into());
    }
}

fn drive(stick: &JsValue, t: f64) {
    let h = host();
    let s = gs();
    if !get(&s, "driving").is_truthy() {
        let m = machine();
        if !h.call("canStartDrive", &[get(&get(&m, "status"), "state"), t.into(), get(&s, "cancelAt")]).is_truthy() {
            return;
        }
        set(&s, "driving", true.into());
        set(&s, "jogEnd", mcall(&get(&get(&m, "status"), "wpos"), "slice", &[0.into(), 3.into()]));
        set(&s, "queuedUntil", t.into());
        set(&s, "edgeSeen", js_sys::Set::new(&JsValue::UNDEFINED).into());
        set(&s, "cancelRetries", 5.into());
    }
    // nur Rust plant (WebAssembly, jogRulesRust.ts prüft jede Antwort); ohne Plan: anhalten
    let caps: Array = ["$110", "$111", "$112"].iter().map(|k| setting(k)).collect();
    let vel = h.call("vel", &[stick.clone(), get(&s, "level")]);
    let v = h.call("cap", &[vel, caps.into()]);
    if v.is_null() || v.is_undefined() {
        return no_plan(&h, &s);
    }
    let vi = |i: u32| Reflect::get(&v, &i.into()).ok().and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    let hypot: Function = get(&get(&js_sys::global(), "Math"), "hypot").unchecked_into();
    let feed = hypot.call3(&JsValue::NULL, &vi(0).into(), &vi(1).into(), &vi(2).into()).ok().and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
    // accels.every(a => a) ? Math.min(...accels) : undefined (keine Achse bewegt: Math.min() = Infinity)
    let accels: Vec<JsValue> = (0..3).filter(|&i| {
        let x = vi(i);
        x != 0.0 && !x.is_nan()
    }).map(|i| setting(&format!("$12{i}"))).collect();
    let accel = if accels.iter().all(|a| a.is_truthy()) {
        accels.iter().fold(f64::INFINITY, |m, a| js_sys::Math::min(m, a.as_f64().unwrap_or(f64::NAN))).into()
    } else {
        JsValue::UNDEFINED
    };
    let ahead = h.call("lookahead", &[feed.into(), accel]).as_f64().unwrap_or(f64::NAN) * 1000.0;
    let max_inflight = num(&h.0, "MAX_INFLIGHT");
    let step_ms = num(&h.0, "STEP_S") * 1000.0;
    // höchstens 3 Schritte je Durchgang, damit nach einer Pause des Fensters nichts auf einmal losgeschickt wird
    for _ in 0..3 {
        if !(num(&s, "queuedUntil") - t < ahead && num(&s, "inflight") < max_inflight) {
            break;
        }
        let st = get(&machine(), "status");
        // Bett-Grenze nur ohne eigenen Nullpunkt (jogLimit.ts), referenziert dazu die Verfahrwege $130–$132
        let env = h.call("travelEnv", &[]);
        let bx = h.call("box", &[env]);
        // Liegt der Verfahrweg ganz außerhalb von 0 … Bett, gilt nur er (Issue #16)
        let bed = h.call("jogBed", &[h.call("bedSizeMm", &[]), get(&st, "mpos"), get(&st, "wpos"), bx.clone()]);
        let step = h.call("step", &[v.clone(), get(&s, "jogEnd"), bed.clone(), bx]);
        if step.is_null() || step.is_undefined() {
            return no_plan(&h, &s);
        }
        let seen = get(&s, "edgeSeen");
        for e in Array::from(&get(&step, "edges")).iter() {
            let axis = num(&e, "axis");
            let why = get(&e, "why");
            let key = format!(
                "{}{}{}",
                js_str(axis),
                why.as_string().unwrap_or_default(),
                if get(&e, "reached").is_truthy() { "true" } else { "false" }
            );
            if mcall(&seen, "has", &[key.clone().into()]).is_truthy() {
                continue;
            }
            mcall(&seen, "add", &[key.into()]);
            let ax: JsValue = ["X", "Y", "Z"].get(axis as usize).map(|a| JsValue::from(*a)).unwrap_or(JsValue::UNDEFINED);
            if why.as_string().as_deref() == Some("travel") {
                h.log(&h.tv("hj.travelEdge", &[("axis", ax)]));
            } else {
                let b = if axis != 0.0 && !axis.is_nan() { get(&bed, "h") } else { get(&bed, "w") };
                h.log(&h.tv(if get(&e, "reached").is_truthy() { "jog.atEdge" } else { "jog.toEdge" }, &[("axis", ax), ("b", b)]));
            }
        }
        let line = get(&step, "line");
        if !line.is_truthy() {
            return; // am Bettrand: nichts schicken, Fahrt bleibt „an“, bis der Stick zurückgeht
        }
        set(&s, "jogEnd", get(&step, "end"));
        set(&s, "queuedUntil", (js_sys::Math::max(num(&s, "queuedUntil"), t) + step_ms).into());
        set(&s, "inflight", (num(&s, "inflight") + 1.0).into());
        let gen = get(&s, "generation");
        let p = Promise::resolve(&h.call("sendAndWait", &[line, 3000.into(), true.into()]));
        let s2 = s.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let ack = JsFuture::from(p).await.unwrap_or(JsValue::UNDEFINED);
            if !js_sys::Object::is(&get(&s2, "generation"), &gen) {
                return;
            }
            set(&s2, "inflight", (num(&s2, "inflight") - 1.0).into());
            if !get(&ack, "ok").is_truthy() {
                // Fehler (z. B. Softlimit) oder keine Antwort: anhalten, Stick muss erst zurück in die Mitte
                let h = host();
                h.call("stopDrive", &[]);
                set(&s2, "armed", no_arm());
                h.log(&h.t("gp.jogFailed"));
            }
        });
    }
}

fn run(cmd: &str) {
    let h = host();
    let s = gs();
    let m = machine();
    match cmd {
        "speedUp" | "speedDown" => {
            let levels = get(&h.0, "SPEED_LEVELS");
            let n = num(&levels, "length");
            let l = js_sys::Math::min(n - 1.0, js_sys::Math::max(0.0, num(&s, "level") + if cmd == "speedUp" { 1.0 } else { -1.0 }));
            set(&s, "level", l.into());
            let f = Reflect::get(&levels, &(l as u32).into()).ok().and_then(|x| x.as_f64()).unwrap_or(f64::NAN);
            h.log(&h.tv("gp.speedLog", &[("p", (f * 100.0).into()), ("f", js_sys::Math::round(f * num(&cfg(), "maxFeed")).into())]));
        }
        "hold" => {
            h.call("stopNow", &[]);
        }
        "pause" | "resume" => {
            if get(&get(&m, "job"), "active").is_truthy() || get(&stream(), "isRunning").is_truthy() {
                h.call("pause", &[]);
            } else {
                guard(h.call("realtime", &[num(&get(&h.0, "RT"), "resume").into()]));
            }
        }
        "start" => {
            h.call("confirmStart", &[]);
        }
        "home" => guard(h.call("send", &["$H".into()])),
        "zeroXY" => {
            if h.call("isLathe", &[]).is_truthy() {
                h.log(&h.t("lathe.noMove"));
            } else {
                guard(h.call("send", &[h.call("zeroCommand", &["XY".into()])]));
            }
        }
        "zeroZ" => guard(h.call("send", &[h.call("zeroCommand", &["Z".into()])])),
        _ => {}
    }
}

fn view(fields: &[(&str, JsValue)]) {
    let h = host();
    let l = h.call("listener", &[]);
    if let Ok(f) = l.dyn_into::<Function>() {
        let _ = f.call1(&JsValue::NULL, &obj(fields));
    }
}

/// Ein Takt (alle TICK_MS): Gamepad lesen, Knöpfe auswerten, fahren oder anhalten
/// Rust (WebAssembly) hat die Fahrt nicht geplant: anhalten; der Stick muss erst zurück in die Mitte (sonst jede Runde neu)
fn no_plan(h: &Host, s: &JsValue) {
    h.call("stopDrive", &[]);
    set(s, "armed", no_arm());
    h.log(&h.t("jog.noRust"));
}

#[wasm_bindgen]
pub fn gpad_tick() {
    let h = host();
    let s = gs();
    let t = now();
    let c0 = cfg();
    let enabled = get(&c0, "enabled").is_truthy();
    if !enabled && !h.call("wanted", &[]).is_truthy() {
        set(&s, "prevButtons", JsValue::NULL);
        retry_cancel(t);
        return;
    }
    let pad = read_pad(t);
    let nav = get(&js_sys::global(), "navigator");
    let api = get(&h.0, "IN_TAURI").is_truthy() || get(&nav, "getGamepads").is_function();
    let c = context();
    let reason = h.call("blockReason", &[c.clone()]);

    if !pad.is_truthy() {
        h.call("stopDrive", &[]);
        set(&s, "prevButtons", JsValue::NULL);
        set(&s, "armed", no_arm());
        retry_cancel(t);
        view(&[
            ("api", api.into()),
            ("pad", JsValue::NULL),
            ("reason", reason),
            ("deadman", false.into()),
            ("driving", false.into()),
            ("level", get(&s, "level")),
        ]);
        return;
    }

    // anderes Gamepad oder andere Quelle: nichts vom alten Stand übernehmen (sonst falsche „gerade gedrückt“)
    let key = get(&pad, "key");
    if key.as_string() != get(&s, "lastPadKey").as_string() {
        set(&s, "lastPadKey", key);
        h.call("stopDrive", &[]);
        set(&s, "prevButtons", JsValue::NULL);
        set(&s, "armed", no_arm());
    }
    let buttons = get(&pad, "buttons");
    let btn = |i: f64| -> JsValue {
        if i.is_nan() || i < 0.0 {
            return JsValue::UNDEFINED;
        }
        Reflect::get(&buttons, &js_str(i).into()).unwrap_or(JsValue::UNDEFINED)
    };
    let held = |i: f64| i >= 0.0 && btn(i).as_bool() == Some(true);
    let deadman = enabled && held(num(&c0, "deadman"));

    if enabled {
        // Knöpfe: nur beim Herunterdrücken. Beim ersten Lesen zählt ein schon gedrückter Knopf nicht.
        let prev = get(&s, "prevButtons");
        if prev.is_truthy() {
            let cb = get(&c0, "buttons");
            for a in arr(&get(&h.0, "ACTIONS")) {
                let b = get(&cb, &a.as_string().unwrap_or_default());
                let bi = b.as_f64().unwrap_or(f64::NAN);
                if bi < 0.0 || !btn(bi).is_truthy() || Reflect::get(&prev, &js_str(bi).into()).unwrap_or(JsValue::UNDEFINED).is_truthy() {
                    continue;
                }
                let cmd = h.call("resolveAction", &[a, c.clone(), deadman.into()]);
                if let Some(cmd) = cmd.as_string().filter(|x| !x.is_empty()) {
                    run(&cmd);
                }
            }
        }

        // Sticks: Y und Z nach oben = plus (die Schnittstelle meldet oben als -1)
        let cb = get(&c0, "buttons");
        let z_btn = (if held(num(&cb, "zUp")) { 1.0 } else { 0.0 }) - (if held(num(&cb, "zDown")) { 1.0 } else { 0.0 });
        let axes = get(&pad, "axes");
        let ax = |i: u32| {
            let v = Reflect::get(&axes, &i.into()).unwrap_or(JsValue::UNDEFINED);
            if v.is_null() || v.is_undefined() {
                0.0
            } else {
                v.as_f64().unwrap_or(f64::NAN)
            }
        };
        let raw = [ax(0), -ax(1), -ax(3)];
        let dz = get(&c0, "deadzone");
        let values: Array = raw.iter().map(|v| h.call("stickValue", &[(*v).into(), dz.clone()])).collect();
        if z_btn != 0.0 {
            values.set(2, z_btn.into());
        }
        let armed = h.call("updateArmed", &[get(&s, "armed"), values.clone().into(), deadman.into()]);
        set(&s, "armed", armed.clone());
        let stick: Array = (0..3)
            .map(|i| if Reflect::get(&armed, &i.into()).unwrap_or(JsValue::UNDEFINED).is_truthy() { values.get(i) } else { 0.into() })
            .collect();
        // context() neu: der Knopf eben kann den Zustand geändert haben (z. B. Fenster geöffnet, Stopp)
        if h.call("isDriving", &[context(), deadman.into(), stick.clone().into()]).is_truthy() {
            drive(&stick.into(), t);
        } else {
            h.call("stopDrive", &[]);
        }
    } else {
        h.call("stopDrive", &[]);
    }
    retry_cancel(t);
    set(&s, "prevButtons", buttons);
    view(&[
        ("api", api.into()),
        ("reason", reason),
        ("deadman", deadman.into()),
        ("driving", get(&s, "driving")),
        ("level", get(&s, "level")),
        ("pad", pad),
    ]);
}

/// Lage für die Rückfrage vor dem Job-Start (confirmStart in gamepad.ts)
#[wasm_bindgen]
pub fn gpad_context() -> JsValue {
    context()
}
