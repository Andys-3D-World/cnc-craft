//! ANTAST-ROUTINE IN RUST – vorher die Abläufe in src/probe.ts (gleiche Zeilen, gleiche Reihenfolge, gleiche Meldungen).
//! Gemeinsam für den Abschnitt „Antasten“, X/Y antasten und den Werkzeugwechsel.
//!
//! Antasten in zwei Schritten (schnell suchen, 2 mm zurück, langsam genau messen) – in der Software mit Jog-Fahrten
//! und Entprellung statt G38.2 (das Arduino-CNC-Shield fängt beim Fahren ständig Störimpulse ein, G38.2 hält bei
//! jedem an). Alle Fahrten RELATIV: das Ziel hängt so nicht an der gemeldeten Werkstück-Position.
//!
//! Wächter (während des ganzen Ablaufs, bei jedem Statusbericht, pseq_report):
//!   - Taster meldet Kontakt (Pn:P), die Maschine fährt aber weiter → sofort Halt (!) + Reset
//!   - beim Antasten fährt Z nach OBEN statt nach unten → sofort Halt + Reset (Z-Richtung $3 falsch?)
//!
//! Abbruch von außen (pseq_abort): Jog-Abbruch, danach schickt die Routine nichts mehr (step() gibt false zurück).
//! Gesendet wird nur über den Aufrufer (sendAndWait, realtime aus machine.ts) – wie bisher. Der Wächter-Zustand
//! (guard) und die Einstellungen bleiben JS-Objekte in probe.ts, weil andere Teile sie mitlesen.
use crate::xyprobe::{Fail, Io, XYState};
use crate::fixw::{fixed, get, js_str, num, Host};
use js_sys::{Function, Promise, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

const LIFT_MAX: f64 = 30.0;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ABORTED: Cell<bool> = const { Cell::new(false) };
    static CANCEL_TIMER: Cell<i32> = const { Cell::new(0) };
}

fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn aborted() -> bool {
    ABORTED.with(|a| a.get())
}
fn win() -> web_sys::Window {
    web_sys::window().expect("window")
}
fn now() -> f64 {
    win().performance().map(|p| p.now()).unwrap_or(0.0)
}
/// Math.max / Math.min (NaN bleibt NaN)
fn jmax(a: f64, b: f64) -> f64 {
    js_sys::Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js_sys::Math::min(a, b)
}
fn machine() -> JsValue {
    get(&host().0, "machine")
}
fn status() -> JsValue {
    get(&machine(), "status")
}
fn state() -> String {
    get(&status(), "state").as_string().unwrap_or_default()
}
fn connected() -> bool {
    get(&machine(), "connected").is_truthy()
}
/// `(machine.status.pins || "").includes("P")`
fn contact() -> bool {
    let p = get(&status(), "pins");
    p.is_truthy() && p.as_string().is_some_and(|s| s.contains('P'))
}
fn mpos(i: u32) -> f64 {
    let m = get(&status(), "mpos");
    if m.is_null() || m.is_undefined() {
        return f64::NAN;
    }
    Reflect::get(&m, &JsValue::from(i)).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN)
}
fn guard() -> JsValue {
    get(&host().0, "guard")
}
fn gset(k: &str, v: JsValue) {
    let _ = Reflect::set(&guard(), &k.into(), &v);
}
fn settings() -> JsValue {
    get(&host().0, "settings")
}
fn rt_code(k: &str) -> f64 {
    num(&get(&host().0, "RT"), k)
}
fn log(s: &str) {
    host().log(s);
}
fn tv(k: &str, vars: &[(&str, JsValue)]) -> String {
    host().tv(k, vars)
}
/// realtime(code) – Promise des Aufrufers
fn realtime(code: f64) -> Promise {
    Promise::resolve(&host().call("realtime", &[code.into()]))
}
/// `p.catch(f)` (die Funktion gibt JS frei, sobald das Promise fertig ist)
fn on_fail(p: &Promise, f: impl FnMut(JsValue) + 'static) {
    let f = Closure::<dyn FnMut(JsValue)>::new(f).into_js_value();
    if let Ok(c) = get(p, "catch").dyn_into::<Function>() {
        let _ = c.call1(p, &f);
    }
}
/// `realtime(code).catch(() => undefined)`
fn realtime_quiet(code: f64) {
    on_fail(&realtime(code), |_| {});
}
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms as i32);
    });
    let _ = JsFuture::from(p).await;
}
async fn send_and_wait(line: &str, timeout: f64, quiet: bool) -> JsValue {
    let p = Promise::resolve(&host().call("sendAndWait", &[line.into(), timeout.into(), quiet.into()]));
    JsFuture::from(p).await.unwrap_or(JsValue::UNDEFINED)
}
/// `a.code && a.code > 0 ? errorText(a.code) : String(a.code ?? "")`
fn err_of(a: &JsValue) -> String {
    let c = get(a, "code");
    if c.is_truthy() && c.as_f64().is_some_and(|n| n > 0.0) {
        return host().call("errorText", &[c]).as_string().unwrap_or_default();
    }
    if c.is_null() || c.is_undefined() {
        return String::new();
    }
    match c.as_f64() {
        Some(n) => js_str(n),
        None => c.as_string().unwrap_or_default(),
    }
}
fn set_interval(f: impl FnMut() + 'static, ms: i32) -> i32 {
    let cb = Closure::<dyn FnMut()>::new(f).into_js_value();
    win().set_interval_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms).unwrap_or(0)
}

