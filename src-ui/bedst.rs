//! MEHRERE BETTEN IN RUST – vorher src/editor/beds.ts (gleicher Zustand, gleiche Leiste, gleiche Meldungen).
//!
//! Ein Projekt kann mehrere Betten haben (wie die Druckplatten im Slicer), auf der Zeichenfläche ist immer nur EIN Bett
//! zu sehen. Seine Formen liegen in app().shapes, die anderen warten in ihrem Blatt (`shapes`). Beim Wechseln wird
//! getauscht – auch der Rückgängig-Verlauf. Die Betten liegen im Raster, 3 pro Reihe; das aktive liegt im Ursprung.
//! Zweiseitig fräsen: `shapes` ist die gezeigte Seite, `other` die verdeckte. Großes Teil teilen: `split` am Original,
//! `piece` an jedem Stück. Jedes Bett hat seinen Maschinen-Typ (`mode`).
//! Die Blätter bleiben JS-Objekte (sie tragen die Formen und den Verlauf), Rust hält die Liste und das aktive Bett.
use crate::edcmd::{f1, global_fn, idx, jnum, jstr, or, set_of, sv};
use crate::fixw::{arr, get, obj, Host};
use js_sys::{Array, Function, JsString, Math, Object, RegExp, Set};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type R<T> = Result<T, JsValue>;

const PER_ROW: f64 = 3.0;

