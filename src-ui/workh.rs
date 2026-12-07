//! SMARTE WERKSTATT (Reiter „Maschine“): ABLAUF IN RUST – vorher src/ui/workshopPanel.ts.
//!
//! Geräte an smarten Steckdosen (Absaugung, Kompressor …) per HTTP oder MQTT. Hier: Liste laden und speichern
//! (cnc_craft_workshop_devices), an Rust-Tauri geben (`workshop_set_devices`), Eingaben lesen, Test-Knöpfe, Meldungen aus
//! `workshop-action` in die Konsole. Gezeichnet wird in wsw.rs. Passwörter und Schlüssel gehen nur in die Felder und an
//! Tauri, nie in die Konsole: Meldungen tragen nur Name und Fehlertext.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Date, Function, Math, Number, Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEY: &str = "cnc_craft_workshop_devices";
const FIELDS: [&str; 13] = ["onUrl", "onBody", "offUrl", "offBody", "token", "host", "port", "user", "password", "topic", "onPayload", "offPayload", "delay"];

thread_local! {
    static DEVICES: RefCell<Array> = RefCell::new(Array::new());
    static LOG: RefCell<JsValue> = RefCell::new(JsValue::UNDEFINED);
}

fn devices() -> Array {
    DEVICES.with(|d| d.borrow().clone())
}
fn log(s: &str) {
    let f = LOG.with(|l| l.borrow().clone());
    if let Some(f) = f.dyn_ref::<Function>() {
        let _ = f.call1(&JsValue::NULL, &s.into());
    }
}

/// `{ ...a, ...b, … }` (eigene Felder der Reihe nach, spätere überschreiben an alter Stelle)
fn spread(parts: &[&JsValue]) -> JsValue {
    let all = Array::new();
    for p in parts {
        if p.is_object() {
            for e in Object::entries(p.unchecked_ref::<Object>()).iter() {
                all.push(&e);
            }
        }
    }
    Object::from_entries(&all).map(JsValue::from).unwrap_or_else(|_| Object::new().into())
}

fn blank() -> JsValue {
    let id = format!(
        "d{}{}",
        Number::from(Date::now()).to_string_with_radix(36).map(String::from).unwrap_or_default(),
        jstr(&Math::floor(Math::random() * 1000.0).into())
    );
    obj(&[
        ("id", id.into()),
        ("name", "".into()),
        ("kind", "http".into()),
        ("enabled", true.into()),
        ("delay", 30.into()),
        ("method", "GET".into()),
        ("onUrl", "".into()),
        ("onBody", "".into()),
        ("offUrl", "".into()),
        ("offBody", "".into()),
        ("token", "".into()),
        ("host", "".into()),
        ("port", 1883.into()),
        ("user", "".into()),
        ("password", "".into()),
        ("topic", "".into()),
        ("onPayload", "ON".into()),
        ("offPayload", "OFF".into()),
    ])
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn load() -> Array {
    let raw = storage().and_then(|s| s.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "[]".into());
    let Ok(arr) = JSON::parse(&raw) else { return Array::new() };
    if !Array::is_array(&arr) {
        return Array::new();
    }
    Array::from(&arr)
        .iter()
        .filter(|d| d.is_truthy() && d.is_object())
        .map(|d| {
            let o = spread(&[&blank(), &d]);
            let kind = if get(&d, "kind") == JsValue::from("mqtt") { "mqtt" } else { "http" };
            let _ = Reflect::set(&o, &"kind".into(), &kind.into());
            o
        })
        .collect()
}

/// Promise ruhig auslaufen lassen (Fehler im Browser ohne Tauri sind egal)
fn quiet(p: R<JsValue>) {
    if let Ok(p) = p {
        if let Ok(p) = p.dyn_into::<Promise>() {
            spawn_local(async move {
                let _ = JsFuture::from(p).await;
            });
        }
    }
}

fn push(g: &G) {
    quiet(g.c("invoke", &["workshop_set_devices".into(), obj(&[("devices", devices().into())])]));
}

/// Speichern und an Rust geben (der schaltet beim nächsten Job mit diesem Stand)
fn save(g: &G) {
    if let (Some(s), Ok(j)) = (storage(), stringify(&devices().into())) {
        let _ = s.set_item(KEY, &j);
    }
    push(g);
}

/// Fehler aus Rust lesbar machen (bekannte Kürzel übersetzt)
fn err_text(g: &G, e: &JsValue) -> R<String> {
    let k = format!("ws.err.{}", jstr(e));
    let tk = jstr(&g.t(&k)?);
    Ok(if tk != k { tk } else { jstr(e) })
}

fn label(g: &G, d: &JsValue) -> R<JsValue> {
    let n = mc(&get(d, "name"), "trim", &[])?;
    Ok(if n.is_truthy() { n } else { g.t("ws.unnamed")? })
}

/// Liste zeichnet wsw.rs; Felder als Text, nur in die Felder, nie in die Konsole
fn render(g: &G) -> R<()> {
    let Some(list) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("ws-list")) else { return Ok(()) };
    let texts = Object::new();
    for k in items(&g.c("keysWithPrefix", &["ws.".into()])?)?.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    let data = Array::new();
    for d in devices().iter() {
        let f = Object::new();
        for k in FIELDS {
            let v = get(&d, k);
            Reflect::set(&f, &k.into(), &(if v.is_null() || v.is_undefined() { String::new() } else { jstr(&v) }).into())?;
        }
        data.push(&obj(&[("name", get(&d, "name")), ("kind", get(&d, "kind")), ("enabled", get(&d, "enabled")), ("method", get(&d, "method")), ("f", f.into())]));
    }
    let (texts, data) = (stringify(&texts.into())?, stringify(&data.into())?);
    spawn_local(async move {
        let _ = crate::wsw::mount_ws_list(list.unchecked_into(), &texts, &data);
    });
    Ok(())
}

