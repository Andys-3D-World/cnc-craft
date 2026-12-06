//! FENSTER „BILDGRAVUR“ ALS RUST-FENSTER – vorher src/raster/engraveDialog.ts (gleiche Kennungen, Klassen, Abläufe).
//! Gravurtyp wählen, Effekte, automatisch verbessern, Regler, Rasterverfahren, Linienabstand, Bildkurve.
//! Links die Vorschau mit Trennlinie (links Original, rechts das gerasterte Ergebnis – Linie ziehen zum Vergleichen),
//! Ansicht „Ganzes Bild“ oder 100/200/400 % (dann mit der Maus verschieben).
//! Gerechnet wird wie vorher mit den Bild-Funktionen des Fensters (dieselben wie für den G-Code); hier nur das Fenster,
//! die Werte und das Zeichnen der beiden Bilder. Der Name der Bilddatei steht nur als Text im Fenster.
use crate::dlg;
use crate::fixw::{arr, fixed, get, js_str, mcall, num, obj, Host};
use js_sys::{Array, Function, Object, Reflect, JSON};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, HtmlImageElement, HtmlInputElement, HtmlSelectElement};

const ICONS: [(&str, &str); 6] = [
    ("photo", "📷"),
    ("graphic", "🎨"),
    ("bw", "◐"),
    ("lines", "〰️"),
    ("dots", "⠿"),
    ("newspaper", "📰"),
];
/// Bildeffekte als eigene Knöpfe (Verfahren, Zeichen, Zellgröße)
const FX: [(&str, &str, f64); 4] = [
    ("stipple", "∴", 5.0),
    ("spiral", "🌀", 5.0),
    ("waves", "≈", 6.0),
    ("crosshatch", "▦", 6.0),
];
const PAD: f64 = 10.0;

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
fn set(o: &JsValue, k: &str, v: &JsValue) {
    let _ = Reflect::set(o, &k.into(), v);
}
fn del(o: &JsValue, k: &str) {
    if let Some(o) = o.dyn_ref::<Object>() {
        let _ = Reflect::delete_property(o, &k.into());
    }
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn el<E: JsCast>(id: &str) -> Option<E> {
    doc().get_element_by_id(id).and_then(|e| e.dyn_into::<E>().ok())
}
fn input(id: &str) -> Option<HtmlInputElement> {
    el(id)
}
fn set_text(id: &str, s: &str) {
    if let Some(e) = el::<web_sys::Element>(id) {
        e.set_text_content(Some(s));
    }
}
fn show(e: &HtmlElement, on: bool) {
    let _ = e.style().set_property("display", if on { "" } else { "none" });
}
/// `Number(#eng-zoom.value)` (0 = ganzes Bild)
fn zoom() -> f64 {
    let v = el::<HtmlSelectElement>("eng-zoom").map(|s| s.value()).unwrap_or_default();
    let v = v.trim();
    if v.is_empty() {
        0.0
    } else {
        v.parse::<f64>().unwrap_or(f64::NAN)
    }
}
/// clientX/clientY als Kommazahl (web_sys liefert nur ganze Zahlen)
fn mx(e: &web_sys::MouseEvent) -> f64 {
    get(e, "clientX").as_f64().unwrap_or(0.0)
}
fn my(e: &web_sys::MouseEvent) -> f64 {
    get(e, "clientY").as_f64().unwrap_or(0.0)
}
fn dpr() -> f64 {
    let d = web_sys::window().map(|w| w.device_pixel_ratio()).unwrap_or(1.0);
    if d == 0.0 || d.is_nan() {
        1.0
    } else {
        d
    }
}
fn round(v: f64) -> f64 {
    js_sys::Math::round(v)
}
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(hi.min(v))
}

struct Mut {
    split: f64,
    pan_x: f64,
    pan_y: f64,
    res: JsValue,
    timer: i32,
    busy: bool,
    again: bool,
    drag: u8, // 0 nichts, 1 Trennlinie, 2 verschieben
    lx: f64,
    ly: f64,
    cdrag: i32,
    hist: Option<Vec<f64>>,
}

