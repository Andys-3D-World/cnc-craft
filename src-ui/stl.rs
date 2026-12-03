//! STL FÜR DEN 3D-DRUCK ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/stlExportDialog.ts` (Kennungen,
//! Klassen): je Gruppe Art (Grundkörper, Vertiefung, Erhebung, weglassen) und Maß, rechts die 3D-Vorschau, Speichern.
//! Den Körper rechnen, die Vorschau (WebGL in den Canvas dieses Fensters), Merken und Speichern macht das Fenster (host) –
//! Rust zeichnet und meldet jede Änderung. Ebenen-Namen und Farben kommen nur als Text bzw. Attribut in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

const KINDS: [&str; 4] = ["body", "recess", "raise", "skip"];

#[derive(Deserialize)]
struct Group {
    name: String,
    color: String,
    n: usize,
    kind: String,
    value: String,
}
#[derive(Deserialize)]
struct Init {
    desc: String,
    groups: Vec<Group>,
}
#[derive(Deserialize, Default)]
struct Built {
    #[serde(default)]
    info: String,
    #[serde(default)]
    n: f64,
}

/// Standardmaß einer Art („weglassen“ hat keins: Feld bleibt)
fn def_value(kind: &str) -> Option<&'static str> {
    match kind {
        "body" => Some("3"),
        "recess" => Some("0.6"),
        "raise" => Some("1"),
        _ => None,
    }
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Felder einer Klasse in Reihenfolge der Gruppen (Auswahl oder Eingabe)
fn values(class: &str, n: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            let Some(el) = document()
                .query_selector(&format!("#stlx-dialog-overlay .{class}[data-g=\"{i}\"]"))
                .ok()
                .flatten()
            else {
                return String::new();
            };
            if let Some(s) = el.dyn_ref::<web_sys::HtmlSelectElement>() {
                s.value()
            } else {
                el.dyn_ref::<web_sys::HtmlInputElement>().map(|i| i.value()).unwrap_or_default()
            }
        })
        .collect()
}

/// Fenster öffnen. host: build(kinds JSON, vals JSON) -> {info, n}, save(done), close()
#[wasm_bindgen]
pub fn open_stl_export(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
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
    let info = RwSignal::new(String::new());
    let none = RwSignal::new(false);
    // „weglassen“ je Gruppe: Maß gesperrt
    let skip: Vec<RwSignal<bool>> = init.groups.iter().map(|_| RwSignal::new(false)).collect();
    let skip = StoredValue::new(skip);

    // wie build(): Werte lesen, Körper rechnen lassen, Info und Knopf
    let build = move || {
        let n = skip.with_value(|s| s.len());
        let kinds = values("stl-kind", n);
        let vals = values("stl-val", n);
        skip.with_value(|s| {
            for (i, k) in kinds.iter().enumerate() {
                if let Some(sig) = s.get(i) {
                    sig.set(k == "skip");
                }
            }
        });
        let j = |v: &Vec<String>| JsValue::from_str(&serde_json::to_string(v).unwrap_or_default());
        let r: Built = call("build", &[j(&kinds), j(&vals)])
            .as_string()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        info.set(r.info);
        none.set(r.n == 0.0);
    };
    let close = move || {
        call("close", &[]);
        dlg::close();
    };
    let save = move || {
        let done = Closure::once_into_js(move || close());
        call("save", &[done]);
    };

    let row = move |(i, g): (usize, &Group)| {
        let kind0 = g.kind.clone();
        let off = skip.with_value(|s| s[i]);
        let opts = KINDS
            .iter()
            .map(|k| {
                let on = *k == kind0;
                view! { <option value=*k prop:selected=on>{t(&format!("stl.kind.{k}"))}</option> }
            })
            .collect_view();
        let val = NodeRef::<leptos::html::Input>::new();
        view! {
            <div class="dlg-row" style="gap:6px;">
                <span style="display:flex;align-items:center;gap:6px;min-width:0;flex:1;">
                    <i style=format!("flex:none;width:10px;height:10px;border-radius:2px;background:{};", g.color)></i>
                    <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title=g.name.clone()>{g.name.clone()}" "<em style="font-style:normal;color:var(--text-muted);">{format!("({})", g.n)}</em></span></span>
                <select data-g=i.to_string() class="stl-kind" style="width:auto;"
                    on:change=move |ev| {
                        // neue Art: passenden Standardwert vorschlagen
                        if let (Some(d), Some(el)) = (def_value(&event_target_value(&ev)), val.get_untracked()) { el.set_value(d); }
                        build();
                    }>{opts}</select>
                <span class="dlg-num"><input data-g=i.to_string() class="stl-val" type="number" min="0" step="0.1" style="width:64px;" prop:value=g.value.clone()
                    prop:disabled=move || off.get() node_ref=val on:input=move |_| build()/><em style="width:auto;">"mm"</em></span>
            </div>
        }
    };
    let groups = StoredValue::new_local(init.groups);
    let desc = init.desc;

    dlg::open(move || {
        view! {
            <div id="stlx-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(900px, calc(100vw - 32px));">
                    <h3>{format!("🖨 {}", t("stlx.title"))}</h3>
                    <div class="dlg-hint">{desc.clone()}</div>
                    <div style="display:grid;grid-template-columns:minmax(280px, 360px) 1fr;gap:12px;align-items:start;">
                        <div style="display:flex;flex-direction:column;gap:6px;">
                            {groups.with_value(|gs| gs.iter().enumerate().map(row).collect_view())}
                            <div class="dlg-hint">{t("stl.kindHint")}</div>
                        </div>
                        <div style="display:flex;flex-direction:column;gap:6px;">
                            <canvas id="stl-cv" style="width:100%;height:min(420px, calc(100vh - 300px));border-radius:10px;cursor:grab;display:block;"></canvas>
                            <div id="stl-info" class="dlg-hint">{move || info.get()}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="stl-cancel" class="btn-secondary" on:click=move |_| close()>{t("dlg.close")}</button>
                        <button id="stl-ok" class="btn-primary" prop:disabled=move || none.get() on:click=move |_| save()>{format!("💾 {}", t("stl.save"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    // erst rechnen, wenn Leptos die Startwerte (prop:value/prop:selected) eingetragen hat – sofort wären die Felder noch leer
    set_timeout(build, std::time::Duration::ZERO);
    Ok(())
}
