//! KOSTENRECHNER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/costCalc.ts` (Kennungen, Klassen):
//! Maschine, Material mit Preisliste, Arbeit, Extras, Stückzahl, Aufschlag mit Mengenrabatt, Währung; rechts die Aufstellung.
//! Lesen der Felder, Rechnen (Rust über dialogCalc), Merken, Zahlen-Format, Preisliste, Kopieren und CSV macht das Fenster
//! (host) – Rust zeichnet und meldet jede Eingabe. Namen aus der Preisliste kommen nur als Text in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Init {
    machine_rate: String,
    mat_price: String,
    mat_area: String,
    waste: String,
    setup_min: String,
    piece_min: String,
    labor_rate: String,
    extra: String,
    qty: String,
    markup: String,
    currency: String,
    /// gewählter Eintrag der Preisliste ("" = von Hand)
    mat_name: String,
    tiers_on: bool,
    /// Staffeln: [ab Stück, Aufschlag %] als Text
    tiers: Vec<(String, String)>,
    /// Vorschlag für den Namen (Laser: Material der Ebenen)
    guess: String,
    sheet_w: i64,
    sheet_h: i64,
    prices: Vec<String>,
}

/// Aufstellung rechts: Zeile, Trennstrich, grüner Block (Verkaufspreis)
#[derive(Deserialize, Clone, PartialEq)]
#[serde(tag = "t")]
enum Item {
    #[serde(rename = "row")]
    Row {
        k: String,
        v: String,
        #[serde(default)]
        s: bool,
    },
    #[serde(rename = "hr")]
    Hr,
    #[serde(rename = "green")]
    Green { rows: Vec<Item> },
}

fn item_view(it: Item) -> AnyView {
    match it {
        Item::Hr => view! { <div style="border-top:1px solid rgba(255,255,255,0.12);margin:4px 0;"></div> }.into_any(),
        Item::Green { rows } => view! { <div style="color:var(--color-success, #2ecc71);">{rows.into_iter().map(item_view).collect_view()}</div> }.into_any(),
        Item::Row { k, v, s } => {
            let st = if s {
                "display:flex;justify-content:space-between;gap:10px;padding:3px 0;font-weight:700;"
            } else {
                "display:flex;justify-content:space-between;gap:10px;padding:3px 0;"
            };
            view! { <div style=st><span>{k}</span><span>{v}</span></div> }.into_any()
        }
    }
}

/// Felder, die das Fenster liest (Text)
const FIELDS: [&str; 18] = [
    "co-mrate",
    "co-mprice",
    "co-area",
    "co-waste",
    "co-setup",
    "co-piece",
    "co-lrate",
    "co-extra",
    "co-qty",
    "co-markup",
    "co-cur",
    "co-tq0",
    "co-tq1",
    "co-tq2",
    "co-tm0",
    "co-tm1",
    "co-tm2",
    "co-matname",
];

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Text eines Feldes (Eingabe oder Auswahl) nach Kennung
fn field(id: &str) -> String {
    let Some(el) = document().get_element_by_id(id) else { return String::new() };
    if let Some(i) = el.dyn_ref::<web_sys::HtmlInputElement>() {
        return i.value();
    }
    el.dyn_ref::<web_sys::HtmlSelectElement>().map(|s| s.value()).unwrap_or_default()
}
fn set_field(id: &str, v: &str) {
    if let Some(i) = document().get_element_by_id(id).and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok()) {
        i.set_value(v);
    }
}
fn input(id: &str) -> Option<web_sys::HtmlInputElement> {
    document().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}

