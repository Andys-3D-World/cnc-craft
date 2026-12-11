//! RECHNEN IN ZAHLENFELDERN + MASSNAMEN. Tippt man in irgendein Zahlenfeld etwas zum Rechnen („100/3“, „(40+5)*2“,
//! „dicke*2“), wird das Feld solange zum Textfeld; Enter oder Verlassen rechnet aus und schreibt die Zahl hinein, Esc
//! stellt den alten Wert wieder her. Bis dahin merkt der Rest des Programms nichts: kein „input“, kein „change“ – ein
//! halb getipptes „100/“ wirkt also nirgends (wichtig bei Feldern, die die Maschine betreffen).
//! „dicke=3“ merkt sich den Namen; die Liste steht im Fenster „Maßnamen“. Gerechnet wird in calc.rs.
//! In Zoll-Feldern (unitfld.rs, schon Textfelder) rechnet units.rs.
use crate::calc;
use crate::dlg;
use js_sys::{Object, Reflect};
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, KeyboardEvent};

const KEY: &str = "cnc_craft_names";
const MAX_NAMES: usize = 100;

struct Active {
    el: HtmlInputElement,
    /// Wert vor dem Rechnen
    before: String,
    /// was davon schon im Feld stand, bevor es zum Textfeld wurde (angefangene Ziffern)
    typed: String,
}
thread_local! {
    /// das Feld, in dem gerade gerechnet wird
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    /// zuletzt wurde im Zahlenfeld eine Ziffer getippt (dann hängt „-“ oder ein Buchstabe dahinter, statt alles zu ersetzen)
    static DIGIT: RefCell<bool> = const { RefCell::new(false) };
    /// Zahlenfeld und sein Wert beim Hineinklicken bzw. nach der letzten Änderung – dahin bringt Esc zurück
    static BASE: RefCell<Option<(HtmlInputElement, String)>> = const { RefCell::new(None) };
    static READY: RefCell<bool> = const { RefCell::new(false) };
}

fn t(k: &str, vars: &[(&str, String)]) -> String {
    dlg::tr(k, vars)
}

// ------------------------------------------------------------------ Namen

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
/// gespeicherte Namen, geprüft (die Datei kann fremd sein)
fn names() -> BTreeMap<String, f64> {
    let raw = storage().and_then(|s| s.get_item(KEY).ok().flatten()).unwrap_or_default();
    let m: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&raw).unwrap_or_default();
    m.into_iter().filter_map(|(k, v)| Some((k, v.as_f64()?))).filter(|(k, _)| calc::name_ok(k)).take(MAX_NAMES).collect()
}
fn keep(m: &BTreeMap<String, f64>) {
    if let (Some(s), Ok(j)) = (storage(), serde_json::to_string(m)) {
        let _ = s.set_item(KEY, &j);
    }
}
fn remember(name: &str, v: f64) -> bool {
    let mut m = names();
    if m.len() >= MAX_NAMES && !m.contains_key(name) {
        return false;
    }
    m.insert(name.to_string(), v);
    keep(&m);
    true
}

fn why(e: &calc::Err) -> String {
    match e {
        calc::Err::Unknown(n) => t("calc.unknown", &[("n", n.clone())]),
        calc::Err::Math => t("calc.math", &[]),
        calc::Err::Syntax => t("calc.syntax", &[]),
    }
}
fn work(text: &str) -> Result<(Option<String>, f64), calc::Err> {
    let m = names();
    calc::field(text, &|n| m.get(n).copied())
}

// ------------------------------------------------------------------ Feld

fn is_active(el: &JsValue) -> bool {
    ACTIVE.with(|a| a.borrow().as_ref().is_some_and(|a| JsValue::from(a.el.clone()) == *el))
}
fn event(name: &str) -> web_sys::Event {
    let init = Object::new();
    let _ = Reflect::set(&init, &"bubbles".into(), &true.into());
    let ctor: js_sys::Function = Reflect::get(&js_sys::global(), &"Event".into()).unwrap().unchecked_into();
    Reflect::construct(&ctor, &js_sys::Array::of2(&name.into(), &init)).unwrap().unchecked_into()
}

