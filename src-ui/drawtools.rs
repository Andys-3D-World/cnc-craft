//! ZEICHEN- UND BEARBEITUNGS-WERKZEUGE (Maus-Logik) IN RUST – vorher src/editor/tools.ts.
//!
//!  Auswahl (V)   klicken, Rahmen ziehen, Formen verschieben, an den Griffen skalieren/drehen
//!  Hand (H)      Ansicht verschieben (auch: mittlere Maustaste oder Leertaste gedrückt halten)
//!  Linie (L)     Punkt für Punkt, Shift = 15°-Schritte, Doppelklick/Enter = fertig
//!  Rechteck (R)  ziehen, Shift = Quadrat, Strg/Alt = von der Mitte
//!  Kreis (C)     erster Punkt = Mitte, dann Radius ziehen/klicken oder Ø tippen (echter Kreis)
//!  Ellipse (E)   von der Mitte aus ziehen, Shift = Kreis, Strg/Alt = von der Ecke
//!  Polygon (P), Stern, Langloch, Ring: von der Mitte bzw. als Rahmen ziehen, Werte in den Werkzeug-Optionen
//!  Bogen (A)     Start, Ende, Wölbung;  Bogen Mitte: Mittelpunkt, Start, Ende; Strg/Alt = andere Richtung
//!  Text (T), Messen (M), Stege setzen, Punkte (N) / Kurve (B) – bezier.ts, Bemaßung (D) – dims.ts
//!
//! Der Zustand (`live`, `pick`, `lineDimHover`) bleibt ein gemeinsames Objekt des Fensters, das auch das Zeichnen und die
//! Befehlszeile lesen; hier wird nur gerechnet und entschieden. Rechnungen wie im Fenster (Math.atan2, Math.hypot … aus JS).
use crate::edcmd::{f0, f1, jnum, jstr, len, n, or, spread, sv, ty};
use crate::fixw::{arr, fixed, get, mcall, obj, Host};
use js_sys::{Array, Function, Map, Math, Object, Reflect, Set};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const PI: f64 = std::f64::consts::PI;

struct St {
    redraw: JsValue,
    canvas: JsValue,
    pan_start: (f64, f64),
    pick_click: bool,
    last_client: (f64, f64),
    open_value: JsValue,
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
        let s = b.get_or_insert_with(|| St {
            redraw: JsValue::UNDEFINED,
            canvas: JsValue::NULL,
            pan_start: (0.0, 0.0),
            pick_click: false,
            last_client: (0.0, 0.0),
            open_value: JsValue::UNDEFINED,
        });
        f(s)
    })
}
fn hc(k: &str, args: &[JsValue]) -> JsValue {
    h().call(k, args)
}
fn hv(k: &str) -> JsValue {
    get(&h().0, k)
}
fn t(k: &str) -> String {
    h().t(k)
}
fn tv(k: &str, v: &[(&str, JsValue)]) -> String {
    h().tv(k, v)
}
fn live() -> JsValue {
    hv("live")
}
fn pick() -> JsValue {
    hv("pick")
}
fn lg(k: &str) -> JsValue {
    get(&live(), k)
}
fn ls(k: &str, v: impl Into<JsValue>) {
    sv(&live(), k, v);
}
fn mode() -> String {
    jstr(&lg("mode"))
}
fn set_mode(m: &str) {
    ls("mode", m);
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}
/// `{ ...p }`
fn cp(p: &JsValue) -> JsValue {
    spread(p).into()
}
fn opt(k: &str) -> JsValue {
    get(&hv("options"), k)
}
fn mm() -> f64 {
    hv("MM").as_f64().unwrap_or(2.0)
}
fn app() -> JsValue {
    hc("app", &[])
}
fn redraw() {
    let f = st(|s| s.redraw.clone());
    if let Ok(f) = f.dyn_into::<Function>() {
        let _ = f.call0(&JsValue::NULL);
    }
}
fn canvas() -> JsValue {
    st(|s| s.canvas.clone())
}
fn fmt_mm(v: f64) -> String {
    jstr(&hc("fmtMm", &[v.into()]))
}
fn unit() -> String {
    jstr(&hc("unitName", &[]))
}
fn screen_dist(px: f64) -> f64 {
    jnum(&hc("screenDist", &[px.into()]))
}
fn points() -> JsValue {
    lg("points")
}
fn last_point() -> JsValue {
    let p = points();
    crate::edcmd::at(&p, (len(&p) - 1.0) as u32)
}
fn call_fn(f: &JsValue, this: &JsValue, args: &[JsValue]) -> JsValue {
    match f.dyn_ref::<Function>() {
        Some(f) => f.apply(this, &args.iter().collect::<Array>()).unwrap_or(JsValue::UNDEFINED),
        None => JsValue::UNDEFINED,
    }
}
fn hit_test(x: f64, y: f64) -> JsValue {
    hc("hitTest", &[x.into(), y.into()])
}
fn raw_hit() -> JsValue {
    let r = lg("raw");
    hit_test(n(&r, "x"), n(&r, "y"))
}
fn dims_changed() {
    let ev = Reflect::construct(&crate::edcmd::global_fn("Event"), &Array::of1(&"cnc-dims-changed".into())).unwrap_or_default();
    mcall(&js_sys::global().into(), "dispatchEvent", &[ev]);
}
fn set_timeout(f: impl FnOnce() + 'static, ms: i32) {
    let cb = Closure::once_into_js(f);
    mcall(&js_sys::global().into(), "setTimeout", &[cb, ms.into()]);
}
fn finish_change() {
    hc("updateDimensionInputs", &[JsValue::NULL]);
    redraw();
}
/// `p.then(ok => { if (ok) finishChange(); })`
fn then_finish(p: JsValue) {
    mcall(&p, "then", &[f1(|ok| {
        if ok.is_truthy() {
            finish_change();
        }
        JsValue::UNDEFINED
    })]);
}

// ------------------------------------------------------------------ Werkzeug

fn current_tool() -> String {
    jstr(&or(get(&app(), "currentTool"), "select".into()))
}

/// Hinweis in der Statuszeile für jedes Werkzeug (übersetzt)
fn tool_hint(name: &str) -> String {
    if name == "constrain" {
        return format!("{} · {}", jstr(&hc("conPrompt", &[])), t("hint.constrain"));
    }
    if hc("fieldsFor", &[name.into()]).is_truthy() {
        format!("{} · {}", t(&format!("hint.{name}")), t("hint.typed"))
    } else {
        t(&format!("hint.{name}"))
    }
}

fn set_tool(name: &str) {
    cancel_current();
    let ch = hv("cornerHover");
    sv(&ch, "corner", JsValue::NULL);
    sv(&ch, "piece", JsValue::NULL);
    sv(&ch, "ext", JsValue::NULL);
    hc("conReset", &[]);
    sv(&hv("conTool"), "sel", JsValue::NULL);
    sv(&app(), "currentTool", name);
    // Punkte bearbeiten: eine einzeln ausgewählte Form gleich übernehmen
    if name == "node" {
        let sel = arr(&hc("selectedShapes", &[]));
        let ne = hv("nodeEdit");
        let take = sel.len() == 1 && !hc("isLinked", &[sel[0].clone()]).is_truthy() && hc("ensureBez", &[sel[0].clone()]).is_truthy();
        sv(&ne, "targetId", if take { get(&sel[0], "id") } else { JsValue::NULL });
        sv(&ne, "sel", -1);
    }
    let list = mcall(&crate::edcmd::doc(), "querySelectorAll", &[".btn-tool-icon[data-tool]".into()]);
    for b in arr(&Array::from(&list).into()) {
        let on = get(&get(&b, "dataset"), "tool") == JsValue::from(name);
        mcall(&get(&b, "classList"), "toggle", &["active".into(), on.into()]);
    }
    let init = obj(&[("detail", name.into())]);
    let ev = Reflect::construct(&crate::edcmd::global_fn("CustomEvent"), &Array::of2(&"cnc-tool-changed".into(), &init)).unwrap_or_default();
    mcall(&js_sys::global().into(), "dispatchEvent", &[ev]);
    update_cursor();
    redraw();
}

