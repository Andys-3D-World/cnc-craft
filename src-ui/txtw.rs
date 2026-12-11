//! FENSTER „TEXT“ ALS RUST-FENSTER – vorher showDialog in src/editor/textTool.ts (gleiche Kennungen, Klassen, Abläufe).
//! Text, Schrift (Schriftauswahl aus fontpick.rs über das Fenster), Höhe, Zeilen- und Buchstabenabstand, fett, kursiv,
//! Ausrichtung, Vorschau der Konturen. Die Konturen selbst rechnet wie vorher traceTextWithFont; hier nur das Fenster.
//! Der Text steht nur als Inhalt des Textfelds im Fenster (nie als HTML).
use crate::dlg;
use crate::fixw::{arr, get, mcall, num, obj, Host};
use js_sys::{Array, Function, JsString, Promise, Reflect};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{
    CanvasRenderingContext2d, CanvasWindingRule, HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement,
};

const CSS: &str = r#"
      #text-dialog-overlay { position: fixed; inset: 0; z-index: 5000; background: rgba(0,0,0,0.7);
        display: flex; align-items: center; justify-content: center; font-family: var(--font-ui, sans-serif); }
      .txt-dlg { background: var(--bg-panel, #1f1f26); border: 1px solid var(--border-color, #35353f); border-radius: 12px;
        padding: 18px; width: 560px; max-width: 96vw; color: var(--text-main, #e6e6ee); box-shadow: 0 20px 60px rgba(0,0,0,0.7);
        display: flex; flex-direction: column; gap: 10px; }
      .txt-dlg h3 { margin: 0; font-size: 1.05rem; }
      .txt-dlg textarea { width: 100%; box-sizing: border-box; background: var(--bg-input, #191920); color: var(--text-main, #e6e6ee);
        border: 1px solid var(--border-color, #35353f); border-radius: 6px; padding: 8px; font-size: 1rem; resize: vertical; }
      .txt-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
      .txt-grid label { display: flex; flex-direction: column; gap: 3px; font-size: 0.75rem; color: var(--text-muted, #8d8d9c); }
      .txt-grid input { width: 100%; box-sizing: border-box; }
      .txt-row { display: flex; gap: 10px; align-items: center; }
      .txt-check { display: flex; gap: 5px; align-items: center; font-size: 0.85rem; cursor: pointer; }
      #txt-preview { width: 100%; height: auto; background: #121216; border: 1px solid var(--border-color, #35353f); border-radius: 8px; }
      .txt-warn { font-size: 0.78rem; color:var(--lt-amber, #ffb454); background: rgba(255,180,84,0.08); border: 1px solid rgba(255,180,84,0.35);
        border-radius: 6px; padding: 6px 8px; }
      .txt-info { font-size: 0.78rem; color: var(--text-muted, #8d8d9c); font-family: monospace; min-height: 1em; }
      .txt-btn-cancel { flex: 1; padding: 9px; border-radius: 6px; border: 1px solid var(--border-color, #35353f); background: transparent;
        color: var(--text-muted, #8d8d9c); cursor: pointer; }
      .txt-btn-ok { flex: 2; padding: 9px; border-radius: 6px; border: none; font-weight: 700; cursor: pointer;
        background: var(--accent-color, #6d4aff); color: #fff; }
    "#;

/// `String(v)`
fn jstr(v: &JsValue) -> String {
    Reflect::get(&js_sys::global(), &"String".into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
        .and_then(|f| f.call1(&JsValue::NULL, v).ok())
        .and_then(|s| s.as_string())
        .unwrap_or_default()
}
fn el<E: JsCast>(id: &str) -> Option<E> {
    web_sys::window()?.document()?.get_element_by_id(id)?.dyn_into::<E>().ok()
}
fn empty() -> JsValue {
    obj(&[
        ("loops", Array::new().into()),
        ("holes", Array::new().into()),
        ("width", 0.into()),
        ("height", 0.into()),
    ])
}
/// `parseFloat(v) || d`
fn pf_or(v: &str, d: f64) -> f64 {
    let x = js_sys::parse_float(v);
    if x == 0.0 || x.is_nan() {
        d
    } else {
        x
    }
}

/// Die Felder des Fensters – fest gehalten, damit OK auch nach dem Schließen noch die Werte lesen kann (wie vorher)
struct Els {
    text: HtmlTextAreaElement,
    height: HtmlInputElement,
    line: HtmlInputElement,
    letter: HtmlInputElement,
    width: HtmlInputElement,
    bold: HtmlInputElement,
    italic: HtmlInputElement,
    align: HtmlSelectElement,
    cv: HtmlCanvasElement,
    warn: HtmlElement,
    info: HtmlElement,
}

struct Txt {
    h: Host,
    els: RefCell<Option<Els>>,
    picker: RefCell<JsValue>,
    traced: RefCell<JsValue>,
    run: Cell<u32>,
    timer: Cell<i32>,
    defaults: JsValue,
    fallback: String,
}
type X = Rc<Txt>;

fn read(x: &X) -> JsValue {
    let els = x.els.borrow();
    let Some(e) = els.as_ref() else {
        return JsValue::UNDEFINED;
    };
    let font = mcall(&x.picker.borrow(), "get", &[]);
    let font = if font.is_truthy() { font } else { x.fallback.clone().into() };
    obj(&[
        ("text", e.text.value().into()),
        ("font", font),
        (
            "heightMm",
            0.5f64.max(pf_or(&e.height.value(), num(&x.defaults, "heightMm"))).into(),
        ),
        ("bold", e.bold.checked().into()),
        ("italic", e.italic.checked().into()),
        ("align", e.align.value().into()),
        (
            "lineSpacing",
            50f64.max(pf_or(&e.line.value(), num(&x.defaults, "lineSpacing"))).into(),
        ),
        ("letterSpacing", pf_or(&e.letter.value(), 0.0).into()),
        ("widthMm", 0f64.max(pf_or(&e.width.value(), 0.0)).into()),
    ])
}

async fn update(x: X) {
    let p = read(&x);
    let my = x.run.get() + 1;
    x.run.set(my);
    let mut res = obj(&[("traced", empty()), ("missing", false.into())]);
    let pr = x.h.call("traceTextWithFont", &[p.clone()]);
    // Schrift nicht lesbar -> leere Vorschau
    if let Ok(r) = JsFuture::from(Promise::resolve(&pr)).await {
        res = r;
    }
    if my != x.run.get() {
        return; // inzwischen neuere Eingabe
    }
    let text: JsString = get(&p, "text").dyn_into().unwrap_or_else(|_| JsString::from(""));
    let traced = if text.trim().length() > 0 { get(&res, "traced") } else { empty() };
    *x.traced.borrow_mut() = traced.clone();
    let missing = get(&res, "missing");
    mcall(&x.picker.borrow(), "setMissing", &[missing.clone()]);
    let els = x.els.borrow();
    let Some(e) = els.as_ref() else {
        return;
    };
    e.warn.set_hidden(!missing.is_truthy());
    e.warn.set_text_content(Some(&if missing.is_truthy() {
        x.h.tv(
            "text.fontMissing",
            &[("font", get(&p, "font")), ("fallback", x.fallback.clone().into())],
        )
    } else {
        String::new()
    }));
    draw_preview(&x.h, e.cv.clone(), traced.clone());
    let n = arr(&get(&traced, "loops")).len();
    e.info.set_text_content(Some(&if n > 0 {
        let len = |v: &str| jstr(&x.h.call("fmtLen", &[get(&traced, v), 1.into()]));
        format!(
            "{} × {} {} · {}",
            len("width"),
            len("height"),
            jstr(&x.h.call("unitName", &[])),
            x.h.tv("text.contours", &[("n", (n as f64).into())])
        )
    } else {
        x.h.t("text.empty")
    }));
}

fn later(x: &X) {
    let Some(w) = web_sys::window() else {
        return;
    };
    w.clear_timeout_with_handle(x.timer.get());
    let x2 = x.clone();
    let cb = Closure::once_into_js(move || spawn_local(update(x2)));
    if let Ok(id) = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 120) {
        x.timer.set(id);
    }
}

fn draw_preview(h: &Host, cv: HtmlCanvasElement, t: JsValue) {
    let (h2, cv2, t2) = (h.clone(), cv.clone(), t.clone());
    let again = Closure::once_into_js(move || draw_preview(&h2, cv2, t2));
    let sm = h.call("smallStart", &[cv.clone().into(), 1.0.into(), again]);
    let ctx: CanvasRenderingContext2d = get(&sm, "ctx").unchecked_into();
    paint(&ctx, cv.width() as f64, cv.height() as f64, &t);
    mcall(&sm, "end", &[]);
}

fn paint(ctx: &CanvasRenderingContext2d, w: f64, h: f64, t: &JsValue) {
    ctx.set_fill_style_str("#121216");
    ctx.fill_rect(0.0, 0.0, w, h);
    let loops = arr(&get(t, "loops"));
    if loops.is_empty() {
        return;
    }
    let pad = 14.0;
    let (tw, th) = (num(t, "width"), num(t, "height"));
    let s = ((w - pad * 2.0) / tw.max(1e-6)).min((h - pad * 2.0) / th.max(1e-6));
    let (ox, oy) = ((w - tw * s) / 2.0, (h + th * s) / 2.0);
    let closed = get(t, "closed");
    ctx.begin_path();
    for (k, l) in loops.iter().enumerate() {
        for (i, q) in arr(l).iter().enumerate() {
            let (px, py) = (ox + num(q, "x") * s, oy - num(q, "y") * s);
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        // t.closed?.[k] ?? true
        let c = if closed.is_null() || closed.is_undefined() {
            JsValue::UNDEFINED
        } else {
            Reflect::get(&closed, &(k as u32).into()).unwrap_or_default()
        };
        if c.is_null() || c.is_undefined() || c.is_truthy() {
            ctx.close_path();
        }
    }
    ctx.set_fill_style_str("rgba(0, 255, 204, 0.12)");
    if !closed.is_truthy() {
        ctx.fill_with_canvas_winding_rule(CanvasWindingRule::Evenodd); // Einzellinien nicht füllen
    }
    ctx.set_stroke_style_str("#00ffcc");
    ctx.set_line_width(1.2);
    ctx.stroke();
}

fn close() {
    dlg::close();
}

/// Text-Fenster. host: { t, initial, onOk(p, traced), fontPicker(el, font, onChange), traceTextWithFont, smallStart,
/// fmtLen, unitName, FALLBACK_FONT, TEXT_DEFAULTS }
#[wasm_bindgen]
pub fn text_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let init = get(&h.0, "initial");
    let x: X = Rc::new(Txt {
        h: h.clone(),
        els: RefCell::new(None),
        picker: RefCell::new(JsValue::UNDEFINED),
        traced: RefCell::new(empty()),
        run: Cell::new(0),
        timer: Cell::new(0),
        defaults: get(&h.0, "TEXT_DEFAULTS"),
        fallback: jstr(&get(&h.0, "FALLBACK_FONT")),
    });
    let xv = StoredValue::new_local(x.clone());
    let text = jstr(&get(&init, "text"));
    let align = get(&init, "align").as_string();
    let is_align = move |a: &str| align.as_deref() == Some(a);
    let ok = move || {
        xv.with_value(|x| {
            let x = x.clone();
            spawn_local(async move {
                if let Some(w) = web_sys::window() {
                    w.clear_timeout_with_handle(x.timer.get());
                }
                update(x.clone()).await;
                let p = read(&x);
                close();
                let traced = x.traced.borrow().clone();
                x.h.call("onOk", &[p, traced]);
            })
        })
    };
    let ch = move |_| xv.with_value(later);
    let font0 = get(&init, "font");
    let width0 = jstr(&JsValue::from(Some(num(&init, "widthMm")).filter(|v| v.is_finite()).unwrap_or(0.0)));
    dlg::open(move || {
        let t = |k: &str| h.t(k);
        view! {
            <div id="text-dialog-overlay"
                on:mousedown=move |e| { if e.target() == e.current_target() { close(); } }
                on:keydown=move |e| {
                    e.stop_propagation(); // Tastenkürzel des Editors nicht auslösen
                    if e.key() == "Escape" { close(); }
                    if e.key() == "Enter" && (e.ctrl_key() || e.meta_key()) {
                        if let Some(b) = el::<HtmlElement>("txt-ok") { b.click(); }
                    }
                }>
                <div class="txt-dlg">
                    <h3>{format!("🔤 {}", t("text.title"))}</h3>
                    <textarea id="txt-text" rows="3" placeholder=t("text.placeholder") on:input=ch on:change=ch>{text}</textarea>
                    <div class="txt-grid">
                        <label>{t("text.font")}<div id="txt-font"></div></label>
                        <label>{t("text.height")}
                            <input id="txt-height" type="number" min="0.5" step="0.5" value=jstr(&get(&init, "heightMm")) on:input=ch on:change=ch/></label>
                        <label>{t("text.lineSpacing")}
                            <input id="txt-line" type="number" min="50" step="5" value=jstr(&get(&init, "lineSpacing")) on:input=ch on:change=ch/></label>
                        <label>{t("text.letterSpacing")}
                            <input id="txt-letter" type="number" step="0.1" value=jstr(&get(&init, "letterSpacing")) on:input=ch on:change=ch/></label>
                        <label data-tip=t("text.widthTip")>{t("text.width")}
                            <input id="txt-width" type="number" min="0" step="5" value=width0 on:input=ch on:change=ch/></label>
                    </div>
                    <div class="txt-row">
                        <label class="txt-check"><input id="txt-bold" type="checkbox" checked=get(&init, "bold").is_truthy() on:input=ch on:change=ch/>" "<b>{t("text.bold")}</b></label>
                        <label class="txt-check"><input id="txt-italic" type="checkbox" checked=get(&init, "italic").is_truthy() on:input=ch on:change=ch/>" "<i>{t("text.italic")}</i></label>
                        <span style="flex:1"></span>
                        <select id="txt-align" on:input=ch on:change=ch>
                            <option value="left" selected=is_align("left")>{t("text.alignLeft")}</option>
                            <option value="center" selected=is_align("center")>{t("text.alignCenter")}</option>
                            <option value="right" selected=is_align("right")>{t("text.alignRight")}</option>
                        </select>
                    </div>
                    <canvas id="txt-preview" width="520" height="150"></canvas>
                    <div id="txt-warn" class="txt-warn" hidden></div>
                    <div id="txt-info" class="txt-info"></div>
                    <div class="txt-row">
                        <button id="txt-cancel" class="txt-btn-cancel" on:click=move |_| close()>{t("dlg.cancel")}</button>
                        <button id="txt-ok" class="txt-btn-ok" on:click=move |_| ok()>{format!("✔ {}", t("dlg.insert"))}</button>
                    </div>
                </div>
                <style>{CSS}</style>
            </div>
        }
    })?;

    let els = (|| {
        Some(Els {
            text: el("txt-text")?,
            height: el("txt-height")?,
            line: el("txt-line")?,
            letter: el("txt-letter")?,
            width: el("txt-width")?,
            bold: el("txt-bold")?,
            italic: el("txt-italic")?,
            align: el("txt-align")?,
            cv: el("txt-preview")?,
            warn: el("txt-warn")?,
            info: el("txt-info")?,
        })
    })();
    *x.els.borrow_mut() = els;
    // Schriftauswahl (fontpick.rs über das Fenster); jede Änderung rechnet die Vorschau neu
    if let (Some(fe), Ok(fp)) = (el::<HtmlElement>("txt-font"), get(&x.h.0, "fontPicker").dyn_into::<Function>()) {
        let x2 = x.clone();
        let cb = Closure::<dyn FnMut(JsValue)>::new(move |_f: JsValue| later(&x2)).into_js_value();
        if let Ok(p) = fp.call3(&JsValue::NULL, &fe.into(), &font0, &cb) {
            *x.picker.borrow_mut() = p;
        }
    }
    spawn_local(update(x.clone()));
    let focus = Closure::once_into_js(move || {
        if let Some(t) = el::<HtmlTextAreaElement>("txt-text") {
            let _ = t.focus();
            t.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(focus.unchecked_ref(), 0);
    }
    Ok(())
}
