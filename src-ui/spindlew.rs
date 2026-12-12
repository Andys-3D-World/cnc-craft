//! SPINDEL / LASER / BRENNER (Reiter „Maschine“) – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/spindlePanel.ts`:
//! Werte merken, Knöpfe prüfen und sperren, Anzeige (Spindel, THC, Override-Regler), Halten zum Feuern mit Zeitgrenze.
//! Alles, was an die Maschine geht, bleibt im TypeScript und wird nur über `host` gerufen: `queue` (Zeilen nacheinander),
//! `realtime`, `setOverride`. Beim Feuern stellt `host.fireGuard` zusätzlich eine Zeitgrenze im TypeScript, die M5 schickt,
//! falls dieser Teil nicht mehr antwortet; `stopFire` nimmt sie wieder weg.
//! Sicherheit (siehe Skill machine-safety): Feuern nur solange gedrückt; aus beim Loslassen, Verlassen, Fokus weg,
//! Fenster versteckt, Verbindung weg und Job-Start. Tastatur feuert nie.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlElement, HtmlInputElement};

const KEY_RPM: &str = "cnc_craft_spindle_rpm";
const KEY_DIR: &str = "cnc_craft_spindle_dir";
const KEY_LF_POWER: &str = "cnc_craft_laser_test_power";
const KEY_LF_MAX: &str = "cnc_craft_laser_test_max";
const KEY_PILOT: &str = "cnc_craft_plasma_pilot_time";
const TORCH_MAX_MS: f64 = 3000.0;

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        global_fn("Object").call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn num(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
fn mtry(o: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return Ok(JsValue::UNDEFINED);
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a)
}
/// String(zahl) wie im TypeScript
fn nstr(v: f64) -> String {
    jstr(&JsValue::from_f64(v))
}
/// `parseFloat(s) || alt`
fn pf_or(s: &str, alt: f64) -> f64 {
    let v = js_sys::parse_float(s);
    if v.is_nan() || v == 0.0 {
        alt
    } else {
        v
    }
}
fn jmax(a: f64, b: f64) -> f64 {
    js_sys::Math::max(a, b)
}
fn jmin(a: f64, b: f64) -> f64 {
    js_sys::Math::min(a, b)
}
fn fixed(v: f64, d: u8) -> String {
    js_sys::Number::from(v).to_fixed(d).map(String::from).unwrap_or_default()
}
fn now() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<HtmlElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn input(id: &str) -> Option<HtmlInputElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn store_get(k: &str) -> String {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|ls| ls.get_item(k).ok().flatten())
        .unwrap_or_default()
}
fn store_put(k: &str, v: &str) {
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = ls.set_item(k, v);
    }
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
fn set_disabled(id: &str, b: bool) {
    if let Some(el) = doc().get_element_by_id(id) {
        set(&el, "disabled", &b.into());
    }
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]))
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn connected(&self) -> bool {
        get(&self.m(), "connected").is_truthy()
    }
    fn grbl(&self) -> bool {
        get(&self.m(), "protocol").as_string().as_deref() == Some("grbl")
    }
    fn acc(&self) -> JsValue {
        get(&get(&self.m(), "status"), "acc")
    }
    fn job(&self, k: &str) -> bool {
        get(&get(&self.m(), "job"), k).is_truthy()
    }
    fn state(&self) -> JsValue {
        get(&get(&self.m(), "status"), "state")
    }
    fn can_command(&self) -> bool {
        self.call("canCommand", &[]).is_truthy()
    }
    fn max_spindle(&self) -> f64 {
        num(&self.call("maxSpindle", &[]))
    }
    fn rt(&self, k: &str) -> JsValue {
        get(&get(&self.0, "RT"), k)
    }
    fn plasma(&self, k: &str) -> JsValue {
        get(&get(&self.0, "plasmaSettings"), k)
    }
}

struct Firing {
    btn: HtmlElement,
    timer: i32,
    tick: i32,
}
struct Slider {
    el: HtmlInputElement,
    idx: u32,
    kind: &'static str,
    label: &'static str,
    timer: Option<i32>,
    busy: bool,
    pending: bool,
}
struct St {
    h: Host,
    log: Function,
    /// zuletzt selbst geschaltet (falls das Board kein „A:“ meldet)
    sp_on: &'static str,
    firing: Option<Firing>,
    torch_confirmed: bool,
    thc_manual: Option<bool>,
    sliders: Vec<Slider>,
}
type S = Rc<RefCell<St>>;

