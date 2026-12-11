//! 3D-IMPORT (STL, 3MF, OBJ, STEP) – vorher in src/stlInteraction.ts.
//! Datei lesen -> Modell zusammenfügen -> Fenster (stlw.rs) -> als 2D-Konturen einfügen.
//! Farben in der Vorschau: Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht).
//!
//! Hülle (src/stlInteraction.ts): {t, log, state, redraw, open, readFile, parseStl, weldMesh, stlBody,
//! importInApp, readInRust, createPolyline, MM_TO_PIXEL, newId, stampImport, updateDimensionInputs,
//! assignPartGroups, checkedPartGroups, parseStep, MODEL_EXTENSIONS, meshInRust, openCam3D, isMill,
//! fmtLen, fmtLenShort, fmtLenU, unitName, smallBegin, smallPaint, smallStart}
//! Wie im alten Code läuft alles bis zum ersten Warten sofort (Meldungen, Einlesen einer STL, Einfügen ohne App).
use crate::edcmd::jstr;
use crate::fixw::{arr, get, obj};
use js_sys::{Array, Float32Array, Float64Array, Function, Promise, Reflect, Uint32Array};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

const MARGIN_MM: f64 = 10.0;

#[derive(Clone)]
struct H(JsValue);
impl H {
    fn f(&self, k: &str) -> R<Function> {
        get(&self.0, k)
            .dyn_into()
            .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))
    }
    fn c(&self, k: &str, args: &[JsValue]) -> R<JsValue> {
        self.f(k)?.apply(&JsValue::NULL, &args.iter().collect::<Array>())
    }
    fn t(&self, k: &str, vars: Option<JsValue>) -> R<JsValue> {
        let mut a = vec![JsValue::from(k)];
        if let Some(v) = vars {
            a.push(v);
        }
        self.c("t", &a)
    }
    fn log(&self, s: JsValue) -> R<()> {
        self.c("log", &[s]).map(|_| ())
    }
    fn mm(&self) -> f64 {
        jnum(&get(&self.0, "MM_TO_PIXEL"))
    }
}

fn jnum(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| crate::edcmd::jnum(v))
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
/// `x.toFixed(n)`
fn fixed(x: f64, n: u8) -> String {
    js_sys::Number::from(x).to_fixed(n).map(String::from).unwrap_or_default()
}
/// `v.toUpperCase()` (wirft wie JS, wenn v kein Text ist)
fn up(v: &JsValue) -> R<JsValue> {
    match v.as_string() {
        Some(s) => Ok(js_sys::JsString::from(s).to_upper_case().into()),
        None => mc(v, "toUpperCase", &[]),
    }
}
fn now() -> f64 {
    let p = get(&js_sys::global(), "performance");
    mc(&p, "now", &[]).ok().and_then(|v| v.as_f64()).unwrap_or(0.0)
}
fn len(v: &JsValue) -> f64 {
    jnum(&get(v, "length"))
}

/// Bett → Modell: dort, wo das Teil im Modell liegt (nur verschoben)
fn file_frame(h: &H, min_u: f64, min_v: f64, factor: f64) -> JsValue {
    let mm = h.mm();
    [
        1.0,
        0.0,
        0.0,
        1.0,
        (min_u * factor - MARGIN_MM) * mm,
        (min_v * factor - MARGIN_MM) * mm,
    ]
    .iter()
    .map(|x| JsValue::from(*x))
    .collect::<Array>()
    .into()
}

/// Punkt mit der Abbildung [a, b, c, d, e, f] (x' = a·x + c·y + e, y' = b·x + d·y + f)
fn on_model(q: &JsValue, m: &JsValue) -> JsValue {
    let m: Vec<f64> = arr(m).iter().map(|v| jnum(&v)).collect();
    let (x, y) = (jnum(&get(q, "x")), jnum(&get(q, "y")));
    let at = |i: usize| m.get(i).copied().unwrap_or(f64::NAN);
    obj(&[("x", (at(0) * x + at(2) * y + at(4)).into()), ("y", (at(1) * x + at(3) * y + at(5)).into())])
}

