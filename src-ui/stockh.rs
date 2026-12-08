//! MATERIAL-PLATTE: RESTLICHER ABLAUF IN RUST – vorher src/ui/stockPanel.ts.
//!
//! Die Frage „Liegt die Platte noch drauf?“ (einmal je Programmstart und Maschinenart, nur wenn schon etwas als
//! geschnitten markiert ist) und „Auf freie Stelle“ (Auswahl in einen freien Bereich der Platte schieben).
//! Den Abschnitt verdrahtet stockw.rs, das Gerüst der Frage zeichnet jobdlg.rs; gerechnet wird in stock.ts (host).
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Date, Promise, Set};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    /// schon gefragt (Maschinenart)
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}

fn fmt_date(iso: &JsValue) -> R<String> {
    let d = Date::new(iso);
    if d.get_time().is_nan() {
        return Ok(String::new());
    }
    let opts = obj(&[("hour", "2-digit".into()), ("minute", "2-digit".into())]);
    let date = jstr(&mc(&d, "toLocaleDateString", &[])?);
    let time = jstr(&mc(&d, "toLocaleTimeString", &[Array::new().into(), opts])?);
    Ok(format!("{date} {time}"))
}

/// Einmal pro Programmstart und Maschinenart: liegt die Platte noch drauf?
#[wasm_bindgen]
pub fn stock_ask(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let mode = g.c("mode", &[])?;
    let m = jstr(&mode);
    if ASKED.with(|a| a.borrow().contains(&m)) {
        return Ok(());
    }
    ASKED.with(|a| a.borrow_mut().push(m));
    if !g.c("hasUsedArea", &[mode.clone()])?.is_truthy() {
        return Ok(());
    }
    plate_question(&g, mode)
}

fn plate_question(g: &G, mode: JsValue) -> R<()> {
    if let Some(e) = doc().get_element_by_id("stock-dialog-overlay") {
        e.remove();
    }
    let s = g.c("getStock", &[mode.clone()])?;
    let jobs = pget(&s, "jobs")?;
    let last = at(&jobs, (jnum(&pget(&jobs, "length")?) - 1.0) as u32)?;
    let ov = doc().create_element("div")?;
    ov.set_id("stock-dialog-overlay");
    ov.set_class_name("dlg-overlay");
    let p = mc(&g.c("usedPercent", &[s.clone()])?, "toFixed", &[1.into()])?;
    let (date, label): (JsValue, JsValue) = if last.is_truthy() {
        (fmt_date(&pget(&last, "date")?)?.into(), esc(&jstr(&pget(&last, "label")?)).into())
    } else {
        ("–".into(), "–".into())
    };
    let ask_text = g.tw(
        "stock.askText",
        &[
            ("mode", g.t(&format!("mode.{}", jstr(&mode)))?),
            ("w", get(&s, "w")),
            ("h", get(&s, "h")),
            ("p", p),
            ("date", date),
            ("label", label),
        ],
    )?;
    // das Gerüst zeichnet jobdlg.rs (Übersetzungen mit <b>, der Name ist oben geschützt); Bild und Klicks bleiben hier
    let data = obj(&[
        ("title", g.t("stock.askTitle")?),
        ("text", ask_text),
        ("hint", g.t("stock.askHint")?),
        ("keep", g.t("stock.keep")?),
        ("fresh", g.t("stock.fresh")?),
    ]);
    crate::jobdlg::mount_plate_question(ov.clone().unchecked_into(), &stringify(&data)?)?;
    doc().body().unwrap().append_child(&ov)?;
    g.c(
        "drawStockPreview",
        &[ov.query_selector("#stock-preview")?.map(JsValue::from).unwrap_or(JsValue::NULL), mode],
    )?;
    let o = ov.clone();
    crate::edcmd::listen(&ov.clone().into(), "keydown", move |e| {
        let _ = mc(&e, "stopPropagation", &[]);
        if get(&e, "key") == JsValue::from("Escape") {
            o.remove();
        }
    });
    let keep = ov.query_selector("#stock-keep")?;
    let fresh = ov.query_selector("#stock-fresh")?;
    let o = ov.clone();
    let on_keep = Closure::<dyn FnMut()>::new(move || {
        o.remove();
        if let Ok(ev) = web_sys::Event::new("cnc-redraw") {
            let _ = web_sys::window().unwrap().dispatch_event(&ev);
        }
    })
    .into_js_value();
    set(&keep.clone().map(JsValue::from).unwrap_or(JsValue::NULL), "onclick", on_keep);
    let (o, np) = (ov.clone(), g.v("newPlate"));
    let on_fresh = Closure::<dyn FnMut() -> R<()>>::new(move || {
        fcall(&np, &JsValue::NULL, &[], "newPlate")?;
        o.remove();
        Ok(())
    })
    .into_js_value();
    set(&fresh.map(JsValue::from).unwrap_or(JsValue::NULL), "onclick", on_fresh);
    let f = Closure::once_into_js(move || {
        if let Some(k) = keep.and_then(|k| k.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = k.focus();
        }
    });
    web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 0)?;
    Ok(())
}

/// Auswahl auf die nächste freie Stelle schieben
#[wasm_bindgen]
pub fn stock_place(host: JsValue, redraw: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        let say = |m: JsValue| fcall(&log, &JsValue::NULL, &[m], "log");
        let st = g.c("state", &[])?;
        let ids = Set::new(&pget(&st, "selectedShapeIds")?);
        let (sel, others) = (Array::new(), Array::new());
        for s in items(&pget(&st, "shapes")?)?.iter() {
            if ids.has(&get(&s, "id")) {
                sel.push(&s);
            } else {
                others.push(&s);
            }
        }
        if sel.length() == 0 {
            say(g.t("stock.placeSelectFirst")?)?;
            return Ok(());
        }
        let res = JsFuture::from(Promise::resolve(&g.c("findFreeSpot", &[sel.clone().into(), others.clone().into()])?)).await?;
        if !res.is_truthy() {
            say(g.t("stock.placeNoRoom")?)?;
            return Ok(());
        }
        let (dx, dy) = (pget(&res, "dx")?, get(&res, "dy"));
        for s in sel.iter() {
            g.c("translateShape", &[s, dx.clone(), dy.clone()])?;
        }
        say(g.tw("stock.placed", &[("n", sel.length().into())])?)?;
        fcall(&redraw, &JsValue::NULL, &[], "redraw")?;
        Ok(())
    })
}