fn host(s: &S) -> Host {
    Host(s.borrow().h.0.clone())
}
fn log(s: &S, m: &str) {
    let l = s.borrow().log.clone();
    let _ = l.call1(&JsValue::NULL, &m.into());
}
/// Befehle nacheinander (die Kette steht im TypeScript); gibt das Promise der Kette
fn queue(s: &S, lines: &[&str]) -> JsValue {
    let a: Array = lines.iter().map(|l| JsValue::from(*l)).collect();
    host(s).call("queue", &[a.into()])
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(js_sys::Promise::resolve(&p)).await
}

fn spindle_running(s: &S) -> bool {
    let h = host(s);
    let a = h.acc();
    if !a.is_null() && h.grbl() {
        let a = jstr(&a);
        return a.contains('S') || a.contains('C');
    }
    !s.borrow().sp_on.is_empty()
}
/// Drehbank mit Ein/Aus des Motorreglers am Kühlmittel-Ausgang
fn flood_on(h: &Host) -> bool {
    let a = h.acc();
    a.is_truthy() && jstr(&a).contains('F')
}
fn via_m8(h: &Host) -> bool {
    if h.call("isLathe", &[]).is_truthy() {
        return jstr(&get(&get(&get(&h.0, "latheSettings"), "out"), "spindle")) == "m8";
    }
    // Fräse mit Umrichter am Kühlmittel-Ausgang (Einstellung unten im Spindel-Feld)
    is_mill() && mill_spin().m8
}

/// Fräse gewählt? (die Oberfläche setzt die Klasse am body, machineMode.ts)
pub(crate) fn is_mill() -> bool {
    doc().body().is_some_and(|b| b.class_list().contains("mode-mill"))
}
/// Fräse: Umrichter über M8 und Wartezeit nach dem Spindelstart (spindlestart.rs)
pub(crate) fn mill_spin() -> crate::spindlestart::Setting {
    let raw = store_get(crate::spindlestart::KEY);
    crate::spindlestart::stored(if raw.is_empty() { None } else { Some(&raw) })
}
/// Vorspann zum Fortsetzen (Zeilen) für den Umrichter am Kühlmittel-Ausgang anpassen (spindlestart.rs); sonst derselbe
pub(crate) fn resume_pre(pre: &JsValue) -> JsValue {
    let s = mill_spin();
    if !is_mill() || s.is_default() || !Array::is_array(pre) {
        return pre.clone();
    }
    let lines: Vec<String> = Array::from(pre).iter().map(|v| v.as_string().unwrap_or_default()).collect();
    crate::spindlestart::fix_resume_pre(&lines, &s).into_iter().map(JsValue::from).collect::<Array>().into()
}
/// Fräsprogramm, das zur Maschine geht: M8/M9 und Wartezeit einsetzen (spindlestart.rs; doppelt eingesetzt ändert nichts).
/// None = nichts zu tun (keine Fräse, Standard-Einstellung oder schon drin). tr = Übersetzung der Kommentare
pub(crate) fn mill_program(content: &str, tr: impl Fn(&str) -> String) -> Option<String> {
    let s = mill_spin();
    if !is_mill() || s.is_default() {
        return None;
    }
    let g = crate::spindlestart::apply(content, &s, &tr("gc.vfdOn"), &tr("gc.vfdOff"), &tr("gc.spinUp"));
    (g != content).then_some(g)
}
fn mill_spin_save(s: crate::spindlestart::Setting) {
    if let Ok(t) = serde_json::to_string(&s) {
        store_put(crate::spindlestart::KEY, &t);
    }
}
fn paused_grbl(h: &Host) -> bool {
    h.job("active") && h.job("paused") && h.grbl()
}
fn dir() -> &'static str {
    let v = doc()
        .query_selector("input[name=sp-dir]:checked")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        .map(|e| e.value());
    if v.as_deref() == Some("M4") {
        "M4"
    } else {
        "M3"
    }
}

