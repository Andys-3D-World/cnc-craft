//! WERKZEUG „BEDINGUNG“ IN RUST – vorher src/editor/constrainTool.ts (gleiche Klicks, gleiche Zeichen, gleiche Meldungen).
//!
//! Art oben in der Leiste wählen, dann Strecke(n), Punkte oder Kreise anklicken (Waagerecht, Senkrecht, Parallel,
//! Rechtwinklig, Winkel, Gleich lang, Länge, Punkte verbinden, Auf Linie/Kreis, Festhalten, Tangential, Gleiche Mitte).
//! Gelöst wird wie bisher im Rechenkern (sketchsolve.rs über readInRust/rustNow, sonst sketchSolve.ts); hier: was
//! angeklickt wird, welche Bedingung daraus wird, das Zurückschreiben in die Formen, die Zeichen an den Strecken und die
//! Anzeige, wie weit die Skizze bestimmt ist. Der gemeinsame Zustand (conTool: Klicks, Maus, gewähltes Zeichen) bleibt
//! als Daten in der Hülle, die Zeichen-Rechtecke und der Zwischenspeicher der Freiheitsgrade liegen hier.
use crate::edcmd::{f1, jnum, jstr, sv};
use crate::fixw::{arr, fixed, get, js_str, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Map, Math, Object, Promise, Reflect, RegExp, Set};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

type R<T> = Result<T, JsValue>;
type Wt = Rc<dyn Fn(&str, u32) -> f64>;

const KINDS: [&str; 12] = ["h", "v", "par", "perp", "eq", "len", "ang", "coin", "on", "fix", "tan", "conc"];

/// Was bei jedem Klick angeklickt werden darf
fn steps(k: &str) -> &'static [&'static [&'static str]] {
    match k {
        "h" | "v" => &[&["seg"]],
        "len" => &[&["seg", "cir"]],
        "fix" => &[&["pt"]],
        "par" | "perp" | "ang" => &[&["seg"], &["seg"]],
        "eq" => &[&["seg", "cir"], &["seg", "cir"]],
        "coin" => &[&["pt"], &["pt"]],
        "on" => &[&["pt"], &["seg", "cir"]],
        "tan" => &[&["seg", "cir"], &["seg", "cir"]],
        _ => &[&["cir"], &["cir"]], // conc
    }
}

struct Glyph {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    owner: JsValue,
    idx: f64,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static GLYPHS: RefCell<Vec<Glyph>> = const { RefCell::new(Vec::new()) };
    static FREE: RefCell<HashMap<String, JsValue>> = RefCell::new(HashMap::new());
}

// ------------------------------------------------------------------ Helfer

fn h() -> JsValue {
    HOST.with(|x| x.borrow().clone()).map(|h| h.0).unwrap_or(JsValue::UNDEFINED)
}
fn hv(k: &str) -> JsValue {
    get(&h(), k)
}
fn fcall(f: &JsValue, this: &JsValue, args: &[JsValue], name: &str) -> R<JsValue> {
    let f: Function = f
        .clone()
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{name} is not a function"))))?;
    f.apply(this, &args.iter().collect::<Array>())
}
fn c(k: &str, args: &[JsValue]) -> R<JsValue> {
    fcall(&hv(k), &JsValue::NULL, args, k)
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Err(js_sys::TypeError::new(&format!("Cannot read properties of {} (reading '{k}')", jstr(o))).into());
    }
    fcall(&get(o, k), o, args, k)
}
fn t(k: &str) -> R<String> {
    Ok(jstr(&c("t", &[k.into()])?))
}
fn tv(k: &str, vars: &[(&str, JsValue)]) -> R<String> {
    Ok(jstr(&c("t", &[k.into(), obj(vars)])?))
}
fn tool_log(s: &str) -> R<()> {
    c("toolLog", &[s.into()]).map(|_| ())
}
fn app() -> R<JsValue> {
    c("app", &[])
}
fn mm() -> f64 {
    jnum(&hv("MM"))
}
fn con_tool() -> JsValue {
    hv("conTool")
}
fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
/// `{ x: o.x, y: o.y }` (Werte unverändert)
fn rpt(o: &JsValue) -> JsValue {
    obj(&[("x", get(o, "x")), ("y", get(o, "y"))])
}
fn at(a: &JsValue, i: f64) -> JsValue {
    if a.is_null() || a.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(a, &JsValue::from_f64(i)).unwrap_or(JsValue::UNDEFINED)
}
fn len(a: &JsValue) -> f64 {
    jnum(&get(a, "length"))
}
fn spread(a: &JsValue) -> JsValue {
    Object::assign(&Object::new(), a.unchecked_ref()).into()
}
fn keys(o: &JsValue) -> Vec<String> {
    if o.is_null() || o.is_undefined() {
        return vec![];
    }
    Object::keys(o.unchecked_ref::<Object>()).iter().map(|k| jstr(&k)).collect()
}
fn json(v: &JsValue) -> R<JsValue> {
    mc(&get(&js_sys::global().into(), "JSON"), "stringify", &[v.clone()])
}
fn is_inch() -> R<bool> {
    Ok(c("isInch", &[])?.is_truthy())
}
fn kind() -> String {
    let k = get(&hv("options"), "conKind");
    match k.as_string() {
        Some(s) if KINDS.contains(&s.as_str()) => s,
        _ => "h".into(),
    }
}
/// `txt.replace(/^[øØ⌀]\s*/, "")`
fn strip_dia(s: &str) -> String {
    String::from(js_sys::JsString::from(s).replace_by_pattern(&RegExp::new("^[øØ⌀]\\s*", ""), ""))
}

// ------------------------------------------------------------------ Formen

