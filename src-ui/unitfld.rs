//! ZAHLENFELDER IN ZOLL – vorher src/unitFields.ts.
//!
//! Alle Felder im Programm rechnen in Millimetern, und das bleibt so. Ist Zoll gewählt, setzt sich diese Schicht
//! vor die Längen-Felder: Du siehst und tippst Zoll, der übrige Code liest und schreibt über `feld.value` weiter
//! Millimeter. So muss keine der vielen Stellen selbst umrechnen – und es kann keine vergessen, zurückzurechnen.
//!
//! Im mm-Modus ist die Schicht komplett aus: kein Feld wird angefasst, nichts wird beobachtet.
//!
//! Welche Felder?
//!   - `data-unit="mm"` / `"mm/min"` / `"mm/s"` am Feld: ausdrücklich eine Länge / ein Vorschub / eine Geschwindigkeit
//!   - ohne Angabe: ein Zahlenfeld, in dessen Zeile (label, .prop-row, .dlg-row, .te-row, .dlg-num) genau eine
//!     Einheit steht – "(mm)", "(mm/min)" oder ein eigenes Element mit nur "mm" – und sonst kein Zahlenfeld
//!   - `data-unit="none"`: ausdrücklich keine Länge (Anzahl, Winkel, Prozent …)
//!   - `data-unit-scope="none"` an einem Bereich: dort wird nichts umgestellt (z. B. die $$-Liste der Steuerung)
//!
//! Sicherheitsregel: Feld und Beschriftung werden zusammen umgestellt oder gar nicht. Steht in der Zeile eine Einheit,
//! die nicht mit umgestellt werden kann (weil dort noch ein anderes Zahlenfeld steht), bleibt das Feld in mm.
//!
//! Genauigkeit: der mm-Wert bleibt unverändert im Feld gespeichert, angezeigt wird er mit 4 Stellen in Zoll.
//! Hin- und Herschalten ändert deshalb nichts. Getippt werden kann auch "1/4", "1 1/2", "0.25in" oder "6mm".
//!
//! Die Rechen-Regeln (mmToField, mmText, inchStep, unitLabel, labelKind) bleiben in units.ts und kommen über die
//! Hülle herein; getippte Zoll-Texte liest units.rs (über rustNow). Zustand je Feld liegt als JS-Objekt in einer
//! WeakMap, die Abrufe sind gemeinsame Funktionen, an das Feld gebunden (`bind`) – so kann der Browser geschlossene
//! Fenster samt Feldern wie früher wegräumen.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::G;
use js_sys::{Array, Function, JsString, Object, Reflect, WeakMap};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, KeyboardEvent, Node};

const ROW: &str = "label, .prop-row, .dlg-row, .te-row, .dlg-num";
const SKIP_TEXT: [&str; 7] = ["SELECT", "OPTION", "TEXTAREA", "SCRIPT", "STYLE", "INPUT", "BUTTON"];
/// So nah dran gilt ein zurückgeschriebener Wert als „derselbe, nur gerundet“ (0,005 mm ≈ 0,0002 in)
const ECHO_MM: f64 = 0.00501;
const NUM_SEL: &str = "input[type=\"number\"], input[data-unit-on]";
const SCAN_SEL: &str = "input[type=\"number\"], input[data-unit]";

struct Shared {
    /// {getUnit, onUnitChange, mmToField, mmText, inchStep, unitLabel, labelKind, MM_PER_IN, UNIT_KINDS, rustNow}
    g: G,
    /// Feld → Zustand (JS-Objekt)
    bound: WeakMap,
    /// Beschriftung (Text) → {orig, conv}
    labels: WeakMap,
    /// eingebaute Getter/Setter von HTMLInputElement.prototype.value
    raw_get: Function,
    raw_set: Function,
    /// gemeinsame Abrufe, je Feld mit `bind(null, feld)` gebunden
    f_get: Function,
    f_set: Function,
    f_num_get: Function,
    f_num_set: Function,
    f_key: Function,
    f_blur: Function,
    f_refresh: Function,
}

