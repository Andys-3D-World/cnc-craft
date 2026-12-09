//! ÜBERLAGERUNG IN RUST – vorher src/editor/overlay.ts (gleiche Zeichen-Befehle in gleicher Reihenfolge).
//!
//! Alles, was über die Formen gezeichnet wird, aber nicht zum Werkstück gehört: Drehachsen-Band, Hervorhebung unter der
//! Maus, verknüpfte Kopien, Auswahlrahmen mit Griffen und Größe, Rahmen-Auswahl, Zeichen-Vorschau, Vorschau der
//! Werkzeug-Fenster, Start/Richtung-Pfeile, Linie bemaßen / Trimmen / Ecke / Verlängern, Maße, Bedingungen, Kurven-Knoten,
//! Messlinie, Fangpunkt, Info an der Maus und die Statuszeile. Gezeichnet wird auf den Aufnehmer des Fensters
//! (overlayRec.ts) bzw. auf jede 2D-Leinwand; was die anderen Teile zeichnen, rufen wir über die Hülle.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj, Host};
use js_sys::{Array, Function, JsString, Math, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

type R<T> = Result<T, JsValue>;

const PREVIEW: &str = "rgba(0, 255, 204, 0.95)";
const SELECT: &str = "#34d17b";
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
/// `o.k` mit Fehler wie in JS, wenn o fehlt
fn sget(o: &JsValue, k: &str) -> R<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Err(js_sys::TypeError::new(&format!("Cannot read properties of {} (reading '{k}')", jstr(o))).into());
    }
    Ok(get(o, k))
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
fn dash(ctx: &JsValue, d: &[f64]) -> R<()> {
    let a: Array = d.iter().map(|v| JsValue::from(*v)).collect();
    mc(ctx, "setLineDash", &[a.into()]).map(|_| ())
}
fn go(ctx: &JsValue, k: &str) -> R<()> {
    mc(ctx, k, &[]).map(|_| ())
}
fn mv(ctx: &JsValue, x: f64, y: f64) -> R<()> {
    mc(ctx, "moveTo", &[x.into(), y.into()]).map(|_| ())
}
fn ln(ctx: &JsValue, x: f64, y: f64) -> R<()> {
    mc(ctx, "lineTo", &[x.into(), y.into()]).map(|_| ())
}
fn arc(ctx: &JsValue, x: f64, y: f64, r: f64, a1: f64) -> R<()> {
    mc(ctx, "arc", &[x.into(), y.into(), r.into(), 0.into(), a1.into()]).map(|_| ())
}
fn to_screen(x: f64, y: f64) -> R<(f64, f64)> {
    let p = c("toScreen", &[x.into(), y.into()])?;
    Ok((num(&p, "x"), num(&p, "y")))
}
fn spt(p: &JsValue) -> R<(f64, f64)> {
    to_screen(num(p, "x"), num(p, "y"))
}
fn app() -> R<JsValue> {
    c("app", &[])
}
fn live() -> JsValue {
    hv("live")
}
fn mode_is(m: &str) -> bool {
    s_is(&get(&live(), "mode"), m)
}
fn text_w(ctx: &JsValue, s: &str) -> R<f64> {
    Ok(num(&mc(ctx, "measureText", &[s.into()])?, "width"))
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}

// ------------------------------------------------------------------ Hauptteil