/// Bricht laufende Aktionen ab (Linie, Bogen, Ziehen)
fn cancel_current() {
    let m = mode();
    let originals = lg("originals");
    if (m == "moving" || m == "scaling" || m == "rotating") && n(&originals, "size") != 0.0 {
        let st = app();
        let map: &Map = originals.unchecked_ref();
        let shapes: Array = arr(&get(&st, "shapes"))
            .into_iter()
            .map(|s| {
                let id = get(&s, "id");
                if map.has(&id) {
                    hc("cloneShape", &[map.get(&id)])
                } else {
                    s
                }
            })
            .collect();
        sv(&st, "shapes", shapes);
    }
    set_mode("idle");
    ls("points", Array::new());
    ls("dragStart", JsValue::NULL);
    ls("clickDraw", false);
    ls("measure", JsValue::NULL);
    mcall(&lg("originals"), "clear", &[]);
    ls("label", "");
    hc("closeTypedBox", &[]);
    let p = pick();
    let c = get(&p, "cancel");
    if c.is_truthy() {
        call_fn(&c, &p, &[]);
    }
    hc("penCancel", &[]);
    sv(&hv("nodeEdit"), "grab", JsValue::NULL);
    hc("dimCancel", &[]);
}

fn read_modifiers(e: &JsValue) {
    ls("shift", get(e, "shiftKey"));
    ls("alt", get(e, "altKey"));
    ls("ctrl", or(get(e, "ctrlKey"), get(e, "metaKey")));
}
fn shift() -> bool {
    lg("shift").is_truthy()
}
fn ctrl_or_alt() -> bool {
    lg("ctrl").is_truthy() || lg("alt").is_truthy()
}

fn selected_set() -> Set {
    Set::new(&get(&app(), "selectedShapeIds"))
}

fn add_shapes(shapes: &[JsValue]) {
    let st = app();
    sv(&st, "shapes", crate::edcmd::concat(&get(&st, "shapes"), shapes));
    sv(&st, "selectedShapeIds", crate::edcmd::ids_of(shapes));
    finish_change();
}

// ------------------------------------------------------------------ Maus gedrückt

fn on_mouse_down(e: &JsValue, sx: f64, sy: f64) {
    read_modifiers(e);
    ls("screen", pt(sx, sy));
    ls("raw", hc("toWorld", &[sx.into(), sy.into()]));
    ls("downScreen", pt(sx, sy));
    ls("downWorld", cp(&lg("raw")));
    let tool = current_tool();
    let button = n(e, "button");

    // Ansicht verschieben: mittlere Maustaste, Hand-Werkzeug oder Leertaste
    if button == 1.0 || (button == 0.0 && (tool == "pan" || lg("spaceDown").is_truthy())) {
        mcall(e, "preventDefault", &[]);
        set_mode("panning");
        let a = app();
        st(|s| s.pan_start = (sx - n(&a, "offsetX"), sy - n(&a, "offsetY")));
        update_cursor();
        return;
    }

    // Rechtsklick: Linie fertigstellen bzw. Zeichnen abbrechen – wird gerade nichts gezeichnet: Menü (mouseEngine.ts)
    if button == 2.0 {
        let busy = mode() != "idle"
            || len(&points()) > 0.0
            || lg("dragStart").is_truthy()
            || len(&get(&hv("pen"), "nodes")) > 0.0
            || tool == "dim";
        if tool == "line" && len(&points()) >= 2.0 {
            finish_line(false);
        } else if busy {
            cancel_current();
        } else {
            ls("menuOk", true);
        }
        redraw();
        return;
    }
    if button != 0.0 {
        return;
    }

    update_snap();
    let hook = get(&pick(), "hook");
    if hook.is_truthy() {
        st(|s| s.pick_click = true);
        call_fn(&hook, &JsValue::UNDEFINED, &[cp(&lg("world"))]);
        redraw();
        return;
    }
    let m = if tool == "measure" { JsValue::NULL } else { lg("measure") };
    ls("measure", m);

    // Maßzahl angeklickt (Auswahl- oder Bemaßungs-Werkzeug): Maß auswählen (Entf löscht, Doppelklick ändert)
    if tool == "select" || tool == "dim" || tool == "lineDim" {
        let d = hc("dimAt", &[sx.into(), sy.into()]);
        sv(&hv("dimSel"), "cur", d.clone());
        if d.is_truthy() {
            sv(&hv("conTool"), "sel", JsValue::NULL);
            redraw();
            return;
        }
    }
    // Zeichen einer Bedingung angeklickt: auswählen (Entf löscht, Doppelklick ändert)
    if tool == "select" || tool == "constrain" {
        let c = hc("conAt", &[sx.into(), sy.into()]);
        sv(&hv("conTool"), "sel", c.clone());
        if c.is_truthy() {
            redraw();
            return;
        }
    }

    match tool.as_str() {
        "select" => {
            let handle = if !arr(&hc("selectedShapes", &[])).is_empty() { hc("handleAt", &[sx.into(), sy.into()]) } else { JsValue::NULL };
            if handle.is_truthy() {
                start_handle_drag(&jstr(&get(&handle, "name")));
                return;
            }
            let hit = raw_hit();
            ls("pressHit", hit.clone());
            let sel = selected_set();
            if hit.is_truthy() && !sel.has(&get(&hit, "id")) {
                hc("clickSelect", &[hit, lg("shift"), lg("alt")]);
                hc("updateDimensionInputs", &[JsValue::NULL]);
                set_mode(if shift() { "idle" } else { "pressSelect" });
            } else if hit.is_truthy() || hc("insideSelectionBox", &[sx.into(), sy.into()]).is_truthy() {
                set_mode("pressSelect");
            } else {
                set_mode("boxselect");
                ls("boxStart", pt(sx, sy));
            }
        }
        "line" => {
            if len(&points()) == 0.0 {
                ls("points", Array::of1(&cp(&lg("world"))));
            }
        }
        "rect" | "ellipse" | "circle" | "polygon" | "star" | "slot" | "ring" | "measure" => {
            if !(lg("clickDraw").is_truthy() && lg("dragStart").is_truthy()) {
                ls("dragStart", cp(&lg("world")));
            }
            set_mode("dragDraw");
        }
        "tab" => place_tab(),
        "trim" => then_finish(hc("trimClick", &[lg("raw")])),
        "corner" => then_finish(hc("cornerClick", &[lg("raw")])),
        "extend" => then_finish(hc("extendClick", &[lg("raw")])),
        "constrain" => {
            let ov = st(|s| s.open_value.clone());
            then_finish(hc("conClick", &[lg("raw"), ov]));
        }
        "lineDim" => line_dim_click(&lg("raw")),
        "node" => {
            let raw = lg("raw");
            hc("nodeDown", &[raw.clone(), sx.into(), sy.into(), hit_test(n(&raw, "x"), n(&raw, "y"))]);
            hc("updateDimensionInputs", &[JsValue::NULL]);
        }
        "pen" => {
            let done = hc("penDown", &[lg("world"), sx.into(), sy.into()]);
            if done.is_truthy() {
                add_shapes(&[done]);
            }
        }
        "dim" => {
            let raw = lg("raw");
            if hc("dimClick", &[raw.clone(), hit_test(n(&raw, "x"), n(&raw, "y"))]).is_truthy() {
                finish_change();
            }
        }
        _ => {}
    }
    redraw();
}

