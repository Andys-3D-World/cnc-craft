//! WERKZEUGE „ECKE“ UND „VERLÄNGERN“ IN RUST – vorher der Maus-Teil in src/editor/cornerTool.ts.
//!
//!  Ecke        Klick auf eine Ecke: nur diese wird verrundet (oder gefast). Radius und Fase in der Werkzeugleiste.
//!              Vorher zeigt Gelb, wie die Ecke wird.
//!  Verlängern  Klick nahe am Ende einer offenen Linie: das Ende läuft geradeaus bis zur nächsten Form (gelb gestrichelt).
//! Gerechnet wird wie bisher in snapgeom.rs (über cornerOps.ts bzw. snap_check); jeder Klick ist ein Rückgängig-Schritt.
use crate::edcmd::jnum;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

const CORNER_PX: f64 = 14.0;
/// so weit sucht „Verlängern“ (Welt-Pixel)
const MAX_REACH: f64 = 1e6;

fn del(o: &JsValue, k: &str) {
    let _ = Reflect::delete_property(o.unchecked_ref::<js_sys::Object>(), &k.into());
}
/// nur x und y (Punkte der Formen können mehr tragen)
fn xy(pts: &JsValue) -> R<JsValue> {
    let out = Array::new();
    for q in items(pts)?.iter() {
        out.push(&obj(&[("x", pget(&q, "x")?), ("y", pget(&q, "y")?)]));
    }
    Ok(out.into())
}
fn world_xy(w: &JsValue) -> R<JsValue> {
    Ok(obj(&[("x", pget(w, "x")?), ("y", pget(w, "y")?)]))
}
fn opt(g: &G, k: &str) -> JsValue {
    get(&g.v("options"), k)
}
fn log_t(g: &G, k: &str, kv: &[(&str, JsValue)]) -> R<()> {
    let s = if kv.is_empty() { g.t(k)? } else { g.tw(k, kv)? };
    g.c("toolLog", &[s]).map(|_| ())
}
fn hover(g: &G) -> JsValue {
    g.v("cornerHover")
}
/// `app().shapes = [...app().shapes]` – neu zeichnen und Rückgängig merken
fn touch(g: &G) -> R<()> {
    let st = g.c("app", &[])?;
    set(&st, "shapes", Array::from(&pget(&st, "shapes")?));
    Ok(())
}

/// Punkte einer Form als Polylinie (Rechteck: seine Ecken), None = keine Ecken (Kreis, Bogen, Text, Bild)
fn corner_points(g: &G, s: &JsValue) -> R<Option<(JsValue, bool)>> {
    let ty = get(s, "type");
    if ty == JsValue::from("polyline") {
        let pts = get(s, "points");
        let n = if pts.is_null() || pts.is_undefined() { JsValue::UNDEFINED } else { pget(&pts, "length")? };
        if jnum(&n) >= 3.0 {
            return Ok(Some((pts, get(s, "closed").is_truthy())));
        }
    }
    if ty == JsValue::from("rect") {
        let (x, y, w, h) = (jnum(&pget(s, "x")?), jnum(&pget(s, "y")?), jnum(&pget(s, "w")?), jnum(&pget(s, "h")?));
        return Ok(Some((g.c("makeRectPoints", &[x.into(), y.into(), (x + w).into(), (y + h).into()])?, true)));
    }
    Ok(None)
}

