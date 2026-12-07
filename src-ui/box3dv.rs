//! 3D-ANSICHT DER KISTEN IN RUST – vorher die Klasse Box3DView in src/editor/box3d.ts.
//!
//! Die fertige Kiste aus den Platten (Lage aus box.ts), drehbar mit der Maus: ziehen = drehen, Rad = zoomen,
//! Doppelklick = zurück. Flächen, Blick, Licht und Reihenfolge rechnet Box3dScene (box3d.rs). Gemalt wird mit dem
//! Schalter „Rust“ über die Aufnahme (overlayRec.ts) auf die Grafikkarte (View2d), sonst auf die 2D-Leinwand.
//! Nur Anzeige.
use crate::box3d::Box3dScene;
use crate::edcmd::jnum;
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::View2d;
use js_sys::{Array, Float64Array, Function, Math, Reflect, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d as Ctx, CanvasWindingRule, HtmlCanvasElement};

struct RustPaint {
    view: View2d,
    rec: JsValue,
}
struct St {
    canvas: HtmlCanvasElement,
    yaw: f64,
    elev: f64,
    zoom: f64,
    scene: Option<Box3dScene>,
    rust: Option<RustPaint>,
    /// Rust-Fläche schon freigegeben (Fenster zu): nicht mehr malen, auch nicht ins 2D-Canvas
    released: bool,
    drag: Option<(f64, f64)>,
}

#[wasm_bindgen]
pub struct Box3dView {
    st: Rc<RefCell<St>>,
}

fn warn(msg: &str, e: &JsValue) {
    web_sys::console::warn_2(&msg.into(), e);
}
fn ev(e: &JsValue, k: &str) -> f64 {
    jnum(&get(e, k))
}
fn call0(o: &JsValue, k: &str) {
    if let Ok(f) = get(o, k).dyn_into::<Function>() {
        let _ = f.call0(o);
    }
}

fn draw(st: &Rc<RefCell<St>>) {
    let mut s = st.borrow_mut();
    if s.released {
        return;
    }
    let c = s.canvas.clone();
    let dpr = web_sys::window().map(|w| w.device_pixel_ratio()).filter(|d| *d != 0.0 && !d.is_nan()).unwrap_or(1.0);
    let w = Math::max(10.0, c.client_width() as f64);
    let h = Math::max(10.0, c.client_height() as f64);
    let (cw, ch) = (Math::round(w * dpr), Math::round(h * dpr));
    if c.width() as f64 != cw || c.height() as f64 != ch {
        c.set_width(cw as u32);
        c.set_height(ch as u32);
    }
    let d = s.scene.as_ref().map(|sc| sc.project(s.yaw, s.elev, s.zoom, w, h)).unwrap_or_default();
    if let Some(r) = s.rust.as_mut() {
        let _ = draw_rust(r, &c, &d, dpr);
        return;
    }
    drop(s);
    let Ok(Some(ctx)) = c.get_context("2d") else {
        return;
    };
    let ctx: Ctx = ctx.unchecked_into();
    let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
    ctx.clear_rect(0.0, 0.0, w, h);
    ctx.set_line_join("round");
    faces(&d, |edge, shade, path| {
        ctx.begin_path();
        for (k, (x, y)) in path {
            if k {
                ctx.line_to(x, y);
            } else {
                ctx.move_to(x, y);
            }
        }
        ctx.close_path();
        // Holz: Flächen hell, Stirnseiten (Kanten) dunkler wie gelaserte Schnittkanten
        ctx.set_fill_style_str(&fill_of(edge, shade));
        ctx.fill_with_canvas_winding_rule(CanvasWindingRule::Evenodd);
        if edge {
            ctx.set_stroke_style_str(&ctx.fill_style().as_string().unwrap_or_default());
        } else {
            ctx.set_stroke_style_str("rgba(40, 22, 8, 0.55)");
        }
        ctx.set_line_width(if edge { 0.6 } else { 0.8 });
        ctx.stroke();
    });
}
fn fill_of(edge: bool, shade: f64) -> String {
    let l = if edge { 22.0 + 22.0 * shade } else { 42.0 + 30.0 * shade };
    format!("hsl(30, {}%, {}%)", if edge { 40 } else { 48 }, crate::edcmd::jstr(&l.into()))
}
/// Liste aus Box3dScene::project ablaufen: je Fläche Stirnseite, Licht und die Punkte (true = Linie, false = neuer Ring)
fn faces(d: &[f64], mut f: impl FnMut(bool, f64, Vec<(bool, (f64, f64))>)) {
    let mut i = 0;
    while i < d.len() {
        let edge = d[i] == 1.0;
        let shade = d[i + 1];
        let rings = d[i + 2] as usize;
        i += 3;
        let mut path = Vec::new();
        for _ in 0..rings {
            let n = d[i] as usize;
            i += 1;
            for j in 0..n {
                path.push((j > 0, (d[i], d[i + 1])));
                i += 2;
            }
        }
        f(edge, shade, path);
    }
}

