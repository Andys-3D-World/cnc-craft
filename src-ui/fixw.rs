//! DOGBONES, MATERIALSTÄRKE UND INLAY ALS RUST-FENSTER (Bearbeiten → Dogbones / Materialstärke, Fräse → Inlay) – vorher
//! die Fenster in src/editor/dogbone.ts, src/editor/thickness.ts und src/editor/inlay.ts (gleiche Kennungen, Klassen, Vorschau, gemerkte Werte).
//! Hier: welche Formen in Frage kommen, Felder, Werte merken, das Vorschau-Bild, Hinweise und am Ende die geänderten
//! Formen in die Zeichnung. Gerechnet wird in Rust (editops.rs: dogbone_check, thickness_check) über dialogCalc des
//! Fensters; das Fenster gibt nur seine Werkzeuge (Zeichnung, Auswahl, Formen in Linien, Werkzeug einer Form).
//! Werkzeugnamen nur maskiert. Nichts geht an die Maschine.
use crate::dlg;
use js_sys::{Array, Function, Object, Reflect, JSON};
use leptos::html::{Input, Select};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

// ------------------------------------------------------------------ Helfer

pub(crate) fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
pub(crate) fn num(o: &JsValue, k: &str) -> f64 {
    get(o, k).as_f64().unwrap_or(f64::NAN)
}
pub(crate) fn arr(v: &JsValue) -> Vec<JsValue> {
    if Array::is_array(v) {
        Array::from(v).iter().collect()
    } else {
        vec![]
    }
}
pub(crate) fn obj(kv: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in kv {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}
/// `x.toFixed(d)`
pub(crate) fn fixed(v: f64, d: u8) -> String {
    js_sys::Number::from(v).to_fixed(d).map(String::from).unwrap_or_default()
}
/// `String(v)`
pub(crate) fn js_str(v: f64) -> String {
    js_sys::Number::from(v).to_string_with_radix(10).map(String::from).unwrap_or_default()
}
/// Math.max (NaN bleibt NaN)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(crate) fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}
/// `JSON.parse(localStorage.getItem(key) || "{}")` – None bei Fehlern
pub(crate) fn saved(key: &str) -> Option<JsValue> {
    let s = storage()?
        .get_item(key)
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "{}".into());
    let v = JSON::parse(&s).ok()?;
    if v.is_null() || v.is_undefined() {
        return None; // s[k] würde dort werfen
    }
    Some(v)
}
/// `Number(s[k])`, wenn endlich und ≥ 0
#[allow(deprecated)]
fn saved_num(s: &JsValue, k: &str) -> Option<f64> {
    let v = js_sys::Number::new(&get(s, k)).value_of();
    (v.is_finite() && v >= 0.0).then_some(v)
}
pub(crate) fn store(key: &str, o: &JsValue) {
    if let (Some(st), Ok(s)) = (storage(), JSON::stringify(o)) {
        let _ = st.set_item(key, &String::from(s));
    }
}

#[derive(Clone)]
pub(crate) struct Host(pub(crate) JsValue);
impl Host {
    pub(crate) fn call(&self, k: &str, args: &[JsValue]) -> JsValue {
        let Ok(f) = get(&self.0, k).dyn_into::<Function>() else {
            return JsValue::UNDEFINED;
        };
        f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
            .unwrap_or(JsValue::UNDEFINED)
    }
    pub(crate) fn t(&self, k: &str) -> String {
        self.call("t", &[k.into()]).as_string().unwrap_or_else(|| k.to_string())
    }
    pub(crate) fn tv(&self, k: &str, vars: &[(&str, JsValue)]) -> String {
        self.call("t", &[k.into(), obj(vars)]).as_string().unwrap_or_else(|| k.to_string())
    }
    pub(crate) fn log(&self, s: &str) {
        self.call("log", &[s.into()]);
    }
}

/// Formen, die in Frage kommen: Auswahl (sonst alle) ohne Bilder; None = keine geschlossene Kontur dabei
fn source(h: &Host) -> Option<(Vec<JsValue>, bool)> {
    let st = h.call("app", &[]);
    let sel = arr(&h.call("selectedShapes", &[]));
    let from = if sel.is_empty() { arr(&get(&st, "shapes")) } else { sel.clone() };
    let src: Vec<JsValue> = from
        .into_iter()
        .filter(|s| get(s, "type").as_string().as_deref() != Some("image"))
        .collect();
    let closed = |s: &JsValue| {
        let ty = get(s, "type").as_string().unwrap_or_default();
        (ty == "polyline" && get(s, "closed").is_truthy()) || ty == "rect"
    };
    src.iter().any(closed).then_some((src, !sel.is_empty()))
}

