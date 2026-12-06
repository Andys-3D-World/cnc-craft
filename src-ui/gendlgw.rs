//! GEMEINSAMES LAYOUT DER GENERATOR-FENSTER – ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/genDialog.ts`:
//! ordnet das fertige Fenster einheitlich an (Felder links, Vorschau rechts, Knöpfe unten), Enter = OK, Esc = Abbrechen,
//! Klick neben das Fenster schließt nicht, und die Leiste „Vorlagen“ (häufige Maße unter einem Namen, wie genPresets.ts).
//! Vorlagen-Namen tippt der Nutzer: nur als Text (Option/textContent), nie als HTML. Hier wird nichts an die Maschine geschickt.
use js_sys::{Array, Function, JsString, Object, Reflect, RegExp};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, HtmlSelectElement};

const PRESET_KEY: &str = "cnc_craft_gen_presets";
const MAX_PRESETS: usize = 30;
const MAX_NAME: u32 = 40;

fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| JsString::from(v.clone()).into())
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
fn all(el: &Element, sel: &str) -> Vec<Element> {
    let Ok(l) = el.query_selector_all(sel) else {
        return Vec::new();
    };
    (0..l.length()).filter_map(|i| l.get(i)?.dyn_into::<Element>().ok()).collect()
}
fn kids(el: &Element) -> Vec<Element> {
    let c = el.children();
    (0..c.length()).filter_map(|i| c.item(i)).collect()
}
/// `new Option(text, value)` – Name nur als Text
fn option(text: &str, value: &str) -> Element {
    let o = doc().create_element("option").unwrap();
    set(&o, "text", &text.into());
    set(&o, "value", &value.into());
    o
}
/// `new Event(name, { bubbles: true })`
fn bubbling(name: &str) -> web_sys::Event {
    let ctor: Function = get(&js_sys::global(), "Event").unchecked_into();
    let init = Object::new();
    set(&init, "bubbles", &true.into());
    Reflect::construct(&ctor, &Array::of2(&name.into(), &init))
        .unwrap()
        .unchecked_into()
}
fn style(el: &Element, prop: &str, v: &str) {
    if let Some(h) = el.dyn_ref::<HtmlElement>() {
        let _ = h.style().set_property(prop, v);
    }
}

struct Host(JsValue);
impl Host {
    fn t(&self, key: &str) -> String {
        let f: Function = get(&self.0, "t").unchecked_into();
        jstr(&f.call1(&JsValue::NULL, &key.into()).unwrap_or(JsValue::UNDEFINED))
    }
}

// ------------------------------------------------------------ Vorlagen (wie genPresets.ts)

/// `s.replace(/\s+/g, " ").trim().slice(0, MAX_NAME)` – mit den Regeln von JavaScript
fn clean_name(s: &JsValue) -> JsString {
    let s = JsString::from(s.clone()).replace_by_pattern(&RegExp::new("\\s+", "g"), " ");
    s.trim().slice(0, MAX_NAME)
}
fn lower(s: &JsValue) -> JsValue {
    JsString::from(s.clone()).to_lower_case().into()
}