struct Eng {
    h: Host,
    shape: JsValue,
    img: JsValue,
    preview: JsValue,
    size: JsValue,
    small: JsValue,
    sw: f64,
    sh: f64,
    original: HtmlImageElement,
    no_adjust: JsValue,
    open: Cell<bool>,
    m: RefCell<Mut>,
    winl: RefCell<Vec<(&'static str, Closure<dyn FnMut(web_sys::MouseEvent)>)>>,
}
type E = Rc<Eng>;

impl Eng {
    /// `{ ...NO_ADJUST, ...img.adjust }`
    fn a(&self) -> JsValue {
        let o = Object::new();
        Object::assign(&o, self.no_adjust.unchecked_ref());
        let adj = get(&self.img, "adjust");
        if adj.is_object() {
            Object::assign(&o, adj.unchecked_ref());
        }
        o.into()
    }
    fn raster(&self) -> JsValue {
        get(&self.img, "raster")
    }
    /// `String(img.raster.method)`
    fn method(&self) -> String {
        jstr(&get(&self.raster(), "method"))
    }
    /// `String(img.preset)`
    fn preset(&self) -> String {
        jstr(&get(&self.img, "preset"))
    }
}

// ---- Werte ins Fenster / aus dem Fenster ----
fn fill(e: &E) {
    let a = e.a();
    let put = |id: &str, v: &JsValue, txt: &str| {
        if let Some(i) = input(id) {
            i.set_value(&jstr(v));
        }
        set_text(&format!("{id}-v"), txt);
    };
    for (id, k) in [
        ("eng-br", "brightness"),
        ("eng-ct", "contrast"),
        ("eng-sh", "sharpen"),
        ("eng-dn", "denoise"),
    ] {
        let v = get(&a, k);
        put(id, &v, &jstr(&v));
    }
    put("eng-ga", &get(&a, "gamma"), &fixed(num(&a, "gamma"), 2));
    let lc = get(&a, "local");
    let lc = if lc.is_null() || lc.is_undefined() { JsValue::from(0) } else { lc };
    put("eng-lc", &lc, &jstr(&lc));
    let bk = round(num(&a, "black") * 100.0);
    put("eng-bk", &bk.into(), &js_str(bk));
    let wh = round(num(&a, "white") * 100.0);
    put("eng-wh", &wh.into(), &js_str(wh));
    if let Some(i) = input("eng-inv") {
        i.set_checked(get(&a, "invert").is_truthy());
    }
    let r = e.raster();
    if let Some(s) = el::<HtmlSelectElement>("eng-m") {
        s.set_value(&e.method());
    }
    let cell = get(&r, "cell");
    put("eng-cell", &cell, &jstr(&cell));
    let ang = get(&r, "angle");
    put("eng-ang", &ang, &format!("{}°", jstr(&ang)));
    let thr = round(num(&r, "threshold") * 100.0);
    put("eng-thr", &thr.into(), &format!("{} %", js_str(thr)));
    let bg = get(&e.img, "bg");
    if let Some(i) = input("eng-bg") {
        i.set_checked(get(&bg, "on").is_truthy());
    }
    let tol = get(&bg, "tol");
    let tol = if tol.is_null() || tol.is_undefined() {
        JsValue::from(20)
    } else {
        tol
    };
    put("eng-bgt", &tol, &jstr(&tol));
    if let Some(x) = el::<HtmlElement>("eng-bg-tol") {
        show(&x, get(&bg, "on").is_truthy());
    }
    if let Some(x) = el::<HtmlElement>("eng-mask-row") {
        show(&x, get(&get(&e.img, "mask"), "length").is_truthy());
    }
    for (id, k) in [("eng-int", "interval"), ("eng-min", "minPower"), ("eng-over", "overscan")] {
        if let Some(i) = input(id) {
            i.set_value(&jstr(&get(&e.img, k)));
        }
    }
    let preset = e.preset();
    let m = e.method();
    if let Ok(list) = doc().query_selector_all("#eng-dialog-overlay .eng-pre") {
        for i in 0..list.length() {
            if let Some(b) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                let ds = b.dataset();
                let on = match ds.get("p") {
                    Some(p) if !p.is_empty() => p == preset,
                    _ => preset == "custom" && ds.get("m").as_deref() == Some(m.as_str()),
                };
                let _ = b.class_list().toggle_with_force("active", on);
            }
        }
    }
    set_text(
        "eng-pdesc",
        &if preset == "custom" {
            e.h.t("eng.p.custom")
        } else {
            e.h.t(&format!("eng.pd.{preset}"))
        },
    );
    if let Ok(list) = doc().query_selector_all("#eng-dialog-overlay [data-for]") {
        for i in 0..list.length() {
            if let Some(x) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                let f = x.dataset().get("for").unwrap_or_default();
                show(&x, f.split(' ').any(|s| s == m));
            }
        }
    }
}

fn numf(id: &str, d: f64) -> f64 {
    let v = js_sys::parse_float(&input(id).map(|i| i.value()).unwrap_or_default());
    if v.is_finite() {
        v
    } else {
        d
    }
}

fn read(e: &E) {
    let curve = get(&get(&e.img, "adjust"), "curve");
    let checked = |id: &str| input(id).map(|i| i.checked()).unwrap_or(false);
    let adj = obj(&[
        ("brightness", numf("eng-br", 0.0).into()),
        ("contrast", numf("eng-ct", 0.0).into()),
        ("gamma", numf("eng-ga", 1.0).into()),
        ("sharpen", numf("eng-sh", 0.0).into()),
        ("local", numf("eng-lc", 0.0).into()),
        ("denoise", numf("eng-dn", 0.0).into()),
        ("black", (numf("eng-bk", 0.0) / 100.0).into()),
        ("white", ((numf("eng-bk", 0.0) + 2.0).max(numf("eng-wh", 100.0)) / 100.0).into()),
        ("invert", checked("eng-inv").into()),
    ]);
    if curve.is_truthy() {
        set(&adj, "curve", &curve);
    }
    set(&e.img, "adjust", &adj);
    let m = el::<HtmlSelectElement>("eng-m").map(|s| s.value()).unwrap_or_default();
    if m != e.method() {
        set(&e.img, "preset", &"custom".into());
    }
    set(
        &e.img,
        "raster",
        &obj(&[
            ("method", m.into()),
            ("cell", numf("eng-cell", 6.0).into()),
            ("angle", numf("eng-ang", 0.0).into()),
            ("threshold", (numf("eng-thr", 50.0) / 100.0).into()),
        ]),
    );
    set(
        &e.img,
        "bg",
        &obj(&[("on", checked("eng-bg").into()), ("tol", numf("eng-bgt", 20.0).into())]),
    );
    set(&e.img, "interval", &clamp(numf("eng-int", 0.1), 0.03, 1.0).into());
    set(&e.img, "minPower", &clamp(numf("eng-min", 0.0), 0.0, 100.0).into());
    set(&e.img, "overscan", &clamp(numf("eng-over", 2.0), 0.0, 20.0).into());
}