/// kleine Zeile unter dem Feld: „= 33,3333“ oder was nicht stimmt
fn hint(text: Option<(&str, bool)>) {
    let Some(d) = web_sys::window().and_then(|w| w.document()) else { return };
    let old = d.get_element_by_id("calc-hint");
    let Some((text, bad)) = text else {
        if let Some(o) = old {
            o.remove();
        }
        return;
    };
    let Some(r) = ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.el.get_bounding_client_rect())) else { return };
    let box_ = old.or_else(|| {
        let e = d.create_element("div").ok()?;
        e.set_id("calc-hint");
        d.body()?.append_child(&e).ok()?;
        Some(e)
    });
    let Some(box_) = box_ else { return };
    box_.set_text_content(Some(text));
    box_.set_class_name(if bad { "bad" } else { "" });
    let st = box_.unchecked_ref::<HtmlElement>().style();
    let _ = st.set_property("left", &format!("{}px", r.left()));
    let _ = st.set_property("top", &format!("{}px", r.bottom() + 4.0));
}
fn live() {
    let Some(text) = ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.el.value())) else { return };
    match work(&text) {
        Ok((n, v)) => hint(Some((&format!("{} = {}", n.unwrap_or_default(), calc::field_text(v)).trim().to_string(), false))),
        Err(calc::Err::Unknown(n)) => hint(Some((&why(&calc::Err::Unknown(n)), true))),
        Err(_) => hint(Some(("…", false))), // noch nicht fertig getippt
    }
}

fn start(el: HtmlInputElement, text: &str) {
    let typed = el.value();
    let before = BASE.with(|b| b.borrow().as_ref().filter(|(e, _)| *e == el).map(|(_, v)| v.clone())).unwrap_or_else(|| typed.clone());
    el.set_type("text");
    el.set_value(text);
    let n = text.encode_utf16().count() as u32;
    let _ = el.set_selection_range(n, n);
    let _ = el.class_list().add_1("calc-on");
    ACTIVE.with(|a| *a.borrow_mut() = Some(Active { el, before, typed }));
    live();
}
/// zurück zum Zahlenfeld; value = None: alter Wert, sonst Ergebnis (und das Programm erfährt davon)
fn stop(value: Option<String>) {
    let Some(a) = ACTIVE.with(|a| a.borrow_mut().take()) else { return };
    hint(None);
    let _ = a.el.class_list().remove_1("calc-on");
    a.el.set_type("number");
    a.el.set_value(value.as_deref().unwrap_or(&a.before));
    // auch beim Zurück, wenn das Programm die angefangenen Ziffern schon gesehen hat
    if value.is_some() || a.before != a.typed {
        let _ = a.el.dispatch_event(&event("input"));
        let _ = a.el.dispatch_event(&event("change"));
    }
}
fn change(name: &str, v: &str) {
    if let Ok(v) = v.parse() {
        remember(name, v);
    }
}
/// Ergebnis übernehmen; stimmt etwas nicht: Meldung (Enter) bzw. alter Wert (Feld verlassen)
fn commit(leave: bool) {
    let Some(text) = ACTIVE.with(|a| a.borrow().as_ref().map(|a| a.el.value())) else { return };
    if text.trim().is_empty() {
        return stop(None);
    }
    match work(&text) {
        Ok((name, v)) => {
            if let Some(n) = name {
                remember(&n, v);
            }
            stop(Some(calc::field_text(v)));
        }
        Err(_) if leave => stop(None),
        Err(e) => hint(Some((&why(&e), true))),
    }
}

