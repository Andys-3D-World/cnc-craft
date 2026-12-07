//! TRIM-WERKZEUG IN RUST – vorher der Maus-Teil in src/editor/trimTool.ts (gerechnet wird wie bisher in trim.ts / trim.rs).
//!
//! Begrenzt wird durch die Auswahl, wenn etwas ausgewählt ist, sonst durch alle Formen auf dem Bett.
//! Unter der Maus erscheint gelb, was wegfällt. Jeder Klick ist ein Rückgängig-Schritt (Rückgängig merkt die Änderung).
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Number, Promise};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

/// Ziel-Linie mit ihren Schnittpunkten (bleibt, solange Formen und Auswahl gleich bleiben)
#[derive(Clone)]
struct Cache {
    id: JsValue,
    shapes: JsValue,
    sel: JsValue,
    path: JsValue,
    cutters: JsValue,
    cuts: JsValue,
}
thread_local! {
    static CACHE: RefCell<Option<Cache>> = const { RefCell::new(None) };
}

fn log_t(g: &G, k: &str, kv: &[(&str, JsValue)]) -> R<()> {
    let s = if kv.is_empty() { g.t(k)? } else { g.tw(k, kv)? };
    g.c("toolLog", &[s]).map(|_| ())
}
fn is_image(s: &JsValue) -> bool {
    get(s, "type") == JsValue::from("image")
}

fn target(g: &G, shape: &JsValue) -> R<Option<Cache>> {
    let st = g.c("app", &[])?;
    let ids = pget(&st, "selectedShapeIds")?;
    let sel = mc(&ids, "join", &[",".into()])?;
    let shapes = pget(&st, "shapes")?;
    let id = pget(shape, "id")?;
    if let Some(c) = CACHE.with(|c| c.borrow().clone()) {
        if c.id == id && c.shapes == shapes && c.sel == sel {
            return Ok(Some(c));
        }
    }
    let path = g.c("trimTargetPath", &[shape.clone()])?;
    if !path.is_truthy() {
        return Ok(None);
    }
    let all = items(&shapes)?;
    let with_sel = jlen(&ids)? > 0.0;
    let cutters = Array::new();
    for s in all.iter() {
        if with_sel && !Array::from(&ids).includes(&pget(&s, "id")?, 0) {
            continue;
        }
        if pget(&s, "id")? == id {
            continue;
        }
        let ps = g.c("shapeToPaths", &[s])?;
        if Array::is_array(&ps) {
            for p in Array::from(&ps).iter() {
                cutters.push(&p);
            }
        } else {
            cutters.push(&ps);
        }
    }
    let cuts = g.c("intersections", &[path.clone(), cutters.clone().into()])?;
    let c = Cache { id, shapes, sel, path, cutters: cutters.into(), cuts };
    CACHE.with(|x| *x.borrow_mut() = Some(c.clone()));
    Ok(Some(c))
}
fn jlen(v: &JsValue) -> R<f64> {
    Ok(pget(v, "length")?.as_f64().unwrap_or(f64::NAN))
}
/// was bei diesem Punkt wegfällt (trimSpan auf der Ziel-Linie)
fn span_at(g: &G, c: &Cache, world: &JsValue) -> R<(JsValue, JsValue)> {
    let len = g.c("pathLength", &[c.path.clone()])?;
    let s = pget(&g.c("nearestStation", &[c.path.clone(), world.clone()])?, "s")?;
    let span = g.c("trimSpan", &[len.clone(), pget(&c.path, "closed")?, c.cuts.clone(), s])?;
    Ok((len, span))
}

#[wasm_bindgen]
pub fn trim_mouse_move(host: JsValue, world: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let hover = g.v("trimHover");
    set(&hover, "removed", JsValue::NULL);
    let hit = g.c("hitTest", &[pget(&world, "x")?, pget(&world, "y")?])?;
    if !hit.is_truthy() || is_image(&hit) {
        return Ok(());
    }
    let Some(c) = target(&g, &hit)? else {
        return Ok(());
    };
    let (_, span) = span_at(&g, &c, &world)?;
    if span.is_truthy() {
        set(&hover, "removed", g.c("slicePath", &[c.path.clone(), span])?);
    }
    Ok(())
}

