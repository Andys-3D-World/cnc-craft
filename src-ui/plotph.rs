//! PLOTTER-BEREICH: ABLAUF IN RUST – vorher src/ui/plotterPanel.ts.
//!
//! Ergebnis-Zeile, Vorschau auf der Zeichenfläche (Messerweg mit Schwenk-Schlaufen orange, Stift oben gestrichelt),
//! Datei speichern, Anschlüsse füllen, Senden vorbereiten (Rückfrage, dann startSend). Die Felder verdrahtet plotw.rs.
//! Gesendet wird nur über startSend (plotterSend.ts) nach Knopf UND Ja in der Rückfrage; den Stopp-Knopf verdrahtet
//! weiter die TS-Hülle direkt mit stopSend (hängt nicht an diesem Teil).
//! host: t, isPlotter, app, bedSizeMm, K, fmtLenU, plotterSettings(), setPlotterSettings, plotterJob, askPlotter,
//! plotterWarnTexts, plotterInApp, penOf, PLOTTER_CHANGED, sendBlock, sendSettings(), setSendSettings, sendState,
//! startSend, initPlotterSend, PLOTTER_SEND_EVENT, listUsbPlotters, isUsbPort, listPorts, askChoice, PROFILES,
//! rustDraw, save, writeFile.
use crate::edcmd::{aw, doc, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Promise};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const ONLY_SEL_KEY: &str = "cnc_craft_plotter_only_sel";

struct Ctx {
    g: G,
    redraw: JsValue,
    log: JsValue,
    /// letztes Ergebnis für die Vorschau (null = keins)
    shown: RefCell<JsValue>,
    only_sel: RefCell<bool>,
}
thread_local! {
    static CTX: RefCell<Option<Rc<Ctx>>> = const { RefCell::new(None) };
}
fn ctx() -> Option<Rc<Ctx>> {
    CTX.with(|c| c.borrow().clone())
}
fn el(id: &str) -> JsValue {
    mc(&doc(), "getElementById", &[id.into()]).unwrap_or(JsValue::NULL)
}
fn some(v: &JsValue) -> bool {
    !v.is_null() && !v.is_undefined()
}
fn redraw(c: &Ctx) -> R<()> {
    fcall(&c.redraw, &JsValue::NULL, &[], "redraw").map(|_| ())
}
fn lg(c: &Ctx, m: JsValue) -> R<()> {
    fcall(&c.log, &JsValue::NULL, &[m], "log").map(|_| ())
}
fn micro() -> JsFuture {
    JsFuture::from(Promise::resolve(&JsValue::UNDEFINED))
}

fn selected(c: &Ctx) -> R<Array> {
    let st = c.g.c("app", &[])?;
    let ids = js_sys::Set::new(&pget(&st, "selectedShapeIds")?);
    let out = Array::new();
    for s in items(&pget(&st, "shapes")?)?.iter() {
        if ids.has(&pget(&s, "id")?) {
            out.push(&s);
        }
    }
    Ok(out)
}
fn sync_pen(c: &Ctx) -> R<()> {
    let sel = selected(c)?;
    let pen = el("plt-pen");
    if !pen.is_truthy() || sel.length() == 0 || pget(&doc(), "activeElement")? == pen {
        return Ok(());
    }
    set(&pen, "value", jstr(&c.g.c("penOf", &[sel.get(0)])?));
    Ok(())
}
fn show_result(c: &Ctx, lines: &[JsValue], bad: bool) -> R<()> {
    let r = el("plt-result");
    if !r.is_truthy() {
        return Ok(());
    }
    set(&pget(&r, "style")?, "color", if bad { "var(--color-warning)" } else { "" });
    // Zeilen zeichnet src-ui/jobw.rs
    let data = Array::new();
    for l in lines {
        data.push(&obj(&[("text", l.clone())]));
    }
    c.g.c("rustDraw", &["mount_lines".into(), r, data.into()])?;
    Ok(())
}