fn usable_line(s: &JsValue) -> bool {
    if !s.is_truthy() || get(s, "textData").is_truthy() || get(s, "isText").is_truthy() || ty(s) == "image" {
        return false;
    }
    if ty(s) == "rect" {
        return true;
    }
    let pts = get(s, "points");
    if ty(s) != "polyline" || !(len(&pts) >= 2.0) || len(&pts) > 2000.0 {
        return false;
    }
    let differs = |n: &JsValue, k: &str| {
        let q = get(n, k);
        q.is_truthy() && (get(&q, "x") != get(n, "x") || get(&q, "y") != get(n, "y"))
    };
    !arr(&get(s, "bez")).iter().any(|n| differs(n, "hi") || differs(n, "ho"))
}
fn ty(s: &JsValue) -> String {
    get(s, "type").as_string().unwrap_or_default()
}
fn is_circle(s: &JsValue) -> bool {
    ty(s) == "circle" && !get(s, "textData").is_truthy()
}
fn is_arc(s: &JsValue) -> bool {
    ty(s) == "arc" && !get(s, "textData").is_truthy()
}
fn is_curve(s: &JsValue) -> bool {
    let bez = get(s, "bez");
    ty(s) == "polyline" && !get(s, "textData").is_truthy() && Array::is_array(&bez) && len(&bez) >= 2.0 && !usable_line(s)
}
/// Kennung der Form in ns: Polylinie = Punktzahl, -1 Kreis, -2 Bogen, -(100000 + Knoten) Kurve
fn ns_of(s: &JsValue) -> JsValue {
    if is_circle(s) {
        (-1.0).into()
    } else if is_arc(s) {
        (-2.0).into()
    } else if is_curve(s) {
        (-(100000.0 + len(&get(s, "bez")))).into()
    } else {
        get(&get(s, "points"), "length")
    }
}
/// Punktliste für den Rechenkern: Polylinie = ihre Punkte, Kreis = [Mitte, {x: Radius}], Bogen = [Start, Ende, Mitte des Bogens]
fn vec(s: &JsValue) -> R<JsValue> {
    if is_circle(s) {
        return Ok(Array::of2(&rpt(s), &pt(num(s, "w").abs(), 0.0)).into());
    }
    if is_arc(s) {
        let (x, y) = (num(s, "x"), num(s, "y"));
        let mid = obj(&[("x", get(s, "midX")), ("y", get(s, "midY"))]);
        return Ok(Array::of3(&rpt(s), &pt(x + num(s, "w"), y + num(s, "h")), &mid).into());
    }
    if is_curve(s) {
        return Ok(arr(&get(s, "bez")).iter().map(rpt).collect::<Array>().into());
    }
    if s.is_null() || s.is_undefined() {
        return Err(js_sys::TypeError::new("Cannot read properties of undefined (reading 'points')").into());
    }
    Ok(get(s, "points"))
}
fn snapshot(s: &JsValue) -> R<Array> {
    Ok(arr(&vec(s)?).iter().map(spread).collect())
}
/// Kreis oder Bogen einer Form: Mitte und Radius
fn circle_of(s: &JsValue) -> R<Option<(JsValue, f64)>> {
    if is_circle(s) {
        return Ok(Some((rpt(s), num(s, "w").abs())));
    }
    if is_arc(s) {
        let v = vec(s)?;
        let k = c("circumcircle", &[at(&v, 0.0), at(&v, 1.0), at(&v, 2.0)])?;
        if k.is_null() || k.is_undefined() {
            return Ok(None);
        }
        return Ok(Some((get(&k, "c"), num(&k, "r"))));
    }
    Ok(None)
}
fn write_back(s: &JsValue, pts: &JsValue) -> R<()> {
    let p = |i: f64| at(pts, i);
    if is_circle(s) {
        sv(s, "x", get(&p(0.0), "x"));
        sv(s, "y", get(&p(0.0), "y"));
        sv(s, "w", num(&p(1.0), "x").abs());
        sv(s, "h", num(&p(1.0), "x").abs());
        return Ok(());
    }
    if is_arc(s) {
        sv(s, "x", get(&p(0.0), "x"));
        sv(s, "y", get(&p(0.0), "y"));
        sv(s, "w", num(&p(1.0), "x") - num(&p(0.0), "x"));
        sv(s, "h", num(&p(1.0), "y") - num(&p(0.0), "y"));
        sv(s, "midX", get(&p(2.0), "x"));
        sv(s, "midY", get(&p(2.0), "y"));
        return Ok(());
    }
    if is_curve(s) {
        // Knoten verschieben, ihre Griffe gleich mit, dann die Kurve neu glätten
        let bez: Array = arr(&get(s, "bez"))
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let q = p(i as f64);
                let (dx, dy) = (num(&q, "x") - num(n, "x"), num(&q, "y") - num(n, "y"));
                let o = spread(n);
                sv(&o, "x", get(&q, "x"));
                sv(&o, "y", get(&q, "y"));
                let moved = |k: &str| {
                    let hnd = get(n, k);
                    if hnd.is_truthy() {
                        pt(num(&hnd, "x") + dx, num(&hnd, "y") + dy)
                    } else {
                        hnd
                    }
                };
                sv(&o, "hi", moved("hi"));
                sv(&o, "ho", moved("ho"));
                o
            })
            .collect();
        sv(s, "bez", bez);
        c("syncPoints", &[s.clone()])?;
        crate::edcmd::del(s, "tabPts");
        return Ok(());
    }
    sv(s, "points", pts.clone());
    let bez = get(s, "bez");
    if bez.is_truthy() && len(&bez) == len(pts) {
        let nb: Array = arr(pts)
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let o = spread(&at(&bez, i as f64));
                sv(&o, "x", get(q, "x"));
                sv(&o, "y", get(q, "y"));
                o
            })
            .collect();
        sv(s, "bez", nb); // gerade Knoten 1:1
    } else {
        crate::edcmd::del(s, "bez");
    }
    crate::edcmd::del(s, "tabPts");
    if get(s, "tabMode").as_string().as_deref() == Some("manual") {
        sv(s, "tabMode", "auto");
    }
    c("updatePolylineBounds", &[s.clone()])?;
    Ok(())
}

// ------------------------------------------------------------------ Gespeicherte Bedingungen