/// Punkte (u, v) → Bett-Pixel; raw = in Modell-Koordinaten (mit to_file)
fn place(h: &H, pts: &JsValue, min_u: f64, min_v: f64, factor: f64, raw: bool, to_file: &JsValue) -> R<Array> {
    let mm = h.mm();
    let out = Array::new();
    for p in arr(pts) {
        let q = obj(&[
            ("x", (((jnum(&get(&p, "u")) - min_u) * factor + MARGIN_MM) * mm).into()),
            ("y", (((jnum(&get(&p, "v")) - min_v) * factor + MARGIN_MM) * mm).into()),
        ]);
        out.push(&if raw { on_model(&q, to_file) } else { q });
    }
    Ok(out)
}

/// Schnitt-Ergebnis → Formen. Das Teil liegt 10 mm vom Nullpunkt (unten links). run/cut = Herkunft (reimportMatch.ts)
#[allow(clippy::too_many_arguments)]
fn slice_to_shapes(
    h: &H,
    slice: &JsValue,
    factor: f64,
    with_holes: bool,
    file: &JsValue,
    run: &JsValue,
    cut: &JsValue,
    raw: bool,
) -> R<Array> {
    let (min_u, min_v) = (jnum(&get(slice, "minU")), jnum(&get(slice, "minV")));
    let to_file = file_frame(h, min_u, min_v, factor);
    let shapes = Array::new();
    for lp in arr(&get(slice, "loops")) {
        let hole = get(&lp, "isHole").is_truthy();
        if hole && !with_holes {
            continue;
        }
        let closed = get(&lp, "closed");
        let points = place(h, &get(&lp, "points"), min_u, min_v, factor, raw, &to_file)?;
        let mode = if !closed.is_truthy() {
            "on-line"
        } else if hole {
            "inside"
        } else {
            "outside"
        };
        let s = h.c(
            "createPolyline",
            &[points.into(), closed, mode.into(), obj(&[("source", file.clone())])],
        )?;
        h.c(
            "stampImport",
            &[
                s.clone(),
                if raw { JsValue::NULL } else { to_file.clone() },
                obj(&[("f", run.clone()), ("m", cut.clone())]),
            ],
        )?;
        shapes.push(&s);
    }
    // Jedes Teil (Außenkontur + Löcher) als eigene Gruppe
    h.c("checkedPartGroups", &[shapes.clone().into(), get(&h.0, "assignPartGroups")])?;
    Ok(shapes)
}

/// Erkannte Formen → Fräs-Formen mit Art und Tiefe (Taschen zuerst, dann Löcher, Umriss zuletzt)
fn features_to_shapes(h: &H, f: &JsValue, factor: f64, file: &JsValue, run: &JsValue, cut: &JsValue, raw: bool) -> R<Array> {
    let (min_u, min_v) = (jnum(&get(f, "minU")), jnum(&get(f, "minV")));
    let to_file = file_frame(h, min_u, min_v, factor);
    let list: Array = arr(&get(f, "features")).into_iter().collect();
    // wie `order[a.kind] - order[b.kind] || a.depth - b.depth` mit Array.prototype.sort
    let order = |k: &JsValue| match k.as_string().as_deref() {
        Some("pocket") => 0.0,
        Some("inside") => 1.0,
        Some("outside") => 2.0,
        _ => f64::NAN,
    };
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(move |a: JsValue, b: JsValue| {
        let d = order(&get(&a, "kind")) - order(&get(&b, "kind"));
        if d != 0.0 && !d.is_nan() {
            d
        } else {
            jnum(&get(&a, "depth")) - jnum(&get(&b, "depth"))
        }
    });
    mc(&list, "sort", &[cmp.as_ref().clone()])?;
    let shapes = Array::new();
    for x in list.iter() {
        let points = place(h, &get(&x, "points"), min_u, min_v, factor, raw, &to_file)?;
        // -+(depth * factor).toFixed(3)
        let depth = -crate::edcmd::jnum(&fixed(jnum(&get(&x, "depth")) * factor, 3).into());
        let s = h.c(
            "createPolyline",
            &[
                points.into(),
                true.into(),
                get(&x, "kind"),
                obj(&[("source", file.clone()), ("millingDepth", depth.into())]),
            ],
        )?;
        let d = get(&s, "millingDepth");
        h.c(
            "stampImport",
            &[
                s.clone(),
                if raw { JsValue::NULL } else { to_file.clone() },
                obj(&[("f", run.clone()), ("m", cut.clone()), ("d", d)]),
            ],
        )?;
        shapes.push(&s);
    }
    h.c("checkedPartGroups", &[shapes.clone().into(), get(&h.0, "assignPartGroups")])?;
    Ok(shapes)
}

