//! KNOTEN-EDITOR: Vorschaubild, Zeile darunter und „Aufs Bett“ – vorher in src/nodes/nodeEditor.ts.
//! Das Fenster selbst ist ngw.rs; der Graph-Kern (graph.ts, nodeDefs.ts, nodeRust.ts) bleibt in TypeScript und kommt
//! mit den Zeichen- und Bett-Funktionen über die Hülle herein:
//! {g, t, log, groupBounds, shapeToPaths, layerForShape, drawImageShape, smallBegin, smallPaint, missingInputs,
//!  imageSizeMm, fmtLen, unitName, MM_TO_PIXEL, placeOutputs, getLayers, app, bedCount, activeBed, bedShapes, addBed,
//!  moveToBed, fresh, updateDimensionInputs}, checkpoint.
//! Die Vorschau ist nur Anzeige; „Aufs Bett“ legt Formen in die Zeichnung (nichts geht an die Maschine).
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj, Host};
use js_sys::{Array, Function, JsString, Map, Math, Object, Promise, Reflect, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

fn hc(h: &Host, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h.0, k).dyn_into().map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
/// Methode eines JS-Objekts rufen (auch der Aufnahme von smallBegin)
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k).dyn_into().map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
fn setp(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
fn values(o: &JsValue) -> Vec<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Vec::new();
    }
    Object::values(o.unchecked_ref::<Object>()).iter().collect()
}
fn node_of(h: &Host, id: &str) -> Option<JsValue> {
    arr(&get(&get(&h.0, "g"), "nodes")).into_iter().find(|n| get(n, "id") == JsValue::from(id))
}
fn res_get(results: &JsValue, id: &JsValue) -> JsValue {
    mc(results, "get", std::slice::from_ref(id)).unwrap_or(JsValue::UNDEFINED)
}
fn t(h: &Host, k: &str, vars: Option<JsValue>) -> R<String> {
    let mut a = vec![JsValue::from(k)];
    if let Some(v) = vars {
        a.push(v);
    }
    Ok(jstr(&hc(h, "t", &a)?))
}

// ------------------------------------------------------------------ Vorschau

struct Shown {
    shapes: Array,
    image: JsValue,
    value: JsValue,
}

/// Was zeigt die Vorschau eines Knotens? Ausgabe: das, was ankommt
fn shown(results: &JsValue, n: &JsValue) -> Shown {
    let r = res_get(results, &get(n, "id"));
    let out = get(&r, "out");
    let o = if out.is_truthy() { out } else { Object::new().into() };
    let vals = values(&o);
    let shapes = Array::new();
    for v in &vals {
        if Array::is_array(v) {
            for s in Array::from(v).iter() {
                shapes.push(&s);
            }
        }
    }
    let image = vals.iter().find(|v| v.is_truthy() && get(v, "type") == JsValue::from("image")).cloned().unwrap_or(JsValue::NULL);
    // Zahlen-Knoten: alle Zahlen nebeneinander (z. B. Breite × Höhe)
    let nums: Vec<f64> = vals.iter().filter_map(|v| v.as_f64()).collect();
    let value = if nums.is_empty() {
        JsValue::UNDEFINED
    } else {
        let parts: Vec<String> = nums
            .iter()
            .map(|v| {
                let f = js_sys::Number::from(*v).to_fixed(3).map(JsValue::from).unwrap_or(JsValue::NULL);
                jstr(&jnum(&f).into())
            })
            .collect();
        parts.join(" × ").into()
    };
    Shown { shapes, image, value }
}

