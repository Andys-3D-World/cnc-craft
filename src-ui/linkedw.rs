//! VERKNÜPFTE KOPIEN IM EDITOR IN RUST – vorher src/editor/linked.ts.
//!
//! Die Rechnung liegt in linkedCopies.ts / linkRust.ts (getestet); hier nur die Verdrahtung: Abgleich nach jeder
//! Benutzer-Aktion (Rückgängig, histst.rs), die Befehle (verknüpft duplizieren, Original wählen, lösen), die Sperre fürs
//! Knoten-Werkzeug und die Markierung auf der Zeichenfläche (Ketten-Abzeichen, gestrichelter Umriss der Familie).
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Set};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::CanvasRenderingContext2d as Ctx;

const LINK: &str = "#b48cff";

thread_local! {
    static LOG: RefCell<JsValue> = const { RefCell::new(JsValue::NULL) };
}
fn say(msg: JsValue) -> R<()> {
    let f = LOG.with(|l| l.borrow().clone());
    if f.is_function() {
        fcall(&f, &JsValue::NULL, &[msg], "log")?;
    }
    Ok(())
}
fn say_t(g: &G, k: &str, kv: &[(&str, JsValue)]) -> R<()> {
    say(if kv.is_empty() { g.t(k)? } else { g.tw(k, kv)? })
}
fn linked(g: &G, s: &JsValue) -> R<bool> {
    Ok(g.c("isLinked", &[s.clone()])?.is_truthy())
}
fn any_linked(g: &G, list: &JsValue) -> R<bool> {
    for s in items(list)?.iter() {
        if linked(g, &s)? {
            return Ok(true);
        }
    }
    Ok(false)
}
fn shapes(g: &G) -> R<(JsValue, Array)> {
    let st = g.c("app", &[])?;
    let list = items(&pget(&st, "shapes")?)?;
    Ok((st, list))
}

/// nach einer Benutzer-Aktion, bevor sie ein Rückgängig-Schritt wird (true = Formen geändert)
fn sync_after_action(g: &G, before: JsValue) -> R<bool> {
    let (st, list) = shapes(g)?;
    let others = g.c("otherLists", &[])?;
    let mut any = false;
    for s in list.iter() {
        if get(&s, "link").is_truthy() || get(&s, "linkFrame").is_truthy() {
            any = true;
            break;
        }
    }
    if !any {
        for l in items(&others)?.iter() {
            if any_linked(g, &l)? {
                any = true;
                break;
            }
        }
    }
    if !any {
        return Ok(false);
    }
    let r = g.c("syncChecked", &[pget(&st, "shapes")?, before, others])?;
    if pget(&r, "blocked")?.is_truthy() {
        say_t(g, "link.blocked", &[])?;
    }
    let orphaned = pget(&r, "orphaned")?;
    if orphaned.is_truthy() {
        say_t(g, "link.orphaned", &[("n", orphaned)])?;
    }
    Ok(pget(&r, "changed")?.is_truthy())
}

/// nach Rückgängig/Wiederholen: Kopien folgen Originalen, die auf einem anderen Bett liegen
fn refresh_shown(g: &G) -> R<bool> {
    let (st, list) = shapes(g)?;
    if !any_linked(g, &list.into())? {
        return Ok(false);
    }
    Ok(g.c("refreshChecked", &[pget(&st, "shapes")?, g.c("linkLists", &[])?])?.is_truthy())
}

#[wasm_bindgen]
pub fn lk_init(host: JsValue, append: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    LOG.with(|l| *l.borrow_mut() = append);
    let g1 = g.clone();
    let report = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |key: JsValue| say(g1.c("t", &[key])?)).into_js_value();
    g.c("setLinkReport", &[report])?;
    let g2 = g.clone();
    let sync = Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |before: JsValue| sync_after_action(&g2, before)).into_js_value();
    let g3 = g.clone();
    let refresh = Closure::<dyn Fn() -> R<bool>>::new(move || refresh_shown(&g3)).into_js_value();
    crate::histst::hist_set_link_hooks(sync, refresh);
    Ok(())
}

/// Verknüpfte Kopien einer Auswahl: lose Formen werden erst zu einem Teil gruppiert (damit Löcher bei ihrem Umriss
/// bleiben, wenn später nur eines geändert wird). Gibt die zu kopierende Auswahl zurück.
#[wasm_bindgen]
pub fn lk_prepare(host: JsValue, sel: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let all = items(&sel)?;
    let loose = Array::new();
    for s in all.iter() {
        if !get(&s, "groupId").is_truthy() && !linked(&g, &s)? {
            loose.push(&s);
        }
    }
    if all.length() > 1 && loose.length() > 1 {
        let gid = format!("grp-{}", jstr(&g.c("newId", &[])?));
        for s in loose.iter() {
            set(&s, "groupId", gid.as_str());
        }
        say_t(&g, "link.grouped", &[])?;
    }
    Ok(sel)
}

