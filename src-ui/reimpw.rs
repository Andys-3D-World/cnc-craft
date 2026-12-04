//! „ZEICHNUNG NEU EINLESEN“ ALS RUST-OBERFLÄCHE (Schalter „Rust“): Inhalt des schwebenden Fensters wie in
//! `src/ui/reimportPanel.ts` (Bausteine: Kopf, Einheit, Zusammenfassung, Plätze, unklare Formen, Liste, Hinweise).
//! Abgleichen, Auswählen und Übernehmen bleiben im Fenster; es hört selbst auf Klicks und Änderungen (data-*).
//! Datei-, Ebenen- und Bettnamen kommen nur als Text in die Oberfläche.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::prelude::*;

const LINK_CSS: &str = "background:none;border:none;padding:0;color:inherit;font:inherit;text-align:left;cursor:pointer;";

#[derive(Deserialize)]
struct SumRow {
    kind: String,
    on: bool,
    col: String,
    label: String,
    n: u32,
}
#[derive(Deserialize)]
struct Line {
    col: String,
    label: String,
    n: u32,
}
#[derive(Deserialize)]
struct Place {
    on: bool,
    label: String,
    what: String,
}
#[derive(Deserialize)]
struct Opt {
    v: String,
    label: String,
    sel: bool,
}
#[derive(Deserialize)]
struct Unc {
    id: i64,
    label: String,
    conflict: String,
    leave: String,
    opts: Vec<Opt>,
}
#[derive(Deserialize)]
struct Row {
    id: i64,
    edited: bool,
    on: bool,
    dis: bool,
    col: String,
    hot: bool,
    name: String,
    more: String,
}

#[derive(Deserialize)]
#[serde(tag = "k", rename_all = "camelCase")]
enum Block {
    Head {
        name: String,
        other: String,
    },
    Unit {
        warn: String,
        sel: String,
        before: String,
        file: String,
    },
    Different {
        text: String,
        btn: String,
    },
    Sum {
        rows: Vec<SumRow>,
        lines: Vec<Line>,
    },
    Note {
        text: String,
    },
    Warn {
        text: String,
    },
    Places {
        open: bool,
        title: String,
        rows: Vec<Place>,
    },
    Unclear {
        col: String,
        hint: String,
        rows: Vec<Unc>,
    },
    OpenNew {
        on: bool,
        text: String,
    },
    List {
        rows: Vec<Row>,
        more: String,
    },
}

fn chip(col: &str) -> impl IntoView {
    let style = format!(
        "display:inline-block;width:10px;height:10px;border-radius:3px;background:{col};flex:none;"
    );
    view! { <span style=style></span> }
}
fn warn(s: String) -> impl IntoView {
    view! { <div style="color:var(--lt-amber, #ffb454);">{format!("⚠ {s}")}</div> }
}
fn note(s: String) -> impl IntoView {
    view! { <div style="color:var(--text-muted);">{s}</div> }
}