thread_local! {
    static SH: RefCell<Option<Shared>> = const { RefCell::new(None) };
    /// zum Zurückstellen: alles, was gerade umgestellt ist (schwach gemerkt)
    static INPUTS: RefCell<Vec<JsValue>> = const { RefCell::new(Vec::new()) };
    static TEXTS: RefCell<Vec<JsValue>> = const { RefCell::new(Vec::new()) };
    static OBSERVER: RefCell<Option<JsValue>> = const { RefCell::new(None) };
    static ON: Cell<bool> = const { Cell::new(false) };
}

fn sh<T>(f: impl FnOnce(&Shared) -> T) -> T {
    SH.with(|s| f(s.borrow().as_ref().expect("unit_fields_init fehlt")))
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn setp(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
fn host(k: &str, args: &[JsValue]) -> JsValue {
    sh(|s| s.g.c(k, args)).unwrap_or(JsValue::UNDEFINED)
}

// ------------------------------------------------------------------ schwache Merker

fn weak_ref(v: &JsValue) -> JsValue {
    // Sehr alte Systeme kennen WeakRef nicht: dann einfach fest merken (nur im Zoll-Modus)
    match Reflect::get(&js_sys::global(), &"WeakRef".into()).ok().and_then(|c| c.dyn_into::<Function>().ok()) {
        Some(c) => Reflect::construct(&c, &Array::of1(v)).unwrap_or_else(|_| v.clone()),
        None => obj(&[("__strong", v.clone())]),
    }
}
fn deref(r: &JsValue) -> JsValue {
    let s = get(r, "__strong");
    if !s.is_undefined() {
        return s;
    }
    let d = get(r, "deref");
    d.dyn_ref::<Function>().map(|f| f.call0(r).unwrap_or(JsValue::UNDEFINED)).unwrap_or(JsValue::UNDEFINED)
}

// ------------------------------------------------------------------ Feld-Wert roh

fn raw_get(el: &JsValue) -> JsValue {
    sh(|s| s.raw_get.call0(el).unwrap_or(JsValue::UNDEFINED))
}
fn raw_set(el: &JsValue, v: &JsValue) {
    sh(|s| {
        let _ = s.raw_set.call1(el, v);
    });
}

/// Die äußerste Zeile, in der ein Element steht (Beschriftung + Feld + Einheit)
fn row_of(el: Option<&Element>) -> Option<Element> {
    let mut row = None;
    let mut r = el.and_then(|e| e.closest(ROW).ok().flatten());
    while let Some(x) = r {
        r = x.parent_element().and_then(|p| p.closest(ROW).ok().flatten());
        row = Some(x);
    }
    row
}

fn is_bound(el: &JsValue) -> bool {
    sh(|s| s.bound.has(el.unchecked_ref()))
}
fn state(el: &JsValue) -> JsValue {
    sh(|s| s.bound.get(el.unchecked_ref()))
}

fn kind_of(v: Option<String>) -> Option<String> {
    let v = v.filter(|v| !v.is_empty())?;
    let kinds = sh(|s| s.g.v("UNIT_KINDS"));
    let a: &Array = kinds.unchecked_ref();
    if a.includes(&JsValue::from(v.as_str()), 0) {
        Some(v)
    } else {
        None
    }
}

fn all(scope: &JsValue, sel: &str) -> Vec<Element> {
    let list = match Reflect::get(scope, &"querySelectorAll".into()).ok().and_then(|f| f.dyn_into::<Function>().ok()) {
        Some(f) => f.call1(scope, &sel.into()).unwrap_or(JsValue::UNDEFINED),
        None => return Vec::new(),
    };
    let Some(list) = list.dyn_ref::<web_sys::NodeList>() else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into::<Element>().ok()).collect()
}

/// Zahlenfelder in einem Bereich, die als Länge zählen könnten (ohne die ausdrücklich ausgenommenen)
fn number_inputs(scope: &Element) -> Vec<Element> {
    all(scope, NUM_SEL).into_iter().filter(|i| i.get_attribute("data-unit").as_deref() != Some("none")).collect()
}

/// Textknoten in Dokument-Reihenfolge (wie ein TreeWalker mit SHOW_TEXT)
fn text_nodes(scope: &Element) -> Vec<Node> {
    fn walk(n: &Node, out: &mut Vec<Node>) {
        let mut c = n.first_child();
        while let Some(x) = c {
            if x.node_type() == Node::TEXT_NODE {
                if let Some(p) = x.parent_element() {
                    if !SKIP_TEXT.contains(&p.tag_name().as_str()) && p.closest("select, textarea").ok().flatten().is_none() {
                        out.push(x.clone());
                    }
                }
            }
            walk(&x, out);
            c = x.next_sibling();
        }
    }
    let mut out = Vec::new();
    walk(scope, &mut out);
    out
}

fn data(n: &Node) -> JsValue {
    get(n, "data")
}

/// Text einer Beschriftung, wie er in mm hieß (auch wenn er gerade umgestellt ist)
fn orig_text(n: &Node) -> JsValue {
    let l = sh(|s| s.labels.get(n.unchecked_ref()));
    if !l.is_undefined() && get(&l, "conv") == data(n) {
        get(&l, "orig")
    } else {
        data(n)
    }
}

/// Einheiten, die in einem Bereich stehen
fn kinds_in(scope: &Element) -> Vec<JsValue> {
    let mut found: Vec<JsValue> = Vec::new();
    let mut add = |k: JsValue| {
        if !found.contains(&k) {
            found.push(k);
        }
    };
    for n in text_nodes(scope) {
        let txt = orig_text(&n);
        if !jstr(&txt).contains("mm") {
            continue;
        }
        let k = host("labelKind", &[txt.clone()]);
        if k.is_truthy() {
            add(k);
        } else if !host("unitLabel", &[txt, "in".into()]).is_null() {
            // mehrere verschiedene in einem Text
            add("mm".into());
            add("mm/min".into());
        }
    }
    found
}

/// Wird dieses Feld umgestellt? Gibt die Größe zurück oder None
fn decide(el: &Element) -> Option<JsValue> {
    if el.closest("[data-unit-scope=\"none\"]").ok().flatten().is_some() {
        return None;
    }
    let tag = el.get_attribute("data-unit");
    if tag.as_deref() == Some("none") {
        return None;
    }
    let explicit = kind_of(tag);
    if explicit.is_none() && jstr(&get(el, "type")) != "number" {
        return None;
    }
    let Some(row) = row_of(Some(el)) else { return explicit.map(|k| k.into()) };
    // andere Zahlenfelder in der Zeile, die nicht selbst als Länge markiert sind
    let strangers = number_inputs(&row)
        .into_iter()
        .filter(|i| i != el && kind_of(i.get_attribute("data-unit")).is_none() && !is_bound(i))
        .count();
    let kinds = kinds_in(&row);
    if let Some(k) = explicit {
        // Steht eine Einheit in der Zeile, die wegen eines fremden Feldes nicht mit umgestellt werden darf: Feld bleibt mm
        if strangers > 0 && !kinds.is_empty() {
            return None;
        }
        return Some(k.into());
    }
    if strangers > 0 || kinds.len() != 1 {
        return None;
    }
    kinds.into_iter().next()
}

fn opt_attr(e: &Element, k: &str) -> JsValue {
    e.get_attribute(k).map(JsValue::from).unwrap_or(JsValue::NULL)
}

/// Einheiten in der Zeile eines Feldes umstellen ("(mm)" -> "(in)") – nur wenn alle Zahlenfelder der Zeile umgestellt sind
fn convert_row(row: &Element) {
    if number_inputs(row).iter().any(|i| !is_bound(i)) {
        return;
    }
    let _ = row.set_attribute("data-unit-row", "in");
    // Hinweis-Texte der Zeile: "(mm)" ohne Zahl davor mit umstellen (das Original bleibt in data-tip-mm)
    let mut els = vec![row.clone()];
    els.extend(all(row, "[data-tip]"));
    for el in els {
        let Some(tip) = el.get_attribute("data-tip").filter(|t| !t.is_empty()) else { continue };
        if !tip.contains("mm") {
            continue;
        }
        let conv = host("unitLabel", &[tip.as_str().into(), "in".into()]);
        if !conv.is_null() && conv != JsValue::from(tip.as_str()) {
            let _ = el.set_attribute("data-tip-mm", &tip);
            let _ = el.set_attribute("data-tip", &jstr(&conv));
        }
    }
    for n in text_nodes(row) {
        let known = sh(|s| s.labels.get(n.unchecked_ref()));
        if !known.is_undefined() && get(&known, "conv") == data(&n) {
            continue;
        }
        let d = data(&n);
        let conv = host("unitLabel", &[d.clone(), "in".into()]);
        if conv.is_null() || conv == d {
            continue;
        }
        sh(|s| s.labels.set(n.unchecked_ref(), &obj(&[("orig", d), ("conv", conv.clone())])));
        TEXTS.with(|t| t.borrow_mut().push(weak_ref(&n)));
        setp(&n, "data", &conv);
    }
}

/// Getippten Zoll-Text lesen -> mm als Text: nur Rust (units.rs als WebAssembly); ohne Antwort "" (gilt als leer)
fn typed_mm(raw: &JsValue) -> JsValue {
    let call = Array::of3(&"fieldToMm".into(), raw, &"in".into());
    let r = host("rustNow", &["units_check".into(), obj(&[("calls", Array::of1(&call).into())])]);
    let r = if r.is_null() || r.is_undefined() { JsValue::UNDEFINED } else { get(&r, "0") };
    if r.is_string() {
        r
    } else {
        "".into()
    }
}

fn is_number_text(s: &str) -> bool {
    // /^-?\d+(?:\.\d+)?$/
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let d1 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == d1 {
            return false;
        }
    }
    i == b.len()
}