fn number_field(e: &web_sys::Event) -> Option<HtmlInputElement> {
    let el: HtmlInputElement = e.target()?.dyn_into().ok()?;
    (el.type_() == "number" && !el.read_only() && !el.disabled()).then_some(el)
}

fn base(e: &web_sys::Event) {
    if let Some(el) = number_field(e) {
        let v = el.value();
        BASE.with(|b| *b.borrow_mut() = Some((el, v)));
    }
}

fn on_key(e: KeyboardEvent) {
    let Some(target) = e.target() else { return };
    if is_active(&target) {
        match e.key().as_str() {
            "Enter" => {
                e.prevent_default();
                e.stop_immediate_propagation();
                commit(false);
            }
            "Escape" => {
                e.prevent_default();
                e.stop_immediate_propagation();
                stop(None);
            }
            _ => e.stop_immediate_propagation(), // Pfeiltasten & Kürzel gelten jetzt dem Text
        }
        return;
    }
    let Some(el) = number_field(&e) else { return };
    if e.ctrl_key() || e.meta_key() || e.is_composing() {
        DIGIT.with(|d| *d.borrow_mut() = false); // vielleicht „alles auswählen“
        return;
    }
    let key = e.key();
    let mut cs = key.chars();
    let one = match (cs.next(), cs.next()) {
        (Some(c), None) => c,
        _ => {
            match key.as_str() {
                "Backspace" | "End" | "ArrowRight" => DIGIT.with(|d| *d.borrow_mut() = true),
                "Home" | "ArrowLeft" | "Tab" => DIGIT.with(|d| *d.borrow_mut() = false),
                _ => {}
            }
            return;
        }
    };
    let typed = DIGIT.with(|d| *d.borrow());
    let now = el.value();
    let text = match one {
        '0'..='9' | '.' | ',' => {
            DIGIT.with(|d| *d.borrow_mut() = true);
            return;
        }
        '+' | '*' | '/' | '%' | '^' if !now.is_empty() => format!("{now}{one}"),
        '-' if typed && !now.is_empty() => format!("{now}-"),
        '(' => if typed { format!("{now}(") } else { "(".into() },
        '=' => "=".into(),
        c if c.is_alphabetic() => if typed { format!("{now}{c}") } else { c.to_string() },
        _ => return,
    };
    e.prevent_default();
    e.stop_immediate_propagation();
    start(el, &text);
}

/// Eingefügtes („100/3“ aus der Zwischenablage): ein Zahlenfeld würfe die Rechenzeichen weg und machte 1003 daraus
fn on_paste(e: web_sys::Event) {
    let Some(el) = number_field(&e) else { return };
    let Some(data) = Reflect::get(&e, &"data".into()).ok().and_then(|d| d.as_string()) else { return };
    let data = data.trim();
    let sum = |c: char| "+*/%^(=".contains(c) || c.is_alphabetic();
    if data.chars().count() < 2 || data.parse::<f64>().is_ok() || !(data.contains(sum) || data.chars().skip(1).any(|c| c == '-')) {
        return;
    }
    e.prevent_default();
    e.stop_immediate_propagation();
    let text = if DIGIT.with(|d| *d.borrow()) { format!("{}{data}", el.value()) } else { data.to_string() };
    start(el, &text);
}

