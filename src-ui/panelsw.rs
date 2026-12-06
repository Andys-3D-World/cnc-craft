//! KLEINE ABSCHNITTE ALS RUST-TEILE (Schalter „Rust“):
//! - linke Werkzeugleiste (Abkürzungen data-click) und Leiste über der Zeichenfläche (Eckenradius/Ecken nur beim passenden
//!   Werkzeug) – wie `renderCamPanel` / `renderEditorToolbar` in `src/ui/camPanel.ts`
//! - Drehbank rechts (Übersicht, „Fenster öffnen“, „Auswahl übernehmen“) – wie `initLathePanel` in `src/ui/lathePanel.ts`
//! - Koordinatensystem G54–G59 (Auswahl sperren/zeigen) – wie `initWcsPanel` in `src/ui/wcsPanel.ts`
//! Alles, was an die Maschine geht (Nullpunkt G10, Koordinatensystem wechseln), bleibt in TS und wird nur über den host gerufen.
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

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
fn vars(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}
fn fixed(x: f64, d: u8) -> String {
    js_sys::Number::from(x).to_fixed(d).map(String::from).unwrap_or_default()
}
fn each(root: &Element, sel: &str, mut f: impl FnMut(HtmlElement)) {
    if let Ok(list) = root.query_selector_all(sel) {
        for i in 0..list.length() {
            if let Some(e) = list.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                f(e);
            }
        }
    }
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
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), vars(v)]))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
}

// ---------------------------------------------------------------- linke Leiste / Leiste über der Zeichenfläche

/// Linke Werkzeugleiste: Abkürzungen zu den Knöpfen rechts – gleiche Funktion
#[wasm_bindgen]
pub fn left_bar_wire(container: Element) {
    each(&container, "[data-click]", |b| {
        let b2 = b.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            if let Some(id) = b2.get_attribute("data-click") {
                if let Some(t) = doc().get_element_by_id(&id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
                    t.click();
                }
            }
        });
    });
}

/// Leiste über der Zeichenfläche: Eckenradius / Anzahl Ecken nur zeigen, solange Rechteck bzw. Vieleck gewählt ist
#[wasm_bindgen]
pub fn editor_bar_wire(container: Element) {
    let show = Rc::new(move |c: &Element, name: &str| {
        each(c, ".tb-opt-tool", |el| {
            let _ = el.style().set_property(
                "display",
                if el.get_attribute("data-for").as_deref() == Some(name) {
                    ""
                } else {
                    "none"
                },
            );
        });
    });
    let (c, s) = (container.clone(), show.clone());
    on(&win(), "cnc-tool-changed", move |e: web_sys::CustomEvent| s(&c, &jstr(&e.detail())));
    show(&container, "select");
}

// ---------------------------------------------------------------- Drehbank

fn lathe_refresh(h: &Host) {
    let Some(info) = doc().get_element_by_id("lathe-info") else {
        return;
    };
    if !h.call("isLathe", &[]).is_truthy() {
        return;
    }
    let s = get(&h.0, "settings");
    let profile: Array = get(&s, "profile").dyn_into().unwrap_or_default();
    let shapes: Array = get(&h.call("state", &[]), "shapes").dyn_into().unwrap_or_default();
    let own = shapes.iter().filter(|x| profile.includes(&get(x, "id"), 0)).count();
    let job = get(&s, "job");
    let ops: Array = get(&job, "ops").dyn_into().unwrap_or_default();
    let on_count = ops.iter().filter(|o| get(o, "on").is_truthy()).count();
    let first = h.tv("lathe.info", &[("d", get(&job, "stockD")), ("n", (on_count as f64).into())]);
    let second = if own > 0 {
        h.tv("lathe.infoOwn", &[("n", (own as f64).into())])
    } else {
        jstr(&h.call("t", &["lathe.infoAll".into()]))
    };
    info.set_text_content(Some(&format!("{first}\n{second}")));
}