/// Fenster öffnen. host: bind(cb) (cb bekommt die Aufstellung als JSON), update(felder JSON) -> Währung, prices() -> JSON,
/// priceOf(name) -> Text|null, setPrice(name, v), addPrice(name, v) -> Name|null, delPrice(name), copy(), csv(), close()
#[wasm_bindgen]
pub fn open_cost_dialog(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
    };
    let s = |v: &str| JsValue::from_str(v);

    let currency = RwSignal::new(init.currency.clone());
    let tiers_on = RwSignal::new(init.tiers_on);
    let prices = RwSignal::new(init.prices.clone());
    let mat_sel = RwSignal::new(init.mat_name.clone());
    let items = RwSignal::new(Vec::<Item>::new());

    // Ergebnis kommt (auch später) vom Rechner; nach dem Schließen nichts mehr setzen
    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        if let Ok(v) = serde_json::from_str::<Vec<Item>>(&json) {
            let _ = items.try_set(v);
        }
    });
    call("bind", &[cb.into_js_value()]);

    // wie render(): alles lesen, merken, rechnen lassen; Einheiten und Staffeln nachziehen
    let render = move || {
        let mut m = serde_json::Map::new();
        for id in FIELDS {
            m.insert(id.into(), field(id).into());
        }
        // gewählter Eintrag aus dem Zustand (die Auswahl wird erst danach neu gezeichnet)
        m.insert("co-mat".into(), mat_sel.get_untracked().into());
        let on = input("co-tiers").map(|i| i.checked()).unwrap_or(false);
        m.insert("co-tiers".into(), on.into());
        if let Some(c) = call("update", &[s(&serde_json::Value::Object(m).to_string())]).as_string() {
            currency.set(c);
        }
        tiers_on.set(on);
    };
    let refresh_prices = move || {
        let v: Vec<String> = call("prices", &[]).as_string().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        prices.set(v);
    };
    let close = move || {
        call("close", &[]);
        dlg::close();
    };
    let mat_add = move || {
        let r = call("addPrice", &[s(&field("co-matname")), s(&field("co-mprice"))]);
        let Some(name) = r.as_string() else {
            if let Some(i) = input("co-matname") {
                let _ = i.focus();
            }
            return;
        };
        refresh_prices();
        mat_sel.set(name);
        render();
    };
    let mat_del = move || {
        call("delPrice", &[s(&mat_sel.get_untracked())]);
        refresh_prices();
        mat_sel.set(String::new());
        render();
    };

    // unit "$…" = Währung + Rest (z. B. „€/h“), wird beim Rechnen nachgezogen
    let num = move |id: &'static str, key: &'static str, v: String, step: &'static str, unit: String, tip: &'static str| {
        let em = if let Some(suf) = unit.strip_prefix('$') {
            let suf = suf.to_string();
            let shown = suf.clone();
            view! { <em data-cur=suf>{move || format!("{}{}", currency.get(), shown)}</em> }.into_any()
        } else {
            view! { <em>{unit}</em> }.into_any()
        };
        view! {
            <label class="dlg-row" data-tip=(!tip.is_empty()).then(|| t(tip))><span>{t(key)}</span>
                <span class="dlg-num"><input id=id type="number" min="0" step=step value=v/>{em}</span></label>
        }
    };
    let pcs = t("cost.pcs");
    let tiers = init.tiers.clone();
    let tier_rows = move || {
        tiers
        .iter()
        .enumerate()
        .map(|(i, (q, m))| {
            view! {
                <div class="dlg-row"><span>{t("cost.tierFrom")}</span><span style="display:flex;gap:4px;align-items:center;">
                    <span class="dlg-num"><input id=format!("co-tq{i}") type="number" min="0" step="1" value=q.clone() style="width:56px;"/><em>{pcs.clone()}</em></span>
                    <span class="dlg-num"><input id=format!("co-tm{i}") type="number" min="0" step="1" value=m.clone() style="width:48px;"/><em>"%"</em></span></span></div>
            }
        })
        .collect_view()
    };
    let mat_opts = move || {
        let sel = mat_sel.get();
        let list = prices.get();
        let hit = list.iter().any(|n| *n == sel);
        view! {
            <option value="" prop:selected=!hit>{t("cost.matManual")}</option>
            {list.into_iter().map(|n| { let on = hit && n == sel; let label = n.clone(); view! { <option value=n prop:selected=on>{label}</option> } }).collect_view()}
        }
    };
    let sheet = tx.tv("cost.area.sheet", &[("w", init.sheet_w.to_string()), ("h", init.sheet_h.to_string())]);
    let area_sheet = init.mat_area == "sheet";
    let Init {
        machine_rate,
        mat_price,
        waste,
        setup_min,
        piece_min,
        labor_rate,
        extra,
        qty,
        markup,
        guess,
        ..
    } = init;
    let cur0 = currency.get_untracked();
    let tiers0 = tiers_on.get_untracked();

    dlg::open(move || {
        view! {
            <div id="cost-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:640px;" on:input=move |ev| {
                        // Preis eines gewählten Eintrags ändern = Eintrag ändern (vor dem Rechnen, wie bisher)
                        let id = ev.target().and_then(|e| e.dyn_into::<web_sys::Element>().ok()).map(|e| e.id()).unwrap_or_default();
                        let sel = mat_sel.get_untracked();
                        if id == "co-mprice" && !sel.is_empty() { call("setPrice", &[s(&sel), s(&field("co-mprice"))]); }
                        render();
                    } on:change=move |_| render()>
                    <h3>{format!("💶 {}", t("cost.title"))}</h3>
                    <div class="dlg-hint">{t("cost.desc")}</div>
                    <div class="box-grid" style="grid-template-columns: 290px 1fr;">
                        <div class="box-fields">
                            <div class="dlg-hint" style="margin:0;"><b>{t("cost.gMachine")}</b></div>
                            {num("co-mrate", "cost.machineRate", machine_rate.clone(), "0.5", "$/h".into(), "cost.machineRateTip")}
                            <div class="dlg-hint" style="margin:0;"><b>{t("cost.gMaterial")}</b></div>
                            <label class="dlg-row" data-tip=t("cost.matListTip")><span>{t("cost.matList")}</span>
                                <select id="co-mat" class="prop-input" style="width:150px;"
                                    on:change=move |ev| {
                                        let v = event_target_value(&ev);
                                        if let Some(p) = call("priceOf", &[s(&v)]).as_string() { set_field("co-mprice", &p); }
                                        mat_sel.set(v);
                                    }>{mat_opts}</select></label>
                            {num("co-mprice", "cost.matPrice", mat_price.clone(), "0.5", "$/m²".into(), "cost.matPriceTip")}
                            <div id="co-matsave" style="display:flex;gap:4px;" style:display=move || if mat_sel.get().is_empty() { "flex" } else { "none" }>
                                <input id="co-matname" type="text" maxlength="60" class="prop-input" style="flex:1;min-width:0;" placeholder=t("cost.matNamePh") value=guess.clone()/>
                                <button type="button" id="co-matadd" class="btn-secondary btn-compact" data-tip=t("cost.matAddTip") on:click=move |_| mat_add()>"💾"</button>
                            </div>
                            <button type="button" id="co-matdel" class="btn-secondary btn-compact" style="display:none;"
                                style:display=move || if mat_sel.get().is_empty() { "none" } else { "" }
                                on:click=move |_| mat_del()>{format!("🗑 {}", t("cost.matDel"))}</button>
                            <label class="dlg-row"><span>{t("cost.matArea")}</span>
                                <select id="co-area" class="prop-input" style="width:auto;">
                                    <option value="parts" selected=!area_sheet>{t("cost.area.parts")}</option>
                                    <option value="sheet" selected=area_sheet>{sheet.clone()}</option>
                                </select></label>
                            {num("co-waste", "cost.waste", waste.clone(), "1", "%".into(), "cost.wasteTip")}
                            <div class="dlg-hint" style="margin:0;"><b>{t("cost.gLabor")}</b></div>
                            {num("co-setup", "cost.setupMin", setup_min.clone(), "1", "min".into(), "cost.setupTip")}
                            {num("co-piece", "cost.pieceMin", piece_min.clone(), "1", "min".into(), "cost.pieceTip")}
                            {num("co-lrate", "cost.laborRate", labor_rate.clone(), "1", "$/h".into(), "")}
                            {num("co-extra", "cost.extra", extra.clone(), "0.1", "$".into(), "cost.extraTip")}
                            <div class="dlg-hint" style="margin:0;"><b>{t("cost.gSale")}</b></div>
                            {num("co-qty", "cost.qty", qty.clone(), "1", t("cost.pcs"), "")}
                            {num("co-markup", "cost.markup", markup.clone(), "5", "%".into(), "cost.markupTip")}
                            <label class="dlg-row" style="cursor:pointer;" data-tip=t("cost.tiersTip")><span>{t("cost.tiers")}</span>
                                <input id="co-tiers" type="checkbox" checked=tiers0 style="width:auto;"/></label>
                            <div id="co-tierrows" style:display=move || if tiers_on.get() { "" } else { "none" }>{tier_rows()}</div>
                            <label class="dlg-row"><span>{t("cost.currency")}</span>
                                <input id="co-cur" type="text" maxlength="4" value=cur0.clone() class="prop-input" style="width:60px;"/></label>
                        </div>
                        <div class="box-prev" style="min-height:0;">
                            <div id="co-res">{move || items.get().into_iter().map(item_view).collect_view()}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("cost.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="co-copy" class="btn-secondary" on:click=move |_| { call("copy", &[]); }>{format!("📋 {}", t("cost.copy"))}</button>
                        <button id="co-csv" class="btn-secondary" on:click=move |_| { call("csv", &[]); }>{format!("📄 {}", t("cost.csv"))}</button>
                        <button id="co-close" class="btn-primary" on:click=move |_| close()>{t("dlg.close")}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    render();
    // Stückzahl markiert (wie im bisherigen Fenster)
    set_timeout(
        || {
            if let Some(i) = input("co-qty") {
                i.select();
            }
        },
        std::time::Duration::ZERO,
    );
    Ok(())
}
