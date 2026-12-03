//! SCHATTENBOX ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/shadowBoxGen.ts` (Thema filtert Umrisse
//! und Landschaften, Felder, Grenzen beim Einlesen, Vorschau aller Schichten, Hinweise), Rechnung aus shadowbox.rs.
//! Die Schrift liest weiter das Fenster: `host.trace(text, line2, font, bold, cb)` zeichnet den Text nach (traceText)
//! und ruft cb mit {area, lines}; `host.fontPicker(el, font, cb)` baut die Schriftauswahl. „Erstellen“ gibt Werte und
//! Ergebnis zurück – das Fenster speichert, legt die Teile in die Zeichnung und meldet.
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::{bounds, union, ScoreLine};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::shadowbox::{shadow_box, ShadowBoxOptions};
use crate::themes::{self, Key};
use leptos::html::Div;
use leptos::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

/// BOX_SHAPES aus shadowBox.ts
const BOX_SHAPES: [&str; 8] = ["arch", "bell", "ball", "heart", "tree", "egg", "pumpkin", "ghost"];
/// SCENE_KINDS aus landscape.ts ohne „none“
const SCENES: [&str; 9] = ["hills", "trees", "village", "gifts", "easter", "spring", "summer", "autumn", "halloween"];
const SKIES: [&str; 3] = ["engrave", "cut", "none"];
const POSITIONS: [&str; 2] = ["front", "back"];

/// Umrisse eines Themas, die es als Schattenbox gibt (sonst alle) – shapesOf() im alten Fenster
fn shapes_of(th: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(th, Key::Shapes).into_iter().filter(|s| BOX_SHAPES.contains(s)).collect();
    if l.is_empty() { BOX_SHAPES.to_vec() } else { l }
}
fn scenes_of(th: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(th, Key::Scenes).into_iter().filter(|s| *s != "none").collect();
    if l.is_empty() { SCENES.to_vec() } else { l }
}

/// Werte in der Reihenfolge von read() in shadowBoxGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    theme: String,
    shape: String,
    h: f64,
    layers: f64,
    frame: f64,
    scene: String,
    seed: f64,
    sky: String,
    bow: bool,
    stand: bool,
    t: f64,
    gap: f64,
    cable: bool,
    text: String,
    line2: String,
    font: String,
    bold: bool,
    text_pos: String,
    text_lines: f64,
}

