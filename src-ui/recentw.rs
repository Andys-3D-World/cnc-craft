//! ZULETZT BENUTZTE PROJEKTE (Oberfläche) – vorher in src/recent.ts. Liste und Freigabe führt der Rust-Teil der App
//! (src-tauri/src/recent.rs); hier: nach dem Öffnen/Speichern merken, mit einem kleinen Bild der Zeichnung.
//! Hülle: {invoke, allShapes, shapeToPaths, shapeBounds, state, smallBegin, smallPaint}. Nur Anzeige und Dateiliste.
use crate::edcmd::jnum;
use crate::fixw::{arr, get, obj, Host};
use js_sys::{Array, Function, Math, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

fn hc(h: &Host, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h.0, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
/// Methode eines JS-Objekts rufen (2D-Bild oder die Aufnahme von smallBegin)
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
fn setp(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn in_tauri() -> bool {
    web_sys::window()
        .map(|w| Reflect::has(&w, &"__TAURI_INTERNALS__".into()).unwrap_or(false))
        .unwrap_or(false)
}

/// Kleines Bild der Zeichnung (aktuelles Bett, sonst alle); "" = nichts zu zeichnen
fn draw_thumb(h: &Host, shapes: &JsValue, w: f64, hh: f64) -> R<String> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let list: Vec<JsValue> = arr(shapes).into_iter().filter(|s| !get(s, "keepOut").is_truthy()).take(4000).collect();
    for s in &list {
        let b = hc(h, "shapeBounds", std::slice::from_ref(s))?;
        if b.is_truthy() {
            x0 = Math::min(x0, jnum(&get(&b, "minX")));
            y0 = Math::min(y0, jnum(&get(&b, "minY")));
            x1 = Math::max(x1, jnum(&get(&b, "maxX")));
            y1 = Math::max(y1, jnum(&get(&b, "maxY")));
        }
    }
    if !(x1 > x0 || y1 > y0) {
        return Ok(String::new());
    }
    let doc = web_sys::window().and_then(|w| w.document()).ok_or_else(|| JsValue::from("no document"))?;
    let cv: JsValue = doc.create_element("canvas")?.into();
    setp(&cv, "width", w.into());
    setp(&cv, "height", hh.into());
    let real = mc(&cv, "getContext", &["2d".into()])?;
    if !real.is_truthy() {
        return Ok(String::new());
    }
    // Rust malt und legt das Bild gleich in cv; geht das nicht, malt das 2D-Bild selbst
    let rec = hc(h, "smallBegin", &[])?;
    let first = if rec.is_truthy() { &rec } else { &real };
    paint_thumb(h, first, &list, x0, y0, x1, y1, w, hh)?;
    if rec.is_truthy() && !hc(h, "smallPaint", &[cv.clone(), 1.into()])?.is_truthy() {
        paint_thumb(h, &real, &list, x0, y0, x1, y1, w, hh)?;
    }
    Ok(mc(&cv, "toDataURL", &["image/jpeg".into(), 0.75.into()])?.as_string().unwrap_or_default())
}

#[allow(clippy::too_many_arguments)]
fn paint_thumb(h: &Host, ctx: &JsValue, list: &[JsValue], x0: f64, y0: f64, x1: f64, y1: f64, w: f64, hh: f64) -> R<()> {
    setp(ctx, "fillStyle", "#16161c".into());
    mc(ctx, "fillRect", &[0.into(), 0.into(), w.into(), hh.into()])?;
    let k = Math::min((w - 16.0) / Math::max(1e-6, x1 - x0), (hh - 16.0) / Math::max(1e-6, y1 - y0));
    let ox = w / 2.0 - (x0 + x1) / 2.0 * k;
    let oy = hh / 2.0 + (y0 + y1) / 2.0 * k;
    setp(ctx, "strokeStyle", "#34d17b".into());
    setp(ctx, "lineWidth", 1.2.into());
    let mut pts = 0usize;
    mc(ctx, "beginPath", &[])?;
    for s in list {
        if pts > 40000 {
            break;
        }
        let Ok(paths) = hc(h, "shapeToPaths", std::slice::from_ref(s)) else { continue };
        for p in arr(&paths) {
            let raw = get(&p, "pts");
            if !Array::is_array(&raw) {
                // wie `p.pts.forEach` im alten Code: Form ohne Punkte bricht das Bild ab
                return Err(js_sys::TypeError::new("pts is not an array").into());
            }
            let ps = arr(&raw);
            for (i, q) in ps.iter().enumerate() {
                let x = jnum(&get(q, "x")) * k + ox;
                let y = oy - jnum(&get(q, "y")) * k;
                mc(ctx, if i > 0 { "lineTo" } else { "moveTo" }, &[x.into(), y.into()])?;
            }
            if get(&p, "closed").is_truthy() {
                mc(ctx, "closePath", &[])?;
            }
            pts += ps.len();
        }
    }
    mc(ctx, "stroke", &[])?;
    Ok(())
}

#[wasm_bindgen]
pub fn recent_thumb(host: JsValue, shapes: JsValue, w: f64, h: f64) -> Result<String, JsValue> {
    draw_thumb(&Host(host), &shapes, w, h)
}

/// Nach Öffnen/Speichern merken (im Hintergrund; geht es nicht, fehlt nur der Eintrag)
#[wasm_bindgen]
pub fn recent_note(host: JsValue, path: String) {
    if !in_tauri() {
        return;
    }
    let h = Host(host);
    let f = Closure::once_into_js(move || {
        let thumb = (|| -> R<String> {
            let st = get(&h.0, "state");
            let own = get(&st, "shapes");
            let shapes = if jnum(&get(&own, "length")) != 0.0 && !jnum(&get(&own, "length")).is_nan() {
                own
            } else {
                hc(&h, "allShapes", &[])?
            };
            draw_thumb(&h, &shapes, 240.0, 150.0)
        })()
        .unwrap_or_default();
        if let Ok(p) = hc(&h, "invoke", &["recent_add".into(), obj(&[("path", path.as_str().into()), ("thumb", thumb.into())])]) {
            if let Ok(p) = p.dyn_into::<Promise>() {
                NOOP.with(|f| { let _ = p.catch(f); });
            }
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), 300);
    }
}

thread_local! {
    static NOOP: Closure<dyn FnMut(JsValue)> = Closure::new(|_: JsValue| {});
}

async fn call(h: &Host, cmd: &str, args: JsValue) -> R<JsValue> {
    let p = hc(h, "invoke", &[cmd.into(), args])?;
    JsFuture::from(Promise::resolve(&p)).await
}

#[wasm_bindgen]
pub fn recent_list(host: JsValue) -> Promise {
    let h = Host(host);
    future_to_promise(async move {
        if !in_tauri() {
            return Ok(Array::new().into());
        }
        match call(&h, "recent_list", JsValue::UNDEFINED).await {
            Ok(l) if Array::is_array(&l) => Ok(l),
            _ => Ok(Array::new().into()),
        }
    })
}

/// Datei wieder freigeben; false = nicht (mehr) möglich
#[wasm_bindgen]
pub fn recent_allow(host: JsValue, path: String) -> Promise {
    let h = Host(host);
    future_to_promise(async move {
        Ok(call(&h, "recent_open", obj(&[("path", path.into())])).await.is_ok().into())
    })
}

#[wasm_bindgen]
pub fn recent_remove(host: JsValue, path: JsValue) -> Promise {
    let h = Host(host);
    future_to_promise(async move {
        let _ = call(&h, "recent_remove", obj(&[("path", path)])).await;
        Ok(JsValue::UNDEFINED)
    })
}
