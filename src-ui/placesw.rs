//! FESTE SPANNPLÄTZE ALS RUST-TEIL (Schalter „Rust“) – wie `initPlacesPanel` und `openPlaceDialog` in `src/ui/placesPanel.ts`:
//! Liste der Plätze, Info-Zeilen (Lage, passt der Nullpunkt?, warum gesperrt), Knöpfe an/aus, Löschen mit Rückfrage und das
//! Fenster „Platz“ (Ecke, Spannart, Werte von der Maschine übernehmen – nur lesen –, Speichern).
//! „Nullpunkt hierher“ (sendet G10) und „Backen einfügen“ bleiben in TS und werden nur über den host gerufen:
//! an dem, was zur Maschine geht, ändert sich nichts.
use js_sys::{Array, Function, JsString, Object, Promise, Reflect};
use serde_json::{json, Value};
use std::cell::RefCell;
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
fn by_id(id: &str) -> Option<HtmlElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn set_disabled(id: &str, yes: bool) {
    if let Some(e) = by_id(id) {
        let _ = Reflect::set(&e, &"disabled".into(), &yes.into());
    }
}
fn value_of(e: &JsValue) -> String {
    jstr(&get(e, "value"))
}
fn set_value(e: &JsValue, v: &str) {
    let _ = Reflect::set(e, &"value".into(), &v.into());
}
/// `x.toFixed(d)`
fn fixed(x: f64, d: u8) -> String {
    js_sys::Number::from(x).to_fixed(d).map(String::from).unwrap_or_default()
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
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&self.call("t", &[key.into(), vars(v)]))
    }
    fn fmt(&self, v: JsValue) -> JsValue {
        self.call("fmt", &[v])
    }
    fn active(&self) -> JsValue {
        self.call("active", &[])
    }
    fn places(&self) -> Array {
        self.call("places", &[]).dyn_into().unwrap_or_default()
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn ev(&self, k: &str) -> String {
        jstr(&get(&get(&self.0, "ev"), k))
    }
}

struct Panel {
    h: Rc<Host>,
    sel: HtmlElement,
    /// zuletzt gezeigte Info-Zeilen (nur neu zeichnen, wenn anders)
    shown: RefCell<String>,
}

impl Panel {
    fn fill_list(&self) {
        let h = &self.h;
        let a = h.active();
        let list = h.places();
        let mut opts = vec![json!({ "v": "", "l": h.t(if list.length() > 0 { "place.none" } else { "place.empty" }) })];
        for p in list.iter() {
            opts.push(json!({ "v": jstr(&get(&p, "id")), "l": jstr(&get(&p, "name")) }));
        }
        let _ = crate::jobw::mount_options(self.sel.clone(), &Value::Array(opts).to_string());
        let id = if a.is_truthy() { get(&a, "id") } else { JsValue::UNDEFINED };
        set_value(&self.sel, &if id.is_truthy() { jstr(&id) } else { String::new() });
        *self.shown.borrow_mut() = String::new();
        self.refresh();
    }