// ---- Vorschau ----
fn draw(e: &E) {
    let Some(cv) = el::<HtmlCanvasElement>("eng-cv") else {
        return;
    };
    let d = dpr();
    let (cw, ch) = (cv.client_width() as f64 * d, cv.client_height() as f64 * d);
    if cv.width() as f64 != cw || cv.height() as f64 != ch {
        cv.set_width(cw as u32);
        cv.set_height(ch as u32);
    }
    let Some(ctx) = cv
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    ctx.set_fill_style_str("#0d0d12");
    ctx.fill_rect(0.0, 0.0, cw, ch);
    let res = e.m.borrow().res.clone();
    let rc = get(&res, "canvas");
    if !rc.is_truthy() {
        return;
    }
    let zoom = zoom();
    let (gw, gh) = (num(&res, "gw"), num(&res, "gh"));
    let k = if zoom != 0.0 {
        zoom
    } else {
        ((cw - 16.0) / gw).min((ch - 16.0) / gh)
    };
    let (w, h) = (gw * k, gh * k);
    let (x, y) = {
        let mut m = e.m.borrow_mut();
        if zoom == 0.0 {
            m.pan_x = 0.0;
            m.pan_y = 0.0;
        }
        let (ax, ay) = (0f64.max((w - cw) / 2.0), 0f64.max((h - ch) / 2.0));
        m.pan_x = (-ax).max(ax.min(m.pan_x));
        m.pan_y = (-ay).max(ay.min(m.pan_y));
        ((cw - w) / 2.0 + m.pan_x, (ch - h) / 2.0 + m.pan_y)
    };
    ctx.set_image_smoothing_enabled(k < 1.0);
    let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(rc.unchecked_ref(), x, y, w, h);
    let sx = e.m.borrow().split * cw;
    ctx.save();
    ctx.begin_path();
    ctx.rect(0.0, 0.0, sx, ch);
    ctx.clip();
    ctx.set_image_smoothing_enabled(true);
    if e.original.complete() {
        ctx.save();
        if get(&get(&e.img, "adjust"), "invert").is_truthy() {
            set(&ctx, "filter", &"invert(1)".into());
        }
        let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(&e.original, x, y, w, h);
        ctx.restore();
    }
    ctx.restore();
    ctx.set_stroke_style_str("#fff");
    ctx.set_line_width(2.0 * d);
    ctx.begin_path();
    ctx.move_to(sx, 0.0);
    ctx.line_to(sx, ch);
    ctx.stroke();
    ctx.set_fill_style_str("#6d4aff");
    ctx.begin_path();
    let _ = ctx.arc(sx, ch / 2.0, 9.0 * d, 0.0, std::f64::consts::PI * 2.0);
    ctx.fill();
    ctx.set_fill_style_str("#fff");
    ctx.set_font(&format!("{}px system-ui", js_str(11.0 * d)));
    ctx.set_text_align("center");
    let _ = ctx.fill_text("↔", sx, ch / 2.0 + 4.0 * d);
    ctx.set_font(&format!("600 {}px system-ui", js_str(11.0 * d)));
    let tag = |s: &str, tx: f64, left: bool| {
        ctx.set_text_align(if left { "left" } else { "right" });
        let tw = ctx.measure_text(s).map(|m| m.width()).unwrap_or(0.0) + 12.0 * d;
        let bx = if left { tx } else { tx - tw };
        ctx.set_fill_style_str("rgba(0,0,0,0.6)");
        ctx.fill_rect(bx, 8.0 * d, tw, 20.0 * d);
        ctx.set_fill_style_str("#fff");
        let _ = ctx.fill_text(s, if left { tx + 6.0 * d } else { tx - 6.0 * d }, 22.0 * d);
    };
    tag(&e.h.t("eng.orig"), 8.0 * d, true);
    tag(&e.h.t("eng.result"), cw - 8.0 * d, false);
}

fn rating(e: &E) {
    let (sw, sh) = (JsValue::from(e.sw), JsValue::from(e.sh));
    let before = e.h.call("stats", &[e.small.clone(), sw.clone(), sh.clone()]);
    let adj = e.h.call("applyAdjust", &[e.small.clone(), sw.clone(), sh.clone(), e.a()]);
    let after = e.h.call("stats", &[adj, sw, sh]);
    let pct = |v: f64| format!("{} %", js_str(round(v * 100.0)));
    let row = |key: &str, a: String, b: String, better: Option<bool>| {
        let cls = match better {
            None => "",
            Some(true) => "up",
            Some(false) => "down",
        };
        format!(
            "<div><span>{}</span><span>{a} → <b class=\"{cls}\">{b}</b></span></div>",
            e.h.t(key)
        )
    };
    let (bc, ac) = (num(&before, "contrast"), num(&after, "contrast"));
    let (bd, ad) = (num(&before, "detail"), num(&after, "detail"));
    let (bcl, acl) = (num(&before, "clipped"), num(&after, "clipped"));
    let html = format!("<div class=\"eng-h\">{}</div>", e.h.t("eng.rating"))
        + &row("eng.r.contrast", pct(bc * 2.0), pct(ac * 2.0), Some(ac >= bc - 0.005))
        + &row("eng.r.detail", fixed(bd * 100.0, 1), fixed(ad * 100.0, 1), Some(ad >= bd - 0.001))
        + &row("eng.r.mean", pct(num(&before, "mean")), pct(num(&after, "mean")), None)
        + &row("eng.r.clipped", pct(bcl), pct(acl), Some(acl <= 0.05f64.max(bcl + 0.01)));
    if let Some(x) = el::<web_sys::Element>("eng-rating") {
        x.set_inner_html(&html);
    }
}

/// Zeilen mit mindestens einem gebrannten Punkt (für die Zeit-Schätzung)
fn count_rows(burn: &JsValue, gw: f64, gh: f64) -> f64 {
    let b: Vec<f32> = burn.dyn_ref::<js_sys::Float32Array>().map(|a| a.to_vec()).unwrap_or_default();
    let (gw, gh) = (gw as usize, gh as usize);
    let mut n = 0.0;
    for y in 0..gh {
        if (0..gw).any(|x| b.get(y * gw + x).is_some_and(|v| *v >= 0.004)) {
            n += 1.0;
        }
    }
    n
}

