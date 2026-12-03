//! FENSTER MIT FELDERN LINKS UND BILD RECHTS ALS RUST-FENSTER (Schalter „Rust“): Zier-Fräsen (Flächenmuster, erhabene Schrift
//! mit Grat, Profilleiste) und Foto mit dem V-Stichel. Gleicher Rahmen wie `frameTs` in `src/ui/formWindow.ts` (Kennungen,
//! Klassen). Welche Felder und Knöpfe es gibt, sagt das Fenster (Liste mit schon übersetzten Texten); Rust zeichnet sie,
//! meldet Eingaben und Klicks und zeigt Texte, Sperren und Sichtbarkeit, die zurückkommen. Rechnen, Bild, Einfügen, Laden und
//! Speichern bleiben im Fenster. Werkzeug- und Dateinamen nur als Text. Gestartet wird hier nichts.
use crate::dlg;
use leptos::prelude::*;
use serde::Deserialize;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

#[derive(Deserialize, Clone)]
#[serde(tag = "k", rename_all = "lowercase")]
enum Field {
    Num {
        id: String,
        label: String,
        unit: String,
        step: String,
        tip: String,
        row: String,
    },
    Sel {
        id: String,
        label: String,
        opts: Vec<(String, String)>,
        row: String,
        style: String,
    },
    Check {
        id: String,
        label: String,
        row: String,
        tip: String,
    },
    Hint {
        text: String,
    },
    Btn {
        id: String,
        cls: String,
        text: String,
    },
}
#[derive(Deserialize)]
struct Area {
    id: String,
    style: String,
}
#[derive(Deserialize)]
struct Cv {
    id: String,
    w: Option<u32>,
    h: Option<u32>,
    style: String,
}
#[derive(Deserialize)]
struct Close {
    id: String,
    text: String,
}
#[derive(Deserialize)]
struct Init {
    ov: String,
    width: String,
    head: String,
    sub: Option<String>,
    intro: Option<String>,
    form: Vec<Field>,
    info: Area,
    warn: Area,
    canvas: Cv,
    buttons: Vec<Field>,
    close: Close,
}
#[derive(Deserialize)]
struct Fill {
    vals: HashMap<String, String>,
    sels: HashMap<String, String>,
    checks: HashMap<String, bool>,
}
#[derive(Deserialize, Default)]
struct Tell {
    text: Option<(String, String)>,
    off: Option<(String, bool)>,
    show: Option<(String, bool)>,
    fill: Option<Fill>,
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &name.into()).ok()?.dyn_into().ok()
}
fn s(v: &str) -> JsValue {
    JsValue::from_str(v)
}
fn set_prop(e: &JsValue, key: &str, v: &JsValue) {
    let _ = js_sys::Reflect::set(e, &key.into(), v);
}
fn by_id(id: &str) -> Option<web_sys::Element> {
    document().get_element_by_id(id)
}
/// leere Angabe = kein Attribut (wie `${x ? ` id="…"` : ""}` im Fenster)
fn opt(v: String) -> Option<String> {
    (!v.is_empty()).then_some(v)
}

/// Fenster schließen (das Fenster ruft es aus seinem remove())
#[wasm_bindgen]
pub fn close_form_win() {
    dlg::close();
}

