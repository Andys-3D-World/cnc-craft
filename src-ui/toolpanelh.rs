//! SCHWEBENDES WERKZEUG-FENSTER: ABLAUF IN RUST – vorher src/ui/toolPanel.ts.
//!
//! Für Werkzeuge mit Live-Vorschau auf der Zeichenfläche: kein abgedunkelter Hintergrund, die Zeichnung bleibt sichtbar.
//! Beim Schließen verschwindet die Vorschau. Den Inhalt zeichnet toolpw.rs; hier entstehen der Rahmen, die Tasten
//! (Escape schließt, Enter übernimmt) und das Objekt `panel` ($, num, check, info, close) für die Aufrufer.
use crate::edcmd::{jnum, jstr, listen};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1, fr2};
use js_sys::{Function, Promise, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const CSS: &str = "position:fixed;right:300px;top:96px;z-index:4000;width:320px;max-width:calc(100vw - 16px);max-height:calc(100vh - 110px);overflow:auto;box-sizing:border-box;background:var(--bg-panel);border:1px solid var(--border-color);border-radius:12px;padding:16px;color:var(--text-main);display:flex;flex-direction:column;gap:10px;font-family:var(--font-ui);box-shadow:0 12px 40px rgba(0,0,0,0.55);";

fn pf(v: &JsValue) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"parseFloat".into()).unwrap().unchecked_into();
    jnum(&f.call1(&JsValue::NULL, &jstr(v).into()).unwrap_or(JsValue::from(f64::NAN)))
}
/// `el.querySelector(q)` (null, wenn nicht da)
fn qs(el: &web_sys::Element, q: &JsValue) -> R<JsValue> {
    Ok(el.query_selector(&jstr(q))?.map(JsValue::from).unwrap_or(JsValue::NULL))
}
/// `o.f?.(args)`
fn opt_call(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f = get(o, k);
    if f.is_null() || f.is_undefined() {
        return Ok(JsValue::UNDEFINED);
    }
    fcall(&f, &JsValue::NULL, args, k)
}

struct Tp {
    el: web_sys::HtmlElement,
    o: JsValue,
    clear: JsValue,
    closed: Cell<bool>,
    panel: RefCell<JsValue>,
}
impl Tp {
    fn close(&self) -> R<()> {
        if self.closed.get() {
            return Ok(());
        }
        self.closed.set(true);
        self.el.remove();
        fcall(&self.clear, &JsValue::NULL, &[], "clearLivePreview")?;
        opt_call(&self.o, "onClose", &[])?;
        fcall(&get(&self.o, "redraw"), &JsValue::NULL, &[], "redraw")?;
        Ok(())
    }
    fn change(&self) -> R<()> {
        if !self.closed.get() {
            let p = self.panel.borrow().clone();
            fcall(&get(&self.o, "onChange"), &JsValue::NULL, &[p], "onChange")?;
            fcall(&get(&self.o, "redraw"), &JsValue::NULL, &[], "redraw")?;
        }
        Ok(())
    }
}
/// `if ((await o.onOk(panel)) !== false) close()`
fn ok(tp: &Rc<Tp>) {
    let tp = tp.clone();
    let p = tp.panel.borrow().clone();
    let r = fcall(&get(&tp.o, "onOk"), &JsValue::NULL, &[p], "onOk");
    spawn_local(async move {
        let Ok(v) = r else { return };
        let Ok(v) = JsFuture::from(Promise::resolve(&v)).await else { return };
        if v != JsValue::FALSE {
            let _ = tp.close();
        }
    });
}