/// bar = false: ohne Statuszeile (Entwurf in 3D malt sie getrennt)
fn draw_overlay(ctx: &JsValue, canvas: &JsValue, bar: bool) -> R<()> {
    go(ctx, "save")?;
    let tool = c("currentTool", &[])?;
    let tl = jstr(&tool);
    let lv = live();
    // ---- Drehachse: Band für den abgewickelten Umfang ----
    if !c("isPlasma", &[])?.is_truthy() {
        let bed = c("bedSizeMm", &[])?;
        let w = get(&bed, "w");
        let bed2 = c("bedSizeMm", &[])?;
        c("drawRotaryBand", &[ctx.clone(), hv("toScreen"), w, get(&bed2, "h")])?;
    }

    // ---- Hover: Form unter der Maus leicht hervorheben ----
    if tl == "select" && mode_is("idle") {
        let hov = get(&lv, "hover");
        if hov.is_truthy() && !mc(&sget(&app()?, "selectedShapeIds")?, "includes", &[sget(&hov, "id")?])?.is_truthy() {
            stroke_shape(ctx, &hov, "rgba(255,255,255,0.55)", 3.0)?;
        }
    }

    // ---- Verknüpfte Kopien ----
    c("drawLinkMarks", &[ctx.clone(), sget(&app()?, "selectedShapeIds")?])?;

    // ---- Auswahlrahmen mit Griffen ----
    let sel = c("selectedShapes", &[])?;
    if jnum(&get(&sel, "length")) != 0.0 && !mode_is("boxselect") {
        draw_selection_frame(ctx)?;
    }

    // ---- Rahmen-Auswahl ----
    if mode_is("boxselect") {
        let (a, b) = (get(&lv, "boxStart"), get(&lv, "screen"));
        let (ax, ay, bx, by) = (num(&a, "x"), num(&a, "y"), num(&b, "x"), num(&b, "y"));
        let crossing = bx < ax;
        dash(ctx, if crossing { &[5.0, 4.0] } else { &[] })?;
        set(ctx, "strokeStyle", if crossing { SELECT } else { "#37a6ff" });
        set(ctx, "fillStyle", if crossing { "rgba(52, 209, 123, 0.08)" } else { "rgba(55, 166, 255, 0.08)" });
        set(ctx, "lineWidth", 1.2);
        let (x, y, w, hh) = (Math::min(ax, bx), Math::min(ay, by), (bx - ax).abs(), (by - ay).abs());
        mc(ctx, "fillRect", &[x.into(), y.into(), w.into(), hh.into()])?;
        mc(ctx, "strokeRect", &[x.into(), y.into(), w.into(), hh.into()])?;
        dash(ctx, &[])?;
    }

    // ---- Zeichen-Vorschau ----
    draw_tool_preview(ctx, &tl)?;
    draw_live_preview(ctx)?;
    draw_cut_marks(ctx)?;
    // ---- Linie bemaßen: welches Stück, und welches Ende wandert (Punkt) ----
    let ldh = get(&hv("lineDimHover"), "pick");
    if tl == "lineDim" && ldh.is_truthy() {
        set(ctx, "strokeStyle", "#ffe14d");
        set(ctx, "lineWidth", 3);
        poly_path(ctx, &[get(&ldh, "a"), get(&ldh, "b")], false)?;
        go(ctx, "stroke")?;
        let m = spt(&get(&ldh, "moved"))?;
        set(ctx, "fillStyle", "#ffe14d");
        go(ctx, "beginPath")?;
        arc(ctx, m.0, m.1, 5.0, TAU)?;
        go(ctx, "fill")?;
    }
    // ---- Trim: gelb, was beim Klick wegfällt ----
    let removed = get(&hv("trimHover"), "removed");
    if tl == "trim" && removed.is_truthy() {
        set(ctx, "strokeStyle", "#ffe14d");
        set(ctx, "lineWidth", 3);
        poly_path(ctx, &arr(&removed), false)?;
        go(ctx, "stroke")?;
    }
    // ---- Ecke: Ecke markieren, neue Rundung/Fase gelb ----
    let ch = hv("cornerHover");
    let corner = get(&ch, "corner");
    if tl == "corner" && corner.is_truthy() {
        let p = spt(&corner)?;
        set(ctx, "strokeStyle", "#ffe14d");
        set(ctx, "lineWidth", 1.5);
        go(ctx, "beginPath")?;
        arc(ctx, p.0, p.1, 7.0, TAU)?;
        go(ctx, "stroke")?;
        let piece = get(&ch, "piece");
        if piece.is_truthy() {
            set(ctx, "lineWidth", 3);
            poly_path(ctx, &arr(&piece), false)?;
            go(ctx, "stroke")?;
        }
    }
    // ---- Verlängern: gestrichelt bis zur nächsten Form ----
    let ext = get(&ch, "ext");
    if tl == "extend" && ext.is_truthy() {
        set(ctx, "strokeStyle", "#ffe14d");
        set(ctx, "lineWidth", 2.5);
        poly_path(ctx, &[get(&ext, "a"), get(&ext, "b")], false)?;
        dash(ctx, &[6.0, 4.0])?;
        go(ctx, "stroke")?;
        dash(ctx, &[])?;
    }
    // ---- Maße (immer sichtbar) + Vorschau beim Bemaßen ----
    c("drawDims", &[ctx.clone()])?;
    if tl == "dim" {
        c("drawDimPreview", &[ctx.clone()])?;
    }
    c("drawConstraints", &[ctx.clone(), tool.clone()])?;
    // ---- Kurven: Knoten und Tangenten ----
    if tl == "node" || tl == "pen" {
        c("drawBezierOverlay", &[ctx.clone(), tool.clone()])?;
    }

    // ---- Messlinie (bleibt stehen, bis neu gemessen wird) ----
    let meas = get(&lv, "measure");
    if meas.is_truthy() {
        draw_measure(ctx, &get(&meas, "a"), &get(&meas, "b"))?;
    }

    // ---- Fangpunkt ----
    let snap = get(&lv, "snap");
    if snap.is_truthy() {
        draw_snap_marker(ctx, num(&snap, "x"), num(&snap, "y"), &jstr(&get(&snap, "kind")))?;
    }

    // ---- Info an der Maus ----
    let label = get(&lv, "label");
    if label.is_truthy() {
        set(ctx, "font", "12px monospace");
        let tw = num(&mc(ctx, "measureText", &[label.clone()])?, "width");
        let sc = get(&lv, "screen");
        let (x, y) = (num(&sc, "x") + 16.0, num(&sc, "y") + 26.0);
        set(ctx, "fillStyle", "rgba(18, 18, 22, 0.88)");
        mc(ctx, "fillRect", &[(x - 5.0).into(), (y - 13.0).into(), (tw + 10.0).into(), 19.into()])?;
        set(ctx, "fillStyle", "#e6e6ee");
        mc(ctx, "fillText", &[label, x.into(), y.into()])?;
    }

    if bar {
        draw_status_bar(ctx, canvas, &tool)?;
    }
    go(ctx, "restore")
}