/// dasselbe für das Schichten-Fenster (stllayw.rs): einfügen, Maße auffrischen, neu zeichnen
pub(crate) fn add_made(host: &JsValue, shapes: &Array) -> R<()> {
    let h = H(host.clone());
    add_shapes(&h, shapes)?;
    h.c("updateDimensionInputs", &[JsValue::NULL])?;
    h.c("redraw", &[])?;
    Ok(())
}
/// Neue Formen in die Zeichnung, ausgewählt
fn add_shapes(h: &H, shapes: &Array) -> R<()> {
    let st = get(&h.0, "state");
    let all = Array::from(&get(&st, "shapes")).concat(shapes);
    Reflect::set(&st, &"shapes".into(), &all)?;
    let ids: Array = shapes.iter().map(|s| get(&s, "id")).collect();
    Reflect::set(&st, &"selectedShapeIds".into(), &ids)?;
    Ok(())
}
fn finish(h: &H, close: &JsValue) -> R<()> {
    call0(close)?;
    h.c("updateDimensionInputs", &[JsValue::NULL])?;
    h.c("redraw", &[])?;
    Ok(())
}
fn call0(f: &JsValue) -> R<JsValue> {
    f.dyn_ref::<Function>()
        .ok_or_else(|| JsValue::from(js_sys::TypeError::new("close is not a function")))?
        .call0(&JsValue::NULL)
}
fn take(re: &JsValue, shapes: Array) -> R<()> {
    mc(re, "take", &[shapes.into()]).map(|_| ())
}

/// Woraus Rust (stlslice.rs) das Modell nachrechnet: {source, data} oder undefined
struct Ctx {
    h: H,
    file: JsValue,
    mesh: JsValue,
    re: JsValue,
    rust: JsValue,
    inserting: Cell<bool>,
}

/// readInRust(cmd, stlBody(…), ts, {usable}) – Aufruf sofort, `.finally(() => inserting = false)`
fn read_rust(c: &Rc<Ctx>, cmd: &str, view: &JsValue, height: f64, ts: JsValue, usable: JsValue) -> R<Promise> {
    let body = c.h.c(
        "stlBody",
        &[get(&c.rust, "source"), get(&c.rust, "data"), view.clone(), height.into()],
    )?;
    let p = c.h.c("readInRust", &[cmd.into(), body, ts, obj(&[("usable", usable)])])?;
    let c2 = c.clone();
    let fin = Closure::once_into_js(move || c2.inserting.set(false));
    let p: Promise = mc(&p, "finally", &[fin])?.unchecked_into();
    Ok(p)
}

fn insert(c: Rc<Ctx>, job: JsValue) -> Promise {
    match insert_sync(&c, &job) {
        Ok(Some(fut)) => fut,
        Ok(None) => Promise::resolve(&JsValue::UNDEFINED),
        Err(e) => Promise::reject(&e),
    }
}