/// Fenster öffnen; gibt `panel` zurück (el, $, num, check, info, close)
#[wasm_bindgen]
pub fn tool_panel_open(host: JsValue, o: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let doc = web_sys::window().unwrap().document().unwrap();
    if let Some(old) = doc.query_selector(".tool-panel")? {
        old.dispatch_event(&web_sys::Event::new("tool-panel-close")?)?;
    }
    let el: web_sys::HtmlElement = doc.create_element("div")?.unchecked_into();
    el.set_id(&jstr(&get(&o, "id")));
    el.set_class_name("tool-panel");
    el.style().set_css_text(CSS);
    // den Inhalt zeichnet toolpw.rs; body (HTML) wird nicht mehr gebraucht
    let rust = get(&o, "rust");
    let rust = if rust.is_null() || rust.is_undefined() {
        let items = get(&o, "items");
        let items = if items.is_null() || items.is_undefined() {
            js_sys::Array::new().into()
        } else {
            items
        };
        obj(&[("body", "form".into()), ("data", items)])
    } else {
        rust
    };
    let frame = obj(&[
        ("icon", g.c("icon", &[get(&o, "ico"), 18.into()])?),
        ("title", get(&o, "title")),
        ("ok", get(&o, "ok")),
        ("cancel", g.t("dlg.cancel")?),
    ]);
    let body = pget(&rust, "body")?;
    let data = stringify(&get(&rust, "data"))?;
    crate::toolpw::mount_tool_panel(el.clone(), &stringify(&frame)?, &jstr(&body), &data)?;
    set(&el, "__rust", true);
    doc.body().unwrap().append_child(&el)?;

    let tp = Rc::new(Tp {
        el: el.clone(),
        o,
        clear: g.v("clearLivePreview"),
        closed: Cell::new(false),
        panel: RefCell::new(JsValue::NULL),
    });
    let e: web_sys::Element = el.clone().into();
    let dollar = {
        let e = e.clone();
        fr1(move |q| qs(&e, &q))
    };
    let num = {
        let e = e.clone();
        fr2(move |q, fallback| {
            let v = pf(&pget(&qs(&e, &q)?, "value")?);
            let fb = if fallback.is_undefined() { 0.into() } else { fallback };
            Ok(if v.is_finite() { v.into() } else { fb })
        })
    };
    let check = {
        let e = e.clone();
        fr1(move |q| pget(&qs(&e, &q)?, "checked"))
    };
    let info = {
        let e = e.clone();
        fr2(move |text, warn| {
            let i = qs(&e, &".tp-info".into())?;
            if i.is_null() || i.is_undefined() {
                return Err(terr(&format!("Cannot set properties of {} (setting 'textContent')", jstr(&i))));
            }
            set(&i, "textContent", text);
            let color = if warn.is_truthy() { "var(--lt-amber, #ffb454)" } else { "var(--text-muted)" };
            set(&pget(&i, "style")?, "color", color);
            Ok(JsValue::UNDEFINED)
        })
    };
    let close = {
        let tp = tp.clone();
        fr0(move || tp.close().map(|_| JsValue::UNDEFINED))
    };
    let panel = obj(&[
        ("el", el.clone().into()),
        ("$", dollar),
        ("num", num),
        ("check", check),
        ("info", info),
        ("close", close),
    ]);
    *tp.panel.borrow_mut() = panel.clone();

    let ej: JsValue = el.clone().into();
    let t = tp.clone();
    listen(&ej, "tool-panel-close", move |_| {
        let _ = t.close();
    });
    for ev in ["input", "change"] {
        let t = tp.clone();
        listen(&ej, ev, move |_| {
            let _ = t.change();
        });
    }
    let t = tp.clone();
    listen(&ej, "keydown", move |e| {
        let _ = mc(&e, "stopPropagation", &[]); // Tastenkürzel des Editors nicht auslösen
        let key = get(&e, "key");
        if key == JsValue::from("Escape") {
            let _ = t.close();
        }
        if key == JsValue::from("Enter") {
            let target = get(&e, "target");
            let tag = jstr(&get(&target, "tagName"));
            let in_search = mc(&target, "closest", &[".fp-search".into()]).map(|x| x.is_truthy()).unwrap_or(false);
            if tag != "BUTTON" && tag != "TEXTAREA" && !in_search {
                ok(&t);
            }
        }
    });
    let cancel = qs(&e, &".tp-cancel".into())?;
    let t = tp.clone();
    let on_cancel = Closure::<dyn FnMut()>::new(move || {
        let _ = t.close();
    })
    .into_js_value();
    mc(&cancel, "addEventListener", &["click".into(), on_cancel])?;
    let okb = qs(&e, &".tp-ok".into())?;
    let t = tp.clone();
    let on_ok = Closure::<dyn FnMut()>::new(move || ok(&t)).into_js_value();
    mc(&okb, "addEventListener", &["click".into(), on_ok])?;
    tp.change()?;
    Ok(panel)
}
