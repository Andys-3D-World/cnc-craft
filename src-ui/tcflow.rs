//! WERKZEUGWECHSEL-ABLAUF IN RUST – vorher die Abläufe in src/toolChange.ts (gleiche Zeilen, gleiche Reihenfolge,
//! gleiche Meldungen).
//!
//! Hier: Werkzeugwechsel vom Job (fester Sensor, Tastplatte, von Hand mit Anheben), Nachmessen bei langen Jobs,
//! Referenz messen, Magazin (ablegen / holen / anfahren), Anheben, Fahrten zur Wechselposition und zurück, Programm-
//! Zustand ($G) lesen und wiederherstellen. Gemessen wird mit der Antast-Routine (probe.ts → pseq.rs).
//!
//! Im Fenster (toolChange.ts) bleibt: der Zustand für den Dialog (`tc`), der sofortige Abbruch (tcAbort – Stopp wartet
//! nie auf Rust), die Antworten aus dem Dialog (tcAnswer) und die Prüfung jedes Magazin-Plans (goodStep). Gemeinsame
//! Merker (wartet / abgebrochen / Lage vor dem Anheben) liegen im JS-Objekt `ts`. Gesendet wird nur über step /
//! sendAndWait – wie bisher. Jede Fahrt prüft vorher: abgebrochen oder Wächter ausgelöst → nichts mehr senden.
use crate::fixw::{arr, fixed, get, js_str, num, obj, Host};
use js_sys::{Function, Promise, Reflect, RegExp};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, RawWaker, RawWakerVTable, Waker};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

/// Größere Abweichung beim Nachmessen wird nicht ohne Nachfrage übernommen (mm)
const DRIFT_MAX: f64 = 0.3;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
#[wasm_bindgen]
pub fn tcf_init(host: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host)));
}

// ------------------------------------------------------------------ Sofort starten wie eine async-Funktion in JS

type Fut = Pin<Box<dyn Future<Output = ()>>>;
struct Task {
    fut: RefCell<Option<Fut>>,
    woke: Cell<bool>,
}
fn wake_task(t: &Rc<Task>) {
    match t.fut.borrow_mut().take() {
        Some(f) => spawn_local(f),
        None => t.woke.set(true),
    }
}
const VTABLE: RawWakerVTable = RawWakerVTable::new(
    |p| {
        // SAFETY: p kommt aus Rc::into_raw (Task); nur ein Faden (WebAssembly im Fenster)
        unsafe { Rc::increment_strong_count(p as *const Task) };
        RawWaker::new(p, &VTABLE)
    },
    |p| {
        // SAFETY: wie oben; nimmt die eigene Referenz zurück
        let t = unsafe { Rc::from_raw(p as *const Task) };
        wake_task(&t);
    },
    |p| {
        // SAFETY: wie oben; ausleihen ohne die Referenz abzugeben
        let t = std::mem::ManuallyDrop::new(unsafe { Rc::from_raw(p as *const Task) });
        wake_task(&t);
    },
    |p| {
        // SAFETY: wie oben; gibt die Referenz frei
        drop(unsafe { Rc::from_raw(p as *const Task) });
    },
);
/// Läuft sofort bis zur ersten Wartestelle (wie eine async-Funktion in JS), der Rest danach
pub(crate) fn run_now(f: impl Future<Output = ()> + 'static) {
    let task = Rc::new(Task { fut: RefCell::new(None), woke: Cell::new(false) });
    // SAFETY: die Referenz gehört dem Waker; VTABLE gibt sie wieder frei
    let waker = unsafe { Waker::from_raw(RawWaker::new(Rc::into_raw(task.clone()) as *const (), &VTABLE)) };
    let mut fut: Fut = Box::pin(f);
    if fut.as_mut().poll(&mut Context::from_waker(&waker)).is_ready() {
        return;
    }
    if task.woke.get() {
        spawn_local(fut);
    } else {
        *task.fut.borrow_mut() = Some(fut);
    }
}
/// Dasselbe mit Promise als Ergebnis
pub(crate) fn promise_now(f: impl Future<Output = Result<JsValue, JsValue>> + 'static) -> Promise {
    let mut out: Option<(Function, Function)> = None;
    let p = Promise::new(&mut |res, rej| out = Some((res, rej)));
    let (res, rej) = out.expect("Promise ruft sofort");
    run_now(async move {
        let _ = match f.await {
            Ok(v) => res.call1(&JsValue::NULL, &v),
            Err(e) => rej.call1(&JsValue::NULL, &e),
        };
    });
    p
}

// ------------------------------------------------------------------ Helfer

/// Abbruch (still) oder Fehler (mit Meldung)
enum E {
    Cancel,
    Fail(JsValue),
}
type R<T> = Result<T, E>;

fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn tc() -> JsValue {
    get(&host().0, "tc")
}
fn ts() -> JsValue {
    get(&host().0, "ts")
}
fn s() -> JsValue {
    get(&host().0, "settings")
}
fn sn(k: &str) -> f64 {
    num(&s(), k)
}
fn machine() -> JsValue {
    get(&host().0, "machine")
}
fn status() -> JsValue {
    get(&machine(), "status")
}
fn pos(k: &str, i: u32) -> f64 {
    Reflect::get(&get(&status(), k), &i.into()).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}
