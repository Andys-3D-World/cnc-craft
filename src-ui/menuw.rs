//! MENÜS UND STARTSEITE ALS RUST-OBERFLÄCHE (Schalter „Rust“):
//! - Rechtsklick-Menü (`src/ui/contextMenu.ts`): eine Menü-Ebene; Öffnen, Platzieren, Tasten und die Befehle bleiben dort.
//! - Befehlssuche (`src/ui/commandPalette.ts`): die Trefferliste; Suchen, Pfeiltasten und Ausführen bleiben dort.
//! - Startseite (`src/ui/startPage.ts`): zuletzt benutzte Projekte; Öffnen, Prüfen und Entfernen bleiben dort.
//! Klicks melden die Teile über `host` (Funktionen des Fensters) mit der Nummer des Eintrags. Namen, Pfade und
//! Ebenen-Namen kommen nur als Text in die Oberfläche; Symbole sind eigene SVGs des Programms.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// host.<name>(args…) aufrufen (fehlt die Funktion, passiert nichts)
fn call(host: &StoredValue<JsValue, LocalStorage>, name: &str, args: &[JsValue]) {
    host.with_value(|h| {
        if let Some(f) = js_sys::Reflect::get(h, &name.into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = f.apply(
                &JsValue::NULL,
                &args.iter().cloned().collect::<js_sys::Array>(),
            );
        }
    });
}

