//! „GROSSES TEIL TEILEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“): Inhalt des schwebenden Fensters wie in
//! `src/ui/splitPanel.ts` (Kennungen ss-*, data-act, Stile) und die Listen darin (Fugen, Schneid-Ebenen, Stücke,
//! Hinweise). Rechnen, Prüfen und das Erzeugen der Stücke bleiben im Fenster. Namen nur als Text.
use crate::dlg;
use crate::toolpw::{Tx, CHECK_CSS, ROW_CSS};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Body {
    tx: Tx,
    /// Hinweis oben (schon mit Maßen eingesetzt)
    hint: String,
    /// "mill" | "laser" | "plasma"
    kind: String,
    /// schon geteilt (dann „Teilung entfernen“)
    stored: bool,
    max_seams: u32,
    /// Verbindungen [Wert, Name]
    joints: Vec<(String, String)>,
}

/// Inhalt des Fensters (zwischen Titel und Hinweiszeile)
pub fn body(b: Body) -> impl IntoView {
    let tx = b.tx;
    let t = move |k: &str| tx.t(k);
    let kind = b.kind;
    let num_row = |label: String,
                   id: &'static str,
                   unit: &'static str,
                   min: Option<&'static str>,
                   max: Option<&'static str>,
                   step: &'static str| {
        view! {
            <label style=ROW_CSS>{label}<input type="number" id=id class="prop-input" style="width:84px;" data-unit=unit min=min max=max step=step/></label>
        }
    };
    let rule = match kind.as_str() {
        "laser" => Some(
            view! {
                <div style="font-size:0.78rem;display:flex;flex-direction:column;gap:4px;border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;">
                    <b style="font-size:0.82rem;">{t("seam.cutLayers")}</b>
                    <div id="ss-cut" style="display:flex;flex-wrap:wrap;gap:4px 12px;"></div>
                    <span style="color:var(--text-muted);">{format!("{} ", t("seam.ruleLaser"))}<span id="ss-cut-auto"></span></span>
                </div>
            }
            .into_any(),
        ),
        "plasma" => Some(
            view! { <div style="font-size:0.78rem;color:var(--text-muted);border:1px solid var(--border-color);border-radius:8px;padding:6px 8px;">{t("seam.rulePlasma")}</div> }
                .into_any(),
        ),
        _ => None,
    };
    let mill = kind == "mill";
    let max = (b.max_seams + 1).to_string();
    let joints = b
        .joints
        .into_iter()
        .map(|(v, l)| view! { <option value=v>{l}</option> })
        .collect_view();
    let note = t(match kind.as_str() {
        "laser" => "seam.testNoteLaser",
        "plasma" => "seam.testNotePlasma",
        _ => "seam.testNote",
    });
    view! {
        <div style="font-size:0.78rem;color:var(--text-muted);">{b.hint}</div>
        {rule}
        <div style="display:flex;gap:6px;align-items:center;font-size:0.85rem;flex-wrap:wrap;">
            <button type="button" class="btn-secondary btn-compact" data-act="fit" title=t(if mill { "seam.fitTip" } else { "seam.fitTipBeam" })>{format!("⤢ {}", t("seam.fit"))}</button>
            <input type="number" id="ss-cols" data-unit="none" class="prop-input" min="1" max=max.clone() step="1" style="width:46px;" title=t("seam.cols")/>
            "×"
            <input type="number" id="ss-rows" data-unit="none" class="prop-input" min="1" max=max step="1" style="width:46px;" title=t("seam.rows")/>
            <button type="button" class="btn-secondary btn-compact" data-act="even" title=t("seam.evenTip")>{t("seam.even")}</button>
        </div>
        <b style="font-size:0.85rem;">{t("seam.list")}</b>
        <div id="ss-list" style="display:flex;flex-direction:column;gap:3px;max-height:120px;overflow:auto;flex-shrink:0;"></div>
        <div style="display:flex;gap:6px;">
            <button type="button" class="btn-secondary btn-compact" data-act="addx" style="flex:1;">{format!("＋ {}", t("seam.addX"))}</button>
            <button type="button" class="btn-secondary btn-compact" data-act="addy" style="flex:1;">{format!("＋ {}", t("seam.addY"))}</button>
            <button type="button" class="btn-secondary btn-compact" data-act="del" title=t("seam.del")>"🗑"</button>
        </div>
        <div id="ss-fields" style="display:flex;flex-direction:column;gap:6px;">
            {num_row(t("seam.pos"), "ss-pos", "mm", None, None, "1")}
            <label style=ROW_CSS>{t("seam.joint")}
                <select id="ss-joint" class="prop-input" style="width:170px;">{joints}</select></label>
            <span id="ss-size-row">{num_row(t("seam.sizeKnob"), "ss-size", "mm", Some("1"), None, "1")}</span>
            <span id="ss-fsize-row">{num_row(t("seam.sizeFinger"), "ss-fsize", "mm", Some("1"), None, "1")}</span>
            <span id="ss-depth-row">{num_row(t("seam.depth"), "ss-depth", "mm", Some("0.5"), None, "1")}</span>
            <span id="ss-count-row">{num_row(t("seam.count"), "ss-count", "none", Some("0"), Some("200"), "1")}</span>
            <span id="ss-spacing-row">{num_row(t("seam.spacing"), "ss-spacing", "mm", Some("2"), None, "10")}</span>
            <span id="ss-clear-row">{num_row(t("seam.clear"), "ss-clear", "mm", Some("0"), Some("5"), "0.05")}</span>
            <label style=CHECK_CSS id="ss-alt-row"><input type="checkbox" id="ss-alt"/>{format!(" {}", t("seam.alt"))}</label>
            <button type="button" class="btn-secondary btn-compact" data-act="all">{t("seam.toAll")}</button>
        </div>
        <div id="ss-gap" style="font-size:0.78rem;color:var(--text-muted);"></div>
        <b style="font-size:0.85rem;">{t(if mill { "seam.pieces" } else { "seam.piecesBeam" })}</b>
        <div id="ss-pieces" style="display:flex;flex-wrap:wrap;gap:4px;font-size:0.8rem;"></div>
        <div id="ss-issues" style="font-size:0.78rem;display:flex;flex-direction:column;gap:3px;"></div>
        <div style="font-size:0.75rem;color:var(--text-muted);">{note}</div>
        {b.stored.then(|| view! { <button type="button" class="btn-secondary btn-compact" data-act="remove">{t("seam.remove")}</button> })}
    }
}

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[derive(Deserialize)]
struct Seam {
    label: String,
    sel: bool,
}
/// Fugen-Liste (#ss-list). data: {seams: [{label, sel}], none}
#[wasm_bindgen]
pub fn mount_seam_list(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    #[derive(Deserialize)]
    struct D {
        seams: Vec<Seam>,
        none: String,
    }
    let d: D = parse(data)?;
    dlg::mount_page(el, move || {
        if d.seams.is_empty() {
            return view! { <span style="font-size:0.8rem;color:var(--text-muted);">{d.none}</span> }.into_any();
        }
        d.seams
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                let cls = if s.sel { "btn-primary btn-compact" } else { "btn-secondary btn-compact" };
                view! { <button type="button" data-seam=i.to_string() class=cls style="text-align:left;">{s.label}</button> }
            })
            .collect_view()
            .into_any()
    });
    Ok(())
}