fn grbl() -> bool {
    get(&machine(), "protocol").as_string().as_deref() == Some("grbl")
}
fn contact() -> bool {
    let p = get(&status(), "pins");
    p.is_truthy() && p.as_string().is_some_and(|x| x.contains('P'))
}
fn cancelled() -> bool {
    get(&ts(), "cancelled").is_truthy()
}
fn tripped() -> bool {
    get(&get(&host().0, "guard"), "tripped").is_truthy()
}
fn state() -> String {
    get(&tc(), "state").as_string().unwrap_or_default()
}
fn set_state(st: &str, msg: &str) {
    host().call("set", &[st.into(), msg.into()]);
}
fn log(s: &str) {
    host().log(s);
}
fn t(k: &str) -> String {
    host().t(k)
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    host().tv(k, v)
}
fn f3(v: f64) -> String {
    fixed(v, 3)
}
/// `Math.max(100, Math.min(10000, s.tcFeed || 1500))`
fn feed() -> f64 {
    let f = sn("tcFeed");
    let f = if f == 0.0 || f.is_nan() { 1500.0 } else { f };
    js_sys::Math::max(100.0, js_sys::Math::min(10000.0, f))
}
/// `x | 0`
fn i32_of(x: f64) -> i32 {
    if x.is_finite() {
        (x.trunc() as i64) as i32
    } else {
        0
    }
}
fn re_test(pat: &str, s: &str) -> bool {
    RegExp::new(pat, "").test(s)
}
fn re_match(pat: &str, s: &str, g: u32) -> Option<String> {
    RegExp::new(pat, "").exec(s).and_then(|m| m.get(g).as_string())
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
/// `(e as Error).message || String(e)`
fn err_text(e: &JsValue) -> String {
    let m = get(e, "message");
    if m.is_truthy() {
        if let Some(s) = m.as_string() {
            return s;
        }
    }
    jstr(e)
}
/// Funktion des Aufrufers rufen – ein Fehler kommt als E::Fail zurück
fn call(k: &str, args: &[JsValue]) -> R<JsValue> {
    let h = host();
    let f: Function = get(&h.0, k).dyn_into().map_err(|_| E::Fail(js_sys::Error::new(&format!("{k} is not a function")).into()))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<js_sys::Array>()).map_err(E::Fail)
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await.map_err(E::Fail)
}
async fn hcall(k: &str, args: &[JsValue]) -> R<JsValue> {
    aw(call(k, args)?).await
}
/// Schritt-Ergebnis prüfen: false → Abbruch (Grund im Log)
fn must(ok: bool, why: &str) -> R<()> {
    if cancelled() || tripped() {
        return Err(E::Cancel);
    }
    if !ok {
        return Err(E::Fail(js_sys::Error::new(why).into()));
    }
    Ok(())
}
fn bail() -> R<()> {
    if cancelled() || tripped() {
        Err(E::Cancel)
    } else {
        Ok(())
    }
}
async fn step(line: &str) -> R<bool> {
    Ok(hcall("step", &[line.into()]).await?.is_truthy())
}
async fn step_t(line: &str, ms: f64) -> R<bool> {
    Ok(hcall("step", &[line.into(), ms.into()]).await?.is_truthy())
}
async fn settled() -> R<bool> {
    Ok(hcall("settled", &[]).await?.is_truthy())
}
async fn settled_t(ms: f64) -> R<bool> {
    Ok(hcall("settled", &[ms.into()]).await?.is_truthy())
}
async fn fresh() -> R<()> {
    hcall("freshStatus", &[]).await.map(|_| ())
}
async fn sleep(ms: f64) -> R<()> {
    hcall("sleep", &[ms.into()]).await.map(|_| ())
}
async fn touch_at(travel: f64) -> R<Option<f64>> {
    let z = hcall("touchAt", &[travel.into()]).await?;
    Ok(z.as_f64())
}
async fn lift_up() -> R<bool> {
    Ok(hcall("liftUp", &[true.into()]).await?.is_truthy())
}
fn start_guard() {
    host().call("startGuard", &[]);
}
fn stop_guard() {
    host().call("stopGuard", &[]);
}
fn tc_abort(reason: &str, stop_job: bool) {
    host().call("tcAbort", &[reason.into(), stop_job.into()]);
}
fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}
fn log_error(e: &JsValue) {
    log(&format!("{} {}", t("log.error"), jstr(e)));
}
/// `jobResume().catch(e => log(…))` (ohne Warten)
fn resume_quiet() {
    let p = host().call("jobResume", &[]);
    run_now(async move {
        if let Err(e) = JsFuture::from(Promise::resolve(&p)).await {
            log_error(&e);
        }
    });
}

/// Auf einen Klick im Dialog warten
async fn wait_user(st: &str, msg: &str) -> String {
    let st = st.to_string();
    let msg = msg.to_string();
    let p = Promise::new(&mut |res, _| {
        set(&ts(), "pending", res.into());
        set_state(&st, &msg);
    });
    JsFuture::from(p).await.ok().and_then(|a| a.as_string()).unwrap_or_default()
}

// ------------------------------------------------------------------ Fahrten (alle als Jog in Maschinenkoordinaten)

fn setting_raw(k: &str) -> f64 {
    let v = crate::fixw::mcall(&get(&machine(), "settings"), "get", &[k.into()]);
    // parseFloat(machine.settings.get(k) || "")
    let s = if v.is_truthy() { v.as_string().unwrap_or_default() } else { String::new() };
    js_sys::Number::parse_float(&s)
}
fn has_setting(k: &str) -> bool {
    crate::fixw::mcall(&get(&machine(), "settings"), "has", &[k.into()]).is_truthy()
}

/// Zielhöhe beim Anheben (Maschinen-Z) – siehe toolChange.ts
async fn lift_z() -> R<f64> {
    if !has_setting("$22") {
        let _ = JsFuture::from(Promise::resolve(&host().call("sendAndWait", &["$$".into(), 5000.into(), true.into()]))).await;
    }
    let homing = i32_of(setting_raw("$22")) & 1;
    let z_down = i32_of(setting_raw("$23")) & 4;
    let p27 = setting_raw("$27");
    let top = if homing != 0 && z_down == 0 { Some(-js_sys::Math::max(1.0, if p27.is_finite() { p27 } else { 1.0 })) } else { None };
    let lift = sn("tcLift");
    if lift == 1.0 {
        if let Some(top) = top {
            return Ok(top);
        }
    }
    if lift == 1.0 && !get(&ts(), "noTopLogged").is_truthy() {
        set(&ts(), "noTopLogged", true.into());
        log(&tv("tc.log.noTop", &[("z", get(&s(), "tcWorkZ"))]));
    }
    let z = if lift == 1.0 || lift == 3.0 { sn("tcWorkZ") + (pos("mpos", 2) - pos("wpos", 2)) } else { sn("tcSafe") };
    Ok(match top {
        Some(top) => js_sys::Math::min(z, top),
        None => z,
    })
}

/// Z auf die sichere Höhe – nur nach oben, nie runter
async fn go_safe() -> R<bool> {
    fresh().await?;
    let z = lift_z().await?;
    if pos("mpos", 2) >= z - 0.01 {
        return Ok(true);
    }
    log(&tv("tc.log.safe", &[("z", fixed(z, 2).into())]));
    Ok(step(&format!("$J=G53 G21 Z{} F{}", f3(z), js_str(feed()))).await? && settled().await?)
}
async fn move_xy(x: f64, y: f64) -> R<bool> {
    fresh().await?;
    if (pos("mpos", 0) - x).abs() < 0.005 && (pos("mpos", 1) - y).abs() < 0.005 {
        return Ok(true);
    }
    Ok(step_t(&format!("$J=G53 G21 X{} Y{} F{}", f3(x), f3(y), js_str(feed())), 10000.0).await? && settled_t(120000.0).await?)
}

