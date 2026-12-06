//! PLOTTER-EINSTELLUNGEN ALS RUST-TEIL (Schalter „Rust“) – wie der Einstellungs-Teil von `initPlotterPanel` in
//! `src/ui/plotterPanel.ts`: Felder füllen und lesen, passende Zeilen zeigen, „nur Auswahl“, Stift der Auswahl,
//! Schneideplotter blendet Maschinen-Reiter aus, Maschinen-Profil setzt Schneiden/Stift. Rechnen, Vorschau und Speichern
//! (plotter.rs über plotterJob.ts) ruft es über den host. Das Senden an den Plotter (bewegt die Maschine) bleibt in TS.
use crate::jsmath::js_round;
use js_sys::{Array, Function, Object, Reflect};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement};

const PLOTTER_CHANGED: &str = "cnc-plotter-changed";
const MODE_CHANGED: &str = "cnc-machine-mode-changed";
const ONLY_SEL_KEY: &str = "cnc_craft_plotter_only_sel";
/// Felder, deren Änderung die Einstellung neu liest
const IDS: [&str; 21] = [
    "plt-kind",
    "plt-format",
    "plt-speed",
    "plt-knife",
    "plt-overcut",
    "plt-swivel",
    "plt-inner",
    "plt-optimize",
    "plt-join",
    "plt-mirror",
    "plt-swap",
    "plt-origin",
    "plt-turn",
    "plt-travel",
    "plt-penmode",
    "plt-zup",
    "plt-zdown",
    "plt-zfeed",
    "plt-upcmd",
    "plt-downcmd",
    "plt-dwell",
];

fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id<T: JsCast>(id: &str) -> Option<T> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into::<T>().ok())
}
fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
/// `String(v)` wie in JS
fn jstr(v: &JsValue) -> String {
    if let Some(s) = v.as_string() {
        return s;
    }
    let f: Function = Reflect::get(&js_sys::global(), &"String".into()).unwrap().unchecked_into();
    f.call1(&JsValue::NULL, v).ok().and_then(|s| s.as_string()).unwrap_or_default()
}

/// `Number(v)` wie in JS
fn js_number(v: &JsValue) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"Number".into()).unwrap().unchecked_into();
    f.call1(&JsValue::NULL, v).ok().and_then(|n| n.as_f64()).unwrap_or(f64::NAN)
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
        self.call("settings", &[])
    }
    fn plotter(&self) -> bool {
        self.call("isPlotter", &[]).is_truthy()
    }
}

/// Felder aus der Einstellung füllen und die passenden Zeilen zeigen
fn fill(h: &Host) {
    let s = h.s();
    let active = doc().active_element();
    let set = |id: &str, k: &str| {
        // <select> und <input>: beide haben value
        if let Some(e) = doc().get_element_by_id(id) {
            if active.as_ref() != Some(&e) {
                let _ = Reflect::set(&e, &"value".into(), &jstr(&get(&s, k)).into());
            }
        }
    };
    let bx = |id: &str, v: bool| {
        if let Some(e) = by_id::<HtmlInputElement>(id) {
            e.set_checked(v);
        }
    };
    set("plt-kind", "kind");
    set("plt-format", "format");
    set("plt-speed", "speed");
    set("plt-knife", "knifeOffset");
    set("plt-overcut", "overcut");
    set("plt-swivel", "swivelAngle");
    for (id, k) in [
        ("plt-inner", "innerFirst"),
        ("plt-optimize", "optimize"),
        ("plt-join", "join"),
        ("plt-mirror", "mirror"),
        ("plt-swap", "swapXy"),
        ("plt-origin", "toOrigin"),
        ("plt-turn", "turn"),
    ] {
        bx(id, get(&s, k).is_truthy());
    }
    bx("plt-onlysel", h.call("onlySel", &[]).is_truthy());
    set("plt-travel", "travelSpeed");
    set("plt-penmode", "penMode");
    set("plt-zup", "zUp");
    set("plt-zdown", "zDown");
    set("plt-zfeed", "zFeed");
    set("plt-upcmd", "upCmd");
    set("plt-downcmd", "downCmd");
    set("plt-dwell", "dwell");
    let is = |k: &str, v: &str| get(&s, k).as_string().as_deref() == Some(v);
    let show = |sel: &str, on: bool| {
        if let Ok(list) = doc().query_selector_all(sel) {
            for i in 0..list.length() {
                if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                    let _ = e.style().set_property("display", if on { "" } else { "none" });
                }
            }
        }
    };
    show(".plt-cut", is("kind", "cut"));
    show(".plt-gcode", is("format", "gcode"));
    show(".plt-z", is("penMode", "z"));
    show(".plt-cmd", is("penMode", "cmd"));
    show("#plt-pen-sec", is("kind", "pen"));
    show(".plt-send", is("format", "hpgl"));
    if let Some(save) = by_id::<HtmlElement>("plt-save") {
        let key = if is("format", "gcode") { "plt.saveGcode" } else { "plt.save" };
        save.set_text_content(Some(&format!("💾 {}", jstr(&h.call("t", &[key.into()])))));
    }
}

