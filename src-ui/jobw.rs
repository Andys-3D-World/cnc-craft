//! LISTEN IM REITER „AUFTRAG“ ALS RUST-OBERFLÄCHE (Schalter „Rust“): Teile, die sich beim Arbeiten neu zeichnen.
//! - Auswahl-Listen (Werkzeug, Restmaterial, Fräs-Werte, „Gilt für“, Plätze, Reststücke): mount_options
//! - Laser-Ebenen und Plasma-Schnitte (`laserPanel.ts`, `plasmaPanel.ts`): mount_layer_rows
//! - Werkzeuge im Auftrag (`toolPicker.ts`): mount_tool_summary
//! - weitere Bearbeitungen einer Form (`opsPanel.ts`): mount_ops_list
//! - Info-Zeilen (Platz, Plotter-Ergebnis): mount_lines
//! Die Fenster rechnen, lesen die Felder und hören selbst auf Klicks (über data-*/Klassen, wie bisher). Namen von
//! Werkzeugen, Ebenen, Plätzen und Reststücken kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

// ---------------------------------------------------------------- Auswahl-Listen

#[derive(Deserialize)]
#[serde(untagged)]
enum Opt {
    Group {
        group: String,
        items: Vec<Opt>,
    },
    One {
        v: String,
        l: String,
        #[serde(default)]
        dis: bool,
        #[serde(default)]
        sel: bool,
    },
}

fn opt(o: Opt) -> AnyView {
    match o {
        Opt::Group { group, items } => {
            let kids = items.into_iter().map(opt).collect_view();
            view! { <optgroup label=group>{kids}</optgroup> }.into_any()
        }
        Opt::One { v, l, dis, sel } => {
            view! { <option value=v disabled=dis selected=sel>{l}</option> }.into_any()
        }
    }
}

/// Einträge einer Auswahl (<select>) neu setzen; den gewählten Wert setzt danach das Fenster
#[wasm_bindgen]
pub fn mount_options(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Opt> = parse(data)?;
    dlg::mount_page(el, move || list.into_iter().map(opt).collect_view());
    Ok(())
}

// ---------------------------------------------------------------- Laser-Ebenen / Plasma-Schnitte

#[derive(Deserialize, Default)]
#[serde(default)]
struct LRow {
    id: String,
    sel: bool,
    tip: String,
    color: String,
    /// „▦“ bei Flächen (Laser), sonst leer
    mark: String,
    name: String,
    /// „Standard“, wenn es die Vorgabe ist
    def: String,
    info: String,
    count: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LRows {
    /// "layer" (Laser) oder "cut" (Plasma)
    kind: String,
    up: String,
    down: String,
    edit: String,
    rows: Vec<LRow>,
}

/// Ebenen- bzw. Schnitt-Zeilen in #laser-layer-list / #plasma-cut-list
#[wasm_bindgen]
pub fn mount_layer_rows(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: LRows = parse(data)?;
    dlg::mount_page(el, move || {
        let n = d.rows.len();
        let cut = d.kind == "cut";
        let (up, down, edit) = (d.up, d.down, d.edit);
        d.rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                let cls = if r.sel { "ll-row sel" } else { "ll-row" };
                let def = (!r.def.is_empty()).then(|| view! { " "<em class="ll-def">{r.def}</em> });
                let inner = view! {
                    <span class="ll-swatch" style=format!("background:{}", r.color)>{r.mark}</span>
                    <span class="ll-text">
                        <span class="ll-name">{r.name}{def}</span>
                        <span class="ll-info">{r.info}</span>
                    </span>
                    <span class="ll-count">{r.count}</span>
                    <span class="ll-btns">
                        <button data-act="up" disabled=i == 0 data-tip=up.clone()>"▲"</button>
                        <button data-act="down" disabled=i + 1 == n data-tip=down.clone()>"▼"</button>
                        <button data-act="edit" data-tip=edit.clone()>"✎"</button>
                    </span>
                };
                if cut {
                    view! { <div class=cls data-cut-id=r.id data-tip=r.tip>{inner}</div> }.into_any()
                } else {
                    view! { <div class=cls data-layer-id=r.id data-tip=r.tip>{inner}</div> }.into_any()
                }
            })
            .collect_view()
    });
    Ok(())
}

// ---------------------------------------------------------------- Werkzeuge im Auftrag

