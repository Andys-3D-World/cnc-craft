//! MASCHINEN-ASSISTENT ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `wizardTs` in `src/ui/machineWizard.ts`
//! (Kennungen, Klassen). Rust zeichnet und meldet Klicks und Eingaben. Welche Marken und Modelle passen, die
//! vorgeschlagenen Werte und das Übernehmen (Felder lesen, einstellen, auf Wunsch $32/$30 an die Maschine schreiben)
//! bleiben im Fenster. Es schickt nach jeder Wahl den neuen Stand, dann zeichnet Rust Listen und Einzelheiten NEU –
//! wie innerHTML im bisherigen Fenster. Texte aus den Sprachpaketen stehen als HTML da wie bisher, Marken-, Modellnamen
//! und Adressen nur als Text.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone, Default)]
struct Tab {
    kind: String,
    label: String,
    active: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Item {
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    support: String,
    active: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Opt {
    v: String,
    label: String,
    sel: bool,
}
#[derive(Deserialize, Clone, Default)]
struct Tip {
    k: String,
    v: String,
}
#[derive(Deserialize, Clone, Default)]
struct Write {
    label: String,
    hint: String,
    off: bool,
    title: String,
}
#[derive(Deserialize, Clone, Default)]
struct Src {
    url: String,
    label: String,
}
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Detail {
    name: String,
    support: String,
    sup_text: String,
    notes: Vec<String>,
    no_send: Option<String>,
    laser: bool,
    w: String,
    h: String,
    z: String,
    s_max: String,
    #[serde(rename = "dyn")]
    dyn_: bool,
    bauds: Vec<Opt>,
    origins: Vec<Opt>,
    k40: Option<Vec<Opt>>,
    flash: Option<String>,
    write: Option<Write>,
    verify: String,
    src: Option<Src>,
    s_max_tip: Tip,
    dyn_tip: Tip,
}
#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Wiz {
    tabs: Vec<Tab>,
    brands: Vec<Item>,
    models: Vec<Item>,
    d: Detail,
    apply_off: bool,
    apply_title: String,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into())
        .ok()?
        .dyn_into()
        .ok()
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn parse(json: &str) -> Result<Wiz, JsValue> {
    serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_machine_wizard() {
    dlg::close();
}

/// Fenster öffnen. texts: mw.* (übersetzt), welcome: erster Start, data: Stand wie wizModel() im Fenster.
/// host: bind(cb), tab(art), brand(id), model(id), search(text), hint(sMax) -> Text, flash(), src(url), apply(), close()
#[wasm_bindgen]
pub fn open_machine_wizard(
    texts: &str,
    welcome: bool,
    data: &str,
    host: JsValue,
) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let first = parse(data)?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            js_fn(h, name)
                .and_then(|f| {
                    f.apply(
                        &JsValue::NULL,
                        &args.iter().cloned().collect::<js_sys::Array>(),
                    )
                    .ok()
                })
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    let s = |v: &str| JsValue::from_str(v);
    dlg::open(move || {
        // (Durchgang, Stand): jeder neue Stand zeichnet Listen und Einzelheiten neu (neuer Schlüssel in <For>)
        let tabs0 = first.tabs.clone();
        let model = RwSignal::new((0u32, first));
        let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
            if let Ok(m) = parse(&json) {
                model.try_update(|(g, old)| {
                    *g += 1;
                    *old = m;
                });
            }
        });
        call("bind", &[cb.into_js_value()]);

        // Reiter bleiben stehen (nur „active“ wechselt), wie im bisherigen Fenster
        let tabs = tabs0
            .into_iter()
            .enumerate()
            .map(|(i, tb)| {
                let kind = tb.kind.clone();
                let on = move || model.with(|(_, m)| m.tabs.get(i).map(|x| x.active).unwrap_or(false));
                view! { <button class="mw-tab" class:active=on data-kind=tb.kind inner_html=tb.label on:click=move |_| { call("tab", &[s(&kind)]); }></button> }
            })
            .collect_view();

        let brands = move |(_, m): (u32, Wiz)| {
            if m.brands.is_empty() {
                return view! { <div class="dlg-hint" inner_html=t("mw.nothing")></div> }
                    .into_any();
            }
            m.brands
                .into_iter()
                .map(|b| {
                    let id = b.id.clone();
                    view! { <button class=if b.active { "mw-item active" } else { "mw-item" } data-brand=b.id on:click=move |_| { call("brand", &[s(&id)]); }>{b.label}</button> }
                })
                .collect_view()
                .into_any()
        };
        let models = move |(_, m): (u32, Wiz)| {
            m.models
                .into_iter()
                .map(|p| {
                    let id = p.id.clone();
                    view! {
                        <button class=if p.active { "mw-item active" } else { "mw-item" } data-id=p.id on:click=move |_| { call("model", &[s(&id)]); }>
                            {p.name}<span class=format!("mw-dot mw-dot-{}", p.support)></span></button>
                    }
                })
                .collect_view()
        };
        let detail = move |(_, m): (u32, Wiz)| {
            let d = m.d;
            let hide_laser = (!d.laser).then_some("display: none;").unwrap_or("");
            let hide_mill = d.laser.then_some("display: none;").unwrap_or("");
            let opts = |list: Vec<Opt>| {
                list.into_iter()
                    .map(|o| view! { <option value=o.v selected=o.sel>{o.label}</option> })
                    .collect_view()
            };
            let notes = (!d.notes.is_empty()).then(|| {
                let li = d
                    .notes
                    .into_iter()
                    .map(|n| view! { <li inner_html=n></li> })
                    .collect_view();
                view! { <ul class="mw-notes">{li}</ul> }
            });
            let warn = d
                .no_send
                .map(|w| view! { <div class="mw-warn" inner_html=w></div> });
            let k40 = d.k40.map(|b| {
                view! { <div class="mw-grid"><label>{t("mw.k40board")}<select id="mw-board">{opts(b)}</select></label></div> }
            });
            let flash = d.flash.map(|f| {
                view! { <button id="mw-flash" class="btn-secondary" inner_html=format!("⚡ {f}") on:click=move |_| { call("flash", &[]); }></button> }
            });
            let hint = RwSignal::new(d.write.as_ref().map(|w| w.hint.clone()).unwrap_or_default());
            let write = d.write.map(|w| {
                view! {
                    <label class="mw-write" title=w.title><input type="checkbox" id="mw-write" disabled=w.off/>" "<span inner_html=w.label></span></label>
                    <div class="dlg-hint" id="mw-write-hint">{move || hint.get()}</div>
                }
            });
            let verify = match &d.src {
                Some(sr) => format!(
                    "{} <a href=\"#\" class=\"mw-src\" data-url=\"{}\">{}</a>",
                    d.verify,
                    esc(&sr.url),
                    sr.label
                ),
                None => d.verify.clone(),
            };
            let on_verify = move |ev: leptos::ev::MouseEvent| {
                let Some(a) = ev
                    .target()
                    .and_then(|x| x.dyn_into::<web_sys::Element>().ok())
                    .and_then(|e| e.closest(".mw-src").ok().flatten())
                else {
                    return;
                };
                ev.prevent_default();
                call(
                    "src",
                    &[s(&a.get_attribute("data-url").unwrap_or_default())],
                );
            };
            view! {
                <div class="mw-head"><b>{d.name}</b><span class=format!("mw-sup mw-sup-{}", d.support) inner_html=d.sup_text></span></div>
                {notes}
                {warn}
                <div class="mw-grid">
                    <label>{t("mw.area")}<span class="mw-pair"><input type="number" id="mw-w" data-unit="mm" min="1" value=d.w/>" × "
                        <input type="number" id="mw-h" data-unit="mm" min="1" value=d.h/>" mm"</span></label>
                    <label class="mw-mill" style=hide_mill>{t("mw.zTravel")}<span class="mw-pair"><input type="number" id="mw-z" min="0" value=d.z/>" mm"</span></label>
                    <label>{t("mw.baud")}<select id="mw-baud">{opts(d.bauds)}</select></label>
                    <label class="mw-laser" style=hide_laser data-i18n-tip=d.s_max_tip.k data-tip=d.s_max_tip.v>{t("mw.sMax")}
                        <input type="number" id="mw-smax" min="1" value=d.s_max
                            on:input=move |ev| { if let Some(h) = call("hint", &[s(&event_target_value(&ev))]).as_string() { hint.set(h); } }/></label>
                    <label class="mw-laser mw-check" style=hide_laser data-i18n-tip=d.dyn_tip.k data-tip=d.dyn_tip.v>{t("mw.dynamic")}
                        <input type="checkbox" id="mw-dyn" checked=d.dyn_/></label>
                    <label>{t("mw.origin")}<select id="mw-origin">{opts(d.origins)}</select></label>
                </div>
                {k40}
                {flash}
                {write}
                <div class="dlg-hint" inner_html=verify on:click=on_verify></div>
            }
        };

        set_timeout(
            || {
                if let Some(el) = document()
                    .get_element_by_id("mw-search")
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = el.focus();
                }
            },
            std::time::Duration::ZERO,
        );
        let now = move || std::iter::once(model.get());
        view! {
            <div id="mw-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }>
                <div class="dlg-box mw-box" role="dialog">
                    <h3 inner_html=format!("🧭 {}", t(if welcome { "mw.welcomeTitle" } else { "mw.title" }))></h3>
                    <div class="mw-tabs" role="tablist">{tabs}</div>
                    <div class="dlg-hint" inner_html=t("mw.intro")></div>
                    <input type="search" id="mw-search" class="mw-search" placeholder=t("mw.search")
                        on:input=move |ev| { call("search", &[s(&event_target_value(&ev))]); }/>
                    <div class="mw-lists">
                        <div class="mw-list" id="mw-brands"><For each=now key=|(g, _)| *g children=brands/></div>
                        <div class="mw-list" id="mw-models"><For each=now key=|(g, _)| *g children=models/></div>
                    </div>
                    <div class="mw-detail" id="mw-detail"><For each=now key=|(g, _)| *g children=detail/></div>
                    <div class="dlg-buttons">
                        <button id="mw-apply" class="btn-primary" style="flex:1;" inner_html=format!("✔ {}", t("mw.apply"))
                            disabled=move || model.with(|(_, m)| m.apply_off) title=move || model.with(|(_, m)| m.apply_title.clone())
                            on:click=move |_| { call("apply", &[]); }></button>
                        <button id="mw-cancel" class="btn-secondary" inner_html=t("mw.cancel") on:click=move |_| { call("close", &[]); }></button>
                    </div>
                </div>
            </div>
        }
    })
}
