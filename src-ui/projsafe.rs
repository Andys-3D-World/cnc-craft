//! PROJEKT NICHT VERLIEREN – vorher in src/projectSafety.ts.
//!  - Fenstertitel zeigt "● " vor dem Namen, solange es ungespeicherte Änderungen gibt
//!  - Fenster schließen (roter Knopf, Cmd+W, Cmd+Q, Alt+F4): bei Änderungen fragen
//!    "Speichern / Nicht speichern / Abbrechen". Den laufenden Job hält der Rust-Teil der App danach sicher an
//!    (src-tauri/src/lib.rs: close_all bei WindowEvent::Destroyed) – daran ändert sich hier nichts
//!  - Automatische Sicherung: alle 90 s (nur wenn sich seitdem etwas geändert hat) in den App-Datenordner
//!    (store.rs, recovery.json). Bei normalem Schließen/Speichern wird sie gelöscht – liegt sie beim Start
//!    noch da, ist das Programm abgestürzt -> "Wiederherstellen?"
//! Hülle: {invoke, getCurrentWindow, t, currentLanguage, isDirty, changeCount, onDirtyChange, markClean, clearRecovery,
//! guardUnsaved, projectName, recoveryText, restoreRecovered, askChoice, openStartPage, flushSettings}
use crate::fixw::{get, obj, Host};
use js_sys::{Array, Function, Promise, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, spawn_local, JsFuture};

type R<T> = Result<T, JsValue>;

const AUTOSAVE_MS: i32 = 90_000;

/// Zustand eines Programmlaufs (vorher die Modul-Variablen)
struct St {
    base_title: RefCell<String>,
    /// Stand der letzten automatischen Sicherung
    saved_seq: Cell<f64>,
    writing: Cell<bool>,
}

thread_local! {
    static NOOP: Closure<dyn FnMut(JsValue)> = Closure::new(|_: JsValue| {});
}

