//! GRIFFE ZUM BREITER-/HÖHER-ZIEHEN ALS RUST-TEIL (Schalter „Rust“) – wie `src/ui/panelResize.ts`:
//! - am linken Rand des rechten Panels (CAM und Simulation): ziehen = Breite, Doppelklick = Standardbreite. Die Breite
//!   steht in der CSS-Variable --rp-w am Layout und wird je Bereich gespeichert (cnc_craft_panel_w_<key>).
//! - an der Oberkante der Konsole: ziehen = Höhe, Doppelklick = Standardhöhe (cnc_craft_console_h).
//! Fenster kleiner gezogen: die gespeicherten Maße werden wieder in die Grenzen geholt.
use crate::jsmath::{js_num, js_round};
use js_sys::Function;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, PointerEvent};

/// schmaler wird es unübersichtlich
const MIN_W: f64 = 320.0;
/// so viel Platz bleibt mindestens für die Zeichenfläche
const MIN_CANVAS: f64 = 360.0;
const KEY: &str = "cnc_craft_panel_w_";
/// Kopfzeile + ein paar Zeilen + Eingabe
const CON_MIN: f64 = 90.0;
/// so viel bleibt oben mindestens für die Einstellungen
const PANEL_KEEP: f64 = 180.0;
const CON_KEY: &str = "cnc_craft_console_h";

fn window() -> web_sys::Window {
    web_sys::window().unwrap()
}
fn body() -> HtmlElement {
    window().document().unwrap().body().unwrap()
}
fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}
/// `parseFloat(s) || 0`
fn num_or_0(s: &str) -> f64 {
    let v = js_sys::parse_float(s);
    if v.is_nan() {
        0.0
    } else {
        v
    }
}
fn load(key: &str) -> f64 {
    num_or_0(&storage().and_then(|s| s.get_item(key).ok().flatten()).unwrap_or_default())
}
/// `String(Math.round(v))`
fn round_str(v: f64) -> String {
    js_num(js_round(v))
}

/// Ereignis-Hörer dauerhaft anhängen (die Griffe bleiben, solange das Programm läuft)
fn on<E: wasm_bindgen::convert::FromWasmAbi + 'static>(target: &web_sys::EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let c = Closure::<dyn FnMut(E)>::new(f).into_js_value();
    let _ = target.add_event_listener_with_callback(name, c.unchecked_ref());
}

/// Griff-Element mit Tooltip, der beim Sprachwechsel neu gesetzt wird
fn grip(class: &str, orientation: &str, tip: Function) -> Result<HtmlElement, JsValue> {
    let g: HtmlElement = window().document().unwrap().create_element("div")?.unchecked_into();
    g.set_class_name(class);
    g.set_attribute("role", "separator")?;
    g.set_attribute("aria-orientation", orientation)?;
    let set_tip = {
        let g = g.clone();
        move || g.set_title(&tip.call0(&JsValue::NULL).ok().and_then(|v| v.as_string()).unwrap_or_default())
    };
    set_tip();
    on(&window(), "cnc-language-changed", move |_: web_sys::Event| set_tip());
    Ok(g)
}

fn css_px(v: f64) -> String {
    format!("{}px", js_num(js_round(v)))
}

/// größte erlaubte Breite: Zeichenfläche (plus linke Werkzeugleiste) muss noch Platz haben
fn max_width(layout: &HtmlElement, panel: &HtmlElement) -> f64 {
    let kids = layout.children();
    let mut fixed = 0.0;
    for i in 0..kids.length() {
        let Some(el) = kids.item(i) else { continue };
        if &el != AsRef::<web_sys::Element>::as_ref(panel) && el.class_list().contains("tool-strip") {
            fixed += el.get_bounding_client_rect().width();
        }
    }
    MIN_W.max(layout.client_width() as f64 - fixed - MIN_CANVAS)
}

fn apply(layout: &HtmlElement, panel: &HtmlElement, w: f64) {
    if w > 0.0 {
        let max = max_width(layout, panel);
        let _ = layout.style().set_property("--rp-w", &css_px(w.max(MIN_W).min(max)));
    } else {
        let _ = layout.style().remove_property("--rp-w");
    }
    // Zeichenflächen neu einpassen
    if let Ok(ev) = web_sys::Event::new("resize") {
        let _ = window().dispatch_event(&ev);
    }
}

