//! FENSTER „WLAN EINRICHTEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“). Gleiches Fenster wie `wifiTs` in
//! `src/ui/wifiSetup.ts` (Kennungen, Klassen, data-Merkmale). Rust zeichnet nur: das Fenster hört selbst auf Eingaben und
//! Klicks (über die Kennungen, wie bisher), prüft, sucht, sendet und schickt danach den neuen Stand über bind (schon
//! übersetzt, als Text). Das Passwort kommt nie hierher: das Fenster liest es selbst aus dem Feld. WLAN-Namen und
//! Antworten des Boards kommen nur als Text in die Oberfläche, nie als HTML.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default, PartialEq)]
struct Cls {
    cls: String,
    text: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Check {
    chips: Option<Vec<Cls>>,
    line: Option<Cls>,
    notes: Vec<String>,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Guide {
    full: bool,
    title: String,
    now: Cls,
    steps: Vec<String>,
    btn: String,
    tip: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Ap {
    ssid: String,
    tip: String,
    bars: String,
    lock: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Aps {
    busy: String,
    list: Vec<Ap>,
    note: String,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
struct Res {
    cls: String,
    text: String,
    btn: String,
    join: Option<Cls>,
}
#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
struct Model {
    check: Check,
    hint: Cls,
    guide: Option<Guide>,
    guide_shown: bool,
    host_row: bool,
    ping: Cls,
    cmds: String,
    send: bool,
    scan_busy: bool,
    scan_shown: bool,
    aps_shown: bool,
    aps: Aps,
    result: Res,
}
#[derive(Deserialize, Clone)]
struct BoardOpt {
    value: String,
    label: String,
    selected: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tx {
    title: String,
    board: String,
    b_label: String,
    b_tip: String,
    boards: Vec<BoardOpt>,
    sta: String,
    ap: String,
    ssid: String,
    scan_tip: String,
    pw: String,
    show_pw: String,
    name: String,
    name_ph: String,
    name_tip: String,
    host: String,
    ping_tip: String,
    cmds: String,
    cancel: String,
    send: String,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into())
        .ok()?
        .dyn_into()
        .ok()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_wifi_setup() {
    dlg::close();
}

/// Fenster öffnen. texts: feste Texte (übersetzt) und die Board-Auswahl. host: bind(cb) – cb bekommt den Stand als JSON
#[wasm_bindgen]
pub fn open_wifi_setup(texts: &str, host: JsValue) -> Result<(), JsValue> {
    let tx: Tx = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::open(move || {
        let model = RwSignal::new(Model::default());
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            if let Ok(m) = serde_json::from_str::<Model>(&json) {
                model.try_set(m);
            }
        });
        if let Some(f) = js_fn(&host, "bind") {
            let _ = f.call1(&JsValue::NULL, &cb.into_js_value());
        }
        // Bereiche mit Knöpfen zeichnen nur neu, wenn sich ihr Teil ändert (sonst geht ein Klick mitten im Neuzeichnen verloren)
        let check = Memo::new(move |_| model.with(|m| m.check.clone()));
        let guide = Memo::new(move |_| model.with(|m| m.guide.clone()));
        let aps = Memo::new(move |_| model.with(|m| m.aps.clone()));
        let result = Memo::new(move |_| model.with(|m| m.result.clone()));
        let hide = |on: bool| (!on).then_some("none");
        let line = |c: Cls| view! { <div class=c.cls>{c.text}</div> };
        let boards = tx
            .boards
            .into_iter()
            .map(|b| view! { <option value=b.value selected=b.selected>{b.label}</option> })
            .collect_view();
        view! {
            <div id="wifi-overlay" class="dlg-overlay">
                <div class="dlg-box wifi-box" role="dialog">
                    <h3>{tx.title}</h3>
                    <div class="wifi-board">{tx.board}</div>
                    <label class="dlg-row"><span>{tx.b_label}</span>
                        <select id="wifi-board-sel" data-tip=tx.b_tip>{boards}</select></label>
                    <div class="wifi-modes">
                        <label><input type="radio" name="wifi-mode" value="sta" checked=true/>{tx.sta}</label>
                        <label><input type="radio" name="wifi-mode" value="ap"/>{tx.ap}</label>
                    </div>
                    <label class="dlg-row"><span>{tx.ssid}</span>
                        <span class="wifi-pw"><input id="wifi-ssid" type="text" autocomplete="off" spellcheck="false"/>
                            <button type="button" id="wifi-scan" class="btn-secondary" data-tip=tx.scan_tip
                                disabled=move || model.with(|m| m.scan_busy)
                                style:display=move || model.with(|m| hide(m.scan_shown))>"📡"</button></span></label>
                    <div id="wifi-aps" class="wifi-aps" style:display=move || model.with(|m| hide(m.aps_shown))>
                        {move || {
                            let a = aps.get();
                            if !a.busy.is_empty() {
                                return view! { <div class="net-find-busy"><span class="net-spin"></span>{a.busy}</div> }.into_any();
                            }
                            let list = a
                                .list
                                .into_iter()
                                .map(|x| {
                                    let ssid = x.ssid.clone();
                                    view! {
                                        <button type="button" class="wifi-ap" data-ssid=ssid>
                                            <span class="wifi-ap-bars" title=x.tip>{x.bars}</span>
                                            <span class="wifi-ap-name">{x.ssid}</span>
                                            <span class="wifi-ap-lock">{x.lock}</span></button>
                                    }
                                })
                                .collect_view();
                            let note = (!a.note.is_empty()).then(|| view! { <div class="wifi-note">{a.note}</div> });
                            view! { {list}{note} }.into_any()
                        }}
                    </div>
                    <label class="dlg-row"><span>{tx.pw}</span>
                        <span class="wifi-pw"><input id="wifi-pw" type="password" autocomplete="new-password" spellcheck="false"/>
                            <button type="button" id="wifi-eye" class="btn-secondary" data-tip=tx.show_pw>"👁"</button></span></label>
                    <div id="wifi-check" class="wifi-check">
                        {move || {
                            let c = check.get();
                            let chips = c.chips.map(|v| {
                                let v = v.into_iter().map(|x| view! { <span class=x.cls>{x.text}</span> }).collect_view();
                                view! { <div class="wifi-chips">{v}</div> }
                            });
                            let notes = c.notes.into_iter().map(|n| view! { <div class="wifi-note">{n}</div> }).collect_view();
                            view! { {chips}{c.line.map(line)}{notes} }
                        }}
                    </div>
                    <label class="dlg-row"><span>{tx.name}</span>
                        <input id="wifi-name" type="text" autocomplete="off" spellcheck="false" maxlength="40"
                            placeholder=tx.name_ph data-tip=tx.name_tip/></label>
                    <div id="wifi-name-hint" class=move || model.with(|m| m.hint.cls.clone())>{move || model.with(|m| m.hint.text.clone())}</div>
                    <div id="wifi-guide" class="wifi-guide" style:display=move || model.with(|m| hide(m.guide_shown))>
                        {move || guide.get().map(|g| {
                            let full = g.full;
                            let title = g.title;
                            let steps = g.steps;
                            view! {
                                {full.then(|| view! { <b>{title}</b> })}
                                {line(g.now)}
                                {full.then(|| view! { <ol>{steps.into_iter().map(|s| view! { <li>{s}</li> }).collect_view()}</ol> })}
                                <div class="wifi-g-btns">
                                    <button type="button" id="wifi-ap-on" class="btn-secondary" data-tip=g.tip>{g.btn}</button>
                                </div>
                            }
                        })}
                    </div>
                    <label class="dlg-row" id="wifi-host-row" style:display=move || model.with(|m| hide(m.host_row))><span>{tx.host}</span>
                        <span class="wifi-pw"><input id="wifi-host" type="text" placeholder="192.168.4.1" spellcheck="false"/>
                            <button type="button" id="wifi-ping" class="btn-secondary" data-tip=tx.ping_tip>"🔎"</button></span></label>
                    <div id="wifi-ping-res" class=move || model.with(|m| m.ping.cls.clone())>{move || model.with(|m| m.ping.text.clone())}</div>
                    <details class="wifi-cmds"><summary>{tx.cmds}</summary><pre id="wifi-cmds">{move || model.with(|m| m.cmds.clone())}</pre></details>
                    <div id="wifi-result" class=move || result.with(|r| r.cls.clone())>
                        {move || {
                            let r = result.get();
                            let btn = (!r.btn.is_empty()).then(|| view! { <button id="wifi-restart" class="btn-secondary">{r.btn}</button> });
                            view! { {r.text}{btn}{r.join.map(line)} }
                        }}
                    </div>
                    <div class="dlg-buttons">
                        <button id="wifi-cancel" class="btn-secondary" style="flex:1;">{tx.cancel}</button>
                        <button id="wifi-send" class="btn-primary" style="flex:2;" disabled=move || model.with(|m| m.send)>{tx.send}</button>
                    </div>
                </div>
            </div>
        }
    })
}
