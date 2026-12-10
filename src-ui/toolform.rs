//! BAUSTEINE FÜR SCHWEBENDE WERKZEUG-FENSTER ALS RUST-OBERFLÄCHE (Schalter „Rust“): zeichnet die Liste aus
//! `src/ui/toolPanel.ts` (Hinweis, Zahl, Auswahl, Haken, Knopf, Schieber, Gruppe, Leinwand, Passmarke, Textfeld,
//! Schrift-Platz). Das Fenster liest die Felder danach selbst über ihre Kennungen und rechnet dort. Texte nur als Text;
//! `icon` ist ein eigenes SVG des Programms.
use crate::toolpw::{CHECK_CSS, ROW_CSS};
use leptos::prelude::*;
use serde::Deserialize;

/// Eintrag einer Auswahl: [Wert, Text] oder [Wert, Text, gewählt]
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Opt {
    Three(String, String, bool),
    Two(String, String),
}

#[derive(Deserialize)]
#[serde(tag = "k", rename_all = "camelCase")]
pub enum Item {
    Hint {
        text: String,
        size: Option<String>,
    },
    WarnBox {
        text: String,
    },
    Num {
        label: String,
        id: String,
        value: Option<String>,
        min: Option<String>,
        max: Option<String>,
        step: String,
        unit: Option<String>,
        w: Option<String>,
        cls: Option<String>,
    },
    Select {
        label: String,
        id: String,
        w: String,
        cls: Option<String>,
        opts: Vec<Opt>,
    },
    Check {
        label: String,
        id: String,
        on: bool,
        tip: Option<String>,
        wrap: Option<String>,
    },
    Btn {
        id: String,
        text: String,
        cls: String,
        style: Option<String>,
        icon: Option<String>,
    },
    Range {
        id: String,
        min: String,
        max: String,
        step: String,
        value: String,
    },
    Group {
        id: Option<String>,
        style: String,
        items: Vec<Item>,
    },
    Canvas {
        id: String,
        w: String,
        h: String,
        style: String,
    },
    Mark {
        n: u32,
        title: String,
        sub: Option<String>,
        step: String,
        read: String,
    },
    Textarea {
        id: String,
        rows: String,
        style: String,
        ph: String,
        value: String,
    },
    Font {
        label: String,
        id: String,
    },
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn item(i: Item) -> AnyView {
    match i {
        Item::Hint { text, size } => {
            let style = format!("font-size:{};color:var(--text-muted);", size.as_deref().unwrap_or("0.8rem"));
            view! { <div style=style>{text}</div> }.into_any()
        }
        Item::WarnBox { text } => view! {
            <div style="font-size:0.8rem;padding:8px;border-radius:8px;border:1px solid var(--lt-amber,#ffb454);color:var(--lt-amber,#ffb454);">{text}</div>
        }
        .into_any(),
        Item::Num { label, id, value, min, max, step, unit, w, cls } => {
            let style = format!("width:{};", w.as_deref().unwrap_or("90px"));
            view! {
                <label style=ROW_CSS>{label}<input id=id type="number" data-unit=unit class=cls value=value min=min max=max step=step style=style/></label>
            }
            .into_any()
        }
        Item::Select { label, id, w, cls, opts } => {
            let style = format!("width:{w};");
            let opts = opts
                .into_iter()
                .map(|o| {
                    let (v, l, sel) = match o {
                        Opt::Three(v, l, s) => (v, l, s),
                        Opt::Two(v, l) => (v, l, false),
                    };
                    view! { <option value=v selected=sel>{l}</option> }
                })
                .collect_view();
            view! { <label style=ROW_CSS>{label}<select id=id class=cls style=style>{opts}</select></label> }.into_any()
        }
        Item::Check { label, id, on, tip, wrap } => {
            let text = match wrap.as_deref() {
                Some("b") => view! { " "<b>{label}</b> }.into_any(),
                Some("i") => view! { " "<i>{label}</i> }.into_any(),
                _ => format!(" {label}").into_any(),
            };
            view! { <label style=CHECK_CSS title=tip><input id=id type="checkbox" checked=on/>{text}</label> }.into_any()
        }
        Item::Btn { id, text, cls, style, icon } => {
            // Symbol (eigenes SVG) und maskierter Text
            let html = format!("{}{}", icon.unwrap_or_default(), esc(&text));
            view! { <button id=id type="button" class=cls style=style inner_html=html></button> }.into_any()
        }
        Item::Range { id, min, max, step, value } => {
            view! { <input id=id type="range" min=min max=max step=step value=value/> }.into_any()
        }
        Item::Group { id, style, items } => {
            let kids = items.into_iter().map(item).collect_view();
            view! { <div id=id style=style>{kids}</div> }.into_any()
        }
        Item::Canvas { id, w, h, style } => view! { <canvas id=id width=w height=h style=style></canvas> }.into_any(),
        Item::Mark { n, title, sub, step, read } => {
            let sub = sub.map(|s| view! { " "<span style="font-weight:400;color:var(--text-muted);">{s}</span> });
            view! {
                <div style="display:flex;flex-direction:column;gap:6px;padding:8px;border:1px solid var(--border-color);border-radius:8px;">
                    <div style="font-size:0.85rem;font-weight:600;">{title}{sub}</div>
                    <div style="display:flex;gap:6px;align-items:center;">
                        <label style="font-size:0.8rem;">"X "<input id=format!("pc-x{n}") type="number" data-unit="mm" step=step.clone() style="width:72px;"/></label>
                        <label style="font-size:0.8rem;">"Y "<input id=format!("pc-y{n}") type="number" data-unit="mm" step=step style="width:72px;"/></label>
                        <button id=format!("pc-read{n}") type="button" class="btn-secondary" style="flex:1;">{read}</button>
                    </div>
                </div>
            }
            .into_any()
        }
        Item::Textarea { id, rows, style, ph, value } => {
            view! { <textarea id=id rows=rows style=style placeholder=ph>{value}</textarea> }.into_any()
        }
        Item::Font { label, id } => view! {
            <label style="display:flex;flex-direction:column;gap:3px;font-size:0.85rem;">{label}<div id=id></div></label>
        }
        .into_any(),
    }
}

/// Inhalt eines Fensters aus der Liste
pub fn form(items: Vec<Item>) -> impl IntoView {
    items.into_iter().map(item).collect_view()
}
