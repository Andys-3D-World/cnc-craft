//! BETTEN-LEISTE ALS RUST-OBERFLÄCHE (Schalter „Rust“): Reiter je Bett über der Zeichenfläche (`editor/beds.ts`).
//! Jeder Reiter zeigt das Zeichen der Maschinenart seines Bettes (Fräse, Laser, Plasma, Drehbank, Plotter).
//! Klicks, Doppelklick (umbenennen) und die Auswahl „Auswahl verschieben …“ hört weiter das Fenster an der Leiste
//! (über data-bed, data-act und #bed-move). Bett-Namen kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Tab {
    /// Nummer des Bettes (0 = erstes)
    i: usize,
    /// ✓ / ✂ / Zeichen der Maschinenart + Name
    text: String,
    /// Teile auf dem Bett
    n: usize,
    active: bool,
    done: bool,
    tip: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Side {
    /// "front" oder "back"
    act: String,
    text: String,
    n: usize,
    on: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Opt {
    v: String,
    l: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Bar {
    tabs: Vec<Tab>,
    add_tip: String,
    /// Zweiseitig: Vorder- und Rückseite (leer = aus)
    sides: Vec<Side>,
    sides_tip: String,
    /// „Platte frei“ (leer = nichts verbraucht, Knopf weg)
    plate: String,
    plate_tip: String,
    done: String,
    done_tip: String,
    done_on: bool,
    move_label: String,
    move_tip: String,
    move_new: String,
    others: Vec<Opt>,
    /// Löschen (leer = nur ein Bett, Knopf weg)
    del_tip: String,
}

/// Leiste in #bed-tabs
#[wasm_bindgen]
pub fn mount_bed_bar(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Bar = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::mount_page(el, move || {
        let tabs = d
            .tabs
            .into_iter()
            .map(|t| {
                let cls = format!("bed-tab{}{}", if t.active { " active" } else { "" }, if t.done { " done" } else { "" });
                view! {
                    <button type="button" class=cls data-bed=t.i.to_string() title=t.tip>
                        {t.text}<span class="bed-n">{t.n}</span>
                    </button>
                }
            })
            .collect_view();
        let sides = (!d.sides.is_empty()).then(|| {
            let list = d
                .sides
                .into_iter()
                .map(|s| {
                    let cls = format!("bed-btn bed-side{}", if s.on { " on" } else { "" });
                    view! { <button type="button" class=cls data-act=s.act>{s.text}<span class="bed-n">{s.n}</span></button> }
                })
                .collect_view();
            view! { <span class="bed-sides" title=d.sides_tip>{list}</span> }
        });
        let plate = (!d.plate.is_empty())
            .then(|| view! { <button type="button" class="bed-btn" data-act="plate" title=d.plate_tip>{format!("🧱 {}", d.plate)}</button> });
        let others = d
            .others
            .into_iter()
            .map(|o| view! { <option value=o.v>{format!("→ {}", o.l)}</option> })
            .collect_view();
        let del = (!d.del_tip.is_empty())
            .then(|| view! { <button type="button" class="bed-btn bed-del" data-act="del" title=d.del_tip>"🗑"</button> });
        let done_cls = format!("bed-btn{}", if d.done_on { " on" } else { "" });
        view! {
            {tabs}
            <button type="button" class="bed-btn" data-act="add" title=d.add_tip>"＋"</button>
            {sides}
            <span class="bed-space"></span>
            {plate}
            <button type="button" class=done_cls data-act="done" title=d.done_tip>{format!("✓ {}", d.done)}</button>
            <select id="bed-move" class="bed-move" title=d.move_tip>
                <option value="">{d.move_label}</option>
                {others}
                <option value="new">{format!("→ {}", d.move_new)}</option>
            </select>
            {del}
        }
    });
    Ok(())
}