/// Schalter „Rust“: gleiche Farben und Striche wie die 2D-Leinwand, aufgenommen und über die Grafikkarte gemalt
fn draw_rust(r: &mut RustPaint, c: &HtmlCanvasElement, d: &[f64], dpr: f64) -> R<()> {
    let rec = &r.rec;
    mc(rec, "reset", &[])?;
    set(rec, "lineJoin", "round");
    let mut res = Ok(());
    faces(d, |edge, shade, path| {
        let step = || -> R<()> {
            mc(rec, "beginPath", &[])?;
            for (k, (x, y)) in path {
                mc(rec, if k { "lineTo" } else { "moveTo" }, &[x.into(), y.into()])?;
            }
            mc(rec, "closePath", &[])?;
            set(rec, "fillStyle", fill_of(edge, shade));
            mc(rec, "fill", &["evenodd".into()])?;
            let stroke = if edge { pget(rec, "fillStyle")? } else { "rgba(40, 22, 8, 0.55)".into() };
            set(rec, "strokeStyle", stroke);
            set(rec, "lineWidth", if edge { 0.6 } else { 0.8 });
            mc(rec, "stroke", &[])?;
            Ok(())
        };
        if res.is_ok() {
            res = step();
        }
    });
    res?;
    let nums: Vec<f64> = Float64Array::new(&pget(rec, "nums")?).to_vec();
    let strs = mc(&pget(rec, "strs")?, "join", &["\u{1}".into()])?;
    r.view.paint(c.width(), c.height(), dpr, "", &nums, &strs.as_string().unwrap_or_default());
    Ok(())
}

