//! FENSTER „Laser-Ebene“ und „Plasma-Schnitt“ (neu / bearbeiten) ALS RUST-FENSTER – vorher openLayerDialog in
//! src/laserLayers.ts und openCutDialog in src/plasmaCuts.ts. Das HTML baut wie bisher src-wasm/layerdlg.rs (Zeichen für
//! Zeichen festgehalten in tests/layerDlgRust.test.ts); hier kommen Farbwahl, Zeilen je Modus, Prüfen des Namens, Speichern
//! und Löschen dazu. Was Speichern und Löschen in der Liste bewirken, bleibt in laserLayers.ts / plasmaCuts.ts
//! (host.save / host.remove). Namen stehen im HTML nur maskiert (layerdlg.rs), im Rückfrage-Text nur als Text.
use crate::fixw::{arr, get, Host};
use crate::layerdlg;
use js_sys::{Function, JsString, Object, Reflect};
use serde_json::{Map, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement};

const LAYER_KEYS: &[&str] = &[
    "laser.newTitle",
    "laser.editTitle",
    "laser.name",
    "laser.color",
    "laser.modeLabel",
    "laser.mode.line",
    "laser.mode.fill",
    "laser.mode.fill+line",
    "laser.power",
    "laser.speed",
    "laser.passes",
    "laser.interval",
    "laser.angle",
    "laser.fillKindTip",
    "laser.fillKind",
    "laser.fillPower",
    "laser.fillSpeed",
    "laser.leadIn",
    "laser.leadInTip",
    "laser.overcut",
    "laser.overcutTip",
    "laser.zStep",
    "laser.zStepTip",
    "laser.air",
    "laser.dlgHint",
    "dlg.cancel",
    "tool.create",
    "tool.save",
];
const CUT_KEYS: &[&str] = &[
    "plasma.newTitle",
    "plasma.editTitle",
    "laser.name",
    "plasma.namePh",
    "laser.color",
    "laser.speed",
    "plasma.kerf",
    "plasma.pierceHeight",
    "plasma.pierceDelay",
    "plasma.cutHeight",
    "plasma.leadIn",
    "plasma.leadOut",
    "plasma.dlgHint",
    "dlg.cancel",
    "tool.create",
    "tool.save",
];
const NUM_L: &[&str] = &[
    "power",
    "speed",
    "passes",
    "interval",
    "angle",
    "fillPower",
    "fillSpeed",
    "leadIn",
    "overcut",
    "zStep",
];
const NUM_C: &[&str] = &["speed", "kerf", "pierceHeight", "pierceDelay", "cutHeight", "leadIn", "leadOut"];

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
/// `String(v ?? "")`
fn jstr_or_empty(v: &JsValue) -> String {
    if v.is_null() || v.is_undefined() {
        String::new()
    } else {
        jstr(v)
    }
}
/// Zahl, die JSON tragen kann – sonst 0 (wie früher über rustNow; -0 kam dabei als 0 an)
fn fin(v: &JsValue) -> Value {
    match v.as_f64() {
        Some(x) if x.is_finite() => Value::from(if x == 0.0 { 0.0 } else { x }),
        _ => Value::from(0.0),
    }
}
fn strings(v: &JsValue) -> Value {
    Value::Array(arr(v).iter().map(|c| Value::from(jstr(c))).collect())
}

/// Eingabe für layerdlg.rs (wie früher layerDlgHtml / cutDlgHtml in src/ui/layerDlgHtml.ts)
fn dlg_input(h: &Host, obj: &str, nums: &[&str], keys: &[String], kinds: Option<&JsValue>) -> Value {
    let o = get(&h.0, obj);
    let mut m = Map::new();
    m.insert("name".into(), Value::from(jstr_or_empty(&get(&o, "name"))));
    m.insert("color".into(), Value::from(jstr_or_empty(&get(&o, "color"))));
    for k in nums {
        m.insert((*k).into(), fin(&get(&o, k)));
    }
    if kinds.is_some() {
        m.insert("mode".into(), Value::from(jstr_or_empty(&get(&o, "mode"))));
        if let Some(s) = get(&o, "fillKind").as_string() {
            m.insert("fillKind".into(), Value::from(s));
        }
        m.insert("air".into(), Value::from(get(&o, "air").is_truthy()));
    }
    let tx: Map<String, Value> = keys.iter().map(|k| (k.clone(), Value::from(h.t(k)))).collect();
    let mut a = Map::new();
    a.insert("isNew".into(), Value::from(get(&h.0, "isNew").is_truthy()));
    a.insert("canDelete".into(), Value::from(get(&h.0, "canDelete").is_truthy()));
    a.insert("colors".into(), strings(&get(&h.0, "colors")));
    if let Some(k) = kinds {
        a.insert("kinds".into(), strings(k));
    }
    a.insert(obj.into(), Value::Object(m));
    a.insert("tx".into(), Value::Object(tx));
    Value::Object(a)
}

