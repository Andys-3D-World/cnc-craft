//! KLEINE TEILE ALS RUST-OBERFLÄCHE (Schalter „Rust“):
//! - Reiter „Bibliothek“ (`libraryTab.ts`): Umschalter, Hinweis „andere Bibliothek“, Knopfleiste
//! - eigene Vorlagen (Ablauf jetzt in presetsh.rs)
//! - Unterstützen (`supportTip.ts`): kleines Fenster unter ❤️ und Hinweis nach einem Meilenstein
//! - Sprachauswahl (`languageMenu.ts`)
//! Klicks, Speichern und Links bleiben in den Fenstern (über ids, Klassen und data-*). Namen (Vorlagen, Ebenen,
//! Sprachen aus eigenen Sprachpaketen) kommen nur als Text in die Oberfläche; Symbole sind Programm-SVGs.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

// ---------------------------------------------------------------- Bibliothek

#[derive(Deserialize, Default)]
#[serde(default)]
struct SwBtn {
    kind: String,
    tip: String,
    /// Symbol + Name der Maschinenart
    text: String,
}

/// Umschalter der Bibliotheken in #lib-switch (aktiv/grüner Punkt setzt danach das Fenster)
#[wasm_bindgen]
pub fn mount_lib_switch(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<SwBtn> = parse(data)?;
    dlg::mount_page(el, move || {
        list.into_iter()
            .map(|b| view! { <button type="button" role="tab" data-kind=b.kind data-tip=b.tip>{b.text}</button> })
            .collect_view()
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Note {
    note: String,
    apply: String,
}

/// Hinweis „andere Bibliothek als die Maschine“ in #lib-mode-note
#[wasm_bindgen]
pub fn mount_lib_note(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Note = parse(data)?;
    dlg::mount_page(el, move || {
        view! {
            <span>{d.note}</span>
            <button type="button" class="btn-secondary" id="lib-sw-apply">{d.apply}</button>
        }
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Bar {
    /// Bibliotheken (Kennungen)
    kinds: Vec<String>,
    /// je Bibliothek: „Exportieren …“ / „Importieren …“
    export: Vec<String>,
    import: Vec<String>,
    backup: String,
    backup_tip: String,
    restore: String,
    restore_tip: String,
    sync: String,
}

/// Knopfleiste in #lib-bar (Hinweise je Bibliothek setzt danach das Fenster)
#[wasm_bindgen]
pub fn mount_lib_bar(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Bar = parse(data)?;
    dlg::mount_page(el, move || {
        let per = |texts: Vec<String>| {
            d.kinds
                .iter()
                .zip(texts)
                .map(|(k, s)| view! { <span data-lib=k.clone()>{s}</span> })
                .collect_view()
        };
        let (ex, im) = (per(d.export), per(d.import));
        view! {
            <div class="lib-bar-group">
                <button id="lib-export" class="btn-secondary" data-tip-kind="lib.io.exportTip.">"⬇ "{ex}</button>
                <button id="lib-import" class="btn-secondary" data-tip-kind="lib.io.importTip.">"⬆ "{im}</button>
            </div>
            <div class="lib-bar-group">
                <button id="lib-backup" class="btn-secondary" data-tip=d.backup_tip>{format!("🗄 {}", d.backup)}</button>
                <button id="lib-restore" class="btn-secondary" data-tip=d.restore_tip>{format!("♻ {}", d.restore)}</button>
            </div>
            <div class="lib-bar-group">
                <button id="lib-sync" class="btn-secondary">{format!("🔄 {}", d.sync)}</button>
            </div>
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- eigene Vorlagen

#[derive(Deserialize, Default)]
#[serde(default)]
struct Own {
    id: String,
    label: String,
    info: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct OwnSec {
    title: String,
    /// Ebenen/Schnitte zum Speichern [id, Name]
    src: Vec<(String, String)>,
    save: String,
    save_tip: String,
    add: String,
    del_tip: String,
    empty: String,
    own: Vec<Own>,
}

/// Abschnitt „Eigene Vorlagen“ (Klicks hört das Fenster am Abschnitt selbst)
#[wasm_bindgen]
pub fn mount_own_presets(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: OwnSec = parse(data)?;
    dlg::mount_page(el, move || {
        let none = d.src.is_empty();
        let src = d
            .src
            .into_iter()
            .map(|(id, n)| view! { <option value=id>{n}</option> })
            .collect_view();
        let rows = if d.own.is_empty() {
            view! { <div class="tool-scope own-empty">{d.empty}</div> }.into_any()
        } else {
            let (add, del_tip) = (d.add, d.del_tip);
            d.own
                .into_iter()
                .map(|p| {
                    let id2 = p.id.clone();
                    view! {
                        <div class="own-row">
                            <div style="flex:1;min-width:0;"><b>{p.label}</b><div class="tool-scope">{p.info}</div></div>
                            <button type="button" class="btn-secondary btn-compact" data-apply=p.id>{format!("＋ {add}")}</button>
                            <button type="button" class="btn-secondary btn-icon" data-del=id2 data-tip=del_tip.clone()>"🗑"</button>
                        </div>
                    }
                })
                .collect_view()
                .into_any()
        };
        view! {
            <div class="own-head">{format!("⭐ {}", d.title)}</div>
            <div class="own-save">
                <select class="prop-input own-src">{src}</select>
                <button type="button" class="btn-secondary btn-compact own-store" disabled=none data-tip=d.save_tip>{format!("💾 {}", d.save)}</button>
            </div>
            {rows}
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Unterstützen

#[derive(Deserialize, Default)]
#[serde(default)]
struct Pop {
    title: String,
    text: String,
    kofi: String,
    sponsors: String,
    free: String,
}

/// Kleines Fenster unter dem ❤️-Knopf in `el` (#support-pop)
#[wasm_bindgen]
pub fn mount_support_pop(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Pop = parse(data)?;
    dlg::mount_page(el, move || {
        view! {
            <b>{format!("❤️ {}", d.title)}</b>
            <div class="support-txt">{d.text}</div>
            <button type="button" class="btn-primary" data-url="kofi">{format!("☕ {}", d.kofi)}</button>
            <button type="button" class="btn-secondary" data-url="sponsors">{format!("💖 {}", d.sponsors)}</button>
            <div class="support-free">{d.free}</div>
        }
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Toast {
    close: String,
    title: String,
    text: String,
    kofi: String,
    never: String,
}

/// Hinweis nach einem Meilenstein in `el` (#support-toast)
#[wasm_bindgen]
pub fn mount_support_toast(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Toast = parse(data)?;
    dlg::mount_page(el, move || {
        view! {
            <button type="button" class="support-x" data-tip=d.close>"✕"</button>
            <div class="support-toast-title">{format!("🎉 {}", d.title)}</div>
            <div class="support-txt">{d.text}</div>
            <div class="support-toast-btns">
                <button type="button" class="btn-primary" data-act="kofi">{format!("☕ {}", d.kofi)}</button>
                <button type="button" class="btn-secondary" data-act="never">{d.never}</button>
            </div>
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Sprache

#[derive(Deserialize, Default)]
#[serde(default)]
struct Lang {
    code: String,
    label: String,
    sel: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct LangMenu {
    /// Programm-Symbol (SVG aus icons.ts)
    globe: String,
    tip: String,
    langs: Vec<Lang>,
    load_v: String,
    load: String,
    template_v: String,
    template: String,
}

/// Sprachauswahl in #language-menu (Wechseln, Laden und Vorlage bleiben im Fenster)
#[wasm_bindgen]
pub fn mount_lang_menu(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: LangMenu = parse(data)?;
    dlg::mount_page(el, move || {
        let langs = d
            .langs
            .into_iter()
            .map(|l| view! { <option value=l.code selected=l.sel>{l.label}</option> })
            .collect_view();
        view! {
            <span class="lang-ico" inner_html=d.globe></span>
            <select id="lang-select" data-tip=d.tip>
                {langs}
                <option disabled>"──────────"</option>
                <option value=d.load_v>{format!("➕ {}", d.load)}</option>
                <option value=d.template_v>{format!("⬇ {}", d.template)}</option>
            </select>
        }
    });
    Ok(())
}
