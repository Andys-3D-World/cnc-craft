//! FENSTER „INFO & UPDATES“ ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/aboutDialog.ts`
//! (Kennungen, Klassen): Version, Update-Suche mit Karte der neuen Version, Fehler melden, Unterstützung, Lizenzen,
//! Speicherort. Suchen, Herunterladen, Installieren und Lizenztexte laden macht das Fenster (host) – Rust zeichnet,
//! meldet Klicks und zeigt, was zurückkommt. Texte aus dem Netz (Release-Name, Änderungen) nur als Text.
use crate::dlg::{self, Texts};
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
struct AssetInfo {
    name: String,
    size: String,
}
#[derive(Deserialize, Clone)]
struct Card {
    title: String,
    beta: bool,
    date: String,
    body: String,
    manifest: bool,
    asset: Option<AssetInfo>,
    after: String,
}
#[derive(Deserialize)]
struct Line {
    show: bool,
    text: String,
}
#[derive(Deserialize, Default)]
struct Tell {
    status: Option<String>,
    /// Some(None) = Karte weg
    #[serde(default, deserialize_with = "some")]
    card: Option<Option<Card>>,
    #[serde(rename = "checkOff")]
    check_off: Option<bool>,
    prog: Option<Line>,
    #[serde(rename = "instOff")]
    inst_off: Option<bool>,
    after: Option<Line>,
    lic: Option<Line>,
}
fn some<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<Card>>, D::Error> {
    Option::<Card>::deserialize(d).map(Some)
}
#[derive(Deserialize)]
struct Init {
    ver: String,
    os: String,
    on: bool,
    auto: bool,
    betas: bool,
    repo: String,
    dir: String,
    store: String,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

/// Fenster schließen (das Fenster ruft es aus seinem close())
#[wasm_bindgen]
pub fn close_about() {
    dlg::close();
}

/// Fenster öffnen. host: bind(cb), start(), close(), check(), bug(), kofi(), lic(file), auto(on), betas(on), repo(),
/// install(), dl(), page(), skip()
#[wasm_bindgen]
pub fn open_about(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| -> JsValue {
        host.try_with_value(|h| {
            let Some(f) = js_fn(h, name) else { return JsValue::UNDEFINED };
            f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>())
                .unwrap_or(JsValue::UNDEFINED)
        })
        .unwrap_or(JsValue::UNDEFINED)
    };
    let status = RwSignal::new(String::new());
    let card = RwSignal::new((0u32, None::<Card>));
    let check_off = RwSignal::new(false);
    let prog = RwSignal::new((false, String::new()));
    let inst_off = RwSignal::new(false);
    let after = RwSignal::new((false, String::new()));
    let lic = RwSignal::new((false, String::new()));

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(x) = m.status {
            let _ = status.try_set(x);
        }
        if let Some(c) = m.card {
            // neue Karte: Fortschritt und Hinweis wie frisch gezeichnet
            let _ = prog.try_set((false, String::new()));
            let _ = inst_off.try_set(false);
            let _ = after.try_set((false, c.as_ref().map(|c| c.after.clone()).unwrap_or_default()));
            let _ = card.try_update(|(n, v)| {
                *n += 1;
                *v = c;
            });
        }
        if let Some(x) = m.check_off {
            let _ = check_off.try_set(x);
        }
        if let Some(x) = m.prog {
            let _ = prog.try_set((x.show, x.text));
        }
        if let Some(x) = m.inst_off {
            let _ = inst_off.try_set(x);
        }
        if let Some(x) = m.after {
            let _ = after.try_set((x.show, x.text));
        }
        if let Some(x) = m.lic {
            let _ = lic.try_set((x.show, x.text));
        }
    });
    call("bind", &[cb.into_js_value()]);

    let card_view = move |c: Card| {
        let install = c.manifest.then(|| {
            view! {
                <button id="upd-install" class="btn-primary" prop:disabled=move || inst_off.get() on:click=move |_| { call("install", &[]); }>{format!("⟳ {}", t("upd.install"))}</button>
                <div id="upd-progress" class="about-status" style:display=move || if prog.with(|p| p.0) { "" } else { "none" }
                    prop:textContent=move || prog.with(|p| p.1.clone())></div>
            }
        });
        let dl = match c.asset {
            Some(a) => view! {
                <button id="upd-dl" class=if c.manifest { "btn-secondary" } else { "btn-primary" } on:click=move |_| { call("dl", &[]); }>
                    {format!("⬇ {} ", t("upd.download"))}<small>{format!("{} · {}", a.name, a.size)}</small></button>
            }
            .into_any(),
            None => view! { <div class="about-status">{t("upd.noAsset")}</div> }.into_any(),
        };
        view! {
            <div class="upd-card">
                <div class="upd-title"><b>{c.title}</b>{c.beta.then(|| view! { " "<span class="about-beta">"Beta"</span> })}<span>{c.date}</span></div>
                {(!c.body.is_empty()).then(|| view! { <pre class="upd-notes">{c.body.clone()}</pre> })}
                {install}
                {dl}
                <div class="upd-btns">
                    <button id="upd-page" class="btn-secondary" on:click=move |_| { call("page", &[]); }>{format!("🌐 {}", t("upd.page"))}</button>
                    <button id="upd-skip" class="btn-secondary" on:click=move |_| { call("skip", &[]); }>{t("upd.skip")}</button>
                </div>
                <div id="upd-after" class="about-status" style:display=move || if after.with(|a| a.0) { "" } else { "none" }
                    prop:textContent=move || after.with(|a| a.1.clone())></div>
            </div>
        }
    };
    let Init {
        ver,
        os,
        on,
        auto,
        betas,
        repo,
        dir,
        store,
    } = init;
    // Liste (For) erst im Fenster anlegen: außerhalb fehlt Leptos der Besitzer
    let updates = move || {
        if on {
            view! {
            <label class="about-check"><input type="checkbox" id="upd-auto" checked=auto
                on:change=move |ev| { call("auto", &[JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t("upd.auto"))}</label>
            <label class="about-check"><input type="checkbox" id="upd-betas" checked=betas
                on:change=move |ev| { call("betas", &[JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {}", t("upd.betas"))}</label>
            <button id="upd-check" class="btn-primary" prop:disabled=move || check_off.get() on:click=move |_| { call("check", &[]); }>{format!("🔍 {}", t("upd.check"))}</button>
            <div id="upd-status" class="about-status" prop:textContent=move || status.get()></div>
            <div id="upd-result">
                <For each=move || { let (n, c) = card.get(); c.map(|c| (n, c)).into_iter().collect::<Vec<_>>() } key=|(n, _)| *n children=move |(_, c)| card_view(c)/>
            </div>
            <div class="about-repo">"GitHub: "<a href="#" id="upd-repo" on:click=move |ev| { ev.prevent_default(); call("repo", &[]); }>{repo}</a></div>
            <div class="about-status">{format!("🔒 {}", t("about.privacy"))}</div>
        }
        .into_any()
        } else {
            view! { <div class="about-status">{t("upd.disabled")}</div> }.into_any()
        }
    };
    let lic_btn = move |file: &'static str, key: &str| {
        view! { <button class="btn-secondary" data-lic=file on:click=move |_| { call("lic", &[JsValue::from_str(file)]); }>{t(key)}</button> }
    };
    let path = (!dir.is_empty()).then(|| view! { <div class="about-path" title=dir.clone()>{dir.clone()}</div> });

    dlg::open(move || {
        view! {
            <div id="about-dialog-overlay" class="dlg-overlay"
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { call("close", &[]); } }
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box about-box" role="dialog">
                    <div class="about-head">
                        <div class="about-logo">"🛠️"</div>
                        <div>
                            <h3>"CNC Craft"</h3>
                            <div class="about-ver">{format!("{ver} ")}<span class="about-beta">"Beta"</span></div>
                            <div class="about-sys">{os}</div>
                            <div class="about-sys">{t("about.license")}</div>
                            <div class="about-sys">{format!("© 2026 Andys 3D World · {}", t("about.noWarranty"))}</div>
                        </div>
                    </div>
                    <div class="about-section">
                        <h4>{format!("⬆ {}", t("upd.title"))}</h4>
                        {updates()}
                    </div>
                    <div class="about-section">
                        <h4>{format!("🐞 {}", t("bug.aboutTitle"))}</h4>
                        <div class="about-status">{t("bug.aboutText")}</div>
                        <button id="about-bug" class="btn-secondary" on:click=move |_| { call("bug", &[]); }>{format!("🐞 {}", t("bug.title"))}</button>
                    </div>
                    <div class="about-section about-support">
                        <h4>{format!("❤️ {}", t("about.support"))}</h4>
                        <div class="about-status">{t("about.supportText")}</div>
                        <button id="about-kofi" class="btn-secondary" on:click=move |_| { call("kofi", &[]); }>{format!("☕ {}", t("about.supportBtn"))}</button>
                    </div>
                    <div class="about-section">
                        <h4>{format!("📜 {}", t("about.licTitle"))}</h4>
                        <div class="about-status">{t("about.licText")}</div>
                        <div class="upd-btns">
                            {lic_btn("LICENSE.txt", "about.licGpl")}
                            {lic_btn("THIRD_PARTY_NOTICES.md", "about.licNotices")}
                            {lic_btn("THIRD_PARTY_LICENSES.txt", "about.licLibs")}
                        </div>
                        <pre id="about-lic" class="upd-notes about-lic" style:display=move || if lic.with(|l| l.0) { "" } else { "none" }
                            prop:textContent=move || lic.with(|l| l.1.clone())></pre>
                    </div>
                    <div class="about-section">
                        <h4>{format!("💾 {}", t("store.title"))}</h4>
                        <div class="about-status">{store}</div>
                        {path}
                    </div>
                    <div class="dlg-buttons"><button id="about-close" class="btn-secondary" style="flex:1;" on:click=move |_| { call("close", &[]); }>{t("upd.close")}</button></div>
                </div>
            </div>
        }
    })?;
    call("start", &[]);
    Ok(())
}
