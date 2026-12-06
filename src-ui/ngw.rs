//! KNOTEN-EDITOR ALS RUST-FENSTER – vorher openNodeEditor in src/nodes/nodeEditor.ts. Abläufe zusammenstecken:
//!
//!  links:  Liste der Knoten mit Suchfeld. Anklicken hängt den Knoten gleich hinter den gewählten Knoten
//!          (passt er nicht, kommt er lose aufs Feld); aufs Feld ziehen geht auch.
//!  Mitte:  Feld mit Knoten und Leitungen – Ausgang (rechts am Knoten) auf Eingang (links) ziehen; beim Ziehen
//!          leuchten die passenden Anschlüsse. Leitung auf einem Knoten loslassen = erster passender Eingang,
//!          im Leeren loslassen = Liste der passenden Knoten. Doppelklick / Rechtsklick ins Leere = Knoten suchen.
//!          Leeres Feld ziehen = verschieben, Rad = Zoom, Entf = Knoten löschen, Leitung anklicken = entfernen,
//!          Eingang wegziehen = Leitung lösen, Strg+Z / Strg+Y = Rückgängig / Wiederholen, Strg+D = Knoten doppeln
//!  rechts: Einstellungen des gewählten Knotens + große Vorschau
//!  „Aufs Bett“ legt das Ergebnis aller Ausgabe-Knoten auf das Bett (ersetzt das vorige Ergebnis).
//!
//! Hier: das ganze Fenster, Lage der Knoten, Leitungen, Kamera, Ziehen, Suche, Einstellungen und Tasten. Beim Aufrufer
//! (host) bleiben vorerst der Graph-Kern (graph.ts: Leitungen prüfen, Knoten anlegen, Rückgängig, Rechnen), die
//! Vorschaubilder samt Zeile darunter und das Ablegen aufs Bett – sie hängen an den Knoten-Beschreibungen in TypeScript.
//! Texte aus Knoten-Einstellungen stehen nur maskiert im Fenster. Nichts geht an die Maschine.
use crate::fixw::{arr, get, js_str, mcall, num, Host};
use js_sys::{Array, Function, JsString, Math, Promise, Reflect, RegExp, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{DragEvent, Element, HtmlElement, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, MouseEvent, WheelEvent};

/// Abstand, in dem ein neuer Knoten neben seinen Vorgänger gesetzt wird
const NODE_STEP: f64 = 260.0;
/// längster Text in einer Text-Einstellung (MAX_TEXT in graph.ts)
const MAX_TEXT: u32 = 400;

fn port_color(ty: &str) -> &'static str {
    match ty {
        "shapes" => "#4dabf7",
        "image" => "#f59f00",
        "number" => "#69db7c",
        _ => "undefined",
    }
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        Reflect::get(&js_sys::global(), &"String".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn lower(s: &str) -> String {
    String::from(JsString::from(s).to_lower_case())
}

// ------------------------------------------------------------------ Knoten-Beschreibungen

#[derive(Clone)]
struct Port {
    name: String,
    ty: String,
}
#[derive(Clone)]
struct Param {
    key: String,
    kind: String,
    min: Option<f64>,
    max: Option<f64>,
    min_js: JsValue,
    max_js: JsValue,
    step: JsValue,
    port: bool,
    label: String,
}
#[derive(Clone)]
struct Def {
    ty: String,
    cat: String,
    icon: String,
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    params: Vec<Param>,
    any_when: bool,
}
impl Def {
    /// feste Eingänge + Zahlen-Eingänge für Einstellungen mit port (nodeInputs)
    fn node_inputs(&self) -> Vec<Port> {
        let mut v = self.inputs.clone();
        v.extend(self.params.iter().filter(|p| p.port).map(|p| Port {
            name: p.key.clone(),
            ty: "number".into(),
        }));
        v
    }
}
fn ports(v: &JsValue) -> Vec<Port> {
    arr(v)
        .iter()
        .map(|p| Port {
            name: jstr(&get(p, "name")),
            ty: jstr(&get(p, "type")),
        })
        .collect()
}
fn defs_of(v: &JsValue) -> Vec<Def> {
    arr(v)
        .iter()
        .map(|d| Def {
            ty: jstr(&get(d, "type")),
            cat: jstr(&get(d, "cat")),
            icon: jstr(&get(d, "icon")),
            inputs: ports(&get(d, "inputs")),
            outputs: ports(&get(d, "outputs")),
            params: arr(&get(d, "params"))
                .iter()
                .map(|p| {
                    let o = |k: &str| get(p, k);
                    let opt = |k: &str| {
                        let v = o(k);
                        (!v.is_null() && !v.is_undefined()).then(|| v.as_f64().unwrap_or(f64::NAN))
                    };
                    Param {
                        key: jstr(&o("key")),
                        kind: jstr(&o("kind")),
                        min: opt("min"),
                        max: opt("max"),
                        min_js: o("min"),
                        max_js: o("max"),
                        step: o("step"),
                        port: o("port").is_truthy(),
                        label: o("label").as_string().filter(|s| !s.is_empty()).unwrap_or_default(),
                    }
                })
                .collect(),
            any_when: get(d, "anyWhen").is_truthy(),
        })
        .collect()
}

// ------------------------------------------------------------------ Zustand

#[derive(Clone)]
struct Wire {
    node: String,
    port: String,
    dir: &'static str,
    ty: String,
}
struct Temp {
    from: (f64, f64),
    to: (f64, f64),
    ty: String,
}
enum Drag {
    Pan {
        sx: f64,
        sy: f64,
        cx: f64,
        cy: f64,
    },
    Node {
        node: JsValue,
        dx: f64,
        dy: f64,
        el: HtmlElement,
        marked: bool,
    },
    Wire(Wire),
}

struct Ed {
    h: Host,
    g: JsValue,
    defs: Vec<Def>,
    cats: Vec<String>,
    ov: HtmlElement,
    view: HtmlElement,
    world: HtmlElement,
    nodes_el: HtmlElement,
    side: HtmlElement,
    svg: Element,
    undo_btn: HtmlElement,
    redo_btn: HtmlElement,
    search: HtmlInputElement,
    cam: Cell<(f64, f64, f64)>,
    selected: RefCell<Option<String>>,
    results: RefCell<JsValue>,
    eval_id: Cell<u32>,
    eval_timer: Cell<i32>,
    temp: RefCell<Option<Temp>>,
    drag: RefCell<Option<Drag>>,
    panned: Cell<bool>,
    quick: RefCell<Option<HtmlElement>>,
    win: RefCell<Vec<(&'static str, Function)>>,
}
type E = Rc<Ed>;

impl Ed {
    fn t(&self, k: &str) -> String {
        self.h.t(k)
    }
    fn tv(&self, k: &str, vars: &[(&str, JsValue)]) -> String {
        self.h.tv(k, vars)
    }
    fn def(&self, ty: &str) -> Option<&Def> {
        self.defs.iter().find(|d| d.ty == ty)
    }
    fn nodes(&self) -> Vec<JsValue> {
        arr(&get(&self.g, "nodes"))
    }
    fn links(&self) -> Vec<JsValue> {
        arr(&get(&self.g, "links"))
    }
    fn node(&self, id: &str) -> Option<JsValue> {
        self.nodes().into_iter().find(|n| jstr(&get(n, "id")) == id)
    }
    fn sel(&self) -> Option<String> {
        self.selected.borrow().clone()
    }
    fn q(&self, sel: &str) -> Option<HtmlElement> {
        self.ov.query_selector(sel).ok().flatten().and_then(|e| e.dyn_into().ok())
    }
    fn node_el(&self, id: &str) -> Option<HtmlElement> {
        self.nodes_el
            .query_selector(&format!(r#".ng-node[data-id="{id}"]"#))
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into().ok())
    }
    fn param_label(&self, p: &Param) -> String {
        self.t(&if p.label.is_empty() {
            format!("ng.p.{}", p.key)
        } else {
            p.label.clone()
        })
    }
    /// Suchtext eines Knotens: Name + Beschreibung, klein geschrieben
    fn search_text(&self, d: &Def) -> String {
        lower(&format!(
            "{} {}",
            self.t(&format!("ng.n.{}", d.ty)),
            self.t(&format!("ng.d.{}", d.ty))
        ))
    }
    fn matches(&self, d: &Def, text: &str) -> bool {
        let words = JsString::from(lower(String::from(JsString::from(text).trim()).as_str())).split_by_pattern(&RegExp::new(r"\s+", ""));
        let st = self.search_text(d);
        words.iter().map(|w| jstr(&w)).filter(|w| !w.is_empty()).all(|w| st.contains(&w))
    }
}

fn doc() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("document")
}
fn listen<Ev: wasm_bindgen::convert::FromWasmAbi + 'static>(el: &web_sys::EventTarget, ev: &str, f: impl Fn(Ev) + 'static) {
    let cb = Closure::<dyn Fn(Ev)>::new(f).into_js_value();
    let _ = el.add_event_listener_with_callback(ev, cb.unchecked_ref());
}
fn later(ms: i32, f: impl FnOnce() + 'static) -> i32 {
    let cb = Closure::once_into_js(f);
    web_sys::window()
        .and_then(|w| w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms).ok())
        .unwrap_or(0)
}
fn raf(f: impl FnOnce() + 'static) {
    let cb = Closure::once_into_js(f);
    if let Some(w) = web_sys::window() {
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}
fn closest(t: &Option<web_sys::EventTarget>, sel: &str) -> Option<HtmlElement> {
    t.as_ref()
        .and_then(|t| t.dyn_ref::<Element>())
        .and_then(|t| t.closest(sel).ok().flatten())
        .and_then(|e| e.dyn_into().ok())
}
fn focus_quiet(el: &HtmlElement) {
    let o = web_sys::FocusOptions::new();
    o.set_prevent_scroll(true);
    let _ = el.focus_with_options(&o);
}

// ------------------------------------------------------------------ Darstellung

fn apply_cam(e: &E) {
    let (x, y, z) = e.cam.get();
    let _ = e.world.style().set_property(
        "transform",
        &format!("translate({}px, {}px) scale({})", js_str(x), js_str(y), js_str(z)),
    );
}

fn port_label(e: &E, d: &Def, name: &str) -> String {
    if d.inputs.iter().any(|p| p.name == name) || d.outputs.iter().any(|p| p.name == name) {
        return e.t(&format!("ng.port.{name}"));
    }
    match d.params.iter().find(|p| p.key == name) {
        Some(p) => e.param_label(p),
        None => name.to_string(),
    }
}
fn pin_tip(e: &E, ty: &str, dir: &str) -> String {
    e.tv(
        if dir == "in" { "ng.ui.pinIn" } else { "ng.ui.pinOut" },
        &[("type", e.t(&format!("ng.ui.type.{ty}")).into())],
    )
}

fn node_html(e: &E, n: &JsValue) -> String {
    let id = jstr(&get(n, "id"));
    let ty = jstr(&get(n, "type"));
    let Some(d) = e.def(&ty) else { return String::new() };
    let ins: String = d
        .node_inputs()
        .iter()
        .map(|p| {
            format!(
                r#"<div class="ng-pin in" data-node="{id}" data-port="{}" data-type="{}" title="{}">
        <i style="--pc:{}"></i><span>{}</span></div>"#,
                p.name,
                p.ty,
                pin_tip(e, &p.ty, "in"),
                port_color(&p.ty),
                port_label(e, d, &p.name)
            )
        })
        .collect();
    let outs: String = d
        .outputs
        .iter()
        .map(|p| {
            format!(
                r#"<div class="ng-pin out" data-node="{id}" data-port="{}" data-type="{}" title="{}">
        <span>{}</span><i style="--pc:{}"></i></div>"#,
                p.name,
                p.ty,
                pin_tip(e, &p.ty, "out"),
                port_label(e, d, &p.name),
                port_color(&p.ty)
            )
        })
        .collect();
    let sel = if e.sel().as_deref() == Some(id.as_str()) { " sel" } else { "" };
    let del = e.t("ng.del");
    format!(
        r#"<div class="ng-node{sel} ng-c-{cat}" data-id="{id}" style="left:{x}px;top:{y}px;">
      <div class="ng-head"><span>{icon} {name}</span><button class="ng-del" title="{del}" aria-label="{del}">✕</button></div>
      <div class="ng-ports"><div>{ins}</div><div class="ng-outs">{outs}</div></div>
      <canvas class="ng-thumb" width="180" height="96"></canvas>
      <div class="ng-stat"></div>
    </div>"#,
        cat = d.cat,
        x = jstr(&get(n, "x")),
        y = jstr(&get(n, "y")),
        icon = d.icon,
        name = e.t(&format!("ng.n.{ty}")),
    )
}

fn render_nodes(e: &E) {
    let html: String = e.nodes().iter().map(|n| node_html(e, n)).collect();
    e.nodes_el.set_inner_html(&html);
    refresh_results(e);
    render_wires(e);
}

/// Mitte eines Anschlusses in Feld-Koordinaten
fn pin_pos(e: &E, node: &str, port: &str, dir: &str) -> Option<(f64, f64)> {
    let el = e
        .nodes_el
        .query_selector(&format!(r#".ng-pin.{dir}[data-node="{node}"][data-port="{port}"] i"#))
        .ok()
        .flatten()?;
    let (r, v) = (el.get_bounding_client_rect(), e.view.get_bounding_client_rect());
    let (cx, cy, cz) = e.cam.get();
    Some((
        (r.left() + r.width() / 2.0 - v.left() - cx) / cz,
        (r.top() + r.height() / 2.0 - v.top() - cy) / cz,
    ))
}

fn curve(a: (f64, f64), b: (f64, f64)) -> String {
    let dx = Math::max(40.0, (b.0 - a.0).abs() / 2.0);
    format!(
        "M{},{} C{},{} {},{} {},{}",
        js_str(a.0),
        js_str(a.1),
        js_str(a.0 + dx),
        js_str(a.1),
        js_str(b.0 - dx),
        js_str(b.1),
        js_str(b.0),
        js_str(b.1)
    )
}

fn render_wires(e: &E) {
    let mut parts = String::new();
    for (i, l) in e.links().iter().enumerate() {
        let (from, out, to, inp) = (
            jstr(&get(l, "from")),
            jstr(&get(l, "out")),
            jstr(&get(l, "to")),
            jstr(&get(l, "inp")),
        );
        let (Some(a), Some(b)) = (pin_pos(e, &from, &out, "out"), pin_pos(e, &to, &inp, "in")) else {
            continue;
        };
        let ty = e
            .node(&from)
            .and_then(|n| e.def(&jstr(&get(&n, "type"))).cloned())
            .and_then(|d| d.outputs.iter().find(|p| p.name == out).map(|p| p.ty.clone()))
            .unwrap_or_default();
        let c = curve(a, b);
        parts.push_str(&format!(
            r#"<path class="ng-wire-hit" data-link="{i}" d="{c}"/><path class="ng-wire" d="{c}" stroke="{}"/>"#,
            port_color(&ty)
        ));
    }
    if let Some(t) = e.temp.borrow().as_ref() {
        parts.push_str(&format!(
            r#"<path class="ng-wire temp" d="{}" stroke="{}"/>"#,
            curve(t.from, t.to),
            port_color(&t.ty)
        ));
    }
    e.svg.set_inner_html(&parts);
}

/// Vorschaubilder und Zeile darunter (beim Aufrufer: was ein Knoten ausgibt)
fn refresh_results(e: &E) {
    let res = e.results.borrow().clone();
    for n in e.nodes() {
        let id = jstr(&get(&n, "id"));
        let Some(el) = e.node_el(&id) else { continue };
        if let Ok(Some(cv)) = el.query_selector("canvas") {
            e.h.call("draw", &[cv.into(), id.as_str().into(), res.clone()]);
        }
        let st = e.h.call("status", &[id.as_str().into(), res.clone()]);
        if let Ok(Some(se)) = el.query_selector(".ng-stat") {
            se.set_text_content(Some(&jstr(&get(&st, "text"))));
            se.set_class_name(&format!("ng-stat {}", jstr(&get(&st, "cls"))));
        }
    }
    let big = e.side.query_selector(".ng-big").ok().flatten();
    if let (Some(big), Some(s)) = (big, e.sel()) {
        if e.node(&s).is_some() {
            e.h.call("draw", &[big.into(), s.as_str().into(), res]);
        }
    }
}

// ------------------------------------------------------------------ Einstellungen (rechts)

fn linked(e: &E, id: &str, key: &str) -> bool {
    e.links().iter().any(|l| jstr(&get(l, "to")) == id && jstr(&get(l, "inp")) == key)
}

fn param_html(e: &E, n: &JsValue, p: &Param) -> String {
    let id = jstr(&get(n, "id"));
    let label = format!("<span>{}</span>", e.param_label(p));
    let params = get(n, "params");
    let v = get(&params, &p.key);
    match p.kind.as_str() {
        "button" => {
            let shapes = get(&params, "shapes");
            let cnt = if Array::is_array(&shapes) {
                Array::from(&shapes).length()
            } else {
                0
            };
            format!(
                r#"<button class="btn-secondary ng-take" data-key="{}">📥 {}</button>
        <div class="dlg-hint">{}</div>"#,
                p.key,
                e.t("ng.take"),
                if cnt > 0 {
                    e.tv("ng.taken", &[("n", cnt.into())])
                } else {
                    e.t("ng.takeNone")
                }
            )
        }
        "check" => format!(
            r#"<label class="eng-ck"><input type="checkbox" data-key="{}" {}> {}</label>"#,
            p.key,
            if v.is_truthy() { "checked" } else { "" },
            e.param_label(p)
        ),
        "text" => format!(
            r#"<label class="ng-col">{label}<textarea class="prop-input ng-text" data-key="{}" rows="2" maxlength="{MAX_TEXT}">{}</textarea></label>"#,
            p.key,
            esc(&if v.is_null() || v.is_undefined() { String::new() } else { jstr(&v) })
        ),
        "select" => {
            let opts: String = arr(&e.h.call("options", &[id.as_str().into(), p.key.as_str().into()]))
                .iter()
                .map(|o| {
                    let ov = get(o, "value");
                    format!(
                        r#"<option value="{}" {}>{}</option>"#,
                        esc(&jstr(&ov)),
                        if ov == v { "selected" } else { "" },
                        esc(&jstr(&get(o, "label")))
                    )
                })
                .collect();
            format!(
                r#"<label class="ng-row">{label}<select class="prop-input" data-key="{}">
        {opts}</select></label>"#,
                p.key
            )
        }
        "number" => {
            if p.port && linked(e, &id, &p.key) {
                return format!(
                    r#"<label class="ng-row">{label}<span class="dlg-hint">← {}</span></label>"#,
                    e.t("ng.linked")
                );
            }
            let has = |v: &JsValue| !v.is_undefined();
            format!(
                r#"<label class="ng-row">{label}<input type="number" class="prop-input" data-key="{}" value="{}"
        {} {} step="{}"></label>"#,
                p.key,
                esc(&jstr(&v)),
                if has(&p.min_js) {
                    format!(r#"min="{}""#, jstr(&p.min_js))
                } else {
                    String::new()
                },
                if has(&p.max_js) {
                    format!(r#"max="{}""#, jstr(&p.max_js))
                } else {
                    String::new()
                },
                if p.step.is_null() || p.step.is_undefined() {
                    "any".to_string()
                } else {
                    jstr(&p.step)
                }
            )
        }
        _ => String::new(),
    }
}

fn render_side(e: &E) {
    let Some(n) = e.sel().and_then(|s| e.node(&s)) else {
        e.side
            .set_inner_html(&format!(r#"<div class="dlg-hint">{}</div>"#, e.t("ng.noSel")));
        return;
    };
    let id = jstr(&get(&n, "id"));
    let ty = jstr(&get(&n, "type"));
    let Some(d) = e.def(&ty).cloned() else { return };
    // sichtbare Einstellungen (ohne „data“, mit erfüllter Bedingung) sagt der Aufrufer
    let shown: Vec<String> = arr(&e.h.call("shownParams", &[id.as_str().into()])).iter().map(jstr).collect();
    let ps: Vec<&Param> = d.params.iter().filter(|p| shown.contains(&p.key)).collect();
    let body: String = ps.iter().map(|p| param_html(e, &n, p)).collect();
    e.side.set_inner_html(&format!(
        r#"
      <div class="ng-side-title">{} {}</div>
      <div class="dlg-hint">{}</div>
      {body}
      <canvas class="ng-big"></canvas>"#,
        d.icon,
        e.t(&format!("ng.n.{ty}")),
        e.t(&format!("ng.d.{ty}"))
    ));
    if let Ok(list) = e.side.query_selector_all("[data-key]") {
        for i in 0..list.length() {
            let Some(el) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            if el.tag_name() == "BUTTON" {
                continue;
            }
            let typing = el.tag_name() == "TEXTAREA" || el.dyn_ref::<HtmlInputElement>().is_some_and(|i| i.type_() == "number");
            let (e2, n2, d2, el2) = (e.clone(), n.clone(), d.clone(), el.clone());
            listen::<web_sys::Event>(&el, if typing { "input" } else { "change" }, move |_| {
                let key = el2.dataset().get("key").unwrap_or_default();
                let Some(p) = d2.params.iter().find(|x| x.key == key) else { return };
                let params = get(&n2, "params");
                let value = get(&el2, "value");
                let set = |v: JsValue| {
                    let _ = Reflect::set(&params, &p.key.as_str().into(), &v);
                };
                if p.kind == "number" {
                    let v = js_sys::parse_float(&jstr(&value));
                    if !v.is_finite() {
                        return;
                    }
                    mark(&e2, &format!("p:{}:{}", jstr(&get(&n2, "id")), p.key));
                    set(Math::min(p.max.unwrap_or(f64::INFINITY), Math::max(p.min.unwrap_or(f64::NEG_INFINITY), v)).into());
                    changed(&e2, false);
                    return;
                }
                mark(&e2, &format!("p:{}:{}", jstr(&get(&n2, "id")), p.key));
                if p.kind == "text" {
                    let s = el2
                        .dyn_ref::<HtmlTextAreaElement>()
                        .map(|t| t.value())
                        .unwrap_or_else(|| jstr(&value));
                    set(JsString::from(s).slice(0, MAX_TEXT).into());
                } else if p.kind == "check" {
                    set(el2.dyn_ref::<HtmlInputElement>().is_some_and(|i| i.checked()).into());
                } else {
                    set(value);
                }
                // Einstellungen, die andere ein-/ausblenden (z. B. Verfahren → Zellgröße)
                if p.kind == "select" && d2.any_when {
                    render_side(&e2);
                }
                changed(&e2, false);
            });
        }
    }
    if let Ok(Some(take)) = e.side.query_selector(".ng-take") {
        let (e2, n2) = (e.clone(), n.clone());
        listen::<MouseEvent>(&take, "click", move |_| {
            let sel = e2.h.call("selFresh", &[]);
            if arr(&sel).is_empty() {
                e2.h.log(&e2.t("ng.takeNone"));
                return;
            }
            mark(&e2, "");
            let _ = Reflect::set(&get(&n2, "params"), &"shapes".into(), &sel);
            render_side(&e2);
            changed(&e2, false);
        });
    }
    refresh_results(e);
}

// ------------------------------------------------------------------ Rechnen, Rückgängig

fn sync_undo(e: &E) {
    let _ = Reflect::set(&e.undo_btn, &"disabled".into(), &(!e.h.call("canUndo", &[]).is_truthy()).into());
    let _ = Reflect::set(&e.redo_btn, &"disabled".into(), &(!e.h.call("canRedo", &[]).is_truthy()).into());
}
/// Vor jeder Änderung aufrufen (gleicher tag kurz hintereinander = ein Schritt, z. B. Tippen in einem Feld)
fn mark(e: &E, tag: &str) {
    e.h.call("mark", &[tag.into()]);
    sync_undo(e);
}

fn changed(e: &E, structure: bool) {
    e.h.call("remember", &[]);
    if structure {
        render_nodes(e);
    }
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(e.eval_timer.get());
    }
    let e2 = e.clone();
    e.eval_timer.set(later(60, move || {
        let id = e2.eval_id.get() + 1;
        e2.eval_id.set(id);
        let p = e2.h.call("evaluate", &[]);
        spawn_local(async move {
            let Ok(p) = p.dyn_into::<Promise>() else { return };
            let Ok(r) = JsFuture::from(p).await else { return };
            if id != e2.eval_id.get() || !e2.ov.is_connected() {
                return;
            }
            *e2.results.borrow_mut() = r;
            refresh_results(&e2);
        });
    }));
}

async fn apply(e: E) {
    let outs: Vec<JsValue> = e.nodes().into_iter().filter(|n| jstr(&get(n, "type")) == "output").collect();
    if outs.is_empty() {
        e.h.log(&e.t("ng.noOutput"));
        return;
    }
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(e.eval_timer.get());
    }
    let Ok(p) = e.h.call("evaluate", &[]).dyn_into::<Promise>() else {
        return;
    };
    let Ok(r) = JsFuture::from(p).await else { return };
    *e.results.borrow_mut() = r.clone();
    refresh_results(&e);
    if let Ok(p) = e.h.call("place", &[r]).dyn_into::<Promise>() {
        let _ = JsFuture::from(p).await;
    }
}

// ------------------------------------------------------------------ Knoten anlegen, löschen, wählen

fn to_world(e: &E, cx: f64, cy: f64) -> (f64, f64) {
    let v = e.view.get_bounding_client_rect();
    let (x, y, z) = e.cam.get();
    ((cx - v.left() - x) / z, (cy - v.top() - y) / z)
}
fn height_of(e: &E, n: &JsValue) -> f64 {
    let h = e.node_el(&jstr(&get(n, "id"))).map(|el| el.offset_height()).unwrap_or(0);
    if h != 0 {
        h as f64
    } else {
        220.0
    }
}
fn set_xy(n: &JsValue, x: f64, y: f64) {
    let _ = Reflect::set(n, &"x".into(), &x.into());
    let _ = Reflect::set(n, &"y".into(), &y.into());
}

/// Liegt an dieser Stelle schon ein Knoten, weiter nach unten rücken
fn free_spot(e: &E, n: &JsValue) {
    let id = jstr(&get(n, "id"));
    for _ in 0..40 {
        let (nx, ny) = (num(n, "x"), num(n, "y"));
        let hit = e.nodes().into_iter().find(|o| {
            jstr(&get(o, "id")) != id
                && (num(o, "x") - nx).abs() < 210.0
                && ny < num(o, "y") + height_of(e, o) + 10.0
                && ny + 200.0 > num(o, "y")
        });
        let Some(hit) = hit else { return };
        let _ = Reflect::set(n, &"y".into(), &(num(&hit, "y") + height_of(e, &hit) + 20.0).into());
    }
}

/// Leitung vom losen Ende an den neuen Knoten: erster passender Ein- bzw. Ausgang
fn wire_to(e: &E, w: &Wire, id: &str) -> bool {
    if w.dir == "out" {
        let inp = e.h.call("fitting", &[w.node.as_str().into(), w.port.as_str().into(), id.into()]);
        return inp.as_string().is_some_and(|s| !s.is_empty())
            && e.h
                .call("connect", &[w.node.as_str().into(), w.port.as_str().into(), id.into(), inp])
                .is_truthy();
    }
    let out = e.node(id).and_then(|n| {
        e.def(&jstr(&get(&n, "type")))
            .and_then(|d| d.outputs.iter().find(|p| p.ty == w.ty).cloned())
    });
    match out {
        Some(o) => {
            e.h.call(
                "connect",
                &[id.into(), o.name.as_str().into(), w.node.as_str().into(), w.port.as_str().into()],
            )
            .is_truthy()
        }
        None => false,
    }
}

/// Neuer Knoten. Mit x/y: genau dort (lose, oder an der Leitung `wire`).
/// Ohne: hinter den gewählten Knoten gehängt, wenn er passt – sonst lose in die Mitte des Felds.
fn add_node(e: &E, ty: &str, at: Option<(f64, f64)>, wire: Option<&Wire>) {
    if e.def(ty).is_none() {
        return;
    }
    mark(e, "");
    let n = e.h.call("create", &[ty.into()]);
    if n.is_null() || n.is_undefined() {
        return;
    }
    get(&e.g, "nodes").unchecked_into::<Array>().push(&n);
    let id = jstr(&get(&n, "id"));
    let sel = e.sel().and_then(|s| e.node(&s));
    let mut placed = false;
    if let Some((x, y)) = at {
        set_xy(&n, Math::round(x), Math::round(y));
        if let Some(w) = wire {
            wire_to(e, w, &id);
        }
        placed = true;
    } else if let Some(s) = &sel {
        let sid = jstr(&get(s, "id"));
        let res = e.h.call("attachAfter", &[sid.as_str().into(), n.clone()]);
        if !res.is_null() && !res.is_undefined() {
            set_xy(&n, num(s, "x") + NODE_STEP, num(s, "y"));
            let moved = get(&res, "moved");
            let m = moved.as_string().and_then(|mid| e.node(&mid));
            // dazwischen gesetzt: alles dahinter rückt nach rechts
            if let Some(m) = m {
                if num(&m, "x") < num(&n, "x") + NODE_STEP - 10.0 {
                    let dx = num(&n, "x") + NODE_STEP - num(&m, "x");
                    for d in arr(&e.h.call("downstream", &[get(&m, "id")])) {
                        if let Some(k) = e.node(&jstr(&d)) {
                            if jstr(&get(&k, "id")) != id {
                                let _ = Reflect::set(&k, &"x".into(), &(num(&k, "x") + dx).into());
                            }
                        }
                    }
                }
            }
            placed = true;
        } else if e.h.call("attachBefore", &[sid.as_str().into(), n.clone()]).is_truthy() {
            set_xy(&n, num(s, "x") - NODE_STEP, num(s, "y"));
            placed = true;
        }
        if placed {
            free_spot(e, &n);
        }
    }
    if !placed {
        let v = e.view.get_bounding_client_rect();
        let c = to_world(e, v.left() + v.width() / 2.0, v.top() + v.height() / 3.0);
        let k = (e.nodes().len() % 5) as f64 * 14.0;
        set_xy(&n, Math::round(c.0 - 90.0 + k), Math::round(c.1 + k));
    }
    *e.selected.borrow_mut() = Some(id.clone());
    changed(e, true);
    render_side(e);
    // liegt der neue Knoten außerhalb des sichtbaren Felds: alles zeigen
    if let Some(r) = e.node_el(&id).map(|el| el.get_bounding_client_rect()) {
        let v = e.view.get_bounding_client_rect();
        if r.left() < v.left() || r.right() > v.right() || r.top() < v.top() || r.bottom() > v.bottom() {
            fit(e);
            render_wires(e);
        }
    }
}

fn delete_node(e: &E, id: &str) {
    mark(e, "");
    e.h.call("remove", &[id.into()]);
    if e.sel().as_deref() == Some(id) {
        *e.selected.borrow_mut() = None;
    }
    changed(e, true);
    render_side(e);
}

fn duplicate_node(e: &E, id: &str) {
    if e.node(id).is_none() {
        return;
    }
    mark(e, "");
    let c = e.h.call("clone", &[id.into()]);
    get(&e.g, "nodes").unchecked_into::<Array>().push(&c);
    free_spot(e, &c);
    *e.selected.borrow_mut() = Some(jstr(&get(&c, "id")));
    changed(e, true);
    render_side(e);
}

fn select(e: &E, id: Option<String>) {
    if e.sel() == id {
        return;
    }
    *e.selected.borrow_mut() = id.clone();
    if let Ok(list) = e.nodes_el.query_selector_all(".ng-node") {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) {
                let _ = el.class_list().toggle_with_force("sel", el.dataset().get("id") == id);
            }
        }
    }
    render_side(e);
}

fn undo_redo(e: &E, redo: bool) {
    if !e.h.call(if redo { "redo" } else { "undo" }, &[]).is_truthy() {
        return;
    }
    if let Some(s) = e.sel() {
        if e.node(&s).is_none() {
            *e.selected.borrow_mut() = None;
        }
    }
    sync_undo(e);
    changed(e, true);
    render_side(e);
}

// ------------------------------------------------------------------ Knoten-Liste links

fn filter_palette(e: &E) {
    let mut cats: Vec<String> = vec![];
    let text = e.search.value();
    if let Ok(list) = e.ov.query_selector_all(".ng-add") {
        for i in 0..list.length() {
            let Some(b) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let ty = b.dataset().get("type").unwrap_or_default();
            let hit = e.def(&ty).is_some_and(|d| e.matches(d, &text));
            b.set_hidden(!hit);
            if hit {
                cats.push(b.dataset().get("cat").unwrap_or_default());
            }
        }
    }
    if let Ok(list) = e.ov.query_selector_all(".ng-cat") {
        for i in 0..list.length() {
            if let Some(c) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) {
                c.set_hidden(!cats.contains(&c.dataset().get("cat").unwrap_or_default()));
            }
        }
    }
    if let Some(n) = e.q(".ng-none") {
        n.set_hidden(!cats.is_empty());
    }
    if let Some(n) = e.q(".ng-pal-tip") {
        n.set_hidden(!String::from(JsString::from(text).trim()).is_empty());
    }
}

// ------------------------------------------------------------------ Schnell-Liste auf dem Feld

fn close_quick(e: &E) -> bool {
    match e.quick.borrow_mut().take() {
        Some(q) => {
            q.remove();
            true
        }
        None => false,
    }
}

fn open_quick(e: &E, cx: f64, cy: f64, wire: Option<Wire>) {
    close_quick(e);
    let at = to_world(e, cx, cy);
    let fits = |d: &Def| match &wire {
        None => true,
        Some(w) if w.dir == "out" => d.node_inputs().iter().any(|p| p.ty == w.ty),
        Some(w) => d.outputs.iter().any(|p| p.ty == w.ty),
    };
    let all: Vec<Def> = e
        .cats
        .iter()
        .flat_map(|c| e.defs.iter().filter(move |d| &d.cat == c && fits(d)).cloned())
        .collect();
    let Ok(el) = doc().create_element("div").map(|x| x.unchecked_into::<HtmlElement>()) else {
        return;
    };
    el.set_class_name("ng-quick");
    let s = e.t("ng.ui.search");
    el.set_inner_html(&format!(
        r#"<input type="search" class="prop-input" placeholder="{s}" aria-label="{s}">
      {}
      <div class="ng-quick-list"></div>"#,
        match &wire {
            Some(w) => format!(
                r#"<div class="dlg-hint">{}</div>"#,
                e.tv("ng.ui.quickFor", &[("type", e.t(&format!("ng.ui.type.{}", w.ty)).into())])
            ),
            None => String::new(),
        }
    ));
    let v = e.view.get_bounding_client_rect();
    let _ = el.style().set_property(
        "left",
        &format!("{}px", js_str(Math::max(4.0, Math::min(v.width() - 264.0, cx - v.left())))),
    );
    let _ = el.style().set_property(
        "top",
        &format!("{}px", js_str(Math::max(4.0, Math::min(v.height() - 330.0, cy - v.top())))),
    );
    let _ = e.view.append_child(&el);
    *e.quick.borrow_mut() = Some(el.clone());
    let (Some(input), Some(list)) = (
        el.query_selector("input")
            .ok()
            .flatten()
            .and_then(|x| x.dyn_into::<HtmlInputElement>().ok()),
        el.query_selector(".ng-quick-list")
            .ok()
            .flatten()
            .and_then(|x| x.dyn_into::<HtmlElement>().ok()),
    ) else {
        return;
    };
    let hits: Rc<RefCell<Vec<Def>>> = Rc::new(RefCell::new(vec![]));
    let active = Rc::new(Cell::new(0usize));
    let all = Rc::new(all);
    let render = {
        let (e, input, list, hits, active, all) = (e.clone(), input.clone(), list.clone(), hits.clone(), active.clone(), all.clone());
        Rc::new(move || {
            let h: Vec<Def> = all.iter().filter(|d| e.matches(d, &input.value())).cloned().collect();
            active.set(active.get().min(h.len().saturating_sub(1)));
            list.set_inner_html(&if h.is_empty() {
                format!(r#"<div class="dlg-hint">{}</div>"#, e.t("ng.ui.noHit"))
            } else {
                h.iter()
                    .enumerate()
                    .map(|(i, d)| {
                        format!(
                            r#"<button class="ng-quick-item{}" data-i="{i}">
        <span>{}</span><div><b>{}</b><small>{}</small></div></button>"#,
                            if i == active.get() { " on" } else { "" },
                            d.icon,
                            e.t(&format!("ng.n.{}", d.ty)),
                            e.t(&format!("ng.d.{}", d.ty))
                        )
                    })
                    .collect()
            });
            *hits.borrow_mut() = h;
            if let Ok(Some(on)) = list.query_selector(".on") {
                let o = web_sys::ScrollIntoViewOptions::new();
                o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                on.scroll_into_view_with_scroll_into_view_options(&o);
            }
        })
    };
    let choose = {
        let (e, wire) = (e.clone(), wire.clone());
        Rc::new(move |d: Option<Def>| {
            let Some(d) = d else { return };
            close_quick(&e);
            // an einer Leitung zum Eingang: der neue Knoten liegt links vom losen Ende
            let left = if wire.as_ref().is_some_and(|w| w.dir == "in") { 200.0 } else { 0.0 };
            add_node(&e, &d.ty, Some((at.0 - left, at.1 - 40.0)), wire.as_ref());
            focus_quiet(&e.view);
        })
    };
    {
        let (render, active) = (render.clone(), active.clone());
        listen::<web_sys::Event>(&input, "input", move |_| {
            active.set(0);
            render();
        });
    }
    {
        let (render, active, hits, choose) = (render.clone(), active.clone(), hits.clone(), choose.clone());
        listen::<KeyboardEvent>(&input, "keydown", move |ev| {
            let k = ev.key();
            if k == "ArrowDown" || k == "ArrowUp" {
                ev.prevent_default();
                let n = hits.borrow().len();
                let a = active.get();
                active.set(if n == 0 {
                    0
                } else if k == "ArrowDown" {
                    (a + 1) % n
                } else {
                    (a + n - 1) % n
                });
                render();
            } else if k == "Enter" {
                ev.prevent_default();
                let d = hits.borrow().get(active.get()).cloned();
                choose(d);
            }
        });
    }
    {
        let (hits, choose) = (hits.clone(), choose.clone());
        listen::<MouseEvent>(&list, "click", move |ev| {
            if let Some(b) = closest(&ev.target(), ".ng-quick-item") {
                let i = b.dataset().get("i").and_then(|s| s.parse::<usize>().ok()).unwrap_or(usize::MAX);
                let d = hits.borrow().get(i).cloned();
                choose(d);
            }
        });
    }
    render();
    let o = web_sys::FocusOptions::new();
    o.set_prevent_scroll(true);
    let _ = input.focus_with_options(&o);
}

// ------------------------------------------------------------------ Maus auf dem Feld

/// Beim Ziehen einer Leitung: passende Anschlüsse hervorheben, die anderen abblenden
fn mark_pins(e: &E, w: Option<&Wire>) {
    let _ = e.view.class_list().toggle_with_force("ng-wiring", w.is_some());
    let Ok(list) = e.nodes_el.query_selector_all(".ng-pin") else {
        return;
    };
    for i in 0..list.length() {
        let Some(pin) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let mut ok = false;
        if let Some(w) = w {
            let dir = if pin.class_list().contains("in") { "in" } else { "out" };
            let other = pin.dataset().get("node").unwrap_or_default();
            ok = dir != w.dir
                && pin.dataset().get("type").as_deref() == Some(w.ty.as_str())
                && other != w.node
                && !(if w.dir == "out" {
                    e.h.call("cycle", &[w.node.as_str().into(), other.as_str().into()])
                } else {
                    e.h.call("cycle", &[other.as_str().into(), w.node.as_str().into()])
                })
                .is_truthy();
        }
        let _ = pin.class_list().toggle_with_force("ok", ok);
    }
}

fn on_down(e: &E, ev: MouseEvent) {
    let tgt = ev.target();
    if closest(&tgt, ".ng-quick").is_some() {
        return;
    }
    close_quick(e);
    if closest(&tgt, ".ng-legend").is_some() {
        return;
    }
    focus_quiet(&e.view);
    if closest(&tgt, ".ng-del").is_some() {
        return;
    }
    let (cx, cy) = (ev.client_x() as f64, ev.client_y() as f64);
    if let Some(pin) = closest(&tgt, ".ng-pin").filter(|_| ev.button() == 0) {
        ev.prevent_default();
        let ds = pin.dataset();
        let (mut node, mut port) = (ds.get("node").unwrap_or_default(), ds.get("port").unwrap_or_default());
        let mut dir: &'static str = if pin.class_list().contains("in") { "in" } else { "out" };
        let ty = ds.get("type").unwrap_or_default();
        if dir == "in" {
            // Eingang mit Leitung: Leitung lösen und am anderen Ende weiterziehen
            let links = e.links();
            if let Some(l) = links
                .iter()
                .find(|x| jstr(&get(x, "to")) == node && jstr(&get(x, "inp")) == port)
                .cloned()
            {
                mark(e, "");
                let rest: Array = links.iter().filter(|x| **x != l).collect();
                let _ = Reflect::set(&e.g, &"links".into(), &rest);
                node = jstr(&get(&l, "from"));
                port = jstr(&get(&l, "out"));
                dir = "out";
                changed(e, false);
                if e.sel().is_some() {
                    render_side(e);
                }
            }
        }
        let w = Wire {
            node: node.clone(),
            port: port.clone(),
            dir,
            ty: ty.clone(),
        };
        mark_pins(e, Some(&w));
        *e.drag.borrow_mut() = Some(Drag::Wire(w));
        let a = pin_pos(e, &node, &port, dir).unwrap_or((f64::NAN, f64::NAN));
        let m = to_world(e, cx, cy);
        *e.temp.borrow_mut() = Some(if dir == "out" {
            Temp { from: a, to: m, ty }
        } else {
            Temp { from: m, to: a, ty }
        });
        render_wires(e);
        return;
    }
    let el = closest(&tgt, ".ng-node");
    if let Some(el) = el.as_ref().filter(|_| ev.button() == 0) {
        let id = el.dataset().get("id").unwrap_or_default();
        let Some(n) = e.node(&id) else { return };
        select(e, Some(id.clone()));
        if closest(&tgt, ".ng-head").is_some() {
            ev.prevent_default();
            let p = to_world(e, cx, cy);
            let nel = e.node_el(&id).unwrap_or_else(|| el.clone());
            *e.drag.borrow_mut() = Some(Drag::Node {
                dx: p.0 - num(&n, "x"),
                dy: p.1 - num(&n, "y"),
                node: n,
                el: nel,
                marked: false,
            });
        }
        return;
    }
    if let Some(wire) = tgt
        .as_ref()
        .and_then(|t| t.dyn_ref::<Element>())
        .and_then(|t| t.closest(".ng-wire-hit").ok().flatten())
        .filter(|_| ev.button() == 0)
    {
        mark(e, "");
        let i = wire
            .get_attribute("data-link")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        mcall(&get(&e.g, "links"), "splice", &[i.into(), 1.into()]);
        changed(e, false);
        render_wires(e);
        render_side(e);
        return;
    }
    ev.prevent_default();
    if ev.button() == 0 && el.is_none() {
        select(e, None);
    }
    e.panned.set(false);
    let (x, y, _) = e.cam.get();
    *e.drag.borrow_mut() = Some(Drag::Pan {
        sx: cx,
        sy: cy,
        cx: x,
        cy: y,
    });
    let _ = e.view.style().set_property("cursor", "grabbing");
}

fn empty_spot(ev: &MouseEvent) -> bool {
    closest(&ev.target(), ".ng-node, .ng-wire-hit, .ng-quick, .ng-legend").is_none()
        && ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest(".ng-wire-hit").ok().flatten())
            .is_none()
}

fn on_move(e: &E, ev: MouseEvent) {
    let (cx, cy) = (ev.client_x() as f64, ev.client_y() as f64);
    let mut d = e.drag.borrow_mut();
    match d.as_mut() {
        None => {}
        Some(Drag::Pan { sx, sy, cx: ox, cy: oy }) => {
            if Math::hypot(cx - *sx, cy - *sy) > 4.0 {
                e.panned.set(true);
            }
            let z = e.cam.get().2;
            e.cam.set((*ox + cx - *sx, *oy + cy - *sy, z));
            drop(d);
            apply_cam(e);
        }
        Some(Drag::Node { node, dx, dy, el, marked }) => {
            let first = !*marked;
            *marked = true;
            let (node, dx, dy, el) = (node.clone(), *dx, *dy, el.clone());
            drop(d);
            if first {
                mark(e, "");
            }
            let p = to_world(e, cx, cy);
            set_xy(&node, Math::round(p.0 - dx), Math::round(p.1 - dy));
            let _ = el.style().set_property("left", &format!("{}px", jstr(&get(&node, "x"))));
            let _ = el.style().set_property("top", &format!("{}px", jstr(&get(&node, "y"))));
            render_wires(e);
        }
        Some(Drag::Wire(w)) => {
            let out = w.dir == "out";
            drop(d);
            let p = to_world(e, cx, cy);
            let has = {
                let mut t = e.temp.borrow_mut();
                match t.as_mut() {
                    Some(t) => {
                        if out {
                            t.to = p;
                        } else {
                            t.from = p;
                        }
                        true
                    }
                    None => false,
                }
            };
            if has {
                render_wires(e);
            }
        }
    }
}

/// Nach einer neuen Leitung: Stand davor für „Rückgängig“ merken, neu rechnen
fn wired(e: &E, before: &JsValue) {
    let now = get(&e.g, "links");
    let _ = Reflect::set(&e.g, &"links".into(), before);
    mark(e, "");
    let _ = Reflect::set(&e.g, &"links".into(), &now);
    changed(e, false);
    render_side(e);
}
fn links_copy(e: &E) -> JsValue {
    JSON::stringify(&get(&e.g, "links"))
        .ok()
        .and_then(|s| JSON::parse(&String::from(s)).ok())
        .unwrap_or(JsValue::UNDEFINED)
}

fn on_up(e: &E, ev: MouseEvent) {
    let Some(d) = e.drag.borrow_mut().take() else { return };
    let _ = e.view.style().set_property("cursor", "");
    match d {
        Drag::Node { .. } => {
            e.h.call("remember", &[]);
        }
        Drag::Pan { .. } => {}
        Drag::Wire(w) => {
            *e.temp.borrow_mut() = None;
            mark_pins(e, None);
            let under = doc().element_from_point(ev.client_x() as f32, ev.client_y() as f32);
            let pin = under
                .as_ref()
                .and_then(|u| u.closest(".ng-pin").ok().flatten())
                .and_then(|x| x.dyn_into::<HtmlElement>().ok());
            let on_node = under
                .as_ref()
                .and_then(|u| u.closest(".ng-node").ok().flatten())
                .and_then(|x| x.dyn_into::<HtmlElement>().ok());
            if let Some(pin) = pin.filter(|p| e.ov.contains(Some(p))) {
                let dir2 = if pin.class_list().contains("in") { "in" } else { "out" };
                let before = links_copy(e);
                let (pn, pp) = (
                    pin.dataset().get("node").unwrap_or_default(),
                    pin.dataset().get("port").unwrap_or_default(),
                );
                let ok = if w.dir == "out" && dir2 == "in" {
                    e.h.call("connect", &[w.node.as_str().into(), w.port.as_str().into(), pn.into(), pp.into()])
                        .is_truthy()
                } else if w.dir == "in" && dir2 == "out" {
                    e.h.call("connect", &[pn.into(), pp.into(), w.node.as_str().into(), w.port.as_str().into()])
                        .is_truthy()
                } else {
                    false
                };
                if ok {
                    wired(e, &before);
                }
            } else if let Some(on) = on_node.filter(|o| e.ov.contains(Some(o)) && o.dataset().get("id").as_deref() != Some(w.node.as_str()))
            {
                // auf dem Knoten losgelassen: erster passender Anschluss
                let before = links_copy(e);
                if wire_to(e, &w, &on.dataset().get("id").unwrap_or_default()) {
                    wired(e, &before);
                }
            } else if under.is_some_and(|u| e.view.contains(Some(&u)) && u.closest(".ng-legend").ok().flatten().is_none()) {
                // im Leeren losgelassen: Knoten vorschlagen, die an diese Leitung passen
                open_quick(e, ev.client_x() as f64, ev.client_y() as f64, Some(w));
            }
            render_wires(e);
        }
    }
}

fn on_wheel(e: &E, ev: WheelEvent) {
    if closest(&ev.target(), ".ng-quick").is_some() {
        return;
    }
    ev.prevent_default();
    let v = e.view.get_bounding_client_rect();
    let (mx, my) = (ev.client_x() as f64 - v.left(), ev.client_y() as f64 - v.top());
    let (x, y, z0) = e.cam.get();
    let z = Math::min(2.5, Math::max(0.25, z0 * Math::exp(-ev.delta_y() * 0.0015)));
    e.cam.set((mx - (mx - x) * (z / z0), my - (my - y) * (z / z0), z));
    apply_cam(e);
}

fn fit(e: &E) {
    let nodes = e.nodes();
    if nodes.is_empty() {
        e.cam.set((20.0, 20.0, 1.0));
        apply_cam(e);
        return;
    }
    let els: Vec<HtmlElement> = e
        .nodes_el
        .query_selector_all(".ng-node")
        .map(|l| (0..l.length()).filter_map(|i| l.item(i).and_then(|x| x.dyn_into().ok())).collect())
        .unwrap_or_default();
    let or = |v: i32, d: f64| if v != 0 { v as f64 } else { d };
    let fold = |init: f64, f: &dyn Fn(f64, f64) -> f64, vals: &mut dyn Iterator<Item = f64>| vals.fold(init, f);
    let mn = |a: f64, b: f64| Math::min(a, b);
    let mx = |a: f64, b: f64| Math::max(a, b);
    let x0 = fold(f64::INFINITY, &mn, &mut nodes.iter().map(|n| num(n, "x")));
    let y0 = fold(f64::INFINITY, &mn, &mut nodes.iter().map(|n| num(n, "y")));
    let x1 = fold(
        f64::NEG_INFINITY,
        &mx,
        &mut nodes
            .iter()
            .enumerate()
            .map(|(i, n)| num(n, "x") + els.get(i).map(|el| or(el.offset_width(), 200.0)).unwrap_or(200.0)),
    );
    let y1 = fold(
        f64::NEG_INFINITY,
        &mx,
        &mut nodes
            .iter()
            .enumerate()
            .map(|(i, n)| num(n, "y") + els.get(i).map(|el| or(el.offset_height(), 200.0)).unwrap_or(200.0)),
    );
    let v = e.view.get_bounding_client_rect();
    let z = Math::min(
        1.2,
        Math::max(0.25, Math::min((v.width() - 40.0) / (x1 - x0), (v.height() - 40.0) / (y1 - y0))),
    );
    e.cam.set((
        (v.width() - (x1 - x0) * z) / 2.0 - x0 * z,
        (v.height() - (y1 - y0) * z) / 2.0 - y0 * z,
        z,
    ));
    apply_cam(e);
}

fn close(e: &E) {
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(e.eval_timer.get());
        for (ev, f) in e.win.borrow_mut().drain(..) {
            let _ = w.remove_event_listener_with_callback(ev, &f);
        }
    }
    e.eval_id.set(e.eval_id.get() + 1);
    e.h.call("remember", &[]);
    e.h.call("closeRecipe", &[]);
    e.ov.remove();
}

// ------------------------------------------------------------------ Öffnen

fn shell_html(e_t: &dyn Fn(&str) -> String, defs: &[Def], cats: &[String]) -> String {
    let t = e_t;
    let pal: String = cats
        .iter()
        .map(|c| {
            let items: String = defs
                .iter()
                .filter(|d| &d.cat == c)
                .map(|d| {
                    format!(
                        r#"<button class="ng-add" draggable="true" data-type="{ty}" data-cat="{c}" title="{tip}"><span>{icon}</span>{name}</button>"#,
                        ty = d.ty,
                        tip = t(&format!("ng.d.{}", d.ty)),
                        icon = d.icon,
                        name = t(&format!("ng.n.{}", d.ty))
                    )
                })
                .collect();
            format!(
                r#"<div class="ng-cat" data-cat="{c}">{}</div>
            {items}"#,
                t(&format!("ng.cat.{c}"))
            )
        })
        .collect();
    let legend: String = ["shapes", "image", "number"]
        .iter()
        .map(|ty| {
            format!(
                r#"<span><i style="--pc:{}"></i>{}</span>"#,
                port_color(ty),
                t(&format!("ng.ui.type.{ty}"))
            )
        })
        .collect();
    format!(
        r#"
    <div class="dlg-box ng-box" role="dialog" aria-label="{title}">
      <div class="ng-top">
        <h3>🔗 {title}</h3>
        <span class="dlg-hint ng-help">{hint}</span>
        <button id="ng-undo" class="btn-secondary" title="{undo}" aria-label="{undo}">↶</button>
        <button id="ng-redo" class="btn-secondary" title="{redo}" aria-label="{redo}">↷</button>
        <button id="ng-fit" class="btn-secondary" title="{fit}">⤢</button>
        <button id="ng-tpl-btn" class="btn-secondary">📚 {tpl}</button>
        <button id="ng-clear" class="btn-secondary">{clear}</button>
        <button id="ng-apply" class="btn-primary" title="{apply_tip}">▶ {apply}</button>
        <button id="ng-close" class="btn-secondary">{close}</button>
      </div>
      <div class="ng-main">
        <div class="ng-pal">
          <input type="search" class="prop-input ng-search" placeholder="{search}" aria-label="{search}">
          <div class="dlg-hint ng-pal-tip">{pal_tip}</div>
          {pal}
          <div class="dlg-hint ng-none" hidden>{no_hit}</div>
        </div>
        <div class="ng-view" tabindex="0">
          <div class="ng-world">
            <svg class="ng-wires" width="1" height="1"></svg>
            <div class="ng-nodes"></div>
          </div>
          <div class="ng-legend">
            {legend}
            <span class="ng-legend-tip">{legend_tip}</span>
          </div>
        </div>
        <div class="ng-side"></div>
      </div>
    </div>"#,
        title = t("ng.title"),
        hint = t("ng.hint"),
        undo = t("ng.ui.undo"),
        redo = t("ng.ui.redo"),
        fit = t("ng.fit"),
        tpl = t("ng.tpl.title"),
        clear = t("ng.clear"),
        apply_tip = t("ng.applyTip"),
        apply = t("ng.apply"),
        close = t("dlg.close"),
        search = t("ng.ui.search"),
        pal_tip = t("ng.ui.palTip"),
        no_hit = t("ng.ui.noHit"),
        legend_tip = t("ng.ui.legendTip"),
    )
}

/// Knoten-Editor öffnen. host: { t(k, vars), log(s), g (der Graph), cats: [Art], defs: [{ type, cat, icon, inputs, outputs,
///   params: [{ key, kind, min, max, step, port, label }], anyWhen }], shownParams(id) → [key], options(id, key) → [{ value, label }],
///   create(type) → Knoten, clone(id) → Knoten, remove(id), connect(from, out, to, inp) → bool, fitting(from, out, to) → Eingang|null,
///   cycle(from, to) → bool, attachAfter(id, Knoten) → { moved }|null, attachBefore(id, Knoten) → bool, downstream(id) → [id],
///   mark(tag), undo() / redo() → bool, canUndo(), canRedo(), remember(), evaluate() → Promise<Ergebnisse>,
///   place(Ergebnisse) → Promise (aufs Bett), draw(canvas, id, Ergebnisse), status(id, Ergebnisse) → { text, cls },
///   selFresh() → [Formen], recipe(box, onLoad(graph, name)), closeRecipe() → bool, preload() → Promise }
#[wasm_bindgen]
pub fn ng_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let d = doc();
    let g = get(&h.0, "g");
    let defs = defs_of(&get(&h.0, "defs"));
    let cats: Vec<String> = arr(&get(&h.0, "cats")).iter().map(jstr).collect();
    if let Some(old) = d.get_element_by_id("ng-overlay") {
        old.remove();
    }
    let ov: HtmlElement = d.create_element("div")?.dyn_into()?;
    ov.set_id("ng-overlay");
    ov.set_class_name("dlg-overlay");
    {
        let h2 = h.clone();
        ov.set_inner_html(&shell_html(&|k| h2.t(k), &defs, &cats));
    }
    d.body().ok_or("no body")?.append_child(&ov)?;
    let q = |sel: &str| -> Result<HtmlElement, JsValue> {
        ov.query_selector(sel)?
            .ok_or_else(|| JsValue::from_str(sel))?
            .dyn_into::<HtmlElement>()
            .map_err(|_| sel.into())
    };
    let first = arr(&get(&g, "nodes")).first().map(|n| jstr(&get(n, "id")));
    let e: E = Rc::new(Ed {
        view: q(".ng-view")?,
        world: q(".ng-world")?,
        nodes_el: q(".ng-nodes")?,
        side: q(".ng-side")?,
        svg: ov.query_selector(".ng-wires")?.ok_or("svg")?,
        undo_btn: q("#ng-undo")?,
        redo_btn: q("#ng-redo")?,
        search: q(".ng-search")?.dyn_into().map_err(|_| JsValue::from_str("search"))?,
        h,
        g,
        defs,
        cats,
        ov: ov.clone(),
        cam: Cell::new((0.0, 0.0, 1.0)),
        selected: RefCell::new(first),
        results: RefCell::new(js_sys::Map::new().into()),
        eval_id: Cell::new(0),
        eval_timer: Cell::new(0),
        temp: RefCell::new(None),
        drag: RefCell::new(None),
        panned: Cell::new(false),
        quick: RefCell::new(None),
        win: RefCell::new(vec![]),
    });

    // Knoten-Liste links
    {
        let e2 = e.clone();
        listen::<web_sys::Event>(&e.search, "input", move |_| filter_palette(&e2));
        let e2 = e.clone();
        listen::<KeyboardEvent>(&e.search, "keydown", move |ev| {
            if ev.key() != "Enter" {
                return;
            }
            let first = e2.ov.query_selector_all(".ng-add").ok().and_then(|l| {
                (0..l.length())
                    .filter_map(|i| l.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()))
                    .find(|b| !b.hidden())
            });
            if let Some(b) = first {
                add_node(&e2, &b.dataset().get("type").unwrap_or_default(), None, None);
                e2.search.select();
            }
        });
    }
    if let Ok(list) = ov.query_selector_all(".ng-add") {
        for i in 0..list.length() {
            let Some(b) = list.item(i).and_then(|x| x.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let ty = b.dataset().get("type").unwrap_or_default();
            let (e2, t2) = (e.clone(), ty.clone());
            listen::<MouseEvent>(&b, "click", move |_| add_node(&e2, &t2, None, None));
            listen::<DragEvent>(&b, "dragstart", move |ev| {
                if let Some(dt) = ev.data_transfer() {
                    let _ = dt.set_data("text/x-ng-node", &ty);
                }
            });
        }
    }
    listen::<DragEvent>(&e.view, "dragover", |ev| {
        if ev
            .data_transfer()
            .is_some_and(|dt| dt.types().includes(&"text/x-ng-node".into(), 0))
        {
            ev.prevent_default();
        }
    });
    {
        let e2 = e.clone();
        listen::<DragEvent>(&e.view, "drop", move |ev| {
            let ty = ev
                .data_transfer()
                .and_then(|dt| dt.get_data("text/x-ng-node").ok())
                .unwrap_or_default();
            if ty.is_empty() {
                return;
            }
            ev.prevent_default();
            let p = to_world(&e2, ev.client_x() as f64, ev.client_y() as f64);
            add_node(&e2, &ty, Some((p.0 - 90.0, p.1 - 14.0)), None);
        });
    }

    // Maus auf dem Feld
    {
        let e2 = e.clone();
        listen::<MouseEvent>(&e.view, "mousedown", move |ev| on_down(&e2, ev));
        let e2 = e.clone();
        listen::<MouseEvent>(&e.view, "contextmenu", move |ev| {
            ev.prevent_default();
            if !empty_spot(&ev) || e2.panned.get() {
                return;
            }
            *e2.drag.borrow_mut() = None;
            let _ = e2.view.style().set_property("cursor", "");
            open_quick(&e2, ev.client_x() as f64, ev.client_y() as f64, None);
        });
        let e2 = e.clone();
        listen::<MouseEvent>(&e.view, "dblclick", move |ev| {
            if empty_spot(&ev) {
                open_quick(&e2, ev.client_x() as f64, ev.client_y() as f64, None);
            }
        });
        let w = web_sys::window().ok_or("no window")?;
        let e2 = e.clone();
        let mv: Function = Closure::<dyn Fn(MouseEvent)>::new(move |ev| on_move(&e2, ev))
            .into_js_value()
            .unchecked_into();
        let e2 = e.clone();
        let up: Function = Closure::<dyn Fn(MouseEvent)>::new(move |ev| on_up(&e2, ev))
            .into_js_value()
            .unchecked_into();
        w.add_event_listener_with_callback("mousemove", &mv)?;
        w.add_event_listener_with_callback("mouseup", &up)?;
        e.win.borrow_mut().extend([("mousemove", mv), ("mouseup", up)]);
        let e2 = e.clone();
        let wh = Closure::<dyn Fn(WheelEvent)>::new(move |ev| on_wheel(&e2, ev)).into_js_value();
        let o = web_sys::AddEventListenerOptions::new();
        o.set_passive(false);
        e.view
            .add_event_listener_with_callback_and_add_event_listener_options("wheel", wh.unchecked_ref(), &o)?;
        let e2 = e.clone();
        listen::<MouseEvent>(&e.nodes_el, "click", move |ev| {
            if let Some(del) = closest(&ev.target(), ".ng-del") {
                if let Some(n) = del
                    .closest(".ng-node")
                    .ok()
                    .flatten()
                    .and_then(|x| x.dyn_into::<HtmlElement>().ok())
                {
                    delete_node(&e2, &n.dataset().get("id").unwrap_or_default());
                }
            }
        });
    }

    // Knöpfe
    let btn = |sel: &str, f: Box<dyn Fn()>| {
        if let Ok(b) = q(sel) {
            listen::<MouseEvent>(&b, "click", move |_| f());
        }
    };
    {
        let e2 = e.clone();
        btn("#ng-apply", Box::new(move || spawn_local(apply(e2.clone()))));
        let e2 = e.clone();
        btn("#ng-fit", Box::new(move || fit(&e2)));
        let e2 = e.clone();
        btn("#ng-undo", Box::new(move || undo_redo(&e2, false)));
        let e2 = e.clone();
        btn("#ng-redo", Box::new(move || undo_redo(&e2, true)));
        let e2 = e.clone();
        btn(
            "#ng-clear",
            Box::new(move || {
                if e2.nodes().is_empty() {
                    return;
                }
                let ok = web_sys::window()
                    .and_then(|w| w.confirm_with_message(&e2.t("ng.clearConfirm")).ok())
                    .unwrap_or(false);
                if !ok {
                    return;
                }
                mark(&e2, "");
                let _ = Reflect::set(&e2.g, &"nodes".into(), &Array::new());
                let _ = Reflect::set(&e2.g, &"links".into(), &Array::new());
                *e2.selected.borrow_mut() = None;
                changed(&e2, true);
                render_side(&e2);
            }),
        );
        let e2 = e.clone();
        btn(
            "#ng-tpl-btn",
            Box::new(move || {
                let e3 = e2.clone();
                let on_load =
                    Closure::<dyn Fn(JsValue, String)>::new(move |ng: JsValue, name: String| load_template(&e3, ng, &name)).into_js_value();
                if let Some(b) = e2.q(".ng-box") {
                    e2.h.call("recipe", &[b.into(), on_load]);
                }
            }),
        );
        let e2 = e.clone();
        btn("#ng-close", Box::new(move || close(&e2)));
    }
    // Bilder laden nach; Quellen „live“ rechnen neu, wenn sich auf dem Bett etwas ändert
    {
        let e2 = e.clone();
        let rd: Function = Closure::<dyn Fn()>::new(move || {
            let live = e2
                .nodes()
                .iter()
                .any(|n| jstr(&get(n, "type")) == "source" && get(&get(n, "params"), "live").is_truthy());
            if live {
                changed(&e2, false);
            } else {
                refresh_results(&e2);
            }
        })
        .into_js_value()
        .unchecked_into();
        web_sys::window()
            .ok_or("no window")?
            .add_event_listener_with_callback("cnc-redraw", &rd)?;
        e.win.borrow_mut().push(("cnc-redraw", rd));
    }
    // Tasten
    {
        let e2 = e.clone();
        listen::<KeyboardEvent>(&ov, "keydown", move |ev| {
            ev.stop_propagation();
            let in_field = closest(&ev.target(), "input, select, textarea").is_some();
            let cmd = ev.ctrl_key() || ev.meta_key();
            let key = lower(&ev.key());
            let sel = e2.sel();
            if ev.key() == "Escape" {
                if !close_quick(&e2) && !e2.h.call("closeRecipe", &[]).is_truthy() {
                    close(&e2);
                }
            } else if in_field {
                // in Feldern gelten die üblichen Tasten (auch Strg+Z für den Text)
            } else if (ev.key() == "Delete" || ev.key() == "Backspace") && sel.is_some() {
                ev.prevent_default();
                delete_node(&e2, &sel.unwrap_or_default());
            } else if cmd && key == "z" {
                ev.prevent_default();
                undo_redo(&e2, ev.shift_key());
            } else if cmd && key == "y" {
                ev.prevent_default();
                undo_redo(&e2, true);
            } else if cmd && key == "d" && sel.is_some() {
                ev.prevent_default();
                duplicate_node(&e2, &sel.unwrap_or_default());
            } else if cmd && key == "f" {
                ev.prevent_default();
                let _ = e2.search.focus();
                e2.search.select();
            }
        });
    }

    // Schon etwas auf dem Bett gewählt und noch nichts übernommen: gleich in die erste Quelle „Vom Bett“ legen
    let sources: Vec<JsValue> = e.nodes().into_iter().filter(|n| jstr(&get(n, "type")) == "source").collect();
    let has_shapes = |n: &JsValue| {
        let s = get(&get(n, "params"), "shapes");
        s.is_truthy() && get(&s, "length").as_f64().unwrap_or(0.0) != 0.0
    };
    if !sources.is_empty() && !sources.iter().any(has_shapes) {
        let pre = e.h.call("selFresh", &[]);
        let n = arr(&pre).len();
        if n > 0 {
            let _ = Reflect::set(&get(&sources[0], "params"), &"shapes".into(), &pre);
            e.h.log(&e.tv("ng.ui.autoTook", &[("n", (n as u32).into())]));
        }
    }
    // Auswahlliste der Formen-Bibliothek: nachladen und die Einstellungen danach neu zeigen
    if let Ok(p) = e.h.call("preload", &[]).dyn_into::<Promise>() {
        let e2 = e.clone();
        spawn_local(async move {
            if JsFuture::from(p).await.is_ok() && e2.ov.is_connected() {
                render_side(&e2);
            }
        });
    }
    sync_undo(&e);
    apply_cam(&e);
    render_nodes(&e);
    render_side(&e);
    {
        let e2 = e.clone();
        raf(move || {
            fit(&e2);
            render_wires(&e2);
        });
    }
    changed(&e, false);
    Ok(())
}

/// Vorlage geladen (recipePanel): Graph tauschen, übernommene Formen der jetzigen Quellen behalten
fn load_template(e: &E, ng: JsValue, name: &str) {
    let nodes = e.nodes();
    let shapes_of = |n: &JsValue| get(&get(n, "params"), "shapes");
    let count = |n: &JsValue| {
        let s = shapes_of(n);
        if s.is_truthy() {
            get(&s, "length").as_f64().unwrap_or(0.0)
        } else {
            0.0
        }
    };
    let empty = nodes.len() <= 2 && !nodes.iter().any(|n| count(n) != 0.0);
    if !empty {
        let ok = web_sys::window()
            .and_then(|w| w.confirm_with_message(&e.tv("ng.tpl.confirmLoad", &[("name", name.into())])).ok())
            .unwrap_or(false);
        if !ok {
            return;
        }
    }
    let taken = nodes
        .iter()
        .find(|n| jstr(&get(n, "type")) == "source" && count(n) != 0.0)
        .map(shapes_of);
    mark(e, "");
    let _ = Reflect::set(&e.g, &"nodes".into(), &get(&ng, "nodes"));
    let _ = Reflect::set(&e.g, &"links".into(), &get(&ng, "links"));
    if let Some(taken) = taken {
        for n in e.nodes() {
            if jstr(&get(&n, "type")) == "source" && count(&n) == 0.0 {
                let _ = Reflect::set(&get(&n, "params"), &"shapes".into(), &taken);
            }
        }
    }
    let nodes = e.nodes();
    let sel = nodes
        .iter()
        .find(|n| jstr(&get(n, "type")) == "source")
        .or(nodes.first())
        .map(|n| jstr(&get(n, "id")))
        .filter(|s| !s.is_empty());
    *e.selected.borrow_mut() = sel;
    changed(e, true);
    render_side(e);
    let e2 = e.clone();
    raf(move || {
        fit(&e2);
        render_wires(&e2);
    });
    e.h.log(&e.tv("ng.tpl.loaded", &[("name", name.into())]));
}