/// Rust fragen; zeigt die Ergebnis-Zeile und behält die Vorschau. Gibt das Ergebnis oder null
async fn calc(c: &Ctx) -> R<JsValue> {
    let g = &c.g;
    let only = *c.only_sel.borrow();
    let shapes: JsValue = if only { selected(c)?.into() } else { pget(&g.c("app", &[])?, "shapes")? };
    if only && jnum(&pget(&shapes, "length")?) == 0.0 {
        *c.shown.borrow_mut() = JsValue::NULL;
        show_result(c, &[g.t("plt.noSel")?], true)?;
        redraw(c)?;
        return Ok(JsValue::NULL);
    }
    let pj = g.c("plotterJob", &[shapes])?;
    let (job, images) = (pget(&pj, "job")?, pget(&pj, "images")?);
    let res = aw(g.c("askPlotter", &[job])?).await?;
    if !pget(&res, "ok")?.is_truthy() {
        *c.shown.borrow_mut() = JsValue::NULL;
        show_result(c, &[pget(&res, "no")?], true)?;
        redraw(c)?;
        return Ok(JsValue::NULL);
    }
    let r = pget(&res, "r")?;
    *c.shown.borrow_mut() = r.clone();
    let st = pget(&r, "stats")?;
    let f = |k: &str, d: u32| -> R<JsValue> { g.c("fmtLenU", &[pget(&st, k)?, d.into()]) };
    let mut lines = vec![g.tw("plt.result", &[("n", pget(&st, "paths")?), ("w", f("w", 1)?), ("h", f("h", 1)?), ("down", f("downMm", 0)?)])?];
    let pens = pget(&st, "pens")?;
    if jnum(&pget(&pens, "length")?) > 1.0 {
        lines.push(g.tw("plt.pens", &[("list", mc(&pens, "join", &[", ".into()])?)])?);
    }
    let mut warns: Vec<JsValue> = items(&g.c("plotterWarnTexts", &[r.clone()])?)?.iter().collect();
    if images.is_truthy() {
        warns.insert(0, g.tw("plt.w.images", &[("n", images)])?);
    }
    for w in &warns {
        lines.push(format!("⚠ {}", jstr(w)).into());
    }
    let bad = !warns.is_empty() && !pget(&r, "text")?.is_truthy();
    show_result(c, &lines, bad)?;
    redraw(c)?;
    Ok(r)
}

async fn save_file(c: Rc<Ctx>) -> R<()> {
    let g = &c.g;
    let r = calc(&c).await?;
    if !r.is_truthy() {
        return Ok(());
    }
    if !pget(&r, "text")?.is_truthy() {
        let w0 = at(&g.c("plotterWarnTexts", &[r.clone()])?, 0)?;
        return lg(&c, if w0.is_truthy() { w0 } else { g.t("gcw.noObjects")? });
    }
    let res: R<()> = async {
        // wie bisher: die beiden Bausteine kommen erst jetzt (je ein Schritt)
        micro().await?;
        micro().await?;
        let ext = pget(&r, "ext")?;
        let plt = ext == JsValue::from("plt");
        let exts = if plt { Array::of2(&"plt".into(), &"hpgl".into()) } else { Array::of2(&"gcode".into(), &"nc".into()) };
        let filters = Array::of1(&obj(&[("name", g.t(if plt { "plt.filterHpgl" } else { "plt.filterGcode" })?), ("extensions", exts.into())]));
        let opts = obj(&[("title", g.t("plt.saveTitle")?), ("defaultPath", format!("cnc-craft.{}", jstr(&ext)).into()), ("filters", filters.into())]);
        let p = aw(g.c("save", &[opts])?).await?;
        if !p.is_truthy() {
            return Ok(());
        }
        // der Pfad bleibt genau so, wie der Dialog ihn gab (nur der ist erlaubt)
        let text = jstr(&pget(&r, "text")?);
        aw(g.c("writeFile", &[jstr(&p).into(), js_sys::Uint8Array::from(text.as_bytes()).into()])?).await?;
        lg(&c, g.tw("plt.saved", &[("p", jstr(&p).into())])?)
    }
    .await;
    if let Err(e) = res {
        lg(&c, format!("{} {}", jstr(&g.t("log.error")?), jstr(&e)).into())?;
    }
    Ok(())
}

// ------------------------------------------------ an den Plotter senden