/// Vorschau wie previewSvg in den alten Fenstern: Umrisse grau, Markierungen farbig (marks: fertiger SVG-Text je Mark)
fn preview_svg(
    h: &Host,
    shapes: &JsValue,
    marks: impl Fn(&dyn Fn(&[JsValue], bool) -> String, f64) -> String,
    marks_first: bool,
) -> String {
    let b = h.call("groupBounds", &[shapes.clone()]);
    if b.is_null() || b.is_undefined() {
        return String::new();
    }
    let (min_x, max_x, min_y, max_y) = (num(&b, "minX"), num(&b, "maxX"), num(&b, "minY"), num(&b, "maxY"));
    let big = jmax(max_x - min_x, max_y - min_y);
    let pad = big * 0.04 + 1.0;
    let d = move |pts: &[JsValue], close: bool| -> String {
        let mut s = String::new();
        for (i, p) in pts.iter().enumerate() {
            s.push_str(if i > 0 { "L" } else { "M" });
            s.push_str(&fixed(num(p, "x") - min_x + pad, 2));
            s.push(',');
            s.push_str(&fixed(max_y - num(p, "y") + pad, 2));
        }
        if close {
            s.push('Z');
        }
        s
    };
    let sw = big / 300.0;
    let mut outl = String::new();
    for s in arr(shapes) {
        for p in arr(&h.call("shapeToPaths", &[s])) {
            let pts = arr(&get(&p, "pts"));
            if pts.len() >= 2 {
                outl.push_str(&d(&pts, get(&p, "closed").is_truthy()));
            }
        }
    }
    let m = marks(&d, sw);
    let path = format!(
        "<path d=\"{outl}\" fill=\"none\" stroke=\"#cfd3dc\" stroke-width=\"{}\"/>",
        fixed(sw, 2)
    );
    // style setzte das alte Fenster gleich danach auf das svg
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:230px;\">\n    {}</svg>",
        fixed(max_x - min_x + 2.0 * pad, 2),
        fixed(max_y - min_y + 2.0 * pad, 2),
        if marks_first { m + &path } else { path + &m }
    )
}

/// Antwort taugt: neue Punkte und Markierungen ohne null (Felder der Formen aus der Zeichnung dürfen null sein)
fn usable(h: &Host, result: &JsValue) -> bool {
    let has_null = |v: JsValue| h.call("hasNull", &[v]).is_truthy();
    !has_null(get(result, "marks"))
        && arr(&get(result, "shapes")).into_iter().all(|s| {
            let p = get(&s, "points");
            !Array::is_array(&p) || !has_null(p)
        })
}

/// geänderte Formen (gleiche IDs) in die Zeichnung und auswählen
fn apply_shapes(h: &Host, shapes: &JsValue) {
    let st = h.call("app", &[]);
    let list = arr(shapes);
    let id = |s: &JsValue| get(s, "id");
    // wie new Map(id → Form): Schlüssel aus Text oder Zahl der id
    let key = |v: &JsValue| {
        v.as_string()
            .map(|s| format!("s{s}"))
            .or_else(|| v.as_f64().map(|n| format!("n{}", if n == 0.0 { 0.0 } else { n })))
    };
    let by_id: std::collections::HashMap<String, JsValue> = list.iter().filter_map(|n| key(&id(n)).map(|k| (k, n.clone()))).collect();
    let now: Array = arr(&get(&st, "shapes"))
        .into_iter()
        .map(|s| key(&id(&s)).and_then(|k| by_id.get(&k).cloned()).unwrap_or(s))
        .collect();
    let _ = Reflect::set(&st, &"shapes".into(), &now);
    let ids: Array = list.iter().map(id).collect();
    let _ = Reflect::set(&st, &"selectedShapeIds".into(), &ids);
}

/// dialogCalc des Fensters mit unseren Rückrufen
fn make_calc(
    h: &Host,
    cmd: &str,
    src: &Array,
    tsf: JsValue,
    show: impl Fn(JsValue, JsValue) + 'static,
    use_of: fn(&JsValue) -> JsValue,
) -> JsValue {
    let src1 = src.clone();
    let args =
        Closure::<dyn Fn(JsValue) -> JsValue>::new(move |o: JsValue| obj(&[("src", src1.clone().into()), ("o", o), ("full", true.into())]));
    let showf = Closure::<dyn Fn(JsValue, JsValue)>::new(show);
    let h2 = h.clone();
    let usef = Closure::<dyn Fn(JsValue) -> bool>::new(move |r: JsValue| usable(&h2, &use_of(&r)));
    h.call(
        "dialogCalc",
        &[
            cmd.into(),
            args.into_js_value(),
            tsf,
            showf.into_js_value(),
            obj(&[("usable", usef.into_js_value())]),
        ],
    )
}
pub(crate) fn mcall(o: &JsValue, k: &str, args: &[JsValue]) -> JsValue {
    match get(o, k).dyn_into::<Function>() {
        Ok(f) => f.apply(o, &args.iter().collect::<Array>()).unwrap_or(JsValue::UNDEFINED),
        Err(_) => JsValue::UNDEFINED,
    }
}