/// Haltesteg setzen/entfernen: Klick auf eine geschlossene Kontur. Hatte die Form automatische Stege,
/// werden die zuerst als selbst gesetzte übernommen – dann kann man sie einzeln wegklicken oder ergänzen.
fn place_tab() {
    let raw = lg("raw");
    let hit = hc("hitTest", &[get(&raw, "x"), get(&raw, "y"), 10.into()]);
    let ring = if hit.is_truthy() { hc("outline", &[hit.clone()]) } else { JsValue::NULL };
    if !hit.is_truthy() || !ring.is_truthy() {
        return;
    }
    let num = |id: &str, d: f64| {
        let el = crate::edcmd::byid(id);
        let v = js_sys::parse_float(&jstr(&or(get(&el, "value"), "".into())));
        if v.is_finite() && v > 0.0 {
            v
        } else {
            d
        }
    };
    if !(n(&hit, "tabLen") > 0.0) {
        sv(&hit, "tabLen", num("dim-tab-w", 5.0));
    }
    if !(n(&hit, "tabH") > 0.0) {
        sv(&hit, "tabH", num("dim-tab-h", 1.5));
    }
    if get(&hit, "tabMode") != "manual" {
        let tn = n(&hit, "tabN");
        let tn = if tn == 0.0 || tn.is_nan() { 0.0 } else { tn };
        sv(&hit, "tabPts", hc("autoFractions", &[Math::round(tn).into()]));
        sv(&hit, "tabMode", "manual");
    }
    let fr = hc("outlineFraction", &[hit.clone(), raw]);
    if !fr.is_truthy() {
        return;
    }
    let cum = hc("cumulative", &[ring]);
    let l = jnum(&crate::edcmd::at(&cum, (len(&cum) - 1.0) as u32));
    // Klick auf einen vorhandenen Steg (halbe Steglänge + etwas Luft) entfernt ihn
    let tol = ((n(&hit, "tabLen") * mm()) / 2.0 + screen_dist(8.0)) / l;
    let pts = or(get(&hit, "tabPts"), Array::new().into());
    let f = n(&fr, "f");
    let near = arr(&pts).iter().position(|x| {
        let d = (jnum(x) - f).abs();
        Math::min(d, 1.0 - d) <= tol
    });
    match near {
        Some(i) => {
            mcall(&pts, "splice", &[(i as f64).into(), 1.into()]);
        }
        None => {
            mcall(&pts, "push", &[get(&fr, "f")]);
        }
    }
    sv(&hit, "tabPts", pts);
    sv(&app(), "selectedShapeIds", Array::of1(&get(&hit, "id")));
    finish_change();
}

fn start_handle_drag(name: &str) {
    let b = hc("selectionBounds", &[]);
    if !b.is_truthy() {
        return;
    }
    ls("startBounds", b.clone());
    ls("originals", new_originals());
    let (x0, y0, x1, y1) = (n(&b, "minX"), n(&b, "minY"), n(&b, "maxX"), n(&b, "maxY"));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    ls("center", pt(cx, cy));
    ls("handle", name);
    if name == "rotate" {
        set_mode("rotating");
        ls("angle", 0);
    } else {
        set_mode("scaling");
        let has = |c: &str| name.contains(c);
        let px = if has("w") { x0 } else if has("e") { x1 } else { cx };
        let py = if has("s") { y0 } else if has("n") { y1 } else { cy };
        ls("handlePoint", pt(px, py));
        let ax = if has("w") { x1 } else if has("e") { x0 } else { cx };
        let ay = if has("s") { y1 } else if has("n") { y0 } else { cy };
        ls("anchor", pt(ax, ay));
    }
    redraw();
}

/// `new Map(selectedShapes().map(s => [s.id, cloneShape(s)]))`
fn new_originals() -> JsValue {
    let m = Map::new();
    for s in arr(&hc("selectedShapes", &[])) {
        m.set(&get(&s, "id"), &hc("cloneShape", &[s.clone()]));
    }
    m.into()
}

// ------------------------------------------------------------------ Maus bewegt

fn on_mouse_move(e: &JsValue, sx: f64, sy: f64) {
    read_modifiers(e);
    ls("screen", pt(sx, sy));
    ls("raw", hc("toWorld", &[sx.into(), sy.into()]));
    let st_ = app();
    let tool = current_tool();

    if mode() == "panning" {
        let ps = st(|s| s.pan_start);
        sv(&st_, "offsetX", sx - ps.0);
        sv(&st_, "offsetY", sy - ps.1);
        redraw();
        return;
    }
    let p = pick();
    if get(&p, "move").is_truthy() {
        update_snap();
        call_fn(&get(&p, "move"), &p, &[cp(&lg("world"))]);
        redraw();
        return;
    }
    let ne = hv("nodeEdit");
    if tool == "node" && get(&ne, "grab").is_truthy() {
        // Bedingungen: nach dem Ziehen eines Knotens nachrechnen (gezogener Punkt bleibt bei der Maus)
        let g = get(&ne, "grab");
        let target = hc("nodeTarget", &[]);
        let is_node = get(&g, "kind") == "node";
        let prev = if is_node && target.is_truthy() && get(&target, "points").is_truthy() {
            hc("conSnapshot", &[target.clone()])
        } else {
            JsValue::NULL
        };
        hc("nodeMove", &[lg("raw"), lg("alt")]);
        if prev.is_truthy() && target.is_truthy() && get(&g, "kind") == "node" {
            hc("conAfterNodeMove", &[get(&target, "id"), get(&g, "i"), prev]);
        }
        redraw();
        return;
    }
    if tool == "pen" {
        update_snap();
        let at = if get(&hv("pen"), "dragging").is_truthy() { lg("raw") } else { lg("world") };
        hc("penMove", &[at]);
        redraw();
        return;
    }
    let per_tool = match tool.as_str() {
        "trim" => Some("trimMouseMove"),
        "corner" => Some("cornerMove"),
        "extend" => Some("extendMove"),
        "constrain" => Some("conMove"),
        _ => None,
    };
    if let Some(f) = per_tool {
        hc(f, &[lg("raw")]);
        redraw();
        return;
    }
    if tool == "lineDim" {
        let raw = lg("raw");
        let hit = raw_hit();
        let pk = if hit.is_truthy() { hc("lineDimPick", &[hit, raw]) } else { JsValue::NULL };
        let keep = pk.is_truthy() && Reflect::has(&pk, &"seg".into()).unwrap_or(false);
        sv(&hv("lineDimHover"), "pick", if keep { pk } else { JsValue::NULL });
        redraw();
        return;
    }
    if tool == "dim" {
        sv(&hv("dimTool"), "mouse", cp(&lg("raw")));
        ls("hover", raw_hit());
        redraw();
        return;
    }

    match mode().as_str() {
        "pressSelect" => {
            let d = lg("downScreen");
            if Math::hypot(sx - n(&d, "x"), sy - n(&d, "y")) > 3.0 {
                set_mode("moving");
                ls("moveDelta", pt(0.0, 0.0));
                ls("grabPoint", find_grab_point());
                ls("originals", new_originals());
            }
        }
        "moving" => do_move(),
        "scaling" => do_scale(),
        "rotating" => do_rotate(),
        _ => {}
    }

    if (tool != "select" && tool != "pan") || get(&pick(), "hook").is_truthy() {
        update_snap();
    } else {
        ls("snap", JsValue::NULL);
    }

    if mode() == "idle" && tool == "select" {
        ls("hover", raw_hit());
    } else if tool != "select" {
        ls("hover", JsValue::NULL);
    }

    update_label();
    update_cursor();
    redraw();
}

fn update_snap() {
    let tool = current_tool();
    let pts = points();
    let extra: JsValue = if tool == "line" { pts.clone() } else { Array::new().into() };
    // Lot und Tangente gibt es nur, wenn von einem gesetzten Punkt aus gezeichnet bzw. gemessen wird
    let p = pick();
    let snap_from = if get(&p, "hook").is_truthy() {
        let f = get(&p, "from");
        if f.is_null() || f.is_undefined() {
            JsValue::UNDEFINED
        } else {
            f
        }
    } else if tool == "line" && len(&pts) > 0.0 {
        last_point()
    } else if tool == "measure" && mode() == "dragDraw" && lg("dragStart").is_truthy() {
        lg("dragStart")
    } else {
        JsValue::UNDEFINED
    };
    let raw = lg("raw");
    let mut s = hc("snapPoint", &[get(&raw, "x"), get(&raw, "y"), JsValue::UNDEFINED, extra, snap_from.clone()]);

    // Shift beim Linien- und Bogenzeichnen: Winkel auf 15° einrasten
    if shift() && tool == "line" && len(&pts) > 0.0 {
        let last = last_point();
        let q = hc("snapAngle", &[get(&last, "x"), get(&last, "y"), get(&raw, "x"), get(&raw, "y")]);
        s = obj(&[("x", get(&q, "x")), ("y", get(&q, "y")), ("kind", "none".into())]);
    }
    ls("snap", if get(&s, "kind") == "none" { JsValue::NULL } else { s.clone() });
    ls("world", obj(&[("x", get(&s, "x")), ("y", get(&s, "y"))]));

    // Ortho (F8): vom letzten Punkt aus nur waagerecht/senkrecht – ein Objektfang geht vor (wie in CAD-Programmen)
    let sn = lg("snap");
    if opt("ortho").is_truthy() && snap_from.is_truthy() && (!sn.is_truthy() || get(&sn, "kind") == "grid") {
        ls("world", hc("orthoPoint", &[snap_from, lg("world")]));
        ls("snap", JsValue::NULL);
    }

    // getippte Maße (typedBox.ts) gelten statt der Maus
    let from = draw_from();
    if hc("typedOpen", &[]).is_truthy() && from.is_truthy() {
        let lock = hc("typedLock", &[]);
        if !get(&lock, "a").is_undefined() || !get(&lock, "b").is_undefined() {
            ls("world", hc("lockPoint", &[tool.as_str().into(), from, lg("world"), lock, from_center().into()]));
            ls("snap", JsValue::NULL);
        }
    }
}

