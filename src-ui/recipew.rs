//! VORLAGEN IM KNOTEN-EDITOR ALS RUST-FENSTER – vorher openRecipePanel in src/nodes/recipePanel.ts: mitgelieferte
//! Abläufe, eigene Vorlagen (Name), als Datei weitergeben (*.cncgraph). Liste, Knöpfe, Prüfen des Namens, Rückfrage beim
//! Löschen, Meldungen und „Klick daneben schließt“ sind hier; Laden, Speichern im Speicher und die Datei-Fenster bleiben
//! beim Aufrufer (host). Namen eigener Vorlagen stehen nur maskiert im Fenster.
use crate::fixw::{arr, get, Host};
use js_sys::{Function, JsString};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement, Node};

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        js_sys::Reflect::get(&js_sys::global(), &"String".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}

struct Builtin {
    id: String,
    icon: String,
}

/// Namen der eigenen Vorlagen, frisch gelesen
fn own(h: &Host) -> Vec<String> {
    arr(&h.call("own", &[])).iter().map(jstr).collect()
}

fn html(h: &Host, builtins: &[Builtin]) -> String {
    let own = own(h);
    let items: String = builtins
        .iter()
        .map(|r| {
            format!(
                r#"<button class="ng-tpl-item" data-builtin="{id}"><span>{icon}</span><div><b>{name}</b>
        <small>{d}</small></div></button>"#,
                id = r.id,
                icon = r.icon,
                name = h.t(&format!("ng.tpl.{}", r.id)),
                d = h.t(&format!("ng.tpl.{}.d", r.id))
            )
        })
        .collect();
    let del = h.t("ng.tpl.delete");
    let owns = if own.is_empty() {
        format!(r#"<div class="dlg-hint">{}</div>"#, h.t("ng.tpl.noOwn"))
    } else {
        own.iter()
            .enumerate()
            .map(|(i, n)| {
                format!(
                    r#"<div class="ng-tpl-own"><button class="ng-tpl-item" data-own="{i}"><span>⭐</span><div><b>{}</b></div></button>
        <button class="ng-del" data-del="{i}" title="{del}" aria-label="{del}">✕</button></div>"#,
                    esc(n)
                )
            })
            .collect()
    };
    format!(
        r#"
      <div class="ng-tpl-h">{builtin}</div>
      {items}
      <div class="ng-tpl-h">{own_h}</div>
      {owns}
      <div class="ng-tpl-save">
        <input type="text" class="prop-input" maxlength="80" placeholder="{ph}">
        <button class="btn-secondary" data-act="save">{save}</button>
      </div>
      <div class="ng-tpl-save">
        <button class="btn-secondary" data-act="export">💾 {export}</button>
        <button class="btn-secondary" data-act="import">📂 {import}</button>
      </div>
      <div class="dlg-hint">{hint}</div>"#,
        builtin = h.t("ng.tpl.builtIn"),
        own_h = h.t("ng.tpl.own"),
        ph = h.t("ng.tpl.namePh"),
        save = h.t("ng.tpl.save"),
        export = h.t("ng.tpl.export"),
        import = h.t("ng.tpl.import"),
        hint = h.t("ng.tpl.hint"),
    )
}

fn name_input(el: &Element) -> Option<HtmlInputElement> {
    el.query_selector(".ng-tpl-save input")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into().ok())
}

