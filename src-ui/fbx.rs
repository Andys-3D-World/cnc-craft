//! FORMBOX ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/shapeBoxGen.ts` (Form nach Gruppen,
//! Zacken, Buchstabe/Ziffer, eigene Form aus der Auswahl, Maße, Wandart, Deckel, Vorschau 2D/3D, Hinweise), Rechnung aus
//! shapebox.rs (Rohform, Größe, Kiste). Die Schrift liest weiter das Fenster: `host.trace(text, font, bold, cb)` zeichnet
//! den Buchstaben nach und ruft cb mit der Fläche (leer bei Einzellinien-Schrift). `host.fontPicker(el, font, cb)` baut
//! die Schriftauswahl, `host.mk3d(canvas)` die 3D-Ansicht (box3d.ts), `host.saveView(mode)` merkt sich „2d“/„3d“.
//! „Erstellen“ gibt Werte und Platten zurück – das Fenster legt sie in die Zeichnung.
use crate::boxgen::{Panel, Pt2};
use crate::boxw::{call, preview};
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::orn::{unpack_area, Packed};
use crate::polyclip::Multi;
use crate::shapebox::{shape_box, shape_outline, sized_area, ShapeBoxOptions};
use leptos::html::{Canvas, Div};
use leptos::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

/// Auswahlliste nach Gruppen wie SHAPE_GROUPS in shapeBox.ts
const GROUPS: [(&str, &[&str]); 4] = [
    ("basic", &["circle", "oval", "triangle", "square", "pentagon", "hexagon", "octagon", "heart", "star", "arch"]),
    ("christmas", &["tree", "bell", "ball", "mitten", "stocking", "sweater", "snowman", "house"]),
    ("seasons", &["egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"]),
    ("own", &["letter", "custom"]),
];
/// Formen, deren Name schon beim Deko-Anhänger steht (shapeLabelKey)
const ORNAMENT_NAMED: [&str; 16] = ["heart", "star", "arch", "tree", "bell", "ball", "egg", "bunny", "pumpkin", "ghost", "flower", "sun", "shell", "leaf", "acorn", "mushroom"];
const WALLS: [&str; 2] = ["flex", "segments"];

fn label_key(k: &str) -> String {
    format!("{}{k}", if ORNAMENT_NAMED.contains(&k) { "orn.shape." } else { "fbx.shape." })
}

/// Werte in der Reihenfolge von read() in shapeBoxGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
struct Opts {
    kind: String,
    w: f64,
    d: f64,
    keep: bool,
    h: f64,
    t: f64,
    kerf: f64,
    finger: f64,
    rim: f64,
    bend: f64,
    tool: f64,
    wall: String,
    lid: bool,
    points: f64,
    text: String,
    font: String,
    bold: bool,
    custom: Value,
}