/// Bezugspunkt der laufenden Zeichnung (letzter Linienpunkt bzw. Startpunkt), null = es wird nichts gezeichnet
fn draw_from() -> JsValue {
    let tool = current_tool();
    if !hc("fieldsFor", &[tool.as_str().into()]).is_truthy() {
        return JsValue::NULL;
    }
    if tool == "line" {
        return if len(&points()) > 0.0 { last_point() } else { JsValue::NULL };
    }
    if mode() == "dragDraw" && lg("dragStart").is_truthy() {
        lg("dragStart")
    } else {
        JsValue::NULL
    }
}

/// Zahl getippt während des Zeichnens: Felder an der Maus öffnen
fn start_typing(e: &JsValue) -> bool {
    if get(e, "ctrlKey").is_truthy()
        || get(e, "metaKey").is_truthy()
        || get(e, "altKey").is_truthy()
        || hc("typedOpen", &[]).is_truthy()
        || !draw_from().is_truthy()
    {
        return false;
    }
    let key = jstr(&get(e, "key"));
    let tab = key == "Tab";
    let digit = key.chars().count() == 1 && key.chars().all(|c| c.is_ascii_digit() || ".,+-(".contains(c));
    if !tab && !digit {
        return false;
    }
    let tool = current_tool();
    let t2 = tool.clone();
    let hooks = obj(&[
        (
            "change",
            f0(|| {
                update_snap();
                update_label();
                redraw();
                JsValue::UNDEFINED
            }),
        ),
        (
            "commit",
            f0(|| {
                commit_typed();
                JsValue::UNDEFINED
            }),
        ),
        (
            "empty",
            f0(move || {
                if t2 == "line" && len(&points()) >= 2.0 {
                    finish_line(false);
                }
                redraw();
                JsValue::UNDEFINED
            }),
        ),
    ]);
    let first = if tab { String::new() } else { key };
    let focus = if tab && !get(e, "shiftKey").is_truthy() { 1 } else { 0 }; // Tab = gleich ins zweite Feld (Winkel/Höhe)
    hc("openTypedBox", &[tool.as_str().into(), first.into(), hooks, focus.into()]).is_truthy()
}

/// Enter in den Feldern: Punkt bzw. Form mit den getippten Werten setzen
fn commit_typed() {
    let tool = current_tool();
    update_snap();
    if tool == "line" {
        handle_line_click();
    } else if mode() == "dragDraw" && lg("dragStart").is_truthy() {
        ls("clickDraw", false); // auch eine winzige getippte Form ist gewollt
        finish_drag_draw(&tool);
    }
    hc("closeTypedBox", &[]);
    update_snap();
    update_label();
    redraw();
}

fn do_move() {
    let raw = lg("raw");
    let dw = lg("downWorld");
    let mut dx = n(&raw, "x") - n(&dw, "x");
    let mut dy = n(&raw, "y") - n(&dw, "y");
    if shift() || opt("ortho").is_truthy() {
        if dx.abs() > dy.abs() {
            dy = 0.0;
        } else {
            dx = 0.0;
        }
    }
    // Greifpunkt einrasten lassen (an anderen Formen bzw. am Raster)
    let grab = lg("grabPoint");
    let (gx, gy) = (n(&grab, "x"), n(&grab, "y"));
    let s = hc("snapPoint", &[(gx + dx).into(), (gy + dy).into(), selected_set().into()]);
    let none = get(&s, "kind") == "none";
    if !none && !shift() {
        dx = n(&s, "x") - gx;
        dy = n(&s, "y") - gy;
    }
    ls("snap", if none { JsValue::NULL } else { s });
    let md = lg("moveDelta");
    let (ddx, ddy) = (dx - n(&md, "x"), dy - n(&md, "y"));
    if ddx == 0.0 && ddy == 0.0 {
        return;
    }
    for shape in arr(&hc("selectedShapes", &[])) {
        hc("translateShape", &[shape, ddx.into(), ddy.into()]);
    }
    ls("moveDelta", pt(dx, dy));
}

/// Welcher Punkt der Auswahl soll beim Verschieben einrasten?
/// Ein Eckpunkt / Mittelpunkt nahe der Maus, sonst bei Raster-Fang die linke untere Ecke.
fn find_grab_point() -> JsValue {
    let d0 = lg("downWorld");
    let (x0, y0) = (n(&d0, "x"), n(&d0, "y"));
    let mut best: Option<(f64, f64)> = None;
    let mut best_d = screen_dist(15.0);
    let mut consider = |x: f64, y: f64| {
        let d = Math::hypot(x - x0, y - y0);
        if d < best_d {
            best_d = d;
            best = Some((x, y));
        }
    };
    for s in arr(&hc("selectedShapes", &[])) {
        let kind = ty(&s);
        if kind == "polyline" && len(&get(&s, "points")) <= 4000.0 {
            for p in arr(&get(&s, "points")) {
                consider(n(&p, "x"), n(&p, "y"));
            }
        } else if kind == "circle" {
            consider(n(&s, "x"), n(&s, "y"));
        } else if kind == "line" || kind == "arc" {
            consider(n(&s, "x"), n(&s, "y"));
            consider(n(&s, "x") + n(&s, "w"), n(&s, "y") + n(&s, "h"));
        }
    }
    if let Some((x, y)) = best {
        return pt(x, y);
    }
    if opt("snapGrid").is_truthy() {
        let b = hc("selectionBounds", &[]);
        if b.is_truthy() {
            return pt(n(&b, "minX"), n(&b, "minY"));
        }
    }
    cp(&d0)
}

fn apply_from_originals(f: impl Fn(&JsValue)) {
    let st = app();
    let originals = lg("originals");
    let map: &Map = originals.unchecked_ref();
    let shapes: Array = arr(&get(&st, "shapes"))
        .into_iter()
        .map(|s| {
            let o = map.get(&get(&s, "id"));
            if !o.is_truthy() {
                return s;
            }
            let c = hc("cloneShape", &[o]);
            f(&c);
            c
        })
        .collect();
    sv(&st, "shapes", shapes);
}

fn do_scale() {
    let name = jstr(&lg("handle"));
    let anchor = if ctrl_or_alt() { lg("center") } else { lg("anchor") };
    let (ax, ay) = (n(&anchor, "x"), n(&anchor, "y"));
    let hp = lg("handlePoint");
    let cur = lg("raw");
    let (cx, cy) = (n(&cur, "x"), n(&cur, "y"));
    const MIN: f64 = 0.001;
    let (mut sx, mut sy) = (1.0, 1.0);
    let corner = name.encode_utf16().count() == 2;
    if corner {
        let (hx, hy) = (n(&hp, "x") - ax, n(&hp, "y") - ay);
        if shift() {
            sx = if hx != 0.0 { (cx - ax) / hx } else { 1.0 };
            sy = if hy != 0.0 { (cy - ay) / hy } else { 1.0 };
        } else {
            // Seitenverhältnis bleibt: Projektion der Maus auf die Diagonale
            let len2 = hx * hx + hy * hy;
            let s = if len2 > 0.0 { ((cx - ax) * hx + (cy - ay) * hy) / len2 } else { 1.0 };
            sx = s;
            sy = s;
        }
    } else if name == "e" || name == "w" {
        let hx = n(&hp, "x") - ax;
        sx = if hx != 0.0 { (cx - ax) / hx } else { 1.0 };
    } else {
        let hy = n(&hp, "y") - ay;
        sy = if hy != 0.0 { (cy - ay) / hy } else { 1.0 };
    }
    sx = Math::max(MIN, sx);
    sy = Math::max(MIN, sy);
    apply_from_originals(|s| {
        hc("scaleShape", &[s.clone(), ax.into(), ay.into(), sx.into(), sy.into()]);
    });
    let b = lg("startBounds");
    let label = format!(
        "{} × {} {}",
        fmt_mm((n(&b, "maxX") - n(&b, "minX")) * sx),
        fmt_mm((n(&b, "maxY") - n(&b, "minY")) * sy),
        unit()
    );
    ls("label", label);
}

