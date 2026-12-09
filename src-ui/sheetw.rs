//! EINRICHTEBLATT ALS RUST-OBERFLÄCHE. Die Seite selbst schreibt src-tauri/src/sheetpage.rs (dieselbe geht auch in die
//! gespeicherte Datei). `mount_setup_sheet` zeichnet die Leiste und die Seite in `#setup-sheet-overlay` (direkt unter body,
//! sonst druckt @media print sie nicht). Drucken, Speichern und Schließen: Knöpfe über ihre Kennung (sheeth.rs).
use crate::dlg;
use crate::sheetpage;
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

/// Seite des Einrichteblatts. data: SheetData, texts: sheet.* (übersetzt)
pub fn sheet_html(data: &str, texts: &str) -> Result<String, JsValue> {
    let err = |e: serde_json::Error| JsValue::from_str(&e.to_string());
    Ok(sheetpage::html(&serde_json::from_str(data).map_err(err)?, &serde_json::from_str(texts).map_err(err)?))
}

/// Leiste und Seite in `el` (#setup-sheet-overlay) zeichnen. bar: [drucken, speichern, schließen] (übersetzt),
/// body: die Seite (aus sheet_html)
pub fn mount_setup_sheet(el: web_sys::HtmlElement, bar: Vec<String>, body: String) {
    let get = |i: usize| bar.get(i).cloned().unwrap_or_default();
    let (print, save, close) = (get(0), get(1), get(2));
    dlg::mount_page(el, move || {
        view! {
            <style>{sheetpage::CSS}</style>
            <div class="sheet-bar">
                <button type="button" class="btn-primary" id="sheet-print">"🖨 "{print}</button>
                <button type="button" class="btn-secondary" id="sheet-save">"💾 "{save}</button>
                <button type="button" class="btn-secondary" id="sheet-close">{close}</button>
            </div>
            <div class="setup-sheet" inner_html=body></div>
        }
    });
}