fn info(e: &E) {
    let g = e.h.call("gridSize", &[e.preview.clone(), e.img.clone()]);
    let layer = e.h.call("layerForShape", &[e.shape.clone()]);
    let sp = get(&layer, "speed");
    let speed = (if sp.is_truthy() { sp.as_f64().unwrap_or(f64::NAN) } else { 3000.0 }).max(1.0);
    let res = e.m.borrow().res.clone();
    let rows = if res.is_truthy() {
        count_rows(&get(&res, "burn"), num(&res, "gw"), num(&res, "gh"))
    } else {
        num(&g, "gh")
    };
    let passes = get(&layer, "passes");
    let passes = if passes.is_truthy() {
        passes.as_f64().unwrap_or(f64::NAN)
    } else {
        1.0
    };
    let w = num(&e.size, "w");
    let mins = (rows * (w + 2.0 * num(&e.img, "overscan"))) / speed * passes;
    let time = if mins < 1.0 {
        "< 1 min".to_string()
    } else if mins < 60.0 {
        format!("{} min", js_str(round(mins)))
    } else {
        format!("{} h {} min", js_str((mins / 60.0).floor()), js_str(round(mins % 60.0)))
    };
    let mut s = e.h.tv(
        "eng.info",
        &[
            ("gw", get(&g, "gw")),
            ("gh", get(&g, "gh")),
            ("w", fixed(w, 1).into()),
            ("h", fixed(num(&e.size, "h"), 1).into()),
            ("time", time.into()),
        ],
    );
    if num(&g, "step") > num(&e.img, "interval") + 1e-9 {
        s += &format!(" · {}", e.h.tv("eng.coarser", &[("step", fixed(num(&g, "step"), 3).into())]));
    }
    set_text("eng-info", &s);
    set_text("eng-dpi", &format!("({} DPI)", js_str(round(25.4 / num(&e.img, "interval")))));
}

/// Neu rechnen im Hintergrund (immer nur der neueste Stand; Zwischenstände beim Ziehen werden übersprungen)
fn update(e: &E, now: bool) {
    if let Some(w) = web_sys::window() {
        w.clear_timeout_with_handle(e.m.borrow().timer);
    }
    let e2 = e.clone();
    let run = move || {
        let e = e2.clone();
        spawn_local(async move {
            {
                let mut m = e.m.borrow_mut();
                if m.busy {
                    m.again = true;
                    return;
                }
                m.busy = true;
            }
            loop {
                e.m.borrow_mut().again = false;
                let p = e.h.call("processedAsync", &[e.preview.clone(), e.img.clone()]);
                let r = JsFuture::from(js_sys::Promise::resolve(&p)).await;
                let Ok(r) = r else {
                    break;
                };
                if !e.open.get() {
                    break;
                }
                if r.is_truthy() {
                    e.m.borrow_mut().res = r;
                }
                draw(&e);
                rating(&e);
                info(&e);
                if !e.m.borrow().again {
                    break;
                }
            }
            e.m.borrow_mut().busy = false;
        });
    };
    if now {
        run();
    } else {
        let cb = Closure::once_into_js(run);
        if let Some(w) = web_sys::window() {
            if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 90) {
                e.m.borrow_mut().timer = id;
            }
        }
    }
}