fn by_id() -> R<Map> {
    let m = Map::new();
    for s in arr(&get(&app()?, "shapes")) {
        m.set(&get(&s, "id"), &s);
    }
    Ok(m)
}
fn ids_of(con: &JsValue) -> R<Vec<String>> {
    Ok(arr(&c("idsOf", &[con.clone()])?).iter().map(jstr).collect())
}
/// gilt die Bedingung noch? (Formen da, Punktzahl unverändert, Besitzer ist beteiligt)
fn alive(con: &JsValue, owner: &JsValue, map: &Map) -> R<bool> {
    let ns = get(con, "ns");
    let ids = keys(&if ns.is_truthy() { ns.clone() } else { Object::new().into() });
    if !ids.iter().any(|i| JsValue::from_str(i) == *owner) {
        return Ok(false);
    }
    let shape_ok = ids.iter().all(|id| {
        let s = map.get(&id.into());
        let n = get(&ns, id);
        if n.as_f64() == Some(-1.0) {
            is_circle(&s)
        } else if n.as_f64() == Some(-2.0) {
            is_arc(&s)
        } else if jnum(&n) <= -100000.0 {
            is_curve(&s) && len(&get(&s, "bez")) == -jnum(&n) - 100000.0
        } else {
            ty(&s) == "polyline" && !is_curve(&s) && get(&get(&s, "points"), "length") == n
        }
    });
    Ok(shape_ok && ids_of(con)?.iter().all(|id| ids.contains(id)))
}
struct Entry {
    owner: JsValue,
    idx: f64,
    c: JsValue,
}
fn all_cons() -> R<Vec<Entry>> {
    let map = by_id()?;
    let mut out = vec![];
    for s in arr(&get(&app()?, "shapes")) {
        let g = get(&s, "gcons");
        if g.is_null() || g.is_undefined() {
            continue;
        }
        for (idx, con) in arr(&g).into_iter().enumerate() {
            if alive(&con, &get(&s, "id"), &map)? {
                out.push(Entry { owner: s.clone(), idx: idx as f64, c: con });
            }
        }
    }
    Ok(out)
}
fn has_cons(id: &JsValue) -> R<bool> {
    for e in all_cons()? {
        let ns = get(&e.c, "ns");
        if ns.is_object() && Reflect::has(&ns, id).unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}
fn prune() -> R<()> {
    let map = by_id()?;
    for s in arr(&get(&app()?, "shapes")) {
        if !get(&get(&s, "gcons"), "length").is_truthy() {
            continue;
        }
        let mut keep = vec![];
        for con in arr(&get(&s, "gcons")) {
            if alive(&con, &get(&s, "id"), &map)? {
                keep.push(con);
            }
        }
        if keep.is_empty() {
            crate::edcmd::del(&s, "gcons");
        } else {
            sv(&s, "gcons", keep.iter().collect::<Array>());
        }
    }
    Ok(())
}
/// Alle Bedingungen, die über gemeinsame Formen mit ids verbunden sind, und die beteiligten Formen
fn component(ids: &[String], extra: &[JsValue]) -> R<(Vec<JsValue>, Vec<String>)> {
    let list: Vec<JsValue> = all_cons()?.into_iter().map(|e| e.c).chain(extra.iter().cloned()).collect();
    let mut shapes: Vec<String> = vec![];
    for id in ids {
        if !shapes.contains(id) {
            shapes.push(id.clone());
        }
    }
    let cons = Set::new(&JsValue::UNDEFINED);
    let mut order: Vec<JsValue> = vec![];
    let mut grew = true;
    while grew {
        grew = false;
        for con in &list {
            if cons.has(con) {
                continue;
            }
            let cid = keys(&get(con, "ns"));
            if cid.iter().any(|id| shapes.contains(id)) {
                cons.add(con);
                order.push(con.clone());
                for id in cid {
                    if !shapes.contains(&id) {
                        shapes.push(id);
                    }
                }
                grew = true;
            }
        }
    }
    Ok((order, shapes))
}

/// Daten für den Rechenkern: Formen (Map id → Punkte), Gewichte, Gewichtsfunktion
struct Job {
    map: Map,
    cons: Array,
    shapes: Map,
    weights: JsValue,
    wt: JsValue,
}
fn job(ids: &[String], extra: &[JsValue], weight: Wt) -> R<Option<Job>> {
    let map = by_id()?;
    let (cons, comp) = component(ids, extra)?;
    if cons.is_empty() {
        return Ok(None);
    }
    let shapes = Map::new();
    for id in &comp {
        shapes.set(&id.into(), &vec(&map.get(&id.into()))?);
    }
    // Kreise verschieben sich lieber, als ihre Größe zu ändern
    let circ: Rc<Vec<String>> = Rc::new(comp.iter().filter(|id| is_circle(&map.get(&(*id).into()))).cloned().collect());
    let wt_r = {
        let circ = circ.clone();
        let weight = weight.clone();
        move |id: &str, i: u32| weight(id, i) * if i == 1 && circ.iter().any(|c| c == id) { 1e4 } else { 1.0 }
    };
    let weights = Object::new();
    for id in &comp {
        let n = len(&shapes.get(&id.into())) as u32;
        let w: Array = (0..n).map(|i| JsValue::from(wt_r(id, i))).collect();
        let _ = Reflect::set(&weights, &id.into(), &w);
    }
    let wt = Closure::<dyn Fn(JsValue, JsValue) -> JsValue>::new(move |id: JsValue, i: JsValue| {
        JsValue::from(wt_r(&jstr(&id), jnum(&i) as u32))
    })
    .into_js_value();
    Ok(Some(Job { map, cons: cons.iter().collect(), shapes, weights: weights.into(), wt }))
}
fn entries(m: &Map) -> Array {
    Array::from(&m.entries().into())
}
/// Antwort des Rechenkerns brauchbar? (ok-Feld, je Form gleich viele endliche Punkte)
fn usable(x: &JsValue, shapes: &Map) -> bool {
    let ok = get(x, "ok");
    if ok.as_bool().is_none() {
        return false;
    }
    if !ok.is_truthy() {
        return true;
    }
    let list = get(x, "shapes");
    Array::is_array(&list)
        && arr(&list).iter().all(|e| {
            let (id, pts) = (at(e, 0.0), at(e, 1.0));
            shapes.has(&id)
                && Array::is_array(&pts)
                && len(&pts) == len(&shapes.get(&id))
                && arr(&pts).iter().all(|q| {
                    get(q, "x").as_f64().is_some_and(f64::is_finite) && get(q, "y").as_f64().is_some_and(f64::is_finite)
                })
        })
}
fn changed_pts(pts: &JsValue, before: &JsValue) -> bool {
    !arr(pts).iter().enumerate().all(|(i, q)| {
        let b = at(before, i as f64);
        get(q, "x") == get(&b, "x") && get(q, "y") == get(&b, "y")
    })
}
fn touch_shapes() -> R<()> {
    let st = app()?;
    sv(&st, "shapes", arr(&get(&st, "shapes")).iter().collect::<Array>());
    Ok(())
}

/// Lösen beim Abschließen (Klick, Eingabe, Loslassen): readInRust (in der App Rust, sonst das Fenster), dann in die Zeichnung
async fn solve_apply_rust(ids: Vec<String>, extra: Vec<JsValue>, weight: Wt) -> R<bool> {
    let Some(j) = job(&ids, &extra, weight)? else {
        return Ok(true);
    };
    let (shapes, cons, wt) = (j.shapes.clone(), j.cons.clone(), j.wt.clone());
    let ts = Closure::<dyn Fn() -> Result<JsValue, JsValue>>::new(move || {
        let r = c("solve", &[shapes.clone().into(), cons.clone().into(), wt.clone()])?;
        Ok(obj(&[("ok", get(&r, "ok")), ("shapes", Array::from(&get(&r, "shapes")).into())]))
    })
    .into_js_value();
    let sh = j.shapes.clone();
    let us = f1(move |x| usable(&x, &sh).into());
    let args = obj(&[("shapes", entries(&j.shapes).into()), ("cons", j.cons.clone().into()), ("weights", j.weights.clone())]);
    let p: Promise = c("readInRust", &["sketch_solve".into(), args, ts, obj(&[("usable", us)])])?.dyn_into()?;
    let r = JsFuture::from(p).await?;
    if !get(&r, "ok").is_truthy() {
        return Ok(false);
    }
    let now = by_id()?;
    for e in arr(&get(&r, "shapes")) {
        let (id, pts) = (at(&e, 0.0), at(&e, 1.0));
        let before = j.shapes.get(&id);
        let s = now.get(&id);
        if !s.is_truthy() || !changed_pts(&pts, &before) {
            continue;
        }
        write_back(&s, &pts)?;
    }
    touch_shapes()?;
    Ok(true)
}

/// Lösen sofort (beim Ziehen eines Punkts): Rust als WebAssembly (rustNow), sonst das Fenster
fn solve_apply(ids: &[String], extra: &[JsValue], weight: Wt) -> R<bool> {
    let Some(j) = job(ids, extra, weight)? else {
        return Ok(true);
    };
    let args = obj(&[("shapes", entries(&j.shapes).into()), ("cons", j.cons.clone().into()), ("weights", j.weights.clone())]);
    let now = c("rustNow", &["sketch_solve".into(), args])?;
    let good = now.is_truthy() && usable(&now, &j.shapes);
    let (ok, list) = if good {
        (get(&now, "ok").is_truthy(), arr(&get(&now, "shapes")))
    } else {
        let r = c("solve", &[j.shapes.clone().into(), j.cons.clone().into(), j.wt.clone()])?;
        (get(&r, "ok").is_truthy(), arr(&Array::from(&get(&r, "shapes")).into()))
    };
    if !ok {
        return Ok(false);
    }
    // wie new Map(…): eine Kennung zweimal → der letzte Eintrag zählt, an der Stelle des ersten
    let m = Map::new();
    for e in &list {
        m.set(&at(e, 0.0), &at(e, 1.0));
    }
    for e in arr(&entries(&m).into()) {
        let (id, pts) = (at(&e, 0.0), at(&e, 1.0));
        if !changed_pts(&pts, &j.shapes.get(&id)) {
            continue;
        }
        write_back(&j.map.get(&id), &pts)?;
    }
    touch_shapes()?;
    Ok(true)
}

// ------------------------------------------------------------------ Anklicken

struct Found {
    pick: JsValue,
    d: f64,
    s: JsValue,
    a: JsValue,
    b: JsValue,
    p: JsValue,
    c: JsValue,
    r: JsValue,
}
fn found(pick: JsValue, d: f64, s: &JsValue) -> Found {
    let u = JsValue::UNDEFINED;
    Found { pick, d, s: s.clone(), a: u.clone(), b: u.clone(), p: u.clone(), c: u.clone(), r: u }
}
fn pick_of(t: &str, r: &[(&str, JsValue)]) -> JsValue {
    obj(&[("t", t.into()), ("ref", obj(r))])
}

/// Nächstes Ziel unter der Maus; Punkte haben Vorrang (sie liegen ja auch auf Strecken)
fn find_at(world: &JsValue, types: &[&str]) -> R<Option<Found>> {
    let seg_tol = jnum(&c("screenDist", &[10.into()])?);
    let pt_tol = jnum(&c("screenDist", &[12.into()])?);
    let (wx, wy) = (num(world, "x"), num(world, "y"));
    let mut best: Option<Found> = None;
    let mut take = |mut f: Found, tol: f64, bonus: f64| {
        if f.d <= tol && best.as_ref().is_none_or(|b| f.d - bonus < b.d) {
            f.d -= bonus;
            best = Some(f);
        }
    };
    let has = |k: &str| types.contains(&k);
    for s in arr(&get(&app()?, "shapes")) {
        let id = get(&s, "id");
        if is_circle(&s) {
            let (x, y) = (num(&s, "x"), num(&s, "y"));
            let r = num(&s, "w").abs();
            let dc = Math::hypot(wx - x, wy - y);
            if has("pt") {
                let mut f = found(pick_of("pt", &[("id", id.clone()), ("i", 0.into())]), dc, &s);
                f.p = rpt(&s);
                take(f, pt_tol, pt_tol);
            }
            if has("cir") {
                let mut f = found(pick_of("cir", &[("id", id.clone())]), (dc - r).abs(), &s);
                f.c = rpt(&s);
                f.r = r.into();
                take(f, seg_tol, 0.0);
            }
            continue;
        }
        if is_arc(&s) {
            // Bogen: Endpunkte sind Punkte, der Bogen selbst zählt wie ein Kreis
            let v = vec(&s)?;
            let g = c("arcGeometry", &[s.clone()])?;
            if has("pt") {
                for i in [0.0, 1.0] {
                    let q = at(&v, i);
                    let mut f = found(pick_of("pt", &[("id", id.clone()), ("i", i.into())]), Math::hypot(wx - num(&q, "x"), wy - num(&q, "y")), &s);
                    f.p = q;
                    take(f, pt_tol, pt_tol);
                }
            }
            if has("cir") && g.is_truthy() {
                let (cx, cy, gr) = (num(&g, "cx"), num(&g, "cy"), num(&g, "r"));
                let dc = Math::hypot(wx - cx, wy - cy);
                let mut f = found(pick_of("cir", &[("id", id.clone()), ("arc", true.into())]), (dc - gr).abs(), &s);
                f.c = pt(cx, cy);
                f.r = gr.into();
                take(f, seg_tol, 0.0);
            }
            continue;
        }
        if is_curve(&s) {
            // freie Kurve: nur ihre Knoten
            if has("pt") {
                for (i, n) in arr(&get(&s, "bez")).iter().enumerate() {
                    let (nx, ny) = (num(n, "x"), num(n, "y"));
                    let mut f = found(pick_of("pt", &[("id", id.clone()), ("i", (i as f64).into())]), Math::hypot(wx - nx, wy - ny), &s);
                    f.p = rpt(n);
                    take(f, pt_tol, pt_tol);
                }
            }
            continue;
        }
        if !usable_line(&s) {
            continue;
        }
        let rect = ty(&s) == "rect";
        let pts = if rect {
            let (x, y) = (num(&s, "x"), num(&s, "y"));
            c("makeRectPoints", &[x.into(), y.into(), (x + num(&s, "w")).into(), (y + num(&s, "h")).into()])?
        } else {
            get(&s, "points")
        };
        let list = arr(&pts);
        let closed = rect || get(&s, "closed").is_truthy();
        let n = list.len();
        if has("pt") && !rect {
            for (i, q) in list.iter().enumerate() {
                let mut f = found(pick_of("pt", &[("id", id.clone()), ("i", (i as f64).into())]), Math::hypot(wx - num(q, "x"), wy - num(q, "y")), &s);
                f.p = q.clone();
                take(f, pt_tol, pt_tol);
            }
        }
        if has("seg") {
            let end = if closed { n } else { n.saturating_sub(1) };
            for i in 0..end {
                let (a, b) = (&list[i], &list[(i + 1) % n]);
                let (ax, ay) = (num(a, "x"), num(a, "y"));
                let (dx, dy) = (num(b, "x") - ax, num(b, "y") - ay);
                let l2 = dx * dx + dy * dy;
                if l2 < 1e-12 {
                    continue;
                }
                let u = Math::max(0.0, Math::min(1.0, ((wx - ax) * dx + (wy - ay) * dy) / l2));
                let j = (i + 1) % n;
                let mut f = found(
                    pick_of("seg", &[("id", id.clone()), ("i", (i as f64).into()), ("j", (j as f64).into())]),
                    Math::hypot(wx - ax - dx * u, wy - ay - dy * u),
                    &s,
                );
                f.a = a.clone();
                f.b = b.clone();
                take(f, seg_tol, 0.0);
            }
        }
    }
    Ok(best)
}

fn con_move(world: &JsValue) -> R<()> {
    let k = kind();
    let n = len(&get(&con_tool(), "picks")) as usize;
    let f = match steps(&k).get(n) {
        Some(step) => find_at(world, step)?,
        None => None,
    };
    let hover = match f {
        Some(f) => obj(&[("pick", f.pick), ("a", f.a), ("b", f.b), ("p", f.p), ("c", f.c), ("r", f.r)]),
        None => JsValue::NULL,
    };
    sv(&con_tool(), "hover", hover);
    Ok(())
}

fn same_pick(a: &JsValue, b: &JsValue) -> bool {
    let (ra, rb) = (get(a, "ref"), get(b, "ref"));
    get(a, "t") == get(b, "t")
        && get(&ra, "id") == get(&rb, "id")
        && (get(a, "t").as_string().as_deref() == Some("cir") || get(&ra, "i") == get(&rb, "i"))
}

fn num_text(mm_v: f64) -> R<String> {
    let inch = is_inch()?;
    let v = if inch { mm_v / 25.4 } else { mm_v };
    Ok(js_str(round_to(v, if inch { 4 } else { 3 })))
}
/// `+x.toFixed(d)` als Zahl
fn round_to(x: f64, d: u8) -> f64 {
    js_sys::Number::parse_float(&fixed(x, d))
}

/// Winkel von Strecke a nach b in Grad (gegen den Uhrzeigersinn, 0…180)
fn angle_of(a: &JsValue, b: &JsValue, map: &Map) -> f64 {
    let pa = get(&map.get(&get(a, "id")), "points");
    let pb = get(&map.get(&get(b, "id")), "points");
    let p = |l: &JsValue, r: &JsValue, k: &str| at(l, jnum(&get(r, k)));
    let (ai, aj, bi, bj) = (p(&pa, a, "i"), p(&pa, a, "j"), p(&pb, b, "i"), p(&pb, b, "j"));
    let (dx, dy) = (num(&aj, "x") - num(&ai, "x"), num(&aj, "y") - num(&ai, "y"));
    let (ex, ey) = (num(&bj, "x") - num(&bi, "x"), num(&bj, "y") - num(&bi, "y"));
    let mut deg = (Math::atan2(dx * ey - dy * ex, dx * ex + dy * ey) * 180.0) / std::f64::consts::PI;
    if deg < 0.0 {
        deg += 180.0;
    }
    deg
}

/// Bedingung aus den Klicks – oder ein Text-Schlüssel, warum es nicht geht
fn build(k: &str, p: &[JsValue], map: &Map) -> R<Result<JsValue, &'static str>> {
    let (a, b) = (&p[0], p.get(1).cloned().unwrap_or(JsValue::UNDEFINED));
    let (ra, rb) = (get(a, "ref"), get(&b, "ref"));
    let ta = get(a, "t").as_string().unwrap_or_default();
    let tb = get(&b, "t").as_string().unwrap_or_default();
    let same = get(&ra, "id") == get(&rb, "id");
    Ok(Ok(match k {
        "h" | "v" => obj(&[("k", k.into()), ("a", ra)]),
        "par" | "perp" => obj(&[("k", k.into()), ("a", ra), ("b", rb)]),
        "eq" => {
            if ta != tb {
                return Ok(Err("con.mixEq"));
            }
            if ta == "cir" {
                obj(&[("k", "eqR".into()), ("c", ra), ("d", rb)])
            } else {
                obj(&[("k", "eq".into()), ("a", ra), ("b", rb)])
            }
        }
        "coin" => {
            if same {
                return Ok(Err("con.samePoint"));
            }
            obj(&[("k", "coin".into()), ("p", ra), ("q", rb)])
        }
        "fix" => {
            let q = at(&vec(&map.get(&get(&ra, "id")))?, jnum(&get(&ra, "i")));
            obj(&[("k", "fix".into()), ("p", ra), ("at", spread(&q))])
        }
        "on" => {
            if same {
                return Ok(Err("con.sameShape"));
            }
            if tb == "cir" {
                obj(&[("k", "onCirc".into()), ("p", ra), ("c", rb)])
            } else {
                obj(&[("k", "onLine".into()), ("p", ra), ("a", rb)])
            }
        }
        "tan" => {
            if ta == "seg" && tb == "seg" {
                return Ok(Err("con.tanNeedsCircle"));
            }
            if ta == "cir" && tb == "cir" {
                if same {
                    return Ok(Err("con.sameShape"));
                }
                let (k1, k2) = (circle_of(&map.get(&get(&ra, "id")))?, circle_of(&map.get(&get(&rb, "id")))?);
                let (Some(k1), Some(k2)) = (k1, k2) else {
                    return Ok(Err("con.pickCircle"));
                };
                let d = Math::hypot(num(&k1.0, "x") - num(&k2.0, "x"), num(&k1.0, "y") - num(&k2.0, "y"));
                obj(&[("k", "tanC".into()), ("c", ra), ("d", rb), ("inner", (d < Math::max(k1.1, k2.1)).into())])
            } else {
                let (seg, cir) = if ta == "seg" { (ra, rb) } else { (rb, ra) };
                obj(&[("k", "tanL".into()), ("a", seg), ("c", cir)])
            }
        }
        "conc" => {
            if same {
                return Ok(Err("con.sameShape"));
            }
            obj(&[("k", "conc".into()), ("c", ra), ("d", rb)])
        }
        _ => return Ok(Err("con.pickSeg")),
    }))
}

