//! EINGANGS-ANZEIGE IM REITER „MASCHINE“: ABLAUF IN RUST – vorher src/ui/pinLeds.ts.
//!
//! Lämpchen je Eingang (Feld „Pn:“ im GRBL-Statusbericht, bei Marlin die Antwort auf M119), Wechsel in der Konsole,
//! Endschalter-Test ($21 kurz aus, nach einem Abbruch beim nächsten Verbinden zurück), Freigeben (🔓 / F11:
//! Reset, dann $X; ist noch ein Endschalter gedrückt, $21 kurz aus, bis alle frei sind und die Maschine steht).
//! Gesendet wird nur über send/sendAndWait/realtime aus machine.ts – der Stopp hängt nicht an diesem Teil.
//! Texte kommen fertig übersetzt als Daten in die Lämpchen-Zeile (machw.rs), nie als HTML.
//! host: t, machine, MACHINE_EVENT, send, sendAndWait, errorText, realtime, RT.
use crate::edcmd::{doc, global_fn, go, jstr};
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::{Array, Promise, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// Anschluss, an dem $21 für den Test (oder das Freigeben) ausgeschaltet ist
const KEY_TEST: &str = "cnc_craft_limit_test";
const AXES: [&str; 9] = ["X", "Y", "Z", "A", "B", "C", "U", "V", "W"];
const CTRL: [&str; 5] = ["D", "H", "S", "R", "E"];
const EXTRA: [&str; 3] = ["O", "M", "F"];

type Pins = Vec<String>;

#[derive(Default)]
struct St {
    seen: Pins,
    last: Option<Pins>,
    marlin_pins: Option<Pins>,
    marlin_collect: Option<Pins>,
    marlin_timer: i32,
    testing: bool,
    releasing: bool,
    bypass: bool,
    restoring: bool,
    drawn: Vec<(String, String)>,
}

struct Ctx {
    g: G,
    log: JsValue,
    s: RefCell<St>,
    ev: String,
}
type C = Rc<Ctx>;

fn lg(c: &Ctx, m: JsValue) {
    let _ = fcall(&c.log, &JsValue::NULL, &[m], "log");
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn store_remove() {
    if let Some(s) = storage() {
        let _ = s.remove_item(KEY_TEST);
    }
}
fn store_port(c: &Ctx) {
    let p = pget(&c.g.v("machine"), "port").unwrap_or(JsValue::UNDEFINED);
    let v = if p.is_truthy() { js_string(&p) } else { "?".to_string() };
    if let Some(s) = storage() {
        let _ = s.set_item(KEY_TEST, &v);
    }
}
fn by_id(id: &str) -> JsValue {
    mc(&doc(), "getElementById", &[id.into()]).unwrap_or(JsValue::NULL)
}
/// String(v) wie in JS
fn js_string(v: &JsValue) -> String {
    fcall(&global_fn("String").into(), &JsValue::NULL, &[v.clone()], "String").map(|s| jstr(&s)).unwrap_or_default()
}
fn m(c: &Ctx, k: &str) -> JsValue {
    pget(&c.g.v("machine"), k).unwrap_or(JsValue::UNDEFINED)
}
fn connected(c: &Ctx) -> bool {
    m(c, "connected").is_truthy()
}
fn protocol(c: &Ctx) -> JsValue {
    m(c, "protocol")
}
fn is_grbl(c: &Ctx) -> bool {
    protocol(c) == JsValue::from("grbl")
}
fn is_marlin(c: &Ctx) -> bool {
    protocol(c) == JsValue::from("marlin")
}
fn state(c: &Ctx) -> JsValue {
    pget(&m(c, "status"), "state").unwrap_or(JsValue::UNDEFINED)
}
/// /grblHAL|FluidNC/i.test(machine.firmware)
fn hal(c: &Ctx) -> bool {
    let f = js_string(&m(c, "firmware")).to_ascii_lowercase();
    f.contains("grblhal") || f.contains("fluidnc")
}
fn job_active(c: &Ctx) -> bool {
    pget(&m(c, "job"), "active").map(|v| v.is_truthy()).unwrap_or(false)
}
fn set_last_alarm(c: &Ctx) {
    set(&c.g.v("machine"), "lastAlarm", 0);
}
fn settings_has(c: &Ctx, k: &str) -> bool {
    mc(&m(c, "settings"), "has", &[k.into()]).map(|v| v.is_truthy()).unwrap_or(false)
}
fn settings_get(c: &Ctx, k: &str) -> JsValue {
    mc(&m(c, "settings"), "get", &[k.into()]).unwrap_or(JsValue::UNDEFINED)
}
fn to_number(v: &JsValue) -> f64 {
    fcall(&global_fn("Number").into(), &JsValue::NULL, &[v.clone()], "Number").ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
}
fn add(set: &mut Pins, p: &str) {
    if !set.iter().any(|x| x == p) {
        set.push(p.to_string());
    }
}
fn has(set: &Pins, p: &str) -> bool {
    set.iter().any(|x| x == p)
}

/// aktueller Zustand: None = unbekannt
fn current(c: &Ctx) -> Option<Pins> {
    if !connected(c) {
        return None;
    }
    if is_marlin(c) {
        return c.s.borrow().marlin_pins.clone();
    }
    if !is_grbl(c) || !state(c).is_truthy() {
        return None;
    }
    let raw = pget(&m(c, "status"), "pins").unwrap_or(JsValue::UNDEFINED);
    let s = if raw.is_truthy() { js_string(&raw) } else { String::new() };
    let mut out = Pins::new();
    for ch in s.to_uppercase().chars().filter(|ch| ch.is_ascii_uppercase()) {
        add(&mut out, &ch.to_string());
    }
    Some(out)
}

fn label(c: &Ctx, p: &str) -> String {
    if AXES.contains(&p) {
        return p.to_string();
    }
    c.g.t(&format!("pin.name.{p}")).map(|v| jstr(&v)).unwrap_or_default()
}
/// Langer Name für Konsole/Tooltip
fn long_name(c: &Ctx, p: &str) -> String {
    let v = if AXES.contains(&p) { c.g.tw("pin.axisName", &[("a", p.into())]) } else { c.g.t(&format!("pin.long.{p}")) };
    v.map(|v| jstr(&v)).unwrap_or_default()
}
/// ein Lämpchen als Daten für die Zeile
fn led(c: &Ctx, p: &str, st: &Option<Pins>, warn_only: bool) -> JsValue {
    let on = st.as_ref().map(|s| has(s, p)).unwrap_or(false);
    let cls = match st {
        None => "pin-unknown",
        Some(_) if on => {
            if warn_only {
                "pin-warnstate"
            } else {
                "pin-hit"
            }
        }
        Some(_) => "pin-ok",
    };
    let key = if st.is_none() { "pin.unknown" } else if on { "pin.triggered" } else { "pin.free" };
    let state = c.g.t(key).map(|v| jstr(&v)).unwrap_or_default();
    obj(&[
        ("p", p.into()),
        ("cls", format!("pin-led {cls}").into()),
        ("tip", format!("{}: {}", long_name(c, p), state).into()),
        ("label", label(c, p).into()),
    ])
}
/// Lämpchen-Zeile zeichnen (nur bei Änderungen – der Statusbericht kommt mehrmals pro Sekunde)
fn paint_row(c: &Ctx, el: &JsValue, items: &[JsValue]) -> R<()> {
    let arr: Array = items.iter().collect();
    let json = jstr(&JSON::stringify(&arr)?.into());
    let id = jstr(&pget(el, "id")?);
    let same = c.s.borrow().drawn.iter().any(|(k, v)| *k == id && *v == json);
    if !same {
        {
            let mut s = c.s.borrow_mut();
            match s.drawn.iter_mut().find(|(k, _)| *k == id) {
                Some(e) => e.1 = json.clone(),
                None => s.drawn.push((id, json.clone())),
            }
        }
        crate::machw::mount_pin_row(el.clone().unchecked_into(), &json)?;
    }
    Ok(())
}

fn render(c: &C) -> R<()> {
    let st = current(c);
    if let Some(s) = &st {
        let mut b = c.s.borrow_mut();
        for p in s {
            add(&mut b.seen, p);
        }
    }
    let seen = c.s.borrow().seen.clone();
    let axes: Vec<&str> = ["X", "Y", "Z"].into_iter().chain(AXES[3..].iter().copied().filter(|a| has(&seen, a))).collect();
    let main = by_id("pin-row-main");
    let ctrl = by_id("pin-row-ctrl");
    if main.is_truthy() {
        let mut items: Vec<JsValue> = axes.iter().map(|a| led(c, a, &st, false)).collect();
        items.push(obj(&[("p", "".into()), ("cls", "".into()), ("tip", "".into()), ("label", "".into()), ("sep", true.into())]));
        items.push(led(c, "P", &st, false));
        if has(&seen, "O") {
            items.push(led(c, "O", &st, true));
        }
        paint_row(c, &main, &items)?;
    }
    if ctrl.is_truthy() {
        let marlin = is_marlin(c);
        let list: Vec<&str> = if marlin { vec![] } else { CTRL.iter().copied().filter(|x| *x != "E" || hal(c) || has(&seen, "E")).collect() };
        let extra: Vec<&str> = EXTRA.iter().copied().filter(|x| *x != "O" && has(&seen, x)).collect();
        let mut items: Vec<JsValue> = list.iter().map(|x| led(c, x, &st, false)).collect();
        items.extend(extra.iter().map(|x| led(c, x, &st, *x == "M")));
        paint_row(c, &ctrl, &items)?;
        set(&pget(&ctrl, "style")?, "display", if list.len() + extra.len() > 0 { "" } else { "none" });
    }
    // Hinweis: alle Endschalter gleichzeitig rot -> meist Öffner-Schalter mit falscher Invertierung
    let w = by_id("pin-warn");
    if w.is_truthy() {
        let all_hit = match &st {
            Some(s) => is_grbl(c) && ["X", "Y", "Z"].iter().all(|a| has(s, a)) && state(c) != JsValue::from("Home"),
            None => false,
        };
        set(&pget(&w, "style")?, "display", if all_hit { "" } else { "none" });
        if all_hit {
            set(&w, "textContent", c.g.t("pin.allHit")?);
        }
    }
    // Wechsel in der Konsole melden
    let last = c.s.borrow().last.clone();
    if let (Some(s), Some(l)) = (&st, &last) {
        let nm = |p: &str| if AXES.contains(&p) { long_name(c, p) } else { label(c, p) };
        for p in s {
            if !has(l, p) {
                lg(c, c.g.tw("pin.logHit", &[("name", nm(p).into())])?);
            }
        }
        for p in l {
            if !has(s, p) {
                lg(c, c.g.tw("pin.logFree", &[("name", nm(p).into())])?);
            }
        }
    }
    c.s.borrow_mut().last = st.clone();
    check_bypass_end(c, &st);
    Ok(())
}

// ---------------- Endschalter testen (GRBL, $21 kurz aus) ----------------
fn test_ui(c: &Ctx) -> R<()> {
    let testing = c.s.borrow().testing;
    let b = by_id("pin-test");
    let w = by_id("pin-test-warn");
    if b.is_truthy() {
        let txt = if testing { format!("✔ {}", jstr(&c.g.t("pin.testEnd")?)) } else { format!("🧪 {}", jstr(&c.g.t("pin.test")?)) };
        set(&b, "textContent", txt);
        mc(&pget(&b, "classList")?, "toggle", &["pin-test-on".into(), testing.into()])?;
    }
    if w.is_truthy() {
        set(&pget(&w, "style")?, "display", if testing { "" } else { "none" });
        set(&w, "textContent", if testing { c.g.t("pin.testActive")? } else { "".into() });
    }
    Ok(())
}
async fn send_and_wait(c: &Ctx, line: &str, ms: f64, quiet: Option<bool>) -> R<JsValue> {
    let mut a = vec![line.into(), ms.into()];
    if let Some(q) = quiet {
        a.push(q.into());
    }
    JsFuture::from(Promise::resolve(&c.g.c("sendAndWait", &a)?)).await
}
async fn set_hard(c: &Ctx, on: bool) -> R<bool> {
    let a = send_and_wait(c, &format!("$21={}", if on { 1 } else { 0 }), 5000.0, None).await?;
    if !pget(&a, "ok")?.is_truthy() {
        let code = pget(&a, "code")?;
        let e = if code.is_truthy() && code.gt(&JsValue::from(0)) {
            c.g.c("errorText", &[code])?
        } else if code.is_null() || code.is_undefined() {
            "".into()
        } else {
            js_string(&code).into()
        };
        lg(c, c.g.tw("pin.testFail", &[("e", e)])?);
        return Ok(false);
    }
    Ok(true)
}
async fn end_test(c: &C) -> R<()> {
    if !connected(c) {
        return Ok(());
    }
    if set_hard(c, true).await? {
        c.s.borrow_mut().testing = false;
        store_remove();
        lg(c, c.g.t("pin.testOff")?);
        test_ui(c)?;
    }
    Ok(())
}
async fn test_click(c: C) -> R<()> {
    if !connected(&c) {
        lg(&c, c.g.t("conn.connectFirst")?);
        return Ok(());
    }
    if !is_grbl(&c) {
        return Ok(());
    }
    if c.s.borrow().testing {
        return end_test(&c).await;
    }
    if job_active(&c) {
        lg(&c, c.g.t("sp.jobRunning")?);
        return Ok(());
    }
    if !settings_has(&c, "$21") {
        send_and_wait(&c, "$$", 5000.0, Some(true)).await?;
    }
    let v = settings_get(&c, "$21");
    if v.is_undefined() {
        lg(&c, c.g.t("pin.testNoSetting")?);
        return Ok(());
    }
    if to_number(&v) == 0.0 {
        lg(&c, c.g.t("pin.testAlreadyOff")?);
        return Ok(());
    }
    let ok = mc(&web_sys::window().ok_or_else(|| terr("window"))?.into(), "confirm", &[c.g.t("pin.testConfirm")?])?;
    if !ok.is_truthy() {
        return Ok(());
    }
    if !set_hard(&c, false).await? {
        return Ok(());
    }
    c.s.borrow_mut().testing = true;
    store_port(&c);
    // Alarm 1 vom letzten Druck noch aktiv? Jetzt (ohne harte Endschalter) entsperren
    if state(&c) == JsValue::from("Alarm") {
        send_and_wait(&c, "$X", 5000.0, None).await?;
    }
    lg(&c, c.g.t("pin.testOn")?);
    test_ui(&c)
}
/// Nach einem Abbruch im Test: $21 beim nächsten Verbinden wieder einschalten
async fn restore_after_reconnect(c: C) -> R<()> {
    let port = storage().and_then(|s| s.get_item(KEY_TEST).ok().flatten());
    let port = match port {
        Some(p) if !p.is_empty() => p,
        _ => return Ok(()),
    };
    if !connected(&c) || !is_grbl(&c) || c.s.borrow().testing {
        return Ok(());
    }
    let mp = m(&c, "port");
    if port != "?" && mp.is_truthy() && JsValue::from(port.as_str()) != mp {
        return Ok(());
    }
    if set_hard(&c, true).await? {
        store_remove();
        lg(&c, c.g.t("pin.testRestored")?);
    }
    Ok(())
}

// ---------------- Freigeben (wie F11 in Estlcam) ----------------
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms as i32);
        }
    });
    let _ = JsFuture::from(p).await;
}
/// wartet auf ein Maschinen-Ereignis `ty` (true) oder die Zeit (false); horcht ab sofort
fn wait_for(c: &Ctx, ty: &str, ms: f64) -> Promise {
    let ev = c.ev.clone();
    let ty = ty.to_string();
    Promise::new(&mut |res, _| {
        let Some(w) = web_sys::window() else { return };
        let slot: Rc<RefCell<Option<(JsValue, i32)>>> = Rc::new(RefCell::new(None));
        let done = {
            let slot = slot.clone();
            let ev = ev.clone();
            let res = res.clone();
            Rc::new(move |v: bool| {
                if let Some((h, timer)) = slot.borrow_mut().take() {
                    if let Some(w) = web_sys::window() {
                        w.clear_timeout_with_handle(timer);
                        let _ = mc(&w.into(), "removeEventListener", &[ev.as_str().into(), h]);
                    }
                    let _ = res.call1(&JsValue::NULL, &v.into());
                }
            })
        };
        let d1 = done.clone();
        let ty2 = ty.clone();
        let h = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            let det = pget(&e, "detail").unwrap_or(JsValue::UNDEFINED);
            let t = if !det.is_object() { JsValue::UNDEFINED } else { pget(&det, "type").unwrap_or(JsValue::UNDEFINED) };
            if t == JsValue::from(ty2.as_str()) {
                d1(true);
            }
        })
        .into_js_value();
        let d2 = done.clone();
        let tcb = Closure::once_into_js(move || d2(false));
        let timer = w.set_timeout_with_callback_and_timeout_and_arguments_0(tcb.unchecked_ref(), ms as i32).unwrap_or(0);
        *slot.borrow_mut() = Some((h.clone(), timer));
        let _ = mc(&w.into(), "addEventListener", &[ev.as_str().into(), h]);
    })
}
fn axes_hit(st: &Option<Pins>) -> Vec<String> {
    match st {
        Some(s) => AXES.iter().filter(|a| has(s, a)).map(|a| a.to_string()).collect(),
        None => vec![],
    }
}
fn check_bypass_end(c: &C, st: &Option<Pins>) {
    {
        let s = c.s.borrow();
        if !s.bypass || s.restoring || st.is_none() || !connected(c) {
            return;
        }
    }
    if !axes_hit(st).is_empty() || state(c) != JsValue::from("Idle") {
        return;
    }
    c.s.borrow_mut().restoring = true;
    let c2 = c.clone();
    go(async move {
        let r = set_hard(&c2, true).await;
        if let Ok(true) = r {
            c2.s.borrow_mut().bypass = false;
            store_remove();
            if let Ok(t) = c2.g.t("rel.restored") {
                lg(&c2, t);
            }
        }
        c2.s.borrow_mut().restoring = false;
        r.map(|_| ())
    });
}
fn error_line(c: &Ctx, e: &JsValue) -> JsValue {
    let head = c.g.t("log.error").map(|v| js_string(&v)).unwrap_or_default();
    format!("{} {}", head, js_string(e)).into()
}
async fn release(c: C) -> R<()> {
    if !connected(&c) {
        lg(&c, c.g.t("conn.connectFirst")?);
        return Ok(());
    }
    if !is_grbl(&c) {
        JsFuture::from(Promise::resolve(&c.g.c("send", &["$X".into()])?)).await?;
        set_last_alarm(&c);
        return Ok(());
    }
    if job_active(&c) {
        lg(&c, c.g.t("sp.jobRunning")?);
        return Ok(());
    }
    if c.s.borrow().releasing {
        return Ok(());
    }
    c.s.borrow_mut().releasing = true;
    let r = release_run(&c).await;
    if let Err(e) = r {
        lg(&c, error_line(&c, &e));
    }
    c.s.borrow_mut().releasing = false;
    Ok(())
}
async fn release_run(c: &C) -> R<()> {
    lg(c, c.g.t("rel.start")?);
    let welcome = wait_for(c, "welcome", 3000.0);
    let reset = pget(&c.g.v("RT"), "reset")?;
    JsFuture::from(Promise::resolve(&c.g.c("realtime", &[reset])?)).await?;
    JsFuture::from(welcome).await?;
    sleep(700.0).await; // Board-Infos und frischer Status nach dem Reset
    let ack = send_and_wait(c, "$X", 5000.0, None).await?;
    sleep(400.0).await;
    let hit = axes_hit(&current(c));
    let (testing, bypass) = {
        let s = c.s.borrow();
        (s.testing, s.bypass)
    };
    if !hit.is_empty() && !testing && !bypass {
        if !settings_has(c, "$21") {
            send_and_wait(c, "$$", 5000.0, Some(true)).await?;
        }
        let v = settings_get(c, "$21");
        let v = if v.is_null() || v.is_undefined() { JsValue::from(0) } else { v };
        if to_number(&v) != 0.0 {
            if !set_hard(c, false).await? {
                return Ok(());
            }
            c.s.borrow_mut().bypass = true;
            store_port(c);
            send_and_wait(c, "$X", 5000.0, None).await?;
            lg(c, c.g.tw("rel.bypass", &[("axes", hit.join(", ").into())])?);
            set_last_alarm(c);
            return Ok(());
        }
    }
    sleep(200.0).await;
    if state(c) == JsValue::from("Alarm") || !pget(&ack, "ok")?.is_truthy() {
        lg(c, c.g.t("rel.still")?);
    } else {
        set_last_alarm(c);
        lg(c, c.g.t("rel.ok")?);
    }
    Ok(())
}