fn parse<T: for<'a> Deserialize<'a>>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Farbe einer Laser-Ebene: nur #rgb … #rrggbbaa, sonst grau (wie im bisherigen Menü)
fn safe_color(c: &str) -> String {
    let ok = c.len() >= 4
        && c.len() <= 9
        && c.starts_with('#')
        && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
    if ok {
        c.to_string()
    } else {
        "#888".to_string()
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Entry {
    sep: bool,
    label: String,
    key: String,
    /// fertiges Symbol (SVG aus icons.ts)
    ico: String,
    swatch: Option<String>,
    disabled: bool,
    sub: bool,
}

/// Eine Menü-Ebene in `el` (.ctx-menu) zeichnen. host: enter(i), click(i) – i = Platz in der Liste (auch Trennlinien)
#[wasm_bindgen]
pub fn mount_ctx_menu(el: web_sys::HtmlElement, data: &str, host: JsValue) -> Result<(), JsValue> {
    let list: Vec<Entry> = parse(data)?;
    let host = StoredValue::new_local(host);
    dlg::mount_page(el, move || {
        list.into_iter()
            .enumerate()
            .map(|(i, e)| {
                if e.sep {
                    return view! { <div class="ctx-sep"></div> }.into_any();
                }
                let n = JsValue::from(i as u32);
                let n2 = n.clone();
                let cls = if e.sub { "ctx-item has-sub" } else { "ctx-item" };
                let ico = match e.swatch {
                    Some(c) => view! { <span class="ctx-ico"><span class="ctx-swatch" style:background=safe_color(&c)></span></span> }.into_any(),
                    None => view! { <span class="ctx-ico" inner_html=e.ico></span> }.into_any(),
                };
                let key = if e.sub { "▸".to_string() } else { e.key };
                view! {
                    <button type="button" class=cls role="menuitem" disabled=e.disabled
                        on:mouseenter=move |_| call(&host, "enter", &[n.clone()])
                        on:click=move |_| call(&host, "click", &[n2.clone()])>
                        {ico}<span class="ctx-label">{e.label}</span><span class="ctx-key">{key}</span>
                    </button>
                }
                .into_any()
            })
            .collect_view()
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Row {
    name: String,
    key: String,
}

/// Trefferliste der Befehlssuche in `el` (.cmdk-list). data: {rows: [{name, key}], none}; host: go(i), hover(i)
#[wasm_bindgen]
pub fn mount_cmdk_rows(el: web_sys::HtmlElement, data: &str, host: JsValue) -> Result<(), JsValue> {
    #[derive(Deserialize)]
    struct D {
        rows: Vec<Row>,
        none: String,
    }
    let d: D = parse(data)?;
    let host = StoredValue::new_local(host);
    dlg::mount_page(el, move || {
        if d.rows.is_empty() {
            return view! { <div class="cmdk-none">{d.none}</div> }.into_any();
        }
        d.rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                let n = JsValue::from(i as u32);
                let n2 = n.clone();
                let key = (!r.key.is_empty()).then(|| view! { <kbd>{r.key}</kbd> });
                view! {
                    <button type="button" class="cmdk-row"
                        on:click=move |_| call(&host, "go", &[n.clone()])
                        on:mousemove=move |_| call(&host, "hover", &[n2.clone()])>
                        <span>{r.name}</span>{key}
                    </button>
                }
            })
            .collect_view()
            .into_any()
    });
    Ok(())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Card {
    name: String,
    /// Datum oder „nicht mehr da“ (schon übersetzt)
    sub: String,
    folder: String,
    path: String,
    exists: bool,
    /// Vorschaubild (nur data:image/jpeg|png;base64, prüft das Fenster)
    thumb: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Start {
    title: String,
    new_text: String,
    open: String,
    at_start: String,
    remove: String,
    empty: String,
    on: bool,
    cards: Vec<Card>,
}

fn thumb_ok(s: &str) -> bool {
    let rest = s
        .strip_prefix("data:image/jpeg;base64,")
        .or_else(|| s.strip_prefix("data:image/png;base64,"));
    rest.is_some_and(|r| {
        !r.is_empty()
            && r.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=')
    })
}

/// Startseite in `el` (#start-overlay) zeichnen. host: newClick(), openDlg(), toggle(on), open(i), del(i)
#[wasm_bindgen]
pub fn mount_start_page(
    el: web_sys::HtmlElement,
    data: &str,
    host: JsValue,
) -> Result<(), JsValue> {
    let s: Start = parse(data)?;
    let host = StoredValue::new_local(host);
    dlg::mount_page(el, move || {
        let empty = if s.cards.is_empty() {
            s.empty
        } else {
            String::new()
        };
        let remove = s.remove;
        let cards = s
            .cards
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                let n = JsValue::from(i as u32);
                let n2 = n.clone();
                let cls = if c.exists { "start-card" } else { "start-card gone" };
                let img = thumb_ok(&c.thumb).then(|| view! { <img src=c.thumb alt=""/> });
                view! {
                    <div class=cls>
                        <button type="button" class="start-open" disabled=!c.exists title=c.path
                            on:click=move |_| call(&host, "open", &[n.clone()])>
                            <div class="start-img">{img}</div><b>{c.name}</b><span>{c.sub}</span><small>{c.folder}</small>
                        </button>
                        <button type="button" class="start-del" title=remove.clone() aria-label=remove.clone()
                            on:click=move |_| call(&host, "del", &[n2.clone()])>"✕"</button>
                    </div>
                }
            })
            .collect_view();
        view! {
            <div class="dlg-box" role="dialog" style="width:min(820px, calc(100vw - 32px));">
                <h3>"📁 "<span>{s.title}</span></h3>
                <div class="start-grid">{cards}</div>
                <div class="dlg-hint start-empty">{empty}</div>
                <div class="dlg-buttons">
                    <button type="button" class="btn-primary" data-act="new" on:click=move |_| call(&host, "newClick", &[])>{s.new_text}</button>
                    <button type="button" class="btn-secondary" data-act="open" on:click=move |_| call(&host, "openDlg", &[])>{s.open}</button>
                    <label class="eng-ck" style="margin-left:auto;">
                        <input type="checkbox" class="start-on" prop:checked=s.on
                            on:change=move |ev| call(&host, "toggle", &[JsValue::from(event_target_checked(&ev))])/>
                        " "<span>{s.at_start}</span>
                    </label>
                </div>
            </div>
        }
    });
    Ok(())
}