/// Eingabe ins Gerät übernehmen; true = Felder ändern sich (HTTP ↔ MQTT, Text nur bei POST/PUT) → neu zeichnen
fn read_field(el: &web_sys::Element, d: &JsValue) -> bool {
    let k = el.get_attribute("data-k").unwrap_or_default();
    if k.is_empty() {
        return false;
    }
    let value = get(el.as_ref(), "value");
    let v: JsValue = match k.as_str() {
        "enabled" => get(el.as_ref(), "checked"),
        "delay" => Math::max(0.0, Math::min(3600.0, or0(jnum(&value), 0.0))).into(),
        "port" => Math::max(1.0, Math::min(65535.0, Math::round(or0(jnum(&value), 1883.0)))).into(),
        _ => value,
    };
    let _ = Reflect::set(d, &k.as_str().into(), &v);
    k == "kind" || k == "method" || k == "enabled"
}
/// `v || d`
fn or0(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

/// Test-Knopf: Name und Aufruf sofort (wie bisher), Meldung, wenn Tauri antwortet
fn test(g: &G, d: JsValue, on: bool) -> R<impl std::future::Future<Output = R<()>>> {
    let name = label(g, &d)?;
    let call = g.c("invoke", &["workshop_test".into(), obj(&[("device", d), ("on", on.into())])]);
    let g = g.clone();
    Ok(async move {
        let r = match call {
            Ok(p) => JsFuture::from(Promise::resolve(&p)).await,
            Err(e) => Err(e),
        };
        match r {
            Ok(_) => log(&jstr(&g.tw(if on { "ws.log.testOn" } else { "ws.log.testOff" }, &[("name", name)])?)),
            Err(e) => log(&jstr(&g.tw("ws.log.fail", &[("name", name), ("e", err_text(&g, &e)?.into())])?)),
        }
        Ok(())
    })
}

fn on_change(g: &G, e: &web_sys::Event) -> R<()> {
    let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return Ok(()) };
    let Some(bx) = el.closest(".ws-dev")? else { return Ok(()) };
    if !idx_ok(&bx) {
        return Ok(());
    }
    let d = devices().get(jnum(&bx.get_attribute("data-i").unwrap_or_default().into()) as u32);
    if !d.is_truthy() {
        return Ok(());
    }
    let again = read_field(&el, &d);
    save(g);
    if again {
        render(g)?;
    }
    Ok(())
}
/// `devices[Number(box.dataset.i)]` gibt es nur für ganze Zahlen im Bereich
fn idx_ok(bx: &web_sys::Element) -> bool {
    let i = jnum(&bx.get_attribute("data-i").unwrap_or_default().into());
    i.fract() == 0.0 && i >= 0.0 && i < devices().length() as f64
}

