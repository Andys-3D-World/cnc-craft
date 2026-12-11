//! BEARBEITUNGS-WERKZEUGE MIT EIGENEM FENSTER IN RUST – vorher src/editor/editTools.ts (gleiche Fenster, gleiche Felder,
//! gleiche Vorschau, gleiche Meldungen, gleiche gemerkte Werte).
//!
//! Anordnung (Raster/Kreis), Kopien auf Strecke, Perforation, Form vereinfachen, Startpunkt und Richtung, Scheren,
//! In Bild umwandeln, Print & Cut, Platte ausrichten (Plasma), doppelte Linien entfernen.
//! Gerechnet wird wie bisher (Rust über dialogCalc/rustOnly, sonst die Rechen-Module des Fensters); hier: wann was
//! gerechnet wird, die Vorschau (livePreview) und die Übernahme in die Zeichnung – je Übernahme ein Rückgängig-Schritt.
//! Print & Cut und Platte ausrichten lesen nur die Position der Maschine, sie schicken nichts.
use crate::edcmd::{at, aw, del, doc, f0, f1, idx, ja, jnum, jstr, len, n, or, set_of, spread, sv, ty};
use crate::fixw::{arr, fixed, get, js_str, mcall, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Map, Math, Object, Promise, Reflect, JSON};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const ARRAY_KEY: &str = "cnc_craft_array";
const MAX_SETS: f64 = 2500.0;
const MAX_PREVIEW_POINTS: f64 = 300_000.0;
const PATHCOPY_KEY: &str = "cnc_craft_path_copies";
const PERF_KEY: &str = "cnc_craft_perforate";
const MAX_PIECES: f64 = 20000.0;
const SIMPLIFY_KEY: &str = "cnc_craft_simplify_tol";
const MAX_PREVIEW_DOTS: f64 = 4000.0;
const SHEAR_MAX_DEG: f64 = 75.0;
const TOIMAGE_KEY: &str = "cnc_craft_to_image";
const DEDUPE_KEY: &str = "cnc_craft_dedupe_tol";
const PI: f64 = std::f64::consts::PI;

struct St {
    log: JsValue,
    redraw: JsValue,
    canvas: JsValue,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ Helfer

fn h() -> Host {
    HOST.with(|x| x.borrow().clone()).unwrap_or(Host(JsValue::UNDEFINED))
}
fn st<T>(f: impl FnOnce(&mut St) -> T) -> T {
    ST.with(|s| {
        let mut b = s.borrow_mut();
        let s = b.get_or_insert_with(|| St { log: noop(), redraw: noop(), canvas: JsValue::NULL });
        f(s)
    })
}
fn noop() -> JsValue {
    Closure::<dyn Fn(JsValue)>::new(|_| {}).into_js_value()
}
fn hc(k: &str, args: &[JsValue]) -> JsValue {
    h().call(k, args)
}
fn hv(k: &str) -> JsValue {
    get(&h().0, k)
}
fn call(k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = hv(k).dyn_into().map_err(|_| JsValue::from_str(&format!("{k} fehlt")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn mm() -> f64 {
    hv("MM").as_f64().unwrap_or(2.0)
}
fn t(k: &str) -> String {
    h().t(k)
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    h().tv(k, v)
}
fn log_fn() -> JsValue {
    st(|s| s.log.clone())
}
fn redraw_fn() -> JsValue {
    st(|s| s.redraw.clone())
}
fn log(s: &str) {
    if let Ok(f) = log_fn().dyn_into::<Function>() {
        let _ = f.call1(&JsValue::NULL, &s.into());
    }
}
fn redraw() {
    if let Ok(f) = redraw_fn().dyn_into::<Function>() {
        let _ = f.call0(&JsValue::NULL);
    }
}
fn commit() {
    hc("updateDimensionInputs", &[JsValue::NULL]);
    redraw();
    hc("checkpoint", &[]);
}
fn app() -> JsValue {
    hc("app", &[])
}
fn selected() -> Vec<JsValue> {
    arr(&hc("selectedShapes", &[]))
}
fn paths_of(s: &JsValue) -> Vec<JsValue> {
    arr(&hc("shapeToPaths", &[s.clone()]))
}
fn lp() -> JsValue {
    hv("livePreview")
}
fn ls_get(k: &str) -> Option<String> {
    crate::fixw::storage()?.get_item(k).ok().flatten()
}
fn ls_set(k: &str, v: &str) {
    if let Some(s) = crate::fixw::storage() {
        let _ = s.set_item(k, v);
    }
}
/// `{ ...def, ...JSON.parse(localStorage.getItem(key) || "{}") }` – bei Fehlern def
fn merged(key: &str, def: JsValue) -> JsValue {
    let raw = ls_get(key).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    match JSON::parse(&raw) {
        Ok(v) => {
            let o = spread(&def);
            if !v.is_null() && !v.is_undefined() {
                let src = if v.is_object() { v } else { Object::from(v).into() };
                Object::assign(&o, src.unchecked_ref::<Object>());
            }
            o.into()
        }
        Err(_) => def,
    }
}
/// `Number(localStorage.getItem(key)) || d`
fn stored_num(key: &str, d: f64) -> f64 {
    let v = match ls_get(key) {
        Some(s) => jnum(&JsValue::from(s)),
        None => 0.0,
    };
    if v != 0.0 && !v.is_nan() {
        v
    } else {
        d
    }
}
fn store_json(key: &str, v: &JsValue) {
    if let Ok(s) = JSON::stringify(v) {
        ls_set(key, &String::from(s));
    }
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
fn path_of(closed: JsValue, pts: JsValue) -> JsValue {
    obj(&[("closed", closed), ("pts", pts)])
}
/// `Math.round` wie in JS
fn round(v: f64) -> f64 {
    Math::round(v)
}

// Fenster-Werkzeuge (ToolPanel)
fn p_num(p: &JsValue, q: &str, fb: Option<f64>) -> f64 {
    let mut a = vec![JsValue::from(q)];
    if let Some(f) = fb {
        a.push(f.into());
    }
    jnum(&mcall(p, "num", &a))
}
fn p_check(p: &JsValue, q: &str) -> bool {
    mcall(p, "check", &[q.into()]).is_truthy()
}
fn p_el(p: &JsValue, q: &str) -> JsValue {
    mcall(p, "$", &[q.into()])
}
fn p_val(p: &JsValue, q: &str) -> JsValue {
    get(&p_el(p, q), "value")
}
fn p_info(p: &JsValue, text: &str, warn: Option<bool>) {
    let mut a = vec![JsValue::from(text)];
    if let Some(w) = warn {
        a.push(w.into());
    }
    mcall(p, "info", &a);
}
fn change_event() -> JsValue {
    Reflect::construct(&crate::edcmd::global_fn("Event"), &Array::of1(&"change".into())).unwrap_or_default()
}
type Shared = Rc<RefCell<JsValue>>;
fn shared() -> Shared {
    Rc::new(RefCell::new(JsValue::NULL))
}

/// Felder eines Werkzeug-Fensters (TItem)
fn item(kv: &[(&str, JsValue)]) -> JsValue {
    obj(kv)
}
fn num_item(label: &str, id: &str, value: &str, step: &str, min: Option<&str>, max: Option<&str>) -> JsValue {
    let o = Object::new();
    for (k, v) in [("k", Some("num")), ("label", Some(label)), ("id", Some(id)), ("value", Some(value)), ("step", Some(step)), ("min", min), ("max", max)] {
        let _ = Reflect::set(&o, &k.into(), &v.map(JsValue::from).unwrap_or(JsValue::UNDEFINED));
    }
    o.into()
}
fn hint(text: &str) -> JsValue {
    item(&[("k", "hint".into()), ("text", text.into())])
}
fn hint_small(text: &str) -> JsValue {
    item(&[("k", "hint".into()), ("text", text.into()), ("size", "0.78rem".into())])
}
fn check_item(label: &str, id: &str, on: bool) -> JsValue {
    item(&[("k", "check".into()), ("label", label.into()), ("id", id.into()), ("on", on.into())])
}

/// Werkzeug-Fenster öffnen (openToolPanel des Fensters)
#[allow(clippy::too_many_arguments)]
fn open_panel(
    id: &str,
    ico: &str,
    title: &str,
    ok: &str,
    items: Option<Array>,
    on_change: JsValue,
    on_ok: JsValue,
    on_close: Option<JsValue>,
) -> JsValue {
    let o = Object::new();
    let set = |k: &str, v: JsValue| {
        let _ = Reflect::set(&o, &k.into(), &v);
    };
    set("id", id.into());
    set("ico", ico.into());
    set("title", title.into());
    if let Some(i) = items {
        set("items", i.into());
    }
    set("ok", ok.into());
    set("redraw", redraw_fn());
    set("onChange", on_change);
    if let Some(c) = &on_close {
        set("onClose", c.clone());
    }
    set("onOk", on_ok);
    hc("openToolPanel", &[o.into()])
}

/// Umrisse einer Form für die Vorschau; Bilder haben keine Linien, von ihnen zeigen wir den Rahmen
fn outline_of(s: &JsValue) -> Vec<JsValue> {
    let paths = paths_of(s);
    if !paths.is_empty() {
        return paths;
    }
    let b = hc("shapeBounds", &[s.clone()]);
    if !b.is_truthy() {
        return vec![];
    }
    let (x0, y0, x1, y1) = (n(&b, "minX"), n(&b, "minY"), n(&b, "maxX"), n(&b, "maxY"));
    vec![path_of(true.into(), ja(&[pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)]).into())]
}

fn box_of(paths: &[JsValue]) -> JsValue {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in paths {
        for k in arr(&get(q, "pts")) {
            x0 = Math::min(x0, n(&k, "x"));
            x1 = Math::max(x1, n(&k, "x"));
            y0 = Math::min(y0, n(&k, "y"));
            y1 = Math::max(y1, n(&k, "y"));
        }
    }
    path_of(true.into(), ja(&[pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)]).into())
}

/// Punkte kopieren (`pts.map(k => ({ ...k }))`)
fn copy_pts(pts: &JsValue) -> Array {
    arr(pts).iter().map(|k| JsValue::from(spread(k))).collect()
}
fn carrier() -> JsValue {
    obj(&[
        ("type", "polyline".into()),
        ("points", Array::new().into()),
        ("closed", false.into()),
        ("x", 0.into()),
        ("y", 0.into()),
        ("w", 0.into()),
        ("h", 0.into()),
    ])
}
fn pts_count(paths: &[JsValue]) -> f64 {
    paths.iter().fold(0.0, |a, q| a + len(&get(q, "pts")))
}

/// Mauspunkt auf der Zeichenfläche in Zeichnungs-Koordinaten (mit Fang)
fn world_at(c: &JsValue, e: &JsValue) -> JsValue {
    let r = mcall(c, "getBoundingClientRect", &[]);
    let x = (n(e, "clientX") - n(&r, "left")) * (n(c, "width") / n(&r, "width"));
    let y = (n(e, "clientY") - n(&r, "top")) * (n(c, "height") / n(&r, "height"));
    let w = hc("toWorld", &[x.into(), y.into()]);
    let sn = hc("snapPoint", &[get(&w, "x"), get(&w, "y")]);
    obj(&[("x", get(&sn, "x")), ("y", get(&sn, "y"))])
}

/// Nächster Klick auf die Zeichenfläche liefert einen Punkt (mit Fang) und wählt nichts aus
fn pick_point(on_pick: impl Fn(JsValue) + 'static) {
    let c = st(|s| s.canvas.clone());
    if !c.is_truthy() {
        return;
    }
    let win: JsValue = js_sys::global().into();
    let down_h: Shared = shared();
    let key_h: Shared = shared();
    let cancel = {
        let (win, c, d, k) = (win.clone(), c.clone(), down_h.clone(), key_h.clone());
        Rc::new(move || {
            mcall(&win, "removeEventListener", &["mousedown".into(), d.borrow().clone(), true.into()]);
            mcall(&win, "removeEventListener", &["keydown".into(), k.borrow().clone(), true.into()]);
            sv(&get(&c, "style"), "cursor", "");
        })
    };
    let c1 = cancel.clone();
    let key = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
        if get(&e, "key") == "Escape" {
            mcall(&e, "stopPropagation", &[]);
            c1();
        }
    })
    .into_js_value();
    let c2 = cancel.clone();
    let cv = c.clone();
    let down = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
        if get(&e, "target") != cv {
            c2();
            return;
        }
        mcall(&e, "stopPropagation", &[]);
        mcall(&e, "preventDefault", &[]);
        c2();
        on_pick(world_at(&cv, &e));
    })
    .into_js_value();
    *down_h.borrow_mut() = down.clone();
    *key_h.borrow_mut() = key.clone();
    sv(&get(&c, "style"), "cursor", "crosshair");
    mcall(&win, "addEventListener", &["mousedown".into(), down, true.into()]);
    mcall(&win, "addEventListener", &["keydown".into(), key, true.into()]);
}