fn doc() -> Result<web_sys::Document, JsValue> {
    web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| JsValue::from_str("no document"))
}
fn q(ov: &Element, id: &str) -> Option<HtmlInputElement> {
    ov.query_selector(&format!("#{id}")).ok().flatten().and_then(|e| e.dyn_into().ok())
}
/// `.value` eines Felds (auch Auswahllisten)
fn val(ov: &Element, id: &str) -> String {
    ov.query_selector(&format!("#{id}"))
        .ok()
        .flatten()
        .map(|e| jstr(&get(&e, "value")))
        .unwrap_or_default()
}
/// `parseFloat(v)`
fn pf(ov: &Element, id: &str) -> f64 {
    js_sys::parse_float(&val(ov, id))
}
/// `parseFloat(v) || 0`
fn pf0(ov: &Element, id: &str) -> f64 {
    let x = pf(ov, id);
    if x.is_nan() || x == 0.0 {
        0.0
    } else {
        x
    }
}
fn set(o: &Object, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn show(ov: &Element, sel: &str, on: bool) {
    if let Ok(list) = ov.query_selector_all(sel) {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                let _ = HtmlElement::style(&el).set_property("display", if on { "" } else { "none" });
            }
        }
    }
}

/// gemeinsamer Ablauf beider Fenster; p = "ll" oder "pc", read = Felder → Daten (ohne Name und Farbe)
fn open(h: Host, html: &str, p: &'static str, read: fn(&Element, &Object)) -> Result<(), JsValue> {
    let d = doc()?;
    if let Some(e) = d.get_element_by_id("tool-dialog-overlay") {
        e.remove();
    }
    let ov = d.create_element("div")?;
    ov.set_id("tool-dialog-overlay"); // gleiche Kennung wie der Werkzeug-Dialog -> Tastenkürzel ruhen
    ov.set_class_name("dlg-overlay");
    ov.set_inner_html(html);
    d.body().ok_or_else(|| JsValue::from_str("no body"))?.append_child(&ov)?;

    let is_new = get(&h.0, "isNew").is_truthy();
    let color = std::rc::Rc::new(std::cell::RefCell::new(jstr_or_empty(&get(
        &get(&h.0, if p == "ll" { "l" } else { "c" }),
        "color",
    ))));
    let close = {
        let (ov, h) = (ov.clone(), h.clone());
        move |r: JsValue| {
            ov.remove();
            h.call("onDone", &[r]);
        }
    };

    // Zeilen je Modus (nur Laser): Füllen, Linie, beides
    if p == "ll" {
        let sync = {
            let ov = ov.clone();
            move || {
                let mode = val(&ov, "ll-mode");
                let (fill, line) = (mode != "line", mode != "fill");
                show(&ov, "[data-fill]", fill);
                show(&ov, "[data-line]", line);
                show(&ov, "[data-both]", fill && line);
            }
        };
        if let Some(m) = ov.query_selector("#ll-mode")? {
            let s = sync.clone();
            let cb = Closure::<dyn Fn()>::new(move || s());
            m.add_event_listener_with_callback("change", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
        sync();
    }

    // Farbe wählen
    if let Ok(list) = ov.query_selector_all(".ll-color") {
        for i in 0..list.length() {
            let Some(b) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let (ov2, b2, color) = (ov.clone(), b.clone(), color.clone());
            let cb = Closure::<dyn Fn()>::new(move || {
                *color.borrow_mut() = b2.dataset().get("color").unwrap_or_default();
                if let Ok(all) = ov2.query_selector_all(".ll-color") {
                    for j in 0..all.length() {
                        if let Some(x) = all.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                            let _ = x.class_list().toggle_with_force("active", x == *b2.unchecked_ref::<Element>());
                        }
                    }
                }
            });
            b.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    // Tasten: nichts nach außen; Escape = Abbruch, Enter = OK
    {
        let (ov2, close) = (ov.clone(), close.clone());
        let cb = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            e.stop_propagation();
            if e.key() == "Escape" {
                close(JsValue::NULL);
            }
            if e.key() == "Enter" {
                if let Some(ok) = ov2
                    .query_selector(&format!("#{p}-ok"))
                    .ok()
                    .flatten()
                    .and_then(|e| e.dyn_into::<HtmlElement>().ok())
                {
                    ok.click();
                }
            }
        });
        ov.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    // Klick neben das Fenster = Abbruch
    {
        let (ov2, close) = (ov.clone(), close.clone());
        let cb = Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            if e.target().is_some_and(|t| t == *ov2.unchecked_ref::<web_sys::EventTarget>()) {
                close(JsValue::NULL);
            }
        });
        ov.add_event_listener_with_callback("mousedown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    let onclick = |id: &str, f: Box<dyn Fn()>| {
        if let Some(b) = ov
            .query_selector(&format!("#{id}"))
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let cb = Closure::<dyn Fn()>::wrap(f);
            b.set_onclick(Some(cb.as_ref().unchecked_ref()));
            cb.forget();
        }
    };
    {
        let close = close.clone();
        onclick(&format!("{p}-cancel"), Box::new(move || close(JsValue::NULL)));
    }
    // Löschen (nur beim Bearbeiten): erst fragen
    if !is_new {
        let (h, close) = (h.clone(), close.clone());
        onclick(
            &format!("{p}-del"),
            Box::new(move || {
                let name = get(&get(&h.0, if p == "ll" { "l" } else { "c" }), "name");
                let msg = h.tv("laser.confirmDelete", &[("name", name)]);
                let ok = web_sys::window().and_then(|w| w.confirm_with_message(&msg).ok()).unwrap_or(false);
                if !ok {
                    return;
                }
                h.call("remove", &[]);
                close(JsValue::NULL);
            }),
        );
    }
    // OK: Name muss da sein; dann speichern (host.save gibt die gespeicherte Ebene / den Schnitt zurück)
    {
        let (ov2, h, close) = (ov.clone(), h.clone(), close.clone());
        onclick(
            &format!("{p}-ok"),
            Box::new(move || {
                let Some(n) = q(&ov2, &format!("{p}-name")) else { return };
                let name = String::from(JsString::from(n.value()).trim());
                if name.is_empty() {
                    let _ = n.focus();
                    let _ = n.class_list().add_1("dlg-invalid");
                    return;
                }
                let data = Object::new();
                set(&data, "name", name.into());
                set(&data, "color", color.borrow().as_str().into());
                read(&ov2, &data);
                let r = h.call("save", &[data.into()]);
                close(r);
            }),
        );
    }
    // Name gleich bereit zum Überschreiben
    let ov2 = ov.clone();
    let cb = Closure::once_into_js(move || {
        if let Some(n) = q(&ov2, &format!("{p}-name")) {
            let _ = n.focus();
            n.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
    Ok(())
}

fn html_of(r: Result<Value, String>, cmd: &str) -> Result<String, JsValue> {
    r.ok()
        .and_then(|v| v.get("html").and_then(|s| s.as_str()).map(String::from))
        .ok_or_else(|| JsValue::from_str(&format!("{cmd}: no answer from Rust (WebAssembly)")))
}

/// Laser-Ebene anlegen / bearbeiten.
/// host: { t, isNew, canDelete, colors, kinds, l (Ebene oder Vorlage), save(data) → Ebene, remove(), onDone(Ebene | null) }
#[wasm_bindgen]
pub fn layer_dlg_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let kinds = get(&h.0, "kinds");
    let mut keys: Vec<String> = LAYER_KEYS.iter().map(|k| k.to_string()).collect();
    // wie früher: die Arten der Füllung nach „laser.fillKind“
    let at = keys.iter().position(|k| k == "laser.fillKind").map_or(keys.len(), |i| i + 1);
    for (i, k) in arr(&kinds).iter().enumerate() {
        keys.insert(at + i, format!("laser.fillKind.{}", jstr(k)));
    }
    let html = html_of(layerdlg::layer(&dlg_input(&h, "l", NUM_L, &keys, Some(&kinds))), "layer_dlg")?;
    open(h, &html, "ll", |ov, data| {
        set(data, "mode", val(ov, "ll-mode").into());
        set(data, "power", pf(ov, "ll-power").into());
        set(data, "speed", pf(ov, "ll-speed").into());
        set(data, "passes", pf(ov, "ll-passes").into());
        set(data, "interval", pf(ov, "ll-interval").into());
        set(data, "angle", pf(ov, "ll-angle").into());
        set(data, "leadIn", pf0(ov, "ll-leadin").into());
        set(data, "overcut", pf0(ov, "ll-overcut").into());
        set(data, "zStep", pf0(ov, "ll-zstep").into());
        set(data, "fillKind", val(ov, "ll-fillkind").into());
        set(data, "fillPower", pf(ov, "ll-fill-power").into());
        set(data, "fillSpeed", pf(ov, "ll-fill-speed").into());
        set(data, "air", q(ov, "ll-air").is_some_and(|i| i.checked()).into());
    })
}

/// Plasma-Schnitt anlegen / bearbeiten.
/// host: { t, isNew, canDelete, colors, c (Schnitt oder Vorlage), save(data) → Schnitt, remove(), onDone(Schnitt | null) }
#[wasm_bindgen]
pub fn cut_dlg_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let keys: Vec<String> = CUT_KEYS.iter().map(|k| k.to_string()).collect();
    let html = html_of(layerdlg::cut(&dlg_input(&h, "c", NUM_C, &keys, None)), "cut_dlg")?;
    open(h, &html, "pc", |ov, data| {
        set(data, "speed", pf(ov, "pc-speed").into());
        set(data, "kerf", pf(ov, "pc-kerf").into());
        set(data, "pierceHeight", pf(ov, "pc-ph").into());
        set(data, "pierceDelay", pf(ov, "pc-pd").into());
        set(data, "cutHeight", pf(ov, "pc-ch").into());
        set(data, "leadIn", pf(ov, "pc-lead").into());
        set(data, "leadOut", pf(ov, "pc-leadout").into());
    })
}