/// einmal beim Start: lauscht ganz oben, vor allen anderen
pub fn init() {
    if READY.with(|r| std::mem::replace(&mut *r.borrow_mut(), true)) {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    let on = |name: &str, f: Closure<dyn FnMut(JsValue)>| {
        let _ = w.add_event_listener_with_callback_and_bool(name, f.into_js_value().unchecked_ref(), true);
    };
    on("keydown", Closure::new(|e: JsValue| on_key(e.unchecked_into())));
    on(
        "input",
        Closure::new(|e: JsValue| {
            let e: web_sys::Event = e.unchecked_into();
            if e.target().is_some_and(|t| is_active(&t)) {
                e.stop_immediate_propagation();
                live();
            }
        }),
    );
    on(
        "change",
        Closure::new(|e: JsValue| {
            let e: web_sys::Event = e.unchecked_into();
            if e.target().is_some_and(|t| is_active(&t)) {
                e.stop_immediate_propagation();
                commit(true);
            } else {
                base(&e);
            }
        }),
    );
    on("beforeinput", Closure::new(|e: JsValue| on_paste(e.unchecked_into())));
    on("focusin", Closure::new(|e: JsValue| base(&e.unchecked_into())));
    on(
        "focusout",
        Closure::new(|e: JsValue| {
            let e: web_sys::Event = e.unchecked_into();
            if e.target().is_some_and(|t| is_active(&t)) {
                commit(true);
            }
        }),
    );
    for n in ["focusin", "mousedown"] {
        on(n, Closure::new(|_: JsValue| DIGIT.with(|d| *d.borrow_mut() = false)));
    }
}

// ------------------------------------------------------------------ Fenster „Maßnamen“

pub fn open_names() -> Result<(), JsValue> {
    let (list, set_list) = signal(names());
    let (name, set_name) = signal(String::new());
    let (value, set_value) = signal(String::new());
    let (msg, set_msg) = signal(String::new());
    let add = move || {
        let n = name.get_untracked().trim().to_lowercase();
        if !calc::name_ok(&n) {
            return set_msg.set(t("calc.badName", &[]));
        }
        match work(&value.get_untracked()) {
            Ok((None, v)) => {
                if !remember(&n, v) {
                    return set_msg.set(t("calc.full", &[]));
                }
                set_list.set(names());
                set_name.set(String::new());
                set_value.set(String::new());
                set_msg.set(String::new());
            }
            Ok(_) => set_msg.set(t("calc.syntax", &[])),
            Err(e) => set_msg.set(why(&e)),
        }
    };
    dlg::open(move || {
        view! {
            <div id="names-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(460px, calc(100vw - 32px));">
                    <h3>{t("calc.names", &[])}</h3>
                    <div class="dlg-hint">{t("calc.namesHint", &[])}</div>
                    <div id="names-list" class="names-list">
                        {move || list.get().into_iter().map(|(k, v)| {
                            let (a, b) = (k.clone(), k.clone());
                            view! {
                                <div class="dlg-row"><span>{k}</span><span class="dlg-num">
                                    <input type="number" step="any" data-unit="none" prop:value=calc::field_text(v)
                                        on:change=move |ev| change(&a, &event_target_value(&ev)) />
                                    <button class="btn-secondary" title=t("calc.remove", &[]) on:click=move |_| {
                                        let mut m = names();
                                        m.remove(&b);
                                        keep(&m);
                                        set_list.set(m);
                                    }>"✕"</button>
                                </span></div>
                            }
                        }).collect_view()}
                    </div>
                    <div class="dlg-row names-new">
                        <input id="names-name" type="text" maxlength="24" placeholder=t("calc.name", &[]) prop:value=move || name.get()
                            on:input=move |ev| set_name.set(event_target_value(&ev)) />
                        <span>"="</span>
                        <input id="names-value" type="text" maxlength="60" placeholder=t("calc.value", &[]) prop:value=move || value.get()
                            on:input=move |ev| set_value.set(event_target_value(&ev))
                            on:keydown=move |ev| { if ev.key() == "Enter" { add(); } } />
                        <button id="names-add" class="btn-secondary" on:click=move |_| add()>{format!("+ {}", t("calc.add", &[]))}</button>
                    </div>
                    <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || msg.get()}</div>
                    <div class="dlg-buttons"><button id="names-ok" class="btn-primary" on:click=move |_| dlg::close()>{t("dlg.close", &[])}</button></div>
                </div>
            </div>
        }
    })?;
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("names-name")).and_then(|e: Element| e.dyn_into::<HtmlElement>().ok()) {
        let _ = e.focus();
    }
    Ok(())
}