/// Vorlagen-Fenster öffnen (ist es offen, schließt der Aufrufer es vorher – closeRecipePanel).
/// host: { t, box, builtins: [{id, icon}], own() → [Name], loadBuiltin(id), loadOwn(i), del(name), save(name) → ok,
///         export(name), import(), log(text) }
#[wasm_bindgen]
pub fn recipe_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let d = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let builtins: Rc<Vec<Builtin>> = Rc::new(
        arr(&get(&h.0, "builtins"))
            .iter()
            .map(|b| Builtin {
                id: jstr(&get(b, "id")),
                icon: jstr(&get(b, "icon")),
            })
            .collect(),
    );
    let el = d.create_element("div")?;
    el.set_class_name("ng-tpl");
    get(&h.0, "box").dyn_into::<Node>()?.append_child(&el)?;
    let render = {
        let (h, el, b) = (h.clone(), el.clone(), builtins.clone());
        Rc::new(move || el.set_inner_html(&html(&h, &b)))
    };
    render();

    // Knöpfe
    {
        let (h, el2, b, render) = (h.clone(), el.clone(), builtins.clone(), render.clone());
        let cb = Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            let Some(btn) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("button").ok().flatten())
            else {
                return;
            };
            let Ok(btn) = btn.dyn_into::<HtmlElement>() else { return };
            let ds = btn.dataset();
            let has = |k: &str| ds.get(k).filter(|v| !v.is_empty());
            if let Some(id) = has("builtin") {
                if b.iter().any(|r| r.id == id) {
                    el2.remove();
                    h.call("loadBuiltin", &[id.into()]);
                }
            } else if let Some(i) = has("own") {
                if let Some(i) = i.parse::<usize>().ok().filter(|i| *i < own(&h).len()) {
                    el2.remove();
                    h.call("loadOwn", &[(i as u32).into()]);
                }
            } else if let Some(i) = has("del") {
                let names = own(&h);
                if let Some(name) = i.parse::<usize>().ok().and_then(|i| names.get(i)) {
                    let msg = h.tv("ng.tpl.confirmDelete", &[("name", name.as_str().into())]);
                    if web_sys::window().and_then(|w| w.confirm_with_message(&msg).ok()).unwrap_or(false) {
                        h.call("del", &[name.as_str().into()]);
                        render();
                    }
                }
            } else if let Some(act) = has("act") {
                let Some(inp) = name_input(&el2) else { return };
                let name = String::from(JsString::from(inp.value()).trim());
                match act.as_str() {
                    "save" => {
                        if name.is_empty() {
                            let _ = inp.focus();
                            return;
                        }
                        if h.call("save", &[name.as_str().into()]).is_truthy() {
                            h.log(&h.tv("ng.tpl.saved", &[("name", name.as_str().into())]));
                            render();
                        } else {
                            h.log(&h.t("ng.tpl.full"));
                        }
                    }
                    "export" => {
                        let name = if name.is_empty() { h.t("ng.title") } else { name };
                        h.call("export", &[name.into()]);
                    }
                    "import" => {
                        h.call("import", &[]);
                    }
                    _ => {}
                }
            }
        });
        el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    // Enter im Namensfeld = Speichern
    {
        let el2 = el.clone();
        let cb = Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            let on_input = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .is_some_and(|t| t.matches(".ng-tpl-save input").unwrap_or(false));
            if e.key() == "Enter" && on_input {
                if let Some(b) = el2
                    .query_selector(r#"[data-act="save"]"#)
                    .ok()
                    .flatten()
                    .and_then(|b| b.dyn_into::<HtmlElement>().ok())
                {
                    b.click();
                }
            }
        });
        el.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }
    // Klick daneben schließt (außer auf den Vorlagen-Knopf selbst)
    let me: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
    let away = {
        let (el2, me, d2) = (el.clone(), me.clone(), d.clone());
        Closure::<dyn Fn(web_sys::MouseEvent)>::new(move |e: web_sys::MouseEvent| {
            let off = |me: &Rc<RefCell<Option<Function>>>| {
                if let Some(f) = me.borrow().as_ref() {
                    let _ = d2.remove_event_listener_with_callback_and_bool("mousedown", f, true);
                }
            };
            if !el2.is_connected() {
                off(&me);
                return;
            }
            let tgt = e.target();
            let inside = tgt
                .as_ref()
                .and_then(|t| t.dyn_ref::<Node>())
                .is_some_and(|n| el2.contains(Some(n)));
            let on_btn = tgt
                .as_ref()
                .and_then(|t| t.dyn_ref::<Element>())
                .is_some_and(|t| t.closest("#ng-tpl-btn").ok().flatten().is_some());
            if !inside && !on_btn {
                el2.remove();
                off(&me);
            }
        })
    };
    let f: Function = away.as_ref().unchecked_ref::<Function>().clone();
    *me.borrow_mut() = Some(f.clone());
    away.forget();
    let add = Closure::once_into_js(move || {
        let _ = d.add_event_listener_with_callback_and_bool("mousedown", &f, true);
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(add.unchecked_ref(), 0);
    }
    Ok(())
}
