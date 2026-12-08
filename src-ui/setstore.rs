//! EINSTELLUNGEN ÜBER UPDATES RETTEN – vorher in src/settingsStore.ts.
//!
//! Alle Einstellungen liegen im localStorage unter Schlüsseln mit "cnc_craft_". Der bleibt bei Updates normalerweise
//! erhalten – aber nicht immer. Deshalb:
//!   1. Beim Start (VOR allem anderen, siehe main.ts) wird die Einstellungs-Datei aus dem App-Datenordner gelesen
//!      (src-tauri/src/store.rs). Fehlt im localStorage ein Schlüssel, der in der Datei steht, wird er zurückgeholt.
//!      Was im localStorage steht, hat Vorrang. Ist die Datei kaputt, wird die neueste Tages-Sicherung genommen.
//!   2. Danach wird jede Änderung kurz gesammelt und als Ganzes in die Datei geschrieben (+ eine Sicherung pro Tag).
//! Konnte die Datei beim Start nicht gelesen werden, wird sie zur Sicherheit auch nicht überschrieben – sonst könnten
//! leere Standardwerte einen guten Stand ersetzen.
//! Das Anhängen an Storage.prototype.setItem/removeItem bleibt in der Hülle (braucht `this`); sie meldet jede Änderung
//! an einem "cnc_craft_"-Schlüssel mit settings_touched().
use crate::fixw::{get, obj};
use js_sys::{Array, Function, Object, Promise, Reflect, JSON};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

const PREFIX: &str = "cnc_craft_";
const FORMAT: &str = "cnc-craft-settings";
/// Schlüssel, die nicht mitgesichert werden (nur Kurzzeit-Merker)
const SKIP: &[&str] = &["cnc_craft_update_last_check"];

thread_local! {
    static INVOKE: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    static DIR: RefCell<String> = const { RefCell::new(String::new()) };
    static WRITABLE: Cell<bool> = const { Cell::new(false) };
    static TIMER: Cell<Option<i32>> = const { Cell::new(None) };
    static LAST: RefCell<String> = const { RefCell::new(String::new()) };
    static RESTORED: Cell<f64> = const { Cell::new(0.0) };
    static FIRE: Closure<dyn FnMut()> = Closure::new(|| {
        TIMER.with(|t| t.set(None));
        let _ = flush();
    });
}

fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
fn invoke(cmd: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = INVOKE
        .with(|i| i.borrow().clone())
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new("invoke is not a function")))?;
    let mut a = vec![JsValue::from(cmd)];
    a.extend_from_slice(args);
    f.apply(&JsValue::NULL, &a.into_iter().collect::<Array>())
}
fn storage() -> R<JsValue> {
    Reflect::get(&js_sys::global(), &"localStorage".into())
}
fn js_string(v: &JsValue) -> String {
    crate::edcmd::jstr(v)
}
fn skip(k: &str) -> bool {
    !k.starts_with(PREFIX) || SKIP.contains(&k)
}

/// Lesbare Einstellungs-Datei oder null
fn parse(text: &JsValue) -> Option<JsValue> {
    if !text.is_truthy() {
        return None;
    }
    let f = JSON::parse(&js_string(text)).ok()?;
    let data = get(&f, "data");
    (f.is_truthy() && get(&f, "format").as_string().as_deref() == Some(FORMAT) && data.is_truthy() && data.is_object()).then_some(f)
}

fn snapshot() -> Object {
    let data = Object::new();
    let _ = (|| -> R<()> {
        let ls = storage()?;
        let mut i = 0.0;
        while i < get(&ls, "length").as_f64().unwrap_or(0.0) {
            let k = mc(&ls, "key", &[i.into()])?;
            i += 1.0;
            let Some(ks) = k.as_string() else { continue };
            if ks.is_empty() || skip(&ks) {
                continue;
            }
            let v = mc(&ls, "getItem", &[k.clone()])?;
            if !v.is_null() {
                Reflect::set(&data, &k, &v)?;
            }
        }
        Ok(())
    })(); // gesperrt: was bis dahin gelesen ist
    data
}

#[wasm_bindgen]
pub fn settings_dir() -> String {
    DIR.with(|d| d.borrow().clone())
}
#[wasm_bindgen]
pub fn settings_restored() -> f64 {
    RESTORED.with(|r| r.get())
}
#[wasm_bindgen]
pub fn settings_writable() -> bool {
    WRITABLE.with(|w| w.get())
}