#[wasm_bindgen]
pub fn pseq_init(host: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host)));
}

// ------------------------------------------------------------------ Abbruch von außen

/// Laufende Antast-Fahrt sofort beenden (Jog-Abbruch); danach schickt die Routine keine Zeile mehr
#[wasm_bindgen]
pub fn pseq_abort(send_cancel: bool) {
    ABORTED.with(|a| a.set(true));
    if !send_cancel || !connected() {
        return;
    }
    let jc = rt_code("jogCancel");
    realtime_quiet(jc);
    // eine Fahrt, die gerade unterwegs zum Board war, kommt erst NACH dem Abbruch an: fährt es dann noch, noch einmal abbrechen
    let n = Rc::new(Cell::new(0));
    win().clear_interval_with_handle(CANCEL_TIMER.with(|c| c.get()));
    let id = set_interval(
        move || {
            n.set(n.get() + 1);
            if n.get() > 5 || !aborted() {
                win().clear_interval_with_handle(CANCEL_TIMER.with(|c| c.get()));
                return;
            }
            if connected() && state().starts_with("Jog") {
                realtime_quiet(jc);
            }
        },
        200,
    );
    CANCEL_TIMER.with(|c| c.set(id));
}
#[wasm_bindgen]
pub fn pseq_aborted() -> bool {
    aborted()
}

// ------------------------------------------------------------------ Grundbausteine

/// Warten, bis die Maschine steht (Idle) und ein frischer Statusbericht da ist
async fn settled(timeout: f64) -> bool {
    let end = now() + timeout;
    sleep(300.0).await;
    while now() < end {
        if aborted() {
            return false;
        }
        let st = state();
        if st == "Alarm" || !connected() {
            return false;
        }
        if st == "Idle" {
            sleep(250.0).await;
            return state() == "Idle";
        }
        sleep(150.0).await;
    }
    false
}
#[wasm_bindgen]
pub fn pseq_settled(timeout: f64) -> Promise {
    future_to_promise(async move { Ok(settled(timeout).await.into()) })
}

/// Eine Zeile schicken; false (mit Meldung) bei Fehler/Alarm/Abbruch
async fn step(line: &str, timeout: f64) -> bool {
    if aborted() {
        return false;
    }
    let a = send_and_wait(line, timeout, false).await;
    if !get(&a, "ok").is_truthy() {
        log(&tv("pr.failed", &[("cmd", line.into()), ("e", err_of(&a).into())]));
        return false;
    }
    !aborted()
}
#[wasm_bindgen]
pub fn pseq_step(line: String, timeout: f64) -> Promise {
    future_to_promise(async move { Ok(step(&line, timeout).await.into()) })
}

