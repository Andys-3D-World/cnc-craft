//! MAKRO AUSFÜHREN IN RUST – vorher runMacro in src/macroRun.ts (gleiche Zeilen, gleiche Reihenfolge, gleiche Meldungen).
//! Zeile für Zeile, jede wartet auf die Antwort der Steuerung; beim ersten Fehler ist Schluss. Vor jeder Zeile wird
//! geprüft: abgebrochen, Verbindung weg, andere Maschine gewählt, Job läuft, Alarm → nichts mehr senden.
//!
//! Der Abbruch (cancelMacro) bleibt in TypeScript: der Stopp-Knopf sendet sofort, ohne auf Rust zu warten. Dafür liegt
//! der Zustand (läuft / abgebrochen) in einem JS-Objekt, das beide Seiten lesen. Gesendet wird nur über sendAndWait
//! aus machine.ts – wie bisher.
use crate::fixw::{arr, get, Host};
use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

const LINE_TIMEOUT: f64 = 120000.0; // $H und lange Fahrten antworten spät

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
/// Funktion des Aufrufers rufen – ein Fehler kommt zurück (statt verschluckt zu werden)
fn try_call(h: &Host, k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(&h.0, k).dyn_into().map_err(|_| JsValue::from_str(&format!("{k} is not a function")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<js_sys::Array>())
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}

/// Ein Makro ausführen. host: t, log, changed, macro {id, name, gcode}, lines (macroLines), machine, activeMachineId,
/// sendAndWait, noteManualLine, st {running, cancelled}
#[wasm_bindgen]
pub fn macro_run(host: JsValue) -> Promise {
    let h = Host(host);
    let st = get(&h.0, "st");
    if get(&st, "running").is_truthy() {
        return Promise::resolve(&JsValue::UNDEFINED);
    }
    let m = get(&h.0, "macro");
    let lines = match try_call(&h, "lines", &[get(&m, "gcode")]) {
        Ok(v) => arr(&v).iter().map(|l| l.as_string().unwrap_or_default()).collect::<Vec<_>>(),
        Err(e) => return Promise::reject(&e),
    };
    let conn = h.call("activeMachineId", &[]);
    set(&st, "running", get(&m, "id"));
    set(&st, "cancelled", false.into());
    h.call("changed", &[]);
    let total = lines.len() as f64;
    h.log(&h.tv("macro.start", &[("name", get(&m, "name")), ("n", total.into())]));
    // die erste Zeile geht noch im selben Augenblick hinaus (wie bisher) – erst danach wird gewartet
    let first = send_next(&h, &st, &m, &lines, 0, &conn, 0.0);
    let p = match first {
        Ok(Some(p)) => p,
        r => {
            finish(&h, &st, r.err());
            return Promise::resolve(&JsValue::UNDEFINED);
        }
    };
    future_to_promise(async move {
        let r = run(&h, &st, &m, &lines, &conn, p).await;
        finish(&h, &st, r.err());
        Ok(JsValue::UNDEFINED)
    })
}

/// Ende: Fehler melden, „läuft“ zurücksetzen, Oberfläche auffrischen
fn finish(h: &Host, st: &JsValue, err: Option<JsValue>) {
    if let Some(e) = err {
        h.log(&format!("{} {}", h.t("log.error"), jstr(&e)));
    }
    set(st, "running", JsValue::NULL);
    h.call("changed", &[]);
}

/// Prüfen und Zeile i schicken: Some(Antwort) oder None (fertig, abgebrochen oder angehalten – Meldung steht schon da)
fn send_next(h: &Host, st: &JsValue, m: &JsValue, lines: &[String], i: usize, conn: &JsValue, done: f64) -> Result<Option<Promise>, JsValue> {
    let total = lines.len() as f64;
    let Some(line) = lines.get(i) else {
        h.log(&h.tv("macro.done", &[("name", get(m, "name"))]));
        return Ok(None);
    };
    if get(st, "cancelled").is_truthy() {
        return Ok(None);
    }
    let mach = get(&h.0, "machine");
    if !get(&mach, "connected").is_truthy()
        || !js_sys::Object::is(&h.call("activeMachineId", &[]), conn)
        || get(&get(&mach, "job"), "active").is_truthy()
        || get(&get(&mach, "status"), "state").as_string().as_deref() == Some("Alarm")
    {
        h.log(&h.tv("macro.stopped", &[("n", done.into()), ("total", total.into())]));
        return Ok(None);
    }
    try_call(h, "noteManualLine", &[line.into()])?;
    let p = try_call(h, "sendAndWait", &[line.into(), LINE_TIMEOUT.into()])?;
    Ok(Some(Promise::resolve(&p)))
}

async fn run(h: &Host, st: &JsValue, m: &JsValue, lines: &[String], conn: &JsValue, mut p: Promise) -> Result<(), JsValue> {
    let total = lines.len() as f64;
    let mut done = 0.0;
    let mut i = 0;
    loop {
        let a = JsFuture::from(p).await?;
        if get(st, "cancelled").is_truthy() {
            return Ok(());
        }
        if !get(&a, "ok").is_truthy() {
            h.log(&h.tv("macro.stopped", &[("n", done.into()), ("total", total.into())]));
            return Ok(());
        }
        done += 1.0;
        i += 1;
        match send_next(h, st, m, lines, i, conn, done)? {
            Some(n) => p = n,
            None => return Ok(()),
        }
    }
}
