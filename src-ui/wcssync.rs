//! KOORDINATENSYSTEM-ABGLEICH IN RUST – vorher src/wcsSync.ts (gleiche Zeilen, gleiche Reihenfolge, gleiche Meldungen).
//!
//! machine.wcs       = was die Steuerung zuletzt per $G gemeldet hat ("" = unbekannt, wird beim nächsten „Idle“ gelesen)
//! machine.wcsWanted = was der Nutzer gewählt hat ("" = nie gewählt: dann wird nie etwas umgestellt, nur angezeigt)
//!
//! Nach Jobende (M30) und Reset steht GRBL wieder auf G54. Hat der Nutzer z. B. G55 gewählt, wird es hier wieder
//! eingestellt – sonst liefe der nächste Job an der falschen Stelle. Nur GRBL-Familie, nie während Job (auch
//! pausiert), Antasten, Werkzeugwechsel, Makro oder wenn die Maschine nicht still steht. Gesendet wird nur über
//! sendAndWait aus machine.ts – wie bisher. Welches System eine Handzeile wählt, rechnet nur
//! Rust (rules.rs über `inLine` / `resets` des Aufrufers; ohne Antwort gilt die Zeile als „setzt zurück“).
use crate::fixw::{get, Host};
use crate::tcflow::promise_now;
use js_sys::{Function, Promise, Reflect};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static LAST_TRY: Cell<f64> = const { Cell::new(0.0) };
    /// Steuerung kennt $G nicht (z. B. fremde Firmware): nicht endlos nachfragen
    static FAILED: Cell<u32> = const { Cell::new(0) };
}