    fn refresh(&self) {
        let h = &self.h;
        let a = h.active();
        let s = h.call("stock", &[]);
        let c = if a.is_truthy() {
            h.call("calc", &[a.clone()])
        } else {
            JsValue::NULL
        };
        let b = if c.is_truthy() {
            jstr(&get(&c, "blocked"))
        } else {
            jstr(&h.call("blocked", &[]))
        };
        let mut lines: Vec<Value> = Vec::new();
        if a.is_truthy() && c.is_truthy() {
            let corner = h.t(&format!("place.c.{}", jstr(&get(&a, "corner"))));
            lines.push(json!({ "text": h.tv("place.info", &[
                ("corner", corner.into()),
                ("x", h.fmt(get(&a, "x"))),
                ("y", h.fmt(get(&a, "y"))),
                ("w", h.fmt(get(&s, "w"))),
                ("h", h.fmt(get(&s, "h"))),
            ]) }));
            let m = get(&h.0, "machine");
            let wcs = get(&a, "wcs");
            if get(&m, "connected").is_truthy()
                && h.call("wcsAvailable", &[]).is_truthy()
                && h.call("homed", &[]).is_truthy()
                && (!wcs.is_truthy() || jstr(&wcs) == jstr(&get(&m, "wcs")))
            {
                let o = get(&c, "offset");
                if get(&o, "ok").is_truthy() {
                    lines.push(json!({ "text": format!("✔ {}", h.t("place.match")), "style": "color:var(--color-success,#34d17b);" }));
                } else {
                    let t = h.tv("place.differs", &[("dx", h.fmt(get(&o, "dx"))), ("dy", h.fmt(get(&o, "dy")))]);
                    lines.push(json!({ "text": format!("⚠ {t}"), "style": "color:var(--color-warning);" }));
                }
            }
            if !b.is_empty() {
                lines.push(json!({ "text": h.t(&format!("place.why.{b}")) }));
            }
        }
        let key = Value::Array(lines).to_string();
        if *self.shown.borrow() != key {
            *self.shown.borrow_mut() = key.clone();
            if let Some(info) = by_id("place-info") {
                let _ = crate::jobw::mount_lines(info, &key);
            }
        }
        // „home“: beim Klick erst $$ lesen, dann sagen, warum
        set_disabled("place-zero", !a.is_truthy() || (!b.is_empty() && b != "home"));
        set_disabled("place-edit", !a.is_truthy());
        set_disabled("place-del", !a.is_truthy());
        set_disabled("place-jaws", jstr(&get(&a, "kind")) != "vise");
    }
}

/// Spannplätze verdrahten. host = { t, log, places(), active(), setActive(id), drop(id), put(p), calc(p), blocked(), stock(),
/// fmt(mm), machine, wcsAvailable(), homed(), zeroHere(), insertJaws(), confirm(text), needSettings(), mpos(), fromZero(corner),
/// newId(), mode(), machineKey(), corners, wcsList, maxName, jawDefaults, ev{places, mode, stock, machine} }
#[wasm_bindgen]
pub fn places_panel_init(host: JsValue) {
    let Some(sel) = by_id("place-list") else { return };
    let h = Rc::new(Host(host));
    let p = Rc::new(Panel {
        h: h.clone(),
        sel: sel.clone(),
        shown: RefCell::new(String::new()),
    });

    {
        let (h, sel2) = (h.clone(), sel.clone());
        on(&sel, "change", move |_: web_sys::Event| {
            h.call("setActive", &[value_of(&sel2).into()]);
            let _ = sel2.blur();
        });
    }
    let click = |id: &str, f: Box<dyn Fn()>| {
        if let Some(b) = by_id(id) {
            on(&b, "click", move |_: web_sys::MouseEvent| f());
        }
    };
    let hh = h.clone();
    click(
        "place-zero",
        Box::new(move || {
            hh.call("zeroHere", &[]);
        }),
    );
    let hh = h.clone();
    click("place-new", Box::new(move || open_dialog(&hh, JsValue::NULL)));
    let hh = h.clone();
    click(
        "place-edit",
        Box::new(move || {
            let a = hh.active();
            if a.is_truthy() {
                open_dialog(&hh, a);
            }
        }),
    );
    let hh = h.clone();
    click(
        "place-del",
        Box::new(move || {
            let a = hh.active();
            if !a.is_truthy() {
                return;
            }
            let name = get(&a, "name");
            if !hh
                .call("confirm", &[hh.tv("place.confirmDelete", &[("name", name.clone())]).into()])
                .is_truthy()
            {
                return;
            }
            hh.call("drop", &[get(&a, "id")]);
            hh.log(&hh.tv("place.deleted", &[("name", name)]));
        }),
    );
    let hh = h.clone();
    click(
        "place-jaws",
        Box::new(move || {
            hh.call("insertJaws", &[]);
        }),
    );

    for e in [
        h.ev("places"),
        h.ev("mode"),
        "cnc-language-changed".into(),
        "cnc-machine-profile-changed".into(),
    ] {
        let p = p.clone();
        on(&win(), &e, move |_: web_sys::Event| p.fill_list());
    }
    for e in [h.ev("stock"), h.ev("machine")] {
        let p = p.clone();
        on(&win(), &e, move |_: web_sys::Event| p.refresh());
    }
    p.fill_list();
}

