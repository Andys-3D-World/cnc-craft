//! BILD NACHZEICHNEN ALS RUST-FENSTER (Import eines Bildes → „Nachzeichnen“) – vorher das Fenster in
//! src/importers/imageTrace.ts (gleiche Kennungen, Klassen, eigener Stil, Vorschau auf der Leinwand).
//! Hier: Regler, Vorschau (Bild blass, Umrisse gefüllt bzw. Mittellinien als Linie), Info-Zeile und am Ende die Linien
//! in Millimetern. Gerechnet wird wie vorher über den Tracer des Fensters (in der App imagetrace.rs, sonst dieselbe
//! Rust-Datei als WebAssembly); immer nur eine Rechnung auf einmal, Änderungen währenddessen kommen danach dran.
//! Der Dateiname steht nur als Text im Fenster.
use crate::dlg;
use crate::fixw::{arr, fixed, get, js_str, mcall, num, obj, Host};
use js_sys::{Array, Function, Promise, Reflect, JSON};
use leptos::html::{Canvas, Input};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};
use web_sys::{CanvasRenderingContext2d, CanvasWindingRule, HtmlImageElement};

const STYLE: &str = r#"
        #trace-dialog-overlay { position: fixed; inset: 0; z-index: 5000; background: rgba(0,0,0,0.7);
          display: flex; align-items: center; justify-content: center; font-family: var(--font-ui, sans-serif); }
        .trc-dlg { background: var(--bg-panel, #1f1f26); border: 1px solid var(--border-color, #35353f); border-radius: 12px;
          padding: 18px; width: 600px; max-width: 96vw; max-height: 96vh; overflow: auto; color: var(--text-main, #e6e6ee);
          display: flex; flex-direction: column; gap: 10px; box-shadow: 0 20px 60px rgba(0,0,0,0.7); }
        .trc-dlg h3 { margin: 0; font-size: 1.05rem; }
        .trc-file { font-size: 0.75rem; font-weight: 400; color: var(--text-muted, #8d8d9c); font-family: monospace; margin-left: 8px; }
        #trc-preview { width: 100%; height: auto; background: #f4f4f4; border-radius: 8px; border: 1px solid var(--border-color, #35353f); }
        .trc-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px 16px; }
        .trc-grid label { display: flex; flex-direction: column; font-size: 0.78rem; color: var(--text-muted, #8d8d9c); }
        .trc-grid span { color: var(--text-main, #e6e6ee); font-family: monospace; }
        .trc-row { display: flex; align-items: center; gap: 10px; font-size: 0.8rem; }
        .trc-check { display: flex; gap: 6px; align-items: center; cursor: pointer; }
        .trc-info { font-size: 0.78rem; font-family: monospace; color: var(--text-muted, #8d8d9c); }
        .trc-btn-cancel { flex: 1; padding: 9px; border-radius: 6px; border: 1px solid var(--border-color, #35353f); background: transparent; color: var(--text-muted, #8d8d9c); cursor: pointer; }
        .trc-btn-ok { flex: 2; padding: 9px; border-radius: 6px; border: none; font-weight: 700; cursor: pointer; background: var(--accent-color, #6d4aff); color: #fff; }
      "#;

/// Vorschau: Bild blass, darüber die Linien (Umrisse gefüllt, Mittellinien nur als Linie)
fn draw_preview(canvas: &web_sys::HtmlCanvasElement, img: &HtmlImageElement, w: f64, h: f64, loops: &[JsValue], fill: bool) {
    let Some(ctx) = canvas
        .get_context("2d")
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
    else {
        return;
    };
    let (cw, ch) = (canvas.width() as f64, canvas.height() as f64);
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, cw, ch);
    let s = ((cw - 10.0) / w).min((ch - 10.0) / h);
    let (ox, oy) = ((cw - w * s) / 2.0, (ch - h * s) / 2.0);
    ctx.set_global_alpha(0.25);
    let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(img, ox, oy, w * s, h * s);
    ctx.set_global_alpha(1.0);
    ctx.begin_path();
    for l in loops {
        for (i, p) in arr(&get(l, "pts")).iter().enumerate() {
            let (x, y) = (ox + num(p, "x") * s, oy + num(p, "y") * s);
            if i > 0 {
                ctx.line_to(x, y);
            } else {
                ctx.move_to(x, y);
            }
        }
        if get(l, "closed").is_truthy() {
            ctx.close_path();
        }
    }
    if fill {
        ctx.set_fill_style_str("rgba(109, 74, 255, 0.25)");
        ctx.fill_with_canvas_winding_rule(CanvasWindingRule::Evenodd);
    }
    ctx.set_stroke_style_str("#5a2cff");
    ctx.set_line_width(1.2);
    ctx.stroke();
}

struct St {
    loops: Vec<JsValue>,
    key: Option<String>,
    busy: Option<Promise>,
}

/// Bild nachzeichnen. host: { t, img, W, H, auto, fileName, tracer: { run(o), close() }, emptyResult, resolve }.
/// resolve bekommt das Ergebnis (Linien in mm) oder null
#[wasm_bindgen]
pub fn trace_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let img: HtmlImageElement = get(&h.0, "img").dyn_into()?;
    let (w, hh) = (num(&h.0, "W"), num(&h.0, "H"));
    let auto = js_str(num(&h.0, "auto"));
    let file = get(&h.0, "fileName").as_string().unwrap_or_default();
    let tracer = get(&h.0, "tracer");
    let def_width = js_sys::Math::round(200f64.min(20f64.max(w / 10.0)));

    let (thr, blur, smooth, minr, inv, center, width) = (
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
    );
    let canvas = NodeRef::<Canvas>::new();
    let ok_btn = NodeRef::<leptos::html::Button>::new();
    let (thr_v, set_thr_v) = signal(auto.clone());
    let (blur_v, set_blur_v) = signal("1".to_string());
    let (smooth_v, set_smooth_v) = signal("1.0".to_string());
    let (min_v, set_min_v) = signal("20".to_string());
    let (info, set_info) = signal(String::new());

    let v = |r: NodeRef<Input>| r.get_untracked().map(|e| e.value()).unwrap_or_default();
    let c = |r: NodeRef<Input>| r.get_untracked().map(|e| e.checked()).unwrap_or(false);
    let read = move || -> JsValue {
        let wm = js_sys::parse_float(&v(width));
        obj(&[
            ("threshold", js_sys::parse_int(&v(thr), 10).into()),
            ("invert", c(inv).into()),
            ("blur", js_sys::parse_int(&v(blur), 10).into()),
            ("smooth", js_sys::parse_float(&v(smooth)).into()),
            ("minArea", js_sys::parse_float(&v(minr)).into()),
            ("widthMm", (if wm == 0.0 || wm.is_nan() { def_width } else { wm }).max(1.0).into()),
            ("center", c(center).into()),
        ])
    };
    // Einstellungen, mit denen gerechnet wurde (die Breite zählt nicht)
    let key_of = |o: &JsValue| -> String {
        let a: Array = ["threshold", "invert", "blur", "smooth", "minArea", "center"]
            .iter()
            .map(|k| get(o, k))
            .collect();
        JSON::stringify(&a).map(String::from).unwrap_or_default()
    };
    let st = Rc::new(RefCell::new(St {
        loops: vec![],
        key: None,
        busy: None,
    }));
    let closed = Rc::new(Cell::new(false));

    let (h2, img2) = (h.clone(), img.clone());
    let show = Rc::new(move |o: &JsValue, loops: &[JsValue]| {
        if let Some(cv) = canvas.get_untracked() {
            draw_preview(&cv, &img2, w, hh, loops, !get(o, "center").is_truthy());
        }
        let pts: f64 = loops.iter().map(|l| arr(&get(l, "pts")).len() as f64).sum();
        let wm = num(o, "widthMm");
        set_info.set(h2.tv(
            "trace.stats",
            &[
                ("n", (loops.len() as f64).into()),
                ("pts", pts.into()),
                ("w", fixed(wm, 1).into()),
                ("h", fixed((wm * hh) / w, 1).into()),
            ],
        ));
    });

    // rechnen, bis die Linien zu den Einstellungen passen – immer nur eine Rechnung auf einmal
    let refresh: Rc<dyn Fn() -> Promise> = {
        let (st, closed, tracer, show) = (st.clone(), closed.clone(), tracer.clone(), show.clone());
        Rc::new(move || -> Promise {
            if let Some(p) = st.borrow().busy.clone() {
                return p;
            }
            let (st2, closed, tracer, show) = (st.clone(), closed.clone(), tracer.clone(), show.clone());
            let p = future_to_promise(async move {
                let res: Result<JsValue, JsValue> = async {
                    loop {
                        let o = read();
                        let k = key_of(&o);
                        if st2.borrow().key.as_deref() == Some(k.as_str()) {
                            let loops = st2.borrow().loops.clone();
                            show(&o, &loops);
                            return Ok(JsValue::UNDEFINED);
                        }
                        let run = mcall(&tracer, "run", &[o.clone()]);
                        let got = JsFuture::from(Promise::resolve(&run)).await?;
                        if closed.get() {
                            return Ok(JsValue::UNDEFINED);
                        }
                        let mut s = st2.borrow_mut();
                        s.loops = arr(&got);
                        s.key = Some(k);
                    }
                }
                .await;
                st2.borrow_mut().busy = None;
                res
            });
            st.borrow_mut().busy = Some(p.clone());
            p
        })
    };

    let timer = Rc::new(Cell::new(0));
    let clear_timer = {
        let timer = timer.clone();
        move || {
            if let Some(win) = web_sys::window() {
                win.clear_timeout_with_handle(timer.get());
            }
        }
    };
    let update: Rc<dyn Fn()> = {
        let refresh = refresh.clone();
        Rc::new(move || {
            let o = read();
            set_thr_v.set(js_str(num(&o, "threshold")));
            set_blur_v.set(js_str(num(&o, "blur")));
            set_smooth_v.set(fixed(num(&o, "smooth"), 1));
            set_min_v.set(js_str(num(&o, "minArea")));
            let _ = refresh();
        })
    };
    let later = {
        let (timer, update, clear_timer) = (timer.clone(), update.clone(), clear_timer.clone());
        move || {
            clear_timer();
            let u = update.clone();
            let cb = Closure::once_into_js(move || u());
            if let Some(win) = web_sys::window() {
                if let Ok(id) = win.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 60) {
                    timer.set(id);
                }
            }
        }
    };
    let later = StoredValue::new_local(Rc::new(later) as Rc<dyn Fn()>);

    let finish: Rc<dyn Fn(JsValue)> = {
        let (closed, tracer, h, clear_timer) = (closed.clone(), tracer.clone(), h.clone(), clear_timer.clone());
        Rc::new(move |r: JsValue| {
            if closed.get() {
                return;
            }
            closed.set(true);
            clear_timer();
            mcall(&tracer, "close", &[]);
            dlg::close();
            if let Ok(f) = get(&h.0, "resolve").dyn_into::<Function>() {
                let _ = f.call1(&JsValue::NULL, &r);
            }
        })
    };
    let fin = StoredValue::new_local(finish.clone());

    let ok = {
        let (closed, st, h, refresh, finish) = (closed.clone(), st.clone(), h.clone(), refresh.clone(), finish.clone());
        move || {
            // erst fertig rechnen, falls gerade ein Regler bewegt wurde
            clear_timer();
            if let Some(b) = ok_btn.get_untracked() {
                b.set_disabled(true);
            }
            let p = refresh();
            let (closed, st, h, finish) = (closed.clone(), st.clone(), h.clone(), finish.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(e) = JsFuture::from(p).await {
                    web_sys::console::warn_2(&"trace failed".into(), &e);
                    if let Some(b) = ok_btn.get_untracked() {
                        b.set_disabled(false);
                    }
                    return;
                }
                if closed.get() {
                    return;
                }
                let o = read();
                let wm = num(&o, "widthMm");
                let s = wm / w;
                let res = h.call("emptyResult", &[]);
                let loops = st.borrow().loops.clone();
                let paths: Array = loops
                    .iter()
                    .map(|l| {
                        let pts: Array = arr(&get(l, "pts"))
                            .iter()
                            .map(|q| obj(&[("x", (num(q, "x") * s).into()), ("y", ((hh - num(q, "y")) * s).into())]))
                            .collect();
                        obj(&[("pts", pts.into()), ("closed", get(l, "closed"))])
                    })
                    .collect();
                let _ = Reflect::set(&res, &"paths".into(), &paths);
                let info = h.tv("trace.info", &[("n", (loops.len() as f64).into()), ("w", fixed(wm, 1).into())]);
                let _ = Reflect::set(&res, &"info".into(), &info.into());
                finish(res);
            });
        }
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);

    let hv = h.clone();
    let head = format!("🖼️ {} ", h.t("trace.title"));
    let file_txt = format!("{} · {} × {} px", file, js_str(w), js_str(hh));
    dlg::open(move || {
        let h = hv;
        let t = |k: &str| format!("{} ", h.t(k));
        let lt = move |_| later.with_value(|f| f());
        view! {
            <div id="trace-dialog-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { fin.with_value(|f| f(JsValue::NULL)); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { fin.with_value(|f| f(JsValue::NULL)); } }>
                <div class="trc-dlg">
                    <h3>{head}<span class="trc-file">{file_txt}</span></h3>
                    <canvas id="trc-preview" width="560" height="340" node_ref=canvas></canvas>
                    <div class="trc-grid">
                        <label>{t("trace.threshold")}<span id="trc-thr-val">{move || thr_v.get()}</span>
                            <input id="trc-thr" type="range" min="1" max="254" value=auto node_ref=thr on:input=lt/></label>
                        <label>{t("trace.blur")}<span id="trc-blur-val">{move || blur_v.get()}</span>
                            <input id="trc-blur" type="range" min="0" max="4" value="1" node_ref=blur on:input=lt/></label>
                        <label>{t("trace.smooth")}<span id="trc-smooth-val">{move || smooth_v.get()}</span>
                            <input id="trc-smooth" type="range" min="0.2" max="4" step="0.1" value="1" node_ref=smooth on:input=lt/></label>
                        <label>{t("trace.minArea")}<span id="trc-min-val">{move || min_v.get()}</span>
                            <input id="trc-min" type="range" min="0" max="500" step="5" value="20" node_ref=minr on:input=lt/></label>
                    </div>
                    <div class="trc-row">
                        <label class="trc-check"><input id="trc-inv" type="checkbox" node_ref=inv on:input=lt/>{format!(" {}", h.t("trace.invert"))}</label>
                        <label class="trc-check" title=h.t("trace.centerTip")><input id="trc-center" type="checkbox" node_ref=center on:input=lt/>
                            {format!(" {}", h.t("trace.center"))}</label>
                        <span style="flex:1"></span>
                        <label>{t("trace.width")}<input id="trc-width" type="number" min="1" step="1" value=js_str(def_width) style="width:80px"
                            node_ref=width on:input=lt/>" mm"</label>
                    </div>
                    <div id="trc-info" class="trc-info">{move || info.get()}</div>
                    <div class="trc-row">
                        <button id="trc-cancel" class="trc-btn-cancel" on:click=move |_| fin.with_value(|f| f(JsValue::NULL))>{h.t("dlg.cancel")}</button>
                        <button id="trc-ok" class="trc-btn-ok" node_ref=ok_btn on:click=move |_| ok.with_value(|f| f())>"✔ "{h.t("dlg.insert")}</button>
                    </div>
                </div>
                <style>{STYLE}</style>
            </div>
        }
    })?;
    update();
    Ok(())
}