/// Art in der Leiste zu einer gespeicherten Bedingung (für Meldungen)
fn ui_kind(con: &JsValue) -> String {
    let k = jstr(&get(con, "k"));
    match k.as_str() {
        "eqR" => "eq".into(),
        "rad" => "len".into(),
        "onLine" | "onCirc" => "on".into(),
        "tanL" | "tanC" => "tan".into(),
        _ => k,
    }
}

/// Bedingung setzen und lösen. heavy: diese Formen bleiben eher stehen (die zuerst angeklickte)
async fn add_con(con: JsValue, heavy_ids: Vec<String>) -> R<bool> {
    prune()?;
    let map = by_id()?;
    let ids = ids_of(&con)?;
    let ns = Object::new();
    for id in &ids {
        let _ = Reflect::set(&ns, &id.into(), &ns_of(&map.get(&id.into())));
    }
    let stored = spread(&con);
    sv(&stored, "ns", ns);
    let heavy: Vec<String> = if ids.len() > 1 { heavy_ids } else { vec![] };
    let w: Wt = Rc::new(move |id: &str, _| if heavy.iter().any(|h| h == id) { 20.0 } else { 1.0 });
    if !solve_apply_rust(ids.clone(), vec![stored.clone()], w).await? {
        tool_log(&t("con.conflict")?)?;
        return Ok(false);
    }
    let owner = map.get(&ids.first().cloned().map(JsValue::from).unwrap_or(JsValue::UNDEFINED));
    let old = get(&owner, "gcons");
    let list: Array = arr(&if old.is_truthy() { old } else { Array::new().into() }).iter().collect();
    list.push(&stored);
    sv(&owner, "gcons", list);
    tool_log(&tv("con.added", &[("k", t(&format!("con.k.{}", ui_kind(&con)))?.into())])?)?;
    Ok(true)
}
fn add_con_later(con: JsValue, heavy: Vec<String>) {
    let _ = promise_now(async move { add_con(con, heavy).await.map(JsValue::from) });
}