fn draw_preview(h: &Host, cv: &JsValue, shapes: &Array, image: &JsValue, value: &JsValue) -> R<()> {
    let win = web_sys::window().unwrap();
    let dpr = {
        let d = win.device_pixel_ratio();
        if d != 0.0 && !d.is_nan() {
            d
        } else {
            1.0
        }
    };
    let or = |a: JsValue, b: JsValue| if a.is_truthy() { a } else { b };
    let w = jnum(&or(get(cv, "clientWidth"), get(cv, "width")));
    let hh = jnum(&or(get(cv, "clientHeight"), get(cv, "height")));
    if get(cv, "width") != JsValue::from(Math::round(w * dpr)) {
        setp(cv, "width", &Math::round(w * dpr).into());
        setp(cv, "height", &Math::round(hh * dpr).into());
    }
    let ctx = mc(cv, "getContext", &["2d".into()])?;
    mc(&ctx, "setTransform", &[dpr.into(), 0.into(), 0.into(), dpr.into(), 0.into(), 0.into()])?;
    mc(&ctx, "clearRect", &[0.into(), 0.into(), w.into(), hh.into()])?;
    // Linien und Zahlen malt Rust (eine gemeinsame Fläche für alle Vorschauen), das Bild bleibt hier
    let r = hc(h, "smallBegin", &[])?;
    let d = if r.is_truthy() { r.clone() } else { ctx.clone() };
    if r.is_truthy() {
        mc(&r, "setTransform", &[1.into(), 0.into(), 0.into(), 1.into(), 0.into(), 0.into()])?;
    }
    let lines = || -> R<()> {
        if r.is_truthy() && !hc(h, "smallPaint", &[cv.clone(), dpr.into()])?.is_truthy() {
            draw_preview(h, cv, shapes, image, value)?;
        }
        Ok(())
    };
    if value.is_string() {
        setp(&d, "fillStyle", &"#69db7c".into());
        setp(&d, "font", &"600 22px system-ui, sans-serif".into());
        setp(&d, "textAlign", &"center".into());
        setp(&d, "textBaseline", &"middle".into());
        mc(&d, "fillText", &[value.clone(), (w / 2.0).into(), (hh / 2.0).into()])?;
        return lines();
    }
    let all = Array::new();
    if image.is_truthy() {
        all.push(image);
    }
    for s in shapes.iter() {
        all.push(&s);
    }
    let b = hc(h, "groupBounds", &[all.into()])?;
    if !b.is_truthy() {
        return Ok(());
    }
    let (min_x, min_y) = (jnum(&get(&b, "minX")), jnum(&get(&b, "minY")));
    let pad = 6.0;
    let bw = Math::max(1.0, jnum(&get(&b, "maxX")) - min_x);
    let bh = Math::max(1.0, jnum(&get(&b, "maxY")) - min_y);
    let k = Math::min((w - 2.0 * pad) / bw, (hh - 2.0 * pad) / bh);
    let ox = (w - bw * k) / 2.0;
    let oy = (hh - bh * k) / 2.0;
    let sx = move |x: f64| ox + (x - min_x) * k;
    let sy = move |y: f64| hh - oy - (y - min_y) * k;
    if image.is_truthy() {
        let fx = Closure::<dyn Fn(JsValue) -> f64>::new(move |x: JsValue| sx(jnum(&x)));
        let fy = Closure::<dyn Fn(JsValue) -> f64>::new(move |y: JsValue| sy(jnum(&y)));
        hc(h, "drawImageShape", &[ctx.clone(), image.clone(), fx.as_ref().clone(), fy.as_ref().clone()])?;
    }
    setp(&d, "lineWidth", &1.into());
    for s in shapes.iter() {
        let layer = hc(h, "layerForShape", &[s.clone()])?;
        let color = if layer.is_null() || layer.is_undefined() { JsValue::UNDEFINED } else { get(&layer, "color") };
        setp(&d, "strokeStyle", &if color.is_truthy() { color } else { "#4dabf7".into() });
        mc(&d, "beginPath", &[])?;
        for p in arr(&hc(h, "shapeToPaths", &[s])?) {
            for (i, q) in arr(&get(&p, "pts")).iter().enumerate() {
                let (x, y) = (sx(jnum(&get(q, "x"))), sy(jnum(&get(q, "y"))));
                mc(&d, if i > 0 { "lineTo" } else { "moveTo" }, &[x.into(), y.into()])?;
            }
            if get(&p, "closed").is_truthy() {
                mc(&d, "closePath", &[])?;
            }
        }
        mc(&d, "stroke", &[])?;
    }
    lines()
}

/// Vorschaubild eines Knotens in `cv` malen
pub(crate) fn draw(h: &Host, cv: &JsValue, id: &str, results: &JsValue) {
    let Some(n) = node_of(h, id) else { return };
    let s = shown(results, &n);
    let _ = draw_preview(h, cv, &s.shapes, &s.image, &s.value);
}

/// Meldungen aus dem Protokoll ohne „[Bereich] “ davor
fn plain(s: &str) -> String {
    String::from(JsString::from(s).replace_by_pattern(&js_sys::RegExp::new(r"^\[[^\]]*\]\s*", ""), ""))
}

