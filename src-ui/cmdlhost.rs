//! BRÜCKE DER BEFEHLSZEILE IN RUST – vorher initCmdLine/stretch in src/editor/cmdLine.ts.
//!
//! Die Zeile selbst ist cmdl.rs. Hier entsteht ihr `host`: was die Zeichenwerkzeuge (tools.ts) und die Formen der
//! Zeichnung angeht – Werkzeug wechseln, Punkte setzen, Fangen per Klick, Kreis, Verschieben/Kopieren, Skalieren,
//! Drehen und Strecken. Linienzüge beim Strecken rechnet pathops.rs (op "stretch").
use crate::edcmd::jnum;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Object, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type F3 = dyn Fn(JsValue, JsValue, JsValue) -> R<JsValue>;

fn f3(f: impl Fn(JsValue, JsValue, JsValue) -> R<JsValue> + 'static) -> JsValue {
    Closure::<F3>::new(f).into_js_value()
}
fn has(o: &JsValue, k: &str) -> bool {
    Reflect::has(o, &k.into()).unwrap_or(false)
}
fn or_null(v: JsValue) -> JsValue {
    if v.is_undefined() { JsValue::NULL } else { v }
}
fn xy(p: &JsValue) -> R<(JsValue, JsValue)> {
    Ok((pget(p, "x")?, pget(p, "y")?))
}

