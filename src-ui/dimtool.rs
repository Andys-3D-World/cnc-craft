//! BEMASSUNG IN RUST – vorher src/editor/dims.ts (gleiche Maße, gleiche Zeichen, gleiche Klicks).
//!
//! Abstandsmaß („cons“ an der abhängigen Form): wird die Bezugsform verschoben, wandert die abhängige Form (mit Gruppe)
//! mit; wird die abhängige Form selbst verschoben, folgt nur der Wert. Größenmaß („dims“): zeigt Breite/Höhe,
//! Doppelklick = neue Größe. Längenmaß an einer Linie („lineDims“): Rechnung in editmath.rs.
//! Werkzeug „Bemaßung“: Form A, Form B, dann die Maßlinie platzieren (seitlich = senkrecht, darüber/darunter = waagerecht).
//! Der gemeinsame Zustand (dimTool: Klicks + Maus, dimSel: gewählte Maßzahl) bleibt als Daten in der Hülle,
//! die Rechtecke der Maßzahlen (zum Anklicken) liegen hier.
use crate::edcmd::{idx, jnum, jstr, sv};
use crate::fixw::{arr, get, js_str, obj, Host};
use js_sys::{Array, Function, Map, Math, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type R<T> = Result<T, JsValue>;

struct Label {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rf: JsValue,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static LABELS: RefCell<Vec<Label>> = const { RefCell::new(Vec::new()) };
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
/// `o.k` mit Fehler wie in JS, wenn o fehlt
fn sget(o: &JsValue, k: &str) -> R<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Err(js_sys::TypeError::new(&format!("Cannot read properties of {} (reading '{k}')", jstr(o))).into());
    }
    Ok(get(o, k))
}
fn app() -> R<JsValue> {
    c("app", &[])
}
fn shapes() -> R<JsValue> {
    sget(&app()?, "shapes")
}
fn mm() -> f64 {
    jnum(&hv("MM"))
}
fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
fn s_is(v: &JsValue, s: &str) -> bool {
    v.as_string().as_deref() == Some(s)
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
fn len(a: &JsValue) -> f64 {
    jnum(&get(a, "length"))
}
fn bounds(s: &JsValue) -> R<JsValue> {
    c("shapeBounds", &[s.clone()])
}
fn ok_b(b: &JsValue) -> bool {
    b.is_truthy()
}
fn set(ctx: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(ctx, &k.into(), &v.into());
}
fn to_screen(x: f64, y: f64) -> R<(f64, f64)> {
    let p = c("toScreen", &[x.into(), y.into()])?;
    Ok((num(&p, "x"), num(&p, "y")))
}
fn dim_tool() -> JsValue {
    hv("dimTool")
}
fn dim_sel_cur() -> JsValue {
    get(&hv("dimSel"), "cur")
}
fn shape_by_id(id: &JsValue) -> R<JsValue> {
    for q in arr(&shapes()?) {
        if get(&q, "id") == *id {
            return Ok(q);
        }
    }
    Ok(JsValue::UNDEFINED)
}

fn ax(b: &JsValue, k: &JsValue) -> f64 {
    if s_is(k, "l") {
        num(b, "minX")
    } else if s_is(k, "r") {
        num(b, "maxX")
    } else {
        (num(b, "minX") + num(b, "maxX")) / 2.0
    }
}
fn ay(b: &JsValue, k: &JsValue) -> f64 {
    if s_is(k, "b") {
        num(b, "minY")
    } else if s_is(k, "t") {
        num(b, "maxY")
    } else {
        (num(b, "minY") + num(b, "maxY")) / 2.0
    }
}
fn anchor(b: &JsValue, axis: &JsValue, k: &JsValue) -> f64 {
    if s_is(axis, "x") {
        ax(b, k)
    } else {
        ay(b, k)
    }
}

/// Form samt Gruppe verschieben
fn move_unit(s: &JsValue, dx: f64, dy: f64) -> R<()> {
    let g = get(s, "groupId");
    let list = if g.is_truthy() { arr(&shapes()?).into_iter().filter(|q| get(q, "groupId") == g).collect() } else { vec![s.clone()] };
    for q in list {
        c("translateShape", &[q, dx.into(), dy.into()])?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Lösen (vor jedem Zeichnen)

fn solve_constraints() -> R<bool> {
    let st = app()?;
    let mut by_id: Option<Map> = None;
    let mut changed = false;
    for _pass in 0..5 {
        let mut moved = false;
        for s in arr(&sget(&st, "shapes")?) {
            let cons = get(&s, "cons");
            if !get(&cons, "length").is_truthy() {
                continue;
            }
            let map = by_id.get_or_insert_with(|| {
                let m = Map::new();
                for q in arr(&get(&st, "shapes")) {
                    m.set(&get(&q, "id"), &q);
                }
                m
            });
            // Bezugsform weg (gelöscht, anderes Bett) oder in derselben Gruppe → Bedingung entfällt
            let sg = get(&s, "groupId");
            let kept: Array = arr(&cons)
                .into_iter()
                .filter(|cn| {
                    let r = map.get(&get(cn, "ref"));
                    r.is_truthy() && r != s && !(sg.is_truthy() && get(&r, "groupId") == sg)
                })
                .collect();
            sv(&s, "cons", kept.clone());
            for cn in kept.iter() {
                let rb = bounds(&map.get(&get(&cn, "ref")))?;
                let ob = bounds(&s)?;
                if !ok_b(&rb) || !ok_b(&ob) {
                    continue;
                }
                let axis = get(&cn, "axis");
                let cur = anchor(&rb, &axis, &get(&cn, "rk"));
                let own = anchor(&ob, &axis, &get(&cn, "ok"));
                let last = get(&cn, "lastRef");
                if get(&cn, "force").is_truthy() || (!last.is_undefined() && (cur - jnum(&last)).abs() > 1e-6) {
                    let d = cur + num(&cn, "value") - own;
                    if d.abs() > 1e-6 {
                        let x = s_is(&axis, "x");
                        let y = s_is(&axis, "y");
                        move_unit(&s, if x { d } else { 0.0 }, if y { d } else { 0.0 })?;
                        moved = true;
                    }
                    sv(&cn, "force", false);
                } else {
                    sv(&cn, "value", own - cur); // abhängige Form wurde selbst verschoben → Maß folgt
                }
                sv(&cn, "lastRef", cur);
            }
        }
        if !moved {
            break;
        }
        changed = true;
    }
    Ok(changed)
}

// ------------------------------------------------------------------ Anlegen, ändern, löschen

/// nächster der 9 Bezugspunkte (Ecken, Kantenmitten, Mitte)
fn nearest_anchor(s: &JsValue, p: &JsValue) -> R<JsValue> {
    let b = bounds(s)?;
    if !ok_b(&b) {
        return Ok(JsValue::NULL);
    }
    let (px, py) = (num(p, "x"), num(p, "y"));
    let mut best = JsValue::NULL;
    let mut bd = f64::INFINITY;
    for kx in ["l", "c", "r"] {
        for ky in ["b", "c", "t"] {
            let (x, y) = (ax(&b, &kx.into()), ay(&b, &ky.into()));
            let d = Math::hypot(x - px, y - py);
            if d < bd {
                bd = d;
                best = obj(&[("kx", kx.into()), ("ky", ky.into()), ("pt", pt(x, y))]);
            }
        }
    }
    Ok(best)
}

/// Abstandsmaß: Form b hängt an Form a
fn add_distance(a: &JsValue, ak: &JsValue, b: &JsValue, bk: &JsValue, axis: &JsValue, pos: &JsValue) -> R<()> {
    let ab = bounds(a)?;
    let bb = bounds(b)?;
    if !ok_b(&ab) || !ok_b(&bb) {
        return Ok(());
    }
    let x = s_is(axis, "x");
    let rk = get(ak, if x { "kx" } else { "ky" });
    let ok = get(bk, if x { "kx" } else { "ky" });
    let aid = get(a, "id");
    let value = anchor(&bb, axis, &ok) - anchor(&ab, axis, &rk);
    let cn = obj(&[("axis", axis.clone()), ("ref", aid.clone()), ("rk", rk), ("ok", ok), ("value", value.into()), ("pos", pos.clone())]);
    let list: Array = arr(&get(b, "cons"))
        .into_iter()
        .filter(|q| !(get(q, "ref") == aid && get(q, "axis") == *axis))
        .collect();
    list.push(&cn);
    sv(b, "cons", list);
    Ok(())
}

fn add_size(s: &JsValue, axis: &JsValue, pos: &JsValue) {
    let list: Array = arr(&get(s, "dims")).into_iter().filter(|d| get(d, "axis") != *axis).collect();
    list.push(&obj(&[("axis", axis.clone()), ("pos", pos.clone())]));
    sv(s, "dims", list);
}

/// Mittig fixieren: alle Teile außer der Bezugsform bleiben mittig darauf (x und y)
fn center_on(rf: &JsValue, others: &JsValue) -> R<f64> {
    let mut n = 0.0;
    let rid = sget(rf, "id")?;
    for s in arr(others) {
        let g = get(&s, "groupId");
        if s == *rf || (g.is_truthy() && g == get(rf, "groupId")) {
            continue;
        }
        let list: Array = arr(&get(&s, "cons")).into_iter().filter(|cn| get(cn, "ref") != rid).collect();
        for axis in ["x", "y"] {
            list.push(&obj(&[
                ("axis", axis.into()),
                ("ref", rid.clone()),
                ("rk", "c".into()),
                ("ok", "c".into()),
                ("value", 0.into()),
                ("pos", 0.into()),
                ("force", true.into()),
                ("center", true.into()),
            ]));
        }
        sv(&s, "cons", list);
        n += 1.0;
    }
    Ok(n)
}

// ------------------------------------------------------------------ Anzeige + Anklicken der Maßzahlen

fn same(a: &JsValue, b: &JsValue) -> bool {
    a.is_truthy() && get(a, "kind") == get(b, "kind") && get(a, "shapeId") == get(b, "shapeId") && get(a, "idx") == get(b, "idx")
}
/// Maßzahl in der gewählten Einheit (mm: 2 Stellen, Zoll: 4)
fn fmt(px: f64) -> R<String> {
    Ok(jstr(&c("fmtLenShort", &[(px / mm()).into(), 2.into()])?).replacen('.', ",", 1))
}
fn dref(kind: &str, id: &JsValue, i: usize) -> JsValue {
    obj(&[("kind", kind.into()), ("shapeId", id.clone()), ("idx", (i as f64).into())])
}

/// Maßzahl unter der Maus (Bildschirm-Pixel)
fn dim_at(sx: f64, sy: f64) -> JsValue {
    LABELS.with(|l| {
        for r in l.borrow().iter().rev() {
            if sx >= r.x - 3.0 && sx <= r.x + r.w + 3.0 && sy >= r.y - 3.0 && sy <= r.y + r.h + 3.0 {
                return r.rf.clone();
            }
        }
        JsValue::NULL
    })
}

fn points_ok(s: &JsValue, d: &JsValue) -> R<bool> {
    if !s_is(&get(s, "type"), "polyline") {
        return Ok(false);
    }
    let pts = sget(s, "points")?;
    Ok(sget(&pts, "length")? == get(d, "n") && idx(&pts, &get(d, "i")).is_truthy() && idx(&pts, &get(d, "j")).is_truthy())
}

fn draw_dims(ctx: &JsValue) -> R<()> {
    LABELS.with(|l| l.borrow_mut().clear());
    let st = app()?;
    let map = Map::new();
    let list = arr(&sget(&st, "shapes")?);
    for q in &list {
        map.set(&get(q, "id"), q);
    }
    mc(ctx, "save", &[])?;
    set(ctx, "font", "600 11px system-ui, sans-serif");
    set(ctx, "textAlign", "center");
    set(ctx, "textBaseline", "middle");
    for s in &list {
        let sid = get(s, "id");
        for (i, d) in arr(&get(s, "lineDims")).iter().enumerate() {
            if points_ok(s, d)? {
                let pts = get(s, "points");
                aligned_dim(ctx, &idx(&pts, &get(d, "i")), &idx(&pts, &get(d, "j")), num(d, "off"), &dref("line", &sid, i))?;
            }
        }
        let has = get(&get(s, "cons"), "length").is_truthy() || get(&get(s, "dims"), "length").is_truthy();
        let ob = if has { bounds(s)? } else { JsValue::NULL };
        if !ok_b(&ob) {
            continue;
        }
        for (i, cn) in arr(&get(s, "cons")).iter().enumerate() {
            let r = map.get(&get(cn, "ref"));
            let rb = if r.is_truthy() { bounds(&r)? } else { JsValue::NULL };
            if !ok_b(&rb) {
                continue;
            }
            let rf = dref("cons", &sid, i);
            let axis = get(cn, "axis");
            if get(cn, "center").is_truthy() {
                // mittig: kleines Zeichen in der Mitte der Form (nur einmal je Form, bei der x-Bedingung)
                if !s_is(&axis, "x") {
                    continue;
                }
                let (px, py) = to_screen((num(&ob, "minX") + num(&ob, "maxX")) / 2.0, (num(&ob, "minY") + num(&ob, "maxY")) / 2.0)?;
                set(ctx, "strokeStyle", "#4dabf7");
                set(ctx, "lineWidth", 1.2);
                mc(ctx, "beginPath", &[])?;
                mc(ctx, "arc", &[px.into(), py.into(), 6.into(), 0.into(), (std::f64::consts::PI * 2.0).into()])?;
                mc(ctx, "moveTo", &[(px - 9.0).into(), py.into()])?;
                mc(ctx, "lineTo", &[(px + 9.0).into(), py.into()])?;
                mc(ctx, "moveTo", &[px.into(), (py - 9.0).into()])?;
                mc(ctx, "lineTo", &[px.into(), (py + 9.0).into()])?;
                mc(ctx, "stroke", &[])?;
                label(ctx, "⊕", px + 16.0, py - 12.0, &rf)?;
                continue;
            }
            let a = anchor(&rb, &axis, &get(cn, "rk"));
            let b = anchor(&ob, &axis, &get(cn, "ok"));
            let c_ = JsValue::from("c");
            let x = s_is(&axis, "x");
            let ea = if x { ay(&rb, &c_) } else { ax(&rb, &c_) };
            let eb = if x { ay(&ob, &c_) } else { ax(&ob, &c_) };
            dim_line(ctx, x, a, b, ea, eb, num(cn, "pos"), &fmt(num(cn, "value").abs())?, &rf)?;
        }
        for (i, d) in arr(&get(s, "dims")).iter().enumerate() {
            let x = s_is(&get(d, "axis"), "x");
            let pos = num(d, "pos");
            let a = num(&ob, if x { "minX" } else { "minY" });
            let b = num(&ob, if x { "maxX" } else { "maxY" });
            let e = if x {
                if pos > num(&ob, "maxY") {
                    num(&ob, "maxY")
                } else {
                    num(&ob, "minY")
                }
            } else if pos > num(&ob, "maxX") {
                num(&ob, "maxX")
            } else {
                num(&ob, "minX")
            };
            dim_line(ctx, x, a, b, e, e, pos, &fmt(b - a)?, &dref("size", &sid, i))?;
        }
    }
    mc(ctx, "restore", &[])?;
    Ok(())
}

fn arrows(ctx: &JsValue, pa: (f64, f64), pb: (f64, f64)) -> R<()> {
    let l = Math::hypot(pb.0 - pa.0, pb.1 - pa.1);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    let (ux, uy) = ((pb.0 - pa.0) / l, (pb.1 - pa.1) / l);
    for (p, s) in [(pa, 1.0), (pb, -1.0)] {
        mc(ctx, "beginPath", &[])?;
        mc(ctx, "moveTo", &[p.0.into(), p.1.into()])?;
        mc(ctx, "lineTo", &[(p.0 + s * ux * 7.0 - uy * 3.0).into(), (p.1 + s * uy * 7.0 + ux * 3.0).into()])?;
        mc(ctx, "lineTo", &[(p.0 + s * ux * 7.0 + uy * 3.0).into(), (p.1 + s * uy * 7.0 - ux * 3.0).into()])?;
        mc(ctx, "closePath", &[])?;
        mc(ctx, "fill", &[])?;
    }
    Ok(())
}
fn dash(ctx: &JsValue, d: &[f64]) -> R<()> {
    let a: Array = d.iter().map(|v| JsValue::from(*v)).collect();
    mc(ctx, "setLineDash", &[a.into()]).map(|_| ())
}
fn seg(ctx: &JsValue, a: (f64, f64), b: (f64, f64)) -> R<()> {
    mc(ctx, "moveTo", &[a.0.into(), a.1.into()])?;
    mc(ctx, "lineTo", &[b.0.into(), b.1.into()]).map(|_| ())
}

/// Maßlinie entlang der Achse von a nach b (Welt), Hilfslinien von ea/eb (andere Achse) bis zur Linie bei pos
#[allow(clippy::too_many_arguments)]
fn dim_line(ctx: &JsValue, x: bool, a: f64, b: f64, ea: f64, eb: f64, pos: f64, text: &str, rf: &JsValue) -> R<()> {
    let p = |u: f64, v: f64| if x { to_screen(u, v) } else { to_screen(v, u) };
    let col = if same(&dim_sel_cur(), rf) { "#34d17b" } else { "#4dabf7" };
    set(ctx, "fillStyle", col);
    set(ctx, "strokeStyle", col);
    set(ctx, "lineWidth", 1);
    let pa = p(a, pos)?;
    let pb = p(b, pos)?;
    dash(ctx, &[3.0, 3.0])?;
    mc(ctx, "beginPath", &[])?;
    let xa = p(a, ea)?;
    let xb = p(b, eb)?;
    seg(ctx, xa, pa)?;
    seg(ctx, xb, pb)?;
    mc(ctx, "stroke", &[])?;
    dash(ctx, &[])?;
    mc(ctx, "beginPath", &[])?;
    seg(ctx, pa, pb)?;
    mc(ctx, "stroke", &[])?;
    arrows(ctx, pa, pb)?;
    label(ctx, text, (pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0, rf)
}

/// Maßlinie parallel zur Strecke a–b, im Abstand off (Welt-Pixel, zur Links-Normalen von a nach b)
fn aligned_dim(ctx: &JsValue, a: &JsValue, b: &JsValue, off: f64, rf: &JsValue) -> R<()> {
    let (axx, ayy, bx, by) = (num(a, "x"), num(a, "y"), num(b, "x"), num(b, "y"));
    let l = Math::hypot(bx - axx, by - ayy);
    if l < 1e-9 {
        return Ok(());
    }
    let (nx, ny) = (-(by - ayy) / l, (bx - axx) / l);
    let sa = to_screen(axx, ayy)?;
    let sb = to_screen(bx, by)?;
    let pa = to_screen(axx + nx * off, ayy + ny * off)?;
    let pb = to_screen(bx + nx * off, by + ny * off)?;
    let col = if same(&dim_sel_cur(), rf) { "#34d17b" } else { "#4dabf7" };
    set(ctx, "fillStyle", col);
    set(ctx, "strokeStyle", col);
    set(ctx, "lineWidth", 1);
    dash(ctx, &[3.0, 3.0])?;
    mc(ctx, "beginPath", &[])?;
    seg(ctx, sa, pa)?;
    seg(ctx, sb, pb)?;
    mc(ctx, "stroke", &[])?;
    dash(ctx, &[])?;
    mc(ctx, "beginPath", &[])?;
    seg(ctx, pa, pb)?;
    mc(ctx, "stroke", &[])?;
    arrows(ctx, pa, pb)?;
    label(ctx, &fmt(l)?, (pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0, rf)
}

fn label(ctx: &JsValue, text: &str, x: f64, y: f64, rf: &JsValue) -> R<()> {
    let w = num(&mc(ctx, "measureText", &[text.into()])?, "width") + 8.0;
    let h = 16.0;
    let sel = same(&dim_sel_cur(), rf);
    set(ctx, "fillStyle", if sel { "#34d17b" } else { "#1b2a3a" });
    mc(ctx, "fillRect", &[(x - w / 2.0).into(), (y - h / 2.0).into(), w.into(), h.into()])?;
    set(ctx, "fillStyle", "#fff");
    mc(ctx, "fillText", &[text.into(), x.into(), (y + 0.5).into()])?;
    LABELS.with(|l| l.borrow_mut().push(Label { x: x - w / 2.0, y: y - h / 2.0, w, h, rf: rf.clone() }));
    Ok(())
}

fn delete_dim(rf: &JsValue) -> R<bool> {
    let s = shape_by_id(&get(rf, "shapeId"))?;
    if !s.is_truthy() {
        return Ok(false);
    }
    let kind = get(rf, "kind");
    let i = get(rf, "idx");
    for (k, field) in [("size", "dims"), ("line", "lineDims")] {
        if s_is(&kind, k) {
            let list = get(&s, field);
            if !list.is_null() && !list.is_undefined() {
                mc(&list, "splice", &[i, 1.into()])?;
            }
            return Ok(true);
        }
    }
    let cn = idx(&get(&s, "cons"), &i);
    if !cn.is_truthy() {
        return Ok(false);
    }
    // „mittig“ besteht aus zwei Bedingungen (x und y) – beide entfernen
    let list = arr(&get(&s, "cons"));
    let kept: Array = if get(&cn, "center").is_truthy() {
        let r = get(&cn, "ref");
        list.into_iter().filter(|q| !(get(q, "center").is_truthy() && get(q, "ref") == r)).collect()
    } else {
        list.into_iter().enumerate().filter(|(k, _)| JsValue::from(*k as f64) != i).map(|(_, q)| q).collect()
    };
    sv(&s, "cons", kept);
    Ok(true)
}

/// Wert einer Maßzahl (mm)
fn dim_value(rf: &JsValue) -> R<Option<f64>> {
    let s = shape_by_id(&get(rf, "shapeId"))?;
    if !s.is_truthy() {
        return Ok(None);
    }
    let kind = get(rf, "kind");
    let i = get(rf, "idx");
    if s_is(&kind, "line") {
        let d = idx(&get(&s, "lineDims"), &i);
        if !d.is_truthy() || !points_ok(&s, &d)? {
            return Ok(None);
        }
        let pts = get(&s, "points");
        let (a, b) = (idx(&pts, &get(&d, "i")), idx(&pts, &get(&d, "j")));
        return Ok(Some(Math::hypot(num(&b, "x") - num(&a, "x"), num(&b, "y") - num(&a, "y")) / mm()));
    }
    if s_is(&kind, "cons") {
        let cn = idx(&get(&s, "cons"), &i);
        return Ok(if cn.is_truthy() && !get(&cn, "center").is_truthy() { Some(num(&cn, "value").abs() / mm()) } else { None });
    }
    let d = idx(&get(&s, "dims"), &i);
    let b = bounds(&s)?;
    Ok(if d.is_truthy() && ok_b(&b) {
        Some(if s_is(&get(&d, "axis"), "x") { num(&b, "maxX") - num(&b, "minX") } else { num(&b, "maxY") - num(&b, "minY") } / mm())
    } else {
        None
    })
}

fn crossed(pts: &JsValue, closed: bool) -> R<bool> {
    let r = c("intersections", &[obj(&[("pts", pts.clone()), ("closed", closed.into())]), Array::new().into()])?;
    Ok(len(&r) > 0.0)
}

/// editMathNow(Auftrag, Prüfung) – die Prüfung läuft hier in Rust
fn edit_math(job: JsValue, check: impl Fn(&JsValue) -> R<bool> + 'static) -> R<JsValue> {
    let f = Closure::<dyn Fn(JsValue) -> Result<JsValue, JsValue>>::new(move |x: JsValue| check(&x).map(JsValue::from));
    c("editMathNow", &[job, f.as_ref().clone()])
}

/// Neuen Wert (mm) setzen: Abstand → abhängige Form verschieben, Größe → Form skalieren
fn set_dim_value(rf: &JsValue, v: f64) -> R<bool> {
    if !(v >= 0.0) {
        return Ok(false);
    }
    let s = shape_by_id(&get(rf, "shapeId"))?;
    if !s.is_truthy() {
        return Ok(false);
    }
    let kind = get(rf, "kind");
    let i = get(rf, "idx");
    if s_is(&kind, "line") {
        let d = idx(&get(&s, "lineDims"), &i);
        if !d.is_truthy() || !points_ok(&s, &d)? || v <= 0.0 {
            return Ok(false);
        }
        let cur = dim_value(rf)?.unwrap_or(f64::NAN);
        if (cur - v).abs() < 5e-4 {
            return Ok(false); // Wert nicht geändert (Feld rundet auf 3 Stellen)
        }
        let closed = get(&s, "closed").is_truthy();
        let crossed_before = crossed(&get(&s, "points"), closed)?;
        let before = c("pointsSummary", &[get(&s, "points")])?;
        let n_old = get(&get(&s, "points"), "length");
        let job = obj(&[
            ("op", "lineDimSet".into()),
            ("pts", before),
            ("closed", closed.into()),
            ("i", get(&d, "i")),
            ("j", get(&d, "j")),
            ("moves", get(&d, "moves")),
            ("length", (v * mm()).into()),
        ]);
        let pts = edit_math(job, move |x| Ok(c("okXY", &[x.clone()])?.is_truthy() && get(x, "length") == n_old))?;
        sv(&s, "points", pts);
        crate::edcmd::del(&s, "bez");
        c("updatePolylineBounds", &[s.clone()])?;
        let now = !crossed_before && crossed(&get(&s, "points"), closed)?;
        c("setCrossed", &[now.into()])?;
        return Ok(true);
    }
    if s_is(&kind, "cons") {
        let cn = idx(&get(&s, "cons"), &i);
        if !cn.is_truthy() || get(&cn, "center").is_truthy() {
            return Ok(false);
        }
        let val = get(&cn, "value");
        let base = if val.is_truthy() { jnum(&val) } else { 1.0 };
        sv(&cn, "value", Math::sign(base) * v * mm()); // Richtung bleibt
        sv(&cn, "force", true);
        solve_constraints()?;
        return Ok(true);
    }
    let d = idx(&get(&s, "dims"), &i);
    let b = bounds(&s)?;
    if !d.is_truthy() || !ok_b(&b) {
        return Ok(false);
    }
    let x = s_is(&get(&d, "axis"), "x");
    let cur = if x { num(&b, "maxX") - num(&b, "minX") } else { num(&b, "maxY") - num(&b, "minY") };
    if cur < 1e-6 || v <= 0.0 {
        return Ok(false);
    }
    let f = (v * mm()) / cur;
    // Kreise bleiben rund, sonst nur in Maß-Richtung; fest bleibt die linke/untere Kante
    let (fx, fy) = if s_is(&get(&s, "type"), "circle") {
        (f, f)
    } else {
        (if x { f } else { 1.0 }, if !x && s_is(&get(&d, "axis"), "y") { f } else { 1.0 })
    };
    c("scaleShape", &[s, get(&b, "minX"), get(&b, "minY"), fx.into(), fy.into()])?;
    Ok(true)
}

// ------------------------------------------------------------------ Werkzeug „Linie bemaßen“

fn why(w: &str) -> JsValue {
    obj(&[("why", w.into())])
}

/// Was träfe ein Klick? Nur gerade Stücke: Kurven mit Griffen, Texte und Bilder haben keine sinnvolle Einzelstrecke
fn line_dim_pick(s: &JsValue, at: &JsValue) -> R<JsValue> {
    let ty = get(s, "type");
    if s_is(&ty, "image") {
        return Ok(why("image"));
    }
    if get(s, "textData").is_truthy() {
        return Ok(why("text"));
    }
    if get(s, "bez").is_truthy() || s_is(&ty, "arc") {
        return Ok(why("curve"));
    }
    let p = idx(&c("shapeToPaths", &[s.clone()])?, &0.into());
    if !p.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let pts = get(&p, "pts");
    let sg = c("pickSegment", &[pts.clone(), get(&p, "closed"), at.clone()])?;
    if !sg.is_truthy() {
        return Ok(JsValue::NULL);
    }
    Ok(obj(&[
        ("seg", sg.clone()),
        ("a", idx(&pts, &get(&sg, "i"))),
        ("b", idx(&pts, &get(&sg, "j"))),
        ("moved", idx(&pts, &get(&sg, "moves"))),
    ]))
}

fn is_int(v: &JsValue) -> bool {
    js_sys::Number::is_integer(v)
}

/// Maß an der Linie anlegen (oder das vorhandene nehmen). Liefert die Maßzahl zum Bearbeiten
fn add_line_dim(s: &JsValue, at: &JsValue, off_px: f64) -> R<JsValue> {
    let ty = get(s, "type");
    if s_is(&ty, "line") || s_is(&ty, "rect") {
        c("convertToPolyline", &[s.clone()])?;
    }
    if !s_is(&get(s, "type"), "polyline") {
        return Ok(JsValue::NULL);
    }
    let closed = get(s, "closed").is_truthy();
    let job = obj(&[
        ("op", "lineDimPick".into()),
        ("pts", c("pointsSummary", &[get(s, "points")])?),
        ("closed", closed.into()),
        ("at", obj(&[("x", get(at, "x")), ("y", get(at, "y"))])),
    ]);
    let picked = edit_math(job, |x| {
        if !x.is_truthy() {
            return Ok(false);
        }
        let sg = get(x, "seg");
        Ok(sg.is_null() || (is_int(&get(&sg, "i")) && is_int(&get(&sg, "j")) && is_int(&get(&sg, "moves"))))
    })?;
    let sg = get(&picked, "seg");
    if !sg.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let mut kept = vec![];
    for d in arr(&get(s, "lineDims")) {
        if points_ok(s, &d)? {
            kept.push(d);
        }
    }
    let list: Array = kept.iter().collect();
    sv(s, "lineDims", list.clone());
    let sid = get(s, "id");
    for (k, d) in kept.iter().enumerate() {
        if get(d, "i") == get(&sg, "i") && get(d, "j") == get(&sg, "j") {
            sv(d, "moves", get(&sg, "moves"));
            return Ok(dref("line", &sid, k));
        }
    }
    let side = jnum(&c("dimSide", &[get(s, "points"), closed.into()])?);
    list.push(&obj(&[
        ("i", get(&sg, "i")),
        ("j", get(&sg, "j")),
        ("moves", get(&sg, "moves")),
        ("n", get(&get(s, "points"), "length")),
        ("off", (side * off_px).into()),
    ]));
    Ok(dref("line", &sid, kept.len()))
}

// ------------------------------------------------------------------ Werkzeug „Bemaßung“

fn dim_cancel() {
    let t = dim_tool();
    sv(&t, "a", JsValue::NULL);
    sv(&t, "b", JsValue::NULL);
}

/// Ausrichtung beim Platzieren: Maus eher seitlich der beiden Punkte → senkrechtes Maß. (x?, pos)
fn placement() -> Option<(bool, f64)> {
    let t = dim_tool();
    let (a, b, m) = (get(&t, "a"), get(&t, "b"), get(&t, "mouse"));
    if !a.is_truthy() || !b.is_truthy() {
        return None;
    }
    let (p, q) = (get(&a, "pt"), get(&b, "pt"));
    let (px, py, qx, qy, mx, my) = (num(&p, "x"), num(&p, "y"), num(&q, "x"), num(&q, "y"), num(&m, "x"), num(&m, "y"));
    let out_y = my > Math::max(py, qy) || my < Math::min(py, qy);
    let out_x = mx > Math::max(px, qx) || mx < Math::min(px, qx);
    let x = if out_y && !out_x {
        true
    } else if out_x && !out_y {
        false
    } else {
        (qx - px).abs() >= (qy - py).abs()
    };
    Some((x, if x { my } else { mx }))
}

/// Form für die Bemaßung: Kontur unter der Maus, sonst die kleinste geschlossene Form, in der der Punkt liegt
fn pick_for_dim(p: &JsValue, hit: &JsValue) -> R<JsValue> {
    if hit.is_truthy() {
        return Ok(hit.clone());
    }
    let mut best = JsValue::NULL;
    let mut ba = f64::INFINITY;
    for s in arr(&shapes()?) {
        let path = arr(&c("shapeToPaths", &[s.clone()])?)
            .into_iter()
            .find(|q| get(q, "closed").is_truthy() && len(&get(q, "pts")) >= 3.0);
        let Some(path) = path else { continue };
        let pts = get(&path, "pts");
        if !c("pointInPath", &[get(p, "x"), get(p, "y"), pts.clone()])?.is_truthy() {
            continue;
        }
        let a = jnum(&c("pathArea", &[pts])?).abs();
        if a < ba {
            ba = a;
            best = s;
        }
    }
    Ok(best)
}

/// Klick im Bemaßungs-Werkzeug; hit = Form unter der Maus. true, wenn ein Maß angelegt wurde
fn dim_click(world: &JsValue, hit0: &JsValue) -> R<bool> {
    let t = dim_tool();
    let hit = if get(&t, "a").is_truthy() && get(&t, "b").is_truthy() { hit0.clone() } else { pick_for_dim(world, hit0)? };
    if !get(&t, "a").is_truthy() {
        if !hit.is_truthy() {
            return Ok(false);
        }
        let k = nearest_anchor(&hit, world)?;
        if k.is_truthy() {
            sv(&t, "a", obj(&[("s", hit), ("k", k.clone()), ("pt", get(&k, "pt"))]));
        }
        return Ok(false);
    }
    if !get(&t, "b").is_truthy() {
        if !hit.is_truthy() {
            return Ok(false);
        }
        let k = nearest_anchor(&hit, world)?;
        if !k.is_truthy() {
            return Ok(false);
        }
        let bb = obj(&[("s", hit.clone()), ("k", k.clone()), ("pt", get(&k, "pt"))]);
        sv(&t, "b", bb.clone());
        // dieselbe Form: Größenmaß – Ecken als Endpunkte, damit die Vorschau Breite/Höhe zeigt
        let a = get(&t, "a");
        if hit == get(&a, "s") {
            let b = bounds(&hit)?;
            sv(&a, "pt", pt(num(&b, "minX"), num(&b, "minY")));
            sv(&bb, "pt", pt(num(&b, "maxX"), num(&b, "maxY")));
        }
        return Ok(false);
    }
    let pl = placement();
    let (a, b) = (get(&t, "a"), get(&t, "b"));
    dim_cancel();
    let Some((x, pos)) = pl else { return Ok(false) };
    if !a.is_truthy() || !b.is_truthy() {
        return Ok(false);
    }
    let axis = JsValue::from(if x { "x" } else { "y" });
    let (as_, bs) = (get(&a, "s"), get(&b, "s"));
    if as_ == bs {
        add_size(&as_, &axis, &pos.into());
    } else {
        add_distance(&as_, &get(&a, "k"), &bs, &get(&b, "k"), &axis, &pos.into())?;
    }
    Ok(true)
}

/// Vorschau beim Anlegen
fn draw_dim_preview(ctx: &JsValue) -> R<()> {
    let t = dim_tool();
    let (a, b) = (get(&t, "a"), get(&t, "b"));
    if !a.is_truthy() {
        return Ok(());
    }
    mc(ctx, "save", &[])?;
    set(ctx, "fillStyle", "#4dabf7");
    for p in [get(&a, "pt"), if b.is_truthy() { get(&b, "pt") } else { JsValue::UNDEFINED }] {
        if p.is_truthy() {
            let q = to_screen(num(&p, "x"), num(&p, "y"))?;
            mc(ctx, "beginPath", &[])?;
            mc(ctx, "arc", &[q.0.into(), q.1.into(), 4.into(), 0.into(), (std::f64::consts::PI * 2.0).into()])?;
            mc(ctx, "fill", &[])?;
        }
    }
    if let (Some((x, pos)), true) = (placement(), b.is_truthy()) {
        set(ctx, "strokeStyle", "#4dabf7");
        dash(ctx, &[4.0, 3.0])?;
        let p = |u: f64, v: f64| if x { to_screen(u, v) } else { to_screen(v, u) };
        let (ap, bp) = (get(&a, "pt"), get(&b, "pt"));
        let k = if x { "x" } else { "y" };
        let (ua, ub) = (num(&ap, k), num(&bp, k));
        let pa = p(ua, pos)?;
        let pb = p(ub, pos)?;
        mc(ctx, "beginPath", &[])?;
        seg(ctx, pa, pb)?;
        mc(ctx, "stroke", &[])?;
        dash(ctx, &[])?;
        set(ctx, "font", "600 11px system-ui");
        set(ctx, "textAlign", "center");
        let text = format!("{} {}", fmt((ub - ua).abs())?, jstr(&c("unitName", &[])?));
        mc(ctx, "fillText", &[text.into(), ((pa.0 + pb.0) / 2.0).into(), ((pa.1 + pb.1) / 2.0 - 8.0).into()])?;
    }
    mc(ctx, "restore", &[])?;
    Ok(())
}

/// kleines Eingabefeld über der Maßzahl; done() danach (neu zeichnen, Verlauf)
fn edit_dim_value(rf: JsValue, canvas: &JsValue, done: JsValue) -> R<()> {
    let Some(v) = dim_value(&rf)? else { return Ok(()) };
    let lab = LABELS.with(|l| l.borrow().iter().find(|x| same(&x.rf, &rf)).map(|x| (x.x, x.y, x.w)));
    let r = mc(canvas, "getBoundingClientRect", &[])?;
    let k = num(&r, "width") / num(canvas, "width");
    let d = crate::edcmd::doc();
    let old = mc(&d, "getElementById", &["dim-edit".into()])?;
    if old.is_truthy() {
        mc(&old, "remove", &[])?;
    }
    let inp = mc(&d, "createElement", &["input".into()])?;
    sv(&inp, "id", "dim-edit");
    sv(&inp, "type", "number");
    sv(&inp, "step", "0.1");
    sv(&inp, "min", "0");
    mc(&inp, "setAttribute", &["data-unit".into(), "mm".into()])?; // Länge: bei Zoll wird in Zoll getippt, gelesen wird weiter mm
    let fx = crate::fixw::fixed(v, 3);
    sv(&inp, "value", js_str(jnum(&fx.into())));
    sv(&inp, "className", "dim-edit");
    let style = get(&inp, "style");
    let (lx, ly) = match lab {
        Some((x, y, w)) => (x + w / 2.0, y),
        None => (0.0, 0.0),
    };
    sv(&style, "left", format!("{}px", js_str(num(&r, "left") + lx * k - 45.0)));
    sv(&style, "top", format!("{}px", js_str(num(&r, "top") + ly * k - 4.0)));
    mc(&get(&d, "body"), "appendChild", &[inp.clone()])?;
    mc(&inp, "focus", &[])?;
    mc(&inp, "select", &[])?;
    let finished = Rc::new(Cell::new(false));
    let finish = {
        let inp = inp.clone();
        Rc::new(move |ok: bool| {
            if finished.get() {
                return;
            }
            finished.set(true);
            let text = jstr(&get(&inp, "value")).replacen(',', ".", 1);
            let val = js_sys::parse_float(&text);
            let _ = mc(&inp, "remove", &[]);
            let run = || -> R<()> {
                if ok && val.is_finite() {
                    set_dim_value(&rf, val)?;
                }
                fcall(&done, &JsValue::NULL, &[], "done").map(|_| ())
            };
            if let Err(e) = run() {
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
    let blur = Closure::<dyn FnMut(JsValue)>::new(move |_| f2c(true));
    mc(&inp, "addEventListener", &["blur".into(), blur.as_ref().clone()])?;
    blur.forget();
    Ok(())
}

// ------------------------------------------------------------------ Schnittstelle für die Hülle (src/editor/dims.ts)

fn opt(v: Option<f64>) -> JsValue {
    v.map(JsValue::from).unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
pub fn dim_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn dim_solve() -> Result<bool, JsValue> {
    solve_constraints()
}
#[wasm_bindgen]
pub fn dim_nearest(s: JsValue, p: JsValue) -> Result<JsValue, JsValue> {
    nearest_anchor(&s, &p)
}
#[wasm_bindgen]
pub fn dim_add_distance(a: JsValue, ak: JsValue, b: JsValue, bk: JsValue, axis: JsValue, pos: JsValue) -> Result<(), JsValue> {
    add_distance(&a, &ak, &b, &bk, &axis, &pos)
}
#[wasm_bindgen]
pub fn dim_add_size(s: JsValue, axis: JsValue, pos: JsValue) {
    add_size(&s, &axis, &pos)
}
#[wasm_bindgen]
pub fn dim_center_on(rf: JsValue, others: JsValue) -> Result<f64, JsValue> {
    center_on(&rf, &others)
}
#[wasm_bindgen]
pub fn dim_label_at(sx: f64, sy: f64) -> JsValue {
    dim_at(sx, sy)
}
#[wasm_bindgen]
pub fn dim_draw(ctx: JsValue) -> Result<(), JsValue> {
    draw_dims(&ctx)
}
#[wasm_bindgen]
pub fn dim_delete(rf: JsValue) -> Result<bool, JsValue> {
    delete_dim(&rf)
}
#[wasm_bindgen]
pub fn dim_value_of(rf: JsValue) -> Result<JsValue, JsValue> {
    dim_value(&rf).map(opt)
}
#[wasm_bindgen]
pub fn dim_set_value(rf: JsValue, v: f64) -> Result<bool, JsValue> {
    set_dim_value(&rf, v)
}
#[wasm_bindgen]
pub fn dim_line_pick(s: JsValue, at: JsValue) -> Result<JsValue, JsValue> {
    line_dim_pick(&s, &at)
}
#[wasm_bindgen]
pub fn dim_add_line(s: JsValue, at: JsValue, off: f64) -> Result<JsValue, JsValue> {
    add_line_dim(&s, &at, off)
}
#[wasm_bindgen]
pub fn dim_cancel_tool() {
    dim_cancel()
}
#[wasm_bindgen]
pub fn dim_pick_for(p: JsValue, hit: JsValue) -> Result<JsValue, JsValue> {
    pick_for_dim(&p, &hit)
}
#[wasm_bindgen]
pub fn dim_click_at(world: JsValue, hit: JsValue) -> Result<bool, JsValue> {
    dim_click(&world, &hit)
}
#[wasm_bindgen]
pub fn dim_preview(ctx: JsValue) -> Result<(), JsValue> {
    draw_dim_preview(&ctx)
}
#[wasm_bindgen]
pub fn dim_edit_value(rf: JsValue, canvas: JsValue, done: JsValue) -> Result<(), JsValue> {
    edit_dim_value(rf, &canvas, done)
}
