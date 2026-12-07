//! VEKTOREN SCHLIESSEN: ABLAUF IN RUST – vorher healRun/openHealDialog in src/ui/healDialog.ts.
//!
//! Offene Pfade der Auswahl (oder des ganzen Projekts) zu geschlossenen verbinden. Gerechnet wird in pathops.rs
//! (op "joinChains"), das Fenster ist heal.rs. Punkte bleiben, wo sie sind; nur die Lücke (höchstens die eingestellte
//! Weite) wird überbrückt. Ein Rückgängig-Schritt. Was offen bleibt, wird gemeldet und ausgewählt.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Reflect, Set};
use wasm_bindgen::prelude::*;

const KEY: &str = "cnc_craft_heal_tol";
/// mehr wäre keine Lücke, sondern ein anderer Weg
const MIN_TOL: f64 = 0.001;
const MAX_TOL: f64 = 5.0;

fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

fn saved_tol() -> f64 {
    if let Some(ls) = storage() {
        if let Ok(v) = ls.get_item(KEY) {
            let v = js_sys::parse_float(v.as_deref().filter(|s| !s.is_empty()).unwrap_or(""));
            if v >= MIN_TOL && v <= MAX_TOL {
                return v;
            }
        }
    }
    0.1
}

/// Kommt in Frage: offen, genau ein Pfad; Bilder und Texte nicht
fn healable(g: &G, s: &JsValue) -> R<bool> {
    let ty = get(s, "type");
    if g.c("isClosedShape", &[s.clone()])?.is_truthy() || ty == JsValue::from("image") || ty == JsValue::from("text") {
        return Ok(false);
    }
    Ok(len(&g.c("shapeToPaths", &[s.clone()])?)? == 1.0)
}

/// `a.every(i => open[i])`
fn all_in(a: &JsValue, open: &Array) -> R<bool> {
    let f = pget(a, "from")?;
    Ok(items(&f)?.iter().all(|i| {
        let n = jnum(&i);
        n >= 0.0 && n.fract() == 0.0 && open.get(n as u32).is_truthy()
    }))
}