async fn sp_on_click(s: S) {
    let h = host(&s);
    if !h.connected() {
        log(&s, &h.t("conn.connectFirst"));
        return;
    }
    if h.job("active") {
        if paused_grbl(&h) {
            if !spindle_running(&s) {
                log(&s, &h.t("sp.resumeInHold"));
                if wait(h.call("realtime", &[h.rt("spindleStop")])).await.is_err() {
                    return;
                }
                if via_m8(&h) && !flood_on(&h) && wait(h.call("realtime", &[h.rt("floodToggle")])).await.is_err() {
                    return;
                }
            }
        } else {
            log(&s, &h.t("sp.jobRunning"));
        }
        return;
    }
    if h.state().as_string().as_deref() == Some("Alarm") {
        log(&s, &h.t("m.unlockFirst"));
        return;
    }
    let rpm_in = input("sp-rpm");
    let mut rpm = js_sys::Math::round(pf_or(&rpm_in.as_ref().map(|e| e.value()).unwrap_or_default(), 0.0));
    let max = h.max_spindle();
    if rpm <= 0.0 {
        log(&s, &h.t("sp.noRpm"));
        if let Some(e) = &rpm_in {
            let _ = e.focus();
        }
        return;
    }
    if rpm > max {
        log(&s, &h.tv("sp.clamped", &[("rpm", rpm.into()), ("max", max.into())]));
        rpm = max;
        if let Some(e) = &rpm_in {
            e.set_value(&nstr(max));
        }
    }
    let d = dir();
    s.borrow_mut().sp_on = d;
    // Spindel falsch herum verkabelt? Dann M3/M4 vertauscht schicken (Einstellung „Drehrichtung umkehren“)
    let first = format!("{} S{}", jstr(&h.call("spindleCode", &[d.into()])), nstr(rpm));
    let lines: Vec<&str> = if via_m8(&h) {
        vec![first.as_str(), "M8"]
    } else {
        vec![first.as_str()]
    };
    let _ = wait(queue(&s, &lines)).await;
    update_state(&s);
}

async fn sp_off_click(s: S) {
    let h = host(&s);
    if !h.connected() {
        log(&s, &h.t("conn.connectFirst"));
        return;
    }
    if h.job("active") {
        if paused_grbl(&h) {
            if spindle_running(&s) {
                log(&s, &h.t("sp.stopInHold"));
                if via_m8(&h) && flood_on(&h) && wait(h.call("realtime", &[h.rt("floodToggle")])).await.is_err() {
                    return;
                }
                if wait(h.call("realtime", &[h.rt("spindleStop")])).await.is_err() {
                    return;
                }
            }
        } else {
            log(&s, &h.t("sp.jobRunning"));
        }
        return;
    }
    s.borrow_mut().sp_on = "";
    let lines: &[&str] = if via_m8(&h) { &["M9", "M5"] } else { &["M5"] };
    let _ = wait(queue(&s, lines)).await;
    update_state(&s);
}

// ---------------- Halten zum Feuern (Laser und Plasma) ----------------
fn stop_fire(s: &S, why: Option<String>) {
    let Some(f) = s.borrow_mut().firing.take() else {
        return;
    };
    let h = host(s);
    h.call("fireUnguard", &[]);
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(f.timer);
        w.clear_interval_with_handle(f.tick);
    }
    let _ = f.btn.class_list().remove_1("firing");
    if let Ok(Some(c)) = f.btn.query_selector(".sp-count") {
        c.remove();
    }
    if let Some(w) = why {
        log(s, &w);
    }
    if h.connected() {
        queue(s, &["M5"]);
    }
}