/// Teil bis zum ersten Warten; Some = der Rest wartet auf Rust
fn insert_sync(c: &Rc<Ctx>, job: &JsValue) -> R<Option<Promise>> {
    if c.inserting.get() {
        return Ok(None);
    }
    let view = get(job, "view");
    let close = get(job, "close");
    let is_open = {
        let job = job.clone();
        move || mc(&job, "isOpen", &[]).map(|v| v.is_truthy())
    };
    if get(job, "feat").is_truthy() {
        let after = {
            let (c, job, view, close) = (c.clone(), job.clone(), view.clone(), close.clone());
            move |f: JsValue| -> R<()> {
                let h = &c.h;
                if !is_open()? {
                    return Ok(());
                }
                if len(&get(&f, "features")) == 0.0 {
                    return Ok(());
                }
                let pct = get(&job, "pct");
                let p = jnum(&pct) / 100.0;
                let cut = obj(&[
                    ("v", view.clone()),
                    ("h", 0.into()),
                    ("p", pct),
                    ("holes", true.into()),
                    ("feat", true.into()),
                ]);
                if c.re.is_truthy() {
                    call0(&close)?;
                    return take(&c.re, features_to_shapes(h, &f, p, &c.file, &"file".into(), &cut, true)?);
                }
                let run = h.c("newId", &[])?;
                let shapes = features_to_shapes(h, &f, p, &c.file, &run, &cut, false)?;
                add_shapes(h, &shapes)?;
                let n = |k: &str| {
                    shapes
                        .iter()
                        .filter(|s| get(s, "millingMode").as_string().as_deref() == Some(k))
                        .count() as f64
                };
                let msg = h.t(
                    "stl.featInserted",
                    Some(obj(&[
                        ("o", n("outside").into()),
                        ("h", n("inside").into()),
                        ("p", n("pocket").into()),
                    ])),
                )?;
                h.log(msg)?;
                finish(h, &close)
            }
        };
        if !c.rust.is_truthy() {
            after(get(job, "features"))?;
            return Ok(None);
        }
        c.inserting.set(true);
        let j2 = job.clone();
        let ts = Closure::once_into_js(move || get(&j2, "features"));
        let usable = Closure::<dyn FnMut(JsValue) -> bool>::new(|x: JsValue| Array::is_array(&get(&x, "features"))).into_js_value();
        let p = read_rust(c, "import_stl_features", &view, 0.0, ts, usable)?;
        return Ok(Some(future_to_promise(async move {
            let f = aw(p.into()).await?;
            after(f)?;
            Ok(JsValue::UNDEFINED)
        })));
    }
    let slice = get(job, "slice");
    if !slice.is_truthy() || len(&get(&slice, "loops")) == 0.0 {
        return Ok(None);
    }
    let after = {
        let (c, job, view, close) = (c.clone(), job.clone(), view.clone(), close.clone());
        move |sl: JsValue| -> R<()> {
            let h = &c.h;
            let pct = get(&job, "pct");
            let p = jnum(&pct) / 100.0;
            let holes = get(&job, "holes");
            let hv = jnum(&get(&sl, "height")) - jnum(&get(&job, "minW"));
            let cut = obj(&[
                ("v", view.clone()),
                ("h", hv.into()),
                ("p", pct.clone()),
                ("holes", holes.clone()),
                ("feat", false.into()),
            ]);
            if c.re.is_truthy() {
                call0(&close)?;
                return take(
                    &c.re,
                    slice_to_shapes(h, &sl, p, holes.is_truthy(), &c.file, &"file".into(), &cut, true)?,
                );
            }
            let run = h.c("newId", &[])?;
            let shapes = slice_to_shapes(h, &sl, p, holes.is_truthy(), &c.file, &run, &cut, false)?;
            add_shapes(h, &shapes)?;
            let vl = h.t(&format!("stl.view.{}", jstr(&view)), None)?;
            let mut msg = jstr(&h.t(
                "stl.inserted",
                Some(obj(&[
                    ("view", vl),
                    ("h", fixed(hv, 2).into()),
                    ("pct", pct),
                    ("outer", get(&sl, "outerCount")),
                    ("holes", if holes.is_truthy() { get(&sl, "holeCount") } else { 0.into() }),
                ])),
            )?);
            let open_n = get(&sl, "openCount");
            if open_n.is_truthy() {
                msg.push(' ');
                msg.push_str(&jstr(&h.t("stl.insertedOpen", Some(obj(&[("n", open_n)])))?));
            }
            h.log(msg.into())?;
            finish(h, &close)
        }
    };
    if !c.rust.is_truthy() {
        after(slice)?;
        return Ok(None);
    }
    c.inserting.set(true);
    let at = slice.clone();
    let ts = Closure::once_into_js(move || obj(&[("slice", at)]));
    let usable = Closure::<dyn FnMut(JsValue) -> bool>::new(|x: JsValue| {
        let s = get(&x, "slice");
        s.is_truthy() && Array::is_array(&get(&s, "loops")) && get(&s, "height").as_f64().is_some_and(f64::is_finite)
    })
    .into_js_value();
    let p = read_rust(c, "import_stl", &view, jnum(&get(&slice, "height")), ts, usable)?;
    Ok(Some(future_to_promise(async move {
        let r = aw(p.into()).await?;
        if !is_open()? {
            return Ok(JsValue::UNDEFINED);
        }
        let sl = get(&r, "slice");
        if len(&get(&sl, "loops")) == 0.0 {
            return Ok(JsValue::UNDEFINED);
        }
        after(sl)?;
        Ok(JsValue::UNDEFINED)
    })))
}

