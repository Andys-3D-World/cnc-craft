//! X/Y ANTASTEN (Abschnitt „Antasten“, Reiter „Maschine“) – vorher `src/ui/xyProbePanel.ts`:
//! Art (Außenecke, Innenecke, Loch, Kante, Teil), Ecke bzw. Seite in der Skizze wählen, Felder prüfen und merken, die
//! Rückfrage, die sagt, was die Maschine fährt, Knopf Start/Stopp, Ergebnis-Zeile, Skizze (machw.rs, draw_xyp).
//! Der Ablauf, der fährt, steht in xyph.rs; der Stopp (`host.abortProbe`) bleibt im TypeScript.
//! Gemeinsame Werte: `host.o` (gemerkte Einstellungen) und `host.st` (gemessene Seiten, Ergebnis).
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{HtmlElement, HtmlInputElement};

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
fn mcall(o: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    let Ok(f) = get(o, name).dyn_into::<Function>() else {
        return JsValue::UNDEFINED;
    };
    let a = Array::new();
    for x in args {
        a.push(x);
    }
    Reflect::apply(&f, o, &a).unwrap_or(JsValue::UNDEFINED)
}
fn stringify(v: &JsValue) -> String {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).unwrap_or_default()
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Option<HtmlElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn input(id: &str) -> Option<HtmlInputElement> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn listen(target: &web_sys::EventTarget, ev: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    cb.forget();
}
fn data(el: &web_sys::Element, k: &str) -> Option<String> {
    el.get_attribute(&format!("data-{k}"))
}

const FIELDS: [(&str, &str); 6] = [
    ("xyp-tip", "tip"),
    ("xyp-side", "side"),
    ("xyp-search", "search"),
    ("xyp-along", "along"),
    ("xyp-vx", "vx"),
    ("xyp-vy", "vy"),
];
const DIRS: [&str; 4] = ["xp", "xn", "yp", "yn"];

struct St {
    host: JsValue,
    running: bool,
    drawn: String,
}
type S = Rc<RefCell<St>>;

struct H(JsValue);
impl H {
    fn t(&self, key: &str) -> String {
        jstr(&mcall(&self.0, "t", &[key.into()]))
    }
    fn tv(&self, key: &str, v: &[(&str, JsValue)]) -> String {
        jstr(&mcall(&self.0, "t", &[key.into(), obj(v)]))
    }
    fn o(&self) -> JsValue {
        get(&self.0, "o")
    }
    fn st(&self) -> JsValue {
        get(&self.0, "st")
    }
    fn kind(&self) -> String {
        jstr(&get(&self.o(), "kind"))
    }
    fn dir(&self) -> String {
        jstr(&get(&self.o(), "dir"))
    }
    fn corner(&self) -> (f64, f64) {
        let c = get(&self.o(), "corner");
        (num(&get(&c, "cx")), num(&get(&c, "cy")))
    }
    fn side_of(&self, d: &str) -> String {
        crate::xyph::side_of(d).into()
    }
    fn has_side(&self, d: &str) -> bool {
        !get(&get(&self.st(), "sides"), &self.side_of(d)).is_undefined()
    }
    fn side_count(&self) -> u32 {
        Object::keys(get(&self.st(), "sides").unchecked_ref::<Object>()).length()
    }
    fn clear_sides(&self) {
        set(&self.st(), "sides", &Object::new());
    }
    fn set_result(&self, s: &str) {
        set(&self.st(), "result", &s.into());
    }
    fn xyh(&self) -> JsValue {
        get(&self.0, "h")
    }
    fn log(&self, s: &str) {
        mcall(&self.xyh(), "log", &[s.into()]);
    }
    fn m(&self) -> JsValue {
        get(&self.0, "machine")
    }
}
fn h(s: &S) -> H {
    H(s.borrow().host.clone())
}