fn define(el: &JsValue, k: &str, get_f: &Function, set_f: &Function) {
    let d = obj(&[
        ("configurable", true.into()),
        ("enumerable", true.into()),
        ("get", get_f.bind1(&JsValue::NULL, el).into()),
        ("set", set_f.bind1(&JsValue::NULL, el).into()),
    ]);
    let _ = Object::define_property(el.unchecked_ref::<Object>(), &k.into(), d.unchecked_ref::<Object>());
}

fn bind(el: &Element, kind: &JsValue) {
    let elv: &JsValue = el;
    let mm = raw_get(elv);
    let st = obj(&[
        ("kind", kind.clone()),
        ("type", get(el, "type")),
        ("inputMode", opt_attr(el, "inputmode")),
        ("placeholder", opt_attr(el, "placeholder")),
        ("lastMm", mm.clone()),
        ("lastShown", host("mmToField", &[mm, "in".into()])),
        ("userMm", JsValue::NULL),
        ("userShown", "".into()),
    ]);
    let (key, blur) = sh(|s| (s.f_key.bind1(&JsValue::NULL, el), s.f_blur.bind1(&JsValue::NULL, el)));
    setp(&st, "onKey", &key);
    setp(&st, "onBlur", &blur);
    setp(el, "type", &"text".into());
    let _ = el.set_attribute("inputmode", "decimal");
    let _ = el.set_attribute("data-unit-on", &jstr(kind));
    raw_set(elv, &get(&st, "lastShown"));
    // gerade geöffnetes, markiertes Feld (z. B. Maß bearbeiten): wieder alles markieren
    if doc().active_element().as_ref() == Some(el) {
        if let Some(i) = el.dyn_ref::<HtmlInputElement>() {
            i.select();
        }
    }
    let ph = get(&st, "placeholder");
    if ph.is_truthy() {
        let mut v = host("unitLabel", &[ph.clone(), "in".into()]);
        if v.is_null() || v.is_undefined() {
            let t = String::from(JsString::from(ph).trim());
            v = if is_number_text(&t) { host("mmToField", &[t.into(), "in".into()]) } else { JsValue::NULL };
        }
        if !v.is_null() {
            let _ = el.set_attribute("placeholder", &jstr(&v));
        }
    }
    sh(|s| {
        define(elv, "value", &s.f_get, &s.f_set);
        define(elv, "valueAsNumber", &s.f_num_get, &s.f_num_set);
    });
    let _ = el.add_event_listener_with_callback("keydown", key.unchecked_ref());
    let _ = el.add_event_listener_with_callback("blur", blur.unchecked_ref());
    sh(|s| s.bound.set(el.unchecked_ref(), &st));
    INPUTS.with(|v| v.borrow_mut().push(weak_ref(elv)));
}

