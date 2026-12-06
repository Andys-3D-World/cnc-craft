//! EINGABEFELDER AN DER MAUS ALS RUST-TEIL (Schalter „Rust“) – getippte Maße beim Zeichnen. Gleiche Teile und Klassen wie
//! `src/editor/typedBox.ts`: Feld(er) je Werkzeug, Tab = nächstes Feld, Enter = Punkt/Form setzen, Esc = Felder zu (die
//! Zeichnung läuft weiter). Rust hält die Felder, folgt der Maus, wertet die Tasten aus und rechnet die getippten Werte
//! (`inputs.rs`, dieselbe Rechnung wie bisher). Das Zeichnen selbst (Vorschau, Setzen) bleibt beim Werkzeug (host).
use crate::dlg;
use crate::gcodelint::js_trim;
use crate::inputs::{typed_angle, typed_len};
use js_sys::{Function, Object, Reflect};
use leptos::html::Input;
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const SLOT: &str = "typed";
/// Millimeter → Zeichen-Einheiten (Welt-Pixel), wie `MM_TO_PIXEL` in shapeTransform.ts
const MM_TO_PIXEL: f64 = 2.0;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Len,
    Angle,
}

/// Welche Felder ein Werkzeug hat (Übersetzungs-Schlüssel, Art) – None: kein Tippen möglich (wie fieldsFor in typedValues.ts)
fn fields_for(tool: &str) -> Option<&'static [(&'static str, Kind)]> {
    const LEN_ANGLE: &[(&str, Kind)] = &[("typed.len", Kind::Len), ("typed.angle", Kind::Angle)];
    const W_H: &[(&str, Kind)] = &[("typed.w", Kind::Len), ("typed.h", Kind::Len)];
    const DIA_ANGLE: &[(&str, Kind)] = &[("typed.dia", Kind::Len), ("typed.angle", Kind::Angle)];
    const DIA: &[(&str, Kind)] = &[("typed.dia", Kind::Len)];
    match tool {
        "line" => Some(LEN_ANGLE),
        "rect" | "ellipse" | "slot" => Some(W_H),
        "polygon" | "star" | "ring" => Some(DIA_ANGLE),
        "circle" => Some(DIA),
        _ => None,
    }
}

struct St {
    kinds: Vec<Kind>,
    inputs: Vec<web_sys::HtmlInputElement>,
    boxel: web_sys::HtmlElement,
    /// {change, commit, empty, inch}
    host: JsValue,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
    static MOUSE: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
}

fn hook(host: &JsValue, name: &str) {
    if let Ok(f) = Reflect::get(host, &name.into()).and_then(|f| f.dyn_into::<Function>()) {
        let _ = f.call0(host);
    }
}

/// Felder neben die Maus legen (nicht über den Rand)
fn place() {
    ST.with(|s| {
        let s = s.borrow();
        let Some(st) = s.as_ref() else { return };
        let win = web_sys::window().unwrap();
        let num = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        let (iw, ih) = (num(win.inner_width()), num(win.inner_height()));
        let w = if st.boxel.offset_width() > 0 {
            st.boxel.offset_width() as f64
        } else {
            180.0
        };
        let h = if st.boxel.offset_height() > 0 {
            st.boxel.offset_height() as f64
        } else {
            60.0
        };
        let (mx, my) = MOUSE.with(|m| m.get());
        let x = (mx + 18.0).min(iw - w - 6.0);
        let y = (my + 18.0).min(ih - h - 6.0);
        let style = st.boxel.style();
        let _ = style.set_property("left", &format!("{}px", crate::jsmath::js_num(x.max(4.0))));
        let _ = style.set_property("top", &format!("{}px", crate::jsmath::js_num(y.max(4.0))));
    });
}

/// Mausweg merken (einmal; gilt auch in der 3D-Ansicht, die die Maus umrechnet)
fn track_mouse() {
    if TRACKING.with(|t| t.replace(true)) {
        return;
    }
    let f = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(|e: web_sys::MouseEvent| {
        MOUSE.with(|m| m.set((e.client_x() as f64, e.client_y() as f64)));
        place();
    })
    .into_js_value();
    let _ = web_sys::window()
        .unwrap()
        .add_event_listener_with_callback_and_bool("mousemove", f.unchecked_ref(), true);
}

/// Felder zu: sofort weg (typed_is_open/typed_lock merken es gleich), Leptos räumt nach dem laufenden Ereignis auf
fn close() {
    if let Some(st) = ST.with(|s| s.borrow_mut().take()) {
        st.boxel.remove();
        dlg::close_slot(SLOT);
    }
}

fn any_value() -> bool {
    ST.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|st| st.inputs.iter().any(|i| !js_trim(&i.value()).is_empty()))
    })
}

fn on_key(i: usize, e: web_sys::KeyboardEvent) {
    e.stop_propagation();
    match e.key().as_str() {
        "Tab" => {
            e.prevent_default();
            let next = ST.with(|s| {
                s.borrow().as_ref().map(|st| {
                    let n = st.inputs.len();
                    st.inputs[(i + if e.shift_key() { n - 1 } else { 1 }) % n].clone()
                })
            });
            if let Some(next) = next {
                let _ = next.focus();
                next.select();
            }
        }
        "Enter" => {
            e.prevent_default();
            let Some(host) = ST.with(|s| s.borrow().as_ref().map(|st| st.host.clone())) else {
                return;
            };
            if any_value() {
                hook(&host, "commit");
            } else {
                close();
                hook(&host, "empty");
            }
        }
        "Escape" => {
            e.prevent_default();
            let Some(host) = ST.with(|s| s.borrow().as_ref().map(|st| st.host.clone())) else {
                return;
            };
            close();
            hook(&host, "change");
        }
        _ => {}
    }
}