/// Eingelesene Liste prüfen: Einstellungen können von Hand geändert worden sein
fn sanitize(raw: &JsValue) -> Vec<JsValue> {
    if !Array::is_array(raw) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for p in Array::from(raw).iter() {
        let (name, values) = (get(&p, "name"), get(&p, "values"));
        if !p.is_truthy() || !name.is_string() || !values.is_truthy() || !values.is_object() {
            continue;
        }
        let clean: Object = Object::create(JsValue::NULL.unchecked_ref::<Object>());
        for e in Object::entries(values.unchecked_ref()).iter() {
            let (k, v) = (
                Reflect::get_u32(&e, 0).unwrap_or_default(),
                Reflect::get_u32(&e, 1).unwrap_or_default(),
            );
            if v.is_string() || v.as_bool().is_some() {
                let _ = Reflect::set(&clean, &k, &v);
            }
        }
        let n = clean_name(&name);
        if n.length() > 0 {
            let o = Object::new();
            set(&o, "name", &n.into());
            set(&o, "values", &clean.into());
            out.push(o.into());
        }
    }
    out.truncate(MAX_PRESETS);
    out
}
fn read_presets(kind: &str) -> Vec<JsValue> {
    let raw = storage()
        .and_then(|s| s.get_item(PRESET_KEY).ok().flatten())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "{}".into());
    match js_sys::JSON::parse(&raw) {
        Ok(all) => sanitize(&get(&all, kind)),
        Err(_) => Vec::new(),
    }
}
fn write_presets(kind: &str, list: &[JsValue]) {
    let Some(st) = storage() else {
        return;
    };
    let raw = st
        .get_item(PRESET_KEY)
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "{}".into());
    let Ok(all) = js_sys::JSON::parse(&raw) else {
        return;
    };
    let all = if all.is_truthy() { all } else { Object::new().into() };
    let a: Array = list.iter().collect();
    if Reflect::set(&all, &kind.into(), &a).is_err() {
        return;
    }
    if let Ok(s) = js_sys::JSON::stringify(&all) {
        let _ = st.set_item(PRESET_KEY, &String::from(s));
    }
}
/// Gleicher Name ersetzt die alte Vorlage (Groß/klein egal). Liste wird nach Namen sortiert
fn add_preset(list: Vec<JsValue>, name: &JsValue, values: JsValue) -> Vec<JsValue> {
    let n = clean_name(name);
    if n.length() == 0 {
        return list;
    }
    let nl = lower(&n.clone().into());
    let mut rest: Vec<JsValue> = list.iter().filter(|p| lower(&get(p, "name")) != nl).cloned().collect();
    if rest.len() >= MAX_PRESETS {
        return list;
    }
    let o = Object::new();
    set(&o, "name", &n.into());
    set(&o, "values", &values);
    rest.push(o.into());
    rest.sort_by(|a, b| {
        let (a, b) = (JsString::from(get(a, "name")), jstr(&get(b, "name")));
        a.locale_compare(&b, &Array::new(), &Object::new()).cmp(&0)
    });
    rest
}

// ------------------------------------------------------------ Fenster

/// Felder mit Kennung im Fenster (Schriftauswahl und Suchfelder gehören nicht dazu)
fn preset_fields(bx: &Element) -> Vec<Element> {
    all(bx, "input[id], select[id], textarea[id]")
        .into_iter()
        .filter(|el| {
            let ty = jstr(&get(el, "type"));
            !["file", "search", "button", "hidden"].contains(&ty.as_str()) && el.closest(".gen-presets").ok().flatten().is_none()
        })
        .collect()
}
fn is_check(el: &Element) -> bool {
    el.dyn_ref::<HtmlInputElement>().is_some_and(|i| {
        let ty = i.type_();
        ty == "checkbox" || ty == "radio"
    })
}

