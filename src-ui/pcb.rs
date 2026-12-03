//! PLATINEN-FENSTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/pcbDialog.ts` (Kennungen,
//! Klassen): links Dateien mit ihrer Rolle, Seite, Lage, Isolieren, Bohren, Kontur; rechts die Vorschau.
//! Lesen der Dateien, Isolationsbahnen, Zeichnen in den Canvas und Einfügen macht das Fenster (host) – Rust zeichnet
//! das Formular, meldet Eingaben und zeigt, was zurückkommt. Datei- und Lochlisten werden wie bisher ganz neu gezeichnet.
//! Hinweise über textContent wie bisher: die App ersetzt „⚠“ im Text durch ein Bild – ein von Leptos gemerkter
//! Textknoten hinge danach nicht mehr im Fenster und neue Hinweise kämen nicht an.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Opt {
    v: String,
    label: String,
    sel: bool,
}
#[derive(Deserialize, Clone)]
struct FileRow {
    i: u32,
    name: String,
    short: String,
    opts: Vec<Opt>,
}
#[derive(Deserialize, Clone)]
struct HoleRow {
    d: f64,
    label: String,
    opts: Vec<Opt>,
}
#[derive(Deserialize, Clone, Default)]
struct Status {
    vals: HashMap<String, String>,
    checks: HashMap<String, bool>,
    side: String,
    info: String,
    warn: String,
    #[serde(rename = "okOff")]
    ok_off: bool,
}
#[derive(Deserialize, Default)]
struct Tell {
    files: Option<Vec<FileRow>>,
    holes: Option<Vec<HoleRow>>,
    width: Option<String>,
    status: Option<Status>,
}
#[derive(Deserialize)]
struct Tools {
    iso: Vec<Opt>,
    out: Vec<Opt>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn el(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}
fn set_prop(id: &str, key: &str, v: &JsValue) {
    if let Some(e) = el(id) {
        let _ = js_sys::Reflect::set(&e, &key.into(), v);
    }
}

const NUMS: [&str; 8] = [
    "pcb-x",
    "pcb-y",
    "pcb-thick",
    "pcb-iso-depth",
    "pcb-passes",
    "pcb-overlap",
    "pcb-drill-more",
    "pcb-out-more",
];
const CHECKS: [&str; 4] = ["pcb-iso-on", "pcb-drill-on", "pcb-out-on", "pcb-tabs"];

fn opts(list: Vec<Opt>) -> impl IntoView {
    list.into_iter()
        .map(|o| view! { <option value=o.v selected=o.sel>{o.label}</option> })
        .collect_view()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_pcb() {
    dlg::close();
}

/// Fenster öffnen. tools: {iso, out} (Auswahllisten). host: bind(cb), start(), num(id,v), changed(), check(id,on), side(v),
/// isoTool(v), outTool(v), role(i,v), hole(d,v), ok(), close()
#[wasm_bindgen]
pub fn open_pcb(texts: &str, tools: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let tools: Tools = serde_json::from_str(tools).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    // Listen mit Zähler: jede neue Liste zeichnet alle Zeilen neu (wie innerHTML im bisherigen Fenster)
    let files = RwSignal::new((0u32, Vec::<FileRow>::new()));
    let holes = RwSignal::new((0u32, Vec::<HoleRow>::new()));
    let width = RwSignal::new(String::new());
    let status = RwSignal::new(None::<Status>);

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(r) = m.files {
            let _ = files.try_update(|(n, v)| {
                *n += 1;
                *v = r;
            });
        }
        if let Some(r) = m.holes {
            let _ = holes.try_update(|(n, v)| {
                *n += 1;
                *v = r;
            });
        }
        if let Some(w) = m.width {
            let _ = width.try_set(w);
        }
        if let Some(st) = m.status {
            let _ = status.try_set(Some(st));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let num_row = move |id: &'static str, label: &str, unit: &'static str, step: &'static str, tip: &str| {
        let input = view! {
            <input id=id type="number" step=step class="prop-input"
                on:input=move |ev| { call("num", &[s(id), s(&event_target_value(&ev))]); }
                on:change=move |ev| {
                    if let Some(e) = ev.target().and_then(|x| x.dyn_into::<web_sys::HtmlElement>().ok()) { let _ = e.blur(); }
                    call("changed", &[]);
                }/>
        };
        let tip = if tip.is_empty() { None } else { Some(t(tip)) };
        view! { <div class="dlg-row" data-tip=tip><span>{t(label)}</span><span class="dlg-num">{input}<em>{unit}</em></span></div> }
    };
    let check = move |id: &'static str, label: &str| {
        view! {
            <label class="eng-ck"><input type="checkbox" id=id
                on:change=move |ev| { call("check", &[s(id), JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t(label))}</label>
        }
    };
    let file_row = move |f: FileRow| {
        let i = f.i;
        view! {
            <div class="dlg-row"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;max-width:150px;" data-tip=f.name>{f.short}</span>
                <select class="prop-input" data-file=i.to_string() style="width:118px;"
                    on:change=move |ev| { call("role", &[JsValue::from_f64(i as f64), s(&event_target_value(&ev))]); }>{opts(f.opts)}</select></div>
        }
    };
    let hole_row = move |h: HoleRow| {
        let d = h.d;
        view! {
            <div class="dlg-row"><span>{h.label}</span><select class="prop-input" data-hole=format!("{d}") style="width:170px;"
                on:change=move |ev| { call("hole", &[JsValue::from_f64(d), s(&event_target_value(&ev))]); }>{opts(h.opts)}</select></div>
        }
    };

    dlg::open(move || {
        // Werte in die Felder wie bisher über .value/.checked – ein Feld, in dem man gerade tippt, bleibt
        Effect::new(move |_| {
            let Some(st) = status.get() else { return };
            let active = document().active_element();
            for id in NUMS {
                if let (Some(e), Some(v)) = (el(id), st.vals.get(id)) {
                    if active.as_ref() != Some(&e) {
                        let _ = js_sys::Reflect::set(&e, &"value".into(), &s(v));
                    }
                }
            }
            for id in CHECKS {
                if let Some(on) = st.checks.get(id) {
                    set_prop(id, "checked", &JsValue::from_bool(*on));
                }
            }
            set_prop("pcb-side", "value", &s(&st.side));
        });
        let file_list = view! {
            <For each=move || { let (n, v) = files.get(); v.into_iter().enumerate().map(move |(i, r)| (n, i, r)).collect::<Vec<_>>() }
                key=|(n, i, _)| (*n, *i) children=move |(_, _, r)| file_row(r)/>
        };
        let hole_list = view! {
            <For each=move || { let (n, v) = holes.get(); v.into_iter().enumerate().map(move |(i, r)| (n, i, r)).collect::<Vec<_>>() }
                key=|(n, i, _)| (*n, *i) children=move |(_, _, r)| hole_row(r)/>
        };
        view! {
            <div id="pcb-overlay" class="dlg-overlay" on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:min(1080px, calc(100vw - 32px));">
                    <h3>{format!("🔌 {}", t("pcb.title"))}</h3>
                    <div class="c3d-grid">
                        <div class="c3d-form">
                            <div class="c3d-sec">{t("pcb.files")}</div>
                            <div id="pcb-files">{file_list}</div>
                            <div class="dlg-hint">{t("pcb.filesHint")}</div>
                            <div class="dlg-row"><span>{t("pcb.side")}</span><select id="pcb-side" class="prop-input" style="width:auto;"
                                on:change=move |ev| { call("side", &[s(&event_target_value(&ev))]); }>
                                <option value="top">{t("pcb.side.top")}</option><option value="bottom">{t("pcb.side.bottom")}</option></select></div>
                            {num_row("pcb-x", "c3d.posX", "mm", "0.1", "")}{num_row("pcb-y", "c3d.posY", "mm", "0.1", "")}{num_row("pcb-thick", "pcb.thick", "mm", "0.1", "")}
                            <div class="c3d-sec">{check("pcb-iso-on", "pcb.iso")}</div>
                            <div class="dlg-row"><span>{t("pcb.tool")}</span><select id="pcb-iso-tool" class="prop-input" style="width:170px;"
                                on:change=move |ev| { call("isoTool", &[s(&event_target_value(&ev))]); }>{opts(tools.iso)}</select></div>
                            {num_row("pcb-iso-depth", "pcb.isoDepth", "mm", "0.01", "pcb.isoDepthTip")}{num_row("pcb-passes", "pcb.passes", "", "1", "pcb.passesTip")}
                            {num_row("pcb-overlap", "pcb.overlap", "%", "5", "")}
                            <div class="dlg-hint" id="pcb-width" prop:textContent=move || width.get()></div>
                            <div class="c3d-sec">{check("pcb-drill-on", "pcb.drill")}</div>
                            {num_row("pcb-drill-more", "pcb.more", "mm", "0.1", "pcb.moreTip")}
                            <div id="pcb-holes">{hole_list}</div>
                            <div class="c3d-sec">{check("pcb-out-on", "pcb.outline")}</div>
                            <div class="dlg-row"><span>{t("pcb.tool")}</span><select id="pcb-out-tool" class="prop-input" style="width:170px;"
                                on:change=move |ev| { call("outTool", &[s(&event_target_value(&ev))]); }>{opts(tools.out)}</select></div>
                            {num_row("pcb-out-more", "pcb.more", "mm", "0.1", "pcb.moreTip")}
                            {check("pcb-tabs", "pcb.tabs")}
                        </div>
                        <div>
                            <canvas id="pcb-cv" style="width:100%;height:min(56vh,560px);display:block;border-radius:6px;cursor:grab;touch-action:none;"></canvas>
                            <div class="dlg-hint" id="pcb-info" prop:textContent=move || status.with(|x| x.as_ref().map(|x| x.info.clone()).unwrap_or_default())></div>
                            <div class="dlg-hint" id="pcb-warn" style="color:var(--lt-amber, #ffb454);white-space:pre-line;"
                                prop:textContent=move || status.with(|x| x.as_ref().map(|x| x.warn.clone()).unwrap_or_default())></div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="pcb-ok" class="btn-primary" prop:disabled=move || status.with(|x| x.as_ref().is_some_and(|x| x.ok_off))
                            on:click=move |_| { call("ok", &[]); }>{t("pcb.insert")}</button>
                        <button id="pcb-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{t("dlg.cancel")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    call("start", &[]);
    Ok(())
}
