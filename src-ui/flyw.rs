//! AUFKLAPPENDE GRUPPEN IN DEN WERKZEUGLEISTEN ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/flyout.ts`:
//! Maus drüber (oder Klick bei Befehls-Gruppen) klappt die Liste auf, mit Symbol, Namen und Tastenkürzel (aus dem
//! Hinweis-Text, so gibt es keine zweite Übersetzung). Werkzeug-Gruppen zeigen das zuletzt benutzte Werkzeug (gemerkt in
//! cnc_craft_fly), auch nach einem Tastenkürzel. Die Knöpfe selbst baut die Leiste (src-wasm/panels.rs); data-tool/data-cmd
//! verbinden toolsHandler.ts bzw. commands.ts wie bisher.
use crate::gcodelint::{js_space, js_trim};
use crate::jsmath::{js_num, js_round};
use js_sys::Function;
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const KEY: &str = "cnc_craft_fly";

thread_local! {
    static OPEN: RefCell<Option<Element>> = const { RefCell::new(None) };
    static TIMER: Cell<i32> = const { Cell::new(0) };
    static T: RefCell<Option<Function>> = const { RefCell::new(None) };
}

fn window() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn document() -> web_sys::Document {
    window().document().unwrap()
}
fn t(k: &str) -> String {
    T.with(|f| {
        f.borrow()
            .as_ref()
            .and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_str(k)).ok())
            .and_then(|v| v.as_string())
    })
    .unwrap_or_else(|| k.to_string())
}

/// gemerkte Werkzeuge je Gruppe (wie `JSON.parse(localStorage[KEY] || "{}") || {}`)
fn load_last() -> Map<String, Value> {
    let raw = window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .unwrap_or_default();
    match serde_json::from_str::<Value>(if raw.is_empty() { "{}" } else { &raw }) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}
fn remember(group: &str, tool: &str) {
    let mut m = load_last();
    m.insert(group.to_string(), Value::String(tool.to_string()));
    if let Some(s) = window().local_storage().ok().flatten() {
        let _ = s.set_item(KEY, &Value::Object(m).to_string());
    }
}

/// Tastenkürzel aus dem Hinweis: `(Strg+…)`, ein Großbuchstabe, F-Taste, Entf/Del in Klammern (erste Stelle)
fn key_of(tip: &str) -> String {
    let c: Vec<char> = tip.chars().collect();
    for i in 0..c.len() {
        if c[i] != '(' {
            continue;
        }
        let rest: String = c[i + 1..].iter().collect();
        for pre in ["Strg+", "Ctrl+", "Cmd+", "Shift+", "Alt+"] {
            if let Some(after) = rest.strip_prefix(pre) {
                let body: Vec<char> = after.chars().take_while(|&x| x != '(' && x != ')').collect();
                let close = after.chars().nth(body.len());
                if (1..=16).contains(&body.len()) && close == Some(')') {
                    return format!("{pre}{}", body.iter().collect::<String>());
                }
            }
        }
        let r: Vec<char> = rest.chars().collect();
        if r.len() >= 2 && r[0].is_ascii_uppercase() && r[1] == ')' {
            return r[0].to_string();
        }
        if r.first() == Some(&'F') {
            let d: usize = r[1..].iter().take(2).take_while(|x| x.is_ascii_digit()).count();
            if d >= 1 && r.get(1 + d) == Some(&')') {
                return r[..1 + d].iter().collect();
            }
        }
        for w in ["Entf", "Del"] {
            if rest.starts_with(&format!("{w})")) {
                return w.to_string();
            }
        }
    }
    String::new()
}