/// Vorlagen unten links: häufige Maße unter einem Namen speichern. Namen nur als Text einsetzen
fn add_preset_bar(h: &Rc<Host>, ov: &Element, bx: &Element, footer: &Element) {
    let base = ov.get_attribute("data-preset").filter(|s| !s.is_empty()).unwrap_or_else(|| ov.id());
    let kind: String = JsString::from(base)
        .replace_by_pattern(&RegExp::new("-?(dialog-)?overlay$", ""), "")
        .into();
    let d = doc();
    let bar = d.create_element("div").unwrap();
    bar.set_class_name("gen-presets");
    let sel: HtmlSelectElement = d.create_element("select").unwrap().unchecked_into();
    let name: HtmlInputElement = d.create_element("input").unwrap().unchecked_into();
    name.set_type("text");
    name.set_max_length(MAX_NAME as i32);
    name.set_placeholder(&h.t("gen.preset.name"));
    name.set_hidden(true);
    let save: HtmlElement = d.create_element("button").unwrap().unchecked_into();
    set(&save, "type", &"button".into());
    save.set_class_name("btn-secondary");
    save.set_text_content(Some(&h.t("gen.preset.save")));
    let del: HtmlElement = d.create_element("button").unwrap().unchecked_into();
    set(&del, "type", &"button".into());
    del.set_class_name("btn-secondary");
    del.set_text_content(Some("✕"));
    del.set_title(&h.t("gen.preset.delete"));
    let _ = bar.append_with_node_4(&sel, &name, &save, &del);
    let _ = footer.prepend_with_node_1(&bar);

    let fill = {
        let (h, kind, sel, del) = (h.clone(), kind.clone(), sel.clone(), del.clone());
        Rc::new(move |current: String| {
            let list = read_presets(&kind);
            sel.set_text_content(Some(""));
            let _ = sel.append_child(&option(&h.t("gen.preset.pick"), ""));
            for p in &list {
                let n = jstr(&get(p, "name"));
                let _ = sel.append_child(&option(&n, &n));
            }
            sel.set_value(&current);
            del.set_hidden(sel.value().is_empty());
            sel.set_hidden(list.is_empty());
        })
    };
    let store = {
        let (kind, bx, name, fill) = (kind.clone(), bx.clone(), name.clone(), fill.clone());
        Rc::new(move || {
            let values = Object::new();
            for el in preset_fields(&bx) {
                let v = if is_check(&el) { get(&el, "checked") } else { get(&el, "value") };
                set(&values, &el.id(), &v);
            }
            let typed = JsValue::from(name.value());
            let list = add_preset(read_presets(&kind), &typed, values.into());
            write_presets(&kind, &list);
            let want = lower(&JsString::from(typed).trim().into());
            let done = list.iter().find(|p| lower(&get(p, "name")) == want).map(|p| jstr(&get(p, "name")));
            name.set_hidden(true);
            name.set_value("");
            fill(done.unwrap_or_default());
        })
    };
    {
        let (name, sel, store) = (name.clone(), sel.clone(), store.clone());
        on(&save, "click", move |_: web_sys::MouseEvent| {
            if name.hidden() {
                name.set_hidden(false);
                name.set_value(&sel.value());
                let _ = name.focus();
                name.select();
                return;
            }
            store();
        });
    }
    {
        let (n2, store) = (name.clone(), store.clone());
        on(&name, "keydown", move |e: web_sys::KeyboardEvent| {
            if e.key() == "Enter" {
                e.prevent_default();
                e.stop_propagation();
                store();
            } else if e.key() == "Escape" {
                e.prevent_default();
                e.stop_propagation();
                n2.set_hidden(true);
            }
        });
    }
    {
        let (kind, bx, s2, del) = (kind.clone(), bx.clone(), sel.clone(), del.clone());
        on(&sel, "change", move |_: web_sys::Event| {
            let v = s2.value();
            del.set_hidden(v.is_empty());
            let Some(p) = read_presets(&kind).into_iter().find(|q| jstr(&get(q, "name")) == v) else {
                return;
            };
            let values = get(&p, "values");
            for el in preset_fields(&bx) {
                let id = JsValue::from(el.id());
                if !Reflect::has(&values, &id).unwrap_or(false) {
                    continue;
                }
                let val = Reflect::get(&values, &id).unwrap_or_default();
                if is_check(&el) {
                    set(&el, "checked", &(val.as_bool() == Some(true)).into());
                } else {
                    set(&el, "value", &jstr(&val).into());
                }
                // jedes Feld meldet sich: der Generator blendet passende Felder ein und rechnet die Vorschau neu
                for ev in ["input", "change"] {
                    let _ = el.dispatch_event(&bubbling(ev));
                }
            }
        });
    }
    {
        let (kind, s2, fill) = (kind.clone(), sel.clone(), fill.clone());
        on(&del, "click", move |_: web_sys::MouseEvent| {
            let v = s2.value();
            if v.is_empty() {
                return;
            }
            let list: Vec<JsValue> = read_presets(&kind).into_iter().filter(|p| jstr(&get(p, "name")) != v).collect();
            write_presets(&kind, &list);
            fill(String::new());
        });
    }
    fill(String::new());
}

fn grid_of(bx: &Element) -> Option<Element> {
    kids(bx).into_iter().find(|el| {
        el.class_list().contains("box-grid")
            || el
                .dyn_ref::<HtmlElement>()
                .is_some_and(|h| h.style().get_property_value("display").unwrap_or_default() == "grid")
    })
}