struct St {
    beds: Array,
    active: f64,
    redraw: JsValue,
    fit_all: JsValue,
    log: JsValue,
    bar: JsValue,
    shown: String,
    job_running: JsValue,
    machine_mode: JsValue,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ Helfer

fn sheet(shapes: JsValue, mode: JsValue) -> JsValue {
    obj(&[("name", "".into()), ("done", false.into()), ("shapes", shapes), ("mode", mode)])
}
fn st<T>(f: impl FnOnce(&mut St) -> T) -> T {
    ST.with(|s| {
        let mut b = s.borrow_mut();
        let s = b.get_or_insert_with(|| St {
            beds: [sheet(Array::new().into(), "mill".into())].iter().collect(),
            active: 0.0,
            redraw: JsValue::UNDEFINED,
            fit_all: JsValue::UNDEFINED,
            log: JsValue::UNDEFINED,
            bar: JsValue::NULL,
            shown: String::new(),
            job_running: JsValue::UNDEFINED,
            machine_mode: JsValue::UNDEFINED,
        });
        f(s)
    })
}
fn beds() -> Array {
    st(|s| s.beds.clone())
}
fn act() -> f64 {
    st(|s| s.active)
}
fn set_act(v: f64) {
    st(|s| s.active = v);
}
fn blen() -> f64 {
    beds().length() as f64
}
fn bed(i: f64) -> JsValue {
    idx(&beds().into(), &JsValue::from_f64(i))
}
fn abed() -> JsValue {
    bed(act())
}
fn set_shown(v: &str) {
    st(|s| s.shown = v.to_string());
}
fn h() -> JsValue {
    HOST.with(|x| x.borrow().clone()).map(|h| h.0).unwrap_or(JsValue::UNDEFINED)
}
fn hv(k: &str) -> JsValue {
    get(&h(), k)
}
/// Funktion aufrufen, Fehler gehen weiter wie in JS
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
fn app() -> R<JsValue> {
    c("app", &[])
}
fn log(s: &str) -> R<()> {
    let f = st(|x| x.log.clone());
    if f.is_undefined() {
        return Ok(());
    }
    fcall(&f, &JsValue::NULL, &[s.into()], "log").map(|_| ())
}
fn redraw() -> R<()> {
    let f = st(|x| x.redraw.clone());
    if f.is_undefined() {
        return Ok(());
    }
    fcall(&f, &JsValue::NULL, &[], "redraw").map(|_| ())
}
fn fit_all() -> R<()> {
    let f = st(|x| x.fit_all.clone());
    if f.is_undefined() {
        return Ok(());
    }
    fcall(&f, &JsValue::NULL, &[], "fitAll").map(|_| ())
}
fn json(v: &JsValue) -> R<JsValue> {
    mc(&get(&js_sys::global().into(), "JSON"), "stringify", &[v.clone()])
}
fn parse(v: &JsValue) -> R<JsValue> {
    mc(&get(&js_sys::global().into(), "JSON"), "parse", &[v.clone()])
}
fn confirm(msg: &str) -> R<bool> {
    let w: JsValue = js_sys::global().into();
    Ok(mc(&w, "confirm", &[msg.into()])?.is_truthy())
}
fn is_int(v: &JsValue) -> bool {
    v.as_f64().is_some_and(|x| x.is_finite() && x.fract() == 0.0)
}
/// `x ?? []`
fn or_empty(v: JsValue) -> JsValue {
    if v.is_null() || v.is_undefined() {
        Array::new().into()
    } else {
        v
    }
}
/// `x ?? null`
fn or_null(v: JsValue) -> JsValue {
    if v.is_undefined() {
        JsValue::NULL
    } else {
        v
    }
}
fn mode_name(m: &JsValue) -> R<String> {
    t(&format!("mode.{}", jstr(m)))
}
fn icon(m: &JsValue) -> String {
    jstr(&idx(&hv("MODE_ICON"), m))
}
fn mark_dirty() -> R<()> {
    c("markDirty", &[]).map(|_| ())
}
fn mm() -> f64 {
    jnum(&hv("MM"))
}
/// `s.slice(0, n)` (UTF-16 wie in JS)
fn slice(s: &JsValue, n: u32) -> String {
    String::from(JsString::from(s.clone()).slice(0, n))
}

// ------------------------------------------------------------------ Namen, Typ

fn bed_name(i: f64) -> R<String> {
    let name = get(&bed(i), "name");
    if name.is_truthy() {
        return Ok(jstr(&name));
    }
    tv("bed.name", &[("n", (i + 1.0).into())])
}
fn bed_mode(i: f64) -> R<JsValue> {
    let m = get(&bed(i), "mode");
    if m.is_null() || m.is_undefined() {
        c("getMachineMode", &[])
    } else {
        Ok(m)
    }
}

/// Formen des aktiven Bettes zurücklegen (app().shapes wird oft neu zugewiesen)
fn stash() -> R<()> {
    sv(&abed(), "shapes", get(&app()?, "shapes"));
    Ok(())
}

// ------------------------------------------------------------------ Verknüpfte Kopien

fn link_lists() -> R<Array> {
    let out = Array::new();
    let a = act();
    for (i, b) in beds().iter().enumerate() {
        out.push(&if i as f64 == a { get(&app()?, "shapes") } else { get(&b, "shapes") });
        out.push(&or_empty(get(&b, "other")));
    }
    Ok(out)
}
fn other_lists() -> Array {
    let out = Array::new();
    let a = act();
    for (i, b) in beds().iter().enumerate() {
        if i as f64 != a {
            out.push(&get(&b, "shapes"));
        }
        out.push(&or_empty(get(&b, "other")));
    }
    out
}

// ------------------------------------------------------------------ Eine Aktion über alle Betten

fn sheet_lists() -> R<Array> {
    let out = Array::new();
    let a = act();
    for (i, b) in beds().iter().enumerate() {
        if get(&b, "piece").is_truthy() {
            continue;
        }
        let two = get(&get(&b, "two"), "on") == JsValue::TRUE;
        let shown = if get(&b, "back").is_truthy() { "back" } else { "front" };
        let shapes = if i as f64 == a { get(&app()?, "shapes") } else { get(&b, "shapes") };
        out.push(&obj(&[
            ("bed", (i as f64).into()),
            ("hidden", false.into()),
            ("side", if two { shown.into() } else { JsValue::NULL }),
            ("shapes", shapes),
        ]));
        let other = get(&b, "other");
        if get(&other, "length").is_truthy() {
            out.push(&obj(&[
                ("bed", (i as f64).into()),
                ("hidden", true.into()),
                ("side", if shown == "back" { "front" } else { "back" }.into()),
                ("shapes", other),
            ]));
        }
    }
    Ok(out)
}

fn replace_sheets(old: &JsValue, next: &JsValue, dirty: &JsValue) -> R<()> {
    c("checkpoint", &[])?;
    let r = js_sys::Number::from(Math::random()).to_string_with_radix(36).map(String::from).unwrap_or_default();
    let tag = format!("t{}", r.get(2..).unwrap_or(""));
    let stt = app()?;
    for (k, l) in arr(old).into_iter().enumerate() {
        let k = k as u32;
        let b = idx(&beds().into(), &get(&l, "bed"));
        let visible = !get(&l, "hidden").is_truthy() && get(&l, "bed").as_f64() == Some(act());
        if !crate::edcmd::at(dirty, k).is_truthy() {
            if visible {
                c("checkpointTagged", &[tag.clone().into()])?;
            }
            continue;
        }
        let nk = crate::edcmd::at(next, k);
        let step = |hist: JsValue| -> R<JsValue> {
            let was = json(&get(&l, "shapes"))?;
            let undo = if hist.is_truthy() && get(&hist, "committed") == was { get(&hist, "undo") } else { Array::new().into() };
            let u: Array = arr(&undo).into_iter().collect();
            u.push(&obj(&[("s", was), ("tag", tag.clone().into())]));
            Ok(obj(&[("committed", json(&nk)?), ("undo", u.into()), ("redo", Array::new().into())]))
        };
        sv(&b, "done", false);
        if get(&l, "hidden").is_truthy() {
            sv(&b, "otherHist", step(get(&b, "otherHist"))?);
            sv(&b, "other", nk.clone());
            continue;
        }
        if !visible {
            sv(&b, "hist", step(get(&b, "hist"))?);
            sv(&b, "shapes", nk.clone());
            continue;
        }
        sv(&stt, "shapes", nk.clone());
        sv(&b, "shapes", nk.clone());
        let ids = set_of(arr(&nk).iter().map(|s| get(s, "id")));
        let sel: Array = arr(&get(&stt, "selectedShapeIds")).into_iter().filter(|id| ids.has(id)).collect();
        sv(&stt, "selectedShapeIds", sel);
        c("solveConstraints", &[])?; // Teile an einer Bemaßung folgen jetzt, nicht als eigener Schritt
        c("checkpointTagged", &[tag.clone().into()])?;
    }
    mark_dirty()?;
    changed()
}

/// Rückgängig/Wiederholen einer solchen Aktion: die anderen Betten und Seiten gehen mit, wenn sie seitdem gleich blieben
fn move_tagged(tag: &JsValue, dir: &JsValue) -> R<()> {
    let undo = dir.as_string().as_deref() == Some("undo");
    let mut stuck: Vec<String> = vec![];
    let mut go = |list: &JsValue, hist: JsValue, i: f64| -> R<Option<JsValue>> {
        if !hist.is_truthy() {
            return Ok(None);
        }
        let (from, to) = if undo { (get(&hist, "undo"), get(&hist, "redo")) } else { (get(&hist, "redo"), get(&hist, "undo")) };
        let fl = jnum(&get(&from, "length"));
        let top = idx(&from, &JsValue::from_f64(fl - 1.0));
        if get(&top, "tag") != *tag || get(&hist, "committed") != json(list)? {
            if arr(&from).iter().any(|e| get(e, "tag") == *tag) {
                stuck.push(bed_name(i)?);
            }
            return Ok(None);
        }
        mc(&from, "pop", &[])?;
        mc(&to, "push", &[obj(&[("s", get(&hist, "committed")), ("tag", tag.clone())])])?;
        sv(&hist, "committed", get(&top, "s"));
        Ok(Some(parse(&get(&top, "s"))?))
    };
    let a = act();
    for (i, b) in beds().iter().enumerate() {
        let i = i as f64;
        if i != a {
            if let Some(l) = go(&get(&b, "shapes"), get(&b, "hist"), i)? {
                if l.is_truthy() {
                    sv(&b, "shapes", l);
                }
            }
        }
        if let Some(o) = go(&or_empty(get(&b, "other")), get(&b, "otherHist"), i)? {
            if o.is_truthy() {
                sv(&b, "other", o);
            }
        }
    }
    if !stuck.is_empty() {
        log(&tv("reimp.undoStuck", &[("beds", stuck.join(", ").into())])?)?;
    }
    set_shown("");
    Ok(())
}

/// Eine Liste kommt auf den Bildschirm: Kopien, deren Original sich inzwischen geändert hat, neu bauen
fn fresh_links(list: &JsValue, hist: &JsValue) -> R<()> {
    if !arr(list).iter().any(|s| get(s, "link").is_truthy()) {
        return Ok(());
    }
    let was: JsValue = if hist.is_truthy() { json(list)? } else { "".into() };
    if c("refreshChecked", &[list.clone(), link_lists()?.into()])?.is_truthy()
        && hist.is_truthy()
        && get(hist, "committed") == was
    {
        sv(hist, "committed", json(list)?);
    }
    Ok(())
}

// ------------------------------------------------------------------ Zweiseitig

fn two_sided_on() -> bool {
    get(&get(&abed(), "two"), "on") == JsValue::TRUE
}
fn view_side() -> &'static str {
    if two_sided_on() && get(&abed(), "back").is_truthy() {
        "back"
    } else {
        "front"
    }
}
fn hidden_shapes() -> JsValue {
    or_empty(get(&abed(), "other"))
}
fn side_shapes(side: &JsValue) -> R<JsValue> {
    if side.as_string().as_deref() == Some(view_side()) {
        Ok(get(&app()?, "shapes"))
    } else {
        Ok(hidden_shapes())
    }
}
fn show_side(side: &JsValue, force: bool) -> R<()> {
    let b = abed();
    if !force && !two_sided_on() {
        return Ok(());
    }
    if (side.as_string().as_deref() == Some("back")) == get(&b, "back").is_truthy() {
        return Ok(());
    }
    let stt = app()?;
    let hist = c("takeHistory", &[])?;
    let visible = get(&stt, "shapes");
    sv(&stt, "shapes", or_empty(get(&b, "other")));
    sv(&b, "shapes", get(&stt, "shapes"));
    sv(&b, "other", visible);
    fresh_links(&get(&stt, "shapes"), &get(&b, "otherHist"))?;
    c("putHistory", &[get(&b, "otherHist")])?;
    sv(&b, "otherHist", hist);
    sv(&b, "back", side.as_string().as_deref() == Some("back"));
    sv(&stt, "selectedShapeIds", Array::new());
    changed()
}

// ------------------------------------------------------------------ Großes Teil teilen

