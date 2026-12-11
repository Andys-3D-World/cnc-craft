//! PLASMA-BEDIENUNG RECHTS ALS RUST-TEIL (Schalter „Rust“) – wie `initPlasmaPanel` in `src/ui/plasmaPanel.ts`:
//! Klicks in der Schnitt-Liste (Klick = Schnitt zuweisen bzw. Standard, Doppelklick/✎ = bearbeiten, ▲▼ = Reihenfolge, ＋),
//! Maschinen-Einstellungen (Zahlen, Haken, THC-Art und -Ausgang), Bearbeitung der gewählten Formen, Einstiche seit dem
//! Düsenwechsel (zählen nach einem Job, Grenze, zurücksetzen). Die Schnitte selbst (plasmaCuts.ts: Dialog, Liste zeichnen),
//! die Einstellungs-Grenzen (setPlasmaSettings) und das Zählen der Zündungen (Rust-Regeln) ruft es über den host.
use js_sys::{Array, Function, Object, Reflect};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement};

const PLASMA_CHANGED: &str = "cnc-plasma-changed";
const PIERCES_CHANGED: &str = "cnc-plasma-pierces";
const MODE_CHANGED: &str = "cnc-machine-mode-changed";
const LANG: &str = "cnc-language-changed";
/// Doppelklick: zweiter Klick auf dieselbe Zeile innerhalb dieser Zeit (ms)
const DOUBLE_MS: f64 = 450.0;
const NUMS: [(&str, &str); 10] = [
    ("plasma-safez", "safeZ"),
    ("plasma-probe-offset", "probeOffset"),
    ("plasma-probe-dist", "probeDist"),
    ("plasma-overcut", "overcut"),
    ("plasma-probe-skip", "probeSkip"),
    ("plasma-antidive", "antiDive"),
    ("plasma-smallhole", "smallHole"),
    ("plasma-holespeed", "holeSpeed"),
    ("plasma-spotmax", "spotMax"),
    ("plasma-spottime", "spotTime"),
];
const CHECKS: [(&str, &str); 6] = [
    ("plasma-spread", "spread"),
    ("plasma-usez", "useZ"),
    ("plasma-probe", "probe"),
    ("plasma-avoid", "avoidCut"),
    ("plasma-order", "optimizeOrder"),
    ("plasma-share", "shareCuts"),
];

