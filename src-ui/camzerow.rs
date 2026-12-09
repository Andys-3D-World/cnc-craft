//! KAMERA AM MASCHINENKOPF – ALS RUST-TEIL (Schalter „Rust“) – wie `src/camera/cameraZero.ts`:
//! Fadenkreuz (zeigen, verschieben, zurück), Offset eintippen oder mit dem Assistenten messen, Nullpunkt setzen.
//!
//! Sicherheit (wie bisher):
//!   - Standard ist der Nullpunkt OHNE Fahrt (G10 L20 P0 mit −Offset). Mit Fahrt nur nach Bestätigung mit genauem Weg:
//!     erst Z hoch, dann X/Y als Jog; danach wird geprüft, ob der Kopf wirklich am Ziel steht. Sonst kein Nullpunkt.
//!   - Gesperrt bei Job, Alarm, Antasten, Werkzeugwechsel, Makro, nicht verbunden und außerhalb der GRBL-Familie.
//!   - Stopp (zweiter Klick auf den Knopf) bricht die Fahrt ab (Jog-Abbruch); stopCount verhindert weitere Befehle.
//! Gesendet wird nur über `host.sendAndWait` / `host.jogCancel` (TypeScript); die Rechnungen (Offset, Fahrplan, Ankunft)
//! sind src-wasm/cameraoffset (`host.camNow`, `host.drivePlan` – nur Rust plant die Fahrt).
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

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
/// String(v) wie im TypeScript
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
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    mtry(o, name, args).unwrap_or(JsValue::UNDEFINED)
}
async fn wait(p: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}
async fn sleep(ms: f64) {
    let p = Promise::new(&mut |res, _| {
        let _ = mcall(&js_sys::global(), "setTimeout", &[res.into(), ms.into()]);
    });
    let _ = JsFuture::from(p).await;
}
fn now() -> f64 {
    num(&mcall(&get(&js_sys::global(), "performance"), "now", &[]))
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn to_fixed(v: f64, d: u8) -> String {
    js_sys::Number::from(v).to_fixed(d).map(String::from).unwrap_or_default()
}
/// (v === 0 ? 0 : v).toFixed(3)
fn mm(v: f64) -> String {
    to_fixed(if v == 0.0 { 0.0 } else { v }, 3)
}
fn signed(v: f64) -> String {
    format!("{}{}", if v > 0.0 { "+" } else { "" }, mm(v))
}
fn doc() -> JsValue {
    get(&js_sys::global(), "document")
}
/// document.getElementById(id) – undefined, wenn es fehlt
fn el(id: &str) -> JsValue {
    let e = mcall(&doc(), "getElementById", &[id.into()]);
    if e.is_null() {
        JsValue::UNDEFINED
    } else {
        e
    }
}
fn style(e: &JsValue, k: &str, v: &str) {
    set(&get(e, "style"), k, &v.into());
}
fn toggle(e: &JsValue, cls: &str, on: bool) {
    let _ = mtry(&get(e, "classList"), "toggle", &[cls.into(), on.into()]);
}
fn on_click(e: &JsValue, f: impl FnMut() + 'static) {
    if e.is_undefined() {
        return;
    }
    set(e, "onclick", &Closure::<dyn FnMut()>::new(f).into_js_value());
}

// ---------------------------------------------------------------------------------------------------------------------
// Zustand

#[derive(Clone)]
struct Wiz {
    step: u8,
    conn: JsValue,
    port: JsValue,
    mark: JsValue,
    result: JsValue,
}
struct State {
    host: JsValue,
    adjusting: bool,
    driving: bool,
    wiz: Option<Wiz>,
}
thread_local! {
    static ST: RefCell<Option<State>> = const { RefCell::new(None) };
}
fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    ST.with(|s| s.borrow_mut().as_mut().map(f))
}
fn host() -> Host {
    Host(with(|s| s.host.clone()).unwrap_or(JsValue::UNDEFINED))
}
fn adjusting() -> bool {
    with(|s| s.adjusting).unwrap_or(false)
}
fn driving() -> bool {
    with(|s| s.driving).unwrap_or(false)
}
fn wiz() -> Option<Wiz> {
    with(|s| s.wiz.clone()).flatten()
}
fn set_wiz(w: Option<Wiz>) {
    with(|s| s.wiz = w);
}