fn start_fire(s: &S, btn: &HtmlElement, lines: Vec<String>, max_ms: f64, done: Option<String>) {
    if s.borrow().firing.is_some() {
        return;
    }
    let h = host(s);
    if !h.connected() {
        log(s, &h.t("conn.connectFirst"));
        return;
    }
    if !h.can_command() || h.job("active") {
        log(s, &h.t("sp.jobRunning"));
        return;
    }
    let st = h.state();
    if st.is_truthy() && st.as_string().as_deref() != Some("Idle") {
        log(s, &h.tv("m.jogNotIdle", &[("s", st)]));
        return;
    }
    let Some(w) = web_sys::window() else {
        return;
    };
    let until = now() + max_ms;
    let s1 = s.clone();
    let timeout = Closure::once_into_js(move || {
        let h = host(&s1);
        let why = done.unwrap_or_else(|| h.tv("lf.timeout", &[("s", js_sys::Math::round(max_ms / 1000.0).into())]));
        stop_fire(&s1, Some(why));
    });
    let timer = w
        .set_timeout_with_callback_and_timeout_and_arguments_0(timeout.unchecked_ref(), max_ms as i32)
        .unwrap_or(0);
    let b2 = btn.clone();
    let tick_cb = Closure::<dyn FnMut()>::new(move || {
        if let Ok(Some(c)) = b2.query_selector(".sp-count") {
            c.set_text_content(Some(&format!(" {} s", fixed(jmax(0.0, (until - now()) / 1000.0), 1))));
        }
    });
    let tick = w
        .set_interval_with_callback_and_timeout_and_arguments_0(tick_cb.as_ref().unchecked_ref(), 100)
        .unwrap_or(0);
    // lebt, solange der Takt läuft (stopFire hält ihn an); klein genug zum Behalten
    tick_cb.forget();
    s.borrow_mut().firing = Some(Firing {
        btn: btn.clone(),
        timer,
        tick,
    });
    let _ = btn.class_list().add_1("firing");
    if let Ok(c) = doc().create_element("span") {
        c.set_class_name("sp-count");
        let _ = btn.append_child(&c);
    }
    // Sicherheitsnetz im TypeScript: M5 nach der Zeitgrenze, falls dieser Teil nicht mehr antwortet
    h.call("fireGuard", &[max_ms.into()]);
    let refs: Vec<&str> = lines.iter().map(|l| l.as_str()).collect();
    queue(s, &refs);
}

fn hold_button(s: &S, id: &str, begin: impl Fn(&S, &HtmlElement) + 'static) {
    let Some(btn) = by_id(id) else {
        return;
    };
    let (s1, b1) = (s.clone(), btn.clone());
    listen(&btn, "pointerdown", move |e| {
        let Ok(pe) = e.dyn_into::<web_sys::PointerEvent>() else {
            return;
        };
        if pe.button() != 0 {
            return;
        }
        pe.prevent_default();
        let _ = b1.set_pointer_capture(pe.pointer_id());
        begin(&s1, &b1);
    });
    for ev in ["pointerup", "pointercancel", "lostpointercapture", "pointerleave"] {
        let s2 = s.clone();
        listen(&btn, ev, move |_| stop_fire(&s2, None));
    }
    // Tastatur (Leertaste/Enter) feuert absichtlich nicht – nur echtes Gedrückthalten
    listen(&btn, "keydown", |e| {
        if let Some(k) = e.dyn_ref::<web_sys::KeyboardEvent>() {
            if k.key() == " " || k.key() == "Enter" {
                e.prevent_default();
            }
        }
    });
}

fn pilot_sec() -> f64 {
    let v = input("pl-pilot-time").map(|e| e.value()).unwrap_or_default();
    jmax(0.2, jmin(2.0, pf_or(&v, 0.5)))
}

fn confirm(h: &Host, key: &str) -> bool {
    h.call("confirm", &[h.t(key).into()]).is_truthy()
}

// ---------------- THC von Hand ----------------
fn thc_active(s: &S) -> Option<bool> {
    let h = host(s);
    let a = h.acc();
    if jstr(&h.plasma("thc")) == "external" && !a.is_null() && h.grbl() {
        let out = if jstr(&h.plasma("thcOut")) == "M7" { 'M' } else { 'F' };
        return Some(jstr(&a).contains(out));
    }
    s.borrow().thc_manual
}

async fn thc_switch(s: S, on: bool) {
    let h = host(&s);
    if !h.connected() {
        log(&s, &h.t("conn.connectFirst"));
        return;
    }
    let l = h.call("thcLines", &[on.into()]);
    if l.is_null() || l.is_undefined() {
        log(&s, &h.t("thc.manualNone"));
        return;
    }
    if !h.can_command() {
        log(&s, &h.t("sp.jobRunning"));
        return;
    }
    s.borrow_mut().thc_manual = Some(on);
    let l = jstr(&l);
    let _ = wait(queue(&s, &[&l])).await;
    update_state(&s);
}

