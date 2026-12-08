//! MAUS-ANBINDUNG DES ARBEITSBEREICHS – vorher src/mouseEngine.ts.
//! Zoom mit dem Mausrad (zur Mausposition hin), Rechtsklick-Menü, alles andere übernehmen die Werkzeuge
//! (editor/tools.ts). Die Hülle reicht deren Funktionen herein:
//! {initTools, onMouseDown, onMouseMove, onMouseUp, onDoubleClick, updateCursor, live, toWorld, openCanvasMenu}.
//! Nur Zeichnen/Bedienen der Zeichnung – nichts davon geht an die Maschine.
use crate::edcmd::jnum;
use crate::fixw::get;
use crate::gglue::{fcall, G};
use js_sys::{Function, Math, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AddEventListenerOptions, Element, HtmlCanvasElement, MouseEvent, WheelEvent};

thread_local! {
    /// Entwurf in 3D (editor/design3d.ts): rechnet die Maus auf die Zeichen-Ebene um; sein Bild liegt über der Zeichenfläche
    static PLANE: RefCell<Option<JsValue>> = const { RefCell::new(None) };
    static PLANE_EL: RefCell<Option<Element>> = const { RefCell::new(None) };
    /// Maustaste-gedrückt-Abruf der Zeichenfläche (auch auf das Bild der Ebene gelegt)
    static DOWN: RefCell<Option<Function>> = const { RefCell::new(None) };
}

fn down() -> Option<Function> {
    DOWN.with(|d| d.borrow().clone())
}

/// Ebene für die Maus setzen (null = normale Zeichenfläche)
#[wasm_bindgen]
pub fn set_plane_mouse(f: JsValue, el: Option<Element>) {
    let old = PLANE_EL.with(|p| p.borrow().clone());
    if let (Some(old), Some(d)) = (old, down()) {
        let _ = old.remove_event_listener_with_callback("mousedown", &d);
    }
    PLANE.with(|p| *p.borrow_mut() = if f.is_null() || f.is_undefined() { None } else { Some(f) });
    PLANE_EL.with(|p| *p.borrow_mut() = el.clone());
    if let (Some(el), Some(d)) = (el, down()) {
        let _ = el.add_event_listener_with_callback("mousedown", &d);
    }
}

/// clientX/clientY als Kommazahl (web_sys rundet sie sonst auf ganze Pixel)
fn cxy(e: &MouseEvent, k: &str) -> f64 {
    jnum(&get(e, k))
}

/// Mausposition in Canvas-Pixeln (oder auf der Ebene)
fn pos(canvas: &HtmlCanvasElement, e: &MouseEvent) -> Result<(JsValue, JsValue), JsValue> {
    if let Some(plane) = PLANE.with(|p| p.borrow().clone()) {
        let p = fcall(&plane, &JsValue::NULL, &[e.clone().into()], "plane")?;
        return Ok((get(&p, "x"), get(&p, "y")));
    }
    let r = canvas.get_bounding_client_rect();
    // Falls das Canvas per CSS skaliert ist: auf Canvas-Pixel umrechnen
    Ok((
        ((cxy(e, "clientX") - r.left()) * (canvas.width() as f64 / r.width())).into(),
        ((cxy(e, "clientY") - r.top()) * (canvas.height() as f64 / r.height())).into(),
    ))
}

fn listen(t: &web_sys::EventTarget, ev: &str, f: impl Fn(MouseEvent) + 'static) -> Function {
    let c = Closure::<dyn Fn(MouseEvent)>::new(f);
    let func: Function = c.into_js_value().unchecked_into();
    let _ = t.add_event_listener_with_callback(ev, &func);
    func
}