/// Skizze – nur bei Änderungen neu (refresh läuft bei jedem Statusbericht, sonst ginge ein Klick verloren)
fn draw(s: &S) {
    let h = h(s);
    let Some(bx) = by_id("xyp-draw") else {
        return;
    };
    let sides_keys = Object::keys(get(&h.st(), "sides").unchecked_ref::<Object>());
    let lang = doc()
        .document_element()
        .map(|e| e.get_attribute("lang").unwrap_or_default())
        .unwrap_or_default();
    let sig_arr = Array::new();
    sig_arr.push(&get(&h.o(), "kind"));
    sig_arr.push(&get(&h.o(), "corner"));
    sig_arr.push(&get(&h.o(), "dir"));
    sig_arr.push(&sides_keys);
    sig_arr.push(&lang.into());
    sig_arr.push(&h.t("xyp.kind.hole").into());
    let sig = stringify(&sig_arr);
    if s.borrow().drawn == sig {
        return;
    }
    s.borrow_mut().drawn = sig;
    let (cx, cy) = h.corner();
    let got: Array = DIRS.iter().filter(|d| h.has_side(d)).map(|d| JsValue::from(*d)).collect();
    let lab = |d: &str| JsValue::from(h.t(&format!("xyp.side.{}", h.side_of(d))));
    let json = stringify(&obj(&[
        ("kind", get(&h.o(), "kind")),
        ("cx", cx.into()),
        ("cy", cy.into()),
        ("dir", get(&h.o(), "dir")),
        ("got", got.into()),
        (
            "corners",
            obj(&[
                ("fl", h.t("xyp.corner.fl").into()),
                ("fr", h.t("xyp.corner.fr").into()),
                ("bl", h.t("xyp.corner.bl").into()),
                ("br", h.t("xyp.corner.br").into()),
            ]),
        ),
        (
            "sides",
            obj(&[("xp", lab("xp")), ("xn", lab("xn")), ("yp", lab("yp")), ("yn", lab("yn"))]),
        ),
        ("hole", h.t("xyp.kind.hole").into()),
    ]));
    let _ = crate::machw::draw_xyp(bx, &json);
}