/// Fenster „Platz“ (neu oder bearbeiten)
fn open_dialog(h: &Rc<Host>, edit: JsValue) {
    if let Some(old) = doc().get_element_by_id("place-overlay") {
        old.remove();
    }
    let s0 = h.call("stock", &[]);
    let is_edit = edit.is_truthy();
    let corner = Rc::new(RefCell::new(if is_edit && get(&edit, "corner").is_truthy() {
        jstr(&get(&edit, "corner"))
    } else {
        "bl".to_string()
    }));
    // e = edit || { ...JAW_DEFAULTS, name: "", x: "", y: "", wcs: "", kind: "stop" }
    let e: JsValue = if is_edit {
        edit.clone()
    } else {
        let o = Object::assign(&Object::new(), &get(&h.0, "jawDefaults").unchecked_into());
        for (k, v) in [("name", ""), ("x", ""), ("y", ""), ("wcs", ""), ("kind", "stop")] {
            let _ = Reflect::set(&o, &k.into(), &v.into());
        }
        o.into()
    };
    let num = |id: &str, label: &str, k: &str| json!({ "id": id, "label": h.t(label), "value": jstr(&get(&e, k)) });
    let corners: Vec<Value> = Array::from(&get(&h.0, "corners"))
        .iter()
        .map(|c| {
            let c = jstr(&c);
            json!([c.clone(), h.t(&format!("place.c.{c}"))])
        })
        .collect();
    let wcs_list: Vec<Value> = Array::from(&get(&h.0, "wcsList")).iter().map(|w| json!(jstr(&w))).collect();
    let data = json!({
        "title": h.t(if is_edit { "place.editTitle" } else { "place.newTitle" }), "hint": h.t("place.dlgHint"),
        "nameL": h.t("place.name"), "name": jstr(&get(&e, "name")), "maxLen": get(&h.0, "maxName").as_f64().unwrap_or(0.0) as u32,
        "kindL": h.t("place.kind"), "kindStop": h.t("place.kind.stop"), "kindVise": h.t("place.kind.vise"),
        "cornerL": h.t("place.corner"), "corners": corners,
        "whereText": h.tv("place.where", &[("w", h.fmt(get(&s0, "w"))), ("h", h.fmt(get(&s0, "h")))]),
        "fromZero": h.t("place.fromZero"), "fromPos": h.t("place.fromPos"),
        "xy": [num("pl-x", "place.x", "x"), num("pl-y", "place.y", "y")],
        "wcsL": h.t("place.wcs"), "wcsActive": h.t("place.wcsActive"), "wcs": wcs_list,
        "clampL": h.t("place.clamp"), "clampY": h.t("place.clamp.y"), "clampX": h.t("place.clamp.x"),
        "jaws": [num("pl-jawW", "place.jawW", "jawW"), num("pl-jawD", "place.jawD", "jawD"), num("pl-jawOff", "place.jawOff", "jawOff"), num("pl-jawZ", "place.jawZ", "jawZ")],
        "cancel": h.t("ko.cancel"), "save": h.t("tool.save"),
    });
    let Ok(ov) = doc().create_element("div") else { return };
    let ov: HtmlElement = ov.unchecked_into();
    ov.set_id("place-overlay");
    ov.set_class_name("dlg-overlay");
    let _ = crate::jobdlg::mount_place(ov.clone(), &data.to_string());
    if let Some(body) = doc().body() {
        let _ = body.append_child(&ov);
    }
    let ovq = ov.clone();
    let q = move |id: &str| -> JsValue {
        ovq.query_selector(&format!("#{id}"))
            .ok()
            .flatten()
            .map(JsValue::from)
            .unwrap_or(JsValue::UNDEFINED)
    };
    let q = Rc::new(q);
    let val = {
        let q = q.clone();
        move |id: &str| js_sys::parse_float(&value_of(&q(id)))
    };
    let msg = {
        let q = q.clone();
        Rc::new(move |m: &str| {
            if let Some(el) = q("pl-msg").dyn_ref::<Element>() {
                el.set_text_content(Some(m));
            }
        })
    };
    let (kind, wcs, clamp) = (q("pl-kind"), q("pl-wcs"), q("pl-clamp"));
    set_value(&kind, &jstr(&get(&e, "kind")));
    set_value(&wcs, &jstr(&get(&e, "wcs")));
    set_value(&clamp, &jstr(&get(&e, "clamp")));
    let paint = {
        let (q, ov, kind, corner) = (q.clone(), ov.clone(), kind.clone(), corner.clone());
        Rc::new(move || {
            if let Some(v) = q("pl-vise").dyn_ref::<HtmlElement>() {
                let _ = v
                    .style()
                    .set_property("display", if value_of(&kind) == "vise" { "flex" } else { "none" });
            }
            if let Ok(list) = ov.query_selector_all(".pl-corner") {
                for i in 0..list.length() {
                    let Some(b) = list.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                        continue;
                    };
                    let on = b.get_attribute("data-c").as_deref() == Some(corner.borrow().as_str());
                    let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
                    let st = b.style();
                    let _ = st.set_property(
                        "border",
                        &format!("1px solid {}", if on { "var(--accent-color)" } else { "var(--border-color)" }),
                    );
                    let _ = st.set_property("background", if on { "var(--accent-color)" } else { "transparent" });
                    let _ = st.set_property("color", if on { "#fff" } else { "var(--text-muted)" });
                }
            }
        })
    };
    if let Some(k) = kind.dyn_ref::<web_sys::EventTarget>() {
        let paint = paint.clone();
        on(k, "change", move |_: web_sys::Event| paint());
    }
    if let Ok(list) = ov.query_selector_all(".pl-corner") {
        for i in 0..list.length() {
            let Some(b) = list.get(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            let (paint, corner, b2) = (paint.clone(), corner.clone(), b.clone());
            on(&b, "click", move |_: web_sys::MouseEvent| {
                *corner.borrow_mut() = b2.get_attribute("data-c").unwrap_or_default();
                paint();
            });
        }
    }
    paint();

    // Stelle von der Maschine übernehmen: nur lesen, nichts senden (außer $$ für „referenziert?“)
    let take = {
        let (h, q, msg, corner) = (h.clone(), q.clone(), msg.clone(), corner.clone());
        Rc::new(move |from_pos: bool| {
            let (h, q, msg, corner) = (h.clone(), q.clone(), msg.clone(), corner.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(pr) = h.call("needSettings", &[]).dyn_into::<Promise>() {
                    let _ = wasm_bindgen_futures::JsFuture::from(pr).await;
                }
                let why = jstr(&h.call("blocked", &[]));
                if !why.is_empty() && why != "back" {
                    msg(&h.t(&format!("place.why.{why}")));
                    return;
                }
                let c = corner.borrow().clone();
                let pos = if from_pos {
                    h.call("mpos", &[])
                } else {
                    h.call("fromZero", &[c.as_str().into()])
                };
                if !pos.is_truthy() {
                    msg(&h.t("place.why.noRust"));
                    return;
                }
                let n = |k: &str| get(&pos, k).as_f64().unwrap_or(f64::NAN);
                set_value(&q("pl-x"), &fixed(n("x"), 3));
                set_value(&q("pl-y"), &fixed(n("y"), 3));
                let cn = h.t(&format!("place.c.{c}"));
                msg(&h.tv(if from_pos { "place.tookPos" } else { "place.tookZero" }, &[("corner", cn.into())]));
            });
        })
    };
    for (id, from_pos) in [("pl-from-zero", false), ("pl-from-pos", true)] {
        if let Some(b) = q(id).dyn_ref::<web_sys::EventTarget>() {
            let take = take.clone();
            on(b, "click", move |_: web_sys::MouseEvent| take(from_pos));
        }
    }

    {
        let ov2 = ov.clone();
        on(&ov, "keydown", move |ev: web_sys::KeyboardEvent| {
            ev.stop_propagation();
            if ev.key() == "Escape" {
                ov2.remove();
            }
        });
    }
    {
        let ov2 = ov.clone();
        on(&ov, "mousedown", move |ev: web_sys::MouseEvent| {
            if ev.target().map(|t| JsValue::from(t) == JsValue::from(&ov2)) == Some(true) {
                ov2.remove();
            }
        });
    }
    if let Some(b) = q("pl-cancel").dyn_ref::<web_sys::EventTarget>() {
        let ov2 = ov.clone();
        on(b, "click", move |_: web_sys::MouseEvent| ov2.remove());
    }
    if let Some(b) = q("pl-ok").dyn_ref::<web_sys::EventTarget>() {
        let (h, q, msg, corner, ov2, edit) = (h.clone(), q.clone(), msg.clone(), corner.clone(), ov.clone(), edit.clone());
        let (kind, wcs, clamp) = (kind.clone(), wcs.clone(), clamp.clone());
        on(b, "click", move |_: web_sys::MouseEvent| {
            let name: String = JsString::from(value_of(&q("pl-name"))).trim().into();
            if name.is_empty() {
                msg(&h.t("rem.needName"));
                if let Some(n) = q("pl-name").dyn_ref::<HtmlElement>() {
                    let _ = n.focus();
                }
                return;
            }
            if !val("pl-x").is_finite() || !val("pl-y").is_finite() {
                msg(&h.t("place.needPos"));
                return;
            }
            let is_edit = edit.is_truthy();
            let pick = |k: &str| if is_edit { get(&edit, k) } else { JsValue::UNDEFINED };
            let id = if pick("id").is_truthy() { pick("id") } else { h.call("newId", &[]) };
            let mode = if pick("mode").is_truthy() {
                pick("mode")
            } else {
                h.call("mode", &[])
            };
            let machine = if is_edit {
                get(&edit, "machine")
            } else {
                h.call("machineKey", &[])
            };
            let p = Object::new();
            let fields: [(&str, JsValue); 14] = [
                ("id", id.clone()),
                ("name", name.as_str().into()),
                ("mode", mode),
                ("machine", machine),
                ("x", val("pl-x").into()),
                ("y", val("pl-y").into()),
                ("corner", corner.borrow().as_str().into()),
                ("wcs", value_of(&wcs).into()),
                ("kind", (if value_of(&kind) == "vise" { "vise" } else { "stop" }).into()),
                ("clamp", (if value_of(&clamp) == "x" { "x" } else { "y" }).into()),
                ("jawW", val("pl-jawW").into()),
                ("jawD", val("pl-jawD").into()),
                ("jawOff", val("pl-jawOff").into()),
                ("jawZ", val("pl-jawZ").into()),
            ];
            for (k, v) in fields.iter() {
                let _ = Reflect::set(&p, &(*k).into(), v);
            }
            if !h.call("put", &[p.into()]).is_truthy() {
                msg(&h.t("place.full"));
                return;
            }
            h.call("setActive", &[id]);
            h.log(&h.tv("place.saved", &[("name", name.as_str().into())]));
            ov2.remove();
        });
    }
    let q2 = q.clone();
    let focus = Closure::once_into_js(move || {
        if let Some(n) = q2("pl-name").dyn_ref::<HtmlElement>() {
            let _ = n.focus();
        }
    });
    let _ = win().set_timeout_with_callback_and_timeout_and_arguments_0(focus.unchecked_ref(), 0);
}
