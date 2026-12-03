//! 3D-ANSICHT ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/view3dDialog.ts` (Kennungen, Klassen):
//! Ansicht (Teile, Fräsergebnis, auf dem runden Teil), Material, Dicke, Platte, Abheben, Drehen, Info und Hinweis.
//! Die 3D-Vorschau (WebGL in den Canvas dieses Fensters), das Fräsergebnis aus dem G-Code und das Merken macht das
//! Fenster (host) – Rust zeichnet, meldet Änderungen und zeigt, was der Aufbau zurückmeldet (auch später, beim Rechnen).
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Opt {
    v: String,
    label: String,
}
#[derive(Deserialize, Clone)]
struct Item {
    id: String,
    label: String,
}
#[derive(Deserialize, Clone)]
struct Group {
    label: String,
    items: Vec<Item>,
}
#[derive(Deserialize)]
struct Init {
    /// leer = nur eine Ansicht (keine Auswahl)
    modes: Vec<Opt>,
    mode: String,
    material: String,
    sheet: bool,
    lift: String,
    spin: bool,
    groups: Vec<Group>,
}
#[derive(Deserialize, Clone, Default)]
struct Layout {
    mode: String,
    sheet: bool,
    thick: String,
    hint: String,
}
#[derive(Deserialize, Default)]
struct Tell {
    layout: Option<Layout>,
    info: Option<String>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Fenster öffnen. host: bind(cb), build(keep), material(v), thick(v), sheet(b), lift(v), spin(b), mode(v), close()
#[wasm_bindgen]
pub fn open_view3d(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, arg: JsValue| {
        host.with_value(|h| js_fn(h, name).map(|f| f.call1(&JsValue::NULL, &arg)));
    };
    let layout = RwSignal::new(None::<Layout>);
    let info = RwSignal::new(String::new());

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(l) = m.layout {
            // Dicke wie im bisherigen Fenster bei jedem Aufbau neu ins Feld
            if let Some(i) = document()
                .get_element_by_id("v3d-thick")
                .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
            {
                i.set_value(&l.thick);
            }
            let _ = layout.try_set(Some(l));
        }
        if let Some(s) = m.info {
            let _ = info.try_set(s);
        }
    });
    host.with_value(|h| js_fn(h, "bind").map(|f| f.call1(&JsValue::NULL, &cb.into_js_value())));

    let close = move || {
        call("close", JsValue::UNDEFINED);
        dlg::close();
    };
    let is = move |f: fn(&Layout) -> bool| {
        move || {
            layout.with(|l| match l {
                Some(l) if !f(l) => "none",
                _ => "",
            })
        }
    };
    let Init {
        modes,
        mode,
        material,
        sheet,
        lift,
        spin,
        groups,
    } = init;

    dlg::open(move || {
        let mode_sel = (!modes.is_empty()).then(|| {
            let cur = mode.clone();
            view! {
                <select id="v3d-mode" class="prop-input" style="width:auto;" on:change=move |ev| call("mode", JsValue::from_str(&event_target_value(&ev)))>
                    {modes.iter().map(|m| { let on = m.v == cur; view! { <option value=m.v.clone() prop:selected=on>{m.label.clone()}</option> } }).collect_view()}
                </select>
            }
        });
        let mat_opts = groups
            .iter()
            .map(|g| {
                view! {
                    <optgroup label=g.label.clone()>
                        {g.items.iter().map(|m| { let on = m.id == material; view! { <option value=m.id.clone() prop:selected=on>{m.label.clone()}</option> } }).collect_view()}
                    </optgroup>
                }
            })
            .collect_view();
        view! {
            <div id="v3d-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(1000px, calc(100vw - 32px));">
                    <h3>{format!("🧊 {}", t("v3d.title"))}</h3>
                    <canvas id="v3d-cv" style="width:100%;height:min(520px, calc(100vh - 260px));border-radius:10px;cursor:grab;display:block;"></canvas>
                    <div class="v3d-bar">
                        {mode_sel}
                        <label>{format!("{} ", t("rot.material"))}<select id="v3d-mat" class="prop-input" style="width:auto;"
                            on:change=move |ev| call("material", JsValue::from_str(&event_target_value(&ev)))>{mat_opts}</select></label>
                        <label class="v3d-thickrow" style:display=is(|l| l.mode != "cylinder" && l.mode != "cylCarve")>{format!("{} ", t("v3d.thick"))}
                            <input id="v3d-thick" type="number" min="0.2" step="0.5" class="prop-input" style="width:70px;"
                                on:change=move |ev| call("thick", JsValue::from_str(&event_target_value(&ev)))/></label>
                        <label class="eng-ck v3d-parts" style:display=is(|l| l.mode == "parts")><input type="checkbox" id="v3d-sheet" prop:checked=sheet
                            on:change=move |ev| call("sheet", JsValue::from_bool(event_target_checked(&ev)))/>{format!(" {}", t("v3d.sheet"))}</label>
                        <label class="v3d-parts v3d-lift" style:display=is(|l| l.mode == "parts" && l.sheet)>{format!("{} ", t("v3d.lift"))}
                            <input id="v3d-lift" type="range" min="0" max="60" step="1" style="width:110px;" prop:value=lift.clone()
                                on:input=move |ev| call("lift", JsValue::from_str(&event_target_value(&ev)))/></label>
                        <label class="eng-ck"><input type="checkbox" id="v3d-spin" prop:checked=spin
                            on:change=move |ev| call("spin", JsValue::from_bool(event_target_checked(&ev)))/>{format!(" {}", t("rot.spin"))}</label>
                        <span class="dlg-hint" id="v3d-info" style="margin-left:auto;">{move || info.get()}</span>
                    </div>
                    <div class="dlg-hint" id="v3d-hint">{move || layout.with(|l| l.as_ref().map(|l| l.hint.clone()).unwrap_or_default())}</div>
                    <div class="dlg-buttons"><button id="v3d-close" class="btn-primary" style="margin-left:auto;" on:click=move |_| close()>{t("dlg.close")}</button></div>
                </div>
            </div>
        }
    })?;
    call("build", JsValue::FALSE);
    Ok(())
}