/// Werkzeug am festen Sensor messen. Rückgabe: Maschinen-Z beim Kontakt oder None (Z dabei nicht verändert)
async fn measure_at_sensor() -> R<Option<f64>> {
    if !get(&s(), "sensorSet").is_truthy() {
        log(&t("pr.sensorNotSet"));
        return Ok(None);
    }
    if !go_safe().await? {
        return Ok(None);
    }
    log(&tv("pr.phaseTravel", &[("x", get(&s(), "sx")), ("y", get(&s(), "sy"))]));
    if !move_xy(sn("sx"), sn("sy")).await? {
        return Ok(None);
    }
    // zügig bis zur Start-Höhe über dem Sensor (nur wenn tiefer als jetzt; der Wächter hält bei Kontakt an)
    if sn("tcSz") < pos("mpos", 2) - 0.05 {
        let line = format!("$J=G53 G21 Z{} F{}", f3(sn("tcSz")), js_str(js_sys::Math::min(feed(), 1000.0)));
        if !step(&line).await? || !settled().await? {
            return Ok(None);
        }
    }
    if contact() {
        log(&t("pr.alreadyTriggered"));
        return Ok(None);
    }
    let Some(z) = touch_at(js_sys::Math::max(1.0, sn("tcTravel"))).await? else { return Ok(None) };
    if !lift_up().await? {
        return Ok(None);
    }
    if !go_safe().await? {
        return Ok(None);
    }
    Ok(Some(z))
}

/// Zustand des G-Code-Programms ($G): Zoll/mm, absolut/relativ, Spindel
async fn parser_state() -> String {
    let got = Rc::new(RefCell::new(String::new()));
    let ev = get(&host().0, "MACHINE_EVENT").as_string().unwrap_or_default();
    let on = {
        let got = got.clone();
        Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
            let d = get(&e, "detail");
            if get(&d, "type").as_string().as_deref() != Some("text") {
                return;
            }
            let tx = get(&get(&d, "data"), "text");
            let tx = if tx.is_truthy() { jstr(&tx) } else { String::new() };
            if let Some(m) = re_match("^\\[GC:(.*)\\]$", &tx, 1) {
                *got.borrow_mut() = m;
            }
        })
        .into_js_value()
    };
    let w = web_sys::window().expect("window");
    let _ = w.add_event_listener_with_callback(&ev, on.unchecked_ref());
    let _ = JsFuture::from(Promise::resolve(&host().call("sendAndWait", &["$G".into(), 3000.into(), true.into()]))).await;
    let _ = w.remove_event_listener_with_callback(&ev, on.unchecked_ref());
    let g = got.borrow().clone();
    g
}

/// Lage vor dem Wechsel (Maschinen-XY, Werkstück-Z) und Programm-Zustand ($G)
async fn read_start() -> R<JsValue> {
    // zwei frische Berichte, damit der Versatz sicher stimmt
    fresh().await?;
    fresh().await?;
    let (x, y, wz) = (pos("mpos", 0), pos("mpos", 1), pos("wpos", 2));
    let gc = parser_state().await;
    Ok(obj(&[("x", x.into()), ("y", y.into()), ("wz", wz.into()), ("gc", gc.into())]))
}

/// Fräse mit Umrichter am Kühlmittel-Ausgang (spindlestart.rs): vor M5 auch M9 – sonst bleibt der Umrichter auf „Lauf“
async fn spindle_stop() -> R<()> {
    if crate::spindlew::mill_spin().m8 {
        must(step("M9").await?, "M9")?;
    }
    must(step("M5").await?, "M5")
}
/// Spindel wieder an wie vorher: M3/M4, mit Umrichter am Kühlmittel-Ausgang auch M8 (war es an), dann warten –
/// mindestens `least` Sekunden, länger, wenn die Einstellung es verlangt
async fn spindle_restart(sp: &str, gc: &str, least: f64) -> R<bool> {
    let v = crate::spindlew::mill_spin();
    let m8 = v.m8 && re_match("\\b(M8)\\b", gc, 1).is_some();
    let wait = if v.wait > least { v.wait } else { least };
    Ok(step(sp).await? && (!m8 || step("M8").await?) && step(&format!("G4 P{wait}")).await?)
}

/// „M3 S12000“ aus dem Programm-Zustand ("" = Spindel war aus)
fn spindle_of(gc: &str) -> String {
    match re_match("\\b(M[34])\\b", gc, 1) {
        Some(sp) => format!("{} S{}", sp, re_match("\\bS([\\d.]+)", gc, 1).unwrap_or_else(|| "0".into())),
        None => String::new(),
    }
}

// ------------------------------------------------------------------ Ablauf

