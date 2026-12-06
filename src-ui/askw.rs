//! KLEINE FRAGE-FENSTER ALS RUST-FENSTER (gleiche Kennungen, Klassen, Abläufe wie vorher in TypeScript):
//! „Bild gravieren oder nachzeichnen?“ beim Bild-Import (vorher chooseImageUse in src/importers/importManager.ts) und
//! „Hinzufügen oder ersetzen?“ beim Einlesen einer Bibliothek (vorher askImportMode in src/libraryBackup.ts).
//! Datei- und Programmnamen stehen nur als Text im Fenster.
use crate::dlg;
use crate::fixw::{get, mcall, Host};
use js_sys::{Function, Reflect};
use leptos::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
fn focus(sel: &str) {
    if let Some(b) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector(sel).ok().flatten())
        .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    {
        let _ = b.focus();
    }
}

/// Antwort genau einmal geben und das Fenster schließen
fn answer(h: &Host, once: &Rc<Cell<bool>>, v: JsValue) {
    dlg::close();
    if once.replace(true) {
        return;
    }
    h.call("resolve", &[v]);
}

/// Bild gravieren oder nachzeichnen? host: { t, name, mill, resolve(how | null) }
#[wasm_bindgen]
pub fn imguse_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let name = jstr(&get(&h.0, "name"));
    let mill = get(&h.0, "mill").is_truthy();
    let once = Rc::new(Cell::new(false));
    let st = StoredValue::new_local((h.clone(), once));
    let pick = move |how: &'static str| {
        st.with_value(|(h, o)| answer(h, o, if how.is_empty() { JsValue::NULL } else { how.into() }));
    };
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let h2 = h.clone();
        let btn = move |how: &'static str, key: &'static str| {
            let (b, d) = (h2.t(&format!("img.{key}")), h2.t(&format!("img.{key}D")));
            view! { <button type="button" class="imguse-btn" data-how=how on:click=move |_| pick(how)><b>{b}</b><span>{d}</span></button> }
        };
        view! {
            <div id="imguse-overlay" class="dlg-overlay"
                on:mousedown=move |e| { if e.target() == e.current_target() { pick("") } }
                on:keydown=move |e| { e.stop_propagation(); if e.key() == "Escape" { pick("") } }>
                <div class="dlg-box" role="dialog" style="width:420px;">
                    <h3>{format!("🖼️ {}", t("img.choose"))}</h3>
                    <div class="dlg-hint imguse-file">{name}</div>
                    {btn("engrave", "engrave")}
                    {btn("trace", "trace")}
                    {mill.then(|| view! { {btn("relief", "relief")}{btn("vcarve", "vcarve")} })}
                    <div class="dlg-buttons"><button type="button" class="btn-secondary" data-how="" on:click=move |_| pick("")>{t("dlg.cancel")}</button></div>
                </div>
            </div>
        }
    })?;
    focus("#imguse-overlay .imguse-btn");
    Ok(())
}

/// Bibliothek einlesen: hinzufügen / ersetzen / abbrechen.
/// host: { t, inFile, replaceDesc (fertige Texte), app, created (aus der Datei), resolve(true = ersetzen, false = hinzufügen, null) }
#[wasm_bindgen]
pub fn lib_ask_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    // [f.app, Datum].filter(Boolean).join(" · ") – nur wenn es eins von beiden gibt
    let app = get(&h.0, "app");
    let created = get(&h.0, "created");
    let date = created.is_truthy().then(|| js_sys::Date::new(&created));
    let meta = (app.is_truthy() || date.is_some()).then(|| {
        let d = date
            .as_ref()
            .filter(|d| !d.get_time().is_nan())
            .map(|d| jstr(&mcall(d, "toLocaleString", &[])))
            .unwrap_or_default();
        let mut parts = vec![];
        if app.is_truthy() {
            parts.push(jstr(&app));
        }
        if !d.is_empty() {
            parts.push(d);
        }
        parts.join(" · ")
    });
    let once = Rc::new(Cell::new(false));
    let st = StoredValue::new_local((h.clone(), once));
    let pick = move |v: JsValue| st.with_value(|(h, o)| answer(h, o, v));
    let (in_file, replace_desc) = (jstr(&get(&h.0, "inFile")), jstr(&get(&h.0, "replaceDesc")));
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let pick2 = pick;
        view! {
            <div id="lib-import-overlay" class="dlg-overlay"
                on:mousedown=move |e| { if e.target() == e.current_target() { pick(JsValue::NULL) } }
                on:keydown=move |e| { e.stop_propagation(); if e.key() == "Escape" { pick(JsValue::NULL) } }>
                <div class="dlg-box lib-io-box" role="dialog">
                    <h3>{format!("⬆ {}", t("lib.io.askTitle"))}</h3>
                    <div class="lib-io-file">{in_file}{meta.map(|m| view! { <small>{m}</small> })}</div>
                    <button id="lib-io-add" class="lib-io-choice" on:click=move |_| pick2(false.into())>
                        <b>{format!("＋ {}", t("lib.io.add"))}</b><span>{t("lib.io.addDesc")}</span></button>
                    <button id="lib-io-replace" class="lib-io-choice lib-io-danger" on:click=move |_| {
                        let ok = web_sys::window()
                            .and_then(|w| w.confirm_with_message(&st.with_value(|(h, _)| h.t("lib.io.replaceConfirm"))).ok())
                            .unwrap_or(false);
                        if ok { pick2(true.into()) }
                    }>
                        <b>{format!("♻ {}", t("lib.io.replace"))}</b><span>{replace_desc}</span></button>
                    <div class="dlg-buttons"><button id="lib-io-cancel" class="btn-secondary" style="flex:1;" on:click=move |_| pick2(JsValue::NULL)>{t("dlg.cancel")}</button></div>
                </div>
            </div>
        }
    })?;
    let cb = Closure::once_into_js(|| focus("#lib-io-add"));
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
    Ok(())
}
