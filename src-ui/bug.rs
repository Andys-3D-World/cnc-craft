//! FEHLER MELDEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/ui/bugReportDialog.ts` (Kennungen, Klassen):
//! Titel, Bereich, wie schlimm, was passiert ist, Schritte, Erwartung; zum Abwählen System, Maschine, Konsole; Vorschau.
//! Den Bericht bauen, bereinigen, kopieren und auf GitHub öffnen macht das Fenster (host, bugReport.ts) – Rust zeichnet,
//! liest die Felder und zeigt Meldungen. Werte von Board/System kommen nur als Text in die Oberfläche.
use crate::dlg::{self, Texts};
use leptos::html::Input;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Init {
    areas: Vec<String>,
    sevs: Vec<String>,
    /// Konsolenzeilen im Bericht
    n: usize,
    /// „(Version · System)“
    sys: String,
    /// „(Maschine …)“ oder leer
    mach: String,
}

/// Meldung vom Fenster: Text zeigen, Feld rot markieren, Fenster zu
#[derive(Deserialize, Default)]
struct Tell {
    say: Option<String>,
    invalid: Option<String>,
    #[serde(default)]
    close: bool,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}

fn el(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}
fn text(id: &str) -> String {
    let Some(e) = el(id) else { return String::new() };
    if let Some(i) = e.dyn_ref::<web_sys::HtmlInputElement>() {
        return i.value();
    }
    if let Some(a) = e.dyn_ref::<web_sys::HtmlTextAreaElement>() {
        return a.value();
    }
    e.dyn_ref::<web_sys::HtmlSelectElement>().map(|s| s.value()).unwrap_or_default()
}
fn on(id: &str) -> bool {
    el(id)
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|i| i.checked())
        .unwrap_or(false)
}

/// alle Felder als JSON (wie report() im bisherigen Fenster)
fn raw() -> String {
    serde_json::json!({
        "title": text("bug-title"), "what": text("bug-what"), "steps": text("bug-steps"), "expected": text("bug-expected"),
        "area": text("bug-area"), "sev": text("bug-sev"), "sys": on("bug-sys"), "mach": on("bug-mach"), "con": on("bug-con"),
    })
    .to_string()
}

/// Fenster öffnen. host: bind(cb) (cb bekommt {say, invalid, close}), preview(raw) -> Markdown, copy(raw), open(raw)
#[wasm_bindgen]
pub fn open_bug_report(texts: &str, init: &str, host: JsValue) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, arg: &str| -> JsValue {
        host.with_value(|h| js_fn(h, name).and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_str(arg)).ok()))
            .unwrap_or(JsValue::UNDEFINED)
    };

    let status = RwSignal::new(None::<String>);
    let invalid = RwSignal::new(Vec::<String>::new());
    let pre = RwSignal::new(String::new());
    let mach_off = RwSignal::new(false);
    let title_in = NodeRef::<Input>::new();

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some(s) = m.say {
            let _ = status.try_set(Some(s));
        }
        if let Some(id) = m.invalid {
            let _ = invalid.try_update(|v| {
                if !v.contains(&id) {
                    v.push(id)
                }
            });
        }
        if m.close {
            dlg::close();
        }
    });
    host.with_value(|h| js_fn(h, "bind").map(|f| f.call1(&JsValue::NULL, &cb.into_js_value())));

    // wie refresh(): Maschine nur mit System, Vorschau neu
    let refresh = move || {
        mach_off.set(!on("bug-sys"));
        pre.set(call("preview", &raw()).as_string().unwrap_or_default());
    };
    let bad = move |id: &'static str| move || invalid.with(|v| v.iter().any(|x| x == id));
    let opts = move |list: &[String], key: &'static str| {
        let items = list
            .iter()
            .enumerate()
            .map(|(i, v)| view! { <option value=v.clone()>{t(&format!("{key}.{i}"))}</option> })
            .collect_view();
        view! { <option value="">{t("bug.choose")}</option>{items} }
    };
    let n = init.n;
    let con_label = tx.tv("bug.console", &[("n", n.to_string())]);

    dlg::open(move || {
        // Titel bekommt den Fokus (wie bisher)
        Effect::new(move |_| {
            if let Some(i) = title_in.get() {
                let _ = i.focus();
            }
        });
        view! {
            <div id="bug-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }
                on:input=move |ev| {
                    // Tippen nimmt die rote Markierung von diesem Feld
                    let id = ev.target().and_then(|e| e.dyn_into::<web_sys::Element>().ok()).map(|e| e.id()).unwrap_or_default();
                    invalid.update(|v| v.retain(|x| *x != id));
                    refresh();
                }
                on:change=move |_| refresh()>
                <div class="dlg-box bug-box" role="dialog">
                    <h3>{format!("🐞 {}", t("bug.title"))}</h3>
                    <div class="dlg-hint">{t("bug.intro")}</div>
                    <label class="bug-field">{t("bug.f.title")}<input type="text" id="bug-title" maxlength="200" placeholder=t("bug.ph.title")
                        node_ref=title_in class:dlg-invalid=bad("bug-title")/></label>
                    <div class="bug-two">
                        <label class="bug-field">{t("bug.f.area")}<select id="bug-area">{opts(&init.areas, "bug.area")}</select></label>
                        <label class="bug-field">{t("bug.f.severity")}<select id="bug-sev">{opts(&init.sevs, "bug.sev")}</select></label>
                    </div>
                    <label class="bug-field">{t("bug.f.what")}<textarea id="bug-what" rows="3" placeholder=t("bug.ph.what") class:dlg-invalid=bad("bug-what")></textarea></label>
                    <label class="bug-field">{t("bug.f.steps")}<textarea id="bug-steps" rows="3" placeholder=t("bug.ph.steps")></textarea></label>
                    <label class="bug-field">{t("bug.f.expected")}<textarea id="bug-expected" rows="2"></textarea></label>
                    <div class="bug-section">
                        <div class="bug-sub">{t("bug.attach")}</div>
                        <label class="about-check"><input type="checkbox" id="bug-sys" checked/>{format!(" {} ", t("bug.sys"))}<span class="bug-val">{init.sys.clone()}</span></label>
                        <label class="about-check"><input type="checkbox" id="bug-mach" checked prop:disabled=move || mach_off.get()/>{format!(" {} ", t("bug.mach"))}<span class="bug-val">{init.mach.clone()}</span></label>
                        <label class="about-check"><input type="checkbox" id="bug-con" checked={n > 0} disabled={n == 0}/>{format!(" {}", con_label.clone())}</label>
                        <details class="bug-prev"><summary>{t("bug.preview")}</summary><pre id="bug-pre" class="upd-notes">{move || pre.get()}</pre></details>
                        <div class="dlg-hint">{format!("🔒 {}", t("bug.privacy"))}</div>
                    </div>
                    <div class="dlg-hint">{t("bug.github")}</div>
                    <div id="bug-status" class="about-status" style="display:none;" style:display=move || if status.get().is_some() { "" } else { "none" }>
                        {move || status.get().unwrap_or_default()}</div>
                    <div class="dlg-buttons">
                        <button id="bug-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="bug-copy" class="btn-secondary" on:click=move |_| { call("copy", &raw()); }>{format!("📋 {}", t("bug.copy"))}</button>
                        <button id="bug-open" class="btn-primary" style="flex:1;" on:click=move |_| { call("open", &raw()); }>{format!("🌐 {}", t("bug.open"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    refresh();
    Ok(())
}