/// Neuer Werkzeugwechsel vom Job (nur die ausgewählte Maschine)
#[wasm_bindgen]
pub fn tcf_job_toolchange(p: JsValue) {
    let h = host();
    let note_v = get(&p, "note");
    let note = if note_v.is_truthy() { jstr(&note_v) } else { String::new() };
    let m6 = get(&p, "m6").is_truthy();
    if !m6 && h.call("isDriftNote", &[note.clone().into()]).is_truthy() {
        on_drift_point();
        return;
    }
    let c = tc();
    set(&c, "kind", "change".into());
    // M0 ohne Werkzeugwechsel-Kommentar = gewöhnliche Pause wie bisher (Fortsetzen-Knopf)
    if !m6 && !h.call("parseToolNote", &[note.clone().into()]).is_truthy() {
        return;
    }
    if h.call("toolChangeBusy", &[]).is_truthy() {
        return;
    }
    let tool_v = get(&p, "tool");
    let tool = if tool_v.is_null() || tool_v.is_undefined() { JsValue::NULL } else { tool_v.clone() };
    let reset = |c: &JsValue| {
        set(c, "tool", h.call("toolInfo", &[note.clone().into(), tool.clone()]));
        set(c, "note", note.clone().into());
        set(c, "delta", JsValue::NULL);
        set(c, "zSet", JsValue::NULL);
        set(c, "spindle", "".into());
        set(&ts(), "manualStart", JsValue::NULL);
    };
    // Drehbank: keine Fahrten von selbst – nur der Hinweis, weiter nach dem Klick
    if h.call("isLathe", &[]).is_truthy() {
        reset(&c);
        set_state("manual", "");
        return;
    }
    reset(&c);
    set(&ts(), "noTopLogged", false.into());
    // automatisches Magazin: nur wenn alles stimmt, sonst wie bisher von Hand (mit dem Grund im Protokoll)
    let rack = h.call("rackOn", &[]).is_truthy();
    if rack && m6 {
        let tl = if tool_v.is_truthy() {
            Reflect::get(&h.call("getTools", &[]), &((num(&p, "tool") - 1.0) as u32).into()).unwrap_or(JsValue::UNDEFINED)
        } else {
            JsValue::UNDEFINED
        };
        let mag = h.call("magazine", &[]);
        let slot = if tl.is_truthy() { h.call("slotForTool", &[mag.clone(), get(&tl, "id")]) } else { JsValue::NULL };
        if slot.is_truthy() && js_sys::Object::is(&get(&slot, "n"), &get(&mag, "inSpindle")) {
            log(&tv("mag.log.same", &[("n", get(&slot, "n"))]));
            resume_quiet();
            return;
        }
        let b = h.call("atcBlocked", &[]);
        let why = get(&b, "why");
        if slot.is_truthy() && !why.is_truthy() {
            start_run("sensor", JsValue::NULL, slot);
            return;
        }
        let reason = if why.is_truthy() {
            tv(&format!("mag.why.{}", jstr(&why)), &[("n", get(&b, "n"))])
        } else {
            tv("mag.noSlotFor", &[("tool", h.call("toolLabel", &[]))])
        };
        log(&tv("mag.log.byHand", &[("why", reason.into())]));
        h.call("setInSpindle", &[(-1).into()]); // von Hand gewechselt: danach sagt der Nutzer, was drin ist
    } else if rack {
        h.call("setInSpindle", &[(-1).into()]);
    }
    let mode = sn("tcMode");
    let auto = grbl() && (mode == 1.0 || mode == 2.0);
    if !auto {
        if grbl() && sn("tcLift") != 2.0 {
            manual_lift();
        } else {
            set_state("manual", "");
        }
        return;
    }
    start_run(if mode == 1.0 { "sensor" } else { "plate" }, JsValue::NULL, JsValue::NULL);
}

/// Von Hand: erst Z hoch, dann den Hinweis zeigen. Geht das Anheben nicht, bleibt es beim Hinweis (wie früher).
fn manual_lift() {
    set(&ts(), "cancelled", false.into());
    set_state("parking", "");
    start_guard();
    run_now(async {
        let r: R<()> = async {
            let st = read_start().await?;
            must(go_safe().await?, "safe")?;
            set(&ts(), "manualStart", st);
            stop_guard();
            set_state("manual", "");
            Ok(())
        }
        .await;
        if let Err(e) = r {
            stop_guard();
            if cancelled() {
                return;
            }
            if tripped() {
                tc_abort(&t("tc.why.guard"), true);
                return;
            }
            let msg = match e {
                E::Cancel => "Error".to_string(),
                E::Fail(v) => err_text(&v),
            };
            log(&tv("tc.err.lift", &[("e", msg.into())]));
            set_state("manual", "");
        }
    });
}

/// Von Hand: doch mit der Tastplatte messen (Knopf im Dialog)
#[wasm_bindgen]
pub fn tcf_manual_plate() {
    if state() != "manual" || !grbl() || host().call("isLathe", &[]).is_truthy() {
        return;
    }
    let st = get(&ts(), "manualStart");
    set(&ts(), "manualStart", JsValue::NULL);
    start_run("plate", st, JsValue::NULL);
}

/// Fehler im Ablauf behandeln wie im catch der alten Fassung
fn on_error(e: E, stop_job: bool) {
    match e {
        E::Fail(v) if !cancelled() => tc_abort(&tv("tc.err.step", &[("e", err_text(&v).into())]), stop_job),
        _ => {
            if tripped() && state() != "aborted" {
                tc_abort(&t("tc.why.guard"), stop_job);
            }
        }
    }
}

