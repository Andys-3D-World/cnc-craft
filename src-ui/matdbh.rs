//! MATERIAL-DATENBANK: BRÜCKE IN RUST – vorher die Helfer in src/ui/materialDbDialog.ts.
//!
//! Tabelle aller Materialien für den Schnittdaten-Rechner und „Meine Fräs-Profile“. Das Fenster ist matdb.rs; hier
//! werden die Zeilen als Text gebaut (mit Beispiel-Spalte für einen 6-mm-Fräser) und die Änderungen an toolLibrary.ts
//! und millProfiles.ts weitergereicht. Daten und Regeln bleiben dort.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Beispiel-Werkzeug für die Spalte „Beispiel“: `{ ...typeGeom("endmill"), diameter: 6, flutes: 2, fluteLen: 22, toolMat: "carbide" }`
fn sample(g: &G) -> R<JsValue> {
    let o = Object::assign(&Object::new(), g.c("typeGeom", &["endmill".into()])?.unchecked_ref());
    for (k, v) in [("diameter", JsValue::from(6)), ("flutes", 2.into()), ("fluteLen", 22.into()), ("toolMat", "carbide".into())] {
        Reflect::set(&o, &k.into(), &v)?;
    }
    Ok(o.into())
}

/// Beispiel-Spalte: S · F · Zustellung (und ob die Maschinen-Grenzen greifen)
fn example(g: &G, id: &JsValue) -> R<String> {
    let r = g.c("calcCutData", &[sample(g)?, id.clone()])?;
    let feed = pget(&r, "feedrate")?;
    let f = if g.c("isInch", &[])?.is_truthy() { jstr(&g.c("fmtFeed", &[feed])?) } else { format!("F{}", jstr(&feed)) };
    let mut s = format!(
        "S{} · {f} · {} {}",
        jstr(&pget(&r, "rpm")?),
        jstr(&g.c("fmtLenShort", &[pget(&r, "stepZ")?, 2.into()])?),
        jstr(&g.c("unitName", &[])?)
    );
    // an die Grenzen der Maschine gestoßen (Werkzeug-Einstellungen)? Dann sieht man Änderungen hier kaum
    if pget(&r, "limited")?.is_truthy() {
        s += &format!(" ({})", jstr(&g.t("matdb.limited")?));
    }
    Ok(s)
}

fn cur_material(g: &G) -> R<JsValue> {
    pget(&g.v("toolSettings"), "material")
}

fn data(g: &G) -> R<String> {
    let cur = cur_material(g)?;
    let mats = Array::new();
    for m in items(&g.v("MATERIALS"))?.iter() {
        let id = pget(&m, "id")?;
        let custom = pget(&m, "custom")?.is_truthy();
        let name = if custom {
            let n = pget(&m, "name")?;
            if n.is_truthy() { n } else { "".into() }
        } else {
            g.c("materialName", &[id.clone()])?
        };
        let s = |k: &str| -> R<JsValue> { Ok(jstr(&pget(&m, k)?).into()) };
        mats.push(&obj(&[
            ("id", id.clone()),
            ("custom", custom.into()),
            ("name", name),
            ("edited", g.c("materialEdited", &[id.clone()])?),
            ("cur", (id == cur).into()),
            ("vc", s("vc")?),
            ("fzK", s("fzK")?),
            ("fzMax", s("fzMax")?),
            ("ap", s("ap")?),
            ("ex", example(g, &id)?.into()),
        ]));
    }
    let profs = Array::new();
    for p in items(&g.c("getMillProfiles", &[])?)?.iter() {
        // `v === undefined ? "" : String(v)`
        let s = |k: &str| -> R<JsValue> {
            let v = pget(&p, k)?;
            Ok(if v.is_undefined() { "".into() } else { jstr(&v).into() })
        };
        let tid = pget(&p, "toolId")?;
        profs.push(&obj(&[
            ("id", pget(&p, "id")?),
            ("name", pget(&p, "name")?),
            ("toolId", if tid.is_null() || tid.is_undefined() { "".into() } else { tid }),
            ("diameter", s("diameter")?),
            ("feedrate", s("feedrate")?),
            ("rpm", s("rpm")?),
            ("stepZ", s("stepZ")?),
            ("plungeFeed", s("plungeFeed")?),
        ]));
    }
    let tools = Array::new();
    for tl in items(&g.c("getTools", &[])?)?.iter() {
        tools.push(&obj(&[("id", pget(&tl, "id")?), ("label", g.c("toolLabel", &[tl])?)]));
    }
    stringify(&obj(&[("materials", mats.into()), ("profiles", profs.into()), ("tools", tools.into())]))
}

