//! GAMEPAD-ABSCHNITT (Reiter „Maschine“) – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/gamepadPanel.ts`:
//! ein/aus, Totmann-Knopf und Belegung wählen, Höchstgeschwindigkeiten, Totzone, Live-Anzeige (Knöpfe, Achsen, Stufe).
//! NUR OBERFLÄCHE: Lesen des Gamepads, Totmann-Regeln und alles, was fährt, bleiben in `src/gamepad.ts` (TypeScript).
//! Belegen prüft Rust (jogNow/assignButton über `host.assign`), was angezeigt wird, rechnet src-wasm/gamepadui.rs
//! (`host.gpView`). Der Gamepad-Name kommt vom Gerät: nur als Text.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

fn global_fn(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into()).unwrap().unchecked_into()
}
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
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
/// String(v) wie im TypeScript
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global_fn("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn num(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global_fn("Number")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
fn obj(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        set(&o, k, v);
    }
    o.into()
}
/// {...a, ...b}
fn spread(a: &JsValue, b: &JsValue) -> JsValue {
    let t = Object::new();
    for p in [a, b] {
        if p.is_object() {
            let _ = Object::assign(&t, p.unchecked_ref::<Object>());
        }
    }
    t.into()
}
fn mtry(o: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return Ok(JsValue::UNDEFINED);
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a)
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<HtmlElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
fn set_text(el: &Element, s: &str) {
    if el.text_content().unwrap_or_default() != s {
        el.set_text_content(Some(s));
    }
}
fn show(el: &HtmlElement, on: bool) {
    let _ = el.style().set_property("display", if on { "" } else { "none" });
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn tp(&self, key: &JsValue, p: &JsValue) -> String {
        jstr(&self.call("t", &[key.clone(), p.clone()]))
    }
    fn cfg(&self) -> JsValue {
        self.call("config", &[])
    }
    fn set_cfg(&self, c: JsValue) {
        self.call("setConfig", &[c]);
    }
}

struct Els {
    section: HtmlElement,
    enabled: HtmlElement,
    deadman: HtmlElement,
    max_feed: HtmlElement,
    max_feed_z: HtmlElement,
    zone: HtmlElement,
    actions: Vec<Element>,
    status: HtmlElement,
    name: HtmlElement,
    live: HtmlElement,
    non_std: HtmlElement,
    buttons: HtmlElement,
    axes: HtmlElement,
    speed: HtmlElement,
}
struct St {
    leds: Vec<Element>,
    fills: Vec<HtmlElement>,
}
type S = Rc<(Host, Els, RefCell<St>)>;

fn fill(s: &S) {
    let (h, e) = (&s.0, &s.1);
    let c = h.cfg();
    set(&e.enabled, "checked", &get(&c, "enabled").is_truthy().into());
    set(&e.deadman, "value", &jstr(&get(&c, "deadman")).into());
    set(&e.max_feed, "value", &jstr(&get(&c, "maxFeed")).into());
    set(&e.max_feed_z, "value", &jstr(&get(&c, "maxFeedZ")).into());
    let z = js_sys::Math::round(num(&get(&c, "deadzone")) * 100.0);
    set(&e.zone, "value", &jstr(&JsValue::from_f64(z)).into());
    let btns = get(&c, "buttons");
    for sel in &e.actions {
        let a = sel.get_attribute("data-gp-action").unwrap_or_default();
        set(sel, "value", &jstr(&get(&btns, &a)).into());
    }
}