// ---- Bildkurve ----
fn pts(e: &E) -> Vec<(f64, f64)> {
    let c = get(&get(&e.img, "adjust"), "curve");
    let list = arr(&c);
    if c.is_truthy() && list.len() >= 2 {
        list.iter().map(|p| (num(p, "0"), num(p, "1"))).collect()
    } else {
        vec![(0.0, 0.0), (1.0, 1.0)]
    }
}
fn curve_cv() -> Option<HtmlCanvasElement> {
    el("eng-curve")
}
fn to_c(cv: &HtmlCanvasElement, x: f64, y: f64) -> (f64, f64) {
    let (w, h) = (cv.width() as f64, cv.height() as f64);
    (PAD + x * (w - 2.0 * PAD), h - PAD - y * (h - 2.0 * PAD))
}
fn from_c(cv: &HtmlCanvasElement, cx: f64, cy: f64) -> (f64, f64) {
    let (w, h) = (cv.width() as f64, cv.height() as f64);
    (
        clamp((cx - PAD) / (w - 2.0 * PAD), 0.0, 1.0),
        clamp((h - PAD - cy) / (h - 2.0 * PAD), 0.0, 1.0),
    )
}
fn histogram(e: &E) -> Vec<f64> {
    let a = e.a();
    set(&a, "curve", &JsValue::UNDEFINED);
    let g = e.h.call("applyAdjust", &[e.small.clone(), e.sw.into(), e.sh.into(), a]);
    let g: Vec<f32> = g.dyn_ref::<js_sys::Float32Array>().map(|a| a.to_vec()).unwrap_or_default();
    let mut h = vec![0f64; 64];
    for v in g {
        // wie h[Math.min(63, Math.floor(v * 64))]++ – NaN und negative Stellen zählen nicht
        let f = ((v as f64) * 64.0).floor();
        let i = if f.is_nan() { f } else { f.min(63.0) };
        if i >= 0.0 {
            h[i as usize] += 1.0;
        }
    }
    let mx = h.iter().cloned().fold(1.0, f64::max);
    // Float32Array wie vorher
    h.iter().map(|v| (v / mx) as f32 as f64).collect()
}
fn draw_curve(e: &E) {
    let Some(cv) = curve_cv() else {
        return;
    };
    let e2 = e.clone();
    let again = Closure::once_into_js(move || draw_curve(&e2));
    let sm = e.h.call("smallStart", &[cv.clone().into(), 1.0.into(), again]);
    let g: CanvasRenderingContext2d = get(&sm, "ctx").unchecked_into();
    let (w, h) = (cv.width() as f64, cv.height() as f64);
    g.clear_rect(0.0, 0.0, w, h);
    g.set_fill_style_str("#0d0d12");
    g.fill_rect(0.0, 0.0, w, h);
    if e.m.borrow().hist.is_none() {
        let hi = histogram(e);
        e.m.borrow_mut().hist = Some(hi);
    }
    g.set_fill_style_str("rgba(160,150,200,0.22)");
    let hist = e.m.borrow().hist.clone().unwrap_or_default();
    for (i, v) in hist.iter().enumerate() {
        let a = to_c(&cv, i as f64 / 64.0, 0.0);
        let b = to_c(&cv, (i as f64 + 1.0) / 64.0, v * 0.9);
        g.fill_rect(a.0, b.1, b.0 - a.0, a.1 - b.1);
    }
    g.set_stroke_style_str("rgba(255,255,255,0.08)");
    g.set_line_width(1.0);
    for k in 1..4 {
        let k = k as f64 / 4.0;
        let (a, b, c, d) = (to_c(&cv, k, 0.0), to_c(&cv, k, 1.0), to_c(&cv, 0.0, k), to_c(&cv, 1.0, k));
        g.begin_path();
        g.move_to(a.0, a.1);
        g.line_to(b.0, b.1);
        g.move_to(c.0, c.1);
        g.line_to(d.0, d.1);
        g.stroke();
    }
    g.set_stroke_style_str("rgba(255,255,255,0.18)");
    let dash: Array = [JsValue::from(4), JsValue::from(4)].into_iter().collect();
    let _ = g.set_line_dash(&dash);
    let (o, en) = (to_c(&cv, 0.0, 0.0), to_c(&cv, 1.0, 1.0));
    g.begin_path();
    g.move_to(o.0, o.1);
    g.line_to(en.0, en.1);
    g.stroke();
    let _ = g.set_line_dash(&Array::new());
    let p = pts(e);
    let pj: Array = p
        .iter()
        .map(|&(x, y)| -> JsValue { [JsValue::from(x), JsValue::from(y)].into_iter().collect::<Array>().into() })
        .collect();
    let lut = e.h.call("curveLut", &[pj.into()]);
    g.set_stroke_style_str("#a78bff");
    g.set_line_width(2.0);
    g.begin_path();
    for i in 0..256 {
        let v = Reflect::get(&lut, &JsValue::from(i))
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(f64::NAN);
        let q = to_c(&cv, i as f64 / 255.0, v);
        if i > 0 {
            g.line_to(q.0, q.1);
        } else {
            g.move_to(q.0, q.1);
        }
    }
    g.stroke();
    let cd = e.m.borrow().cdrag;
    for (i, &(x, y)) in p.iter().enumerate() {
        let q = to_c(&cv, x, y);
        g.set_fill_style_str(if i as i32 == cd { "#fff" } else { "#6d4aff" });
        g.set_stroke_style_str("#fff");
        g.set_line_width(1.5);
        g.begin_path();
        let _ = g.arc(q.0, q.1, 5.0, 0.0, std::f64::consts::PI * 2.0);
        g.fill();
        g.stroke();
    }
    mcall(&sm, "end", &[]);
}
fn set_curve(e: &E, c: Option<Vec<(f64, f64)>>) {
    let adj = get(&e.img, "adjust");
    let ident = c.as_ref().is_none_or(|c| {
        let pj: Array = c
            .iter()
            .map(|&(x, y)| -> JsValue { [JsValue::from(x), JsValue::from(y)].into_iter().collect::<Array>().into() })
            .collect();
        e.h.call("curveIsIdentity", &[pj.into()]).is_truthy()
    });
    if ident {
        del(&adj, "curve");
    } else {
        let r3 = |v: f64| js_sys::parse_float(&fixed(v, 3));
        let pj: Array = c
            .unwrap_or_default()
            .iter()
            .map(|&(x, y)| -> JsValue { [JsValue::from(r3(x)), JsValue::from(r3(y))].into_iter().collect::<Array>().into() })
            .collect();
        set(&adj, "curve", &pj);
    }
    draw_curve(e);
    update(e, false);
}
fn curve_pos(cv: &HtmlCanvasElement, ev: &web_sys::MouseEvent) -> (f64, f64) {
    let r = cv.get_bounding_client_rect();
    (
        (mx(ev) - r.left()) * cv.width() as f64 / r.width(),
        (my(ev) - r.top()) * cv.height() as f64 / r.height(),
    )
}
fn near(e: &E, cv: &HtmlCanvasElement, cx: f64, cy: f64) -> i32 {
    pts(e)
        .iter()
        .position(|&(x, y)| {
            let q = to_c(cv, x, y);
            (q.0 - cx).hypot(q.1 - cy) < 9.0
        })
        .map(|i| i as i32)
        .unwrap_or(-1)
}
/// Schieber geändert → Verteilung neu zeichnen
fn hist_again(e: &E) {
    e.m.borrow_mut().hist = None;
    draw_curve(e);
}

fn close(e: &E) {
    e.open.set(false);
    if let Some(w) = web_sys::window() {
        for (ev, f) in e.winl.borrow_mut().drain(..) {
            let _ = w.remove_event_listener_with_callback(ev, f.as_ref().unchecked_ref());
        }
    }
    dlg::close();
}