/// gespeicherter Umriss (kann aus einer fremden Datei stammen): nur Punkte mit zwei Zahlen – wie unpackArea()
fn packed(v: &Value) -> Packed {
    v.as_array()
        .map(|rs| {
            rs.iter()
                .take(60)
                .map(|r| {
                    r.as_array()
                        .map(|ps| ps.iter().filter_map(|q| Some([q.get(0)?.as_f64()?, q.get(1)?.as_f64()?])).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default()
}

fn key(text: &str, font: &str, bold: bool) -> String {
    format!("{text}\u{1}{font}\u{1}{bold}")
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Platten aus der Antwort von shape_box (für die Vorschau wie panelsPreview)
fn panels_of(r: &Value) -> Vec<Panel> {
    let pts = |v: &Value| -> Vec<Pt2> { serde_json::from_value(v.clone()).unwrap_or_default() };
    let rings = |v: &Value| -> Option<Vec<Vec<Pt2>>> { v.as_array().map(|a| a.iter().map(pts).collect()) };
    r["panels"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| Panel {
                    name: p["name"].as_str().unwrap_or("").to_string(),
                    w: p["w"].as_f64().unwrap_or(0.0),
                    h: p["h"].as_f64().unwrap_or(0.0),
                    pts: pts(&p["pts"]),
                    holes: rings(&p["holes"]),
                    lines: rings(&p["lines"]),
                    at: None,
                    wrap: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// höchstens zwei Zeichen (UTF-16 wie slice(0, 2))
fn two(s: &str) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(2).collect::<Vec<u16>>())
}

/// Fenster öffnen. settings: Werte (load() in shapeBoxGen.ts), ctx: {bedW, bedH, take: Auswahl als gepackte Form oder []},
/// view: "2d" | "3d", host: {trace, fontPicker, mk3d, saveView}, done: wird mit {"o": Werte, "r": Kiste} gerufen („Erstellen“)
#[wasm_bindgen]
pub fn open_shape_box_dialog(texts: &str, settings: &str, ctx: &str, view: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let cx: Value = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let bed_max = cx["bedW"].as_f64().unwrap_or(f64::NAN).max(cx["bedH"].as_f64().unwrap_or(f64::NAN));
    let take = cx["take"].clone();
    let has_take = take.as_array().map(|a| !a.is_empty()).unwrap_or(false);
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| raw[k].as_f64().unwrap_or(f64::NAN);
    let b = |k: &str| raw[k].as_bool().unwrap_or(false);
    let def = (f("w"), f("d"), f("h"), f("t"), f("kerf"), f("finger"), f("rim"), f("bend"), f("tool"), f("points"));
    let sig = |k: &str| RwSignal::new(js_num(f(k)));
    let kind = RwSignal::new(s("kind"));
    let pts = sig("points");
    let text = RwSignal::new(s("text"));
    let font = RwSignal::new(s("font"));
    let bold = RwSignal::new(b("bold"));
    let w = sig("w");
    let keep = RwSignal::new(b("keep"));
    let d = sig("d");
    let h = sig("h");
    let th = sig("t");
    let wall = RwSignal::new(s("wall"));
    let bend = sig("bend");
    let tool = sig("tool");
    let lid = RwSignal::new(b("lid"));
    let fi = sig("finger");
    let rim = sig("rim");
    let kerf = sig("kerf");
    let custom = RwSignal::new(raw["custom"].clone());
    let (mode, set_mode) = signal(if view == "3d" { "3d" } else { "2d" }.to_string());
    let explode = RwSignal::new("0".to_string());
    // wie read(): keine Zahl oder kleiner 0 = gespeicherter Wert
    let read = move || {
        let n = |sg: RwSignal<String>, dv: f64| {
            let v = num(&sg.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
            if v.is_finite() && v >= 0.0 { v } else { dv }
        };
        Opts {
            kind: kind.get(),
            w: n(w, def.0),
            d: n(d, def.1),
            keep: keep.get(),
            h: n(h, def.2),
            t: n(th, def.3),
            kerf: n(kerf, def.4),
            finger: n(fi, def.5),
            rim: n(rim, def.6),
            bend: n(bend, def.7),
            tool: n(tool, def.8),
            wall: wall.get(),
            lid: lid.get(),
            points: js_round(n(pts, def.9)),
            text: two(&text.get()),
            font: font.get(),
            bold: bold.get(),
            custom: custom.get(),
        }
    };
    let traced = RwSignal::new(HashMap::<String, Multi>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    let job = move |b: &Opts, area: Multi, kerf: f64| ShapeBoxOptions {
        area,
        h: b.h,
        t: b.t,
        kerf,
        finger: b.finger,
        wall: b.wall.clone(),
        lid: b.lid,
        rim: b.rim,
        bend: b.bend,
        tool: if b.wall == "flex" { 0.0 } else { b.tool },
    };
    // Rohform wie rawArea(): None, solange der Buchstabe noch nachgezeichnet wird
    let area = Memo::new(move |_| {
        let b = read();
        let raw: Multi = match b.kind.as_str() {
            "custom" => unpack_area(&packed(&b.custom)),
            "letter" => {
                let txt = b.text.trim();
                if txt.is_empty() {
                    Vec::new()
                } else {
                    traced.with(|m| m.get(&key(txt, &b.font, b.bold)).cloned())?
                }
            }
            k => shape_outline(k, b.points).unwrap_or_default(),
        };
        Some((b.clone(), if raw.is_empty() { Vec::new() } else { sized_area(&raw, b.w, if b.keep { 0.0 } else { b.d }) }))
    });
    let current = Memo::new(move |_| {
        let (b, a) = area.get()?;
        let r = shape_box(&job(&b, a, b.kerf));
        Some((b, r))
    });
    // angezeigt wird das letzte fertige Ergebnis (bis der Buchstabe da ist)
    let shown = Memo::new(move |prev: Option<&Option<(Opts, Value)>>| current.get().or_else(|| prev.cloned().flatten()));
    let err_of = |r: &Value| r["error"].as_str().unwrap_or("").to_string();
    let place = move || {
        let Some((b, r)) = current.get_untracked() else { return };
        if !err_of(&r).is_empty() {
            return;
        }
        let out = serde_json::json!({ "o": b, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Buchstaben beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let b = read();
        if b.kind != "letter" {
            return;
        }
        let txt = b.text.trim().to_string();
        if txt.is_empty() {
            return;
        }
        let k = key(&txt, &b.font, b.bold);
        if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
            return;
        }
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
        asked.update_value(|a| {
            a.insert(k.clone());
        });
        let cb = Closure::once_into_js(move |json: String| {
            let v: Multi = serde_json::from_str(&json).unwrap_or_default();
            let _ = traced.try_update(|m| {
                m.insert(k, v);
            });
            if pending_ok.try_get_value() == Some(true) && current.try_get_untracked().flatten().is_some() {
                pending_ok.set_value(false);
                place();
            }
        });
        let _ = tr.call4(&JsValue::NULL, &JsValue::from_str(&txt), &JsValue::from_str(&b.font), &JsValue::from_bool(b.bold), &cb);
    });
    let ok_click = move || {
        // erst fertig rechnen (auch die Schrift), dann einfügen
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
    // 3D: Ansicht aus dem Fenster, fertige Kiste ohne Schnittspalt
    let canvas = NodeRef::<Canvas>::new();
    let set3d = StoredValue::new_local(None::<js_sys::Function>);
    Effect::new(move |_| {
        let Some((b, r)) = shown.get() else { return };
        let ex = num(&explode.get(), 0.0, f64::NEG_INFINITY, f64::INFINITY);
        if mode.get() != "3d" {
            return;
        }
        let Some(cv) = canvas.get() else { return };
        if set3d.with_value(|f| f.is_none()) {
            let f = host.with_value(|hst| call(hst, "mk3d", &[cv.into()])).and_then(|v| v.dyn_into::<js_sys::Function>().ok());
            set3d.set_value(f);
        }
        let (json, ex) = if err_of(&r).is_empty() {
            let a = area.get_untracked().map(|(_, a)| a).unwrap_or_default();
            let flat = shape_box(&job(&b, a, 0.0));
            (flat["panels"].to_string(), if ex.is_finite() { ex } else { 0.0 })
        } else {
            ("[]".to_string(), 0.0)
        };
        set3d.with_value(|f| {
            if let Some(f) = f {
                let _ = f.call3(&JsValue::NULL, &JsValue::from_str(&json), &JsValue::from_f64(b.t), &JsValue::from_f64(ex));
            }
        });
    });
    let switch = move |m: &'static str| {
        set_mode.set(m.to_string());
        host.with_value(|hst| call(hst, "saveView", &[JsValue::from_str(m)]));
    };
    let info = move || {
        shown.with(|sh| {
            let Some((b, r)) = sh else { return String::new() };
            let e = err_of(r);
            if !e.is_empty() {
                return tx.tv(&e, &[("t", js_num(b.t))]);
            }
            let g = |k: &str| r[k].as_f64().unwrap_or(f64::NAN);
            let n = r["panels"].as_array().map(|a| a.len()).unwrap_or(0);
            let mut s = tx.tv("fbx.info", &[("n", n.to_string()), ("w", to_fixed(g("W"), 1)), ("d", to_fixed(g("D"), 1)), ("h", to_fixed(g("H"), 1))]);
            if b.wall == "flex" {
                let l: Vec<String> = r["walls"].as_array().map(|a| a.iter().map(|w| to_fixed(w["length"].as_f64().unwrap_or(f64::NAN), 0)).collect()).unwrap_or_default();
                s.push_str(" · ");
                s.push_str(&tx.tv("fbx.stripLen", &[("l", l.join(" + "))]));
            }
            let dropped = g("dropped");
            if dropped != 0.0 && !dropped.is_nan() {
                s.push_str(" · ");
                s.push_str(&tx.tv("fbx.warn.dropped", &[("n", js_num(dropped))]));
            }
            if g("longest") > bed_max {
                s.push_str(" · ⚠ ");
                s.push_str(&tx.tv("fbx.warn.bed", &[("l", to_fixed(g("longest"), 0))]));
            }
            s
        })
    };
    let ok_off = move || shown.with(|sh| sh.as_ref().map(|(_, r)| !err_of(r).is_empty()).unwrap_or(false));
    // 2D-Vorschau; bei einem Fehler leer (der Bildausschnitt bleibt wie zuletzt)
    let last_vb = StoredValue::new("0 0 100 100".to_string());
    let svg = move || {
        shown.with(|sh| {
            let Some((_, r)) = sh else { return (last_vb.get_value(), String::new()) };
            if !err_of(r).is_empty() {
                return (last_vb.get_value(), String::new());
            }
            let row = r["W"].as_f64().unwrap_or(f64::NAN).max(r["D"].as_f64().unwrap_or(f64::NAN)) * 2.4;
            let (vb, body) = preview(&tx, &panels_of(r), row);
            last_vb.set_value(vb.clone());
            (vb, body)
        })
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, length: bool, sg: RwSignal<String>| {
        view! {
            <label class="prop-row ">{t(key)}<input id=id type="number" step=step min=min class="prop-input" data-unit=length.then_some("mm")
                use:bind=sg.read_only() on:input=move |ev| sg.set(event_target_value(&ev)) /></label>
        }
    };
    let chk = move |id: &'static str, label: &'static str, sg: RwSignal<bool>| {
        view! {
            <label class="prop-row" style="cursor:pointer;"><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sg.get() on:change=move |ev| sg.set(event_target_checked(&ev)) /></label>
        }
    };
    let for_kind = move |k: &'static str| move || if kind.get() == k { "" } else { "display:none" };
    let for_wall = move |k: &'static str| move || if wall.get() == k { "" } else { "display:none" };
    let view_btn = move |m: &'static str, label: String| {
        view! {
            <button type="button" class="btn-secondary" data-view=m class:active=move || mode.get() == m on:click=move |_| switch(m)>{label}</button>
        }
    };
    let on2d = move || if mode.get() == "2d" { "" } else { "display:none" };
    let on3d = move || if mode.get() == "3d" { "" } else { "display:none" };
    let take_c = take.clone();
    let take_k = take.clone();
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="fbx-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:600px;">
                    <h3><span inner_html=icon.clone()></span>{t("fbx.title")}</h3>
                    <div class="dlg-hint">{t("fbx.desc")}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="prop-row">{t("fbx.shape")}
                                <select id="fbx-kind" class="prop-input" style="width:auto;max-width:130px;" prop:value=move || kind.get()
                                    on:change=move |ev| {
                                        let v = event_target_value(&ev);
                                        // eigene Form gewählt und noch keine: gleich die Auswahl nehmen
                                        if v == "custom" && custom.with_untracked(|c| c.as_array().map(|a| a.is_empty()).unwrap_or(true)) && has_take {
                                            custom.set(take_k.clone());
                                        }
                                        kind.set(v);
                                    }>
                                    {GROUPS.iter().map(|(g, list)| view! {
                                        <optgroup label=t(&format!("fbx.group.{g}"))>
                                            {list.iter().map(|k| { let k = *k; view! { <option value=k selected=move || kind.get() == k>{t(&label_key(k))}</option> } }).collect_view()}
                                        </optgroup>
                                    }).collect_view()}
                                </select></label>
                            <div class="fbx-x" data-for="star" style=for_kind("star")>{num_row("fbx-pts", "fbx.points", "1", "4", false, pts)}</div>
                            <div class="fbx-x" data-for="letter" style=for_kind("letter")>
                                <label class="prop-row">{t("fbx.letter")}<input id="fbx-text" maxlength="2" class="prop-input"
                                    use:bind=text.read_only() on:input=move |ev| text.set(event_target_value(&ev)) /></label>
                                <div class="dlg-row"><div id="fbx-font" node_ref=font_host></div></div>
                                {chk("fbx-bold", "text.bold", bold)}
                            </div>
                            <div class="fbx-x" data-for="custom" style=for_kind("custom")>
                                <button type="button" id="fbx-take" class="btn-secondary" disabled=!has_take on:click=move |_| custom.set(take_c.clone())>{t("fbx.take")}</button>
                                <div id="fbx-cinfo" class="dlg-hint">{move || if custom.with(|c| c.as_array().map(|a| !a.is_empty()).unwrap_or(false)) { t("fbx.customSet") } else { t("fbx.customNone") }}</div>
                            </div>
                            {num_row("fbx-w", "fbx.w", "1", "0", false, w)}
                            {chk("fbx-keep", "fbx.keep", keep)}
                            <div id="fbx-dwrap" style=move || if keep.get() { "display:none" } else { "" }>{num_row("fbx-d", "fbx.d", "1", "0", false, d)}</div>
                            {num_row("fbx-h", "fbx.h", "1", "0", false, h)}
                            {num_row("fbx-t", "box.t", "0.1", "0.5", false, th)}
                            <label class="prop-row">{t("fbx.wall")}
                                <select id="fbx-wall" class="prop-input" style="width:auto;" prop:value=move || wall.get() on:change=move |ev| wall.set(event_target_value(&ev))>
                                    {WALLS.iter().map(|k| { let k = *k; view! { <option value=k selected=move || wall.get() == k>{t(&format!("fbx.wall.{k}"))}</option> } }).collect_view()}
                                </select></label>
                            <div class="fbx-w" data-for="flex" style=for_wall("flex")>{num_row("fbx-bend", "fbx.bend", "0.5", "2", false, bend)}</div>
                            <div class="fbx-w" data-for="segments" style=for_wall("segments")>{num_row("fbx-tool", "box.tool", "0.5", "0", true, tool)}</div>
                            {chk("fbx-lid", "fbx.lid", lid)}
                            {num_row("fbx-f", "fbx.finger", "0.5", "1", false, fi)}
                            {num_row("fbx-rim", "fbx.rim", "0.5", "1", false, rim)}
                            {num_row("fbx-kerf", "box.kerf", "0.01", "0", false, kerf)}
                        </div>
                        <div class="box-prev">
                            <div class="box-view">
                                {view_btn("2d", t("box.view.flat"))}
                                {view_btn("3d", format!("🧊 {}", t("box.view.3d")))}
                            </div>
                            {move || {
                                let (vb, body) = svg();
                                view! { <svg id="fbx-svg" viewBox=vb style=on2d inner_html=body></svg> }
                            }}
                            <canvas id="fbx-3d" class="box-3d" title=t("box.view.hint") node_ref=canvas style=on3d></canvas>
                            <label class="prop-row box-3d-only" style=on3d>{t("box.view.explode")}
                                <input id="fbx-explode" type="range" min="0" max="1" step="0.05" style="width:110px;" use:bind=explode.read_only()
                                    on:input=move |ev| explode.set(event_target_value(&ev)) /></label>
                            <div id="fbx-info" class="dlg-hint">{info}</div>
                        </div>
                    </div>
                    <div id="fbx-note" class="dlg-hint">{move || format!("{} {}", t(&format!("fbx.note.{}", wall.get())), t("fbx.note.fit"))}</div>
                    <div class="dlg-buttons">
                        <button id="fbx-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="fbx-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("box.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