// ---------------- Marlin: M119 ----------------
fn ci_starts(s: &str, p: &str) -> bool {
    s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p)
}
/// Rest nach dem Namen: `\s*:\s*(TRIGGERED|open)` (Groß/klein egal) – Some(true) = TRIGGERED
fn tail_state(rest: &str) -> Option<bool> {
    let r = rest.trim_start_matches(crate::flinsp::js_ws);
    let r = r.strip_prefix(':')?;
    let r = r.trim_start_matches(crate::flinsp::js_ws);
    if ci_starts(r, "triggered") {
        Some(true)
    } else if ci_starts(r, "open") {
        Some(false)
    } else {
        None
    }
}
/// `^([xyzijkuvw])\d?_(min|max)\s*:\s*(TRIGGERED|open)`/i → (Achse, ausgelöst)
fn match_axis(s: &str) -> Option<(char, bool)> {
    let mut it = s.char_indices();
    let (_, a) = it.next()?;
    if !"xyzijkuvw".contains(a.to_ascii_lowercase()) || !a.is_ascii() {
        return None;
    }
    let mut rest = &s[1..];
    if rest.starts_with(|ch: char| ch.is_ascii_digit()) && rest[1..].starts_with('_') {
        rest = &rest[1..];
    }
    let rest = rest.strip_prefix('_')?;
    if !(ci_starts(rest, "min") || ci_starts(rest, "max")) {
        return None;
    }
    Some((a, tail_state(&rest[3..])?))
}
/// `^(z_probe|probe|z_min_probe|bltouch)\s*:\s*(TRIGGERED|open)`/i → ausgelöst
fn match_probe(s: &str) -> Option<bool> {
    for alt in ["z_probe", "probe", "z_min_probe", "bltouch"] {
        if ci_starts(s, alt) {
            if let Some(v) = tail_state(&s[alt.len()..]) {
                return Some(v);
            }
        }
    }
    None
}
fn set_timer(f: impl FnOnce() + 'static, ms: i32) -> i32 {
    let cb = Closure::once_into_js(f);
    web_sys::window().and_then(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms).ok()).unwrap_or(0)
}
fn clear_timer(id: i32) {
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(id);
    }
}
async fn m119_click(c: C) -> R<()> {
    if !connected(&c) {
        lg(&c, c.g.t("conn.connectFirst")?);
        return Ok(());
    }
    let old = {
        let mut s = c.s.borrow_mut();
        s.marlin_collect = Some(Pins::new());
        s.marlin_timer
    };
    clear_timer(old);
    // Antwortzeilen kommen kurz nacheinander; nach einer Pause gilt die Abfrage als fertig
    let c2 = c.clone();
    let id = set_timer(
        move || {
            let take = c2.s.borrow_mut().marlin_collect.take();
            if let Some(col) = take {
                c2.s.borrow_mut().marlin_pins = Some(col);
                let _ = render(&c2);
            }
        },
        1500,
    );
    c.s.borrow_mut().marlin_timer = id;
    let r = (|| c.g.c("send", &["M119".into()]))();
    let r = match r {
        Ok(p) => JsFuture::from(Promise::resolve(&p)).await,
        Err(e) => Err(e),
    };
    if let Err(e) = r {
        lg(&c, error_line(&c, &e));
    }
    Ok(())
}
fn on_marlin_line(c: &C, text: &str) {
    let s = text.trim_matches(crate::flinsp::js_ws);
    if s.to_ascii_lowercase().contains("reporting endstop status") {
        c.s.borrow_mut().marlin_collect = Some(Pins::new());
        return;
    }
    let ma = match_axis(s);
    let pr = match_probe(s);
    if ma.is_none() && pr.is_none() {
        return;
    }
    let old = {
        let mut b = c.s.borrow_mut();
        if b.marlin_collect.is_none() {
            b.marlin_collect = Some(b.marlin_pins.clone().unwrap_or_default());
        }
        let col = b.marlin_collect.as_mut().expect("eben gesetzt");
        if let Some((a, hit)) = ma {
            let a = match a.to_ascii_uppercase() {
                'I' => 'A',
                'J' => 'B',
                'K' => 'C',
                x => x,
            };
            if hit {
                add(col, &a.to_string());
            }
        }
        if pr == Some(true) {
            add(col, "P");
        }
        // sofort anzeigen (Zwischenstand), endgültig nach der Pause
        b.marlin_pins = b.marlin_collect.clone();
        b.marlin_timer
    };
    clear_timer(old);
    let c2 = c.clone();
    let id = set_timer(move || c2.s.borrow_mut().marlin_collect = None, 800);
    c.s.borrow_mut().marlin_timer = id;
    let _ = render(c);
}