fn select_later(input: NodeRef<Input>) {
    let cb = Closure::once_into_js(move || {
        if let Some(el) = input.get_untracked() {
            el.select();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
}
fn val(r: NodeRef<Input>) -> String {
    r.get_untracked().map(|e| e.value()).unwrap_or_default()
}
/// parseFloat(feld); endlich und ≥ 0, sonst d
fn field(r: NodeRef<Input>, d: f64) -> f64 {
    let v = js_sys::parse_float(&val(r));
    if v.is_finite() && v >= 0.0 {
        v
    } else {
        d
    }
}

// ------------------------------------------------------------------ Dogbones

const BONE_KEY: &str = "cnc_craft_dogbone";

/// Bearbeiten → Dogbones. host: { t, log, done, app, selectedShapes, toolForShape, shapeToPaths, groupBounds, hasNull,
/// dialogCalc, addDogbones }
#[wasm_bindgen]
pub fn dogbone_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let Some((src, sel)) = source(&h) else {
        h.log(&h.t("bone.none"));
        return Ok(());
    };
    // gemerkte Werte
    let (mut kind, mut tside, mut extra, mut max_angle, mut min_edge) = ("dogbone".to_string(), "long".to_string(), 0.05, 100.0, 0.5);
    if let Some(s) = saved(BONE_KEY) {
        extra = saved_num(&s, "extra").unwrap_or(extra);
        max_angle = saved_num(&s, "maxAngle").unwrap_or(max_angle);
        min_edge = saved_num(&s, "minEdge").unwrap_or(min_edge);
        if let Some(k) = get(&s, "kind").as_string().filter(|k| k == "dogbone" || k == "tbone") {
            kind = k;
        }
        if let Some(k) = get(&s, "tside").as_string().filter(|k| k == "long" || k == "short") {
            tside = k;
        }
    }
    // Vorschlag: größter Fräser der betroffenen Formen
    let mut tool = JsValue::NULL;
    for s in &src {
        let tl = h.call("toolForShape", &[s.clone()]);
        if tl.is_truthy() && (!tool.is_truthy() || num(&tl, "diameter") > num(&tool, "diameter")) {
            tool = tl;
        }
    }
    let radius = if tool.is_truthy() && num(&tool, "diameter") > 0.0 {
        num(&tool, "diameter") / 2.0
    } else {
        1.5
    };
    let tool_hint = tool.is_truthy().then(|| {
        h.tv(
            "bone.tool",
            &[
                ("name", esc(&get(&tool, "name").as_string().unwrap_or_default()).into()),
                ("d", get(&tool, "diameter")),
            ],
        )
    });
    let desc = h.tv(
        if sel { "bone.descSel" } else { "bone.descAll" },
        &[("n", (src.len() as f64).into())],
    );
    let src: Array = src.into_iter().collect();

    let (k_sel, ts_sel) = (NodeRef::<Select>::new(), NodeRef::<Select>::new());
    let (r_in, x_in, a_in, e_in) = (
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
        NodeRef::<Input>::new(),
    );
    let (svg, set_svg) = signal(String::new());
    let (info, set_info) = signal(String::new());
    let (off, set_off) = signal(true);
    let (tbone, set_tbone) = signal(kind == "tbone");
    let open = Rc::new(Cell::new(true));
    let applying = Rc::new(Cell::new(false));

    let read = move || -> JsValue {
        let k = if k_sel.get_untracked().map(|e| e.value()).as_deref() == Some("tbone") {
            "tbone"
        } else {
            "dogbone"
        };
        let ts = if ts_sel.get_untracked().map(|e| e.value()).as_deref() == Some("short") {
            "short"
        } else {
            "long"
        };
        obj(&[
            ("kind", k.into()),
            ("tside", ts.into()),
            ("radius", field(r_in, radius).into()),
            ("extra", field(x_in, 0.05).into()),
            ("maxAngle", field(a_in, 100.0).into()),
            ("minEdge", field(e_in, 0.5).into()),
        ])
    };
    let h2 = h.clone();
    let open2 = open.clone();
    let show = move |last: JsValue, _o: JsValue| {
        if !open2.get() {
            return;
        }
        let ok = last.is_truthy();
        set_svg.set(if ok {
            let marks = arr(&get(&last, "marks"));
            preview_svg(
                &h2,
                &get(&last, "shapes"),
                |d: &dyn Fn(&[JsValue], bool) -> String, sw: f64| {
                    let mut s = String::new();
                    for m in &marks {
                        // cx/cy wie X(p)/Y(p): aus dem Pfad-Text "M<x>,<y>" eines einzelnen Punkts
                        let xy = d(&[get(m, "c")], false);
                        let (x, y) = xy[1..].split_once(',').unwrap_or(("", ""));
                        s.push_str(&format!(
                            "<circle cx=\"{x}\" cy=\"{y}\" r=\"{}\" fill=\"#ff9f1c33\" stroke=\"#ff9f1c\" stroke-width=\"{}\"/>",
                            fixed(jmax(num(m, "r") * 1.6, sw * 5.0), 2),
                            fixed(sw, 2)
                        ));
                    }
                    s
                },
                true,
            )
        } else {
            String::new()
        });
        let corners = num(&last, "corners");
        let mut t = if ok {
            if corners != 0.0 && !corners.is_nan() {
                h2.tv("bone.info", &[("n", corners.into())])
            } else {
                h2.t("bone.found0")
            }
        } else {
            String::new()
        };
        let tight = num(&last, "tight");
        if ok && tight != 0.0 && !tight.is_nan() {
            t += &format!(" {}", h2.tv("bone.tight", &[("n", tight.into())]));
        }
        set_info.set(t);
        set_off.set(!ok || corners == 0.0 || corners.is_nan());
    };
    let (h6, src6) = (h.clone(), src.clone());
    let tsf =
        Closure::<dyn Fn(JsValue) -> JsValue>::new(move |o: JsValue| h6.call("addDogbones", &[src6.clone().into(), o])).into_js_value();
    let calc = make_calc(&h, "dogbone_check", &src, tsf, show, |r| r.clone());
    let calc = StoredValue::new_local(calc);
    let preview = {
        let show_none = move || {
            set_svg.set(String::new());
            set_info.set(String::new());
            set_off.set(true);
        };
        move || {
            let o = read();
            set_tbone.set(get(&o, "kind").as_string().as_deref() == Some("tbone"));
            if num(&o, "radius") > 0.0 {
                calc.with_value(|c| mcall(c, "request", &[o]));
            } else {
                calc.with_value(|c| mcall(c, "drop", &[]));
                show_none();
            }
        }
    };
    let preview = StoredValue::new_local(Rc::new(preview) as Rc<dyn Fn()>);
    let open3 = open.clone();
    let close = move || {
        open3.set(false);
        calc.with_value(|c| mcall(c, "close", &[]));
        dlg::close();
    };
    let close = StoredValue::new_local(Rc::new(close) as Rc<dyn Fn()>);
    let h3 = StoredValue::new_local(h.clone());
    let (applying2, open4) = (applying.clone(), open.clone());
    let ok = move || {
        if applying2.get() || off.get_untracked() || !(num(&read(), "radius") > 0.0) {
            return;
        }
        preview.with_value(|p| p());
        applying2.set(true);
        let (applying3, open5) = (applying2.clone(), open4.clone());
        let settle = calc.with_value(|c| mcall(c, "settle", &[]));
        spawn_local(async move {
            let got = JsFuture::from(js_sys::Promise::resolve(&settle)).await.unwrap_or(JsValue::NULL);
            applying3.set(false);
            if !got.is_truthy() || !open5.get() {
                return;
            }
            let (last, o) = (get(&got, "r"), get(&got, "o"));
            let corners = num(&last, "corners");
            if corners == 0.0 || corners.is_nan() {
                return;
            }
            store(
                BONE_KEY,
                &obj(&[
                    ("kind", get(&o, "kind")),
                    ("tside", get(&o, "tside")),
                    ("extra", get(&o, "extra")),
                    ("maxAngle", get(&o, "maxAngle")),
                    ("minEdge", get(&o, "minEdge")),
                ]),
            );
            close.with_value(|c| c());
            h3.with_value(|h| {
                apply_shapes(h, &get(&last, "shapes"));
                let r = js_sys::parse_float(&fixed(num(&o, "radius") + num(&o, "extra"), 3));
                h.log(&h.tv("bone.done", &[("n", corners.into()), ("r", r.into())]));
                h.call("done", &[]);
            });
        });
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);
    let hv = h.clone();
    dlg::open(move || {
        let h = hv;
        let t = |k: &str| h.t(k);
        let opt = |v: &str, key: &str, cur: &str| view! { <option value=v.to_string() selected=v == cur>{h.t(key)}</option> };
        let kind_opts = (opt("dogbone", "bone.kind.dogbone", &kind), opt("tbone", "bone.kind.tbone", &kind));
        let ts_opts = (opt("long", "bone.tside.long", &tside), opt("short", "bone.tside.short", &tside));
        let numrow = |id: &'static str, key: &str, v: f64, step: &'static str, unit: &'static str, r: NodeRef<Input>| {
            view! {
                <label class="dlg-row"><span>{h.t(key)}</span><span class="dlg-num">
                    <input id=id type="number" min="0" step=step value=js_str(v) node_ref=r
                        on:input=move |_| preview.with_value(|p| p()) on:change=move |_| preview.with_value(|p| p())/><em>{unit}</em></span></label>
            }
        };
        let (row_r, row_x, row_a, row_e) = (
            numrow("bn-radius", "bone.radius", radius, "0.05", "mm", r_in),
            numrow("bn-extra", "bone.extra", extra, "0.01", "mm", x_in),
            numrow("bn-angle", "bone.maxAngle", max_angle, "1", "°", a_in),
            numrow("bn-edge", "bone.minEdge", min_edge, "0.1", "mm", e_in),
        );
        let (title, l_kind, l_tside, hint, cancel, apply) = (
            t("bone.title"),
            t("bone.kind"),
            t("bone.tside"),
            t("bone.hint"),
            t("dlg.cancel"),
            t("bone.apply"),
        );
        Effect::new(move |_| {
            preview.with_value(|p| p());
            select_later(r_in);
        });
        view! {
            <div id="bone-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { close.with_value(|c| c()); }
                    if ev.key() == "Enter" { ok.with_value(|f| f()); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close.with_value(|c| c()); } }>
                <div class="dlg-box" role="dialog" style="width:620px;">
                    <h3>"◔ "{title}</h3>
                    <div class="dlg-hint">{desc}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="dlg-row"><span>{l_kind}</span><select id="bn-kind" class="prop-input" style="width:auto;" node_ref=k_sel
                                on:input=move |_| preview.with_value(|p| p()) on:change=move |_| preview.with_value(|p| p())>{kind_opts}</select></label>
                            <div id="bn-tside-row" style:display=move || if tbone.get() { "" } else { "none" }>
                                <label class="dlg-row"><span>{l_tside}</span><select id="bn-tside" class="prop-input" style="width:auto;" node_ref=ts_sel
                                    on:input=move |_| preview.with_value(|p| p()) on:change=move |_| preview.with_value(|p| p())>{ts_opts}</select></label>
                            </div>
                            {row_r}
                            {tool_hint.map(|s| view! { <div class="dlg-hint" style="margin:0;" inner_html=s></div> })}
                            {row_x}
                            {row_a}
                            {row_e}
                        </div>
                        <div class="box-prev"><div id="bn-svg" style="flex:1;display:flex;" inner_html=move || svg.get()></div>
                            <div id="bn-info" class="dlg-hint">{move || info.get()}</div></div>
                    </div>
                    <div class="dlg-hint">{hint}</div>
                    <div class="dlg-buttons">
                        <button id="bn-cancel" class="btn-secondary" on:click=move |_| close.with_value(|c| c())>{cancel}</button>
                        <button id="bn-ok" class="btn-primary" prop:disabled=move || off.get() on:click=move |_| ok.with_value(|f| f())>"✔ "{apply}</button>
                    </div>
                </div>
            </div>
        }
    })
}