/// Maus an die Zeichenfläche hängen (einmal beim Start)
#[wasm_bindgen]
pub fn mouse_engine_init(canvas: HtmlCanvasElement, state: JsValue, redraw: Function, host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    g.c("initTools", &[canvas.clone().into(), redraw.clone().into()])?;
    let win = web_sys::window().unwrap();

    {
        let (cv, state, redraw) = (canvas.clone(), state.clone(), redraw.clone());
        let c = Closure::<dyn Fn(WheelEvent)>::new(move |e: WheelEvent| {
            e.prevent_default();
            let Ok((px, py)) = pos(&cv, &e) else { return };
            let (px, py) = (jnum(&px), jnum(&py));
            let n = |k: &str| jnum(&get(&state, k));
            let world_x = (px - n("offsetX")) / n("scale");
            let world_y = (py - n("offsetY")) / n("scale");
            let factor = if e.delta_y() < 0.0 { 1.15 } else { 1.0 / 1.15 };
            let scale = Math::min(200.0, Math::max(0.02, n("scale") * factor));
            let _ = Reflect::set(&state, &"scale".into(), &scale.into());
            let _ = Reflect::set(&state, &"offsetX".into(), &(px - world_x * n("scale")).into());
            let _ = Reflect::set(&state, &"offsetY".into(), &(py - world_y * n("scale")).into());
            let _ = redraw.call0(&JsValue::NULL);
        });
        let o = AddEventListenerOptions::new();
        o.set_passive(false);
        let _ = canvas.add_event_listener_with_callback_and_add_event_listener_options("wheel", c.as_ref().unchecked_ref(), &o);
        c.forget();
    }

    // wurde die Maustaste IM Canvas gedrückt?
    let pressed = Rc::new(Cell::new(false));

    let d = {
        let (cv, g, pressed) = (canvas.clone(), g.clone(), pressed.clone());
        let c = Closure::<dyn Fn(MouseEvent)>::new(move |e: MouseEvent| {
            pressed.set(true);
            // Eingabefeld verlassen, damit Tastenkürzel wieder funktionieren
            let doc = web_sys::window().unwrap().document().unwrap();
            if let Some(active) = doc.active_element() {
                let body: Option<Element> = doc.body().map(|b| b.into());
                if Some(&active) != body.as_ref() {
                    let _ = fcall(&get(&active, "blur"), &active, &[], "blur");
                }
            }
            let Ok((x, y)) = pos(&cv, &e) else { return };
            let _ = g.c("onMouseDown", &[e.into(), x, y]);
        });
        c.into_js_value().unchecked_into::<Function>()
    };
    DOWN.with(|s| *s.borrow_mut() = Some(d.clone()));
    let _ = canvas.add_event_listener_with_callback("mousedown", &d);

    // Bewegen und Loslassen auch außerhalb des Canvas verfolgen (z. B. beim Ziehen über den Rand)
    {
        let (cv, g, pressed) = (canvas.clone(), g.clone(), pressed.clone());
        listen(&win, "mousemove", move |e: MouseEvent| {
            let Ok((x, y)) = pos(&cv, &e) else { return };
            let r = cv.get_bounding_client_rect();
            let (cx, cy) = (cxy(&e, "clientX"), cxy(&e, "clientY"));
            let inside = cx >= r.left() && cx <= r.right() && cy >= r.top() && cy <= r.bottom();
            if inside || pressed.get() {
                let _ = g.c("onMouseMove", &[e.into(), x, y]);
            }
        });
    }
    {
        let (cv, g, pressed) = (canvas.clone(), g.clone(), pressed.clone());
        listen(&win, "mouseup", move |e: MouseEvent| {
            let Ok((x, y)) = pos(&cv, &e) else { return };
            if !pressed.get() {
                return;
            }
            pressed.set(false);
            let _ = g.c("onMouseUp", &[e.into(), x, y]);
        });
    }
    {
        let (cv, g) = (canvas.clone(), g.clone());
        listen(&canvas, "dblclick", move |e: MouseEvent| {
            let Ok((x, y)) = pos(&cv, &e) else { return };
            let _ = g.c("onDoubleClick", &[e.into(), x, y]);
            let _ = redraw.call0(&JsValue::NULL);
        });
    }
    {
        let (cv, g) = (canvas.clone(), g.clone());
        listen(&canvas, "contextmenu", move |e: MouseEvent| {
            e.prevent_default();
            let live = g.v("live");
            if !get(&live, "menuOk").is_truthy() {
                return;
            }
            let _ = Reflect::set(&live, &"menuOk".into(), &false.into());
            let Ok((x, y)) = pos(&cv, &e) else { return };
            let Ok(w) = g.c("toWorld", &[x.clone(), y.clone()]) else { return };
            let _ = g.c(
                "openCanvasMenu",
                &[get(&e, "clientX"), get(&e, "clientY"), x, y, get(&w, "x"), get(&w, "y")],
            );
        });
    }
    {
        let g = g.clone();
        listen(&canvas, "mouseenter", move |_: MouseEvent| {
            let _ = g.c("updateCursor", &[]);
        });
    }
    Ok(())
}