fn on_machine(c: &C, e: &JsValue) {
    let det = pget(e, "detail").unwrap_or(JsValue::UNDEFINED);
    let det = if det.is_object() { det } else { obj(&[]) };
    let ty = pget(&det, "type").unwrap_or(JsValue::UNDEFINED);
    let data = pget(&det, "data").unwrap_or(JsValue::UNDEFINED);
    let ty = ty.as_string().unwrap_or_default();
    if ty == "status" {
        let _ = render(c);
    } else if ty == "text" && is_marlin(c) {
        let t = if !data.is_object() { JsValue::UNDEFINED } else { pget(&data, "text").unwrap_or(JsValue::UNDEFINED) };
        let t = if t.is_truthy() { js_string(&t) } else { String::new() };
        on_marlin_line(c, &t);
    } else if ty == "connected" || ty == "disconnected" || ty == "welcome" {
        if ty != "welcome" {
            let mut s = c.s.borrow_mut();
            s.seen.clear();
            s.marlin_pins = None;
            s.last = None;
        }
        // Verbindung weg im Test: $21 bleibt am Board aus → beim nächsten Verbinden zurücksetzen
        if ty == "disconnected" && c.s.borrow().testing {
            c.s.borrow_mut().testing = false;
            let _ = test_ui(c);
        }
        if ty == "disconnected" {
            c.s.borrow_mut().bypass = false; // KEY_TEST bleibt → $21 beim nächsten Verbinden zurück
        }
        if ty == "welcome" {
            let c2 = c.clone();
            set_timer(
                move || {
                    let _ = go(restore_after_reconnect(c2));
                },
                1500,
            );
        }
        let _ = render(c);
    }
}