/// Die Fläche der Vorschau: das Kind von .box-prev, in dem das Bild steckt
fn mark_stage(prev: &Element) {
    let ends_svg = RegExp::new("-svg$", "");
    for k in kids(prev) {
        let tag = k.tag_name().to_lowercase();
        let is_image = tag == "svg" || tag == "canvas";
        // Bild-Halter: <div id="…-svg">, wird bei jeder Änderung neu gefüllt (kann gerade leer sein)
        let holder = ends_svg.test(&k.id())
            || (!k.class_list().contains("dlg-hint") && k.query_selector(":scope > svg:not(.ico)").ok().flatten().is_some());
        if is_image || holder {
            let _ = k.class_list().add_1("gen-stage");
        }
    }
}

fn ok_cancel(bx: &Element) -> (Option<HtmlElement>, Option<HtmlElement>) {
    let btns = all(bx, ":scope > .dlg-buttons > button");
    let ok = btns
        .iter()
        .filter(|b| b.class_list().contains("btn-primary"))
        .last()
        .map(|b| b.clone().unchecked_into());
    let cancel = btns
        .iter()
        .find(|b| b.class_list().contains("btn-secondary"))
        .map(|b| b.clone().unchecked_into());
    (ok, cancel)
}

/// Überall dieselbe Beschriftung; beim Bearbeiten sagt der Knopf, dass ersetzt wird
fn set_ok_label(h: &Host, bx: &Element, label: &str) {
    if let Some(ok) = ok_cancel(bx).0 {
        ok.set_text_content(Some(&format!(
            "✔ {}",
            h.t(if label == "edit" { "gen.okEdit" } else { "gen.okNew" })
        )));
    }
}

fn top_overlay() -> Option<Element> {
    let l = doc().query_selector_all(".dlg-overlay").ok()?;
    if l.length() == 0 {
        return None;
    }
    l.get(l.length() - 1)?.dyn_into().ok()
}

fn polish(h: &Rc<Host>, label: &str) -> bool {
    let Some(ov) = top_overlay() else {
        return false;
    };
    let Some(bx) = ov.query_selector(":scope > .dlg-box").ok().flatten() else {
        return false;
    };
    if bx.class_list().contains("gen-dlg") {
        set_ok_label(h, &bx, label);
        return true;
    }
    let grid = grid_of(&bx);
    let footer = bx.query_selector(":scope > .dlg-buttons").ok().flatten();
    let (Some(grid), Some(footer)) = (grid, footer) else {
        return false; // unbekannter Aufbau: Fenster bleibt, wie es ist
    };
    if grid.children().length() < 2 {
        return false;
    }
    let _ = bx.class_list().add_1("gen-dlg");
    style(&bx, "width", "");
    let _ = grid.remove_attribute("style");
    let _ = grid.class_list().remove_1("box-grid");
    let _ = grid.class_list().add_1("gen-body");
    let (left, right) = (grid.children().item(0).unwrap(), grid.children().item(1).unwrap());
    let _ = left.class_list().add_1("gen-left");
    let _ = right.class_list().add_1("gen-right");
    for p in ["max-height", "overflow", "overflow-y", "padding-right"] {
        style(&left, p, "");
    }

    // Zwischen Einleitung und Spalten (Art der Box, Textfeld …): nach oben in die Felder. Danach (Hinweise): unter die Vorschau
    let ks = kids(&bx);
    let grid_at = ks.iter().position(|k| *k == grid).unwrap_or(0);
    let foot_at = ks.iter().position(|k| *k == footer).unwrap_or(0);
    let first_field = ks
        .iter()
        .enumerate()
        .position(|(i, k)| i > 0 && !k.class_list().contains("dlg-hint"));
    // wie slice(firstField, gridAt): -1 zählt von hinten
    let start = first_field.unwrap_or(ks.len().saturating_sub(1));
    if start < grid_at {
        // Kurzbeschreibung direkt hinter einem Feld gehört zu diesem Feld und wandert mit
        for k in ks[start..grid_at].iter().rev() {
            let _ = left.prepend_with_node_1(k);
        }
    }
    if grid_at + 1 < foot_at {
        for k in &ks[grid_at + 1..foot_at] {
            let _ = right.append_child(k);
        }
    }
    if right.class_list().contains("box-prev") {
        mark_stage(&right);
    }
    for p in all(&right, ".box-prev") {
        mark_stage(&p);
    }
    set_ok_label(h, &bx, label);
    add_preset_bar(h, &ov, &bx, &footer);

    let hb: HtmlElement = bx.clone().unchecked_into();
    hb.set_tab_index(-1);
    {
        let bx2 = bx.clone();
        on(&bx, "keydown", move |e: web_sys::KeyboardEvent| {
            e.stop_propagation(); // Tastenkürzel der Zeichenfläche nicht auslösen
            let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if e.key() == "Escape" {
                e.prevent_default();
                if let Some(c) = ok_cancel(&bx2).1 {
                    c.click();
                }
            } else if e.key() == "Enter"
                && el.tag_name() == "INPUT"
                && el.closest(".gen-presets").ok().flatten().is_none()
                && !["checkbox", "radio", "file", "button"].contains(&jstr(&get(&el, "type")).as_str())
            {
                e.prevent_default();
                if let Some(ok) = ok_cancel(&bx2).0 {
                    if !get(&ok, "disabled").is_truthy() {
                        ok.click();
                    }
                }
            }
        });
    }
    {
        let ov2 = ov.clone();
        let c = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            if e.target().map(JsValue::from) == Some(JsValue::from(ov2.clone())) {
                e.stop_immediate_propagation();
            }
        })
        .into_js_value();
        let _ = ov.add_event_listener_with_callback_and_bool("mousedown", c.unchecked_ref(), true);
    }
    let active = doc().active_element();
    if !bx.contains(active.as_ref().map(|a| a.unchecked_ref())) {
        let _ = hb.focus();
    }
    true
}

