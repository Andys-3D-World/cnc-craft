//! SCHWEBENDE WERKZEUG-FENSTER ALS RUST-OBERFLÄCHE (Schalter „Rust“). Rahmen wie `openToolPanel` in
//! `src/ui/toolPanel.ts` (Titel, Inhalt, Hinweiszeile, Abbrechen/OK) und der Inhalt der Fenster, die schon in Rust sind.
//! Rust zeichnet nur: das Fenster hört selbst auf Eingaben und Klicks (über Kennungen und data-act, wie bisher), rechnet
//! und füllt die Listen über die mount_*-Aufrufe hier. Namen kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

pub const ROW_CSS: &str =
    "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";
pub const CHECK_CSS: &str = "display:flex;gap:6px;align-items:center;font-size:0.85rem;";

#[derive(Deserialize, Default)]
#[serde(default)]
struct Frame {
    /// fertiges Symbol (SVG aus icons.ts – eigener Text des Programms)
    icon: String,
    title: String,
    ok: String,
    cancel: String,
}

/// übersetzte Texte eines Fensters
#[derive(Deserialize, Default, Clone)]
#[serde(transparent)]
pub struct Tx(pub HashMap<String, String>);
impl Tx {
    pub fn t(&self, k: &str) -> String {
        self.0.get(k).cloned().unwrap_or_else(|| k.to_string())
    }
}

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Rahmen und Inhalt in `el` (.tool-panel) zeichnen. body: welches Fenster ("split" …), data: dessen Stand als JSON
#[wasm_bindgen]
pub fn mount_tool_panel(
    el: web_sys::HtmlElement,
    frame: &str,
    body: &str,
    data: &str,
) -> Result<(), JsValue> {
    let f: Frame = parse(frame)?;
    let inner = match body {
        "split" => crate::splitw::body(parse(data)?).into_any(),
        "reimport" => crate::reimpw::body().into_any(),
        "form" => crate::toolform::form(parse(data)?).into_any(),
        "twoSided" => crate::twow::body(parse(data)?).into_any(),
        "jobHere" => job_here(parse(data)?).into_any(),
        _ => return Err(JsValue::from_str("unknown tool panel")),
    };
    let icon = f.icon.clone();
    let host = el.clone();
    dlg::mount_page(el, move || {
        view! {
            <h3 style="margin:0;font-size:1rem;display:flex;gap:8px;align-items:center;"><span>{f.title}</span></h3>
            {inner}
            <div class="tp-info" style="font-size:0.78rem;color:var(--text-muted);min-height:1em;"></div>
            <div style="display:flex;gap:8px;">
                <button class="btn-secondary tp-cancel" style="flex:1;">{f.cancel}</button>
                <button class="btn-primary tp-ok" style="flex:2;">{f.ok}</button>
            </div>
        }
    });
    // Symbol vor den Titel (eigenes SVG aus icons.ts, kein fremder Text)
    if let Ok(Some(h3)) = host.query_selector("h3") {
        h3.insert_adjacent_html("afterbegin", &icon)?;
    }
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JobHere {
    hint: String,
    anchor: String,
    note: String,
    anchors: Vec<String>,
}

/// „Auftrag hier starten“: Bezugspunkt wählen (Farben setzt das Fenster selbst; den Nullpunkt setzt nur das Fenster)
fn job_here(j: JobHere) -> impl IntoView {
    let picks = j
        .anchors
        .into_iter()
        .map(|a| {
            view! {
                <button type="button" class="jh-pick" data-a=a.clone() aria-label=a
                    style="width:28px;height:28px;padding:0;border-radius:5px;cursor:pointer;font-size:0.6rem;">"●"</button>
            }
        })
        .collect_view();
    view! {
        <div style="font-size:0.8rem;color:var(--text-muted);">{j.hint}</div>
        <div style=ROW_CSS>{j.anchor}
            <div style="display:grid;grid-template-columns:repeat(3,28px);gap:4px;padding:5px;border:1px dashed var(--border-color);border-radius:6px;">{picks}</div></div>
        <div style="font-size:0.78rem;color:var(--text-muted);">{j.note}</div>
    }
}
