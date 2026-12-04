//! „ZWEISEITIG FRÄSEN – EINRICHTEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“): Inhalt des schwebenden Fensters wie in
//! `src/ui/twoSidedPanel.ts` (Wenden, Rohteil, Z-Bezug, Passstifte). Rechnen, Prüfen und Übernehmen bleiben im
//! Fenster; es liest die Felder über ihre Kennungen und zeichnet die Stift-Zeilen über mount_two_pins neu.
use crate::dlg;
use crate::toolpw::{Tx, CHECK_CSS, ROW_CSS};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Body {
    tx: Tx,
    on: bool,
    flip: String,
    z_ref: String,
    pins_on: bool,
    /// Rohteil x, y, b, h, Dicke, Stift-Ø, Stift-Tiefe (schon als Text wie im Feld)
    v: Vec<String>,
    tool_std: String,
    /// Werkzeuge [Kennung, Name (Ø …), gewählt]
    tools: Vec<(String, String, bool)>,
    #[serde(flatten)]
    pins: Pins,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Pins {
    /// Stifte [x, y] als Text
    pins: Vec<(String, String)>,
    /// Hinweis am ×
    del: String,
}

fn pin_rows(p: Pins) -> impl IntoView {
    let del = p.del;
    p.pins
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let i = i.to_string();
            let n = (i.parse::<usize>().unwrap_or(0) + 1).to_string();
            view! {
                <div class="two-pin" style="display:flex;gap:6px;align-items:center;font-size:0.82rem;">
                    <span style="width:18px;color:var(--text-muted);">{n}</span>
                    " X "<input type="number" data-unit="mm" class="prop-input two-px" data-i=i.clone() value=x step="1" style="width:74px;"/>
                    " Y "<input type="number" data-unit="mm" class="prop-input two-py" data-i=i.clone() value=y step="1" style="width:74px;"/>
                    <button type="button" class="btn-secondary two-pin-del" data-i=i style="padding:1px 7px;" title=del.clone()>"×"</button>
                </div>
            }
        })
        .collect_view()
}

/// Inhalt des Fensters
pub fn body(b: Body) -> impl IntoView {
    let tx = b.tx;
    let t = move |k: &str| tx.t(k);
    let v = |i: usize| b.v.get(i).cloned().unwrap_or_default();
    let num = |label: String,
               id: &'static str,
               val: String,
               min: &'static str,
               step: &'static str| {
        view! {
            <label style=ROW_CSS>{label}<input type="number" id=id data-unit="mm" class="prop-input" value=val min=min step=step style="width:84px;"/></label>
        }
    };
    let tools = b
        .tools
        .into_iter()
        .map(|(id, name, sel)| view! { <option value=id selected=sel>{name}</option> })
        .collect_view();
    let flip = b.flip;
    let zref = b.z_ref;
    view! {
        <label style=CHECK_CSS><input type="checkbox" id="two-on" checked=b.on/>{format!(" {}", t("two.on"))}</label>
        <label style=ROW_CSS>{t("two.flip")}
            <select id="two-flip" class="prop-input" style="width:170px;">
                <option value="lr" selected=flip == "lr">{t("two.turnLr")}</option>
                <option value="fb" selected=flip == "fb">{t("two.turnFb")}</option>
            </select></label>
        <div style="font-size:0.78rem;color:var(--text-muted);" id="two-flip-note"></div>
        <b style="font-size:0.85rem;">{t("two.stock")}</b>
        {num(t("two.stockX"), "two-sx", v(0), "-100000", "1")}
        {num(t("two.stockY"), "two-sy", v(1), "-100000", "1")}
        {num(t("two.stockW"), "two-sw", v(2), "1", "1")}
        {num(t("two.stockH"), "two-sh", v(3), "1", "1")}
        {num(t("two.thickness"), "two-t", v(4), "0.1", "0.5")}
        <button type="button" class="btn-secondary btn-compact" id="two-fit">{t("two.fit")}</button>
        <label style=ROW_CSS>{t("two.zRef")}
            <select id="two-zref" class="prop-input" style="width:170px;">
                <option value="spoil" selected=zref == "spoil">{t("two.zRef.spoil")}</option>
                <option value="top" selected=zref == "top">{t("two.zRef.top")}</option>
            </select></label>
        <div style="font-size:0.78rem;color:var(--text-muted);" id="two-z-note"></div>
        <b style="font-size:0.85rem;">{t("two.pins")}</b>
        <label style=CHECK_CSS><input type="checkbox" id="two-pins-on" checked=b.pins_on/>{format!(" {}", t("two.pinsOn"))}</label>
        {num(t("two.pinDia"), "two-pd", v(5), "0.5", "0.5")}
        {num(t("two.pinDepth"), "two-pz", v(6), "0", "0.5")}
        <label style=ROW_CSS>{t("two.pinTool")}<select id="two-ptool" class="prop-input" style="width:170px;"><option value="">{b.tool_std}</option>{tools}</select></label>
        <div id="two-pins" style="display:flex;flex-direction:column;gap:4px;">{pin_rows(b.pins)}</div>
        <div style="display:flex;gap:6px;">
            <button type="button" class="btn-secondary btn-compact" id="two-pin-add" style="flex:1;">{format!("＋ {}", t("two.pinAdd"))}</button>
            <button type="button" class="btn-secondary btn-compact" id="two-pin-auto" style="flex:1;">{t("two.pinAuto")}</button>
        </div>
        <div id="two-warn" style="font-size:0.78rem;color:var(--lt-amber, #ffb454);white-space:pre-line;"></div>
    }
}

/// Stift-Zeilen in #two-pins neu zeichnen. data: {pins: [[x, y]], del}
#[wasm_bindgen]
pub fn mount_two_pins(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let p: Pins = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::mount_page(el, move || pin_rows(p));
    Ok(())
}
