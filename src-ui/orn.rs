//! DEKO-ANHÄNGER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/ornamentGen.ts` (Thema filtert Formen,
//! Verzierungen, Aufsätze und Landschaften; Felder, Grenzen beim Einlesen, Vorschau, Hinweise), Rechnung aus ornament.rs.
//! Die Schrift liest weiter das Fenster: `host.trace(text, line2, font, bold, layers, cb)` zeichnet den Namen nach
//! (traceName) und ruft cb mit {area, lines}; `host.fontPicker(el, font, cb)` baut die Schriftauswahl.
//! Die gewählte Kontur für „Eigene Form“ kommt beim Öffnen schon gepackt mit (ctx.take). „Aufs Bett“ gibt Werte und
//! Ergebnis zurück – das Fenster legt den Anhänger in die Zeichnung.
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::{bounds, union, ScoreLine};
use crate::ornament::{ornament, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, Multi, Op};
use crate::themes::{self, Key};
use leptos::html::{Div, Input};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const HANGERS: [&str; 3] = ["hole", "ring", "none"];
const INNERS: [&str; 5] = ["engrave", "cut", "band", "score", "layer"];
/// Vorgaben wie DEF in ornamentGen.ts (read() fällt auf diese zurück, nicht auf die gespeicherten Werte)
const DEF_POINTS: f64 = 5.0;
const DEF_SIZE: f64 = 80.0;
const DEF_HOLE: f64 = 4.0;

pub(crate) type Packed = Vec<Vec<[f64; 2]>>;

/// Werte des Fensters in der Reihenfolge von read() in ornamentGen.ts (so werden sie auch gespeichert)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    theme: String,
    shape: String,
    points: f64,
    size: f64,
    text: String,
    line2: String,
    font: String,
    bold: bool,
    text_size: f64,
    inner: String,
    hanger: String,
    hole_d: f64,
    border: bool,
    deco: String,
    vertical: bool,
    layers: f64,
    topper: String,
    scene: String,
    seed: f64,
    text_lines: f64,
    custom: Packed,
}

/// gespeicherter Umriss wieder als Fläche – unpackArea() in shapeBox.ts
pub(crate) fn unpack_area(raw: &Packed) -> Multi {
    let mut rings: Vec<Multi> = Vec::new();
    for r in raw.iter().take(60) {
        let mut pts: Vec<[f64; 2]> = r.iter().filter(|q| q[0].is_finite() && q[1].is_finite()).take(2000).copied().collect();
        if pts.len() >= 3 {
            pts.push(pts[0]);
            rings.push(vec![vec![pts]]);
        }
    }
    match rings.len() {
        0 => Vec::new(),
        1 => rings.remove(0),
        _ => polyclip::run(Op::Xor, &rings).unwrap_or_default(),
    }
}

fn key(o: &Opts) -> String {
    format!("{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}", o.text, o.line2, o.font, o.bold, o.layers)
}

fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn lines(v: &Value) -> Vec<ScoreLine> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Vorschau wie previewSvg() in ornamentGen.ts
fn preview(r: &Value) -> String {
    let Ok(all) = union(&[multi(&r["cut"]), multi(&r["top"]), multi(&r["back"])]) else { return String::new() };
    let b = bounds(&all);
    if !b.x0.is_finite() {
        return String::new();
    }
    let span = (b.x1 - b.x0).max(b.y1 - b.y0);
    let pad = span * 0.04 + 1.0;
    let sw = span / 400.0;
    let xy = |x: f64, y: f64| format!("{},{}", to_fixed(x - b.x0 + pad, 2), to_fixed(b.y1 - y + pad, 2));
    let d = |k: &str| {
        let mut s = String::new();
        for poly in multi(&r[k]) {
            for rg in poly {
                for (i, q) in rg.iter().enumerate() {
                    s.push_str(if i > 0 { "L" } else { "M" });
                    s.push_str(&xy(q[0], q[1]));
                }
                s.push('Z');
            }
        }
        s
    };
    let ln = |k: &str| {
        let mut s = String::new();
        for l in lines(&r[k]) {
            for (i, q) in l.pts.iter().enumerate() {
                s.push_str(if i > 0 { "L" } else { "M" });
                s.push_str(&xy(q[0], q[1]));
            }
            if l.closed {
                s.push('Z');
            }
        }
        s
    };
    format!(
        r##"<svg viewBox="0 0 {} {}" style="width:100%;height:260px;">
    <path d="{}" fill="#7a2e2e" fill-rule="evenodd"/>
    <path d="{}" fill="#c9a27a" fill-rule="evenodd"/>
    <path d="{}" fill="none" stroke="#c9a27a" stroke-width="{}"/>
    <path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#ffd28a" stroke-width="{}"/>
    <path d="{}" fill="#5a3a1c" fill-rule="evenodd"/>
    <path d="{}" fill="#efdcb4" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="{}"/>
    <path d="{}" fill="none" stroke="#3ccf4e" stroke-width="{}" stroke-linecap="round"/></svg>"##,
        to_fixed(b.x1 - b.x0 + 2.0 * pad, 2),
        to_fixed(b.y1 - b.y0 + 2.0 * pad, 2),
        d("back"),
        d("backEngrave"),
        ln("backLines"),
        to_fixed(sw * 1.4, 2),
        d("cut"),
        to_fixed(sw, 2),
        d("engrave"),
        d("top"),
        to_fixed(sw * 1.5, 2),
        ln("lines"),
        to_fixed(sw * 1.6, 2)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}
fn arr_len(v: &Value) -> usize {
    v.as_array().map(|a| a.len()).unwrap_or(0)
}

/// Listen eines Themas wie applyTheme() in ornamentGen.ts
fn shapes_of(th: &str) -> Vec<&'static str> {
    let mut l = themes::list(th, Key::Shapes);
    l.push("custom");
    l
}
fn with_none(th: &str, k: Key) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(th, k));
    l
}

/// was das Fenster außerdem weiß
#[derive(Deserialize)]
struct Ctx {
    /// gewählte Kontur, schon gepackt (packArea(sizedArea(Auswahl, 100))); leer = nichts gewählt
    take: Packed,
}