/// Das Knoten-Werkzeug darf keine verknüpfte Kopie nehmen (ihre Form kommt vom Original)
#[wasm_bindgen]
pub fn lk_guard(host: JsValue, s: JsValue) -> Result<bool, JsValue> {
    let g = G(host);
    if !linked(&g, &s)? {
        return Ok(false);
    }
    say_t(&g, "link.nodeBlocked", &[])?;
    Ok(true)
}

/// Ausgewählte verknüpfte Kopien werden normale Formen
#[wasm_bindgen]
pub fn lk_unlink(host: JsValue, sel: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let n = g.c("unlinkShapes", &[sel])?;
    if n.is_truthy() {
        say_t(&g, "link.unlinked", &[("n", n)])
    } else {
        say_t(&g, "link.noneSelected", &[])
    }
}

/// Kennungen der Originale der Auswahl (ein gewähltes Original zählt selbst)
fn roots_of(g: &G, sel: &Array) -> R<Set> {
    let roots = Set::new(&JsValue::UNDEFINED);
    for s in sel.iter() {
        roots.add(&if linked(g, &s)? { pget(&pget(&s, "link")?, "of")? } else { pget(&s, "id")? });
    }
    Ok(roots)
}
fn group_set(list: &Array) -> R<Set> {
    let groups = Set::new(&JsValue::UNDEFINED);
    for s in list.iter() {
        let gid = pget(&s, "groupId")?;
        if gid.is_truthy() {
            groups.add(&gid);
        }
    }
    Ok(groups)
}

/// Die Originale der gewählten Kopien wählen (wenn sie auf diesem Bett liegen)
#[wasm_bindgen]
pub fn lk_select_original(host: JsValue, sel: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (st, list) = shapes(&g)?;
    let copies = Array::new();
    for s in items(&sel)?.iter() {
        if linked(&g, &s)? {
            copies.push(&s);
        }
    }
    if copies.length() == 0 {
        return say_t(&g, "link.noneSelected", &[]);
    }
    let roots = roots_of(&g, &copies)?;
    let here: Array = list.iter().filter(|s| roots.has(&get(s, "id"))).collect();
    if here.length() == 0 {
        let mut at = -1i32;
        for (i, l) in items(&g.c("linkLists", &[])?)?.iter().enumerate() {
            if items(&l)?.iter().any(|s| roots.has(&get(&s, "id"))) {
                at = i as i32;
                break;
            }
        }
        let bed = if at >= 0 { g.c("bedName", &[Math::floor(at as f64 / 2.0).into()])? } else { "?".into() };
        return say_t(&g, "link.originalElsewhere", &[("bed", bed)]);
    }
    let groups = group_set(&here)?;
    let ids: Array = list
        .iter()
        .filter(|s| {
            let gid = get(s, "groupId");
            roots.has(&get(s, "id")) || (gid.is_truthy() && groups.has(&gid))
        })
        .map(|s| get(&s, "id"))
        .collect();
    set(&st, "selectedShapeIds", ids);
    Ok(())
}

/// Original(e) und alle verknüpften Kopien auf diesem Bett wählen
#[wasm_bindgen]
pub fn lk_select_family(host: JsValue, sel: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (st, list) = shapes(&g)?;
    let sel = items(&sel)?;
    let roots = roots_of(&g, &sel)?;
    let fam = Array::new();
    for s in list.iter() {
        if roots.has(&pget(&s, "id")?) || (linked(&g, &s)? && roots.has(&pget(&pget(&s, "link")?, "of")?)) {
            fam.push(&s);
        }
    }
    if fam.length() <= sel.length() && !any_linked(&g, &sel.clone().into())? && !any_linked(&g, &fam.clone().into())? {
        return say_t(&g, "link.noneSelected", &[]);
    }
    let groups = group_set(&fam)?;
    let ids: Array = list
        .iter()
        .filter(|s| {
            let gid = get(s, "groupId");
            fam.includes(s, 0) || (gid.is_truthy() && groups.has(&gid))
        })
        .map(|s| get(&s, "id"))
        .collect();
    let n = ids.length();
    set(&st, "selectedShapeIds", ids);
    say_t(&g, "link.selected", &[("n", n.into())])
}

/// Kontextmenü: ist in dieser Auswahl etwas verknüpft?
#[wasm_bindgen]
pub fn lk_state(host: JsValue, sel: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let refs: Set = g.c("referencedIds", &[g.c("linkLists", &[])?])?.unchecked_into();
    let (mut copies, mut originals) = (0u32, 0u32);
    for s in items(&sel)?.iter() {
        if linked(&g, &s)? {
            copies += 1;
        }
        if refs.has(&pget(&s, "id")?) {
            originals += 1;
        }
    }
    Ok(obj(&[("copies", copies.into()), ("originals", originals.into())]))
}

/// Generator neu gemacht: Kopien, die die alten Teile zeigten, zeigen jetzt die neuen (alle Betten)
#[wasm_bindgen]
pub fn lk_relink(host: JsValue, old_parts: JsValue, made: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let mut any = false;
    for l in items(&g.c("linkLists", &[])?)?.iter() {
        if any_linked(&g, &l)? {
            any = true;
            break;
        }
    }
    if !any {
        return Ok(());
    }
    g.c("relinkChecked", &[g.c("linkLists", &[])?, old_parts, made, g.v("newId")])?;
    Ok(())
}