fn apply_pieces(id: &JsValue, list: &JsValue) -> R<f64> {
    stash()?;
    let ab = abed();
    let prefix = if get(&ab, "name").is_truthy() { format!("{} ", slice(&get(&ab, "name"), 30)) } else { String::new() };
    let list = arr(list);
    for p in &list {
        let pn = get(p, "name");
        let found = beds().iter().find(|x| {
            let pc = get(x, "piece");
            pc.is_truthy() && get(&pc, "of") == *id && get(&pc, "name") == pn
        });
        let b = match found {
            Some(b) => b,
            None => {
                let b = sheet(Array::new().into(), get(&abed(), "mode"));
                beds().push(&b);
                b
            }
        };
        sv(&b, "name", format!("{prefix}{}", jstr(&pn)));
        sv(&b, "mode", get(&abed(), "mode")); // ein Stück wird auf derselben Maschine gemacht wie sein Original
        sv(&b, "piece", obj(&[("of", id.clone()), ("name", pn.clone())]));
        c("stripLinks", &[get(p, "shapes")])?; // Stücke sind eigene Formen, keine verknüpften Kopien
        sv(&b, "shapes", get(p, "shapes"));
        sv(&b, "done", false);
        sv(&b, "hist", JsValue::NULL);
        sv(&b, "other", JsValue::UNDEFINED);
        sv(&b, "otherHist", JsValue::NULL);
        sv(&b, "back", false);
        sv(&b, "two", JsValue::NULL);
    }
    let keep = set_of(list.iter().map(|p| get(p, "name")));
    let mut i = blen() - 1.0;
    while i >= 0.0 {
        let b = bed(i);
        let pc = get(&b, "piece");
        let skip = !(pc.is_truthy() && get(&pc, "of") == *id) || keep.has(&get(&pc, "name")) || i == act();
        if !skip {
            c("removeStockBed", &[i.into(), blen().into()])?;
            mc(&beds().into(), "splice", &[i.into(), 1.into()])?;
            if i < act() {
                set_act(act() - 1.0);
            }
        }
        i -= 1.0;
    }
    c("setStockBed", &[act().into()])?;
    mark_dirty()?;
    changed()?;
    fit_all()?;
    Ok(list.len() as f64)
}

/// Vorder- und Rückseite eines Bettes
fn front_back(i: f64) -> R<(JsValue, JsValue)> {
    let b = bed(i);
    let shown = if i == act() { get(&app()?, "shapes") } else { get(&b, "shapes") };
    let other = or_empty(get(&b, "other"));
    Ok(if get(&b, "back").is_truthy() { (other, shown) } else { (shown, other) })
}

/// Teile zählen: eine Gruppe = ein Teil
fn parts(shapes: &JsValue) -> f64 {
    let s = Set::new(&JsValue::UNDEFINED);
    for x in arr(shapes) {
        s.add(&or(get(&x, "groupId"), get(&x, "id")));
    }
    s.size() as f64
}

fn changed() -> R<()> {
    set_shown("");
    refresh_beds()?;
    c("updateDimensionInputs", &[JsValue::NULL])?;
    redraw()
}

// ------------------------------------------------------------------ Raster

fn slot(i: f64) -> (f64, f64) {
    (i % PER_ROW, (i / PER_ROW).floor())
}
fn bed_size() -> R<(f64, f64)> {
    let b = c("bedSizeMm", &[])?;
    Ok((jnum(&get(&b, "w")), jnum(&get(&b, "h"))))
}
fn pitch() -> R<(f64, f64)> {
    let (w, h) = bed_size()?;
    Ok(((w + Math::max(20.0, w * 0.12)) * mm(), (h + Math::max(30.0, h * 0.18)) * mm()))
}
fn shift_of(i: f64) -> R<(f64, f64)> {
    let p = pitch()?;
    let a = slot(act());
    let q = slot(i);
    Ok(((q.0 - a.0) * p.0, -((q.1 - a.1) * p.1)))
}
fn bed_at(x: f64, y: f64) -> R<f64> {
    let (bw, bh) = bed_size()?;
    let (w, h) = (bw * mm(), bh * mm());
    let n = blen();
    let mut i = 0.0;
    while i < n {
        let o = shift_of(i)?;
        if x >= o.0 && x <= o.0 + w && y >= o.1 && y <= o.1 + h {
            return Ok(i);
        }
        i += 1.0;
    }
    Ok(-1.0)
}
fn all_beds_bounds() -> R<JsValue> {
    let (bw, bh) = bed_size()?;
    let (w, h) = (bw * mm(), bh * mm());
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let n = blen();
    let mut i = 0.0;
    while i < n {
        if get(&abed(), "split").is_truthy() && i != act() {
            i += 1.0;
            continue;
        }
        let o = shift_of(i)?;
        x0 = Math::min(x0, o.0);
        x1 = Math::max(x1, o.0 + w);
        y0 = Math::min(y0, o.1);
        y1 = Math::max(y1, o.1 + h);
        i += 1.0;
    }
    Ok(obj(&[("minX", x0.into()), ("minY", y0.into()), ("maxX", x1.into()), ("maxY", y1.into())]))
}

// ------------------------------------------------------------------ Wechseln, neu, löschen, verschieben

/// Wechsel zu einem Bett mit anderem Maschinen-Typ, während ein Auftrag läuft: würde die Einstellungen mitten im Auftrag ändern
fn blocked(i: f64) -> R<bool> {
    let m = get(&bed(i), "mode");
    if bed(i).is_undefined() {
        return Err(js_sys::TypeError::new("Cannot read properties of undefined (reading 'mode')").into());
    }
    let jr = st(|s| s.job_running.clone());
    let running = !jr.is_undefined() && fcall(&jr, &JsValue::NULL, &[], "jobRunning")?.is_truthy();
    if m == c("getMachineMode", &[])? || !running {
        return Ok(false);
    }
    log(&tv("bed.switchBlocked", &[("name", bed_name(i)?.into()), ("mode", mode_name(&m)?.into())])?)?;
    Ok(true)
}

/// Typ des aktiven Bettes übernehmen (und warnen, wenn die verbundene Maschine einen anderen Typ hat)
fn take_mode() -> R<()> {
    let m = get(&abed(), "mode");
    if m != c("getMachineMode", &[])? {
        c("setMachineMode", &[m.clone()])?;
    }
    let mm_f = st(|s| s.machine_mode.clone());
    let conn = if mm_f.is_undefined() { JsValue::NULL } else { fcall(&mm_f, &JsValue::NULL, &[], "machineMode")? };
    if blen() > 1.0 && conn.is_truthy() && conn != m {
        log(&tv(
            "bed.machineOther",
            &[("name", bed_name(act())?.into()), ("mode", mode_name(&m)?.into()), ("machine", mode_name(&conn)?.into())],
        )?)?;
    }
    Ok(())
}

fn switch_bed(i: f64) -> R<bool> {
    if i == act() || i < 0.0 || i >= blen() {
        return Ok(false);
    }
    if blocked(i)? {
        return Ok(false);
    }
    stash()?;
    sv(&abed(), "hist", c("takeHistory", &[])?);
    let stt = app()?;
    let o = shift_of(i)?; // Bett i bleibt auf dem Bildschirm, wo es war
    let scale = jnum(&get(&stt, "scale"));
    sv(&stt, "offsetX", jnum(&get(&stt, "offsetX")) + o.0 * scale);
    sv(&stt, "offsetY", jnum(&get(&stt, "offsetY")) - o.1 * scale);
    set_act(i);
    c("setStockBed", &[i.into()])?;
    let b = bed(i);
    sv(&stt, "shapes", get(&b, "shapes"));
    sv(&stt, "selectedShapeIds", Array::new());
    fresh_links(&get(&stt, "shapes"), &get(&b, "hist"))?;
    c("putHistory", &[get(&b, "hist")])?;
    sv(&b, "hist", JsValue::NULL);
    take_mode()?;
    changed()?;
    Ok(true)
}

fn add_bed() -> R<f64> {
    stash()?;
    beds().push(&sheet(Array::new().into(), get(&abed(), "mode"))); // ein neues Bett nimmt den Typ des aktiven
    mark_dirty()?;
    changed()?;
    Ok(blen() - 1.0)
}

