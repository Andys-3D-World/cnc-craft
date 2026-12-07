//! GENERATOREN STARTEN UND BEARBEITEN IN RUST – vorher src/editor/genEdit.ts (gemeinsam für alle Generatoren).
//!
//! gen_open:  Fenster öffnen; was bei OK neu auf dem Bett liegt, wird als Lauf gekennzeichnet.
//! gen_edit:  dasselbe Fenster mit den Werten des Laufs; bei OK ersetzen die neuen Teile die alten (ein Rückgängig-Schritt).
//! Abbrechen ändert nichts: Solange das Fenster offen ist, bleibt alles, wie es ist – erst done() ersetzt.
//! Die Fenster selbst und die Rechnungen (genRun.ts, genRunRust.ts, genCheck.ts) kommen über die Hülle.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Reflect, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

fn gens(g: &G) -> Object {
    g.v("GENERATORS").unchecked_into()
}
/// `Object.prototype.hasOwnProperty.call(GENERATORS, type)`
fn known(g: &G, ty: &JsValue) -> bool {
    Object::has_own(&gens(g), ty)
}
fn ids_of(list: &JsValue) -> R<Set> {
    let s = Set::new(&JsValue::UNDEFINED);
    for x in items(list)?.iter() {
        s.add(&pget(&x, "id")?);
    }
    Ok(s)
}
fn shapes(g: &G) -> R<JsValue> {
    pget(&g.c("app", &[])?, "shapes")
}
/// Formen, die seit `before` neu sind
fn new_shapes(g: &G, before: &Set) -> R<Array> {
    Ok(items(&shapes(g)?)?.iter().filter(|s| !before.has(&get(s, "id"))).collect())
}
/// `s.gen?.id === id`
fn gen_id_is(s: &JsValue, id: &JsValue) -> bool {
    let gn = get(s, "gen");
    let v = if gn.is_null() || gn.is_undefined() { JsValue::UNDEFINED } else { get(&gn, "id") };
    v == *id
}
fn log(lg: &JsValue, s: JsValue) -> R<()> {
    fcall(lg, &JsValue::NULL, &[s], "log").map(|_| ())
}

/// Ergebnis aufräumen und prüfen: Punkte fast aufeinander weg, Warnung bei zu dünnen Stegen und über dem Bett
fn check_made(g: &G, made: &Array, lg: &JsValue) -> R<()> {
    let k = g.mm();
    for q in made.iter() {
        let pts = get(&q, "points");
        if get(&q, "type") != JsValue::from("polyline") || !Array::is_array(&pts) {
            continue;
        }
        // Listen, die zu den Punkten gehören (z. B. Griffe von Kurven), müssen zusammenpassen: dann nicht anfassen
        let n = Array::from(&pts).length();
        let same_len = Object::values(q.unchecked_ref()).iter().any(|v| v != pts && Array::is_array(&v) && Array::from(&v).length() == n);
        if same_len {
            continue;
        }
        let cleaned = g.c("cleanPoints", &[pts, get(&q, "closed").is_truthy().into(), (0.01 * k).into()])?;
        set(&q, "points", cleaned);
    }
    let paths = Array::new();
    for q in made.iter() {
        if get(&q, "type") == JsValue::from("image") {
            continue;
        }
        for p in items(&g.c("shapeToPaths", &[q.clone()])?)?.iter() {
            let pts: Array = items(&pget(&p, "pts")?)?.iter().map(|c| pt(jnum(&get(&c, "x")) / k, jnum(&get(&c, "y")) / k)).collect();
            paths.push(&obj(&[("s", q.clone()), ("closed", pget(&p, "closed")?), ("pts", pts.into())]));
        }
    }
    let bed = g.c("bedSizeMm", &[])?;
    let (bw, bh) = (pget(&bed, "w")?, pget(&bed, "h")?);
    let over = g.c("outsideBed", &[paths.clone().into(), bw.clone(), bh.clone()])?;
    if over.is_truthy() {
        let f0 = |k: &str| -> R<JsValue> { mc(&pget(&over, k)?, "toFixed", &[0.into()]) };
        log(lg, g.tw("gen.warnBed", &[("w", f0("w")?), ("h", f0("h")?), ("bw", bw), ("bh", bh)])?)?;
    }
    let cuts: Array = paths
        .iter()
        .filter(|p| {
            let m = get(&get(p, "s"), "millingMode");
            get(p, "closed").is_truthy() && (m == JsValue::from("outside") || m == JsValue::from("inside"))
        })
        .collect();
    let limit = g.c("minWebFor", &[g.c("getMachineMode", &[])?])?;
    let web = if cuts.length() <= 2000 { g.c("thinnestWeb", &[cuts.into(), limit.clone()])? } else { JsValue::NULL };
    if !web.is_null() && jnum(&web) < jnum(&limit) {
        log(lg, g.tw("gen.warnWeb", &[("d", mc(&web, "toFixed", &[1.into()])?), ("min", limit)])?)?;
    }
    Ok(())
}

