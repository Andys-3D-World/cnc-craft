//! AUSWAHL IN RUST – vorher src/editor/selection.ts (gleiche Treffer, gleiche Rahmen, gleiche Griffe).
//!
//! Klick wählt eine Form (bzw. die ganze Gruppe), Shift = hinzufügen/entfernen, Alt = nur das einzelne Element.
//! Rahmen von links nach rechts: nur Formen ganz im Rahmen; von rechts nach links: alles, was der Rahmen berührt.
//! Dazu die Griffe (8 zum Skalieren, 1 zum Drehen) in Bildschirm-Koordinaten.
//! Die Hülle (selection.ts) reicht app, toScreen, screenDist und die Formen-Rechnungen herein.
use crate::edcmd::jnum;
use crate::fixw::{get, obj, Host};
use js_sys::{Array, Function, Math, Reflect, Set};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type R<T> = Result<T, JsValue>;

const HANDLE_HIT: f64 = 6.0;
const ROTATE_OFFSET: f64 = 26.0;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ Helfer

fn h() -> JsValue {
    HOST.with(|x| x.borrow().clone()).map(|h| h.0).unwrap_or(JsValue::UNDEFINED)
}
fn c(k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h(), k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn app() -> R<JsValue> {
    c("app", &[])
}
/// `for (const x of v)` über ein Feld
fn items(v: &JsValue) -> R<Vec<JsValue>> {
    if Array::is_array(v) {
        return Ok(Array::from(v).iter().collect());
    }
    if v.is_null() || v.is_undefined() {
        return Err(js_sys::TypeError::new(&format!("{} is not iterable", if v.is_null() { "null" } else { "undefined" })).into());
    }
    Ok(Array::from(v).iter().collect())
}
fn includes(a: &JsValue, v: &JsValue) -> bool {
    a.dyn_ref::<Array>().map(|a| a.includes(v, 0)).unwrap_or(false)
}
/// `[...new Set([...a, ...b])]`
fn union(a: &JsValue, b: &JsValue) -> R<JsValue> {
    let set = Set::new(&JsValue::UNDEFINED);
    for x in items(a)? {
        set.add(&x);
    }
    for x in items(b)? {
        set.add(&x);
    }
    Ok(Array::from(&set).into())
}
fn screen(x: f64, y: f64) -> R<(f64, f64)> {
    let p = c("toScreen", &[x.into(), y.into()])?;
    Ok((num(&p, "x"), num(&p, "y")))
}

// ------------------------------------------------------------------ Auswahl

fn selected_shapes() -> R<JsValue> {
    let st = app()?;
    let ids = Set::new(&get(&st, "selectedShapeIds"));
    let out = Array::new();
    for s in items(&get(&st, "shapes"))? {
        if ids.has(&get(&s, "id")) {
            out.push(&s);
        }
    }
    Ok(out.into())
}

fn selection_bounds() -> R<JsValue> {
    c("groupBounds", &[selected_shapes()?])
}

fn hit_test(wx: f64, wy: f64, tol_px: f64) -> R<JsValue> {
    let tol = jnum(&c("screenDist", &[tol_px.into()])?);
    let mut best = JsValue::NULL;
    let mut best_d = tol;
    for s in items(&get(&app()?, "shapes"))? {
        let b = c("shapeBounds", &[s.clone()])?;
        if !b.is_truthy()
            || wx < num(&b, "minX") - tol
            || wx > num(&b, "maxX") + tol
            || wy < num(&b, "minY") - tol
            || wy > num(&b, "maxY") + tol
        {
            continue;
        }
        let d = jnum(&c("distanceToShape", &[wx.into(), wy.into(), s.clone()])?);
        if d <= best_d {
            best_d = d;
            best = s;
        }
    }
    Ok(best)
}

fn with_group_members(ids: &JsValue) -> R<JsValue> {
    let st = app()?;
    let shapes = items(&get(&st, "shapes"))?;
    let groups = Set::new(&JsValue::UNDEFINED);
    for s in &shapes {
        let g = get(s, "groupId");
        if includes(ids, &get(s, "id")) && g.is_truthy() {
            groups.add(&g);
        }
    }
    if groups.size() == 0 {
        return Ok(items(ids)?.into_iter().collect::<Array>().into());
    }
    let out = Set::new(ids);
    for s in &shapes {
        let g = get(s, "groupId");
        if g.is_truthy() && groups.has(&g) {
            out.add(&get(s, "id"));
        }
    }
    Ok(Array::from(&out).into())
}

fn click_select(shape: &JsValue, toggle: bool, single: bool) -> R<()> {
    let st = app()?;
    if !shape.is_truthy() {
        if !toggle {
            let _ = Reflect::set(&st, &"selectedShapeIds".into(), &Array::new());
        }
        return Ok(());
    }
    let one: JsValue = Array::of1(&get(shape, "id")).into();
    let ids = if single { one } else { with_group_members(&one)? };
    let v = if toggle {
        let cur = get(&st, "selectedShapeIds");
        let id_list = items(&ids)?;
        let all = {
            let mut ok = true;
            for id in &id_list {
                if !includes(&get(&st, "selectedShapeIds"), id) {
                    ok = false;
                    break;
                }
            }
            ok
        };
        if all {
            let out = Array::new();
            for id in items(&cur)? {
                if !includes(&ids, &id) {
                    out.push(&id);
                }
            }
            out.into()
        } else {
            union(&cur, &ids)?
        }
    } else {
        ids
    };
    let _ = Reflect::set(&st, &"selectedShapeIds".into(), &v);
    Ok(())
}

struct BoxB {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

fn box_select(a: &JsValue, b: &JsValue, crossing: bool, add: bool) -> R<()> {
    let st = app()?;
    let (ax, ay, bx, by) = (num(a, "x"), num(a, "y"), num(b, "x"), num(b, "y"));
    let bx_ = BoxB { min_x: Math::min(ax, bx), min_y: Math::min(ay, by), max_x: Math::max(ax, bx), max_y: Math::max(ay, by) };
    let hits = Array::new();
    for s in items(&get(&st, "shapes"))? {
        let sb = c("shapeBounds", &[s.clone()])?;
        if !sb.is_truthy() {
            continue;
        }
        let (x0, y0, x1, y1) = (num(&sb, "minX"), num(&sb, "minY"), num(&sb, "maxX"), num(&sb, "maxY"));
        let inside = x0 >= bx_.min_x && x1 <= bx_.max_x && y0 >= bx_.min_y && y1 <= bx_.max_y;
        if inside {
            hits.push(&get(&s, "id"));
            continue;
        }
        if !crossing {
            continue;
        }
        let overlap = x1 >= bx_.min_x && x0 <= bx_.max_x && y1 >= bx_.min_y && y0 <= bx_.max_y;
        if overlap && shape_touches_box(&s, &bx_)? {
            hits.push(&get(&s, "id"));
        }
    }
    let ids = with_group_members(&hits.into())?;
    let v = if add { union(&get(&st, "selectedShapeIds"), &ids)? } else { ids };
    let _ = Reflect::set(&st, &"selectedShapeIds".into(), &v);
    Ok(())
}

fn shape_touches_box(s: &JsValue, b: &BoxB) -> R<bool> {
    for path in items(&c("shapeToPaths", &[s.clone()])?)? {
        let pts: Vec<(f64, f64)> = items(&get(&path, "pts"))?.iter().map(|p| (num(p, "x"), num(p, "y"))).collect();
        let n = pts.len();
        let last = if get(&path, "closed").is_truthy() { n as i64 } else { n as i64 - 1 };
        for &(x, y) in &pts {
            if x >= b.min_x && x <= b.max_x && y >= b.min_y && y <= b.max_y {
                return Ok(true);
            }
        }
        let mut i = 0i64;
        while i < last {
            let a = pts[i as usize];
            let e = pts[(i as usize + 1) % n];
            if segment_hits_box(a, e, b) {
                return Ok(true);
            }
            i += 1;
        }
    }
    Ok(false)
}

/// Liang-Barsky: schneidet die Strecke das Rechteck?
fn segment_hits_box(a: (f64, f64), b: (f64, f64), bx: &BoxB) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let checks = [(-dx, a.0 - bx.min_x), (dx, bx.max_x - a.0), (-dy, a.1 - bx.min_y), (dy, bx.max_y - a.1)];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return false;
            }
            if r > t0 {
                t0 = r;
            }
        } else {
            if r < t0 {
                return false;
            }
            if r < t1 {
                t1 = r;
            }
        }
    }
    true
}