// ---------------- Override-Schieberegler ----------------
fn slider_show(i: usize, s: &S) {
    let (label, v) = {
        let st = s.borrow();
        (st.sliders[i].label, st.sliders[i].el.value())
    };
    if let Some(l) = by_id(label) {
        l.set_text_content(Some(&format!("{v}%")));
    }
}

fn slider_apply(i: usize, s: &S) {
    let (el, idx, kind) = {
        let mut st = s.borrow_mut();
        let sl = &mut st.sliders[i];
        if let (Some(t), Some(w)) = (sl.timer.take(), web_sys::window()) {
            w.clear_timeout_with_handle(t);
        }
        sl.pending = false;
        (sl.el.clone(), sl.idx, sl.kind)
    };
    let h = host(s);
    if !h.connected() {
        log(s, &h.t("conn.connectFirst"));
        let ov = get(&get(&get(&h.m(), "status"), "ov"), &idx.to_string());
        el.set_value(&jstr(&ov));
        slider_show(i, s);
        return;
    }
    let target = js_sys::parse_int(&el.value(), 10);
    let p = h.call("setOverride", &[kind.into(), target.into()]);
    let s2 = s.clone();
    spawn_local(async move {
        if let Err(e) = wait(p).await {
            let h = host(&s2);
            log(&s2, &format!("{} {}", h.t("log.error"), jstr(&e)));
        }
    });
}

fn bind_slider(s: &S, id: &str, kind: &'static str, label: &'static str, idx: u32) {
    let Some(el) = input(id) else {
        return;
    };
    let i = {
        let mut st = s.borrow_mut();
        st.sliders.push(Slider {
            el: el.clone(),
            idx,
            kind,
            label,
            timer: None,
            busy: false,
            pending: false,
        });
        st.sliders.len() - 1
    };
    let s1 = s.clone();
    listen(&el, "pointerdown", move |_| s1.borrow_mut().sliders[i].busy = true);
    let s1 = s.clone();
    listen(&el, "pointerup", move |_| s1.borrow_mut().sliders[i].busy = false);
    let s1 = s.clone();
    listen(&el, "input", move |_| {
        slider_show(i, &s1);
        let Some(w) = web_sys::window() else {
            return;
        };
        if let Some(t) = s1.borrow_mut().sliders[i].timer.take() {
            w.clear_timeout_with_handle(t);
        }
        s1.borrow_mut().sliders[i].pending = true;
        let s2 = s1.clone();
        let cb = Closure::once_into_js(move || slider_apply(i, &s2));
        let t = w
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 150)
            .unwrap_or(0);
        s1.borrow_mut().sliders[i].timer = Some(t);
    });
    let s1 = s.clone();
    listen(&el, "change", move |_| {
        s1.borrow_mut().sliders[i].busy = false;
        slider_apply(i, &s1);
    });
    // Doppelklick: zurück auf 100 %
    let (s1, e1) = (s.clone(), el.clone());
    listen(&el, "dblclick", move |_| {
        e1.set_value("100");
        slider_show(i, &s1);
        slider_apply(i, &s1);
    });
}

// ---------------- Anzeige ----------------
fn set_chip(el: Option<HtmlElement>, text: &str, on: Option<bool>) {
    let Some(el) = el else {
        return;
    };
    el.set_text_content(Some(text));
    let _ = el.class_list().toggle_with_force("sp-on", on == Some(true));
    let _ = el.class_list().toggle_with_force("sp-off", on != Some(true));
}