/// 3D-Fräsen: Dreiecke in der gewählten Ansicht an das 3D-Fräsen-Fenster
fn cam3d(c: &Ctx, view: JsValue) -> R<()> {
    let h = &c.h;
    let view = jstr(&view);
    let n = jnum(&get(&c.mesh, "triangleCount"));
    let tris: Vec<u32> = Uint32Array::from(get(&c.mesh, "tris")).to_vec();
    let col = |k: &str| Float64Array::from(get(&c.mesh, k)).to_vec();
    let m = crate::stlslice::Welded { x: col("x"), y: col("y"), z: col("z"), tris: vec![] };
    let vc = crate::stlslice::view_coords(&m, &view).map_err(|e| JsValue::from_str(&e))?;
    let (u, v, w) = (vc.u, vc.v, vc.w);
    let count = (n * 9.0) as usize;
    let mut pos = vec![0f32; count];
    let at = |a: &Vec<f64>, i: usize| a.get(i).copied().unwrap_or(f64::NAN) as f32;
    for i in 0..count / 3 {
        let id = tris.get(i).map(|x| *x as usize).unwrap_or(usize::MAX);
        pos[i * 3] = at(&u, id);
        pos[i * 3 + 1] = at(&v, id);
        pos[i * 3 + 2] = at(&w, id);
    }
    let arr = Float32Array::from(&pos[..]);
    h.c("openCam3D", &[c.file.clone(), arr.into(), get(&h.0, "log")])?;
    Ok(())
}

/// verschweißtes Netz → Dreiecksliste (9 Zahlen je Dreieck)
fn positions(mesh: &JsValue) -> Vec<f32> {
    let n = jnum(&get(mesh, "triangleCount"));
    let tris: Vec<u32> = Uint32Array::from(get(mesh, "tris")).to_vec();
    let col = |k: &str| Float64Array::from(get(mesh, k)).to_vec();
    let (x, y, z) = (col("x"), col("y"), col("z"));
    tris.iter()
        .take(n as usize * 3)
        .flat_map(|&i| [&x, &y, &z].map(|a| a.get(i as usize).copied().unwrap_or(f64::NAN) as f32))
        .collect()
}

/// Fenster öffnen (wie `void loadRustUi().then(ui => ui.stl_open({...}))`: einen Takt später)
fn show_dialog(c: Rc<Ctx>, size: JsValue) {
    // Fehler bleiben wie früher eine unbehandelte Ablehnung
    let _ = future_to_promise(async move {
        crate::stlw::stl_open(dialog_host(c, size)?)?;
        Ok(JsValue::UNDEFINED)
    });
}
fn dialog_host(c: Rc<Ctx>, size: JsValue) -> R<JsValue> {
    let h = c.h.clone();
    let re = c.re.clone();
    let mut kv: Vec<(&str, JsValue)> = vec![
        ("t", get(&h.0, "t")),
        ("full", h.0.clone()),
        ("fileName", c.file.clone()),
        ("size", size),
        ("mesh", c.mesh.clone()),
        ("mill", h.c("isMill", &[])?),
        ("re", re.is_truthy().into()),
        (
            "start",
            if re.is_truthy() {
                let s = get(&re, "start");
                if s.is_undefined() || s.is_null() {
                    JsValue::NULL
                } else {
                    s
                }
            } else {
                JsValue::NULL
            },
        ),
    ];
    for k in [
        "fmtLen",
        "fmtLenShort",
        "fmtLenU",
        "unitName",
        "smallBegin",
        "smallPaint",
        "smallStart",
    ] {
        kv.push((k, get(&h.0, k)));
    }
    let c1 = c.clone();
    kv.push((
        "cam3d",
        Closure::<dyn FnMut(JsValue) -> Result<(), JsValue>>::new(move |v: JsValue| cam3d(&c1, v)).into_js_value(),
    ));
    let c3 = c.clone();
    kv.push((
        "edit",
        Closure::<dyn FnMut(JsValue) -> Result<(), JsValue>>::new(move |done: JsValue| crate::mesheditw::open(c3.h.0.clone(), c3.file.clone(), positions(&c3.mesh), done)).into_js_value(),
    ));
    let c2 = c.clone();
    kv.push((
        "insert",
        Closure::<dyn FnMut(JsValue) -> Promise>::new(move |j: JsValue| insert(c2.clone(), j)).into_js_value(),
    ));
    Ok(obj(&kv))
}