#[wasm_bindgen]
impl Box3dView {
    /// host: { rust2d (Schalter „Rust“), OverlayRec (Aufnahme-Klasse) }
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement, host: JsValue) -> Result<Box3dView, JsValue> {
        let mut rust = None;
        if get(&host, "rust2d").is_truthy() {
            match View2d::new(canvas.clone()).and_then(|view| {
                let ctor: Function = get(&host, "OverlayRec").dyn_into()?;
                Ok(RustPaint { view, rec: Reflect::construct(&ctor, &Array::new())? })
            }) {
                Ok(r) => rust = Some(r),
                Err(e) => warn("Rust box view not available:", &e),
            }
        }
        let has_rust = rust.is_some();
        let st = Rc::new(RefCell::new(St {
            canvas: canvas.clone(),
            yaw: -0.6,
            elev: 0.55,
            zoom: 1.0,
            scene: None,
            rust,
            released: false,
            drag: None,
        }));
        let w = web_sys::window().ok_or_else(|| terr("no window"))?;
        // Fenster zu: Grafik gleich freigeben (die Mac-App hält nur wenige Flächen mit Grafik, die älteste verliert sonst ihre)
        if has_rust {
            let seen = Rc::new(RefCell::new(canvas.is_connected()));
            let id = Rc::new(RefCell::new(0));
            let (st2, id2, cv) = (st.clone(), id.clone(), canvas.clone());
            let watch = Closure::<dyn Fn()>::new(move || {
                if cv.is_connected() {
                    *seen.borrow_mut() = true;
                    return;
                }
                if !*seen.borrow() {
                    return;
                }
                if let Some(w) = web_sys::window() {
                    w.clear_interval_with_handle(*id2.borrow());
                }
                {
                    let mut s = st2.borrow_mut();
                    s.rust = None;
                    s.released = true;
                    s.scene = None;
                }
                if let Ok(Some(gl)) = cv.get_context("webgl2") {
                    let gl: JsValue = gl.into();
                    if let Ok(ext) = mc(&gl, "getExtension", &["WEBGL_lose_context".into()]) {
                        if ext.is_truthy() {
                            call0(&ext, "loseContext");
                        }
                    }
                }
            })
            .into_js_value();
            *id.borrow_mut() = w.set_interval_with_callback_and_timeout_and_arguments_0(watch.unchecked_ref(), 500)?;
        }
        let target: &web_sys::EventTarget = canvas.as_ref();
        let (s1, c1) = (st.clone(), canvas.clone());
        let down = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            s1.borrow_mut().drag = Some((ev(&e, "clientX"), ev(&e, "clientY")));
            let _ = mc(&c1.clone().into(), "setPointerCapture", &[get(&e, "pointerId")]);
            call0(&e, "preventDefault");
        })
        .into_js_value();
        target.add_event_listener_with_callback("pointerdown", down.unchecked_ref())?;
        let s2 = st.clone();
        let mv = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            {
                let mut s = s2.borrow_mut();
                let Some((x, y)) = s.drag else {
                    return;
                };
                let (cx, cy) = (ev(&e, "clientX"), ev(&e, "clientY"));
                s.yaw -= (cx - x) * 0.01;
                s.elev = Math::max(-std::f64::consts::PI / 2.0, Math::min(std::f64::consts::PI / 2.0, s.elev + (cy - y) * 0.01));
                s.drag = Some((cx, cy));
            }
            draw(&s2);
        })
        .into_js_value();
        target.add_event_listener_with_callback("pointermove", mv.unchecked_ref())?;
        let s3 = st.clone();
        let stop = Closure::<dyn Fn()>::new(move || {
            s3.borrow_mut().drag = None;
        })
        .into_js_value();
        target.add_event_listener_with_callback("pointerup", stop.unchecked_ref())?;
        target.add_event_listener_with_callback("pointercancel", stop.unchecked_ref())?;
        let s4 = st.clone();
        let wheel = Closure::<dyn Fn(JsValue)>::new(move |e: JsValue| {
            call0(&e, "preventDefault");
            {
                let mut s = s4.borrow_mut();
                let k = if ev(&e, "deltaY") < 0.0 { 1.15 } else { 1.0 / 1.15 };
                s.zoom = Math::max(0.3, Math::min(6.0, s.zoom * k));
            }
            draw(&s4);
        })
        .into_js_value();
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        target.add_event_listener_with_callback_and_add_event_listener_options("wheel", wheel.unchecked_ref(), &opts)?;
        let s5 = st.clone();
        let dbl = Closure::<dyn Fn()>::new(move || {
            {
                let mut s = s5.borrow_mut();
                s.yaw = -0.6;
                s.elev = 0.55;
                s.zoom = 1.0;
            }
            draw(&s5);
        })
        .into_js_value();
        target.add_event_listener_with_callback("dblclick", dbl.unchecked_ref())?;
        Ok(Box3dView { st })
    }

    /// Platten (pts, holes, at, wrap wie box.ts), Dicke t, Auseinander 0 … 1 – zeichnet neu
    pub fn set_panels(&self, panels: JsValue, t: f64, explode: f64) -> Result<(), JsValue> {
        let data = Array::new();
        for p in items(&panels)?.iter() {
            data.push(&obj(&[("pts", pget(&p, "pts")?), ("holes", pget(&p, "holes")?), ("at", pget(&p, "at")?), ("wrap", pget(&p, "wrap")?)]));
        }
        let json = JSON::stringify(&data)?.as_string().unwrap_or_default();
        {
            let mut s = self.st.borrow_mut();
            s.scene = None;
            match Box3dScene::new(&json, t, explode) {
                Ok(sc) => s.scene = Some(sc),
                Err(e) => warn("Rust box view:", &e),
            }
        }
        draw(&self.st);
        Ok(())
    }

    pub fn draw(&self) {
        draw(&self.st);
    }
}