fn hc(h: &Host, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h.0, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn t(h: &Host, k: &str, vars: Option<JsValue>) -> R<JsValue> {
    let mut a = vec![JsValue::from(k)];
    if let Some(v) = vars {
        a.push(v);
    }
    hc(h, "t", &a)
}
/// console.warn / console.error zur Laufzeit holen (wie im alten Code)
fn console(kind: &str, args: &[JsValue]) {
    let c = get(&js_sys::global(), "console");
    let _ = mc(&c, kind, args);
}
/// `String(v)` wie im Vorlagen-Text
fn js_str(v: &JsValue) -> String {
    crate::edcmd::jstr(v)
}
fn noop_catch(p: &JsValue) {
    if let Some(p) = p.dyn_ref::<Promise>() {
        NOOP.with(|f| {
            let _ = p.catch(f);
        });
    }
}

fn update_title(h: &Host, st: &St) -> R<()> {
    let name = hc(h, "projectName", &[])?;
    let base = st.base_title.borrow().clone();
    let title = if !name.is_truthy() && !hc(h, "isDirty", &[])?.is_truthy() {
        base
    } else {
        let dot = if hc(h, "isDirty", &[])?.is_truthy() { "● " } else { "" };
        let shown = if name.is_truthy() { name } else { t(h, "proj.untitled", None)? };
        format!("{dot}{} – {base}", js_str(&shown))
    };
    let win = hc(h, "getCurrentWindow", &[])?;
    let p = mc(&win, "setTitle", &[title.into()])?;
    noop_catch(&p);
    Ok(())
}

/// Wie die alte async-Funktion: bis zum ersten Warten läuft alles sofort im Takt des Zeitgebers
fn autosave(h: Host, st: Rc<St>) {
    let dirty = || hc(&h, "isDirty", &[]).map(|v| v.is_truthy()).unwrap_or(false);
    let count = || hc(&h, "changeCount", &[]).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
    if st.writing.get() || !dirty() || count() == st.saved_seq.get() {
        return;
    }
    st.writing.set(true);
    let seq = count();
    let started = hc(&h, "recoveryText", &[])
        .and_then(|data| hc(&h, "invoke", &["recovery_write".into(), obj(&[("data", data)])]));
    let p = match started {
        Ok(p) => p,
        Err(e) => {
            // sofort, wie try/catch/finally vor dem ersten Warten
            console("warn", &["[Recovery]".into(), e]);
            st.writing.set(false);
            return;
        }
    };
    spawn_local(async move {
        match aw(p).await {
            Ok(_) => st.saved_seq.set(seq),
            Err(e) => console("warn", &["[Recovery]".into(), e]),
        }
        st.writing.set(false);
    });
}

async fn offer_restore(h: &Host, log: &JsValue) -> R<bool> {
    let rec = match async { aw(hc(h, "invoke", &["recovery_read".into()])?).await }.await {
        Ok(r) => r,
        Err(_) => return Ok(false),
    };
    if !rec.is_truthy() {
        return Ok(false);
    }
    let saved = get(&rec, "saved");
    let ms = js_sys::Number::from(saved).value_of() * 1000.0;
    let lang = js_str(&hc(h, "currentLanguage", &[])?);
    let when: String = js_sys::Date::new(&ms.into()).to_locale_string(&lang, &JsValue::UNDEFINED).into();
    let title = t(h, "recover.title", None)?;
    let text = t(h, "recover.text", Some(obj(&[("time", when.into())])))?;
    let discard = obj(&[("key", "discard".into()), ("label", t(h, "recover.discard", None)?), ("cancel", true.into())]);
    let restore = obj(&[("key", "restore".into()), ("label", t(h, "recover.restore", None)?), ("primary", true.into())]);
    let choices: Array = [discard, restore].iter().collect();
    let r = aw(hc(h, "askChoice", &[title, text, choices.into()])?).await?;
    if r.as_string().as_deref() == Some("restore") {
        aw(hc(h, "restoreRecovered", &[get(&rec, "data")])?).await?;
        let msg = t(h, "recover.done", None)?;
        if let Some(f) = log.dyn_ref::<Function>() {
            f.call1(&JsValue::NULL, &msg)?;
        } else {
            return Err(js_sys::TypeError::new("log is not a function").into());
        }
        return Ok(true);
    }
    aw(hc(h, "clearRecovery", &[])?).await?;
    Ok(false)
}

/// Schließen-Wunsch: fragen, dann selbst schließen. Im Zweifel trotzdem schließen – nie ein Fenster, das nicht zugeht
/// `asked` = Ergebnis von guardUnsaved(), schon im selben Schritt wie der Klick gerufen (wie im alten Code)
async fn on_close(h: Host, win: JsValue, closing: Rc<Cell<bool>>, asked: R<JsValue>) -> R<JsValue> {
    let run = async {
        let go = aw(asked?).await?; // Abbrechen (oder Speichern abgebrochen): Programm bleibt offen
        if go.is_truthy() {
            hc(&h, "markClean", &[])?;
            aw(hc(&h, "clearRecovery", &[])?).await?;
            match hc(&h, "flushSettings", &[]) {
                Ok(p) => {
                    // `.catch(() => {})` am Versprechen; wirft flushSettings sofort, gilt das wie ein Fehler oben
                    let _ = aw(p).await;
                }
                Err(e) => return Err(e),
            }
        }
        Ok::<JsValue, JsValue>(go)
    };
    let go = match run.await {
        Ok(g) => g.is_truthy(),
        Err(err) => {
            console("error", &[err]);
            true
        }
    };
    closing.set(false);
    if go {
        aw(mc(&win, "destroy", &[])?).await?;
    }
    Ok(JsValue::UNDEFINED)
}

async fn init(h: Host, log: JsValue) -> R<JsValue> {
    let st = Rc::new(St { base_title: RefCell::new("CNC Craft".into()), saved_seq: Cell::new(-1.0), writing: Cell::new(false) });
    let win = hc(&h, "getCurrentWindow", &[])?;
    let title = async { aw(mc(&win, "title", &[])?).await }.await;
    if let Ok(v) = title {
        if v.is_truthy() {
            *st.base_title.borrow_mut() = js_str(&v);
        }
    }
    let (h2, st2) = (h.clone(), st.clone());
    let upd = Closure::<dyn FnMut()>::new(move || {
        if let Err(e) = update_title(&h2, &st2) {
            wasm_bindgen::throw_val(e);
        }
    });
    hc(&h, "onDirtyChange", &[upd.into_js_value()])?;
    update_title(&h, &st)?;

    let closing = Rc::new(Cell::new(false));
    let (h3, w3) = (h.clone(), win.clone());
    let handler = Closure::<dyn FnMut(JsValue) -> Promise>::new(move |e: JsValue| {
        // selbst schließen (nach der Frage) – sonst schließt Tauri sofort
        if let Err(e) = mc(&e, "preventDefault", &[]) {
            return Promise::reject(&e);
        }
        if closing.get() {
            return Promise::resolve(&JsValue::UNDEFINED);
        }
        closing.set(true);
        match hc(&h3, "guardUnsaved", &[]) {
            Ok(asked) => future_to_promise(on_close(h3.clone(), w3.clone(), closing.clone(), Ok(asked))),
            Err(err) => {
                // wirft sofort: wie catch/finally vor dem ersten Warten – im Zweifel trotzdem schließen
                console("error", &[err]);
                closing.set(false);
                match mc(&w3, "destroy", &[]) {
                    Ok(p) => {
                        let p = Promise::resolve(&p);
                        future_to_promise(async move {
                            JsFuture::from(p).await?;
                            Ok(JsValue::UNDEFINED)
                        })
                    }
                    Err(e) => Promise::reject(&e),
                }
            }
        }
    });
    aw(mc(&win, "onCloseRequested", &[handler.into_js_value()])?).await?;

    let (h4, st4) = (h.clone(), st.clone());
    let tick = Closure::<dyn FnMut()>::new(move || autosave(h4.clone(), st4.clone()));
    let set_interval: Function = Reflect::get(&js_sys::global(), &"setInterval".into())?.dyn_into()?;
    set_interval.call2(&js_sys::global(), &tick.into_js_value(), &AUTOSAVE_MS.into())?;

    if !offer_restore(&h, &log).await? {
        let p = hc(&h, "openStartPage", &[true.into()])?;
        noop_unhandled(&p);
    }
    Ok(JsValue::UNDEFINED)
}

/// `void p` – das Ergebnis wird nicht abgewartet (Fehler bleiben wie bisher unbehandelt sichtbar)
fn noop_unhandled(_p: &JsValue) {}

#[wasm_bindgen]
pub fn project_safety_init(host: JsValue, log: JsValue) -> Promise {
    future_to_promise(init(Host(host), log))
}