/// Hochfahren höchstens LIFT_MAX mm – mehr fährt meist gegen den Z-Endschalter
fn lift_mm() -> f64 {
    jmin(LIFT_MAX, jmax(0.0, num(&settings(), "lift")))
}

// ------------------------------------------------------------------ Wächter

fn moving() -> bool {
    matches!(state().as_str(), "Run" | "Jog" | "Home")
}
fn trip(why: &'static str) {
    if get(&guard(), "tripped").is_truthy() {
        return;
    }
    gset("tripped", why.into());
    // Halt sofort (noch im selben Durchlauf wie der Bericht), Reset erst, wenn der Halt raus ist
    let hold = realtime(rt_code("hold"));
    wasm_bindgen_futures::spawn_local(async move {
        if JsFuture::from(hold).await.is_ok() {
            let _ = JsFuture::from(realtime(rt_code("reset"))).await;
        }
        log(&host().t(if why == "noStop" { "pr.guardNoStop" } else { "pr.guardWrongDir" }));
    });
}
/// bei jedem neuen Statusbericht prüfen (Zählung je Bericht, nicht je Zeit – Berichte kommen etwa alle 100–200 ms)
#[wasm_bindgen]
pub fn pseq_report() {
    let g = guard();
    if !get(&g, "on").is_truthy() || get(&g, "tripped").is_truthy() {
        return;
    }
    let c = contact();
    // weg vom Kontakt: sobald der Taster frei ist, wieder scharf (ein neuer Kontakt beim Hochfahren hält dann an)
    if get(&g, "away").is_truthy() && !c {
        gset("away", false.into());
    }
    // Kontakt, aber die Maschine fährt weiter – erst nach 2 Berichten eingreifen (beim Antasten hält GRBL selbst an,
    // ein einzelnes Störsignal soll keine Fahrt abbrechen)
    if c && moving() && !get(&g, "away").is_truthy() && !get(&g, "probing").is_truthy() && !get(&g, "own").is_truthy() {
        let hits = num(&g, "hits") + 1.0;
        gset("hits", hits.into());
        if hits >= 2.0 {
            trip("noStop");
        }
    } else {
        gset("hits", 0.into());
    }
    if get(&g, "probing").is_truthy() && moving() && mpos(2) > num(&g, "z0") + 0.5 {
        trip("wrongDir");
    }
}

#[wasm_bindgen]
pub fn pseq_start_guard() {
    gset("on", true.into());
    gset("tripped", "".into());
    gset("hits", 0.into());
    ABORTED.with(|a| a.set(false));
    win().clear_interval_with_handle(num(&guard(), "timer") as i32);
    // öfter nach dem Status fragen, solange der Ablauf läuft (schnellere Reaktion des Wächters)
    let id = set_interval(
        || {
            if get(&guard(), "on").is_truthy() && connected() {
                realtime_quiet(rt_code("status"));
            }
        },
        100,
    );
    gset("timer", id.into());
}
#[wasm_bindgen]
pub fn pseq_stop_guard() {
    gset("on", false.into());
    gset("probing", false.into());
    gset("own", false.into());
    win().clear_interval_with_handle(num(&guard(), "timer") as i32);
}

/// frischen Statusbericht abwarten (nach „?“), höchstens 400 ms
fn fresh_status_promise() -> Promise {
    Promise::new(&mut |res: Function, _| {
        let ev = get(&host().0, "MACHINE_EVENT").as_string().unwrap_or_default();
        let slot: Rc<RefCell<Option<(JsValue, i32)>>> = Rc::new(RefCell::new(None));
        let done: Rc<dyn Fn()> = {
            let (slot, ev) = (slot.clone(), ev.clone());
            Rc::new(move || {
                if let Some((on, to)) = slot.borrow_mut().take() {
                    win().clear_timeout_with_handle(to);
                    let _ = win().remove_event_listener_with_callback(&ev, on.unchecked_ref());
                }
                let _ = res.call0(&JsValue::NULL);
            })
        };
        let on = {
            let done = done.clone();
            Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
                let d = get(&e, "detail");
                if get(&d, "type").as_string().as_deref() == Some("status") {
                    done();
                }
            })
            .into_js_value()
        };
        let to = {
            let done = done.clone();
            let f = Closure::<dyn Fn()>::new(move || done()).into_js_value();
            win().set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 400).unwrap_or(0)
        };
        *slot.borrow_mut() = Some((on.clone(), to));
        let _ = win().add_event_listener_with_callback(&ev, on.unchecked_ref());
        let done2 = done.clone();
        on_fail(&realtime(rt_code("status")), move |_| done2());
    })
}
async fn fresh_status() {
    let _ = JsFuture::from(fresh_status_promise()).await;
}
#[wasm_bindgen]
pub fn pseq_fresh_status() -> Promise {
    fresh_status_promise()
}