fn do_rotate() {
    let c = lg("center");
    let (cx, cy) = (n(&c, "x"), n(&c, "y"));
    let dw = lg("downWorld");
    let raw = lg("raw");
    let a0 = Math::atan2(n(&dw, "y") - cy, n(&dw, "x") - cx);
    let a1 = Math::atan2(n(&raw, "y") - cy, n(&raw, "x") - cx);
    let mut angle = a1 - a0;
    if shift() {
        let step = (15.0 * PI) / 180.0;
        angle = Math::round(angle / step) * step;
    }
    ls("angle", angle);
    apply_from_originals(|s| {
        hc("rotateShape", &[s.clone(), cx.into(), cy.into(), angle.into()]);
    });
    let mut deg = (angle * 180.0) / PI; // positiv = gegen den Uhrzeigersinn
    deg = (((deg % 360.0) + 540.0) % 360.0) - 180.0;
    ls("label", format!("{}°", fixed(deg, 1)));
}

fn update_label() {
    let tool = current_tool();
    let w = lg("world");
    let (wx, wy) = (n(&w, "x"), n(&w, "y"));
    let m = mode();
    if m == "scaling" || m == "rotating" {
        return;
    }
    ls("label", "");
    let ds = lg("dragStart");
    let np = len(&points());
    let label = if tool == "line" && np > 0.0 {
        let last = last_point();
        let l = Math::hypot(wx - n(&last, "x"), wy - n(&last, "y"));
        let ang = (Math::atan2(wy - n(&last, "y"), wx - n(&last, "x")) * 180.0) / PI;
        format!("{} {}  {}°", fmt_mm(l), unit(), fixed(ang, 1))
    } else if m == "dragDraw" && ds.is_truthy() {
        let (dx0, dy0) = (n(&ds, "x"), n(&ds, "y"));
        let r = drag_rect();
        let rad = || Math::hypot(wx - dx0, wy - dy0);
        match tool.as_str() {
            "circle" => format!("Ø {} {}", fmt_mm(rad() * 2.0), unit()),
            "rect" | "ellipse" | "slot" => format!(
                "{} × {} {}",
                fmt_mm((n(&r, "x1") - n(&r, "x0")).abs()),
                fmt_mm((n(&r, "y1") - n(&r, "y0")).abs()),
                unit()
            ),
            "polygon" => {
                let corners = tv("label.corners", &[("n", opt("polygonSides"))]);
                format!("Ø {} {} · {}", fmt_mm(rad() * 2.0), unit(), corners)
            }
            "star" => {
                let tips = tv("label.tips", &[("n", opt("starTips"))]);
                format!("Ø {} {} · {}", fmt_mm(rad() * 2.0), unit(), tips)
            }
            "ring" => {
                let r0 = rad();
                let wall = n(&hv("options"), "ringWall") * mm();
                let inner = if hc("ringInner", &[r0.into(), wall.into()]).is_null() {
                    t("ring.wallTooThick")
                } else {
                    format!("Ø {} {}", fmt_mm((r0 - wall) * 2.0), unit())
                };
                format!("Ø {} {} · {}", fmt_mm(r0 * 2.0), unit(), inner)
            }
            "measure" => measure_text(&ds, &w),
            _ => String::new(),
        }
    } else if tool == "arcCenter" && np == 1.0 {
        let p0 = crate::edcmd::at(&points(), 0);
        format!("R {} {}", fmt_mm(Math::hypot(wx - n(&p0, "x"), wy - n(&p0, "y"))), unit())
    } else if tool == "arcCenter" && np == 2.0 {
        let a = preview_center_arc();
        if a.is_truthy() {
            format!("R {} {} · {}°", fmt_mm(n(&a, "radius")), unit(), fixed(((n(&a, "sweep") * 180.0) / PI).abs(), 1))
        } else {
            String::new()
        }
    } else if m == "moving" {
        let md = lg("moveDelta");
        format!("Δ {} / {} {}", fmt_mm(n(&md, "x")), fmt_mm(n(&md, "y")), unit())
    } else {
        return;
    };
    ls("label", label);
}

fn measure_text(a: &JsValue, b: &JsValue) -> String {
    let (dx, dy) = (n(b, "x") - n(a, "x"), n(b, "y") - n(a, "y"));
    let l = Math::hypot(dx, dy);
    let ang = (Math::atan2(dy, dx) * 180.0) / PI;
    format!("{} {} · {}° · ΔX {} · ΔY {}", fmt_mm(l), unit(), fixed(ang, 1), fmt_mm(dx), fmt_mm(dy))
}

/// Von der Mitte aus? Ellipse: immer, außer mit Strg/Alt (dann von der Ecke). Rechteck & Co.: nur mit Strg/Alt
fn from_center() -> bool {
    let m = ctrl_or_alt();
    if current_tool() == "ellipse" {
        !m
    } else {
        m
    }
}

/// Rechteck aus Ziehpunkt und Maus, mit Shift (quadratisch) und Strg/Alt (von der Mitte, bei der Ellipse von der Ecke)
fn drag_rect() -> JsValue {
    let a = lg("dragStart");
    let b = lg("world");
    let (ax, ay) = (n(&a, "x"), n(&a, "y"));
    let mut dx = n(&b, "x") - ax;
    let mut dy = n(&b, "y") - ay;
    if shift() {
        let m = Math::max(dx.abs(), dy.abs());
        let or1 = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
        dx = Math::sign(or1(dx)) * m;
        dy = Math::sign(or1(dy)) * m;
    }
    let r = |x0: f64, y0: f64, x1: f64, y1: f64| obj(&[("x0", x0.into()), ("y0", y0.into()), ("x1", x1.into()), ("y1", y1.into())]);
    if from_center() {
        return r(ax - dx, ay - dy, ax + dx, ay + dy);
    }
    r(ax, ay, ax + dx, ay + dy)
}

/// Stern-Vorschau/-Erzeugung: wie beim Polygon zeigt die erste Spitze zur Maus
fn drag_star_points() -> JsValue {
    let c = lg("dragStart");
    let w = lg("world");
    let (cx, cy) = (n(&c, "x"), n(&c, "y"));
    let r = Math::hypot(n(&w, "x") - cx, n(&w, "y") - cy);
    let mut a = Math::atan2(n(&w, "y") - cy, n(&w, "x") - cx);
    if shift() {
        let step = PI / 12.0;
        a = Math::round(a / step) * step;
    }
    let job = obj(&[
        ("op", "star".into()),
        ("cx", cx.into()),
        ("cy", cy.into()),
        ("r", r.into()),
        ("n", opt("starTips")),
        ("inner", (n(&hv("options"), "starInner") / 100.0).into()),
        ("a", a.into()),
    ]);
    hc("inputsNow", &[job, hv("okPts")])
}

fn drag_slot_points() -> JsValue {
    let r = drag_rect();
    let job = obj(&[("op", "slot".into()), ("x0", get(&r, "x0")), ("y0", get(&r, "y0")), ("x1", get(&r, "x1")), ("y1", get(&r, "y1"))]);
    hc("inputsNow", &[job, hv("okPts")])
}

/// Bogen mit Mittelpunkt: nach Mitte und Start gesetzt, das Ende folgt der Maus. Strg/Alt = andere Richtung, Shift = 15°-Schritte
fn preview_center_arc() -> JsValue {
    let p = points();
    if len(&p) != 2.0 {
        return JsValue::NULL;
    }
    let snap = if shift() { PI / 12.0 } else { 0.0 };
    hc("centerArc", &[crate::edcmd::at(&p, 0), crate::edcmd::at(&p, 1), lg("world"), (!ctrl_or_alt()).into(), snap.into()])
}

