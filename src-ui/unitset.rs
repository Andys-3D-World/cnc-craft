//! EINHEIT WÄHLEN: Millimeter oder Zoll – vorher src/unitSetting.ts.
//!
//! - gemerkt unter cnc_craft_unit ("mm" | "in"), Standard mm
//! - Knopf oben rechts (mm / in) und Auswahl im Abschnitt „Arbeitsfläche“
//! - gilt nur für Anzeige und Eingabe: Projektdateien, G-Code und alles, was zur Maschine geht, bleiben in mm
//!   (rechnen: units.ts, Zahlenfelder: unitFields.ts – beide reicht die Hülle herein)
//!
//! Nach dem Umschalten melden sich „cnc-unit-changed“ und – weil sich Texte mit Maßen ändern – dieselbe Auffrischung
//! wie beim Sprachwechsel. Nur Anzeige.
use crate::edcmd::jstr;
use crate::gglue::{local_get, local_set, G};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, HtmlSelectElement};

const STORAGE: &str = "cnc_craft_unit";

thread_local! {
    /// {getUnit, setUnit, initUnitFields, t, currentLanguage} aus der Hülle
    static HOST: RefCell<Option<G>> = const { RefCell::new(None) };
}

fn host() -> Option<G> {
    HOST.with(|h| h.borrow().clone())
}
fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn unit(g: &G) -> String {
    g.c("getUnit", &[]).map(|u| jstr(&u)).unwrap_or_default()
}

/// gespeicherte Einheit (bei Fehler mm)
fn read() -> &'static str {
    match local_get(STORAGE) {
        Ok(v) if v.as_string().as_deref() == Some("in") => "in",
        _ => "mm",
    }
}

fn custom(name: &str, detail: &JsValue) {
    // new CustomEvent(name, { detail })
    let ctor = js_sys::Reflect::get(&js_sys::global(), &"CustomEvent".into()).unwrap_or(JsValue::UNDEFINED);
    let init = crate::fixw::obj(&[("detail", detail.clone())]);
    let Ok(ctor) = ctor.dyn_into::<js_sys::Function>() else { return };
    if let Ok(e) = js_sys::Reflect::construct(&ctor, &js_sys::Array::of2(&name.into(), &init)) {
        let _ = win().dispatch_event(e.unchecked_ref());
    }
}

/// Beim Start, bevor die Oberfläche gebaut wird: gespeicherte Einheit einstellen
#[wasm_bindgen]
pub fn units_init(h: JsValue) -> Result<(), JsValue> {
    let g = G(h);
    HOST.with(|s| *s.borrow_mut() = Some(g.clone()));
    g.c("setUnit", &[read().into()])?;
    g.c("initUnitFields", &[])?;
    Ok(())
}

/// Einheit wählen, merken und allen Bescheid sagen
#[wasm_bindgen]
pub fn unit_choose(u: &str) -> Result<(), JsValue> {
    let Some(g) = host() else { return Ok(()) };
    if u == unit(&g) {
        return Ok(());
    }
    g.c("setUnit", &[u.into()])?;
    let _ = local_set(STORAGE, u);
    custom("cnc-unit-changed", &u.into());
    // Meldungen und Listen mit Maßen neu beschriften (gleicher Weg wie beim Sprachwechsel) und neu zeichnen
    custom("cnc-language-changed", &g.c("currentLanguage", &[])?);
    if let Ok(e) = Event::new("cnc-redraw") {
        let _ = win().dispatch_event(&e);
    }
    Ok(())
}

fn listen(target: &web_sys::EventTarget, ev: &str, f: impl Fn(Event) + 'static) {
    let c = Closure::<dyn Fn(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, c.as_ref().unchecked_ref());
    c.forget();
}

/// Knopf oben rechts: zeigt die Einheit, Klick schaltet um
#[wasm_bindgen]
pub fn unit_button_init(btn: Option<Element>) {
    let (Some(btn), Some(g)) = (btn, host()) else { return };
    let show = {
        let (btn, g) = (btn.clone(), g.clone());
        move || {
            let u = unit(&g);
            btn.set_text_content(Some(&u));
            let tip = g.t(if u == "in" { "unit.tipIn" } else { "unit.tipMm" }).map(|v| jstr(&v)).unwrap_or_default();
            let _ = btn.set_attribute("data-tip", &tip);
            let doc = win().document().unwrap();
            if let Ok(list) = doc.query_selector_all("select.unit-select") {
                for i in 0..list.length() {
                    if let Some(s) = list.item(i).and_then(|n| n.dyn_into::<HtmlSelectElement>().ok()) {
                        s.set_value(&u);
                    }
                }
            }
        }
    };
    show();
    {
        let g = g.clone();
        listen(&btn, "click", move |_| {
            let _ = unit_choose(if unit(&g) == "in" { "mm" } else { "in" });
        });
    }
    let show = std::rc::Rc::new(show);
    let s1 = show.clone();
    listen(&win(), "cnc-unit-changed", move |_| s1());
    let s2 = show.clone();
    listen(&win(), "cnc-language-changed", move |_| s2());
    // Auswahl in den Einstellungen (Abschnitt „Arbeitsfläche“)
    listen(&win().document().unwrap(), "change", |e| {
        if let Some(s) = e.target().and_then(|t| t.dyn_into::<HtmlSelectElement>().ok()) {
            if s.class_list().contains("unit-select") {
                let _ = unit_choose(if s.value() == "in" { "in" } else { "mm" });
            }
        }
    });
}