struct Pick {
    hit: JsValue,
    pts: JsValue,
    i: JsValue,
    res: JsValue,
}
/// Form unter der Maus mit Ecken (nicht Text, nicht Bild)
fn corner_shape(g: &G, world: &JsValue) -> R<Option<(JsValue, JsValue, bool)>> {
    let hit = g.c("hitTest", &[pget(world, "x")?, pget(world, "y")?, CORNER_PX.into()])?;
    if !hit.is_truthy() || get(&hit, "textData").is_truthy() || get(&hit, "type") == JsValue::from("image") {
        return Ok(None);
    }
    Ok(corner_points(g, &hit)?.map(|(pts, closed)| (hit, pts, closed)))
}
/// `{ i, res }` bzw. `{ i }` wie im Fenster gerechnet
fn corner_ts(g: &G, pts: &JsValue, closed: bool, world: &JsValue, tol: f64, r: f64, arc_tol: f64) -> R<JsValue> {
    let i = g.c("nearestCorner", &[pts.clone(), closed.into(), world.clone(), tol.into()])?;
    let res = if jnum(&i) < 0.0 {
        JsValue::NULL
    } else {
        g.c("filletCorner", &[pts.clone(), closed.into(), i.clone(), r.into(), opt(g, "cornerChamfer"), arc_tol.into()])?
    };
    Ok(if res.is_truthy() { obj(&[("i", i), ("res", res)]) } else { obj(&[("i", i)]) })
}
/// Ecke unter der Maus. Beim Klick: in der App rechnet Rust (snapgeom.rs, snap_check), sonst das Fenster
async fn pick_corner(g: &G, world: &JsValue) -> R<Option<Pick>> {
    let Some((hit, pts, closed)) = corner_shape(g, world)? else {
        return Ok(None);
    };
    let tol = jnum(&g.c("screenDist", &[CORNER_PX.into()])?);
    let r = jnum(&opt(g, "cornerSize")) * g.mm();
    let arc_tol = 0.01 * g.mm();
    let job = obj(&[(
        "job",
        obj(&[
            ("kind", "corner".into()),
            ("pts", xy(&pts)?),
            ("closed", closed.into()),
            ("at", world_xy(world)?),
            ("tol", tol.into()),
            ("r", r.into()),
            ("chamfer", opt(g, "cornerChamfer")),
            ("arcTol", arc_tol.into()),
        ]),
    )]);
    let (g2, pts2, w2) = (g.clone(), pts.clone(), world.clone());
    let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || corner_ts(&g2, &pts2, closed, &w2, tol, r, arc_tol)).into_js_value();
    let usable = Closure::<dyn Fn(JsValue) -> R<bool>>::new(|x: JsValue| {
        let i = if x.is_null() || x.is_undefined() { JsValue::UNDEFINED } else { get(&x, "i") };
        if !js_sys::Number::is_integer(&i) {
            return Ok(false);
        }
        let res = get(&x, "res");
        if !res.is_truthy() || get(&res, "error").is_truthy() {
            return Ok(true);
        }
        let pts = get(&res, "pts");
        if !Array::is_array(&pts) {
            return Ok(false);
        }
        for q in Array::from(&pts).iter() {
            if !js_sys::Number::is_finite(&pget(&q, "x")?) || !js_sys::Number::is_finite(&pget(&q, "y")?) {
                return Ok(false);
            }
        }
        Ok(true)
    })
    .into_js_value();
    let got = JsFuture::from(Promise::resolve(&g.c("readInRust", &["snap_check".into(), job, ts, obj(&[("usable", usable)])])?)).await?;
    let res = pget(&got, "res")?;
    if !res.is_truthy() {
        return Ok(None);
    }
    Ok(Some(Pick { hit, pts, i: pget(&got, "i")?, res }))
}
/// für das Darüberfahren: sofort, im Fenster
fn pick_corner_now(g: &G, world: &JsValue) -> R<Option<Pick>> {
    let Some((hit, pts, closed)) = corner_shape(g, world)? else {
        return Ok(None);
    };
    let tol = g.c("screenDist", &[CORNER_PX.into()])?;
    let i = g.c("nearestCorner", &[pts.clone(), closed.into(), world.clone(), tol])?;
    let res = if jnum(&i) < 0.0 {
        JsValue::NULL
    } else {
        let r = jnum(&opt(g, "cornerSize")) * g.mm();
        g.c("filletCorner", &[pts.clone(), closed.into(), i.clone(), r.into(), opt(g, "cornerChamfer"), (0.01 * g.mm()).into()])?
    };
    Ok(if res.is_truthy() { Some(Pick { hit, pts, i, res }) } else { None })
}

#[wasm_bindgen]
pub fn corner_move(host: JsValue, world: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let h = hover(&g);
    set(&h, "corner", JsValue::NULL);
    set(&h, "piece", JsValue::NULL);
    let Some(p) = pick_corner_now(&g, &world)? else {
        return Ok(());
    };
    set(&h, "corner", Reflect::get(&p.pts, &p.i)?);
    let piece = if pget(&p.res, "error")?.is_truthy() {
        JsValue::NULL
    } else {
        let a = pget(&p.res, "arc")?;
        if a.is_undefined() {
            JsValue::NULL
        } else {
            a
        }
    };
    set(&h, "piece", piece);
    Ok(())
}