fn remove_bed(i: f64) -> R<()> {
    if blen() < 2.0 || i < 0.0 || i >= blen() {
        return Ok(());
    }
    if i == act() && blocked(if i + 1.0 < blen() { i + 1.0 } else { i - 1.0 })? {
        return Ok(()); // das Bett, das aktiv wird
    }
    stash()?;
    let b = bed(i);
    let n = parts(&get(&b, "shapes")) + parts(&or_empty(get(&b, "other")));
    if n != 0.0 && !confirm(&tv("bed.confirmDelete", &[("name", bed_name(i)?.into()), ("n", n.into())])?)? {
        return Ok(());
    }
    c("removeStockBed", &[i.into(), blen().into()])?;
    mc(&beds().into(), "splice", &[i.into(), 1.into()])?;
    mark_dirty()?;
    if i == act() {
        set_act(Math::min(i, blen() - 1.0));
        let stt = app()?;
        let ab = abed();
        sv(&stt, "shapes", get(&ab, "shapes"));
        sv(&stt, "selectedShapeIds", Array::new());
        fresh_links(&get(&stt, "shapes"), &get(&ab, "hist"))?;
        c("putHistory", &[get(&ab, "hist")])?;
        take_mode()?;
    } else if i < act() {
        set_act(act() - 1.0);
    }
    c("setStockBed", &[act().into()])?;
    changed()?;
    fit_all() // die Betten rücken im Raster nach
}

/// Formen (mit ihren ganzen Gruppen) vom aktiven Bett auf ein anderes legen – Lage bleibt gleich
fn move_to_bed(ids: &JsValue, target: f64) -> R<f64> {
    if target == act() || target < 0.0 || target >= blen() || !get(ids, "length").is_truthy() {
        return Ok(0.0);
    }
    let stt = app()?;
    let want = set_of(arr(ids));
    let shapes = arr(&get(&stt, "shapes"));
    let groups = set_of(
        shapes
            .iter()
            .filter(|s| want.has(&get(s, "id")) && get(s, "groupId").is_truthy())
            .map(|s| get(s, "groupId")),
    );
    let moving: Vec<JsValue> = shapes
        .iter()
        .filter(|s| want.has(&get(s, "id")) || (get(s, "groupId").is_truthy() && groups.has(&get(s, "groupId"))))
        .cloned()
        .collect();
    if moving.is_empty() {
        return Ok(0.0);
    }
    let set = set_of(moving.iter().cloned());
    let rest: Array = shapes.iter().filter(|s| !set.has(s)).collect();
    sv(&stt, "shapes", rest);
    let sel: Array = arr(&get(&stt, "selectedShapeIds"))
        .into_iter()
        .filter(|id| !moving.iter().any(|s| get(s, "id") == *id))
        .collect();
    sv(&stt, "selectedShapeIds", sel);
    // Zweiseitig: die Teile bleiben auf ihrer Seite. Zeigt das Ziel-Bett die andere Seite, kommen sie in seine verdeckte Liste
    let tb = bed(target);
    if tb.is_undefined() {
        return Err(js_sys::TypeError::new("Cannot read properties of undefined (reading 'two')").into());
    }
    if get(&get(&tb, "two"), "on").is_truthy() && get(&tb, "back").is_truthy() != (view_side() == "back") {
        let l: Array = arr(&or_empty(get(&tb, "other"))).into_iter().chain(moving.iter().cloned()).collect();
        sv(&tb, "other", l);
        sv(&tb, "otherHist", JsValue::NULL);
    } else {
        let l: Array = arr(&get(&tb, "shapes")).into_iter().chain(moving.iter().cloned()).collect();
        sv(&tb, "shapes", l);
    }
    sv(&tb, "hist", JsValue::NULL);
    sv(&tb, "done", false);
    c("putHistory", &[JsValue::NULL])?;
    mark_dirty()?;
    changed()?;
    Ok(parts(&moving.iter().collect::<Array>().into()))
}

fn bed_shapes(i: f64) -> R<JsValue> {
    if i == act() {
        return Ok(get(&app()?, "shapes"));
    }
    let b = bed(i);
    if b.is_undefined() {
        return Err(js_sys::TypeError::new("Cannot read properties of undefined (reading 'shapes')").into());
    }
    Ok(get(&b, "shapes"))
}

fn all_shapes() -> R<Array> {
    stash()?;
    let out = Array::new();
    for i in 0..beds().length() {
        let (front, back) = front_back(i as f64)?;
        for s in arr(&front) {
            out.push(&s);
        }
        for s in arr(&back) {
            let o = Object::assign(&Object::new(), s.unchecked_ref());
            sv(&o, "side", "back");
            out.push(&o);
        }
    }
    Ok(out)
}

fn beds_for_save() -> R<Array> {
    stash()?;
    let out = Array::new();
    for (i, b) in beds().iter().enumerate() {
        let (front, back) = front_back(i as f64)?;
        let o = obj(&[
            ("name", get(&b, "name")),
            ("done", get(&b, "done")),
            ("n", (jnum(&get(&front, "length")) + jnum(&get(&back, "length"))).into()),
            ("mode", get(&b, "mode")),
        ]);
        if get(&b, "two").is_truthy() {
            sv(&o, "twoSided", get(&b, "two"));
        }
        if get(&b, "split").is_truthy() {
            sv(&o, "split", get(&b, "split"));
        }
        if get(&b, "piece").is_truthy() {
            sv(&o, "piece", get(&b, "piece"));
        }
        out.push(&o);
    }
    Ok(out)
}

/// Stück-Name A1 … ZZZ999 (wie /^[A-Z]{1,3}\d{1,3}$/)
fn piece_name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    let letters = b.iter().take_while(|c| c.is_ascii_uppercase()).count();
    let digits = b[letters..].iter().take_while(|c| c.is_ascii_digit()).count();
    (1..=3).contains(&letters) && (1..=3).contains(&digits) && letters + digits == b.len()
}

fn load_beds(shapes: &JsValue, list: &JsValue, active_idx: &JsValue, fallback: &JsValue) -> R<()> {
    let fallback = if fallback.is_undefined() { c("getMachineMode", &[])? } else { fallback.clone() };
    c("cleanChecked", &[shapes.clone()])?;
    let items = arr(list);
    let ok = Array::is_array(list)
        && !items.is_empty()
        && items.iter().all(|b| {
            let n = get(b, "n");
            is_int(&n) && jnum(&n) >= 0.0
        })
        && items.iter().fold(0.0, |s, b| s + jnum(&get(b, "n"))) == get(shapes, "length").as_f64().unwrap_or(f64::NAN);
    let new_beds = Array::new();
    if ok {
        let mut k = 0u32;
        let all = Array::from(shapes);
        for b in &items {
            let n = jnum(&get(b, "n")) as u32;
            let part = all.slice(k, k + n);
            k += n;
            // Zweiseitig: Formen mit side "back" gehören zur Rückseite; geöffnet wird immer mit Blick auf die Vorderseite
            let back: Vec<JsValue> = part.iter().filter(|s| get(s, "side").as_string().as_deref() == Some("back")).collect();
            let front: JsValue = if !back.is_empty() {
                part.iter().filter(|s| get(s, "side").as_string().as_deref() != Some("back")).collect::<Array>().into()
            } else {
                part.into()
            };
            for s in &back {
                crate::edcmd::del(s, "side");
            }
            let name = get(b, "name");
            let sh = obj(&[
                ("name", if name.is_string() { slice(&name, 40).into() } else { "".into() }),
                ("done", (get(b, "done") == JsValue::TRUE).into()),
                ("shapes", front),
                ("mode", fallback.clone()),
            ]);
            let two = c("cleanSetup", &[get(b, "twoSided")])?;
            if two.is_truthy() {
                sv(&sh, "two", two);
            }
            if !back.is_empty() {
                sv(&sh, "other", back.iter().collect::<Array>());
            }
            // Großes Teil teilen: Fugen des Originals bzw. zu welcher Aufteilung ein Stück gehört
            let split = c("cleanSplit", &[get(b, "split")])?;
            if split.is_truthy() {
                sv(&sh, "split", split);
            }
            let p = get(b, "piece");
            if p.is_truthy() {
                let (of, pn) = (get(&p, "of"), get(&p, "name"));
                if of.is_string() && pn.as_string().is_some_and(|s| piece_name_ok(&s)) {
                    sv(&sh, "piece", obj(&[("of", slice(&of, 40).into()), ("name", pn)]));
                }
            }
            new_beds.push(&sh);
        }
    } else {
        new_beds.push(&sheet(shapes.clone(), fallback.clone()));
    }
    st(|s| s.beds = new_beds.clone());
    // Maschinen-Typ je Bett: nur Rust (bedmode.rs, als WebAssembly)
    let n = blen();
    let modes = c(
        "rustOnly",
        &[
            "bed_modes_clean".into(),
            obj(&[("list", if ok { list.clone() } else { JsValue::NULL }), ("n", n.into()), ("fallback", fallback)]),
            "bedModes".into(),
            f1(|x| x),
            f1(move |x| (Array::is_array(&x) && jnum(&get(&x, "length")) == n).into()),
        ],
    )?;
    for (i, b) in new_beds.iter().enumerate() {
        sv(&b, "mode", crate::edcmd::at(&modes, i as u32));
    }
    let a = if is_int(active_idx) && jnum(active_idx) >= 0.0 && jnum(active_idx) < n { jnum(active_idx) } else { 0.0 };
    set_act(a);
    c("setStockBed", &[a.into()])?;
    let stt = app()?;
    sv(&stt, "shapes", get(&abed(), "shapes"));
    sv(&stt, "selectedShapeIds", Array::new());
    // Verknüpfte Kopien: Original in einer älteren Fassung geändert → Kopien neu bauen
    let lists = link_lists()?;
    for l in lists.iter() {
        c("refreshChecked", &[l, lists.clone().into()])?;
    }
    c("putHistory", &[JsValue::NULL])?;
    let m = get(&abed(), "mode");
    if m != c("getMachineMode", &[])? {
        c("setMachineMode", &[m])?;
    }
    changed()
}