fn hex(n: &JsValue) -> R<String> {
    Ok(jstr(&mc(&mc(n, "toString", &[16.into()])?, "padStart", &[4.into(), "0".into()])?))
}
async fn fill_ports(c: &Ctx) -> R<()> {
    let g = &c.g;
    let sel = el("plt-port");
    if !sel.is_truthy() {
        return Ok(());
    }
    let (ports, usb) = if g.c("plotterInApp", &[])?.is_truthy() {
        let both = Promise::all(&Array::of2(&g.c("listPorts", &[])?, &g.c("listUsbPlotters", &[])?));
        let v = aw(both.into()).await?;
        (at(&v, 0)?, at(&v, 1)?)
    } else {
        (Array::new().into(), Array::new().into())
    };
    let mut want = pget(&g.c("sendSettings", &[])?, "port")?;
    set(&sel, "textContent", "");
    let add = |value: JsValue, text: JsValue| -> R<()> {
        let o = mc(&doc(), "createElement", &["option".into()])?;
        set(&o, "value", value);
        set(&o, "textContent", text);
        mc(&sel, "appendChild", &[o])?;
        Ok(())
    };
    add("".into(), g.t("plt.send.choosePort")?)?;
    let usb_l = items(&usb)?;
    let ports_l = items(&ports)?;
    for u in usb_l.iter() {
        let id = format!("{}:{}", hex(&pget(&u, "vid")?)?, hex(&pget(&u, "pid")?)?);
        add(pget(&u, "id")?, g.tw("plt.send.usb", &[("name", pget(&u, "product")?), ("id", id.into())])?)?;
    }
    for p in ports_l.iter() {
        let name = pget(&p, "name")?;
        let chip = pget(&p, "chip")?;
        let label: JsValue = if chip.is_truthy() { format!("{} ({})", jstr(&name), jstr(&chip)).into() } else { name.clone() };
        add(name, label)?;
    }
    let usb_has = |w: &JsValue| -> R<bool> {
        for u in usb_l.iter() {
            if pget(&u, "id")? == *w {
                return Ok(true);
            }
        }
        Ok(false)
    };
    // ein wieder eingesteckter USB-Plotter bekommt eine neue Adresse: gleiche VID:PID -> neue Kennung
    if g.c("isUsbPort", &[want.clone()])?.is_truthy() && !usb_has(&want)? {
        let mut same = JsValue::UNDEFINED;
        for u in usb_l.iter() {
            let pre = format!("usb:{}:{}:", hex(&pget(&u, "vid")?)?, hex(&pget(&u, "pid")?)?);
            if mc(&want, "startsWith", &[pre.into()])?.is_truthy() {
                same = u;
                break;
            }
        }
        if same.is_truthy() {
            want = pget(&same, "id")?;
            g.c("setSendSettings", &[obj(&[("port", want.clone())])])?;
        }
    }
    // der gemerkte Anschluss, auch wenn er gerade nicht steckt
    if want.is_truthy() {
        let mut in_ports = false;
        for p in ports_l.iter() {
            if pget(&p, "name")? == want {
                in_ports = true;
                break;
            }
        }
        if !in_ports && !usb_has(&want)? {
            add(want.clone(), format!("{} {}", jstr(&want), jstr(&g.t("plt.send.missing")?)).into())?;
        }
    }
    set(&sel, "value", want);
    Ok(())
}
/// fillPorts().then(syncSend)
fn refill(c: &Rc<Ctx>) {
    let c1 = c.clone();
    let _ = crate::edcmd::go(async move {
        fill_ports(&c1).await?;
        micro().await?;
        sync_send(&c1)
    });
}

/// wie der gewählte Anschluss in der Liste heißt
fn port_label(c: &Ctx) -> R<JsValue> {
    let sel = el("plt-port");
    let mut text = JsValue::UNDEFINED;
    if some(&sel) {
        let o = pget(&pget(&sel, "selectedOptions")?, "0")?;
        if some(&o) {
            text = pget(&o, "textContent")?;
        }
    }
    Ok(if text.is_truthy() { text } else { pget(&c.g.c("sendSettings", &[])?, "port")? })
}

