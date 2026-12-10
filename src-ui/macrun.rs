//! MAKRO AUSFÜHREN IN RUST – vorher runMacro in src/macroRun.ts (gleiche Zeilen, gleiche Reihenfolge, gleiche Meldungen).
//! Zeile für Zeile, jede wartet auf die Antwort der Steuerung; beim ersten Fehler ist Schluss. Vor jeder Zeile wird
//! geprüft: abgebrochen, Verbindung weg, andere Maschine gewählt, Job läuft, Alarm → nichts mehr senden.
//!
//! Der Abbruch (cancelMacro) bleibt in TypeScript: der Stopp-Knopf sendet sofort, ohne auf Rust zu warten. Dafür liegt
//! der Zustand (läuft / abgebrochen) in einem JS-Objekt, das beide Seiten lesen. Gesendet wird nur über sendAndWait
//! aus machine.ts – wie bisher.
use crate::fixw::{arr, get, Host};
use js_sys::{Function, Promise, Reflect};
use crate::macrocalc::{self, CalcErr, Step, Vars};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

thread_local! {
    /// Gemerkte Werte je Maschine – gelten bis zum Trennen (macroh.rs ruft forget)
    static VARS: RefCell<HashMap<String, Vars>> = RefCell::new(HashMap::new());
}
/// Verbindung weg: gemerkte Positionen gelten nicht mehr
pub(crate) fn forget(conn: Option<&str>) {
    VARS.with(|v| match conn {
        Some(c) => drop(v.borrow_mut().remove(c)),
        None => v.borrow_mut().clear(),
    });
}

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
    // die erste Zeile geht noch im selben Augenblick hinaus (wie bisher) – erst danach wird gewartet.
    // Rechnet sie (macrocalc.rs), übernimmt das run().
    let first = if plain(&lines, 0) { send_next(&h, &st, &m, &lines, 0, &conn, 0.0) } else { Ok(None) };
    let p = match first {
        Ok(Some(p)) => Some(p),
        Ok(None) if !plain(&lines, 0) => None,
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

/// Geht die Zeile unverändert hinaus? (auch „keine Zeile mehr“)
fn plain(lines: &[String], i: usize) -> bool {
    lines.get(i).is_none_or(|l| macrocalc::step(l) == Ok(Step::Plain))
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
    if !may_go(h, conn) {
        h.log(&h.tv("macro.stopped", &[("n", done.into()), ("total", total.into())]));
        return Ok(None);
    }
    Ok(Some(send(h, line)?))
}
/// Verbindung da, dieselbe Maschine, kein Job, kein Alarm
fn may_go(h: &Host, conn: &JsValue) -> bool {
    let mach = get(&h.0, "machine");
    get(&mach, "connected").is_truthy()
        && js_sys::Object::is(&h.call("activeMachineId", &[]), conn)
        && !get(&get(&mach, "job"), "active").is_truthy()
        && state(h) != "Alarm"
}
fn state(h: &Host) -> String {
    get(&get(&get(&h.0, "machine"), "status"), "state").as_string().unwrap_or_default()
}
fn send(h: &Host, line: &str) -> Result<Promise, JsValue> {
    try_call(h, "noteManualLine", &[line.into()])?;
    let p = try_call(h, "sendAndWait", &[line.into(), LINE_TIMEOUT.into()])?;
    Ok(Promise::resolve(&p))
}

enum Calc {
    /// so senden
    Send(String),
    /// erledigt (Wert gemerkt, Stillstand abgewartet)
    Done,
    /// nicht weitermachen
    Stop,
}

/// Eine rechnende Zeile. Vor dem Lesen der Position steht die Maschine (ein „ok“ heißt nur: angenommen, nicht angekommen).
async fn calc(h: &Host, st: &JsValue, conn: &JsValue, line: &str) -> Result<Calc, JsValue> {
    let step = match macrocalc::step(line) {
        Ok(s) => s,
        Err(e) => return Ok(bad(h, line, &e)),
    };
    if (step == Step::Wait || macrocalc::reads_position(line)) && !still(h, st, conn).await? {
        return Ok(Calc::Stop);
    }
    let key = jstr(conn);
    match step {
        Step::Plain => Ok(Calc::Send(line.to_string())),
        Step::Wait => Ok(Calc::Done),
        Step::Set(list) => {
            for (name, e) in list {
                match macrocalc::eval(&e, &|n| look(h, &key, n)) {
                    Ok(v) => VARS.with(|x| x.borrow_mut().entry(key.clone()).or_default().insert(name, v)),
                    Err(x) => return Ok(bad(h, line, &x)),
                };
            }
            Ok(Calc::Done)
        }
        Step::Fill => Ok(match macrocalc::fill(line, &|n| look(h, &key, n)) {
            Ok(l) => Calc::Send(l),
            Err(x) => bad(h, line, &x),
        }),
    }
}
fn bad(h: &Host, line: &str, e: &CalcErr) -> Calc {
    h.log(&h.tv("macro.calcErr", &[("line", line.into()), ("why", calc_why(h, e).into())]));
    Calc::Stop
}
fn calc_why(h: &Host, e: &CalcErr) -> String {
    match e {
        CalcErr::Syntax => h.t("macro.calc.syntax"),
        CalcErr::Unknown(n) => h.tv("macro.calc.unknown", &[("v", n.into())]),
        CalcErr::Math => h.t("macro.calc.math"),
        CalcErr::Long => h.t("macro.calc.long"),
    }
}
/// Gemerkter Wert oder Position
fn look(h: &Host, conn: &str, name: &str) -> Option<f64> {
    if let Some((machine, i)) = macrocalc::position(name) {
        let s = get(&get(&h.0, "machine"), "status");
        let k = if machine { "mpos" } else { "wpos" };
        let v = if i < 3 { arr(&get(&s, k)).get(i)?.as_f64() } else { arr(&get(&get(&s, "ext"), k)).get(i - 3)?.as_f64() };
        return v.filter(|v| v.is_finite());
    }
    VARS.with(|v| v.borrow().get(conn)?.get(name).copied())
}
pub(crate) async fn pause(ms: i32) {
    let p = Promise::new(&mut |ok, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&ok, ms);
        }
    });
    let _ = JsFuture::from(p).await;
}
/// Warten, bis die Maschine steht und ihre Position neu gemeldet hat. false = abgebrochen, gesperrt oder zu lange
async fn still(h: &Host, st: &JsValue, conn: &JsValue) -> Result<bool, JsValue> {
    let go = || !get(st, "cancelled").is_truthy() && may_go(h, conn);
    if !go() {
        return Ok(false);
    }
    // G4 wird erst bestätigt, wenn alles davor gefahren ist
    let a = JsFuture::from(send(h, "G4 P0")?).await?;
    let mpos = || get(&get(&get(&h.0, "machine"), "status"), "mpos");
    let before = mpos();
    let t0 = js_sys::Date::now();
    if !get(&a, "ok").is_truthy() {
        return Ok(false);
    }
    while js_sys::Date::now() - t0 < LINE_TIMEOUT {
        if !go() {
            return Ok(false);
        }
        // jeder Statusbericht bringt eine neue Liste: diese kam erst nach dem Stillstand
        if !js_sys::Object::is(&before, &mpos()) && state(h) == "Idle" {
            return Ok(true);
        }
        pause(40).await;
    }
    Ok(false)
}

