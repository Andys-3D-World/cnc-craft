//! WERKZEUGMAGAZIN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `magazineTs` in `src/ui/magazineDialog.ts`
//! (Kennungen, Klassen, data-Merkmale). Rust zeichnet nur: jede Eingabe geht mit dem Feld selbst an das Fenster
//! (host.g / host.s – es liest data-g / data-s und die Zeile, und feld.value rechnet über die Zoll-Schicht wie bisher),
//! Knöpfe gehen an host.act / add / zone / put. Speichern, Prüfen und jede Bewegung der Maschine (Stelle anfahren,
//! Werkzeug holen oder ablegen) bleiben im Fenster. Danach schickt es den neuen Stand (schon übersetzt) über bind zurück
//! und Rust zeichnet den Inhalt NEU – wie innerHTML im bisherigen Fenster, damit abgelehnte Eingaben zurückspringen.
//! Werkzeugnamen und Texte kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default)]
struct Tool {
    id: String,
    label: String,
}
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Slot {
    n: u32,
    tool_id: String,
    x: String,
    y: String,
    z: String,
    set: bool,
    ok_get: bool,
    ok_put: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Opt {
    v: String,
    label: String,
}
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Model {
    tx: HashMap<String, String>,
    kind: String,
    busy: bool,
    hint: String,
    tools: Vec<Tool>,
    slots: Vec<Slot>,
    can_add: bool,
    in_spindle: String,
    sp_opts: Vec<Opt>,
    put_off: bool,
    open: String,
    close: String,
    always: bool,
    auto: bool,
    entry: String,
    dir: String,
    nums: HashMap<String, String>,
    zone_off: bool,
    shown: String,
    state_warn: bool,
    state: String,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into())
        .ok()?
        .dyn_into()
        .ok()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_magazine() {
    dlg::close();
}

/// Fenster öffnen. data: Stand wie magModel() im Fenster. host: bind(cb), g(el), s(el), act(a, n), add(), zone(), put(),
/// spindle(v), close()
#[wasm_bindgen]
pub fn open_magazine(data: &str, host: JsValue) -> Result<(), JsValue> {
    let first: Model = serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(
                    &JsValue::NULL,
                    &args.iter().cloned().collect::<js_sys::Array>(),
                );
            }
        });
    };
    let el = |ev: &leptos::ev::Event| -> JsValue {
        ev.target().map(JsValue::from).unwrap_or(JsValue::UNDEFINED)
    };
    dlg::open(move || {
        // (Durchgang, Stand): jeder neue Stand zeichnet den Inhalt NEU (neuer Schlüssel in <For>), wie innerHTML im
        // bisherigen Fenster – sonst blieben abgelehnte Eingaben (z. B. „abc“) im Feld stehen
        let model = RwSignal::new((0u32, first));
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            if let Ok(m) = serde_json::from_str::<Model>(&json) {
                model.try_update(|(g, old)| {
                    *g += 1;
                    *old = m;
                });
            }
        });
        call("bind", &[cb.into_js_value()]);

        let body = move |(_, m): (u32, Model)| {
            let tx = StoredValue::new(m.tx.clone());
            let t = move |k: &str| {
                tx.with_value(|h| h.get(k).cloned().unwrap_or_else(|| k.to_string()))
            };
            let rack = m.kind == "rack";
            let busy = m.busy;
            let num_of = |k: &str| m.nums.get(k).cloned().unwrap_or_default();
            // Zeile wie row() im bisherigen Fenster: Beschriftung, Feld, Hinweis als title
            let row = move |label: String, input: AnyView, tip: Option<String>| {
                view! { <label class="dlg-row" title=tip><span>{label}</span>{input}</label> }
            };
            let num = move |key: &'static str,
                            v: String,
                            unit: &'static str,
                            step: &'static str| {
                let none = (unit != "mm" && unit != "mm/min").then_some("none");
                view! { <span class="dlg-num"><input type="number" step=step data-g=key value=v data-unit=none
                    on:change=move |ev| call("g", &[el(&ev)])/><em>{unit}</em></span> }
                .into_any()
            };
            let sel = move |key: &'static str, v: String, list: Vec<(String, String)>| {
                let opts = list
                    .into_iter()
                    .map(|(k, l)| {
                        let on = k == v;
                        view! { <option value=k selected=on>{l}</option> }
                    })
                    .collect_view();
                view! { <select data-g=key on:change=move |ev| call("g", &[el(&ev)])>{opts}</select> }.into_any()
            };

            let table = (m.kind != "off").then(|| {
                let rows = m
                    .slots
                    .iter()
                    .map(|s| {
                        let n = s.n;
                        let tool_opts = m
                            .tools
                            .iter()
                            .map(|x| {
                                let on = x.id == s.tool_id;
                                view! { <option value=x.id.clone() selected=on>{x.label.clone()}</option> }
                            })
                            .collect_view();
                        let act = move |a: &'static str| move |_| call("act", &[JsValue::from_str(a), JsValue::from(n)]);
                        let rack_cells = rack.then(|| {
                            let cells = [("x", s.x.clone()), ("y", s.y.clone()), ("z", s.z.clone())]
                                .into_iter()
                                .map(|(a, v)| {
                                    view! { <td><input type="number" step="0.01" data-unit="mm" data-s=a value=v
                                        on:change=move |ev| call("s", &[el(&ev)])/></td> }
                                })
                                .collect_view();
                            let off = busy || !s.set;
                            let tested = format!("{} / {}", if s.ok_get { "✔" } else { "–" }, if s.ok_put { "✔" } else { "–" });
                            view! {
                                {cells}
                                <td><button type="button" class="btn-secondary btn-compact" data-a="here" title=t("mag.hereTip") on:click=act("here")>"📍"</button></td>
                                <td title=t("mag.testedTip")>{tested}</td>
                                <td style="white-space:nowrap;"><button type="button" class="btn-secondary btn-compact" data-a="look" disabled=off title=t("mag.lookTip") on:click=act("look")>{t("mag.look")}</button>" "
                                    <button type="button" class="btn-secondary btn-compact" data-a="get" disabled=off on:click=act("get")>{t("mag.get")}</button></td>
                            }
                        });
                        view! {
                            <tr data-n=n.to_string()>
                                <td><b>{n.to_string()}</b></td>
                                <td><select data-s="toolId" on:change=move |ev| call("s", &[el(&ev)])><option value="">{t("mag.empty")}</option>{tool_opts}</select></td>
                                {rack_cells}
                                <td><button type="button" class="btn-secondary btn-compact" data-a="del" title=t("rem.delete") on:click=act("del")>"🗑"</button></td>
                            </tr>
                        }
                    })
                    .collect_view();
                let rack_heads = rack.then(|| view! { <th>"X"</th><th>"Y"</th><th>"Z"</th><th></th><th>{t("mag.tested")}</th><th></th> });
                view! {
                    <div style="overflow-x:auto;"><table class="mag-table"><thead><tr><th>{t("mag.slot")}</th><th>{t("mag.tool")}</th>{rack_heads}<th></th></tr></thead>
                        <tbody>{rows}</tbody></table></div>
                    <div class="dlg-buttons" style="justify-content:flex-start;"><button type="button" class="btn-secondary" id="mag-add" disabled=!m.can_add
                        on:click=move |_| call("add", &[])>{format!("➕ {}", t("mag.add"))}</button></div>
                }
            });

            let rack_part = rack.then(|| {
                let sp_opts = m.sp_opts.iter().map(|o| view! { <option value=o.v.clone()>{o.label.clone()}</option> }).collect_view();
                let sp = view! {
                    <select id="mag-spindle" prop:value=m.in_spindle.clone() disabled=busy
                        on:change=move |ev| call("spindle", &[JsValue::from_str(&event_target_value(&ev))])>
                        <option value="-1">{t("mag.spUnknown")}</option><option value="0">{t("mag.spEmpty")}</option>{sp_opts}</select>
                }
                .into_any();
                let text = move |key: &'static str, v: String, ph: &'static str| {
                    view! { <input type="text" data-g=key value=v placeholder=ph style="width:110px;" on:change=move |ev| call("g", &[el(&ev)])/> }.into_any()
                };
                let check = move |key: &'static str, on: bool| {
                    view! { <label class="dlg-row" title=t(&format!("mag.{key}Tip"))><span>{t(&format!("mag.{key}"))}</span>
                        <input type="checkbox" data-g=key checked=on style="width:auto;" on:change=move |ev| call("g", &[el(&ev)])/></label> }
                };
                let fork = (m.entry == "fork").then(|| {
                    let dirs = [("x+", "X+"), ("x-", "X−"), ("y+", "Y+"), ("y-", "Y−")].iter().map(|(k, l)| (k.to_string(), l.to_string())).collect();
                    view! {
                        {row(t("mag.dir"), sel("dir", m.dir.clone(), dirs), Some(t("mag.dirTip")))}
                        {row(t("mag.slide"), num("slide", num_of("slide"), "mm", "1"), None)}
                    }
                });
                let (warn, state) = (m.state_warn, m.state.clone());
                view! {
                    <div class="mag-cols"><div>
                        {row(t("mag.inSpindle"), sp, None)}
                        <button type="button" class="btn-secondary btn-compact" id="mag-put" disabled=m.put_off on:click=move |_| call("put", &[])>{t("mag.put")}</button>
                        {row(t("mag.open"), text("open", m.open.clone(), "M64 P0"), Some(t("mag.outTip")))}
                        {row(t("mag.close"), text("close", m.close.clone(), "M65 P0"), Some(t("mag.outTip")))}
                        {row(t("mag.openS"), num("openS", num_of("openS"), "s", "0.1"), None)}
                        {row(t("mag.spinS"), num("spinS", num_of("spinS"), "s", "1"), Some(t("mag.spinTip")))}
                        {check("always", m.always)}
                        {check("auto", m.auto)}
                    </div><div>
                        {row(t("mag.entry"), sel("entry", m.entry.clone(), vec![("top".into(), t("mag.entry.top")), ("fork".into(), t("mag.entry.fork"))]), None)}
                        {fork}
                        {row(t("mag.zClear"), num("zClear", num_of("zClear"), "mm", "0.5"), Some(t("mag.zClearTip")))}
                        {row(t("mag.approach"), num("approach", num_of("approach"), "mm", "1"), Some(t("mag.approachTip")))}
                        {row(t("mag.feedXY"), num("feedXY", num_of("feedXY"), "mm/min", "100"), None)}
                        {row(t("mag.feedZ"), num("feedZ", num_of("feedZ"), "mm/min", "50"), None)}
                        {row(t("mag.slow"), num("slow", num_of("slow"), "mm/min", "10"), None)}
                    </div></div>
                    <div class="mag-cols"><div>{row(t("mag.size"), num("size", num_of("size"), "mm", "1"), Some(t("mag.sizeTip")))}</div>
                        <div>{row(t("mag.top"), num("top", num_of("top"), "mm", "1"), Some(t("mag.topTip")))}</div></div>
                    <div class="dlg-buttons" style="justify-content:flex-start;"><button type="button" class="btn-secondary" id="mag-zone" disabled=m.zone_off
                        title=t("mag.zoneTip") on:click=move |_| call("zone", &[])>{t("mag.zone")}</button></div>
                    <div class="dlg-hint">{m.shown.clone()}</div>
                    <div class="dlg-hint" id="mag-state" style=if warn { "color:var(--color-warning);" } else { "color:var(--color-success);" }>{state}</div>
                    <div class="dlg-hint">{t("mag.order")}</div>
                }
            });

            let kinds = vec![
                ("off".into(), t("mag.kind.off")),
                ("hand".into(), t("mag.kind.hand")),
                ("rack".into(), t("mag.kind.rack")),
            ];
            view! {
                <h3>{format!("🔧 {}", t("mag.title"))}</h3>
                {row(t("mag.kind"), sel("kind", m.kind.clone(), kinds), None)}
                <div class="dlg-hint">{m.hint.clone()}</div>
                {rack.then(|| view! { <div class="dlg-hint" style="color:var(--color-warning);">{format!("⚠ {}", t("mag.warn"))}</div> })}
                {table}
                {rack_part}
                <div class="dlg-buttons"><button type="button" class="btn-primary" id="mag-close" style="margin-left:auto;"
                    on:click=move |_| call("close", &[])>{t("dlg.close")}</button></div>
            }
        };
        view! {
            <div id="mag-overlay" class="dlg-overlay" data-ready="1"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box mag-dlg" role="dialog" style="width:min(900px, calc(100vw - 32px));max-height:92vh;overflow:auto;">
                    <For each=move || std::iter::once(model.get()) key=|(g, _)| *g children=body/>
                </div>
            </div>
        }
    })
}