/// true = das oberste Fenster ist ein Generator-Fenster und jetzt angeordnet (wie polishGenDialog)
#[wasm_bindgen]
pub fn gen_dialog_polish(host: JsValue, label: String) -> bool {
    polish(&Rc::new(Host(host)), &label)
}

/// Wie gen_dialog_polish, aber auch für Fenster, die erst gleich erscheinen (höchstens 3 s warten); then(box) danach
#[wasm_bindgen]
pub fn gen_dialog_polish_soon(host: JsValue, label: String, then: JsValue) {
    let h = Rc::new(Host(host));
    let ready = Rc::new(move || -> bool {
        let polished = polish(&h, &label);
        let bx = top_overlay().and_then(|ov| ov.query_selector(":scope > .dlg-box").ok().flatten());
        // ein Fenster mit anderem Aufbau bleibt, wie es ist – „then“ bekommt es trotzdem
        let has_buttons = bx
            .as_ref()
            .is_some_and(|b| b.query_selector(":scope > .dlg-buttons").ok().flatten().is_some());
        if !polished && !has_buttons {
            return false;
        }
        if let (Some(b), Ok(f)) = (bx, then.clone().dyn_into::<Function>()) {
            let _ = f.call1(&JsValue::NULL, &b);
        }
        true
    });
    if ready() {
        return;
    }
    let holder: Rc<std::cell::RefCell<Option<web_sys::MutationObserver>>> = Rc::new(std::cell::RefCell::new(None));
    let cb = {
        let (ready, holder) = (ready.clone(), holder.clone());
        Closure::<dyn FnMut()>::new(move || {
            if ready() {
                if let Some(w) = holder.borrow().as_ref() {
                    w.disconnect();
                }
            }
        })
        .into_js_value()
    };
    let Ok(watch) = web_sys::MutationObserver::new(cb.unchecked_ref()) else {
        return;
    };
    let init = web_sys::MutationObserverInit::new();
    init.set_child_list(true);
    init.set_subtree(true);
    let _ = watch.observe_with_options(&doc().body().unwrap(), &init);
    *holder.borrow_mut() = Some(watch.clone());
    let stop = Closure::once_into_js(move || watch.disconnect());
    let _ = web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(stop.unchecked_ref(), 3000);
}