fn machine_kind() -> R<&'static str> {
    Ok(if c("isPlasma", &[])?.is_truthy() {
        "plasma"
    } else if c("isLaser", &[])?.is_truthy() {
        "laser"
    } else {
        "mill"
    })
}

/// Startpunkt (Kreis) und Richtung (Pfeil) von Hand gesetzter Konturen, immer sichtbar (cutset.rs)
fn draw_cut_marks(ctx: &JsValue) -> R<()> {
    let kind = machine_kind()?;
    let lp = hv("livePreview");
    let hide = get(&lp, "hideMarksOf");
    for s in arr(&sget(&app()?, "shapes")?) {
        if !crate::cutset::has_cut_setting(&s) || mc(&hide, "has", &[get(&s, "id")])?.is_truthy() {
            continue;
        }
        let path0 = js_sys::Reflect::get(&c("shapeToPaths", &[s.clone()])?, &0.into()).unwrap_or(JsValue::UNDEFINED);
        let m = crate::cutset::cut_mark_of(&s, &path0, &kind);
        if m.is_truthy() {
            draw_cut_mark(ctx, &m)?;
        }
    }
    for m in arr(&get(&lp, "marks")) {
        draw_cut_mark(ctx, &m)?;
    }
    Ok(())
}

fn draw_cut_mark(ctx: &JsValue, m: &JsValue) -> R<()> {
    let p = spt(&get(m, "at"))?;
    let dir = get(m, "dir");
    let (dx, dy) = (num(&dir, "x"), -num(&dir, "y")); // Bildschirm: Y nach unten
    let (l, w) = (16.0, 5.0);
    let tip = (p.0 + dx * l, p.1 + dy * l);
    go(ctx, "save")?;
    set(ctx, "strokeStyle", "#ffb454");
    set(ctx, "fillStyle", "#ffb454");
    set(ctx, "lineWidth", 2);
    go(ctx, "beginPath")?;
    mv(ctx, p.0, p.1)?;
    ln(ctx, tip.0, tip.1)?;
    go(ctx, "stroke")?;
    go(ctx, "beginPath")?;
    mv(ctx, tip.0 + dx * 5.0, tip.1 + dy * 5.0)?;
    ln(ctx, tip.0 - dy * w, tip.1 + dx * w)?;
    ln(ctx, tip.0 + dy * w, tip.1 - dx * w)?;
    go(ctx, "closePath")?;
    go(ctx, "fill")?;
    go(ctx, "beginPath")?;
    arc(ctx, p.0, p.1, 4.0, TAU)?;
    if get(m, "fixedStart").is_truthy() {
        go(ctx, "fill")?;
    } else {
        set(ctx, "fillStyle", "#1f1f26");
        go(ctx, "fill")?;
        go(ctx, "stroke")?;
    }
    go(ctx, "restore")
}

