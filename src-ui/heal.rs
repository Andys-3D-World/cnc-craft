//! VEKTOREN SCHLIESSEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/healDialog.ts` (Kennungen,
//! Klassen, Grenzen): größte Lücke einstellen, „Schließen“ verbindet die offenen Pfade. Das Verbinden selbst, die Auswahl,
//! das Merken der Lücke und das Protokoll macht das Fenster (host.run) – es kennt die Zeichnung. Nichts geht an die Maschine.
use crate::dlg::{self, Texts};
use leptos::html::Input;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

const MIN_TOL: f64 = 0.001;
const MAX_TOL: f64 = 5.0;

#[derive(Deserialize)]
struct Init {
    /// gemerkte Lücke, schon als Text (String(savedTol()) im Fenster)
    tol: String,
    /// offene Pfade, die in Frage kommen
    n: usize,
    /// aus der Auswahl (sonst ganzes Projekt)
    sel: bool,
}

/// Fenster öffnen. host.run(tol) verbindet und gibt den Ergebnis-Text zurück (mehrere Zeilen)
#[wasm_bindgen]
pub fn open_heal_dialog(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let run_fn: js_sys::Function = js_sys::Reflect::get(&host, &"run".into())?.dyn_into()?;
    let run_fn = StoredValue::new_local(run_fn);
    let (result, set_result) = signal(String::new());
    let (locked, set_locked) = signal(init.n == 0);
    let scope = tx.tv(if init.sel { "heal.scopeSel" } else { "heal.scopeAll" }, &[("n", init.n.to_string())]);
    let input = NodeRef::<Input>::new();
    let run = move || {
        // wie input.value im Fenster (bei Zoll liefert das Feld schon mm, unitFields.ts)
        let tol = js_sys::parse_float(&input.get_untracked().map(|el| el.value()).unwrap_or_default());
        if !(tol >= MIN_TOL && tol <= MAX_TOL) {
            set_result.set(tx.tv("heal.badTol", &[("min", "0.001".into()), ("max", "5".into())]));
            return;
        }
        set_locked.set(true);
        let out = run_fn.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_f64(tol)));
        if let Ok(s) = out {
            if let Some(s) = s.as_string() {
                set_result.set(s);
            }
        }
    };
    let start = init.tol;
    dlg::open(move || {
        // Feld bekommt den Fokus und ist markiert (wie im bisherigen Fenster)
        Effect::new(move |_| {
            if let Some(el) = input.get() {
                let _ = el.focus();
                el.select();
            }
        });
        view! {
            <div id="heal-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:440px;">
                    <h3>{t("heal.title")}</h3>
                    <div class="dlg-hint" id="heal-scope">{scope}</div>
                    <label class="dlg-row"><span>{t("heal.tol")}</span>
                        <span class="dlg-num"><input id="heal-tol" type="number" min="0.001" max="5" step="0.01" prop:value=start node_ref=input/><em>mm</em></span></label>
                    <div class="dlg-hint">{t("heal.hint")}</div>
                    <div class="dlg-hint" id="heal-result" style="white-space:pre-line;">{move || result.get()}</div>
                    <div class="dlg-buttons">
                        <button type="button" class="btn-secondary" id="heal-cancel" on:click=move |_| dlg::close()>{t("heal.close")}</button>
                        <button type="button" class="btn-primary" id="heal-ok" prop:disabled=move || locked.get() on:click=move |_| run()>{t("heal.run")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
