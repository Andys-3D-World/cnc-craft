//! REITER „BIBLIOTHEK“ DER DREHBANK ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleicher Reiter wie `src/ui/latheLibPage.ts`
//! (Kennungen, Klassen): links die Liste mit ＋-Knöpfen und 📋 Vorlagen, rechts der Editor mit Bild. Dazu das Fenster
//! „Vorlagen“. Speichern, Anlegen, Löschen, das Bild (SVG) und die Drehzahl-Rechnung macht der Reiter (host) – Rust
//! zeichnet. Werkzeugnamen kommen nur als Text in die Oberfläche; das Bild rechnet der Reiter selbst (ohne Namen).
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use serde_json::{Map, Value};
use wasm_bindgen::prelude::*;

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// host.name(arg) aufrufen
fn caller(host: JsValue) -> impl Fn(&str, JsValue) -> JsValue + Copy + 'static {
    let host = StoredValue::new_local(host);
    move |name: &str, arg: JsValue| -> JsValue {
        host.with_value(|h| js_fn(h, name).and_then(|f| f.call1(&JsValue::NULL, &arg).ok()).unwrap_or(JsValue::UNDEFINED))
    }
}

#[derive(Deserialize, Clone)]
struct Item {
    id: String,
    num: f64,
    label: String,
    info: String,
}
#[derive(Deserialize)]
struct Edit {
    /// das Werkzeug wie gespeichert (alle Felder, wird beim Bearbeiten verändert und so zurückgegeben)
    tool: Map<String, Value>,
    /// Feldwerte wie String(x[k]) im Fenster
    vals: std::collections::HashMap<String, String>,
}
#[derive(Deserialize)]
struct Page {
    sel: Option<String>,
    #[serde(rename = "canDel")]
    can_del: bool,
    tools: Vec<Item>,
    edit: Option<Edit>,
}

/// Zahl wie Math.round im Fenster
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Reiter zeichnen. host: select(id), add(type), presets(), svg(json) → SVG, calc(json) → Text, save(json), dup(), del()
#[wasm_bindgen]
pub fn mount_lathe_lib(page: web_sys::HtmlElement, texts: &str, data: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let d: Page = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    dlg::mount_page(page, move || {
        let Page { sel, can_del, tools, edit } = d;
        let news = ["turn", "groove", "drill"]
            .into_iter()
            .map(|k| {
                view! { <button class="btn-primary btn-compact" data-new=k on:click=move |_| { call("add", JsValue::from_str(k)); }>{format!("＋ {}", t(&format!("lathe.type.{k}")))}</button> }
            })
            .collect_view();
        let items = tools
            .into_iter()
            .map(|x| {
                let on = sel.as_deref() == Some(x.id.as_str());
                let id = x.id.clone();
                view! {
                    <div class={if on { "tlp-item sel" } else { "tlp-item" }} data-id=x.id.clone()
                        on:click=move |_| { call("select", JsValue::from_str(&id)); }><div class="tlp-ico"><b>{format!("T{}", x.num)}</b></div>
                        <div class="tlp-txt"><div class="tlp-name">{x.label}</div><div class="tlp-info">{x.info}</div></div></div>
                }
            })
            .collect_view();
        let editor = edit.map(|e| editor(e, can_del, t, call));
        view! {
            <div class="tlp" data-unit-scope="none">
                <div class="tlp-left">
                    <div class="tlp-head" style="flex-wrap:wrap;">{news}</div>
                    <button id="ltl-pre" class="btn-secondary" style="width:100%;margin:4px 0;" data-tip=t("latlib.preTip")
                        on:click=move |_| { call("presets", JsValue::UNDEFINED); }>{format!("📋 {}", t("latlib.pre"))}</button>
                    <div id="ltl-list" class="tlp-list">{items}</div>
                </div>
                <div class="tlp-right"><div id="ltl-edit">{editor}</div></div>
            </div>
        }
    });
    Ok(())
}