// ------------------------------------------------------------------ Griffe

fn handles() -> R<Vec<(&'static str, f64, f64)>> {
    let b = selection_bounds()?;
    if !b.is_truthy() {
        return Ok(vec![]);
    }
    let tl = screen(num(&b, "minX"), num(&b, "maxY"))?;
    let br = screen(num(&b, "maxX"), num(&b, "minY"))?;
    let pad = 10.0;
    let (x0, y0, x1, y1) = (tl.0 - pad, tl.1 - pad, br.0 + pad, br.1 + pad);
    let xm = (x0 + x1) / 2.0;
    let ym = (y0 + y1) / 2.0;
    Ok(vec![
        ("nw", x0, y0),
        ("n", xm, y0),
        ("ne", x1, y0),
        ("e", x1, ym),
        ("se", x1, y1),
        ("s", xm, y1),
        ("sw", x0, y1),
        ("w", x0, ym),
        ("rotate", xm, y0 - ROTATE_OFFSET),
    ])
}
fn handle_obj(h: &(&str, f64, f64)) -> JsValue {
    obj(&[("name", h.0.into()), ("sx", h.1.into()), ("sy", h.2.into())])
}

// ------------------------------------------------------------------ Brücke

#[wasm_bindgen]
pub fn sel_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn sel_shapes() -> Result<JsValue, JsValue> {
    selected_shapes()
}
#[wasm_bindgen]
pub fn sel_bounds() -> Result<JsValue, JsValue> {
    selection_bounds()
}
#[wasm_bindgen]
pub fn sel_hit(wx: f64, wy: f64, tol_px: f64) -> Result<JsValue, JsValue> {
    hit_test(wx, wy, tol_px)
}
#[wasm_bindgen]
pub fn sel_with_groups(ids: JsValue) -> Result<JsValue, JsValue> {
    with_group_members(&ids)
}
#[wasm_bindgen]
pub fn sel_click(shape: JsValue, toggle: bool, single: bool) -> Result<(), JsValue> {
    click_select(&shape, toggle, single)
}
#[wasm_bindgen]
pub fn sel_box(a: JsValue, b: JsValue, crossing: bool, add: bool) -> Result<(), JsValue> {
    box_select(&a, &b, crossing, add)
}
#[wasm_bindgen]
pub fn sel_handles() -> Result<JsValue, JsValue> {
    Ok(handles()?.iter().map(handle_obj).collect::<Array>().into())
}
#[wasm_bindgen]
pub fn sel_handle_at(sx: f64, sy: f64) -> Result<JsValue, JsValue> {
    for h in handles()? {
        let r = if h.0 == "rotate" { 9.0 } else { HANDLE_HIT };
        if Math::abs(sx - h.1) <= r && Math::abs(sy - h.2) <= r {
            return Ok(handle_obj(&h));
        }
    }
    Ok(JsValue::NULL)
}
#[wasm_bindgen]
pub fn sel_inside_box(sx: f64, sy: f64) -> Result<bool, JsValue> {
    let b = selection_bounds()?;
    if !b.is_truthy() {
        return Ok(false);
    }
    let tl = screen(num(&b, "minX"), num(&b, "maxY"))?;
    let br = screen(num(&b, "maxX"), num(&b, "minY"))?;
    Ok(sx >= tl.0 - 10.0 && sx <= br.0 + 10.0 && sy >= tl.1 - 10.0 && sy <= br.1 + 10.0)
}