/// Vorschau der Werkzeug-Fenster (Array, Text auf Pfad …): blass = vorher, leuchtend = nachher
fn draw_live_preview(ctx: &JsValue) -> R<()> {
    let lp = hv("livePreview");
    set(ctx, "lineWidth", 1.2);
    set(ctx, "strokeStyle", "rgba(255, 180, 84, 0.55)");
    for p in arr(&get(&lp, "ghost")) {
        poly_path(ctx, &arr(&get(&p, "pts")), get(&p, "closed").is_truthy())?;
        go(ctx, "stroke")?;
    }
    set(ctx, "strokeStyle", PREVIEW);
    for p in arr(&get(&lp, "paths")) {
        poly_path(ctx, &arr(&get(&p, "pts")), get(&p, "closed").is_truthy())?;
        go(ctx, "stroke")?;
    }
    set(ctx, "fillStyle", PREVIEW);
    for d in arr(&get(&lp, "dots")) {
        let s = spt(&d)?;
        go(ctx, "beginPath")?;
        arc(ctx, s.0, s.1, 3.0, TAU)?;
        go(ctx, "fill")?;
    }
    Ok(())
}

fn poly_path(ctx: &JsValue, pts: &[JsValue], closed: bool) -> R<()> {
    go(ctx, "beginPath")?;
    for (i, p) in pts.iter().enumerate() {
        if p.is_undefined() {
            continue; // Lücke im Feld (forEach überspringt sie)
        }
        let s = spt(p)?;
        if i == 0 {
            mv(ctx, s.0, s.1)?;
        } else {
            ln(ctx, s.0, s.1)?;
        }
    }
    if closed {
        go(ctx, "closePath")?;
    }
    Ok(())
}

fn stroke_shape(ctx: &JsValue, shape: &JsValue, color: &str, width: f64) -> R<()> {
    set(ctx, "strokeStyle", color);
    set(ctx, "lineWidth", width);
    for p in arr(&c("shapeToPaths", &[shape.clone()])?) {
        poly_path(ctx, &arr(&get(&p, "pts")), get(&p, "closed").is_truthy())?;
        go(ctx, "stroke")?;
    }
    Ok(())
}

/// o selbst, mit Fehler wie in JS, wenn o fehlt (beim Lesen von k)
fn need(o: &JsValue, k: &str) -> R<JsValue> {
    sget(o, k).map(|_| o.clone())
}
fn find_handle(hs: &[JsValue], name: &str) -> JsValue {
    hs.iter().find(|h| s_is(&get(h, "name"), name)).cloned().unwrap_or(JsValue::UNDEFINED)
}