/// Polygon-Vorschau/-Erzeugung aus Ziehpunkt und Maus
fn drag_polygon_points() -> JsValue {
    let c = lg("dragStart");
    let w = lg("world");
    let (cx, cy) = (n(&c, "x"), n(&c, "y"));
    let r = Math::hypot(n(&w, "x") - cx, n(&w, "y") - cy);
    let mut a = Math::atan2(n(&w, "y") - cy, n(&w, "x") - cx);
    if shift() {
        let step = PI / 12.0;
        a = Math::round(a / step) * step;
    }
    hc("makePolygonPoints", &[cx.into(), cy.into(), r.into(), opt("polygonSides"), a.into()])
}

// ------------------------------------------------------------------ Maus losgelassen

fn on_mouse_up(e: &JsValue, sx: f64, sy: f64) {
    read_modifiers(e);
    ls("screen", pt(sx, sy));
    ls("raw", hc("toWorld", &[sx.into(), sy.into()]));
    let tool = current_tool();
    let st_ = app();

    if mode() == "panning" {
        set_mode("idle");
        update_cursor();
        return;
    }
    if n(e, "button") != 0.0 {
        return;
    }
    if st(|s| std::mem::replace(&mut s.pick_click, false)) {
        redraw(); // der Klick ging an die Befehlszeile
        return;
    }
    if tool == "node" {
        hc("nodeUp", &[]);
        finish_change();
        return;
    }
    if tool == "pen" {
        hc("penUp", &[]);
        redraw();
        return;
    }

    match mode().as_str() {
        "pressSelect" => {
            // Klick ohne Ziehen: Auswahl neu setzen
            let hit = lg("pressHit");
            if hit.is_truthy() {
                hc("clickSelect", &[hit, lg("shift"), lg("alt")]);
            } else if !shift() {
                sv(&st_, "selectedShapeIds", Array::new());
            }
            set_mode("idle");
            finish_change();
            return;
        }
        m @ ("moving" | "scaling" | "rotating") => {
            // verbundene Formen folgen (in der App rechnet Rust; der Rückgängig-Schritt kommt danach)
            let follow = if m == "moving" {
                hc("conAfterMove", &[crate::edcmd::ids_of(&arr(&hc("selectedShapes", &[]))).into()])
            } else {
                JsValue::NULL
            };
            set_mode("idle");
            mcall(&lg("originals"), "clear", &[]);
            ls("label", "");
            ls("snap", JsValue::NULL);
            if follow.is_truthy() {
                mcall(&follow, "then", &[f0(|| {
                    finish_change();
                    JsValue::UNDEFINED
                })]);
            } else {
                finish_change();
            }
            return;
        }
        "boxselect" => {
            set_mode("idle");
            let bs = lg("boxStart");
            let (bx, by) = (n(&bs, "x"), n(&bs, "y"));
            let dragged = Math::hypot(sx - bx, sy - by) > 4.0;
            if !dragged {
                if !shift() {
                    sv(&st_, "selectedShapeIds", Array::new());
                }
            } else {
                let a = hc("toWorld", &[bx.into(), by.into()]);
                hc("boxSelect", &[a, lg("raw"), (sx < bx).into(), lg("shift")]);
            }
            finish_change();
            return;
        }
        _ => {}
    }

    update_snap();

    if tool == "line" {
        handle_line_click();
    } else if tool == "arcCenter" {
        handle_center_arc_click();
    } else if tool == "arc" {
        handle_arc_click();
    } else if tool == "text" {
        hc("openTextDialog", &[cp(&lg("world"))]);
    } else if mode() == "dragDraw" && lg("dragStart").is_truthy() {
        finish_drag_draw(&tool);
    }
    // Klick mit getippten Werten: Werte verbraucht. Rechteck & Co. warten ggf. noch auf den zweiten Klick
    if hc("typedOpen", &[]).is_truthy() && !(mode() == "dragDraw" && lg("dragStart").is_truthy()) {
        hc("closeTypedBox", &[]);
    }
    redraw();
}

fn dist(a: &JsValue, b: &JsValue) -> f64 {
    Math::hypot(n(a, "x") - n(b, "x"), n(a, "y") - n(b, "y"))
}

fn handle_line_click() {
    let p = cp(&lg("world"));
    let pts = points();
    if len(&pts) == 0.0 {
        ls("points", Array::of1(&p));
        return;
    }
    if dist(&p, &last_point()) < screen_dist(3.0) {
        return; // gleicher Punkt
    }
    let first = crate::edcmd::at(&pts, 0);
    if len(&pts) >= 3.0 && dist(&p, &first) < screen_dist(8.0) {
        finish_line(true);
        return;
    }
    mcall(&pts, "push", &[p]);
}

fn finish_line(close: bool) {
    let pts = points();
    let k = len(&pts);
    if k >= 2.0 {
        let closed = close && k >= 3.0;
        let copy: Array = arr(&pts).iter().map(cp).collect();
        let s = hc("createPolyline", &[copy.into(), closed.into(), (if closed { "outside" } else { "on-line" }).into()]);
        add_shapes(&[s]);
    }
    ls("points", Array::new());
    ls("label", "");
    redraw();
}

/// Wert-Eingabe für das Werkzeug „Bedingung“ an der Maus – erst nach dem Loslassen, sonst nimmt die Maus den Fokus
fn open_value(initial: JsValue, done: JsValue) {
    let at = st(|s| s.last_client);
    set_timeout(
        move || {
            let cb = f1(move |txt| {
                call_fn(&done, &JsValue::UNDEFINED, &[txt]);
                finish_change();
                JsValue::UNDEFINED
            });
            hc("valueInput", &[at.0.into(), at.1.into(), initial, cb]);
        },
        60,
    );
}

/// Linie bemaßen: Maß setzen und gleich das Eingabefeld öffnen. Kreis: Durchmesser wie beim Größenmaß
fn line_dim_click(world: &JsValue) {
    let hit = hit_test(n(world, "x"), n(world, "y"));
    if !hit.is_truthy() {
        return;
    }
    sv(&hv("lineDimHover"), "pick", JsValue::NULL);
    let off = screen_dist(26.0);
    let r = if ty(&hit) == "circle" {
        hc("addSize", &[hit.clone(), "x".into(), (n(&hit, "y") + n(&hit, "w").abs() + off).into()]);
        obj(&[("kind", "size".into()), ("shapeId", get(&hit, "id")), ("idx", (len(&get(&hit, "dims")) - 1.0).into())])
    } else {
        let pk = hc("lineDimPick", &[hit.clone(), world.clone()]);
        if pk.is_truthy() && Reflect::has(&pk, &"why".into()).unwrap_or(false) {
            hc("toolLog", &[t(&format!("linedim.no.{}", jstr(&get(&pk, "why")))).into()]);
            return;
        }
        hc("addLineDim", &[hit, world.clone(), off.into()])
    };
    if !r.is_truthy() {
        return;
    }
    finish_change();
    // Erst nach dem Loslassen: sonst nimmt die Maus dem Feld gleich wieder den Fokus
    set_timeout(
        move || {
            let c = canvas();
            if !c.is_truthy() {
                return;
            }
            let open = r.clone();
            let done = f0(move || {
                if get(&open, "kind") == "line" && hv("lastLineDimCrossed").is_truthy() {
                    hc("toolLog", &[t("linedim.crossed").into()]);
                }
                finish_change();
                dims_changed();
                JsValue::UNDEFINED
            });
            hc("editDimValue", &[r, c, done]);
        },
        60,
    );
}

