//! SEITE „BOARD FLASHEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“, `src/ui/flashPage.ts`):
//! Rust zeichnet nur die Seite mit denselben ids wie bisher. Board-Wahl, Datei prüfen, Sicherung, das Flashen selbst
//! (Rust `flash.rs`), die Fortschrittsanzeige und alle Klicks bleiben im Fenster. Datei-, Port- und Board-Namen und
//! Meldungen kommen nur als Text in die Oberfläche; die Anleitungen (Programm-Texte mit <b>, <br>, Links) als HTML.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Cls {
    cls: String,
    text: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Compare {
    now: String,
    name: String,
    /// „ (Datum) · zuletzt gesehen …“ (leer = nichts)
    rest: String,
    items: Vec<Cls>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileV {
    chip: String,
    kind_text: String,
    size: String,
    flash: String,
    /// nur bei .zip
    parts: Option<String>,
    /// nur bei .bin/.elf
    offset: Option<String>,
    version: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Guide {
    title: String,
    howto: String,
    /// [Adresse, Text] (leer = kein Knopf)
    open: Option<(String, String)>,
    after_t: String,
    after: String,
    /// nur grblHAL: Weboberfläche
    web_t: Option<String>,
    web: String,
    webui: Option<(String, String)>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Res {
    ok: bool,
    head: String,
    after: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Page {
    /// Übersetzungen (T()/tip()-Schlüssel und Feldnamen)
    tx: HashMap<String, String>,
    busy: bool,
    boards: Vec<(String, String, bool)>,
    /// "manual" | "accepts" | "none"
    note_kind: String,
    note_text: String,
    note_title: String,
    note_guide: String,
    compare: Option<Compare>,
    pick_dis: bool,
    file_name: String,
    bundled: bool,
    file: Option<FileV>,
    blocks: Vec<String>,
    warns: Vec<String>,
    orig: Option<Guide>,
    hal: Option<Guide>,
    links: Vec<(String, String)>,
    ports: Vec<(String, String, bool)>,
    /// None = keine Baud-Auswahl (AVR)
    bauds: Option<Vec<(String, bool)>>,
    jtag: bool,
    will_disc: bool,
    backup_text: String,
    restore: bool,
    risk_on: bool,
    risk_dis: bool,
    can_flash: bool,
    pct: String,
    stage: String,
    result: Option<Res>,
}

/// Seite in #flash-page zeichnen
#[wasm_bindgen]
pub fn mount_flash_page(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let d: Page = parse(data)?;
    dlg::mount_page(el, move || {
        let tx = StoredValue::new(d.tx);
        let t =
            move |k: &str| tx.with_value(|m| m.get(k).cloned().unwrap_or_else(|| k.to_string()));
        // wie T(key) / tip(key) im Fenster
        let ts = move |k: &'static str| view! { <span data-i18n=k>{t(k)}</span> };
        let busy = d.busy;

        // ---- 1 · Board
        let boards = d
            .boards
            .into_iter()
            .map(|(id, l, s)| view! { <option value=id selected=s>{l}</option> })
            .collect_view();
        let note = match d.note_kind.as_str() {
            "manual" => view! {
                <div class="sp-warn">{format!("⚠ {}", d.note_text)}</div>
                <details class="fl-help fl-hal" open><summary>{format!("🛠️ {}", d.note_title)}</summary><div inner_html=d.note_guide></div></details>
            }
            .into_any(),
            "accepts" => view! { <div class="tool-scope">{d.note_text}</div> }.into_any(),
            _ => view! { <div class="sp-warn">{format!("⚠ {}", d.note_text)}</div> }.into_any(),
        };
        let compare = d.compare.map(|c| {
            let items = c
                .items
                .into_iter()
                .map(|i| view! { <div class=i.cls>{i.text}</div> })
                .collect_view();
            view! { <div class="fl-board">{format!("{}: ", c.now)}<b>{c.name}</b>{c.rest}</div>{items} }
        });

        // ---- 2 · Datei
        let bundled = d.bundled.then(|| {
            view! {
                <div class="fl-row">
                    <button id="fl-bundled" class="btn-secondary btn-compact" disabled=busy data-i18n-tip="fl.bundledTip" data-tip=t("fl.bundledTip")>"📦 "{ts("fl.bundled")}</button>
                </div>
            }
        });
        let row = move |label: &'static str, v: String, wide: bool| {
            view! { <div class=wide.then_some("fl-wide")><span>{t(label)}</span><b>{v}</b></div> }
        };
        let file = d.file.map(|f| {
            let zip = f.parts.map(|p| view! { {row("fl.info.flash", f.flash.clone(), false)}{row("fl.info.parts", p, true)} });
            let off = f.offset.map(|o| {
                view! {
                    <div><span>{t("fl.info.offset")}</span><b><input id="fl-offset" class="sp-input" value=o data-i18n-tip="fl.offsetTip" data-tip=t("fl.offsetTip")/></b></div>
                    {row("fl.info.flash", f.flash.clone(), false)}
                }
            });
            let ver = (!f.version.is_empty()).then(|| row("fl.info.version", f.version, true));
            view! {
                <div class="fl-info">
                    {row("fl.info.chip", f.chip, false)}
                    {row("fl.info.type", f.kind_text, false)}
                    {row("fl.info.size", f.size, false)}
                    {zip}{off}{ver}
                </div>
            }
        });
        let blocks = d
            .blocks
            .into_iter()
            .map(|w| view! { <div class="fl-block">{format!("⛔ {w}")}</div> })
            .collect_view();
        let warns = d
            .warns
            .into_iter()
            .map(|w| view! { <div class="sp-warn">{format!("⚠ {w}")}</div> })
            .collect_view();
        let guide = |icon: &'static str, g: Guide| {
            let open = g.open.map(|(u, l)| view! { <button class="btn-secondary btn-compact" data-url=u>{format!("🌐 {l}")}</button> });
            let web = g.web_t.map(|wt| {
                let ui = g.webui.map(|(u, l)| view! { <button class="btn-secondary btn-compact" data-url=u>{format!("⬇ {l}")}</button> });
                view! { <h4 class="fl-hal-h">{wt}</h4><div inner_html=g.web></div>{ui} }
            });
            view! {
                <details class="fl-help fl-hal"><summary>{format!("{icon} {}", g.title)}</summary>
                    <div inner_html=g.howto></div>
                    {open}
                    <h4 class="fl-hal-h">{g.after_t}</h4>
                    <div inner_html=g.after></div>
                    {web}
                </details>
            }
        };
        let orig = d.orig.map(|g| guide("🏭", g));
        let hal = d.hal.map(|g| guide("🧩", g));
        let links = (!d.links.is_empty()).then(|| {
            let n = d.links.len();
            let ls = d
                .links
                .into_iter()
                .enumerate()
                .map(|(i, (u, l))| {
                    let sep = (i + 1 < n).then_some(" · ");
                    view! { <a href="#" data-url=u>{l}</a>{sep} }
                })
                .collect_view();
            view! { <div class="fl-links">{format!("{} ", t("fl.where"))}{ls}</div> }
        });

        // ---- 3 · Anschluss
        let ports = if d.ports.is_empty() {
            view! { <option value="">{t("m.noPorts")}</option> }.into_any()
        } else {
            d.ports
                .into_iter()
                .map(|(v, l, s)| view! { <option value=v selected=s>{l}</option> })
                .collect_view()
                .into_any()
        };
        let bauds = d.bauds.map(|list| {
            let o = list
                .into_iter()
                .map(|(b, s)| view! { <option selected=s>{b}</option> })
                .collect_view();
            view! { <select id="fl-baud" data-i18n-tip="fl.baudTip" data-tip=t("fl.baudTip") disabled=busy>{o}</select> }
        });
        let jtag = d
            .jtag
            .then(|| view! { <div class="tool-scope">{t("fl.usbJtag")}</div> });
        let disc = d
            .will_disc
            .then(|| view! { <div class="tool-scope">{t("fl.willDisconnect")}</div> });

        // ---- 4 · Sicherung
        let restore = d.restore.then(|| {
            view! { <button id="fl-restore" class="btn-secondary btn-compact" disabled=busy data-i18n-tip="fl.restoreTip" data-tip=t("fl.restoreTip")>"↩ "{ts("fl.restore")}</button> }
        });

        // ---- 5 · Flashen
        let cancel = busy.then(|| view! { <button id="fl-cancel" class="btn-secondary">"✕ "{ts("dlg.cancel")}</button> });
        let result = d.result.map(|r| {
            if r.ok {
                view! { <div class="fl-ok">{format!("✔ {}", r.head)}</div><div class="tool-scope">{r.after}</div> }.into_any()
            } else {
                view! { <div class="fl-err">{format!("✕ {}", r.head)}</div> }.into_any()
            }
        });

        view! {
            <h2>"⚡ "{ts("fl.title")}</h2>
            <p class="panel-desc">{ts("fl.desc")}</p>

            <section class="sp-card">
                <h3>"1 · "{ts("fl.step.board")}</h3>
                <div class="fl-row">
                    <select id="fl-board" disabled=busy>
                        <option value="">{t("fl.board.choose")}</option>
                        {boards}
                    </select>
                </div>
                {note}
                {compare}
            </section>

            <section class="sp-card">
                <h3>"2 · "{ts("fl.step.file")}</h3>
                <div class="fl-row">
                    <button id="fl-pick" class="btn-secondary" disabled=d.pick_dis>"📂 "{ts("fl.pick")}</button>
                    <span class="fl-file">{d.file_name}</span>
                </div>
                {bundled}
                {file}
                {blocks}
                {warns}
                {orig}
                {hal}
                {links}
            </section>

            <section class="sp-card">
                <h3>"3 · "{ts("fl.step.port")}</h3>
                <div class="fl-row">
                    <select id="fl-port" disabled=busy>{ports}</select>
                    <button id="fl-scan" class="btn-secondary btn-icon" data-i18n-tip="m.scanTip" data-tip=t("m.scanTip") disabled=busy>"🔍"</button>
                    {bauds}
                </div>
                {jtag}
                {disc}
            </section>

            <section class="sp-card">
                <h3>"4 · "{ts("fl.step.backup")}</h3>
                <label class="fl-row" style="cursor:pointer;"><input type="checkbox" id="fl-backup" checked disabled=busy/>{format!(" {}", t("fl.backupBefore"))}</label>
                <div class="tool-scope">{d.backup_text}</div>
                {restore}
            </section>

            <section class="sp-card">
                <h3>"5 · "{ts("fl.step.flash")}</h3>
                <div class="fl-risk">
                    <label><input type="checkbox" id="fl-risk" checked=d.risk_on disabled=d.risk_dis/>
                    <span>{t("fl.risk")}</span></label>
                    <div class="tool-scope">{t("fl.riskHw")}</div>
                </div>
                <div class="fl-row">
                    <button id="fl-go" class="btn-primary" disabled=!d.can_flash>"⚡ "{ts("fl.go")}</button>
                    {cancel}
                </div>
                <div class="fl-progress"><div id="fl-bar" style=format!("width:{}%", d.pct)></div></div>
                <div id="fl-stage" class="fl-stage">{d.stage}</div>
                {result}
                <details class="fl-help"><summary>{t("fl.helpTitle")}</summary><div inner_html=t("fl.help")></div></details>
            </section>
        }
    });
    Ok(())
}