/// Felder lesen (wie read() in plotterPanel.ts, gleiche Reihenfolge der Schlüssel)
fn read() -> Object {
    let v = |id: &str| doc().get_element_by_id(id).map(|e| jstr(&get(&e, "value"))).unwrap_or_default();
    let n = |id: &str| JsValue::from_f64(js_sys::parse_float(&v(id).replacen(',', ".", 1)));
    let b = |id: &str| JsValue::from_bool(by_id::<HtmlInputElement>(id).is_some_and(|e| e.checked()));
    let o = Object::new();
    let put = |k: &str, x: JsValue| {
        let _ = Reflect::set(&o, &k.into(), &x);
    };
    put("kind", v("plt-kind").into());
    put("format", v("plt-format").into());
    put("speed", n("plt-speed"));
    put("knifeOffset", n("plt-knife"));
    put("overcut", n("plt-overcut"));
    put("swivelAngle", n("plt-swivel"));
    put("innerFirst", b("plt-inner"));
    put("optimize", b("plt-optimize"));
    put("join", b("plt-join"));
    put("mirror", b("plt-mirror"));
    put("swapXy", b("plt-swap"));
    put("toOrigin", b("plt-origin"));
    put("turn", b("plt-turn"));
    put("travelSpeed", n("plt-travel"));
    put("penMode", v("plt-penmode").into());
    put("zUp", n("plt-zup"));
    put("zDown", n("plt-zdown"));
    put("zFeed", n("plt-zfeed"));
    put("upCmd", v("plt-upcmd").into());
    put("downCmd", v("plt-downcmd").into());
    put("dwell", n("plt-dwell"));
    o
}

/// Schneideplotter (HPGL): was nur eine GRBL-Maschine / G-Code braucht, ausblenden
fn sync_cut(h: &Host) {
    let cut = h.plotter() && get(&h.s(), "format").as_string().as_deref() == Some("hpgl");
    let _ = doc().body().unwrap().class_list().toggle_with_force("plotter-cut", cut);
    if !cut {
        return;
    }
    // ein ausgeblendeter Reiter darf nicht offen bleiben
    let click = |sel: &str| {
        if let Some(e) = doc()
            .query_selector(sel)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            e.click();
        }
    };
    if doc()
        .query_selector(".rp-tab.active[data-rp=\"rp-machine\"]")
        .ok()
        .flatten()
        .is_some()
    {
        click(".rp-tab[data-rp=\"rp-cam\"]");
    }
    if doc()
        .query_selector(".tab-navigation .active[data-tab=\"tab-sim\"]")
        .ok()
        .flatten()
        .is_some()
    {
        click(".tab-navigation [data-tab=\"tab-cam\"]");
    }
}