fn build(s: &S, n_buttons: u32, n_axes: u32) {
    let (h, e) = (&s.0, &s.1);
    e.buttons.set_text_content(Some(""));
    e.axes.set_text_content(Some(""));
    let mut st = s.2.borrow_mut();
    st.leds.clear();
    st.fills.clear();
    let d = doc();
    for i in 0..n_buttons {
        let Ok(el) = d.create_element("span") else { continue };
        el.set_class_name("gp-led");
        el.set_text_content(Some(&i.to_string()));
        set(&el, "title", &jstr(&h.call("buttonLabel", &[JsValue::from_f64(i as f64)])).into());
        let _ = e.buttons.append_child(&el);
        st.leds.push(el);
    }
    for i in 0..n_axes {
        let (Ok(row), Ok(bar), Ok(f)) = (d.create_element("div"), d.create_element("div"), d.create_element("div")) else {
            continue;
        };
        row.set_class_name("gp-axis");
        row.set_text_content(Some(&i.to_string()));
        bar.set_class_name("gp-axis-bar");
        f.set_class_name("gp-axis-fill");
        let _ = bar.append_child(&f);
        let _ = row.append_child(&bar);
        let _ = e.axes.append_child(&row);
        if let Ok(f) = f.dyn_into::<HtmlElement>() {
            st.fills.push(f);
        }
    }
}

fn render(s: &S, v: &JsValue) {
    let (h, e) = (&s.0, &s.1);
    let c = h.cfg();
    let pad = get(v, "pad");
    let pad = if pad.is_null() || pad.is_undefined() { JsValue::NULL } else { pad };
    // was angezeigt wird, entscheidet Rust (gamepadUi.ts) – nur Anzeige, das Fahren selbst prüft gamepad.ts
    let g = h.call(
        "gpView",
        &[obj(&[
            ("v", v.clone()),
            ("enabled", get(&c, "enabled")),
            ("deadman", get(&c, "deadman")),
            ("maxFeed", get(&c, "maxFeed")),
            ("maxFeedZ", get(&c, "maxFeedZ")),
        ])],
    );
    set_text(&e.status, &h.tp(&get(&g, "key"), &obj(&[("b", get(&g, "b"))])));
    let cls = jstr(&get(&g, "cls"));
    if e.status.class_name() != cls {
        e.status.set_class_name(&cls);
    }
    set_text(&e.name, &if pad.is_truthy() { jstr(&get(&pad, "id")) } else { String::new() });
    show(&e.live, get(&g, "live").is_truthy());
    show(&e.non_std, get(&g, "nonStd").is_truthy());
    set_text(&e.speed, &h.tp(&"gp.speed".into(), &get(&g, "speed")));
    if !pad.is_truthy() {
        return;
    }
    let buttons: Array = get(&pad, "buttons").dyn_into().unwrap_or_default();
    let axes: Array = get(&pad, "axes").dyn_into().unwrap_or_default();
    let rebuild = {
        let st = s.2.borrow();
        st.leds.len() as u32 != buttons.length() || st.fills.len() as u32 != axes.length()
    };
    if rebuild {
        build(s, buttons.length(), axes.length());
    }
    let st = s.2.borrow();
    for (i, b) in buttons.iter().enumerate() {
        if let Some(led) = st.leds.get(i) {
            let _ = led.class_list().toggle_with_force("gp-on", b.is_truthy());
        }
    }
    let ax: Array = get(&g, "axes").dyn_into().unwrap_or_default();
    for (i, a) in ax.iter().enumerate() {
        if let Some(f) = st.fills.get(i) {
            let _ = f.style().set_property("left", &jstr(&get(&a, "0")));
            let _ = f.style().set_property("width", &jstr(&get(&a, "1")));
        }
    }
}