fn host() -> Option<Host> {
    HOST.with(|h| h.borrow().as_ref().map(|h| Host(h.0.clone())))
}
fn machine(h: &Host) -> JsValue {
    get(&h.0, "machine")
}
fn now() -> f64 {
    js_sys::Date::now()
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn gstr(o: &JsValue, k: &str) -> String {
    get(o, k).as_string().unwrap_or_default()
}
/// Funktion des Aufrufers rufen – ein Fehler (auch ein geworfener) kommt zurück
fn try_call(h: &Host, k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(&h.0, k)
        .dyn_into()
        .map_err(|_| JsValue::from_str(&format!("{k} is not a function")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<js_sys::Array>())
}
fn send_and_wait(h: &Host, line: &str, quiet: bool) -> Result<Promise, JsValue> {
    let mut args: Vec<JsValue> = vec![line.into(), 3000.into()];
    if quiet {
        args.push(true.into());
    }
    Ok(try_call(h, "sendAndWait", &args)?.unchecked_into())
}
fn ok_of(a: &JsValue) -> bool {
    get(a, "ok").is_truthy()
}

fn available(h: &Host) -> bool {
    let m = machine(h);
    get(&m, "connected").is_truthy() && gstr(&m, "protocol") == "grbl"
}
fn locked(h: &Host) -> bool {
    let m = machine(h);
    !available(h)
        || get(&get(&m, "job"), "active").is_truthy()
        || h.call("toolChangeBusy", &[]).is_truthy()
        || h.call("probeRunning", &[]).is_truthy()
        || h.call("macroRunning", &[]).is_truthy()
        || gstr(&get(&m, "status"), "state") != "Idle"
}

/// $G lesen (die Antwort zeigt die Konsole nicht). Der Befehl geht im selben Augenblick hinaus, gewartet wird danach.
fn read(h: &Host) -> impl std::future::Future<Output = Result<bool, JsValue>> {
    h.call("muteNextParserReply", &[true.into()]);
    let sent = send_and_wait(h, "$G", true);
    let h = Host(h.0.clone());
    async move {
        let r = match sent {
            Ok(p) => JsFuture::from(p).await,
            Err(e) => Err(e),
        };
        h.call("muteNextParserReply", &[false.into()]);
        let a = r?;
        let ok = ok_of(&a);
        FAILED.with(|f| f.set(if ok { 0 } else { f.get() + 1 }));
        Ok(ok)
    }
}

/// System lesen und, falls nötig, die Wahl des Nutzers wieder herstellen. None = gar nicht erst angefangen.
fn sync(h: &Host) -> Option<impl std::future::Future<Output = ()>> {
    if BUSY.with(|b| b.get()) || locked(h) {
        return None;
    }
    BUSY.with(|b| b.set(true));
    LAST_TRY.with(|l| l.set(now()));
    let first = read(h);
    let h = Host(h.0.clone());
    Some(async move {
        let run = async {
            if !first.await? {
                return Ok::<(), JsValue>(());
            }
            let m = machine(&h);
            let want = gstr(&m, "wcsWanted");
            if want.is_empty() || gstr(&m, "wcs") == want || locked(&h) {
                return Ok(());
            }
            let from = gstr(&m, "wcs");
            if !ok_of(&JsFuture::from(send_and_wait(&h, &want, true)?).await?) {
                return Ok(());
            }
            read(&h).await?;
            if gstr(&machine(&h), "wcs") == want {
                let from = if from.is_empty() { "?".to_string() } else { from };
                h.log(&h.tv("wcs.restored", &[("w", want.as_str().into()), ("from", from.into())]));
            }
            Ok(())
        };
        let _ = run.await; // Antwort kam nicht – beim nächsten Status wieder
        BUSY.with(|b| b.set(false));
    })
}

/// host: t, log, machine, sendAndWait, muteNextParserReply, toolChangeBusy, probeRunning, macroRunning,
/// inLine (Handzeile → System oder ""), resets (Handzeile setzt das System zurück?), event (MACHINE_EVENT)
#[wasm_bindgen]
pub fn wcs_init(h: JsValue) {
    let ev = get(&h, "event").as_string().unwrap_or_default();
    let first = HOST.with(|x| x.borrow_mut().replace(Host(h)).is_none());
    if !first {
        return; // nur einmal horchen
    }
    let cb = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        let Some(h) = host() else { return };
        let detail = get(&e, "detail");
        let ty = if detail.is_null() || detail.is_undefined() {
            JsValue::UNDEFINED
        } else {
            get(&detail, "type")
        };
        let ty = ty.as_string().unwrap_or_default();
        if ty == "connected" || ty == "switched" {
            FAILED.with(|f| f.set(0));
        }
        if ty != "status" {
            return;
        }
        if gstr(&machine(&h), "wcs").is_empty()
            && !BUSY.with(|b| b.get())
            && FAILED.with(|f| f.get()) < 2
            && now() - LAST_TRY.with(|l| l.get()) > 2000.0
        {
            if let Some(f) = sync(&h) {
                let _ = promise_now(async move {
                    f.await;
                    Ok(JsValue::UNDEFINED)
                });
            }
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback(&ev, cb.as_ref().unchecked_ref());
    }
    cb.forget();
}

#[wasm_bindgen]
pub fn wcs_available() -> bool {
    host().map(|h| available(&h)).unwrap_or(false)
}
/// Darf das System gerade gelesen oder gewechselt werden? Ohne Aufrufer: gesperrt.
#[wasm_bindgen]
pub fn wcs_locked() -> bool {
    host().map(|h| locked(&h)).unwrap_or(true)
}

#[wasm_bindgen]
pub fn wcs_sync() -> Promise {
    let f = host().and_then(|h| sync(&h));
    promise_now(async move {
        if let Some(f) = f {
            f.await;
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Vom Nutzer gewählt (Auswahlfeld)
#[wasm_bindgen]
pub fn wcs_select(w: String) -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::UNDEFINED);
    };
    if locked(&h) {
        return Promise::resolve(&JsValue::UNDEFINED);
    }
    BUSY.with(|b| b.set(true));
    let sent = send_and_wait_plain(&h, &w);
    promise_now(async move {
        let run = async {
            let a = JsFuture::from(sent?).await?;
            if !ok_of(&a) {
                h.log(&h.tv("wcs.failed", &[("w", w.as_str().into())]));
                return Ok::<(), JsValue>(());
            }
            set(&machine(&h), "wcsWanted", w.as_str().into());
            read(&h).await?;
            h.log(&h.tv("wcs.selected", &[("w", w.as_str().into())]));
            Ok(())
        };
        if run.await.is_err() {
            h.log(&h.tv("wcs.failed", &[("w", w.as_str().into())]));
        }
        BUSY.with(|b| b.set(false));
        Ok(JsValue::UNDEFINED)
    })
}
/// sendAndWait(w, 3000) – ohne „quiet“, die Zeile steht in der Konsole
fn send_and_wait_plain(h: &Host, line: &str) -> Result<Promise, JsValue> {
    send_and_wait(h, line, false)
}

/// Vor dem Jobstart: true = System ist bekannt und passt (oder der Nutzer hat nie eins gewählt)
#[wasm_bindgen]
pub fn wcs_ensure_for_job() -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::FALSE);
    };
    if !available(&h) {
        return Promise::resolve(&JsValue::TRUE);
    }
    let f = sync(&h);
    promise_now(async move {
        match f {
            Some(f) => f.await,
            None => {
                // `await syncWcs()` wartet auch dann einen Augenblick, wenn nichts zu tun ist
                let _ = JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await;
            }
        }
        let m = machine(&h);
        let (want, have) = (gstr(&m, "wcsWanted"), gstr(&m, "wcs"));
        if !want.is_empty() && have != want {
            h.log(&h.tv("wcs.notSure", &[("w", want.into())]));
            return Ok(false.into());
        }
        if !have.is_empty() && have != "G54" {
            h.log(&h.tv("wcs.jobIn", &[("w", have.into())]));
        }
        Ok(true.into())
    })
}

/// Eine von Hand geschickte Zeile (Konsole, Makro) kann das System ändern
#[wasm_bindgen]
pub fn wcs_note_manual_line(line: String) {
    let Some(h) = host() else { return };
    if !available(&h) {
        return;
    }
    let m = machine(&h);
    let w = h.call("inLine", &[line.as_str().into()]);
    if w.is_truthy() {
        set(&m, "wcsWanted", w);
        set(&m, "wcs", "".into());
    } else if h.call("resets", &[line.as_str().into()]).is_truthy() {
        set(&m, "wcs", "".into());
    }
}
