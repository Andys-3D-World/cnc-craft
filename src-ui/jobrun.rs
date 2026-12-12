//! JOB-ABLAUF IN RUST – vorher src/machineStream.ts (gleiche Reihenfolge, gleiche Meldungen, gleiche Ereignisse).
//!
//! Hier: Job laden (Datei oder Text), Fortschritt und Ende aus den Maschinen-Ereignissen, Job-Zustand je Maschine beim
//! Wechseln, Live-Bearbeitung eines laufenden Jobs, Start (Bohrzyklen, Drehbank-Frage, Koordinatensystem, Fortsetzen,
//! Höhenkarte, Magazin, Grenzen) und der Demo-Ablauf ohne Maschine. Gesendet wird nur über die Funktionen des Fensters
//! (jobStart, jobPatch – die gehen an machine.rs), wie bisher.
//!
//! Im Fenster (machineStream.ts) bleibt: der Zustand `streamState` (viele Teile lesen ihn), Pause und Stopp – die warten
//! nie auf Rust.
use crate::fixw::{arr, fixed, get, js_str, num, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, JsString, Promise, Reflect, RegExp};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// Sicherheitsabstand hinter der nächsten zu sendenden Zeile (wie PATCH_MARGIN in machine.rs)
const PATCH_MARGIN: f64 = 5.0;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}
fn host() -> Host {
    HOST.with(|h| h.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
#[wasm_bindgen]
pub fn jr_init(host: JsValue) {
    HOST.with(|h| *h.borrow_mut() = Some(Host(host)));
}

// ------------------------------------------------------------------ Helfer

fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn ss() -> JsValue {
    get(&host().0, "streamState")
}
fn machine() -> JsValue {
    get(&host().0, "machine")
}
fn t(k: &str) -> String {
    host().t(k)
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    host().tv(k, v)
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
fn say(append: &Function, s: &str) {
    let _ = append.call1(&JsValue::NULL, &s.into());
}
fn len(v: &JsValue) -> f64 {
    num(v, "length")
}
fn idx(v: &JsValue, i: f64) -> JsValue {
    if v.is_null() || v.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(v, &JsValue::from_f64(i)).unwrap_or(JsValue::UNDEFINED)
}
/// Funktion des Aufrufers rufen – ein Fehler kommt als Err zurück
fn call(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(&host().0, k).dyn_into().map_err(|_| JsValue::from(js_sys::Error::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
async fn aw(v: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
async fn hcall(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    aw(call(k, args)?).await
}
fn mode() -> JsValue {
    host().call("getMachineMode", &[])
}
fn lathe() -> bool {
    host().call("isLathe", &[]).is_truthy()
}
fn grbl() -> bool {
    get(&machine(), "protocol").as_string().as_deref() == Some("grbl")
}
fn connected() -> bool {
    get(&machine(), "connected").is_truthy()
}
fn alarm() -> bool {
    get(&get(&machine(), "status"), "state").as_string().as_deref() == Some("Alarm")
}
/// `window.dispatchEvent(new CustomEvent(name, { detail }))`
fn dispatch(name: &str, detail: JsValue) {
    let Ok(ce) = get(&js_sys::global(), "CustomEvent").dyn_into::<Function>() else { return };
    let args: Array = [JsValue::from(name), obj(&[("detail", detail)])].iter().collect();
    if let (Some(w), Ok(e)) = (web_sys::window(), Reflect::construct(&ce, &args)) {
        let _ = w.dispatch_event(e.unchecked_ref());
    }
}
async fn sleep(ms: i32) {
    let p = Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = JsFuture::from(p).await;
}
/// `{ ...o }`
fn copy(o: &JsValue) -> JsValue {
    js_sys::Object::assign(&js_sys::Object::new(), o.unchecked_ref()).into()
}

/// gesendete Zeilen (Rust zählt diese) -> fertige Original-Zeilen (= Original-Zeile der nächsten offenen gesendeten Zeile)
fn orig_done(acked: &JsValue, st: &JsValue) -> JsValue {
    let o = get(st, "sentOrigin");
    if !o.is_truthy() {
        return acked.clone();
    }
    let a = acked.as_f64().unwrap_or(f64::NAN);
    if a >= len(&o) {
        get(st, "totalLines")
    } else {
        idx(&o, js_sys::Math::max(0.0, a))
    }
}

// ------------------------------------------------------------------ Anzeige und Ereignisse

/// Fortschrittsbalken, Text und Pause-Knopf
fn update_display() {
    let st = ss();
    let total = get(&st, "totalLines");
    let cur = get(&st, "currentLine");
    let tn = total.as_f64().unwrap_or(f64::NAN);
    let p = if tn > 0.0 { js_sys::Math::round(cur.as_f64().unwrap_or(f64::NAN) / tn * 100.0) } else { 0.0 };
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(bar) = doc.get_element_by_id("job-progress-bar") {
        let _ = bar.unchecked_ref::<web_sys::HtmlElement>().style().set_property("width", &format!("{}%", js_str(p)));
    }
    let paused = get(&st, "isPaused").is_truthy();
    if let Some(label) = doc.get_element_by_id("job-progress-label") {
        let text = if total.is_truthy() {
            format!("{} / {} ({}%)", jstr(&cur), jstr(&total), js_str(p)) + &(if paused { format!(" · {}", t("rp.pause")) } else { String::new() })
        } else {
            t("rp.noJob")
        };
        label.set_text_content(Some(&text));
    }
    if let Some(b) = doc.get_element_by_id("btn-job-pause") {
        let _ = b.class_list().toggle_with_force("active", get(&st, "isPaused").as_bool().unwrap_or(false));
    }
}

fn emit_progress() {
    let st = ss();
    dispatch(
        "cnc-job-progress",
        obj(&[("line", get(&st, "currentLine")), ("total", get(&st, "totalLines")), ("running", get(&st, "isRunning")), ("paused", get(&st, "isPaused"))]),
    );
    update_display();
}
#[wasm_bindgen]
pub fn jr_progress() {
    emit_progress();
}

fn emit_done(aborted: bool, simulated: bool, s: &JsValue, mode: JsValue) {
    set(s, "abortLine", if aborted { get(s, "currentLine") } else { (-1).into() });
    let from = idx(&get(s, "sentOrigin"), 0.0);
    let from = if from.is_null() || from.is_undefined() { 0.into() } else { from };
    dispatch(
        "cnc-job-done",
        obj(&[
            ("aborted", aborted.into()),
            ("line", get(s, "currentLine")),
            ("lines", get(s, "loadedLines")),
            ("from", from),
            ("label", get(s, "label")),
            ("simulated", simulated.into()),
            ("mode", mode),
            ("bed", get(s, "bed")),
        ]),
    );
}

/// Ereignis der echten Maschine (Hülle: Listener aus initStreamEvents, damit die Reihenfolge bleibt)
#[wasm_bindgen]
pub fn jr_event(ty: String, data: JsValue) {
    let st = ss();
    if ty != "status" {
        card_box();
    }
    // a job from the SD card nobody here has started (the board's screen, or the connection was lost meanwhile):
    // Pause and Stop must work for it as well
    if ty == "job-progress" && get(&data, "card").as_string().as_deref() == Some("found") && !get(&st, "isRunning").is_truthy() {
        set(&st, "isRunning", true.into());
        set(&st, "onMachine", true.into());
        set(&st, "card", "found".into());
        set(&st, "sentOrigin", JsValue::NULL);
        host().call("log", &[t("card.found").into()]);
    }
    let found = get(&st, "card").as_string().as_deref() == Some("found");
    let parked: js_sys::Map = get(&host().0, "parked").unchecked_into();
    if ty == "switched" {
        // Job-Zustand der alten Maschine wegpacken, den der neuen holen
        let from = get(&data, "from");
        if from.is_truthy() {
            parked.set(&from, &copy(&st));
        }
        let id = get(&data, "id");
        let next = parked.get(&id);
        parked.delete(&id);
        if next.is_truthy() {
            js_sys::Object::assign(st.unchecked_ref::<js_sys::Object>(), next.unchecked_ref());
        } else {
            let d = obj(&[("isRunning", false.into()), ("isPaused", false.into()), ("shouldStop", false.into()), ("currentLine", 0.into()), ("onMachine", false.into()), ("card", false.into())]);
            js_sys::Object::assign(st.unchecked_ref::<js_sys::Object>(), d.unchecked_ref());
        }
        let job = get(&machine(), "job");
        if get(&st, "onMachine").is_truthy() && get(&job, "active").is_truthy() {
            set(&st, "currentLine", orig_done(&get(&job, "acked"), &st));
        }
        if get(&st, "onMachine").is_truthy() && !get(&job, "active").is_truthy() {
            set(&st, "isRunning", false.into());
            set(&st, "onMachine", false.into());
        }
        emit_progress();
        return;
    }
    if ty == "bg-job-done" {
        // Job einer Maschine im Hintergrund ist fertig: Platte für DEREN Maschinenart markieren
        let conn = get(&data, "conn");
        let s = parked.get(&conn);
        if !s.is_truthy() || !get(&s, "onMachine").is_truthy() {
            return;
        }
        let dd = get(&data, "data");
        let aborted = get(&dd, "aborted").is_truthy();
        if get(&s, "check").is_truthy() {
            // Prüf-Lauf im Hintergrund: nur die Zeile in der Konsole, keine Platte markieren, kein Fortsetzen
            set(&s, "isRunning", false.into());
            set(&s, "isPaused", false.into());
            set(&s, "onMachine", false.into());
            set(&s, "check", false.into());
            crate::chkrun::finished(&dd, &get(&s, "sentOrigin"), &|m| { host().call("log", &[m.into()]); }, false);
            if get(&data, "gone").is_truthy() {
                parked.delete(&conn);
            }
            return;
        }
        if aborted {
            let a = get(&dd, "acked");
            let a = if a.is_null() || a.is_undefined() { 0.into() } else { a };
            set(&s, "currentLine", orig_done(&a, &s));
        } else {
            set(&s, "currentLine", get(&s, "totalLines"));
        }
        set(&s, "isRunning", false.into());
        set(&s, "isPaused", false.into());
        set(&s, "onMachine", false.into());
        let m = get(&data, "mode");
        emit_done(aborted, false, &s, if m.is_truthy() { m } else { mode() });
        if get(&data, "gone").is_truthy() {
            parked.delete(&conn);
        }
        return;
    }
    if !get(&st, "onMachine").is_truthy() {
        return;
    }
    match ty.as_str() {
        "job-progress" => {
            // a found job counts in percent
            let line = if found { js_sys::Math::round(num(&data, "acked") / num(&data, "total") * num(&st, "totalLines")).into() } else { orig_done(&get(&data, "acked"), &st) };
            set(&st, "currentLine", line);
            set(&st, "isPaused", get(&data, "paused").is_truthy().into());
            emit_progress();
        }
        "job-done" if get(&st, "check").is_truthy() => {
            // Prüf-Lauf (`$C`): Ergebnis zeigen – kein „fertig“ für Platte, Makros oder Fortsetzen
            set(&st, "isRunning", false.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", false.into());
            set(&st, "card", false.into());
            set(&st, "check", false.into());
            set(&st, "currentLine", 0.into());
            emit_progress();
            crate::chkrun::finished(&data, &get(&st, "sentOrigin"), &|m| { host().call("log", &[m.into()]); }, true);
        }
        "job-done" => {
            let aborted = get(&data, "aborted").is_truthy();
            if !found {
                set(&st, "currentLine", if aborted { orig_done(&get(&data, "acked"), &st) } else { get(&st, "totalLines") });
            }
            set(&st, "isRunning", false.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", false.into());
            set(&st, "card", false.into());
            emit_progress();
            if found {
                return; // whatever it was, it need not be the job shown here
            }
            emit_done(aborted, false, &st, mode());
        }
        "disconnected" if get(&st, "check").is_truthy() => {
            set(&st, "isRunning", false.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", false.into());
            set(&st, "check", false.into());
            set(&st, "currentLine", 0.into());
            host().call("log", &[format!("🔍 {}", t("chk.lost")).into()]);
            emit_progress();
        }
        "disconnected" => {
            if get(&st, "card").is_truthy() {
                // the window cannot know whether the machine is still moving – it probably is
                host().call("log", &[t("card.lost").into()]);
                set(&st, "card", false.into());
            }
            set(&st, "isRunning", false.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", false.into());
            emit_progress();
            emit_done(true, false, &st, mode());
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ Laden

/// G-Code-Text als Job bereitlegen (aus Datei oder direkt aus der Zeichnung / Simulation)
#[wasm_bindgen]
pub fn jr_load_text(content: JsValue, label: JsValue, append: Function, from_file: bool) -> bool {
    let h = host();
    let st = ss();
    if get(&st, "isRunning").is_truthy() {
        say(&append, &t("stream.alreadyRunning"));
        return false;
    }
    // Fräse mit Umrichter am Kühlmittel-Ausgang: M8/M9 und Wartezeit auch in Programmen, die das noch nicht haben
    // (Planfräsen, Foto, Dateien von anderen Programmen) – sonst stünde der Fräser beim Eintauchen still
    let content = match content.as_string().and_then(|c| crate::spindlew::mill_program(&c, t)) {
        Some(g) => {
            say(&append, &t("sp.loadAdded"));
            JsValue::from(g)
        }
        None => content,
    };
    let parts = content.unchecked_ref::<JsString>().split_by_pattern(&RegExp::new("\\r?\\n", ""));
    set(&st, "loadedLines", h.call("jobLines", &[parts.into()]));
    set(&st, "totalLines", len(&get(&st, "loadedLines")).into());
    set(&st, "currentLine", 0.into());
    set(&st, "sentOrigin", JsValue::NULL);
    set(&st, "compensated", false.into());
    let marks = h.call("marksNow", &[content.clone()]); // Rust und das Fenster lesen die Sprungmarken (jobResumeRust.ts)
    let total = num(&st, "totalLines");
    let kept: Array = arr(&marks).into_iter().filter(|m| num(m, "line") < total).collect();
    set(&st, "marks", kept.into());
    set(&st, "abortLine", (-1).into());
    set(&st, "label", label.clone());
    set(&st, "bed", h.call("stockBed", &[]));
    set(&st, "firstTool", "".into());
    set(&st, "fromFile", from_file.into());
    let issues = if from_file {
        let opt = obj(&[("kind", h.call("lintKindOf", &[mode()])), ("sMax", get(&get(&h.0, "laserSettings"), "sMax"))]);
        h.call("checkFileLines", &[get(&st, "loadedLines"), opt])
    } else {
        Array::new().into()
    };
    set(&st, "fileIssues", issues.clone());
    say(&append, &tv("stream.loaded", &[("n", get(&st, "totalLines"))]));
    let first = idx(&issues, 0.0);
    if first.is_truthy() {
        let why = t(&format!("fcheck.{}", jstr(&get(&first, "rule"))));
        say(&append, &tv("stream.fileWarn", &[("n", get(&issues, "length")), ("line", get(&first, "line")), ("text", get(&first, "text")), ("why", why.into())]));
    }
    update_display();
    dispatch("cnc-job-loaded", obj(&[("lines", get(&st, "loadedLines")), ("label", label)]));
    true
}

/// Öffnet eine G-Code-Datei und legt sie im Stream-Speicher bereit
#[wasm_bindgen]
pub fn jr_load_file(append: Function) -> Promise {
    promise_now(async move {
        let r: Result<bool, JsValue> = async {
            let ext: Array = ["gcode", "nc", "tap", "txt", "ngc", "gc"].iter().map(|s| JsValue::from(*s)).collect();
            let filters: Array = std::iter::once(obj(&[("name", t("stream.dlgFilter").into()), ("extensions", ext.into())])).collect();
            let opts = obj(&[("multiple", false.into()), ("directory", false.into()), ("title", t("stream.dlgTitle").into()), ("filters", filters.into())]);
            let sel = hcall("openDialog", &[opts]).await?;
            if !sel.is_truthy() {
                return Ok(false);
            }
            say(&append, &t("stream.reading"));
            let path = if sel.is_object() { get(&sel, "path") } else { sel };
            let content = hcall("readTextFile", &[path.clone()]).await?;
            let name = JsString::from(jstr(&path)).split_by_pattern(&RegExp::new("[\\\\/]", "")).pop();
            let name = if name.is_truthy() { name } else { "G-Code".into() };
            Ok(jr_load_text(content, name, append.clone(), true))
        }
        .await;
        Ok(match r {
            Ok(b) => b.into(),
            Err(e) => {
                say(&append, &tv("stream.loadError", &[("e", jstr(&e).into())]));
                false.into()
            }
        })
    })
}

// ------------------------------------------------------------------ Live-Bearbeitung

/// Erste Original-Zeile, die im laufenden Job noch geändert werden darf (0 = alles frei, null = hier nicht möglich)
#[wasm_bindgen]
pub fn jr_floor() -> JsValue {
    let st = ss();
    if !get(&st, "isRunning").is_truthy() {
        return 0.into();
    }
    let total = num(&st, "totalLines");
    if !get(&st, "onMachine").is_truthy() {
        return js_sys::Math::min(total, num(&st, "currentLine") + PATCH_MARGIN).into(); // Demo
    }
    let job = get(&machine(), "job");
    // on the SD card: the board has the file, nothing in it can change any more; a check run is not changed either
    if get(&st, "check").is_truthy() || get(&st, "card").is_truthy() || get(&st, "compensated").is_truthy() || !grbl() || get(&job, "stopping").is_truthy() {
        return JsValue::NULL;
    }
    let sent_floor = num(&job, "sent") + PATCH_MARGIN;
    let o = get(&st, "sentOrigin");
    if !o.is_truthy() {
        return js_sys::Math::min(total, sent_floor).into();
    }
    // Fortsetzen: Vorspann + Rest 1:1 -> nur der 1:1-Rest am Ende ist änderbar
    let ol = len(&o);
    let off = ol - total;
    let mut tail = ol;
    while tail > 0.0 && idx(&o, tail - 1.0).as_f64() == Some(tail - 1.0 - off) {
        tail -= 1.0;
    }
    if tail == ol {
        return JsValue::NULL;
    }
    js_sys::Math::min(total, js_sys::Math::max(sent_floor, tail) - off).into()
}

/// Laufenden Job auf neue Zeilen umstellen. Gibt "" oder einen Fehler-Schlüssel zurück
#[wasm_bindgen]
pub fn jr_patch(edited: JsValue) -> Promise {
    promise_now(async move { Ok(patch(edited).await?.into()) })
}
async fn patch(edited: JsValue) -> Result<String, JsValue> {
    let h = host();
    let st = ss();
    if !get(&st, "isRunning").is_truthy() {
        return Ok("notRunning".into());
    }
    let next_v = h.call("jobLines", &[edited]);
    let next = arr(&next_v);
    let old = arr(&get(&st, "loadedLines"));
    // eine zusammenhängende Änderung: gleicher Anfang, gleiches Ende
    let mut a = 0;
    while a < old.len() && a < next.len() && old[a] == next[a] {
        a += 1;
    }
    let mut b = 0;
    while b < old.len() - a && b < next.len() - a && old[old.len() - 1 - b] == next[next.len() - 1 - b] {
        b += 1;
    }
    let del = old.len() - a - b;
    let ins: Array = next[a..next.len() - b].iter().collect();
    if del == 0 && ins.length() == 0 {
        return Ok(String::new());
    }
    let floor = jr_floor();
    let Some(floor) = floor.as_f64() else { return Ok("unsupported".into()) };
    let af = a as f64;
    if af < floor {
        return Ok("locked".into());
    }
    if get(&st, "onMachine").is_truthy() {
        let o = get(&st, "sentOrigin");
        let total = num(&st, "totalLines");
        let off = if o.is_truthy() { len(&o) - total } else { 0.0 };
        let expect = if o.is_truthy() { len(&o) } else { total };
        if let Err(e) = hcall("jobPatch", &[(af + off).into(), (del as f64).into(), ins.clone().into(), expect.into()]).await {
            return Ok(jstr(&e));
        }
        if o.is_truthy() {
            // Rest bleibt 1:1 (gleicher Versatz), nur länger/kürzer
            let n = next.len();
            let head = o.unchecked_ref::<Array>().slice(0, (af + off) as u32);
            for i in 0..n.saturating_sub(a) {
                head.push(&((a + i) as f64).into());
            }
            set(&st, "sentOrigin", head.into());
        }
    } else if af < num(&st, "currentLine") + PATCH_MARGIN {
        return Ok("locked".into());
    }
    set(&st, "loadedLines", next_v.clone());
    set(&st, "totalLines", (next.len() as f64).into());
    let shift = ins.length() as f64 - del as f64;
    let total = next.len() as f64;
    let marks: Array = arr(&get(&st, "marks"))
        .into_iter()
        .map(|m| {
            if num(&m, "line") >= af + del as f64 {
                let c = copy(&m);
                set(&c, "line", (num(&m, "line") + shift).into());
                c
            } else {
                m
            }
        })
        .filter(|m| num(m, "line") < total)
        .collect();
    set(&st, "marks", marks.into());
    update_display();
    dispatch("cnc-job-patched", obj(&[("lines", next_v), ("from", af.into()), ("del", (del as f64).into()), ("ins", ins.length().into())]));
    Ok(String::new())
}

// ------------------------------------------------------------------ Start

/// Startet den Job: an der Maschine (wenn verbunden) oder als Demo
#[wasm_bindgen]
pub fn jr_start(append: Function, resume_from: f64) -> Promise {
    promise_now(async move {
        start(&append, resume_from, To::Machine).await?;
        Ok(JsValue::UNDEFINED)
    })
}

/// Where the finished lines go: straight to the machine, into a file on the board's SD card (nothing starts), or they are
/// only compared with that file and the file is started (sdjob.rs)
#[derive(Clone, Copy, PartialEq)]
enum To {
    Machine,
    CardWrite,
    CardRun,
    /// check mode of the controller (`$C`, checkmode.rs): every line is checked, nothing moves, spindle/laser stay off
    Check,
}

/// Firmware with the check mode `$C` (checked in each one's source, see src-tauri/src/checkmode.rs). Not Marlin,
/// Smoothieware, Ruida, K40 or plotters
fn check_family() -> bool {
    let fw = get(&machine(), "firmware").as_string().unwrap_or_default();
    connected() && grbl() && matches!(fw.as_str(), "GRBL" | "grblHAL" | "FluidNC" | "Grbl_ESP32")
}

/// „In der Steuerung prüfen“: das Programm im Prüfmodus der Steuerung durchlaufen lassen (sendet `$C`, dann den Job)
#[wasm_bindgen]
pub fn jr_check(append: Function) -> Promise {
    promise_now(async move {
        if !check_family() {
            say(&append, &t("chk.needGrbl"));
        } else {
            start(&append, -1.0, To::Check).await?;
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Text zu einem Fehler beim Start des Prüf-Laufs (machine_check_start)
fn check_why(e: &JsValue) -> String {
    let es = jstr(e);
    let mut p = es.splitn(3, ':');
    let (k, a, b) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
    match k {
        // Zeile, die im Prüfmodus trotzdem etwas tun würde
        "refused" => {
            let st = ss();
            let o: Vec<f64> = arr(&get(&st, "sentOrigin")).iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect();
            let i = crate::chkrun::origin_of(a.parse().unwrap_or(0), Some(&o));
            let line = idx(&get(&st, "loadedLines"), i as f64);
            tv("chk.err.refused", &[("n", (i as f64 + 1.0).into()), ("line", if line.is_truthy() { line } else { "".into() }), ("why", t(&format!("chk.why.{b}")).into())])
        }
        "enter" => {
            let k = format!("grbl.err.{a}");
            let w = t(&k);
            tv("chk.err.enter", &[("code", a.into()), ("text", (if w != k { w } else { t("grbl.errUnknown") }).into())])
        }
        _ => {
            let key = format!("chk.err.{k}");
            let w = t(&key);
            if w != key {
                return w;
            }
            let key = format!("m.why.{es}");
            let w = t(&key);
            if w != key { w } else { es }
        }
    }
}

/// SD card: write the job (`run` = false) or start the one written before
#[wasm_bindgen]
pub fn jr_card(append: Function, run: bool) -> Promise {
    promise_now(async move {
        if !(connected() && grbl() && over_wifi()) {
            say(&append, &t("card.needWifi"));
        } else if lathe() {
            say(&append, &t("card.noLathe"));
        } else {
            start(&append, -1.0, if run { To::CardRun } else { To::CardWrite }).await?;
        }
        Ok(JsValue::UNDEFINED)
    })
}

fn over_wifi() -> bool {
    get(&machine(), "port").as_string().is_some_and(|p| p.starts_with("tcp://"))
}

/// Text for what the board or the card answered
fn card_why(e: &JsValue) -> String {
    let es = jstr(e);
    let (k, v) = es.split_once(':').unwrap_or((&es, ""));
    let key = format!("card.err.{k}");
    let w = tv(&key, &[("v", v.into())]);
    if w != key {
        return w;
    }
    let key = format!("m.why.{es}");
    let w = t(&key);
    if w != key { w } else { es }
}

/// The SD card section: only with a machine connected over the network
fn card_box() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if let Some(b) = doc.get_element_by_id("sd-box") {
        let on = connected() && grbl() && over_wifi() && !lathe();
        let _ = b.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if on { "" } else { "none" });
    }
    // „In der Steuerung prüfen“ nur mit einer Steuerung, die den Prüfmodus kennt
    if let Some(b) = doc.get_element_by_id("btn-job-check") {
        let _ = b.unchecked_ref::<web_sys::HtmlElement>().style().set_property("display", if check_family() { "" } else { "none" });
    }
}

fn firmware() -> String {
    let m = machine();
    format!("{} {}", jstr(&get(&m, "firmware")), jstr(&get(&get(&m, "info"), "fw")))
}

async fn start(append: &Function, resume_from: f64, to: To) -> Result<(), JsValue> {
    let h = host();
    let st = ss();
    // Stopp zwischen dem Klick auf Start und dem eigentlichen Start: der Job startet dann nicht mehr (stopSignal.ts)
    let epoch = h.call("stopCount", &[]);
    let say = |s: &str| say(append, s);
    if get(&st, "isRunning").is_truthy() {
        say(&t("stream.alreadyRunning"));
        return Ok(());
    }
    if h.call("probeRunning", &[]).is_truthy() {
        say(&t("pr.running"));
        return Ok(());
    }
    if len(&get(&st, "loadedLines")) == 0.0 {
        say(&t("stream.noGcode"));
        return Ok(());
    }
    // Fertiger Job wird von vorne gestartet
    if num(&st, "currentLine") >= num(&st, "totalLines") {
        set(&st, "currentLine", 0.into());
    }

    // Bohrzyklen (G81/G83/G84 …): kennt GRBL nicht -> vorher in G0/G1 umwandeln (cycles.rs)
    let mut src = get(&st, "loadedLines");
    let mut src_origin = JsValue::NULL;
    if connected() {
        match hcall("invoke", &["gcode_expand_cycles".into(), obj(&[("lines", src.clone())])]).await {
            Ok(e) => {
                if get(&e, "changed").is_truthy() {
                    src = get(&e, "lines");
                    src_origin = get(&e, "origin");
                    if get(&e, "holes").is_truthy() {
                        say(&tv("cyc.expanded", &[("n", get(&e, "holes")), ("lines", get(&get(&e, "lines"), "length"))]));
                    }
                    if get(&e, "taps").is_truthy() {
                        say(&tv("cyc.tapWarn", &[("n", get(&e, "taps"))]));
                    }
                }
            }
            Err(e) => {
                // "Zeilenindex:Grund"
                let es = jstr(&e);
                let Some(m) = RegExp::new("^(\\d+):(.*)$", "").exec(&es) else {
                    say(&tv("cyc.refused", &[("n", "?".into()), ("line", "".into()), ("why", es.into())]));
                    return Ok(());
                };
                let i: f64 = m.get(1).as_string().unwrap_or_default().parse().unwrap_or(f64::NAN);
                let why_raw = m.get(2).as_string().unwrap_or_default();
                let why = if why_raw.starts_with("unsupported") {
                    tv("cyc.err.unsupported", &[("code", why_raw.chars().skip(12).collect::<String>().into())])
                } else {
                    t(&format!("cyc.err.{why_raw}"))
                };
                let line = idx(&get(&st, "loadedLines"), i);
                let line = if line.is_truthy() { line } else { "".into() };
                say(&tv("cyc.refused", &[("n", (i + 1.0).into()), ("line", line), ("why", why.into())]));
                return Ok(());
            }
        }
    }

    // Drehbank: kein Fortsetzen mitten im Programm, und vor jedem Start die Sicherheitsfrage (der Prüf-Lauf startet nichts)
    if lathe() && to != To::Check {
        if resume_from > 0.0 {
            say(&t("lathe.noResume"));
            return Ok(());
        }
        if connected() && (!hcall("latheStartOk", &[]).await?.is_truthy() || get(&st, "isRunning").is_truthy() || !connected() || !lathe()) {
            return Ok(());
        }
    }

    // Koordinatensystem frisch lesen (Fortsetzen braucht es; M30/Reset können es umgestellt haben)
    if connected() && !alarm() && !hcall("ensureWcsForJob", &[]).await?.is_truthy() {
        return Ok(());
    }

    // Fortsetzen: Vorspann (Zustand herstellen) + Job ab der Zeile; jede Zeile merkt sich ihre Original-Nummer
    let mut base = src.clone();
    let mut base_origin = src_origin.clone();
    if resume_from > 0.0 {
        let r: Result<(), JsValue> = async {
            // umgewandelte Bohrzyklen: ab der ersten neuen Zeile, die zur gewählten Original-Zeile gehört
            let from = if src_origin.is_truthy() {
                let i = arr(&src_origin).iter().position(|o| o.as_f64().is_some_and(|v| v >= resume_from)).map(|i| i as f64).unwrap_or(-1.0);
                js_sys::Math::max(0.0, i)
            } else {
                resume_from
            };
            // in der App baut Rust den Vorspann (jobresume.rs), sonst das Fenster
            let wcs = if grbl() { get(&machine(), "wcs") } else { "".into() };
            let plan = hcall("resumeInRust", &[src.clone(), from.into(), mode(), wcs]).await?;
            let pre = arr(&crate::spindlew::resume_pre(&get(&plan, "pre")));
            let rest = arr(&get(&plan, "rest"));
            base = pre.iter().chain(rest.iter()).collect::<Array>().into();
            let mut bo: Vec<f64> = pre.iter().map(|_| from).chain((0..rest.len()).map(|i| from + i as f64)).collect();
            let mut bo_v: Array = bo.iter().map(|v| JsValue::from_f64(*v)).collect();
            if src_origin.is_truthy() {
                bo_v = bo.drain(..).map(|i| idx(&src_origin, i)).collect();
            }
            base_origin = bo_v.into();
            say(&tv("res.started", &[("n", (resume_from + 1.0).into()), ("pre", (pre.len() as f64).into())]));
            Ok(())
        }
        .await;
        if let Err(e) = r {
            say(&tv("res.refused", &[("e", err_text(&e).into())]));
            return Ok(());
        }
    }

    if connected() {
        if alarm() {
            say(&t("m.unlockFirst"));
            return Ok(());
        }
        if h.call("macroRunning", &[]).is_truthy() {
            say(&t("macro.block.busy"));
            return Ok(());
        }
        // Laser-Modus an der Fräse: GRBL schaltet die Spindel bei jeder Eilfahrt (G0) ab
        let mill = mode().as_string().as_deref() == Some("mill");
        let laser_mode = crate::fixw::mcall(&get(&machine(), "settings"), "get", &["$32".into()]).as_string().as_deref() == Some("1");
        if (mill || lathe()) && grbl() && laser_mode {
            let re = RegExp::new("\\bM0?[34]\\b", "i");
            if arr(&get(&st, "loadedLines")).iter().any(|l| re.test(&jstr(l))) {
                say(&t("stream.laserModeMill"));
                return Ok(());
            }
        }
        let refused = h.call("aAxisRefused", &[get(&st, "loadedLines")]);
        if refused.is_truthy() {
            say(&jstr(&refused));
            return Ok(());
        }
        // Höhenkarte: Z an die gemessene Oberfläche anpassen (nur Fräse mit GRBL)
        let mut send = base.clone();
        set(&st, "sentOrigin", base_origin.clone());
        set(&st, "compensated", false.into());
        let hm = h.call("getHeightMap", &[]);
        if h.call("heightMapEnabled", &[]).is_truthy() && hm.is_truthy() && mode().as_string().as_deref() == Some("mill") && grbl() {
            let r: Result<(), JsValue> = async {
                // nur Rust (heightmap.rs); gesendet wird erst nach den Prüfungen unten
                let c = hcall("compensateInRust", &[base.clone(), hm.clone()]).await?;
                send = get(&c, "lines");
                set(&st, "compensated", true.into());
                let origin = get(&c, "origin");
                let so: JsValue = if base_origin.is_truthy() { arr(&origin).iter().map(|i| idx(&base_origin, i.as_f64().unwrap_or(f64::NAN))).collect::<Array>().into() } else { origin };
                set(&st, "sentOrigin", so);
                let r = call("heightRange", &[hm.clone()])?;
                say(&tv("hm.applied", &[("min", fixed(num(&r, "min"), 2).into()), ("max", fixed(num(&r, "max"), 2).into()), ("n", get(&send, "length"))]));
                let out = get(&c, "outside");
                if out.is_truthy() {
                    say(&tv("hm.outside", &[("n", out)]));
                }
                Ok(())
            }
            .await;
            if let Err(e) = r {
                say(&tv("hm.refused", &[("e", err_text(&e).into())]));
                return Ok(());
            }
        }
        // Maschinengrenzen: geprüft wird genau das, was gleich gesendet wird
        // Werkzeugmagazin: Plätze und Werkzeug in der Spindel (fährt höchstens nach einer Frage und startet nie den Job).
        // Von der SD-Karte gibt es keinen Werkzeugwechsel (sdjob.rs lehnt solche Jobs ab)
        if to == To::Machine && !hcall("magazineAllowsStart", &[send.clone(), get(&st, "firstTool"), (resume_from > 0.0).into(), append.clone().into()]).await?.is_truthy() {
            return Ok(());
        }
        if !hcall("limitsAllowStart", &[send.clone(), append.clone().into()]).await?.is_truthy() {
            return Ok(());
        }
        // Start-Checkliste (startlist.rs): vor dem echten Start, nicht beim Fortsetzen und nicht für den Prüf-Lauf.
        // Nur „Starten“ mit allen Haken geht weiter – Abbrechen oder Schließen sendet nichts
        if (to == To::Machine || to == To::CardRun) && resume_from <= 0.0 && !crate::startlist::confirm(&mode().as_string().unwrap_or_default()).await {
            say(&t("scl.cancelled"));
            return Ok(());
        }
        if get(&st, "isRunning").is_truthy() || !connected() || alarm() {
            return Ok(()); // während der Frage geändert
        }
        if !js_sys::Object::is(&epoch, &h.call("stopCount", &[])) {
            return Ok(()); // inzwischen Stopp gedrückt: nicht mehr starten
        }
        if to == To::CardWrite {
            say(&t("card.writing"));
            match hcall("invoke", &["card_upload".into(), obj(&[("lines", send)])]).await {
                Ok(proven) => say(&t(if proven.is_truthy() { "card.written" } else { "card.writtenBlind" })),
                Err(e) => say(&tv("card.failed", &[("e", card_why(&e).into())])),
            }
            return Ok(());
        }
        if to == To::Check {
            if !check_family() {
                return Ok(());
            }
            set(&st, "currentLine", 0.into());
            set(&st, "isRunning", true.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", true.into());
            set(&st, "card", false.into());
            set(&st, "check", true.into());
            say(&t("chk.entering"));
            match hcall("invoke", &["machine_check_start".into(), obj(&[("lines", send)])]).await {
                Ok(n) => say(&tv("chk.started", &[("n", n)])),
                Err(e) => {
                    set(&st, "isRunning", false.into());
                    set(&st, "onMachine", false.into());
                    set(&st, "check", false.into());
                    say(&tv("chk.failed", &[("e", check_why(&e).into())]));
                }
            }
            emit_progress();
            return Ok(());
        }
        if to == To::CardRun {
            set(&st, "currentLine", 0.into());
            set(&st, "isRunning", true.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", true.into());
            set(&st, "card", "ours".into());
            set(&st, "check", false.into());
            match hcall("invoke", &["card_run".into(), obj(&[("lines", send), ("firmware", firmware().into())])]).await {
                Ok(n) => say(&tv("card.started", &[("n", n)])),
                Err(e) => {
                    set(&st, "isRunning", false.into());
                    set(&st, "onMachine", false.into());
                    set(&st, "card", false.into());
                    say(&tv("card.failed", &[("e", card_why(&e).into())]));
                }
            }
            emit_progress();
            return Ok(());
        }
        let r: Result<(), JsValue> = async {
            set(&st, "currentLine", js_sys::Math::max(0.0, resume_from).into());
            set(&st, "isRunning", true.into());
            set(&st, "isPaused", false.into());
            set(&st, "onMachine", true.into());
            set(&st, "card", false.into());
            set(&st, "check", false.into());
            let n = hcall("jobStart", &[send.clone()]).await?;
            say(&tv("m.jobStarted", &[("n", n)]));
            emit_progress();
            Ok(())
        }
        .await;
        if let Err(e) = r {
            set(&st, "isRunning", false.into());
            set(&st, "onMachine", false.into());
            let es = jstr(&e);
            let k = format!("m.why.{es}");
            let w = t(&k);
            say(&tv("m.jobStartFailed", &[("e", (if w != k { w } else { es }).into())]));
            emit_progress();
        }
        return Ok(());
    }

    // ---- DEMO ohne Maschine ----
    if !js_sys::Object::is(&epoch, &h.call("stopCount", &[])) || get(&st, "isRunning").is_truthy() {
        return Ok(()); // inzwischen Stopp gedrückt bzw. schon gestartet
    }
    say(&t("stream.simulated"));
    if resume_from > 0.0 {
        set(&st, "currentLine", resume_from.into());
    }
    set(&st, "isRunning", true.into());
    set(&st, "shouldStop", false.into());
    emit_progress();
    say(&t("stream.started"));
    let stop = || get(&ss(), "shouldStop").is_truthy();
    while num(&st, "currentLine") < num(&st, "totalLines") && !stop() {
        while get(&st, "isPaused").is_truthy() && !stop() {
            sleep(200).await;
        }
        if stop() {
            break;
        }
        let cur = num(&st, "currentLine");
        let line: JsString = idx(&get(&st, "loadedLines"), cur).unchecked_into();
        let code = line
            .replace_by_pattern(&RegExp::new("\\([^)]*\\)", "g"), "")
            .replace_by_pattern(&RegExp::new(";.*$", ""), "")
            .trim()
            .to_upper_case();
        set(&st, "currentLine", (cur + 1.0).into());
        if RegExp::new("^M0?[01]$", "").test(&String::from(code)) {
            // Werkzeugwechsel auch im Demo zeigen
            set(&st, "isPaused", true.into());
            let note = RegExp::new("\\(([^)]*)\\)", "").exec(&String::from(line)).map(|m| m.get(1)).filter(|v| v.is_truthy()).unwrap_or_else(|| "".into());
            say(&tv("stream.toolChange", &[("note", note.into())]));
        }
        emit_progress();
        sleep(30).await;
    }
    say(&if stop() { t("stream.aborted") } else { t("stream.finished") });
    let aborted = stop();
    set(&st, "isRunning", false.into());
    set(&st, "isPaused", false.into());
    emit_progress();
    emit_done(aborted, true, &st, mode());
    Ok(())
}