/// Fenster öffnen. init: FrameSpec aus formWindow.ts. host: bind(cb), input(id, v), change(id), select(id, v), check(id, on),
/// click(id), close()
#[wasm_bindgen]
pub fn open_form_win(init: &str, host: JsValue) -> Result<(), JsValue> {
    let init: Init = serde_json::from_str(init).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let host = StoredValue::new_local(host);
    let call = move |name: &str, args: &[JsValue]| {
        host.try_with_value(|h| {
            if let Some(f) = js_fn(h, name) {
                let _ = f.apply(&JsValue::NULL, &args.iter().cloned().collect::<js_sys::Array>());
            }
        });
    };

    let cb = Closure::<dyn Fn(String)>::new(move |json: String| {
        let m: Tell = serde_json::from_str(&json).unwrap_or_default();
        if let Some((id, t)) = m.text {
            if let Some(e) = by_id(&id) {
                set_prop(&e, "textContent", &s(&t));
            }
        }
        if let Some((id, b)) = m.off {
            if let Some(e) = by_id(&id) {
                set_prop(&e, "disabled", &JsValue::from_bool(b));
            }
        }
        if let Some((id, b)) = m.show {
            if let Some(e) = by_id(&id) {
                if let Ok(st) = js_sys::Reflect::get(&e, &"style".into()) {
                    set_prop(&st, "display", &s(if b { "" } else { "none" }));
                }
            }
        }
        if let Some(f) = m.fill {
            // wie im Fenster: ein Feld mit dem Cursor behält, was man gerade tippt
            let active = document().active_element();
            for (id, v) in &f.vals {
                if let Some(e) = by_id(id) {
                    if active.as_ref() != Some(&e) {
                        set_prop(&e, "value", &s(v));
                    }
                }
            }
            for (id, v) in &f.sels {
                if let Some(e) = by_id(id) {
                    set_prop(&e, "value", &s(v));
                }
            }
            for (id, on) in &f.checks {
                if let Some(e) = by_id(id) {
                    set_prop(&e, "checked", &JsValue::from_bool(*on));
                }
            }
        }
    });
    call("bind", &[cb.into_js_value()]);

    let field = move |f: Field| match f {
        Field::Num {
            id,
            label,
            unit,
            step,
            tip,
            row,
        } => {
            let (a, b) = (id.clone(), id.clone());
            view! {
                <div class="dlg-row" id=opt(row) data-tip=opt(tip)><span>{label}</span><span class="dlg-num"><input id=id type="number" step=step class="prop-input"
                    on:input=move |ev| { call("input", &[s(&a), s(&event_target_value(&ev))]); }
                    on:change=move |ev| {
                        if let Some(e) = ev.target().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) { let _ = e.blur(); }
                        call("change", &[s(&b)]);
                    }/><em>{unit}</em></span></div>
            }
            .into_any()
        }
        Field::Sel { id, label, opts, row, style } => {
            let a = id.clone();
            let opts = opts.into_iter().map(|(v, l)| view! { <option value=v>{l}</option> }).collect_view();
            view! {
                <div class="dlg-row" id=opt(row)><span>{label}</span><select id=id class="prop-input" style=style
                    on:change=move |ev| { call("select", &[s(&a), s(&event_target_value(&ev))]); }>{opts}</select></div>
            }
            .into_any()
        }
        Field::Check { id, label, row, tip } => {
            let a = id.clone();
            view! {
                <label class="eng-ck" id=opt(row) data-tip=opt(tip)><input type="checkbox" id=id
                    on:change=move |ev| { call("check", &[s(&a), JsValue::from_bool(event_target_checked(&ev))]); }/>{format!(" {label}")}</label>
            }
            .into_any()
        }
        Field::Hint { text } => view! { <div class="dlg-hint">{text}</div> }.into_any(),
        Field::Btn { id, cls, text } => {
            let a = id.clone();
            view! { <button id=id class=cls on:click=move |_| { call("click", &[s(&a)]); }>{text}</button> }.into_any()
        }
    };
    let Init {
        ov,
        width,
        head,
        sub,
        intro,
        form,
        info,
        warn,
        canvas,
        buttons,
        close,
    } = init;
    let form = form.into_iter().map(field).collect_view();
    let buttons = buttons.into_iter().map(field).collect_view();
    let sub = sub.map(|n| view! { <span class="dlg-hint" style="font-weight:400;">{n}</span> });
    let intro = intro.map(|t| view! { <div class="dlg-hint">{t}</div> });
    let box_style = format!("width:{width};");

    dlg::open(move || {
        view! {
            <div id=ov class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { call("close", &[]); } }>
                <div class="dlg-box" role="dialog" style=box_style>
                    <h3>{head}{sub}</h3>
                    {intro}
                    <div class="c3d-grid"><div class="c3d-form">{form}<div class="dlg-hint" id=info.id style=opt(info.style)></div>
                        <div class="dlg-hint" id=warn.id style=warn.style></div></div>
                        <canvas id=canvas.id width=canvas.w height=canvas.h style=canvas.style></canvas></div>
                    <div class="dlg-buttons">{buttons}<button id=close.id class="btn-secondary" style="margin-left:auto;" on:click=move |_| { call("close", &[]); }>{close.text}</button></div>
                </div>
            </div>
        }
    })?;
    Ok(())
}