/// Material ändern (Feld „name“ oder Zahl), wie im Fenster
fn set_mat(g: &G, id: &str, k: &str, v: &str) -> R<()> {
    let val: JsValue = if k == "name" { v.into() } else { js_sys::parse_float(v).into() };
    g.c("setMaterial", &[id.into(), obj(&[(k, val)])]).map(|_| ())
}

/// Profil ändern: Pflichtwerte leer/ungültig nicht übernehmen; Ø und Eintauchen dürfen leer sein
fn set_prof(g: &G, id: &str, k: &str, val: &str) -> R<()> {
    let up = |o: JsValue| g.c("updateMillProfile", &[id.into(), o]).map(|_| ());
    if k == "name" {
        return up(obj(&[("name", val.into())]));
    }
    if k == "toolId" {
        let tl = g.c("getTool", &[val.into()])?;
        return up(if tl.is_truthy() {
            obj(&[("toolId", pget(&tl, "id")?), ("diameter", pget(&tl, "diameter")?)])
        } else {
            obj(&[("toolId", JsValue::UNDEFINED)])
        });
    }
    let v = js_sys::parse_float(val);
    if k == "diameter" || k == "plungeFeed" {
        up(obj(&[(k, if v > 0.0 { v.into() } else { JsValue::UNDEFINED })]))
    } else if v > 0.0 {
        up(obj(&[(k, v.into())]))
    } else {
        Ok(())
    }
}

/// Neues Material: Werte vom gewählten Material übernehmen
fn add_mat(g: &G) -> R<JsValue> {
    let cur = cur_material(g)?;
    let name = g.tw("matdb.newName", &[("from", g.c("materialName", &[cur.clone()])?)])?;
    g.c("addMaterial", &[name, cur])
}

/// Neues Profil: Werte des Werkzeugs der Auswahl (sonst Standard-Werkzeug) als Startpunkt; Rückgabe: Kennung oder null
fn add_prof(g: &G) -> R<JsValue> {
    let st = web_sys::window().map(|w| get(&w, "cncState")).unwrap_or(JsValue::UNDEFINED);
    let mut first = JsValue::UNDEFINED;
    if !st.is_null() && !st.is_undefined() {
        let shapes = get(&st, "shapes");
        if !shapes.is_null() && !shapes.is_undefined() {
            let sel = get(&st, "selectedShapeIds");
            for s in items(&shapes)?.iter() {
                let hit = !sel.is_null() && !sel.is_undefined() && mc(&sel, "includes", &[get(&s, "id")])?.is_truthy();
                if hit {
                    first = s;
                    break;
                }
            }
        }
    }
    let mut tl = if first.is_truthy() { g.c("toolForShape", &[first])? } else { g.c("activeTool", &[])? };
    if !tl.is_truthy() {
        tl = items(&g.c("getTools", &[])?)?.get(0);
    }
    if !tl.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let rpm = pget(&tl, "rpm")?;
    let rpm = if jnum(&rpm) > 0.0 { rpm } else { 12000.into() };
    let p = g.c(
        "addMillProfile",
        &[obj(&[
            ("name", g.t("mprof.newName")?),
            ("toolId", pget(&tl, "id")?),
            ("diameter", pget(&tl, "diameter")?),
            ("feedrate", pget(&tl, "feedrate")?),
            ("rpm", rpm),
            ("stepZ", pget(&tl, "stepZ")?),
            ("plungeFeed", pget(&tl, "plungeFeed")?),
        ])],
    )?;
    if p.is_null() || p.is_undefined() {
        return Ok(JsValue::NULL);
    }
    let id = pget(&p, "id")?;
    Ok(if id.is_undefined() { JsValue::NULL } else { id })
}