/// Offene Pfade verbinden (Lücke tol mm, schon geprüft): ersetzt sie, wählt aus, was offen blieb (sonst die neuen),
/// schreibt ins Protokoll und gibt den Ergebnis-Text zurück – für das Fenster
fn heal_run(g: &G, open: &Array, tol: f64, log: &JsValue, on_change: &JsValue) -> R<String> {
    if let Some(ls) = storage() {
        let _ = ls.set_item(KEY, &jstr(&tol.into()));
    }
    let mm = jnum(&g.v("MM"));
    let pts = Array::new();
    for s in open.iter() {
        let p0 = get(&g.c("shapeToPaths", &[s])?, "0");
        let p = if p0.is_null() || p0.is_undefined() { JsValue::UNDEFINED } else { get(&p0, "pts") };
        let p = if p.is_truthy() { p } else { Array::new().into() };
        pts.push(&g.c("rustPts", &[p])?);
    }
    let job = obj(&[("op", "joinChains".into()), ("items", pts.into()), ("tol", (tol * mm).into()), ("keepGaps", true.into())]);
    let id = Closure::<dyn Fn(JsValue) -> JsValue>::new(|x: JsValue| x).into_js_value();
    let o2 = open.clone();
    let check = Closure::<dyn Fn(JsValue) -> bool>::new(move |x: JsValue| -> bool {
        (|| -> R<bool> {
            if !x.is_truthy() {
                return Ok(false);
            }
            let closed = get(&x, "closed");
            if !Array::is_array(&closed) {
                return Ok(false);
            }
            for c in Array::from(&closed).iter() {
                if !all_in(&c, &o2)? {
                    return Ok(false);
                }
            }
            for l in items(&pget(&x, "left")?)?.iter() {
                if !all_in(&l, &o2)? {
                    return Ok(false);
                }
            }
            Ok(true)
        })()
        .unwrap_or(false)
    })
    .into_js_value();
    let sum = g.c("rustOnly", &["path_op_check".into(), obj(&[("job", job)]), "joinChains".into(), id, check])?;
    let pick = |a: &JsValue| -> R<Array> { Ok(items(&pget(a, "from")?)?.iter().map(|i| open.get(jnum(&i) as u32)).collect()) };
    let closed = Array::new();
    let mut from = 0.0;
    for c in items(&pget(&sum, "closed")?)?.iter() {
        let f = pick(&c)?;
        from += f.length() as f64;
        closed.push(&obj(&[("pts", pget(&c, "pts")?), ("from", f.into())]));
    }
    let left = items(&pget(&sum, "left")?)?;
    let made = if closed.length() > 0 { g.c("replaceWithJoined", &[g.c("app", &[])?, closed.into()])? } else { Array::new().into() };
    let left_shapes = Array::new();
    let mut gaps = Vec::new();
    for (k, l) in left.iter().enumerate() {
        for s in pick(&l)?.iter() {
            left_shapes.push(&s);
        }
        if k < 8 {
            gaps.push(jstr(&g.c("fmtLenU", &[(jnum(&pget(&l, "gap")?) / mm).into(), 2.into()])?));
        }
    }
    let mut lines = vec![jstr(&g.tw("heal.done", &[("k", pget(&made, "length")?), ("n", from.into())])?)];
    if left.length() > 0 {
        let more = if left.length() > 8 { " …" } else { "" };
        lines.push(jstr(&g.tw("heal.left", &[("n", left.length().into()), ("gaps", format!("{}{more}", gaps.join(", ")).into())])?));
    }
    for l in &lines {
        fcall(log, &JsValue::NULL, &[l.into()], "log")?;
    }
    // Offene zeigen; ist nichts offen geblieben, die neuen
    let show = if left_shapes.length() > 0 { left_shapes.into() } else { made };
    let ids: Array = items(&show)?.iter().map(|s| get(&s, "id")).collect();
    set(&g.c("app", &[])?, "selectedShapeIds", ids);
    fcall(on_change, &JsValue::NULL, &[], "onChange")?;
    Ok(lines.join("\n"))
}

#[wasm_bindgen]
pub fn heal_open(host: JsValue, log: JsValue, on_change: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let st = g.c("app", &[])?;
    let ids = Set::new(&pget(&st, "selectedShapeIds")?);
    let shapes = items(&pget(&st, "shapes")?)?;
    let sel: Array = shapes.iter().filter(|s| ids.has(&get(s, "id"))).collect();
    let scope = if sel.length() > 0 { sel.clone() } else { shapes };
    let open = Array::new();
    for s in scope.iter() {
        if healable(&g, &s)? {
            open.push(&s);
        }
    }
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("heal-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    for k in items(&g.c("keysWithPrefix", &["heal.".into()])?)?.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    let texts = stringify(&texts.into())?;
    let init = stringify(&obj(&[("tol", jstr(&saved_tol().into()).into()), ("n", open.length().into()), ("sel", (sel.length() > 0).into())]))?;
    let run = Closure::<dyn Fn(f64) -> R<String>>::new(move |tol: f64| heal_run(&g, &open, tol, &log, &on_change)).into_js_value();
    crate::heal::open_heal_dialog(&texts, &init, obj(&[("run", run)]))
}

/// Einzelne Schritte (für den Vergleich mit der alten Fassung)
#[wasm_bindgen]
pub fn heal_run_rs(host: JsValue, open: JsValue, tol: f64, log: JsValue, on_change: JsValue) -> Result<String, JsValue> {
    heal_run(&G(host), &items(&open)?, tol, &log, &on_change)
}
#[wasm_bindgen]
pub fn heal_ok(host: JsValue, s: JsValue) -> Result<bool, JsValue> {
    healable(&G(host), &s)
}
#[wasm_bindgen]
pub fn heal_saved_tol() -> f64 {
    saved_tol()
}