fn handle_center_arc_click() {
    let p = cp(&lg("world"));
    let pts = points();
    let k = len(&pts);
    if k == 0.0 {
        ls("points", Array::of1(&p));
        return;
    }
    if k == 1.0 {
        if dist(&p, &crate::edcmd::at(&pts, 0)) < screen_dist(3.0) {
            return;
        }
        mcall(&pts, "push", &[p]);
        return;
    }
    let a = if len(&points()) != 2.0 {
        JsValue::NULL
    } else {
        let p2 = points();
        let snap = if shift() { PI / 12.0 } else { 0.0 };
        let job = obj(&[
            ("op", "centerArc".into()),
            ("c", crate::edcmd::at(&p2, 0)),
            ("start", crate::edcmd::at(&p2, 1)),
            ("mouse", lg("world")),
            ("ccw", (!ctrl_or_alt()).into()),
            ("snapRad", snap.into()),
        ]);
        let ok = f1(|x| {
            let good = x.is_null()
                || (x.is_object()
                    && Object::values(x.unchecked_ref::<Object>())
                        .iter()
                        .all(|v| v.as_f64().map(|f| f.is_finite()).unwrap_or(true)));
            good.into()
        });
        hc("inputsNow", &[job, ok])
    };
    if !a.is_truthy() {
        return;
    }
    ls("points", Array::new());
    ls("label", "");
    let (s, e, m) = (get(&a, "start"), get(&a, "end"), get(&a, "mid"));
    let arc = hc("createArc", &[get(&s, "x"), get(&s, "y"), get(&e, "x"), get(&e, "y"), get(&m, "x"), get(&m, "y")]);
    add_shapes(&[arc]);
}

fn handle_arc_click() {
    let p = cp(&lg("world"));
    let pts = points();
    let k = len(&pts);
    if k == 0.0 {
        ls("points", Array::of1(&p));
        return;
    }
    if k == 1.0 {
        if dist(&p, &crate::edcmd::at(&pts, 0)) < screen_dist(3.0) {
            return;
        }
        mcall(&pts, "push", &[p]);
        return;
    }
    // 3. Klick: Wölbung
    let (a, b) = (crate::edcmd::at(&pts, 0), crate::edcmd::at(&pts, 1));
    let arc = hc("createArc", &[get(&a, "x"), get(&a, "y"), get(&b, "x"), get(&b, "y"), get(&p, "x"), get(&p, "y")]);
    ls("points", Array::new());
    add_shapes(&[arc]);
}

/// Bezugspunkt für „@“ in der Befehlszeile: letzter Punkt der laufenden Zeichnung, null = es wird nichts gezeichnet
fn drawing_base() -> JsValue {
    let tool = current_tool();
    if (tool == "line" || tool == "arc" || tool == "arcCenter") && len(&points()) > 0.0 {
        return last_point();
    }
    if mode() == "dragDraw" && lg("dragStart").is_truthy() {
        lg("dragStart")
    } else {
        JsValue::NULL
    }
}

/// Wie ein Klick an Stelle p (Welt-Pixel) mit dem aktuellen Zeichenwerkzeug – für getippte Punkte. false = Werkzeug zeichnet nicht
fn place_point(p: &JsValue) -> bool {
    let tool = current_tool();
    hc("closeTypedBox", &[]);
    let mouse = cp(&lg("raw"));
    ls("world", cp(p));
    ls("raw", cp(p));
    ls("snap", JsValue::NULL);
    match tool.as_str() {
        "line" => handle_line_click(),
        "arc" => handle_arc_click(),
        "arcCenter" => handle_center_arc_click(),
        "text" => {
            hc("openTextDialog", &[cp(p)]);
        }
        "rect" | "ellipse" | "circle" | "polygon" | "star" | "slot" | "ring" | "measure" => {
            if mode() == "dragDraw" && lg("dragStart").is_truthy() {
                finish_drag_draw(&tool);
            } else {
                ls("dragStart", cp(p));
                set_mode("dragDraw");
                ls("clickDraw", true);
            }
        }
        _ => return false,
    }
    // die Vorschau läuft danach wieder zur Maus
    ls("raw", mouse);
    update_snap();
    update_label();
    redraw();
    true
}

fn finish_drag_draw(tool: &str) {
    let start = lg("dragStart");
    set_mode("idle");
    let w = lg("world");
    let size = dist(&w, &start);
    let min_size = screen_dist(3.0);
    let click_draw = || lg("clickDraw").is_truthy();

    if tool == "measure" {
        if size <= min_size && !click_draw() {
            ls("clickDraw", true);
            set_mode("dragDraw");
            return;
        }
        ls("clickDraw", false);
        ls("measure", if size > min_size { obj(&[("a", start.clone()), ("b", cp(&w))]) } else { JsValue::NULL });
        ls("dragStart", JsValue::NULL);
        ls("label", "");
        return;
    }
    ls("dragStart", start.clone());
    if size < min_size {
        // Klick ohne Ziehen: Startpunkt bleibt, der nächste Klick (oder getippte Maße + Enter) setzt die Form
        if !click_draw() {
            ls("clickDraw", true);
            set_mode("dragDraw");
            return;
        }
        ls("dragStart", JsValue::NULL);
        ls("clickDraw", false);
        return;
    }
    ls("clickDraw", false);

    let poly = |pts: JsValue| hc("createPolyline", &[pts, true.into(), "outside".into()]);
    let (sx, sy) = (get(&start, "x"), get(&start, "y"));
    let wide = |r: &JsValue| (n(r, "x1") - n(r, "x0")).abs() > 0.0 && (n(r, "y1") - n(r, "y0")).abs() > 0.0;
    match tool {
        "rect" => {
            let r = drag_rect();
            if wide(&r) {
                let rad = n(&hv("options"), "rectRadius") * mm();
                let pts = hc("makeRectPoints", &[get(&r, "x0"), get(&r, "y0"), get(&r, "x1"), get(&r, "y1"), rad.into()]);
                add_shapes(&[poly(pts)]);
            }
        }
        // echter Kreis um den ersten Punkt (wird mit G2/G3 gefräst)
        "circle" => add_shapes(&[hc("createCircle", &[sx, sy, size.into()])]),
        "ellipse" => {
            let r = drag_rect();
            let (x0, y0, x1, y1) = (n(&r, "x0"), n(&r, "y0"), n(&r, "x1"), n(&r, "y1"));
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let (rx, ry) = ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
            if rx > 0.0 && ry > 0.0 {
                if (rx - ry).abs() < 1e-9 {
                    add_shapes(&[hc("createCircle", &[cx.into(), cy.into(), rx.into()])]);
                } else {
                    add_shapes(&[poly(hc("makeEllipsePoints", &[cx.into(), cy.into(), rx.into(), ry.into()]))]);
                }
            }
        }
        "polygon" => add_shapes(&[poly(drag_polygon_points())]),
        "star" => add_shapes(&[poly(drag_star_points())]),
        "slot" => {
            let r = drag_rect();
            if wide(&r) {
                add_shapes(&[poly(drag_slot_points())]);
            }
        }
        "ring" => {
            let wall = n(&hv("options"), "ringWall") * mm();
            let job = obj(&[("op", "ring".into()), ("outer", size.into()), ("wall", wall.into())]);
            let ok = f1(|x| (x.is_null() || x.as_f64().map(|f| f.is_finite()).unwrap_or(false)).into());
            let inner = hc("inputsNow", &[job, ok]);
            if inner.is_null() {
                hc("toolLog", &[t("ring.tooThickLog").into()]);
            } else {
                // Außen und Loch gehören zusammen und bleiben echte Kreise (G2)
                let group_id = format!("grp-{}", jstr(&hc("newId", &[])));
                let g = obj(&[("groupId", group_id.as_str().into())]);
                let outer = hc("createCircle", &[sx.clone(), sy.clone(), size.into()]);
                Object::assign(outer.unchecked_ref::<Object>(), g.unchecked_ref::<Object>());
                let hole = hc("createCircle", &[sx, sy, inner, "inside".into()]);
                Object::assign(hole.unchecked_ref::<Object>(), g.unchecked_ref::<Object>());
                add_shapes(&[outer, hole]);
            }
        }
        _ => {}
    }
    ls("dragStart", JsValue::NULL);
    ls("label", "");
}

// ------------------------------------------------------------------ Doppelklick, Tasten, Cursor