/// Nach dem Einlesen: zusammenfügen, Größe melden, Fenster öffnen
fn after_mesh(h: &H, file: &JsValue, binary: &JsValue, mesh: JsValue, re: &JsValue) -> R<()> {
    let welded = h.c("weldMesh", &[mesh.clone()])?;
    let (mx, mn) = (get(&mesh, "max"), get(&mesh, "min"));
    let size: Array = arr(&mx)
        .iter()
        .enumerate()
        .map(|(i, m)| JsValue::from(fixed(jnum(m) - jnum(&Reflect::get(&mn, &(i as u32).into()).unwrap_or_default()), 1)))
        .collect();
    let fmt = get(&mesh, "format");
    let fmt_s = fmt.as_string().unwrap_or_default();
    let fmt_t = match fmt_s.as_str() {
        "ascii" => h.t("stl.ascii", None)?,
        "binary" => h.t("stl.binary", None)?,
        _ => up(&fmt)?,
    };
    let sz = |i: u32| size.get(i);
    let msg = h.t(
        "stl.loaded",
        Some(obj(&[
            ("n", get(&mesh, "triangleCount")),
            ("fmt", fmt_t),
            ("x", sz(0)),
            ("y", sz(1)),
            ("z", sz(2)),
        ])),
    )?;
    h.log(msg)?;
    // Vergleich mit Rust beim Einfügen: STL-Datei selbst, sonst die Dreiecksliste (nur mit endlichen Zahlen)
    let pos = get(&mesh, "positions");
    let rust = if !h.c("importInApp", &[])?.is_truthy() || !all_finite(&pos)? {
        JsValue::UNDEFINED
    } else if fmt_s == "binary" || fmt_s == "ascii" {
        obj(&[("mesh", mesh.clone()), ("source", "stl".into()), ("data", binary.clone())])
    } else {
        obj(&[("mesh", mesh.clone()), ("source", "positions".into()), ("data", pos)])
    };
    let c = Rc::new(Ctx {
        h: h.clone(),
        file: file.clone(),
        mesh: welded,
        re: re.clone(),
        rust,
        inserting: Cell::new(false),
    });
    show_dialog(c, size.into());
    Ok(())
}

/// Import-Fenster mit einem bearbeiteten Modell neu öffnen (mesheditw.rs): pos = 9 Zahlen je Dreieck
pub(crate) fn reopen(host: &JsValue, file: &JsValue, pos: &[f32]) -> R<()> {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (i, v) in pos.iter().enumerate() {
        lo[i % 3] = lo[i % 3].min(*v as f64);
        hi[i % 3] = hi[i % 3].max(*v as f64);
    }
    let three = |a: [f64; 3]| -> JsValue { a.iter().map(|v| JsValue::from(*v)).collect::<Array>().into() };
    let mesh = obj(&[
        ("positions", Float32Array::from(pos).into()),
        ("triangleCount", (pos.len() as f64 / 9.0).into()),
        ("min", three(lo)),
        ("max", three(hi)),
        ("format", "3d".into()),
    ]);
    after_mesh(&H(host.clone()), file, &JsValue::NULL, mesh, &JsValue::NULL)
}

/// `positions.every(Number.isFinite)`
fn all_finite(p: &JsValue) -> R<bool> {
    if let Some(f) = p.dyn_ref::<Float32Array>() {
        return Ok(f.to_vec().iter().all(|x| x.is_finite()));
    }
    let is_fin = get(&get(&js_sys::global(), "Number"), "isFinite");
    Ok(mc(p, "every", &[is_fin])?.is_truthy())
}

/// openStlFromBytes: 3D-Modell aus schon gelesenen Bytes öffnen (auch vom allgemeinen Import benutzt).
/// re = {start, take} bei „Zeichnung neu einlesen“, sonst null
#[wasm_bindgen]
pub fn stl_open_bytes(host: JsValue, file_name: JsValue, binary: JsValue, re: JsValue) -> Promise {
    match open_bytes(H(host), file_name, binary, re) {
        Ok(p) => p,
        Err(e) => Promise::reject(&e),
    }
}