#[wasm_bindgen]
pub fn gen_open(host: JsValue, ty: JsValue, lg: JsValue, finish: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let before = ids_of(&shapes(&g)?)?;
    g.c("takeSettings", &[])?;
    let (g2, t2, l2) = (g.clone(), ty.clone(), lg.clone());
    let done = Closure::<dyn Fn() -> R<()>>::new(move || {
        let g = &g2;
        let settings = g.c("takeSettings", &[])?;
        let made = new_shapes(g, &before)?;
        check_made(g, &made, &l2)?;
        if settings.is_truthy() {
            // Rust kennzeichnet (genRunRust.ts)
            let (g3, m3, t3, s3) = (g.clone(), made.clone(), t2.clone(), settings.clone());
            let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || g3.c("tagRun", &[m3.clone().into(), t3.clone(), s3.clone()])).into_js_value();
            g.c("tagNow", &[made.into(), t2.clone(), settings, ts])?;
        }
        fcall(&finish, &JsValue::NULL, &[], "finish").map(|_| ())
    })
    .into_js_value();
    fcall(&Reflect::get(&gens(&g), &ty)?, &JsValue::NULL, &[lg, done], &jstr(&ty))?;
    g.c("polishGenDialogSoon", &[])?;
    Ok(())
}

/// Der eine Lauf in dieser Auswahl – null: keiner, mehrere oder unbekannter Generator (z. B. aus einer neueren Version)
#[wasm_bindgen]
pub fn gen_run_in_selection(host: JsValue, sel: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let mut list = vec![];
    for s in items(&sel)?.iter() {
        let gi = g.c("readGen", &[s])?;
        if gi.is_truthy() && known(&g, &pget(&gi, "type")?) {
            list.push(gi);
        }
    }
    if list.is_empty() {
        return Ok(JsValue::NULL);
    }
    let id0 = pget(&list[0], "id")?;
    for gi in &list {
        if pget(gi, "id")? != id0 {
            return Ok(JsValue::NULL);
        }
    }
    Ok(list[0].clone())
}

/// Text der Warnung; leer = nichts von Hand geändert
fn warning(g: &G, c: &JsValue, elsewhere: f64) -> R<String> {
    let mut lines: Vec<String> = vec![];
    let gone = jnum(&pget(c, "missing")?) - elsewhere;
    if gone > 0.0 {
        lines.push(jstr(&g.tw("gen.warn.missing", &[("n", gone.into())])?));
    }
    if elsewhere > 0.0 {
        lines.push(jstr(&g.tw("gen.warn.otherBed", &[("n", elsewhere.into())])?));
    }
    for (k, key) in [("extra", "gen.warn.extra"), ("edited", "gen.warn.edited")] {
        let v = pget(c, k)?;
        if v.is_truthy() {
            lines.push(jstr(&g.tw(key, &[("n", v)])?));
        }
    }
    if pget(c, "moved")?.is_truthy() {
        lines.push(jstr(&g.t("gen.warn.moved")?));
    }
    let v = pget(c, "ungrouped")?;
    if v.is_truthy() {
        lines.push(jstr(&g.tw("gen.warn.ungrouped", &[("n", v)])?));
    }
    if lines.is_empty() {
        return Ok(String::new());
    }
    let mut all = vec![jstr(&g.t("gen.warn.head")?)];
    all.extend(lines.iter().map(|l| format!("• {l}")));
    all.push(jstr(&g.t("gen.warn.foot")?));
    Ok(all.join("\n"))
}
/// `window.confirm(text)` (über die Eigenschaft des Fensters, damit ein ersetztes confirm gilt)
fn confirm(text: &str) -> R<bool> {
    let w: JsValue = js_sys::global().into();
    Ok(fcall(&Reflect::get(&w, &"confirm".into())?, &w, &[text.into()], "confirm")?.is_truthy())
}