fn unbind(el: &Element) {
    let st = state(el);
    if st.is_undefined() {
        return;
    }
    let elv: &JsValue = el;
    let raw = raw_get(elv);
    let mm = if raw == get(&st, "lastShown") {
        get(&st, "lastMm")
    } else {
        let t = typed_mm(&raw);
        if t.is_truthy() {
            t
        } else {
            get(&st, "lastMm")
        }
    };
    let _ = Reflect::delete_property(el.unchecked_ref::<Object>(), &"value".into());
    let _ = Reflect::delete_property(el.unchecked_ref::<Object>(), &"valueAsNumber".into());
    let _ = el.remove_event_listener_with_callback("keydown", get(&st, "onKey").unchecked_ref());
    let _ = el.remove_event_listener_with_callback("blur", get(&st, "onBlur").unchecked_ref());
    setp(el, "type", &get(&st, "type"));
    for (k, a) in [("inputMode", "inputmode"), ("placeholder", "placeholder")] {
        let v = get(&st, k);
        if v.is_null() {
            let _ = el.remove_attribute(a);
        } else {
            let _ = el.set_attribute(a, &jstr(&v));
        }
    }
    let _ = el.remove_attribute("data-unit-on");
    raw_set(elv, &mm);
    sh(|s| s.bound.delete(el.unchecked_ref()));
}

