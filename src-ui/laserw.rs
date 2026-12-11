//! LASER-BEDIENUNG RECHTS ALS RUST-TEIL (Schalter „Rust“) – wie `initLaserPanel` in `src/ui/laserPanel.ts`:
//! Umschalter Fräse / Laser / Plasma, Klicks in der Ebenen-Liste (Klick = Ebene zuweisen bzw. Standard,
//! Doppelklick/✎ = bearbeiten, ▲▼ = Reihenfolge, ＋ = neue Ebene) und die Laser-Einstellungen (S-Max, dynamisch,
//! geschnittene Stellen meiden, Reihenfolge). Die Ebenen selbst (laserLayers.ts: Dialog, Grenzen, Speichern) und das
//! Zeichnen der Liste (refreshLaserPanel) ruft es über den host.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::Element;

const LAYERS_CHANGED: &str = "cnc-laser-layers-changed";
const MODE_CHANGED: &str = "cnc-machine-mode-changed";
const LANG: &str = "cnc-language-changed";
/// Doppelklick: zweiter Klick auf dieselbe Zeile innerhalb dieser Zeit (ms)
const DOUBLE_MS: f64 = 450.0;
const CHECKS: [(&str, &str); 4] = [
    ("laser-dynamic", "dynamic"),
    ("laser-avoid", "avoidCut"),
    ("laser-order", "optimizeOrder"),
    ("laser-share", "shareCuts"),
];

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
/// `o[k]` wie in JS – auch bei Text und Zahlen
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
/// `String(v)` wie in JS
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn obj(k: &str, v: JsValue) -> JsValue {
    let o = Object::new();
    let _ = Reflect::set(&o, &k.into(), &v);
    o.into()
}

struct Host(JsValue);

impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        let Ok(f) = get(&self.0, name).dyn_into::<Function>() else {
            return JsValue::UNDEFINED;
        };
        let a = Array::new();
        for x in args {
            a.push(x);
        }
        Reflect::apply(&f, &self.0, &a).unwrap_or(JsValue::UNDEFINED)
    }
    fn s(&self) -> JsValue {
        get(&self.0, "settings")
    }
    fn refresh(&self) {
        self.call("refresh", &[true.into()]);
    }
    fn redraw(&self) {
        self.call("redraw", &[]);
    }
    fn selected(&self) -> Array {
        self.call("selected", &[]).dyn_into().unwrap_or_default()
    }
}

/// Ebene bearbeiten; danach Liste neu und Zeichnung neu
fn edit(h: &Rc<Host>, layer: &JsValue) {
    let h2 = h.clone();
    let done = Closure::<dyn FnMut()>::new(move || {
        h2.refresh();
        h2.redraw();
    })
    .into_js_value();
    h.call("openLayerDialog", &[layer.clone(), done]);
}

/// Umschalter: aktive Taste passend zur Maschinenart
fn sync_switch(h: &Host) {
    let m = jstr(&h.call("mode", &[]));
    if let Ok(list) = doc().query_selector_all(".ms-btn") {
        for i in 0..list.length() {
            if let Some(b) = list.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let _ = b
                    .class_list()
                    .toggle_with_force("active", b.get_attribute("data-mode").as_deref() == Some(m.as_str()));
            }
        }
    }
}