fn on_key(c: &C, e: &JsValue) {
    if pget(e, "key").unwrap_or(JsValue::UNDEFINED) != JsValue::from("F11") || pget(e, "repeat").map(|v| v.is_truthy()).unwrap_or(false) {
        return;
    }
    let el = pget(e, "target").unwrap_or(JsValue::NULL);
    if el.is_truthy() {
        let editable = pget(&el, "isContentEditable").map(|v| v.is_truthy()).unwrap_or(false);
        let tag = js_string(&pget(&el, "tagName").unwrap_or(JsValue::UNDEFINED));
        if editable || matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
            return;
        }
    }
    let _ = mc(e, "preventDefault", &[]);
    let p: Promise = crate::tcflow::promise_now(release_js(c.clone()));
    let cb = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {});
    let _ = p.catch(&cb);
    cb.forget();
}
async fn release_js(c: C) -> R<JsValue> {
    release(c).await.map(|_| JsValue::UNDEFINED)
}

/// Startet die Eingangs-Anzeige; gibt die Funktion „Maschine freigeben“ (🔓 / F11) zurück
#[wasm_bindgen]
pub fn pin_init(host: JsValue, log: JsValue) -> Result<JsValue, JsValue> {
    let ev = jstr(&pget(&host, "MACHINE_EVENT")?);
    let c: C = Rc::new(Ctx { g: G(host), log, s: RefCell::new(St::default()), ev: ev.clone() });
    let win: JsValue = web_sys::window().ok_or_else(|| terr("window"))?.into();
    let t = by_id("pin-test");
    if t.is_truthy() {
        let c2 = c.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let _ = go(test_click(c2.clone()));
        })
        .into_js_value();
        mc(&t, "addEventListener", &["click".into(), cb])?;
    }
    {
        let c2 = c.clone();
        let cb = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| on_key(&c2, &e)).into_js_value();
        mc(&win, "addEventListener", &["keydown".into(), cb])?;
    }
    let b = by_id("pin-m119");
    if b.is_truthy() {
        let c2 = c.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let _ = go(m119_click(c2.clone()));
        })
        .into_js_value();
        mc(&b, "addEventListener", &["click".into(), cb])?;
    }
    {
        let c2 = c.clone();
        let cb = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| on_machine(&c2, &e)).into_js_value();
        mc(&win, "addEventListener", &[ev.as_str().into(), cb])?;
    }
    for name in ["cnc-language-changed", "cnc-protocol-changed"] {
        let c2 = c.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let _ = render(&c2);
        })
        .into_js_value();
        mc(&win, "addEventListener", &[name.into(), cb])?;
    }
    render(&c)?;
    let rel = Closure::<dyn Fn() -> Promise>::new(move || crate::tcflow::promise_now(release_js(c.clone()))).into_js_value();
    Ok(rel)
}