fn gcode_file_name() -> R<String> {
    // Zweiseitig: zwei Dateien, eine je Seite
    let side = if two_sided_on() { format!("-{}", view_side()) } else { String::new() };
    if blen() < 2.0 {
        return Ok(format!("cnc-auftrag{side}.gcode"));
    }
    let s = JsString::from(bed_name(act())?).normalize("NFKD");
    let s = s.replace_by_pattern(&RegExp::new("[^\\w-]+", "g"), "-");
    let s = String::from(s.replace_by_pattern(&RegExp::new("^-+|-+$", "g"), ""));
    let n = if s.is_empty() { crate::fixw::js_str(act() + 1.0) } else { s };
    Ok(format!("cnc-auftrag-{n}{side}.gcode"))
}

// ------------------------------------------------------------------ Leiste über der Zeichenfläche

fn ev_target(e: &JsValue) -> JsValue {
    get(e, "target")
}
fn closest(el: &JsValue, sel: &str) -> JsValue {
    mc(el, "closest", &[sel.into()]).unwrap_or(JsValue::NULL)
}
fn dataset(el: &JsValue, k: &str) -> JsValue {
    get(&get(el, "dataset"), k)
}
fn add_listener(target: &JsValue, ev: &str, capture: bool, f: impl FnMut(JsValue) + 'static) {
    if target.is_null() || target.is_undefined() {
        return;
    }
    let cb = Closure::<dyn FnMut(JsValue)>::new(f);
    let _ = mc(target, "addEventListener", &[ev.into(), cb.as_ref().clone(), capture.into()]);
    cb.forget();
}
fn quiet(r: R<()>) {
    if let Err(e) = r {
        web_sys::console::error_1(&e);
    }
}

fn init_beds(on_redraw: JsValue, on_log: JsValue, on_fit: JsValue) -> R<()> {
    st(|s| {
        s.redraw = on_redraw;
        s.log = on_log;
        s.fit_all = on_fit;
    });
    let hook = Closure::<dyn Fn(JsValue, JsValue) -> Result<(), JsValue>>::new(|tag: JsValue, dir: JsValue| move_tagged(&tag, &dir))
        .into_js_value();
    c("setTagHook", &[hook])?;
    sv(&abed(), "mode", c("getMachineMode", &[])?);
    // Typ oben geändert (oder Maschine gewählt): nur das aktive Bett ändert sich
    let win: JsValue = js_sys::global().into();
    add_listener(&win, &jstr(&hv("MODE_CHANGED")), false, |_| {
        quiet((|| {
            let m = c("getMachineMode", &[])?;
            if get(&abed(), "mode") == m {
                return Ok(()); // ein Bett-Wechsel hat ihn gesetzt
            }
            sv(&abed(), "mode", m.clone());
            if blen() > 1.0 {
                log(&tv("bed.modeSet", &[("name", bed_name(act())?.into()), ("mode", mode_name(&m)?.into())])?)?;
            }
            mark_dirty()?;
            changed()
        })())
    });
    let d = crate::edcmd::doc();
    let canvas = mc(&d, "getElementById", &["cnc-canvas".into()])?;
    if canvas.is_truthy() {
        init_canvas_mouse(canvas);
    }
    let holder = mc(&d, "querySelector", &[".canvas-panel .canvas-holder".into()])?;
    if !holder.is_truthy() {
        return Ok(());
    }
    let old = mc(&d, "getElementById", &["bed-tabs".into()])?;
    if old.is_truthy() {
        mc(&old, "remove", &[])?; // nie zwei Leisten
    }
    let bar = mc(&d, "createElement", &["div".into()])?;
    sv(&bar, "id", "bed-tabs");
    sv(&bar, "className", "bed-tabs");
    mc(&get(&holder, "parentElement"), "insertBefore", &[bar.clone(), holder])?;
    st(|s| s.bar = bar.clone());
    add_listener(&bar, "click", false, |e| {
        quiet((|| {
            let el = closest(&ev_target(&e), "[data-bed],[data-act]");
            if !el.is_truthy() {
                return Ok(());
            }
            if !dataset(&el, "bed").is_undefined() {
                switch_bed(jnum(&dataset(&el, "bed")))?;
                return Ok(());
            }
            let act_s = dataset(&el, "act").as_string().unwrap_or_default();
            if act_s == "add" {
                switch_bed(add_bed()?)?;
                fit_all()?;
                log(&tv("bed.added", &[("name", bed_name(act())?.into())])?)?;
            }
            if act_s == "done" {
                let b = abed();
                sv(&b, "done", !get(&b, "done").is_truthy());
                changed()?;
            }
            if act_s == "front" || act_s == "back" {
                show_side(&act_s.clone().into(), false)?;
                log(&t(if act_s == "back" { "two.viewBack" } else { "two.viewFront" })?)?;
            }
            if act_s == "del" {
                remove_bed(act())?;
            }
            if act_s == "plate" {
                if !confirm(&tv("bed.plateConfirm", &[("name", bed_name(act())?.into())])?)? {
                    return Ok(());
                }
                c("newPlate", &[])?;
                log(&tv("bed.plateDone", &[("name", bed_name(act())?.into())])?)?;
            }
            Ok(())
        })())
    });
    add_listener(&bar, "dblclick", false, |e| {
        let el = closest(&ev_target(&e), "[data-bed]");
        if el.is_truthy() && jnum(&dataset(&el, "bed")) == act() {
            quiet(rename(el));
        }
    });
    add_listener(&bar, "change", false, |e| {
        quiet((|| {
            let sel = ev_target(&e);
            let v = get(&sel, "value");
            if get(&sel, "id").as_string().as_deref() != Some("bed-move") || !v.is_truthy() {
                return Ok(());
            }
            let ids: Array = arr(&get(&app()?, "selectedShapeIds")).into_iter().collect();
            if ids.length() == 0 {
                log(&t("bed.selectFirst")?)?;
                sv(&sel, "value", "");
                return Ok(());
            }
            let target = if v.as_string().as_deref() == Some("new") { add_bed()? } else { jnum(&v) };
            let n = move_to_bed(&ids.into(), target)?;
            log(&tv("bed.moved", &[("n", n.into()), ("name", bed_name(target)?.into())])?)
        })())
    });
    refresh_beds()
}