/// Griff an das rechte Panel hängen. layout: Grid-Container (.main-content bzw. .sim-layout), panel: das rechte Panel
/// darin, key: Name zum Speichern ("cam", "sim"), tip(): Tooltip in der eingestellten Sprache
#[wasm_bindgen]
pub fn panel_resizer(layout: Option<HtmlElement>, panel: Option<HtmlElement>, key: &str, tip: Function) -> Result<(), JsValue> {
    let (Some(layout), Some(panel)) = (layout, panel) else {
        return Ok(());
    };
    if panel.query_selector(":scope > .panel-resizer")?.is_some() {
        return Ok(());
    }
    panel.class_list().add_1("has-resizer")?;
    let g = grip("panel-resizer", "vertical", tip)?;
    panel.prepend_with_node_1(&g)?;
    let store_key = format!("{KEY}{key}");
    let saved = Rc::new(Cell::new(load(&store_key)));
    if saved.get() != 0.0 {
        apply(&layout, &panel, saved.get());
    }
    // laufendes Ziehen: (Startpunkt x, Startbreite)
    let drag: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));

    {
        let (g2, panel, drag) = (g.clone(), panel.clone(), drag.clone());
        on(&g, "pointerdown", move |e: PointerEvent| {
            if e.button() != 0 {
                return;
            }
            e.prevent_default();
            let _ = g2.set_pointer_capture(e.pointer_id());
            drag.set(Some((e.client_x() as f64, panel.get_bounding_client_rect().width())));
            let _ = body().class_list().add_1("panel-resizing");
            let _ = g2.class_list().add_1("active");
        });
    }
    {
        let (layout, panel, drag, saved) = (layout.clone(), panel.clone(), drag.clone(), saved.clone());
        on(&g, "pointermove", move |e: PointerEvent| {
            let Some((start_x, start_w)) = drag.get() else { return };
            // Griff links am Panel: nach links ziehen = breiter
            saved.set(start_w + (start_x - e.client_x() as f64));
            apply(&layout, &panel, saved.get());
        });
    }
    for name in ["pointerup", "pointercancel"] {
        let (g2, panel, drag, saved, store_key) = (g.clone(), panel.clone(), drag.clone(), saved.clone(), store_key.clone());
        on(&g, name, move |_: PointerEvent| {
            if drag.take().is_none() {
                return;
            }
            let _ = body().class_list().remove_1("panel-resizing");
            let _ = g2.class_list().remove_1("active");
            saved.set(panel.get_bounding_client_rect().width());
            if let Some(s) = storage() {
                let _ = if saved.get() > 0.0 {
                    s.set_item(&store_key, &round_str(saved.get()))
                } else {
                    s.remove_item(&store_key)
                };
            }
        });
    }
    {
        let (layout, panel, saved) = (layout.clone(), panel.clone(), saved.clone());
        on(&g, "dblclick", move |_: web_sys::MouseEvent| {
            saved.set(0.0);
            if let Some(s) = storage() {
                let _ = s.remove_item(&store_key);
            }
            apply(&layout, &panel, 0.0);
        });
    }
    // Fenster kleiner gezogen: gespeicherte Breite wieder in die Grenzen holen
    on(&window(), "resize", move |_: web_sys::Event| {
        if saved.get() == 0.0 || body().class_list().contains("panel-resizing") {
            return;
        }
        let cur = num_or_0(&layout.style().get_property_value("--rp-w").unwrap_or_default());
        let want = saved.get().max(MIN_W).min(max_width(&layout, &panel));
        if (cur - want).abs() > 1.0 {
            let _ = layout.style().set_property("--rp-w", &css_px(want));
        }
    });
    Ok(())
}

/// Griff an die Oberkante der Konsole im rechten Panel hängen
#[wasm_bindgen]
pub fn console_resizer(con: Option<HtmlElement>, tip: Function) -> Result<(), JsValue> {
    let Some(con) = con else { return Ok(()) };
    if con.query_selector(":scope > .console-resizer")?.is_some() {
        return Ok(());
    }
    let Some(panel) = con.parent_element().and_then(|p| p.dyn_into::<HtmlElement>().ok()) else {
        return Ok(());
    };
    let g = grip("console-resizer", "horizontal", tip)?;
    con.prepend_with_node_1(&g)?;
    let saved = Rc::new(Cell::new(load(CON_KEY)));
    let apply = {
        let con = con.clone();
        move |h: f64| {
            if h > 0.0 {
                let top = CON_MIN.max(panel.client_height() as f64 - PANEL_KEEP);
                let _ = con.style().set_property("height", &css_px(h.max(CON_MIN).min(top)));
            } else {
                let _ = con.style().remove_property("height");
            }
        }
    };
    if saved.get() != 0.0 {
        apply(saved.get());
    }
    let drag: Rc<Cell<Option<(f64, f64)>>> = Rc::new(Cell::new(None));
    {
        let (g2, con, drag) = (g.clone(), con.clone(), drag.clone());
        on(&g, "pointerdown", move |e: PointerEvent| {
            if e.button() != 0 || con.class_list().contains("collapsed") {
                return;
            }
            e.prevent_default();
            let _ = g2.set_pointer_capture(e.pointer_id());
            drag.set(Some((e.client_y() as f64, con.get_bounding_client_rect().height())));
            let _ = body().class_list().add_1("panel-resizing-v");
            let _ = g2.class_list().add_1("active");
        });
    }
    {
        let (drag, saved, apply) = (drag.clone(), saved.clone(), apply.clone());
        on(&g, "pointermove", move |e: PointerEvent| {
            let Some((start_y, start_h)) = drag.get() else { return };
            saved.set(start_h + (start_y - e.client_y() as f64));
            apply(saved.get());
        });
    }
    for name in ["pointerup", "pointercancel"] {
        let (g2, con, drag, saved) = (g.clone(), con.clone(), drag.clone(), saved.clone());
        on(&g, name, move |_: PointerEvent| {
            if drag.take().is_none() {
                return;
            }
            let _ = body().class_list().remove_1("panel-resizing-v");
            let _ = g2.class_list().remove_1("active");
            saved.set(con.get_bounding_client_rect().height());
            if let Some(s) = storage() {
                let _ = s.set_item(CON_KEY, &round_str(saved.get()));
            }
        });
    }
    {
        let (saved, apply) = (saved.clone(), apply.clone());
        on(&g, "dblclick", move |_: web_sys::MouseEvent| {
            saved.set(0.0);
            if let Some(s) = storage() {
                let _ = s.remove_item(CON_KEY);
            }
            apply(0.0);
        });
    }
    // Fenster niedriger gezogen: gespeicherte Höhe in die Grenzen holen
    on(&window(), "resize", move |_: web_sys::Event| {
        if saved.get() != 0.0 {
            apply(saved.get());
        }
    });
    Ok(())
}
