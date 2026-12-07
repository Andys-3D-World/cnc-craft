//! MATERIAL-VORLAGEN FÜR LASER UND PLASMA ALS RUST-FENSTER (Schalter „Rust“). Gleiche Fenster wie
//! `src/ui/laserPresetDialog.ts` und `src/ui/plasmaPresetDialog.ts`, dazu der gemeinsame Abschnitt „Meine Vorlagen“
//! (jetzt alles in presetsh.rs). Werte rechnen, Ebenen/Schnitte anlegen, eigene Vorlagen speichern und löschen macht
//! presetsh.rs über host – hier wird gezeichnet. Namen aus der Bibliothek kommen nur als Text in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// host.name(args…) aufrufen
fn caller(host: JsValue) -> impl Fn(&str, &[JsValue]) -> JsValue + Copy + 'static {
    let host = StoredValue::new_local(host);
    move |name: &str, args: &[JsValue]| -> JsValue {
        host.with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
    }
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn input(id: &str) -> Option<web_sys::HtmlInputElement> {
    document().get_element_by_id(id).and_then(|e| e.dyn_into().ok())
}
fn select_value(id: &str) -> String {
    document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok())
        .map(|e| e.value())
        .unwrap_or_default()
}

const ROW_STYLE: &str = "display:flex;align-items:center;gap:10px;padding:6px 10px;border-bottom:1px solid rgba(255,255,255,0.05);";

// ---------------- „Meine Vorlagen“ ----------------

#[derive(Deserialize, Default, Clone)]
struct Src {
    id: String,
    name: String,
}
#[derive(Deserialize, Default, Clone)]
struct Own {
    id: String,
    label: String,
    info: String,
}
#[derive(Deserialize, Default, Clone)]
struct OwnData {
    sources: Vec<Src>,
    own: Vec<Own>,
}