fn update_state(s: &S) {
    let h = host(s);
    let conn = h.connected();
    // Spindel
    let max = h.max_spindle();
    if let Some(mx) = by_id("sp-max") {
        mx.set_text_content(Some(&h.tv("sp.max", &[("max", max.into())])));
    }
    let rpm_in = input("sp-rpm");
    if let Some(e) = &rpm_in {
        e.set_max(&nstr(max));
    }
    let run = conn && spindle_running(s);
    let acc = h.acc();
    let a = if acc.is_truthy() { jstr(&acc) } else { String::new() };
    // Board meldet den Ausgang (C = M4) – bei umgekehrter Drehrichtung ist das der Rechtslauf
    let ccw = if h.grbl() && !acc.is_null() {
        a.contains('C') != h.call("spindleInverted", &[]).is_truthy()
    } else {
        s.borrow().sp_on == "M4"
    };
    let sp = get(&get(&h.m(), "status"), "spindle");
    let s_now = js_sys::Math::round(if sp.is_truthy() { num(&sp) } else { 0.0 });
    let shown = if s_now != 0.0 && !s_now.is_nan() {
        JsValue::from_f64(s_now)
    } else {
        rpm_in.as_ref().map(|e| e.value()).unwrap_or_default().into()
    };
    let text = if !conn {
        h.t("sp.off")
    } else if run {
        h.tv(if ccw { "sp.runCcw" } else { "sp.runCw" }, &[("s", shown)])
    } else {
        h.t("sp.off")
    };
    set_chip(by_id("sp-state"), &text, Some(run));
    let can_now = conn && (h.can_command() || paused_grbl(&h));
    for id in ["sp-on", "sp-off"] {
        set_disabled(id, !can_now);
    }
    // Laser / Brenner
    let fire_off = !conn || !h.can_command() || h.job("active");
    for id in ["lf-fire", "pl-fire", "pl-pilot"] {
        set_disabled(id, fire_off);
    }
    // THC
    let thc = jstr(&h.plasma("thc"));
    let act = if conn { thc_active(s) } else { None };
    let text = if thc == "none" {
        h.t("thc.stateNone")
    } else {
        match act {
            Some(true) => h.t("thc.stateOn"),
            Some(false) => h.t("thc.stateOff"),
            None => h.t("thc.stateUnknown"),
        }
    };
    set_chip(by_id("thc-state"), &text, act);
    for id in ["thc-on", "thc-off"] {
        set_disabled(id, !conn || thc == "none" || !h.can_command());
    }
    if let Some(hint) = by_id("thc-manual-hint") {
        hint.set_text_content(Some(&h.tv(&format!("thc.manual.{thc}"), &[("out", h.plasma("thcOut"))])));
    }
    // Schieberegler dem Board folgen lassen (außer während man zieht)
    let ov = get(&get(&h.m(), "status"), "ov");
    let n = s.borrow().sliders.len();
    for i in 0..n {
        let (el, idx, label, skip) = {
            let st = s.borrow();
            let sl = &st.sliders[i];
            (sl.el.clone(), sl.idx, sl.label, sl.busy || sl.pending)
        };
        el.set_disabled(!conn);
        if skip {
            continue;
        }
        let v = get(&ov, &idx.to_string());
        if v.as_f64().is_some() && jstr(&v) != el.value() {
            el.set_value(&jstr(&v));
        }
        if let Some(l) = by_id(label) {
            l.set_text_content(Some(&format!("{}%", el.value())));
        }
    }
}