#[derive(Deserialize)]
struct Cut {
    id: String,
    color: String,
    name: String,
    on: bool,
}
/// Schneid-Ebenen zum Anhaken (#ss-cut, Laser)
#[wasm_bindgen]
pub fn mount_cut_layers(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Cut> = parse(data)?;
    dlg::mount_page(el, move || {
        list.into_iter()
            .map(|c| {
                let dot = format!("width:10px;height:10px;border-radius:2px;background:{};display:inline-block;", c.color);
                view! {
                    <label style="display:flex;gap:5px;align-items:center;"><input type="checkbox" data-cut=c.id checked=c.on/>
                        <span style=dot></span>{c.name}</label>
                }
            })
            .collect_view()
    });
    Ok(())
}

#[derive(Deserialize)]
struct Piece {
    name: String,
    /// „ 120.0 × 80.0 ✓“ (schon mit Einheit)
    rest: String,
    fits: bool,
    tip: String,
}
/// Stücke (#ss-pieces)
#[wasm_bindgen]
pub fn mount_split_pieces(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Piece> = parse(data)?;
    dlg::mount_page(el, move || {
        list.into_iter()
            .map(|p| {
                let style = format!(
                    "padding:1px 6px;border-radius:6px;border:1px solid {};color:{};",
                    if p.fits {
                        "var(--border-color)"
                    } else {
                        "#ff5a5a"
                    },
                    if p.fits { "inherit" } else { "#ff7a7a" }
                );
                view! { <span style=style title=p.tip><b>{p.name}</b>{p.rest}</span> }
            })
            .collect_view()
    });
    Ok(())
}

#[derive(Deserialize)]
struct Issue {
    error: bool,
    text: String,
}
/// Hinweise (#ss-issues)
#[wasm_bindgen]
pub fn mount_split_issues(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Issue> = parse(data)?;
    dlg::mount_page(el, move || {
        list.into_iter()
            .map(|i| {
                let style = format!("color:{};", if i.error { "#ff7a7a" } else { "var(--lt-amber, #ffb454)" });
                view! { <span style=style>{format!("{} {}", if i.error { "⛔" } else { "⚠" }, i.text)}</span> }
            })
            .collect_view()
    });
    Ok(())
}