/// Wie bei allen Fenstern mit Rechnung: anfragen, auf das Ergebnis warten, dann übernehmen (false = Fenster bleibt offen)
async fn settle(calc: &JsValue, applying: &Rc<Cell<bool>>) -> Result<JsValue, JsValue> {
    applying.set(true);
    let r = aw(mcall(calc, "settle", &[])).await;
    applying.set(false);
    r
}

// ------------------------------------------------------------------ Anordnung (Raster und Kreis)

fn load_array_options() -> JsValue {
    let def = obj(&[
        ("kind", "grid".into()),
        ("cols", 3.into()),
        ("rows", 2.into()),
        ("spacing", "gap".into()),
        ("gapX", 5.into()),
        ("gapY", 5.into()),
        ("count", 6.into()),
        ("total", 360.into()),
        ("rotate", true.into()),
        ("linked", false.into()),
    ]);
    merged(ARRAY_KEY, def)
}

/// Eine Anordnung: Auftrag für Rust, Rechnung im Fenster (ts), Mittelpunkt, Drehen, Einstellungen
fn array_job(p: &JsValue, sel: &[JsValue]) -> JsValue {
    let m = mm();
    let b = hc("groupBounds", &[ja(sel).into()]);
    let kind = p_val(p, "#arr-kind");
    let old = load_array_options();
    let (sx, sy) = (n(&b, "maxX") - n(&b, "minX"), n(&b, "maxY") - n(&b, "minY"));
    if kind != "polar" {
        let cols = Math::max(1.0, round(p_num(p, "#arr-cols", Some(1.0))));
        let rows = Math::max(1.0, round(p_num(p, "#arr-rows", Some(1.0))));
        let spacing = p_val(p, "#arr-spacing");
        let (gx, gy) = (p_num(p, "#arr-gapx", None), p_num(p, "#arr-gapy", None));
        let job = obj(&[
            ("op", kind.clone()),
            ("spacing", spacing.clone()),
            ("sizeX", sx.into()),
            ("sizeY", sy.into()),
            ("gapX", (gx * m).into()),
            ("gapY", (gy * m).into()),
            ("cols", cols.into()),
            ("rows", rows.into()),
        ]);
        let sp = spacing.clone();
        let grid = kind == "grid";
        let ts = f0(move || {
            if !grid {
                return Array::new().into(); // versetzt gibt es nur in Rust
            }
            let step_x = hc("gridStep", &[sp.clone(), sx.into(), (gx * m).into()]);
            let step_y = hc("gridStep", &[sp.clone(), sy.into(), (gy * m).into()]);
            hc("gridSummary", &[hc("gridOffsets", &[cols.into(), rows.into(), step_x, step_y])])
        });
        let opts = spread(&old);
        for (k, v) in [
            ("kind", kind.clone()),
            ("cols", cols.into()),
            ("rows", rows.into()),
            ("spacing", spacing),
            ("gapX", gx.into()),
            ("gapY", gy.into()),
            ("linked", p_check(p, "#arr-linked").into()),
        ] {
            let _ = Reflect::set(&opts, &k.into(), &v);
        }
        return obj(&[
            ("kind", kind),
            ("job", job),
            ("ts", ts),
            ("center", JsValue::NULL),
            ("rotate", false.into()),
            ("opts", opts.into()),
        ]);
    }
    let count = Math::max(1.0, round(p_num(p, "#arr-count", Some(1.0))));
    let total = p_num(p, "#arr-total", Some(360.0));
    let rotate = p_check(p, "#arr-rotate");
    let (cx, cy) = (p_num(p, "#arr-cx", None) * m, p_num(p, "#arr-cy", None) * m);
    let center = pt(cx, cy);
    let from = pt((n(&b, "minX") + n(&b, "maxX")) / 2.0, (n(&b, "minY") + n(&b, "maxY")) / 2.0);
    let rad = (total * PI) / 180.0;
    let job = obj(&[
        ("op", "polar".into()),
        ("count", count.into()),
        ("cx", cx.into()),
        ("cy", cy.into()),
        ("from", from.clone()),
        ("totalRad", rad.into()),
    ]);
    let ts = f0(move || hc("polarSummary", &[hc("polarPlacements", &[count.into(), cx.into(), cy.into(), from.clone(), rad.into()])]));
    let opts = spread(&old);
    for (k, v) in [
        ("kind", kind.clone()),
        ("count", count.into()),
        ("total", total.into()),
        ("rotate", rotate.into()),
        ("linked", p_check(p, "#arr-linked").into()),
    ] {
        let _ = Reflect::set(&opts, &k.into(), &v);
    }
    obj(&[("kind", kind), ("job", job), ("ts", ts), ("center", center), ("rotate", rotate.into()), ("opts", opts.into())])
}

/// eine geklonte Form an ihren Platz bringen
fn place(aj: &JsValue, q: &JsValue, s: &JsValue) {
    if get(aj, "kind") != "polar" {
        hc("translateShape", &[s.clone(), get(q, "dx"), get(q, "dy")]);
        return;
    }
    let c = get(aj, "center");
    if get(aj, "rotate").is_truthy() {
        let a = get(q, "angle");
        let a = if a.is_null() || a.is_undefined() { JsValue::from(0) } else { a };
        hc("rotateShape", &[s.clone(), get(&c, "x"), get(&c, "y"), a]);
    } else {
        hc("translateShape", &[s.clone(), get(q, "dx"), get(q, "dy")]);
    }
}