// ------------------------------------------------------------------ gemeinsame Abrufe je Feld

fn value_get(el: JsValue) -> JsValue {
    let st = state(&el);
    let raw = raw_get(&el);
    if raw == get(&st, "lastShown") {
        return get(&st, "lastMm");
    }
    let typed = typed_mm(&raw);
    if typed != JsValue::from("") {
        setp(&st, "userMm", &jnum(&typed).into());
        setp(&st, "userShown", &raw);
    }
    typed
}

fn value_set(el: JsValue, v: JsValue) {
    let st = state(&el);
    let s = if v.is_null() || v.is_undefined() { String::new() } else { jstr(&v) };
    let n = if String::from(JsString::from(s.as_str()).trim()).is_empty() { f64::NAN } else { jnum(&s.as_str().into()) };
    setp(&st, "lastMm", &s.as_str().into());
    // Der Code schreibt das Getippte gerundet zurück (z. B. "8.47" für 8,46582): die Eingabe bleibt stehen
    let user = get(&st, "userMm");
    if !user.is_null() && n.is_finite() && (n - jnum(&user)).abs() <= ECHO_MM {
        setp(&st, "lastShown", &get(&st, "userShown"));
    } else {
        setp(&st, "userMm", &JsValue::NULL);
        setp(&st, "lastShown", &host("mmToField", &[s.as_str().into(), "in".into()]));
    }
    raw_set(&el, &get(&st, "lastShown"));
}

fn num_get(el: JsValue) -> JsValue {
    let v = get(&el, "value");
    if v == JsValue::from("") {
        f64::NAN.into()
    } else {
        jnum(&v).into()
    }
}

fn num_set(el: JsValue, n: JsValue) {
    let v: JsValue = match n.as_f64() {
        Some(x) if x.is_finite() => jstr(&n).into(),
        _ => "".into(),
    };
    setp(&el, "value", &v);
}