/// Name aus dem Hinweis: Text bis „ – “, „: “ bzw. „ (“ (wie `split(/\s+[–—-]\s+|:\s|\s\(/)[0].trim()`)
fn name_of(tip: &str) -> String {
    let c: Vec<char> = tip.chars().collect();
    let mut cut = c.len();
    for i in 0..c.len() {
        if js_space(c[i]) {
            let mut j = i;
            while j < c.len() && js_space(c[j]) {
                j += 1;
            }
            if j < c.len() && matches!(c[j], '–' | '—' | '-') && j + 1 < c.len() && js_space(c[j + 1]) {
                cut = i;
                break;
            }
            if c.get(i + 1) == Some(&'(') {
                cut = i;
                break;
            }
        }
        if c[i] == ':' && c.get(i + 1).is_some_and(|&x| js_space(x)) {
            cut = i;
            break;
        }
    }
    let name = js_trim(&c[..cut].iter().collect::<String>()).to_string();
    if name.is_empty() {
        tip.to_string()
    } else {
        name
    }
}

fn each(root: &web_sys::Document, sel: &str, mut f: impl FnMut(HtmlElement)) {
    if let Ok(list) = root.query_selector_all(sel) {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                f(el);
            }
        }
    }
}

fn label_all() {
    let doc = document();
    each(&doc, ".fly-col-head", |h| {
        h.set_text_content(Some(&t(&format!("fly.grp.{}", h.dataset().get("grp").unwrap_or_default()))))
    });
    each(&doc, ".fly-item", |b| {
        let tip = b.get_attribute("data-tip").unwrap_or_default();
        let key = key_of(&tip);
        if let Ok(Some(l)) = b.query_selector(".fly-lbl") {
            l.set_text_content(Some(&name_of(&tip)));
        }
        if let Ok(Some(k)) = b.query_selector(".fly-kbd") {
            k.set_text_content(Some(&key));
            if let Ok(k) = k.dyn_into::<HtmlElement>() {
                let _ = if key.is_empty() {
                    k.style().set_property("display", "none")
                } else {
                    k.style().set_property("display", "")
                };
            }
        }
    });
}

/// Liste neben (bzw. unter) den Knopf legen, nicht über den Fensterrand
fn place(fly: &Element) {
    let (Ok(Some(btn)), Ok(Some(menu))) = (fly.query_selector("[data-fly-btn]"), fly.query_selector(".fly-menu")) else {
        return;
    };
    let Ok(menu) = menu.dyn_into::<HtmlElement>() else { return };
    let r = btn.get_bounding_client_rect();
    let _ = menu.style().set_property("left", "-9999px");
    let _ = menu.style().set_property("top", "0px");
    let m = menu.get_bounding_client_rect();
    let (x, y) = if fly.class_list().contains("fly-down") {
        (r.left(), r.bottom() + 4.0)
    } else {
        (r.right() + 6.0, r.top() - 6.0)
    };
    let num = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (iw, ih) = (num(window().inner_width()), num(window().inner_height()));
    let x = 4f64.max(x.min(iw - m.width() - 4.0));
    let y = 4f64.max(y.min(ih - m.height() - 4.0));
    let _ = menu.style().set_property("left", &format!("{}px", js_num(js_round(x))));
    let _ = menu.style().set_property("top", &format!("{}px", js_num(js_round(y))));
}

fn show(fly: &Element) {
    window().clear_timeout_with_handle(TIMER.with(|t| t.get()));
    if let Some(o) = OPEN.with(|o| o.borrow().clone()) {
        if &o != fly {
            let _ = o.class_list().remove_1("open");
        }
    }
    OPEN.with(|o| *o.borrow_mut() = Some(fly.clone()));
    let _ = fly.class_list().add_1("open");
    // Hinweis des Knopfs nicht über der Liste
    if let Some(tt) = document().get_element_by_id("app-tooltip") {
        let _ = tt.class_list().remove_1("visible");
    }
    place(fly);
}