/// p = Antwort auf Zeile 0, oder None: auch Zeile 0 rechnet
async fn run(h: &Host, st: &JsValue, m: &JsValue, lines: &[String], conn: &JsValue, mut p: Option<Promise>) -> Result<(), JsValue> {
    let total = lines.len() as f64;
    let mut done = 0.0;
    let mut i = 0;
    let stopped = |done: f64| {
        if !get(st, "cancelled").is_truthy() {
            h.log(&h.tv("macro.stopped", &[("n", done.into()), ("total", total.into())]));
        }
    };
    loop {
        if let Some(p) = p.take() {
            let a = JsFuture::from(p).await?;
            if get(st, "cancelled").is_truthy() {
                return Ok(());
            }
            if !get(&a, "ok").is_truthy() {
                stopped(done);
                return Ok(());
            }
            done += 1.0;
            i += 1;
        }
        if plain(lines, i) {
            match send_next(h, st, m, lines, i, conn, done)? {
                Some(n) => p = Some(n),
                None => return Ok(()),
            }
            continue;
        }
        match calc(h, st, conn, &lines[i]).await? {
            Calc::Send(line) => {
                // während des Wartens kann sich alles geändert haben
                if get(st, "cancelled").is_truthy() || !may_go(h, conn) {
                    stopped(done);
                    return Ok(());
                }
                p = Some(send(h, &line)?);
            }
            Calc::Done => {
                done += 1.0;
                i += 1;
            }
            Calc::Stop => {
                stopped(done);
                return Ok(());
            }
        }
    }
}
