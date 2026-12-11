//! EIGENE G-CODE-ZEILEN – Fenster aus dem Reiter „Auftrag“ (postw.rs): Zeilen am Anfang, zwischen zwei Arbeitsgängen und
//! am Ende, je Maschinen-Art gemerkt (cnc_craft_gcode_lines). Prüfung und Einsetzen: src-tauri/src/gcodelines.rs.
use crate::dlg;
use crate::gcodelines::{check, has_between, MAX_LEN, MAX_LINES};
use crate::gglue::G;
use leptos::prelude::*;
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

const SLOT: &str = "ownlines";
const KEY: &str = "cnc_craft_gcode_lines";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
fn saved() -> Value {
    storage().and_then(|s| s.get_item(KEY).ok().flatten()).and_then(|t| serde_json::from_str(&t).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}
/// Maschinen-Art (Klasse am body, machineMode.ts)
fn mode() -> &'static str {
    let list = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()).map(|b| b.class_list());
    ["laser", "plasma", "lathe"].into_iter().find(|m| list.as_ref().is_some_and(|l| l.contains(&format!("mode-{m}")))).unwrap_or("mill")
}

/// host: { t(key, vars?) }
pub fn open(host: JsValue) {
    let mode = mode();
    let host = StoredValue::new_local(G(host));
    let tv = move |k: &str, kv: &[(&str, JsValue)]| host.with_value(|g| g.tw(k, kv)).ok().and_then(|v| v.as_string()).unwrap_or_default();
    let tx = move |k: &str| tv(k, &[]);
    let all = saved();
    let text = |p: &str| RwSignal::new(all[mode][p].as_str().unwrap_or("").to_string());
    // Feld, Beschriftung, Erklärung
    let mut fields = vec![("start", text("start"), "glines.start", "glines.startTip")];
    if has_between(mode) {
        let (l, h) = if mode == "laser" { ("glines.layers", "glines.layersTip") } else { ("glines.between", "glines.betweenTip") };
        fields.push(("between", text("between"), l, h));
    }
    fields.push(("end", text("end"), "glines.end", "glines.endTip"));
    let list = StoredValue::new(fields.clone());
    // was nicht geht (rot) und was sich bewegt (Hinweis)
    let found = Memo::new(move |_| {
        let (mut bad, mut moves) = (vec![], vec![]);
        for (p, s, label, _) in list.get_value() {
            let (b, m) = check(mode, p, &s.get());
            let line = |n: usize, why: String| tv("glines.line", &[("place", tx(label).into()), ("n", (n as f64).into()), ("why", why.into())]);
            bad.extend(b.iter().map(|x| {
                let max = if x.why == "many" { MAX_LINES } else { MAX_LEN };
                line(x.line, tv(&format!("glines.err.{}", x.why), &[("max", (max as f64).into())]))
            }));
            moves.extend(m.iter().map(|n| line(*n, tx("glines.moves"))));
        }
        (bad, moves)
    });
    let save = move |_| {
        if !found.get_untracked().0.is_empty() {
            return;
        }
        let mut all = saved();
        let mut o = json!({});
        for (p, s, ..) in list.get_value() {
            let v = s.get_untracked();
            if !v.trim().is_empty() {
                o[p] = json!(v);
            }
        }
        if o.as_object().is_some_and(|o| o.is_empty()) {
            if let Some(m) = all.as_object_mut() {
                m.remove(mode);
            }
        } else {
            all[mode] = o;
        }
        if let Some(s) = storage() {
            let _ = if all.as_object().is_some_and(|o| o.is_empty()) { s.remove_item(KEY) } else { s.set_item(KEY, &all.to_string()) };
        }
        dlg::close_slot(SLOT);
    };
    let rows = move |list: Vec<String>| list.into_iter().take(8).map(|l| view! { <div>{l}</div> }).collect_view();
    let _ = dlg::open_slot(SLOT, move || {
        let areas = fields
            .iter()
            .map(|&(p, s, label, tip)| {
                view! {
                    <label style="display:block;margin-top:10px;">
                        <b>{tx(label)}</b>" "<span class="dlg-hint" style="display:inline;">{tx(tip)}</span>
                        <textarea id=format!("own-{p}") class="prop-input" rows="4" spellcheck="false" autocapitalize="off"
                            style="width:100%;box-sizing:border-box;margin-top:4px;font-family:ui-monospace,Menlo,Consolas,monospace;resize:vertical;"
                            prop:value=s.get_untracked()
                            on:input=move |ev| s.set(event_target_value(&ev))></textarea>
                    </label>
                }
            })
            .collect_view();
        view! {
            <div id="own-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close_slot(SLOT); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close_slot(SLOT); } }>
                <div class="dlg-box" role="dialog" style="width:min(620px, calc(100vw - 32px));">
                    <h3>{tx("glines.title")}</h3>
                    <div class="dlg-hint">{tv("glines.hint", &[("m", tx(&format!("mode.{mode}")).into())])}</div>
                    {areas}
                    <div id="own-bad" class="dlg-hint" style="color:var(--red, #ff6b6b);">{move || rows(found.get().0)}</div>
                    <div id="own-moves" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || rows(found.get().1)}</div>
                    <div class="dlg-hint">{tx("glines.test")}</div>
                    <div class="dlg-buttons">
                        <button id="own-ok" class="btn-primary" disabled=move || !found.get().0.is_empty() on:click=save>{tx("glines.save")}</button>
                        <button id="own-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| dlg::close_slot(SLOT)>{tx("dlg.cancel")}</button>
                    </div>
                </div>
            </div>
        }
    });
}