fn confirm(g: &G, name: JsValue) -> R<bool> {
    let msg = jstr(&g.tw("matdb.delConfirm", &[("name", name)])?);
    Ok(web_sys::window().map(|w| w.confirm_with_message(&msg).unwrap_or(false)).unwrap_or(false))
}

/// Das Objekt, das das Fenster (matdb.rs) ruft
fn window_host(g: &G) -> JsValue {
    let g1 = g.clone();
    let data_f = Closure::<dyn Fn() -> R<String>>::new(move || data(&g1)).into_js_value();
    let g2 = g.clone();
    let set_mat_f = Closure::<dyn Fn(String, String, String) -> R<()>>::new(move |id: String, k: String, v: String| set_mat(&g2, &id, &k, &v)).into_js_value();
    let g3 = g.clone();
    let reset_f = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| g3.c("resetMaterial", &[id]).map(|_| ())).into_js_value();
    let g4 = g.clone();
    let del_mat = Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |id: JsValue| {
        if !confirm(&g4, g4.c("materialName", &[id.clone()])?)? {
            return Ok(false);
        }
        g4.c("removeMaterial", &[id])?;
        Ok(true)
    })
    .into_js_value();
    let g5 = g.clone();
    let add_mat_f = Closure::<dyn Fn() -> R<JsValue>>::new(move || add_mat(&g5)).into_js_value();
    let g6 = g.clone();
    let set_prof_f =
        Closure::<dyn Fn(String, String, String) -> R<()>>::new(move |id: String, k: String, v: String| set_prof(&g6, &id, &k, &v)).into_js_value();
    let g7 = g.clone();
    let del_prof = Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |id: JsValue| {
        let p = items(&g7.c("getMillProfiles", &[])?)?.iter().find(|x| get(x, "id") == id);
        let Some(p) = p else { return Ok(false) };
        if !p.is_truthy() || !confirm(&g7, pget(&p, "name")?)? {
            return Ok(false);
        }
        g7.c("removeMillProfile", &[id])?;
        Ok(true)
    })
    .into_js_value();
    let g8 = g.clone();
    let add_prof_f = Closure::<dyn Fn() -> R<JsValue>>::new(move || add_prof(&g8)).into_js_value();
    obj(&[
        ("data", data_f),
        ("setMat", set_mat_f),
        ("resetMat", reset_f),
        ("delMat", del_mat),
        ("addMat", add_mat_f),
        ("setProf", set_prof_f),
        ("delProf", del_prof),
        ("addProf", add_prof_f),
    ])
}

/// host: { t, keysWithPrefix, MATERIALS, toolSettings, materialName, materialEdited, setMaterial, resetMaterial, addMaterial,
/// removeMaterial, calcCutData, typeGeom, getTools, getTool, activeTool (Abfrage), toolLabel, toolForShape, getMillProfiles,
/// addMillProfile, updateMillProfile, removeMillProfile, fmtFeed, fmtLenShort, isInch, unitName }
#[wasm_bindgen]
pub fn matdb_open(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("matdb-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    let keys = Array::new();
    for p in ["matdb.", "mprof."] {
        for k in items(&g.c("keysWithPrefix", &[p.into()])?)?.iter() {
            keys.push(&k);
        }
    }
    keys.push(&"unit.rpm".into());
    keys.push(&"dlg.close".into());
    for k in keys.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    crate::matdb::open_material_db(&stringify(&texts.into())?, window_host(&g))
}

/// Das Fenster-Objekt allein (für den Vergleich mit der alten Fassung)
#[wasm_bindgen]
pub fn matdb_host(host: JsValue) -> JsValue {
    window_host(&G(host))
}