fn on_click(g: &G, e: &web_sys::Event) -> R<()> {
    let Some(t) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return Ok(()) };
    let Some(btn) = t.closest("button[data-act]")? else { return Ok(()) };
    let Some(bx) = btn.closest(".ws-dev")? else { return Ok(()) };
    if !idx_ok(&bx) {
        return Ok(());
    }
    let i = jnum(&bx.get_attribute("data-i").unwrap_or_default().into()) as u32;
    let d = devices().get(i);
    if !d.is_truthy() {
        return Ok(());
    }
    // noch nicht übernommene Eingaben (ohne „change“) zuerst lesen
    let ins = bx.query_selector_all("input[data-k]")?;
    for k in 0..ins.length() {
        if let Some(el) = ins.get(k).and_then(|n| n.dyn_into::<web_sys::Element>().ok()) {
            read_field(&el, &d);
        }
    }
    let act = btn.get_attribute("data-act").unwrap_or_default();
    if act == "del" {
        let msg = jstr(&g.tw("ws.delConfirm", &[("name", label(g, &d)?)])?);
        if !web_sys::window().map(|w| w.confirm_with_message(&msg).unwrap_or(false)).unwrap_or(false) {
            return Ok(());
        }
        mc(&devices().into(), "splice", &[i.into(), 1.into()])?;
        save(g);
        render(g)?;
    } else {
        save(g);
        let _ = Reflect::set(&btn, &"disabled".into(), &true.into());
        let fut = test(g, d, act == "on");
        spawn_local(async move {
            if let Ok(f) = fut {
                let _ = f.await;
            }
            let _ = Reflect::set(&btn, &"disabled".into(), &false.into());
        });
    }
    Ok(())
}

fn on_add(g: &G) -> R<()> {
    let doc = web_sys::window().and_then(|w| w.document());
    let v = doc.and_then(|d| d.get_element_by_id("ws-preset")).map(|e| get(e.as_ref(), "value")).unwrap_or(JsValue::UNDEFINED);
    let key = if v.is_truthy() { jstr(&v) } else { "http".into() };
    let pre = get(&g.v("PRESETS"), &key);
    let d = spread(&[&blank(), &(if pre.is_truthy() { pre } else { Object::new().into() })]);
    Reflect::set(&d, &"name".into(), &g.t(&format!("ws.preset.{key}"))?)?;
    devices().push(&d);
    save(g);
    render(g)
}

/// host: { t, keysWithPrefix, PRESETS, invoke, listen }
#[wasm_bindgen]
pub fn workshop_init(host: JsValue, append_to_console: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    LOG.with(|l| *l.borrow_mut() = append_to_console);
    DEVICES.with(|d| *d.borrow_mut() = load());
    render(&g)?;
    push(&g);
    let doc = web_sys::window().and_then(|w| w.document());
    if let Some(list) = doc.as_ref().and_then(|d| d.get_element_by_id("ws-list")) {
        let g1 = g.clone();
        let cb = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
            let _ = on_change(&g1, &e);
        });
        list.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
        cb.forget();
        let g1 = g.clone();
        let cb = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
            let _ = on_click(&g1, &e);
        });
        list.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    if let Some(add) = doc.as_ref().and_then(|d| d.get_element_by_id("ws-add")) {
        let g1 = g.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let _ = on_add(&g1);
        });
        add.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    // Ergebnisse aus Rust (Job-Start/-Ende) in die Konsole – nur Name und Fehlertext, nie Adressen/Passwörter
    let g1 = g.clone();
    let cb = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |ev: JsValue| {
        let p = get(&ev, "payload");
        let p = if p.is_truthy() { p } else { Object::new().into() };
        let n = get(&p, "name");
        let n = mc(&JsValue::from(jstr(&(if n.is_truthy() { n } else { "".into() }))), "trim", &[])?;
        let name = if n.is_truthy() { n } else { g1.t("ws.unnamed")? };
        let err = get(&p, "error");
        if err.is_truthy() {
            log(&jstr(&g1.tw("ws.log.fail", &[("name", name), ("e", err_text(&g1, &err)?.into())])?));
        } else {
            log(&jstr(&g1.tw(if get(&p, "on").is_truthy() { "ws.log.on" } else { "ws.log.off" }, &[("name", name)])?));
        }
        Ok(())
    })
    .into_js_value();
    quiet(g.c("listen", &["workshop-action".into(), cb]));
    Ok(())
}