/// Namen direkt im Reiter ändern (Doppelklick)
fn rename(tab: JsValue) -> R<()> {
    let d = crate::edcmd::doc();
    let inp = mc(&d, "createElement", &["input".into()])?;
    sv(&inp, "className", "bed-rename");
    sv(&inp, "maxLength", 40);
    sv(&inp, "value", bed_name(act())?);
    mc(&tab, "replaceWith", &[inp.clone()])?;
    mc(&inp, "focus", &[])?;
    mc(&inp, "select", &[])?;
    let finished = Rc::new(Cell::new(false));
    let finish = {
        let inp = inp.clone();
        Rc::new(move |keep: bool| -> R<()> {
            if finished.get() {
                return Ok(());
            }
            finished.set(true);
            if keep {
                let v = String::from(JsString::from(get(&inp, "value")).trim());
                let same = v == tv("bed.name", &[("n", (act() + 1.0).into())])?;
                sv(&abed(), "name", if same { String::new() } else { v });
            }
            mc(&inp, "remove", &[])?;
            changed()
        })
    };
    let f1c = finish.clone();
    add_listener(&inp, "keydown", false, move |e| {
        let _ = mc(&e, "stopPropagation", &[]);
        let k = get(&e, "key").as_string().unwrap_or_default();
        if k == "Enter" {
            quiet(f1c(true));
        }
        if k == "Escape" {
            quiet(f1c(false));
        }
    });
    let f2c = finish.clone();
    add_listener(&inp, "blur", false, move |_| quiet(f2c(true)));
    Ok(())
}

/// Leiste neu zeichnen – nur wenn sich etwas geändert hat (wird bei jedem Neuzeichnen aufgerufen)
fn refresh_beds() -> R<()> {
    let bar = st(|s| s.bar.clone());
    if !bar.is_truthy() || mc(&bar, "querySelector", &[".bed-rename".into()])?.is_truthy() {
        return Ok(());
    }
    let list: Vec<JsValue> = beds().iter().collect();
    let a = act();
    let mut counts = vec![];
    for i in 0..list.len() {
        counts.push(parts(&bed_shapes(i as f64)?));
    }
    let used = c("hasUsedArea", &[])?;
    let two = two_sided_on();
    let side = view_side();
    let look: Array = list
        .iter()
        .map(|b| {
            let x: Array = [
                get(b, "name"),
                get(b, "done"),
                get(b, "split").is_truthy().into(),
                get(&get(b, "piece"), "name"),
                get(b, "mode"),
            ]
            .iter()
            .collect();
            JsValue::from(x)
        })
        .collect();
    let sig_arr: Array = [
        a.into(),
        counts.iter().map(|n| JsValue::from(*n)).collect::<Array>().into(),
        look.into(),
        used.clone(),
        two.into(),
        side.into(),
        (if two { parts(&hidden_shapes()) } else { 0.0 }).into(),
    ]
    .iter()
    .collect();
    let sig = jstr(&json(&sig_arr.into())?);
    if st(|s| s.shown == sig) {
        return Ok(());
    }
    set_shown(&sig);
    // die Leiste zeichnet src-ui/bedbar.rs; Klicks, Doppelklick und Auswahl hört init_beds
    let tabs = Array::new();
    for (i, b) in list.iter().enumerate() {
        let fi = i as f64;
        let m = get(b, "mode");
        let text = format!(
            "{}{}{} {} · {}",
            if get(b, "done").is_truthy() { "✓ " } else { "" },
            if get(b, "split").is_truthy() { "✂ " } else { "" },
            icon(&m),
            bed_name(fi)?,
            mode_name(&m)?
        );
        let tip = format!(
            "{} · {}",
            t(if fi == a { "bed.tabTipActive" } else { "bed.tabTip" })?,
            tv("bed.tabMode", &[("mode", mode_name(&m)?.into())])?
        );
        tabs.push(&obj(&[
            ("i", fi.into()),
            ("text", text.into()),
            ("n", counts[i].into()),
            ("active", (fi == a).into()),
            ("done", get(b, "done")),
            ("tip", tip.into()),
        ]));
    }
    let sides = Array::new();
    if two {
        for sd in ["front", "back"] {
            sides.push(&obj(&[
                ("act", sd.into()),
                ("text", t(if sd == "front" { "two.front" } else { "two.back" })?.into()),
                ("n", parts(&side_shapes(&sd.into())?).into()),
                ("on", (sd == side).into()),
            ]));
        }
    }
    let others = Array::new();
    for (i, b) in list.iter().enumerate() {
        if i as f64 == a {
            continue;
        }
        others.push(&obj(&[
            ("v", crate::fixw::js_str(i as f64).into()),
            ("l", format!("{} · {}", bed_name(i as f64)?, mode_name(&get(b, "mode"))?).into()),
        ]));
    }
    let data = obj(&[
        ("tabs", tabs.into()),
        ("addTip", t("bed.addTip")?.into()),
        ("sides", sides.into()),
        ("sidesTip", t("two.sideTip")?.into()),
        ("plate", if used.is_truthy() { t("bed.plate")? } else { String::new() }.into()),
        ("plateTip", t("bed.plateTip")?.into()),
        ("done", t("bed.done")?.into()),
        ("doneTip", t("bed.doneTip")?.into()),
        ("doneOn", get(&abed(), "done")),
        ("moveLabel", t("bed.move")?.into()),
        ("moveTip", t("bed.moveTip")?.into()),
        ("moveNew", t("bed.moveNew")?.into()),
        ("others", others.into()),
        ("delTip", if list.len() > 1 { t("bed.delTip")? } else { String::new() }.into()),
    ]);
    c("rustDraw", &["mount_bed_bar".into(), bar, data])?;
    Ok(())
}

// ------------------------------------------------------------------ Andere Betten blass daneben

/// Farbe des Namens über einem Bett (aktives Bett im hellen Design dunkel)
fn label_color(i: f64) -> R<&'static str> {
    Ok(if i == act() {
        if c("isLight", &[])?.is_truthy() {
            "#2a2a35"
        } else {
            "#e6e6f0"
        }
    } else if get(&bed(i), "done").is_truthy() {
        "#34d17b"
    } else {
        "#8a8a99"
    })
}
fn bed_label(i: f64, shapes: &JsValue) -> R<String> {
    let b = bed(i);
    let m = get(&b, "mode");
    Ok(format!(
        "{}{} {} · {} · {}",
        if get(&b, "done").is_truthy() { "✓ " } else { "" },
        icon(&m),
        bed_name(i)?,
        mode_name(&m)?,
        tv("bed.parts", &[("n", parts(shapes).into())])?
    ))
}
fn colors(i: f64, light: bool) -> (&'static str, &'static str, &'static str) {
    let done = get(&bed(i), "done").is_truthy();
    (
        if light { "#f2f2f6" } else { "#121217" },
        if done {
            "rgba(52,209,123,0.55)"
        } else if light {
            "rgba(0,0,0,0.18)"
        } else {
            "rgba(255,255,255,0.18)"
        },
        if done {
            "rgba(52,209,123,0.45)"
        } else if light {
            "rgba(90,96,110,0.55)"
        } else {
            "rgba(160,170,190,0.55)"
        },
    )
}