/// true = es wurde etwas geändert
#[wasm_bindgen]
pub fn corner_click(host: JsValue, world: JsValue) -> Promise {
    future_to_promise(async move {
        let g = G(host);
        let Some(p) = pick_corner(&g, &world).await? else {
            log_t(&g, "corner.none", &[])?;
            return Ok(false.into());
        };
        let size = || -> R<JsValue> { g.c("fmtLenU", &[opt(&g, "cornerSize")]) };
        let err = pget(&p.res, "error")?;
        if err == JsValue::from("tooBig") {
            log_t(&g, "corner.tooBig", &[("r", size()?)])?;
            return Ok(false.into());
        }
        if err.is_truthy() {
            log_t(&g, "corner.straight", &[])?;
            return Ok(false.into());
        }
        let s = p.hit;
        if get(&s, "type") == JsValue::from("rect") {
            g.c("convertToPolyline", &[s.clone()])?;
        }
        set(&s, "points", pget(&p.res, "pts")?);
        del(&s, "bez"); // Kurven-Knoten passen nicht mehr zu den neuen Punkten
        del(&s, "tabPts"); // selbst gesetzte Stege hängen an der alten Kontur
        if get(&s, "tabMode") == JsValue::from("manual") {
            set(&s, "tabMode", "auto");
        }
        g.c("updatePolylineBounds", &[s])?;
        touch(&g)?;
        let h = hover(&g);
        set(&h, "corner", JsValue::NULL);
        set(&h, "piece", JsValue::NULL);
        let key = if opt(&g, "cornerChamfer").is_truthy() { "corner.chamfered" } else { "corner.rounded" };
        log_t(&g, key, &[("r", size()?)])?;
        Ok(true.into())
    })
}

// --------------------------------------------------------------------- Verlängern