/// true = es wurde etwas geändert
#[wasm_bindgen]
pub fn trim_click(host: JsValue, world: JsValue) -> Promise {
    future_to_promise(async move {
        let g = G(host);
        let hit = g.c("hitTest", &[pget(&world, "x")?, pget(&world, "y")?])?;
        if !hit.is_truthy() {
            return Ok(false.into());
        }
        if is_image(&hit) {
            log_t(&g, "trim.noImage", &[])?;
            return Ok(false.into());
        }
        let Some(c) = target(&g, &hit)? else {
            return Ok(false.into());
        };
        // in der App rechnet Rust (trim.rs, trim_check), welcher Teil wegfällt; ohne Rust das Fenster
        let job = obj(&[
            ("path", c.path.clone()),
            ("cutters", c.cutters.clone()),
            ("at", obj(&[("x", pget(&world, "x")?), ("y", pget(&world, "y")?)])),
        ]);
        let (g2, c2, w2) = (g.clone(), c.clone(), world.clone());
        let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || {
            let (len, span) = span_at(&g2, &c2, &w2)?;
            let remaining =
                if span.is_truthy() { g2.c("remainingSpans", &[len, pget(&c2.path, "closed")?, span.clone()])? } else { JsValue::NULL };
            Ok(obj(&[("span", span), ("remaining", remaining)]))
        })
        .into_js_value();
        let usable = Closure::<dyn Fn(JsValue) -> R<bool>>::new(|x: JsValue| {
            let none = x.is_null() || x.is_undefined();
            let rem = if none { JsValue::UNDEFINED } else { get(&x, "remaining") };
            if rem.is_null() {
                return Ok(!get(&x, "span").is_truthy());
            }
            if !Array::is_array(&rem) {
                return Ok(false);
            }
            for sp in Array::from(&rem).iter() {
                let ok = |k: &str| -> R<bool> {
                    let v = if sp.is_null() || sp.is_undefined() { JsValue::UNDEFINED } else { pget(&sp, k)? };
                    Ok(Number::is_finite(&v))
                };
                if !ok("from")? || !ok("to")? {
                    return Ok(false);
                }
            }
            Ok(true)
        })
        .into_js_value();
        let r = JsFuture::from(Promise::resolve(&g.c("readInRust", &["trim_check".into(), job, ts, obj(&[("usable", usable)])])?)).await?;
        let (span, remaining) = (pget(&r, "span")?, pget(&r, "remaining")?);
        if !span.is_truthy() || !remaining.is_truthy() {
            log_t(&g, "trim.noCut", &[])?;
            return Ok(false.into());
        }
        let st = g.c("app", &[])?;
        if Array::from(&pget(&st, "shapes")?).index_of(&hit, 0) < 0 {
            return Ok(false.into()); // inzwischen gelöscht
        }
        let pieces = g.c("piecesFromSpans", &[hit.clone(), c.path.clone(), remaining])?;
        let st = g.c("app", &[])?;
        let shapes = items(&pget(&st, "shapes")?)?;
        let at = shapes.index_of(&hit, 0);
        // Teilstücke bleiben in der Reihenfolge an der alten Stelle
        let next = Array::new();
        for (i, s) in shapes.iter().enumerate() {
            if i as i32 == at {
                for p in items(&pieces)?.iter() {
                    next.push(&p);
                }
            } else {
                next.push(&s);
            }
        }
        set(&st, "shapes", next);
        let hid = pget(&hit, "id")?;
        let sel: Array = items(&pget(&st, "selectedShapeIds")?)?.iter().filter(|id| *id != hid).collect();
        set(&st, "selectedShapeIds", sel);
        CACHE.with(|x| *x.borrow_mut() = None);
        set(&g.v("trimHover"), "removed", JsValue::NULL);
        log_t(&g, "trim.done", &[("n", pget(&pieces, "length")?)])?;
        Ok(true.into())
    })
}