/// Ist der Taster wirklich geschlossen? Zwei frische Berichte nacheinander müssen „P“ zeigen
async fn still_closed() -> bool {
    sleep(120.0).await;
    fresh_status().await;
    let a = contact();
    fresh_status().await;
    a && contact()
}

// ------------------------------------------------------------------ Antasten

/// Antasten in der Software (wie Estlcam), NICHT mit G38.2: Z fährt als Jog nach unten ($J=G91 Z-…), das Programm fragt
/// den Status schnell ab und zählt nur einen Kontakt, der in 2 Berichten hintereinander geschlossen ist. Dann Jog-Abbruch
/// (0x85) und die Lage nach dem Stillstand ist die Kontakt-Höhe. Ist der Taster nach dem Anhalten wieder offen, geht die
/// Suche mit dem Rest weiter. Rückgabe: Maschinen-Z beim Kontakt oder None.
async fn probe_down(dist: f64, feed: f64) -> Result<Option<f64>, JsValue> {
    let mut left = dist;
    let mut glitches = 0;
    while left > 0.02 {
        // probing bleibt bis zum Stillstand an: nach dem Jog-Abbruch bremst Z noch kurz mit geschlossenem Taster
        gset("probing", true.into());
        let from = mpos(2);
        gset("z0", from.into());
        let r = probe_once(left, feed).await;
        gset("probing", false.into());
        let z = match r? {
            Some(z) => z,
            None => return Ok(None),
        };
        if still_closed().await {
            return Ok(Some(z));
        }
        // war doch nur ein längerer Störimpuls: mit dem Rest weitersuchen
        glitches += 1;
        if glitches > 25 {
            log(&host().t("pr.tooManyGlitches"));
            return Ok(None);
        }
        if glitches <= 3 {
            log(&tv("pr.glitch", &[("z", fixed(z, 2).into())]));
        }
        left -= jmax(0.0, from - z);
    }
    log(&host().t("pr.noContact"));
    Ok(None)
}
/// eine Suchfahrt bis zum Kontakt (der Teil im try-Block von probeDown)
async fn probe_once(left: f64, feed: f64) -> Result<Option<f64>, JsValue> {
    if !step(&format!("$J=G91 G21 Z-{} F{}", fixed(left, 3), js_str(feed)), 10000.0).await {
        return Ok(None);
    }
    let mut hits = 0;
    let mut started = false;
    let end = now() + (left / feed) * 60000.0 + 8000.0;
    loop {
        fresh_status().await;
        if aborted() || get(&guard(), "tripped").is_truthy() || !connected() || state() == "Alarm" {
            return Ok(None);
        }
        let st = state();
        if st == "Jog" {
            started = true;
        }
        hits = if contact() { hits + 1 } else { 0 };
        if hits >= 2 {
            JsFuture::from(realtime(rt_code("jogCancel"))).await?;
            break;
        }
        // Jog fertig ohne Kontakt (nach dem Start wieder Idle)
        if st == "Idle" && (started || now() > end - 7000.0) {
            log(&host().t("pr.noContact"));
            return Ok(None);
        }
        if now() > end {
            JsFuture::from(realtime(rt_code("jogCancel"))).await?;
            log(&host().t("pr.noContact"));
            return Ok(None);
        }
    }
    if !settled(60000.0).await {
        return Ok(None);
    }
    fresh_status().await;
    Ok(Some(mpos(2)))
}

