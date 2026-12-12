//! START-CHECKLISTE: vor dem Start eines Jobs an der Maschine (nach den automatischen Prüfungen in jobrun.rs, vor dem
//! Senden) ein kurzes Fenster mit Haken je Maschinenart – Fräse, Laser, Plasma. „Starten“ geht erst, wenn alle Haken
//! gesetzt sind, und ist der Start-Klick selbst; Abbrechen, Escape, Klick daneben oder ein neues Fenster senden nichts.
//! Ausschalten (gemerkt in `cnc_craft_start_checklist` = "0"): Haken im Fenster (gilt erst mit „Starten“) oder im
//! Reiter Job → Ausgabe (#start-list-on). Nicht beim Fortsetzen (hat seine eigene Frage), Fahren, Rahmen, Referenzfahrt;
//! die Drehbank hat ihre eigene Sicherheitsfrage, der Schneideplotter braucht keine.
use crate::dlg::{self, tr};
use js_sys::{Function, Promise};
use leptos::prelude::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// gemerkte Einstellung: "0" = aus, sonst (auch fehlend) an
pub const KEY: &str = "cnc_craft_start_checklist";
const SLOT: &str = "startlist";

thread_local! {
    /// Antwort des offenen Fensters (genau einmal)
    static PENDING: RefCell<Option<Function>> = const { RefCell::new(None) };
}

/// Punkte der Liste je Maschinenart (Schlüssel `scl.<art>.<punkt>`); leer = keine Liste
pub fn items(kind: &str) -> &'static [&'static str] {
    match kind {
        "mill" => &["clamp", "zero", "tool", "clear", "dust"],
        "laser" => &["focus", "air", "fume", "lid", "material"],
        "plasma" => &["ground", "air", "fire"],
        _ => &[],
    }
}

/// Wert der Einstellung → Liste zeigen?
pub fn on_value(v: Option<&str>) -> bool {
    v != Some("0")
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
pub fn enabled() -> bool {
    on_value(storage().and_then(|s| s.get_item(KEY).ok().flatten()).as_deref())
}
/// Einstellung setzen und den Haken im Reiter Job nachziehen
pub fn set_enabled(on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, if on { "1" } else { "0" });
    }
    if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("start-list-on")) {
        el.unchecked_into::<web_sys::HtmlInputElement>().set_checked(on);
    }
}

/// Antwort geben (nur die erste zählt) und das Fenster schließen
fn finish(v: bool) {
    dlg::close_slot(SLOT);
    if let Some(r) = PENDING.with(|p| p.borrow_mut().take()) {
        let _ = r.call1(&JsValue::NULL, &v.into());
    }
}

/// Liste zeigen und auf die Antwort warten: true = alle Punkte abgehakt und „Starten“ geklickt (oder Liste aus / für
/// diese Maschinenart keine), false = abgebrochen
pub async fn confirm(kind: &str) -> bool {
    let kind: &'static str = match kind {
        "mill" => "mill",
        "laser" => "laser",
        "plasma" => "plasma",
        _ => return true,
    };
    let list = items(kind);
    if list.is_empty() || !enabled() {
        return true;
    }
    // ein noch offenes Fenster zählt als abgebrochen
    if let Some(r) = PENDING.with(|p| p.borrow_mut().take()) {
        let _ = r.call1(&JsValue::NULL, &false.into());
    }
    dlg::drop_slot(SLOT);
    let p = Promise::new(&mut |res, _| PENDING.with(|p| *p.borrow_mut() = Some(res)));
    if open(kind, list).is_err() {
        // ohne Fenster kein Start
        PENDING.with(|p| p.borrow_mut().take());
        return false;
    }
    JsFuture::from(p).await.map(|v| v.is_truthy()).unwrap_or(false)
}

