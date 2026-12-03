//! WERKSTATT-SYNC ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/syncDialog.ts` (Kennungen, Klassen):
//! gemeinsamer Ordner, Name dieses Rechners, automatisch an/aus, „Jetzt abgleichen“, letzter Abgleich. Den Abgleich, den
//! Ordner-Dialog und das Speichern macht das Fenster (host) – Rust zeigt nur an und meldet Eingaben. Fremder Text
//! (Ordnerpfad, Fehlertext) kommt nur als Text in die Oberfläche (Leptos setzt ihn nie als HTML).
use crate::dlg::{self, Texts};
use leptos::html::Input;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default)]
struct State {
    folder: String,
    name: String,
    enabled: bool,
    /// syncStatusText()
    status: String,
    err: bool,
    busy: bool,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Fenster öffnen. host: state() -> JSON, choose(cb) (Ordner wählen, cb nach Erfolg), setName(s), setEnabled(b),
/// syncNow(name). Das Ereignis „cnc-sync-changed“ frischt Status und Knopf auf (wie onChange im bisherigen Fenster)
#[wasm_bindgen]
pub fn open_sync_dialog(texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let host = StoredValue::new_local(host);
    let call = move |name: &str, arg: &JsValue| {
        host.with_value(|h| js_fn(h, name).map(|f| f.call1(&JsValue::NULL, arg)));
    };
    let read = move || -> State {
        host.with_value(|h| js_fn(h, "state").and_then(|f| f.call0(&JsValue::NULL).ok()).and_then(|v| v.as_string()))
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    };
    // „shown“: Stand beim (Neu-)Zeichnen; Status, Fehler und Knopf frischt auch das Ereignis auf
    let shown = RwSignal::new(read());
    let status = RwSignal::new((shown.get_untracked().status.clone(), shown.get_untracked().err));
    let now_off = RwSignal::new(shown.get_untracked().folder.is_empty() || shown.get_untracked().busy);
    let name_in = NodeRef::<Input>::new();
    let auto_in = NodeRef::<Input>::new();
    let refresh = move || {
        let s = read();
        status.set((s.status.clone(), s.err));
        now_off.set(s.folder.is_empty() || s.busy);
    };
    // wie render(): alles neu, auch das Namensfeld (ein halb getippter Name geht dabei verloren – wie bisher)
    let render = move || {
        let s = read();
        if let Some(el) = name_in.get_untracked() {
            el.set_value(&s.name);
        }
        if let Some(el) = auto_in.get_untracked() {
            el.set_checked(s.enabled);
        }
        status.set((s.status.clone(), s.err));
        now_off.set(s.folder.is_empty() || s.busy);
        shown.set(s);
    };
    let choose = move || {
        let cb = Closure::once_into_js(move || render());
        call("choose", &cb);
    };
    let name0 = shown.get_untracked().name;
    let on0 = shown.get_untracked().enabled;
    dlg::open(move || {
        let h = window_event_listener_untyped("cnc-sync-changed", move |_| refresh());
        on_cleanup(move || h.remove());
        view! {
            <div id="sync-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box lib-io-box sync-box" role="dialog">
                    <h3>{format!("🔄 {}", t("sync.title"))}</h3>
                    <div class="sync-intro">{t("sync.intro")}</div>
                    <div class="sync-row">
                        <span class="sync-label">{t("sync.folder")}</span>
                        <div class=move || format!("sync-folder {}", if shown.get().folder.is_empty() { "sync-empty" } else { "" })>
                            {move || { let f = shown.get().folder; if f.is_empty() { t("sync.noFolder") } else { f } }}</div>
                        <button id="sync-choose" class="btn-secondary btn-compact" on:click=move |_| choose()>{format!("📁 {}", t("sync.choose"))}</button>
                    </div>
                    <label class="sync-row">
                        <span class="sync-label">{t("sync.device")}</span>
                        <input type="text" id="sync-name" maxlength="40" value=name0.clone() placeholder=t("sync.devicePh") spellcheck="false" node_ref=name_in
                            on:change=move |ev| call("setName", &JsValue::from_str(&event_target_value(&ev)))/>
                    </label>
                    <label class="sync-check"><input type="checkbox" id="sync-auto" checked=on0 node_ref=auto_in disabled=move || shown.get().folder.is_empty()
                        on:change=move |ev| call("setEnabled", &JsValue::from_bool(event_target_checked(&ev)))/>{format!(" {}", t("sync.auto"))}</label>
                    <div class=move || format!("sync-status {}", if status.get().1 { "sync-err" } else { "" }) id="sync-status">{move || status.get().0}</div>
                    <small class="sync-note">{t("sync.note")}</small>
                    <div class="dlg-buttons">
                        <button id="sync-now" class="btn-primary" style="flex:1;" prop:disabled=move || now_off.get()
                            on:click=move |_| {
                                // Name übernehmen, falls noch nicht mit Enter/Tab bestätigt
                                let n = name_in.get_untracked().map(|el| el.value()).unwrap_or_default();
                                call("syncNow", &JsValue::from_str(&n));
                            }>{format!("⟳ {}", t("sync.now"))}</button>
                        <button id="sync-close" class="btn-secondary" style="flex:1;" on:click=move |_| dlg::close()>{t("dlg.close")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