/// Felder öffnen. first = erstes getipptes Zeichen (kommt ins Feld `focus`), mouse = letzte Mausstelle, unit = Name der
/// Längeneinheit, texts: Schlüssel → Text (typed.…), host: {change, commit, empty, inch() → bool}.
/// false = das Werkzeug kennt keine Felder
#[wasm_bindgen]
pub fn typed_open(
    tool: &str,
    first: &str,
    focus: usize,
    mx: f64,
    my: f64,
    unit: &str,
    texts: &str,
    host: JsValue,
) -> Result<bool, JsValue> {
    let Some(fields) = fields_for(tool) else { return Ok(false) };
    let tx: HashMap<String, String> = serde_json::from_str(texts).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let t = |k: &str| tx.get(k).cloned().unwrap_or_else(|| k.to_string());
    close();
    track_mouse();
    MOUSE.with(|m| m.set((mx, my)));
    let tip = t("typed.tip");
    let rows: Vec<(String, String, NodeRef<Input>)> = fields
        .iter()
        .map(|(k, kind)| {
            (
                t(k),
                if *kind == Kind::Len { unit.to_string() } else { "°".to_string() },
                NodeRef::new(),
            )
        })
        .collect();
    let refs: Vec<NodeRef<Input>> = rows.iter().map(|r| r.2).collect();
    let boxref = NodeRef::<leptos::html::Div>::new();
    let host_st = host.clone();
    dlg::open_slot(SLOT, move || {
        let labels = rows
            .into_iter()
            .enumerate()
            .map(|(i, (cap, unit, node))| {
                let h = StoredValue::new_local(host.clone());
                view! {
                    <label>
                        <span>{cap}</span>
                        <input
                            type="text"
                            autocomplete="off"
                            spellcheck="false"
                            data-idx=i.to_string()
                            node_ref=node
                            on:input=move |_| h.with_value(|h| hook(h, "change"))
                            on:keydown=move |e| on_key(i, e)
                        />
                        <i>{unit}</i>
                    </label>
                }
            })
            .collect_view();
        view! {
            <div class="typed-box" title=tip node_ref=boxref>
                {labels}
            </div>
        }
    })?;
    let doc = web_sys::window().unwrap().document().unwrap();
    let boxel: web_sys::HtmlElement = match boxref.get_untracked() {
        Some(b) => b.unchecked_into(),
        None => doc.query_selector(".typed-box")?.ok_or("typed box")?.unchecked_into(),
    };
    let inputs: Vec<web_sys::HtmlInputElement> = refs
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            r.get_untracked().map(|x| x.unchecked_into()).or_else(|| {
                boxel
                    .query_selector(&format!("input[data-idx=\"{i}\"]"))
                    .ok()
                    .flatten()
                    .map(|x| x.unchecked_into())
            })
        })
        .collect();
    if inputs.len() != fields.len() {
        return Err("typed inputs".into());
    }
    let start = inputs[focus.min(inputs.len() - 1)].clone();
    ST.with(|s| {
        *s.borrow_mut() = Some(St {
            kinds: fields.iter().map(|f| f.1).collect(),
            inputs,
            boxel,
            host: host_st.clone(),
        })
    });
    place();
    start.set_value(first);
    let _ = start.focus();
    let n = first.encode_utf16().count() as u32;
    let _ = start.set_selection_range(n, n);
    hook(&host_st, "change");
    Ok(true)
}

/// Sind die Felder offen?
#[wasm_bindgen]
pub fn typed_is_open() -> bool {
    ST.with(|s| s.borrow().is_some())
}

/// Die getippten Werte {a?, b?}: Längen in Zeichen-Einheiten (Welt-Pixel), Winkel in Grad. Falsche Eingaben werden rot
#[wasm_bindgen]
pub fn typed_lock() -> JsValue {
    let lock = Object::new();
    let Some((kinds, inputs, host)) = ST.with(|s| s.borrow().as_ref().map(|st| (st.kinds.clone(), st.inputs.clone(), st.host.clone())))
    else {
        return lock.into();
    };
    let inch = Reflect::get(&host, &"inch".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call0(&host).ok())
        .is_some_and(|v| v.is_truthy());
    for (i, (kind, inp)) in kinds.iter().zip(inputs.iter()).enumerate() {
        let txt = inp.value();
        if js_trim(&txt).is_empty() {
            let _ = inp.class_list().remove_1("bad");
            continue;
        }
        let v = if *kind == Kind::Len {
            typed_len(&txt, inch) * MM_TO_PIXEL
        } else {
            typed_angle(&txt)
        };
        let _ = inp.class_list().toggle_with_force("bad", !v.is_finite());
        if !v.is_finite() {
            continue;
        }
        let _ = Reflect::set(&lock, &(if i == 0 { "a" } else { "b" }).into(), &JsValue::from_f64(v));
    }
    lock.into()
}

/// Felder schließen (Werkzeug gewechselt, Form gesetzt …)
#[wasm_bindgen]
pub fn typed_close() {
    close();
}
