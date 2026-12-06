//! RECHTE SEITE VERDRAHTEN ALS RUST-TEIL (Schalter „Rust“) – wie der zweite Teil von `src/ui/rightPanel.ts`:
//! - Bögen (G2/G3) und Vorschub in Kurven: Haken + Wert, gemerkt (cnc_craft_arc_fit / cnc_craft_feed_adapt). Rust ändert
//!   die Einstellungs-Objekte von arcFit.ts / feedAdapt.ts direkt, die G-Code-Erzeugung liest sie wie bisher
//! - „Erweitert“ offen oder zu (gemerkt), Reiter umschalten
//! - Konsole ein-/ausklappen (gemerkt). Zugeklappt: Zähler für neue Meldungen, bei Fehlern/Alarm geht sie von selbst auf;
//!   die letzte Meldung steht (nur als Text) in der Kopfzeile
//! - Verbindung nach dem Verbinden zuklappen, nach dem Trennen aufklappen; Aktiv-Markierung der Bahn-Korrektur-Knöpfe
use crate::gcodelint::js_trim;
use crate::jsmath::{js_num, js_round};
use js_sys::{Function, Reflect};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlInputElement};

const CONSOLE_KEY: &str = "cnc_craft_console_collapsed";
const ADV_KEY: &str = "cnc_craft_mill_advanced";
const ARC_KEY: &str = "cnc_craft_arc_fit";
const FEED_KEY: &str = "cnc_craft_feed_adapt";
/// Meldungen, bei denen die zugeklappte Konsole von selbst aufgeht (alle Sprachen) – gleicher Ausdruck wie in rightPanel.ts
const ERROR_RE: &str = "error|fehler|erreur|errore|fout|błąd|alarm|⚠|❌|⛔";
const MACHINE_EVENT: &str = "cnc-machine";
const CAM_MODES: [&str; 7] = ["part", "hole", "engrave", "pocket", "vcarve", "drill", "face"];
const ARC_TOL_MIN: f64 = 0.001;
const ARC_TOL_MAX: f64 = 0.1;

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().unwrap().local_storage().ok().flatten()
}
fn store(key: &str, v: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, v);
    }
}
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}
fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn input(root: &Element, sel: &str) -> Result<HtmlInputElement, JsValue> {
    Ok(root.query_selector(sel)?.ok_or_else(|| JsValue::from_str(sel))?.unchecked_into())
}
/// `String(v)` einer JS-Zahl (oder was immer im Feld steht)
fn js_string(v: &JsValue) -> String {
    match v.as_f64() {
        Some(n) => js_num(n),
        None => js_sys::JsString::from(v.clone()).into(),
    }
}
/// `localStorage.setItem(key, JSON.stringify(obj))`
fn save_obj(key: &str, obj: &JsValue) {
    if let Some(s) = js_sys::JSON::stringify(obj).ok().and_then(|s| s.as_string()) {
        store(key, &s);
    }
}

/// Haken + Zahlenfeld einer Einstellung: zeigen, bei Änderung übernehmen und merken.
/// on_key/val_key: Namen im Objekt, accept(v) → neuer Wert oder None (dann bleibt der alte)
fn setting(
    root: &Element,
    obj: JsValue,
    on_sel: &str,
    val_sel: &str,
    val_key: &'static str,
    key: &'static str,
    accept: fn(f64) -> Option<f64>,
) -> Result<(), JsValue> {
    let (on_el, val_el) = (input(root, on_sel)?, input(root, val_sel)?);
    let show = {
        let (obj, on_el, val_el) = (obj.clone(), on_el.clone(), val_el.clone());
        Rc::new(move || {
            let on = get(&obj, "on").is_truthy();
            on_el.set_checked(on);
            val_el.set_value(&js_string(&get(&obj, val_key)));
            val_el.set_disabled(!on);
        })
    };
    show();
    {
        let (obj, on_el2, show) = (obj.clone(), on_el.clone(), show.clone());
        on(&on_el, "change", move |_: web_sys::Event| {
            set(&obj, "on", JsValue::from_bool(on_el2.checked()));
            save_obj(key, &obj);
            show();
        });
    }
    let val_el2 = val_el.clone();
    on(&val_el, "change", move |_: web_sys::Event| {
        if let Some(v) = accept(js_sys::parse_float(&val_el2.value())) {
            set(&obj, val_key, JsValue::from_f64(v));
        }
        save_obj(key, &obj);
        show();
    });
    Ok(())
}