/// Laser-Bedienung verdrahten. host = { t, mode(), setMode(m), getLayer(id), openLayerDialog(l, done), moveLayer(id, d),
/// setActiveLayer(id), settings, set(p), selected(), refresh(force), redraw() }
#[wasm_bindgen]
pub fn laser_panel_init(host: JsValue) {
    let h = Rc::new(Host(host));
    // ---- Umschalter ----
    if let Ok(list) = doc().query_selector_all(".ms-btn") {
        for i in 0..list.length() {
            if let Some(b) = list.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let (h, b2) = (h.clone(), b.clone());
                on(&b, "click", move |_: web_sys::MouseEvent| {
                    let m = b2.get_attribute("data-mode").map(JsValue::from).unwrap_or(JsValue::UNDEFINED);
                    h.call("setMode", &[m]);
                });
            }
        }
    }
    {
        let h = h.clone();
        on(&win(), MODE_CHANGED, move |_: web_sys::Event| {
            sync_switch(&h);
            h.refresh();
            h.redraw();
        });
    }
    sync_switch(&h);

    // ---- Ebenen-Liste ----
    // Doppelklick selbst erkennen: nach dem ersten Klick wird die Liste neu aufgebaut, dann käme „dblclick“ nicht mehr an
    if let Some(list) = doc().get_element_by_id("laser-layer-list") {
        let h = h.clone();
        let last: Rc<RefCell<(String, f64)>> = Rc::new(RefCell::new((String::new(), 0.0)));
        on(&list, "click", move |e: web_sys::MouseEvent| {
            let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(row) = target.closest("[data-layer-id]").ok().flatten() else {
                return;
            };
            let id = row.get_attribute("data-layer-id").unwrap_or_default();
            let layer = h.call("getLayer", &[id.as_str().into()]);
            if !layer.is_truthy() {
                return;
            }
            let act = target
                .closest("[data-act]")
                .ok()
                .flatten()
                .and_then(|a| a.get_attribute("data-act"));
            match act.as_deref() {
                Some("edit") => return edit(&h, &layer),
                Some("up") => {
                    h.call("moveLayer", &[id.as_str().into(), (-1).into()]);
                    return;
                }
                Some("down") => {
                    h.call("moveLayer", &[id.as_str().into(), 1.into()]);
                    return;
                }
                _ => {}
            }
            let now = win().performance().map(|p| p.now()).unwrap_or(0.0);
            {
                let mut l = last.borrow_mut();
                if l.0 == id && now - l.1 < DOUBLE_MS {
                    *l = (String::new(), 0.0);
                    drop(l);
                    return edit(&h, &layer);
                }
                *l = (id.clone(), now);
            }
            // Zeile angeklickt: zuordnen
            let shapes = h.selected();
            if shapes.length() > 0 {
                for s in shapes.iter() {
                    let _ = Reflect::set(&s, &"laserLayerId".into(), &id.as_str().into());
                }
            } else {
                h.call("setActiveLayer", &[id.as_str().into()]);
            }
            h.refresh();
            h.redraw();
        });
    }
    if let Some(b) = doc().get_element_by_id("laser-layer-new") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let h2 = h.clone();
            let done = Closure::<dyn FnMut(JsValue)>::new(move |layer: JsValue| {
                if !layer.is_truthy() {
                    return;
                }
                let shapes = h2.selected();
                for s in shapes.iter() {
                    let _ = Reflect::set(&s, &"laserLayerId".into(), &get(&layer, "id"));
                }
                h2.refresh();
                h2.redraw();
            })
            .into_js_value();
            h.call("openLayerDialog", &[JsValue::NULL, done]);
        });
    }

    // ---- Laser-Einstellungen ----
    let smax = doc().get_element_by_id("laser-smax");
    let smax_text = |h: &Host| jstr(&get(&h.s(), "sMax"));
    if let Some(el) = smax.clone() {
        let _ = Reflect::set(&el, &"value".into(), &smax_text(&h).into());
        let (h, el2) = (h.clone(), el.clone());
        on(&el, "change", move |_: web_sys::Event| {
            let v = js_sys::parse_float(&jstr(&get(&el2, "value")));
            h.call("set", &[obj("sMax", v.into())]);
            let _ = Reflect::set(&el2, &"value".into(), &smax_text(&h).into());
        });
    }
    for (id, key) in CHECKS {
        if let Some(el) = doc().get_element_by_id(id) {
            let _ = Reflect::set(&el, &"checked".into(), &get(&h.s(), key));
            let (h, el2) = (h.clone(), el.clone());
            on(&el, "change", move |_: web_sys::Event| {
                h.call("set", &[obj(key, get(&el2, "checked"))]);
            });
        }
    }

    // Einstellungen von woanders geändert (Bibliothek, Import): Felder nachziehen
    {
        let h = h.clone();
        on(&win(), LAYERS_CHANGED, move |_: web_sys::Event| {
            if let Some(el) = smax.as_ref() {
                if doc().active_element().as_ref() != Some(el) {
                    let _ = Reflect::set(el, &"value".into(), &smax_text(&h).into());
                }
            }
            for (id, key) in CHECKS {
                if let Some(el) = doc().get_element_by_id(id) {
                    let _ = Reflect::set(&el, &"checked".into(), &get(&h.s(), key));
                }
            }
            h.refresh();
        });
    }
    {
        let h = h.clone();
        on(&win(), LANG, move |_: web_sys::Event| h.refresh());
    }
    h.refresh();
}