#[derive(Clone)]
struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
        mtry(&self.0, name, args)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]).unwrap_or(JsValue::UNDEFINED))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), obj(v)]).unwrap_or(JsValue::UNDEFINED))
    }
    fn log(&self, s: &str) {
        let _ = self.call("log", &[s.into()]);
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn cam(&self) -> JsValue {
        get(&self.0, "cam")
    }
    fn save_cam(&self) {
        let _ = self.call("saveCam", &[]);
    }
    fn status(&self, text: &str, warn: bool) {
        let _ = self.call("setStatus", &[text.into(), warn.into()]);
    }
    fn status1(&self, text: &str) {
        let _ = self.call("setStatus", &[text.into()]);
    }
    fn mid(&self) -> JsValue {
        self.call("activeMachineId", &[]).unwrap_or(JsValue::UNDEFINED)
    }
    fn state(&self) -> JsValue {
        get(&get(&self.m(), "status"), "state")
    }
    fn mpos(&self) -> JsValue {
        get(&get(&self.m(), "status"), "mpos")
    }
    /// Rechnung in Rust (cameraoffset als WebAssembly, wirft ohne Antwort)
    fn cam_now(&self, c: &[JsValue]) -> Result<JsValue, JsValue> {
        self.call("camNow", &[c.iter().collect::<Array>().into()])
    }
    async fn fresh(&self) -> Result<(), JsValue> {
        wait(self.call("freshStatus", &[])?).await.map(|_| ())
    }
    async fn send(&self, cmd: &str, ms: f64) -> Result<bool, JsValue> {
        let p = self.call("sendAndWait", &[cmd.into(), ms.into()])?;
        Ok(get(&wait(p).await?, "ok").is_truthy())
    }
}

