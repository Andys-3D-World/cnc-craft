//! SPERRZONE: ABLAUF IN RUST – vorher src/ui/keepOutDialog.ts.
//!
//! Gewählte Rechtecke/Kreise werden zu Sperrzonen (nicht gefräst, im G-Code per Z umfahren) – oder wieder normal.
//! Prüfen, Setzen und Merken der Werte laufen hier; das Fenster zeichnet keepw.rs.
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1, fr2};
use js_sys::{Function, Object, Reflect, Set, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const KEY: &str = "cnc_craft_keepout_defaults";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn pf(v: &JsValue) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"parseFloat".into()).unwrap().unchecked_into();
    jnum(&f.call1(&JsValue::NULL, &jstr(v).into()).unwrap_or(JsValue::from(f64::NAN)))
}
fn fixed1(v: f64) -> R<JsValue> {
    mc(&v.into(), "toFixed", &[1.into()])
}

/// gemerkte Werte (Höhe, Abstand), sonst Standard
fn defaults(g: &G) -> (JsValue, JsValue) {
    let d = storage()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .map(|s| JSON::parse(&s).unwrap_or(JsValue::NULL))
        .unwrap_or(JsValue::NULL);
    let fin = |v: &JsValue| v.as_f64().is_some_and(|x| x.is_finite());
    if d.is_truthy() && fin(&get(&d, "height")) && fin(&get(&d, "margin")) {
        return (get(&d, "height"), get(&d, "margin"));
    }
    (g.v("KEEP_HEIGHT"), g.v("KEEP_MARGIN"))
}

struct Ko {
    g: G,
    log: JsValue,
    on_change: JsValue,
    usable: Vec<JsValue>,
    any_on: bool,
    hv: RefCell<JsValue>,
    mv: RefCell<JsValue>,
    cb: RefCell<JsValue>,
}
impl Ko {
    fn safe(&self, text: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(&obj(&[("safe", text)]))?.into()], "cb").map(|_| ())
    }
    fn show_safe(&self) -> R<()> {
        let (a, b) = (pf(&self.hv.borrow()), pf(&self.mv.borrow()));
        let text = if a.is_finite() && b.is_finite() {
            self.g.tw("ko.safe", &[("z", fixed1(a + b)?)])?
        } else {
            "".into()
        };
        self.safe(text)
    }
    fn log(&self, m: JsValue) -> R<()> {
        fcall(&self.log, &JsValue::NULL, &[m], "log").map(|_| ())
    }
    fn done(&self) -> R<()> {
        crate::keepw::close_keepout();
        fcall(&self.on_change, &JsValue::NULL, &[], "onChange").map(|_| ())
    }
}

/// Fenster öffnen (gewählte geschlossene Formen), sonst Hinweis in der Konsole
#[wasm_bindgen]
pub fn keepout_open(host: JsValue, log: JsValue, on_change: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        let state = g.v("state");
        let ids = Set::new(&pget(&state, "selectedShapeIds")?);
        let mut usable = vec![];
        for s in items(&pget(&state, "shapes")?)?.iter() {
            if ids.has(&get(&s, "id")) && g.c("isClosedShape", &[s.clone()])?.is_truthy() {
                usable.push(s);
            }
        }
        // gezeichnete Rechtecke sind geschlossene Polylinien
        if usable.is_empty() {
            fcall(&log, &JsValue::NULL, &[g.t("ko.selectFirst")?], "log")?;
            return Ok(());
        }
        let (h, m) = if g.c("isKeepOut", &[usable[0].clone()])?.is_truthy() {
            let v = g.c("keepValues", &[usable[0].clone()])?;
            (get(&v, "height"), get(&v, "margin"))
        } else {
            defaults(&g)
        };
        let mut any_on = false;
        for s in &usable {
            if g.c("isKeepOut", &[s.clone()])?.is_truthy() {
                any_on = true;
                break;
            }
        }
        if let Some(e) = web_sys::window().unwrap().document().unwrap().get_element_by_id("keepout-overlay") {
            e.remove();
        }
        let texts: JsValue = Object::new().into();
        for k in ["ko.title", "ko.hint", "ko.height", "ko.margin", "ko.cancel", "ko.remove", "ko.apply"] {
            set(&texts, k, g.t(k)?);
        }
        let (hv, mv) = (jstr(&h), jstr(&m));
        let ko = Rc::new(Ko {
            g,
            log,
            on_change,
            usable,
            any_on,
            hv: RefCell::new(hv.clone().into()),
            mv: RefCell::new(mv.clone().into()),
            cb: RefCell::new(JsValue::NULL),
        });
        let k = ko.clone();
        let bind = fr1(move |f| {
            *k.cb.borrow_mut() = f;
            Ok(JsValue::UNDEFINED)
        });
        let k = ko.clone();
        let input = fr2(move |id, raw| {
            if id == JsValue::from("ko-height") {
                *k.hv.borrow_mut() = raw;
            } else if id == JsValue::from("ko-margin") {
                *k.mv.borrow_mut() = raw;
            } else {
                return Ok(JsValue::UNDEFINED);
            }
            k.show_safe()?;
            Ok(JsValue::UNDEFINED)
        });
        let k = ko.clone();
        let ok = fr0(move || {
            let (height, margin) = (pf(&k.hv.borrow()), pf(&k.mv.borrow()));
            if !height.is_finite() || !margin.is_finite() || margin < 0.0 {
                k.safe(k.g.t("ko.bad")?)?;
                return Ok(JsValue::UNDEFINED);
            }
            for s in &k.usable {
                set(s, "keepOut", obj(&[("height", height.into()), ("margin", margin.into())]));
            }
            if let Some(st) = storage() {
                if let Ok(j) = stringify(&obj(&[("height", height.into()), ("margin", margin.into())])) {
                    let _ = st.set_item(KEY, &j);
                }
            }
            k.log(k.g.tw("ko.applied", &[("n", k.usable.len().into()), ("z", fixed1(height + margin)?)])?)?;
            k.done()?;
            Ok(JsValue::UNDEFINED)
        });
        let k = ko.clone();
        let remove = fr0(move || {
            if !k.any_on {
                return Ok(JsValue::UNDEFINED);
            }
            for s in &k.usable {
                let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &"keepOut".into());
            }
            k.log(k.g.tw("ko.removed", &[("n", k.usable.len().into())])?)?;
            k.done()?;
            Ok(JsValue::UNDEFINED)
        });
        let close = fr0(|| {
            crate::keepw::close_keepout();
            Ok(JsValue::UNDEFINED)
        });
        let host = obj(&[("bind", bind), ("input", input), ("ok", ok), ("remove", remove), ("close", close)]);
        let init = obj(&[("h", hv.into()), ("m", mv.into()), ("anyOn", any_on.into())]);
        crate::keepw::open_keepout(&stringify(&texts)?, &stringify(&init)?, host)?;
        ko.show_safe()?;
        Ok(())
    })
}
