//! FENSTER „3D-KÖRPER“ ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/bodyDialog.ts` (Kennungen,
//! Klassen): links die Schritte (an/aus, Aufbauen/Ausschneiden, ab, Höhe, Kante), rechts die 3D-Vorschau mit Maßen.
//! Rechnen, Vorschau (WebGL in den Canvas dieses Fensters), Fräsformen und STL macht das Fenster (host) – Rust
//! zeichnet, meldet Eingaben und zeigt, was der Aufbau zurückmeldet. Neue Liste = alle Zeilen neu, wie bisher.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct Row {
    no: u32,
    on: bool,
    op: String,
    z0: String,
    h: String,
    edge: String,
    esize: String,
    hint: String,
}
#[derive(Deserialize, Clone, Default)]
struct Status {
    info: String,
    #[serde(rename = "stlOff")]
    stl_off: bool,
    #[serde(rename = "millOff")]
    mill_off: bool,
}
#[derive(Deserialize, Default)]
struct Tell {
    rows: Option<Vec<Row>>,
    status: Option<Status>,
}
#[derive(Deserialize)]
struct Init {
    #[serde(rename = "addOff")]
    add_off: bool,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}

/// Fenster öffnen. host: bind(cb), start(), on(i,b), op(i,v), num(i,key,v), edge(i,kind,size) → bool, del(i), add(), mill(), stl(), close()
#[wasm_bindgen]
pub fn open_body(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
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
    // Zeilen mit Zähler: jede neue Liste zeichnet alle Zeilen neu
    let rows = RwSignal::new((0u32, Vec::<Row>::new()));
    let status = RwSignal::new(Status::default());

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(r) = m.rows {
            let _ = rows.try_update(|(n, v)| {
                *n += 1;
                *v = r;
            });
        }
        if let Some(st) = m.status {
            let _ = status.try_set(st);
        }
    });
    call("bind", &[cb.into_js_value()]);

    let close = move || {
        call("close", &[]);
        dlg::close();
    };
    let row_view = move |i: usize, r: Row| {
        let idx = JsValue::from_f64(i as f64);
        let (i1, i2, i3, i4, i5, i6) = (idx.clone(), idx.clone(), idx.clone(), idx.clone(), idx.clone(), idx);
        let edge_on = RwSignal::new(!r.edge.is_empty());
        let op = r.op.clone();
        let edge = r.edge.clone();
        let set_edge = move |ev: web_sys::Event| {
            let Some(row) = ev
                .target()
                .and_then(|x| x.dyn_into::<web_sys::Element>().ok())
                .and_then(|x| x.closest(".dlg-row").ok().flatten())
            else {
                return;
            };
            let val = |c: &str| {
                row.query_selector(c)
                    .ok()
                    .flatten()
                    .and_then(|e| js_sys::Reflect::get(&e, &"value".into()).ok())
                    .and_then(|v| v.as_string())
                    .unwrap_or_default()
            };
            let has = call("edge", &[i5.clone(), s(&val(".b-edge")), s(&val(".b-esize"))]).as_bool().unwrap_or(false);
            edge_on.set(has);
        };
        view! {
            <div class="dlg-row" style="flex-wrap:wrap;gap:6px;padding:6px;border:1px solid var(--border-color);border-radius:8px;">
                <label style="display:flex;align-items:center;gap:6px;flex:1;min-width:0;">
                    <input type="checkbox" class="b-on" title=t("body.onTip") prop:checked=r.on
                        on:change=move |ev| { call("on", &[i1.clone(), JsValue::from_bool(event_target_checked(&ev))]); }/>
                    <b>{format!("{}.", r.no)}</b>
                    <select class="b-op" style="width:auto;min-width:130px;" on:change=move |ev| { call("op", &[i2.clone(), s(&event_target_value(&ev))]); }>
                        <option value="join" prop:selected=op == "join">{t("body.op.join")}</option>
                        <option value="cut" prop:selected=op == "cut">{t("body.op.cut")}</option>
                    </select>
                </label>
                <button class="b-del btn-secondary" title=t("body.delete") style="padding:2px 8px;margin-left:auto;"
                    on:click=move |_| { call("del", &[i3.clone()]); }>"✕"</button>
                <span style="display:flex;gap:10px;flex-basis:100%;">
                    <span class="dlg-num">{format!("{} ", t("body.from"))}<input class="b-z0" type="number" step="0.5" style="width:70px;" prop:value=r.z0
                        on:input=move |ev| { call("num", &[i4.clone(), s("z0"), s(&event_target_value(&ev))]); }/><em style="width:auto;">"mm"</em></span>
                    <span class="dlg-num">{format!("{} ", t("body.h"))}<input class="b-h" type="number" step="0.5" style="width:70px;" prop:value=r.h
                        on:input=move |ev| { call("num", &[i6.clone(), s("h"), s(&event_target_value(&ev))]); }/><em style="width:auto;">"mm"</em></span>
                </span>
                <span style="display:flex;gap:10px;flex-basis:100%;align-items:center;" title=t("body.edgeTip")>
                    <span class="dlg-num">{format!("{} ", t("body.edge"))}<select class="b-edge" style="width:auto;" on:change=set_edge.clone()>
                        <option value="" prop:selected=edge.is_empty()>{t("body.edge.none")}</option>
                        <option value="chamfer" prop:selected=edge == "chamfer">{t("body.edge.chamfer")}</option>
                        <option value="round" prop:selected=edge == "round">{t("body.edge.round")}</option>
                    </select></span>
                    <span class="dlg-num b-esize-wrap" style:visibility=move || if edge_on.get() { "visible" } else { "hidden" }>
                        <input class="b-esize" type="number" min="0.1" step="0.5" style="width:60px;" prop:value=r.esize on:input=set_edge/><em style="width:auto;">"mm"</em></span>
                </span>
                <span class="dlg-hint" style="flex-basis:100%;margin:0;">{r.hint}</span>
            </div>
        }
    };
    let add_off = init.add_off;

    dlg::open(move || {
        // neue Liste = alle Zeilen neu zeichnen (Schlüssel mit Zähler), nicht nur Felder angleichen
        let list = view! {
            <For each=move || { let (n, v) = rows.get(); v.into_iter().enumerate().map(move |(i, r)| (n, i, r)).collect::<Vec<_>>() }
                key=|(n, i, _)| (*n, *i) children=move |(_, i, r)| row_view(i, r)/>
        };
        view! {
            <div id="body-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(960px, calc(100vw - 32px));">
                    <h3>{format!("🧊 {}", t("body.title"))}</h3>
                    <div class="dlg-hint">{t("body.desc")}</div>
                    <div style="display:grid;grid-template-columns:minmax(300px, 400px) 1fr;gap:12px;align-items:start;">
                        <div style="display:flex;flex-direction:column;gap:6px;">
                            <div id="body-list" style="display:flex;flex-direction:column;gap:6px;max-height:min(380px, calc(100vh - 320px));overflow:auto;">{list}</div>
                            <button id="body-add" class="btn-secondary" prop:disabled=add_off on:click=move |_| { call("add", &[]); }>{format!("＋ {}", t("body.add"))}</button>
                            <div class="dlg-hint">{t("body.hint")}</div>
                        </div>
                        <div style="display:flex;flex-direction:column;gap:6px;">
                            <canvas id="body-cv" style="width:100%;height:min(420px, calc(100vh - 300px));border-radius:10px;cursor:grab;display:block;"></canvas>
                            <div id="body-info" class="dlg-hint">{move || status.with(|s| s.info.clone())}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="body-close" class="btn-secondary" on:click=move |_| close()>{t("dlg.close")}</button>
                        <button id="body-mill" class="btn-secondary" title=t("body.millTip") prop:disabled=move || status.with(|s| s.mill_off)
                            on:click=move |_| { call("mill", &[]); }>{format!("⚙ {}", t("body.mill"))}</button>
                        <button id="body-stl" class="btn-primary" prop:disabled=move || status.with(|s| s.stl_off)
                            on:click=move |_| { call("stl", &[]); }>{format!("💾 {}", t("body.save"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    call("start", &[]);
    Ok(())
}