/// Klick mit dem Werkzeug: true = Zeichnung geändert. ask: Wert-Eingabe an der Maus (Text, null = abgebrochen)
async fn con_click(world: JsValue, ask: JsValue) -> R<bool> {
    let k = kind();
    let tool = con_tool();
    let picks = get(&tool, "picks");
    let Some(step) = steps(&k).get(len(&picks) as usize) else {
        return Err(js_sys::TypeError::new("Cannot read properties of undefined (reading 'includes')").into());
    };
    let Some(f) = find_at(&world, step)? else {
        let key = if step.len() == 1 && step[0] == "pt" {
            "con.pickPoint"
        } else if step.contains(&"seg") {
            "con.pickSeg"
        } else {
            "con.pickCircle"
        };
        tool_log(&t(key)?)?;
        return Ok(false);
    };
    if arr(&picks).iter().any(|p| same_pick(p, &f.pick)) {
        return Ok(false);
    }
    if get(&f.pick, "t").as_string().as_deref() != Some("cir") && ty(&f.s) == "rect" {
        c("convertToPolyline", &[f.s.clone()])?;
    }
    mc(&picks, "push", &[f.pick.clone()])?;
    if len(&picks) < steps(&k).len() as f64 {
        return Ok(false);
    }
    let picks = arr(&get(&tool, "picks"));
    sv(&tool, "picks", Array::new());
    let map = by_id()?;
    let first = jstr(&get(&get(&picks[0], "ref"), "id"));
    if k == "len" {
        let p = picks[0].clone();
        let r = get(&p, "ref");
        if get(&p, "t").as_string().as_deref() == Some("cir") {
            let d = (circle_of(&map.get(&get(&r, "id")))?.map_or(0.0, |k| k.1) * 2.0) / mm();
            let cb = f1(move |txt| {
                let m = if txt.is_null() {
                    f64::NAN
                } else {
                    jnum(&c("typedLen", &[strip_dia(&jstr(&txt)).into(), is_inch().unwrap_or(false).into()]).unwrap_or(JsValue::NULL))
                };
                if m > 0.0 {
                    add_con_later(obj(&[("k", "rad".into()), ("c", r.clone()), ("v", ((m / 2.0) * mm()).into())]), vec![first.clone()]);
                }
                JsValue::UNDEFINED
            });
            fcall(&ask, &JsValue::NULL, &[num_text(d)?.into(), cb], "ask")?;
        } else if get(&p, "t").as_string().as_deref() == Some("seg") {
            let pts = get(&map.get(&get(&r, "id")), "points");
            let (a, b) = (at(&pts, num(&r, "i")), at(&pts, num(&r, "j")));
            let cur = Math::hypot(num(&b, "x") - num(&a, "x"), num(&b, "y") - num(&a, "y")) / mm();
            let cb = f1(move |txt| {
                let m = if txt.is_null() {
                    f64::NAN
                } else {
                    jnum(&c("typedLen", &[txt, is_inch().unwrap_or(false).into()]).unwrap_or(JsValue::NULL))
                };
                if m > 0.0 {
                    add_con_later(obj(&[("k", "len".into()), ("a", r.clone()), ("v", (m * mm()).into())]), vec![first.clone()]);
                }
                JsValue::UNDEFINED
            });
            fcall(&ask, &JsValue::NULL, &[num_text(cur)?.into(), cb], "ask")?;
        }
        return Ok(false);
    }
    if k == "ang" {
        let (a, b) = (get(&picks[0], "ref"), get(&picks[1], "ref"));
        let init = js_str(round_to(angle_of(&a, &b, &map), 2));
        let cb = f1(move |txt| {
            let v = if txt.is_null() { f64::NAN } else { jnum(&c("typedAngle", &[txt]).unwrap_or(JsValue::NULL)) };
            if v.is_finite() {
                add_con_later(obj(&[("k", "ang".into()), ("a", a.clone()), ("b", b.clone()), ("v", v.into())]), vec![first.clone()]);
            }
            JsValue::UNDEFINED
        });
        fcall(&ask, &JsValue::NULL, &[init.into(), cb], "ask")?;
        return Ok(false);
    }
    match build(&k, &picks, &map)? {
        Err(key) => {
            tool_log(&t(key)?)?;
            Ok(false)
        }
        Ok(con) => add_con(con, vec![first]).await,
    }
}

// ------------------------------------------------------------------ Nachrechnen nach Punkte ziehen und Verschieben

fn con_after_node_move(id: &JsValue, idx: f64, prev: &JsValue) -> R<()> {
    if !has_cons(id)? {
        return Ok(());
    }
    let sid = jstr(id);
    let me = sid.clone();
    let w: Wt = Rc::new(move |s: &str, i: u32| if s == me && i as f64 == idx { 1e6 } else { 1.0 });
    if !solve_apply(&[sid], &[], w)? {
        let back: Array = arr(prev).iter().map(spread).collect();
        write_back(&by_id()?.get(id), &back.into())?;
    }
    Ok(())
}

fn con_after_move(ids: &JsValue) -> R<JsValue> {
    let mut moved: Vec<String> = vec![];
    for id in arr(ids) {
        if has_cons(&id)? {
            let s = jstr(&id);
            if !moved.contains(&s) {
                moved.push(s);
            }
        }
    }
    if moved.is_empty() {
        return Ok(JsValue::NULL);
    }
    let m2 = moved.clone();
    let w: Wt = Rc::new(move |id: &str, _| if m2.iter().any(|m| m == id) { 1e4 } else { 1.0 });
    Ok(promise_now(async move {
        if !solve_apply_rust(moved, vec![], w).await? {
            tool_log(&t("con.brokenByMove")?)?;
        }
        Ok(JsValue::UNDEFINED)
    })
    .into())
}