fn on_double_click(sx: f64, sy: f64) {
    let tool = current_tool();
    // Doppelklick auf eine Maßzahl: Wert eingeben
    let d = hc("dimAt", &[sx.into(), sy.into()]);
    let c = canvas();
    if d.is_truthy() && c.is_truthy() {
        hc("dimCancel", &[]);
        let done = f0(|| {
            finish_change();
            dims_changed();
            JsValue::UNDEFINED
        });
        hc("editDimValue", &[d, c, done]);
        return;
    }
    let gc = hc("conAt", &[sx.into(), sy.into()]);
    if gc.is_truthy() {
        let ov = st(|s| s.open_value.clone());
        hc("conEdit", &[gc, ov, f0(|| {
            finish_change();
            JsValue::UNDEFINED
        })]);
        return;
    }
    match tool.as_str() {
        "line" => finish_line(false),
        "node" => {
            if hc("nodeDblClick", &[hc("toWorld", &[sx.into(), sy.into()]), sx.into(), sy.into()]).is_truthy() {
                finish_change();
            }
        }
        "pen" => {
            let s = hc("penFinish", &[false.into()]);
            if s.is_truthy() {
                add_shapes(&[s]);
            }
        }
        "select" => {
            let w = hc("toWorld", &[sx.into(), sy.into()]);
            let hit = hit_test(n(&w, "x"), n(&w, "y"));
            let fin = || {
                f0(|| {
                    finish_change();
                    JsValue::UNDEFINED
                })
            };
            if hit.is_truthy() && get(&hit, "textData").is_truthy() {
                hc("editTextGroup", &[hit.clone()]);
            }
            if hit.is_truthy() && get(&hit, "qrData").is_truthy() {
                hc("openQrDialog", &[f0(|| JsValue::UNDEFINED), fin(), hit.clone()]);
            }
            if hit.is_truthy() && ty(&hit) == "image" {
                hc("openEngraveDialog", &[hit, JsValue::UNDEFINED, fin()]);
            }
        }
        _ => {}
    }
}

/// Gibt true zurück, wenn die Taste verarbeitet wurde
fn on_tool_key(e: &JsValue) -> bool {
    read_modifiers(e);
    let tool = current_tool();
    if start_typing(e) {
        return true;
    }
    let key = jstr(&get(e, "key"));
    let pen_nodes = || len(&get(&hv("pen"), "nodes"));
    if key == "Escape" {
        let busy = len(&points()) > 0.0
            || mode() != "idle"
            || lg("measure").is_truthy()
            || pen_nodes() > 0.0
            || get(&hv("dimTool"), "a").is_truthy()
            || lg("clickDraw").is_truthy()
            || get(&pick(), "cancel").is_truthy();
        sv(&hv("dimSel"), "cur", JsValue::NULL);
        if busy {
            cancel_current();
        } else if tool != "select" {
            set_tool("select");
        } else {
            sv(&app(), "selectedShapeIds", Array::new());
        }
        finish_change();
        return true;
    }
    if key == "Enter" && tool == "line" && len(&points()) >= 2.0 {
        finish_line(false);
        return true;
    }
    if key == "Enter" && tool == "pen" && pen_nodes() != 0.0 && !pen_nodes().is_nan() {
        let s = hc("penFinish", &[false.into()]);
        if s.is_truthy() {
            add_shapes(&[s]);
        }
        redraw();
        return true;
    }
    let del = key == "Delete" || key == "Backspace";
    // gewählte Bedingung löschen (nicht die Form)
    if del && get(&hv("conTool"), "sel").is_truthy() {
        hc("conDeleteSelected", &[]);
        finish_change();
        return true;
    }
    // gewähltes Maß löschen (nicht die Form)
    let ds = hv("dimSel");
    if del && get(&ds, "cur").is_truthy() {
        hc("deleteDim", &[get(&ds, "cur")]);
        sv(&ds, "cur", JsValue::NULL);
        finish_change();
        return true;
    }
    // Punkte bearbeiten: Entf löscht nur den gewählten Knoten, nicht die ganze Form
    if del && tool == "node" && n(&hv("nodeEdit"), "sel") >= 0.0 {
        hc("nodeDelete", &[]);
        finish_change();
        return true;
    }
    false
}

fn update_cursor() {
    let c = canvas();
    if !c.is_truthy() {
        return;
    }
    let tool = current_tool();
    let m = mode();
    let cur: JsValue = if m == "panning" {
        "grabbing".into()
    } else if tool == "pan" || lg("spaceDown").is_truthy() {
        "grab".into()
    } else if tool == "select" {
        if m == "rotating" {
            "grabbing".into()
        } else if m == "moving" {
            "move".into()
        } else {
            let sc = lg("screen");
            let (x, y) = (get(&sc, "x"), get(&sc, "y"));
            let handle = if !arr(&hc("selectedShapes", &[])).is_empty() { hc("handleAt", &[x.clone(), y.clone()]) } else { JsValue::NULL };
            if handle.is_truthy() {
                crate::edcmd::idx(&hv("HANDLE_CURSORS"), &get(&handle, "name"))
            } else if lg("hover").is_truthy() || hc("insideSelectionBox", &[x, y]).is_truthy() {
                "move".into()
            } else {
                "default".into()
            }
        }
    } else if tool == "text" {
        "text".into()
    } else {
        "crosshair".into()
    };
    sv(&get(&c, "style"), "cursor", cur);
}

// ------------------------------------------------------------------ Schnittstelle zum Fenster

/// Werkzeuge und gemeinsamer Zustand des Fensters (tools.ts)
#[wasm_bindgen]
pub fn dt_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
    if st(|s| s.open_value.is_undefined()) {
        let ov = Closure::<dyn Fn(JsValue, JsValue)>::new(open_value).into_js_value();
        st(|s| s.open_value = ov);
        // letzte Mausposition für die Wert-Eingabe der Bedingungen
        let mv = Closure::<dyn Fn(JsValue)>::new(|e: JsValue| {
            let p = (n(&e, "clientX"), n(&e, "clientY"));
            st(|s| s.last_client = p);
        })
        .into_js_value();
        mcall(&js_sys::global().into(), "addEventListener", &["mousemove".into(), mv, true.into()]);
    }
}
#[wasm_bindgen]
pub fn dt_init(canvas: JsValue, redraw_f: JsValue) {
    st(|s| {
        s.canvas = canvas;
        s.redraw = redraw_f;
    });
}
#[wasm_bindgen]
pub fn dt_hint(name: &str) -> String {
    tool_hint(name)
}
#[wasm_bindgen]
pub fn dt_current_tool() -> String {
    current_tool()
}
#[wasm_bindgen]
pub fn dt_set_tool(name: &str) {
    set_tool(name)
}
#[wasm_bindgen]
pub fn dt_cancel() {
    cancel_current()
}
#[wasm_bindgen]
pub fn dt_add_shapes(shapes: JsValue) {
    add_shapes(&arr(&shapes))
}
#[wasm_bindgen]
pub fn dt_down(e: JsValue, sx: f64, sy: f64) {
    on_mouse_down(&e, sx, sy)
}
#[wasm_bindgen]
pub fn dt_move(e: JsValue, sx: f64, sy: f64) {
    on_mouse_move(&e, sx, sy)
}
#[wasm_bindgen]
pub fn dt_up(e: JsValue, sx: f64, sy: f64) {
    on_mouse_up(&e, sx, sy)
}
#[wasm_bindgen]
pub fn dt_dbl(sx: f64, sy: f64) {
    on_double_click(sx, sy)
}
#[wasm_bindgen]
pub fn dt_key(e: JsValue) -> bool {
    on_tool_key(&e)
}
#[wasm_bindgen]
pub fn dt_cursor() {
    update_cursor()
}
#[wasm_bindgen]
pub fn dt_measure_text(a: JsValue, b: JsValue) -> String {
    measure_text(&a, &b)
}
#[wasm_bindgen]
pub fn dt_drag_rect() -> JsValue {
    drag_rect()
}
#[wasm_bindgen]
pub fn dt_star_points() -> JsValue {
    drag_star_points()
}
#[wasm_bindgen]
pub fn dt_slot_points() -> JsValue {
    drag_slot_points()
}
#[wasm_bindgen]
pub fn dt_center_arc() -> JsValue {
    preview_center_arc()
}
#[wasm_bindgen]
pub fn dt_polygon_points() -> JsValue {
    drag_polygon_points()
}
#[wasm_bindgen]
pub fn dt_finish_line(close: bool) {
    finish_line(close)
}
#[wasm_bindgen]
pub fn dt_drawing_base() -> JsValue {
    drawing_base()
}
#[wasm_bindgen]
pub fn dt_place_point(p: JsValue) -> bool {
    place_point(&p)
}
