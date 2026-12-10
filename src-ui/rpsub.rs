//! TABS OF THE RIGHT PANEL: the three main tabs (Object, Job, Machine) and the row of sub-tabs below them, so that a tab
//! does not hold a dozen sections at once. The skeleton is src-wasm/rightpanel.rs: `.rp-tab[data-rp]` ↔ `.rp-page`,
//! `.rp-subtab[data-sub]` ↔ `.rp-sub[data-sub]`.
//!
//! - A sub-tab whose sections are all hidden in this machine type (lathe, plotter, K40 …) disappears; with only one left
//!   the row is not shown at all.
//! - The sub-tab of each main tab is remembered while the program runs. A new start begins with "Connect".
//! - Job bar with Stop, position and console are outside: they stay visible whichever tab is open.
//! - Every switch sends EVENT: driving with a held key ends then (keyjog.rs), because its buttons are gone.
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

/// Sent to the window after every switch
pub const EVENT: &str = "cnc-rp-tab";

fn doc() -> Document {
    web_sys::window().unwrap().document().unwrap()
}
fn all(root: &Element, sel: &str) -> Vec<Element> {
    let Ok(list) = root.query_selector_all(sel) else { return Vec::new() };
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into().ok()).collect()
}
fn panel() -> Option<Element> {
    doc().get_element_by_id("dynamic-right-panel")
}
fn mark(els: &[Element], class: &str, yes: impl Fn(&Element) -> bool) {
    for e in els {
        let _ = e.class_list().toggle_with_force(class, yes(e));
    }
}
fn is(e: &Element, attr: &str, v: &str) -> bool {
    e.get_attribute(attr).as_deref() == Some(v)
}
fn switched(root: &Element) {
    if let Ok(Some(s)) = root.query_selector(".rp-scroll") {
        s.set_scroll_top(0);
    }
    if let Ok(e) = web_sys::Event::new(EVENT) {
        let _ = web_sys::window().unwrap().dispatch_event(&e);
    }
}

/// Open a main tab (id of the page)
fn show_page(root: &Element, id: &str) {
    mark(&all(root, ".rp-tab"), "active", |e| is(e, "data-rp", id));
    mark(&all(root, ".rp-subtabs"), "active", |e| is(e, "data-for", id));
    mark(&all(root, ".rp-page"), "active", |e| e.id() == id);
    switched(root);
}
/// Open a sub-tab inside its main tab; the main tab itself does not change
fn show_sub(root: &Element, name: &str) {
    let Some(bar) = all(root, ".rp-subtab").into_iter().find(|b| is(b, "data-sub", name)).and_then(|b| b.parent_element()) else { return };
    mark(&all(&bar, ".rp-subtab"), "active", |e| is(e, "data-sub", name));
    if let Some(page) = bar.get_attribute("data-for").and_then(|id| doc().get_element_by_id(&id)) {
        mark(&all(&page, ".rp-sub"), "active", |e| is(e, "data-sub", name));
    }
    switched(root);
}

/// Open the tab and sub-tab an element of the right panel is in (nothing happens for elements elsewhere)
pub fn reveal(el: &Element) {
    let (Some(root), Some(page)) = (panel(), el.closest(".rp-page").ok().flatten()) else { return };
    if let Some(name) = el.closest(".rp-sub").ok().flatten().and_then(|s| s.get_attribute("data-sub")) {
        show_sub(&root, &name);
    }
    show_page(&root, &page.id());
}
/// Open a sub-tab by its name together with its main tab
pub fn open(name: &str) {
    if let Some(s) = panel().and_then(|r| all(&r, ".rp-sub").into_iter().find(|s| is(s, "data-sub", name))) {
        reveal(&s);
    }
}

/// Which sub-tab has to be opened instead when the open one has nothing to show: the first that has
fn instead(shown: &[bool], active: Option<usize>) -> Option<usize> {
    match active {
        Some(i) if shown.get(i) == Some(&true) => None,
        _ => shown.iter().position(|s| *s),
    }
}