fn init(h: Host) {
    let log_fn: Function = get(&h.0, "log").unchecked_into();
    let s: S = Rc::new(RefCell::new(St {
        h,
        log: log_fn,
        sp_on: "",
        firing: None,
        torch_confirmed: false,
        thc_manual: None,
        sliders: vec![],
    }));
    let h = host(&s);

    // ---------------- Werte merken ----------------
    if let Some(rpm_in) = input("sp-rpm") {
        let saved = store_get(KEY_RPM);
        rpm_in.set_value(&if saved.is_empty() {
            nstr(jmin(12000.0, h.max_spindle()))
        } else {
            saved
        });
        let e = rpm_in.clone();
        listen(&rpm_in, "change", move |_| store_put(KEY_RPM, &e.value()));
    }
    let dir_saved = store_get(KEY_DIR);
    if let Ok(list) = doc().query_selector_all("input[name=sp-dir]") {
        for i in 0..list.length() {
            let Some(r) = list.item(i).and_then(|n| n.dyn_into::<HtmlInputElement>().ok()) else {
                continue;
            };
            if !dir_saved.is_empty() {
                r.set_checked(r.value() == dir_saved);
            }
            let r2 = r.clone();
            listen(&r, "change", move |_| {
                if r2.checked() {
                    store_put(KEY_DIR, &r2.value());
                }
            });
        }
    }
    // Fräse: Umrichter über den Kühlmittel-Ausgang und Wartezeit nach dem Spindelstart
    let ms = mill_spin();
    if let Some(m8) = input("sp-m8") {
        m8.set_checked(ms.m8);
        let (s1, e) = (s.clone(), m8.clone());
        listen(&m8, "change", move |_| {
            let mut v = mill_spin();
            v.m8 = e.checked();
            mill_spin_save(v);
            let h = host(&s1);
            log(&s1, &h.t(if v.m8 { "sp.m8On" } else { "sp.m8Off" }));
            update_state(&s1);
        });
    }
    if let Some(w) = input("sp-wait") {
        w.set_value(&nstr(ms.wait));
        let (s1, e) = (s.clone(), w.clone());
        listen(&w, "change", move |_| {
            let mut v = mill_spin();
            v.wait = crate::spindlestart::clean_wait(e.value().trim().replace(',', ".").parse::<f64>().unwrap_or(f64::NAN));
            e.set_value(&nstr(v.wait));
            mill_spin_save(v);
            let h = host(&s1);
            log(&s1, &h.tv("sp.waitSet", &[("s", v.wait.into())]));
        });
    }
    if let Some(inv) = input("sp-invert") {
        inv.set_checked(h.call("spindleInverted", &[]).is_truthy());
        let (s1, i1) = (s.clone(), inv.clone());
        listen(&inv, "change", move |_| {
            let h = host(&s1);
            h.call("setSpindleInverted", &[i1.checked().into()]);
            log(&s1, &h.t(if i1.checked() { "sp.invertOn" } else { "sp.invertOff" }));
            update_state(&s1);
        });
    }
    if let Some(lf) = input("lf-power") {
        let saved = store_get(KEY_LF_POWER);
        lf.set_value(if saved.is_empty() { "1" } else { &saved });
        let e = lf.clone();
        listen(&lf, "change", move |_| {
            let v = jmax(0.1, jmin(100.0, pf_or(&e.value(), 1.0)));
            e.set_value(&nstr(v));
            store_put(KEY_LF_POWER, &e.value());
        });
    }
    if let Some(lm) = input("lf-max") {
        let saved = store_get(KEY_LF_MAX);
        lm.set_value(if saved.is_empty() { "5" } else { &saved });
        let e = lm.clone();
        listen(&lm, "change", move |_| {
            let v = jmax(1.0, jmin(30.0, js_sys::Math::round(pf_or(&e.value(), 5.0))));
            e.set_value(&nstr(v));
            store_put(KEY_LF_MAX, &e.value());
        });
    }

    // ---------------- Spindel ----------------
    if let Some(b) = by_id("sp-on") {
        let s1 = s.clone();
        listen(&b, "click", move |_| spawn_local(sp_on_click(s1.clone())));
    }
    if let Some(b) = by_id("sp-off") {
        let s1 = s.clone();
        listen(&b, "click", move |_| spawn_local(sp_off_click(s1.clone())));
    }

    // ---------------- Halten zum Feuern ----------------
    hold_button(&s, "lf-fire", |s, btn| {
        let h = host(s);
        let p = pf_or(&input("lf-power").map(|e| e.value()).unwrap_or_else(|| "1".into()), 1.0);
        let max_ms = jmax(
            1.0,
            jmin(30.0, pf_or(&input("lf-max").map(|e| e.value()).unwrap_or_else(|| "5".into()), 5.0)),
        ) * 1000.0;
        let f = h.call("laserFire", &[p.into(), h.max_spindle().into(), h.grbl().into()]);
        log(s, &h.tv("lf.firing", &[("p", p.into()), ("s", get(&f, "s"))]));
        let lines: Vec<String> = Array::from(&get(&f, "lines")).iter().map(|l| jstr(&l)).collect();
        start_fire(s, btn, lines, max_ms, None);
    });
    hold_button(&s, "pl-fire", |s, btn| {
        if !s.borrow().torch_confirmed {
            // erst bestätigen – danach erneut drücken und halten
            let h = host(s);
            if !confirm(&h, "pl.fireConfirm") {
                return;
            }
            s.borrow_mut().torch_confirmed = true;
            log(s, &h.t("pl.fireArmed"));
            return;
        }
        start_fire(s, btn, vec!["M3 S1000".into()], TORCH_MAX_MS, None);
    });

    // Pilotzündung: ein Klick, Brenner zündet für die eingestellte Zeit
    if let Some(pi) = input("pl-pilot-time") {
        let saved = store_get(KEY_PILOT);
        pi.set_value(if saved.is_empty() { "0.5" } else { &saved });
        let e = pi.clone();
        listen(&pi, "change", move |_| {
            e.set_value(&nstr(pilot_sec()));
            store_put(KEY_PILOT, &e.value());
        });
    }
    if let Some(b) = by_id("pl-pilot") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            let Some(btn) = by_id("pl-pilot") else {
                return;
            };
            if s1.borrow().firing.is_some() {
                return;
            }
            let h = host(&s1);
            if !s1.borrow().torch_confirmed {
                if !confirm(&h, "pl.pilotConfirm") {
                    return;
                }
                s1.borrow_mut().torch_confirmed = true;
            }
            let sec = pilot_sec();
            if !h.connected() {
                log(&s1, &h.t("conn.connectFirst"));
                return;
            }
            log(&s1, &h.tv("pl.pilotRun", &[("s", sec.into())]));
            start_fire(&s1, &btn, vec!["M3 S1000".into()], sec * 1000.0, Some(h.t("pl.pilotDone")));
        });
    }
    // Fenster verliert den Fokus, Seite versteckt, Verbindung weg -> sofort aus
    if let Some(w) = web_sys::window() {
        let s1 = s.clone();
        listen(&w, "blur", move |_| stop_fire(&s1, None));
    }
    {
        let s1 = s.clone();
        listen(&doc(), "visibilitychange", move |_| {
            if doc().hidden() {
                stop_fire(&s1, None);
            }
        });
    }

    // ---------------- THC von Hand ----------------
    for (id, on) in [("thc-on", true), ("thc-off", false)] {
        if let Some(b) = by_id(id) {
            let s1 = s.clone();
            listen(&b, "click", move |_| spawn_local(thc_switch(s1.clone(), on)));
        }
    }

    // ---------------- Override-Schieberegler ----------------
    bind_slider(&s, "ov-feed-slider", "feed", "ov-feed-val", 0);
    bind_slider(&s, "ov-spindle-slider", "spindle", "ov-spindle-val", 2);

    // ---------------- Ereignisse ----------------
    if let Some(w) = web_sys::window() {
        let s1 = s.clone();
        listen(&w, &jstr(&get(&h.0, "MACHINE_EVENT")), move |e| {
            let detail = get(&e, "detail");
            let ty = jstr(&get(&detail, "type"));
            if ty == "disconnected" {
                stop_fire(&s1, None);
                let mut st = s1.borrow_mut();
                st.sp_on = "";
                st.thc_manual = None;
            }
            if ty == "connected" {
                let mut st = s1.borrow_mut();
                st.sp_on = "";
                st.thc_manual = None;
            }
            if matches!(
                ty.as_str(),
                "status" | "connected" | "disconnected" | "welcome" | "job-progress" | "job-done" | "setting"
            ) {
                update_state(&s1);
            }
            // Job startet -> Laser-/Brenner-Test sofort beenden
            if ty == "job-progress" && host(&s1).job("active") {
                stop_fire(&s1, None);
            }
        });
        for ev in [
            "cnc-thc-changed",
            "cnc-language-changed",
            "cnc-machine-profile-changed",
            "cnc-protocol-changed",
        ] {
            let s1 = s.clone();
            listen(&w, ev, move |_| update_state(&s1));
        }
    }
    update_state(&s);
}

/// Spindel-/Laser-/Brenner-Bereich verbinden (wie initSpindlePanel)
#[wasm_bindgen]
pub fn spindle_init(host: JsValue) {
    init(Host(host));
}