// ------------------------------------------------------------------ Materialstärke

// Materialstärke: gültig, gefundene Stellen, „nichts zu tun“
fn thick_valid(o: &JsValue) -> bool {
    num(o, "from") > 0.0 && num(o, "to") > 0.0
}
fn counts(r: &JsValue) -> (f64, f64, f64) {
    (num(r, "slots"), num(r, "tabs"), num(r, "holes"))
}
fn nothing(r: &JsValue, o: &JsValue) -> bool {
    let (s, t, hl) = counts(r);
    let total = s + t + hl;
    (total == 0.0 || total.is_nan()) && !(num(o, "kerf") > 0.0) && (num(o, "scale") - 100.0).abs() < 1e-9
}

const THICK_KEY: &str = "cnc_craft_thickness";

/// Bearbeiten → Materialstärke. host: { t, log, done, app, selectedShapes, shapeToPaths, groupBounds, hasNull, dialogCalc,
/// adjustThickness, guessThickness }
#[wasm_bindgen]
pub fn thickness_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let Some((src, sel)) = source(&h) else {
        h.log(&h.t("thick.none"));
        return Ok(());
    };
    let mut d = [3.0, 3.6, 0.25, 100.0, 0.0]; // from, to, tol, scale, kerf
    let mut on = [true, true, true]; // slots, tabs, holes
    if let Some(s) = saved(THICK_KEY) {
        for (i, k) in ["from", "to", "tol", "scale", "kerf"].iter().enumerate() {
            d[i] = saved_num(&s, k).unwrap_or(d[i]);
        }
        for (i, k) in ["slots", "tabs", "holes"].iter().enumerate() {
            if let Some(b) = get(&s, k).as_bool() {
                on[i] = b;
            }
        }
    }
    let src_arr: Array = src.iter().cloned().collect();
    let guess = h.call("guessThickness", &[src_arr.clone().into()]).as_f64();
    let desc = h.tv(
        if sel { "thick.descSel" } else { "thick.descAll" },
        &[("n", (src.len() as f64).into())],
    );

    let ins: [NodeRef<Input>; 5] = std::array::from_fn(|_| NodeRef::new());
    let chks: [NodeRef<Input>; 3] = std::array::from_fn(|_| NodeRef::new());
    let (svg, set_svg) = signal(String::new());
    let (info, set_info) = signal(String::new());
    let (off, set_off) = signal(true);
    let open = Rc::new(Cell::new(true));
    let applying = Rc::new(Cell::new(false));

    let read = move || -> JsValue {
        let c = |i: usize| chks[i].get_untracked().map(|e| e.checked()).unwrap_or(false);
        let scale = field(ins[3], 100.0);
        obj(&[
            ("from", field(ins[0], 3.0).into()),
            ("to", field(ins[1], 3.6).into()),
            ("tol", field(ins[2], 0.25).into()),
            ("scale", (if scale == 0.0 { 100.0 } else { scale }).into()),
            ("kerf", field(ins[4], 0.0).into()),
            ("slots", c(0).into()),
            ("tabs", c(1).into()),
            ("holes", c(2).into()),
        ])
    };
    let h2 = h.clone();
    let open2 = open.clone();
    let show_res = Rc::new(RefCell::new(move |last: JsValue, o: JsValue| {
        if !open2.get() {
            return;
        }
        let ok = last.is_truthy();
        set_svg.set(if ok {
            let marks = arr(&get(&last, "marks"));
            preview_svg(
                &h2,
                &get(&last, "shapes"),
                |d: &dyn Fn(&[JsValue], bool) -> String, sw: f64| {
                    marks
                        .iter()
                        .map(|mk| {
                            let col = match get(mk, "kind").as_string().as_deref() {
                                Some("slot") => "#ff9f1c",
                                Some("tab") => "#3ec6ff",
                                Some("hole") => "#ff5c8a",
                                _ => "undefined",
                            };
                            format!(
                                "<path d=\"{}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                                d(&arr(&get(mk, "pts")), false),
                                fixed(sw * 4.0, 2)
                            )
                        })
                        .collect()
                },
                false,
            )
        } else {
            String::new()
        });
        let (s, t, hl) = counts(&last);
        let total = s + t + hl;
        let mut text = if ok {
            h2.tv("thick.info", &[("s", s.into()), ("t", t.into()), ("h", hl.into())])
        } else {
            String::new()
        };
        if ok && (total == 0.0 || total.is_nan()) {
            text = h2.tv("thick.found0", &[("v", get(&o, "from"))]);
        }
        let tight = num(&last, "tight");
        if ok && tight != 0.0 && !tight.is_nan() {
            text += &format!(" {}", h2.tv("thick.tight", &[("n", tight.into())]));
        }
        set_info.set(text);
        set_off.set(!ok || nothing(&last, &o));
    }));
    let show1 = show_res.clone();
    // dialogCalc gibt { result, guess }; im Fenster wurde guess aus dem Fenster genommen
    let guess_js = guess.map(JsValue::from_f64).unwrap_or(JsValue::NULL);
    let h4 = h.clone();
    let src3 = src_arr.clone();
    let tsf = Closure::<dyn Fn(JsValue) -> JsValue>::new(move |o: JsValue| {
        obj(&[
            ("result", h4.call("adjustThickness", &[src3.clone().into(), o])),
            ("guess", guess_js.clone()),
        ])
    });
    let calc = make_calc(
        &h,
        "thickness_check",
        &src_arr,
        tsf.into_js_value(),
        move |r, o| (show1.borrow())(get(&r, "result"), o),
        |r| get(r, "result"),
    );
    let calc = StoredValue::new_local(calc);
    let show2 = show_res.clone();
    let preview = move || {
        let o = read();
        if thick_valid(&o) {
            calc.with_value(|c| mcall(c, "request", &[o]));
        } else {
            calc.with_value(|c| mcall(c, "drop", &[]));
            (show2.borrow())(JsValue::NULL, o);
        }
    };
    let preview = StoredValue::new_local(Rc::new(preview) as Rc<dyn Fn()>);
    let open3 = open.clone();
    let close = move || {
        open3.set(false);
        calc.with_value(|c| mcall(c, "close", &[]));
        dlg::close();
    };
    let close = StoredValue::new_local(Rc::new(close) as Rc<dyn Fn()>);
    let h3 = StoredValue::new_local(h.clone());
    let (applying2, open4) = (applying.clone(), open.clone());
    let ok = move || {
        if applying2.get() || off.get_untracked() || !thick_valid(&read()) {
            return;
        }
        preview.with_value(|p| p());
        applying2.set(true);
        let (applying3, open5) = (applying2.clone(), open4.clone());
        let settle = calc.with_value(|c| mcall(c, "settle", &[]));
        spawn_local(async move {
            let got = JsFuture::from(js_sys::Promise::resolve(&settle)).await.unwrap_or(JsValue::NULL);
            applying3.set(false);
            if !got.is_truthy() || !open5.get() {
                return;
            }
            let (last, o) = (get(&get(&got, "r"), "result"), get(&got, "o"));
            if nothing(&last, &o) {
                return;
            }
            store(THICK_KEY, &o);
            close.with_value(|c| c());
            h3.with_value(|h| {
                apply_shapes(h, &get(&last, "shapes"));
                let (s, t, hl) = counts(&last);
                h.log(&h.tv(
                    "thick.done",
                    &[("s", s.into()), ("t", t.into()), ("h", hl.into()), ("v", get(&o, "to"))],
                ));
                h.call("done", &[]);
            });
        });
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);
    let hv = h.clone();
    dlg::open(move || {
        let h = hv;
        let t = |k: &str| h.t(k);
        let numrow = |i: usize, id: &'static str, key: &str, step: &'static str, unit: &'static str| {
            view! {
                <label class="dlg-row"><span>{h.t(key)}</span><span class="dlg-num">
                    <input id=id type="number" min="0" step=step value=js_str(d[i]) node_ref=ins[i]
                        on:input=move |_| preview.with_value(|p| p())/><em>{unit}</em></span></label>
            }
        };
        let chk = |i: usize, id: &'static str, key: &str, color: &'static str| {
            view! {
                <label class="dlg-row" style="cursor:pointer;"><span><i style=format!("display:inline-block;width:10px;height:10px;border-radius:2px;background:{color};margin-right:6px;")></i>{h.t(key)}</span>
                    <input id=id type="checkbox" checked=on[i] style="width:auto;" node_ref=chks[i] on:input=move |_| preview.with_value(|p| p())/></label>
            }
        };
        let rows = (
            numrow(0, "th-from", "thick.from", "0.1", "mm"),
            guess.map(|g| {
                let label = h.tv("thick.guess", &[("v", g.into())]);
                view! { <button type="button" id="th-guess" class="btn-secondary btn-compact" on:click=move |_| {
                    if let Some(el) = ins[0].get_untracked() { el.set_value(&js_str(g)); }
                    preview.with_value(|p| p());
                }>{label}</button> }
            }),
            numrow(1, "th-to", "thick.to", "0.1", "mm"),
            numrow(2, "th-tol", "thick.tol", "0.05", "mm"),
            chk(0, "th-slots", "thick.slots", "#ff9f1c"),
            chk(1, "th-tabs", "thick.tabs", "#3ec6ff"),
            chk(2, "th-holes", "thick.holes", "#ff5c8a"),
            numrow(3, "th-scale", "thick.scale", "1", "%"),
            numrow(4, "th-kerf", "box.kerf", "0.01", ""),
        );
        let (title, hint, cancel, apply) = (t("thick.title"), t("thick.hint"), t("dlg.cancel"), t("thick.apply"));
        let to_in = ins[1];
        Effect::new(move |_| {
            preview.with_value(|p| p());
            select_later(to_in);
        });
        view! {
            <div id="thick-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { close.with_value(|c| c()); }
                    if ev.key() == "Enter" { ok.with_value(|f| f()); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close.with_value(|c| c()); } }>
                <div class="dlg-box" role="dialog" style="width:620px;">
                    <h3>"▥ "{title}</h3>
                    <div class="dlg-hint">{desc}</div>
                    <div class="box-grid">
                        <div class="box-fields">{rows}</div>
                        <div class="box-prev"><div id="th-svg" style="flex:1;display:flex;" inner_html=move || svg.get()></div>
                            <div id="th-info" class="dlg-hint">{move || info.get()}</div></div>
                    </div>
                    <div class="dlg-hint">{hint}</div>
                    <div class="dlg-buttons">
                        <button id="th-cancel" class="btn-secondary" on:click=move |_| close.with_value(|c| c())>{cancel}</button>
                        <button id="th-ok" class="btn-primary" prop:disabled=move || off.get() on:click=move |_| ok.with_value(|f| f())>"✔ "{apply}</button>
                    </div>
                </div>
            </div>
        }
    })
}

