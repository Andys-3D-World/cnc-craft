//! KAMERA-FENSTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `buildWindow` in src/camera/camera.ts
//! (Kennungen, Klassen): Kopf zum Verschieben, Größe merken, Quelle, Adresse der IP-Kamera, Knöpfe, Deckkraft, Status.
//! Lage, Verschieben, gemerkte Größe, Aufnahme-Anzeige und welche Knöpfe gehen rechnet Rust (src-wasm/camwin.rs).
//! Das Bild selbst (Video, IP-Kamera, Foto, Aufnahme) steuert camtech.rs; es meldet den Zustand mit
//! camera_window_sync / _status / _empty / _rec, Klicks gehen an host.act(name, wert).
//! Das Fadenkreuz-Feld (Kamera-Nullpunkt, fährt die Maschine) bleibt unverändert in src/camera/cameraZero.ts: sein HTML
//! wird eingesetzt und dort verbunden.
use crate::camcalc::{self, View};
use crate::dlg::{self, Texts};
use leptos::html::{Div, Input, Select};
use leptos::prelude::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy)]
struct Ui {
    view: RwSignal<View>,
    status: RwSignal<(String, bool)>,
    empty: RwSignal<(bool, String)>,
    rec: RwSignal<Option<String>>,
    root: NodeRef<Div>,
    opacity: NodeRef<Input>,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// beobachtet die Größe (Griff, damit er beim Schließen abgemeldet wird)
    static RESIZE: RefCell<Option<(JsValue, Closure<dyn FnMut()>)>> = const { RefCell::new(None) };
    static SAVE_TIMER: RefCell<Option<leptos::leptos_dom::helpers::TimeoutHandle>> = const { RefCell::new(None) };
}
const SLOT: &str = "camera";

fn ui() -> Option<Ui> {
    UI.with(|u| *u.borrow())
}
pub(crate) fn root_el() -> Option<web_sys::HtmlElement> {
    ui().and_then(|u| u.root.get_untracked()).map(|d| d.into())
}
fn style(el: &web_sys::HtmlElement, k: &str, v: f64) {
    let _ = el.style().set_property(k, &format!("{}px", crate::jsmath::js_num(v)));
}

/// Lage und Größe merken (wie rememberWin: nicht, wenn versteckt; 300 ms nach der letzten Änderung)
fn remember(act: js_sys::Function) {
    let Some(el) = root_el() else { return };
    if el.style().get_property_value("display").ok().as_deref() == Some("none") {
        return;
    }
    if let Some(h) = SAVE_TIMER.with(|t| t.borrow_mut().take()) {
        h.clear();
    }
    let h = set_timeout_with_handle(
        move || {
            SAVE_TIMER.with(|t| *t.borrow_mut() = None);
            let Some(el) = root_el() else { return };
            let r = el.get_bounding_client_rect();
            let [x, y, w, h] = camcalc::remember(r.left(), r.top(), r.width(), r.height());
            let o = js_sys::Object::new();
            for (k, v) in [("x", x), ("y", y), ("w", w), ("h", h)] {
                let _ = js_sys::Reflect::set(&o, &k.into(), &JsValue::from_f64(v));
            }
            let _ = act.call2(&JsValue::NULL, &"win".into(), &o);
        },
        std::time::Duration::from_millis(300),
    );
    if let Ok(h) = h {
        SAVE_TIMER.with(|t| *t.borrow_mut() = Some(h));
    }
}