/// rechte Seite: Name, Bild mit Drehzahl, Form und Schnittwerte, Knöpfe
fn editor(e: Edit, can_del: bool, t: impl Fn(&str) -> String + Copy + 'static, call: impl Fn(&str, JsValue) -> JsValue + Copy + 'static) -> impl IntoView {
    let Edit { tool, vals } = e;
    let get = |k: &str| tool.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let (typ, name, hand) = (get("type"), get("name"), get("hand"));
    let num = vals.get("num").cloned().unwrap_or_default();
    let x = StoredValue::new(tool);
    let json = move || x.with_value(|m| Value::Object(m.clone()).to_string());
    let svg = RwSignal::new(String::new());
    let calc = RwSignal::new(String::new());
    let show = move || {
        svg.set(call("svg", JsValue::from_str(&json())).as_string().unwrap_or_default());
        calc.set(call("calc", JsValue::from_str(&json())).as_string().unwrap_or_default());
    };
    show();
    let row = move |k: &'static str, label: &str, unit: String, step: &'static str, lo: &'static str, hi: &'static str, tip: &str| {
        let bad = RwSignal::new(false);
        let (lo_v, hi_v) = (lo.parse::<f64>().unwrap_or(f64::NEG_INFINITY), hi.parse::<f64>().unwrap_or(f64::INFINITY));
        let tip = (!tip.is_empty()).then(|| t(tip));
        view! {
            <label class="te-row" data-tip=tip><span>{t(label)}</span><span class="dlg-num"><input type="number" data-k=k data-lo=lo data-hi=hi step=step
                value=vals.get(k).cloned().unwrap_or_default() class:dlg-invalid=move || bad.get()
                on:input=move |ev| {
                    let v = dlg::num(&event_target_value(&ev), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
                    let ok = v.is_finite() && v >= lo_v && v <= hi_v;
                    bad.set(!ok);
                    if ok {
                        let v = if k == "num" { js_round(v) } else { v };
                        x.update_value(|m| { m.insert(k.to_string(), Value::from(v)); });
                        show();
                    }
                }/><em>{unit}</em></span></label>
        }
    };
    let turn = typ == "turn";
    let ap = if turn { "latlib.ap" } else { "latlib.step" };
    let hand_row = turn.then(|| {
        let opts = ["R", "L", "N"]
            .into_iter()
            .map(|h| view! { <option value=h selected=h == hand>{t(&format!("lathe.hand.{h}"))}</option> })
            .collect_view();
        view! {
            <label class="te-row"><span>{t("lathe.hand")}</span><select id="ltl-hand" on:change=move |ev| {
                let v = event_target_value(&ev);
                x.update_value(|m| { m.insert("hand".into(), Value::from(v)); });
                show();
            }>{opts}</select></label>
            {row("nose", "latlib.nose", "mm".into(), "0.1", "0", "10", "")}{row("kappa", "latlib.kappa", "°".into(), "0.5", "30", "117", "latlib.kappaTip")}{row("eps", "latlib.eps", "°".into(), "1", "10", "120", "latlib.epsTip")}
        }
    });
    let groove = (typ == "groove").then(|| row("width", "lathe.width", "mm".into(), "0.1", "0.3", "20", ""));
    let drill = (typ == "drill").then(|| row("dia", "lathe.stockD", "mm".into(), "0.1", "0.3", "100", ""));
    let save = move || {
        // ungültiges Feld: dorthin springen statt speichern
        if let Some(el) = document().query_selector("#ltl-edit .dlg-invalid").ok().flatten() {
            if let Ok(i) = el.dyn_into::<web_sys::HtmlElement>() {
                let _ = i.focus();
            }
            return;
        }
        call("save", JsValue::from_str(&json()));
    };
    view! {
        <div class="tlp-edit-head"><h3>{format!("🔩 T{num} {name}")}</h3></div>
        <div class="te">
            <label class="te-row te-name"><span>{t("lathe.toolName")}</span><input id="ltl-name" type="text" maxlength="60" value=name.clone()
                on:input=move |ev| { let v = event_target_value(&ev); x.update_value(|m| { m.insert("name".into(), Value::from(v)); }); }/></label>
            <div class="te-main">
                <div class="te-preview"><div id="ltl-svg" inner_html=move || svg.get()></div><div class="te-end-label" id="ltl-info">{move || calc.get()}</div></div>
                <div class="te-fields">
                    <fieldset><legend>{t("latlib.shape")}</legend>
                        {row("num", "latlib.num", String::new(), "1", "0", "999", "")}
                        {hand_row}
                        {groove}{drill}
                    </fieldset>
                    <fieldset><legend>{t("latlib.cut")}</legend>
                        {row("ap", ap, "mm".into(), "0.05", "0.01", "20", "")}{row("feed", "latlib.feed", t("lathe.feedRev"), "0.01", "0.001", "2", "")}{row("vcPct", "latlib.vc", "%".into(), "5", "1", "500", "latlib.vcTip")}
                    </fieldset>
                </div>
            </div>
            <div class="dlg-hint">{t("latlib.hint")}</div>
            <div class="dlg-buttons">
                {can_del.then(|| view! { <button id="ltl-del" class="btn-secondary dlg-danger" aria-label=t("lathe.remove") on:click=move |_| { call("del", JsValue::UNDEFINED); }>"🗑"</button> })}
                <button id="ltl-dup" class="btn-secondary" style="flex:1;" on:click=move |_| { call("dup", JsValue::UNDEFINED); }>{format!("⧉ {}", t("latlib.dup"))}</button>
                <button id="ltl-ok" class="btn-primary" style="flex:2;" on:click=move |_| save()>{format!("✔ {}", t("tool.save"))}</button>
            </div>
        </div>
    }
}

#[derive(Deserialize)]
struct PreItem {
    i: usize,
    name: String,
}
#[derive(Deserialize)]
struct PreGroup {
    label: String,
    items: Vec<PreItem>,
}

/// Fenster „Vorlagen“: gängige Werkzeuge übernehmen. host: add(i), close() (danach zeichnet der Reiter neu)
#[wasm_bindgen]
pub fn open_lathe_presets(texts: &str, groups: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let groups: Vec<PreGroup> = serde_json::from_str(groups).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    let close = move || {
        call("close", JsValue::UNDEFINED);
        dlg::close();
    };
    dlg::open(move || {
        let secs = groups
            .into_iter()
            .map(|g| {
                let btns = g
                    .items
                    .into_iter()
                    .map(|p| {
                        let done = RwSignal::new(false);
                        let name = p.name.clone();
                        view! {
                            <button class="btn-secondary btn-compact" data-i=p.i style="text-align:left;" prop:disabled=move || done.get()
                                on:click=move |_| { call("add", JsValue::from_f64(p.i as f64)); done.set(true); }>
                                {move || format!("{} {}", if done.get() { "✓" } else { "＋" }, name)}</button>
                        }
                    })
                    .collect_view();
                view! {
                    <div class="c3d-sec">{g.label}</div>
                    <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(200px,1fr));gap:5px;">{btns}</div>
                }
            })
            .collect_view();
        view! {
            <div id="lathe-pre" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(720px, calc(100vw - 32px));max-height:calc(100vh - 40px);overflow:auto;">
                    <h3>{format!("📋 {}", t("latlib.pre"))}</h3><div class="dlg-hint">{t("latlib.preHint")}</div>
                    {secs}
                    <div class="dlg-buttons"><button id="lathe-pre-close" class="btn-primary" style="margin-left:auto;" on:click=move |_| close()>{t("dlg.close")}</button></div>
                </div>
            </div>
        }
    })
}