fn status_text(h: &Host, results: &JsValue, n: &JsValue) -> R<(String, &'static str)> {
    let r = res_get(results, &get(n, "id"));
    if !r.is_truthy() {
        return Ok(("…".into(), ""));
    }
    let err = get(&r, "error");
    if err.is_truthy() {
        return Ok((format!("⚠ {}", t(h, "ng.error", Some(obj(&[("e", err)])))?), "err"));
    }
    let warn = get(&r, "warn");
    if warn.is_truthy() {
        let txt = jstr(&hc(h, "t", &[get(&warn, "key"), get(&warn, "vars")])?);
        return Ok((format!("⚠ {}", plain(&txt)), "warn"));
    }
    let g = get(&h.0, "g");
    let miss = arr(&hc(h, "missingInputs", &[g, n.clone()])?);
    if !miss.is_empty() {
        let ports: Vec<String> = miss.iter().map(|m| t(h, &format!("ng.port.{}", jstr(m)), None)).collect::<R<_>>()?;
        return Ok((format!("⚠ {}", t(h, "ng.ui.connect", Some(obj(&[("port", ports.join(", ").into())])))?), "warn"));
    }
    let s = shown(results, n);
    let mut bits: Vec<String> = Vec::new();
    if s.image.is_truthy() {
        let m = hc(h, "imageSizeMm", &[s.image.clone()])?;
        // m.w.toFixed(0) (eine Zahl; anderes wirft wie früher)
        let f0 = |v: JsValue| -> R<JsValue> {
            let n = v.as_f64().ok_or_else(|| JsValue::from(js_sys::TypeError::new("toFixed is not a function")))?;
            js_sys::Number::from(n).to_fixed(0).map(JsValue::from)
        };
        bits.push(t(h, "ng.imgInfo", Some(obj(&[("w", f0(get(&m, "w"))?), ("h", f0(get(&m, "h"))?)])))?);
    }
    if s.shapes.length() > 0 || (!s.image.is_truthy() && s.value.is_undefined()) {
        let b = hc(h, "groupBounds", &[s.shapes.clone().into()])?;
        let mut line = t(h, "ng.count", Some(obj(&[("n", s.shapes.length().into())])))?;
        if b.is_truthy() {
            let px = jnum(&get(&h.0, "MM_TO_PIXEL"));
            let len = |a: &str, z: &str| -> R<String> {
                let v = (jnum(&get(&b, a)) - jnum(&get(&b, z))) / px;
                Ok(jstr(&hc(h, "fmtLen", &[v.into(), 0.into()])?))
            };
            line += &format!(" · {}×{} {}", len("maxX", "minX")?, len("maxY", "minY")?, jstr(&hc(h, "unitName", &[])?));
        }
        bits.push(line);
    }
    let ms = get(&r, "ms");
    if jnum(&ms) > 50.0 {
        bits.push(format!("{} ms", jstr(&Math::round(jnum(&ms)).into())));
    }
    Ok((bits.join(" · "), ""))
}

/// Zeile unter dem Vorschaubild: {text, cls}
pub(crate) fn status(h: &Host, id: &str, results: &JsValue) -> JsValue {
    let Some(n) = node_of(h, id) else { return obj(&[("text", "".into()), ("cls", "".into())]) };
    match status_text(h, results, &n) {
        Ok((text, cls)) => obj(&[("text", text.into()), ("cls", cls.into())]),
        Err(_) => JsValue::UNDEFINED,
    }
}

// ------------------------------------------------------------------ Aufs Bett