fn open_array_dialog() {
    let sel = selected();
    if sel.is_empty() {
        log(&t("array.selectFirst"));
        return;
    }
    let b = hc("groupBounds", &[ja(&sel).into()]);
    if !b.is_truthy() {
        log(&t("array.selectFirst"));
        return;
    }
    let m = mm();
    let o = load_array_options();
    // Mittelpunkt vorbelegen: unter der Auswahl, so bleibt die Auswahl oben im Kreis
    let cx_mm = (n(&b, "minX") + n(&b, "maxX")) / 2.0 / m;
    let cy_mm = (n(&b, "minY") - Math::max(n(&b, "maxY") - n(&b, "minY"), 20.0 * m)) / m;
    let fmt = |v: f64| js_str(round(v * 100.0) / 100.0);
    let col = "display:flex;flex-direction:column;gap:8px;";
    let gs = |k: &str| jstr(&get(&o, k));
    let opts2 = |a: &[(&str, String)]| -> JsValue {
        a.iter().map(|(v, l)| JsValue::from(ja(&[JsValue::from(*v), JsValue::from(l.as_str())]))).collect::<Array>().into()
    };
    let items = ja(&[
        hint(&tv("array.scope", &[("n", (sel.len() as f64).into())])),
        item(&[
            ("k", "select".into()),
            ("label", t("array.kind").into()),
            ("id", "arr-kind".into()),
            ("w", "150px".into()),
            ("opts", opts2(&[("grid", t("array.grid")), ("brick", t("array.brick")), ("honey", t("array.honey")), ("polar", t("array.polar"))])),
        ]),
        item(&[
            ("k", "group".into()),
            ("id", "arr-grid".into()),
            ("style", col.into()),
            (
                "items",
                ja(&[
                    num_item(&t("array.cols"), "arr-cols", &gs("cols"), "1", Some("1"), Some("500")),
                    num_item(&t("array.rows"), "arr-rows", &gs("rows"), "1", Some("1"), Some("500")),
                    item(&[
                        ("k", "select".into()),
                        ("label", t("array.spacing").into()),
                        ("id", "arr-spacing".into()),
                        ("w", "150px".into()),
                        ("opts", opts2(&[("gap", t("array.gap")), ("pitch", t("array.pitch"))])),
                    ]),
                    num_item(&t("array.gapX"), "arr-gapx", &gs("gapX"), "0.5", None, None),
                    num_item(&t("array.gapY"), "arr-gapy", &gs("gapY"), "0.5", None, None),
                    item(&[
                        ("k", "group".into()),
                        ("id", "arr-honeyhint".into()),
                        ("style", "display:none;".into()),
                        ("items", ja(&[hint(&t("array.honeyHint"))]).into()),
                    ]),
                ])
                .into(),
            ),
        ]),
        item(&[
            ("k", "group".into()),
            ("id", "arr-polar".into()),
            ("style", col.into()),
            (
                "items",
                ja(&[
                    num_item(&t("array.count"), "arr-count", &gs("count"), "1", Some("1"), Some("999")),
                    num_item(&t("array.total"), "arr-total", &gs("total"), "15", None, None),
                    num_item(&t("array.centerX"), "arr-cx", &js_str(jnum(&fmt(cx_mm).into())), "1", None, None),
                    num_item(&t("array.centerY"), "arr-cy", &js_str(jnum(&fmt(cy_mm).into())), "1", None, None),
                    item(&[
                        ("k", "btn".into()),
                        ("id", "arr-pick".into()),
                        ("cls", "btn-secondary".into()),
                        ("style", "display:flex;gap:6px;align-items:center;justify-content:center;".into()),
                        ("icon", hc("icon", &["measure".into(), 14.into()])),
                        ("text", t("array.pick").into()),
                    ]),
                    check_item(&t("array.rotate"), "arr-rotate", get(&o, "rotate").is_truthy()),
                ])
                .into(),
            ),
        ]),
        item(&[
            ("k", "check".into()),
            ("label", t("dup.linked").into()),
            ("id", "arr-linked".into()),
            ("on", get(&o, "linked").is_truthy().into()),
            ("tip", t("dup.linkedHint").into()),
        ]),
    ]);
    // Rust rechnet die Plätze (layoutops.rs, op "grid" / "polar"), sonst arrayGeom.ts
    let tp = shared();
    let closed = Rc::new(Cell::new(false));
    let applying = Rc::new(Cell::new(false));
    let sel_r = Rc::new(sel);
    let show = {
        let (tp, closed, sel) = (tp.clone(), closed.clone(), sel_r.clone());
        Closure::<dyn Fn(JsValue, JsValue)>::new(move |places: JsValue, aj: JsValue| show_array(&tp.borrow(), closed.get(), &sel, &places, &aj))
            .into_js_value()
    };
    let calc = hc(
        "dialogCalc",
        &["layout_check".into(), f1(|aj| obj(&[("job", get(&aj, "job"))])), f1(|aj| mcall(&aj, "ts", &[])), show],
    );
    let on_change = {
        let (tp, calc, sel) = (tp.clone(), calc.clone(), sel_r.clone());
        f1(move |p| {
            *tp.borrow_mut() = p.clone();
            let kind = p_val(&p, "#arr-kind");
            sv(&get(&p_el(&p, "#arr-grid"), "style"), "display", if kind != "polar" { "flex" } else { "none" });
            // Waben: der Abstand der Reihen ergibt sich von selbst
            sv(&p_el(&p, "#arr-gapy"), "disabled", kind == "honey");
            sv(&get(&p_el(&p, "#arr-honeyhint"), "style"), "display", if kind == "honey" { "block" } else { "none" });
            sv(&get(&p_el(&p, "#arr-polar"), "style"), "display", if kind == "polar" { "flex" } else { "none" });
            mcall(&calc, "request", &[array_job(&p, &sel)]);
            JsValue::UNDEFINED
        })
    };
    let on_close = {
        let (closed, calc) = (closed.clone(), calc.clone());
        f0(move || {
            closed.set(true);
            mcall(&calc, "close", &[]);
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (calc, closed, applying, sel) = (calc.clone(), closed.clone(), applying.clone(), sel_r.clone());
        f1(move |p| {
            let (calc, closed, applying, sel) = (calc.clone(), closed.clone(), applying.clone(), sel.clone());
            promise_now(async move {
                if applying.get() {
                    return Ok(false.into());
                }
                mcall(&calc, "request", &[array_job(&p, &sel)]);
                let got = settle(&calc, &applying).await?;
                if closed.get() {
                    return Ok(JsValue::UNDEFINED);
                }
                if !got.is_truthy() {
                    return Ok(false.into());
                }
                let aj = get(&got, "o");
                let list = arr(&get(&got, "r"));
                let opts = get(&aj, "opts");
                if list.len() as f64 + 1.0 > MAX_SETS {
                    return Ok(false.into());
                }
                if list.is_empty() {
                    log(&t("array.nothing"));
                    return Ok(JsValue::UNDEFINED);
                }
                store_json(ARRAY_KEY, &opts);
                let st = app();
                let mut copies: Vec<JsValue> = vec![];
                let linked = get(&opts, "linked");
                let from: JsValue = if linked.is_truthy() { hc("prepareLinkSources", &[ja(&sel).into()]) } else { ja(&sel).into() };
                for q in &list {
                    let set = arr(&hc("makeCopies", &[from.clone(), 0.into(), linked.clone()]));
                    for s in &set {
                        place(&aj, q, s);
                    }
                    copies.extend(set);
                }
                sv(&st, "shapes", crate::edcmd::concat(&get(&st, "shapes"), &copies));
                let ids: Array = sel.iter().chain(copies.iter()).map(|s| get(s, "id")).collect();
                sv(&st, "selectedShapeIds", ids);
                log(&tv("array.done", &[("n", (list.len() as f64).into())]));
                if linked.is_truthy() {
                    log(&tv("link.made", &[("n", (list.len() as f64).into())]));
                }
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    open_panel("array-panel", "array", &t("array.title"), &format!("✔ {}", t("array.run")), Some(items), on_change, on_ok, Some(on_close));
    let panel = byid_el("array-panel");
    sv(&mcall(&panel, "querySelector", &["#arr-kind".into()]), "value", get(&o, "kind"));
    sv(&mcall(&panel, "querySelector", &["#arr-spacing".into()]), "value", get(&o, "spacing"));
    mcall(&panel, "dispatchEvent", &[change_event()]);
    let pk = mcall(&panel, "querySelector", &["#arr-pick".into()]);
    crate::edcmd::listen(&pk, "click", move |_| {
        log(&t("array.pickHint"));
        let panel = panel.clone();
        pick_point(move |q| {
            let m = mm();
            sv(&mcall(&panel, "querySelector", &["#arr-cx".into()]), "value", js_str(round(n(&q, "x") / m * 100.0) / 100.0));
            sv(&mcall(&panel, "querySelector", &["#arr-cy".into()]), "value", js_str(round(n(&q, "y") / m * 100.0) / 100.0));
            mcall(&panel, "dispatchEvent", &[change_event()]);
        });
    });
}
fn byid_el(id: &str) -> JsValue {
    crate::edcmd::byid(id)
}

fn show_array(p: &JsValue, closed: bool, sel: &[JsValue], places: &JsValue, aj: &JsValue) {
    if !p.is_truthy() || closed {
        return;
    }
    let list = arr(places);
    let center = get(aj, "center");
    let sets = list.len() as f64 + 1.0;
    let too_many = sets > MAX_SETS;
    // Vorschau: Umrisse; wird es zu viel, nur die Rahmen
    let base: Vec<JsValue> = sel.iter().flat_map(outline_of).collect();
    let pts = pts_count(&base);
    let outlines: Vec<JsValue> = if pts * sets <= MAX_PREVIEW_POINTS {
        base.clone()
    } else {
        sel.iter()
            .flat_map(|s| {
                let r = outline_of(s);
                if r.is_empty() {
                    vec![]
                } else {
                    vec![box_of(&r)]
                }
            })
            .collect()
    };
    let car = carrier();
    let mut out: Vec<JsValue> = vec![];
    if !too_many {
        for q in &list {
            for o in &outlines {
                sv(&car, "points", copy_pts(&get(o, "pts")));
                place(aj, q, &car);
                out.push(obj(&[("pts", get(&car, "points")), ("closed", get(o, "closed"))]));
            }
        }
    }
    let l = lp();
    sv(&l, "paths", ja(&out));
    sv(&l, "dots", if center.is_truthy() { ja(&[center]) } else { Array::new() });
    if too_many {
        p_info(p, &tv("array.tooMany", &[("max", MAX_SETS.into())]), Some(true));
        return;
    }
    let bed = hc("bedSizeMm", &[]);
    let m = mm();
    let (bw, bh) = (n(&bed, "w") * m + 0.01, n(&bed, "h") * m + 0.01);
    let off = out.iter().chain(base.iter()).any(|q| {
        arr(&get(q, "pts")).iter().any(|k| {
            let (x, y) = (n(k, "x"), n(k, "y"));
            x < -0.01 || y < -0.01 || x > bw || y > bh
        })
    });
    let k = (list.len() as f64).into();
    p_info(p, &if off { tv("array.offBed", &[("n", k)]) } else { tv("array.info", &[("n", k)]) }, Some(off));
    redraw();
}

// ------------------------------------------------------------------ Auf Strecke verteilen und Perforation

fn path_length(q: &JsValue) -> f64 {
    let p = arr(&get(q, "pts"));
    let mut s = 0.0;
    for i in 1..p.len() {
        s += Math::hypot(n(&p[i], "x") - n(&p[i - 1], "x"), n(&p[i], "y") - n(&p[i - 1], "y"));
    }
    s
}

/// Die Strecke ist die längste offene Linie der Auswahl, sonst die längste geschlossene; alles andere wird verteilt
fn split_path_and_parts(sel: &[JsValue]) -> Option<(JsValue, Vec<JsValue>)> {
    let in_group = |s: &JsValue| {
        let g = get(s, "groupId");
        sel.iter().filter(|o| get(o, "groupId").is_truthy() && get(o, "groupId") == g).count() > 1
    };
    let score = |s: &JsValue| {
        let q = at(&hc("shapeToPaths", &[s.clone()]), 0);
        if q.is_truthy() {
            (if get(&q, "closed").is_truthy() { 0.0 } else { 1e12 }) + path_length(&q)
        } else {
            -1.0
        }
    };
    let mut path: Option<JsValue> = None;
    for s in sel.iter().filter(|s| ty(s) != "image" && !in_group(s)) {
        path = match path {
            Some(a) if !(score(s) > score(&a)) => Some(a),
            _ => Some(s.clone()),
        };
    }
    let path = path?;
    let parts: Vec<JsValue> = sel.iter().filter(|s| **s != path).cloned().collect();
    (!parts.is_empty()).then_some((path, parts))
}

fn open_copies_on_path_dialog() {
    let sel = selected();
    let Some((path, parts)) = split_path_and_parts(&sel) else {
        log(&t("pathcopy.selectFirst"));
        return;
    };
    let q = at(&hc("shapeToPaths", &[path]), 0);
    let b = hc("groupBounds", &[ja(&parts).into()]);
    let from = ((n(&b, "minX") + n(&b, "maxX")) / 2.0, (n(&b, "minY") + n(&b, "maxY")) / 2.0);
    let o = merged(PATHCOPY_KEY, obj(&[("count", 8.into()), ("rotate", true.into()), ("remove", true.into())]));
    let count_of = |p: &JsValue| Math::max(1.0, Math::min(MAX_SETS, round(p_num(p, "#pc-count", Some(1.0)))));
    // Rust rechnet die Stellen auf dem Pfad (pathops.rs, op "spots"), sonst perforate.ts
    let rust_q = hc("rustPath", &[q.clone()]);
    let panel = shared();
    let closed = Rc::new(Cell::new(false));
    let applying = Rc::new(Cell::new(false));
    let parts = Rc::new(parts);
    let place_for = move |spot: &JsValue, first: f64, rotate: bool, s: &JsValue| {
        let (x, y) = (n(spot, "x"), n(spot, "y"));
        hc("translateShape", &[s.clone(), (x - from.0).into(), (y - from.1).into()]);
        if rotate {
            hc("rotateShape", &[s.clone(), x.into(), y.into(), (n(spot, "angle") - first).into()]);
        }
    };
    let show = {
        let (panel, closed, parts, q) = (panel.clone(), closed.clone(), parts.clone(), q.clone());
        f1(move |list| {
            let p = panel.borrow().clone();
            if !p.is_truthy() || closed.get() {
                return JsValue::UNDEFINED;
            }
            let list = arr(&list);
            let rotate = p_check(&p, "#pc-rotate");
            let base: Vec<JsValue> = parts.iter().flat_map(outline_of).collect();
            let mut out: Vec<JsValue> = vec![];
            if pts_count(&base) * list.len() as f64 <= MAX_PREVIEW_POINTS {
                let first = list.first().map(|f| get(f, "angle")).filter(|a| !a.is_null() && !a.is_undefined());
                let first = first.map(|a| jnum(&a)).unwrap_or(0.0);
                let car = carrier();
                for spot in &list {
                    for k in &base {
                        sv(&car, "points", copy_pts(&get(k, "pts")));
                        place_for(spot, first, rotate, &car);
                        out.push(obj(&[("pts", get(&car, "points")), ("closed", get(k, "closed"))]));
                    }
                }
            }
            sv(&lp(), "paths", ja(&out));
            p_info(
                &p,
                &tv("pathcopy.info", &[("n", (list.len() as f64).into()), ("l", fixed(path_length(&q) / mm(), 0).into())]),
                None,
            );
            redraw();
            JsValue::UNDEFINED
        })
    };
    let (q1, q2) = (q.clone(), rust_q.clone());
    let calc = hc(
        "dialogCalc",
        &[
            "path_op_check".into(),
            f1(move |count| obj(&[("job", obj(&[("op", "spots".into()), ("path", q2.clone()), ("count", count)]))])),
            f1(move |count| {
                let sp = hc("spotsOnPath", &[get(&q1, "pts"), get(&q1, "closed"), count]);
                arr(&sp)
                    .iter()
                    .map(|s| obj(&[("x", get(s, "x")), ("y", get(s, "y")), ("angle", get(s, "angle"))]))
                    .collect::<Array>()
                    .into()
            }),
            show,
        ],
    );
    let on_change = {
        let (panel, calc) = (panel.clone(), calc.clone());
        f1(move |p| {
            *panel.borrow_mut() = p.clone();
            mcall(&calc, "request", &[count_of(&p).into()]);
            JsValue::UNDEFINED
        })
    };
    let on_close = {
        let (closed, calc) = (closed.clone(), calc.clone());
        f0(move || {
            closed.set(true);
            mcall(&calc, "close", &[]);
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (calc, closed, applying, parts) = (calc.clone(), closed.clone(), applying.clone(), parts.clone());
        f1(move |p| {
            let (calc, closed, applying, parts) = (calc.clone(), closed.clone(), applying.clone(), parts.clone());
            promise_now(async move {
                if applying.get() {
                    return Ok(false.into());
                }
                mcall(&calc, "request", &[count_of(&p).into()]);
                let got = settle(&calc, &applying).await?;
                if closed.get() {
                    return Ok(JsValue::UNDEFINED);
                }
                if !got.is_truthy() {
                    return Ok(false.into());
                }
                let list = arr(&get(&got, "r"));
                let (rotate, remove) = (p_check(&p, "#pc-rotate"), p_check(&p, "#pc-remove"));
                if list.is_empty() {
                    return Ok(false.into());
                }
                store_json(
                    PATHCOPY_KEY,
                    &obj(&[("count", (list.len() as f64).into()), ("rotate", rotate.into()), ("remove", remove.into())]),
                );
                let st = app();
                let mut copies: Vec<JsValue> = vec![];
                let first = n(&list[0], "angle");
                for spot in &list {
                    let set = arr(&hc("makeCopies", &[ja(&parts).into(), 0.into()]));
                    for s in &set {
                        place_for(spot, first, rotate, s);
                    }
                    copies.extend(set);
                }
                let gone = set_of(if remove { parts.iter().map(|s| get(s, "id")).collect::<Vec<_>>() } else { vec![] });
                let keep: Vec<JsValue> = arr(&get(&st, "shapes")).into_iter().filter(|s| !gone.has(&get(s, "id"))).collect();
                sv(&st, "shapes", ja(&keep.into_iter().chain(copies.iter().cloned()).collect::<Vec<_>>()));
                sv(&st, "selectedShapeIds", crate::edcmd::ids_of(&copies));
                log(&tv("pathcopy.done", &[("n", (list.len() as f64).into())]));
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    let items = ja(&[
        hint(&tv("pathcopy.scope", &[("n", (parts.len() as f64).into())])),
        num_item(&t("array.count"), "pc-count", &jstr(&get(&o, "count")), "1", Some("1"), Some(&js_str(MAX_SETS))),
        check_item(&t("pathcopy.rotate"), "pc-rotate", get(&o, "rotate").is_truthy()),
        check_item(&t("pathcopy.remove"), "pc-remove", get(&o, "remove").is_truthy()),
    ]);
    open_panel("pathcopy-panel", "copiesOnPath", &t("pathcopy.title"), &format!("✔ {}", t("pathcopy.run")), Some(items), on_change, on_ok, Some(on_close));
}

fn open_perforate_dialog() {
    let sel: Vec<JsValue> = selected().into_iter().filter(|s| ty(s) != "image").collect();
    if sel.is_empty() {
        log(&t("perf.selectFirst"));
        return;
    }
    let o = merged(PERF_KEY, obj(&[("cut", 5.into()), ("gap", 1.into())]));
    let sizes = |p: &JsValue| {
        let m = mm();
        obj(&[
            ("cut", (Math::max(0.1, p_num(p, "#pf-cut", Some(5.0))) * m).into()),
            ("gap", (Math::max(0.05, p_num(p, "#pf-gap", Some(1.0))) * m).into()),
        ])
    };
    // Rust teilt die Linien (pathops.rs, op "perforateEach": je Form ihre Teile), sonst perforate.ts
    let for_rust: Array = sel
        .iter()
        .map(|s| JsValue::from(paths_of(s).iter().map(|q| hc("rustPath", &[q.clone()])).collect::<Array>()))
        .collect();
    let tp = shared();
    let closed = Rc::new(Cell::new(false));
    let applying = Rc::new(Cell::new(false));
    let sel = Rc::new(sel);
    let show = {
        let (tp, closed) = (tp.clone(), closed.clone());
        f1(move |each| {
            let p = tp.borrow().clone();
            if !p.is_truthy() || closed.get() {
                return JsValue::UNDEFINED;
            }
            let each = arr(&each);
            let k = each.iter().fold(0.0, |c, x| c + len(x));
            let too_many = k > MAX_PIECES;
            let paths: Array = if too_many {
                Array::new()
            } else {
                each.iter().flat_map(|x| arr(x).into_iter().map(|pts| obj(&[("pts", pts), ("closed", false.into())]))).collect()
            };
            sv(&lp(), "paths", paths);
            let text = if too_many { tv("perf.tooMany", &[("max", MAX_PIECES.into())]) } else { tv("perf.info", &[("n", k.into())]) };
            p_info(&p, &text, Some(too_many));
            redraw();
            JsValue::UNDEFINED
        })
    };
    let s2 = sel.clone();
    let nsel = sel.len() as f64;
    let calc = hc(
        "dialogCalc",
        &[
            "path_op_check".into(),
            f1(move |z| {
                let job = obj(&[("op", "perforateEach".into()), ("shapes", for_rust.clone().into())]);
                Object::assign(job.unchecked_ref::<Object>(), z.unchecked_ref::<Object>());
                obj(&[("job", job)])
            }),
            f1(move |z| {
                s2.iter()
                    .map(|s| {
                        JsValue::from(
                            paths_of(s)
                                .iter()
                                .flat_map(|q| arr(&hc("perforate", &[get(q, "pts"), get(q, "closed"), get(&z, "cut"), get(&z, "gap")])))
                                .collect::<Array>(),
                        )
                    })
                    .collect::<Array>()
                    .into()
            }),
            show,
            obj(&[("usable", f1(move |r| (Array::is_array(&r) && len(&r) == nsel).into()))]),
        ],
    );
    let on_change = {
        let (tp, calc) = (tp.clone(), calc.clone());
        f1(move |p| {
            *tp.borrow_mut() = p.clone();
            mcall(&calc, "request", &[sizes(&p)]);
            JsValue::UNDEFINED
        })
    };
    let on_close = {
        let (closed, calc) = (closed.clone(), calc.clone());
        f0(move || {
            closed.set(true);
            mcall(&calc, "close", &[]);
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (calc, closed, applying, sel) = (calc.clone(), closed.clone(), applying.clone(), sel.clone());
        f1(move |p| {
            let (calc, closed, applying, sel) = (calc.clone(), closed.clone(), applying.clone(), sel.clone());
            promise_now(async move {
                if applying.get() {
                    return Ok(false.into());
                }
                mcall(&calc, "request", &[sizes(&p)]);
                let got = settle(&calc, &applying).await?;
                if closed.get() {
                    return Ok(JsValue::UNDEFINED);
                }
                if !got.is_truthy() {
                    return Ok(false.into());
                }
                let r = get(&got, "r");
                let all: Vec<(JsValue, JsValue)> = sel.iter().enumerate().map(|(k, s)| (s.clone(), at(&r, k as u32))).collect();
                if all.iter().fold(0.0, |c, (_, parts)| c + len(parts)) > MAX_PIECES {
                    return Ok(false.into());
                }
                store_json(
                    PERF_KEY,
                    &obj(&[("cut", p_num(&p, "#pf-cut", Some(5.0)).into()), ("gap", p_num(&p, "#pf-gap", Some(1.0)).into())]),
                );
                let st = app();
                let mut made: Vec<JsValue> = vec![];
                for (s, parts) in &all {
                    let group_id = format!("perf-{}", jstr(&hc("newId", &[])));
                    let keep = Object::new();
                    let put = |k: &str, v: JsValue| {
                        let _ = Reflect::set(&keep, &k.into(), &v);
                    };
                    if get(s, "laserLayerId").is_truthy() {
                        put("laserLayerId", get(s, "laserLayerId"));
                    }
                    if !get(s, "millingDepth").is_undefined() {
                        put("millingDepth", get(s, "millingDepth"));
                    }
                    if get(s, "toolId").is_truthy() {
                        put("toolId", get(s, "toolId"));
                    }
                    if get(s, "source").is_truthy() {
                        put("source", get(s, "source"));
                    }
                    put("groupId", group_id.as_str().into());
                    for pts in arr(parts) {
                        let p2: Array = arr(&pts).iter().map(|c| obj(&[("x", get(c, "x")), ("y", get(c, "y"))])).collect();
                        made.push(hc("createPolyline", &[p2.into(), false.into(), "on-line".into(), keep.clone().into()]));
                    }
                }
                let gone = set_of(sel.iter().map(|s| get(s, "id")));
                let keep: Vec<JsValue> = arr(&get(&st, "shapes")).into_iter().filter(|s| !gone.has(&get(s, "id"))).collect();
                sv(&st, "shapes", ja(&keep.into_iter().chain(made.iter().cloned()).collect::<Vec<_>>()));
                sv(&st, "selectedShapeIds", crate::edcmd::ids_of(&made));
                log(&tv("perf.done", &[("n", (made.len() as f64).into())]));
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    let items = ja(&[
        hint(&t("perf.hint")),
        num_item(&t("perf.cut"), "pf-cut", &jstr(&get(&o, "cut")), "0.5", Some("0.1"), None),
        num_item(&t("perf.gap"), "pf-gap", &jstr(&get(&o, "gap")), "0.1", Some("0.05"), None),
    ]);
    open_panel("perforate-panel", "perforate", &t("perf.title"), &format!("✔ {}", t("perf.run")), Some(items), on_change, on_ok, Some(on_close));
}

// ------------------------------------------------------------------ Form vereinfachen

fn open_simplify_dialog() {
    let list: Vec<JsValue> = selected().into_iter().filter(|s| ty(s) == "polyline" && len(&get(s, "points")) > 2.0).collect();
    if list.is_empty() {
        log(&t("simplify.select"));
        return;
    }
    let start = stored_num(SIMPLIFY_KEY, 0.05);
    let before = list.iter().fold(0.0, |a, s| a + len(&get(s, "points")));
    let tol_of = move |p: &JsValue| Math::max(0.001, p_num(p, "#sim-tol", Some(start))) * mm();
    // Rust vereinfacht (pathops.rs, op "simplify"), sonst simplify.ts; Rust bekommt Kopien der Punkte
    let rust_list: Array = list
        .iter()
        .map(|s| hc("rustPath", &[obj(&[("pts", get(s, "points")), ("closed", get(s, "closed"))])]))
        .collect();
    let tp = shared();
    let closed = Rc::new(Cell::new(false));
    let applying = Rc::new(Cell::new(false));
    let list = Rc::new(list);
    let show = {
        let (tp, closed, list) = (tp.clone(), closed.clone(), list.clone());
        f1(move |res| {
            let p = tp.borrow().clone();
            if !p.is_truthy() || closed.get() {
                return JsValue::UNDEFINED;
            }
            let res = arr(&res);
            let after = res.iter().fold(0.0, |a, q| a + len(q));
            let l = lp();
            let ghost: Array =
                list.iter().map(|s| obj(&[("pts", get(s, "points")), ("closed", get(s, "closed").is_truthy().into())])).collect();
            sv(&l, "ghost", ghost);
            let paths: Array = res
                .iter()
                .enumerate()
                .map(|(i, pts)| obj(&[("pts", pts.clone()), ("closed", get(&list[i], "closed").is_truthy().into())]))
                .collect();
            sv(&l, "paths", paths);
            let dots: Array = if after <= MAX_PREVIEW_DOTS { res.iter().flat_map(arr).collect() } else { Array::new() };
            sv(&l, "dots", dots);
            let pct = if before != 0.0 { round((1.0 - after / before) * 100.0) } else { 0.0 };
            p_info(&p, &tv("simplify.info", &[("before", before.into()), ("after", after.into()), ("pct", pct.into())]), None);
            redraw();
            JsValue::UNDEFINED
        })
    };
    let l2 = list.clone();
    let calc = hc(
        "dialogCalc",
        &[
            "path_op_check".into(),
            f1(move |tol| obj(&[("job", obj(&[("op", "simplify".into()), ("list", rust_list.clone().into()), ("tol", tol)]))])),
            f1(move |tol| {
                l2.iter()
                    .map(|s| hc("simplifyPath", &[get(s, "points"), get(s, "closed").is_truthy().into(), tol.clone()]))
                    .collect::<Array>()
                    .into()
            }),
            show,
        ],
    );
    let on_change = {
        let (tp, calc) = (tp.clone(), calc.clone());
        f1(move |p| {
            *tp.borrow_mut() = p.clone();
            mcall(&calc, "request", &[tol_of(&p).into()]);
            JsValue::UNDEFINED
        })
    };
    let on_close = {
        let (closed, calc) = (closed.clone(), calc.clone());
        f0(move || {
            closed.set(true);
            mcall(&calc, "close", &[]);
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (calc, closed, applying, list) = (calc.clone(), closed.clone(), applying.clone(), list.clone());
        f1(move |p| {
            let (calc, closed, applying, list) = (calc.clone(), closed.clone(), applying.clone(), list.clone());
            promise_now(async move {
                if applying.get() {
                    return Ok(false.into());
                }
                mcall(&calc, "request", &[tol_of(&p).into()]);
                let got = settle(&calc, &applying).await?;
                if closed.get() {
                    return Ok(JsValue::UNDEFINED);
                }
                if !got.is_truthy() {
                    return Ok(false.into());
                }
                let res = arr(&get(&got, "r"));
                let tol_mm = Math::max(0.001, p_num(&p, "#sim-tol", Some(start)));
                ls_set(SIMPLIFY_KEY, &js_str(tol_mm));
                let after = res.iter().fold(0.0, |a, q| a + len(q));
                for (i, s) in list.iter().enumerate() {
                    if len(&res[i]) == len(&get(s, "points")) {
                        continue;
                    }
                    sv(s, "points", res[i].clone());
                    del(s, "bez"); // die Griffe passen nicht mehr zu den neuen Punkten
                    hc("updatePolylineBounds", &[s.clone()]);
                }
                log(&tv("simplify.done", &[("before", before.into()), ("after", after.into())]));
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    let items = ja(&[
        hint(&tv("simplify.scope", &[("n", (list.len() as f64).into())])),
        num_item(&t("simplify.tol"), "sim-tol", &js_str(start), "0.01", Some("0.001"), None),
        item(&[
            ("k", "range".into()),
            ("id", "sim-range".into()),
            ("min", "-3".into()),
            ("max", "0.7".into()),
            ("step", "0.01".into()),
            ("value", js_str(Math::log10(start)).into()),
        ]),
        hint_small(&t("simplify.hint")),
    ]);
    open_panel("simplify-panel", "simplify", &t("simplify.title"), &format!("✔ {}", t("simplify.run")), Some(items), on_change, on_ok, Some(on_close));
    let panel = byid_el("simplify-panel");
    let num = mcall(&panel, "querySelector", &["#sim-tol".into()]);
    let range = mcall(&panel, "querySelector", &["#sim-range".into()]);
    let (n1, r1) = (num.clone(), range.clone());
    crate::edcmd::listen(&range, "input", move |_| {
        let v = Math::pow(10.0, jnum(&get(&r1, "value")));
        let pr = js_sys::Number::from(v).to_precision(2).map(String::from).unwrap_or_default();
        sv(&n1, "value", js_str(jnum(&pr.into())));
    });
    let n2 = num.clone();
    crate::edcmd::listen(&num, "input", move |_| {
        let v = js_sys::parse_float(&jstr(&get(&n2, "value")));
        if v > 0.0 {
            sv(&range, "value", js_str(Math::log10(v)));
        }
    });
}

// ------------------------------------------------------------------ Startpunkt und Richtung

fn contour_of(s: &JsValue) -> bool {
    ty(s) != "image" && paths_of(s).iter().any(|q| len(&get(q, "pts")) >= 2.0)
}
fn first_closed(s: &JsValue) -> JsValue {
    get(&at(&hc("shapeToPaths", &[s.clone()]), 0), "closed")
}

/// Richtung umdrehen: gegenüber dem, was gerade gilt, und ab dann fest
fn reverse_direction() {
    let list: Vec<JsValue> = selected().into_iter().filter(contour_of).collect();
    if list.is_empty() {
        log(&t("cut.select"));
        return;
    }
    let kind = hc("machineKind", &[]);
    for s in &list {
        let e = crate::cutset::cut_effective_direction(s, &at(&hc("shapeToPaths", &[s.clone()]), 0), &kind.as_string().unwrap_or_default());
        let d = if get(&e, "closed").is_truthy() {
            if get(&e, "ccw").is_truthy() {
                "cw"
            } else {
                "ccw"
            }
        } else if get(&e, "forward").is_truthy() {
            "reverse"
        } else {
            "forward"
        };
        sv(s, "cutDir", d);
    }
    log(&tv("cut.reversed", &[("n", (list.len() as f64).into())]));
    commit();
}

fn open_cut_start_dialog() {
    let list: Vec<JsValue> = selected().into_iter().filter(contour_of).collect();
    if list.is_empty() {
        log(&t("cut.select"));
        return;
    }
    let kind = hc("machineKind", &[]);
    let any_closed = list.iter().any(|s| first_closed(s).is_truthy());
    let any_open = list.iter().any(|s| !first_closed(s).is_truthy());
    // Stand im Fenster; erst OK schreibt in die Formen
    let starts = Map::new();
    let dirs = Map::new();
    for s in &list {
        starts.set(&get(s, "id"), &hc("cutStartOf", &[s.clone()]));
    }
    for s in &list {
        dirs.set(&get(s, "id"), &hc("cutDirOf", &[s.clone()]));
    }
    let first = |open: bool| -> String {
        match list.iter().find(|q| first_closed(q) != JsValue::from(open)) {
            Some(s) => jstr(&or(hc("cutDirOf", &[s.clone()]), "".into())),
            None => String::new(),
        }
    };
    let select = |id: &str, label: String, opts: &[(&str, String)], val: String| {
        let o: Array = opts
            .iter()
            .map(|(v, l)| JsValue::from(ja(&[JsValue::from(*v), JsValue::from(l.as_str()), JsValue::from(*v == val)])))
            .collect();
        item(&[("k", "select".into()), ("label", label.into()), ("id", id.into()), ("w", "160px".into()), ("opts", o.into())])
    };
    let mut items = vec![hint(&tv("cut.hint", &[("n", (list.len() as f64).into())]))];
    if any_closed {
        items.push(select(
            "cut-closed",
            t("cut.dirClosed"),
            &[("", t("cut.auto")), ("cw", t("cut.cw")), ("ccw", t("cut.ccw"))],
            first(false),
        ));
    }
    if any_open {
        items.push(select(
            "cut-open",
            t("cut.dirOpen"),
            &[("", t("cut.auto")), ("forward", t("cut.forward")), ("reverse", t("cut.reverse"))],
            first(true),
        ));
    }
    items.push(item(&[("k", "btn".into()), ("id", "cut-reset".into()), ("cls", "btn-secondary".into()), ("text", t("cut.reset").into())]));
    items.push(hint_small(&t(&format!("cut.rule.{}", jstr(&kind)))));
    let list = Rc::new(list);
    /// Zustand aus dem Fenster auf einen Klon rechnen (für Pfeil und Anzeige)
    fn preview(s: &JsValue, starts: &Map, dirs: &Map) -> JsValue {
        let copy: JsValue = spread(s).into();
        let id = get(s, "id");
        let (d, f) = (dirs.get(&id), starts.get(&id));
        if d.is_truthy() {
            sv(&copy, "cutDir", d);
        } else {
            del(&copy, "cutDir");
        }
        if !f.is_null() && !f.is_undefined() {
            sv(&copy, "cutStart", f);
        } else {
            del(&copy, "cutStart");
        }
        copy
    }
    let panel = shared();
    let click = {
        let (list, starts, dirs, panel) = (list.clone(), starts.clone(), dirs.clone(), panel.clone());
        Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            let c = st(|s| s.canvas.clone());
            if !c.is_truthy() || get(&e, "target") != c || get(&e, "button") != 0 {
                return;
            }
            mcall(&e, "stopPropagation", &[]);
            mcall(&e, "preventDefault", &[]);
            let at_pt = world_at(&c, &e);
            let (ax, ay) = (n(&at_pt, "x"), n(&at_pt, "y"));
            // nächste ausgewählte Kontur
            let mut best: Option<JsValue> = None;
            let mut best_d = f64::INFINITY;
            for s in list.iter() {
                let d = jnum(&hc("distanceToShape", &[ax.into(), ay.into(), s.clone()]));
                if d < best_d {
                    best_d = d;
                    best = Some(s.clone());
                }
            }
            let Some(best) = best.filter(|_| !(best_d > jnum(&hc("screenDist", &[14.into()])))) else {
                log(&t("cut.missed"));
                return;
            };
            let p = at(&hc("shapeToPaths", &[best.clone()]), 0);
            let pts = get(&p, "pts");
            if get(&p, "closed").is_truthy() {
                starts.set(&get(&best, "id"), &crate::cutset::cut_fraction_at(&pts, true, &at_pt).into());
            } else {
                // offene Linie: Start = das nähere Ende, daraus folgt die Richtung
                let a = at(&pts, 0);
                let b = at(&pts, (len(&pts) - 1.0) as u32);
                let da = Math::hypot(n(&a, "x") - ax, n(&a, "y") - ay);
                let db = Math::hypot(n(&b, "x") - ax, n(&b, "y") - ay);
                dirs.set(&get(&best, "id"), &(if da <= db { "forward" } else { "reverse" }).into());
                let sel = mcall(&doc(), "querySelector", &["#cut-open".into()]);
                if sel.is_truthy() && list.len() == 1 {
                    sv(&sel, "value", dirs.get(&get(&best, "id")));
                }
            }
            mcall(&get(&panel.borrow(), "el"), "dispatchEvent", &[change_event()]);
        })
        .into_js_value()
    };
    let on_change = {
        let (list, starts, dirs, kind) = (list.clone(), starts.clone(), dirs.clone(), kind.clone());
        f1(move |p| {
            let l = lp();
            sv(&l, "hideMarksOf", js_sys::Set::new(&crate::edcmd::ids_of(&list)));
            let marks: Array = list
                .iter()
                .filter_map(|s| {
                    let q = preview(s, &starts, &dirs);
                    let m = crate::cutset::cut_mark_of(&q, &at(&hc("shapeToPaths", &[q.clone()]), 0), &kind.as_string().unwrap_or_default());
                    m.is_truthy().then_some(m)
                })
                .collect();
            sv(&l, "marks", marks);
            if kind == "mill" && list.len() == 1 && first_closed(&list[0]).is_truthy() {
                let copy = preview(&list[0], &starts, &dirs);
                let ccw = crate::cutset::cut_effective_direction(&copy, &at(&hc("shapeToPaths", &[copy.clone()]), 0), "mill");
                let climb = crate::cutset::cut_is_climb(&or(get(&copy, "millingMode"), "outside".into()).as_string().unwrap_or_default(), get(&ccw, "ccw").is_truthy());
                let text = if climb.is_null() {
                    String::new()
                } else {
                    t(if climb.is_truthy() { "cut.runsClimb" } else { "cut.runsConv" })
                };
                p_info(&p, &text, None);
            }
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (list, starts, dirs) = (list.clone(), starts.clone(), dirs.clone());
        f1(move |_| {
            for s in list.iter() {
                let copy = preview(s, &starts, &dirs);
                if get(&copy, "cutDir").is_truthy() {
                    sv(s, "cutDir", get(&copy, "cutDir"));
                } else {
                    del(s, "cutDir");
                }
                if !get(&copy, "cutStart").is_undefined() {
                    sv(s, "cutStart", get(&copy, "cutStart"));
                } else {
                    del(s, "cutStart");
                }
            }
            log(&tv("cut.done", &[("n", (list.len() as f64).into())]));
            commit();
            JsValue::UNDEFINED
        })
    };
    let win: JsValue = js_sys::global().into();
    let on_close = {
        let (win, click) = (win.clone(), click.clone());
        f0(move || {
            mcall(&win, "removeEventListener", &["mousedown".into(), click.clone(), true.into()]);
            JsValue::UNDEFINED
        })
    };
    let p = open_panel(
        "cut-start-panel",
        "cutStart",
        &t("cut.title"),
        &format!("✔ {}", t("topath.run")),
        Some(ja(&items)),
        on_change,
        on_ok,
        Some(on_close),
    );
    *panel.borrow_mut() = p.clone();
    mcall(&win, "addEventListener", &["mousedown".into(), click, true.into()]);
    // Die Auswahlfelder gelten für alle Konturen der Art, sobald man sie ändert (vorher behält jede ihre eigene Richtung)
    let el = get(&p, "el");
    for (id, closed) in [("#cut-closed", true), ("#cut-open", false)] {
        let target = mcall(&el, "querySelector", &[id.into()]);
        if !target.is_truthy() {
            continue;
        }
        let (list, dirs) = (list.clone(), dirs.clone());
        let cb = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            let v = get(&get(&e, "target"), "value");
            for s in list.iter() {
                if first_closed(s) == JsValue::from(closed) {
                    dirs.set(&get(s, "id"), &or(v.clone(), JsValue::NULL));
                }
            }
        })
        .into_js_value();
        mcall(&target, "addEventListener", &["change".into(), cb, true.into()]);
    }
    let reset = mcall(&el, "querySelector", &["#cut-reset".into()]);
    crate::edcmd::listen(&reset, "click", move |_| {
        for s in list.iter() {
            starts.set(&get(s, "id"), &JsValue::NULL);
            dirs.set(&get(s, "id"), &JsValue::NULL);
        }
        for id in ["#cut-closed", "#cut-open"] {
            let x = mcall(&el, "querySelector", &[id.into()]);
            if x.is_truthy() {
                sv(&x, "value", "");
            }
        }
        mcall(&el, "dispatchEvent", &[change_event()]);
    });
}

// ------------------------------------------------------------------ Scheren

fn open_shear_dialog() {
    let list: Vec<JsValue> = selected().into_iter().filter(|s| ty(s) != "image" && !paths_of(s).is_empty()).collect();
    if list.is_empty() {
        log(&t("shear.select"));
        return;
    }
    let skipped = selected().len() as f64 - list.len() as f64;
    let b = hc("groupBounds", &[ja(&list).into()]);
    let cx = (n(&b, "minX") + n(&b, "maxX")) / 2.0;
    let cy = (n(&b, "minY") + n(&b, "maxY")) / 2.0;
    let read = |p: &JsValue| {
        let clamp = |v: f64| Math::max(-SHEAR_MAX_DEG, Math::min(SHEAR_MAX_DEG, v));
        (
            Math::tan((clamp(p_num(p, "#sh-x", None)) * PI) / 180.0),
            Math::tan((clamp(p_num(p, "#sh-y", None)) * PI) / 180.0),
        )
    };
    let list = Rc::new(list);
    let l1 = list.clone();
    let on_change = f1(move |p| {
        let (shx, shy) = read(&p);
        let paths: Array = l1
            .iter()
            .flat_map(|s| {
                paths_of(s).into_iter().map(|q| {
                    let pts: Array = arr(&get(&q, "pts"))
                        .iter()
                        .map(|k| {
                            let (x, y) = (n(k, "x"), n(k, "y"));
                            pt(x + shx * (y - cy), y + shy * (x - cx))
                        })
                        .collect();
                    obj(&[("closed", get(&q, "closed")), ("pts", pts.into())])
                })
            })
            .collect();
        sv(&lp(), "paths", paths);
        p_info(&p, &if skipped != 0.0 { tv("shear.imagesSkipped", &[("n", skipped.into())]) } else { String::new() }, None);
        JsValue::UNDEFINED
    });
    let on_ok = f1(move |p| {
        let (shx, shy) = read(&p);
        let falsy = |v: f64| v == 0.0 || v.is_nan();
        if falsy(shx) && falsy(shy) {
            return JsValue::UNDEFINED;
        }
        for s in list.iter() {
            hc("shearShape", &[s.clone(), cx.into(), cy.into(), shx.into(), shy.into()]);
        }
        log(&tv("shear.done", &[("n", (list.len() as f64).into())]));
        commit();
        JsValue::UNDEFINED
    });
    let max = js_str(SHEAR_MAX_DEG);
    let items = ja(&[
        num_item(&t("shear.x"), "sh-x", "15", "1", Some(&format!("-{max}")), Some(&max)),
        num_item(&t("shear.y"), "sh-y", "0", "1", Some(&format!("-{max}")), Some(&max)),
        hint_small(&t("shear.hint")),
    ]);
    open_panel("shear-panel", "shear", &t("shear.title"), &format!("✔ {}", t("topath.run")), Some(items), on_change, on_ok, None);
}

// ------------------------------------------------------------------ In Bild umwandeln

/// Vektoren auf eine Leinwand malen: geschlossene Konturen gefüllt (Gerade/Ungerade, Löcher bleiben frei), offene als Strich
fn paint_vectors(list: &[JsValue], plan: &JsValue, fill: bool, stroke_px: f64) -> JsValue {
    let c = mcall(&doc(), "createElement", &["canvas".into()]);
    sv(&c, "width", get(plan, "pw"));
    sv(&c, "height", get(plan, "ph"));
    let ctx = mcall(&c, "getContext", &["2d".into()]);
    sv(&ctx, "fillStyle", "#fff");
    mcall(&ctx, "fillRect", &[0.into(), 0.into(), get(plan, "pw"), get(plan, "ph")]);
    sv(&ctx, "fillStyle", "#000");
    sv(&ctx, "strokeStyle", "#000");
    sv(&ctx, "lineWidth", stroke_px);
    sv(&ctx, "lineCap", "round");
    sv(&ctx, "lineJoin", "round");
    let trace = |q: &JsValue| {
        for (i, k) in arr(&get(q, "pts")).iter().enumerate() {
            let px = mcall(plan, "toPixel", &[get(k, "x"), get(k, "y")]);
            mcall(&ctx, if i == 0 { "moveTo" } else { "lineTo" }, &[get(&px, "x"), get(&px, "y")]);
        }
        if get(q, "closed").is_truthy() {
            mcall(&ctx, "closePath", &[]);
        }
    };
    let paths: Vec<JsValue> = list.iter().flat_map(paths_of).filter(|q| len(&get(q, "pts")) >= 2.0).collect();
    if fill {
        mcall(&ctx, "beginPath", &[]);
        paths.iter().filter(|q| get(q, "closed").is_truthy()).for_each(trace);
        mcall(&ctx, "fill", &["evenodd".into()]);
    }
    mcall(&ctx, "beginPath", &[]);
    paths.iter().filter(|q| !fill || !get(q, "closed").is_truthy()).for_each(trace);
    mcall(&ctx, "stroke", &[]);
    c
}

fn open_to_image_dialog() {
    let list: Vec<JsValue> =
        selected().into_iter().filter(|s| ty(s) != "image" && paths_of(s).iter().any(|q| len(&get(q, "pts")) >= 2.0)).collect();
    if list.is_empty() {
        log(&t("toimg.select"));
        return;
    }
    let b = hc("groupBounds", &[ja(&list).into()]);
    let saved = ls_get(TOIMAGE_KEY)
        .filter(|s| !s.is_empty())
        .map(|s| JSON::parse(&s).unwrap_or_else(|_| Object::new().into()))
        .unwrap_or_else(|| Object::new().into());
    let read = |p: &JsValue| {
        (
            Math::max(10.0, p_num(p, "#ti-dpi", Some(254.0))),
            p_check(p, "#ti-fill"),
            Math::max(0.01, p_num(p, "#ti-stroke", Some(0.2))),
            p_check(p, "#ti-keep"),
        )
    };
    let nn = |v: JsValue, d: f64| if v.is_null() || v.is_undefined() { js_str(d) } else { jstr(&v) };
    let items = ja(&[
        num_item(&t("toimg.dpi"), "ti-dpi", &nn(get(&saved, "dpi"), 254.0), "10", Some("10"), None),
        num_item(&t("toimg.stroke"), "ti-stroke", &nn(get(&saved, "stroke"), 0.2), "0.05", Some("0.01"), None),
        check_item(&t("toimg.fill"), "ti-fill", get(&saved, "fill") != JsValue::FALSE),
        check_item(&t("toimg.keep"), "ti-keep", get(&saved, "keep").is_truthy()),
        item(&[
            ("k", "canvas".into()),
            ("id", "ti-preview".into()),
            ("w", "288".into()),
            ("h", "120".into()),
            ("style", "width:100%;background:#fff;border:1px solid var(--border-color);border-radius:6px;".into()),
        ]),
    ]);
    let timer = Rc::new(Cell::new(0.0));
    let list = Rc::new(list);
    let win: JsValue = js_sys::global().into();
    let on_change = {
        let (timer, list, b, win) = (timer.clone(), list.clone(), b.clone(), win.clone());
        f1(move |p| {
            let (dpi, fill, stroke, _) = read(&p);
            let plan = hc("rasterPlan", &[b.clone(), dpi.into()]);
            if get(&plan, "limited").is_truthy() {
                let text = tv(
                    "toimg.limited",
                    &[("w", get(&plan, "pw")), ("h", get(&plan, "ph")), ("dpi", round(n(&plan, "dpi")).into())],
                );
                p_info(&p, &text, Some(true));
            } else {
                let text = tv(
                    "toimg.info",
                    &[("w", get(&plan, "pw")), ("h", get(&plan, "ph")), ("step", fixed(n(&plan, "intervalMm"), 3).into())],
                );
                p_info(&p, &text, None);
            }
            mcall(&win, "clearTimeout", &[timer.get().into()]);
            let (list, b, p) = (list.clone(), b.clone(), p.clone());
            let cb = Closure::once_into_js(move || {
                if !byid_el("to-image-panel").is_truthy() {
                    return;
                }
                // Vorschau klein rechnen, Bild in die Leinwand einpassen
                let small = hc("rasterPlan", &[b, 60.into()]);
                let src = paint_vectors(&list, &small, fill, Math::max(1.0, (stroke * n(&small, "dpi")) / 25.4));
                let pv = p_el(&p, "#ti-preview");
                let ctx = mcall(&pv, "getContext", &["2d".into()]);
                sv(&ctx, "fillStyle", "#fff");
                mcall(&ctx, "fillRect", &[0.into(), 0.into(), get(&pv, "width"), get(&pv, "height")]);
                let (pw, ph, sw, sh) = (n(&pv, "width"), n(&pv, "height"), n(&src, "width"), n(&src, "height"));
                let k = Math::min(pw / sw, ph / sh);
                mcall(
                    &ctx,
                    "drawImage",
                    &[src, ((pw - sw * k) / 2.0).into(), ((ph - sh * k) / 2.0).into(), (sw * k).into(), (sh * k).into()],
                );
            });
            timer.set(jnum(&mcall(&win, "setTimeout", &[cb, 120.into()])));
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (list, b) = (list.clone(), b.clone());
        f1(move |p| {
            let (list, b) = (list.clone(), b.clone());
            promise_now(async move {
                let (dpi, fill, stroke, keep) = read(&p);
                let plan = hc("rasterPlan", &[b.clone(), dpi.into()]);
                store_json(
                    TOIMAGE_KEY,
                    &obj(&[("dpi", dpi.into()), ("fill", fill.into()), ("stroke", stroke.into()), ("keep", keep.into())]),
                );
                let canvas = paint_vectors(&list, &plan, fill, Math::max(1.0, (stroke * n(&plan, "dpi")) / 25.4));
                let mut res: Option<Function> = None;
                let pr = Promise::new(&mut |r, _| res = Some(r));
                if let Some(r) = res {
                    mcall(&canvas, "toBlob", &[r.into(), "image/png".into()]);
                }
                let blob = aw(pr.into()).await?;
                if !blob.is_truthy() {
                    p_info(&p, &t("toimg.failed"), Some(true));
                    return Ok(false.into());
                }
                let m = mm();
                let width_mm = (n(&b, "maxX") - n(&b, "minX")) / m;
                let buf = aw(mcall(&blob, "arrayBuffer", &[])).await?;
                let bytes = js_sys::Uint8Array::new(&buf);
                let shape = aw(call(
                    "createImageShape",
                    &[
                        "vectors.png".into(),
                        bytes.into(),
                        width_mm.into(),
                        (n(&b, "minX") / m).into(),
                        (n(&b, "minY") / m).into(),
                        get(&plan, "pw"),
                    ],
                )?)
                .await?;
                sv(&shape, "source", t("toimg.source"));
                // Vektorgrafik: harte Kanten statt Foto-Raster; im Gravur-Fenster lässt sich das wie bei jedem Bild ändern
                let img = spread(&get(&shape, "img"));
                for (k, v) in [
                    ("preset", JsValue::from("bw")),
                    ("raster", get(&hc("presetSettings", &["bw".into()]), "raster")),
                    ("adjust", spread(&hv("NO_ADJUST")).into()),
                    ("interval", get(&plan, "intervalMm")),
                ] {
                    let _ = Reflect::set(&img, &k.into(), &v);
                }
                sv(&shape, "img", img);
                if let Some(engrave) = arr(&hc("getLayers", &[])).into_iter().find(|l| get(l, "mode") == "fill") {
                    sv(&shape, "laserLayerId", get(&engrave, "id"));
                }
                let st = app();
                let gone = set_of(if keep { vec![] } else { list.to_vec() });
                let mut v: Vec<JsValue> = arr(&get(&st, "shapes")).into_iter().filter(|s| !gone.has(s)).collect();
                v.push(shape.clone());
                sv(&st, "shapes", ja(&v));
                sv(&st, "selectedShapeIds", ja(&[get(&shape, "id")]));
                log(&tv("toimg.done", &[("w", get(&plan, "pw")), ("h", get(&plan, "ph"))]));
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    let on_close = f0(move || {
        mcall(&win, "clearTimeout", &[timer.get().into()]);
        JsValue::UNDEFINED
    });
    open_panel("to-image-panel", "toImage", &t("toimg.title"), &format!("✔ {}", t("toimg.run")), Some(items), on_change, on_ok, Some(on_close));
}

// ------------------------------------------------------------------ Print & Cut, Platte ausrichten
// Diese Fenster schicken nichts an die Maschine: sie lesen nur die Position. Zum Anpeilen dient der vorhandene Testschuss,
// gefahren wird mit den normalen Jog-Knöpfen.

fn mm_txt(v: f64) -> String {
    fixed(v / mm(), 2)
}
fn deg_txt(f: &JsValue) -> String {
    fixed((n(f, "angle") * 180.0) / PI, 2)
}
fn center_of(s: &JsValue) -> JsValue {
    let b = hc("shapeBounds", &[s.clone()]);
    pt((n(&b, "minX") + n(&b, "maxX")) / 2.0, (n(&b, "minY") + n(&b, "maxY")) / 2.0)
}
/// parseFloat(p.$(id).value)
fn pf(p: &JsValue, id: &str) -> f64 {
    js_sys::parse_float(&jstr(&p_val(p, id)))
}
/// Zeichnung um die von Rust gerechnete Ausrichtung drehen und schieben
fn move_all(st: &JsValue, fit: &JsValue) {
    let c = get(fit, "center");
    for s in arr(&get(st, "shapes")) {
        hc("rotateShape", &[s.clone(), get(&c, "x"), get(&c, "y"), get(fit, "angle")]);
        hc("translateShape", &[s, get(fit, "dx"), get(fit, "dy")]);
    }
}
/// Ausrichten (editmath.rs, im Fenster als WebAssembly): `job` mit den Messpunkten, `probe` = Punkte zum Umrechnen.
/// Antwort { fit, problem, moved, order? }; ohne brauchbare Antwort keine – dann bewegt sich nichts
fn align(job: &[(&str, JsValue)], probe: &Array) -> Option<JsValue> {
    let mut all = job.to_vec();
    all.push(("unitsPerMm", mm().into()));
    all.push(("probe", probe.clone().into()));
    let r = hc("rustOnly", &["edit_math_check".into(), obj(&[("job", obj(&all))]), "align".into()]);
    (get(&r, "fit").is_truthy() && len(&get(&r, "moved")) == f64::from(probe.length())).then_some(r)
}
/// Umrisse der Formen für die Vorschau und alle ihre Punkte in einer Liste (so rechnet Rust sie in einem Aufruf um)
fn outlines_and_points(shapes: &[JsValue]) -> (Vec<JsValue>, Array) {
    let outlines: Vec<JsValue> = shapes.iter().flat_map(outline_of).collect();
    let pts: Array = outlines.iter().flat_map(|q| arr(&get(q, "pts"))).collect();
    (outlines, pts)
}
fn moved_outlines(outlines: &[JsValue], moved: &JsValue) -> Array {
    let mut it = arr(moved).into_iter();
    outlines
        .iter()
        .map(|q| {
            let pts: Array = it.by_ref().take(len(&get(q, "pts")) as usize).collect();
            obj(&[("closed", get(q, "closed")), ("pts", pts.into())])
        })
        .collect()
}
/// die vier Felder x1 y1 x2 y2 als zwei Punkte (Welt-Pixel); fehlt eins, keine
fn two_points(p: &JsValue) -> Option<(JsValue, JsValue)> {
    let m = mm();
    let v = ["#pc-x1", "#pc-y1", "#pc-x2", "#pc-y2"].map(|id| pf(p, id) * m);
    v.iter().all(|x| x.is_finite()).then(|| (pt(v[0], v[1]), pt(v[2], v[3])))
}

fn open_print_cut_dialog() {
    if hc("isPlasma", &[]).is_truthy() {
        open_plate_align_dialog();
        return;
    }
    if !hc("isLaser", &[]).is_truthy() {
        log(&t("pc.laserOnly"));
        return;
    }
    let marks: Vec<JsValue> = selected().into_iter().filter(|s| ty(s) != "image").collect();
    if marks.len() != 2 {
        log(&t("pc.select"));
        return;
    }
    let centres = ja(&[center_of(&marks[0]), center_of(&marks[1])]);
    let job = {
        let centres = centres.clone();
        move |b1: JsValue, b2: JsValue, probe: &Array| align(&[("op", "printCut".into()), ("marks", centres.clone().into()), ("b1", b1), ("b2", b2)], probe)
    };
    let job = Rc::new(job);
    // Reihenfolge der Marken (links vor rechts): auch die weiß Rust
    let Some(first) = job(at(&centres, 0), at(&centres, 1), &Array::new()) else { return };
    let swap = at(&get(&first, "order"), 0) == JsValue::from(1.0);
    let (i1, i2) = if swap { (1, 0) } else { (0, 1) };
    let (m1, m2) = (at(&centres, i1), at(&centres, i2));
    let (s1, s2) = (marks[i1 as usize].clone(), marks[i2 as usize].clone());
    let pair = |k: u32, q: &JsValue| {
        item(&[
            ("k", "mark".into()),
            ("n", k.into()),
            ("title", tv("pc.mark", &[("n", k.into())]).into()),
            ("sub", tv("pc.inDrawing", &[("x", mm_txt(n(q, "x")).into()), ("y", mm_txt(n(q, "y")).into())]).into()),
            ("step", "0.05".into()),
            ("read", t("pc.read").into()),
        ])
    };
    let items = ja(&[
        hint(&t("pc.steps")),
        item(&[("k", "warnBox".into()), ("text", t("pc.lowPower").into())]),
        pair(1, &m1),
        pair(2, &m2),
        check_item(&t("pc.deleteMarks"), "pc-del", true),
    ]);
    let on_change = {
        let (job, m1, m2, s1, s2) = (job.clone(), m1.clone(), m2.clone(), s1.clone(), s2.clone());
        f1(move |p| {
            let l = lp();
            sv(&l, "dots", ja(&[m1.clone(), m2.clone()]));
            let answer = two_points(&p).and_then(|(b1, b2)| {
                let others: Vec<JsValue> = arr(&get(&app(), "shapes")).into_iter().filter(|s| *s != s1 && *s != s2).collect();
                let (outlines, pts) = outlines_and_points(&others);
                job(b1, b2, &pts).map(|r| (moved_outlines(&outlines, &get(&r, "moved")), r))
            });
            let Some((paths, r)) = answer else {
                sv(&l, "paths", Array::new());
                p_info(&p, &t("pc.waiting"), None);
                return JsValue::UNDEFINED;
            };
            sv(&l, "paths", paths);
            let (f, problem) = (get(&r, "fit"), get(&r, "problem"));
            let m = mm();
            let err = n(&f, "lengthError").abs();
            let info = tv(
                "pc.info",
                &[
                    ("deg", deg_txt(&f).into()),
                    ("dx", mm_txt(n(&f, "dx")).into()),
                    ("dy", mm_txt(n(&f, "dy")).into()),
                    ("err", mm_txt(err).into()),
                ],
            );
            if problem == "tooClose" {
                p_info(&p, &t("pc.tooClose"), Some(true));
            } else if problem == "lengthOff" {
                p_info(&p, &tv("pc.lengthOff", &[("err", mm_txt(err).into())]), Some(true));
            } else {
                p_info(&p, &info, Some(err > 2.0 * m));
            }
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        f1(move |p| {
            let Some(r) = two_points(&p).and_then(|(b1, b2)| job(b1, b2, &Array::new())) else {
                p_info(&p, &t("pc.waiting"), Some(true));
                return false.into();
            };
            if get(&r, "problem").is_truthy() {
                return false.into();
            }
            let fit = get(&r, "fit");
            let st = app();
            let gone = set_of(if p_check(&p, "#pc-del") { vec![s1.clone(), s2.clone()] } else { vec![] });
            let keep: Array = arr(&get(&st, "shapes")).into_iter().filter(|s| !gone.has(s)).collect();
            sv(&st, "shapes", keep);
            move_all(&st, &fit);
            sv(&st, "selectedShapeIds", Array::new());
            log(&tv("pc.done", &[("deg", deg_txt(&fit).into())]));
            commit();
            JsValue::UNDEFINED
        })
    };
    let panel = open_panel("print-cut-panel", "printCut", &t("pc.title"), &format!("✔ {}", t("pc.run")), Some(items), on_change, on_ok, None);
    bind_read_buttons(&panel);
}

/// „Position lesen“ neben X/Y der beiden Punkte – liest nur, fährt nichts
fn bind_read_buttons(panel: &JsValue) {
    for k in [1, 2] {
        let btn = mcall(panel, "$", &[format!("#pc-read{k}").into()]);
        let panel = panel.clone();
        crate::edcmd::listen(&btn, "click", move |_| {
            let m = hv("machine");
            if !get(&m, "connected").is_truthy() {
                log(&t("conn.connectFirst"));
                return;
            }
            let state = get(&get(&m, "status"), "state");
            if get(&get(&m, "job"), "active").is_truthy() || (state.is_truthy() && state != "Idle") {
                let s = hc("esc", &[or(state, "".into())]);
                log(&tv("pc.notIdle", &[("s", s)]));
                return;
            }
            let wpos = get(&get(&m, "status"), "wpos");
            sv(&mcall(&panel, "$", &[format!("#pc-x{k}").into()]), "value", fixed(jnum(&at(&wpos, 0)), 3));
            sv(&mcall(&panel, "$", &[format!("#pc-y{k}").into()]), "value", fixed(jnum(&at(&wpos, 1)), 3));
            mcall(&get(&panel, "el"), "dispatchEvent", &[change_event()]);
        });
    }
}

fn open_plate_align_dialog() {
    if len(&get(&app(), "shapes")) == 0.0 {
        log(&t("plate.empty"));
        return;
    }
    let point = |k: u32| {
        item(&[
            ("k", "mark".into()),
            ("n", k.into()),
            ("title", t(&format!("plate.p{k}")).into()),
            ("step", "0.1".into()),
            ("read", t("pc.read").into()),
        ])
    };
    let job = |c: JsValue, e: JsValue, probe: &Array| align(&[("op", "plate".into()), ("c", c), ("e", e)], probe);
    let items = ja(&[hint(&t("plate.steps")), item(&[("k", "warnBox".into()), ("text", t("plate.safety").into())]), point(1), point(2)]);
    let on_change = f1(move |p| {
        let l = lp();
        let answer = two_points(&p).and_then(|(c, e)| {
            let (outlines, pts) = outlines_and_points(&arr(&get(&app(), "shapes")));
            pts.push(&pt(0.0, 0.0)); // zuletzt der Nullpunkt der Zeichnung (für die Anzeige)
            job(c, e, &pts).map(|r| (moved_outlines(&outlines, &get(&r, "moved")), at(&get(&r, "moved"), pts.length() - 1), r))
        });
        let Some((paths, o, r)) = answer else {
            sv(&l, "paths", Array::new());
            p_info(&p, &t("plate.waiting"), None);
            return JsValue::UNDEFINED;
        };
        sv(&l, "paths", paths);
        let (f, problem) = (get(&r, "fit"), get(&r, "problem"));
        let deg = deg_txt(&f);
        if problem.is_truthy() {
            let k = if problem == "angle" { "plate.angle" } else { "pc.tooClose" };
            p_info(&p, &tv(k, &[("deg", deg.into())]), Some(true));
        } else {
            let text = tv("plate.info", &[("deg", deg.into()), ("x", mm_txt(n(&o, "x")).into()), ("y", mm_txt(n(&o, "y")).into())]);
            p_info(&p, &text, None);
        }
        JsValue::UNDEFINED
    });
    let on_ok = f1(move |p| {
        let Some(r) = two_points(&p).and_then(|(c, e)| job(c, e, &Array::new())) else {
            p_info(&p, &t("plate.waiting"), Some(true));
            return false.into();
        };
        if get(&r, "problem").is_truthy() {
            return false.into();
        }
        let m = mm();
        let fit = get(&r, "fit");
        let st = app();
        move_all(&st, &fit);
        log(&tv("plate.done", &[("deg", deg_txt(&fit).into())]));
        let bed = hc("bedSizeMm", &[]);
        let (w, hh) = (n(&bed, "w") * m, n(&bed, "h") * m);
        let out = arr(&get(&st, "shapes")).iter().any(|s| {
            let b = hc("shapeBounds", &[s.clone()]);
            b.is_truthy() && (n(&b, "minX") < -0.1 || n(&b, "minY") < -0.1 || n(&b, "maxX") > w + 0.1 || n(&b, "maxY") > hh + 0.1)
        });
        if out {
            log(&t("plate.out"));
        }
        commit();
        JsValue::UNDEFINED
    });
    let panel = open_panel("plate-align-panel", "printCut", &t("plate.title"), &format!("✔ {}", t("pc.run")), Some(items), on_change, on_ok, None);
    bind_read_buttons(&panel);
}

// ------------------------------------------------------------------ Doppelte Linien entfernen

fn open_dedupe_dialog() {
    let sel = selected();
    let base: Vec<JsValue> = if sel.is_empty() { arr(&get(&app(), "shapes")) } else { sel.clone() };
    let list: Vec<JsValue> =
        base.into_iter().filter(|s| ty(s) != "image" && paths_of(s).iter().any(|q| len(&get(q, "pts")) >= 2.0)).collect();
    if list.len() < 2 {
        log(&t("dedupe.needTwo"));
        return;
    }
    let start = stored_num(DEDUPE_KEY, 0.01);
    let items: Array = list
        .iter()
        .map(|s| obj(&[("ref", s.clone()), ("path", hc("normalizePath", &[at(&hc("shapeToPaths", &[s.clone()]), 0)]))]))
        .collect();
    let tol_of = move |p: &JsValue| Math::max(0.001, p_num(p, "#dd-tol", Some(start))) * mm();
    // Rust sucht (pathops.rs, op "dedupe"); es antwortet mit Stellen in der Liste, hier wieder Formen daraus
    let rust_paths: Array = items.iter().map(|i| hc("rustPath", &[get(&i, "path")])).collect();
    let from_sum = {
        let items = items.clone();
        move |m: &JsValue| -> (Vec<JsValue>, Vec<(JsValue, JsValue, JsValue)>, JsValue) {
            let rw: Vec<JsValue> = arr(&get(m, "removeWhole")).iter().map(|i| get(&idx(&items, i), "ref")).collect();
            let tr = arr(&get(m, "trims"))
                .iter()
                .map(|x| {
                    let it = idx(&items, &get(x, "ref"));
                    (get(&it, "ref"), get(x, "keep"), get(&it, "path"))
                })
                .collect();
            (rw, tr, get(m, "removed"))
        }
    };
    let from_sum = Rc::new(from_sum);
    let tp = shared();
    let closed = Rc::new(Cell::new(false));
    let applying = Rc::new(Cell::new(false));
    let show = {
        let (tp, closed, from_sum) = (tp.clone(), closed.clone(), from_sum.clone());
        f1(move |m| {
            let p = tp.borrow().clone();
            if !p.is_truthy() || closed.get() {
                return JsValue::UNDEFINED;
            }
            let (rw, tr, removed) = from_sum(&m);
            sv(&lp(), "ghost", removed);
            let pieces = tr.len() as f64;
            let text = if !rw.is_empty() || pieces != 0.0 {
                tv("dedupe.info", &[("n", (rw.len() as f64).into()), ("m", pieces.into())])
            } else {
                t("dedupe.none")
            };
            p_info(&p, &text, None);
            redraw();
            JsValue::UNDEFINED
        })
    };
    let (i2, i3) = (items.clone(), items.clone());
    let calc = hc(
        "dialogCalc",
        &[
            "path_op_check".into(),
            f1(move |tol| obj(&[("job", obj(&[("op", "dedupe".into()), ("paths", rust_paths.clone().into()), ("tol", tol)]))])),
            f1(move |tol| hc("dedupeSummary", &[i2.clone().into(), hc("findDuplicates", &[i2.clone().into(), tol])])),
            show,
            obj(&[(
                "usable",
                f1(move |m| {
                    let rw = get(&m, "removeWhole");
                    (Array::is_array(&rw)
                        && arr(&rw).iter().all(|i| idx(&i3, i).is_truthy())
                        && arr(&get(&m, "trims")).iter().all(|x| idx(&i3, &get(x, "ref")).is_truthy()))
                    .into()
                }),
            )]),
        ],
    );
    let on_change = {
        let (tp, calc) = (tp.clone(), calc.clone());
        f1(move |p| {
            *tp.borrow_mut() = p.clone();
            mcall(&calc, "request", &[tol_of(&p).into()]);
            JsValue::UNDEFINED
        })
    };
    let on_close = {
        let (closed, calc) = (closed.clone(), calc.clone());
        f0(move || {
            closed.set(true);
            mcall(&calc, "close", &[]);
            JsValue::UNDEFINED
        })
    };
    let on_ok = {
        let (calc, closed, applying, from_sum) = (calc.clone(), closed.clone(), applying.clone(), from_sum.clone());
        f1(move |p| {
            let (calc, closed, applying, from_sum) = (calc.clone(), closed.clone(), applying.clone(), from_sum.clone());
            promise_now(async move {
                if applying.get() {
                    return Ok(false.into());
                }
                mcall(&calc, "request", &[tol_of(&p).into()]);
                let got = settle(&calc, &applying).await?;
                if closed.get() {
                    return Ok(JsValue::UNDEFINED);
                }
                if !got.is_truthy() {
                    return Ok(false.into());
                }
                let (rw, tr, _) = from_sum(&get(&got, "r"));
                if rw.is_empty() && tr.is_empty() {
                    log(&t("dedupe.none"));
                    return Ok(JsValue::UNDEFINED);
                }
                ls_set(DEDUPE_KEY, &js_str(Math::max(0.001, p_num(&p, "#dd-tol", Some(start)))));
                let st = app();
                let gone = set_of(rw.iter().cloned());
                let swap = Map::new();
                for (r, keep, path) in &tr {
                    swap.set(r, &hc("piecesFromSpans", &[r.clone(), path.clone(), keep.clone()]));
                }
                let now: Array = arr(&get(&st, "shapes"))
                    .into_iter()
                    .flat_map(|s| {
                        if gone.has(&s) {
                            return vec![];
                        }
                        let w = swap.get(&s);
                        if w.is_null() || w.is_undefined() {
                            vec![s]
                        } else {
                            arr(&w)
                        }
                    })
                    .collect();
                sv(&st, "shapes", now.clone());
                let left = set_of(now.iter().map(|s| get(&s, "id")));
                let sel: Array = arr(&get(&st, "selectedShapeIds")).into_iter().filter(|id| left.has(id)).collect();
                sv(&st, "selectedShapeIds", sel);
                log(&tv("dedupe.done", &[("n", (rw.len() as f64).into()), ("m", (tr.len() as f64).into())]));
                commit();
                Ok(JsValue::UNDEFINED)
            })
            .into()
        })
    };
    let scope = if sel.is_empty() { "dedupe.scopeAll" } else { "dedupe.scopeSel" };
    let items_ui = ja(&[
        hint(&tv(scope, &[("n", (list.len() as f64).into())])),
        num_item(&t("dedupe.tol"), "dd-tol", &js_str(start), "0.01", Some("0.001"), None),
        hint_small(&t("dedupe.hint")),
    ]);
    open_panel("dedupe-panel", "dedupe", &t("dedupe.title"), &format!("✔ {}", t("dedupe.run")), Some(items_ui), on_change, on_ok, Some(on_close));
}

// ------------------------------------------------------------------ Schnittstelle zum Fenster

/// Werkzeuge des Fensters (editTools.ts)
#[wasm_bindgen]
pub fn edtools_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}

/// Zeichenfläche, Neu-Zeichnen und Konsole (wie initEditTools)
#[wasm_bindgen]
pub fn edtools_init(canvas: JsValue, redraw_f: JsValue, append: JsValue) {
    st(|s| {
        s.canvas = canvas;
        s.redraw = redraw_f;
        s.log = append;
    });
}

/// Ein Fenster öffnen bzw. eine Aktion ausführen
#[wasm_bindgen]
pub fn edtools_open(name: &str) {
    match name {
        "array" => open_array_dialog(),
        "copiesOnPath" => open_copies_on_path_dialog(),
        "perforate" => open_perforate_dialog(),
        "simplify" => open_simplify_dialog(),
        "reverse" => reverse_direction(),
        "cutStart" => open_cut_start_dialog(),
        "shear" => open_shear_dialog(),
        "toImage" => open_to_image_dialog(),
        "printCut" => open_print_cut_dialog(),
        "dedupe" => open_dedupe_dialog(),
        _ => {}
    }
}