fn block(b: Block) -> AnyView {
    match b {
        Block::Head { name, other } => view! {
            <div><b>{name}</b>{(!other.is_empty()).then(|| view! { <br/>{other} })}</div>
        }
        .into_any(),
        Block::Unit { warn: w, sel, before, file } => view! {
            {warn(w)}
            <select data-unit="1" style="width:100%;">
                <option value="before" selected=sel == "before">{before}</option>
                <option value="file" selected=sel == "file">{file}</option>
            </select>
        }
        .into_any(),
        Block::Different { text, btn } => view! {
            <div style="border:1px solid var(--lt-amber, #ffb454);border-radius:8px;padding:8px;display:flex;flex-direction:column;gap:7px;">
                <div>{format!("⚠ {text}")}</div><button type="button" class="btn-secondary" data-new="1">{btn}</button>
            </div>
        }
        .into_any(),
        Block::Sum { rows, lines } => {
            let rows = rows
                .into_iter()
                .map(|r| {
                    view! {
                        <label style="display:flex;gap:7px;align-items:center;"><input type="checkbox" data-kind=r.kind checked=r.on/>
                            {chip(&r.col)}<span style="flex:1;">{r.label}</span><b>{r.n}</b></label>
                    }
                })
                .collect_view();
            let lines = lines
                .into_iter()
                .map(|l| {
                    view! {
                        <div style="display:flex;gap:7px;align-items:center;padding-left:21px;">{chip(&l.col)}<span style="flex:1;">{l.label}</span><b>{l.n}</b></div>
                    }
                })
                .collect_view();
            view! { <div style="display:flex;flex-direction:column;gap:4px;">{rows}{lines}</div> }.into_any()
        }
        Block::Note { text } => note(text).into_any(),
        Block::Warn { text } => warn(text).into_any(),
        Block::Places { open, title, rows } => {
            let rows = rows
                .into_iter()
                .enumerate()
                .map(|(i, r)| {
                    view! {
                        <div style="display:flex;gap:6px;align-items:center;"><input type="checkbox" data-cluster=i.to_string() checked=r.on/>
                            <button type="button" data-cshow=i.to_string() style=format!("{LINK_CSS}flex:1;text-decoration:underline;")>{r.label}</button>
                            <span style="color:var(--text-muted);">{r.what}</span></div>
                    }
                })
                .collect_view();
            view! {
                <details open=open><summary style="cursor:pointer;">{title}</summary>
                    <div style="display:flex;flex-direction:column;gap:3px;max-height:130px;overflow:auto;margin-top:4px;">{rows}</div></details>
            }
            .into_any()
        }
        Block::Unclear { col, hint, rows } => {
            let rows = rows
                .into_iter()
                .map(|r| {
                    let id = r.id.to_string();
                    let opts = r
                        .opts
                        .into_iter()
                        .map(|o| view! { <option value=o.v selected=o.sel>{o.label}</option> })
                        .collect_view();
                    view! {
                        <div><button type="button" data-show=id.clone() style=format!("{LINK_CSS}text-decoration:underline;")>{r.label}</button>
                            {(!r.conflict.is_empty()).then(|| view! { " "<span style="color:var(--text-muted);">{r.conflict}</span> })}
                            <select data-item=id style="width:100%;"><option value="">{r.leave}</option>{opts}</select></div>
                    }
                })
                .collect_view();
            let style = format!("border-left:3px solid {col};padding-left:8px;display:flex;flex-direction:column;gap:5px;max-height:200px;overflow:auto;");
            view! { <div style=style><div>{hint}</div>{rows}</div> }.into_any()
        }
        Block::OpenNew { on, text } => view! {
            <label style="display:flex;gap:7px;align-items:center;"><input type="checkbox" data-open="1" checked=on/><span>{text}</span></label>
        }
        .into_any(),
        Block::List { rows, more } => {
            let rows = rows
                .into_iter()
                .map(|r| {
                    let id = r.id.to_string();
                    let bx = if r.edited {
                        view! { <span style="width:13px;flex:none;"></span> }.into_any()
                    } else {
                        view! { <input type="checkbox" data-one=id.clone() style="flex:none;margin:2px 0 0;" checked=r.on disabled=r.dis/> }.into_any()
                    };
                    let style = format!("{LINK_CSS}display:flex;gap:7px;align-items:baseline;{}", if r.hot { "font-weight:700;" } else { "" });
                    let more = (!r.more.is_empty()).then(|| view! { <span style="color:var(--text-muted);">{format!(" – {}", r.more)}</span> });
                    view! {
                        <div style="display:flex;gap:6px;align-items:flex-start;">{bx}
                            <button type="button" data-show=id style=style>{chip(&r.col)}<span>{r.name}{more}</span></button></div>
                    }
                })
                .collect_view();
            let more = (!more.is_empty()).then(|| note(more));
            view! {
                <div style="max-height:180px;overflow:auto;display:flex;flex-direction:column;gap:2px;border:1px solid var(--border-color);border-radius:8px;padding:5px 7px;">{rows}{more}</div>
            }
            .into_any()
        }
    }
}

/// Inhalt des Fensters (nur der leere Kasten, die Bausteine kommen über mount_reimport)
pub fn body() -> impl IntoView {
    view! { <div id="ri-body" style="display:flex;flex-direction:column;gap:9px;font-size:0.82rem;"></div> }
}

/// Bausteine in #ri-body zeichnen (Liste wie `blocks()` im Fenster)
#[wasm_bindgen]
pub fn mount_reimport(el: web_sys::HtmlElement, data: &str) -> Result<(), JsValue> {
    let list: Vec<Block> =
        serde_json::from_str(data).map_err(|e| JsValue::from_str(&e.to_string()))?;
    dlg::mount_page(el, move || list.into_iter().map(block).collect_view());
    Ok(())
}