/// Verdrahten. host: {settings() (plotterSettings), set(p) (setPlotterSettings), t(key), isPlotter(), profiles (PROFILES),
/// onlySel(), setOnlySel(b), clear(redraw) (alte Vorschau weg), calc(), save(), selected(), redraw(), inApp(), showResult(lines)}
#[wasm_bindgen]
pub fn plotter_panel_init(host: JsValue) -> Result<(), JsValue> {
    let h = Rc::new(Host(host));
    fill(&h);
    for id in IDS {
        let Some(e) = doc().get_element_by_id(id) else { continue };
        let h = h.clone();
        on(&e, "change", move |_: web_sys::Event| {
            h.call("set", &[read().into()]);
            // eine alte Vorschau zeigte den falschen Weg
            h.call("clear", &[true.into()]);
        });
    }
    let win = web_sys::window().unwrap();
    {
        let h = h.clone();
        on(&win, PLOTTER_CHANGED, move |_: web_sys::Event| fill(&h));
    }
    for ev in [PLOTTER_CHANGED, MODE_CHANGED] {
        let h = h.clone();
        on(&win, ev, move |_: web_sys::Event| sync_cut(&h));
    }
    sync_cut(&h);
    // ein Plotter-Profil aus dem Maschinen-Assistenten setzt Schneideplotter (HPGL) oder Stiftplotter (G-Code)
    {
        let h = h.clone();
        on(&win, "cnc-machine-profile-changed", move |e: web_sys::CustomEvent| {
            let d = e.detail();
            let id = if d.is_object() { get(&d, "id") } else { JsValue::UNDEFINED };
            let profiles: Array = get(&h.0, "profiles").dyn_into().unwrap_or_default();
            let Some(p) = profiles.iter().find(|x| get(x, "id") == id) else {
                return;
            };
            let pl = get(&p, "plotter");
            if get(&p, "kind").as_string().as_deref() == Some("plotter") && pl.is_truthy() {
                let o = Object::new();
                let _ = Reflect::set(&o, &"kind".into(), &get(&pl, "kind"));
                let _ = Reflect::set(&o, &"format".into(), &get(&pl, "format"));
                h.call("set", &[o.into()]);
            }
        });
    }
    if let Some(e) = by_id::<HtmlInputElement>("plt-onlysel") {
        let (h, e2) = (h.clone(), e.clone());
        on(&e, "change", move |_: web_sys::Event| {
            let on = e2.checked();
            h.call("setOnlySel", &[on.into()]);
            if let Some(s) = web_sys::window().unwrap().local_storage().ok().flatten() {
                let _ = s.set_item(ONLY_SEL_KEY, if on { "1" } else { "0" });
            }
            h.call("clear", &[true.into()]);
        });
    }
    for (id, f) in [("plt-preview", "calc"), ("plt-save", "save")] {
        let Some(e) = doc().get_element_by_id(id) else { continue };
        let h = h.clone();
        on(&e, "click", move |_: web_sys::MouseEvent| {
            h.call(f, &[]);
        });
    }
    if let Some(e) = doc().get_element_by_id("plt-pen") {
        let (h, e2) = (h.clone(), e.clone());
        on(&e, "change", move |_: web_sys::Event| {
            let n = js_round(js_number(&get(&e2, "value")));
            let sel: Array = h.call("selected", &[]).dyn_into().unwrap_or_default();
            for s in sel.iter() {
                let _ = Reflect::set(&s, &"plotPen".into(), &n.into());
            }
            h.call("clear", &[false.into()]);
            h.call("redraw", &[]);
        });
    }
    {
        let h = h.clone();
        on(&win, MODE_CHANGED, move |_: web_sys::Event| {
            if !h.plotter() {
                h.call("clear", &[false.into()]);
            }
            fill(&h);
        });
    }
    if !h.call("inApp", &[]).is_truthy() {
        let lines = Array::of1(&h.call("t", &["plt.onlyApp".into()]));
        h.call("showResult", &[lines.into()]);
    }
    Ok(())
}