/// Z relativ nach unten bis Kontakt: schnell suchen, 2 mm zurück, langsam messen.
/// Beide Messungen müssen auf 0,5 mm übereinstimmen, sonst Abbruch OHNE Z zu setzen.
async fn touch_at(travel: f64, quiet: bool) -> Result<Option<f64>, JsValue> {
    let s = settings();
    if !quiet {
        log(&tv("pr.phaseSearch", &[("mm", travel.into())]));
    }
    // schnell suchen höchstens 150 mm/min: bis zum Abbruch fährt Z noch etwa 2 Statusberichte weiter
    let z1 = probe_down(travel, jmax(10.0, jmin(num(&s, "fast"), 150.0))).await?;
    let Some(z1) = z1 else {
        step("G90", 10000.0).await;
        return Ok(None);
    };
    // 2 mm hoch; ist der Taster dann noch zu (die schnelle Suche hat nachgedrückt), in 2-mm-Schritten bis 8 mm weiter
    gset("away", true.into());
    let mut lifted = 0.0;
    loop {
        if !step("$J=G91 G21 Z2 F300", 10000.0).await || !settled(60000.0).await {
            gset("away", false.into());
            return Ok(None);
        }
        lifted += 2.0;
        if !(lifted < 8.0 && still_closed().await) {
            break;
        }
    }
    gset("away", false.into());
    if !quiet {
        log(&host().t("pr.phaseMeasure"));
    }
    let z2 = probe_down(lifted + 1.0, jmax(1.0, jmin(num(&s, "slow"), 30.0))).await?;
    if !step("G90", 10000.0).await {
        return Ok(None);
    }
    let Some(z2) = z2 else { return Ok(None) };
    // Die schnelle Suche fährt nach dem Kontakt noch etwas weiter – die langsame Messung liegt dann höher, das ist
    // normal. Liegt sie deutlich TIEFER, war der erste Kontakt eine Störung.
    if z2 < z1 - 0.5 {
        log(&tv("pr.unstable", &[("a", fixed(z1, 2).into()), ("b", fixed(z2, 2).into())]));
        return Ok(None);
    }
    Ok(Some(z2))
}
fn opt(v: Option<f64>) -> JsValue {
    v.map(JsValue::from).unwrap_or(JsValue::NULL)
}
#[wasm_bindgen]
pub fn pseq_touch_at(travel: f64, quiet: bool) -> Promise {
    future_to_promise(async move { touch_at(travel, quiet).await.map(opt) })
}
/// extra: so viel weiter suchen (z. B. weil vorher hochgefahren wurde)
#[wasm_bindgen]
pub fn pseq_touch(extra: f64) -> Promise {
    future_to_promise(async move {
        let travel = jmax(1.0, num(&settings(), "travel")) + jmax(0.0, extra);
        Ok(touch_at(travel, false).await?.is_some().into())
    })
}

/// relativ um lift hochfahren; from_contact = direkt nach dem Antasten (Taster ist noch geschlossen)
#[wasm_bindgen]
pub fn pseq_lift_up(from_contact: bool) -> Promise {
    future_to_promise(async move {
        // nach dem Messen immer hoch (mindestens 2 mm, nichts eingestellt: 5 mm) – sonst steht der Fräser auf der Platte
        let l = lift_mm();
        let mm = if from_contact {
            if l > 0.0 {
                jmax(2.0, l)
            } else {
                5.0
            }
        } else {
            l
        };
        if !(mm > 0.0) {
            return Ok(true.into());
        }
        log(&tv("pr.phaseLift", &[("mm", mm.into())]));
        gset("away", from_contact.into());
        let ok = step(&format!("$J=G91 G21 Z{} F1000", fixed(mm, 3)), 10000.0).await && settled(60000.0).await;
        gset("away", false.into());
        Ok(ok.into())
    })
}