/// Fenster bauen. url: gemerkte Adresse (wird wie `url.value = cam.url` gesetzt); zero_html/xh_html: Fadenkreuz-Feld und
/// Fadenkreuz aus cameraZero.ts; host.act(name, wert)
#[wasm_bindgen]
pub fn open_camera_window(texts: &str, url: JsValue, zero_html: String, xh_html: String, host: JsValue) -> Result<(), JsValue> {
    camera_window_drop();
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let act_fn: js_sys::Function = js_sys::Reflect::get(&host, &"act".into())?.dyn_into()?;
    let act = StoredValue::new_local(act_fn);
    let send = move |name: &str, v: JsValue| act.with_value(|f| {
        let _ = f.call2(&JsValue::NULL, &name.into(), &v);
    });
    let u = Ui {
        view: RwSignal::new(View { live: true, ..View::default() }),
        status: RwSignal::new((String::new(), false)),
        empty: RwSignal::new((true, String::new())),
        rec: RwSignal::new(None),
        root: NodeRef::new(),
        opacity: NodeRef::new(),
    };
    UI.with(|x| *x.borrow_mut() = Some(u));
    let v = u.view;
    let src = NodeRef::<Select>::new();
    let url_in = NodeRef::<Input>::new();
    let head = NodeRef::<Div>::new();
    // Verschieben: (Abstand zur Ecke) während der Zeiger gefangen ist
    let drag = StoredValue::new(None::<(f64, f64)>);
    let apply_url = move || {
        let Some(el) = url_in.get_untracked() else { return };
        let val = js_sys::Reflect::get(&el, &"value".into()).ok().and_then(|x| x.dyn_into::<js_sys::JsString>().ok()).map(|s| s.trim()).unwrap_or_else(|| "".into());
        send("url", val.into());
    };
    let tip = move |k: &str| t(k);

    dlg::open_slot(SLOT, move || {
        view! {
            <div id="cam-win" class="cam-win" node_ref=u.root on:keydown=move |ev| ev.stop_propagation()>
                <div class="cam-head" id="cam-head" node_ref=head
                    on:pointerdown=move |ev: leptos::ev::PointerEvent| {
                        let Some(tg) = ev.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()) else { return };
                        if tg.closest("select, button, input").ok().flatten().is_some() { return; }
                        ev.prevent_default();
                        let (Some(r), Some(h)) = (root_el(), head.get_untracked()) else { return };
                        let rc = r.get_bounding_client_rect();
                        drag.set_value(Some((ev.client_x() as f64 - rc.left(), ev.client_y() as f64 - rc.top())));
                        let _ = h.set_pointer_capture(ev.pointer_id());
                    }
                    on:pointermove=move |ev: leptos::ev::PointerEvent| {
                        let Some((dx, dy)) = drag.get_value() else { return };
                        let (Some(r), Some(w)) = (root_el(), web_sys::window()) else { return };
                        let vw = w.inner_width().ok().and_then(|x| x.as_f64()).unwrap_or(0.0);
                        let vh = w.inner_height().ok().and_then(|x| x.as_f64()).unwrap_or(0.0);
                        let (x, y) = camcalc::drag(ev.client_x() as f64, ev.client_y() as f64, dx, dy, vw, vh);
                        style(&r, "left", x);
                        style(&r, "top", y);
                    }
                    on:pointerup=move |_| {
                        if drag.get_value().is_some() {
                            drag.set_value(None);
                            act.with_value(|f| remember(f.clone()));
                        }
                    }>
                    <span class="cam-title">"📷 "{t("cam.title")}</span>
                    <select id="cam-src" data-tip=tip("cam.srcTip") node_ref=src
                        on:change=move |_| { if let Some(s) = src.get_untracked() { send("src", s.value().into()); } }></select>
                    <button class="cam-x" id="cam-close" data-tip=tip("upd.close") on:click=move |_| send("close", JsValue::UNDEFINED)>"✕"</button>
                </div>
                <div class="cam-url-row" id="cam-url-row" style:display=move || if v.with(|v| v.url_row) { "" } else { "none" }>
                    <input id="cam-url" type="text" placeholder="http://192.168.1.50:81/stream" data-tip=tip("cam.urlTip") node_ref=url_in
                        on:keydown=move |ev| { if ev.key() == "Enter" { apply_url(); } }/>
                    <button id="cam-url-ok" class="btn-secondary" on:click=move |_| apply_url()>"OK"</button>
                </div>
                <div class="cam-view" id="cam-view">
                    <div class="cam-empty" id="cam-empty" style:display=move || if u.empty.with(|e| e.0) { "" } else { "none" }>
                        {move || u.empty.with(|e| e.1.clone())}</div>
                    <div class="cam-rec" id="cam-rec" style:display=move || if u.rec.with(|r| r.is_some()) { "" } else { "none" }>
                        {move || u.rec.get().unwrap_or_default()}</div>
                    <i id="cam-xh-slot"></i>
                </div>
                <div class="cam-bar">
                    <button id="cam-photo" class="btn-secondary" data-tip=tip("cam.photoTip") disabled=move || v.with(|v| v.photo_disabled)
                        on:click=move |_| send("photo", JsValue::UNDEFINED)>"📸 "{t("cam.photo")}</button>
                    <button id="cam-recbtn" class="btn-secondary" data-tip=tip("cam.recTip") class:rec-on=move || v.with(|v| v.rec)
                        disabled=move || v.with(|v| v.rec_disabled) on:click=move |_| send("rec", JsValue::UNDEFINED)>
                        {move || if v.with(|v| v.rec) { format!("⏹ {}", t("cam.recStop")) } else { format!("⏺ {}", t("cam.rec")) }}</button>
                    <button id="cam-rot" class="btn-secondary cam-tg" data-tip=tip("cam.rotTip") class:active=move || v.with(|v| v.rot)
                        on:click=move |_| send("rot", JsValue::UNDEFINED)>"↻ 180°"</button>
                    <button id="cam-mir" class="btn-secondary cam-tg" data-tip=tip("cam.mirTip") class:active=move || v.with(|v| v.mir)
                        on:click=move |_| send("mir", JsValue::UNDEFINED)>"⇆"</button>
                    // Klick verbindet cameraZero.ts (wireCameraZero)
                    <button id="cam-xh-btn" class="btn-secondary cam-tg" data-tip=tip("camz.xhTip") class:active=move || v.with(|v| v.xh)>
                        "✛ "{t("camz.xh")}</button>
                    <span class="cam-sp"></span>
                    <button id="cam-ovl" class="btn-secondary cam-tg" data-tip=tip("cam.ovlTip") class:active=move || v.with(|v| v.ovl)
                        on:click=move |_| send("ovl", JsValue::UNDEFINED)>"▦ "{t("cam.ovl")}</button>
                    <button id="cam-align" class="btn-secondary" data-tip=tip("cam.alignTip") on:click=move |_| send("align", JsValue::UNDEFINED)>
                        "🎯 "{t("cam.align")}</button>
                    <button id="cam-mat" class="btn-secondary" data-tip=tip("mat.btnTip") on:click=move |_| send("mat", JsValue::UNDEFINED)>
                        "🧱 "{t("mat.btn")}</button>
                </div>
                <div class="cam-bar cam-ovl-row" id="cam-ovl-row" style:display=move || if v.with(|v| v.ovl) { "" } else { "none" }>
                    <span class="cam-lbl">{t("cam.opacity")}</span>
                    <input id="cam-opacity" type="range" min="10" max="100" step="5" node_ref=u.opacity
                        on:input=move |_| {
                            if let Some(el) = u.opacity.get_untracked() {
                                send("opacity", JsValue::from_f64(js_sys::parse_int(&el.value(), 10) / 100.0));
                            }
                        }/>
                    <button id="cam-live" class="btn-secondary" data-tip=tip("cam.liveTip") on:click=move |_| send("live", JsValue::UNDEFINED)>
                        {move || if v.with(|v| v.live) { format!("◉ {}", t("cam.live")) } else { format!("❄ {}", t("cam.still")) }}</button>
                    <button id="cam-refresh" class="btn-secondary" data-tip=tip("cam.refreshTip")
                        style:display=move || if v.with(|v| v.live) { "none" } else { "" }
                        on:click=move |_| send("refresh", JsValue::UNDEFINED)>"⟳"</button>
                </div>
                <i id="cam-zero-slot"></i>
                <div class="cam-status" id="cam-status" class:warn=move || u.status.with(|s| s.1)>{move || u.status.with(|s| s.0.clone())}</div>
            </div>
        }
    })?;
    // Fadenkreuz-Teile aus cameraZero.ts an ihren Platz (ohne Hülle, wie bisher)
    let doc = document();
    for (id, html) in [("cam-xh-slot", xh_html), ("cam-zero-slot", zero_html)] {
        if let Some(el) = doc.get_element_by_id(id) {
            el.set_outer_html(&html);
        }
    }
    if let Some(el) = url_in.get_untracked() {
        js_sys::Reflect::set(&el, &"value".into(), &url)?;
    }
    // Größe merken (CSS resize)
    if let Some(el) = root_el() {
        let ro: js_sys::Function = js_sys::Reflect::get(&window(), &"ResizeObserver".into())?.dyn_into()?;
        let cb = Closure::<dyn FnMut()>::new(move || act.with_value(|f| remember(f.clone())));
        let obs = js_sys::Reflect::construct(&ro, &js_sys::Array::of1(cb.as_ref()))?;
        let observe: js_sys::Function = js_sys::Reflect::get(&obs, &"observe".into())?.dyn_into()?;
        observe.call1(&obs, &el)?;
        RESIZE.with(|r| *r.borrow_mut() = Some((obs, cb)));
    }
    Ok(())
}

