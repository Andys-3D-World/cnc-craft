//! QR-CODE / STRICHCODE ALS RUST-FENSTER (Extras → QR-Code, Doppelklick auf einen Code) – vorher das Fenster in
//! src/editor/qrTool.ts (gleiche Kennungen, Klassen, Vorschau, gemerkte Werte).
//! Hier: Werte prüfen (auch aus fremden Projektdateien), Felder, Vorschau-Bild, Hinweise und am Ende den Code in die
//! Zeichnung (ein bearbeiteter Code ersetzt den alten an seiner Stelle, mit Ebene und Werkzeug). Den Code selbst rechnet
//! Rust (barcode.rs, qrencode.rs) über dialogCalc; die Formen baut codeShapes im Fenster. Der Text kommt nur als Wert
//! ins Textfeld und als Text in die Hinweise. Nichts geht an die Maschine.
use crate::dlg;
use crate::fixw::{arr, fixed, get, js_str, mcall, num, obj, same_value_zero, saved, store, Host};
use js_sys::{Array, JsString, Object, Reflect};
use leptos::html::{Input, Select, Textarea};
use leptos::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEY: &str = "cnc_craft_qr";
const DEF_TEXT: &str = "https://github.com/Andys-3D-World/cnc-craft";
const KINDS: [&str; 3] = ["qr", "code128", "ean13"];
const ECCS: [&str; 4] = ["L", "M", "Q", "H"];

#[derive(Clone)]
struct Qr {
    text: String,
    size: f64,
    ecc: String,
    kind: String,
    height: f64,
}
impl Qr {
    fn def() -> Qr {
        Qr {
            text: DEF_TEXT.into(),
            size: 30.0,
            ecc: "M".into(),
            kind: "qr".into(),
            height: 15.0,
        }
    }
    fn js(&self) -> JsValue {
        obj(&[
            ("text", self.text.clone().into()),
            ("size", self.size.into()),
            ("ecc", self.ecc.clone().into()),
            ("kind", self.kind.clone().into()),
            ("height", self.height.into()),
        ])
    }
}

/// Werte können aus einer fremden Projektdatei stammen: nur passende Arten übernehmen (matchDefaults), Text höchstens
/// 4000 Zeichen, unbekannte Fehlerkorrektur → M, unbekannte Art → QR
fn clean(raw: &JsValue) -> Qr {
    let mut o = Qr::def();
    if raw.is_truthy() && raw.is_object() {
        let n = |k: &str| get(raw, k).as_f64().filter(|v| v.is_finite());
        let s = |k: &str| {
            let v = get(raw, k);
            v.is_string().then(|| String::from(JsString::from(v).slice(0, 4000)))
        };
        if let Some(v) = s("text") {
            o.text = v;
        }
        if let Some(v) = n("size") {
            o.size = v;
        }
        if let Some(v) = s("ecc") {
            o.ecc = v;
        }
        if let Some(v) = s("kind") {
            o.kind = v;
        }
        if let Some(v) = n("height") {
            o.height = v;
        }
    }
    if !ECCS.contains(&o.ecc.as_str()) {
        o.ecc = "M".into();
    }
    if !KINDS.contains(&o.kind.as_str()) {
        o.kind = "qr".into();
    }
    o
}

/// `x === y`
fn strict_eq(a: &JsValue, b: &JsValue) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y,
        _ => Object::is(a, b),
    }
}

/// `max(lo, parseFloat(s) || d)`
fn pf(s: &str, d: f64, lo: f64) -> f64 {
    let v = js_sys::parse_float(s);
    (if v == 0.0 || v.is_nan() { d } else { v }).max(lo)
}