/// The parts of a sub-tab that count (the note "nothing selected" does not)
fn sections(sub: &Element) -> Vec<Element> {
    let c = sub.children();
    (0..c.length()).filter_map(|i| c.item(i)).filter(|e| !e.class_list().contains("rp-nosel")).collect()
}
/// What decides about visibility, as text: body classes (machine type, protocol) and class/style of every section
fn signature(root: &Element) -> String {
    let mut s = doc().body().map(|b| b.class_name()).unwrap_or_default();
    for sub in all(root, ".rp-sub") {
        for e in sections(&sub) {
            s.push('|');
            s.push_str(&e.class_name());
            s.push_str(&e.get_attribute("style").unwrap_or_default());
        }
    }
    s
}
fn displayed(e: &Element) -> bool {
    let st = web_sys::window().unwrap().get_computed_style(e).ok().flatten();
    st.and_then(|s| s.get_property_value("display").ok()).as_deref() != Some("none")
}
/// Hide sub-tabs without content
fn refresh(root: &Element) {
    // without a selection most of "Object" is hidden – that must not hide its sub-tab
    let obj = doc().get_element_by_id("rp-object");
    let nosel = obj.as_ref().is_some_and(|o| o.class_list().contains("no-sel"));
    if let (Some(o), true) = (&obj, nosel) {
        let _ = o.class_list().remove_1("no-sel");
    }
    let mut full: Vec<String> = Vec::new();
    for sub in all(root, ".rp-sub") {
        if sections(&sub).iter().any(displayed) {
            full.extend(sub.get_attribute("data-sub"));
        }
    }
    if let (Some(o), true) = (&obj, nosel) {
        let _ = o.class_list().add_1("no-sel");
    }
    for bar in all(root, ".rp-subtabs") {
        let tabs = all(&bar, ".rp-subtab");
        let shown: Vec<bool> = tabs.iter().map(|t| full.iter().any(|n| is(t, "data-sub", n))).collect();
        for (t, s) in tabs.iter().zip(&shown) {
            let _ = t.unchecked_ref::<HtmlElement>().style().set_property("display", if *s { "" } else { "none" });
        }
        let _ = bar.class_list().toggle_with_force("solo", shown.iter().filter(|s| **s).count() < 2);
        let active = tabs.iter().position(|t| t.class_list().contains("active"));
        if let Some(name) = instead(&shown, active).and_then(|i| tabs[i].get_attribute("data-sub")) {
            show_sub(root, &name);
        }
    }
}

fn on_click(el: &Element, f: impl FnMut(web_sys::Event) + 'static) {
    let c = Closure::<dyn FnMut(web_sys::Event)>::new(f).into_js_value();
    let _ = el.add_event_listener_with_callback("click", c.unchecked_ref());
}

/// Bind the tabs (once at the start, from rpwire.rs)
pub fn wire(root: &Element) -> Result<(), JsValue> {
    for (sel, attr, show) in
        [(".rp-tab", "data-rp", show_page as fn(&Element, &str)), (".rp-subtab", "data-sub", show_sub as fn(&Element, &str))]
    {
        for tab in all(root, sel) {
            let (root, name) = (root.clone(), tab.get_attribute(attr).unwrap_or_default());
            on_click(&tab, move |_| show(&root, &name));
        }
    }
    refresh(root);

    // machine type, protocol or a section changed: look again – only when something really is different
    let last = Rc::new(RefCell::new(signature(root)));
    let r2 = root.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        let now = signature(&r2);
        if *last.borrow() != now {
            *last.borrow_mut() = now;
            refresh(&r2);
        }
    })
    .into_js_value();
    let obs = web_sys::MutationObserver::new(cb.unchecked_ref())?;
    let attrs = web_sys::MutationObserverInit::new();
    attrs.set_attributes(true);
    attrs.set_attribute_filter(&js_sys::Array::of2(&"class".into(), &"style".into()));
    let kids = web_sys::MutationObserverInit::new();
    kids.set_child_list(true);
    if let Some(b) = doc().body() {
        obs.observe_with_options(&b, &attrs)?;
    }
    for sub in all(root, ".rp-sub") {
        obs.observe_with_options(&sub, &kids)?;
        for e in sections(&sub) {
            obs.observe_with_options(&e, &attrs)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::instead;

    #[test]
    fn an_empty_sub_tab_gives_way_to_the_first_full_one() {
        assert_eq!(instead(&[true, true], Some(1)), None);
        assert_eq!(instead(&[true, false, true], Some(1)), Some(0));
        assert_eq!(instead(&[false, true], Some(0)), Some(1));
        assert_eq!(instead(&[false, true], None), Some(1));
        assert_eq!(instead(&[false, false], Some(0)), None);
    }
}