#[derive(Deserialize, Default)]
#[serde(default)]
struct SumRow {
    id: String,
    tip: Option<String>,
    color: String,
    name: String,
    count: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Summary {
    /// „keine Formen“ (dann keine Zeilen)
    none: String,
    rows: Vec<SumRow>,
    /// Hinweis zu Werkzeugwechseln (leer = keiner)
    hint: String,
}

/// Werkzeug-Übersicht in #cam-tool-summary
#[wasm_bindgen]
pub fn mount_tool_summary(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Summary = parse(data)?;
    dlg::mount_page(el, move || {
        if d.rows.is_empty() {
            return view! { <div class="tool-scope">{d.none}</div> }.into_any();
        }
        let rows = d
            .rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                view! {
                    <div class="tool-sum-row" data-tool-id=r.id data-tip=r.tip>
                        <span class="tool-sum-n" style=format!("background:{}", r.color)>{(i + 1).to_string()}</span>
                        <span class="tool-sum-name">{r.name}</span>
                        <span class="tool-sum-count">{r.count}</span>
                    </div>
                }
            })
            .collect_view();
        let hint = (!d.hint.is_empty())
            .then(|| view! { <div class="tool-scope">{format!("⏸ {}", d.hint)}</div> });
        view! { {rows}{hint} }.into_any()
    });
    Ok(())
}

