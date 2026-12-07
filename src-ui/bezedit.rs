//! KURVEN-WERKZEUGE IN RUST – vorher src/editor/bezier.ts (gleiche Knoten, gleiche Griffe, gleiche Zeichnung).
//!
//! Eine Polylinie kann „bez“ haben: Knoten { x, y, hi?, ho?, smooth? } (Welt-Pixel); daraus rechnet editmath.rs die
//! Punkte (flattenNow). Hier: Form zum Bearbeiten vorbereiten, „Punkte bearbeiten“ (Knoten/Tangente ziehen, Linie
//! biegen, Doppelklick = Ecke ↔ rund bzw. Knoten einfügen, Entf = Knoten löschen), „Kurve zeichnen“ (Klick = Ecke,
//! Ziehen = runder Knoten, Klick auf den ersten Knoten = schließen) und die Anzeige der Knoten.
//! Der gemeinsame Zustand (nodeEdit, pen) bleibt als Daten in der Hülle, die Maus-Logik (drawtools.rs) liest ihn mit.
use crate::edcmd::{del, jnum, jstr, sv};
use crate::fixw::{arr, get, obj, Host};
use js_sys::{Array, Function, Math, Object, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type R<T> = Result<T, JsValue>;
const TAU: f64 = std::f64::consts::PI * 2.0;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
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
fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn s_is(v: &JsValue, s: &str) -> bool {
    v.as_string().as_deref() == Some(s)
}
fn set(ctx: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(ctx, &k.into(), &v.into());
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
fn spread(o: &JsValue) -> JsValue {
    Object::assign(&Object::new(), o.unchecked_ref()).into()
}
fn at(a: &JsValue, i: f64) -> JsValue {
    if a.is_null() || a.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(a, &JsValue::from_f64(i)).unwrap_or(JsValue::UNDEFINED)
}
fn put(a: &JsValue, i: f64, v: &JsValue) {
    let _ = Reflect::set(a, &JsValue::from_f64(i), v);
}
fn len(a: &JsValue) -> f64 {
    jnum(&get(a, "length"))
}
fn ne() -> JsValue {
    hv("nodeEdit")
}
fn pen() -> JsValue {
    hv("pen")
}
fn screen_dist(px: f64) -> R<f64> {
    Ok(jnum(&c("screenDist", &[px.into()])?))
}
/// Abstand in Bildschirm-Pixeln zwischen Weltpunkt und Bildschirmpunkt
fn scr_dist(w: &JsValue, sx: f64, sy: f64) -> R<f64> {
    let p = c("toScreen", &[get(w, "x"), get(w, "y")])?;
    Ok(Math::hypot(num(&p, "x") - sx, num(&p, "y") - sy))
}
fn flatten(n: &JsValue, closed: bool) -> R<JsValue> {
    c("flattenNow", &[n.clone(), closed.into()])
}

// ------------------------------------------------------------------ Rechnen

/// Punkte aus den Knoten neu berechnen
fn sync_points(s: &JsValue) -> R<()> {
    let bez = get(s, "bez");
    if !get(&bez, "length").is_truthy() {
        return Ok(());
    }
    sv(s, "points", flatten(&bez, get(s, "closed").is_truthy())?);
    c("updatePolylineBounds", &[s.clone()])?;
    Ok(())
}

/// Form zum Bearbeiten vorbereiten: Kreis → 4 runde Knoten, Rechteck/Linie/Polylinie → Ecken
fn ensure_bez(s: &JsValue) -> R<bool> {
    let ty = get(s, "type");
    if s_is(&ty, "image") || get(s, "isText").is_truthy() {
        return Ok(false);
    }
    if get(&get(s, "bez"), "length").is_truthy() {
        return Ok(true);
    }
    if s_is(&ty, "circle") {
        let r = num(s, "w").abs();
        let k = 0.5523 * r;
        let (cx, cy) = (num(s, "x"), num(s, "y"));
        let node = |x: f64, y: f64, hi: (f64, f64), ho: (f64, f64)| {
            obj(&[("x", x.into()), ("y", y.into()), ("hi", pt(hi.0, hi.1)), ("ho", pt(ho.0, ho.1)), ("smooth", true.into())])
        };
        let list: Array = [
            node(cx + r, cy, (cx + r, cy - k), (cx + r, cy + k)),
            node(cx, cy + r, (cx + k, cy + r), (cx - k, cy + r)),
            node(cx - r, cy, (cx - r, cy + k), (cx - r, cy - k)),
            node(cx, cy - r, (cx - k, cy - r), (cx + k, cy - r)),
        ]
        .iter()
        .collect();
        sv(s, "bez", list);
        sv(s, "type", "polyline");
        sv(s, "closed", true);
        sync_points(s)?;
        return Ok(true);
    }
    if s_is(&ty, "rect") || s_is(&ty, "line") {
        c("convertToPolyline", &[s.clone()])?;
    }
    let pts = get(s, "points");
    if !s_is(&get(s, "type"), "polyline") || !get(&pts, "length").is_truthy() {
        return Ok(false);
    }
    let list: Array = arr(&pts).iter().map(|p| obj(&[("x", get(p, "x")), ("y", get(p, "y"))])).collect();
    sv(s, "bez", list);
    Ok(true)
}

type Seg = [JsValue; 4];

/// Kontrollpunkte des Abschnitts i → i+1
fn segment(n: &JsValue, i: f64) -> Seg {
    let a = at(n, i);
    let b = at(n, (i + 1.0) % len(n));
    let ah = get(&a, "ho");
    let bh = get(&b, "hi");
    [a.clone(), if ah.is_truthy() { ah } else { a }, if bh.is_truthy() { bh } else { b.clone() }, b]
}
fn seg_count(n: &JsValue, closed: bool) -> f64 {
    if closed {
        len(n)
    } else {
        len(n) - 1.0
    }
}
fn is_straight(n: &JsValue, i: f64) -> bool {
    !get(&at(n, i), "ho").is_truthy() && !get(&at(n, (i + 1.0) % len(n)), "hi").is_truthy()
}
fn cubic(s: &Seg, t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let f = |k: &str| {
        u * u * u * num(&s[0], k) + 3.0 * u * u * t * num(&s[1], k) + 3.0 * u * t * t * num(&s[2], k) + t * t * t * num(&s[3], k)
    };
    (f("x"), f("y"))
}

/// Abschnitt bei t teilen (de Casteljau) → neuer Knoten mit passenden Tangenten
fn insert_at(n: &JsValue, i: f64, t: f64) -> R<()> {
    let [a, b, cc, d] = segment(n, i);
    let j = (i + 1.0) % len(n);
    if is_straight(n, i) {
        let (ax, ay) = (num(&a, "x"), num(&a, "y"));
        let node = pt(ax + (num(&d, "x") - ax) * t, ay + (num(&d, "y") - ay) * t);
        mc(n, "splice", &[(i + 1.0).into(), 0.into(), node])?;
        return Ok(());
    }
    let l = |p: (f64, f64), q: (f64, f64)| (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
    let xy = |p: &JsValue| (num(p, "x"), num(p, "y"));
    let (ab, bc, cd) = (l(xy(&a), xy(&b)), l(xy(&b), xy(&cc)), l(xy(&cc), xy(&d)));
    let (abc, bcd) = (l(ab, bc), l(bc, cd));
    let m = l(abc, bcd);
    let ni = spread(&at(n, i));
    sv(&ni, "ho", pt(ab.0, ab.1));
    put(n, i, &ni);
    let nj = spread(&at(n, j));
    sv(&nj, "hi", pt(cd.0, cd.1));
    put(n, j, &nj);
    let node = obj(&[
        ("x", m.0.into()),
        ("y", m.1.into()),
        ("hi", pt(abc.0, abc.1)),
        ("ho", pt(bcd.0, bcd.1)),
        ("smooth", true.into()),
    ]);
    mc(n, "splice", &[(i + 1.0).into(), 0.into(), node])?;
    Ok(())
}

/// nächster Punkt auf der Kontur: Abschnitt, t, Abstand (Welt)
fn nearest_on_path(n: &JsValue, closed: bool, p: &JsValue) -> Option<(f64, f64, f64)> {
    let (px, py) = (num(p, "x"), num(p, "y"));
    let mut best: Option<(f64, f64, f64)> = None;
    let cnt = seg_count(n, closed);
    let mut i = 0.0;
    while i < cnt {
        let sg = segment(n, i);
        let steps = if is_straight(n, i) { 40.0 } else { 80.0 };
        let mut k = 0.0;
        while k <= steps {
            let q = cubic(&sg, k / steps);
            let dist = Math::hypot(q.0 - px, q.1 - py);
            if best.map_or(true, |b| dist < b.2) {
                best = Some((i, k / steps, dist));
            }
            k += 1.0;
        }
        i += 1.0;
    }
    best
}

// ------------------------------------------------------------------ Werkzeug „Punkte bearbeiten“

fn node_target() -> R<JsValue> {
    let id = get(&ne(), "targetId");
    if !id.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let shapes = get(&c("app", &[])?, "shapes");
    for s in arr(&shapes) {
        if get(&s, "id") == id {
            return Ok(s);
        }
    }
    Ok(JsValue::NULL)
}
fn grab(kind: &str, i: f64) -> JsValue {
    obj(&[("kind", kind.into()), ("i", i.into())])
}

/// Maus gedrückt; hit = Form unter der Maus (aus selection.hitTest)
fn node_down(world: &JsValue, sx: f64, sy: f64, hit: &JsValue) -> R<bool> {
    let s = node_target()?;
    let e = ne();
    sv(&e, "down", spread(world));
    let n = get(&s, "bez");
    if n.is_truthy() {
        // 1. Tangenten des gewählten Knotens
        let sel = num(&e, "sel");
        if sel >= 0.0 && at(&n, sel).is_truthy() {
            for k in ["hi", "ho"] {
                let hh = get(&at(&n, sel), k);
                if hh.is_truthy() && scr_dist(&hh, sx, sy)? < 8.0 {
                    sv(&e, "grab", grab(k, sel));
                    return Ok(true);
                }
            }
        }
        // 2. Knoten
        let (mut bi, mut bd) = (-1.0, 9.0);
        for (i, p) in arr(&n).iter().enumerate() {
            if p.is_undefined() {
                continue;
            }
            let d = scr_dist(p, sx, sy)?;
            if d < bd {
                bd = d;
                bi = i as f64;
            }
        }
        if bi >= 0.0 {
            sv(&e, "sel", bi);
            sv(&e, "grab", grab("node", bi));
            return Ok(true);
        }
        // 3. Linie dazwischen → biegen
        if let Some((i, _, d)) = nearest_on_path(&n, get(&s, "closed").is_truthy(), world) {
            if d < screen_dist(7.0)? {
                let json = get(&js_sys::global().into(), "JSON");
                let copy = mc(&json, "parse", &[mc(&json, "stringify", &[n.clone()])?])?;
                sv(&e, "grab", obj(&[("kind", "bend".into()), ("i", i.into()), ("start", copy)]));
                return Ok(true);
            }
        }
    }
    // andere Form anklicken → wird bearbeitet
    if hit.is_truthy() && !c("guardLinked", &[hit.clone()])?.is_truthy() && ensure_bez(hit)? {
        sv(&e, "targetId", get(hit, "id"));
        sv(&e, "sel", -1);
        let ids: Array = [get(hit, "id")].iter().collect();
        sv(&c("app", &[])?, "selectedShapeIds", ids);
        return Ok(true);
    }
    sv(&e, "targetId", JsValue::NULL);
    sv(&e, "sel", -1);
    Ok(false)
}

fn node_move(world: &JsValue, alt: bool) -> R<bool> {
    let s = node_target()?;
    let e = ne();
    let g = get(&e, "grab");
    let n = get(&s, "bez");
    if !n.is_truthy() || !g.is_truthy() {
        return Ok(false);
    }
    let kind = jstr(&get(&g, "kind"));
    let gi = num(&g, "i");
    let (wx, wy) = (num(world, "x"), num(world, "y"));
    if kind == "node" {
        let p = at(&n, gi);
        let (dx, dy) = (wx - num(&p, "x"), wy - num(&p, "y"));
        sv(&p, "x", num(&p, "x") + dx);
        sv(&p, "y", num(&p, "y") + dy);
        for k in ["hi", "ho"] {
            let hh = get(&p, k);
            if hh.is_truthy() {
                sv(&p, k, pt(num(&hh, "x") + dx, num(&hh, "y") + dy));
            }
        }
    } else if kind == "hi" || kind == "ho" {
        let p = at(&n, gi);
        sv(&p, &kind, spread(world));
        if alt {
            sv(&p, "smooth", false);
        }
        // glatt: Gegenseite zeigt in die Gegenrichtung und behält ihre Länge
        let o = if kind == "hi" { "ho" } else { "hi" };
        let other = get(&p, o);
        if get(&p, "smooth").is_truthy() && other.is_truthy() {
            let (px, py) = (num(&p, "x"), num(&p, "y"));
            let l = Math::hypot(num(&other, "x") - px, num(&other, "y") - py);
            let (vx, vy) = (px - wx, py - wy);
            let vl = Math::hypot(vx, vy);
            let vl = if vl != 0.0 && !vl.is_nan() { vl } else { 1.0 };
            sv(&p, o, pt(px + (vx / vl) * l, py + (vy / vl) * l));
        }
    } else if kind == "bend" {
        // Linie biegen: beide inneren Kontrollpunkte um d verschieben → die Kurvenmitte wandert um ¾·d,
        // also d = 4/3 · Mausweg, dann folgt die Mitte genau der Maus
        let st = get(&g, "start");
        let a = at(&st, gi);
        let b = at(&st, (gi + 1.0) % len(&st));
        let (ax, ay, bx, by) = (num(&a, "x"), num(&a, "y"), num(&b, "x"), num(&b, "y"));
        let aho = get(&a, "ho");
        let p1 = if aho.is_truthy() { (num(&aho, "x"), num(&aho, "y")) } else { (ax + (bx - ax) / 3.0, ay + (by - ay) / 3.0) };
        let bhi = get(&b, "hi");
        let p2 = if bhi.is_truthy() {
            (num(&bhi, "x"), num(&bhi, "y"))
        } else {
            (ax + ((bx - ax) * 2.0) / 3.0, ay + ((by - ay) * 2.0) / 3.0)
        };
        let down = get(&e, "down");
        let d = (((wx - num(&down, "x")) * 4.0) / 3.0, ((wy - num(&down, "y")) * 4.0) / 3.0);
        let ni = spread(&at(&n, gi));
        sv(&ni, "ho", pt(p1.0 + d.0, p1.1 + d.1));
        put(&n, gi, &ni);
        let j = (gi + 1.0) % len(&n);
        let nj = spread(&at(&n, j));
        sv(&nj, "hi", pt(p2.0 + d.0, p2.1 + d.1));
        put(&n, j, &nj);
    }
    sync_points(&s)?;
    Ok(true)
}

/// Doppelklick: auf Knoten = Ecke ↔ rund, auf Linie = Knoten einfügen
fn node_dbl_click(world: &JsValue, sx: f64, sy: f64) -> R<bool> {
    let s = node_target()?;
    let n = get(&s, "bez");
    if !n.is_truthy() {
        return Ok(false);
    }
    let e = ne();
    let list = arr(&n);
    let mut found = None;
    for (i, p) in list.iter().enumerate() {
        if scr_dist(p, sx, sy)? < 9.0 {
            found = Some(i);
            break;
        }
    }
    let closed = get(&s, "closed").is_truthy();
    if let Some(i) = found {
        let p = &list[i];
        if get(p, "hi").is_truthy() || get(p, "ho").is_truthy() {
            del(p, "hi");
            del(p, "ho");
            sv(p, "smooth", false);
        } else {
            let nl = list.len() as f64;
            let fi = i as f64;
            let prev = at(&n, (fi - 1.0 + nl) % nl);
            let next = at(&n, (fi + 1.0) % nl);
            let has_prev = closed || i > 0;
            let has_next = closed || fi < nl - 1.0;
            let (px, py) = (num(p, "x"), num(p, "y"));
            let mut dx = (if has_next { num(&next, "x") } else { px }) - (if has_prev { num(&prev, "x") } else { px });
            let mut dy = (if has_next { num(&next, "y") } else { py }) - (if has_prev { num(&prev, "y") } else { py });
            let l = Math::hypot(dx, dy);
            let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
            dx /= l;
            dy /= l;
            let lp = if has_prev { Math::hypot(px - num(&prev, "x"), py - num(&prev, "y")) / 3.0 } else { 0.0 };
            let ln = if has_next { Math::hypot(num(&next, "x") - px, num(&next, "y") - py) / 3.0 } else { 0.0 };
            if has_prev {
                sv(p, "hi", pt(px - dx * lp, py - dy * lp));
            }
            if has_next {
                sv(p, "ho", pt(px + dx * ln, py + dy * ln));
            }
            sv(p, "smooth", true);
        }
        sv(&e, "sel", i as f64);
        sync_points(&s)?;
        return Ok(true);
    }
    if let Some((i, t, d)) = nearest_on_path(&n, closed, world) {
        if d < screen_dist(8.0)? && t > 0.001 && t < 0.999 {
            insert_at(&n, i, t)?;
            sv(&e, "sel", i + 1.0);
            sync_points(&s)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Entf/Rücktaste: gewählten Knoten löschen
fn node_delete() -> R<bool> {
    let s = node_target()?;
    let e = ne();
    let n = get(&s, "bez");
    let sel = num(&e, "sel");
    if !n.is_truthy() || sel < 0.0 {
        return Ok(false);
    }
    let min = if get(&s, "closed").is_truthy() { 3.0 } else { 2.0 };
    if len(&n) <= min {
        return Ok(false);
    }
    mc(&n, "splice", &[sel.into(), 1.into()])?;
    sv(&e, "sel", Math::min(sel, len(&n) - 1.0));
    sync_points(&s)?;
    Ok(true)
}

// ------------------------------------------------------------------ Werkzeug „Kurve zeichnen“

/// Klick: neuer Knoten oder (am ersten Knoten) schließen → gibt die fertige Form zurück
fn pen_down(world: &JsValue, sx: f64, sy: f64) -> R<JsValue> {
    let n = get(&pen(), "nodes");
    if len(&n) >= 2.0 && scr_dist(&at(&n, 0.0), sx, sy)? < 9.0 {
        return pen_finish(true);
    }
    mc(&n, "push", &[obj(&[("x", get(world, "x")), ("y", get(world, "y"))])])?;
    sv(&pen(), "dragging", true);
    Ok(JsValue::NULL)
}

fn pen_move(world: &JsValue) -> R<()> {
    let pn = pen();
    sv(&pn, "mouse", spread(world));
    let n = get(&pn, "nodes");
    if !get(&pn, "dragging").is_truthy() || !get(&n, "length").is_truthy() {
        return Ok(());
    }
    let p = at(&n, len(&n) - 1.0);
    let (wx, wy, px, py) = (num(world, "x"), num(world, "y"), num(&p, "x"), num(&p, "y"));
    if Math::hypot(wx - px, wy - py) < screen_dist(3.0)? {
        return Ok(());
    }
    // ziehen = runder Knoten: Tangente nach vorne zur Maus, nach hinten gespiegelt
    sv(&p, "ho", spread(world));
    sv(&p, "hi", pt(2.0 * px - wx, 2.0 * py - wy));
    sv(&p, "smooth", true);
    Ok(())
}

/// Fertig: offen (Doppelklick/Enter) oder geschlossen (Klick auf den ersten Knoten)
fn pen_finish(close: bool) -> R<JsValue> {
    let pn = pen();
    let n = get(&pn, "nodes");
    // Doppelklick setzt zwei gleiche Knoten – den doppelten weglassen
    while len(&n) >= 2.0 {
        let (a, b) = (at(&n, len(&n) - 1.0), at(&n, len(&n) - 2.0));
        if Math::hypot(num(&a, "x") - num(&b, "x"), num(&a, "y") - num(&b, "y")) < screen_dist(2.0)? {
            mc(&n, "pop", &[])?;
        } else {
            break;
        }
    }
    sv(&pn, "nodes", Array::new());
    sv(&pn, "dragging", false);
    if len(&n) < 2.0 || (close && len(&n) < 3.0) {
        return Ok(JsValue::NULL);
    }
    let pts = flatten(&n, close)?;
    let s = c("createPolyline", &[pts, close.into(), (if close { "outside" } else { "on-line" }).into()])?;
    sv(&s, "bez", n);
    Ok(s)
}

fn pen_cancel() {
    let pn = pen();
    sv(&pn, "nodes", Array::new());
    sv(&pn, "dragging", false);
}

// ------------------------------------------------------------------ Anzeige

fn trace(ctx: &JsValue, pts: &JsValue) -> R<()> {
    for (i, p) in arr(pts).iter().enumerate() {
        if p.is_undefined() {
            continue;
        }
        let q = c("toScreen", &[get(p, "x"), get(p, "y")])?;
        mc(ctx, if i > 0 { "lineTo" } else { "moveTo" }, &[get(&q, "x"), get(&q, "y")])?;
    }
    Ok(())
}

fn draw_bezier_overlay(ctx: &JsValue, tool: &JsValue) -> R<()> {
    mc(ctx, "save", &[])?;
    if s_is(tool, "node") {
        let s = node_target()?;
        let bez = get(&s, "bez");
        if bez.is_truthy() {
            draw_nodes(ctx, &bez, get(&s, "closed").is_truthy(), num(&ne(), "sel"))?;
        }
    } else if s_is(tool, "pen") && get(&get(&pen(), "nodes"), "length").is_truthy() {
        let pn = pen();
        let nodes = get(&pn, "nodes");
        let n: Array = arr(&nodes).into_iter().collect();
        n.push(&spread(&get(&pn, "mouse")));
        set(ctx, "strokeStyle", "#34d17b");
        set(ctx, "lineWidth", 1.6);
        mc(ctx, "beginPath", &[])?;
        trace(ctx, &flatten(&n.into(), false)?)?;
        mc(ctx, "stroke", &[])?;
        draw_nodes(ctx, &nodes, false, len(&nodes) - 1.0)?;
    }
    mc(ctx, "restore", &[])?;
    Ok(())
}

fn draw_nodes(ctx: &JsValue, n: &JsValue, closed: bool, sel: f64) -> R<()> {
    // Kontur hervorheben
    set(ctx, "strokeStyle", "rgba(52,209,123,0.9)");
    set(ctx, "lineWidth", 1.4);
    mc(ctx, "beginPath", &[])?;
    trace(ctx, &flatten(n, closed)?)?;
    if closed {
        mc(ctx, "closePath", &[])?;
    }
    mc(ctx, "stroke", &[])?;
    // Tangenten: am gewählten Knoten und an seinen Nachbarn (die betreffen dieselben Abschnitte)
    let nl = len(n);
    let mut show: Vec<f64> = vec![];
    for i in [sel, sel - 1.0, sel + 1.0] {
        let i = if closed { (i + nl) % nl } else { i };
        if sel >= 0.0 && i >= 0.0 && i < nl && !show.iter().any(|x| *x == i || (x.is_nan() && i.is_nan())) {
            show.push(i);
        }
    }
    set(ctx, "strokeStyle", "#ffb020");
    set(ctx, "fillStyle", "#ffb020");
    set(ctx, "lineWidth", 1);
    for i in show {
        let p = at(n, i);
        let ps = c("toScreen", &[get(&p, "x"), get(&p, "y")])?;
        for k in ["hi", "ho"] {
            let hh = get(&p, k);
            if !hh.is_truthy() {
                continue;
            }
            let hs = c("toScreen", &[get(&hh, "x"), get(&hh, "y")])?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "moveTo", &[get(&ps, "x"), get(&ps, "y")])?;
            mc(ctx, "lineTo", &[get(&hs, "x"), get(&hs, "y")])?;
            mc(ctx, "stroke", &[])?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "arc", &[get(&hs, "x"), get(&hs, "y"), 3.5.into(), 0.into(), TAU.into()])?;
            mc(ctx, "fill", &[])?;
        }
    }
    // Knoten: Ecke = Quadrat, rund = Kreis, gewählter grün gefüllt
    for (i, p) in arr(n).iter().enumerate() {
        if p.is_undefined() {
            continue;
        }
        let q = c("toScreen", &[get(p, "x"), get(p, "y")])?;
        set(ctx, "fillStyle", if i as f64 == sel { "#34d17b" } else { "#fff" });
        set(ctx, "strokeStyle", "#111");
        set(ctx, "lineWidth", 1);
        mc(ctx, "beginPath", &[])?;
        if get(p, "hi").is_truthy() || get(p, "ho").is_truthy() {
            mc(ctx, "arc", &[get(&q, "x"), get(&q, "y"), 4.2.into(), 0.into(), TAU.into()])?;
        } else {
            let (qx, qy) = (num(&q, "x"), num(&q, "y"));
            mc(ctx, "rect", &[(qx - 3.8).into(), (qy - 3.8).into(), 7.6.into(), 7.6.into()])?;
        }
        mc(ctx, "fill", &[])?;
        mc(ctx, "stroke", &[])?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Schnittstelle für die Hülle (src/editor/bezier.ts)

#[wasm_bindgen]
pub fn bz_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn bz_sync(s: JsValue) -> Result<(), JsValue> {
    sync_points(&s)
}
#[wasm_bindgen]
pub fn bz_ensure(s: JsValue) -> Result<bool, JsValue> {
    ensure_bez(&s)
}
#[wasm_bindgen]
pub fn bz_target() -> Result<JsValue, JsValue> {
    node_target()
}
#[wasm_bindgen]
pub fn bz_node_down(world: JsValue, sx: f64, sy: f64, hit: JsValue) -> Result<bool, JsValue> {
    node_down(&world, sx, sy, &hit)
}
#[wasm_bindgen]
pub fn bz_node_move(world: JsValue, alt: bool) -> Result<bool, JsValue> {
    node_move(&world, alt)
}
#[wasm_bindgen]
pub fn bz_node_up() {
    sv(&ne(), "grab", JsValue::NULL);
}
#[wasm_bindgen]
pub fn bz_node_dbl(world: JsValue, sx: f64, sy: f64) -> Result<bool, JsValue> {
    node_dbl_click(&world, sx, sy)
}
#[wasm_bindgen]
pub fn bz_node_delete() -> Result<bool, JsValue> {
    node_delete()
}
#[wasm_bindgen]
pub fn bz_pen_down(world: JsValue, sx: f64, sy: f64) -> Result<JsValue, JsValue> {
    pen_down(&world, sx, sy)
}
#[wasm_bindgen]
pub fn bz_pen_move(world: JsValue) -> Result<(), JsValue> {
    pen_move(&world)
}
#[wasm_bindgen]
pub fn bz_pen_up() {
    sv(&pen(), "dragging", false);
}
#[wasm_bindgen]
pub fn bz_pen_finish(close: bool) -> Result<JsValue, JsValue> {
    pen_finish(close)
}
#[wasm_bindgen]
pub fn bz_pen_cancel() {
    pen_cancel()
}
#[wasm_bindgen]
pub fn bz_draw(ctx: JsValue, tool: JsValue) -> Result<(), JsValue> {
    draw_bezier_overlay(&ctx, &tool)
}