fn sync_send(c: &Ctx) -> R<()> {
    let g = &c.g;
    let (st, go, stop) = (el("plt-send-status"), el("plt-send"), el("plt-send-stop"));
    let ss = g.v("sendState");
    let sset = g.c("sendSettings", &[])?;
    let block = g.c(
        "sendBlock",
        &[obj(&[
            ("inApp", g.c("plotterInApp", &[])?),
            ("sending", pget(&ss, "sending")?),
            ("format", pget(&g.c("plotterSettings", &[])?, "format")?),
            ("port", pget(&sset, "port")?),
        ])],
    )?;
    if go.is_truthy() {
        set(&go, "disabled", !block.is_null());
        set(&go, "title", if block.is_truthy() { g.c("t", &[block.clone()])? } else { "".into() });
    }
    let sending = pget(&ss, "sending")?;
    if stop.is_truthy() {
        set(&stop, "disabled", !sending.is_truthy());
    }
    let (b, f) = (el("plt-baud"), el("plt-flow"));
    if b.is_truthy() {
        set(&b, "value", jstr(&pget(&sset, "baud")?));
    }
    if f.is_truthy() {
        set(&f, "value", pget(&sset, "flow")?);
    }
    // ein USB-Drucker hat keine Baudrate und keine Flusssteuerung
    let usb = g.c("isUsbPort", &[pget(&sset, "port")?])?.is_truthy();
    for e in [&b, &f] {
        if some(e) {
            let r = mc(e, "closest", &[".prop-row".into()])?;
            if r.is_truthy() {
                set(&pget(&r, "style")?, "display", if usb { "none" } else { "" });
            }
        }
    }
    for id in ["plt-port", "plt-baud", "plt-flow", "plt-ports"] {
        let e = el(id);
        if e.is_truthy() {
            set(&e, "disabled", pget(&ss, "sending")?);
        }
    }
    if !st.is_truthy() {
        return Ok(());
    }
    if pget(&ss, "sending")?.is_truthy() {
        let (sent, total) = (pget(&ss, "sent")?, pget(&ss, "total")?);
        let pct = if total.is_truthy() { (100.0 * jnum(&sent) / jnum(&total)).floor() } else { 0.0 };
        let text = if pget(&ss, "waiting")?.is_truthy() {
            g.tw("plt.send.waiting", &[("p", pct.into())])?
        } else {
            g.tw("plt.send.progress", &[("p", pct.into()), ("a", sent), ("b", total)])?
        };
        set(&st, "textContent", text);
    } else {
        // der Knopf steht jetzt weit weg von der Port-Auswahl: sagen, warum er grau ist
        let no_port = block == JsValue::from("plt.send.noPort");
        set(&st, "textContent", if no_port { g.t("plt.send.noPort")? } else { "".into() });
    }
    Ok(())
}

async fn send_now(c: Rc<Ctx>) -> R<()> {
    let g = &c.g;
    let r = calc(&c).await?;
    if !r.is_truthy() {
        return Ok(());
    }
    if !pget(&r, "text")?.is_truthy() || pget(&r, "ext")? != JsValue::from("plt") {
        let w0 = at(&g.c("plotterWarnTexts", &[r.clone()])?, 0)?;
        return lg(&c, if w0.is_truthy() { w0 } else { g.t("plt.send.onlyHpgl")? });
    }
    // nichts startet von selbst: erst fragen
    let st = pget(&r, "stats")?;
    let q = g.tw(
        "plt.send.ask",
        &[("port", port_label(&c)?), ("w", g.c("fmtLenU", &[pget(&st, "w")?, 1.into()])?), ("h", g.c("fmtLenU", &[pget(&st, "h")?, 1.into()])?)],
    )?;
    let choices = Array::of2(
        &obj(&[("key", "cancel".into()), ("label", g.t("dlg.cancel")?), ("cancel", true.into()), ("primary", true.into())]),
        &obj(&[("key", "ok".into()), ("label", g.t("plt.send.askOk")?)]),
    );
    let ok = aw(g.c("askChoice", &[g.t("plt.send.askTitle")?, q, choices.into()])?).await?;
    if ok != JsValue::from("ok") {
        return Ok(());
    }
    let err = aw(g.c("startSend", &[pget(&r, "text")?])?).await?;
    if err.is_truthy() {
        lg(&c, err.clone())?;
        show_result(&c, &[err], true)?;
    }
    sync_send(&c)
}

