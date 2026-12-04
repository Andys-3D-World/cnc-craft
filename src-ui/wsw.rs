//! GERÄTE-LISTE DER WERKSTATT ALS RUST-OBERFLÄCHE (Schalter „Rust“, Reiter „Maschine“ → Werkstatt). Gleiche Liste wie
//! `deviceHtml` in `src/ui/workshopPanel.ts` (Klassen, data-k / data-act / data-i, Hinweise). Rust zeichnet nur: Eingaben
//! und Klicks fängt die Liste selbst ab (change/click auf #ws-list, wie bisher), speichert, testet und ruft danach wieder
//! zum Zeichnen. Namen, Adressen, Schlüssel und Passwörter kommen nur als Feldwert (Text) in die Oberfläche, nie als
//! HTML, und werden nirgends ausgegeben.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default)]
#[serde(default, rename_all = "camelCase")]
struct Dev {
    name: String,
    kind: String,
    enabled: bool,
    method: String,
    /// alle Textfelder als Text, wie sie im bisherigen Feld standen (String(d[k] ?? ""))
    f: HashMap<String, String>,
}

/// Liste in `el` (#ws-list) zeichnen – bei jedem Aufruf neu, wie innerHTML im bisherigen Reiter.
/// texts: ws.* (übersetzt), data: Geräte [{name, kind, enabled, method, f: {feld: text}}]
#[wasm_bindgen]
pub fn mount_ws_list(el: web_sys::HtmlElement, texts: &str, data: &str) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let devs: Vec<Dev> =
        serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::mount_page(el, move || {
        let t = move |k: &str| tx.t(k);
        // wie T(key): <span data-i18n>, wie tip(key): data-i18n-tip + data-tip
        let ts = move |k: String| {
            let v = t(&k);
            view! { <span data-i18n=k>{v}</span> }
        };
        if devs.is_empty() {
            return view! { <div class="tool-scope">{ts("ws.none".into())}</div> }.into_any();
        }
        devs.into_iter()
            .enumerate()
            .map(|(i, d)| {
                let fv = |k: &str| d.f.get(k).cloned().unwrap_or_default();
                // wie field() im bisherigen Reiter
                let field = move |k: &'static str, key: &'static str, v: String, ty: &'static str, ph: &'static str| {
                    let tip = format!("{key}Tip");
                    let tip_v = t(&tip);
                    view! {
                        <label class="ws-field" data-i18n-tip=tip data-tip=tip_v><span><span data-i18n=key>{t(key)}</span></span>
                            <input type=ty data-k=k value=v placeholder=(!ph.is_empty()).then_some(ph)
                                autocomplete=(ty == "password").then_some("off") spellcheck="false"/></label>
                    }
                };
                let body = if d.kind == "mqtt" {
                    view! {
                        <div class="ws-hostport">{field("host", "ws.host", fv("host"), "text", "192.168.1.10")}{field("port", "ws.port", fv("port"), "number", "")}</div>
                        <div class="ws-hostport">{field("user", "ws.user", fv("user"), "text", "")}{field("password", "ws.password", fv("password"), "password", "")}</div>
                        {field("topic", "ws.topic", fv("topic"), "text", "cmnd/tasmota/POWER")}
                        <div class="ws-hostport">{field("onPayload", "ws.onPayload", fv("onPayload"), "text", "")}{field("offPayload", "ws.offPayload", fv("offPayload"), "text", "")}</div>
                    }
                    .into_any()
                } else {
                    let body = d.method != "GET";
                    let methods = ["GET", "POST", "PUT"]
                        .into_iter()
                        .map(|m| {
                            let on = d.method == m;
                            view! { <option selected=on>{m}</option> }
                        })
                        .collect_view();
                    view! {
                        <label class="ws-field"><span>{ts("ws.method".into())}</span><select data-k="method">{methods}</select></label>
                        {field("onUrl", "ws.onUrl", fv("onUrl"), "text", "http://192.168.1.50/relay/0?turn=on")}
                        {body.then(|| field("onBody", "ws.onBody", fv("onBody"), "text", ""))}
                        {field("offUrl", "ws.offUrl", fv("offUrl"), "text", "http://192.168.1.50/relay/0?turn=off")}
                        {body.then(|| field("offBody", "ws.offBody", fv("offBody"), "text", ""))}
                        {field("token", "ws.token", fv("token"), "password", "")}
                    }
                    .into_any()
                };
                let tipped = move |k: &'static str| (k, t(k));
                let (en_k, en_v) = tipped("ws.enabledTip");
                let (kind_k, kind_v) = tipped("ws.kindTip");
                let (del_k, del_v) = tipped("ws.delTip");
                let (delay_k, delay_v) = tipped("ws.delayTip");
                let http = d.kind == "http";
                let mqtt = d.kind == "mqtt";
                view! {
                    <div class=if d.enabled { "ws-dev" } else { "ws-dev ws-off" } data-i=i.to_string()>
                        <div class="ws-head">
                            <input type="checkbox" data-k="enabled" checked=d.enabled data-i18n-tip=en_k data-tip=en_v/>
                            <input type="text" data-k="name" class="ws-name" value=d.name.clone() placeholder=t("ws.namePh") data-i18n-ph="ws.namePh"/>
                            <select data-k="kind" data-i18n-tip=kind_k data-tip=kind_v>
                                <option value="http" selected=http>"HTTP"</option>
                                <option value="mqtt" selected=mqtt>"MQTT"</option>
                            </select>
                            <button class="btn-secondary btn-compact" data-act="del" data-i18n-tip=del_k data-tip=del_v>"🗑"</button>
                        </div>
                        {body}
                        <label class="prop-row" data-i18n-tip=delay_k data-tip=delay_v>{ts("ws.delay".into())}
                            <input type="number" data-k="delay" class="prop-input" min="0" max="3600" step="5" value=fv("delay")/></label>
                        <div class="rp-grid2">
                            <button class="btn-secondary btn-compact" data-act="on">"⚡ "{ts("ws.testOn".into())}</button>
                            <button class="btn-secondary btn-compact" data-act="off">"⭘ "{ts("ws.testOff".into())}</button>
                        </div>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    });
    Ok(())
}