// ------------------------------------------------------------------ Inlay

const INLAY_KEY: &str = "cnc_craft_inlay";

/// Set.has: SameValueZero
pub(crate) fn same_value_zero(a: &JsValue, b: &JsValue) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y || (x.is_nan() && y.is_nan()),
        _ => Object::is(a, b),
    }
}
/// `Number(v) || d`
#[allow(deprecated)]
fn num_or(v: &JsValue, d: f64) -> f64 {
    let n = js_sys::Number::new(v).value_of();
    if n == 0.0 || n.is_nan() {
        d
    } else {
        n
    }
}
/// Tiefe und Leimspalt aus den Feldern: `max(0.5, parseFloat || 3)`, `max(0, parseFloat || 0)`
fn inlay_vals(depth: &str, gap: &str) -> (f64, f64) {
    let pf = |s: &str, d: f64| {
        let v = js_sys::parse_float(s);
        if v == 0.0 || v.is_nan() {
            d
        } else {
            v
        }
    };
    (pf(depth, 3.0).max(0.5), pf(gap, 0.0).max(0.0))
}
fn inlay_info(h: &Host, depth: f64, gap: f64) -> String {
    let s = (depth - gap).max(0.0);
    h.tv(
        "inlay.info",
        &[("p", fixed(depth, 1).into()), ("s", fixed(s, 1).into()), ("w", fixed(s + depth, 1).into())],
    )
}