fn key(o: &Opts) -> String {
    format!("{}\u{1}{}\u{1}{}\u{1}{}", o.text, o.line2, o.font, o.bold)
}
fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Vorschau wie previewSvg() in shadowBoxGen.ts: Grundplatte hinten, Schichten davor (vorn heller), daneben der Fuß
fn preview(r: &Value) -> String {
    let back = multi(&r["back"]);
    let layers: Vec<Multi> = r["layers"].as_array().into_iter().flatten().map(multi).collect();
    let foot = multi(&r["foot"]);
    let mut all_l = vec![back.clone()];
    all_l.extend(layers.iter().cloned());
    let Ok(u) = union(&all_l) else { return String::new() };
    let all = bounds(&u);
    let fb = (!foot.is_empty()).then(|| bounds(&foot));
    let gap = 12.0;
    let fx = all.x1 + gap - fb.as_ref().map(|b| b.x0).unwrap_or(0.0);
    let w = all.x1 - all.x0 + fb.as_ref().map(|b| gap + (b.x1 - b.x0)).unwrap_or(0.0);
    let h = all.y1 - all.y0;
    let tf = |x: f64, y: f64| format!("{},{}", to_fixed(x - all.x0 + 2.0, 2), to_fixed(all.y1 - y + 2.0, 2));
    let d = |m: &Multi, dx: f64, dy: f64| {
        let mut s = String::new();
        for p in m {
            for rg in p {
                for (i, q) in rg.iter().enumerate() {
                    s.push_str(if i > 0 { "L" } else { "M" });
                    s.push_str(&tf(q[0] + dx, q[1] + dy));
                }
                s.push('Z');
            }
        }
        s
    };
    let n = layers.len();
    let shade = |i: usize| {
        let k = if n > 1 { 1.0 - i as f64 / (n - 1) as f64 } else { 1.0 };
        format!("rgb({},{},{})", js_num(js_round(150.0 + 80.0 * k)), js_num(js_round(105.0 + 85.0 * k)), js_num(js_round(60.0 + 80.0 * k)))
    };
    let sw = to_fixed(w.max(h) / 400.0, 2);
    let lines: Vec<ScoreLine> = serde_json::from_value(r["backLines"].clone()).unwrap_or_default();
    let ln: String = lines.iter().map(|l| {
        let mut s = String::new();
        for (i, q) in l.pts.iter().enumerate() {
            s.push_str(if i > 0 { "L" } else { "M" });
            s.push_str(&tf(q[0], q[1]));
        }
        if l.closed {
            s.push('Z');
        }
        s
    }).collect();
    let ls: String = (0..n).rev().map(|i| format!(r##"<path d="{}" fill="{}" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="{sw}"/>"##, d(&layers[i], 0.0, 0.0), shade(i))).collect();
    let ft = fb.map(|b| format!(r##"<path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="{sw}"/>"##, d(&foot, fx, all.y0 - b.y0))).unwrap_or_default();
    format!(
        r##"<svg viewBox="0 0 {} {}" style="width:100%;max-height:330px;">
    <path d="{}" fill="#2c3550" fill-rule="evenodd" stroke="#1a1f30" stroke-width="{sw}"/>
    <path d="{}" fill="#f2d98a" fill-rule="evenodd"/>
    <path d="{ln}" fill="none" stroke="#f2d98a" stroke-width="{sw}"/>
    {ls}
    {ft}</svg>"##,
        to_fixed(w + 4.0, 1),
        to_fixed(h + 4.0, 1),
        d(&back, 0.0, 0.0),
        d(&multi(&r["backEngrave"]), 0.0, 0.0)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Fenster öffnen. settings: Werte (load() in shadowBoxGen.ts), host: {trace, fontPicker},
/// done: wird mit {"o": Werte, "r": Ergebnis von shadow_box()} gerufen („Erstellen“)
#[wasm_bindgen]
pub fn open_shadow_box_dialog(texts: &str, settings: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| raw[k].as_f64().unwrap_or(f64::NAN);
    let b = |k: &str| raw[k].as_bool().unwrap_or(false);
    let theme0 = { let v = s("theme"); if v.is_empty() { "christmas".to_string() } else { v } };
    let theme = RwSignal::new(theme0.clone());
    // applyTheme(o.theme, o): gespeicherte Werte, wenn sie zum Thema gehören, sonst der erste Eintrag
    let shape = RwSignal::new(themes::keep(&shapes_of(&theme0), &s("shape")));
    let scene = RwSignal::new(themes::keep(&scenes_of(&theme0), &s("scene")));
    let (d_h, d_layers, d_frame, d_t, d_gap) = (f("h"), f("layers"), f("frame"), f("t"), f("gap"));
    let h = RwSignal::new(js_num(d_h));
    let layers = RwSignal::new(js_num(d_layers));
    let frame = RwSignal::new(js_num(d_frame));
    let th = RwSignal::new(js_num(d_t));
    let gap = RwSignal::new(js_num(d_gap));
    let sky = RwSignal::new(s("sky"));
    let text = RwSignal::new(s("text"));
    let line2 = RwSignal::new(s("line2"));
    let font = RwSignal::new(s("font"));
    let bold = RwSignal::new(b("bold"));
    let tpos = RwSignal::new(if s("textPos") == "back" { "back".to_string() } else { "front".to_string() });
    let bow = RwSignal::new(b("bow"));
    let cable = RwSignal::new(b("cable"));
    let stand = RwSignal::new(b("stand"));
    let seed = RwSignal::new(f("seed"));
    let change_theme = move |v: String| {
        shape.set(themes::keep(&shapes_of(&v), &shape.get_untracked()));
        scene.set(themes::keep(&scenes_of(&v), &scene.get_untracked()));
        theme.set(v);
    };
    // wie read(): Grenzen, Vorgabe = geladener Wert
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64, hi: f64| num(&sg.get(), d, lo, hi);
        let (t1, t2) = (text.get(), line2.get());
        Opts {
            theme: theme.get(),
            shape: shape.get(),
            h: n(h, d_h, 60.0, 1000.0),
            layers: js_round(n(layers, d_layers, 1.0, 6.0)),
            frame: n(frame, d_frame, 3.0, 50.0),
            scene: scene.get(),
            seed: seed.get(),
            sky: sky.get(),
            bow: bow.get(),
            stand: stand.get(),
            t: n(th, d_t, 1.0, 20.0),
            gap: n(gap, d_gap, 0.0, 50.0),
            cable: cable.get(),
            text_lines: [&t1, &t2].iter().filter(|x| !x.trim().is_empty()).count() as f64,
            text: t1,
            line2: t2,
            font: font.get(),
            bold: bold.get(),
            text_pos: tpos.get(),
        }
    };
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    let no_text = |o: &Opts| [&o.text, &o.line2].iter().all(|x| x.trim().is_empty());
    // Ergebnis zu den aktuellen Werten: None, solange der Text noch nachgezeichnet wird
    let current = Memo::new(move |_| {
        let o = read();
        let txt = if no_text(&o) { OrnamentText::default() } else { traced.with(|m| m.get(&key(&o)).cloned())? };
        let so = ShadowBoxOptions {
            shape: o.shape.clone(),
            h: o.h,
            layers: o.layers,
            frame: o.frame,
            scene: o.scene.clone(),
            seed: o.seed,
            sky: o.sky.clone(),
            bow: o.bow,
            stand: o.stand,
            t: o.t,
            gap: o.gap,
            cable: o.cable,
            text_pos: Some(o.text_pos.clone()),
            text_lines: Some(o.text_lines),
            theme: Some(o.theme.clone()),
        };
        let r = shadow_box(&so, &txt).ok();
        Some((o, r))
    });
    // angezeigt wird das letzte fertige Ergebnis (bis der Text da ist bzw. wenn Rust scheitert)
    let shown = Memo::new(move |prev: Option<&Option<Value>>| match current.get() {
        Some((_, Some(r))) => Some(r),
        _ => prev.cloned().flatten(),
    });
    let place = move || {
        let Some((o, Some(r))) = current.get_untracked() else { return };
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Text beim Fenster nachzeichnen lassen (jede Kombination nur einmal)
    Effect::new(move |_| {
        let o = read();
        if no_text(&o) {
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
        for v in [JsValue::from_str(&o.text), JsValue::from_str(&o.line2), JsValue::from_str(&o.font), JsValue::from_bool(o.bold), cb] {
            args.push(&v);
        }
        let _ = tr.apply(&JsValue::NULL, &args);
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch den Text), dann einfügen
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
    let info = move || shown.with(|s| s.as_ref().map(|r| {
        let bb = bounds(&multi(&r["back"]));
        let n = r["layers"].as_array().map(|a| a.len()).unwrap_or(0) + 1 + usize::from(r["foot"].as_array().map(|a| !a.is_empty()).unwrap_or(false));
        let mut out = tx.tv("sb.info", &[("n", n.to_string()), ("w", to_fixed(bb.x1 - bb.x0, 0)), ("h", to_fixed(bb.y1 - bb.y0.max(0.0), 0))]);
        let dropped = r["dropped"].as_f64().unwrap_or(0.0);
        if dropped != 0.0 && dropped.is_finite() {
            out.push_str(" · ");
            out.push_str(&tx.tv("orn.dropped", &[("n", js_num(dropped))]));
        }
        out
    }).unwrap_or_default());
    let opts = move |list: Vec<&'static str>, prefix: &'static str, sig: RwSignal<String>| {
        list.into_iter().map(|k| view! { <option value=k selected=move || sig.get() == k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()
    };
    let sel = move |id: &'static str, label: &'static str, list: Vec<&'static str>, prefix: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="prop-row">{t(label)}
                <select id=id class="prop-input" style="width:auto;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {opts(list, prefix, sig)}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, label: &'static str, step: &'static str, min: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="prop-row">{t(label)}<input id=id type="number" step=step min=min class="prop-input"
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /></label>
        }
    };
    let chk = move |id: &'static str, label: &'static str, sig: RwSignal<bool>| {
        view! {
            <label class="prop-row" style="cursor:pointer;"><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sig.get() on:change=move |ev| sig.set(event_target_checked(&ev)) /></label>
        }
    };
    let txt_row = move |id: &'static str, label: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="prop-row">{t(label)}<input id=id type="text" maxlength="40" class="prop-input" style="width:150px;"
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /></label>
        }
    };
    let show = |on: bool| if on { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="sbox-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(760px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("sb.title")}</h3>
                    <div class="dlg-hint">{t("sb.desc")}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="prop-row">{t("deco.theme")}
                                <select id="sb-theme" class="prop-input" style="width:auto;" prop:value=move || theme.get() on:change=move |ev| change_theme(event_target_value(&ev))>
                                    {opts(themes::THEMES.to_vec(), "deco.theme.", theme)}
                                </select></label>
                            <label class="prop-row">{t("sb.shape")}
                                <select id="sb-shape" class="prop-input" style="width:auto;" prop:value=move || shape.get() on:change=move |ev| shape.set(event_target_value(&ev))>
                                    {move || opts(shapes_of(&theme.get()), "sb.shape.", shape)}
                                </select></label>
                            {num_row("sb-h", "sb.h", "5", "60", h)}
                            {num_row("sb-layers", "sb.layers", "1", "1", layers)}
                            {num_row("sb-frame", "sb.frame", "0.5", "3", frame)}
                            <label class="prop-row">{t("sb.scene")}
                                <select id="sb-scene" class="prop-input" style="width:auto;" prop:value=move || scene.get() on:change=move |ev| scene.set(event_target_value(&ev))>
                                    {move || opts(scenes_of(&theme.get()), "orn.scene.", scene)}
                                </select></label>
                            <button id="sb-dice" class="btn-secondary" type="button" style="width:100%;margin:2px 0 6px;"
                                on:click=move |_| seed.set(1.0 + (js_sys::Math::random() * 99999.0).floor())>{format!("🎲 {}", t("orn.dice"))}</button>
                            {sel("sb-sky", "sb.sky", SKIES.to_vec(), "sb.sky.", sky)}
                            {txt_row("sb-text", "sb.text", text)}
                            {txt_row("sb-line2", "orn.line2", line2)}
                            <div class="sb-only-text" style=move || show(!format!("{}{}", text.get(), line2.get()).trim().is_empty())>
                                <label class="prop-row">{t("text.font")}<div id="sb-font" style="width:150px;" node_ref=font_host></div></label>
                                {chk("sb-bold", "text.bold", bold)}
                                {sel("sb-tpos", "sb.textPos", POSITIONS.to_vec(), "sb.textPos.", tpos)}
                            </div>
                            {chk("sb-bow", "sb.bow", bow)}
                            {chk("sb-cable", "sb.cable", cable)}
                            {chk("sb-stand", "sb.stand", stand)}
                            <div class="sb-only-stand" style=move || show(stand.get())>
                                {num_row("sb-t", "box.t", "0.1", "1", th)}{num_row("sb-gap", "sb.gap", "0.5", "0", gap)}
                            </div>
                        </div>
                        <div class="box-prev">
                            <div id="sb-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || shown.with(|s| s.as_ref().map(preview).unwrap_or_default())></div>
                            <div id="sb-info" class="dlg-hint">{info}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("sb.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="sb-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="sb-ok" class="btn-primary" on:click=move |_| ok_click()>{format!("✔ {}", t("sb.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