fn win() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn doc() -> web_sys::Document {
    win().document().unwrap()
}
fn by_id<T: JsCast>(id: &str) -> Option<T> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into::<T>().ok())
}
/// `o[k]` wie in JS – auch bei Text und Zahlen (`"x".length`), die Reflect.get ablehnt
fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    // Object(o): Text/Zahl in ein Objekt packen (Object::from wäre nur ein Umtaufen)
    let target = if o.is_object() || o.is_function() {
        o.clone()
    } else {
        let f: Function = Reflect::get(&js_sys::global(), &"Object".into()).unwrap().unchecked_into();
        f.call1(&JsValue::NULL, o).unwrap_or(JsValue::UNDEFINED)
    };
    Reflect::get(&target, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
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
/// `Number(v)` wie in JS
fn jnum(v: &JsValue) -> f64 {
    global_fn("Number")
        .call1(&JsValue::NULL, v)
        .ok()
        .and_then(|n| n.as_f64())
        .unwrap_or(f64::NAN)
}
fn obj(k: &str, v: JsValue) -> JsValue {
    let o = Object::new();
    let _ = Reflect::set(&o, &k.into(), &v);
    o.into()
}
fn is_active(e: &Element) -> bool {
    doc().active_element().as_ref() == Some(e)
}
fn set_value(e: &Element, v: &str) {
    let _ = Reflect::set(e, &"value".into(), &v.into());
}
fn value(e: &Element) -> String {
    jstr(&get(e, "value"))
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
    fn tv(&self, key: &str, vars: &[(&str, JsValue)]) -> String {
        let o = Object::new();
        for (k, v) in vars {
            let _ = Reflect::set(&o, &(*k).into(), v);
        }
        jstr(&self.call("t", &[key.into(), o.into()]))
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

/// THC-Zeilen passend zur gewählten Art ein-/ausblenden und Hinweis setzen
fn sync_thc(h: &Host) {
    let s = h.s();
    let m = jstr(&get(&s, "thc"));
    for (sel, want) in [(".thc-ext", "external"), (".thc-hal", "grblhal")] {
        if let Ok(list) = doc().query_selector_all(sel) {
            for i in 0..list.length() {
                if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                    let _ = e.style().set_property("display", if m == want { "" } else { "none" });
                }
            }
        }
    }
    if let Some(e) = by_id::<HtmlElement>("thc-hint") {
        e.set_text_content(Some(&h.tv(&format!("thc.hint.{m}"), &[("out", get(&s, "thcOut"))])));
    }
    if let Ok(ev) = web_sys::CustomEvent::new("cnc-thc-changed") {
        let _ = win().dispatch_event(&ev);
    }
}

/// Felder der Z-Achse und des Abtastens nur mit Z-Achse (Abtast-Werte nur mit Abtasten)
fn sync_enabled(h: &Host) {
    let s = h.s();
    let z = get(&s, "useZ").is_truthy();
    let probe = get(&s, "probe").is_truthy();
    for id in [
        "plasma-safez",
        "plasma-probe",
        "plasma-probe-offset",
        "plasma-probe-dist",
        "plasma-probe-skip",
    ] {
        if let Some(e) = by_id::<HtmlInputElement>(id) {
            e.set_disabled(!z || (id.starts_with("plasma-probe-") && !probe));
        }
    }
}

/// Einstellungen von woanders geändert (Bibliothek, Import): Felder nachziehen
fn sync_fields(h: &Host) {
    let s = h.s();
    for (id, key) in NUMS.iter().chain([("plasma-thc", "thc"), ("plasma-thc-out", "thcOut")].iter()) {
        if let Some(e) = doc().get_element_by_id(id) {
            if !is_active(&e) {
                set_value(&e, &jstr(&get(&s, key)));
            }
        }
    }
    for (id, key) in [
        ("plasma-usez", "useZ"),
        ("plasma-probe", "probe"),
        ("plasma-avoid", "avoidCut"),
        ("plasma-order", "optimizeOrder"),
        ("plasma-share", "shareCuts"),
        ("plasma-spread", "spread"),
    ] {
        if let Some(e) = by_id::<HtmlInputElement>(id) {
            e.set_checked(get(&s, key).is_truthy());
        }
    }
    sync_enabled(h);
    sync_thc(h);
}

/// Einstiche seit dem Düsenwechsel zeigen
fn show_pierces(h: &Host) {
    let p = h.call("loadPierces", &[]);
    let (count, limit) = (get(&p, "count"), get(&p, "limit"));
    if let Some(c) = by_id::<HtmlElement>("pierce-count") {
        c.set_text_content(Some(&jstr(&count)));
        let (n, l) = (jnum(&count), jnum(&limit));
        let _ = c
            .style()
            .set_property("color", if l > 0.0 && n >= l { "var(--color-warning)" } else { "" });
    }
    if let Some(l) = doc().get_element_by_id("pierce-limit") {
        if !is_active(&l) {
            set_value(&l, &jstr(&limit));
        }
    }
}

/// Schnitt bearbeiten (Dialog aus plasmaCuts.ts)
fn edit(h: &Rc<Host>, id: &str) {
    let cut = h.call("getCut", &[id.into()]);
    if !cut.is_truthy() {
        return;
    }
    let h2 = h.clone();
    let done = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
        h2.refresh();
        h2.redraw();
    })
    .into_js_value();
    h.call("openCutDialog", &[cut, done]);
}