/// Von Hand: Weiter (Nutzer hat selbst genullt) – war angehoben, erst zurück an die alte Stelle
#[wasm_bindgen]
pub fn tcf_manual_resume() -> Promise {
    promise_now(async {
        if state() != "manual" {
            return Ok(JsValue::UNDEFINED);
        }
        let st = get(&ts(), "manualStart");
        set(&ts(), "manualStart", JsValue::NULL);
        if st.is_truthy() && grbl() {
            set(&ts(), "cancelled", false.into());
            set_state("returning", "");
            start_guard();
            let r = return_to(&st).await;
            if let Err(e) = r {
                on_error(e, true);
                stop_guard();
                return Ok(JsValue::UNDEFINED);
            }
            stop_guard();
        }
        set_state("idle", "");
        if let Err(e) = JsFuture::from(Promise::resolve(&host().call("jobResume", &[]))).await {
            log_error(&e);
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Zurück: erst sicher hoch, dann XY, dann auf die alte Werkstück-Höhe (mit dem neuen Nullpunkt, nie höher als jetzt)
async fn return_to(start: &JsValue) -> R<()> {
    let gc = get(start, "gc").as_string().unwrap_or_default();
    must(go_safe().await?, "safe")?;
    must(move_xy(num(start, "x"), num(start, "y")).await?, "back")?;
    fresh().await?;
    fresh().await?;
    let wco = pos("mpos", 2) - pos("wpos", 2);
    let target = js_sys::Math::min(num(start, "wz") + wco, pos("mpos", 2));
    // Stand der Fräser beim Wechsel IM Material: nicht wieder runter (Ausnahme relative Maße G91)
    let g91 = re_test("\\bG91\\b", &gc);
    let wz = num(start, "wz");
    if wz < 0.0 && !g91 {
        log(&tv("tc.log.stayHigh", &[("z", fixed(wz, 2).into())]));
    } else if target < pos("mpos", 2) - 0.05 {
        let ok = step(&format!("$J=G53 G21 Z{} F{}", f3(target), js_str(feed()))).await? && settled().await?;
        must(ok, "z")?;
    }
    // Programm-Zustand wieder herstellen (die Antast-Routine endet mit G90, G10 brauchte G21)
    if g91 {
        must(step("G91").await?, "G91")?;
    }
    if re_test("\\bG20\\b", &gc) {
        must(step("G20").await?, "G20")?;
    }
    Ok(())
}

/// run() der alten Fassung: der Anfang (bis zur ersten Wartestelle) läuft sofort, der Rest danach
fn start_run(mode: &'static str, from: JsValue, slot: JsValue) {
    set(&ts(), "cancelled", false.into());
    set_state("parking", "");
    start_guard();
    run_now(async move {
        let r = run(mode, from, slot).await;
        if let Err(e) = r {
            on_error(e, true);
        }
        stop_guard();
        set(&ts(), "pending", JsValue::NULL);
    });
}

async fn run(mode: &str, from: JsValue, slot: JsValue) -> R<()> {
    let mut onward = false;
    // Lage vor dem Wechsel (von Hand schon angehoben: die Lage von davor)
    let start = if from.is_truthy() { from } else { read_start().await? };
    let gc = get(&start, "gc").as_string().unwrap_or_default();
    set(&tc(), "spindle", spindle_of(&gc).into());
    log(&tv("tc.log.start", &[("tool", host().call("toolLabel", &[]))]));
    spindle_stop().await?;
    if get(&tc(), "spindle").is_truthy() {
        sleep(3000.0).await?; // auslaufen lassen
    }
    must(go_safe().await?, "safe")?;

    let swap_pos = || async {
        set_state("travel", "");
        let (x, y) = if get(&s(), "tcPos").is_truthy() { (sn("tcX"), sn("tcY")) } else { (num(&start, "x"), num(&start, "y")) };
        must(move_xy(x, y).await?, "travel")
    };

    if mode == "sensor" {
        let c = tc();
        if get(&c, "ref").is_null() {
            set_state("measureRef", "");
            log(&t("tc.log.ref"));
            let z = measure_at_sensor().await?;
            must(z.is_some(), &t("tc.err.ref"))?;
            set(&c, "ref", z.into());
        }
        if slot.is_truthy() {
            onward = host().call("runsOn", &[host().call("magazine", &[]), slot.clone()]).is_truthy();
            atc_swap(&slot).await?;
            set_state("probing", "");
        } else {
            swap_pos().await?;
        }
        let mut a = if slot.is_truthy() { "go".to_string() } else { wait_user("waitSwap", "").await };
        loop {
            if a == "cancel" {
                return Err(E::Cancel);
            }
            if a == "skip" {
                // Nutzer hat selbst genullt – alte Referenz passt nicht mehr
                set(&c, "ref", JsValue::NULL);
                set(&c, "driftRef", JsValue::NULL);
                break;
            }
            set_state("probing", "");
            let z = measure_at_sensor().await?;
            bail()?;
            if let Some(z) = z {
                let delta = z - num(&c, "ref");
                fresh().await?;
                fresh().await?;
                let v = pos("wpos", 2) - delta;
                let ok = step("G21").await? && step(&format!("G10 L20 P0 Z{}", f3(v))).await?;
                must(ok, "G10")?;
                set(&c, "ref", z.into());
                set(&c, "delta", delta.into());
                set(&c, "driftRef", JsValue::NULL);
                log(&tv("tc.log.delta", &[("d", fixed(delta, 3).into())]));
                break;
            }
            onward = false; // etwas war nicht in Ordnung: vor dem Weitermachen fragen
            a = wait_user("failed", &t("tc.err.measure")).await;
        }
    } else {
        let c = tc();
        swap_pos().await?;
        let mut a = wait_user("waitPlate", "").await;
        loop {
            if a == "cancel" {
                return Err(E::Cancel);
            }
            if a == "skip" {
                set(&c, "ref", JsValue::NULL);
                set(&c, "driftRef", JsValue::NULL);
                break;
            }
            if contact() {
                a = wait_user("waitPlate", &t("pr.alreadyTriggered")).await;
                continue;
            }
            set_state("probing", "");
            let z = touch_at(js_sys::Math::max(1.0, sn("tcTravel"))).await?;
            bail()?;
            if z.is_some() {
                let plate = sn("plate");
                let ok = step("G21").await? && step(&format!("G10 L20 P0 Z{}", f3(plate))).await?;
                must(ok, "G10")?;
                set(&c, "zSet", plate.into());
                set(&c, "ref", JsValue::NULL); // Sensor-Referenz gehört zum alten Werkzeug
                set(&c, "driftRef", JsValue::NULL);
                log(&tv("pr.plateDone", &[("d", plate.into())]));
                must(lift_up().await?, "lift")?;
                if wait_user("waitRemove", "").await == "cancel" {
                    return Err(E::Cancel);
                }
                break;
            }
            a = wait_user("failed", &t("tc.err.measure")).await;
        }
    }

    set_state("returning", "");
    if slot.is_truthy() {
        let zc = num(&host().call("magazine", &[]), "zClear");
        must(up_to(zc).await?, "up")?; // nicht auf Sensor-Höhe quer über die Werkzeugreihe
    }
    return_to(&start).await?;
    stop_guard();

    if !onward && wait_user("waitResume", "").await != "go" {
        return Err(E::Cancel);
    }
    bail()?;
    let sp = get(&tc(), "spindle");
    if sp.is_truthy() {
        let sp = jstr(&sp);
        log(&tv("tc.log.spindle", &[("s", sp.clone().into())]));
        let ok = spindle_restart(&sp, &gc, 2.0).await?;
        must(ok, "spindle")?;
    }
    set_state("idle", "");
    hcall("jobResume", &[]).await?;
    log(&t("tc.log.resumed"));
    Ok(())
}

/// Mess-Punkt erreicht: messen (wenn fällig) oder gleich weiter
fn on_drift_point() {
    let h = host();
    if h.call("toolChangeBusy", &[]).is_truthy() {
        return;
    }
    if !grbl() {
        log(&t("dr.log.grblOnly"));
        resume_quiet();
        return;
    }
    let sensor = sn("tcMode") == 1.0;
    if !sensor && !get(&s(), "tcPos").is_truthy() {
        log(&t("dr.log.noSpot"));
        resume_quiet();
        return;
    }
    if sensor && !get(&s(), "sensorSet").is_truthy() {
        log(&t("pr.sensorNotSet"));
        resume_quiet();
        return;
    }
    // Laufzeit-Schätzung im G-Code war zu kurz – noch nicht fällig, wenn eine Referenz da ist
    let c = tc();
    let rf = if sensor { get(&c, "ref") } else { get(&c, "driftRef") };
    if !rf.is_null() && js_sys::Date::now() - num(&c, "driftAt") < sn("drMin") * 30_000.0 {
        resume_quiet();
        return;
    }
    set(&c, "kind", "drift".into());
    set(&c, "tool", obj(&[("num", JsValue::NULL), ("name", "".into()), ("d", JsValue::NULL)]));
    set(&c, "note", "".into());
    set(&c, "delta", JsValue::NULL);
    set(&c, "zSet", JsValue::NULL);
    set(&c, "spindle", "".into());
    set(&ts(), "noTopLogged", false.into());
    set(&ts(), "cancelled", false.into());
    set_state("parking", "");
    start_guard();
    run_now(async move {
        if let Err(e) = run_drift(sensor).await {
            on_error(e, true);
        }
        stop_guard();
        set(&ts(), "pending", JsValue::NULL);
    });
}

/// Nachmessen: Referenz beim ersten Mal, danach Z-Nullpunkt um die Abweichung verschieben
async fn run_drift(sensor: bool) -> R<()> {
    let c = tc();
    let start = read_start().await?;
    let gc = get(&start, "gc").as_string().unwrap_or_default();
    set(&c, "spindle", spindle_of(&gc).into());
    spindle_stop().await?;
    if get(&c, "spindle").is_truthy() {
        sleep(3000.0).await?; // auslaufen lassen
    }
    must(go_safe().await?, "safe")?;
    let rf = if sensor { get(&c, "ref") } else { get(&c, "driftRef") };
    let mut a = "go".to_string();
    if !sensor {
        set_state("travel", "");
        must(move_xy(sn("tcX"), sn("tcY")).await?, "travel")?;
        a = wait_user("waitPlate", "").await;
    }
    loop {
        if a == "cancel" {
            return Err(E::Cancel);
        }
        if a == "skip" {
            log(&t("dr.log.skipped")); // Z bleibt, wie es ist
            break;
        }
        if !sensor && contact() {
            a = wait_user("waitPlate", &t("pr.alreadyTriggered")).await;
            continue;
        }
        set_state("probing", "");
        let z = if sensor {
            measure_at_sensor().await?
        } else {
            let z = touch_at(js_sys::Math::max(1.0, sn("tcTravel"))).await?;
            if z.is_some() {
                must(lift_up().await?, "lift")?;
            }
            z
        };
        bail()?;
        let Some(z) = z else {
            a = wait_user("failed", &t("tc.err.measure")).await;
            continue;
        };
        set(&c, "driftAt", js_sys::Date::now().into());
        if rf.is_null() {
            set(&c, if sensor { "ref" } else { "driftRef" }, z.into());
            log(&tv("dr.log.ref", &[("z", fixed(z, 3).into())]));
            break;
        }
        let delta = z - rf.as_f64().unwrap_or(f64::NAN);
        set(&c, "delta", delta.into());
        // ungewöhnlich viel: nicht einfach übernehmen (falsche Stelle, Span auf dem Sensor …)
        if delta.abs() > DRIFT_MAX {
            a = wait_user("failed", &tv("dr.tooBig", &[("d", fixed(delta, 3).into()), ("max", DRIFT_MAX.into())])).await;
            continue;
        }
        fresh().await?;
        fresh().await?;
        let v = pos("wpos", 2) - delta;
        let ok = step("G21").await? && step(&format!("G10 L20 P0 Z{}", f3(v))).await?;
        must(ok, "G10")?;
        set(&c, if sensor { "ref" } else { "driftRef" }, z.into());
        log(&tv("dr.log.delta", &[("d", fixed(delta, 3).into())]));
        break;
    }
    if !sensor && wait_user("waitRemove", "").await == "cancel" {
        return Err(E::Cancel);
    }
    set_state("returning", "");
    return_to(&start).await?;
    stop_guard();
    // Handtaster: man steht ohnehin an der Maschine – erst nach Bestätigung weiter; Sensor: läuft allein weiter
    if !sensor && wait_user("waitResume", "").await != "go" {
        return Err(E::Cancel);
    }
    let sp = get(&c, "spindle");
    if sp.is_truthy() {
        let ok = spindle_restart(&jstr(&sp), &gc, 3.0).await?;
        must(ok, "spindle")?;
    }
    set_state("idle", "");
    hcall("jobResume", &[]).await?;
    log(&t("dr.log.resumed"));
    Ok(())
}

fn listeners() {
    host().call("changed", &[]);
}

/// Knopf „Referenz messen“ (ohne Job): aktuelles Werkzeug am Sensor messen
#[wasm_bindgen]
pub fn tcf_measure_reference() -> Promise {
    promise_now(async {
        let h = host();
        let m = machine();
        if !get(&m, "connected").is_truthy() {
            log(&t("conn.connectFirst"));
            return Ok(JsValue::UNDEFINED);
        }
        if !grbl() {
            log(&t("pr.grblOnly"));
            return Ok(JsValue::UNDEFINED);
        }
        if h.call("toolChangeBusy", &[]).is_truthy() || get(&get(&m, "job"), "active").is_truthy() || get(&get(&h.0, "guard"), "on").is_truthy() {
            log(&t("sp.jobRunning"));
            return Ok(JsValue::UNDEFINED);
        }
        let st = get(&status(), "state");
        if st.as_string().as_deref() != Some("Idle") {
            log(&tv("m.jogNotIdle", &[("s", st)]));
            return Ok(JsValue::UNDEFINED);
        }
        if !get(&s(), "sensorSet").is_truthy() {
            log(&t("pr.sensorNotSet"));
            return Ok(JsValue::UNDEFINED);
        }
        let q = tv("tc.refConfirm", &[("x", get(&s(), "sx")), ("y", get(&s(), "sy"))]);
        let ok = web_sys::window().and_then(|w| w.confirm_with_message(&q).ok()).unwrap_or(false);
        if !ok {
            return Ok(JsValue::UNDEFINED);
        }
        set(&tc(), "refBusy", true.into());
        set(&ts(), "cancelled", false.into());
        listeners();
        start_guard();
        let r = measure_at_sensor().await;
        if let Ok(Some(z)) = r {
            set(&tc(), "ref", z.into());
            log(&tv("tc.log.refDone", &[("z", fixed(z, 3).into())]));
        }
        stop_guard();
        if get(&machine(), "connected").is_truthy() && !tripped() {
            let _ = JsFuture::from(Promise::resolve(&h.call("sendAndWait", &["G90".into(), 3000.into(), true.into()]))).await;
        }
        if tripped() {
            log(&t("pr.unlockHint"));
        }
        set(&tc(), "refBusy", false.into());
        listeners();
        match r {
            Err(E::Fail(e)) => Err(e),
            _ => Ok(JsValue::UNDEFINED),
        }
    })
}

// ------------------------------------------------------------------ Magazin (magazine.ts): ablegen und holen

/// Fahrschritte am Magazin: nur Rust plant (magazine_check), das Fenster prüft jeden Schritt (goodStep)
fn planned_steps(m: &JsValue, slot: &JsValue, what: &str) -> R<Vec<JsValue>> {
    let r = call("plan", &[m.clone(), slot.clone(), what.into()])?;
    if !r.is_truthy() {
        return Err(E::Fail(js_sys::Error::new(&t("mag.err.noRust")).into()));
    }
    bail()?; // inzwischen abgebrochen: nicht weiterfahren
    Ok(arr(&r))
}

/// Z nach oben auf diese Maschinen-Höhe – nie nach unten
async fn up_to(z: f64) -> R<bool> {
    fresh().await?;
    if pos("mpos", 2) >= z - 0.01 {
        return Ok(true);
    }
    let fz = js_sys::Math::round(num(&host().call("magazine", &[]), "feedZ"));
    Ok(step(&format!("$J=G53 G21 Z{} F{}", f3(z), js_str(fz))).await? && settled().await?)
}

fn step_text(x: &JsValue) -> String {
    let k = get(x, "k").as_string().unwrap_or_default();
    match k.as_str() {
        "up" => tv("mag.step.up", &[("z", f3(num(x, "z")).into())]),
        "xy" => tv(
            if get(x, "at").is_truthy() { "mag.step.slide" } else { "mag.step.xy" },
            &[("x", f3(num(x, "x")).into()), ("y", f3(num(x, "y")).into())],
        ),
        "z" => tv("mag.step.z", &[("z", f3(num(x, "z")).into()), ("f", get(x, "feed"))]),
        _ => tv(&format!("mag.step.{}", jstr(&get(x, "what"))), &[("cmd", get(x, "cmd"))]),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.1
}
/// Warten mit Abbruch
async fn pause(seconds: f64) -> R<()> {
    let end = now() + seconds * 1000.0;
    while now() < end {
        bail()?;
        sleep(50.0).await?;
    }
    Ok(())
}

async fn atc_run(steps: &[JsValue], ask: bool) -> R<()> {
    for x in steps {
        if ask {
            set(&tc(), "stepText", step_text(x).into());
            if wait_user("atcStep", "").await != "go" {
                return Err(E::Cancel);
            }
        }
        bail()?;
        set_state("atc", "");
        log(&format!("[{}] {}", t("mag.title"), step_text(x)));
        let k = get(x, "k").as_string().unwrap_or_default();
        if k == "up" {
            must(up_to(num(x, "z")).await?, "up")?;
            continue;
        }
        if k == "out" {
            let cmd = jstr(&get(x, "cmd"));
            must(step(&cmd).await?, &cmd)?;
            pause(num(x, "wait")).await?;
            continue;
        }
        fresh().await?;
        fresh().await?;
        let (p0, p1, p2) = (pos("mpos", 0), pos("mpos", 1), pos("mpos", 2));
        let at = get(x, "at");
        if k == "xy" {
            // quer nur auf der freien Höhe – oder als Einfahrt genau von der vorgesehenen Stelle aus
            if at.is_truthy() {
                must(near(p0, num(&at, "x")) && near(p1, num(&at, "y")) && near(p2, num(&at, "z")), &t("mag.err.place"))?;
            } else {
                must(p2 >= num(&host().call("magazine", &[]), "zClear") - 0.1, &t("mag.err.place"))?;
            }
            let line = format!("$J=G53 G21 X{} Y{} F{}", f3(num(x, "x")), f3(num(x, "y")), js_str(js_sys::Math::round(num(x, "feed"))));
            let ok = step(&line).await? && settled_t(120000.0).await?;
            must(ok, "xy")?;
        } else {
            must(near(p0, num(&at, "x")) && near(p1, num(&at, "y")), &t("mag.err.place"))?;
            let line = format!("$J=G53 G21 Z{} F{}", f3(num(x, "z")), js_str(js_sys::Math::round(num(x, "feed"))));
            let ok = step(&line).await? && settled().await?;
            must(ok, "z")?;
        }
    }
    Ok(())
}

/// Werkzeug in der Spindel ablegen (falls eins drin ist) und das neue holen. Spindel ist schon aus
async fn atc_swap(want: &JsValue) -> R<()> {
    let h = host();
    let m = h.call("magazine", &[]);
    pause(js_sys::Math::max(0.0, num(&m, "spinS"))).await?;
    fresh().await?;
    must(!(num(&status(), "spindle") > 0.0), &t("mag.err.spindle"))?;
    let ins = num(&m, "inSpindle");
    let old = if ins > 0.0 { h.call("slotOf", &[m.clone(), ins.into()]) } else { JsValue::NULL };
    must(ins == 0.0 || old.is_truthy(), &t("mag.why.spindle"))?;
    if old.is_truthy() {
        let steps = planned_steps(&m, &old, "put")?; // erst planen: ohne Plan ändert sich nichts und nichts fährt
        h.call("setInSpindle", &[(-1).into()]);
        atc_run(&steps, h.call("needsSteps", &[m.clone(), old.clone(), "put".into()]).is_truthy()).await?;
        h.call("setInSpindle", &[0.into()]);
        h.call("mark", &[get(&old, "n"), "okPut".into()]);
    }
    if want.is_truthy() {
        let steps = planned_steps(&m, want, "get")?;
        h.call("setInSpindle", &[(-1).into()]);
        atc_run(&steps, h.call("needsSteps", &[m.clone(), want.clone(), "get".into()]).is_truthy()).await?;
        h.call("setInSpindle", &[get(want, "n")]);
        h.call("mark", &[get(want, "n"), "okGet".into()]);
    }
    Ok(())
}

/// Ohne Job: Platz anfahren, Werkzeug holen oder ablegen. Danach startet nichts von selbst. true = fertig
#[wasm_bindgen]
pub fn tcf_atc_manual(what: String, n: f64) -> Promise {
    promise_now(async move {
        let h = host();
        if !h.call("rackOn", &[]).is_truthy() {
            return Ok(false.into());
        }
        let m = machine();
        if h.call("toolChangeBusy", &[]).is_truthy() || get(&get(&m, "job"), "active").is_truthy() || get(&get(&h.0, "guard"), "on").is_truthy() {
            log(&t("sp.jobRunning"));
            return Ok(false.into());
        }
        if !has_setting("$22") {
            let _ = JsFuture::from(Promise::resolve(&h.call("sendAndWait", &["$$".into(), 5000.into(), true.into()]))).await;
        }
        let b = h.call("atcBlocked", &[]);
        let slot = h.call("slotOf", &[h.call("magazine", &[]), n.into()]);
        // zum Anfahren muss niemand wissen, was in der Spindel steckt
        let why = get(&b, "why");
        let wh = why.as_string().unwrap_or_default();
        if why.is_truthy() && !(what == "look" && (wh == "spindle" || wh == "sensor" || wh == "outputs")) {
            log(&tv(&format!("mag.why.{}", jstr(&why)), &[("n", get(&b, "n"))]));
            return Ok(false.into());
        }
        let st = get(&status(), "state");
        if st.as_string().as_deref() != Some("Idle") {
            log(&tv("m.jogNotIdle", &[("s", st)]));
            return Ok(false.into());
        }
        if what != "put" && !get(&slot, "set").is_truthy() {
            return Ok(false.into());
        }
        let ins = num(&h.call("magazine", &[]), "inSpindle");
        if what == "get" && ins == n {
            log(&tv("mag.log.same", &[("n", n.into())]));
            return Ok(false.into());
        }
        if what == "put" && ins <= 0.0 {
            log(&t("mag.log.empty"));
            return Ok(false.into());
        }
        let c = tc();
        set(&c, "kind", "fetch".into());
        set(&c, "note", "".into());
        set(&c, "delta", JsValue::NULL);
        set(&c, "zSet", JsValue::NULL);
        set(&c, "spindle", "".into());
        set(&ts(), "cancelled", false.into());
        set(&ts(), "noTopLogged", false.into());
        let tl = if slot.is_truthy() {
            arr(&h.call("getTools", &[])).into_iter().find(|x| js_sys::Object::is(&get(x, "id"), &get(&slot, "toolId")))
        } else {
            None
        };
        let mut name = tv("mag.slotN", &[("n", n.into())]);
        if let Some(tl) = tl.as_ref().filter(|_| what != "put") {
            name.push_str(&format!(" · {}", jstr(&get(tl, "name"))));
        }
        let d = if what != "put" {
            tl.as_ref().map(|tl| get(tl, "diameter")).filter(|v| !v.is_null() && !v.is_undefined()).unwrap_or(JsValue::NULL)
        } else {
            JsValue::NULL
        };
        set(&c, "tool", obj(&[("num", JsValue::NULL), ("name", name.into()), ("d", d)]));
        set_state("parking", "");
        start_guard();
        let r = atc_manual_run(&what, &slot).await;
        let done = r.is_ok();
        if let Err(e) = r {
            match e {
                E::Fail(v) if !cancelled() => tc_abort(&tv("tc.err.step", &[("e", err_text(&v).into())]), false),
                _ if tripped() && state() != "aborted" => tc_abort(&t("tc.why.guard"), false),
                _ if !cancelled() => tc_abort(&t("tc.why.user"), false),
                _ => {}
            }
        }
        stop_guard();
        set(&ts(), "pending", JsValue::NULL);
        Ok(done.into())
    })
}

async fn atc_manual_run(what: &str, slot: &JsValue) -> R<()> {
    let h = host();
    let c = tc();
    let gc = get(&read_start().await?, "gc").as_string().unwrap_or_default();
    spindle_stop().await?;
    must(go_safe().await?, "safe")?;
    if what == "look" {
        let steps = planned_steps(&h.call("magazine", &[]), slot, "look")?;
        atc_run(&steps, true).await?;
    } else if what == "put" {
        atc_swap(&JsValue::NULL).await?;
        set(&c, "ref", JsValue::NULL);
        set(&c, "driftRef", JsValue::NULL);
    } else {
        let had = num(&h.call("magazine", &[]), "inSpindle") > 0.0;
        // Z-Nullpunkt gehört zum Werkzeug, das noch drin ist: erst messen, dann den Unterschied übernehmen
        if had && get(&c, "ref").is_null() {
            set_state("measureRef", "");
            let z0 = measure_at_sensor().await?;
            must(z0.is_some(), &t("tc.err.ref"))?;
            set(&c, "ref", z0.into());
        }
        let rf = if had { get(&c, "ref") } else { JsValue::NULL };
        atc_swap(slot).await?;
        set_state("probing", "");
        set(&c, "ref", JsValue::NULL);
        set(&c, "driftRef", JsValue::NULL);
        let z = measure_at_sensor().await?;
        must(z.is_some(), &t("tc.err.measure"))?;
        let z = z.unwrap_or(f64::NAN);
        if !rf.is_null() {
            let delta = z - rf.as_f64().unwrap_or(f64::NAN);
            fresh().await?;
            fresh().await?;
            let ok = step("G21").await? && step(&format!("G10 L20 P0 Z{}", f3(pos("wpos", 2) - delta))).await?;
            must(ok, "G10")?;
            set(&c, "delta", delta.into());
            log(&tv("tc.log.delta", &[("d", fixed(delta, 3).into())]));
        } else {
            log(&t("mag.log.setZ"));
        }
        set(&c, "ref", z.into());
        must(up_to(num(&h.call("magazine", &[]), "zClear")).await?, "up")?;
    }
    if re_test("\\bG91\\b", &gc) {
        must(step("G91").await?, "G91")?;
    }
    if re_test("\\bG20\\b", &gc) {
        must(step("G20").await?, "G20")?;
    }
    set_state("idle", "");
    log(&t("mag.log.done"));
    Ok(())
}