fn open(kind: &'static str, list: &'static [&'static str]) -> Result<(), JsValue> {
    dlg::open_slot(SLOT, move || {
        let ticks: Vec<RwSignal<bool>> = list.iter().map(|_| RwSignal::new(false)).collect();
        let all = {
            let ticks = ticks.clone();
            move || ticks.iter().all(|s| s.get())
        };
        let all2 = all.clone();
        let off = RwSignal::new(false);
        let rows = list
            .iter()
            .zip(ticks.iter().copied())
            .map(|(item, s)| {
                let text = tr(&format!("scl.{kind}.{item}"), &[]);
                view! {
                    <label class="scl-item" style="display:flex;gap:8px;align-items:flex-start;cursor:pointer;line-height:1.35;">
                        <input type="checkbox" class="scl-tick" data-item=*item style="width:auto;margin-top:2px;"
                            prop:checked=move || s.get() on:change=move |ev| s.set(event_target_checked(&ev)) />
                        <span>{text}</span>
                    </label>
                }
            })
            .collect_view();
        view! {
            <div id="startlist-overlay" class="dlg-overlay"
                on:mousedown=move |e| { if e.target() == e.current_target() { finish(false) } }
                on:keydown=move |e| { e.stop_propagation(); if e.key() == "Escape" { finish(false) } }>
                <div class="dlg-box" role="dialog" style="width:440px;">
                    <h3>{format!("✅ {}", tr(&format!("scl.title.{kind}"), &[]))}</h3>
                    <div class="dlg-hint">{tr("scl.hint", &[])}</div>
                    {rows}
                    <label class="scl-off" style="display:flex;gap:8px;align-items:center;cursor:pointer;font-size:0.75rem;color:var(--text-muted);margin-top:4px;">
                        <input type="checkbox" id="scl-off" style="width:auto;" prop:checked=move || off.get()
                            on:change=move |ev| off.set(event_target_checked(&ev)) />
                        <span>{tr("scl.off", &[])}</span>
                    </label>
                    <div class="dlg-buttons">
                        <button type="button" id="scl-cancel" class="btn-secondary" style="flex:1;" on:click=move |_| finish(false)>{tr("dlg.cancel", &[])}</button>
                        <button type="button" id="scl-start" class="btn-primary" style="flex:1;" prop:disabled=move || !all()
                            on:click=move |_| {
                                // nur mit allen Haken (der Knopf ist sonst gesperrt – hier noch einmal geprüft)
                                if !all2() { return; }
                                if off.get_untracked() { set_enabled(false); }
                                finish(true)
                            }>{format!("▶ {}", tr("scl.start", &[]))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    // erster Haken bekommt den Fokus: Tastendrücke bleiben im Fenster (Escape = abbrechen), Enter startet nichts
    let cb = Closure::once_into_js(|| {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.query_selector("#startlist-overlay .scl-tick").ok().flatten())
            .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = el.focus();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
    Ok(())
}

/// Für die Vorschau (ohne Maschine): Liste zeigen und die Antwort zurückgeben – sendet nichts
#[wasm_bindgen]
pub fn start_list_ask(kind: String) -> Promise {
    wasm_bindgen_futures::future_to_promise(async move { Ok(confirm(&kind).await.into()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_per_machine_kind() {
        assert_eq!(items("mill").len(), 5);
        assert_eq!(items("laser").len(), 5);
        assert_eq!(items("plasma").len(), 3);
        for k in ["lathe", "plotter", "", "x"] {
            assert!(items(k).is_empty(), "{k}");
        }
        // jeder Punkt hat einen Text in allen Sprachen
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/i18n/lang");
        let mut n = 0;
        for f in std::fs::read_dir(&dir).unwrap() {
            let p = f.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            n += 1;
            let d: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            for kind in ["mill", "laser", "plasma"] {
                assert!(d.get(format!("scl.title.{kind}")).is_some(), "{p:?} {kind}");
                for i in items(kind) {
                    assert!(d.get(format!("scl.{kind}.{i}")).is_some(), "{p:?} scl.{kind}.{i}");
                }
            }
            for k in ["scl.hint", "scl.off", "scl.start", "scl.cancelled", "scl.setting", "scl.settingTip"] {
                assert!(d.get(k).is_some(), "{p:?} {k}");
            }
        }
        assert_eq!(n, 7);
    }

    #[test]
    fn setting_is_on_unless_switched_off() {
        assert!(on_value(None));
        assert!(on_value(Some("1")));
        assert!(on_value(Some("")));
        assert!(!on_value(Some("0")));
    }
}