/// Extras → QR-Code. host: { t, log, done, app, icon, groupBounds, dialogCalc, rustOnly, codeShapes, mm }; edit = Form
/// eines vorhandenen Codes (Doppelklick) oder undefined
#[wasm_bindgen]
pub fn qr_open(host: JsValue, edit: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let st = h.call("app", &[]);
    let editing = edit.is_truthy();
    let members: Vec<JsValue> = if editing {
        let gid = get(&edit, "groupId");
        arr(&get(&st, "shapes"))
            .into_iter()
            .filter(|s| {
                let g = get(s, "groupId");
                g.is_truthy() && strict_eq(&g, &gid) && get(s, "qrData").is_truthy()
            })
            .collect()
    } else {
        vec![]
    };
    let qd = get(&edit, "qrData");
    let init = if editing && qd.is_truthy() {
        clean(&qd)
    } else {
        saved(KEY).map(|s| clean(&s)).unwrap_or_else(Qr::def)
    };

    let text_in = NodeRef::<Textarea>::new();
    let (kind_in, ecc_in) = (NodeRef::<Select>::new(), NodeRef::<Select>::new());
    let (size_in, height_in) = (NodeRef::<Input>::new(), NodeRef::<Input>::new());
    let (bar, set_bar) = signal(init.kind != "qr");
    let (vb, set_vb) = signal("0 0 10 10".to_string());
    let (svg, set_svg) = signal(String::new());
    let (info, set_info) = signal(String::new());
    let (warn, set_warn) = signal(String::new());
    let (off, set_off) = signal(false);
    let open = Rc::new(Cell::new(true));

    let read = move || -> Qr {
        let sv = |r: NodeRef<Select>| r.get_untracked().map(|e| e.value()).unwrap_or_default();
        let iv = |r: NodeRef<Input>| r.get_untracked().map(|e| e.value()).unwrap_or_default();
        Qr {
            text: text_in.get_untracked().map(|e| e.value()).unwrap_or_default(),
            size: pf(&iv(size_in), 30.0, 5.0),
            ecc: sv(ecc_in),
            kind: sv(kind_in),
            height: pf(&iv(height_in), 15.0, 3.0),
        }
    };
    let h2 = h.clone();
    let open2 = open.clone();
    // Ergebnis zeigen: code = Striche { width, bars:[{x,w}], text } oder QR { size, version, outlines } oder null
    let show_result = move |code: JsValue, d: JsValue| {
        if !open2.get() {
            return;
        }
        let kind = get(&d, "kind").as_string().unwrap_or_default();
        let ok = code.is_truthy();
        set_off.set(!ok);
        let (size, height) = (num(&d, "size"), num(&d, "height"));
        let has_text = get(&d, "text").is_truthy();
        if kind != "qr" {
            let w = num(&code, "width");
            let hh = if ok { (height / size) * w } else { 0.0 };
            set_vb.set(if ok {
                format!("-10 -10 {} {}", js_str(w + 20.0), js_str(hh + 20.0))
            } else {
                "0 0 10 10".into()
            });
            set_svg.set(if ok {
                let d: String = arr(&get(&code, "bars"))
                    .iter()
                    .map(|k| {
                        let (x, kw) = (num(k, "x"), num(k, "w"));
                        format!("M{},0h{}v{}h{}z", js_str(x), js_str(kw), fixed(hh, 2), js_str(-kw))
                    })
                    .collect();
                format!("<path d=\"{d}\" fill=\"#000\"/>")
            } else {
                String::new()
            });
            let mm = if ok { size / w } else { 0.0 };
            set_info.set(if ok {
                h2.tv("qr.barInfo", &[("text", get(&code, "text")), ("mm", fixed(mm, 2).into())])
            } else if has_text {
                h2.t(if kind == "ean13" { "qr.eanBad" } else { "qr.c128Bad" })
            } else {
                String::new()
            });
            set_warn.set(if ok && mm < 0.25 { h2.t("qr.barSmall") } else { String::new() });
            return;
        }
        if !ok {
            set_svg.set(String::new());
            set_info.set(if has_text { h2.t("qr.tooLong") } else { String::new() });
            set_warn.set(String::new());
            return;
        }
        let n = num(&code, "size");
        set_vb.set(format!("-4 -4 {} {}", js_str(n + 8.0), js_str(n + 8.0)));
        let path: String = arr(&get(&code, "outlines"))
            .iter()
            .map(|l| {
                let mut s: String = arr(l)
                    .iter()
                    .enumerate()
                    .map(|(i, q)| format!("{}{},{}", if i > 0 { "L" } else { "M" }, js_str(num(q, "x")), js_str(num(q, "y"))))
                    .collect();
                s.push('Z');
                s
            })
            .collect();
        set_svg.set(format!("<path d=\"{path}\" fill=\"#000\" fill-rule=\"evenodd\"/>"));
        let mm = size / n;
        set_info.set(h2.tv(
            "qr.info",
            &[("v", get(&code, "version")), ("n", get(&code, "size")), ("mm", fixed(mm, 2).into())],
        ));
        set_warn.set(if mm < 0.5 { h2.t("qr.small") } else { String::new() });
    };
    let show_result = Rc::new(show_result);

    // den Code rechnet nur Rust (barcode.rs, qrencode.rs – WebAssembly)
    let is_bars = |d: &JsValue| matches!(get(d, "kind").as_string().as_deref(), Some("code128" | "ean13"));
    let cmd = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |d: JsValue| (if is_bars(&d) { "barcode_parts" } else { "qr_parts" }).into());
    let args = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |d: JsValue| {
        if is_bars(&d) {
            obj(&[("op", "bars".into()), ("kind", get(&d, "kind")), ("text", get(&d, "text"))])
        } else {
            obj(&[("op", "encode".into()), ("text", get(&d, "text")), ("ecc", get(&d, "ecc"))])
        }
    });
    let sr = show_result.clone();
    let showf = Closure::<dyn Fn(JsValue, JsValue)>::new(move |c: JsValue, d: JsValue| sr(get(&c, "code"), d));
    let usef = Closure::<dyn Fn(JsValue) -> bool>::new(|r: JsValue| r.is_object() && Reflect::has(&r, &"code".into()).unwrap_or(false));
    let calc = h.call(
        "dialogCalc",
        &[
            cmd.into_js_value(),
            args.into_js_value(),
            h.call("rustOnly", &["qr_parts".into()]),
            showf.into_js_value(),
            obj(&[("usable", usef.into_js_value())]),
        ],
    );
    let calc = StoredValue::new_local(calc);

    let sr = show_result.clone();
    let preview = move || {
        let d = read();
        let b = d.kind != "qr";
        set_bar.set(b);
        // ohne Text kein QR-Code (die Vorschau zeigt nichts)
        if !b && d.text.is_empty() {
            calc.with_value(|c| mcall(c, "drop", &[]));
            sr(JsValue::NULL, d.js());
            return;
        }
        calc.with_value(|c| mcall(c, "request", &[d.js()]));
    };
    let preview = StoredValue::new_local(Rc::new(preview) as Rc<dyn Fn()>);
    let open3 = open.clone();
    let close = move || {
        open3.set(false);
        calc.with_value(|c| mcall(c, "close", &[]));
        dlg::close();
    };
    let close = StoredValue::new_local(Rc::new(close) as Rc<dyn Fn()>);

    let inserting = Rc::new(Cell::new(false));
    let (h4, open4) = (h.clone(), open.clone());
    let members = Rc::new(members);
    let ok = move || {
        if inserting.get() {
            return;
        }
        preview.with_value(|p| p());
        inserting.set(true);
        let settle = calc.with_value(|c| mcall(c, "settle", &[]));
        let (ins, open5, h, members) = (inserting.clone(), open4.clone(), h4.clone(), members.clone());
        spawn_local(async move {
            let got = JsFuture::from(js_sys::Promise::resolve(&settle)).await.unwrap_or(JsValue::NULL);
            ins.set(false);
            if !got.is_truthy() || !open5.get() {
                return;
            }
            let d = get(&got, "o");
            let kind = get(&d, "kind").as_string().unwrap_or_default();
            if kind == "qr" && !get(&d, "text").is_truthy() {
                return;
            }
            let ms: Array = members.iter().cloned().collect();
            let b = if members.is_empty() {
                JsValue::NULL
            } else {
                h.call("groupBounds", &[ms.into()])
            };
            let has_b = b.is_truthy();
            // Ebene/Werkzeug des alten Codes behalten
            let extra = Object::new();
            if let Some(m0) = members.first() {
                for k in ["laserLayerId", "toolId", "plasmaCutId", "millingDepth"] {
                    let v = get(m0, k);
                    if !v.is_undefined() {
                        let _ = Reflect::set(&extra, &k.into(), &v);
                    }
                }
                let _ = Reflect::set(&extra, &"groupId".into(), &get(m0, "groupId"));
            }
            let mm = num(&h.0, "mm");
            let (x0, y0) = if has_b {
                (num(&b, "minX"), num(&b, "minY"))
            } else {
                (10.0 * mm, 10.0 * mm)
            };
            let made = h.call(
                "codeShapes",
                &[d.clone(), get(&get(&got, "r"), "code"), x0.into(), y0.into(), extra.into()],
            );
            if !made.is_truthy() {
                return;
            }
            store(KEY, &d);
            close.with_value(|c| c());
            let st = h.call("app", &[]);
            let mut shapes = arr(&get(&st, "shapes"));
            if !members.is_empty() {
                let ids: Vec<JsValue> = members.iter().map(|m| get(m, "id")).collect();
                shapes.retain(|s| {
                    let id = get(s, "id");
                    !ids.iter().any(|i| same_value_zero(i, &id))
                });
            }
            let made = arr(&made);
            let all: Array = shapes.into_iter().chain(made.iter().cloned()).collect();
            let _ = Reflect::set(&st, &"shapes".into(), &all);
            let sel: Array = made.iter().map(|s| get(s, "id")).collect();
            let _ = Reflect::set(&st, &"selectedShapeIds".into(), &sel);
            h.log(&h.tv(
                if kind == "qr" { "qr.done" } else { "qr.barDone" },
                &[("n", (made.len() as f64).into())],
            ));
            h.call("done", &[]);
        });
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);

    let hv = h.clone();
    let init2 = init.clone();
    dlg::open(move || {
        let h = hv;
        let head = format!(
            "{}{}",
            h.call("icon", &["qrCode".into(), 20.into()]).as_string().unwrap_or_default(),
            h.t("qr.title")
        );
        let kinds = KINDS.map(|k| view! { <option value=k>{h.t(&format!("qr.kind.{k}"))}</option> });
        let eccs = ECCS.map(|e| view! { <option value=e>{h.t(&format!("qr.ecc.{e}"))}</option> });
        let (h_size, h_width, h_hint, h_bar_hint) = (h.t("qr.size"), h.t("qr.width"), h.t("qr.hint"), h.t("qr.barHint"));
        let (desc, l_kind, l_height, l_ecc, cancel, apply) = (
            h.t("qr.desc"),
            h.t("qr.kind"),
            h.t("qr.height"),
            h.t("qr.ecc"),
            h.t("dlg.cancel"),
            h.t(if editing { "tool.save" } else { "dlg.insert" }),
        );
        let pv = move |_| preview.with_value(|p| p());
        view! {
            <div id="qr-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { close.with_value(|c| c()); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close.with_value(|c| c()); } }>
                <div class="dlg-box" role="dialog" style="width:520px;">
                    <h3 inner_html=head></h3>
                    <div class="dlg-hint">{desc}</div>
                    <textarea id="qr-text" rows="3" style="width:100%;box-sizing:border-box;" node_ref=text_in on:input=pv></textarea>
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="dlg-row"><span>{l_kind}</span>
                                <select id="qr-kind" style="width:auto;max-width:150px;" node_ref=kind_in on:input=pv>{kinds}</select></label>
                            <label class="dlg-row" id="qr-height-row" style:display=move || if bar.get() { "" } else { "none" }><span>{l_height}</span>
                                <span class="dlg-num"><input id="qr-height" type="number" min="3" step="1" value=js_str(init2.height)
                                    node_ref=height_in on:input=pv/><em>"mm"</em></span></label>
                            <label class="dlg-row"><span id="qr-size-label">{move || if bar.get() { h_width.clone() } else { h_size.clone() }}</span>
                                <span class="dlg-num"><input id="qr-size" type="number" min="5" step="1" value=js_str(init2.size)
                                    node_ref=size_in on:input=pv/><em>"mm"</em></span></label>
                            <label class="dlg-row" id="qr-ecc-row" style:display=move || if bar.get() { "none" } else { "" }><span>{l_ecc}</span>
                                <select id="qr-ecc" style="width:auto;max-width:150px;" node_ref=ecc_in on:input=pv>{eccs}</select></label>
                            <div id="qr-info" class="dlg-hint">{move || info.get()}</div>
                            <div id="qr-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || warn.get()}</div>
                        </div>
                        <div class="box-prev"><svg id="qr-svg" viewBox=move || vb.get() style="background:#fff;" inner_html=move || svg.get()></svg></div>
                    </div>
                    <div class="dlg-hint" id="qr-hint">{move || if bar.get() { h_bar_hint.clone() } else { h_hint.clone() }}</div>
                    <div class="dlg-buttons">
                        <button id="qr-cancel" class="btn-secondary" on:click=move |_| close.with_value(|c| c())>{cancel}</button>
                        <button id="qr-ok" class="btn-primary" prop:disabled=move || off.get() on:click=move |_| ok.with_value(|f| f())>"✔ "{apply}</button>
                    </div>
                </div>
            </div>
        }
    })?;
    // Werte per value (fremder Text nie als HTML), dann die erste Vorschau
    if let Some(e) = text_in.get_untracked() {
        e.set_value(&init.text);
    }
    if let Some(e) = ecc_in.get_untracked() {
        e.set_value(&init.ecc);
    }
    if let Some(e) = kind_in.get_untracked() {
        e.set_value(&init.kind);
    }
    preview.with_value(|p| p());
    let cb = Closure::once_into_js(move || {
        if let Some(e) = text_in.get_untracked() {
            let _ = e.focus();
            e.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
    crate::gendlgw::gen_dialog_polish(h.0.clone(), if editing { "edit" } else { "new" }.into());
    Ok(())
}
