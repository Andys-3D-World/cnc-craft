//! FENSTER „JOB FORTSETZEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleiches Fenster wie `resumeTs` in
//! `src/ui/resumeDialog.ts` (Kennungen, Klassen). Rust zeichnet und meldet Eingaben und Klicks. Die Zeile prüfen, den
//! Vorspann bauen, die Rückfrage und der Start bleiben im Fenster (resumeCtl) – es schickt zurück, was zu zeigen ist.
//! Job-Name, Formen-Beschriftungen, Vorspann und Warnungen kommen nur als Text in die Oberfläche.
use crate::dlg::{self, bind, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Mark {
    v: String,
    label: String,
}
#[derive(Deserialize)]
struct Data {
    total: u32,
    /// Knopf „Kurz vor dem Abbruch (Zeile n)“ (übersetzt) oder nichts
    near: Option<String>,
    job: String,
    marks: Vec<Mark>,
}
/// was das Fenster schickt (nur geänderte Teile)
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Show {
    line: Option<String>,
    mark: Option<String>,
    pre: Option<String>,
    warn: Option<String>,
    ok_off: Option<bool>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_resume() {
    dlg::close();
}

/// Fenster öffnen. texts: res.* + dlg.cancel (übersetzt), data: {total, near, job, marks}.
/// host: bind(cb), line(v), mark(v), near(), ok(), close()
#[wasm_bindgen]
pub fn open_resume(texts: &str, data: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let Data { total, near, job, marks } = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };
    dlg::open(move || {
        let line = RwSignal::new(String::new());
        let mark = RwSignal::new(String::new());
        let pre = RwSignal::new(String::new());
        let warn = RwSignal::new(String::new());
        let ok_off = RwSignal::new(true);
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            let m: Show = serde_json::from_str(&json).unwrap_or_default();
            if let Some(v) = m.line {
                line.try_set(v);
            }
            if let Some(v) = m.mark {
                mark.try_set(v);
            }
            if let Some(v) = m.pre {
                pre.try_set(v);
            }
            if let Some(v) = m.warn {
                warn.try_set(v);
            }
            if let Some(v) = m.ok_off {
                ok_off.try_set(v);
            }
        });
        call("bind", &[cb.into_js_value()]);

        let no_marks = marks.is_empty();
        let opts = marks.into_iter().map(|m| view! { <option value=m.v>{m.label}</option> }).collect_view();
        let near = near.map(|n| {
            view! { <button id="res-near" class="btn-secondary btn-compact" type="button" inner_html=format!("↶ {n}") on:click=move |_| call("near", &[])></button> }
        });
        view! {
            <div id="res-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:540px;">
                    <h3 inner_html=format!("⏭ {}", t("res.title"))></h3>
                    <div class="dlg-hint" id="res-job">{job}</div>
                    <label class="dlg-row"><span inner_html=t("res.line")></span>
                        <span class="dlg-num"><input id="res-line" type="number" min="2" max=total.to_string() step="1" use:bind=line.read_only()
                            on:change=move |ev| call("line", &[s(&event_target_value(&ev))])/><em>{format!("/ {total}")}</em></span></label>
                    <label class="dlg-row" id="res-mark-row" style=no_marks.then_some("display: none;")><span inner_html=t("res.mark")></span>
                        <select id="res-mark" style="max-width:300px;" prop:value=move || mark.get()
                            on:change=move |ev| call("mark", &[s(&event_target_value(&ev))])><option value="">"–"</option>{opts}</select></label>
                    {near}
                    <div class="dlg-hint" id="res-warn" style="color:var(--lt-amber, #ffb454);">{move || warn.get()}</div>
                    <div class="dlg-hint" inner_html=t("res.preTitle")></div>
                    <pre id="res-pre" style="font-size:0.72rem;max-height:170px;overflow:auto;margin:0;padding:6px 8px;border-radius:6px;background:var(--bg-input,#191920);white-space:pre-wrap;">{move || pre.get()}</pre>
                    <div class="dlg-hint" inner_html=t("res.hint")></div>
                    <div class="dlg-buttons">
                        <button id="res-cancel" class="btn-secondary" inner_html=t("dlg.cancel") on:click=move |_| call("close", &[])></button>
                        <button id="res-ok" class="btn-primary" inner_html=format!("▶ {}", t("res.go")) disabled=move || ok_off.get() on:click=move |_| call("ok", &[])></button>
                    </div>
                </div>
            </div>
        }
    })
}