fn open_bytes(h: H, file: JsValue, binary: JsValue, re: JsValue) -> R<Promise> {
    h.log(h.t("stl.reading", Some(obj(&[("name", file.clone())])))?)?;
    let ext = jstr(&file).rsplit('.').next().unwrap_or("").to_string();
    // wie `(fileName.split(".").pop() || "").toLowerCase()` (JS-Kleinschreibung)
    let ext: String = js_sys::JsString::from(ext).to_lower_case().into();
    let pending: Option<(Promise, Option<f64>, bool)> = match ext.as_str() {
        // 3MF/OBJ: nur Rust (meshimport.rs) – in der App direkt, sonst als WebAssembly
        "3mf" => Some((Promise::resolve(&h.c("meshInRust", &["3mf".into(), binary.clone()])?), None, false)),
        "obj" => Some((Promise::resolve(&h.c("meshInRust", &["obj".into(), binary.clone()])?), None, true)),
        "step" | "stp" => {
            h.log(h.t("m3d.stepWait", None)?)?;
            let t0 = now();
            Some((Promise::resolve(&h.c("parseStep", &[binary.clone()])?), Some(t0), false))
        }
        _ => None,
    };
    let Some((p, t0, obj_units)) = pending else {
        let b: js_sys::Uint8Array = binary.clone().unchecked_into();
        let buf = mc(
            &b.buffer(),
            "slice",
            &[b.byte_offset().into(), (b.byte_offset() + b.byte_length()).into()],
        )?;
        let mesh = h.c("parseStl", &[buf])?;
        after_mesh(&h, &file, &binary, mesh, &re)?;
        return Ok(Promise::resolve(&JsValue::UNDEFINED));
    };
    Ok(future_to_promise(async move {
        let mesh = aw(p.into()).await?;
        if obj_units {
            h.log(h.t("m3d.objUnits", None)?)?;
        }
        if let Some(t0) = t0 {
            h.log(h.t("m3d.stepDone", Some(obj(&[("s", fixed((now() - t0) / 1000.0, 1).into())])))?)?;
        }
        after_mesh(&h, &file, &binary, mesh, &re)?;
        Ok(JsValue::UNDEFINED)
    }))
}

/// setupStlLoader: Knopf „3D-Modell“ – Datei wählen, lesen, öffnen. Fehler landen in der Konsole
#[wasm_bindgen]
pub fn stl_loader_setup(btn: JsValue, host: JsValue) -> R<()> {
    if !btn.is_truthy() {
        return Ok(());
    }
    let h = H(host);
    let click = Closure::<dyn FnMut() -> Promise>::new(move || {
        let h = h.clone();
        let run = |h: &H| -> R<Promise> {
            let ext = get(&h.0, "MODEL_EXTENSIONS");
            let upper: Array = arr(&ext).iter().map(up).collect::<R<Vec<_>>>()?.into_iter().collect();
            let exts = Array::from(&ext).concat(&upper);
            let filters: Array = [obj(&[("name", h.t("stl.dlgFilter", None)?), ("extensions", exts.into())])]
                .iter()
                .collect();
            let o = obj(&[
                ("multiple", false.into()),
                ("directory", false.into()),
                ("title", h.t("stl.dlgTitle", None)?),
                ("filters", filters.into()),
            ]);
            Ok(Promise::resolve(&h.c("open", &[o])?))
        };
        let started = run(&h);
        future_to_promise(async move {
            let res = async {
                let sel = aw(started?.into()).await?;
                if !sel.is_truthy() {
                    return Ok(());
                }
                let path = if sel.is_object() { get(&sel, "path") } else { sel };
                let p = jstr(&path);
                let name = p
                    .rsplit(['\\', '/'])
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Modell")
                    .to_string();
                let bin = aw(h.c("readFile", &[path])?).await?;
                aw(open_bytes(h.clone(), name.into(), bin, JsValue::NULL)?.into()).await?;
                Ok::<(), JsValue>(())
            };
            if let Err(err) = res.await {
                h.log(h.t("stl.loadError", Some(obj(&[("e", jstr(&err).into())])))?)?;
            }
            Ok(JsValue::UNDEFINED)
        })
    });
    let f: Function = get(&btn, "addEventListener").dyn_into()?;
    f.call2(&btn, &"click".into(), &click.into_js_value())?;
    Ok(())
}
