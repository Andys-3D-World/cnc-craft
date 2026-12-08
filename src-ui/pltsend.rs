//! PLOTTER SENDEN IN RUST – vorher src/plotterSend.ts (gleiche Befehle an die App, gleiche Meldungen).
//!
//! Die HPGL-Datei geht direkt an einen Schneideplotter (src-tauri/src/plotsend.rs). Startet nur mit dem Knopf und
//! einem Ja in der Frage davor (fragt der Aufrufer). Hier: Starten, Fortschritt und Ende aus Rusts Ereignissen,
//! Fehlertexte, USB-Drucker-Liste. Das Anhalten (stopSend) bleibt im Fenster – Stopp wartet nie auf diesen Teil.
//! Der Zustand (sendState) bleibt ein JS-Objekt, das die Plotter-Seite liest. Nur in der App; NICHT an einem echten
//! Plotter probiert.
use crate::fixw::{get, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Promise, Reflect};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

fn host() -> Option<Host> {
    HOST.with(|h| h.borrow().as_ref().map(|h| Host(h.0.clone())))
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
/// Funktion des Fensters rufen; ein Fehler (auch ein geworfener) kommt zurück
fn c(h: &Host, k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(&h.0, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
/// `o.k(...args)` – Fehler kommen zurück
fn mcall(o: &JsValue, k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
async fn tick() {
    let _ = JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await;
}
async fn wait(x: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&x)).await
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        Reflect::get(&js_sys::global(), &"String".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn in_app(h: &Host) -> bool {
    h.call("inApp", &[]).is_truthy()
}
fn changed(h: &Host) {
    h.call("changed", &[]);
}

/// Rusts Ablehnung als Text für den Nutzer
fn error_text(h: &Host, e: &JsValue) -> String {
    let s = jstr(e);
    for (part, key) in [
        ("already-connected", "plt.send.portUsed"),
        ("plotter-busy", "plt.send.busy"),
        ("usb-notfound", "plt.send.usbNotFound"),
        ("usb-access", "plt.send.usbAccess"),
        ("usb-busy", "plt.send.usbBusy"),
        ("usb-noprinter", "plt.send.usbNoPrinter"),
        ("takes no more data", "plt.send.usbStuck"),
    ] {
        if s.contains(part) {
            return h.t(key);
        }
    }
    h.tv("plt.send.error", &[("e", s.into())])
}

/// Rusts Ereignisse: Fortschritt und Ende des Sendens
fn on_event(e: JsValue) {
    let Some(h) = host() else { return };
    let p = get(&e, "payload");
    let p = if p.is_truthy() { p } else { obj(&[]) };
    let st = get(&h.0, "sendState");
    let sent = get(&p, "sent");
    if sent.as_f64().is_some() {
        set(&st, "sent", sent);
        set(&st, "total", get(&p, "total"));
        set(&st, "waiting", get(&p, "waiting").is_truthy().into());
        changed(&h);
        return;
    }
    set(&st, "sending", false.into());
    set(&st, "waiting", false.into());
    if get(&p, "done").is_truthy() {
        h.log(&h.t("plt.send.done"));
    } else if get(&p, "stopped").is_truthy() {
        h.log(&h.t(if get(&p, "penUp").is_truthy() {
            "plt.send.stopped"
        } else {
            "plt.send.stoppedNoPu"
        }));
    } else {
        let err = get(&p, "error");
        if err.is_truthy() {
            h.log(&error_text(&h, &err));
        }
    }
    changed(&h);
}

/// Einmal auf Rusts Ereignisse horchen (nur in der App). Wie bisher: erst ab dem zweiten Augenblick (Laden des Moduls)
async fn listen_once(h: &Host) -> Result<(), JsValue> {
    if LISTENING.with(|l| l.get()) || !in_app(h) {
        return Ok(());
    }
    LISTENING.with(|l| l.set(true));
    let m = wait(c(h, "event", &[])?).await?;
    let cb = Closure::<dyn FnMut(JsValue)>::new(on_event).into_js_value();
    wait(mcall(&m, "listen", &["plotter-send".into(), cb])?).await?;
    Ok(())
}

/// host: t, log, inApp, core() (→ @tauri-apps/api/core), event() (→ @tauri-apps/api/event), sendState, settings(), changed
#[wasm_bindgen]
pub fn plt_send_init(h: JsValue) -> Promise {
    HOST.with(|x| *x.borrow_mut() = Some(Host(h)));
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::UNDEFINED);
    };
    promise_now(async move {
        listen_once(&h).await?;
        Ok(JsValue::UNDEFINED)
    })
}

#[wasm_bindgen]
pub fn plt_send_error_text(e: JsValue) -> String {
    host().map(|h| error_text(&h, &e)).unwrap_or_else(|| jstr(&e))
}

/// USB-Drucker, die Rust findet (außerhalb der App leer)
#[wasm_bindgen]
pub fn plt_usb_list() -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::from(Array::new()));
    };
    promise_now(async move {
        if !in_app(&h) {
            return Ok(Array::new().into());
        }
        let r = async {
            let m = wait(c(&h, "core", &[])?).await?;
            wait(mcall(&m, "invoke", &["plotter_usb_list".into()])?).await
        }
        .await;
        Ok(r.unwrap_or_else(|_| Array::new().into()))
    })
}

/// Senden starten (der Aufrufer hat vorher gefragt). Ergebnis: Fehlertext oder null.
#[wasm_bindgen]
pub fn plt_start(text: JsValue) -> Promise {
    let Some(h) = host() else { return Promise::resolve(&JsValue::NULL) };
    promise_now(async move {
        if !in_app(&h) {
            return Ok(h.t("plt.onlyApp").into());
        }
        let st = get(&h.0, "sendState");
        if get(&st, "sending").is_truthy() {
            return Ok(h.t("plt.send.busy").into());
        }
        let s = c(&h, "settings", &[])?;
        let port = get(&s, "port");
        if !port.is_truthy() {
            return Ok(h.t("plt.send.noPort").into());
        }
        listen_once(&h).await?;
        tick().await; // `await listenOnce()`
                      // `text.length` (UTF-16, wie im Fenster) – get() liest bei einfachen Texten nichts
        let len: JsValue = match text.as_string() {
            Some(t) => js_sys::JsString::from(t).length().into(),
            None => get(&text, "length"),
        };
        let run = async {
            let m = wait(c(&h, "core", &[])?).await?;
            for (k, v) in [
                ("sending", JsValue::TRUE),
                ("sent", 0.into()),
                ("total", len.clone()),
                ("waiting", JsValue::FALSE),
                ("port", port.clone()),
            ] {
                set(&st, k, v);
            }
            changed(&h);
            let args = obj(&[
                ("port", port.clone()),
                ("baud", get(&s, "baud")),
                ("flow", get(&s, "flow")),
                ("text", text.clone()),
            ]);
            wait(mcall(&m, "invoke", &["plotter_send".into(), args])?).await?;
            h.log(&h.tv("plt.send.started", &[("port", port.clone()), ("n", len.clone())]));
            Ok::<(), JsValue>(())
        };
        match run.await {
            Ok(()) => Ok(JsValue::NULL),
            Err(e) => {
                set(&st, "sending", false.into());
                changed(&h);
                Ok(error_text(&h, &e).into())
            }
        }
    })
}