fn on(id: &str, ev: &str, f: impl Fn() -> R<()> + 'static) -> R<()> {
    let e = el(id);
    if some(&e) {
        let cb = Closure::<dyn Fn() -> R<()>>::new(f).into_js_value();
        mc(&e, "addEventListener", &[ev.into(), cb])?;
    }
    Ok(())
}
fn init_send_ui(c: &Rc<Ctx>) -> R<()> {
    let g = &c.g;
    g.c("initPlotterSend", &[c.log.clone()])?;
    refill(c);
    let c1 = c.clone();
    on("plt-ports", "click", move || {
        refill(&c1);
        Ok(())
    })?;
    let c1 = c.clone();
    on("plt-port", "change", move || {
        c1.g.c("setSendSettings", &[obj(&[("port", pget(&el("plt-port"), "value")?)])])?;
        sync_send(&c1)
    })?;
    let c1 = c.clone();
    on("plt-baud", "change", move || {
        let v = jnum(&pget(&el("plt-baud"), "value")?);
        c1.g.c("setSendSettings", &[obj(&[("baud", v.into())])])?;
        sync_send(&c1)
    })?;
    let c1 = c.clone();
    on("plt-flow", "change", move || {
        c1.g.c("setSendSettings", &[obj(&[("flow", pget(&el("plt-flow"), "value")?)])])?;
        sync_send(&c1)
    })?;
    let c1 = c.clone();
    on("plt-send", "click", move || {
        let _ = crate::edcmd::go(send_now(c1.clone()));
        Ok(())
    })?;
    let w: JsValue = web_sys::window().unwrap().into();
    for ev in ["PLOTTER_SEND_EVENT", "PLOTTER_CHANGED"] {
        let c1 = c.clone();
        let cb = Closure::<dyn Fn() -> R<()>>::new(move || sync_send(&c1)).into_js_value();
        mc(&w, "addEventListener", &[g.v(ev), cb])?;
    }
    sync_send(c)
}

/// Bereich anbinden: Felder (plotw.rs, ein Schritt später), Senden, Anschlüsse
#[wasm_bindgen]
pub fn plot_init(host: JsValue, redraw_f: JsValue, log: JsValue) -> Result<(), JsValue> {
    let only = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(ONLY_SEL_KEY).ok().flatten())
        .is_some_and(|v| v == "1");
    let c = Rc::new(Ctx { g: G(host), redraw: redraw_f, log, shown: RefCell::new(JsValue::NULL), only_sel: RefCell::new(only) });
    CTX.with(|x| *x.borrow_mut() = Some(c.clone()));
    let g = &c.g;
    // die Einstellungen verdrahtet src-ui/plotw.rs; Senden bleibt hier
    let c1 = c.clone();
    let clear = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |with_redraw: JsValue| {
        if c1.shown.borrow().is_truthy() {
            *c1.shown.borrow_mut() = JsValue::NULL;
            show_result(&c1, &[], false)?;
            if with_redraw.is_truthy() {
                redraw(&c1)?;
            }
        }
        Ok(())
    })
    .into_js_value();
    let c1 = c.clone();
    let only_get = Closure::<dyn Fn() -> bool>::new(move || *c1.only_sel.borrow()).into_js_value();
    let c1 = c.clone();
    let only_set = Closure::<dyn Fn(JsValue)>::new(move |b: JsValue| *c1.only_sel.borrow_mut() = b.is_truthy()).into_js_value();
    let c1 = c.clone();
    let calc_f = Closure::<dyn Fn()>::new(move || {
        let c2 = c1.clone();
        let _ = crate::edcmd::go(async move { calc(&c2).await.map(|_| ()) });
    })
    .into_js_value();
    let c1 = c.clone();
    let save_f = Closure::<dyn Fn()>::new(move || {
        let _ = crate::edcmd::go(save_file(c1.clone()));
    })
    .into_js_value();
    let c1 = c.clone();
    let sel_f = Closure::<dyn Fn() -> R<JsValue>>::new(move || Ok(selected(&c1)?.into())).into_js_value();
    let c1 = c.clone();
    let show_f = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |lines: JsValue| {
        let v: Vec<JsValue> = items(&lines)?.iter().collect();
        show_result(&c1, &v, false)
    })
    .into_js_value();
    let g1 = g.0.clone();
    let tf = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |k: JsValue| fcall(&get(&g1, "t"), &JsValue::NULL, &[k], "t")).into_js_value();
    let host2 = obj(&[
        ("settings", g.v("plotterSettings")),
        ("set", g.v("setPlotterSettings")),
        ("t", tf),
        ("isPlotter", g.v("isPlotter")),
        ("profiles", g.v("PROFILES")),
        ("onlySel", only_get),
        ("setOnlySel", only_set),
        ("clear", clear),
        ("calc", calc_f),
        ("save", save_f),
        ("selected", sel_f),
        ("redraw", c.redraw.clone()),
        ("inApp", g.v("plotterInApp")),
        ("showResult", show_f),
    ]);
    let _ = crate::edcmd::go(async move {
        micro().await?;
        crate::plotw::plotter_panel_init(host2)
    });
    init_send_ui(&c)
}