/// Lage und Größe setzen (beim Öffnen und wenn sich das Programmfenster ändert). saved: gemerkte Lage (cam.win)
#[wasm_bindgen]
pub fn camera_window_place(saved: JsValue) {
    let (Some(el), Some(w)) = (root_el(), web_sys::window()) else { return };
    let saved = crate::jsval::to_value(&saved).unwrap_or(serde_json::Value::Null);
    let vw = w.inner_width().ok().and_then(|x| x.as_f64()).unwrap_or(0.0);
    let vh = w.inner_height().ok().and_then(|x| x.as_f64()).unwrap_or(0.0);
    let [x, y, ww, hh] = camcalc::place(vw, vh, &saved);
    for (k, v) in [("left", x), ("top", y), ("width", ww), ("height", hh)] {
        style(&el, k, v);
    }
}

/// Zustand der Knöpfe (wie syncWindow): rot180, mirror, overlay, xh, live, opacity, source, url, stream, rec
#[wasm_bindgen]
pub fn camera_window_sync(state: JsValue) {
    sync_view(&crate::jsval::to_value(&state).unwrap_or(serde_json::Value::Null));
}
/// dasselbe aus Rust (camtech.rs)
pub(crate) fn sync_view(s: &serde_json::Value) {
    let Some(u) = ui() else { return };
    let v = camcalc::view(s);
    if let Some(el) = u.opacity.get_untracked() {
        let active = document().active_element().is_some_and(|a| a.is_same_node(Some(&el)));
        if !active {
            el.set_value(&v.opacity);
        }
    }
    if u.view.get_untracked() != v {
        u.view.set(v);
    }
}

