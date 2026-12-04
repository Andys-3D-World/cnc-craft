//! KLEINE FENSTER IM REITER „AUFTRAG“ ALS RUST-OBERFLÄCHE (Schalter „Rust“):
//! - „Werkzeuge zuweisen“ (`opsPanel.ts`): mount_assign
//! - Platz anlegen/bearbeiten (`placesPanel.ts`): mount_place
//! - Frage „Platte weiter benutzen?“ (`stockPanel.ts`): mount_plate_question
//! Rust zeichnet nur das Gerüst mit denselben ids und Klassen wie bisher; Lesen der Felder, Klicks, Rechnen und alles,
//! was die Maschine betrifft („Stelle übernehmen“), bleiben im Fenster. Namen kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

// ---------------------------------------------------------------- Werkzeuge zuweisen

#[derive(Deserialize, Default)]
#[serde(default)]
struct AssignRow {
    kind: String,
    label: String,
    count: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Assign {
    title: String,
    desc: String,
    rows: Vec<AssignRow>,
    /// Wert für „nicht ändern“
    keep_v: String,
    keep: String,
    tool_default: String,
    /// Werkzeuge [id, Name]
    tools: Vec<(String, String)>,
    none: String,
    cancel: String,
    ok: String,
}

/// Fenster „Werkzeuge zuweisen“ in `el` (#assign-overlay)
#[wasm_bindgen]
pub fn mount_assign(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Assign = parse(data)?;
    dlg::mount_page(el, move || {
        let rows = if d.rows.is_empty() {
            view! { <div class="dlg-hint">{d.none}</div> }.into_any()
        } else {
            let (keep_v, keep, def, tools) = (d.keep_v, d.keep, d.tool_default, d.tools);
            d.rows
                .into_iter()
                .map(|r| {
                    let opts = tools
                        .iter()
                        .map(|(id, l)| view! { <option value=id.clone()>{l.clone()}</option> })
                        .collect_view();
                    view! {
                        <label class="dlg-row"><span>{r.label}" "<span class="tool-scope">{format!("({})", r.count)}</span></span>
                            <select class="prop-input" data-kind=r.kind style="width:210px;">
                                <option value=keep_v.clone()>{keep.clone()}</option>
                                <option value="">{def.clone()}</option>
                                {opts}
                            </select></label>
                    }
                })
                .collect_view()
                .into_any()
        };
        view! {
            <div class="dlg-box" role="dialog" style="width:460px;">
                <h3>{format!("🔧 {}", d.title)}</h3>
                <div class="dlg-hint">{d.desc}</div>
                {rows}
                <div class="dlg-buttons">
                    <button id="as-cancel" class="btn-secondary">{d.cancel}</button>
                    <button id="as-ok" class="btn-primary">{format!("✔ {}", d.ok)}</button>
                </div>
            </div>
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Platz

#[derive(Deserialize, Default)]
#[serde(default)]
struct Num {
    id: String,
    label: String,
    value: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PlaceDlg {
    title: String,
    hint: String,
    name_l: String,
    name: String,
    max_len: u32,
    kind_l: String,
    kind_stop: String,
    kind_vise: String,
    corner_l: String,
    /// Ecken [Kennung, Name]
    corners: Vec<(String, String)>,
    where_text: String,
    from_zero: String,
    from_pos: String,
    /// X, Y
    xy: Vec<Num>,
    wcs_l: String,
    wcs_active: String,
    wcs: Vec<String>,
    clamp_l: String,
    clamp_y: String,
    clamp_x: String,
    /// Backen-Maße
    jaws: Vec<Num>,
    cancel: String,
    save: String,
}

fn num_row(n: Num) -> impl IntoView {
    view! {
        <label class="dlg-row"><span>{n.label}</span><span class="dlg-num"><input id=n.id type="number" step="0.1" value=n.value/><em>"mm"</em></span></label>
    }
}

/// Fenster „Platz“ in `el` (#place-overlay); Werte, Ecke und Sichtbarkeit setzt danach das Fenster
#[wasm_bindgen]
pub fn mount_place(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: PlaceDlg = parse(data)?;
    dlg::mount_page(el, move || {
        let corners = d
            .corners
            .into_iter()
            .map(|(c, l)| {
                view! {
                    <button type="button" class="pl-corner" data-c=c aria-label=l.clone() title=l
                        style="width:34px;height:26px;padding:0;border-radius:5px;cursor:pointer;">"●"</button>
                }
            })
            .collect_view();
        let xy = d.xy.into_iter().map(num_row).collect_view();
        let jaws = d.jaws.into_iter().map(num_row).collect_view();
        let wcs = d
            .wcs
            .into_iter()
            .map(|w| {
                let l = w.clone();
                view! { <option value=w>{l}</option> }
            })
            .collect_view();
        view! {
            <div class="dlg-box" role="dialog" style="width:470px;max-height:92vh;overflow:auto;">
                <h3>{d.title}</h3>
                <div class="dlg-hint">{d.hint}</div>
                <label class="dlg-row"><span>{d.name_l}</span><input id="pl-name" type="text" maxlength=d.max_len.to_string() value=d.name style="width:220px;"/></label>
                <label class="dlg-row"><span>{d.kind_l}</span><select id="pl-kind">
                    <option value="stop">{d.kind_stop}</option><option value="vise">{d.kind_vise}</option></select></label>
                <div class="dlg-row"><span>{d.corner_l}</span>
                    <span style="display:grid;grid-template-columns:repeat(2,34px);gap:14px 30px;padding:6px;border:1px dashed var(--border-color);border-radius:6px;">
                        {corners}
                    </span></div>
                <div class="dlg-hint">{d.where_text}</div>
                <div class="dlg-buttons" style="justify-content:flex-start;flex-wrap:wrap;">
                    <button type="button" class="btn-secondary" id="pl-from-zero">{d.from_zero}</button>
                    <button type="button" class="btn-secondary" id="pl-from-pos">{d.from_pos}</button>
                </div>
                {xy}
                <label class="dlg-row"><span>{d.wcs_l}</span><select id="pl-wcs"><option value="">{d.wcs_active}</option>{wcs}</select></label>
                <div id="pl-vise" style="display:flex;flex-direction:column;gap:8px;">
                    <label class="dlg-row"><span>{d.clamp_l}</span><select id="pl-clamp"><option value="y">{d.clamp_y}</option><option value="x">{d.clamp_x}</option></select></label>
                    {jaws}
                </div>
                <div class="dlg-hint" id="pl-msg" style="color:var(--color-warning);min-height:1.2em;"></div>
                <div class="dlg-buttons">
                    <button type="button" class="btn-secondary" id="pl-cancel">{d.cancel}</button>
                    <button type="button" class="btn-primary" id="pl-ok">{d.save}</button>
                </div>
            </div>
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Platte weiter benutzen?

#[derive(Deserialize, Default)]
#[serde(default)]
struct Plate {
    /// Programm-Texte (Übersetzungen, dürfen <b> enthalten); Namen darin hat das Fenster schon geschützt
    title: String,
    text: String,
    hint: String,
    keep: String,
    fresh: String,
}

/// Frage „Platte weiter benutzen?“ in `el` (#stock-dialog-overlay); das Bild zeichnet danach das Fenster
#[wasm_bindgen]
pub fn mount_plate_question(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Plate = parse(data)?;
    dlg::mount_page(el, move || {
        view! {
            <div class="dlg-box" role="dialog" style="width:400px;">
                <h3 inner_html=format!("🧱 {}", d.title)></h3>
                <canvas id="stock-preview" width="360" height="200" class="stock-preview"></canvas>
                <div style="font-size:0.84rem;line-height:1.45;" inner_html=d.text></div>
                <div class="dlg-hint" inner_html=d.hint></div>
                <div class="dlg-buttons" style="flex-direction:column;">
                    <button id="stock-keep" class="btn-primary" inner_html=format!("✔ {}", d.keep)></button>
                    <button id="stock-fresh" class="btn-secondary" inner_html=format!("🆕 {}", d.fresh)></button>
                </div>
            </div>
        }
    });
    Ok(())
}