// =====================================================================
// MARKIERUNG AUF DER ZEICHENFLÄCHE
// =====================================================================

/// Kleines Ketten-Zeichen: zwei runde Glieder unter 45°
fn chain(ctx: &Ctx, x: f64, y: f64, filled: bool) -> R<()> {
    ctx.save();
    ctx.translate(x, y)?;
    ctx.set_fill_style_str(if filled { LINK } else { "rgba(20,20,30,0.85)" });
    ctx.set_stroke_style_str(LINK);
    ctx.set_line_width(1.2);
    ctx.begin_path();
    ctx.arc(0.0, 0.0, 8.0, 0.0, std::f64::consts::PI * 2.0)?;
    ctx.fill();
    ctx.stroke();
    ctx.rotate(-std::f64::consts::PI / 4.0)?;
    ctx.set_stroke_style_str(if filled { "#1b1030" } else { LINK });
    ctx.set_line_width(1.6);
    for dx in [-2.6, 2.6] {
        ctx.begin_path();
        ctx.ellipse(dx, 0.0, 3.6, 2.3, 0.0, 0.0, std::f64::consts::PI * 2.0)?;
        ctx.stroke();
    }
    ctx.restore();
    Ok(())
}

/// Ketten-Abzeichen an jeder verknüpften Kopie (hohl) und jedem Original mit Kopien (gefüllt); Umriss der Familie gestrichelt
#[wasm_bindgen]
pub fn lk_draw(host: JsValue, ctx: JsValue, selected_ids: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let ctx: Ctx = ctx.unchecked_into();
    let (_, list) = shapes(&g)?;
    if list.length() == 0 {
        return Ok(());
    }
    let refs: Set = g.c("referencedIds", &[g.c("linkLists", &[])?])?.unchecked_into();
    if refs.size() == 0 {
        return Ok(());
    }
    // Teile in der Reihenfolge, in der sie zuerst vorkommen (wie Map in JS)
    let mut units: Vec<(String, Array, bool)> = Vec::new();
    for s in list.iter() {
        let copy = linked(&g, &s)?;
        let orig = refs.has(&pget(&s, "id")?);
        if !copy && !orig {
            continue;
        }
        let gid = pget(&s, "groupId")?;
        let base = if gid.is_truthy() { gid } else { pget(&s, "id")? };
        let k = format!("{}{}", jstr(&base), if copy { "|c" } else { "|o" });
        match units.iter().position(|u| u.0 == k) {
            Some(i) => {
                units[i].1.push(&s);
            }
            None => {
                let a = Array::new();
                a.push(&s);
                units.push((k, a, !copy));
            }
        }
    }
    // Familie der Auswahl: gestrichelter Umriss
    let sel = Set::new(&selected_ids);
    let roots = Set::new(&JsValue::UNDEFINED);
    for s in list.iter() {
        if sel.has(&pget(&s, "id")?) {
            roots.add(&if linked(&g, &s)? { pget(&pget(&s, "link")?, "of")? } else { pget(&s, "id")? });
        }
    }
    ctx.save();
    if roots.size() > 0 {
        let dash = Array::of2(&5.0.into(), &4.0.into());
        ctx.set_line_dash(&dash)?;
        ctx.set_stroke_style_str(LINK);
        ctx.set_line_width(1.6);
        for s in list.iter() {
            let id = pget(&s, "id")?;
            if sel.has(&id) {
                continue;
            }
            let own = roots.has(&id) && refs.has(&id);
            if !own && !(linked(&g, &s)? && roots.has(&pget(&pget(&s, "link")?, "of")?)) {
                continue;
            }
            for p in items(&g.c("shapeToPaths", &[s.clone()])?)?.iter() {
                let pts = items(&pget(&p, "pts")?)?;
                if pts.length() < 2 {
                    continue;
                }
                ctx.begin_path();
                for (i, q) in pts.iter().enumerate() {
                    let k = g.c("toScreen", &[pget(&q, "x")?, pget(&q, "y")?])?;
                    let (x, y) = (jnum0(&pget(&k, "x")?), jnum0(&pget(&k, "y")?));
                    if i > 0 {
                        ctx.line_to(x, y);
                    } else {
                        ctx.move_to(x, y);
                    }
                }
                if pget(&p, "closed")?.is_truthy() {
                    ctx.close_path();
                }
                ctx.stroke();
            }
        }
        ctx.set_line_dash(&Array::new())?;
    }
    for (_, list, original) in units {
        let b = g.c("groupBounds", &[list.into()])?;
        if !b.is_truthy() {
            continue;
        }
        let p = g.c("toScreen", &[pget(&b, "minX")?, pget(&b, "maxY")?])?;
        // außerhalb des Auswahl-Griffs an der Ecke
        chain(&ctx, jnum0(&pget(&p, "x")?) - 12.0, jnum0(&pget(&p, "y")?) - 12.0, original)?;
    }
    ctx.restore();
    Ok(())
}
fn jnum0(v: &JsValue) -> f64 {
    crate::edcmd::jnum(v)
}