/// Statuszeile (setStatus)
#[wasm_bindgen]
pub fn camera_window_status(text: String, warn: bool) {
    if let Some(u) = ui() {
        u.status.set((text, warn));
    }
}

/// Hinweis im Bild: zeigen/verstecken, Text (None = Text bleibt)
#[wasm_bindgen]
pub fn camera_window_empty(show: bool, text: Option<String>) {
    if let Some(u) = ui() {
        u.empty.update(|e| {
            e.0 = show;
            if let Some(t) = text {
                e.1 = t;
            }
        });
    }
}

/// Aufnahme-Anzeige: Sekunden seit dem Start, negativ = keine Aufnahme
#[wasm_bindgen]
pub fn camera_window_rec(secs: f64) {
    if let Some(u) = ui() {
        u.rec.set(if secs >= 0.0 { Some(camcalc::rec_text(secs)) } else { None });
    }
}

/// Fenster sofort wegnehmen (Sprache gewechselt: das Fenster baut es neu)
#[wasm_bindgen]
pub fn camera_window_drop() {
    if let Some((obs, _cb)) = RESIZE.with(|r| r.borrow_mut().take()) {
        if let Ok(f) = js_sys::Reflect::get(&obs, &"disconnect".into()).and_then(|f| f.dyn_into::<js_sys::Function>()) {
            let _ = f.call0(&obs);
        }
    }
    if let Some(h) = SAVE_TIMER.with(|t| t.borrow_mut().take()) {
        h.clear();
    }
    UI.with(|u| *u.borrow_mut() = None);
    dlg::drop_slot(SLOT);
}