/// Abschnitt „Meine Vorlagen“ (wie mountOwnPresets): Ebene/Schnitt der Bibliothek speichern, eigene mit ＋ / 🗑.
/// Ändert sich die Bibliothek (Ereignis), wird neu gezeichnet und die Auswahl zum Speichern behalten, wenn es sie noch gibt.
/// Muss im Fenster (dlg::open) aufgerufen werden: dort hängt der Ereignis-Lauscher und wird beim Schließen entfernt.
fn own_section<C, T>(box_id: &'static str, call: C, t: T) -> impl IntoView
where
    C: Fn(&str, &[JsValue]) -> JsValue + Copy + Send + Sync + 'static,
    T: Fn(&str) -> String + Copy + Send + Sync + 'static,
{
    let read = move || -> OwnData { call("ownData", &[]).as_string().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default() };
    let first = read();
    let sel = RwSignal::new(first.sources.first().map(|x| x.id.clone()).unwrap_or_default());
    let data = RwSignal::new((0u32, first));
    // „✔ hinzugefügt“ gilt nur bis zum nächsten Neuzeichnen (wie der Knopf im bisherigen Fenster)
    let applied = RwSignal::new(Vec::<String>::new());
    let load = move |keep: bool| {
        let d = read();
        let cur = sel.get_untracked();
        let next = if keep && d.sources.iter().any(|x| x.id == cur) {
            cur
        } else {
            d.sources.first().map(|x| x.id.clone()).unwrap_or_default()
        };
        sel.set(next);
        applied.set(vec![]);
        data.update(|(g, x)| {
            *g += 1;
            *x = d;
        });
    };
    let mut hs = vec![];
    for ev in ["cnc-laser-layers-changed", "cnc-plasma-changed"] {
        hs.push(window_event_listener_untyped(ev, move |_| load(true)));
    }
    on_cleanup(move || hs.into_iter().for_each(|h| h.remove()));

    let opts = move || {
        let cur = sel.get();
        data.with(|(_, d)| {
            d.sources
                .iter()
                .map(|x| {
                    let on = x.id == cur;
                    view! { <option value=x.id.clone() prop:selected=on>{x.name.clone()}</option> }
                })
                .collect_view()
        })
    };
    let rows = move || {
        let (g, d) = data.get();
        d.own.into_iter().enumerate().map(move |(i, p)| (g, i, p)).collect::<Vec<_>>()
    };
    let row = move |(_, _, p): (u32, usize, Own)| {
        let (id_a, id_d, id_on, id_txt) = (p.id.clone(), p.id.clone(), p.id.clone(), p.id.clone());
        view! {
            <div class="own-row">
                <div style="flex:1;min-width:0;"><b>{p.label.clone()}</b><div class="tool-scope">{p.info.clone()}</div></div>
                <button type="button" class="btn-secondary btn-compact" data-apply=p.id.clone()
                    disabled=move || applied.with(|a| a.contains(&id_on))
                    on:click=move |_| {
                        // vormerken, dann anlegen: löst das Anlegen ein Neuzeichnen aus, ist die Marke wieder weg (wie bisher)
                        applied.update(|a| a.push(id_a.clone()));
                        call("ownApply", &[s(&id_a)]);
                    }>
                    {move || if applied.with(|a| a.contains(&id_txt)) { format!("✔ {}", t("llib.pre.added")) } else { format!("＋ {}", t("llib.pre.add")) }}
                </button>
                <button type="button" class="btn-secondary btn-icon" data-del=p.id.clone() data-tip=t("own.delTip")
                    on:click=move |_| { if call("ownDel", &[s(&id_d)]).as_bool() == Some(true) { load(false); } }>"🗑"</button>
            </div>
        }
    };
    view! {
        <div class="own-box" id=box_id>
            <div class="own-head">{format!("⭐ {}", t("own.title"))}</div>
            <div class="own-save">
                <select class="prop-input own-src" on:change=move |ev| sel.set(event_target_value(&ev))>{opts}</select>
                <button type="button" class="btn-secondary btn-compact own-store" disabled=move || data.with(|(_, d)| d.sources.is_empty())
                    data-tip=t("own.saveTip")
                    on:click=move |_| { if call("ownStore", &[s(&sel.get_untracked())]).as_bool() == Some(true) { load(false); } }>
                    {format!("💾 {}", t("own.save"))}</button>
            </div>
            {move || if data.with(|(_, d)| d.own.is_empty()) {
                Some(view! { <div class="tool-scope own-empty">{t("own.empty")}</div> })
            } else { None }}
            <For each=rows key=|(g, i, _)| (*g, *i) children=row/>
        </div>
    }
}

// ---------------- Plasma ----------------

#[derive(Deserialize, Clone)]
struct PRow {
    id: String,
    name: String,
    info: String,
}
#[derive(Deserialize)]
struct PInit {
    amps: i64,
    list: Vec<i64>,
}

/// Plasma-Vorlagen. host: rows(amps) -> JSON, setAmps(a), add(id) -> bool, own* (Abschnitt „Meine Vorlagen“)
#[wasm_bindgen]
pub fn open_plasma_presets(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: PInit = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    let amps = RwSignal::new(init.amps);
    let read = move |a: i64| -> Vec<PRow> {
        call("rows", &[JsValue::from_f64(a as f64)])
            .as_string()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default()
    };
    let list = RwSignal::new((0u32, read(init.amps)));
    let added = RwSignal::new(Vec::<String>::new());
    let refresh = move || {
        let r = read(amps.get_untracked());
        list.update(|(g, x)| {
            *g += 1;
            *x = r;
        });
    };
    let rows = move || {
        let (g, d) = list.get();
        d.into_iter().enumerate().map(move |(i, p)| (g, i, p)).collect::<Vec<_>>()
    };
    let row = move |(_, _, p): (u32, usize, PRow)| {
        let done = added.with_untracked(|a| a.contains(&p.id));
        let id = p.id.clone();
        view! {
            <div class="lpre-row" style=ROW_STYLE>
                <div style="flex:1;min-width:0;"><b>{p.name.clone()}</b><div class="tool-scope">{p.info.clone()}</div></div>
                <button type="button" class="btn-secondary btn-compact" data-id=p.id.clone() disabled=done
                    on:click=move |_| {
                        if call("add", &[s(&id)]).as_bool() == Some(true) {
                            added.update(|a| a.push(id.clone()));
                            refresh();
                        }
                    }>
                    {if done { format!("✔ {}", t("llib.pre.added")) } else { format!("＋ {}", t("llib.pre.add")) }}</button>
            </div>
        }
    };
    let amp_opts = init
        .list
        .iter()
        .map(|a| {
            let a = *a;
            (a, a == init.amps, tx.tv("ppre.ampsOpt", &[("a", a.to_string())]))
        })
        .collect::<Vec<_>>();
    dlg::open(move || {
        view! {
            <div id="ppre-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:640px;">
                    <h3>{format!("📋 {}", t("ppre.title"))}</h3>
                    <div class="dlg-hint">{t("ppre.desc")}</div>
                    {own_section("ppre-own", call, t)}
                    <label class="dlg-row" style="margin:6px 0;" data-tip=t("ppre.ampsTip")><span>{t("ppre.amps")}</span>
                        <select id="ppre-amps" class="prop-input" style="width:auto;"
                            on:change=move |ev| {
                                let a = event_target_value(&ev).parse::<f64>().ok().filter(|v| *v != 0.0 && v.is_finite()).map(|v| v as i64).unwrap_or(40);
                                amps.set(a);
                                call("setAmps", &[JsValue::from_f64(a as f64)]);
                                refresh();
                            }>
                            {amp_opts.iter().map(|(a, on, label)| view! { <option value=a.to_string() selected=*on>{label.clone()}</option> }).collect_view()}
                        </select></label>
                    <div id="ppre-list" style="max-height:300px;overflow:auto;border:1px solid rgba(255,255,255,0.08);border-radius:8px;">
                        <For each=rows key=|(g, i, _)| (*g, *i) children=row/></div>
                    <div class="dlg-hint">{format!("⚠️ {}", t("ppre.hint"))}</div>
                    <div class="dlg-buttons"><button id="ppre-close" class="btn-primary" on:click=move |_| dlg::close()>{t("llib.pre.close")}</button></div>
                </div>
            </div>
        }
    })
}

// ---------------- Laser ----------------

#[derive(Deserialize, Clone)]
struct LRow {
    id: String,
    cut: bool,
    name: String,
    vals: String,
    weak: String,
    note: String,
    off: bool,
    done: bool,
}
#[derive(Deserialize, Default, Clone)]
struct LList {
    note: String,
    rows: Vec<LRow>,
}
#[derive(Deserialize)]
struct LInit {
    kind: String,
    watt: String,
    kinds: Vec<String>,
}

/// Laser-Vorlagen. host: rows(kind, watt) -> JSON {note, rows}, refWatt(kind), add(id, kind, watt) -> bool, own*
#[wasm_bindgen]
pub fn open_laser_presets(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: LInit = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let call = caller(host);
    let read = move |k: &str, w: &str| -> LList {
        call("rows", &[s(k), s(w)])
            .as_string()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default()
    };
    let list = RwSignal::new((0u32, read(&init.kind, &init.watt)));
    // Art und Watt aus den Feldern (wie read() im bisherigen Fenster)
    let kw = move || (select_value("lpre-kind"), input("lpre-watt").map(|i| i.value()).unwrap_or_default());
    let refresh = move || {
        let (k, w) = kw();
        let r = read(&k, &w);
        list.update(|(g, x)| {
            *g += 1;
            *x = r;
        });
    };
    let rows = move || {
        let (g, d) = list.get();
        d.rows.into_iter().enumerate().map(move |(i, p)| (g, i, p)).collect::<Vec<_>>()
    };
    let row = move |(_, _, p): (u32, usize, LRow)| {
        let id = p.id.clone();
        view! {
            <div class="lpre-row" style=ROW_STYLE>
                <span style="width:22px;text-align:center;">{if p.cut { "✂️" } else { "▦" }}</span>
                <div style="flex:1;min-width:0;">
                    <div><b>{p.name.clone()}</b></div>
                    <div class="tool-scope">{p.vals.clone()}{(!p.weak.is_empty()).then(|| view! { " "<span style="color:var(--color-warning);">{p.weak.clone()}</span> })}</div>
                    {(!p.note.is_empty()).then(|| view! { <div class="tool-scope">{p.note.clone()}</div> })}
                </div>
                <button type="button" class="btn-secondary btn-compact" data-id=p.id.clone() disabled=p.off
                    on:click=move |_| {
                        let (k, w) = kw();
                        if call("add", &[s(&id), s(&k), s(&w)]).as_bool() == Some(true) { refresh(); }
                    }>
                    {if p.done { format!("✔ {}", t("llib.pre.added")) } else { format!("＋ {}", t("llib.pre.add")) }}</button>
            </div>
        }
    };
    let kind0 = init.kind.clone();
    let kinds = init.kinds.clone();
    let watt0 = init.watt.clone();
    dlg::open(move || {
        view! {
            <div id="lpre-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:640px;">
                    <h3>{format!("📋 {}", t("llib.pre.title"))}</h3>
                    <div class="dlg-hint">{t("llib.pre.desc")}</div>
                    {own_section("lpre-own", call, t)}
                    <div style="display:flex;gap:12px;flex-wrap:wrap;margin:6px 0;">
                        <label class="dlg-row" style="flex:1;min-width:200px;"><span>{t("llib.pre.kind")}</span>
                            <select id="lpre-kind" class="prop-input" style="width:auto;"
                                on:change=move |ev| {
                                    // beim Wechsel der Laserart die übliche Leistung vorschlagen
                                    if let (Some(w), Some(i)) = (call("refWatt", &[s(&event_target_value(&ev))]).as_string(), input("lpre-watt")) { i.set_value(&w); }
                                    refresh();
                                }>
                                {kinds.iter().map(|k| view! { <option value=k.clone() selected=*k == kind0>{t(&format!("llib.pre.kind.{k}"))}</option> }).collect_view()}
                            </select></label>
                        <label class="dlg-row" style="flex:1;min-width:200px;" data-tip=t("llib.pre.wattTip")><span>{t("llib.pre.watt")}</span>
                            <span class="dlg-num"><input id="lpre-watt" type="number" min="1" step="1" value=watt0.clone() on:input=move |_| refresh()/><em>"W"</em></span></label>
                    </div>
                    <div id="lpre-kindnote" class="dlg-hint" style="color:var(--color-warning);">{move || list.with(|(_, d)| d.note.clone())}</div>
                    <div id="lpre-list" style="max-height:340px;overflow:auto;border:1px solid rgba(255,255,255,0.08);border-radius:8px;">
                        <For each=rows key=|(g, i, _)| (*g, *i) children=row/></div>
                    <div class="dlg-hint">{format!("⚠️ {}", t("llib.pre.hint"))}</div>
                    <div class="dlg-buttons">
                        <button id="lpre-close" class="btn-primary" on:click=move |_| dlg::close()>{t("llib.pre.close")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
