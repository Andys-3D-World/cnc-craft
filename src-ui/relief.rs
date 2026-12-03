//! RELIEF-FENSTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/reliefDialog.ts` (Kennungen,
//! Klassen), einmal für ein Bild und einmal für die gewählten Formen. Werte merken, 3D-Vorschau (WebGL in den Canvas
//! dieses Fensters) und „Weiter“ macht das Fenster (host) – Rust zeichnet das Formular, meldet Eingaben und zeigt,
//! was zurückkommt. Der Name kommt aus der Datei: nur als Text.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Default)]
struct Fill {
    vals: HashMap<String, String>,
    checks: HashMap<String, bool>,
    sels: HashMap<String, String>,
}
#[derive(Deserialize)]
struct SetVal {
    id: String,
    v: String,
}
#[derive(Deserialize)]
struct Warn {
    show: bool,
    text: String,
}
#[derive(Deserialize)]
struct Next {
    off: bool,
    text: String,
}
#[derive(Deserialize, Default)]
struct Tell {
    fill: Option<Fill>,
    set: Option<SetVal>,
    size: Option<String>,
    warn: Option<Warn>,
    next: Option<Next>,
}
#[derive(Deserialize)]
struct Init {
    kind: String,
    title: String,
    name: String,
    hint: String,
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

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_relief() {
    dlg::close();
}

/// Fenster öffnen. init: {kind: "image"|"vector", title, name, hint}. host: bind(cb), start(), num(id,v), changed(),
/// check(id,on), select(id,v), next(), close()
#[wasm_bindgen]
pub fn open_relief(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    let size = RwSignal::new(String::new());
    let warn = RwSignal::new((false, String::new()));
    let next = RwSignal::new((false, format!("▶ {}", t("rlf.next"))));

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        // Felder wie bisher über .value/.checked (fehlt ein Feld in dieser Art Fenster, bleibt es weg)
        if let Some(f) = m.fill {
            for (id, v) in &f.vals {
                set_prop(id, "value", &s(v));
            }
            for (id, on) in &f.checks {
                set_prop(id, "checked", &JsValue::from_bool(*on));
            }
            for (id, v) in &f.sels {
                set_prop(id, "value", &s(v));
            }
        }
        if let Some(x) = m.set {
            set_prop(&x.id, "value", &s(&x.v));
        }
        if let Some(x) = m.size {
            let _ = size.try_set(x);
        }
        if let Some(x) = m.warn {
            let _ = warn.try_set((x.show, x.text));
        }
        if let Some(x) = m.next {
            let _ = next.try_set((x.off, x.text));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let num = move |id: &'static str, label: &str, unit: &'static str, step: &'static str, tip: &str| {
        let tip = if tip.is_empty() { None } else { Some(t(tip)) };
        view! {
            <div class="dlg-row" data-tip=tip><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" step=step class="prop-input"
                on:input=move |ev| { call("num", &[s(id), s(&event_target_value(&ev))]); }
                on:change=move |_| { call("changed", &[]); }/><em>{unit}</em></span></div>
        }
    };
    let check = move |id: &'static str, label: &str| {
        view! {
            <label class="eng-ck"><input type="checkbox" id=id
                on:change=move |ev| { call("check", &[s(id), JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t(label))}</label>
        }
    };
    let select = move |id: &'static str, label: &str, opts: &[(&'static str, &str)]| {
        let opts = opts.iter().map(|(v, k)| view! { <option value=*v>{t(k)}</option> }).collect_view();
        view! {
            <div class="dlg-row"><span>{t(label)}</span><select id=id class="prop-input" style="width:auto;"
                on:change=move |ev| { call("select", &[s(id), s(&event_target_value(&ev))]); }>{opts}</select></div>
        }
    };
    let form = if init.kind == "vector" {
        view! {
            <div class="dlg-hint">{t("rlf.vectorHint")}</div>
            {num("rlf-vheight", "rlf.vHeight", "mm", "0.1", "")}{num("rlf-base", "rlf.base", "mm", "0.5", "rlf.baseTip")}
            {select("rlf-profile", "rlf.profile", &[("round", "rlf.profile.round"), ("slope", "rlf.profile.slope"), ("dome", "rlf.profile.dome")])}
            {num("rlf-vwidth", "rlf.vWidth", "mm", "0.1", "rlf.vWidthTip")}
            {num("rlf-vsmooth", "rlf.smooth", "mm", "0.1", "rlf.vSmoothTip")}
            {num("rlf-vpad", "rlf.vPad", "mm", "0.5", "rlf.vPadTip")}
        }
        .into_any()
    } else {
        view! {
            <div class="c3d-sec">{t("rlf.secSize")}</div>
            {num("rlf-w", "rlf.width", "mm", "0.1", "")}{num("rlf-h", "rlf.height", "mm", "0.1", "")}
            {check("rlf-keep", "rlf.keep")}
            <div class="c3d-sec">{t("rlf.secHeight")}</div>
            {num("rlf-depth", "rlf.depth", "mm", "0.1", "")}{num("rlf-base", "rlf.base", "mm", "0.5", "rlf.baseTip")}
            {check("rlf-invert", "rlf.invert")}
            {num("rlf-smooth", "rlf.smooth", "mm", "0.1", "rlf.smoothTip")}
            {num("rlf-contrast", "rlf.contrast", "", "0.1", "")}{num("rlf-gamma", "rlf.gamma", "", "0.1", "rlf.gammaTip")}
            <div class="c3d-sec">{t("rlf.secEdge")}</div>
            {num("rlf-border", "rlf.border", "mm", "0.5", "rlf.borderTip")}{num("rlf-fade", "rlf.fade", "mm", "0.5", "rlf.fadeTip")}
            {select("rlf-fadeto", "rlf.fadeTo", &[("top", "rlf.fadeTo.top"), ("bottom", "rlf.fadeTo.bottom")])}
        }
        .into_any()
    };
    let hint = (!init.hint.is_empty()).then(|| view! { <div class="mat-beta">{t(&init.hint)}</div> });
    let detail = select(
        "rlf-detail",
        "rlf.detail",
        &[("low", "rlf.detail.low"), ("mid", "rlf.detail.mid"), ("high", "rlf.detail.high")],
    );
    let title = format!("🏔 {} ", t(&init.title));
    let name = init.name;

    dlg::open(move || {
        view! {
            <div id="rlf-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:min(1000px, calc(100vw - 32px));">
                    <h3>{title}<span class="dlg-hint" id="rlf-name" style="font-weight:400;">{name}</span></h3>
                    <div class="c3d-grid">
                        <div class="c3d-form">
                            {hint}
                            {form}
                            {detail}
                            <div class="dlg-hint" id="rlf-size" prop:textContent=move || size.get()></div>
                        </div>
                        <div class="c3d-view">
                            <canvas id="rlf-cv"></canvas>
                            <div id="rlf-warn" class="mat-beta" style:display=move || if warn.with(|w| w.0) { "" } else { "none" }
                                prop:textContent=move || warn.with(|w| w.1.clone())></div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="rlf-next" class="btn-primary" prop:disabled=move || next.with(|n| n.0) prop:textContent=move || next.with(|n| n.1.clone())
                            on:click=move |_| { call("next", &[]); }></button>
                        <button id="rlf-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{t("dlg.close")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    call("start", &[]);
    Ok(())
}