/// Fräse → Inlay: aus der Auswahl Tasche + Stecker. host: { t, log, redraw, state, isClosedShape, cloneShape, newId,
/// ruleSure, inlayParts }. Gerechnet wird wie vorher über ruleSure (inlayParts im Fenster, Rust rechnet nach)
#[wasm_bindgen]
pub fn inlay_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let st = get(&h.0, "state");
    let ids = arr(&get(&st, "selectedShapeIds"));
    let sel: Vec<JsValue> = arr(&get(&st, "shapes"))
        .into_iter()
        .filter(|s| {
            let id = get(s, "id");
            ids.iter().any(|i| same_value_zero(i, &id))
                && h.call("isClosedShape", &[s.clone()]).is_truthy()
                && matches!(get(s, "type").as_string().as_deref(), Some("polyline" | "circle"))
        })
        .collect();
    if sel.is_empty() {
        h.log(&h.t("inlay.selectFirst"));
        return Ok(());
    }
    // gemerkte Werte: { depth: 3, gap: 0.5, ...gespeichert }, dann Number(…) || 3 bzw. || 0
    let (mut d0, mut g0) = (JsValue::from_f64(3.0), JsValue::from_f64(0.5));
    if let Some(s) = saved(INLAY_KEY) {
        for (k, slot) in [("depth", &mut d0), ("gap", &mut g0)] {
            let v = get(&s, k);
            if !v.is_undefined() {
                *slot = v;
            }
        }
    }
    let (depth0, gap0) = (js_str(num_or(&d0, 3.0)), js_str(num_or(&g0, 0.0)));
    let (dv, gv) = inlay_vals(&depth0, &gap0);
    let (info, set_info) = signal(inlay_info(&h, dv, gv));
    let (d_in, g_in) = (NodeRef::<Input>::new(), NodeRef::<Input>::new());
    let read = move || inlay_vals(&val(d_in), &val(g_in));
    let h4 = h.clone();
    let update = move || {
        let (d, g) = read();
        set_info.set(inlay_info(&h4, d, g));
    };
    let update = StoredValue::new_local(Rc::new(update) as Rc<dyn Fn()>);
    let close = StoredValue::new_local(Rc::new(dlg::close) as Rc<dyn Fn()>);
    let sel: Array = sel.into_iter().collect();
    let h5 = h.clone();
    let ok = move || {
        let (depth, gap) = read();
        let v = obj(&[("depth", depth.into()), ("gap", gap.into())]);
        store(INLAY_KEY, &v);
        close.with_value(|c| c());
        let h = &h5;
        let start = (depth - gap).max(0.0);
        // Frästiefen der Tasche und der Stecker: das Fenster rechnet (inlayParts auf Kopien), Rust rechnet nach (ruleSure)
        let new_ids: Array = sel.iter().map(|_| h.call("newId", &[])).collect();
        let call: Array = [
            JsValue::from("inlayParts"),
            h.call("cloneShape", &[sel.clone().into()]),
            v.clone(),
            new_ids.clone().into(),
        ]
        .into_iter()
        .collect();
        let (hf, self_, vf, idsf) = (h.clone(), sel.clone(), v.clone(), new_ids.clone());
        let ts = Closure::once_into_js(move || -> JsValue {
            let c = hf.call("cloneShape", &[self_.into()]);
            let q = Rc::new(RefCell::new(idsf.iter().collect::<std::collections::VecDeque<_>>()));
            let hn = hf.clone();
            let make_id = Closure::<dyn FnMut() -> JsValue>::new(move || q.borrow_mut().pop_front().unwrap_or_else(|| hn.call("newId", &[])))
                .into_js_value();
            let p = hf.call("inlayParts", &[c.clone(), vf, make_id]);
            if !p.is_truthy() {
                return p;
            }
            obj(&[("plugs", p), ("sel", c)])
        });
        let r = h.call("ruleSure", &[call.into(), ts]);
        if !r.is_truthy() {
            return;
        }
        let rsel = arr(&get(&r, "sel"));
        for (i, s) in sel.iter().enumerate() {
            let ri = rsel.get(i).cloned().unwrap_or(JsValue::UNDEFINED);
            let _ = Reflect::set(&s, &"millingMode".into(), &get(&ri, "millingMode"));
            let _ = Reflect::set(&s, &"millingDepth".into(), &get(&ri, "millingDepth"));
            if let Some(o) = s.dyn_ref::<Object>() {
                let _ = Reflect::delete_property(o, &"vStart".into());
            }
        }
        let plugs = arr(&get(&r, "plugs"));
        let st = get(&h.0, "state");
        let all: Array = arr(&get(&st, "shapes")).into_iter().chain(plugs.iter().cloned()).collect();
        let _ = Reflect::set(&st, &"shapes".into(), &all);
        let pid: Array = plugs.iter().map(|p| get(p, "id")).collect();
        let _ = Reflect::set(&st, &"selectedShapeIds".into(), &pid);
        h.log(&h.tv(
            "inlay.done",
            &[("n", (sel.length() as f64).into()), ("p", fixed(depth, 1).into()), ("s", fixed(start, 1).into())],
        ));
        h.call("redraw", &[]);
    };
    let ok = StoredValue::new_local(Rc::new(ok) as Rc<dyn Fn()>);
    let hv = h.clone();
    dlg::open(move || {
        let h = hv;
        let (title, desc, l_depth, l_gap, howto, cancel, create) = (
            h.t("inlay.title"),
            h.t("inlay.desc"),
            h.t("inlay.depth"),
            h.t("inlay.gap"),
            h.t("inlay.howto"),
            h.t("dlg.cancel"),
            h.t("inlay.create"),
        );
        view! {
            <div id="inlay-overlay" class="dlg-overlay"
                on:keydown=move |ev| {
                    ev.stop_propagation();
                    if ev.key() == "Escape" { close.with_value(|c| c()); }
                    if ev.key() == "Enter" { ok.with_value(|f| f()); }
                }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { close.with_value(|c| c()); } }>
                <div class="dlg-box" role="dialog" style="width:440px;">
                    <h3>"🧩 "{title}</h3>
                    <div class="dlg-hint">{desc}</div>
                    <label class="prop-row">{l_depth}<input id="inlay-depth" type="number" min="0.5" step="0.5" class="prop-input"
                        value=depth0 node_ref=d_in on:input=move |_| update.with_value(|u| u())/></label>
                    <label class="prop-row">{l_gap}<input id="inlay-gap" type="number" min="0" step="0.1" class="prop-input"
                        value=gap0 node_ref=g_in on:input=move |_| update.with_value(|u| u())/></label>
                    <div id="inlay-info" class="dlg-hint">{move || info.get()}</div>
                    <div class="dlg-hint">{howto}</div>
                    <div class="dlg-buttons">
                        <button id="inlay-cancel" class="btn-secondary" on:click=move |_| close.with_value(|c| c())>{cancel}</button>
                        <button id="inlay-ok" class="btn-primary" on:click=move |_| ok.with_value(|f| f())>"✔ "{create}</button>
                    </div>
                </div>
            </div>
        }
    })
}