// ---------------------------------------------------------------- weitere Bearbeitungen

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct OpRow {
    kind: String,
    /// Arten [Wert, Name, gewählt]
    kinds: Vec<(String, String, bool)>,
    /// Werkzeuge [Wert, Name, gewählt]
    tools: Vec<(String, String, bool)>,
    /// Feldwerte als Text: cw, depth, td, tp, tn, cd
    v: HashMap<String, String>,
    spring: bool,
    left: bool,
    /// Schrauben [Name, gewählt] (Senkung)
    screws: Vec<(String, bool)>,
    /// Fräsrichtung [Wert, Name, gewählt] (leer = keine Zeile)
    dirs: Vec<(String, String, bool)>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Ops {
    /// Übersetzungen der Feldnamen und Hinweise (ops.*, rp.*)
    tx: HashMap<String, String>,
    /// erste Zeile (die Form selbst)
    first: String,
    rows: Vec<OpRow>,
}

/// Bearbeitungsschritte in #ops-list (erste Zeile = die Form selbst, dann je Schritt Art, Werkzeug und Werte)
#[wasm_bindgen]
pub fn mount_ops_list(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Ops = parse(data)?;
    dlg::mount_page(el, move || {
        let tx = StoredValue::new(d.tx);
        let t =
            move |k: &str| tx.with_value(|m| m.get(k).cloned().unwrap_or_else(|| k.to_string()));
        // wie T(key) und tip(key) im Fenster: Text mit data-i18n, Hinweis mit data-i18n-tip
        let ts = move |k: &'static str| view! { <span data-i18n=k>{t(k)}</span> };
        let num = move |label: &'static str,
                        tipk: Option<&'static str>,
                        cls: &'static str,
                        unit: bool,
                        min: Option<&'static str>,
                        max: Option<&'static str>,
                        step: &'static str,
                        val: String| {
            let tipv = tipk.map(t);
            view! {
                <div class="prop-row" data-i18n-tip=tipk data-tip=tipv>{ts(label)}
                    <input type="number" data-unit=unit.then_some("mm") class=format!("prop-input {cls}") min=min max=max step=step value=val/></div>
            }
        };
        let check = move |label: &'static str, tipk: &'static str, cls: &'static str, on: bool| {
            view! {
                <label class="prop-row" style="cursor:pointer;" data-i18n-tip=tipk data-tip=t(tipk)>{ts(label)}
                    <input type="checkbox" class=cls style="width:auto;" checked=on/></label>
            }
        };
        let first_tip = t("ops.firstTip");
        let first = view! {
            <div class="ops-row ops-first" style="padding:4px 0;border-bottom:1px solid rgba(255,255,255,0.06);" data-i18n-tip="ops.firstTip" data-tip=first_tip>
                <b>"1."</b>{format!(" {}", d.first)}
            </div>
        };
        let rows = d
            .rows
            .into_iter()
            .enumerate()
            .map(|(i, o)| {
                let v = |k: &str| o.v.get(k).cloned().unwrap_or_default();
                let kinds = o.kinds.into_iter().map(|(k, l, s)| view! { <option value=k selected=s>{l}</option> }).collect_view();
                let tools = o.tools.into_iter().map(|(k, l, s)| view! { <option value=k selected=s>{l}</option> }).collect_view();
                let fields = match o.kind.as_str() {
                    "chamfer" => num("ops.cw", Some("ops.cwTip"), "ops-cw", false, Some("0.05"), None, "0.1", v("cw")).into_any(),
                    "thread" => view! {
                        {num("ops.threadLen", Some("ops.threadLenTip"), "ops-depth", true, None, None, "0.5", v("depth"))}
                        {num("ops.threadD", Some("ops.threadDTip"), "ops-td", true, Some("0"), None, "0.5", v("td"))}
                        {num("ops.threadPitch", Some("ops.threadPitchTip"), "ops-tp", true, Some("0"), None, "0.05", v("tp"))}
                        {num("ops.threadPasses", Some("ops.threadPassesTip"), "ops-tn", false, Some("1"), Some("10"), "1", v("tn"))}
                        {check("ops.threadSpring", "ops.threadSpringTip", "ops-spring", o.spring)}
                        {check("ops.threadLeft", "ops.threadLeftTip", "ops-left", o.left)}
                    }
                    .into_any(),
                    "cbore" => {
                        let screws = o.screws.into_iter().map(|(s, on)| { let l = s.clone(); view! { <option value=s selected=on>{l}</option> } }).collect_view();
                        view! {
                            <div class="prop-row" data-i18n-tip="ops.screwTip" data-tip=t("ops.screwTip")>{ts("ops.screw")}
                                <select class="prop-input ops-screw" style="width:110px;"><option value="">"–"</option>{screws}</select></div>
                            {num("ops.cboreD", Some("ops.cboreDTip"), "ops-cd", true, Some("0.5"), None, "0.5", v("cd"))}
                            {num("rp.depth", Some("ops.cboreDepthTip"), "ops-depth", true, None, None, "0.5", v("depth"))}
                        }
                        .into_any()
                    }
                    _ => num("rp.depth", None, "ops-depth", true, None, None, "0.5", v("depth")).into_any(),
                };
                let dir = (!o.dirs.is_empty()).then(|| {
                    let opts = o.dirs.into_iter().map(|(k, l, s)| view! { <option value=k selected=s>{l}</option> }).collect_view();
                    view! {
                        <div class="prop-row" data-i18n-tip="rp.millDirTip" data-tip=t("rp.millDirTip")>{ts("rp.millDir")}
                            <select class="prop-input ops-dir" style="width:110px;">{opts}</select></div>
                    }
                });
                let si = i.to_string();
                let si2 = si.clone();
                view! {
                    <div class="ops-row" data-i=si2 style="padding:5px 0;border-bottom:1px solid rgba(255,255,255,0.06);display:flex;flex-direction:column;gap:3px;">
                        <div style="display:flex;gap:4px;align-items:center;">
                            <b>{format!("{}.", i + 2)}</b>
                            <select class="prop-input ops-kind" style="flex:1;min-width:0;">{kinds}</select>
                            <button type="button" class="btn-secondary btn-icon" data-del=si data-i18n-tip="ops.delTip" data-tip=t("ops.delTip")>"✕"</button>
                        </div>
                        <select class="prop-input ops-tool" style="width:100%;">{tools}</select>
                        {fields}
                        {dir}
                    </div>
                }
            })
            .collect_view();
        view! { {first}{rows} }
    });
    Ok(())
}

// ---------------------------------------------------------------- Info-Zeilen

#[derive(Deserialize, Default)]
#[serde(default)]
struct Line {
    text: String,
    /// eigene Farbe der Zeile (Programm-Text, z. B. "color:var(--color-warning);")
    style: Option<String>,
}

/// Zeilen untereinander (mit <br> getrennt), z. B. #place-info, #plt-result
#[wasm_bindgen]
pub fn mount_lines(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Line> = parse(data)?;
    dlg::mount_page(el, move || {
        list.into_iter()
            .enumerate()
            .map(|(i, l)| {
                let br = (i > 0).then(|| view! { <br/> });
                let text = match l.style {
                    Some(s) => view! { <span style=s>{l.text}</span> }.into_any(),
                    None => l.text.into_any(),
                };
                view! { {br}{text} }
            })
            .collect_view()
    });
    Ok(())
}