/// `inBox(p, box)`
fn in_box(g: &G, p: &JsValue, b: &JsValue) -> R<bool> {
    Ok(g.c("inBox", &[p.clone(), b.clone()])?.is_truthy())
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
fn add(o: &JsValue, k: &str, d: f64) -> R<()> {
    set(o, k, jnum(&pget(o, k)?) + d);
    Ok(())
}

/// Strecken: alle Punkte im Rechteck wandern um (dx, dy); Kreise, Texte, Bilder nur ganz, wenn ihre Mitte drin liegt.
/// Antwort: Anzahl der geänderten Formen – sofort oder (wenn Linienzüge dabei sind, die Rust rechnet) als Promise
fn stretch(g: &G, bx: &JsValue, dx: f64, dy: f64) -> R<JsValue> {
    let mut n = 0.0;
    let polys = Array::new();
    let st = g.c("app", &[])?;
    for s in items(&pget(&st, "shapes")?)?.iter() {
        let ty = || get(&s, "type").as_string().unwrap_or_default();
        if ty() == "rect" {
            let (x, y, w, h) = (jnum(&get(&s, "x")), jnum(&get(&s, "y")), jnum(&get(&s, "w")), jnum(&get(&s, "h")));
            let c = g.c("makeRectPoints", &[x.into(), y.into(), (x + w).into(), (y + h).into()])?;
            let mut any = false;
            for p in items(&c)?.iter() {
                if in_box(g, &p, bx)? {
                    any = true;
                    break;
                }
            }
            if !any {
                continue;
            }
            g.c("convertToPolyline", &[s.clone()])?;
        }
        if ty() == "polyline" && get(&get(&s, "bez"), "length").is_truthy() {
            // Kurven: Knoten (mit ihren Griffen) verschieben, dann neu glätten
            let mut hit = false;
            for k in items(&pget(&s, "bez")?)?.iter() {
                if in_box(g, &k, bx)? {
                    hit = true;
                    add(&k, "x", dx)?;
                    add(&k, "y", dy)?;
                    for h in ["hi", "ho"] {
                        let v = get(&k, h);
                        if v.is_truthy() {
                            set(&k, h, pt(jnum(&pget(&v, "x")?) + dx, jnum(&pget(&v, "y")?) + dy));
                        }
                    }
                }
            }
            if hit {
                g.c("syncPoints", &[s.clone()])?;
                Reflect::delete_property(s.unchecked_ref::<Object>(), &"tabPts".into())?;
                n += 1.0;
            }
            continue;
        }
        if ty() == "polyline" {
            polys.push(&s); // die Punkte rechnet unten Rust (oder stretchPoints)
            continue;
        }
        if ty() == "line" || ty() == "arc" {
            let num = |k: &str| jnum(&get(&s, k));
            let a = pt(num("x"), num("y"));
            let b = pt(num("x") + num("w"), num("y") + num("h"));
            let (in_a, in_b) = (in_box(g, &a, bx)?, in_box(g, &b, bx)?);
            let in_m = ty() == "arc" && in_box(g, &obj(&[("x", get(&s, "midX")), ("y", get(&s, "midY"))]), bx)?;
            if !in_a && !in_b && !in_m {
                continue;
            }
            if in_a {
                add(&s, "x", dx)?;
                add(&s, "y", dy)?;
                add(&s, "w", -dx)?;
                add(&s, "h", -dy)?;
            }
            if in_b {
                add(&s, "w", dx)?;
                add(&s, "h", dy)?;
            }
            if in_m {
                add(&s, "midX", dx)?;
                add(&s, "midY", dy)?;
            }
            n += 1.0;
            continue;
        }
        let b = g.c("shapeBounds", &[s.clone()])?;
        if b.is_truthy() {
            let num = |k: &str| jnum(&get(&b, k));
            let c = pt((num("minX") + num("maxX")) / 2.0, (num("minY") + num("maxY")) / 2.0);
            if in_box(g, &c, bx)? {
                g.c("translateShape", &[s.clone(), dx.into(), dy.into()])?;
                n += 1.0;
            }
        }
    }
    let done = |g: &G, n: f64| -> R<JsValue> {
        let st = g.c("app", &[])?;
        let copy: Array = items(&pget(&st, "shapes")?)?.iter().collect();
        set(&st, "shapes", copy);
        Ok(n.into())
    };
    if polys.length() == 0 {
        return done(g, n);
    }
    // Linienzüge: in der App rechnet Rust die neuen Punkte (pathops.rs, op "stretch"; null = nichts im Rechteck)
    let list: Array = polys.iter().map(|s| g.c("rustPts", &[get(&s, "points")])).collect::<R<Vec<_>>>()?.into_iter().collect();
    let job = obj(&[("op", "stretch".into()), ("list", list.into()), ("box", bx.clone()), ("dx", dx.into()), ("dy", dy.into())]);
    let (gf, pf, bf) = (g.clone(), polys.clone(), bx.clone());
    let fallback = Closure::<dyn Fn() -> R<JsValue>>::new(move || {
        let out = Array::new();
        for s in pf.iter() {
            let r = gf.c("stretchPoints", &[get(&s, "points"), bf.clone(), dx.into(), dy.into()])?;
            out.push(&if r.is_truthy() { gf.c("rustPts", &[r])? } else { JsValue::NULL });
        }
        Ok(out.into())
    })
    .into_js_value();
    let count = polys.length();
    let usable = Closure::<dyn Fn(JsValue) -> bool>::new(move |r: JsValue| {
        Array::is_array(&r)
            && Array::from(&r).length() == count
            && Array::from(&r).iter().all(|q| {
                q.is_null()
                    || (Array::is_array(&q)
                        && Array::from(&q).iter().all(|c| {
                            get(&c, "x").as_f64().is_some_and(f64::is_finite) && get(&c, "y").as_f64().is_some_and(f64::is_finite)
                        }))
            })
    })
    .into_js_value();
    let p = g.c("readInRust", &["path_op_check".into(), obj(&[("job", job)]), fallback, obj(&[("usable", usable)])])?;
    let g = g.clone();
    Ok(future_to_promise(async move {
        let res = JsFuture::from(Promise::resolve(&p)).await?;
        for (k, s) in polys.iter().enumerate() {
            let r = Reflect::get(&res, &(k as u32).into())?;
            if r.is_truthy() {
                set(&s, "points", r);
                Reflect::delete_property(s.unchecked_ref::<Object>(), &"tabPts".into())?;
                g.c("updatePolylineBounds", &[s.clone()])?;
                n += 1.0;
            }
        }
        done(&g, n)
    })
    .into())
}

/// Strecken für sich (auch für den Vergleichstest): `raw` wie bei cmdl_setup
#[wasm_bindgen]
pub fn cmdl_stretch(raw: JsValue, bx: JsValue, dx: f64, dy: f64) -> Result<JsValue, JsValue> {
    stretch(&G(raw), &bx, dx, dy)
}

/// Die Befehlszeile einrichten: `raw` bringt die Teile von tools.ts, der Auswahl und der Formen mit
#[wasm_bindgen]
pub fn cmdl_setup(raw: JsValue) -> Result<(), JsValue> {
    let g = G(raw);
    let live = g.v("live");
    let pick = g.v("pick");
    let options = g.v("options");
    let sel = |g: &G| -> R<Array> { items(&g.c("selectedShapes", &[])?) };

    let host = Object::new();
    let put = |k: &str, v: JsValue| set(&host, k, v);
    put("t", g.v("t"));
    put("redraw", g.v("redraw"));
    put("fmtLenU", g.v("fmtLenU"));
    let gg = g.clone();
    put("tool", f3(move |_, _, _| gg.c("currentTool", &[])));
    let gg = g.clone();
    put("base", f3(move |_, _, _| Ok(or_null(gg.c("drawingBase", &[])?))));
    let l = live.clone();
    put("liveN", f3(move |_, _, _| pget(&pget(&l, "points")?, "length")));
    let l = live.clone();
    put(
        "world",
        f3(move |_, _, _| {
            let (x, y) = xy(&pget(&l, "world")?)?;
            Ok(obj(&[("x", x), ("y", y)]))
        }),
    );
    let l = live.clone();
    put(
        "linePop",
        f3(move |_, _, _| {
            let pts = pget(&l, "points")?;
            if jnum(&pget(&pts, "length")?) != 0.0 {
                mc(&pts, "pop", &[])?;
            }
            if jnum(&pget(&pts, "length")?) == 0.0 {
                set(&l, "label", "");
            }
            Ok(JsValue::UNDEFINED)
        }),
    );
    let gg = g.clone();
    put("setTool", f3(move |n, _, _| gg.c("setTool", &[n])));
    let gg = g.clone();
    put("cancel", f3(move |_, _, _| gg.c("cancelCurrent", &[])));
    let gg = g.clone();
    put("finishLine", f3(move |c, _, _| gg.c("finishLine", &[c])));
    let gg = g.clone();
    put("place", f3(move |x, y, _| gg.c("placePoint", &[obj(&[("x", x), ("y", y)])])));
    let pk = pick.clone();
    put(
        "pick",
        f3(move |o, _, _| {
            if has(&o, "hook") {
                let f = get(&o, "hook");
                let v = if f.is_truthy() {
                    let f: Function = f.unchecked_into();
                    Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |p: JsValue| {
                        let (x, y) = xy(&p)?;
                        f.call2(&JsValue::UNDEFINED, &x, &y)
                    })
                    .into_js_value()
                } else {
                    JsValue::NULL
                };
                set(&pk, "hook", v);
            }
            if has(&o, "from") {
                set(&pk, "from", or_null(get(&o, "from")));
            }
            if has(&o, "move") {
                let f = get(&o, "move");
                let v = if f.is_truthy() {
                    let f: Function = f.unchecked_into();
                    let pk2 = pk.clone();
                    Closure::<dyn Fn(JsValue) -> R<()>>::new(move |q: JsValue| {
                        let (x, y) = xy(&q)?;
                        set(&pk2, "lines", f.call2(&JsValue::UNDEFINED, &x, &y)?);
                        Ok(())
                    })
                    .into_js_value()
                } else {
                    JsValue::NULL
                };
                set(&pk, "move", v);
            }
            if has(&o, "lines") {
                set(&pk, "lines", or_null(get(&o, "lines")));
            }
            Ok(JsValue::UNDEFINED)
        }),
    );
    let gg = g.clone();
    put("selN", f3(move |_, _, _| Ok(sel(&gg)?.length().into())));
    let gg = g.clone();
    put("inch", f3(move |_, _, _| gg.c("isInch", &[])));
    let o = options.clone();
    put("opt", f3(move |k, _, _| Ok(Reflect::get(&o, &k)?)));
    let (o, gg) = (options.clone(), g.clone());
    put(
        "setOpt",
        f3(move |k, v, _| {
            Reflect::set(&o, &k, &v)?;
            gg.c("saveOptions", &[])
        }),
    );
    let gg = g.clone();
    put(
        "command",
        f3(move |name, _, _| {
            let cmds = gg.v("commands");
            let f = Reflect::get(&cmds, &name)?;
            if f.is_null() || f.is_undefined() {
                return Ok(JsValue::UNDEFINED);
            }
            fcall(&f, &cmds, &[], "command")
        }),
    );
    let gg = g.clone();
    put(
        "circle",
        f3(move |x, y, r| {
            let c = gg.c("createCircle", &[x, y, r])?;
            gg.c("addShapes", &[Array::of1(&c).into()])
        }),
    );
    let gg = g.clone();
    put(
        "move",
        f3(move |copy, dx, dy| {
            let s = sel(&gg)?;
            if !copy.is_truthy() {
                for x in s.iter() {
                    gg.c("translateShape", &[x, dx.clone(), dy.clone()])?;
                }
                return Ok(JsValue::UNDEFINED);
            }
            let copies = gg.c("makeCopies", &[s.clone().into(), 0.into()])?;
            for c in items(&copies)?.iter() {
                gg.c("translateShape", &[c, dx.clone(), dy.clone()])?;
            }
            gg.c("addShapes", &[copies])?;
            let ids: Array = s.iter().map(|x| get(&x, "id")).collect();
            set(&gg.c("app", &[])?, "selectedShapeIds", ids);
            Ok(JsValue::UNDEFINED)
        }),
    );
    let gg = g.clone();
    put(
        "scale",
        f3(move |x, y, f| {
            for s in sel(&gg)?.iter() {
                gg.c("scaleShape", &[s, x.clone(), y.clone(), f.clone(), f.clone()])?;
            }
            Ok(JsValue::UNDEFINED)
        }),
    );
    let gg = g.clone();
    put(
        "rotate",
        f3(move |x, y, deg| {
            let a = (jnum(&deg) * std::f64::consts::PI) / 180.0;
            for s in sel(&gg)?.iter() {
                gg.c("rotateShape", &[s, x.clone(), y.clone(), a.into()])?;
            }
            Ok(JsValue::UNDEFINED)
        }),
    );
    let gg = g.clone();
    put("stretch", f3(move |bx, dx, dy| stretch(&gg, &bx, jnum(&dx), jnum(&dy))));
    crate::cmdl::cmdl_init(host.into());
    Ok(())
}
