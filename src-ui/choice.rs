//! FRAGE-FENSTER MIT MEHREREN KNÖPFEN ALS RUST-FENSTER (Schalter „Rust“), z. B. „Änderungen speichern?“ oder die Rückfragen vor
//! einem Auftrag. Rust zeichnet nur: Titel und Text (nur als Text – können Dateinamen enthalten), Knöpfe, Fokus auf dem
//! Hauptknopf. Welcher Knopf was bedeutet, Esc und der Klick daneben entscheiden in `askChoice` (src/ui/unsavedDialog.ts).
//! Eigener Platz neben `dlg`: das Frage-Fenster kommt oft aus einem anderen Fenster heraus und darf dieses weder schließen
//! noch von ihm geschlossen werden.
use leptos::prelude::*;
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Btn {
    label: String,
    primary: bool,
}
#[derive(Deserialize)]
struct Init {
    title: String,
    text: String,
    danger: bool,
    buttons: Vec<Btn>,
}

thread_local! {
    /// das offene Frage-Fenster: Nummer, Griff (Leptos räumt auf, wenn er fällt) und das Element in der Seite
    static OPEN: RefCell<Option<(u32, Box<dyn std::any::Any>, web_sys::Element)>> = const { RefCell::new(None) };
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Fenster schließen – nur, wenn es noch das mit dieser Nummer ist. Das Element verschwindet sofort (wie bisher), aufgeräumt
/// wird nach dem laufenden Ereignis (der Klick gehört noch zum Fenster)
#[wasm_bindgen]
pub fn close_choice(id: u32) {
    let same = OPEN.with(|o| o.borrow().as_ref().map(|x| x.0)) == Some(id);
    if !same {
        return;
    }
    if let Some((_, handle, el)) = OPEN.with(|o| o.borrow_mut().take()) {
        el.remove();
        set_timeout(move || drop(handle), std::time::Duration::ZERO);
    }
}

/// Fenster öffnen (ein schon offenes Frage-Fenster wird vorher geschlossen). init: {title, text, danger, buttons:[{label, primary}]}.
/// host: pick(i), outside(). Gibt die Nummer des Fensters zurück
#[wasm_bindgen]
pub fn open_choice(init: &str, host: JsValue) -> Result<u32, JsValue> {
    let Init { title, text, danger, buttons } = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };
    if let Some((_, handle, el)) = OPEN.with(|o| o.borrow_mut().take()) {
        el.remove();
        drop(handle);
    }
    let doc = document();
    let el = doc.create_element("div")?;
    doc.body().ok_or("no body")?.append_child(&el)?;
    let html: web_sys::HtmlElement = el.clone().dyn_into()?;
    let focus = buttons.iter().rposition(|b| b.primary);
    let hint_style = if danger {
        "white-space: pre-line; color: var(--color-danger);"
    } else {
        "white-space: pre-line;"
    };
    let handle = leptos::mount::mount_to(html, move || {
        let btns = buttons
            .into_iter()
            .enumerate()
            .map(|(i, b)| {
                let cls = if b.primary { "btn-primary" } else { "btn-secondary" };
                view! { <button type="button" class=cls on:click=move |_| { call("pick", &[JsValue::from(i as u32)]); }>{b.label}</button> }
            })
            .collect_view();
        view! {
            <div id="choice-dialog-overlay" class="dlg-overlay"
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("outside", &[]); } }>
                <div class="dlg-box" role="alertdialog" style="width:420px;">
                    <h3>{title}</h3>
                    <div class="dlg-hint" style=hint_style>{text}</div>
                    <div class="dlg-buttons" style="justify-content:flex-end;">{btns}</div>
                </div>
            </div>
        }
    });
    let id = NEXT.with(|n| {
        n.set(n.get().wrapping_add(1));
        n.get()
    });
    OPEN.with(|o| *o.borrow_mut() = Some((id, Box::new(handle), el.clone())));
    // wie bisher: der (letzte) Hauptknopf bekommt den Fokus
    if let Some(i) = focus {
        let sel = format!(".dlg-buttons > button:nth-child({})", i + 1);
        if let Some(b) = el.query_selector(&sel).ok().flatten().and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = b.focus();
        }
    }
    Ok(id)
}