fn draw_selection_frame(ctx: &JsValue) -> R<()> {
    let b = c("selectionBounds", &[])?;
    if !b.is_truthy() {
        return Ok(());
    }
    let hs = arr(&c("selectionHandles", &[])?);
    let (nw, se, n, rot) = (find_handle(&hs, "nw"), find_handle(&hs, "se"), find_handle(&hs, "n"), find_handle(&hs, "rotate"));
    let (nwx, nwy) = (num(&need(&nw, "sx")?, "sx"), num(&nw, "sy"));
    let (sex, sey) = (num(&need(&se, "sx")?, "sx"), num(&se, "sy"));

    set(ctx, "strokeStyle", "rgba(52, 209, 123, 0.8)");
    set(ctx, "lineWidth", 1);
    dash(ctx, &[4.0, 3.0])?;
    mc(ctx, "strokeRect", &[nwx.into(), nwy.into(), (sex - nwx).into(), (sey - nwy).into()])?;
    dash(ctx, &[])?;

    // Verbindung zum Dreh-Griff
    go(ctx, "beginPath")?;
    mv(ctx, num(&need(&n, "sx")?, "sx"), num(&n, "sy"))?;
    ln(ctx, num(&need(&rot, "sx")?, "sx"), num(&rot, "sy"))?;
    go(ctx, "stroke")?;

    let size = jnum(&hv("HANDLE_SIZE"));
    for hd in &hs {
        let (x, y) = (num(hd, "sx"), num(hd, "sy"));
        if s_is(&get(hd, "name"), "rotate") {
            go(ctx, "beginPath")?;
            arc(ctx, x, y, 6.0, TAU)?;
            set(ctx, "fillStyle", "#1f1f26");
            go(ctx, "fill")?;
            set(ctx, "strokeStyle", SELECT);
            set(ctx, "lineWidth", 1.5);
            go(ctx, "stroke")?;
            go(ctx, "beginPath")?;
            arc(ctx, x, y, 2.5, std::f64::consts::PI * 1.5)?;
            go(ctx, "stroke")?;
            continue;
        }
        set(ctx, "fillStyle", "#1f1f26");
        mc(ctx, "fillRect", &[(x - size / 2.0).into(), (y - size / 2.0).into(), size.into(), size.into()])?;
        set(ctx, "strokeStyle", SELECT);
        set(ctx, "lineWidth", 1.5);
        mc(ctx, "strokeRect", &[(x - size / 2.0).into(), (y - size / 2.0).into(), size.into(), size.into()])?;
    }

    // Drehpunkt beim Drehen
    if mode_is("rotating") {
        let cp = spt(&get(&live(), "center"))?;
        set(ctx, "strokeStyle", SELECT);
        go(ctx, "beginPath")?;
        mv(ctx, cp.0 - 7.0, cp.1)?;
        ln(ctx, cp.0 + 7.0, cp.1)?;
        mv(ctx, cp.0, cp.1 - 7.0)?;
        ln(ctx, cp.0, cp.1 + 7.0)?;
        go(ctx, "stroke")?;
    }

    // Größe unter dem Rahmen
    set(ctx, "font", "11px monospace");
    set(ctx, "fillStyle", "rgba(52, 209, 123, 0.95)");
    let fw = jstr(&c("fmtMm", &[(num(&b, "maxX") - num(&b, "minX")).into()])?);
    let fh = jstr(&c("fmtMm", &[(num(&b, "maxY") - num(&b, "minY")).into()])?);
    let txt = format!("{fw} × {fh} {}", jstr(&c("unitName", &[])?));
    mc(ctx, "fillText", &[txt.into(), nwx.into(), (sey + 16.0).into()])?;
    Ok(())
}

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> R<Vec<JsValue>> {
    Ok(arr(&c("makeEllipsePoints", &[cx.into(), cy.into(), rx.into(), ry.into()])?))
}
fn center_dot(ctx: &JsValue, p: &JsValue) -> R<()> {
    let s = spt(p)?;
    go(ctx, "beginPath")?;
    arc(ctx, s.0, s.1, 2.5, TAU)?;
    set(ctx, "fillStyle", PREVIEW);
    go(ctx, "fill")
}

