//! „ROHTEIL BEIDSEITIG PLANEN“ / „OPFERPLATTE PLANEN“ ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `facingTs` in
//! `src/ui/facingDialog.ts` (Kennungen, Klassen). Texte kommen schon übersetzt; Rust zeichnet, meldet Eingaben und zeigt Hinweis,
//! Warnung, Sperre und die nachgeführte Zustellung. Bahn, G-Code, Merken und „Als Auftrag laden“ bleiben im Fenster – geladen
//! wird nur, gestartet wird nichts. Werkzeugnamen nur als Text.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Row {
    id: String,
    label: String,
    unit: String,
    step: String,
    tip: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Spec {
    title: String,
    intro: String,
    top: Vec<Row>,
    tool_label: String,
    tools: Vec<(String, String)>,
    mid: Vec<Row>,
    dir_label: String,
    dirs: Vec<(String, String)>,
    steps: Vec<String>,
    load: String,
    close: String,
    vals: HashMap<String, String>,
    tool: String,
    dir: String,
}
#[derive(Deserialize, Default)]
struct Tell {
    info: Option<String>,
    warn: Option<String>,
    off: Option<bool>,
    val: Option<(String, String)>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = document().get_element_by_id(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}
/// leere Angabe = kein Attribut
fn opt(v: String) -> Option<String> {
    (!v.is_empty()).then_some(v)
}

/// Fenster schließen (das Fenster ruft es aus seinem remove())
#[wasm_bindgen]
pub fn close_facing() {
    dlg::close();
}

/// Fenster öffnen. spec: FSpec aus facingDialog.ts. host: bind(cb), input(id, v), tool(id), dir(v), load(), close()
#[wasm_bindgen]
pub fn open_facing(spec: &str, host: JsValue) -> Result<(), JsValue> {
    let spec: Spec = serde_json::from_str(spec).map_err(|e| JsValue::from_str(&e.to_string()))?;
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
        if let Some(t) = m.info {
            set_prop("face-info", "textContent", &s(&t));
        }
        if let Some(t) = m.warn {
            set_prop("face-warn", "textContent", &s(&t));
        }
        if let Some(b) = m.off {
            set_prop("face-load", "disabled", &JsValue::from_bool(b));
        }
        if let Some((id, v)) = m.val {
            set_prop(&id, "value", &s(&v));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let Spec {
        title,
        intro,
        top,
        tool_label,
        tools,
        mid,
        dir_label,
        dirs,
        steps,
        load,
        close,
        vals,
        tool,
        dir,
    } = spec;
    let num = move |r: Row| {
        let v = vals.get(&r.id).cloned().unwrap_or_default();
        let a = r.id.clone();
        view! {
            <div class="dlg-row" data-tip=opt(r.tip)><span>{r.label}</span><span class="dlg-num"><input id=r.id type="number" min="0" step=r.step class="prop-input" prop:value=v
                on:input=move |ev| { call("input", &[s(&a), s(&event_target_value(&ev))]); }/><em>{r.unit}</em></span></div>
        }
    };
    let top = top.into_iter().map(num.clone()).collect_view();
    let mid = mid.into_iter().map(num).collect_view();
    let tools = tools
        .into_iter()
        .map(|(id, l)| {
            let sel = id == tool;
            view! { <option value=id prop:selected=sel>{l}</option> }
        })
        .collect_view();
    let dirs = dirs
        .into_iter()
        .map(|(v, l)| {
            let sel = v == dir;
            view! { <option value=v prop:selected=sel>{l}</option> }
        })
        .collect_view();
    let steps = steps.into_iter().map(|t| view! { <li>{t}</li> }).collect_view();

    dlg::open(move || {
        view! {
            <div id="face-overlay" class="dlg-overlay">
                <div class="dlg-box" role="dialog" style="width:min(520px, calc(100vw - 32px));">
                    <h3>{title}</h3>
                    <div class="dlg-hint">{intro}</div>
                    {top}
                    <div class="dlg-row"><span>{tool_label}</span>
                        <select id="face-tool" class="prop-input" style="width:260px;max-width:60%;"
                            on:change=move |ev| { call("tool", &[s(&event_target_value(&ev))]); }>{tools}</select></div>
                    {mid}
                    <div class="dlg-row"><span>{dir_label}</span><select id="face-dir" class="prop-input" style="width:auto;"
                        on:change=move |ev| { call("dir", &[s(&event_target_value(&ev))]); }>{dirs}</select></div>
                    <div class="dlg-hint" id="face-info"></div>
                    <div class="dlg-hint" id="face-warn" style="color:var(--lt-amber, #ffb454);"></div>
                    <ol class="dlg-hint" style="margin:6px 0 0 18px;padding:0;">{steps}</ol>
                    <div class="dlg-buttons">
                        <button id="face-load" class="btn-primary" on:click=move |_| { call("load", &[]); }>{load}</button>
                        <button id="face-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{close}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