// ------------------------------------------------------------------ Zeichen an den Strecken

fn con_at(sx: f64, sy: f64) -> JsValue {
    GLYPHS.with(|g| {
        for gl in g.borrow().iter().rev() {
            if sx >= gl.x - 2.0 && sx <= gl.x + gl.w + 2.0 && sy >= gl.y - 2.0 && sy <= gl.y + gl.h + 2.0 {
                return obj(&[("owner", gl.owner.clone()), ("idx", gl.idx.into())]);
            }
        }
        JsValue::NULL
    })
}

fn glyph_text(con: &JsValue) -> R<String> {
    let k = jstr(&get(con, "k"));
    let v = num(con, "v");
    Ok(match k.as_str() {
        "len" => jstr(&c("fmtLenShort", &[(v / mm()).into(), 2.into()])?),
        "rad" => format!("Ø{}", jstr(&c("fmtLenShort", &[((v * 2.0) / mm()).into(), 2.into()])?)),
        "ang" => format!("{}°", js_str(round_to(v, 2))),
        "h" => "H".into(),
        "v" => "V".into(),
        "par" => "∥".into(),
        "perp" => "⊥".into(),
        "eq" | "eqR" => "=".into(),
        "coin" => "●".into(),
        "fix" => "■".into(),
        "onLine" | "onCirc" => "∘".into(),
        "tanL" | "tanC" => "T".into(),
        "conc" => "◎".into(),
        _ => "?".into(),
    })
}

/// Wo die Zeichen einer Bedingung stehen (Welt) und in welche Richtung sie von der Linie weg rücken
fn spots(con: &JsValue, shapes: &Map) -> R<Vec<(JsValue, f64, f64)>> {
    let seg = |s: JsValue| {
        let pts = shapes.get(&get(&s, "id"));
        let (a, b) = (at(&pts, num(&s, "i")), at(&pts, num(&s, "j")));
        let (ax, ay, bx, by) = (num(&a, "x"), num(&a, "y"), num(&b, "x"), num(&b, "y"));
        (pt((ax + bx) / 2.0, (ay + by) / 2.0), -(by - ay), bx - ax)
    };
    let cir = |r: JsValue| {
        let v = shapes.get(&get(&r, "id"));
        if get(&r, "arc").is_truthy() {
            return (at(&v, 2.0), 0.0, 1.0); // Bogen: Zeichen am Punkt auf dem Bogen
        }
        let (c0, c1) = (at(&v, 0.0), at(&v, 1.0));
        (pt(num(&c0, "x"), num(&c0, "y") + num(&c1, "x")), 0.0, 1.0)
    };
    let pnt = |r: JsValue| (at(&shapes.get(&get(&r, "id")), num(&r, "i")), 1.0, 1.0);
    let g = |k: &str| get(con, k);
    Ok(match jstr(&g("k")).as_str() {
        "h" | "v" | "len" => vec![seg(g("a"))],
        "par" | "perp" | "eq" | "ang" => vec![seg(g("a")), seg(g("b"))],
        "coin" | "fix" | "onLine" | "onCirc" => vec![pnt(g("p"))],
        "rad" => vec![cir(g("c"))],
        "conc" | "eqR" | "tanC" => vec![cir(g("c")), cir(g("d"))],
        "tanL" => vec![seg(g("a")), cir(g("c"))],
        _ => return Err(js_sys::TypeError::new("spots is not iterable").into()),
    })
}

fn set(ctx: &JsValue, k: &str, v: impl Into<JsValue>) {
    sv(ctx, k, v);
}
fn to_screen(x: f64, y: f64) -> R<(f64, f64)> {
    let p = c("toScreen", &[x.into(), y.into()])?;
    Ok((num(&p, "x"), num(&p, "y")))
}
fn text_w(ctx: &JsValue, s: &str) -> R<f64> {
    Ok(num(&mc(ctx, "measureText", &[s.into()])?, "width"))
}

fn draw_constraints(ctx: &JsValue, tool: &JsValue) -> R<()> {
    GLYPHS.with(|g| g.borrow_mut().clear());
    let list = all_cons()?;
    let map = by_id()?;
    if !list.is_empty() {
        let shapes = Map::new();
        for e in &list {
            for id in keys(&get(&e.c, "ns")) {
                let k: JsValue = id.into();
                if !shapes.has(&k) {
                    shapes.set(&k, &vec(&map.get(&k))?);
                }
            }
        }
        mc(ctx, "save", &[])?;
        set(ctx, "font", "bold 11px sans-serif");
        set(ctx, "textAlign", "center");
        set(ctx, "textBaseline", "middle");
        let mut used: Vec<(f64, f64)> = vec![];
        let sel = get(&con_tool(), "sel");
        for e in &list {
            let ok = c("satisfied", &[e.c.clone(), shapes.clone().into(), (0.002 * mm()).into()])?.is_truthy();
            let selected = sel.is_truthy() && get(&sel, "owner") == get(&e.owner, "id") && get(&sel, "idx").as_f64() == Some(e.idx);
            let text = glyph_text(&e.c)?;
            for (p, nx, ny) in spots(&e.c, &shapes)? {
                let (cx, cy) = to_screen(num(&p, "x"), num(&p, "y"))?;
                let nl = Math::hypot(nx, ny);
                let nl = if nl == 0.0 || nl.is_nan() { 1.0 } else { nl };
                let mut x = cx + (nx / nl) * 12.0;
                let y = cy - (ny / nl) * 12.0;
                while used.iter().any(|u| (u.0 - x).abs() < 14.0 && (u.1 - y).abs() < 14.0) {
                    x += 15.0;
                }
                used.push((x, y));
                let w = Math::max(14.0, text_w(ctx, &text)? + 6.0);
                let hh = 14.0;
                set(
                    ctx,
                    "fillStyle",
                    if selected {
                        "rgba(255, 225, 77, 0.95)"
                    } else if ok {
                        "rgba(40, 110, 170, 0.92)"
                    } else {
                        "rgba(200, 50, 50, 0.95)"
                    },
                );
                mc(ctx, "beginPath", &[])?;
                mc(ctx, "roundRect", &[(x - w / 2.0).into(), (y - hh / 2.0).into(), w.into(), hh.into(), 3.into()])?;
                mc(ctx, "fill", &[])?;
                set(ctx, "fillStyle", if selected { "#222" } else { "#fff" });
                mc(ctx, "fillText", &[text.clone().into(), x.into(), (y + 0.5).into()])?;
                GLYPHS.with(|g| {
                    g.borrow_mut().push(Glyph { x: x - w / 2.0, y: y - hh / 2.0, w, h: hh, owner: get(&e.owner, "id"), idx: e.idx })
                });
            }
        }
        draw_freedom(ctx, &list, &map)?;
        mc(ctx, "restore", &[])?;
    }

    if tool.as_string().as_deref() != Some("constrain") {
        return Ok(());
    }
    // Vorschau: angeklickte (gelb) und überfahrene (blau) Strecke, Punkt oder Kreis
    mc(ctx, "save", &[])?;
    set(ctx, "lineWidth", 3);
    let draw = |a: JsValue, b: JsValue, p: JsValue, cc: JsValue, r: JsValue, col: &str| -> R<()> {
        set(ctx, "strokeStyle", col);
        set(ctx, "fillStyle", col);
        if a.is_truthy() && b.is_truthy() {
            let (px, py) = to_screen(num(&a, "x"), num(&a, "y"))?;
            let (qx, qy) = to_screen(num(&b, "x"), num(&b, "y"))?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "moveTo", &[px.into(), py.into()])?;
            mc(ctx, "lineTo", &[qx.into(), qy.into()])?;
            mc(ctx, "stroke", &[])?;
        }
        if p.is_truthy() {
            let (sx, sy) = to_screen(num(&p, "x"), num(&p, "y"))?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "arc", &[sx.into(), sy.into(), 5.into(), 0.into(), (std::f64::consts::PI * 2.0).into()])?;
            mc(ctx, "fill", &[])?;
        }
        if cc.is_truthy() && !r.is_undefined() {
            let (sx, sy) = to_screen(num(&cc, "x"), num(&cc, "y"))?;
            let (ex, _) = to_screen(num(&cc, "x") + jnum(&r), num(&cc, "y"))?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "arc", &[sx.into(), sy.into(), (ex - sx).abs().into(), 0.into(), (std::f64::consts::PI * 2.0).into()])?;
            mc(ctx, "stroke", &[])?;
        }
        Ok(())
    };
    let u = || JsValue::UNDEFINED;
    for pk in arr(&get(&con_tool(), "picks")) {
        let r = get(&pk, "ref");
        let s = map.get(&get(&r, "id"));
        if !s.is_truthy() {
            continue;
        }
        match get(&pk, "t").as_string().as_deref() {
            Some("cir") => {
                if let Some((cc, rad)) = circle_of(&s)? {
                    draw(u(), u(), u(), cc, rad.into(), "#ffe14d")?;
                }
            }
            Some("pt") => draw(u(), u(), at(&vec(&s)?, num(&r, "i")), u(), u(), "#ffe14d")?,
            _ => {
                let pts = get(&s, "points");
                draw(at(&pts, num(&r, "i")), at(&pts, num(&r, "j")), u(), u(), u(), "#ffe14d")?
            }
        }
    }
    let hv_ = get(&con_tool(), "hover");
    if hv_.is_truthy() {
        draw(get(&hv_, "a"), get(&hv_, "b"), get(&hv_, "p"), get(&hv_, "c"), get(&hv_, "r"), "rgba(94, 200, 255, 0.9)")?;
    }
    mc(ctx, "restore", &[])?;
    Ok(())
}

