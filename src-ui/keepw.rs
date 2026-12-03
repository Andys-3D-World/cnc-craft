//! SPERRZONE ALS RUST-FENSTER (Schalter „Rust“): Höhe und Abstand für die gewählten Formen. Gleiches Fenster wie `keepTs` in
//! `src/ui/keepOutDialog.ts` (Kennungen, Klassen). Rust zeichnet, meldet Eingaben und Klicks und zeigt die sichere Höhe, die
//! zurückkommt. Prüfen, Setzen, Entfernen und Merken bleiben im Fenster. Die Texte kommen aus den Sprachpaketen (eigene Pakete
//! laufen durch safeText) und stehen wie im bisherigen Fenster als HTML da.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Init {
    h: String,
    m: String,
    any_on: bool,
}
#[derive(Deserialize, Default)]
struct Tell {
    safe: Option<String>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}

/// Fenster schließen (das Fenster ruft es aus seinem remove())
#[wasm_bindgen]
pub fn close_keepout() {
    dlg::close();
}

/// Fenster öffnen. texts: ko.* (übersetzt), init: {h, m, anyOn}. host: bind(cb), input(id, v), ok(), remove(), close()
#[wasm_bindgen]
pub fn open_keepout(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx: HashMap<String, String> = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let t = move |k: &str| tx.get(k).cloned().unwrap_or_else(|| k.to_string());
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(text) = m.safe {
            if let Some(e) = document().get_element_by_id("ko-safe") {
                let _ = js_sys::Reflect::set(&e, &"textContent".into(), &s(&text));
            }
        }
    });
    call("bind", &[cb.into_js_value()]);

    let (title, hint, height, margin, cancel, remove, apply) = (
        t("ko.title"),
        t("ko.hint"),
        t("ko.height"),
        t("ko.margin"),
        t("ko.cancel"),
        t("ko.remove"),
        t("ko.apply"),
    );
    let Init { h, m, any_on } = init;
    let rm = any_on.then(|| {
        view! { <button type="button" class="btn-secondary" id="ko-remove" inner_html=remove on:click=move |_| { call("remove", &[]); }></button> }
    });

    dlg::open(move || {
        view! {
            <div id="keepout-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:440px;">
                    <h3 inner_html=title></h3>
                    <div class="dlg-hint" inner_html=hint></div>
                    <label class="dlg-row"><span inner_html=height></span><span class="dlg-num"><input id="ko-height" type="number" step="1" min="-100" max="500" prop:value=h
                        on:input=move |ev| { call("input", &[s("ko-height"), s(&event_target_value(&ev))]); }/><em>mm</em></span></label>
                    <label class="dlg-row"><span inner_html=margin></span><span class="dlg-num"><input id="ko-margin" type="number" step="1" min="0" max="100" prop:value=m
                        on:input=move |ev| { call("input", &[s("ko-margin"), s(&event_target_value(&ev))]); }/><em>mm</em></span></label>
                    <div class="dlg-hint" id="ko-safe"></div>
                    <div class="dlg-buttons">
                        <button type="button" class="btn-secondary" id="ko-cancel" inner_html=cancel on:click=move |_| { call("close", &[]); }></button>
                        {rm}
                        <button type="button" class="btn-primary" id="ko-ok" inner_html=apply on:click=move |_| { call("ok", &[]); }></button>
                    </div>
                </div>
            </div>
        }
    })?;
    // wie bisher: Cursor in die Höhe, Inhalt markiert
    if let Some(e) = document()
        .get_element_by_id("ko-height")
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
    {
        let _ = e.focus();
        e.select();
    }
    Ok(())
}