enum End {
    /// keine Form unter der Maus
    Nothing,
    /// Form, die sich nicht verlängern lässt: Grund
    Not(&'static str),
    Line { hit: JsValue, pts: Array, end: &'static str, targets: Array },
}
/// das Ende unter der Maus und die möglichen Ziele (sofort, im Fenster)
fn pick_end(g: &G, world: &JsValue) -> R<End> {
    let hit = g.c("hitTest", &[pget(world, "x")?, pget(world, "y")?])?;
    if !hit.is_truthy() {
        return Ok(End::Nothing);
    }
    let ty = get(&hit, "type");
    let is_poly = ty == JsValue::from("polyline");
    let pts: Array = if ty == JsValue::from("line") {
        let (x, y) = (pget(&hit, "x")?, pget(&hit, "y")?);
        let (ex, ey) = (jnum(&x) + jnum(&pget(&hit, "w")?), jnum(&y) + jnum(&pget(&hit, "h")?));
        Array::of2(&obj(&[("x", x), ("y", y)]), &obj(&[("x", ex.into()), ("y", ey.into())]))
    } else {
        let p = get(&hit, "points");
        let n = if p.is_null() || p.is_undefined() { JsValue::UNDEFINED } else { pget(&p, "length")? };
        if is_poly && !get(&hit, "closed").is_truthy() && jnum(&n) >= 2.0 && !get(&hit, "bez").is_truthy() {
            p.unchecked_into()
        } else {
            return Ok(End::Not(if is_poly && get(&hit, "bez").is_truthy() { "curve" } else { "closed" }));
        }
    };
    let n = pts.length();
    let (wx, wy) = (jnum(&pget(world, "x")?), jnum(&pget(world, "y")?));
    let (a, b) = (pts.get(0), pts.get(n - 1));
    let da = Math::hypot(wx - jnum(&pget(&a, "x")?), wy - jnum(&pget(&a, "y")?));
    let db = Math::hypot(wx - jnum(&pget(&b, "x")?), wy - jnum(&pget(&b, "y")?));
    let end = if da <= db { "start" } else { "end" };
    let own = if end == "end" { n as f64 - 2.0 } else { 0.0 }; // das Stück am Ende selbst ist kein Ziel
    let st = g.c("app", &[])?;
    let near = g.c("primsNear", &[pget(&st, "shapes")?, world.clone(), f64::INFINITY.into(), JsValue::UNDEFINED, 4000.into()])?;
    let id = get(&hit, "id");
    let is_line = ty == JsValue::from("line");
    let targets = Array::new();
    for p in items(&near)?.iter() {
        let same = get(&p, "id") == id;
        if same && get(&p, "k") == JsValue::from("seg") && get(&p, "i") == JsValue::from(own) {
            continue;
        }
        if same && is_line {
            continue;
        }
        targets.push(&p);
    }
    Ok(End::Line { hit, pts, end, targets })
}
fn end_point(pts: &Array, end: &str) -> JsValue {
    if end == "end" {
        pts.get(pts.length() - 1)
    } else {
        pts.get(0)
    }
}

#[wasm_bindgen]
pub fn extend_move(host: JsValue, world: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let h = hover(&g);
    set(&h, "ext", JsValue::NULL);
    let End::Line { pts, end, targets, .. } = pick_end(&g, &world)? else {
        return Ok(());
    };
    let to = g.c("extendTo", &[pts.clone().into(), end.into(), targets.into(), MAX_REACH.into()])?;
    if !to.is_truthy() {
        return Ok(());
    }
    set(&h, "ext", obj(&[("a", end_point(&pts, end)), ("b", to)]));
    Ok(())
}

#[wasm_bindgen]
pub fn extend_click(host: JsValue, world: JsValue) -> Promise {
    future_to_promise(async move {
        let g = G(host);
        let (hit, pts, end, targets) = match pick_end(&g, &world)? {
            End::Nothing => return Ok(false.into()),
            End::Not(why) => {
                log_t(&g, if why == "curve" { "extend.curve" } else { "extend.closed" }, &[])?;
                return Ok(false.into());
            }
            End::Line { hit, pts, end, targets } => (hit, pts, end, targets),
        };
        // in der App rechnet Rust das Ziel (snapgeom.rs, snap_check), nicht bei riesigen Zeichnungen; sonst das Fenster
        let (g2, p2, t2) = (g.clone(), pts.clone(), targets.clone());
        let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || {
            let q = g2.c("extendTo", &[p2.clone().into(), end.into(), t2.clone().into(), MAX_REACH.into()])?;
            Ok(if q.is_truthy() { obj(&[("x", pget(&q, "x")?), ("y", pget(&q, "y")?)]) } else { JsValue::NULL })
        })
        .into_js_value();
        let to = if targets.length() <= 20000 {
            let prim: Function = g.v("primXY").unchecked_into();
            let tl: Array = targets.iter().map(|t| prim.call1(&JsValue::NULL, &t).unwrap_or(JsValue::UNDEFINED)).collect();
            let job = obj(&[(
                "job",
                obj(&[("kind", "extend".into()), ("pts", xy(&pts)?), ("end", end.into()), ("targets", tl.into()), ("maxLen", MAX_REACH.into())]),
            )]);
            let usable = Closure::<dyn Fn(JsValue) -> R<bool>>::new(|q: JsValue| {
                if q.is_null() {
                    return Ok(true);
                }
                Ok(js_sys::Number::is_finite(&pget(&q, "x")?) && js_sys::Number::is_finite(&pget(&q, "y")?))
            })
            .into_js_value();
            JsFuture::from(Promise::resolve(&g.c("readInRust", &["snap_check".into(), job, ts, obj(&[("usable", usable)])])?)).await?
        } else {
            fcall(&ts, &JsValue::NULL, &[], "ts")?
        };
        if !to.is_truthy() {
            log_t(&g, "extend.nothing", &[])?;
            return Ok(false.into());
        }
        let old = end_point(&pts, end);
        let (tx, ty) = (pget(&to, "x")?, pget(&to, "y")?);
        if get(&hit, "type") == JsValue::from("line") {
            if end == "start" {
                let ex = jnum(&pget(&hit, "x")?) + jnum(&pget(&hit, "w")?);
                let ey = jnum(&pget(&hit, "y")?) + jnum(&pget(&hit, "h")?);
                set(&hit, "x", tx.clone());
                set(&hit, "y", ty.clone());
                set(&hit, "w", ex - jnum(&tx));
                set(&hit, "h", ey - jnum(&ty));
            } else {
                set(&hit, "w", jnum(&tx) - jnum(&pget(&hit, "x")?));
                set(&hit, "h", jnum(&ty) - jnum(&pget(&hit, "y")?));
            }
        } else {
            let np = Array::from(&pget(&hit, "points")?);
            let k = if end == "end" { np.length() - 1 } else { 0 };
            np.set(k, spread_with(&to, &[]));
            set(&hit, "points", np);
            del(&hit, "tabPts");
            g.c("updatePolylineBounds", &[hit.clone()])?;
        }
        touch(&g)?;
        set(&hover(&g), "ext", JsValue::NULL);
        let d = Math::hypot(jnum(&tx) - jnum(&pget(&old, "x")?), jnum(&ty) - jnum(&pget(&old, "y")?)) / g.mm();
        log_t(&g, "extend.done", &[("d", g.c("fmtLenU", &[d.into()])?)])?;
        Ok(true.into())
    })
}