/// Einstieg (initGamepad hat das TypeScript schon gerufen).
/// host = { t, config, setConfig, setListener(fn, isOpen), assign(target, btn), buttonLabel, gpView }
#[wasm_bindgen]
pub fn gp_init(host: JsValue) {
    let Some(section) = by_id("gp-section") else { return };
    let ids = [
        "gp-enabled",
        "gp-deadman",
        "gp-maxfeed",
        "gp-maxfeedz",
        "gp-deadzone",
        "gp-status",
        "gp-name",
        "gp-live",
        "gp-nonstd",
    ];
    let mut found: Vec<HtmlElement> = Vec::new();
    for id in ids.iter().chain(["gp-buttons", "gp-axes", "gp-speed"].iter()) {
        let Some(el) = by_id(id) else { return };
        found.push(el);
    }
    let mut it = found.into_iter();
    let mut nx = || it.next().unwrap();
    let mut actions = Vec::new();
    if let Ok(list) = section.query_selector_all("select[data-gp-action]") {
        for i in 0..list.length() {
            if let Some(n) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                actions.push(n);
            }
        }
    }
    let els = Els {
        section,
        enabled: nx(),
        deadman: nx(),
        max_feed: nx(),
        max_feed_z: nx(),
        zone: nx(),
        actions,
        status: nx(),
        name: nx(),
        live: nx(),
        non_std: nx(),
        buttons: nx(),
        axes: nx(),
        speed: nx(),
    };
    let s: S = Rc::new((
        Host(host),
        els,
        RefCell::new(St {
            leds: Vec::new(),
            fills: Vec::new(),
        }),
    ));
    fill(&s);

    {
        let s1 = s.clone();
        listen(&s.1.enabled, "change", move |_| {
            let h = &s1.0;
            let on = get(&s1.1.enabled, "checked").is_truthy();
            h.set_cfg(spread(&h.cfg(), &obj(&[("enabled", on.into())])));
        });
    }
    // belegen: Rust prüft (jogNow über host.assign), eine falsche Antwort gilt nicht – dann die bisherige Rechnung
    let assign = |s: &S, target: JsValue, raw: String| {
        let h = &s.0;
        let btn = js_sys::parse_int(&raw, 10);
        let next = h.call("assign", &[target, JsValue::from_f64(btn)]);
        h.set_cfg(next);
        fill(s);
    };
    {
        let s1 = s.clone();
        listen(&s.1.deadman, "change", move |_| {
            let v = jstr(&get(&s1.1.deadman, "value"));
            assign(&s1, "deadman".into(), v);
        });
    }
    for sel in s.1.actions.clone() {
        let s1 = s.clone();
        let sel2 = sel.clone();
        listen(&sel, "change", move |_| {
            let a = sel2
                .get_attribute("data-gp-action")
                .map(JsValue::from)
                .unwrap_or(JsValue::UNDEFINED);
            assign(&s1, a, jstr(&get(&sel2, "value")));
        });
    }
    for el in [s.1.max_feed.clone(), s.1.max_feed_z.clone(), s.1.zone.clone()] {
        let s1 = s.clone();
        listen(&el, "change", move |_| {
            let (h, e) = (&s1.0, &s1.1);
            let pf = |el: &HtmlElement| js_sys::parse_float(&jstr(&get(el, "value")));
            let upd = obj(&[
                ("maxFeed", pf(&e.max_feed).into()),
                ("maxFeedZ", pf(&e.max_feed_z).into()),
                ("deadzone", (pf(&e.zone) / 100.0).into()),
            ]);
            h.set_cfg(spread(&h.cfg(), &upd));
            fill(&s1);
        });
    }

    // ---- Live-Anzeige (nur ändern, was sich geändert hat) ----
    let s1 = s.clone();
    let on_view = Closure::<dyn Fn(JsValue)>::new(move |v: JsValue| render(&s1, &v));
    let s2 = s.clone();
    let is_open = Closure::<dyn Fn() -> bool>::new(move || {
        let sec = &s2.1.section;
        !sec.class_list().contains("collapsed")
            && num(&get(&mtry(sec, "getClientRects", &[]).unwrap_or(JsValue::UNDEFINED), "length")) > 0.0
    });
    s.0.call("setListener", &[on_view.as_ref().clone(), is_open.as_ref().clone()]);
    on_view.forget();
    is_open.forget();
    render(&s, &JsValue::NULL);
    if let Some(w) = web_sys::window() {
        let s1 = s.clone();
        listen(&w, "cnc-language-changed", move |_| render(&s1, &JsValue::NULL));
    }
}
