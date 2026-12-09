//! ZWEISEITIG FRÄSEN – ABSCHNITT ALS RUST-TEIL (Schalter „Rust“) – wie `initTwoSidedPanel` und `toOtherSide` in
//! `src/ui/twoSidedPanel.ts`: Einrichten öffnen, Seite zeigen, Auswahl gespiegelt auf die andere Seite kopieren oder verschieben
//! (Gruppen bleiben zusammen, verknüpfte Kopien werden gelöst), Tiefe „durchfräsen“, beide Seiten prüfen.
//! Spiegeln, Kopieren und die Prüfungen rechnen weiter twoSided.ts / twoSidedJob.ts; hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, Object, Reflect, Set};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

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
fn arr(v: JsValue) -> Array {
    v.dyn_into().unwrap_or_default()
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
        let o = Object::new();
        for (k, x) in v {
            let _ = Reflect::set(&o, &(*k).into(), x);
        }
        jstr(&self.call("t", &[key.into(), o.into()]))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn side_name(&self, side: &str) -> String {
        self.t(if side == "front" { "two.front" } else { "two.back" })
    }
}

/// Anzahl Teile: Gruppen zählen einmal (`new Set(list.map(s => s.groupId || s.id)).size`)
fn part_count(list: &Array) -> u32 {
    let set = Set::new(&JsValue::UNDEFINED);
    for s in list.iter() {
        let g = get(&s, "groupId");
        set.add(&if g.is_truthy() { g } else { get(&s, "id") });
    }
    set.size()
}

/// Auswahl gespiegelt auf die andere Seite legen (kopieren oder verschieben)
fn to_other_side(h: &Host, mv: bool) {
    let s = h.call("activeSetup", &[]);
    if !s.is_truthy() {
        return;
    }
    let sel = arr(h.call("selected", &[]));
    if sel.length() == 0 {
        h.log(&h.t("two.selectFirst"));
        return;
    }
    let st = h.call("state", &[]);
    // Gruppen bleiben zusammen
    let groups = Set::new(&JsValue::UNDEFINED);
    for x in sel.iter() {
        let g = get(&x, "groupId");
        if g.is_truthy() {
            groups.add(&g);
        }
    }
    let shapes = arr(get(&st, "shapes"));
    let all: Array = shapes
        .iter()
        .filter(|x| {
            let g = get(x, "groupId");
            sel.includes(x, 0) || (g.is_truthy() && groups.has(&g))
        })
        .collect();
    let base: Array = if mv {
        all.iter().map(|x| h.call("cloneShape", &[x])).collect()
    } else {
        arr(h.call("makeCopies", &[all.clone().into(), 0.into()]))
    };
    let copies: Array = base.iter().map(|c| h.call("mirrorShape", &[c, s.clone()])).collect();
    // eine Form ließ sich nicht spiegeln (keine Antwort aus Rust): nichts ändern
    if copies.iter().any(|c| !c.is_truthy()) {
        h.log(&h.t("edit.noRust"));
        return;
    }
    // auf die andere Seite gespiegelt: dort keine verknüpften Kopien, Kopien eines verschobenen Originals werden normale Formen
    h.call("dropLinks", &[copies.clone().into()]);
    if mv {
        let ids = Set::new(&JsValue::UNDEFINED);
        for x in all.iter() {
            ids.add(&get(&x, "id"));
        }
        let linked: Array = shapes
            .iter()
            .filter(|x| h.call("isLinked", &[x.clone()]).is_truthy() && ids.has(&get(&get(x, "link"), "of")))
            .collect();
        h.call("unlink", &[linked.into()]);
        // st.shapes neu lesen: unlinkShapes ändert die Formen, nicht die Liste
        let now = arr(get(&st, "shapes"));
        let kept: Array = now.iter().filter(|x| !all.includes(x, 0)).collect();
        let _ = Reflect::set(&st, &"shapes".into(), &kept);
        let _ = Reflect::set(&st, &"selectedShapeIds".into(), &Array::new());
    }
    let other = if jstr(&h.call("viewSide", &[])) == "front" {
        "back"
    } else {
        "front"
    };
    let hidden = arr(h.call("hiddenShapes", &[])).concat(&copies);
    h.call("setHiddenShapes", &[hidden.into()]);
    h.log(&h.tv(
        if mv { "two.moved" } else { "two.copied" },
        &[("n", part_count(&copies).into()), ("side", h.side_name(other).into())],
    ));
    h.call("redraw", &[]);
}

/// Abschnitt „Zweiseitig fräsen“ verdrahten. host = { t, log, redraw, refresh(force), openDialog(), showSide(side), activeSetup(),
/// selected(), state(), cloneShape(s), makeCopies(list, off), mirrorShape(c, s), dropLinks(list), isLinked(s), unlink(list),
/// viewSide(), hiddenShapes(), setHiddenShapes(list), setThroughDepth(sel), updateDims(), pinWarnings(s), depthWarnings(s) }
#[wasm_bindgen]
pub fn two_sided_panel_init(host: JsValue) {
    let h = Rc::new(Host(host));
    let doc = web_sys::window().unwrap().document().unwrap();
    let click = |id: &str, f: Rc<dyn Fn()>| {
        if let Some(b) = doc.get_element_by_id(id) {
            on(&b, "click", move |_: web_sys::MouseEvent| f());
        }
    };
    let hh = h.clone();
    click(
        "two-setup",
        Rc::new(move || {
            hh.call("openDialog", &[]);
        }),
    );
    for (id, side, msg) in [
        ("two-show-front", "front", "two.viewFront"),
        ("two-show-back", "back", "two.viewBack"),
    ] {
        let hh = h.clone();
        click(
            id,
            Rc::new(move || {
                hh.call("showSide", &[side.into()]);
                hh.log(&hh.t(msg));
            }),
        );
    }
    let hh = h.clone();
    click("two-copy", Rc::new(move || to_other_side(&hh, false)));
    let hh = h.clone();
    click("two-move", Rc::new(move || to_other_side(&hh, true)));
    let hh = h.clone();
    click(
        "two-through",
        Rc::new(move || {
            let s = hh.call("activeSetup", &[]);
            if !s.is_truthy() {
                return;
            }
            let sel = arr(hh.call("selected", &[]));
            if sel.length() == 0 {
                hh.log(&hh.t("two.selectFirst"));
                return;
            }
            let n = hh.call("setThroughDepth", &[sel.clone().into()]);
            hh.call("updateDims", &[]);
            let d = js_sys::Math::abs(get(&sel.get(0), "millingDepth").as_f64().unwrap_or(f64::NAN));
            hh.log(&hh.tv("two.throughDone", &[("n", n), ("d", d.into()), ("t", get(&s, "thickness"))]));
            hh.call("redraw", &[]);
        }),
    );
    let hh = h.clone();
    click(
        "two-check",
        Rc::new(move || {
            let s = hh.call("activeSetup", &[]);
            if !s.is_truthy() {
                return;
            }
            let list = arr(hh.call("pinWarnings", &[s.clone()])).concat(&arr(hh.call("depthWarnings", &[s])));
            if list.length() == 0 {
                hh.log(&hh.t("two.checkOk"));
            }
            let warn = hh.t("log.warning");
            for w in list.iter() {
                hh.log(&format!("{warn} {}", jstr(&w)));
            }
        }),
    );
    let hh = h.clone();
    on(&web_sys::window().unwrap(), "cnc-language-changed", move |_: web_sys::Event| {
        hh.call("refresh", &[true.into()]);
    });
    h.call("refresh", &[true.into()]);
}