// ------------------------------------------------------------------ Wie weit ist die Skizze bestimmt?

fn draw_freedom(ctx: &JsValue, list: &[Entry], map: &Map) -> R<()> {
    // Gruppen: Formen, die über Bedingungen zusammenhängen
    let mut parent: HashMap<String, String> = HashMap::new();
    fn find(p: &HashMap<String, String>, a: &str) -> String {
        let mut a = a.to_string();
        while p.get(&a) != Some(&a) {
            a = p[&a].clone();
        }
        a
    }
    for e in list {
        let ids = keys(&get(&e.c, "ns"));
        for id in &ids {
            parent.entry(id.clone()).or_insert_with(|| id.clone());
        }
        for id in ids.iter().skip(1) {
            let (ra, rb) = (find(&parent, id), find(&parent, &ids[0]));
            parent.insert(ra, rb);
        }
    }
    let mut groups: Vec<(String, Vec<String>, Vec<JsValue>)> = vec![];
    for e in list {
        let ids = keys(&get(&e.c, "ns"));
        let root = find(&parent, &ids[0]);
        let gi = match groups.iter().position(|g| g.0 == root) {
            Some(i) => i,
            None => {
                groups.push((root, vec![], vec![]));
                groups.len() - 1
            }
        };
        for id in ids {
            if !groups[gi].1.contains(&id) {
                groups[gi].1.push(id);
            }
        }
        groups[gi].2.push(e.c.clone());
    }
    set(ctx, "font", "bold 11px sans-serif");
    set(ctx, "textAlign", "left");
    set(ctx, "textBaseline", "alphabetic");
    for (_, ids, cons) in &groups {
        let shapes = Map::new();
        for id in ids {
            shapes.set(&id.into(), &vec(&map.get(&id.into()))?);
        }
        let circles: Vec<String> = ids.iter().filter(|id| is_circle(&map.get(&(*id).into()))).cloned().collect();
        // Merkmal für den Zwischenspeicher: Punkte (gerundet) und Bedingungen
        let mut sig = String::new();
        for id in ids {
            let pts = arr(&shapes.get(&id.into()));
            let sum = pts.iter().fold(0.0, |a, q| a + num(q, "x") * 1.3 + num(q, "y") * 0.7);
            sig += &format!("{id}:{}:{};", pts.len(), fixed(sum, 4));
        }
        let kv: Array = cons
            .iter()
            .map(|c| {
                let v = get(c, "v");
                JsValue::from(Array::of2(&get(c, "k"), &if v.is_null() || v.is_undefined() { 0.into() } else { v }))
            })
            .collect();
        sig += &jstr(&json(&kv.into())?);
        let cached = FREE.with(|f| f.borrow().get(&sig).cloned());
        let free = match cached {
            Some(v) => v,
            None => {
                // sofort in Rust (sketchsolve.rs als WebAssembly), sonst im Fenster
                let circ_arr: Array = circles.iter().map(|s| JsValue::from_str(s)).collect();
                let cons_arr: Array = cons.iter().collect();
                let fr = c(
                    "rustNow",
                    &[
                        "sketch_freedom".into(),
                        obj(&[("shapes", entries(&shapes).into()), ("cons", cons_arr.clone().into()), ("circles", circ_arr.clone().into())]),
                    ],
                )?;
                let v = if fr.as_f64().is_some_and(|x| x.is_finite() && x.fract() == 0.0) {
                    fr
                } else {
                    c("freedom", &[shapes.clone().into(), cons_arr.into(), Set::new(&circ_arr).into()])?
                };
                FREE.with(|f| {
                    let mut f = f.borrow_mut();
                    if f.len() > 200 {
                        f.clear();
                    }
                    f.insert(sig.clone(), v.clone());
                });
                v
            }
        };
        let (mut x0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
        for id in ids {
            let b = c("shapeBounds", &[map.get(&id.into())])?;
            if b.is_truthy() {
                x0 = Math::min(x0, num(&b, "minX"));
                y1 = Math::max(y1, num(&b, "maxY"));
            }
        }
        if !x0.is_finite() {
            continue;
        }
        let (px, py) = to_screen(x0, y1)?;
        let fv = jnum(&free);
        let text = if fv <= 0.0 { format!("✓ {}", t("con.full")?) } else { tv("con.free", &[("n", free.clone())])? };
        let w = text_w(ctx, &text)? + 10.0;
        set(ctx, "fillStyle", if fv <= 0.0 { "rgba(30, 140, 80, 0.92)" } else { "rgba(190, 120, 20, 0.92)" });
        mc(ctx, "beginPath", &[])?;
        mc(ctx, "roundRect", &[px.into(), (py - 30.0).into(), w.into(), 16.into(), 4.into()])?;
        mc(ctx, "fill", &[])?;
        set(ctx, "fillStyle", "#fff");
        mc(ctx, "fillText", &[text.into(), (px + 5.0).into(), (py - 18.0).into()])?;
    }
    Ok(())
}

/// Text für die Statuszeile: was als Nächstes angeklickt wird
fn con_prompt() -> R<String> {
    let k = kind();
    let n = len(&get(&con_tool(), "picks")) as usize;
    let st = steps(&k);
    let step = st.get(n).unwrap_or(&st[0]);
    let what = if step.len() > 1 {
        if step.contains(&"pt") {
            "any"
        } else if step.contains(&"seg") {
            "segOrCircle"
        } else {
            "circle"
        }
    } else if step[0] == "seg" {
        "seg"
    } else if step[0] == "pt" {
        "point"
    } else {
        "circle"
    };
    tv(
        &format!("con.prompt.{what}"),
        &[("k", t(&format!("con.k.{k}"))?.into()), ("n", ((n + 1) as f64).into()), ("of", (st.len() as f64).into())],
    )
}

// ------------------------------------------------------------------ Gewählte Bedingung: löschen, Wert ändern, wieder herstellen

fn con_delete_selected() -> R<bool> {
    let tool = con_tool();
    let sel = get(&tool, "sel");
    if !sel.is_truthy() {
        return Ok(false);
    }
    let s = by_id()?.get(&get(&sel, "owner"));
    sv(&tool, "sel", JsValue::NULL);
    let idx = get(&sel, "idx");
    let gc = get(&s, "gcons");
    let cur = if gc.is_null() || gc.is_undefined() { JsValue::UNDEFINED } else { crate::edcmd::idx(&gc, &idx) };
    if !cur.is_truthy() {
        return Ok(false);
    }
    let keep: Array = arr(&gc).into_iter().enumerate().filter(|(i, _)| JsValue::from(*i as f64) != idx).map(|(_, c)| c).collect();
    if keep.length() == 0 {
        crate::edcmd::del(&s, "gcons");
    } else {
        sv(&s, "gcons", keep);
    }
    touch_shapes()?;
    tool_log(&t("con.deleted")?)?;
    Ok(true)
}

/// Doppelklick auf ein Zeichen: Länge/Durchmesser/Winkel neu eingeben, sonst die Bedingung wieder herstellen
fn con_edit(rf: &JsValue, ask: &JsValue, done: JsValue) -> R<()> {
    let s = by_id()?.get(&get(rf, "owner"));
    let gc = get(&s, "gcons");
    let con = if gc.is_null() || gc.is_undefined() { JsValue::UNDEFINED } else { crate::edcmd::idx(&gc, &get(rf, "idx")) };
    if !con.is_truthy() {
        return Ok(());
    }
    let ids = keys(&get(&con, "ns"));
    let k = jstr(&get(&con, "k"));
    let one: Wt = Rc::new(|_, _| 1.0);
    if k == "len" || k == "rad" || k == "ang" {
        let old = get(&con, "v");
        let v0 = jnum(&old);
        let initial = match k.as_str() {
            "len" => num_text(v0 / mm())?,
            "rad" => num_text((v0 * 2.0) / mm())?,
            _ => js_str(round_to(v0, 3)),
        };
        let cb = f1(move |txt| {
            if txt.is_null() {
                return JsValue::UNDEFINED;
            }
            let change = |v: f64, msg: String| {
                let (con, old, ids, one, done) = (con.clone(), old.clone(), ids.clone(), one.clone(), done.clone());
                let _ = promise_now(async move {
                    sv(&con, "v", v);
                    if !solve_apply_rust(ids, vec![], one).await? {
                        sv(&con, "v", old);
                        tool_log(&t("con.conflict")?)?;
                    } else {
                        tool_log(&msg)?;
                    }
                    fcall(&done, &JsValue::NULL, &[], "done")?;
                    Ok(JsValue::UNDEFINED)
                });
            };
            let r: R<()> = (|| {
                if k == "ang" {
                    let v = jnum(&c("typedAngle", &[txt.clone()])?);
                    if v.is_finite() {
                        change(v, tv("con.angSet", &[("v", round_to(v, 3).into())])?);
                    }
                    return Ok(());
                }
                let m = jnum(&c("typedLen", &[strip_dia(&jstr(&txt)).into(), is_inch()?.into()])?);
                if !(m > 0.0) {
                    return Ok(());
                }
                let v = if k == "rad" { (m / 2.0) * mm() } else { m * mm() };
                change(v, tv("con.lenSet", &[("v", c("fmtLenU", &[m.into()])?)])?);
                Ok(())
            })();
            if let Err(e) = r {
                wasm_bindgen::throw_val(e);
            }
            JsValue::UNDEFINED
        });
        fcall(ask, &JsValue::NULL, &[initial.into(), cb], "ask")?;
        return Ok(());
    }
    let _ = promise_now(async move {
        let ok = solve_apply_rust(ids, vec![], one).await?;
        tool_log(&t(if ok { "con.restored" } else { "con.conflict" })?)?;
        fcall(&done, &JsValue::NULL, &[], "done")?;
        Ok(JsValue::UNDEFINED)
    });
    Ok(())
}

/// kleines Eingabefeld an der Maus (Bildschirm-Koordinaten); done(null) = abgebrochen
fn value_input(cx: f64, cy: f64, initial: &str, done: JsValue) -> R<()> {
    let d = crate::edcmd::doc();
    let old = mc(&d, "getElementById", &["con-edit".into()])?;
    if old.is_truthy() {
        mc(&old, "remove", &[])?;
    }
    let inp = mc(&d, "createElement", &["input".into()])?;
    sv(&inp, "id", "con-edit");
    sv(&inp, "type", "text");
    sv(&inp, "className", "dim-edit");
    sv(&inp, "value", initial);
    let style = get(&inp, "style");
    sv(&style, "left", format!("{}px", js_str(cx + 12.0)));
    sv(&style, "top", format!("{}px", js_str(cy - 10.0)));
    mc(&get(&d, "body"), "appendChild", &[inp.clone()])?;
    mc(&inp, "focus", &[])?;
    mc(&inp, "select", &[])?;
    let finished = Rc::new(std::cell::Cell::new(false));
    let finish = {
        let inp = inp.clone();
        Rc::new(move |ok: bool| {
            if finished.get() {
                return;
            }
            finished.set(true);
            let v = get(&inp, "value");
            let _ = mc(&inp, "remove", &[]);
            if let Err(e) = fcall(&done, &JsValue::NULL, &[if ok { v } else { JsValue::NULL }], "done") {
                wasm_bindgen::throw_val(e);
            }
        })
    };
    let f1c = finish.clone();
    let key = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
        let _ = mc(&e, "stopPropagation", &[]);
        let k = get(&e, "key").as_string().unwrap_or_default();
        if k == "Enter" {
            f1c(true);
        }
        if k == "Escape" {
            f1c(false);
        }
    });
    mc(&inp, "addEventListener", &["keydown".into(), key.as_ref().clone()])?;
    key.forget();
    let f2c = finish.clone();
    let blur = Closure::<dyn FnMut(JsValue)>::new(move |_| f2c(false));
    mc(&inp, "addEventListener", &["blur".into(), blur.as_ref().clone()])?;
    blur.forget();
    Ok(())
}

