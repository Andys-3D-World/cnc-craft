//! MATERIAL-TESTRASTER EINFÜGEN IN RUST – vorher insertTest/ensureLayer in src/editor/materialTest.ts.
//!
//! Das Raster samt Beschriftung rechnet testcard.rs (material_test_check, über testShapes); hier werden die Ebenen
//! angelegt oder angepasst und die Felder mit ihren eigenen Werten (laserOverride) eingefügt. Nichts geht an die Maschine.
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Promise};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::future_to_promise;

/// Ebene mit diesem Namen holen oder anlegen und auf die Werte setzen
fn ensure_layer(g: &G, name: &JsValue, data: &JsValue) -> R<JsValue> {
    let find = |by: &str, v: &JsValue| -> R<JsValue> {
        for l in items(&g.c("getLayers", &[])?)?.iter() {
            if pget(&l, by)? == *v {
                return Ok(l);
            }
        }
        Ok(JsValue::UNDEFINED)
    };
    let ex = find("name", name)?;
    if !ex.is_undefined() {
        let id = pget(&ex, "id")?;
        g.c("updateLayer", &[id.clone(), data.clone()])?;
        return find("id", &id);
    }
    let base: Object = obj(&[("name", name.clone())]).unchecked_into();
    let o = Object::assign(&base, data.unchecked_ref::<Object>());
    g.c("addLayer", &[o.into()])
}

#[wasm_bindgen]
pub fn mt_ensure_layer(host: JsValue, name: JsValue, data: JsValue) -> Result<JsValue, JsValue> {
    ensure_layer(&G(host), &name, &data)
}

fn insert(g: &G, o: &JsValue) -> R<JsValue> {
    // das Raster samt Beschriftung rechnet nur Rust (testcard.rs, material_test_check)
    let tsh = g.c("testShapes", &[o.clone()])?;
    let mode = pget(o, "mode")?;
    let test_layer = ensure_layer(
        g,
        &g.t(&format!("mt.layer.{}", jstr(&mode)))?,
        &obj(&[
            ("mode", mode.clone()),
            ("passes", pget(o, "passes")?),
            ("interval", pget(o, "interval")?),
            ("speed", pget(o, "speed")?),
            ("power", pget(o, "pMax")?),
        ]),
    )?;
    let gid: JsValue = format!("mtest-{}", jstr(&g.c("newId", &[])?)).into();
    let src = g.t("mt.title")?;
    let made = Array::new();
    let cells = items(&pget(&tsh, "cells")?)?;
    for c in cells.iter() {
        let extra = obj(&[
            ("groupId", gid.clone()),
            ("source", src.clone()),
            ("laserLayerId", pget(&test_layer, "id")?),
            ("laserOverride", obj(&[("power", pget(&c, "power")?), ("speed", pget(&c, "speed")?), ("interval", pget(&c, "interval")?)])),
        ]);
        made.push(&g.c("createPolyline", &[pget(&c, "pts")?, true.into(), "on-line".into(), extra])?);
    }
    if pget(o, "labels")?.is_truthy() {
        let lab = ensure_layer(
            g,
            &g.t("mt.labelLayer")?,
            &obj(&[
                ("mode", "line".into()),
                ("power", pget(o, "labelPower")?),
                ("speed", pget(o, "labelSpeed")?),
                ("passes", 1.into()),
            ]),
        )?;
        for lb in items(&pget(&tsh, "labels")?)?.iter() {
            let extra = obj(&[("groupId", gid.clone()), ("source", src.clone()), ("laserLayerId", pget(&lab, "id")?)]);
            made.push(&g.c("createPolyline", &[pget(&lb, "pts")?, pget(&lb, "closed")?, "on-line".into(), extra])?);
        }
    }
    let st = g.c("app", &[])?;
    let next: Array = items(&pget(&st, "shapes")?)?.iter().collect();
    for s in made.iter() {
        next.push(&s);
    }
    set(&st, "shapes", next);
    let ids: Array = made.iter().map(|s| get(&s, "id")).collect();
    set(&st, "selectedShapeIds", ids);
    Ok(cells.length().into())
}

/// Raster einfügen; gibt die Zahl der Felder zurück (als Promise, wie vorher)
#[wasm_bindgen]
pub fn mt_insert_test(host: JsValue, o: JsValue) -> Promise {
    let r = insert(&G(host), &o);
    future_to_promise(async move { r })
}