/// nach jedem Zeichnen: das Stift-Feld folgt der Auswahl
#[wasm_bindgen]
pub fn plot_refresh() -> Result<(), JsValue> {
    match ctx() {
        Some(c) => sync_pen(&c),
        None => Ok(()),
    }
}

/// Zeichenfläche: der berechnete Weg (Messer mit Schwenk-Schlaufen) über den Formen; Stift oben gestrichelt
#[wasm_bindgen]
pub fn plot_preview(cx: JsValue) -> Result<(), JsValue> {
    let Some(c) = ctx() else { return Ok(()) };
    let shown = c.shown.borrow().clone();
    if !shown.is_truthy() || !c.g.c("isPlotter", &[])?.is_truthy() {
        return Ok(());
    }
    let g = &c.g;
    let st = g.c("app", &[])?;
    let (scale, ox, oy) = (jnum(&pget(&st, "scale")?), jnum(&pget(&st, "offsetX")?), jnum(&pget(&st, "offsetY")?));
    let k = jnum(&g.v("K"));
    let bh = jnum(&pget(&g.c("bedSizeMm", &[])?, "h")?) * k;
    let sx = |x: f64| x * k * scale + ox;
    let sy = |y: f64| (bh - y * k) * scale + oy;
    let n = |v: &JsValue, i: u32| -> R<f64> { Ok(jnum(&at(v, i)?)) };
    let call = |m: &str, a: &[JsValue]| mc(&cx, m, a);
    // viele Punkte: direkt (die Aufrufe gehen wie in JS an das Objekt selbst)
    let c2: web_sys::CanvasRenderingContext2d = cx.clone().unchecked_into();
    call("save", &[])?;
    set(&cx, "lineJoin", "round");
    set(&cx, "lineCap", "round");
    call("setLineDash", &[Array::of2(&4.into(), &4.into()).into()])?;
    set(&cx, "strokeStyle", "rgba(120,160,255,0.7)");
    set(&cx, "lineWidth", 1);
    call("beginPath", &[])?;
    let pv = pget(&shown, "preview")?;
    for ab in items(&pget(&pv, "up")?)?.iter() {
        let (a, b) = (at(&ab, 0)?, at(&ab, 1)?);
        c2.move_to(sx(n(&a, 0)?), sy(n(&a, 1)?));
        c2.line_to(sx(n(&b, 0)?), sy(n(&b, 1)?));
    }
    call("stroke", &[])?;
    call("setLineDash", &[Array::new().into()])?;
    set(&cx, "strokeStyle", "rgba(255,150,40,0.95)");
    set(&cx, "lineWidth", 1.4);
    call("beginPath", &[])?;
    let down = items(&pget(&pv, "down")?)?;
    for l in down.iter() {
        for (i, q) in items(&l)?.iter().enumerate() {
            if i > 0 {
                c2.line_to(sx(n(&q, 0)?), sy(n(&q, 1)?));
            } else {
                c2.move_to(sx(n(&q, 0)?), sy(n(&q, 1)?));
            }
        }
    }
    call("stroke", &[])?;
    // Anfang jedes Wegs: kleiner Punkt
    set(&cx, "fillStyle", "rgba(255,150,40,0.95)");
    for l in down.iter() {
        call("beginPath", &[])?;
        let q = at(&l, 0)?;
        c2.arc(sx(n(&q, 0)?), sy(n(&q, 1)?), 2.5, 0.0, std::f64::consts::PI * 2.0)?;
        call("fill", &[])?;
    }
    call("restore", &[])?;
    Ok(())
}