fn other_beds_look() -> R<JsValue> {
    let n = blen();
    if n < 2.0 {
        return Ok(JsValue::NULL);
    }
    let (w, h) = bed_size()?;
    let (bw, bh) = (w * mm(), h * mm());
    let light = c("isLight", &[])?.is_truthy();
    let (ob, labels) = (Array::new(), Array::new());
    let mut i = 0.0;
    while i < n {
        let o = shift_of(i)?;
        let shapes = bed_shapes(i)?;
        if i != act() {
            if get(&abed(), "split").is_truthy() {
                i += 1.0;
                continue;
            }
            let (fill, edge, line) = colors(i, light);
            let r: Array = [o.0, o.1, o.0 + bw, o.1 + bh].iter().map(|v| JsValue::from(*v)).collect();
            ob.push(&obj(&[
                ("r", r.into()),
                ("sx", o.0.into()),
                ("sy", o.1.into()),
                ("fill", fill.into()),
                ("edge", edge.into()),
                ("line", line.into()),
                ("shapes", if get(&bed(i), "split").is_truthy() { Array::new().into() } else { shapes.clone() }),
            ]));
        }
        labels.push(&obj(&[
            ("t", bed_label(i, &shapes)?.into()),
            ("c", label_color(i)?.into()),
            ("x", o.0.into()),
            ("y", (o.1 + bh).into()),
        ]));
        i += 1.0;
    }
    Ok(obj(&[("beds", ob.into()), ("labels", labels.into())]))
}

/// Nach dem normalen Zeichnen (main.ts) – nur bei mehr als einem Bett
fn draw_other_beds(ctx: &JsValue) -> R<()> {
    let n = blen();
    if n < 2.0 {
        return Ok(());
    }
    let stt = app()?;
    let (w, h) = bed_size()?;
    let (bw, bh, scale) = (w * mm(), h * mm(), jnum(&get(&stt, "scale")));
    mc(ctx, "save", &[])?;
    sv(ctx, "lineJoin", "round");
    sv(ctx, "lineCap", "round");
    sv(ctx, "font", "600 12px system-ui, sans-serif");
    sv(ctx, "textAlign", "left");
    let cv = get(ctx, "canvas");
    let mut i = 0.0;
    while i < n {
        let o = shift_of(i)?;
        let (ox, oy) = (jnum(&get(&stt, "offsetX")), jnum(&get(&stt, "offsetY")));
        let sx = move |x: f64| (x + o.0) * scale + ox;
        let sy = move |y: f64| (bh - y - o.1) * scale + oy;
        let (x0, x1, y0, y1) = (sx(0.0), sx(bw), sy(bh), sy(0.0));
        let shapes = bed_shapes(i)?;
        let label = bed_label(i, &shapes)?;
        if i != act() {
            if get(&abed(), "split").is_truthy() {
                i += 1.0;
                continue;
            }
            if x1 < 0.0 || x0 > jnum(&get(&cv, "width")) || y1 < 0.0 || y0 > jnum(&get(&cv, "height")) {
                i += 1.0;
                continue;
            }
            let light = c("isLight", &[])?.is_truthy();
            let (fill, edge, line) = colors(i, light);
            sv(ctx, "fillStyle", fill);
            mc(ctx, "fillRect", &[x0.into(), y0.into(), (x1 - x0).into(), (y1 - y0).into()])?;
            sv(ctx, "strokeStyle", edge);
            sv(ctx, "lineWidth", 1.2);
            mc(ctx, "strokeRect", &[x0.into(), y0.into(), (x1 - x0).into(), (y1 - y0).into()])?;
            sv(ctx, "strokeStyle", line);
            sv(ctx, "lineWidth", 1);
            mc(ctx, "beginPath", &[])?;
            if !get(&bed(i), "split").is_truthy() {
                let fx = f1(move |x| sx(jnum(&x)).into());
                let fy = f1(move |y| sy(jnum(&y)).into());
                for s in arr(&shapes) {
                    c("tracePath", &[ctx.clone(), s, fx.clone(), fy.clone(), scale.into()])?;
                }
            }
            mc(ctx, "stroke", &[])?;
        }
        sv(ctx, "fillStyle", label_color(i)?);
        mc(ctx, "fillText", &[label.into(), x0.into(), (y0 - 8.0).into()])?;
        i += 1.0;
    }
    mc(ctx, "restore", &[])?;
    Ok(())
}

fn init_canvas_mouse(canvas: JsValue) {
    let cv = canvas.clone();
    let world = move |e: &JsValue| -> R<JsValue> {
        let r = mc(&cv, "getBoundingClientRect", &[])?;
        let x = (jnum(&get(e, "clientX")) - jnum(&get(&r, "left"))) * (jnum(&get(&cv, "width")) / jnum(&get(&r, "width")));
        let y = (jnum(&get(e, "clientY")) - jnum(&get(&r, "top"))) * (jnum(&get(&cv, "height")) / jnum(&get(&r, "height")));
        c("toWorld", &[x.into(), y.into()])
    };
    // Klick auf ein anderes Bett (dort, wo keine Form des aktiven Bettes liegt) → wechseln. Läuft vor dem normalen Klick
    add_listener(&canvas, "mousedown", true, move |e| {
        quiet((|| {
            if jnum(&get(&e, "button")) != 0.0
                || blen() < 2.0
                || get(&app()?, "currentTool").as_string().as_deref() != Some("select")
            {
                return Ok(());
            }
            if get(&abed(), "split").is_truthy() {
                return Ok(());
            }
            let p = world(&e)?;
            let (px, py) = (jnum(&get(&p, "x")), jnum(&get(&p, "y")));
            let i = bed_at(px, py)?;
            if i < 0.0 || i == act() {
                return Ok(());
            }
            let tol = 4.0 / jnum(&get(&app()?, "scale"));
            let mut on_shape = false;
            for s in arr(&get(&app()?, "shapes")) {
                let b = c("shapeBounds", &[s])?;
                if b.is_truthy()
                    && px >= jnum(&get(&b, "minX")) - tol
                    && px <= jnum(&get(&b, "maxX")) + tol
                    && py >= jnum(&get(&b, "minY")) - tol
                    && py <= jnum(&get(&b, "maxY")) + tol
                {
                    on_shape = true;
                    break;
                }
            }
            if on_shape {
                return Ok(());
            }
            mc(&e, "stopImmediatePropagation", &[])?;
            mc(&e, "preventDefault", &[])?;
            switch_bed(i)?;
            Ok(())
        })())
    });
    // Nach dem Loslassen: liegt die Auswahl mit ihrer Mitte auf einem anderen Bett → dorthin verschieben
    let win: JsValue = js_sys::global().into();
    add_listener(&win, "mouseup", false, |_| {
        let f = Closure::once_into_js(|| quiet(after_drop()));
        let _ = global_fn("setTimeout").call2(&JsValue::NULL, &f, &0.into());
    });
}
fn after_drop() -> R<()> {
    let stt = app()?;
    if blen() < 2.0 || !get(&get(&stt, "selectedShapeIds"), "length").is_truthy() {
        return Ok(());
    }
    if get(&abed(), "split").is_truthy() {
        return Ok(()); // ein Teil größer als das Bett liegt mit seiner Mitte leicht über einem Nachbarn
    }
    let ids = Set::new(&get(&stt, "selectedShapeIds"));
    let shapes = arr(&get(&stt, "shapes"));
    let sel: Vec<JsValue> = shapes.iter().filter(|s| ids.has(&get(s, "id"))).cloned().collect();
    let b = c("groupBounds", &[sel.iter().collect::<Array>().into()])?;
    if !b.is_truthy() {
        return Ok(());
    }
    let target = bed_at(
        (jnum(&get(&b, "minX")) + jnum(&get(&b, "maxX"))) / 2.0,
        (jnum(&get(&b, "minY")) + jnum(&get(&b, "maxY"))) / 2.0,
    )?;
    if target < 0.0 || target == act() {
        return Ok(());
    }
    let o = shift_of(target)?;
    let groups = set_of(sel.iter().filter(|s| get(s, "groupId").is_truthy()).map(|s| get(s, "groupId")));
    for s in arr(&get(&stt, "shapes")) {
        if ids.has(&get(&s, "id")) || (get(&s, "groupId").is_truthy() && groups.has(&get(&s, "groupId"))) {
            c("translateShape", &[s, (-o.0).into(), (-o.1).into()])?;
        }
    }
    let id_list: Array = Array::from(&ids);
    let n = move_to_bed(&id_list.into(), target)?;
    log(&tv("bed.moved", &[("n", n.into()), ("name", bed_name(target)?.into())])?)
}

