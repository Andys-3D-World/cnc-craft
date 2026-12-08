//! FRAGE-FENSTER MIT MEHREREN KNÖPFEN: ENTSCHEIDUNG IN RUST – vorher `askChoice` in src/ui/unsavedDialog.ts.
//!
//! Welcher Knopf gedrückt wurde, Esc und der Klick daneben fallen hier; das Fenster zeichnet choice.rs.
//! Esc / Klick daneben = erster Knopf mit `cancel: true` (sonst der letzte). Geht das Zeichnen schief, gilt dieser
//! Abbrechen-Knopf (die Frage bleibt nie hängen).
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1};
use js_sys::{Array, Function, Promise};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

struct Ask {
    resolve: Function,
    win: Cell<Option<u32>>,
    on_key: RefCell<Option<JsValue>>,
}
impl Ask {
    fn done(&self, k: &JsValue) {
        if let Some(id) = self.win.get() {
            crate::choice::close_choice(id);
        }
        if let Some(f) = self.on_key.borrow().as_ref() {
            let doc = web_sys::window().unwrap().document().unwrap();
            let _ = doc.remove_event_listener_with_callback_and_bool("keydown", f.unchecked_ref(), true);
        }
        let _ = self.resolve.call1(&JsValue::NULL, k);
    }
}

/// Frage stellen; das Versprechen liefert den `key` des gewählten Knopfs. choices: [{key, label, primary?, cancel?}]
#[wasm_bindgen]
pub fn ask_choice(title: JsValue, text: JsValue, choices: JsValue, danger: JsValue) -> Promise {
    Promise::new(&mut |resolve, _reject| {
        let doc = web_sys::window().unwrap().document().unwrap();
        if let Some(e) = doc.get_element_by_id("choice-dialog-overlay") {
            e.remove();
        }
        let list: Vec<JsValue> = items(&choices).map(|a| a.iter().collect()).unwrap_or_default();
        let fallback = list
            .iter()
            .find(|c| get(c, "cancel").is_truthy())
            .or(list.last())
            .map(|c| get(c, "key"))
            .unwrap_or(JsValue::UNDEFINED);
        let ask = Rc::new(Ask {
            resolve,
            win: Cell::new(None),
            on_key: RefCell::new(None),
        });
        let (a, fb) = (ask.clone(), fallback.clone());
        let on_key = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
            if get(&e, "key") == JsValue::from("Escape") {
                let _ = mc(&e, "preventDefault", &[]);
                let _ = mc(&e, "stopPropagation", &[]);
                a.done(&fb);
            }
        })
        .into_js_value();
        *ask.on_key.borrow_mut() = Some(on_key.clone());
        let (title, text, danger) = (title.clone(), text.clone(), danger.clone());
        spawn_local(async move {
            // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
            let _ = JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await;
            let open = || -> R<u32> {
                let buttons = Array::new();
                for c in &list {
                    buttons.push(&obj(&[("label", get(c, "label")), ("primary", get(c, "primary").is_truthy().into())]));
                }
                let danger = if danger.is_undefined() { false.into() } else { danger };
                let init = stringify(&obj(&[("title", title), ("text", text), ("danger", danger), ("buttons", buttons.into())]))?;
                let a = ask.clone();
                let pick = fr1(move |i| {
                    let c = list.get(i.as_f64().unwrap_or(-1.0) as usize).cloned();
                    if let Some(c) = c.filter(|c| c.is_truthy()) {
                        a.done(&get(&c, "key"));
                    }
                    Ok(JsValue::UNDEFINED)
                });
                let (a, fb) = (ask.clone(), fallback.clone());
                let outside = fr0(move || {
                    a.done(&fb);
                    Ok(JsValue::UNDEFINED)
                });
                crate::choice::open_choice(&init, obj(&[("pick", pick), ("outside", outside)]))
            };
            match open() {
                Ok(id) => {
                    ask.win.set(Some(id));
                    let doc = web_sys::window().unwrap().document().unwrap();
                    let _ = doc.add_event_listener_with_callback_and_bool("keydown", on_key.unchecked_ref(), true);
                }
                Err(e) => {
                    web_sys::console::warn_2(&"choice window (Rust):".into(), &e);
                    ask.done(&fallback);
                }
            }
        });
    })
}
