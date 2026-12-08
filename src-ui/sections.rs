//! AUF-/ZUKLAPPBARE ABSCHNITTE – vorher src/ui.ts: Klick auf die Überschrift (.menu-trigger) klappt den Abschnitt.
//! Der Zustand wird je Abschnitt gemerkt (Schlüssel = erster Sprach-Schlüssel der Überschrift, localStorage
//! cnc_craft_sections). Selten gebrauchte Abschnitte starten zugeklappt. Zugeklappt = Klasse .collapsed am Abschnitt
//! (siehe styles.css) – keine feste Höchsthöhe, lange Abschnitte werden also nicht abgeschnitten. Nur Anzeige.
use crate::gglue::{local_get, local_set};
use js_sys::{Object, Reflect, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const KEY: &str = "cnc_craft_sections";
/// zu Beginn zugeklappt, bis man sie einmal öffnet
const START_CLOSED: [&str; 11] = [
    "rp.origin", "rp.workArea", "rot.title", "stock.title", "pr.title", "ws.title", "gp.title", "macro.section", "vfd.title",
    "rp.tabsTitle", "rp.gcodeAdv",
];

thread_local! {
    /// gemerkter Zustand je Abschnitt (true = offen), einmal beim ersten Gebrauch gelesen
    static STATE: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

fn state() -> JsValue {
    STATE.with(|s| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                // JSON.parse(localStorage.getItem(KEY) || "{}") || {}
                let raw = local_get(KEY).ok().and_then(|v| v.as_string()).filter(|t| !t.is_empty());
                let v = JSON::parse(raw.as_deref().unwrap_or("{}")).unwrap_or(JsValue::NULL);
                if v.is_truthy() {
                    v
                } else {
                    Object::new().into()
                }
            })
            .clone()
    })
}
fn save() {
    if let Ok(t) = JSON::stringify(&state()) {
        let _ = local_set(KEY, &String::from(t));
    }
}

fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

/// Schlüssel des Abschnitts: erster data-i18n der Überschrift, sonst ihr Text
fn section_key(trigger: &Element) -> String {
    let i18n = trigger
        .query_selector("[data-i18n]")
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("data-i18n"))
        .filter(|k| !k.is_empty());
    if let Some(k) = i18n {
        return k;
    }
    // textContent?.trim() – mit den Leerzeichen-Regeln von JavaScript
    trigger.text_content().map(|t| String::from(js_sys::JsString::from(t).trim())).unwrap_or_default()
}

fn style(e: &Element) -> web_sys::CssStyleDeclaration {
    e.unchecked_ref::<HtmlElement>().style()
}

/// Abschnitt (oder ohne Abschnitt: das Element nach der Überschrift) zeigen/verstecken
fn apply(trigger: &Element, open: bool) {
    if let Some(section) = trigger.closest(".menu-section-unified").ok().flatten() {
        let _ = section.class_list().toggle_with_force("collapsed", !open);
    } else if let Some(body) = trigger.next_element_sibling() {
        let _ = style(&body).set_property("display", if open { "" } else { "none" });
    }
    if let Some(arrow) = trigger.query_selector(".arrow-indicator").ok().flatten() {
        let _ = style(&arrow).set_property("transform", if open { "rotate(0deg)" } else { "rotate(-90deg)" });
    }
    let _ = trigger.set_attribute("data-open", if open { "1" } else { "0" });
}

fn triggers() -> Vec<Element> {
    let Ok(list) = doc().query_selector_all(".menu-trigger") else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<Element>().ok()).collect()
}

/// Abschnitt per Programm auf-/zuklappen (z. B. „Verbindung“ nach dem Verbinden). remember = Zustand merken
#[wasm_bindgen]
pub fn section_open(key: &str, open: bool, remember: bool) {
    for tr in triggers() {
        if section_key(&tr) != key {
            continue;
        }
        apply(&tr, open);
        if remember {
            let _ = Reflect::set(&state(), &key.into(), &open.into());
            save();
        }
    }
}

/// Pfeil an jede Überschrift, gemerkten Zustand herstellen, Klick klappt um (einmal beim Start)
#[wasm_bindgen]
pub fn sections_init() {
    for trigger in triggers() {
        if trigger.query_selector(".arrow-indicator").ok().flatten().is_some() {
            continue;
        }
        let st = style(&trigger);
        let _ = st.set_property("cursor", "pointer");
        let _ = st.set_property("display", "flex");
        let _ = st.set_property("align-items", "center");

        let arrow = doc().create_element("span").unwrap();
        arrow.set_class_name("arrow-indicator");
        arrow.set_text_content(Some(" ▾"));
        let a = style(&arrow);
        let _ = a.set_property("font-size", "0.75rem");
        let _ = a.set_property("transition", "transform 0.2s");
        let _ = trigger.append_child(&arrow);

        let key = section_key(&trigger);
        // state[key] ?? !START_CLOSED.has(key)
        let saved = Reflect::get(&state(), &key.as_str().into()).unwrap_or(JsValue::UNDEFINED);
        let open = if saved.is_null() || saved.is_undefined() { !START_CLOSED.contains(&key.as_str()) } else { saved.is_truthy() };
        apply(&trigger, open);
        let t = trigger.clone();
        let c = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
            e.prevent_default();
            let open = t.get_attribute("data-open").as_deref() != Some("1");
            apply(&t, open);
            let _ = Reflect::set(&state(), &key.as_str().into(), &open.into());
            save();
        });
        let _ = trigger.add_event_listener_with_callback("click", c.as_ref().unchecked_ref());
        c.forget();
    }
}
