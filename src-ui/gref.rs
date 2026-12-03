//! G-CODE NACHSCHLAGEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/gcodeRefDialog.ts` (Kennungen,
//! Klassen, Suche): alle Befehle nach Gruppen, Suche nach Befehl („g01“ findet auch G1) oder Text, Angabe, ob GRBL sie kennt.
//! Die Befehlsliste (gcodeRef.ts) und die Texte gibt das Fenster mit. Nur Anzeige – nichts geht an die Maschine.
use crate::dlg::{self, Texts};
use leptos::html::Input;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Entry {
    id: String,
    code: String,
    group: String,
    support: String,
    #[serde(default)]
    example: Option<String>,
}

const GROUPS: [&str; 7] = ["move", "plane", "pos", "cycle", "tool", "m", "word"];

/// wie `q.replace(/^([gm])0+(?=\d)/, "$1")`: führende Nullen nach G/M weg, solange danach noch eine Ziffer steht
fn strip_zeros(q: &str) -> String {
    let mut ch = q.chars();
    match ch.next() {
        Some(c @ ('g' | 'm')) => {
            let rest: Vec<char> = ch.collect();
            let z = rest.iter().take_while(|&&c| c == '0').count();
            let digit_after = rest.get(z).is_some_and(|c| c.is_ascii_digit());
            let drop = if z == 0 { 0 } else if digit_after { z } else { z - 1 };
            std::iter::once(c).chain(rest[drop..].iter().copied()).collect()
        }
        _ => q.to_string(),
    }
}

/// Fenster öffnen. entries: GCODE_REF als JSON, start: Suchtext am Anfang
#[wasm_bindgen]
pub fn open_gcode_ref(texts: &str, entries: &str, start: &str) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let all: Vec<Entry> = serde_json::from_str(entries).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let all = StoredValue::new(all);
    let (q, set_q) = signal(start.to_string());
    let search = NodeRef::<Input>::new();
    let list = move || {
        let q = q.get().trim().to_lowercase();
        let code = strip_zeros(&q);
        let hit = |r: &Entry| q.is_empty() || r.code.to_lowercase().starts_with(&code) || t(&format!("gref.{}", r.id)).to_lowercase().contains(&q);
        let groups: Vec<_> = GROUPS
            .iter()
            .filter_map(|g| {
                let rows: Vec<Entry> = all.with_value(|a| a.iter().filter(|r| r.group == *g && hit(r)).cloned().collect());
                (!rows.is_empty()).then(|| {
                    view! {
                        <h4>{t(&format!("gref.group.{g}"))}</h4>
                        {rows.into_iter().map(|r| view! {
                            <div class="gref-row"><b>{r.code.clone()}</b><span>{t(&format!("gref.{}", r.id))}{r.example.clone().map(|e| view! { <code>{e}</code> })}</span>
                                <em class=format!("gref-{}", r.support)>{t(&format!("gref.support.{}", r.support))}</em></div>
                        }).collect_view()}
                    }
                })
            })
            .collect();
        if groups.is_empty() {
            view! { <div class="dlg-hint">{t("gref.none")}</div> }.into_any()
        } else {
            groups.collect_view().into_any()
        }
    };
    let start = start.to_string();
    dlg::open(move || {
        // Suchfeld bekommt den Fokus (Effekte erst im Fenster: dort läuft Leptos)
        Effect::new(move |_| {
            if let Some(el) = search.get() {
                let _ = el.focus();
            }
        });
        view! {
            <div id="gref-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(720px, calc(100vw - 32px));">
                    <h3>{format!("📚 {}", t("gref.title"))}</h3>
                    <div class="dlg-hint">{t("gref.hint")}</div>
                    <input id="gref-search" type="search" class="prop-input" placeholder=t("gref.search") value=start node_ref=search
                        on:input=move |ev| set_q.set(event_target_value(&ev))/>
                    <div class="gref-list" id="gref-list">{list}</div>
                    <div class="dlg-buttons"><button id="gref-close" class="btn-primary" style="margin-left:auto;" on:click=move |_| dlg::close()>{t("dlg.close")}</button></div>
                </div>
            </div>
        }
    })
}