/// Pfeil hoch/runter wie bei einem Zahlenfeld, aber in runden Zoll-Schritten (Umschalt = 10-fach)
fn step_key(el: JsValue, e: KeyboardEvent) {
    let key = e.key();
    if (key != "ArrowUp" && key != "ArrowDown") || e.alt_key() || e.ctrl_key() || e.meta_key() {
        return;
    }
    if get(&el, "readOnly").is_truthy() || get(&el, "disabled").is_truthy() {
        return;
    }
    let elem: &Element = el.unchecked_ref();
    let attr = |name: &str| {
        let v = js_sys::parse_float(&elem.get_attribute(name).unwrap_or_default());
        if v.is_finite() {
            v
        } else {
            f64::NAN
        }
    };
    let per_in = jnum(&sh(|s| s.g.v("MM_PER_IN")));
    let step = jnum(&host("inchStep", &[attr("step").into()])) * if e.shift_key() { 10.0 } else { 1.0 };
    let cur = jnum(&get(&el, "value"));
    let k = (if cur.is_finite() { cur } else { 0.0 }) / per_in / step;
    let next = if key == "ArrowUp" { (k + 1e-6).floor() + 1.0 } else { (k - 1e-6).ceil() - 1.0 };
    let fixed = js_sys::Number::from(next * step).to_fixed(6).map(JsValue::from).unwrap_or(JsValue::NULL);
    let mut mm = jnum(&fixed) * per_in;
    let (min, max) = (attr("min"), attr("max"));
    if max.is_finite() {
        mm = js_sys::Math::min(max, mm);
    }
    if min.is_finite() {
        mm = js_sys::Math::max(min, mm);
    }
    e.prevent_default();
    setp(&state(&el), "userMm", &JsValue::NULL);
    setp(&el, "value", &host("mmText", &[mm.into()]));
    // new Event(name, { bubbles: true })
    let ctor = Reflect::get(&js_sys::global(), &"Event".into()).unwrap_or(JsValue::UNDEFINED);
    if let Ok(ctor) = ctor.dyn_into::<Function>() {
        for ev in ["input", "change"] {
            if let Ok(ev) = Reflect::construct(&ctor, &Array::of2(&ev.into(), &obj(&[("bubbles", true.into())]))) {
                let _ = elem.dispatch_event(ev.unchecked_ref());
            }
        }
    }
}

fn on_blur(el: JsValue) {
    let st = state(&el);
    let raw = raw_get(&el);
    if raw != get(&st, "lastShown") && !String::from(JsString::from(raw.clone()).trim()).is_empty() && typed_mm(&raw) == JsValue::from("") {
        raw_set(&el, &get(&st, "lastShown"));
    }
}

// ------------------------------------------------------------------ Suchen und Beobachten

fn try_bind(el: &Element) {
    if is_bound(el) {
        return;
    }
    let Some(kind) = decide(el) else { return };
    bind(el, &kind);
    if let Some(row) = row_of(Some(el)) {
        convert_row(&row);
    }
}

fn scan(root: &JsValue) {
    if root.is_instance_of::<HtmlInputElement>() {
        try_bind(root.unchecked_ref());
        return;
    }
    for el in all(root, SCAN_SEL) {
        try_bind(&el);
    }
}