#[wasm_bindgen]
pub fn gen_edit(host: JsValue, gen: JsValue, lg: JsValue, finish: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let st = g.c("app", &[])?;
    let gid = pget(&gen, "id")?;
    let ty = pget(&gen, "type")?;
    let parts_now = {
        let (st, gid) = (st.clone(), gid.clone());
        move || -> R<Array> { Ok(items(&pget(&st, "shapes")?)?.iter().filter(|s| gen_id_is(s, &gid)).collect()) }
    };
    let parts = parts_now()?;
    if parts.length() == 0 || !known(&g, &ty) {
        return Ok(());
    }
    // Rust und Fenster prüfen beide (genRunRust.ts)
    let p2 = parts.clone();
    let g2 = g.clone();
    let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || g2.c("checkRun", &[p2.clone().into()])).into_js_value();
    let check = g.c("checkRunNow", &[parts.clone().into(), ts])?;
    let mut elsewhere = 0.0;
    let (n, act) = (jnum(&g.c("bedCount", &[])?), g.c("activeBed", &[])?);
    let mut i = 0.0;
    while i < n {
        if JsValue::from(i) != act {
            elsewhere += items(&g.c("bedShapes", &[i.into()])?)?.iter().filter(|s| gen_id_is(s, &gid)).count() as f64;
        }
        i += 1.0;
    }
    let warn = warning(&g, &check, Math::min(elsewhere, jnum(&pget(&check, "missing")?)))?;
    if !warn.is_empty() && !confirm(&warn)? {
        return Ok(());
    }

    let before = ids_of(&pget(&st, "shapes")?)?;
    let pics = Array::new();
    for s in parts.iter() {
        if get(&s, "type") == JsValue::from("image") {
            let p = g.c("imageOfShape", &[s])?;
            if p.is_truthy() {
                pics.push(&p);
            }
        }
    }
    // Fenster sollen nicht die alten Teile als „Auswahl“ verwenden (Puzzle über der Auswahl)
    let keep = pget(&st, "selectedShapeIds")?;
    set(&st, "selectedShapeIds", Array::new());
    g.c("takeSettings", &[])?;
    let (g3, st3, ty3, lg3) = (g.clone(), st.clone(), ty.clone(), lg.clone());
    let angle = pget(&check, "angle")?;
    let open = Closure::<dyn Fn() -> R<()>>::new(move || {
        let (g4, st4, ty4, lg4, fin4, ang4) = (g3.clone(), st3.clone(), ty3.clone(), lg3.clone(), finish.clone(), angle.clone());
        let before = before.clone();
        let parts_now = parts_now.clone();
        let done = Closure::<dyn Fn() -> R<()>>::new(move || {
            let (g, st) = (&g4, &st4);
            let settings = g.c("takeSettings", &[])?;
            let made = new_shapes(g, &before)?;
            check_made(g, &made, &lg4)?;
            let old = parts_now()?;
            if made.length() > 0 && old.length() > 0 {
                let roles: Array = made.iter().map(|s| g.c("roleOf", &[s]).unwrap_or(JsValue::UNDEFINED)).collect();
                let copy = |v: JsValue| g.c("copy", &[v]);
                let all = pget(st, "shapes")?;
                let job = if g.c("importInApp", &[])?.is_truthy() && !g.c("tooBig", &[all.clone()])?.is_truthy() {
                    let s_or_null = if settings.is_undefined() || settings.is_null() { JsValue::NULL } else { settings.clone() };
                    Some(obj(&[
                        ("op", "edit".into()),
                        ("old", copy(old.clone().into())?),
                        ("made", copy(made.clone().into())?),
                        ("all", copy(all.clone())?),
                        ("angle", ang4.clone()),
                        ("type", ty4.clone()),
                        ("settings", copy(s_or_null)?),
                        ("roles", roles.clone().into()),
                    ]))
                } else {
                    None
                };
                g.c("carrySettings", &[old.clone().into(), made.clone().into()])?;
                let replaced = g.c("replaceRun", &[pget(st, "shapes")?, ids_of(&old)?.into(), made.clone().into(), ang4.clone()])?;
                set(st, "shapes", replaced);
                let id = if settings.is_truthy() { g.c("tagRun", &[made.clone().into(), ty4.clone(), settings.clone(), roles.into()])? } else { JsValue::NULL };
                if let Some(job) = job {
                    // Rust rechnet nach (nur Vergleich)
                    let want = obj(&[("list", copy(pget(st, "shapes")?)?), ("made", copy(made.clone().into())?), ("id", id.clone())]);
                    g.c("checkGenRun", &[spread_with(&job, &[("id", id)]), want])?;
                }
                g.c("relinkGenerated", &[old.clone().into(), made.clone().into()])?; // verknüpfte Kopien zeigen die neuen Teile
                set(st, "selectedShapeIds", made.iter().map(|s| get(&s, "id")).collect::<Array>());
                log(&lg4, g.tw("gen.replaced", &[("old", old.length().into()), ("n", made.length().into())])?)?;
            }
            fcall(&fin4, &JsValue::NULL, &[], "finish").map(|_| ())
        })
        .into_js_value();
        fcall(&Reflect::get(&gens(&g3), &ty3)?, &JsValue::NULL, &[lg3.clone(), done], &jstr(&ty3)).map(|_| ())
    })
    .into_js_value();
    g.c("withSettings", &[pget(&gen, "s")?, pics.into(), open])?;
    set(&st, "selectedShapeIds", keep);
    // im Fenster anzeigen, dass bearbeitet wird (als Text, nur eigene Übersetzung) – auch bei Fenstern, die erst gleich kommen
    let g5 = g.clone();
    let mark = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |bx: JsValue| {
        let bx: web_sys::Element = bx.unchecked_into();
        let Some(title) = bx.query_selector("h3")? else {
            return Ok(());
        };
        if title.query_selector(".gen-editing")?.is_some() {
            return Ok(());
        }
        let doc = web_sys::window().and_then(|w| w.document()).ok_or_else(|| terr("no document"))?;
        let m: web_sys::HtmlElement = doc.create_element("span")?.unchecked_into();
        m.set_class_name("gen-editing");
        m.set_text_content(Some(&format!(" – {}", jstr(&g5.t("gen.editing")?))));
        m.style().set_property("opacity", "0.7")?;
        title.append_child(&m)?;
        Ok(())
    })
    .into_js_value();
    g.c("polishGenDialogSoon", &["edit".into(), mark])?;
    Ok(())
}
