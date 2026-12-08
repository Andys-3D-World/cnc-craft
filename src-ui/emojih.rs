//! EMOJIS IN ALLEN TEXTEN DURCH EIGENE SYMBOLE ERSETZEN – vorher src/ui/emojiIcons.ts.
//!
//! Beobachtet die ganze Seite – auch neue Fenster und Texte, die sich später ändern (z. B. Pause/Weiter). Der Text bleibt
//! echter Text, nur das Emoji-Zeichen wird zu einer Grafik aus unseren eigenen Symbolen; fremder Text (Dateinamen …) wird
//! nie als HTML gelesen (nur die eigenen Symbole kommen als SVG-Vorlage). Auswahllisten können keine Grafik zeigen: dort
//! fällt das Emoji weg. Eingabefelder, Konsole und Editoren bleiben unberührt.
//! host: icon(name, px) → SVG-Text, colors (Farbe je Symbol), splitEmoji(text) → Stücke oder null, stripEmoji(text).
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Reflect, WeakMap};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const SKIP: &str = "textarea, input, script, style, svg, pre, code, #console-log, [contenteditable]";

thread_local! {
    static CACHE: RefCell<HashMap<String, web_sys::Element>> = RefCell::new(HashMap::new());
    /// Textknoten → was davor eingesetzt wurde (Symbole, Textstücke) und welcher Rest im Knoten selbst steht. Der Knoten
    /// bleibt im Fenster: Rust-Fenster (Leptos) schreiben später wieder in genau diesen Knoten – ersetzt man ihn, kämen
    /// neue Texte nie an
    static PIECES: WeakMap = WeakMap::new();
}

fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

fn icon_node(g: &G, name: &str) -> R<web_sys::Node> {
    let have = CACHE.with(|c| c.borrow().get(name).cloned());
    let n = match have {
        Some(n) => n,
        None => {
            let t = doc().create_element("template")?;
            t.set_inner_html(&jstr(&g.c("icon", &[name.into(), 16.into()])?));
            let n = pget(&pget(&t, "content")?, "firstElementChild")?;
            if !n.is_truthy() {
                return Err(terr("icon without element"));
            }
            let n: web_sys::Element = n.unchecked_into();
            n.set_attribute("class", "ico emo")?;
            n.set_attribute("width", "1.2em")?;
            n.set_attribute("height", "1.2em")?;
            let col = get(&g.v("colors"), name);
            if col.is_truthy() {
                set(&pget(&n, "style")?, "color", col);
            }
            CACHE.with(|c| c.borrow_mut().insert(name.to_string(), n.clone()));
            n
        }
    };
    n.clone_node_with_deep(true).map_err(Into::into)
}

fn drop_pieces(node: &web_sys::Node) {
    let key: &Object = node.unchecked_ref();
    let p = PIECES.with(|w| w.get(key));
    if p.is_undefined() {
        return;
    }
    PIECES.with(|w| w.delete(key));
    if let Ok(nodes) = items(&get(&p, "nodes")) {
        for n in nodes.iter() {
            let n: web_sys::Node = n.unchecked_into();
            if let Some(par) = n.parent_node() {
                let _ = par.remove_child(&n);
            }
        }
    }
}

fn fix_text(g: &G, node: &web_sys::Node) -> R<()> {
    let Some(parent) = node.parent_element() else { return Ok(()) };
    let v = node.node_value().unwrap_or_default();
    let key: &Object = node.unchecked_ref();
    // eigene Änderung (Rest nach dem Ersetzen) – nichts zu tun
    let p = PIECES.with(|w| w.get(key));
    if !p.is_undefined() && get(&p, "rest") == JsValue::from(v.as_str()) {
        return Ok(());
    }
    drop_pieces(node);
    if parent.closest("option, optgroup")?.is_some() {
        let s = jstr(&g.c("stripEmoji", &[v.as_str().into()])?);
        if s != v {
            node.set_node_value(Some(&s));
        }
        return Ok(());
    }
    let parts = g.c("splitEmoji", &[v.as_str().into()])?;
    if !parts.is_truthy() || parent.closest(SKIP)?.is_some() {
        return Ok(());
    }
    let parts: Vec<JsValue> = items(&parts)?.iter().collect();
    let has_text = |p: &JsValue| Reflect::has(p, &"text".into()).unwrap_or(false);
    let last = parts.last().cloned().unwrap_or(JsValue::UNDEFINED);
    let (rest, take) = if has_text(&last) {
        (jstr(&get(&last, "text")), parts.len() - 1)
    } else {
        (String::new(), parts.len())
    };
    let nodes = Array::new();
    for p in &parts[..take] {
        let n: web_sys::Node = if has_text(p) {
            doc().create_text_node(&jstr(&get(p, "text"))).into()
        } else {
            icon_node(g, &jstr(&get(p, "icon")))?
        };
        nodes.push(&n);
    }
    for n in nodes.iter() {
        parent.insert_before(n.unchecked_ref(), Some(node))?;
    }
    PIECES.with(|w| w.set(key, &obj(&[("nodes", nodes.into()), ("rest", rest.as_str().into())])));
    node.set_node_value(Some(&rest));
    Ok(())
}