fn draw_tool_preview(ctx: &JsValue, tool: &str) -> R<()> {
    set(ctx, "strokeStyle", PREVIEW);
    set(ctx, "lineWidth", 1.6);
    let lv = live();
    let w = get(&lv, "world");
    let pick = hv("pick");

    // Versatz offener Linien: Vorschau auf der Seite der Maus
    let lines = get(&pick, "lines");
    if lines.is_truthy() {
        go(ctx, "save")?;
        set(ctx, "strokeStyle", "#ffe14d");
        set(ctx, "lineWidth", 2);
        dash(ctx, &[6.0, 4.0])?;
        for l in arr(&lines) {
            poly_path(ctx, &arr(&l), false)?;
            go(ctx, "stroke")?;
        }
        go(ctx, "restore")?;
    }
    // Befehlszeile wartet auf den zweiten Punkt: Gummiband vom ersten Punkt
    let from = get(&pick, "from");
    if get(&pick, "hook").is_truthy() && from.is_truthy() {
        poly_path(ctx, &[from.clone(), w.clone()], false)?;
        dash(ctx, &[5.0, 4.0])?;
        go(ctx, "stroke")?;
        dash(ctx, &[])?;
        let s = spt(&from)?;
        go(ctx, "beginPath")?;
        arc(ctx, s.0, s.1, 3.0, TAU)?;
        set(ctx, "fillStyle", PREVIEW);
        go(ctx, "fill")?;
    }

    let points = arr(&get(&lv, "points"));
    if tool == "line" && !points.is_empty() {
        let mut list = points.clone();
        list.push(w.clone());
        poly_path(ctx, &list, false)?;
        go(ctx, "stroke")?;
        // Startpunkt markieren (zum Schließen anklicken)
        let s0 = spt(&points[0])?;
        mc(ctx, "strokeRect", &[(s0.0 - 4.0).into(), (s0.1 - 4.0).into(), 8.into(), 8.into()])?;
        return Ok(());
    }

    if tool == "arcCenter" && !points.is_empty() {
        let p0 = &points[0];
        center_dot(ctx, p0)?;
        set(ctx, "strokeStyle", PREVIEW);
        set(ctx, "lineWidth", 1.2);
        let a = c("previewCenterArc", &[])?;
        if a.is_truthy() {
            let sweep = num(&a, "sweep");
            let steps = Math::max(8.0, (sweep.abs() / 0.05).ceil());
            let start = get(&a, "start");
            let (px, py) = (num(p0, "x"), num(p0, "y"));
            let a0 = Math::atan2(num(&start, "y") - py, num(&start, "x") - px);
            let radius = num(&a, "radius");
            // Array.from({ length: steps + 1 }): ohne gültige Zahl kein Punkt
            let n = if steps.is_finite() && steps >= 0.0 { steps as usize + 1 } else { 0 };
            let pts: Vec<JsValue> = (0..n)
                .map(|i| {
                    let t = a0 + (sweep * i as f64) / steps;
                    pt(px + radius * Math::cos(t), py + radius * Math::sin(t))
                })
                .collect();
            poly_path(ctx, &pts, false)?;
            go(ctx, "stroke")?;
        } else {
            poly_path(ctx, &[p0.clone(), get(&lv, "world")], false)?;
            go(ctx, "stroke")?;
        }
        return Ok(());
    }
    if tool == "arc" && !points.is_empty() {
        let p = &points;
        if p.len() == 1 {
            poly_path(ctx, &[p[0].clone(), w.clone()], false)?;
            dash(ctx, &[4.0, 4.0])?;
            go(ctx, "stroke")?;
            dash(ctx, &[])?;
        } else {
            let (x0, y0, x1, y1, wx, wy) = (num(&p[0], "x"), num(&p[0], "y"), num(&p[1], "x"), num(&p[1], "y"), num(&w, "x"), num(&w, "y"));
            let fake = obj(&[
                ("type", "arc".into()),
                ("x", x0.into()),
                ("y", y0.into()),
                ("w", (x1 - x0).into()),
                ("h", (y1 - y0).into()),
                ("midX", wx.into()),
                ("midY", wy.into()),
            ]);
            let first = c("berechne3PunktBogen", &[x0.into(), y0.into(), x1.into(), y1.into(), wx.into(), wy.into()])?;
            let g = if first.is_truthy() { c("arcGeometry", &[fake.clone()])? } else { first };
            if g.is_truthy() {
                stroke_shape(ctx, &fake, PREVIEW, 1.6)?;
            } else {
                poly_path(ctx, &[p[0].clone(), p[1].clone()], false)?;
                go(ctx, "stroke")?;
            }
        }
        return Ok(());
    }

    let ds = get(&lv, "dragStart");
    if !mode_is("dragDraw") || !ds.is_truthy() {
        return Ok(());
    }
    let mm = jnum(&hv("MM"));
    let opts = hv("options");
    let (dsx, dsy) = (num(&ds, "x"), num(&ds, "y"));
    let (wx, wy) = (num(&w, "x"), num(&w, "y"));

    match tool {
        "rect" => {
            let r = c("dragRect", &[])?;
            let pts = arr(&c(
                "makeRectPoints",
                &[get(&r, "x0"), get(&r, "y0"), get(&r, "x1"), get(&r, "y1"), (num(&opts, "rectRadius") * mm).into()],
            )?);
            poly_path(ctx, &pts, true)?;
            go(ctx, "stroke")?;
        }
        "ellipse" => {
            let r = c("dragRect", &[])?;
            let (x0, y0, x1, y1) = (num(&r, "x0"), num(&r, "y0"), num(&r, "x1"), num(&r, "y1"));
            poly_path(ctx, &ellipse((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0)?, true)?;
            go(ctx, "stroke")?;
        }
        "polygon" => {
            poly_path(ctx, &arr(&c("dragPolygonPoints", &[])?), true)?;
            go(ctx, "stroke")?;
            center_dot(ctx, &ds)?;
        }
        "circle" => {
            let r = Math::hypot(wx - dsx, wy - dsy);
            poly_path(ctx, &ellipse(dsx, dsy, r, r)?, true)?;
            go(ctx, "stroke")?;
            let cs = to_screen(dsx, dsy)?;
            let e = to_screen(wx, wy)?;
            dash(ctx, &[4.0, 4.0])?;
            go(ctx, "beginPath")?;
            mv(ctx, cs.0, cs.1)?;
            ln(ctx, e.0, e.1)?;
            go(ctx, "stroke")?;
            dash(ctx, &[])?;
            go(ctx, "beginPath")?;
            arc(ctx, cs.0, cs.1, 2.5, TAU)?;
            set(ctx, "fillStyle", PREVIEW);
            go(ctx, "fill")?;
        }
        "star" | "ring" => {
            if tool == "star" {
                poly_path(ctx, &arr(&c("dragStarPoints", &[])?), true)?;
            } else {
                let r = Math::hypot(wx - dsx, wy - dsy);
                poly_path(ctx, &ellipse(dsx, dsy, r, r)?, true)?;
                go(ctx, "stroke")?;
                let inner = r - num(&opts, "ringWall") * mm;
                if inner > 0.0 {
                    poly_path(ctx, &ellipse(dsx, dsy, inner, inner)?, true)?;
                }
            }
            go(ctx, "stroke")?;
            center_dot(ctx, &ds)?;
        }
        "slot" => {
            poly_path(ctx, &arr(&c("dragSlotPoints", &[])?), true)?;
            go(ctx, "stroke")?;
        }
        "measure" => draw_measure(ctx, &ds, &w)?,
        _ => {}
    }
    Ok(())
}

fn draw_measure(ctx: &JsValue, a: &JsValue, b: &JsValue) -> R<()> {
    let sa = spt(a)?;
    let sb = spt(b)?;
    set(ctx, "strokeStyle", "#ffc043");
    set(ctx, "lineWidth", 1.5);
    go(ctx, "beginPath")?;
    mv(ctx, sa.0, sa.1)?;
    ln(ctx, sb.0, sb.1)?;
    go(ctx, "stroke")?;
    for s in [sa, sb] {
        go(ctx, "beginPath")?;
        arc(ctx, s.0, s.1, 3.0, TAU)?;
        go(ctx, "stroke")?;
    }
    if !mode_is("dragDraw") {
        let txt = jstr(&c("measureText", &[a.clone(), b.clone()])?);
        set(ctx, "font", "12px monospace");
        let tw = text_w(ctx, &txt)?;
        let (x, y) = ((sa.0 + sb.0) / 2.0 + 8.0, (sa.1 + sb.1) / 2.0 - 8.0);
        set(ctx, "fillStyle", "rgba(18, 18, 22, 0.88)");
        mc(ctx, "fillRect", &[(x - 5.0).into(), (y - 13.0).into(), (tw + 10.0).into(), 19.into()])?;
        set(ctx, "fillStyle", "#ffc043");
        mc(ctx, "fillText", &[txt.into(), x.into(), y.into()])?;
    }
    Ok(())
}

fn draw_snap_marker(ctx: &JsValue, x: f64, y: f64, kind: &str) -> R<()> {
    let s = to_screen(x, y)?;
    set(ctx, "strokeStyle", "#ff3df0");
    set(ctx, "lineWidth", 1.5);
    go(ctx, "beginPath")?;
    match kind {
        "center" => arc(ctx, s.0, s.1, 6.0, TAU)?,
        "mid" => {
            mv(ctx, s.0, s.1 - 7.0)?;
            ln(ctx, s.0 + 7.0, s.1 + 5.0)?;
            ln(ctx, s.0 - 7.0, s.1 + 5.0)?;
            go(ctx, "closePath")?;
        }
        "grid" => {
            mv(ctx, s.0 - 5.0, s.1 - 5.0)?;
            ln(ctx, s.0 + 5.0, s.1 + 5.0)?;
            mv(ctx, s.0 + 5.0, s.1 - 5.0)?;
            ln(ctx, s.0 - 5.0, s.1 + 5.0)?;
        }
        "quad" => {
            mv(ctx, s.0, s.1 - 7.0)?;
            ln(ctx, s.0 + 7.0, s.1)?;
            ln(ctx, s.0, s.1 + 7.0)?;
            ln(ctx, s.0 - 7.0, s.1)?;
            go(ctx, "closePath")?;
        }
        "int" => {
            set(ctx, "lineWidth", 2.2);
            mv(ctx, s.0 - 7.0, s.1 - 7.0)?;
            ln(ctx, s.0 + 7.0, s.1 + 7.0)?;
            mv(ctx, s.0 + 7.0, s.1 - 7.0)?;
            ln(ctx, s.0 - 7.0, s.1 + 7.0)?;
        }
        "perp" => {
            mv(ctx, s.0 - 7.0, s.1 + 6.0)?;
            ln(ctx, s.0 + 7.0, s.1 + 6.0)?;
            mv(ctx, s.0, s.1 + 6.0)?;
            ln(ctx, s.0, s.1 - 8.0)?;
            mc(ctx, "rect", &[s.0.into(), (s.1 + 1.0).into(), 5.into(), 5.into()])?;
        }
        "tan" => {
            arc(ctx, s.0, s.1 + 1.0, 5.0, TAU)?;
            mv(ctx, s.0 - 8.0, s.1 - 4.0)?;
            ln(ctx, s.0 + 8.0, s.1 - 4.0)?;
        }
        _ => {
            mc(ctx, "rect", &[(s.0 - 5.0).into(), (s.1 - 5.0).into(), 10.into(), 10.into()])?;
        }
    }
    go(ctx, "stroke")?;
    // Name des Fangpunkts daneben (Raster nicht – das wäre bei jeder Bewegung da)
    if kind != "grid" {
        set(ctx, "font", "11px sans-serif");
        set(ctx, "fillStyle", "#ff3df0");
        let txt = c("t", &[format!("snap.{kind}").into()])?;
        mc(ctx, "fillText", &[txt, (s.0 + 11.0).into(), (s.1 - 9.0).into()])?;
    }
    Ok(())
}

/// `s.padStart(8)`
fn pad8(s: &str) -> String {
    let n = JsString::from(s).length() as usize;
    if n >= 8 {
        s.to_string()
    } else {
        format!("{}{s}", " ".repeat(8 - n))
    }
}

fn draw_status_bar(ctx: &JsValue, canvas: &JsValue, tool: &JsValue) -> R<()> {
    let hh = 22.0;
    let cw = get(canvas, "width");
    let y = num(canvas, "height") - hh;
    set(ctx, "fillStyle", "rgba(23, 23, 28, 0.92)");
    mc(ctx, "fillRect", &[0.into(), y.into(), cw.clone(), hh.into()])?;
    let lv = live();
    let tl = jstr(tool);
    let w = if mode_is("idle") && (tl == "select" || tl == "pan") {
        let sc = get(&lv, "screen");
        c("toWorld", &[get(&sc, "x"), get(&sc, "y")])?
    } else {
        get(&lv, "world")
    };
    set(ctx, "font", "11px monospace");
    set(ctx, "fillStyle", "#e6e6ee");
    let fx = jstr(&c("fmtMm", &[get(&w, "x")])?);
    let fy = jstr(&c("fmtMm", &[get(&w, "y")])?);
    let pos = format!("X {}  Y {} {}", pad8(&fx), pad8(&fy), jstr(&c("unitName", &[])?));
    mc(ctx, "fillText", &[pos.clone().into(), 8.into(), (y + 15.0).into()])?;
    let pos_w = text_w(ctx, &pos)?;
    set(ctx, "fillStyle", "#8d8d9c");
    set(ctx, "font", "11px sans-serif");
    let mut hint = JsString::from(c("toolHint", &[tool.clone()])?.as_string().unwrap_or_default());
    let n = get(&sget(&app()?, "selectedShapeIds")?, "length");
    if tl == "select" && n.is_truthy() {
        let sel = jstr(&c("t", &["status.selected".into(), obj(&[("n", n)])])?);
        hint = JsString::from(format!("{sel} · {}", String::from(&hint)));
    }
    // Text kürzen, falls zu lang
    let max_w = jnum(&cw) - pos_w - 30.0;
    while hint.length() > 4 && num(&mc(ctx, "measureText", &[hint.clone().into()])?, "width") > max_w {
        hint = hint.slice(0, hint.length() - 2);
    }
    mc(ctx, "fillText", &[hint.into(), (pos_w + 22.0).into(), (y + 15.0).into()])?;
    Ok(())
}

// ------------------------------------------------------------------ Schnittstelle für die Hülle (src/editor/overlay.ts)

#[wasm_bindgen]
pub fn ovd_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
#[wasm_bindgen]
pub fn ovd_draw(ctx: JsValue, canvas: JsValue, bar: bool) -> Result<(), JsValue> {
    draw_overlay(&ctx, &canvas, bar)
}
#[wasm_bindgen]
pub fn ovd_status_bar(ctx: JsValue, canvas: JsValue, tool: JsValue) -> Result<(), JsValue> {
    draw_status_bar(&ctx, &canvas, &tool)
}
#[wasm_bindgen]
pub fn ovd_machine_kind() -> Result<String, JsValue> {
    machine_kind().map(String::from)
}