/// Beim Start: fehlende Einträge aus der Datei zurückholen. host = {invoke}. Liefert die Anzahl
#[wasm_bindgen]
pub fn settings_restore(host: JsValue) -> Promise {
    INVOKE.with(|i| *i.borrow_mut() = get(&host, "invoke"));
    future_to_promise(async move {
        let r = match invoke("settings_store_read", &[]) {
            Ok(p) => JsFuture::from(Promise::resolve(&p)).await.unwrap_or(JsValue::NULL),
            Err(_) => JsValue::NULL,
        };
        if !r.is_truthy() || !r.is_object() {
            return Ok(0.into()); // ohne Rust-Teil (z. B. im Browser): nichts tun, nichts schreiben
        }
        let d = get(&r, "dir");
        DIR.with(|x| *x.borrow_mut() = if d.is_truthy() { js_string(&d) } else { String::new() });
        WRITABLE.with(|w| w.set(true));
        let mut file = parse(&get(&r, "main"));
        if file.is_none() {
            let b = get(&r, "backups");
            if b.is_truthy() && !Array::is_array(&b) {
                // wie `(r.backups || []).map(...)` im alten Code
                return Err(js_sys::TypeError::new("(r.backups || []).map is not a function").into());
            }
            let list: Vec<Option<JsValue>> = if b.is_truthy() { Array::from(&b).iter().map(|t| parse(&t)).collect() } else { vec![] };
            file = list.into_iter().flatten().next();
        }
        let Some(file) = file else { return Ok(0.into()) };
        let mut n = 0.0;
        let _ = (|| -> R<()> {
            let ls = storage()?;
            for e in Object::entries(&get(&file, "data").unchecked_into()).iter() {
                let k = Reflect::get(&e, &0.into())?;
                let v = Reflect::get(&e, &1.into())?;
                let ks = js_string(&k);
                if skip(&ks) || !v.is_string() {
                    continue;
                }
                if mc(&ls, "getItem", &[k.clone()])?.is_null() {
                    mc(&ls, "setItem", &[k, v])?;
                    n += 1.0;
                }
            }
            Ok(())
        })(); // Speicher gesperrt
        RESTORED.with(|r| r.set(n));
        Ok(n.into())
    })
}

/// Jetzt in die Datei schreiben (nur wenn sich etwas geändert hat). Bis zum Warten läuft alles sofort
#[wasm_bindgen]
pub fn settings_flush() -> Promise {
    flush()
}

fn flush() -> Promise {
    if let Some(t) = TIMER.with(|t| t.take()) {
        if let Some(w) = web_sys::window() {
            w.clear_timeout_with_handle(t);
        }
    }
    if !WRITABLE.with(|w| w.get()) {
        return Promise::resolve(&JsValue::UNDEFINED);
    }
    let data = snapshot();
    // Leerer Speicher (z. B. gerade gelöscht) überschreibt nie einen guten Stand in der Datei
    if Object::keys(&data).length() == 0 {
        return Promise::resolve(&JsValue::UNDEFINED);
    }
    let body = js_string(&JSON::stringify(&data).map(JsValue::from).unwrap_or_default());
    if LAST.with(|l| *l.borrow() == body) {
        return Promise::resolve(&JsValue::UNDEFINED);
    }
    let saved = js_sys::Date::new_0().to_iso_string();
    let file = obj(&[("format", FORMAT.into()), ("version", 1.into()), ("saved", saved.into()), ("data", data.into())]);
    let text = JSON::stringify(&file).map(JsValue::from).unwrap_or_default();
    let started = invoke("settings_store_write", &[obj(&[("data", text)])]);
    future_to_promise(async move {
        let r = match started {
            Ok(p) => JsFuture::from(Promise::resolve(&p)).await,
            Err(e) => Err(e),
        };
        match r {
            Ok(_) => LAST.with(|l| *l.borrow_mut() = body),
            Err(e) => {
                let c = get(&js_sys::global(), "console");
                let _ = mc(&c, "warn", &["CNC Craft: Einstellungen konnten nicht in die Datei geschrieben werden".into(), e]);
            }
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Eine Änderung an einem "cnc_craft_"-Schlüssel: in 1,5 s schreiben
#[wasm_bindgen]
pub fn settings_touched() {
    if !WRITABLE.with(|w| w.get()) {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    if let Some(t) = TIMER.with(|t| t.take()) {
        w.clear_timeout_with_handle(t);
    }
    let id = FIRE.with(|f| w.set_timeout_with_callback_and_timeout_and_arguments_0(f.as_ref().unchecked_ref(), 1500).ok());
    TIMER.with(|t| t.set(id));
}

/// Spiegeln starten (nach dem Anhängen an Storage.prototype in der Hülle): beim Verlassen/Verstecken sofort sichern,
/// dann den ersten Stand schreiben
#[wasm_bindgen]
pub fn settings_mirror_start() {
    if !WRITABLE.with(|w| w.get()) {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    let unload = Closure::<dyn FnMut()>::new(|| {
        let _ = flush();
    });
    let _ = w.add_event_listener_with_callback("beforeunload", unload.into_js_value().unchecked_ref());
    if let Some(doc) = w.document() {
        let d2: JsValue = doc.clone().into();
        let vis = Closure::<dyn FnMut()>::new(move || {
            if get(&d2, "visibilityState").as_string().as_deref() == Some("hidden") {
                let _ = flush();
            }
        });
        let _ = doc.add_event_listener_with_callback("visibilitychange", vis.into_js_value().unchecked_ref());
    }
    // Erster Stand (z. B. nach dem allerersten Start oder nach dem Zurückholen)
    let _ = flush();
}