// ------------------------------------------------------------------ Schnittstelle für die Hülle (src/editor/beds.ts)

fn opt_i(i: &JsValue) -> f64 {
    if i.is_undefined() {
        act()
    } else {
        jnum(i)
    }
}

#[wasm_bindgen]
pub fn bd_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn bd_guards(running: JsValue, connected: JsValue) {
    st(|s| {
        s.job_running = running;
        s.machine_mode = connected;
    });
}
#[wasm_bindgen]
pub fn bd_name(i: JsValue) -> Result<String, JsValue> {
    bed_name(opt_i(&i))
}
#[wasm_bindgen]
pub fn bd_count() -> f64 {
    blen()
}
#[wasm_bindgen]
pub fn bd_active() -> f64 {
    act()
}
#[wasm_bindgen]
pub fn bd_mode(i: JsValue) -> Result<JsValue, JsValue> {
    bed_mode(opt_i(&i))
}
#[wasm_bindgen]
pub fn bd_next_same(from: JsValue) -> Result<JsValue, JsValue> {
    let modes: Array = beds().iter().map(|b| get(&b, "mode")).collect();
    c(
        "rustOnly",
        &[
            "bed_next_same".into(),
            obj(&[("modes", modes.into()), ("from", opt_i(&from).into())]),
            "nextBedSameMode".into(),
            f1(|x| x),
            f1(|x| is_int(&x).into()),
        ],
    )
}
#[wasm_bindgen]
pub fn bd_link_lists() -> Result<Array, JsValue> {
    link_lists()
}
#[wasm_bindgen]
pub fn bd_other_lists() -> Array {
    other_lists()
}
#[wasm_bindgen]
pub fn bd_sheet_lists() -> Result<Array, JsValue> {
    sheet_lists()
}
#[wasm_bindgen]
pub fn bd_replace_sheets(old: JsValue, next: JsValue, dirty: JsValue) -> Result<(), JsValue> {
    replace_sheets(&old, &next, &dirty)
}
#[wasm_bindgen]
pub fn bd_setup(i: JsValue) -> JsValue {
    or_null(get(&bed(opt_i(&i)), "two"))
}
#[wasm_bindgen]
pub fn bd_two_on() -> bool {
    two_sided_on()
}
#[wasm_bindgen]
pub fn bd_view_side() -> String {
    view_side().into()
}
#[wasm_bindgen]
pub fn bd_hidden() -> JsValue {
    hidden_shapes()
}
#[wasm_bindgen]
pub fn bd_side_shapes(side: JsValue) -> Result<JsValue, JsValue> {
    side_shapes(&side)
}
#[wasm_bindgen]
pub fn bd_set_hidden(list: JsValue) -> Result<(), JsValue> {
    let b = abed();
    sv(&b, "other", list);
    sv(&b, "otherHist", JsValue::NULL);
    mark_dirty()?;
    changed()
}
#[wasm_bindgen]
pub fn bd_set_setup(two: JsValue) -> Result<(), JsValue> {
    if get(&abed(), "back").is_truthy() && !(two.is_truthy() && get(&two, "on").is_truthy()) {
        show_side(&"front".into(), true)?;
    }
    sv(&abed(), "two", two);
    mark_dirty()?;
    changed()
}
#[wasm_bindgen]
pub fn bd_show_side(side: JsValue, force: bool) -> Result<(), JsValue> {
    show_side(&side, force)
}
#[wasm_bindgen]
pub fn bd_split(i: JsValue) -> JsValue {
    or_null(get(&bed(opt_i(&i)), "split"))
}
#[wasm_bindgen]
pub fn bd_piece(i: JsValue) -> JsValue {
    or_null(get(&bed(opt_i(&i)), "piece"))
}
#[wasm_bindgen]
pub fn bd_split_source(id: JsValue) -> f64 {
    beds().iter().position(|b| get(&get(&b, "split"), "id") == id).map_or(-1.0, |i| i as f64)
}
#[wasm_bindgen]
pub fn bd_piece_beds(id: JsValue) -> Array {
    beds()
        .iter()
        .enumerate()
        .filter(|(_, b)| get(&get(b, "piece"), "of") == id)
        .map(|(i, _)| JsValue::from(i as f64))
        .collect()
}
#[wasm_bindgen]
pub fn bd_set_split(split: JsValue) -> Result<(), JsValue> {
    let ab = abed();
    let old = get(&ab, "split");
    sv(&ab, "split", split.clone());
    if !split.is_truthy() && old.is_truthy() {
        let oid = get(&old, "id");
        for b in beds().iter() {
            if get(&get(&b, "piece"), "of") == oid {
                sv(&b, "piece", JsValue::NULL);
            }
        }
    }
    mark_dirty()?;
    changed()
}
#[wasm_bindgen]
pub fn bd_apply_pieces(id: JsValue, list: JsValue) -> Result<f64, JsValue> {
    apply_pieces(&id, &list)
}
#[wasm_bindgen]
pub fn bd_all_bounds() -> Result<JsValue, JsValue> {
    all_beds_bounds()
}
#[wasm_bindgen]
pub fn bd_switch(i: f64) -> Result<bool, JsValue> {
    switch_bed(i)
}
#[wasm_bindgen]
pub fn bd_add() -> Result<f64, JsValue> {
    add_bed()
}
#[wasm_bindgen]
pub fn bd_remove(i: f64) -> Result<(), JsValue> {
    remove_bed(i)
}
#[wasm_bindgen]
pub fn bd_move_to(ids: JsValue, target: f64) -> Result<f64, JsValue> {
    move_to_bed(&ids, target)
}
#[wasm_bindgen]
pub fn bd_shapes(i: f64) -> Result<JsValue, JsValue> {
    bed_shapes(i)
}
#[wasm_bindgen]
pub fn bd_all_shapes() -> Result<Array, JsValue> {
    all_shapes()
}
#[wasm_bindgen]
pub fn bd_for_save() -> Result<Array, JsValue> {
    beds_for_save()
}
#[wasm_bindgen]
pub fn bd_load(shapes: JsValue, list: JsValue, active_idx: JsValue, fallback: JsValue) -> Result<(), JsValue> {
    load_beds(&shapes, &list, &active_idx, &fallback)
}
#[wasm_bindgen]
pub fn bd_file_name() -> Result<String, JsValue> {
    gcode_file_name()
}
#[wasm_bindgen]
pub fn bd_init(on_redraw: JsValue, on_log: JsValue, on_fit: JsValue) -> Result<(), JsValue> {
    init_beds(on_redraw, on_log, on_fit)
}
#[wasm_bindgen]
pub fn bd_refresh() -> Result<(), JsValue> {
    refresh_beds()
}
#[wasm_bindgen]
pub fn bd_relabel() -> Result<(), JsValue> {
    set_shown("");
    refresh_beds()
}
#[wasm_bindgen]
pub fn bd_other_look() -> Result<JsValue, JsValue> {
    other_beds_look()
}
#[wasm_bindgen]
pub fn bd_draw_other(ctx: JsValue) -> Result<(), JsValue> {
    draw_other_beds(&ctx)
}