fn block_reason() -> String {
    let h = host();
    let m = h.m();
    let busy = driving() || h.call("busy", &[]).map(|v| v.is_truthy()).unwrap_or(false);
    let o = obj(&[
        ("connected", get(&m, "connected")),
        ("protocol", get(&m, "protocol")),
        ("jobActive", get(&get(&m, "job"), "active")),
        ("state", h.state()),
        ("otherBusy", busy.into()),
    ]);
    jstr(&h.call("blockReason", &[o]).unwrap_or(JsValue::UNDEFINED))
}
/// { x, y } oder null (cam.offX/offY === null)
fn current_offset() -> Option<JsValue> {
    let c = host().cam();
    let (x, y) = (get(&c, "offX"), get(&c, "offY"));
    if x.is_null() || y.is_null() {
        None
    } else {
        Some(obj(&[("x", x), ("y", y)]))
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Fadenkreuz

#[wasm_bindgen]
pub fn camz_crosshair_html() -> String {
    r#"<div class="cam-xh" id="cam-xh" style="display:none;"><i class="cam-xh-h"></i><i class="cam-xh-v"></i><b></b></div>"#.to_string()
}

/// Größe des angezeigten Bildes; None = gerade kein Bild
fn media_size() -> Option<(JsValue, JsValue)> {
    let b = el("cam-view");
    if b.is_undefined() {
        return None;
    }
    let v = mcall(&b, "querySelector", &["video".into()]);
    if v.is_truthy() && get(&v, "videoWidth").is_truthy() {
        return Some((get(&v, "videoWidth"), get(&v, "videoHeight")));
    }
    let i = mcall(&b, "querySelector", &["img".into()]);
    if i.is_truthy() && get(&i, "naturalWidth").is_truthy() {
        return Some((get(&i, "naturalWidth"), get(&i, "naturalHeight")));
    }
    None
}

#[wasm_bindgen]
pub fn camz_position() {
    let (b, xh) = (el("cam-view"), el("cam-xh"));
    if b.is_undefined() || xh.is_undefined() {
        return;
    }
    let h = host();
    let c = h.cam();
    let size = media_size();
    let Some((w, hh)) = size.filter(|_| get(&c, "xh").is_truthy()) else {
        style(&xh, "display", "none");
        return;
    };
    let p = h
        .call(
            "toPixel",
            &[
                get(&c, "xhX"),
                get(&c, "xhY"),
                get(&b, "clientWidth"),
                get(&b, "clientHeight"),
                w,
                hh,
                get(&c, "rot180"),
                get(&c, "mirror"),
            ],
        )
        .unwrap_or(JsValue::UNDEFINED);
    // ohne Antwort von Rust (cameraOffsetRust.ts): kein Fadenkreuz statt eines falschen
    if p.is_null() || p.is_undefined() {
        style(&xh, "display", "none");
        return;
    }
    style(&xh, "display", "");
    let st = get(&xh, "style");
    let _ = mtry(&st, "setProperty", &["--xh-x".into(), format!("{}px", jstr(&get(&p, "x"))).into()]);
    let _ = mtry(&st, "setProperty", &["--xh-y".into(), format!("{}px", jstr(&get(&p, "y"))).into()]);
}

fn set_centre_from_pointer(e: &JsValue) {
    let b = el("cam-view");
    let size = media_size();
    let (false, Some((w, hh))) = (b.is_undefined(), size) else {
        return;
    };
    let h = host();
    let c = h.cam();
    let r = mcall(&b, "getBoundingClientRect", &[]);
    let px = num(&get(e, "clientX")) - num(&get(&r, "left"));
    let py = num(&get(e, "clientY")) - num(&get(&r, "top"));
    let p = h
        .call(
            "toCentre",
            &[
                px.into(),
                py.into(),
                get(&b, "clientWidth"),
                get(&b, "clientHeight"),
                w,
                hh,
                get(&c, "rot180"),
                get(&c, "mirror"),
            ],
        )
        .unwrap_or(JsValue::UNDEFINED);
    // ohne Antwort von Rust bleibt die Mitte, wo sie war
    if p.is_null() || p.is_undefined() {
        return;
    }
    set(&c, "xhX", &get(&p, "x"));
    set(&c, "xhY", &get(&p, "y"));
    h.save_cam();
    camz_position();
    // Der gemessene Offset gehört zur alten Mitte
    if current_offset().is_some() {
        h.status(&h.t("camz.remeasure"), true);
    }
}

#[wasm_bindgen]
pub fn camz_stop_adjust() {
    with(|s| s.adjusting = false);
    let v = el("cam-view");
    if !v.is_undefined() {
        let _ = mtry(&get(&v, "classList"), "remove", &["cam-adjust".into()]);
    }
    let a = el("cam-xh-adj");
    if !a.is_undefined() {
        let _ = mtry(&get(&a, "classList"), "remove", &["active".into()]);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Bedienfeld im Kamerafenster

#[wasm_bindgen]
pub fn camz_panel_html() -> String {
    let h = host();
    let e = |k: &str| esc(&h.t(k));
    format!(
        r#"
    <div class="cam-xh-panel" id="cam-xh-panel" style="display:none;">
      <div class="cam-bar">
        <button id="cam-xh-adj" class="btn-secondary cam-tg" data-tip="{adj_tip}">⌖ {adj}</button>
        <button id="cam-xh-reset" class="btn-secondary" data-tip="{reset_tip}">↺</button>
        <span class="cam-lbl not-ruida not-k40 not-marlin" data-tip="{off_tip}">{off} X</span>
        <input id="cam-off-x" class="cam-off not-ruida not-k40 not-marlin" type="text" inputmode="decimal" autocomplete="off" data-tip="{off_tip}">
        <span class="cam-lbl not-ruida not-k40 not-marlin">Y</span>
        <input id="cam-off-y" class="cam-off not-ruida not-k40 not-marlin" type="text" inputmode="decimal" autocomplete="off" data-tip="{off_tip}">
        <span class="cam-lbl not-ruida not-k40 not-marlin">mm</span>
      </div>
      <div class="cam-bar not-ruida not-k40 not-marlin">
        <button id="cam-off-measure" class="btn-secondary" data-tip="{measure_tip}">📐 {measure}</button>
        <button id="cam-zero-btn" class="btn-secondary" data-tip="{set_tip}"></button>
      </div>
      <div class="cam-off-wiz not-ruida not-k40 not-marlin" id="cam-off-wiz" style="display:none;"></div>
      <div class="cam-status warn not-ruida not-k40 not-marlin" id="cam-zero-why"></div>
    </div>"#,
        adj_tip = e("camz.adjustTip"),
        adj = e("camz.adjust"),
        reset_tip = e("camz.resetTip"),
        off_tip = e("camz.offTip"),
        off = e("camz.offset"),
        measure_tip = e("camz.measureTip"),
        measure = e("camz.measure"),
        set_tip = e("camz.setTip"),
    )
}

/// Knöpfe verbinden (bei jedem Neuaufbau des Fensters)
#[wasm_bindgen]
pub fn camz_wire() {
    let b = el("cam-view");
    if b.is_undefined() {
        return;
    }
    let h = host();
    // Fenstergröße geändert -> Fadenkreuz neu setzen
    let ro_cb = Closure::<dyn FnMut()>::new(camz_position).into_js_value();
    if let Ok(ro) = Reflect::construct(&global_fn("ResizeObserver"), &Array::of1(&ro_cb)) {
        let _ = mtry(&ro, "observe", &[b.clone()]);
    }

    {
        let b2 = b.clone();
        let down = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
            if !adjusting() {
                return;
            }
            let _ = mtry(&e, "preventDefault", &[]);
            let _ = mtry(&b2, "setPointerCapture", &[get(&e, "pointerId")]);
            set_centre_from_pointer(&e);
            let mv: JsValue = Closure::<dyn FnMut(JsValue)>::new(|ev: JsValue| set_centre_from_pointer(&ev)).into_js_value();
            let up_cell: Rc<RefCell<JsValue>> = Rc::new(RefCell::new(JsValue::UNDEFINED));
            let (b3, mv2, cell2) = (b2.clone(), mv.clone(), up_cell.clone());
            let up: JsValue = Closure::<dyn FnMut()>::new(move || {
                let up = cell2.borrow().clone();
                let _ = mtry(&b3, "removeEventListener", &["pointermove".into(), mv2.clone()]);
                let _ = mtry(&b3, "removeEventListener", &["pointerup".into(), up.clone()]);
                let _ = mtry(&b3, "removeEventListener", &["pointercancel".into(), up]);
            })
            .into_js_value();
            *up_cell.borrow_mut() = up.clone();
            let _ = mtry(&b2, "addEventListener", &["pointermove".into(), mv]);
            let _ = mtry(&b2, "addEventListener", &["pointerup".into(), up.clone()]);
            let _ = mtry(&b2, "addEventListener", &["pointercancel".into(), up]);
        })
        .into_js_value();
        let _ = mtry(&b, "addEventListener", &["pointerdown".into(), down]);
    }

    {
        let h = h.clone();
        on_click(&el("cam-xh-btn"), move || {
            let c = h.cam();
            let on = !get(&c, "xh").is_truthy();
            set(&c, "xh", &on.into());
            if !on {
                camz_stop_adjust();
                set_wiz(None);
            }
            h.save_cam();
            let btn = el("cam-xh-btn");
            if !btn.is_undefined() {
                toggle(&btn, "active", get(&c, "xh").is_truthy());
            }
            camz_sync();
            grow_window_for_panel();
            camz_position();
        });
    }
    {
        let (h, b) = (h.clone(), b.clone());
        on_click(&el("cam-xh-adj"), move || {
            let a = !adjusting();
            with(|s| s.adjusting = a);
            toggle(&b, "cam-adjust", a);
            let adj = el("cam-xh-adj");
            if !adj.is_undefined() {
                toggle(&adj, "active", a);
            }
            if a {
                h.status1(&h.t("camz.adjustHint"));
            }
        });
    }
    {
        let h = h.clone();
        on_click(&el("cam-xh-reset"), move || {
            let c = h.cam();
            if get(&c, "xhX") == JsValue::from_f64(0.0) && get(&c, "xhY") == JsValue::from_f64(0.0) {
                return;
            }
            set(&c, "xhX", &0.into());
            set(&c, "xhY", &0.into());
            h.save_cam();
            camz_position();
            if current_offset().is_some() {
                h.status(&h.t("camz.remeasure"), true);
            }
        });
    }
    for a in ["x", "y"] {
        let e = el(&format!("cam-off-{a}"));
        if e.is_undefined() {
            continue;
        }
        let (h, e2) = (h.clone(), e.clone());
        let f = Closure::<dyn FnMut()>::new(move || {
            let Ok(v) = h.cam_now(&["parseOffsetValue".into(), get(&e2, "value")]) else {
                return;
            };
            set(&h.cam(), if a == "x" { "offX" } else { "offY" }, &v);
            h.save_cam();
            set(&e2, "value", &(if v.is_null() { String::new() } else { jstr(&v) }).into());
            camz_sync();
        })
        .into_js_value();
        let _ = mtry(&e, "addEventListener", &["change".into(), f]);
    }
    {
        let h = h.clone();
        on_click(&el("cam-off-measure"), move || {
            let w = if wiz().is_some() {
                None
            } else {
                Some(Wiz {
                    step: 1,
                    conn: h.mid(),
                    port: get(&h.m(), "port"),
                    mark: Array::new().into(),
                    result: JsValue::NULL,
                })
            };
            set_wiz(w);
            render_wiz();
            grow_window_for_panel();
        });
    }
    {
        let h = h.clone();
        on_click(&el("cam-zero-btn"), move || {
            if driving() {
                // Stopp: Jog abbrechen (Fehler egal)
                if let Ok(p) = h.call("jogCancel", &[]) {
                    spawn_local(async move {
                        let _ = wait(p).await;
                    });
                }
                return;
            }
            if block_reason().is_empty() {
                open_zero_dialog();
            }
        });
    }
    render_wiz();
    camz_sync();
}

/// Das Fenster soll die zusätzlichen Zeilen zeigen, ohne dass das Bild verschwindet
fn grow_window_for_panel() {
    let (w, view) = (el("cam-win"), el("cam-view"));
    if w.is_undefined() || view.is_undefined() || !get(&host().cam(), "xh").is_truthy() {
        return;
    }
    let missing = 200.0 - num(&get(&view, "clientHeight"));
    if missing > 0.0 {
        let inner = num(&get(&js_sys::global(), "innerHeight"));
        let top = num(&get(&mcall(&w, "getBoundingClientRect", &[]), "top"));
        let v = js_sys::Math::min(inner - top - 10.0, num(&get(&w, "offsetHeight")) + missing);
        style(&w, "height", &format!("{}px", jstr(&v.into())));
    }
}

/// Anzeige an den Maschinen-Zustand anpassen (läuft bei jedem Statusbericht, also nur leichte Änderungen)
#[wasm_bindgen]
pub fn camz_sync() {
    let panel = el("cam-xh-panel");
    if panel.is_undefined() {
        return;
    }
    let h = host();
    let c = h.cam();
    let xh = get(&c, "xh").is_truthy();
    style(&panel, "display", if xh { "" } else { "none" });
    if !xh {
        return;
    }
    let fill = |id: &str, v: JsValue| {
        let e = el(id);
        if !e.is_undefined() && get(&doc(), "activeElement") != e {
            set(&e, "value", &(if v.is_null() { String::new() } else { jstr(&v) }).into());
        }
    };
    fill("cam-off-x", get(&c, "offX"));
    fill("cam-off-y", get(&c, "offY"));

    let why = block_reason();
    let drv = driving();
    let btn = el("cam-zero-btn");
    if !btn.is_undefined() {
        set(&btn, "disabled", &(!drv && !why.is_empty()).into());
        let label = if drv {
            format!("⏹ {}", h.t("camz.stop"))
        } else {
            format!("🎯 {}", h.t("camz.set"))
        };
        if jstr(&get(&btn, "textContent")) != label {
            set(&btn, "textContent", &label.into());
        }
    }
    let measure = el("cam-off-measure");
    if !measure.is_undefined() {
        set(&measure, "disabled", &(drv || (wiz().is_none() && !why.is_empty())).into());
    }
    let wbox = el("cam-off-wiz");
    if !wbox.is_undefined() {
        if let Ok(list) = mtry(&wbox, "querySelectorAll", &["[data-needs-idle]".into()]) {
            for b in Array::from(&list).iter() {
                set(&b, "disabled", &(!why.is_empty()).into());
            }
        }
    }

    // Assistent abbrechen, wenn die gemerkte Position nichts mehr wert ist
    if let Some(w) = wiz() {
        let m = h.m();
        let st = h.state();
        if w.step >= 2
            && (!get(&m, "connected").is_truthy()
                || h.mid() != w.conn
                || get(&m, "port") != w.port
                || st == JsValue::from_str("Alarm")
                || st == JsValue::from_str("Home"))
        {
            set_wiz(None);
            render_wiz();
            h.log(&h.t("camz.wAborted"));
        }
    }

    let mut lines: Vec<String> = Vec::new();
    if let Ok(p) = h.cam_now(&["offsetProblem".into(), get(&c, "offX"), get(&c, "offY")]) {
        if p.is_truthy() {
            lines.push(h.t(&format!("camz.warn.{}", jstr(&p))));
        }
    }
    if !why.is_empty() {
        lines.push(h.t(&format!("camz.why.{why}")));
    }
    let text = lines.join(" ");
    let e = el("cam-zero-why");
    if !e.is_undefined() && jstr(&get(&e, "textContent")) != text {
        set(&e, "textContent", &text.into());
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Assistent: Offset messen

fn render_wiz() {
    let b = el("cam-off-wiz");
    if b.is_undefined() {
        return;
    }
    let h = host();
    let w = wiz();
    let measure = el("cam-off-measure");
    if !measure.is_undefined() {
        toggle(&measure, "active", w.is_some());
    }
    let Some(w) = w else {
        style(&b, "display", "none");
        set(&b, "innerHTML", &"".into());
        return;
    };
    style(&b, "display", "");
    let cancel = format!(
        r#"<button id="cam-w-cancel" class="btn-secondary">{}</button>"#,
        esc(&h.t("camz.cancel"))
    );
    let html = match w.step {
        1 => format!(
            r#"<div>{}</div><div class="cam-bar"><button id="cam-w-next" class="btn-secondary" data-needs-idle>{}</button>{cancel}</div>"#,
            esc(&h.t("camz.w1")),
            esc(&h.t("camz.w1btn"))
        ),
        2 => format!(
            r#"<div>{}</div><div class="cam-bar"><button id="cam-w-next" class="btn-secondary" data-needs-idle>{}</button>{cancel}</div>"#,
            esc(&h.t("camz.w2")),
            esc(&h.t("camz.w2btn"))
        ),
        _ => {
            let r = &w.result;
            format!(
                r#"<div>{}</div><div class="cam-bar"><button id="cam-w-next" class="btn-secondary">{}</button>{cancel}</div>"#,
                esc(&h.tv(
                    "camz.w3",
                    &[("x", signed(num(&get(r, "x"))).into()), ("y", signed(num(&get(r, "y"))).into())]
                )),
                esc(&h.t("camz.w3ok"))
            )
        }
    };
    set(&b, "innerHTML", &html.into());
    on_click(&el("cam-w-cancel"), || {
        set_wiz(None);
        render_wiz();
    });
    on_click(&el("cam-w-next"), || {
        spawn_local(async {
            let _ = wiz_next().await;
        })
    });
    camz_sync();
}

async fn wiz_next() -> Result<(), JsValue> {
    let h = host();
    let Some(w) = wiz() else { return Ok(()) };
    if w.step == 3 {
        let c = h.cam();
        set(&c, "offX", &get(&w.result, "x"));
        set(&c, "offY", &get(&w.result, "y"));
        h.save_cam();
        h.log(&h.tv(
            "camz.log.saved",
            &[
                ("x", signed(num(&get(&c, "offX"))).into()),
                ("y", signed(num(&get(&c, "offY"))).into()),
            ],
        ));
        set_wiz(None);
        render_wiz();
        camz_sync();
        return Ok(());
    }
    if !block_reason().is_empty() {
        return Ok(());
    }
    h.fresh().await?; // die Position, die jetzt gilt – nicht die vom letzten Bericht
    let Some(mut w) = wiz() else { return Ok(()) };
    if !block_reason().is_empty() {
        return Ok(());
    }
    let pos = h.mpos();
    if w.step == 1 {
        w.mark = Array::of2(&Reflect::get_u32(&pos, 0)?, &Reflect::get_u32(&pos, 1)?).into();
        w.conn = h.mid();
        w.port = get(&h.m(), "port");
        w.step = 2;
    } else {
        let r = h.cam_now(&["measureOffset".into(), w.mark.clone(), pos])?;
        if !h.cam_now(&["measureIsPlausible".into(), r.clone()])?.is_truthy() {
            h.status(&h.t("camz.wTooSmall"), true);
            return Ok(());
        }
        w.result = r;
        w.step = 3;
    }
    set_wiz(Some(w));
    render_wiz();
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// Nullpunkt setzen

const SAFE_Z: f64 = 5.0;
const DRIVE_FEED: f64 = 1500.0;

fn wcs_name(h: &Host) -> JsValue {
    let w = get(&h.m(), "wcs");
    if w.is_truthy() {
        w
    } else {
        h.t("camz.activeWcs").into()
    }
}

fn bed_size() -> JsValue {
    let v = |id: &str| {
        let e = el(id);
        let s = if e.is_undefined() { JsValue::UNDEFINED } else { get(&e, "value") };
        let s = if s.is_truthy() { jstr(&s) } else { String::new() };
        let n = js_sys::Number::parse_float(&s);
        if n.is_nan() || n == 0.0 {
            300.0
        } else {
            n
        }
    };
    obj(&[("w", v("bed-w").into()), ("h", v("bed-h").into())])
}

fn top_z(h: &Host) -> Result<JsValue, JsValue> {
    let s = h.call("topZ", &[])?;
    h.cam_now(&["topZFromSettings".into(), s])
}

fn open_zero_dialog() {
    let h = host();
    let _ = open_zero_dialog_inner(&h);
}

fn open_zero_dialog_inner(h: &Host) -> Result<(), JsValue> {
    let old = el("cam-zero-overlay");
    if !old.is_undefined() {
        let _ = mtry(&old, "remove", &[]);
    }
    let off = current_offset();
    let c = h.cam();
    let problem = h.cam_now(&["offsetProblem".into(), get(&c, "offX"), get(&c, "offY")])?;
    let st = get(&h.m(), "status");
    let tz = top_z(h)?;
    let bed = bed_size();
    let plan = match &off {
        Some(o) => Some(h.cam_now(&[
            "drivePlan".into(),
            o.clone(),
            get(&st, "mpos"),
            get(&st, "wpos"),
            SAFE_Z.into(),
            tz,
            bed,
            DRIVE_FEED.into(),
        ])?),
        None => None,
    }
    .filter(|p| p.is_truthy());
    let outside_n = |p: &JsValue| num(&get(&get(p, "outside"), "length"));
    let can_drive = plan
        .as_ref()
        .is_some_and(|p| num(&get(p, "dist")) > 0.0 && !(outside_n(p) != 0.0 && !outside_n(p).is_nan()));

    let e = |k: &str| esc(&h.t(k));
    let problem_html = if problem.is_truthy() {
        format!(
            r#"<div class="cam-zero-warn">⚠ {}</div>"#,
            esc(&h.t(&format!("camz.warn.{}", jstr(&problem))))
        )
    } else {
        String::new()
    };
    let ways = match (&off, &plan) {
        (Some(o), Some(p)) => {
            let stay_cmd = jstr(&h.cam_now(&["zeroAtCrosshairCommand".into(), o.clone()])?);
            let lift = num(&get(p, "lift"));
            let lift_text = if lift > 0.0 {
                h.tv("camz.dlg.lift", &[("lift", mm(lift).into())])
            } else {
                h.t("camz.dlg.noLift")
            };
            let path = h.tv(
                "camz.dlg.path",
                &[
                    ("dx", signed(num(&get(p, "dx"))).into()),
                    ("dy", signed(num(&get(p, "dy"))).into()),
                    ("dist", mm(num(&get(p, "dist"))).into()),
                ],
            );
            let outside = if get(&get(p, "outside"), "length").is_truthy() {
                format!(r#"<br><span class="cam-zero-warn">{}</span>"#, e("camz.dlg.outside"))
            } else {
                String::new()
            };
            format!(
                r#"
        <label class="cam-zero-opt">
          <input type="radio" name="cam-zero-way" value="stay" checked>
          <span><b>{stay}</b><br>
          <span class="dlg-hint">{stay_hint}<br><code>{stay_cmd}</code></span></span>
        </label>
        <label class="cam-zero-opt{off_cls}">
          <input type="radio" name="cam-zero-way" value="drive" {dis}>
          <span><b>{drive}</b><br>
          <span class="dlg-hint">{lift}<br>
          {path}<br>
          <code>{zero}</code></span>
          {outside}</span>
        </label>"#,
                stay = e("camz.dlg.stay"),
                stay_hint = e("camz.dlg.stayHint"),
                stay_cmd = esc(&stay_cmd),
                off_cls = if can_drive { "" } else { " off" },
                dis = if can_drive { "" } else { "disabled" },
                drive = e("camz.dlg.drive"),
                lift = esc(&lift_text),
                path = esc(&path),
                zero = esc(&jstr(&get(p, "zeroCmd"))),
            )
        }
        _ => String::new(),
    };
    let ok_html = if off.is_some() {
        format!(r#"<button id="cam-zero-ok" class="btn-primary">{}</button>"#, e("camz.dlg.okStay"))
    } else {
        String::new()
    };
    let html = format!(
        r#"
    <div class="dlg-box cam-zero-box" role="dialog" aria-modal="true">
      <h3>🎯 {set}</h3>
      <div class="dlg-hint">{intro}</div>
      {problem_html}
      {ways}
      <div class="dlg-buttons">
        <button id="cam-zero-cancel" class="btn-secondary">{cancel}</button>
        {ok_html}
      </div>
    </div>"#,
        set = e("camz.set"),
        intro = esc(&h.tv("camz.dlg.intro", &[("wcs", wcs_name(h))])),
        cancel = e("camz.cancel"),
    );

    let d = doc();
    let ov = mtry(&d, "createElement", &["div".into()])?;
    set(&ov, "id", &"cam-zero-overlay".into());
    set(&ov, "className", &"dlg-overlay".into());
    set(&ov, "innerHTML", &html.into());
    mtry(&get(&d, "body"), "appendChild", &[ov.clone()])?;

    // Schließen: Fenster weg und die Escape-Taste wieder frei
    let key_cell: Rc<RefCell<JsValue>> = Rc::new(RefCell::new(JsValue::UNDEFINED));
    let close: Rc<dyn Fn()> = {
        let (ov, kc) = (ov.clone(), key_cell.clone());
        Rc::new(move || {
            let _ = mtry(&ov, "remove", &[]);
            let _ = mtry(&doc(), "removeEventListener", &["keydown".into(), kc.borrow().clone(), true.into()]);
        })
    };
    let on_key = {
        let close = close.clone();
        Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
            if get(&ev, "key") == JsValue::from_str("Escape") {
                let _ = mtry(&ev, "stopPropagation", &[]);
                close();
            }
        })
        .into_js_value()
    };
    *key_cell.borrow_mut() = on_key.clone();
    mtry(&d, "addEventListener", &["keydown".into(), on_key, true.into()])?;
    {
        let (close, ov2) = (close.clone(), ov.clone());
        let f = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
            if get(&ev, "target") == ov2 {
                close();
            }
        })
        .into_js_value();
        mtry(&ov, "addEventListener", &["pointerdown".into(), f])?;
    }
    {
        let close = close.clone();
        on_click(&el("cam-zero-cancel"), move || close());
    }

    let ok_btn = el("cam-zero-ok");
    if let Ok(list) = mtry(&ov, "querySelectorAll", &[r#"input[name="cam-zero-way"]"#.into()]) {
        for r in Array::from(&list).iter() {
            let (h2, ok2, r2) = (h.clone(), ok_btn.clone(), r.clone());
            let f = Closure::<dyn FnMut()>::new(move || {
                if !ok2.is_undefined() {
                    let drive = get(&r2, "value") == JsValue::from_str("drive") && get(&r2, "checked").is_truthy();
                    set(
                        &ok2,
                        "textContent",
                        &h2.t(if drive { "camz.dlg.okDrive" } else { "camz.dlg.okStay" }).into(),
                    );
                }
            })
            .into_js_value();
            mtry(&r, "addEventListener", &["change".into(), f])?;
        }
    }

    // Bei Offset 0 soll ein schnelles Enter nicht gleich etwas auslösen
    let focus = if problem.is_truthy() || ok_btn.is_undefined() {
        el("cam-zero-cancel")
    } else {
        ok_btn.clone()
    };
    if !focus.is_undefined() {
        let _ = mtry(&focus, "focus", &[]);
    }

    let (Some(off), Some(_)) = (off, plan) else { return Ok(()) };
    if ok_btn.is_undefined() {
        return Ok(());
    }
    let conn = h.mid();
    let from = h.mpos();
    let from: Vec<f64> = (0..3)
        .map(|i| num(&Reflect::get_u32(&from, i).unwrap_or(JsValue::UNDEFINED)))
        .collect();
    let (h2, ov2) = (h.clone(), ov.clone());
    on_click(&ok_btn, move || {
        let way = mcall(&ov2, "querySelector", &[r#"input[name="cam-zero-way"]:checked"#.into()]);
        let way = if way.is_null() { JsValue::UNDEFINED } else { get(&way, "value") };
        close();
        // Zwischendurch könnte etwas gefahren sein (Gamepad, Tasten): dann stimmt der angezeigte Weg nicht mehr
        let mp = h2.mpos();
        let at = |i: u32| num(&Reflect::get_u32(&mp, i).unwrap_or(JsValue::UNDEFINED));
        let moved = (at(0) - from[0]).abs() > 0.01 || (at(1) - from[1]).abs() > 0.01;
        if h2.mid() != conn || moved {
            fail(&h2, &h2.t("camz.log.moved"));
            return;
        }
        let why = block_reason();
        if !why.is_empty() {
            fail(&h2, &h2.t(&format!("camz.why.{why}")));
            return;
        }
        let (h3, off, conn) = (h2.clone(), off.clone(), conn.clone());
        if way == JsValue::from_str("drive") {
            spawn_local(async move {
                let _ = set_zero_driving(&h3, off, conn).await;
            });
        } else {
            spawn_local(async move {
                let _ = set_zero_staying(&h3, off).await;
            });
        }
    });
    Ok(())
}

fn fail(h: &Host, text: &str) {
    h.log(text);
    h.status(text, true);
}

/// G21 und dann der Nullpunkt-Befehl (G10 nimmt sonst bei G20 die Zahlen als Zoll)
async fn send_zero(h: &Host, cmd: &str) -> Result<bool, JsValue> {
    if !h.send("G21", 3000.0).await? {
        fail(h, &h.tv("camz.log.failed", &[("cmd", "G21".into())]));
        return Ok(false);
    }
    if !h.send(cmd, 3000.0).await? {
        fail(h, &h.tv("camz.log.failed", &[("cmd", cmd.into())]));
        return Ok(false);
    }
    let w = get(&h.m(), "wcs");
    let done = h.tv("camz.log.done", &[("wcs", if w.is_truthy() { w } else { "G5x".into() })]);
    h.log(&done);
    h.status1(&done);
    Ok(true)
}

async fn set_zero_staying(h: &Host, off: JsValue) -> Result<(), JsValue> {
    let cmd = jstr(&h.cam_now(&["zeroAtCrosshairCommand".into(), off])?);
    send_zero(h, &cmd).await.map(|_| ())
}

/// Warten, bis die Maschine steht; false bei Alarm, Trennen oder Zeitablauf
async fn wait_stopped(h: &Host, timeout_ms: f64) -> Result<bool, JsValue> {
    let end = now() + timeout_ms;
    sleep(300.0).await;
    while now() < end {
        if !get(&h.m(), "connected").is_truthy() || h.state() == JsValue::from_str("Alarm") {
            return Ok(false);
        }
        if h.state() == JsValue::from_str("Idle") {
            h.fresh().await?;
            return Ok(h.state() == JsValue::from_str("Idle"));
        }
        sleep(150.0).await;
    }
    Ok(false)
}

async fn set_zero_driving(h: &Host, off: JsValue, conn: JsValue) -> Result<(), JsValue> {
    with(|s| s.driving = true);
    camz_sync();
    let r = drive(h, off, conn).await;
    with(|s| s.driving = false);
    camz_sync();
    r
}

async fn drive(h: &Host, off: JsValue, conn: JsValue) -> Result<(), JsValue> {
    // Stopp gedrückt, während hier gewartet wird: kein weiterer Befehl mehr (stopSignal.ts)
    let count = || h.call("stopCount", &[]).unwrap_or(JsValue::UNDEFINED);
    let s0 = count();
    let stopped = || count() != s0;
    let not_arrived = || fail(h, &h.t("camz.log.notArrived"));
    h.fresh().await?;
    let st = get(&h.m(), "status");
    let tz = top_z(h)?;
    let bed = bed_size();
    // nur Rust plant die Fahrt (cameraoffset.rs) – mit der eben gelesenen Lage; ohne sicheren Plan wird nicht gefahren
    let planned = async {
        let p = h.call(
            "drivePlan",
            &[off, get(&st, "mpos"), get(&st, "wpos"), SAFE_Z.into(), tz, bed, DRIVE_FEED.into()],
        )?;
        wait(p).await
    }
    .await;
    let plan = match planned {
        Ok(p) => p,
        Err(e) => {
            let m = get(&e, "message");
            fail(h, &jstr(if m.is_truthy() { &m } else { &e }));
            return Ok(());
        }
    };
    if stopped() || h.mid() != conn {
        not_arrived();
        return Ok(());
    }
    if get(&get(&plan, "outside"), "length").is_truthy() {
        fail(h, &h.t("camz.dlg.outside"));
        return Ok(());
    }
    let lift_cmd = get(&plan, "liftCmd");
    if lift_cmd.is_truthy() {
        let lc = jstr(&lift_cmd);
        if !h.send(&lc, 10000.0).await? {
            fail(h, &h.tv("camz.log.failed", &[("cmd", lift_cmd.clone())]));
            return Ok(());
        }
        if !wait_stopped(h, 60000.0).await? || h.mid() != conn {
            not_arrived();
            return Ok(());
        }
        // Z nicht oben (Abbruch, Fahrt abgelehnt): dann auch nicht seitwärts fahren
        let z = num(&Reflect::get_u32(&h.mpos(), 2).unwrap_or(JsValue::UNDEFINED));
        if z < num(&get(&plan, "liftTo")) - 0.02 {
            not_arrived();
            return Ok(());
        }
    }
    if stopped() {
        not_arrived();
        return Ok(());
    }
    let move_cmd = get(&plan, "moveCmd");
    if !h.send(&jstr(&move_cmd), 10000.0).await? {
        fail(h, &h.tv("camz.log.failed", &[("cmd", move_cmd)]));
        return Ok(());
    }
    if !wait_stopped(h, 120000.0).await? || h.mid() != conn {
        not_arrived();
        return Ok(());
    }
    let arrived = h.cam_now(&["hasArrived".into(), h.mpos(), get(&plan, "target")])?;
    if !arrived.is_truthy() || stopped() {
        not_arrived();
        return Ok(());
    }
    send_zero(h, &jstr(&get(&plan, "zeroCmd"))).await.map(|_| ())
}

/// Start: host mit Maschine, Kamera-Einstellungen, Texten und den Befehlen, die senden (TypeScript)
#[wasm_bindgen]
pub fn camz_init(host: JsValue) {
    ST.with(|s| {
        *s.borrow_mut() = Some(State {
            host,
            adjusting: false,
            driving: false,
            wiz: None,
        })
    });
}
