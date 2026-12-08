//! LASER-EBENEN UND PLASMA-SCHNITTE: LISTE AUFFRISCHEN IN RUST – vorher `refreshLaserPanel` (src/ui/laserPanel.ts)
//! und `refreshPlasmaPanel` (src/ui/plasmaPanel.ts).
//!
//! Rechte Seite, Reiter „Objekt“: welche Ebene/welcher Schnitt zur Auswahl gehört, wie viele Formen je Zeile, Standard.
//! Zeichen-Signatur wie bisher (nur bei Änderungen neu zeichnen); die letzte Signatur steht am host. Zeichnen tut jobw.rs,
//! Klicks verdrahten laserw.rs / plasmaw.rs. Namen der Ebenen sind fremder Text: jobw.rs setzt sie nur als Text.
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Map, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

struct Kind {
    mode: &'static str,
    list: &'static str,
    scope: &'static str,
    kind: &'static str,
    edit: &'static str,
    tip_assign: &'static str,
    tip_default: &'static str,
    scope_sel: &'static str,
    scope_def: &'static str,
}
const LASER: Kind = Kind {
    mode: "laser",
    list: "laser-layer-list",
    scope: "laser-layer-scope",
    kind: "layer",
    edit: "laser.editTip",
    tip_assign: "laser.rowTipAssign",
    tip_default: "laser.rowTipDefault",
    scope_sel: "laser.scopeSelection",
    scope_def: "laser.scopeDefault",
};
const PLASMA: Kind = Kind {
    mode: "plasma",
    list: "plasma-cut-list",
    scope: "plasma-cut-scope",
    kind: "cut",
    edit: "plasma.editTip",
    tip_assign: "plasma.rowTipAssign",
    tip_default: "plasma.rowTipDefault",
    scope_sel: "plasma.scopeSelection",
    scope_def: "plasma.scopeDefault",
};

/// `x || ""` als Text
fn or_empty(v: JsValue) -> String {
    if v.is_truthy() {
        jstr(&v)
    } else {
        String::new()
    }
}