fn fix_tree(g: &G, root: &web_sys::Node) -> R<()> {
    if root.node_type() == web_sys::Node::TEXT_NODE {
        return fix_text(g, root);
    }
    if root.node_type() != web_sys::Node::ELEMENT_NODE {
        return Ok(());
    }
    let el: &web_sys::Element = root.unchecked_ref();
    let mut qs = vec![el.clone()];
    let list = el.query_selector_all("[placeholder], optgroup[label], [title]")?;
    for i in 0..list.length() {
        if let Some(n) = list.item(i) {
            qs.push(n.unchecked_into());
        }
    }
    for q in &qs {
        for a in ["placeholder", "label", "title"] {
            if let Some(v) = q.get_attribute(a).filter(|v| !v.is_empty()) {
                let s = jstr(&g.c("stripEmoji", &[v.as_str().into()])?);
                if s != v {
                    q.set_attribute(a, &s)?;
                }
            }
        }
    }
    // alle Textknoten erst sammeln, dann ersetzen (wie der TreeWalker bisher)
    let walk = mc(&doc(), "createTreeWalker", &[el.into(), 4.into()])?;
    let mut found = vec![];
    while mc(&walk, "nextNode", &[])?.is_truthy() {
        found.push(pget(&walk, "currentNode")?.unchecked_into::<web_sys::Node>());
    }
    for n in &found {
        fix_text(g, n)?;
    }
    Ok(())
}

/// Emojis in einem Teilbaum ersetzen (Start und Vergleichstest)
#[wasm_bindgen]
pub fn emoji_fix_tree(host: JsValue, root: web_sys::Node) -> Result<(), JsValue> {
    fix_tree(&G(host), &root)
}

/// Teilbaum beobachten: neue und geänderte Texte werden ersetzt
#[wasm_bindgen]
pub fn emoji_watch(host: JsValue, root: web_sys::Node) -> Result<(), JsValue> {
    let g = G(host);
    let cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |list: js_sys::Array| {
        for m in list.iter() {
            let m: web_sys::MutationRecord = m.unchecked_into();
            let r = (|| -> R<()> {
                if m.type_() == "characterData" {
                    if let Some(t) = m.target() {
                        fix_text(&g, &t)?;
                    }
                } else {
                    let rem = m.removed_nodes();
                    for i in 0..rem.length() {
                        if let Some(n) = rem.item(i).filter(|n| n.node_type() == web_sys::Node::TEXT_NODE) {
                            drop_pieces(&n);
                        }
                    }
                    let add = m.added_nodes();
                    for i in 0..add.length() {
                        if let Some(n) = add.item(i) {
                            fix_tree(&g, &n)?;
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = r {
                web_sys::console::warn_2(&"emoji icons:".into(), &e);
            }
        }
    })
    .into_js_value();
    let ob = web_sys::MutationObserver::new(cb.unchecked_ref())?;
    let init = web_sys::MutationObserverInit::new();
    init.set_subtree(true);
    init.set_child_list(true);
    init.set_character_data(true);
    ob.observe_with_options(&root, &init)?;
    Ok(())
}

/// Einmal beim Start aufrufen: ganze Seite ersetzen und beobachten
#[wasm_bindgen]
pub fn emoji_init(host: JsValue) -> Result<(), JsValue> {
    let body: web_sys::Node = doc().body().ok_or_else(|| terr("no body"))?.into();
    fix_tree(&G(host.clone()), &body)?;
    emoji_watch(host, body)
}
