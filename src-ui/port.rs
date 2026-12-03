//! USB-SUCHE ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/portScanDialog.ts` (Kennungen, Klassen):
//! Hinweis, Knopf „Suchen“, Zeile je gefundener Steuerung mit „Verwenden“. Suchen, Abbrechen und Verbinden macht das
//! Fenster (host) – Rust zeichnet nur und meldet Klicks. Portnamen kommen vom Gerät: nur als Text.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Default)]
struct Tell {
    status: Option<String>,
    /// Liste leeren (neue Suche)
    #[serde(default)]
    clear: bool,
    /// gefundene Steuerung: Text der Zeile
    hit: Option<String>,
    running: Option<bool>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_port_scan() {
    dlg::close();
}

/// Fenster öffnen. host: bind(cb), start(), use(i), cancel(), close()
#[wasm_bindgen]
pub fn open_port_scan(texts: &str, host: JsValue) -> Result<(), JsValue> {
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
    let status = RwSignal::new(String::new());
    // (Suche Nr., Zeilen): neue Suche = neue Zeilen
    let hits = RwSignal::new((0u32, Vec::<String>::new()));
    let running = RwSignal::new(false);

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(x) = m.status {
            let _ = status.try_set(x);
        }
        if m.clear {
            let _ = hits.try_update(|(n, v)| {
                *n += 1;
                v.clear();
            });
        }
        if let Some(x) = m.hit {
            let _ = hits.try_update(|(_, v)| v.push(x));
        }
        if let Some(x) = m.running {
            let _ = running.try_set(x);
        }
    });
    call("bind", &[cb.into_js_value()]);

    dlg::open(move || {
        let rows = move || hits.with(|(n, v)| v.iter().cloned().enumerate().map(|(i, s)| (*n, i, s)).collect::<Vec<_>>());
        view! {
            <div id="usb-find-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style="width:460px;">
                    <h3>{t("usb.title")}</h3>
                    <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{t("usb.warn")}</div>
                    <div class="dlg-hint" id="usb-status" prop:textContent=move || status.get()></div>
                    <div id="usb-list" style="display:flex;flex-direction:column;gap:4px;">
                        <For each=rows key=|(n, i, _)| (*n, *i) children=move |(_, i, s)| view! {
                            <div style="display:flex;gap:8px;align-items:center;">
                                <span style="flex:1;">{s}</span>
                                <button type="button" class="btn-primary btn-compact" on:click=move |_| { call("use", &[JsValue::from_f64(i as f64)]); }>{t("usb.use")}</button>
                            </div>
                        }/>
                    </div>
                    <div class="dlg-buttons">
                        <button type="button" class="btn-secondary" id="usb-close" prop:textContent=move || t(if running.get() { "usb.cancel" } else { "usb.close" })
                            on:click=move |_| { call("cancel", &[]); }></button>
                        <button type="button" class="btn-primary" id="usb-start" prop:disabled=move || running.get() on:click=move |_| { call("start", &[]); }>{t("usb.start")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