fn refresh(s: &S) {
    let h = h(s);
    let kind = h.kind();
    let running = s.borrow().running;
    if let Ok(list) = doc().query_selector_all(".xyp-kind") {
        for i in 0..list.length() {
            let Some(b) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let on = data(&b, "kind").as_deref() == Some(kind.as_str());
            let _ = b.class_list().toggle_with_force("active", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
    }
    let show = |id: &str, on: bool| {
        if let Some(el) = by_id(id) {
            let _ = el.style().set_property("display", if on { "" } else { "none" });
        }
    };
    let dir = h.dir();
    let x_dir = dir.starts_with('x');
    show("xyp-side-row", kind == "outer" || kind == "edge" || kind == "part");
    show("xyp-along-row", kind == "outer");
    show("xyp-vx-row", kind != "edge" || x_dir);
    show("xyp-vy-row", kind != "edge" || dir.starts_with('y'));
    show("xyp-reset", kind == "part" && h.side_count() > 0 && !running);
    let active = doc().active_element();
    for (id, k) in FIELDS {
        if let Some(el) = input(id) {
            let focused = active
                .as_ref()
                .map(|a| a == el.unchecked_ref::<web_sys::Element>())
                .unwrap_or(false);
            if !focused {
                el.set_value(&jstr(&get(&h.o(), k)));
            }
        }
    }
    if let Some(hint) = by_id("xyp-hint") {
        hint.set_text_content(Some(&h.t(&format!("xyp.hint.{kind}"))));
    }
    if let Some(res) = by_id("xyp-result") {
        res.set_text_content(Some(&jstr(&get(&h.st(), "result"))));
    }
    if let Some(go) = by_id("xyp-go") {
        let m = h.m();
        let protocol = get(&m, "protocol");
        let supported = mcall(&h.0, "holdSupported", &[protocol.clone(), get(&m, "firmware")]).is_truthy();
        let off = !running
            && (!get(&m, "connected").is_truthy()
                || protocol.as_string().as_deref() != Some("grbl")
                || !supported
                || mcall(&h.xyh(), "busy", &[]).is_truthy()
                || get(&get(&m, "job"), "active").is_truthy());
        set(&go, "disabled", &off.into());
        let label = if running {
            format!("⏹ {}", h.t("xyp.stop"))
        } else {
            format!("⊕ {}", h.t("xyp.go"))
        };
        // nicht bei jedem Statusbericht neu schreiben
        if data(&go, "label").as_deref() != Some(label.as_str()) {
            let _ = go.set_attribute("data-label", &label);
            go.set_text_content(Some(&label));
        }
        let _ = go.class_list().toggle_with_force("btn-danger-outline", running);
    }
    draw(s);
}

fn pick(s: &S, target: Option<web_sys::EventTarget>) {
    let Some(el) = target.and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else {
        return;
    };
    let Some(g) = el.closest(".xyp-spot").ok().flatten() else {
        return;
    };
    if s.borrow().running {
        return;
    }
    let h = h(s);
    if let Some(c) = data(&g, "corner").filter(|c| !c.is_empty()) {
        let mut it = c.split(',').map(|p| num(&JsValue::from(p)));
        let (cx, cy) = (it.next().unwrap_or(f64::NAN), it.next().unwrap_or(f64::NAN));
        set(&h.o(), "corner", &obj(&[("cx", cx.into()), ("cy", cy.into())]));
    }
    if let Some(d) = data(&g, "dir").filter(|d| !d.is_empty()) {
        set(&h.o(), "dir", &d.into());
    }
    refresh(s);
}

fn go_click(s: &S) {
    let h = h(s);
    if s.borrow().running {
        mcall(&h.0, "abortProbe", &[true.into()]);
        return;
    }
    if !mcall(&h.xyh(), "ready", &[]).is_truthy() {
        return;
    }
    let m = h.m();
    if !mcall(&h.0, "holdSupported", &[get(&m, "protocol"), get(&m, "firmware")]).is_truthy() {
        h.log(&h.t("pr.grblOnly"));
        return;
    }
    // Spindel läuft: ein drehender Fräser darf nirgends angetastet werden
    let st = get(&m, "status");
    let acc = get(&st, "acc");
    let spinning = if !acc.is_null() {
        let a = jstr(&acc);
        a.contains('S') || a.contains('C')
    } else {
        num(&get(&st, "spindle")) > 0.0
    };
    if spinning {
        h.log(&h.t("xyp.spindleOn"));
        return;
    }
    let kind = h.kind();
    let key = match kind.as_str() {
        "outer" => "xyp.confirm.outer",
        "inner" => "xyp.confirm.inner",
        "hole" => "xyp.confirm.hole",
        _ => "xyp.confirm.edge",
    };
    let where_ = if kind == "outer" || kind == "inner" {
        let (cx, cy) = h.corner();
        h.t(&format!(
            "xyp.corner.{}{}",
            if cy < 0.0 { "f" } else { "b" },
            if cx < 0.0 { "l" } else { "r" }
        ))
    } else {
        h.t(&format!("xyp.side.{}", h.side_of(&h.dir())))
    };
    let o = h.o();
    let q = format!(
        "{}\n\n{}",
        h.tv(
            key,
            &[
                ("s", get(&o, "search")),
                ("a", get(&o, "along")),
                ("tip", get(&o, "tip")),
                ("where", where_.into())
            ]
        ),
        h.t("xyp.confirm.z")
    );
    if !mcall(&h.0, "confirm", &[q.into()]).is_truthy() {
        return;
    }
    s.borrow_mut().running = true;
    h.set_result(&h.t("xyp.running"));
    refresh(s);
    let attempt = get(&h.0, "attempt");
    let p = mcall(&h.xyh(), "run", &[attempt]);
    let s2 = s.clone();
    spawn_local(async move {
        let _ = JsFuture::from(js_sys::Promise::resolve(&p)).await;
        s2.borrow_mut().running = false;
        refresh(&s2);
    });
}

const KEY: &str = "cnc_craft_xyprobe";
const KINDS: [&str; 5] = ["outer", "inner", "edge", "hole", "part"];
fn store() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
/// Gemerktes laden (bereinigt). Ecke und Richtung werden nicht gemerkt: nach dem Start immer vorne links
fn load(h: &H) {
    let raw: serde_json::Value = store().and_then(|l| l.get_item(KEY).ok().flatten()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let o = h.o();
    if let Some(c) = crate::xyprobe::clean_xy(&raw).as_object() {
        for (k, v) in c {
            set(&o, k, &v.as_f64().unwrap_or(0.0).into());
        }
    }
    let kind = raw["kind"].as_str().filter(|k| KINDS.contains(k)).unwrap_or(KINDS[0]);
    set(&o, "kind", &kind.into());
    for k in ["vx", "vy"] {
        set(&o, k, &raw[k].as_f64().filter(|v| v.abs() < 10000.0).unwrap_or(0.0).into());
    }
    set(&o, "corner", &obj(&[("cx", (-1).into()), ("cy", (-1).into())]));
    set(&o, "dir", &"xp".into());
}
fn save(h: &H) {
    let o = h.o();
    let keep: Vec<(&str, JsValue)> = ["tip", "side", "search", "along", "kind", "vx", "vy"].into_iter().map(|k| (k, get(&o, k))).collect();
    if let Some(l) = store() {
        let _ = l.set_item(KEY, &stringify(&obj(&keep)));
    }
}

fn init(host: JsValue) -> JsValue {
    let s: S = Rc::new(RefCell::new(St {
        host,
        running: false,
        drawn: String::new(),
    }));
    let hh = h(&s);
    load(&hh);
    if let Some(bx) = by_id("xyp-draw") {
        let s1 = s.clone();
        listen(&bx, "click", move |e| pick(&s1, e.target()));
        let s1 = s.clone();
        listen(&bx, "keydown", move |e| {
            if let Some(k) = e.dyn_ref::<web_sys::KeyboardEvent>() {
                if k.key() == "Enter" || k.key() == " " {
                    e.prevent_default();
                    pick(&s1, e.target());
                }
            }
        });
    }
    if let Ok(list) = doc().query_selector_all(".xyp-kind") {
        for i in 0..list.length() {
            let Some(b) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let (s1, b1) = (s.clone(), b.clone());
            listen(&b, "click", move |_| {
                if s1.borrow().running {
                    return;
                }
                let h = h(&s1);
                set(&h.o(), "kind", &data(&b1, "kind").map(JsValue::from).unwrap_or(JsValue::UNDEFINED));
                h.clear_sides();
                h.set_result("");
                save(&h);
                refresh(&s1);
            });
        }
    }
    for (id, k) in FIELDS {
        let Some(el) = input(id) else {
            continue;
        };
        let (s1, e1) = (s.clone(), el.clone());
        listen(&el, "change", move |_| {
            let h = h(&s1);
            let v = js_sys::parse_float(&e1.value());
            if v.is_finite() {
                if k == "vx" || k == "vy" {
                    set(&h.o(), k, &js_sys::Math::max(-9999.0, js_sys::Math::min(9999.0, v)).into());
                } else {
                    // in die erlaubten Grenzen (xyprobe.rs)
                    let mut one = serde_json::Map::new();
                    one.insert(k.into(), v.into());
                    let clean = crate::xyprobe::clean_xy(&one.into());
                    set(&h.o(), k, &clean[k].as_f64().unwrap_or(v).into());
                }
                save(&h);
            }
            let _ = e1.blur();
            refresh(&s1);
        });
    }
    if let Some(b) = by_id("xyp-reset") {
        let s1 = s.clone();
        listen(&b, "click", move |_| {
            let h = h(&s1);
            h.clear_sides();
            h.set_result("");
            refresh(&s1);
        });
    }
    if let Some(b) = by_id("xyp-go") {
        let s1 = s.clone();
        listen(&b, "click", move |_| go_click(&s1));
    }
    if let Some(w) = web_sys::window() {
        let s1 = s.clone();
        listen(&w, &jstr(&get(&hh.0, "MACHINE_EVENT")), move |e| {
            let ty = jstr(&get(&get(&e, "detail"), "type"));
            let h = h(&s1);
            // Maschinen-Koordinaten gelten danach nicht mehr: gemerkte Seiten verwerfen
            if ty == "disconnected" || ty == "switched" || ty == "welcome" {
                h.clear_sides();
                if !s1.borrow().running {
                    h.set_result("");
                }
                refresh(&s1);
            }
            let state = jstr(&get(&get(&h.m(), "status"), "state"));
            if ty == "state" && (state.starts_with("Alarm") || state.starts_with("Home")) {
                h.clear_sides();
                refresh(&s1);
            }
        });
        let s1 = s.clone();
        listen(&w, "cnc-language-changed", move |_| refresh(&s1));
    }
    refresh(&s);
    let s1 = s.clone();
    Closure::<dyn Fn()>::new(move || refresh(&s1)).into_js_value()
}

/// X/Y-Antasten verbinden (wie initXyProbe); gibt refresh zurück
#[wasm_bindgen]
pub fn xy_probe_init(host: JsValue) -> JsValue {
    init(host)
}