async fn place_run(h: Host, results: JsValue) -> R<()> {
    let g = get(&h.0, "g");
    let outs: Vec<JsValue> = arr(&get(&g, "nodes")).into_iter().filter(|n| get(n, "type") == JsValue::from("output")).collect();
    // Formen je Ausgabe: Rusts, wenn sie genau die des Fensters sind (nodeRust.ts), sonst die des Fensters
    let ids: Array = arr(&hc(&h, "getLayers", &[])?).iter().map(|l| get(l, "id")).collect();
    let p = hc(&h, "placeOutputs", &[g.clone(), results, ids.into()])?;
    let ready = JsFuture::from(Promise::resolve(&p)).await?;
    let st = hc(&h, "app", &[])?;
    let shapes = |st: &JsValue| arr(&get(st, "shapes"));
    let num = |k: &str| -> R<f64> { Ok(jnum(&hc(&h, k, &[])?)) };
    let mut placed: u32 = 0;
    for o in &outs {
        let oid = get(o, "id");
        let p = mc(&ready, "get", std::slice::from_ref(&oid))?;
        if !p.is_truthy() {
            continue;
        }
        // vorheriges Ergebnis dieses Ausgabe-Knotens auf allen Betten entfernen
        let mut i = 0.0;
        while i < num("bedCount")? {
            if i == num("activeBed")? {
                let keep: Array = shapes(&st).into_iter().filter(|s| get(s, "ngOut") != oid).collect();
                setp(&st, "shapes", &keep);
            } else {
                let list = hc(&h, "bedShapes", &[i.into()])?;
                let mut k = jnum(&get(&list, "length")) - 1.0;
                while k >= 0.0 {
                    if get(&get(&list, &jstr(&k.into())), "ngOut") == oid {
                        mc(&list, "splice", &[k.into(), 1.into()])?;
                    }
                    k -= 1.0;
                }
            }
            i += 1.0;
        }
        // Quellen „live“: Kopie auf den jetzigen Stand bringen (danach dürfen die Originale weg)
        let on_bed = Map::new();
        for s in shapes(&st) {
            on_bed.set(&get(&s, "id"), &s);
        }
        for n in arr(&get(&g, "nodes")) {
            let params = get(&n, "params");
            let list = get(&params, "shapes");
            if get(&n, "type") == JsValue::from("source") && get(&params, "live").is_truthy() && Array::is_array(&list) {
                let next = Array::new();
                for s in Array::from(&list).iter() {
                    let sid = get(&s, "id");
                    if on_bed.has(&sid) {
                        let f = hc(&h, "fresh", &[Array::of1(&on_bed.get(&sid)).into()])?;
                        // { ...fresh([onBed.get(s.id)])[0], id: s.id }
                        let c = Object::new();
                        Object::assign(&c, get(&f, "0").unchecked_ref());
                        Object::assign(&c, obj(&[("id", sid)]).unchecked_ref());
                        next.push(&c);
                    } else {
                        next.push(&s);
                    }
                }
                setp(&params, "shapes", &next);
            }
        }
        if get(&get(o, "params"), "removeSrc").is_truthy() {
            let ids = Set::new(&JsValue::UNDEFINED);
            for n in arr(&get(&g, "nodes")) {
                if get(&n, "type") != JsValue::from("source") {
                    continue;
                }
                let list = get(&get(&n, "params"), "shapes");
                for s in arr(&if list.is_truthy() { list } else { Array::new().into() }) {
                    ids.add(&get(&s, "id"));
                }
            }
            let keep: Array = shapes(&st).into_iter().filter(|s| !ids.has(&get(s, "id"))).collect();
            setp(&st, "shapes", &keep);
        }
        let add = arr(&get(&p, "shapes"));
        let beds = get(&p, "beds");
        let by_bed = Map::new();
        for (i, s) in add.iter().enumerate() {
            let k = get(&beds, &i.to_string());
            if !by_bed.has(&k) {
                by_bed.set(&k, &Array::new());
            }
            by_bed.get(&k).unchecked_into::<Array>().push(s);
        }
        let all: Array = shapes(&st).into_iter().chain(add.iter().cloned()).collect();
        setp(&st, "shapes", &all);
        let here = num("activeBed")?;
        for e in by_bed.entries() {
            let e = Array::from(&e?);
            let (k, list) = (e.get(0), Array::from(&e.get(1)));
            if !k.is_truthy() {
                continue;
            }
            let sum = here + jnum(&k);
            let target: JsValue = if sum < num("bedCount")? { sum.into() } else { hc(&h, "addBed", &[])? };
            let ids: Array = list.iter().map(|s| get(&s, "id")).collect();
            hc(&h, "moveToBed", &[ids.into(), target])?;
        }
        placed += add.len() as u32;
    }
    let out_ids: Vec<JsValue> = outs.iter().map(|o| get(o, "id")).collect();
    let sel: Array = shapes(&st)
        .into_iter()
        .filter(|s| {
            let ng = get(s, "ngOut");
            ng.is_truthy() && out_ids.contains(&ng)
        })
        .map(|s| get(&s, "id"))
        .collect();
    setp(&st, "selectedShapeIds", &sel);
    let msg = if placed > 0 { t(&h, "ng.applied", Some(obj(&[("n", placed.into())])))? } else { t(&h, "ng.nothing", None)? };
    hc(&h, "log", &[msg.into()])?;
    hc(&h, "updateDimensionInputs", &[JsValue::NULL])?;
    if let Ok(ev) = web_sys::Event::new("cnc-redraw") {
        let _ = web_sys::window().unwrap().dispatch_event(&ev);
    }
    hc(&h, "checkpoint", &[])?;
    Ok(())
}

/// Ergebnis der Ausgabe-Knoten aufs Bett legen (Promise wie früher)
pub(crate) fn place(h: &Host, results: JsValue) -> Promise {
    let h = Host(h.0.clone());
    future_to_promise(async move {
        place_run(h, results).await?;
        Ok(JsValue::UNDEFINED)
    })
}

// ------------------------------------------------------------------ für Versuche (Zwilling)

#[wasm_bindgen]
pub fn ng_view_draw(host: JsValue, cv: JsValue, id: &str, results: JsValue) {
    draw(&Host(host), &cv, id, &results)
}
#[wasm_bindgen]
pub fn ng_view_status(host: JsValue, id: &str, results: JsValue) -> JsValue {
    status(&Host(host), id, &results)
}
#[wasm_bindgen]
pub fn ng_view_place(host: JsValue, results: JsValue) -> Promise {
    place(&Host(host), results)
}