/// Verdrahten. host: {settings (plasmaSettings), set(p) (setPlasmaSettings), t(key, vars?), log(s), redraw(), refresh(force)
/// (refreshPlasmaPanel), selected(), getCut(id), openCutDialog(cut|null, done), moveCut(id, dir), setActiveCut(id), ops
/// (PLASMA_OPS), checkpoint(), loadPierces(), addPierces(n), resetPierces(), setPierceLimit(n), countPierces(lines, from, to, most)}
#[wasm_bindgen]
pub fn plasma_panel_init(host: JsValue) -> Result<(), JsValue> {
    let h = Rc::new(Host(host));
    // ---- Schnitt-Liste ----
    if let Some(list) = doc().get_element_by_id("plasma-cut-list") {
        let h = h.clone();
        let last_id: Rc<std::cell::RefCell<(String, f64)>> = Rc::new(std::cell::RefCell::new((String::new(), 0.0)));
        on(&list, "click", move |e: web_sys::MouseEvent| {
            let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(row) = target.closest("[data-cut-id]").ok().flatten() else {
                return;
            };
            let id = row.get_attribute("data-cut-id").unwrap_or_default();
            let act = target
                .closest("[data-act]")
                .ok()
                .flatten()
                .and_then(|a| a.get_attribute("data-act"));
            match act.as_deref() {
                Some("edit") => return edit(&h, &id),
                Some("up") => {
                    h.call("moveCut", &[id.as_str().into(), (-1).into()]);
                    return;
                }
                Some("down") => {
                    h.call("moveCut", &[id.as_str().into(), 1.into()]);
                    return;
                }
                _ => {}
            }
            let now = win().performance().map(|p| p.now()).unwrap_or(0.0);
            {
                let mut l = last_id.borrow_mut();
                if l.0 == id && now - l.1 < DOUBLE_MS {
                    *l = (String::new(), 0.0);
                    drop(l);
                    return edit(&h, &id);
                }
                *l = (id.clone(), now);
            }
            let shapes = h.selected();
            if shapes.length() > 0 {
                for s in shapes.iter() {
                    let _ = Reflect::set(&s, &"plasmaCutId".into(), &id.as_str().into());
                }
            } else {
                h.call("setActiveCut", &[id.as_str().into()]);
            }
            h.refresh();
            h.redraw();
        });
    }
    if let Some(b) = doc().get_element_by_id("plasma-cut-new") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let h2 = h.clone();
            let done = Closure::<dyn FnMut(JsValue)>::new(move |cut: JsValue| {
                if !cut.is_truthy() {
                    return;
                }
                let shapes = h2.selected();
                for s in shapes.iter() {
                    let _ = Reflect::set(&s, &"plasmaCutId".into(), &get(&cut, "id"));
                }
                h2.refresh();
                h2.redraw();
            })
            .into_js_value();
            h.call("openCutDialog", &[JsValue::NULL, done]);
        });
    }

    // ---- Einstellungen ----
    let bind_num = |id: &str, key: &'static str| {
        let Some(el) = doc().get_element_by_id(id) else { return };
        set_value(&el, &jstr(&get(&h.s(), key)));
        let (h, el2) = (h.clone(), el.clone());
        on(&el, "change", move |_: web_sys::Event| {
            h.call("set", &[obj(key, js_sys::parse_float(&value(&el2)).into())]);
            set_value(&el2, &jstr(&get(&h.s(), key)));
            h.redraw();
        });
    };
    let bind_check = |id: &str, key: &'static str| {
        let Some(el) = by_id::<HtmlInputElement>(id) else { return };
        el.set_checked(get(&h.s(), key).is_truthy());
        let (h, el2) = (h.clone(), el.clone());
        on(&el, "change", move |_: web_sys::Event| {
            h.call("set", &[obj(key, el2.checked().into())]);
            sync_enabled(&h);
        });
    };
    // gleiche Reihenfolge wie bisher
    for (id, key) in &NUMS[..5] {
        bind_num(id, key);
    }
    for (id, key) in CHECKS {
        bind_check(id, key);
    }
    for (id, key) in &NUMS[5..] {
        bind_num(id, key);
    }
    // Bearbeitung der gewählten Formen: automatisch / schneiden / ankörnen / auslassen
    if let Some(op) = doc().get_element_by_id("plasma-op") {
        let (h, op2) = (h.clone(), op.clone());
        on(&op, "change", move |_: web_sys::Event| {
            let shapes = h.selected();
            let v = value(&op2);
            let ops: Array = get(&h.0, "ops").dyn_into().unwrap_or_default();
            if shapes.length() == 0 || !ops.includes(&v.as_str().into(), 0) {
                return;
            }
            for s in shapes.iter() {
                if v == "auto" {
                    let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &JsValue::from_str("plasmaOp"));
                } else {
                    let _ = Reflect::set(&s, &"plasmaOp".into(), &v.as_str().into());
                }
            }
            h.refresh();
            h.redraw();
            h.call("checkpoint", &[]);
        });
    }
    for (id, key) in [("plasma-thc", "thc"), ("plasma-thc-out", "thcOut")] {
        let Some(el) = doc().get_element_by_id(id) else { continue };
        set_value(&el, &jstr(&get(&h.s(), key)));
        let (h, el2) = (h.clone(), el.clone());
        on(&el, "change", move |_: web_sys::Event| {
            h.call("set", &[obj(key, value(&el2).into())]);
            set_value(&el2, &jstr(&get(&h.s(), key)));
            sync_thc(&h);
        });
    }
    sync_enabled(&h);
    sync_thc(&h);
    {
        let h = h.clone();
        on(&win(), LANG, move |_: web_sys::Event| sync_thc(&h));
    }

    // ---- Einstiche seit dem Düsenwechsel ----
    if let Some(b) = doc().get_element_by_id("pierce-reset") {
        let h = h.clone();
        on(&b, "click", move |_: web_sys::MouseEvent| {
            let n = get(&h.call("loadPierces", &[]), "count");
            if win().confirm_with_message(&h.tv("pierce.confirm", &[("n", n)])).unwrap_or(false) {
                h.call("resetPierces", &[]);
            }
        });
    }
    if let Some(l) = doc().get_element_by_id("pierce-limit") {
        let (h, l2) = (h.clone(), l.clone());
        on(&l, "change", move |_: web_sys::Event| {
            h.call("setPierceLimit", &[js_sys::parse_float(&value(&l2)).into()]);
        });
    }
    {
        let h = h.clone();
        on(&win(), PIERCES_CHANGED, move |_: web_sys::Event| show_pierces(&h));
    }
    {
        let h = h.clone();
        on(&win(), "cnc-job-done", move |e: web_sys::CustomEvent| {
            let d = e.detail();
            let d = if d.is_truthy() { d } else { Object::new().into() };
            let lines = get(&d, "lines");
            if get(&d, "simulated").is_truthy() || get(&d, "mode").as_string().as_deref() != Some("plasma") || !Array::is_array(&lines) {
                return;
            }
            let len = get(&lines, "length");
            let from = get(&d, "from");
            let from = if from.is_truthy() { from } else { JsValue::from_f64(0.0) };
            let to = if get(&d, "aborted").is_truthy() {
                get(&d, "line")
            } else {
                len.clone()
            };
            // Math.max(0, Math.min(len, to) - Math.max(0, from)) mit den Regeln von JS (NaN bleibt NaN)
            let most = js_sys::Math::max(0.0, js_sys::Math::min(jnum(&len), jnum(&to)) - js_sys::Math::max(0.0, jnum(&from)));
            // Zündungen zählen: nur Rust-Regeln; ohne brauchbare Antwort wird nichts gezählt
            let n = h.call("countPierces", &[lines, from, to, most.into()]);
            let reached = h.call("addPierces", &[n.clone()]).is_truthy();
            if n.is_truthy() {
                let total = get(&h.call("loadPierces", &[]), "count");
                h.call("log", &[h.tv("pierce.job", &[("n", n.clone()), ("total", total)]).into()]);
            }
            if reached {
                let limit = get(&h.call("loadPierces", &[]), "limit");
                h.call("log", &[h.tv("pierce.reached", &[("n", limit)]).into()]);
            }
        });
    }
    show_pierces(&h);
    {
        let h = h.clone();
        on(&win(), PLASMA_CHANGED, move |_: web_sys::Event| {
            sync_fields(&h);
            h.refresh();
        });
    }
    for ev in [MODE_CHANGED, LANG] {
        let h = h.clone();
        on(&win(), ev, move |_: web_sys::Event| h.refresh());
    }
    h.refresh();
    Ok(())
}