/// host: t, state, mode, items (Ebenen/Schnitte), active (Standard oder null), forShape, info; Plasma dazu opOf
fn refresh(k: &Kind, host: JsValue, force: bool) -> R<()> {
    let g = G(host);
    let doc = web_sys::window().unwrap().document().unwrap();
    let Some(list) = doc.get_element_by_id(k.list) else { return Ok(()) };
    let st = g.c("state", &[])?;
    if !st.is_truthy() {
        return Ok(());
    }
    if g.c("mode", &[])? != JsValue::from(k.mode) && !force {
        return Ok(());
    }
    let shapes_all = items(&pget(&st, "shapes")?)?;
    let sel_ids = pget(&st, "selectedShapeIds")?;
    let per: Vec<String> = shapes_all
        .iter()
        .map(|s| {
            if k.mode == "laser" {
                or_empty(get(&s, "laserLayerId"))
            } else {
                or_empty(get(&s, "plasmaCutId")) + &or_empty(get(&s, "plasmaOp"))
            }
        })
        .collect();
    let active = g.c("active", &[])?;
    let active_id = if active.is_truthy() { or_empty(get(&active, "id")) } else { String::new() };
    let sig = format!(
        "{}|{}|{}|{}",
        jstr(&mc(&sel_ids, "join", &[",".into()])?),
        shapes_all.length(),
        per.join(","),
        active_id
    );
    if !force && g.v("__lastSig") == JsValue::from(sig.as_str()) {
        return Ok(());
    }
    set(&g.0, "__lastSig", sig.as_str());

    let ids = Set::new(&sel_ids);
    let shapes: Vec<JsValue> = shapes_all.iter().filter(|s| ids.has(&get(s, "id"))).collect();
    let id_of = |s: &JsValue| -> R<JsValue> {
        let l = g.c("forShape", &[s.clone()])?;
        Ok(if l.is_truthy() { get(&l, "id") } else { JsValue::UNDEFINED })
    };
    let sel_set = Set::new(&JsValue::UNDEFINED);
    for s in &shapes {
        sel_set.add(&id_of(s)?);
    }
    let counts = Map::new();
    for s in shapes_all.iter() {
        let l = g.c("forShape", &[s.clone()])?;
        if l.is_truthy() {
            let id = get(&l, "id");
            let n = counts.get(&id).as_f64().unwrap_or(0.0);
            counts.set(&id, &(n + 1.0).into());
        }
    }
    let rows = Array::new();
    let tip = g.t(if shapes.is_empty() { k.tip_default } else { k.tip_assign })?;
    for l in items(&g.c("items", &[])?)?.iter() {
        let id = get(&l, "id");
        let mark = if k.mode == "laser" && get(&l, "mode") != JsValue::from("line") {
            "▦"
        } else {
            ""
        };
        let def = if active.is_truthy() && get(&active, "id") == id {
            g.t("laser.default")?
        } else {
            "".into()
        };
        let n = counts.get(&id);
        let count = if n.is_truthy() { jstr(&n) } else { String::new() };
        rows.push(&obj(&[
            ("id", id.clone()),
            ("sel", sel_set.has(&id).into()),
            ("tip", tip.clone()),
            ("color", get(&l, "color")),
            ("mark", mark.into()),
            ("name", get(&l, "name")),
            ("def", def),
            ("info", g.c("info", &[l.clone()])?),
            ("count", count.into()),
        ]));
    }
    let data = obj(&[
        ("kind", k.kind.into()),
        ("up", g.t("laser.upTip")?),
        ("down", g.t("laser.downTip")?),
        ("edit", g.t(k.edit)?),
        ("rows", rows.into()),
    ]);
    let r = (|| -> R<()> {
        let el: web_sys::HtmlElement = list.clone().dyn_into().map_err(|_| terr("not an HtmlElement"))?;
        crate::jobw::mount_layer_rows(el, &stringify(&data)?)
    })();
    if let Err(e) = r {
        web_sys::console::warn_3(&"Rust list".into(), &"mount_layer_rows".into(), &e);
    }
    if let Some(scope) = doc.get_element_by_id(k.scope) {
        let txt = if shapes.is_empty() {
            g.t(k.scope_def)?
        } else {
            g.tw(k.scope_sel, &[("n", (shapes.len() as f64).into())])?
        };
        scope.set_text_content(Some(&jstr(&txt)));
    }
    if k.mode == "plasma" {
        if let (Some(row), Some(sel)) = (doc.get_element_by_id("plasma-op-row"), doc.get_element_by_id("plasma-op")) {
            let row: web_sys::HtmlElement = row.unchecked_into();
            row.style().set_property("display", if shapes.is_empty() { "none" } else { "" })?;
            let ops = Set::new(&JsValue::UNDEFINED);
            let mut first = JsValue::UNDEFINED;
            for s in &shapes {
                let o = g.c("opOf", &[s.clone()])?;
                if !ops.has(&o) && ops.size() == 0 {
                    first = o.clone();
                }
                ops.add(&o);
            }
            set(&sel, "value", if ops.size() == 1 { first } else { "".into() });
        }
    }
    Ok(())
}

/// Laser-Ebenen neu zeichnen, wenn sich Auswahl/Zuordnung geändert hat (aus der Zeichenschleife)
#[wasm_bindgen]
pub fn laser_refresh(host: JsValue, force: bool) -> Result<(), JsValue> {
    refresh(&LASER, host, force)
}
/// Plasma-Schnitte neu zeichnen (aus der Zeichenschleife)
#[wasm_bindgen]
pub fn plasma_refresh(host: JsValue, force: bool) -> Result<(), JsValue> {
    refresh(&PLASMA, host, force)
}