fn refresh(records: Array) {
    let mut roots: Vec<Element> = Vec::new();
    let mut rows: Vec<Element> = Vec::new();
    for m in records.iter() {
        let t: Node = get(&m, "target").unchecked_into();
        let target: Option<Element> = if t.node_type() == 1 { Some(t.unchecked_into()) } else { t.parent_element() };
        if jstr(&get(&m, "type")) == "childList" {
            let added: web_sys::NodeList = get(&m, "addedNodes").unchecked_into();
            for i in 0..added.length() {
                if let Some(n) = added.item(i) {
                    if n.node_type() == 1 {
                        let e: Element = n.unchecked_into();
                        if !roots.contains(&e) {
                            roots.push(e);
                        }
                    }
                }
            }
        }
        if let Some(row) = row_of(target.as_ref()) {
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
    }
    for r in &roots {
        scan(r);
    }
    // Beschriftung neu gesetzt (z. B. Sprache gewechselt): wieder umstellen; und Felder, deren Beschriftung erst jetzt da ist
    for row in &rows {
        for el in all(row, SCAN_SEL) {
            try_bind(&el);
        }
        if row.has_attribute("data-unit-row") || number_inputs(row).iter().any(|i| is_bound(i)) {
            convert_row(row);
        }
    }
}

fn enable() {
    if ON.with(|o| o.get()) {
        return;
    }
    ON.with(|o| o.set(true));
    scan(&doc().into());
    let ctor = Reflect::get(&js_sys::global(), &"MutationObserver".into()).unwrap_or(JsValue::UNDEFINED);
    let Ok(ctor) = ctor.dyn_into::<Function>() else { return };
    let f = sh(|s| s.f_refresh.clone());
    let Ok(obs) = Reflect::construct(&ctor, &Array::of1(&f)) else { return };
    let opts = obj(&[
        ("childList", true.into()),
        ("subtree", true.into()),
        ("characterData", true.into()),
        ("attributes", true.into()),
        ("attributeFilter", Array::of1(&"data-tip".into()).into()),
    ]);
    if let Some(body) = doc().body() {
        if let Ok(observe) = Reflect::get(&obs, &"observe".into()).and_then(|f| f.dyn_into::<Function>().map_err(|e| e.into())) {
            let _ = observe.call2(&obs, &body, &opts);
        }
    }
    OBSERVER.with(|o| *o.borrow_mut() = Some(obs));
}

fn disable() {
    if !ON.with(|o| o.get()) {
        return;
    }
    ON.with(|o| o.set(false));
    if let Some(obs) = OBSERVER.with(|o| o.borrow_mut().take()) {
        if let Ok(f) = Reflect::get(&obs, &"disconnect".into()).and_then(|f| f.dyn_into::<Function>().map_err(|e| e.into())) {
            let _ = f.call0(&obs);
        }
    }
    let inputs = INPUTS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    for r in inputs {
        let el = deref(&r);
        if el.is_truthy() {
            unbind(el.unchecked_ref());
        }
    }
    let texts = TEXTS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    for r in texts {
        let n = deref(&r);
        if !n.is_truthy() {
            continue;
        }
        let l = sh(|s| s.labels.get(n.unchecked_ref()));
        if l.is_truthy() {
            if data(n.unchecked_ref()) == get(&l, "conv") {
                setp(&n, "data", &get(&l, "orig"));
            }
            sh(|s| s.labels.delete(n.unchecked_ref()));
        }
    }
    for e in all(&doc().into(), "[data-unit-row]") {
        let _ = e.remove_attribute("data-unit-row");
    }
    for e in all(&doc().into(), "[data-tip-mm]") {
        // nur zurückstellen, wenn der Hinweis seither nicht neu gesetzt wurde (Sprachwechsel)
        let mm = e.get_attribute("data-tip-mm").unwrap_or_default();
        if host("unitLabel", &[mm.as_str().into(), "in".into()]) == opt_attr(&e, "data-tip") {
            let _ = e.set_attribute("data-tip", &mm);
        }
        let _ = e.remove_attribute("data-tip-mm");
    }
}

fn native_value() -> Option<(Function, Function)> {
    let proto = Reflect::get(&js_sys::global(), &"HTMLInputElement".into()).ok().map(|c| get(&c, "prototype"))?;
    let d: JsValue = Object::get_own_property_descriptor(proto.unchecked_ref::<Object>(), &"value".into()).into();
    Some((get(&d, "get").dyn_into().ok()?, get(&d, "set").dyn_into().ok()?))
}

/// Einmal beim Start aufrufen: stellt die Felder um, sobald Zoll gewählt ist
#[wasm_bindgen]
pub fn unit_fields_init(h: JsValue) -> Result<(), JsValue> {
    if SH.with(|s| s.borrow().is_none()) {
        let Some((raw_get, raw_set)) = native_value() else { return Ok(()) };
        let f1 = |f: Closure<dyn Fn(JsValue) -> JsValue>| f.into_js_value().unchecked_into::<Function>();
        let f2 = |f: Closure<dyn Fn(JsValue, JsValue)>| f.into_js_value().unchecked_into::<Function>();
        let shared = Shared {
            g: G(h.clone()),
            bound: WeakMap::new(),
            labels: WeakMap::new(),
            raw_get,
            raw_set,
            f_get: f1(Closure::new(value_get)),
            f_set: f2(Closure::new(value_set)),
            f_num_get: f1(Closure::new(num_get)),
            f_num_set: f2(Closure::new(num_set)),
            f_key: Closure::<dyn Fn(JsValue, KeyboardEvent)>::new(step_key).into_js_value().unchecked_into(),
            f_blur: Closure::<dyn Fn(JsValue)>::new(on_blur).into_js_value().unchecked_into(),
            f_refresh: Closure::<dyn Fn(Array)>::new(refresh).into_js_value().unchecked_into(),
        };
        SH.with(|s| *s.borrow_mut() = Some(shared));
    }
    let g = G(h);
    let cb = Closure::<dyn Fn(JsValue)>::new(|u: JsValue| {
        if u == JsValue::from("in") {
            enable();
        } else {
            disable();
        }
    });
    g.c("onUnitChange", &[cb.into_js_value()])?;
    if g.c("getUnit", &[])? == JsValue::from("in") {
        enable();
    }
    // tote Merker ab und zu wegräumen (nur im Zoll-Modus gibt es welche)
    let tidy = Closure::<dyn Fn()>::new(|| {
        if !ON.with(|o| o.get()) {
            return;
        }
        INPUTS.with(|v| v.borrow_mut().retain(|r| deref(r).is_truthy()));
        TEXTS.with(|v| v.borrow_mut().retain(|r| deref(r).is_truthy()));
    });
    let _ = web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(tidy.into_js_value().unchecked_ref(), 60000);
    Ok(())
}

/// Für Versuche (Zwilling) und die Prüfhilfe: Schicht ein/aus wie beim Umschalten der Einheit
#[wasm_bindgen]
pub fn unit_fields_switch(inch: bool) {
    if SH.with(|s| s.borrow().is_none()) {
        return;
    }
    if inch {
        enable()
    } else {
        disable()
    }
}

/// Prüfhilfe: alle Zahlenfelder mit ihrem Zustand – zum Nachsehen, welche Felder (noch) in mm sind.
/// converted = zeigt Zoll, kind = Einheit laut Beschriftung der Zeile.
#[wasm_bindgen]
pub fn unit_audit(root: JsValue) -> Array {
    let root = if root.is_null() || root.is_undefined() { doc().into() } else { root };
    let out = Array::new();
    if SH.with(|s| s.borrow().is_none()) {
        return out;
    }
    for el in all(&root, NUM_SEL) {
        let row = row_of(Some(&el)).or_else(|| el.parent_element());
        let id = [el.id(), el.get_attribute("name").unwrap_or_default(), el.class_name()].into_iter().find(|s| !s.is_empty());
        let st = state(&el);
        let kind = if st.is_undefined() { el.get_attribute("data-unit").unwrap_or_default().into() } else { get(&st, "kind") };
        // (row?.textContent || "").replace(/\s+/g, " ").trim().slice(0, 70)
        let text = JsString::from(row.and_then(|r| r.text_content()).unwrap_or_default());
        let text = text.replace_by_pattern(&js_sys::RegExp::new("\\s+", "g"), " ").trim().slice(0, 70);
        out.push(&obj(&[
            ("id", id.unwrap_or_default().into()),
            ("converted", (!st.is_undefined()).into()),
            ("kind", kind),
            ("row", text.into()),
            ("shown", raw_get(&el)),
            ("mm", get(&el, "value")),
        ]));
    }
    out
}