// ------------------------------------------------------------------ Schnittstelle für die Hülle (src/editor/constrainTool.ts)

#[wasm_bindgen]
pub fn con_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn con_reset() {
    let tool = con_tool();
    sv(&tool, "picks", Array::new());
    sv(&tool, "hover", JsValue::NULL);
}
#[wasm_bindgen]
pub fn con_snapshot(s: JsValue) -> Result<Array, JsValue> {
    snapshot(&s)
}
#[wasm_bindgen]
pub fn con_all() -> Result<Array, JsValue> {
    Ok(all_cons()?.into_iter().map(|e| obj(&[("owner", e.owner), ("idx", e.idx.into()), ("c", e.c)])).collect())
}
#[wasm_bindgen]
pub fn con_has(id: JsValue) -> Result<bool, JsValue> {
    has_cons(&id)
}
#[wasm_bindgen]
pub fn con_move_at(world: JsValue) -> Result<(), JsValue> {
    con_move(&world)
}
#[wasm_bindgen]
pub fn con_click_at(world: JsValue, ask: JsValue) -> Promise {
    promise_now(async move { con_click(world, ask).await.map(JsValue::from) })
}
#[wasm_bindgen]
pub fn con_add(con: JsValue, heavy: JsValue) -> Promise {
    let heavy: Vec<String> = arr(&heavy).iter().map(jstr).collect();
    promise_now(async move { add_con(con, heavy).await.map(JsValue::from) })
}
#[wasm_bindgen]
pub fn con_after_node(id: JsValue, idx: f64, prev: JsValue) -> Result<(), JsValue> {
    con_after_node_move(&id, idx, &prev)
}
#[wasm_bindgen]
pub fn con_after_moved(ids: JsValue) -> Result<JsValue, JsValue> {
    con_after_move(&ids)
}
#[wasm_bindgen]
pub fn con_glyph_at(sx: f64, sy: f64) -> JsValue {
    con_at(sx, sy)
}
#[wasm_bindgen]
pub fn con_draw(ctx: JsValue, tool: JsValue) -> Result<(), JsValue> {
    draw_constraints(&ctx, &tool)
}
#[wasm_bindgen]
pub fn con_prompt_text() -> Result<String, JsValue> {
    con_prompt()
}
#[wasm_bindgen]
pub fn con_delete_sel() -> Result<bool, JsValue> {
    con_delete_selected()
}
#[wasm_bindgen]
pub fn con_edit_at(rf: JsValue, ask: JsValue, done: JsValue) -> Result<(), JsValue> {
    con_edit(&rf, &ask, done)
}
#[wasm_bindgen]
pub fn con_value_input(cx: f64, cy: f64, initial: String, done: JsValue) -> Result<(), JsValue> {
    value_input(cx, cy, &initial, done)
}