/// Fenster öffnen. settings: Werte (load() in ornamentGen.ts, ohne textLines), ctx: {take}, host: {trace, fontPicker},
/// done: wird mit {"o": Werte, "r": Ergebnis von ornament()} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_ornament_dialog(texts: &str, settings: &str, ctx: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| raw[k].as_f64().unwrap_or(f64::NAN);
    let b = |k: &str| raw[k].as_bool().unwrap_or(false);
    let theme0 = s("theme");
    let theme = RwSignal::new(theme0.clone());
    // applyTheme(init.theme, init): gespeicherte Werte, wenn sie zum Thema gehören, sonst der erste Eintrag
    let shape = RwSignal::new(themes::keep(&shapes_of(&theme0), &s("shape")));
    let deco = RwSignal::new(themes::keep(&with_none(&theme0, Key::Decos), &s("deco")));
    let topper = RwSignal::new(themes::keep(&with_none(&theme0, Key::Toppers), &s("topper")));
    let scene = RwSignal::new(themes::keep(&with_none(&theme0, Key::Scenes), &s("scene")));
    let layers = RwSignal::new(js_num(f("layers")));
    let pts = RwSignal::new(js_num(f("points")));
    let size = RwSignal::new(js_num(f("size")));
    let text = RwSignal::new(s("text"));
    let line2 = RwSignal::new(s("line2"));
    let font = RwSignal::new(s("font"));
    let bold = RwSignal::new(b("bold"));
    let vert = RwSignal::new(b("vertical"));
    let ts = RwSignal::new(js_num(f("textSize")));
    let inner = RwSignal::new(s("inner"));
    let hanger = RwSignal::new(s("hanger"));
    let hd = RwSignal::new(js_num(f("holeD")));
    let border = RwSignal::new(b("border"));
    let seed = RwSignal::new({
        let v = f("seed");
        if v.is_finite() && v != 0.0 { v } else { 1.0 }
    });
    let custom = RwSignal::new(serde_json::from_value::<Packed>(raw["custom"].clone()).unwrap_or_default());
    let take = StoredValue::new(ctx.take);
    let can_take = !take.with_value(|t| t.is_empty());
    let change_theme = move |th: String| {
        shape.set(themes::keep(&shapes_of(&th), &shape.get_untracked()));
        deco.set(themes::keep(&with_none(&th, Key::Decos), &deco.get_untracked()));
        topper.set(themes::keep(&with_none(&th, Key::Toppers), &topper.get_untracked()));
        // neues Thema: passende Landschaft vorschlagen (die erste des Themas)
        let first = themes::list(&th, Key::Scenes).first().map(|s| s.to_string()).unwrap_or_else(|| scene.get_untracked());
        scene.set(themes::keep(&with_none(&th, Key::Scenes), &first));
        theme.set(th);
    };
    // „Eigene Form“ gewählt und noch keine gespeichert: die Auswahl nehmen (wie update() im alten Fenster)
    Effect::new(move |_| {
        if shape.get() == "custom" && custom.with_untracked(|c| c.is_empty()) && can_take {
            custom.set(take.get_value());
        }
    });
    // wie read(): Grenzen, Vorgabe = DEF
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64, hi: f64| num(&sg.get(), d, lo, hi);
        let (tx1, tx2) = (text.get(), line2.get());
        Opts {
            theme: theme.get(),
            shape: shape.get(),
            points: js_round(n(pts, DEF_POINTS, 5.0, 12.0)),
            size: n(size, DEF_SIZE, 20.0, 1000.0),
            text_lines: [&tx1, &tx2].iter().filter(|x| !x.trim().is_empty()).count() as f64,
            text: tx1,
            line2: tx2,
            font: font.get(),
            bold: bold.get(),
            text_size: n(ts, 100.0, 20.0, 100.0),
            inner: inner.get(),
            hanger: hanger.get(),
            hole_d: n(hd, DEF_HOLE, 1.0, 30.0),
            border: border.get(),
            deco: deco.get(),
            vertical: vert.get(),
            layers: {
                let v = layers.get().parse::<f64>().unwrap_or(0.0);
                if v != 0.0 && v.is_finite() { v } else { 1.0 }
            },
            topper: topper.get(),
            scene: scene.get(),
            seed: seed.get(),
            custom: custom.get(),
        }
    };
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Ergebnis zu den aktuellen Werten: None, solange die Schrift noch nachgezeichnet wird; Some((o, Name, None)) wenn Rust scheitert
    let current = Memo::new(move |_| {
        let o = read();
        let txt = if [&o.text, &o.line2].iter().all(|x| x.trim().is_empty()) {
            OrnamentText::default()
        } else {
            traced.with(|m| m.get(&key(&o)).cloned())?
        };
        let oo = OrnamentOptions {
            shape: o.shape.clone(),
            size: o.size,
            points: o.points,
            hanger: o.hanger.clone(),
            hole_d: o.hole_d,
            inner: o.inner.clone(),
            text_size: o.text_size,
            border: o.border,
            deco: o.deco.clone(),
            vertical: Some(o.vertical),
            layers: Some(o.layers),
            topper: Some(o.topper.clone()),
            scene: Some(o.scene.clone()),
            seed: Some(o.seed),
            text_lines: Some(o.text_lines),
            custom_area: (o.shape == "custom").then(|| unpack_area(&o.custom)),
        };
        let r = ornament(&oo, &txt).ok();
        Some((o, txt.lines.len(), r))
    });
    // angezeigt wird das letzte fertige Ergebnis (bis die Schrift da ist bzw. wenn Rust scheitert)
    let shown = Memo::new(move |prev: Option<&Option<(String, usize, Value)>>| {
        match current.get() {
            Some((o, nl, Some(r))) => Some((o.inner, nl, r)),
            _ => prev.cloned().flatten(),
        }
    });
    let place = move || {
        let Some((o, _, Some(r))) = current.get_untracked() else { return };
        if arr_len(&r["cut"]) == 0 {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Namen beim Fenster nachzeichnen lassen (jede Kombination nur einmal)
    Effect::new(move |_| {
        let o = read();
        if [&o.text, &o.line2].iter().all(|x| x.trim().is_empty()) {
            return;
        }
        let k = key(&o);
        if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
            return;
        }
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
        asked.update_value(|a| {
            a.insert(k.clone());
        });
        let cb = Closure::once_into_js(move |json: String| {
            let v: OrnamentText = serde_json::from_str(&json).unwrap_or_default();
            let _ = traced.try_update(|m| {
                m.insert(k, v);
            });
            if pending_ok.try_get_value() == Some(true) && current.try_get_untracked().flatten().is_some() {
                pending_ok.set_value(false);
                place();
            }
        });
        let args = js_sys::Array::new();
        for v in [JsValue::from_str(&o.text), JsValue::from_str(&o.line2), JsValue::from_str(&o.font), JsValue::from_bool(o.bold), JsValue::from_f64(o.layers), cb] {
            args.push(&v);
        }
        let _ = tr.apply(&JsValue::NULL, &args);
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if current.get_untracked().is_some() { place() } else { pending_ok.set_value(true) }
    };
    let font_host = NodeRef::<Div>::new();
    Effect::new(move |_| {
        let Some(el) = font_host.get() else { return };
        let Some(fp) = host.with_value(|h| js_fn(h, "fontPicker")) else { return };
        let cb = Closure::<dyn FnMut(String)>::new(move |v: String| {
            let _ = font.try_set(v);
        })
        .into_js_value();
        let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&font.get_untracked()), &cb);
    });
    // Name gleich bereit zum Tippen (wie im alten Fenster)
    let text_ref = NodeRef::<Input>::new();
    Effect::new(move |_| {
        if let Some(el) = text_ref.get() {
            let _ = el.focus();
            el.select();
        }
    });
    let info = move || shown.with(|s| s.as_ref().map(|(_, _, r)| {
        let g = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
        tx.tv("orn.info", &[("w", g("w")), ("h", g("h"))])
    }).unwrap_or_default());
    let warn = move || shown.with(|s| s.as_ref().map(|(inn, nl, r)| {
        let pieces = r["pieces"].as_f64().unwrap_or(0.0);
        let dropped = r["dropped"].as_f64().unwrap_or(0.0);
        if *nl > 0 && inn != "score" {
            t("orn.openFont")
        } else if pieces > 1.0 {
            tx.tv("orn.pieces", &[("n", js_num(pieces))])
        } else if dropped != 0.0 && dropped.is_finite() {
            tx.tv("orn.dropped", &[("n", js_num(dropped))])
        } else {
            String::new()
        }
    }).unwrap_or_default());
    let ok_off = move || shown.with(|s| s.as_ref().map(|(_, _, r)| arr_len(&r["cut"]) == 0).unwrap_or(false));
    let opts = move |list: Vec<&'static str>, prefix: &'static str, sig: RwSignal<String>| {
        list.into_iter().map(|k| view! { <option value=k selected=move || sig.get() == k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()
    };
    let sel = move |id: &'static str, label: &'static str, list: Vec<&'static str>, prefix: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {opts(list, prefix, sig)}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, label: &'static str, step: &'static str, min: &'static str, unit: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /><em>{unit}</em></span></label>
        }
    };
    let check = move |id: &'static str, label: &'static str, sig: RwSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;"><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sig.get() on:change=move |ev| sig.set(event_target_checked(&ev)) /></label>
        }
    };
    let show = |on: bool| if on { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="orn-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(760px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("orn.title")}</h3>
                    <div class="dlg-hint">{t("orn.desc")}</div>
                    <div style="display:grid;grid-template-columns:290px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            <label class="dlg-row"><span>{t("deco.theme")}</span>
                                <select id="orn-theme" style="width:auto;max-width:190px;" prop:value=move || theme.get() on:change=move |ev| change_theme(event_target_value(&ev))>
                                    {opts(themes::THEMES.to_vec(), "deco.theme.", theme)}
                                </select></label>
                            <label class="dlg-row"><span>{t("orn.shape")}</span>
                                <select id="orn-shape" style="width:auto;max-width:190px;" prop:value=move || shape.get() on:change=move |ev| shape.set(event_target_value(&ev))>
                                    {move || opts(shapes_of(&theme.get()), "orn.shape.", shape)}
                                </select></label>
                            {sel("orn-layers", "orn.layers", vec!["1", "2", "3"], "orn.layers.", layers)}
                            <div class="orn-only-two" style=move || show(layers.get() != "1")>
                                <label class="dlg-row"><span>{t("orn.scene")}</span>
                                    <select id="orn-scene" style="width:auto;max-width:190px;" prop:value=move || scene.get() on:change=move |ev| scene.set(event_target_value(&ev))>
                                        {move || opts(with_none(&theme.get(), Key::Scenes), "orn.scene.", scene)}
                                    </select></label>
                                <div class="orn-only-scene" style=move || show(scene.get() != "none")>
                                    <button id="orn-dice" class="btn-secondary" type="button" style="width:100%;margin:2px 0 6px;"
                                        on:click=move |_| seed.set(1.0 + (js_sys::Math::random() * 99999.0).floor())>{format!("🎲 {}", t("orn.dice"))}</button>
                                </div>
                            </div>
                            <div class="orn-only-custom" style=move || show(shape.get() == "custom")>
                                <button id="orn-take" class="btn-secondary" type="button" style="width:100%;margin:2px 0 6px;" prop:disabled=!can_take
                                    on:click=move |_| custom.set(take.get_value())>{t("fbx.take")}</button>
                                <div id="orn-cinfo" class="dlg-hint">{move || t(if custom.with(|c| c.is_empty()) { "fbx.customNone" } else { "fbx.customSet" })}</div>
                            </div>
                            <div class="orn-only-star" style=move || show(shape.get() == "star")>{num_row("orn-pts", "orn.points", "1", "5", "", pts)}</div>
                            {num_row("orn-size", "orn.size", "1", "20", "mm", size)}
                            <label class="dlg-row"><span>{t("orn.text")}</span>
                                <input id="orn-text" type="text" maxlength="40" style="width:170px;" node_ref=text_ref
                                    use:bind=text.read_only() on:input=move |ev| text.set(event_target_value(&ev)) /></label>
                            <label class="dlg-row"><span>{t("orn.line2")}</span>
                                <input id="orn-line2" type="text" maxlength="40" style="width:170px;" placeholder=t("orn.line2Ph")
                                    use:bind=line2.read_only() on:input=move |ev| line2.set(event_target_value(&ev)) /></label>
                            <label class="dlg-row"><span>{t("text.font")}</span><div id="orn-font" style="width:170px;" node_ref=font_host></div></label>
                            {check("orn-bold", "text.bold", bold)}
                            {check("orn-vert", "orn.vertical", vert)}
                            {num_row("orn-ts", "orn.textSize", "5", "20", "%", ts)}
                            // nur Rahmen: der Name steht immer auf dem Steg – die Auswahl „Name“ gibt es dann nicht
                            <label class="dlg-row" style=move || show(layers.get() != "3")><span>{t("orn.inner")}</span>
                                <select id="orn-inner" style="width:auto;max-width:190px;" prop:value=move || inner.get() on:change=move |ev| inner.set(event_target_value(&ev))>
                                    {opts(INNERS.to_vec(), "orn.inner.", inner)}
                                </select></label>
                            <label class="dlg-row"><span>{t("orn.topper")}</span>
                                <select id="orn-topper" style="width:auto;max-width:190px;" prop:value=move || topper.get() on:change=move |ev| topper.set(event_target_value(&ev))>
                                    {move || opts(with_none(&theme.get(), Key::Toppers), "orn.topper.", topper)}
                                </select></label>
                            {sel("orn-hang", "orn.hanger", HANGERS.to_vec(), "orn.hang.", hanger)}
                            <div class="orn-only-hole" style=move || show(hanger.get() != "none")>{num_row("orn-hd", "orn.holeD", "0.5", "1", "mm", hd)}</div>
                            <label class="dlg-row"><span>{t("orn.deco")}</span>
                                <select id="orn-deco" style="width:auto;max-width:190px;" prop:value=move || deco.get() on:change=move |ev| deco.set(event_target_value(&ev))>
                                    {move || opts(with_none(&theme.get(), Key::Decos), "orn.deco.", deco)}
                                </select></label>
                            {check("orn-border", "orn.border", border)}
                        </div>
                        <div class="box-prev" style="min-height:280px;">
                            <div id="orn-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || shown.with(|s| s.as_ref().map(|(_, _, r)| preview(r)).unwrap_or_default())></div>
                            <div id="orn-info" class="dlg-hint">{info}</div>
                            <div id="orn-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="orn-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="orn-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("orn.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