fn hide(delay: i32) {
    window().clear_timeout_with_handle(TIMER.with(|t| t.get()));
    let Some(f) = OPEN.with(|o| o.borrow().clone()) else { return };
    let go = move || {
        let _ = f.class_list().remove_1("open");
        OPEN.with(|o| {
            let same = o.borrow().as_ref() == Some(&f);
            if same {
                *o.borrow_mut() = None;
            }
        });
    };
    if delay != 0 {
        let cb = Closure::once_into_js(go);
        let id = window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), delay)
            .unwrap_or(0);
        TIMER.with(|t| t.set(id));
    } else {
        go();
    }
}

fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    capture: bool,
    f: impl FnMut(E) + 'static,
) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback_and_bool(name, c.unchecked_ref(), capture);
}

/// Werkzeug gewechselt (auch per Taste): Gruppen-Knopf zeigt es und ist aktiv
fn tool_changed(name: &str) {
    each(&document(), ".fly", |fly| {
        let Ok(Some(btn)) = fly.query_selector("[data-fly-btn][data-tool]") else {
            return;
        };
        let Ok(Some(item)) = fly.query_selector(&format!(".fly-item[data-tool=\"{name}\"]")) else {
            return;
        };
        let _ = btn.set_attribute("data-tool", name);
        if let Ok(Some(old)) = btn.query_selector("svg, .ico") {
            old.remove();
        }
        // dasselbe Symbol wie im Eintrag, in Knopf-Größe
        if let Ok(Some(svg)) = item.query_selector(".fly-chip svg") {
            if let Ok(n) = svg.clone_node_with_deep(true) {
                if let Ok(n) = n.dyn_into::<Element>() {
                    let _ = n.set_attribute("width", "20");
                    let _ = n.set_attribute("height", "20");
                    let _ = btn.prepend_with_node_1(&n);
                }
            }
        }
        let _ = btn.class_list().add_1("active");
        remember(&fly.dataset().get("fly").unwrap_or_default(), name);
    });
}

/// Nach dem Einfügen der Leisten aufrufen. t(key): Übersetzung (Spalten-Überschriften)
#[wasm_bindgen]
pub fn fly_init(tr: Function) {
    T.with(|f| *f.borrow_mut() = Some(tr));
    label_all();
    each(&document(), ".fly", |fly| {
        let Ok(Some(btn)) = fly.query_selector("[data-fly-btn]") else {
            return;
        };
        let is_tool = btn.has_attribute("data-tool");
        let f2: Element = fly.clone().into();
        on(&fly, "mouseenter", false, move |_: web_sys::MouseEvent| show(&f2));
        on(&fly, "mouseleave", false, |_: web_sys::MouseEvent| hide(220));
        // Befehls-Gruppe: Klick klappt auf/zu (Trackpad, Touch); Werkzeug-Gruppe: Klick wählt das Werkzeug (toolsHandler)
        if !is_tool {
            let f2: Element = fly.clone().into();
            on(&btn, "click", false, move |_: web_sys::MouseEvent| {
                if f2.class_list().contains("open") {
                    hide(0)
                } else {
                    show(&f2)
                }
            });
        }
        if let Ok(items) = fly.query_selector_all(".fly-item") {
            for i in 0..items.length() {
                let Some(item) = items.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                    continue;
                };
                let group = fly.dataset().get("fly").unwrap_or_default();
                let it = item.clone();
                on(&item, "click", false, move |_: web_sys::MouseEvent| {
                    if is_tool {
                        remember(&group, &it.dataset().get("tool").unwrap_or_default());
                    }
                    hide(0);
                });
            }
        }
    });
    on(&document(), "mousedown", true, |e: web_sys::MouseEvent| {
        let node = e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok());
        if OPEN.with(|o| o.borrow().as_ref().is_some_and(|f| !f.contains(node.as_ref()))) {
            hide(0);
        }
    });
    on(&document(), "keydown", false, |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" {
            hide(0);
        }
    });
    on(&window(), "cnc-tool-changed", false, |e: web_sys::CustomEvent| {
        if let Some(name) = e.detail().as_string() {
            tool_changed(&name);
        }
    });
    on(&window(), "cnc-language-changed", false, |_: web_sys::Event| label_all());
}