/// Bildgravur-Fenster. host: { t, log, onDone, shape, sourceGray, imageSizeMm, resample, stats, applyAdjust, autoAdjust,
/// presetSettings, curveLut, curveIsIdentity, gridSize, processedAsync, adoptResult, layerForShape, smallStart,
/// NO_ADJUST, ENGRAVE_PRESETS, RASTER_METHODS, CELL_METHODS }
#[wasm_bindgen]
pub fn engrave_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let shape = get(&h.0, "shape");
    if get(&shape, "type").as_string().as_deref() != Some("image") || !get(&shape, "img").is_truthy() {
        return Ok(());
    }
    let src = h.call("sourceGray", &[get(&shape, "img")]);
    if !src.is_truthy() {
        h.log(&h.t("eng.loading"));
        return Ok(());
    }
    let img = JSON::parse(&String::from(JSON::stringify(&get(&shape, "img"))?))?;
    // Vorschau-Form: gleiche Ecken, eigener Zwischenspeicher
    let preview = obj(&[
        ("id", "__engrave_preview".into()),
        ("type", "image".into()),
        ("points", get(&shape, "points")),
        ("img", img.clone()),
    ]);
    let size = h.call("imageSizeMm", &[shape.clone()]);
    // kleine Fassung des Quellbilds für Bewertung und „automatisch“
    let (w, hh) = (num(&src, "w"), num(&src, "h"));
    let sk = 1f64.min(320.0 / w.max(hh));
    let (sw, sh) = (1f64.max(round(w * sk)), 1f64.max(round(hh * sk)));
    let small = h.call("resample", &[get(&src, "gray"), w.into(), hh.into(), sw.into(), sh.into()]);
    let original = HtmlImageElement::new()?;
    original.set_src(&get(&img, "src").as_string().unwrap_or_default());
    let strs = |k: &str| arr(&get(&h.0, k)).iter().filter_map(|v| v.as_string()).collect::<Vec<_>>();
    let (presets, methods, cells) = (strs("ENGRAVE_PRESETS"), strs("RASTER_METHODS"), strs("CELL_METHODS"));
    let e: E = Rc::new(Eng {
        h: h.clone(),
        shape: shape.clone(),
        img,
        preview,
        size,
        small,
        sw,
        sh,
        original: original.clone(),
        no_adjust: get(&h.0, "NO_ADJUST"),
        open: Cell::new(true),
        m: RefCell::new(Mut {
            split: 0.5,
            pan_x: 0.0,
            pan_y: 0.0,
            res: JsValue::NULL,
            timer: 0,
            busy: false,
            again: false,
            drag: 0,
            lx: 0.0,
            ly: 0.0,
            cdrag: -1,
            hist: None,
        }),
        winl: RefCell::new(vec![]),
    });
    let ev = StoredValue::new_local(e.clone());
    let file = get(&shape, "source").as_string().filter(|s| !s.is_empty()).unwrap_or_default();

    dlg::open(move || {
        let t = |k: &str| h.t(k);
        let slider = |id: &'static str, key: &str, min: &'static str, max: &'static str, step: &'static str| {
            view! {
                <label class="eng-sl"><span>{format!("{} ", t(key))}<b id=format!("{id}-v")></b></span>
                    <input id=id type="range" min=min max=max step=step/></label>
            }
        };
        let changed = move |_| {
            ev.with_value(|e| {
                read(e);
                fill(e);
                update(e, false);
                hist_again(e);
            })
        };
        let preset_btns = presets
            .iter()
            .map(|p| {
                let ic = ICONS.iter().find(|(k, _)| k == p).map(|(_, i)| *i).unwrap_or("");
                let p2 = p.clone();
                view! {
                    <button type="button" class="eng-pre" data-p=p.clone() on:click=move |_| ev.with_value(|e| {
                        let ps = e.h.call("presetSettings", &[p2.clone().into()]);
                        set(&e.img, "preset", &p2.clone().into());
                        let r = Object::assign(&Object::new(), get(&ps, "raster").unchecked_ref());
                        set(&e.img, "raster", &r);
                        let adj = if get(&ps, "auto").is_truthy() {
                            e.h.call("autoAdjust", &[e.small.clone(), get(&ps, "adjust")])
                        } else {
                            let o = Object::assign(&Object::new(), e.no_adjust.unchecked_ref());
                            let pa = get(&ps, "adjust");
                            if pa.is_object() { Object::assign(&o, pa.unchecked_ref()); }
                            o.into()
                        };
                        set(&e.img, "adjust", &adj);
                        fill(e);
                        update(e, true);
                        hist_again(e);
                    })><span>{ic}</span>{t(&format!("eng.p.{p}"))}</button>
                }
            })
            .collect_view();
        let fx_btns = FX
            .iter()
            .map(|&(m, ic, cell)| {
                view! {
                    <button type="button" class="eng-pre" data-m=m on:click=move |_| ev.with_value(|e| {
                        set(&e.img, "preset", &"custom".into());
                        let r = Object::assign(&Object::new(), e.raster().unchecked_ref());
                        let ang = if m == "crosshatch" { JsValue::from(0) } else { get(&e.raster(), "angle") };
                        set(&r, "method", &m.into());
                        set(&r, "cell", &cell.into());
                        set(&r, "angle", &ang);
                        set(&e.img, "raster", &r);
                        fill(e);
                        update(e, true);
                        hist_again(e);
                    })><span>{ic}</span>{t(&format!("eng.m.{m}"))}</button>
                }
            })
            .collect_view();
        let auto = move |profile: &'static str| {
            ev.with_value(|e| {
                let inv = obj(&[("invert", get(&e.a(), "invert"))]);
                let adj = e.h.call("autoAdjust", &[e.small.clone(), inv, profile.into()]);
                set(&e.img, "adjust", &adj);
                fill(e);
                update(e, true);
                e.h.log(&e.h.t(if profile == "strong" {
                    "eng.autoDoneStrong"
                } else {
                    "eng.autoDone"
                }));
            })
        };
        let method_opts = methods
            .iter()
            .map(|m| view! { <option value=m.clone()>{t(&format!("eng.m.{m}"))}</option> })
            .collect_view();
        let curve_btn = |k: &'static str, key: &str| {
            view! {
                <button type="button" class="btn-secondary btn-compact" data-curve=k on:click=move |_| ev.with_value(|e| {
                    set_curve(e, match k {
                        "s" => Some(vec![(0.0, 0.0), (0.25, 0.18), (0.75, 0.84), (1.0, 1.0)]),
                        "light" => Some(vec![(0.0, 0.0), (0.3, 0.42), (1.0, 1.0)]),
                        _ => None,
                    })
                })>{t(key)}</button>
            }
        };
        let cells_for = cells.join(" ");
        view! {
            <div id="eng-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev2| {
                    ev2.stop_propagation();
                    if ev2.key() == "Escape" { ev.with_value(close); }
                }
                on:mousedown=move |ev2| { if ev2.target() == ev2.current_target() { ev.with_value(close); } }>
                <div class="dlg-box eng-box" role="dialog">
                    <h3>{format!("🖼️ {} ", t("eng.title"))}<span class="eng-file">{file}</span></h3>
                    <div class="eng-grid">
                        <div class="eng-left">
                            <canvas id="eng-cv" class="eng-cv" on:mousedown=move |m: web_sys::MouseEvent| ev.with_value(|e| {
                                let Some(cv) = el::<HtmlCanvasElement>("eng-cv") else { return };
                                let r = cv.get_bounding_client_rect();
                                let zoom = zoom();
                                let mut st = e.m.borrow_mut();
                                let cx = mx(&m);
                                st.drag = if (cx - r.left() - st.split * r.width()).abs() < 14.0 || zoom == 0.0 || zoom.is_nan() { 1 } else { 2 };
                                st.lx = cx;
                                st.ly = my(&m);
                                if st.drag == 1 {
                                    st.split = clamp((cx - r.left()) / r.width(), 0.0, 1.0);
                                    drop(st);
                                    draw(e);
                                }
                            })></canvas>
                            <div class="eng-row">
                                <span>{t("eng.zoom")}</span>
                                <select id="eng-zoom" class="prop-input" style="width:auto;" on:input=move |_| ev.with_value(draw)>
                                    <option value="0">{t("eng.zFit")}</option><option value="1">"100 %"</option><option value="2">"200 %"</option><option value="4">"400 %"</option>
                                </select>
                                <span class="eng-info" id="eng-info"></span>
                            </div>
                            <div class="dlg-hint">{t("eng.hint")}</div>
                        </div>
                        <div class="eng-right">
                            <div class="eng-h">{t("eng.type")}</div>
                            <div class="eng-presets">{preset_btns}</div>
                            <div class="dlg-hint" id="eng-pdesc"></div>
                            <div class="eng-h">{t("eng.effects")}</div>
                            <div class="eng-presets eng-fx">{fx_btns}</div>
                            <div class="eng-h">{t("eng.auto")}</div>
                            <div class="eng-row">
                                <button type="button" id="eng-auto" class="btn-primary" style="flex:1;" title=t("eng.autoGentleTip")
                                    on:click=move |_| { auto("gentle"); ev.with_value(hist_again); }>{format!("🌿 {}", t("eng.autoGentle"))}</button>
                                <button type="button" id="eng-auto2" class="btn-primary" style="flex:1;" title=t("eng.autoStrongTip")
                                    on:click=move |_| auto("strong")>{format!("⚡ {}", t("eng.autoStrong"))}</button>
                                <button type="button" id="eng-reset" class="btn-secondary" style="flex:0 0 auto;" on:click=move |_| ev.with_value(|e| {
                                    let o = Object::assign(&Object::new(), e.no_adjust.unchecked_ref());
                                    set(&o, "invert", &get(&e.a(), "invert"));
                                    set(&e.img, "adjust", &o);
                                    fill(e);
                                    update(e, true);
                                    hist_again(e);
                                })>{t("eng.reset")}</button>
                            </div>
                            <div class="eng-rating" id="eng-rating"></div>
                            <div class="eng-sec">
                                <label class="eng-ck"><input id="eng-bg" type="checkbox" on:input=changed/>{format!(" {}", t("eng.bg"))}</label>
                                <div id="eng-bg-tol" on:input=changed>{slider("eng-bgt", "eng.bgTol", "1", "100", "1")}</div>
                                <div class="eng-row" id="eng-mask-row"><span>{format!("✂️ {}", t("eng.maskOn"))}</span>
                                    <button type="button" id="eng-mask-off" class="btn-secondary" style="margin-left:auto;" on:click=move |_| ev.with_value(|e| {
                                        del(&e.img, "mask");
                                        fill(e);
                                        update(e, true);
                                    })>{t("eng.maskOff")}</button></div>
                            </div>
                            <details class="eng-sec" open on:input=changed><summary>{t("eng.adjust")}</summary>
                                {slider("eng-br", "eng.brightness", "-100", "100", "1")}
                                {slider("eng-ct", "eng.contrast", "-100", "100", "1")}
                                {slider("eng-ga", "eng.gamma", "0.3", "3", "0.05")}
                                {slider("eng-sh", "eng.sharpen", "0", "100", "1")}
                                {slider("eng-lc", "eng.local", "0", "100", "1")}
                                {slider("eng-dn", "eng.denoise", "0", "3", "1")}
                                {slider("eng-bk", "eng.black", "0", "100", "1")}
                                {slider("eng-wh", "eng.white", "0", "100", "1")}
                                <label class="eng-ck"><input id="eng-inv" type="checkbox"/>{format!(" {}", t("eng.invert"))}</label>
                            </details>
                            <details class="eng-sec" id="eng-curve-sec"><summary>{t("eng.curve")}</summary>
                                <canvas id="eng-curve" class="eng-curve" width="300" height="220"
                                    on:mousedown=move |m: web_sys::MouseEvent| ev.with_value(|e| {
                                        let Some(cv) = curve_cv() else { return };
                                        let (cx, cy) = curve_pos(&cv, &m);
                                        let mut i = near(e, &cv, cx, cy);
                                        if i < 0 {
                                            let p = from_c(&cv, cx, cy);
                                            let mut list = pts(e);
                                            list.push(p);
                                            list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                                            i = list.iter().position(|q| q.0 == p.0 && q.1 == p.1).map(|i| i as i32).unwrap_or(-1);
                                            set_curve(e, Some(list));
                                        }
                                        e.m.borrow_mut().cdrag = i;
                                        draw_curve(e);
                                    })
                                    on:dblclick=move |m: web_sys::MouseEvent| ev.with_value(|e| {
                                        let Some(cv) = curve_cv() else { return };
                                        let (cx, cy) = curve_pos(&cv, &m);
                                        let i = near(e, &cv, cx, cy);
                                        let mut list = pts(e);
                                        if i > 0 && (i as usize) < list.len() - 1 {
                                            list.remove(i as usize);
                                            set_curve(e, Some(list));
                                        }
                                    })></canvas>
                                <div class="eng-row">
                                    {curve_btn("s", "eng.curveS")}
                                    {curve_btn("light", "eng.curveLight")}
                                    {curve_btn("reset", "eng.curveReset")}
                                </div>
                                <div class="dlg-hint">{t("eng.curveHint")}</div>
                            </details>
                            <details class="eng-sec" on:input=changed><summary>{t("eng.expert")}</summary>
                                <label class="prop-row">{t("eng.method")}
                                    <select id="eng-m" class="prop-input" style="width:auto;">{method_opts}</select></label>
                                <div data-for=cells_for>{slider("eng-cell", "eng.cell", "2", "20", "1")}{slider("eng-ang", "eng.angle", "0", "90", "1")}</div>
                                <div data-for="threshold">{slider("eng-thr", "eng.threshold", "1", "99", "1")}</div>
                            </details>
                            <details class="eng-sec" open on:input=changed><summary>{t("eng.output")}</summary>
                                <label class="prop-row">{format!("{} ", t("eng.interval"))}<span class="eng-dpi" id="eng-dpi"></span>
                                    <input id="eng-int" type="number" min="0.03" max="1" step="0.01" class="prop-input" style="width:80px;"/></label>
                                <label class="prop-row" data-for="gray">{t("eng.minPower")}
                                    <input id="eng-min" type="number" min="0" max="100" step="1" class="prop-input" style="width:80px;"/></label>
                                <label class="prop-row">{t("eng.overscan")}
                                    <input id="eng-over" type="number" min="0" max="20" step="0.5" class="prop-input" style="width:80px;"/></label>
                            </details>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="eng-cancel" class="btn-secondary" on:click=move |_| ev.with_value(close)>{t("dlg.cancel")}</button>
                        <button id="eng-ok" class="btn-primary" on:click=move |_| ev.with_value(|e| {
                            read(e);
                            set(&e.shape, "img", &e.img);
                            // schon gerechnet – auf dem Bett nicht nochmal
                            e.h.call("adoptResult", &[get(&e.preview, "id"), e.shape.clone()]);
                            close(e);
                            let preset = e.preset();
                            let ty = if preset == "custom" { e.h.t(&format!("eng.m.{}", e.method())) } else { e.h.t(&format!("eng.p.{preset}")) };
                            e.h.log(&e.h.tv("eng.applied", &[("type", ty.into())]));
                            e.h.call("onDone", &[]);
                        })>{format!("✔ {}", t("eng.apply"))}</button>
                    </div>
                </div>
            </div>
        }
    })?;

    // Trennlinie ziehen / Bild verschieben, Kurvenpunkt ziehen (Fenster-weit, beim Schließen wieder ab)
    let e1 = e.clone();
    let mv = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |m: web_sys::MouseEvent| {
        let e = &e1;
        let drag = e.m.borrow().drag;
        if drag != 0 {
            if let Some(cv) = el::<HtmlCanvasElement>("eng-cv") {
                let r = cv.get_bounding_client_rect();
                let d = dpr();
                {
                    let mut st = e.m.borrow_mut();
                    let (cx, cy) = (mx(&m), my(&m));
                    if drag == 1 {
                        st.split = clamp((cx - r.left()) / r.width(), 0.0, 1.0);
                    } else {
                        st.pan_x += (cx - st.lx) * d;
                        st.pan_y += (cy - st.ly) * d;
                        st.lx = cx;
                        st.ly = cy;
                    }
                }
                draw(e);
            }
        }
        let cd = e.m.borrow().cdrag;
        if cd < 0 {
            return;
        }
        let Some(cv) = curve_cv() else {
            return;
        };
        let (cx, cy) = curve_pos(&cv, &m);
        let p = from_c(&cv, cx, cy);
        let mut list = pts(e);
        let (i, last) = (cd as usize, list.len() - 1);
        if i > last {
            return;
        }
        // Anfang und Ende bleiben am Rand (x = 0 / 1), sonst zwischen den Nachbarn
        let x = if i == 0 {
            0.0
        } else if i == last {
            1.0
        } else {
            (list[i + 1].0 - 0.01).min((list[i - 1].0 + 0.01).max(p.0))
        };
        list[i] = (x, p.1);
        set_curve(e, Some(list));
    });
    let e2 = e.clone();
    let up = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |_m: web_sys::MouseEvent| {
        e2.m.borrow_mut().drag = 0;
        if e2.m.borrow().cdrag >= 0 {
            e2.m.borrow_mut().cdrag = -1;
            draw_curve(&e2);
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.add_event_listener_with_callback("mousemove", mv.as_ref().unchecked_ref());
        let _ = w.add_event_listener_with_callback("mouseup", up.as_ref().unchecked_ref());
    }
    e.winl.borrow_mut().push(("mousemove", mv));
    e.winl.borrow_mut().push(("mouseup", up));
    let e3 = e.clone();
    original.set_onload(Some(Closure::once_into_js(move || draw(&e3)).unchecked_ref()));

    update(&e, true);
    fill(&e);
    update(&e, true);
    draw_curve(&e);
    Ok(())
}
