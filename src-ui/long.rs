//! LANGE PLATTE ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/longBoardDialog.ts` (Kennungen, Klassen):
//! Achse, Verschieben, Stifte, Werkzeug für die Stifte, Hinweise, Liste der Abschnitte mit „Laden“ und „Speichern“.
//! Rechnen, das Bild im Canvas, Laden und Speichern macht das Fenster (host) – Rust zeichnet das Formular und die Liste,
//! meldet Eingaben und zeigt, was zurückkommt. Werkzeugnamen nur als Text. Gestartet wird hier nichts.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct ToolOpt {
    id: String,
    label: String,
    sel: bool,
    off: bool,
}
#[derive(Deserialize)]
struct Fill {
    vals: HashMap<String, String>,
    axis: String,
    tools: Vec<ToolOpt>,
}
#[derive(Deserialize, Clone)]
struct Row {
    label: String,
    info: String,
    ok: bool,
}
#[derive(Deserialize, Default)]
struct Tell {
    fill: Option<Fill>,
    warn: Option<String>,
    rows: Option<Vec<Row>>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_long_board() {
    dlg::close();
}

/// Fenster öffnen. host: bind(cb), input(id, v), change(), axis(v), tool(v), load(i), save(i), close()
#[wasm_bindgen]
pub fn open_long_board(texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };
    let tools = RwSignal::new((0u32, Vec::<ToolOpt>::new()));
    let warn = RwSignal::new(String::new());
    let rows = RwSignal::new((0u32, Vec::<Row>::new()));

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(f) = m.fill {
            // wie im Fenster: ein Feld mit dem Cursor behält, was man gerade tippt
            let doc = document();
            let active = doc.active_element();
            for (id, v) in &f.vals {
                if let Some(e) = doc.get_element_by_id(id) {
                    if active.as_ref() != Some(&e) {
                        let _ = js_sys::Reflect::set(&e, &"value".into(), &s(v));
                    }
                }
            }
            if let Some(e) = doc.get_element_by_id("lb-axis") {
                let _ = js_sys::Reflect::set(&e, &"value".into(), &s(&f.axis));
            }
            let _ = tools.try_update(|(n, v)| {
                *n += 1;
                *v = f.tools;
            });
        }
        if let Some(x) = m.warn {
            let _ = warn.try_set(x);
        }
        if let Some(x) = m.rows {
            let _ = rows.try_update(|(n, v)| {
                *n += 1;
                *v = x;
            });
        }
    });
    call("bind", &[cb.into_js_value()]);

    let num = move |id: &'static str, label: &str, step: &'static str, tip: &str| {
        let tip = if tip.is_empty() { None } else { Some(t(tip)) };
        view! {
            <div class="dlg-row" data-tip=tip><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" step=step class="prop-input"
                on:input=move |ev| { call("input", &[s(id), s(&event_target_value(&ev))]); }
                on:change=move |ev| {
                    if let Some(e) = ev.target().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) { let _ = e.blur(); }
                    call("change", &[]);
                }/><em>"mm"</em></span></div>
        }
    };
    let steps = (1..=5).map(|i| view! { <li>{t(&format!("long.step{i}"))}</li> }).collect_view();

    dlg::open(move || {
        let tool_opts = move || tools.with(|(n, v)| v.iter().cloned().enumerate().map(|(i, x)| (*n, i, x)).collect::<Vec<_>>());
        let row_list = move || rows.with(|(n, v)| v.iter().cloned().enumerate().map(|(i, x)| (*n, i, x)).collect::<Vec<_>>());
        view! {
            <div id="long-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:min(1040px, calc(100vw - 32px));">
                    <h3>{format!("📐 {}", t("long.title"))}</h3>
                    <div class="dlg-hint">{t("long.intro")}</div>
                    <div class="c3d-grid">
                        <div class="c3d-form">
                            <div class="dlg-row"><span>{t("long.axis")}</span><select id="lb-axis" class="prop-input" style="width:auto;"
                                on:change=move |ev| { call("axis", &[s(&event_target_value(&ev))]); }><option value="x">"X"</option><option value="y">"Y"</option></select></div>
                            {num("lb-shift", "long.shift", "1", "long.shiftTip")}{num("lb-start", "long.start", "1", "long.startTip")}{num("lb-overlap", "long.overlap", "0.5", "long.overlapTip")}
                            <div class="c3d-sec">{t("long.pins")}</div>
                            {num("lb-pind", "long.pinD", "0.1", "")}{num("lb-pa", "long.pinAlong", "1", "long.pinAlongTip")}{num("lb-p1", "long.pin1", "1", "")}{num("lb-p2", "long.pin2", "1", "")}
                            {num("lb-thick", "long.thick", "0.5", "")}{num("lb-spoil", "long.spoil", "0.5", "long.spoilTip")}
                            <div class="dlg-row"><span>{t("long.pinTool")}</span><select id="lb-tool" class="prop-input" style="width:170px;"
                                on:change=move |ev| { call("tool", &[s(&event_target_value(&ev))]); }>
                                <For each=tool_opts key=|(n, i, _)| (*n, *i) children=move |(_, _, x)| view! {
                                    <option value=x.id selected=x.sel disabled=x.off>{x.label}</option>
                                }/>
                            </select></div>
                            <div class="dlg-hint" id="lb-warn" style="color:var(--lt-amber, #ffb454);white-space:pre-line;" prop:textContent=move || warn.get()></div>
                        </div>
                        <div>
                            <canvas id="lb-cv" width="900" height="420" style="width:100%;border-radius:6px;display:block;background:#16161c;"></canvas>
                            <div id="lb-list" style="margin-top:8px;display:flex;flex-direction:column;gap:6px;max-height:190px;overflow:auto;">
                                <For each=row_list key=|(n, i, _)| (*n, *i) children=move |(_, i, r)| {
                                    let i = JsValue::from_f64(i as f64);
                                    let j = i.clone();
                                    view! {
                                        <div class="dlg-row">
                                            <span><b>{r.label}</b><small style="color: var(--text-muted);">{format!(" {}", r.info)}</small></span>
                                            <span style="display: flex; gap: 6px; flex: 0 0 auto;">
                                                <button type="button" class="btn-primary btn-compact" disabled=!r.ok on:click=move |_| { call("load", &[i.clone()]); }>{t("c3d.load")}</button>
                                                <button type="button" class="btn-secondary btn-compact" aria-label=t("c3d.save") title=t("c3d.save") disabled=!r.ok
                                                    on:click=move |_| { call("save", &[j.clone()]); }>"💾"</button>
                                            </span>
                                        </div>
                                    }
                                }/>
                            </div>
                            <ol class="dlg-hint" style="margin:8px 0 0 18px;padding:0;">{steps}</ol>
                        </div>
                    </div>
                    <div class="dlg-buttons"><button id="lb-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{t("dlg.close")}</button></div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