/// Verdrahten. container: die rechte Seite (Gerüst steht schon), host: {arcFit, feedAdapt (die Einstellungs-Objekte),
/// sectionOpen(key, open) (setSectionOpen aus ui.ts), t(key) → Text}
#[wasm_bindgen]
pub fn right_panel_wire(container: HtmlElement, host: JsValue) -> Result<(), JsValue> {
    let root: &Element = container.as_ref();

    // Bögen: Toleranz > 0, in die Grenzen geholt; Vorschub in Kurven: Prozent 10…100, gerundet
    setting(root, get(&host, "arcFit"), "#arc-fit-on", "#arc-fit-tol", "tol", ARC_KEY, |v| {
        (v.is_finite() && v > 0.0).then(|| v.min(ARC_TOL_MAX).max(ARC_TOL_MIN))
    })?;
    setting(
        root,
        get(&host, "feedAdapt"),
        "#feed-adapt-on",
        "#feed-adapt-min",
        "minPct",
        FEED_KEY,
        |v| v.is_finite().then(|| js_round(v).min(100.0).max(10.0)),
    )?;

    // „Erweitert“ offen oder zu: gemerkt
    let adv: web_sys::HtmlDetailsElement = root.query_selector("#rp-adv-mill")?.ok_or("#rp-adv-mill")?.unchecked_into();
    adv.set_open(storage().and_then(|s| s.get_item(ADV_KEY).ok().flatten()).as_deref() == Some("1"));
    {
        let adv2 = adv.clone();
        on(&adv, "toggle", move |_: web_sys::Event| {
            store(ADV_KEY, if adv2.open() { "1" } else { "0" })
        });
    }

    // Reiter umschalten
    let tabs = root.query_selector_all(".rp-tab")?;
    for i in 0..tabs.length() {
        let Some(tab) = tabs.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let (tabs, root, tab2) = (tabs.clone(), container.clone(), tab.clone());
        on(&tab, "click", move |_: web_sys::MouseEvent| {
            for j in 0..tabs.length() {
                if let Some(x) = tabs.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                    let _ = x.class_list().toggle_with_force("active", &x == AsRef::<Element>::as_ref(&tab2));
                }
            }
            let want = tab2.dataset().get("rp");
            if let Ok(pages) = root.query_selector_all(".rp-page") {
                for j in 0..pages.length() {
                    if let Some(p) = pages.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                        let _ = p.class_list().toggle_with_force("active", want.as_deref() == Some(p.id().as_str()));
                    }
                }
            }
        });
    }

    // Konsole ein-/ausklappen (gemerkt). Zugeklappt: Zähler für neue Meldungen, bei Fehlern/Alarm geht sie von selbst auf
    let con: Element = root.query_selector("#rp-console")?.ok_or("#rp-console")?;
    let badge: Element = root.query_selector("#rp-console-new")?.ok_or("#rp-console-new")?;
    let unseen = Rc::new(Cell::new(0u32));
    let set_collapsed = {
        let (con, badge, unseen) = (con.clone(), badge.clone(), unseen.clone());
        Rc::new(move |c: bool| {
            let _ = con.class_list().toggle_with_force("collapsed", c);
            if !c {
                unseen.set(0);
                badge.set_text_content(Some(""));
            }
            store(CONSOLE_KEY, if c { "1" } else { "0" });
        })
    };
    // Zu Beginn zugeklappt: die letzte Meldung steht in der Kopfzeile
    let start_collapsed = storage().and_then(|s| s.get_item(CONSOLE_KEY).ok().flatten()).as_deref() != Some("0");
    let _ = con.class_list().toggle_with_force("collapsed", start_collapsed);
    {
        let (con, set_collapsed) = (con.clone(), set_collapsed.clone());
        let toggle = root.query_selector("#rp-console-toggle")?.ok_or("#rp-console-toggle")?;
        on(&toggle, "click", move |_: web_sys::MouseEvent| {
            set_collapsed(!con.class_list().contains("collapsed"))
        });
    }
    let last_line: Element = root.query_selector("#rp-console-last")?.ok_or("#rp-console-last")?;
    let tr: Function = get(&host, "t").dyn_into()?;
    last_line.set_text_content(tr.call1(&JsValue::NULL, &"rp.ready".into())?.as_string().as_deref());
    if let Some(log) = root.query_selector("#console-log")? {
        let re = js_sys::RegExp::new(ERROR_RE, "i");
        let log2: Element = log.clone();
        let cb = Closure::<dyn FnMut(js_sys::Array)>::new(move |recs: js_sys::Array| {
            let mut added: Vec<String> = Vec::new();
            for r in recs.iter() {
                let nodes = r.unchecked_into::<web_sys::MutationRecord>().added_nodes();
                for k in 0..nodes.length() {
                    added.push(nodes.item(k).and_then(|n| n.text_content()).unwrap_or_default());
                }
            }
            if added.is_empty() {
                return;
            }
            let all = added.join("\n");
            // nur als Text: Meldungen können Antworten vom Board enthalten
            if let Some(text) = all.split('\n').map(js_trim).filter(|l| !l.is_empty()).last() {
                last_line.set_text_content(Some(text));
            }
            if !con.class_list().contains("collapsed") {
                return;
            }
            if added.iter().any(|x| re.test(x)) {
                set_collapsed(false);
                log2.set_scroll_top(log2.scroll_height());
                return;
            }
            unseen.set(unseen.get() + added.len() as u32);
            let n = unseen.get();
            badge.set_text_content(Some(&format!("{}{}", n.min(99), if n > 99 { "+" } else { "" })));
        })
        .into_js_value();
        let obs = web_sys::MutationObserver::new(cb.unchecked_ref())?;
        let init = web_sys::MutationObserverInit::new();
        init.set_child_list(true);
        obs.observe_with_options(&log, &init)?;
    }

    // Verbindung: nach dem Verbinden zuklappen, nach dem Trennen wieder aufklappen (nicht gemerkt)
    let section: Function = get(&host, "sectionOpen").dyn_into()?;
    on(&web_sys::window().unwrap(), MACHINE_EVENT, move |e: web_sys::CustomEvent| {
        let ty = get(&e.detail(), "type").as_string();
        let open = match ty.as_deref() {
            Some("connected") => false,
            Some("disconnected") => true,
            _ => return,
        };
        let _ = section.call2(&JsValue::NULL, &"rp.connection".into(), &JsValue::from_bool(open));
    });

    // Aktiv-Markierung für die Bahn-Korrektur-Knöpfe
    let all_sel = CAM_MODES.iter().map(|m| format!("#cam-mode-{m}")).collect::<Vec<_>>().join(", ");
    for mode in CAM_MODES {
        let Some(btn) = root.query_selector(&format!("#cam-mode-{mode}"))? else {
            continue;
        };
        let (root, btn2, all_sel) = (container.clone(), btn.clone(), all_sel.clone());
        on(&btn, "click", move |_: web_sys::MouseEvent| {
            if let Ok(list) = root.query_selector_all(&all_sel) {
                for j in 0..list.length() {
                    if let Some(b) = list.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                        let _ = b.class_list().remove_1("cam-mode-active");
                    }
                }
            }
            let _ = btn2.class_list().add_1("cam-mode-active");
        });
    }
    Ok(())
}
