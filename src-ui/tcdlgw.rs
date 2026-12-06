//! WERKZEUGWECHSEL – Einstellungen (im Abschnitt „Antasten“) und das schwebende Ablauf-Fenster – ALS RUST-TEIL
//! (Schalter „Rust“) – wie `src/ui/toolChangeDialog.ts`: Felder lesen/prüfen/merken, was sichtbar ist, Hinweise,
//! „Position hier“, Fenster unten rechts mit den Knöpfen des Schritts und dem Taster-Lämpchen.
//! Den Ablauf selbst (alles, was fährt oder sendet) steuert weiterhin `src/toolChange.ts`; dieser Teil schickt nur
//! Antworten über `host` zurück: tcAnswer, tcAbort (Stopp), tcClose, tcManualPlate, tcManualResume, measureReference.
//! Welche Knöpfe zu welchem Schritt gehören, rechnet Rust (src-wasm/tcfloat.rs, über `host.floatHtml`).
//! Sicherheit (siehe Skill machine-safety): bis auf „Abgebrochen“ hat jeder Schritt den Stopp-Knopf; er ruft tcAbort sofort.
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

const FIELDS: [(&str, &str); 8] = [
    ("tc-safe", "tcSafe"),
    ("tc-workz", "tcWorkZ"),
    ("tc-travel", "tcTravel"),
    ("tc-sz", "tcSz"),
    ("tc-x", "tcX"),
    ("tc-y", "tcY"),
    ("tc-feed", "tcFeed"),
    ("dr-min", "drMin"),
];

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
/// +v / Number(v)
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
/// v.toFixed(d) (wirft im TypeScript bei Nicht-Zahlen – hier leer)
fn fixed(v: &JsValue, d: u8) -> String {
    jstr(&mtry(v, "toFixed", &[JsValue::from_f64(d as f64)]).unwrap_or(JsValue::UNDEFINED))
}
fn is_num(v: &JsValue, n: f64) -> bool {
    *v == JsValue::from_f64(n)
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<web_sys::Element> {
    doc().get_element_by_id(id)
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
fn on_click(id: &str, f: impl FnMut(web_sys::Event) + 'static) {
    if let Some(el) = by_id(id) {
        listen(&el, "click", f);
    }
}
fn vis(id: &str, on: bool) {
    if let Some(el) = by_id(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = el.style().set_property("display", if on { "" } else { "none" });
    }
}

struct Host(JsValue);
impl Host {
    fn call(&self, name: &str, args: &[JsValue]) -> JsValue {
        mtry(&self.0, name, args).unwrap_or(JsValue::UNDEFINED)
    }
    fn t(&self, key: &str) -> String {
        jstr(&self.call("t", &[key.into()]))
    }
    fn tp(&self, key: &str, p: &JsValue) -> String {
        jstr(&self.call("t", &[key.into(), p.clone()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        self.tp(key, &obj(v))
    }
    fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
    fn s(&self) -> JsValue {
        get(&self.0, "s")
    }
    fn sv(&self, k: &str) -> JsValue {
        get(&self.s(), k)
    }
    fn tc(&self, k: &str) -> JsValue {
        get(&get(&self.0, "tc"), k)
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
    fn save(&self) {
        self.call("saveProbe", &[]);
    }
    fn confirm(&self, q: &str) -> bool {
        self.call("confirm", &[q.into()]).is_truthy()
    }
}

struct St {
    live_shown: String,
}
type S = Rc<(Host, RefCell<St>)>;

fn show(st: &S) {
    let h = &st.0;
    for (id, k) in FIELDS {
        if let Some(el) = by_id(id) {
            set(&el, "value", &jstr(&h.sv(k)).into());
        }
    }
    if let Some(mode) = by_id("tc-mode") {
        set(&mode, "value", &jstr(&h.sv("tcMode")).into());
    }
    if let Some(pos) = by_id("tc-pos") {
        set(&pos, "value", &jstr(&h.sv("tcPos")).into());
    }
    if let Some(lift) = by_id("tc-lift") {
        set(&lift, "value", &jstr(&h.sv("tcLift")).into());
    }
    if let Some(m6) = by_id("tc-m6") {
        set(&m6, "checked", &h.sv("tcM6").is_truthy().into());
    }
    if let Some(dr) = by_id("dr-on") {
        set(&dr, "checked", &is_num(&h.sv("drOn"), 1.0).into());
    }
    let mode = h.sv("tcMode");
    let lift = h.sv("tcLift");
    let pos = h.sv("tcPos");
    let dr_on = is_num(&h.sv("drOn"), 1.0);
    // Nachmessen mit Handtaster braucht Wechselposition und Antast-Weg auch beim Wechsel „von Hand“
    vis("tc-auto", !is_num(&mode, 0.0) || dr_on);
    // „ganz nach oben“ braucht die Höhe nur als Ersatz (ohne Referenzfahrt); „nicht anheben“ gilt nur von Hand
    vis("tc-safe-row", is_num(&lift, 0.0) || (is_num(&lift, 2.0) && !is_num(&mode, 0.0)));
    vis("tc-workz-row", is_num(&lift, 1.0) || is_num(&lift, 3.0));
    vis("tc-sensor-only", is_num(&mode, 1.0));
    vis("tc-ref-box", is_num(&mode, 1.0));
    vis("tc-pos-box", is_num(&pos, 1.0));
    vis("dr-box", dr_on);
    // Nachmessen: fester Sensor allein, sonst Handtaster an der Wechselposition
    if let Some(how) = by_id("dr-how") {
        let txt = if is_num(&mode, 1.0) {
            h.tv("dr.howSensor", &[("x", h.sv("sx")), ("y", h.sv("sy"))])
        } else if pos.is_truthy() {
            h.tv("dr.howPlate", &[("x", h.sv("tcX")), ("y", h.sv("tcY"))])
        } else {
            h.t("dr.howNoSpot")
        };
        how.set_text_content(Some(&txt));
    }
    if let Some(reuse) = by_id("tc-reuse") {
        let txt = if is_num(&mode, 1.0) {
            h.tv(
                "tc.reuseSensor",
                &[("x", h.sv("sx")), ("y", h.sv("sy")), ("f", h.sv("fast")), ("sl", h.sv("slow"))],
            )
        } else {
            h.tv("tc.reusePlate", &[("d", h.sv("plate")), ("f", h.sv("fast")), ("sl", h.sv("slow"))])
        };
        reuse.set_text_content(Some(&txt));
    }
    if let Some(r) = by_id("tc-ref") {
        let refv = h.tc("ref");
        let txt = if refv.is_null() {
            h.t("tc.refNone")
        } else {
            h.tv("tc.refSet", &[("z", fixed(&refv, 3).into())])
        };
        r.set_text_content(Some(&txt));
    }
    if let Some(go) = by_id("tc-ref-go") {
        let m = h.m();
        let off = !get(&m, "connected").is_truthy()
            || get(&m, "protocol") != JsValue::from_str("grbl")
            || get(&get(&m, "job"), "active").is_truthy()
            || h.call("toolChangeBusy", &[]).is_truthy();
        set(&go, "disabled", &off.into());
    }
}

/// Taster live im Fenster (ob die Klemme Kontakt hat)
fn live(st: &S) {
    let Some(el) = by_id("tc-live") else { return };
    let pins = get(&get(&st.0.m(), "status"), "pins");
    let pins = if pins.is_truthy() { jstr(&pins) } else { String::new() };
    let on = pins.contains('P');
    let s = if on { "on" } else { "open" };
    if st.1.borrow().live_shown == s {
        return;
    }
    st.1.borrow_mut().live_shown = s.into();
    el.set_class_name(&format!("pr-live pr-live-{s}"));
    let h = &st.0;
    el.set_text_content(Some(&if on {
        format!("● {}", h.t("pr.liveOn"))
    } else {
        format!("○ {}", h.t("pr.liveOpen"))
    }));
}

/// Ablauf-Fenster
fn render(st: &S) {
    let h = &st.0;
    let mut bx = by_id("tc-float");
    let state = jstr(&h.tc("state"));
    if state == "idle" {
        if let Some(b) = bx {
            b.remove();
        }
        return;
    }
    let bx = match bx.take() {
        Some(b) => b,
        None => {
            let Ok(b) = doc().create_element("div") else { return };
            b.set_id("tc-float");
            b.set_class_name("dlg-box tc-float");
            let _ = b.set_attribute("role", "dialog");
            if let Some(body) = doc().body() {
                let _ = body.append_child(&b);
            }
            b
        }
    };
    let pos = h.sv("tcPos").is_truthy();
    let delta = h.tc("delta");
    let zset = h.tc("zSet");
    let params = obj(&[
        ("travel", h.sv("tcTravel")),
        ("plate", h.sv("plate")),
        ("x", if pos { h.sv("tcX") } else { "-".into() }),
        ("y", if pos { h.sv("tcY") } else { "-".into() }),
        ("d", if delta.is_null() { "-".into() } else { fixed(&delta, 3).into() }),
        ("z", if zset.is_null() { "-".into() } else { fixed(&zset, 2).into() }),
        ("s", h.tc("spindle")),
    ]);
    // Nachmessen (Wärmegang) nutzt denselben Ablauf mit eigenen Texten
    let drift = h.tc("kind") == JsValue::from_str("drift");
    let k = move |key: &str| -> String {
        match key.strip_prefix("tc.") {
            Some(rest) if drift => format!("dr.{rest}"),
            _ => key.to_string(),
        }
    };
    let msg = h.tc("msg");
    let tx = obj(&[
        ("title", h.t(&k("tc.dlgTitle")).into()),
        (
            "tool",
            if drift {
                h.tv("dr.sub", &[("m", h.sv("drMin"))])
            } else {
                jstr(&h.call("toolLabel", &[]))
            }
            .into(),
        ),
        ("step", h.tp(&k(&format!("tc.st.{state}")), &params).into()),
        ("resDelta", h.tp(&k("tc.resDelta"), &params).into()),
        ("resPlate", h.tp("tc.resPlate", &params).into()),
        ("resSpindle", h.tp("tc.resSpindle", &params).into()),
        ("stepText", h.tc("stepText")),
        ("stepHint", h.t("mag.stepHint").into()),
        ("stop", h.t("tc.b.stop").into()),
        ("plateNow", h.t("tc.b.plateNow").into()),
        ("resume", h.t("tc.b.resume").into()),
        ("measure", h.t("tc.b.measure").into()),
        ("skip", h.t(&k("tc.b.skip")).into()),
        ("probe", h.t("tc.b.probe").into()),
        ("retry", h.t("tc.b.retry").into()),
        ("removed", h.t("tc.b.removed").into()),
        ("magStep", h.t("mag.b.step").into()),
        ("close", h.t("tc.b.close").into()),
    ]);
    let view = obj(&[
        ("st", state.as_str().into()),
        ("drift", drift.into()),
        ("grbl", (get(&h.m(), "protocol") == JsValue::from_str("grbl")).into()),
        ("delta", (!delta.is_null()).into()),
        ("zSet", (!zset.is_null()).into()),
        ("spindle", h.tc("spindle").is_truthy().into()),
        ("msg", if msg.is_truthy() { msg } else { "".into() }),
        ("tx", tx),
    ]);
    bx.set_inner_html(&jstr(&h.call("floatHtml", &[view])));

    let s1 = st.clone();
    on_click("tc-b-go", move |_| {
        if s1.0.call("tcWaiting", &[]).is_truthy() {
            s1.0.call("tcAnswer", &["go".into()]);
        }
    });
    let s1 = st.clone();
    let skip_q = k("tc.skipConfirm");
    on_click("tc-b-skip", move |_| {
        let h = &s1.0;
        if h.call("tcWaiting", &[]).is_truthy() && h.confirm(&h.t(&skip_q)) {
            h.call("tcAnswer", &["skip".into()]);
        }
    });
    let s1 = st.clone();
    on_click("tc-b-stop", move |_| {
        let h = &s1.0;
        if h.tc("kind") == JsValue::from_str("fetch") || h.confirm(&h.t("tc.stopConfirm")) {
            h.call("tcAbort", &[h.t("tc.why.user").into(), true.into()]);
        }
    });
    let s1 = st.clone();
    on_click("tc-b-close", move |_| {
        s1.0.call("tcClose", &[]);
    });
    let s1 = st.clone();
    on_click("tc-b-plate", move |_| {
        s1.0.call("tcManualPlate", &[]);
    });
    let s1 = st.clone();
    on_click("tc-b-mresume", move |_| {
        let h = &s1.0;
        if h.confirm(&h.t("tc.manualConfirm")) {
            h.call("tcManualResume", &[]);
        }
    });
    st.1.borrow_mut().live_shown.clear();
    live(st);
}

/// Einstieg (statt initToolChangeSettings im TypeScript; initToolChange ruft vorher das TypeScript).
/// host = { t, log, machine, MACHINE_EVENT, s, saveProbe, tc, onToolChange, tcAnswer, tcAbort, tcClose, tcManualPlate,
///          tcManualResume, tcWaiting, measureReference, toolLabel, toolChangeBusy, openMagazine, floatHtml, confirm }
#[wasm_bindgen]
pub fn tc_settings_init(host: JsValue) {
    let st: S = Rc::new((Host(host), RefCell::new(St { live_shown: String::new() })));

    for (id, k) in FIELDS {
        let Some(el) = by_id(id) else { continue };
        let s1 = st.clone();
        listen(&el, "change", move |_| {
            let h = &s1.0;
            let raw = by_id(id).map(|e| jstr(&get(&e, "value"))).unwrap_or_default();
            let v = js_sys::parse_float(&raw);
            if v.is_finite() {
                let clamp = |lo: f64, hi: f64, x: f64| js_sys::Math::min(hi, js_sys::Math::max(lo, x));
                let nv = match k {
                    "drMin" => clamp(5.0, 600.0, js_sys::Math::round(v)),
                    "tcWorkZ" => clamp(0.0, 500.0, v),
                    "tcTravel" => clamp(1.0, 300.0, v),
                    "tcFeed" => clamp(100.0, 10000.0, v),
                    _ => v,
                };
                set(&h.s(), k, &JsValue::from_f64(nv));
                h.save();
            }
            show(&s1);
        });
    }
    for (id, k) in [("tc-mode", "tcMode"), ("tc-lift", "tcLift"), ("tc-pos", "tcPos")] {
        let Some(el) = by_id(id) else { continue };
        let s1 = st.clone();
        listen(&el, "change", move |e| {
            let h = &s1.0;
            let v = e.target().map(|t| get(&t.into(), "value")).unwrap_or(JsValue::UNDEFINED);
            set(&h.s(), k, &JsValue::from_f64(num(&v)));
            h.save();
            show(&s1);
        });
    }
    if let Some(el) = by_id("tc-m6") {
        let s1 = st.clone();
        listen(&el, "change", move |e| {
            let h = &s1.0;
            let on = e.target().map(|t| get(&t.into(), "checked").is_truthy()).unwrap_or(false);
            set(&h.s(), "tcM6", &JsValue::from_f64(if on { 1.0 } else { 0.0 }));
            h.save();
        });
    }
    if let Some(el) = by_id("dr-on") {
        let s1 = st.clone();
        listen(&el, "change", move |e| {
            let h = &s1.0;
            let on = e.target().map(|t| get(&t.into(), "checked").is_truthy()).unwrap_or(false);
            set(&h.s(), "drOn", &JsValue::from_f64(if on { 1.0 } else { 0.0 }));
            h.save();
            show(&s1);
        });
    }
    let s1 = st.clone();
    on_click("tc-here", move |_| {
        let h = &s1.0;
        let m = h.m();
        if !get(&m, "connected").is_truthy() {
            h.log(&h.t("conn.connectFirst"));
            return;
        }
        let mpos = get(&get(&m, "status"), "mpos");
        let x = num(&fixed(&get(&mpos, "0"), 3).into());
        let y = num(&fixed(&get(&mpos, "1"), 3).into());
        set(&h.s(), "tcX", &JsValue::from_f64(x));
        set(&h.s(), "tcY", &JsValue::from_f64(y));
        h.save();
        show(&s1);
        h.log(&h.tv("tc.hereDone", &[("x", JsValue::from_f64(x)), ("y", JsValue::from_f64(y))]));
    });
    let s1 = st.clone();
    on_click("tc-mag", move |_| {
        let h = &s1.0;
        h.call("openMagazine", &[get(&h.0, "log")]);
    });
    let s1 = st.clone();
    on_click("tc-ref-go", move |_| {
        s1.0.call("measureReference", &[]);
    });
    // Sensor-Platz/Platte stehen weiter oben im Abschnitt – Hinweis aktuell halten
    for id in ["pr-sx", "pr-sy", "pr-plate", "pr-fast", "pr-slow"] {
        if let Some(el) = by_id(id) {
            let s1 = st.clone();
            listen(&el, "change", move |_| show(&s1));
        }
    }
    {
        let s1 = st.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            show(&s1);
            render(&s1);
        });
        st.0.call("onToolChange", &[cb.as_ref().clone()]);
        cb.forget();
    }
    if let Some(w) = web_sys::window() {
        let ev = jstr(&get(&st.0 .0, "MACHINE_EVENT"));
        let s1 = st.clone();
        listen(&w, &ev, move |e| {
            let ty = jstr(&get(&get(&e.into(), "detail"), "type"));
            if ty == "status" {
                live(&s1);
            }
            if matches!(ty.as_str(), "connected" | "disconnected" | "job-progress" | "job-done" | "switched") {
                show(&s1);
            }
        });
        let s1 = st.clone();
        listen(&w, "cnc-language-changed", move |_| {
            show(&s1);
            render(&s1);
        });
    }
    show(&st);
}