/// Drehbank rechts verdrahten. host = { t, log, redraw, state(), isLathe(), settings, open(done), save(), plan(shapes),
/// issues(plan), zero(axis), modeEvent }
#[wasm_bindgen]
pub fn lathe_panel_init(host: JsValue) {
    let h = Rc::new(Host(host));
    if let Some(b) = doc().get_element_by_id("lathe-open") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let h2 = h.clone();
            let done = Closure::<dyn FnMut()>::new(move || {
                lathe_refresh(&h2);
                h2.call("redraw", &[]);
            })
            .into_js_value();
            h.call("open", &[done]);
        });
    }
    if let Some(b) = doc().get_element_by_id("lathe-take") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let st = h.call("state", &[]);
            let ids: Array = get(&st, "selectedShapeIds")
                .dyn_into::<Array>()
                .map(|a| a.slice(0, a.length()))
                .unwrap_or_default();
            let _ = Reflect::set(&get(&h.0, "settings"), &"profile".into(), &ids);
            h.call("save", &[]);
            let p = h.call("plan", &[get(&st, "shapes")]);
            let m = h.call("issues", &[p.clone()]);
            if ids.length() > 0 {
                let l = fixed(get(&p, "partLen").as_f64().unwrap_or(f64::NAN), 1);
                h.log(&h.tv("lathe.taken", &[("n", (ids.length() as f64).into()), ("l", l.into())]));
            } else {
                h.log(&jstr(&h.call("t", &["lathe.infoAll".into()])));
            }
            let hard: Array = get(&m, "hard").dyn_into().unwrap_or_default();
            let warn = jstr(&h.call("t", &["log.warning".into()]));
            for x in hard.slice(0, 2).iter() {
                h.log(&format!("{warn} {}", jstr(&x)));
            }
            lathe_refresh(&h);
            h.call("redraw", &[]);
        });
    }
    // Nullpunkt: setzt nur den Wert der jetzigen Stelle, es fährt nichts – Prüfen und Senden bleiben in TS
    for (id, axis) in [("lathe-zx-set", "X"), ("lathe-zz-set", "Z")] {
        if let Some(b) = doc().get_element_by_id(id) {
            let h = h.clone();
            on(&b, "click", move |_: web_sys::MouseEvent| {
                h.call("zero", &[axis.into()]);
            });
        }
    }
    for ev in [jstr(&get(&h.0, "modeEvent")), "cnc-lathe-changed".to_string()] {
        let h = h.clone();
        on(&win(), &ev, move |_: web_sys::Event| lathe_refresh(&h));
    }
    let h2 = h.clone();
    let tick = Closure::<dyn FnMut()>::new(move || {
        if h2.call("isLathe", &[]).is_truthy() && !doc().hidden() {
            lathe_refresh(&h2);
        }
    })
    .into_js_value();
    let _ = win().set_interval_with_callback_and_timeout_and_arguments_0(tick.unchecked_ref(), 1500);
    lathe_refresh(&h);
}

// ---------------------------------------------------------------- Koordinatensystem

/// Auswahl G54–G59 und „Nullpunkt hier“ verdrahten. host = { machine, locked(), select(w) → Promise, zero(), event }
#[wasm_bindgen]
pub fn wcs_panel_init(host: JsValue) {
    let (Some(sel), Some(zero)) = (doc().get_element_by_id("m-wcs-sel"), doc().get_element_by_id("m-wcs-zero")) else {
        return;
    };
    let h = Rc::new(Host(host));
    let shown = |h: &Host| {
        let m = get(&h.0, "machine");
        if get(&m, "connected").is_truthy() {
            get(&m, "wcs")
        } else {
            "".into()
        }
    };
    let update = {
        let (h, sel, zero) = (h.clone(), sel.clone(), zero.clone());
        Rc::new(move || {
            let locked = h.call("locked", &[]).is_truthy();
            let _ = Reflect::set(&sel, &"disabled".into(), &locked.into());
            let _ = Reflect::set(&zero, &"disabled".into(), &locked.into());
            if doc().active_element().as_ref() != Some(&sel) || locked {
                let _ = Reflect::set(&sel, &"value".into(), &shown(&h));
            }
        })
    };
    {
        let (h, sel2) = (h.clone(), sel.clone());
        on(&sel, "change", move |_: web_sys::Event| {
            let (h, sel) = (h.clone(), sel2.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let w = get(&sel, "value");
                if w.is_truthy() {
                    if let Ok(p) = h.call("select", &[w]).dyn_into::<Promise>() {
                        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
                    }
                }
                let _ = Reflect::set(&sel, &"value".into(), &get(&get(&h.0, "machine"), "wcs"));
                if let Some(e) = sel.dyn_ref::<HtmlElement>() {
                    let _ = e.blur();
                }
            });
        });
    }
    {
        let h = h.clone();
        on(&zero, "click", move |_: web_sys::MouseEvent| {
            if h.call("locked", &[]).is_truthy() {
                return;
            }
            h.call("zero", &[]);
        });
    }
    let u = update.clone();
    on(&win(), &jstr(&get(&h.0, "event")), move |_: web_sys::Event| u());
    update();
}