/// Vor der Fahrt zum Sensor: nur so weit hoch, dass Z höchstens knapp unter der oberen Grenze steht.
/// Rückgabe: gefahrene mm (für den längeren Suchweg) oder null bei Fehler.
#[wasm_bindgen]
pub fn pseq_pre_lift() -> Promise {
    future_to_promise(async move {
        let z = mpos(2);
        let up = jmin(z + lift_mm(), -1.0) - z;
        if !(up > 0.05) {
            log(&host().t("pr.phaseNoLift"));
            return Ok(0.into());
        }
        log(&tv("pr.phaseLift", &[("mm", js_sys::Number::parse_float(&fixed(up, 1)).into())]));
        if !step(&format!("G91 G0 Z{}", fixed(up, 3)), 10000.0).await {
            return Ok(JsValue::NULL);
        }
        if !step("G90", 10000.0).await {
            return Ok(JsValue::NULL);
        }
        Ok(if settled(60000.0).await { up.into() } else { JsValue::NULL })
    })
}

// ------------------------------------------------------------------ X/Y antasten (Ablauf: xyprobe.rs)

/// Frischer Statusbericht oder false (drei Anfragen ohne Antwort = Verbindung weg)
async fn got_status() -> bool {
    let ev = get(&host().0, "MACHINE_EVENT").as_string().unwrap_or_default();
    for _ in 0..3 {
        let got = Rc::new(Cell::new(false));
        let on = {
            let got = got.clone();
            Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
                if get(&get(&e, "detail"), "type").as_string().as_deref() == Some("status") {
                    got.set(true);
                }
            })
            .into_js_value()
        };
        let _ = win().add_event_listener_with_callback(&ev, on.unchecked_ref());
        fresh_status().await;
        let _ = win().remove_event_listener_with_callback(&ev, on.unchecked_ref());
        if got.get() {
            return true;
        }
        if aborted() || !connected() {
            return false;
        }
    }
    false
}
/// Verbindung zur Maschine für den Ablauf in xyprobe.rs. err = der Fehler des letzten Aufrufs, der schiefging
pub struct Machine {
    pub err: JsValue,
}
impl Io for Machine {
    async fn jog(&mut self, dx: f64, dy: f64, feed: f64) -> Result<bool, Fail> {
        let axes: Vec<String> =
            [("X", dx), ("Y", dy)].iter().filter(|(_, v)| v.abs() > 5e-4).map(|(a, v)| format!("{a}{}", fixed(*v, 3))).collect();
        let axes = axes.join(" ");
        if aborted() {
            return Ok(false);
        }
        if axes.is_empty() {
            return Ok(true);
        }
        let a = send_and_wait(&format!("$J=G91 G21 {axes} F{}", js_str(js_sys::Math::round(feed))), 10000.0, true).await;
        let ok = get(&a, "ok").is_truthy();
        if !ok && !aborted() {
            log(&tv("pr.failed", &[("cmd", format!("$J {axes}").into()), ("e", err_of(&a).into())]));
        }
        Ok(ok && !aborted())
    }
    async fn status(&mut self) -> Result<Option<XYState>, Fail> {
        if !connected() || !got_status().await {
            return Ok(None);
        }
        Ok(Some(XYState { x: mpos(0), y: mpos(1), contact: contact(), state: state() }))
    }
    async fn cancel(&mut self) -> Result<(), Fail> {
        match JsFuture::from(realtime(rt_code("jogCancel"))).await {
            Ok(_) => Ok(()),
            Err(e) => {
                self.err = e;
                Err(Fail::Other)
            }
        }
    }
    fn aborted(&mut self) -> Result<bool, Fail> {
        Ok(aborted() || get(&guard(), "tripped").is_truthy())
    }
    fn now(&mut self) -> Result<f64, Fail> {
        Ok(now())
    }
}

/// G90 ohne Konsolen-Zeile (nach jedem Ablauf: nie im relativen Modus stehen lassen)
#[wasm_bindgen]
pub fn pseq_g90_quiet() -> Promise {
    future_to_promise(async move {
        send_and_wait("G90", 3000.0, true).await;
        Ok(JsValue::UNDEFINED)
    })
}

