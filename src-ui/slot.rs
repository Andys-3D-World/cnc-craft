//! 3D-STECKANHÄNGER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/slotOrnamentGen.ts` (Klassen,
//! Kennungen, Grenzen beim Einlesen, Themen-Auswahl, Vorschau beider Teile), Rechnung aus ornament.rs. „Erstellen“ gibt
//! Werte und Ergebnis an das Fenster zurück – das legt beide Teile in die Zeichnung.
use crate::dlg::{self, num, Texts};
use crate::jsmath::to_fixed;
use crate::nameconnect::bounds;
use crate::ornament::{slot_ornament, SlotOptions};
use crate::polyclip::Multi;
use crate::themes::{self, Key};
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;

/// SLOT_SHAPES aus slotOrnament.ts (Formen, die sich stecken lassen)
pub const SLOT_SHAPES: [&str; 18] = [
    "snowflake", "tree", "star", "ball", "bell", "heart", "egg", "bunny", "pumpkin", "ghost", "bat", "flower", "butterfly", "sun", "shell",
    "leaf", "acorn", "mushroom",
];
const HANGERS: [&str; 2] = ["hole", "ring"];

/// Formen eines Themas, die sich stecken lassen (sonst alle) – shapesOf() in slotOrnamentGen.ts
fn shapes_of(theme: &str) -> Vec<&'static str> {
    let l: Vec<&'static str> = themes::list(theme, Key::Shapes).into_iter().filter(|s| SLOT_SHAPES.contains(s)).collect();
    if l.is_empty() { SLOT_SHAPES.to_vec() } else { l }
}
fn decos_of(theme: &str) -> Vec<&'static str> {
    let mut l = vec!["none"];
    l.extend(themes::list(theme, Key::Decos));
    l
}

fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn cut_count(r: &Value, part: &str) -> usize {
    r[part]["cut"].as_array().map(|a| a.len()).unwrap_or(0)
}
fn ok_of(r: &Value) -> bool {
    cut_count(r, "a") == 1 && cut_count(r, "b") == 1
}

/// Vorschau wie previewSvg() in slotOrnamentGen.ts: Teil A links, Teil B rechts
fn preview_svg(r: &Value) -> String {
    let (ca, cb) = (multi(&r["a"]["cut"]), multi(&r["b"]["cut"]));
    let (ba, bb) = (bounds(&ca), bounds(&cb));
    let w = r["w"].as_f64().unwrap_or(f64::NAN);
    let gap = w * 0.12;
    let dx_b = ba.x1 + gap - bb.x0;
    let (y1, y0) = (ba.y1.max(bb.y1), ba.y0.min(bb.y0));
    let (ww, hh) = (ba.x1 - ba.x0 + gap + (bb.x1 - bb.x0), y1 - y0);
    let sw = to_fixed(ww.max(hh) / 350.0, 2);
    let tf = |x: f64, y: f64| format!("{},{}", to_fixed(x - ba.x0 + 2.0, 2), to_fixed(y1 - y + 2.0, 2));
    let d = |m: &Multi, dx: f64| {
        let mut s = String::new();
        for p in m {
            for rg in p {
                for (i, q) in rg.iter().enumerate() {
                    s.push_str(if i > 0 { "L" } else { "M" });
                    s.push_str(&tf(q[0] + dx, q[1]));
                }
                s.push('Z');
            }
        }
        s
    };
    let ln = |ls: &Value, dx: f64| {
        let mut s = String::new();
        for l in ls.as_array().into_iter().flatten() {
            for (i, q) in l["pts"].as_array().into_iter().flatten().enumerate() {
                s.push_str(if i > 0 { "L" } else { "M" });
                s.push_str(&tf(q[0].as_f64().unwrap_or(f64::NAN) + dx, q[1].as_f64().unwrap_or(f64::NAN)));
            }
            if l["closed"].as_bool().unwrap_or(false) {
                s.push('Z');
            }
        }
        s
    };
    let part = |c: &Multi, ls: &Value, dx: f64| {
        format!(
            r##"<path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#ffd28a" stroke-width="{sw}"/><path d="{}" fill="none" stroke="#5a3a1c" stroke-width="{sw}"/>"##,
            d(c, dx),
            ln(ls, dx)
        )
    };
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;max-height:300px;\">{}{}</svg>",
        to_fixed(ww + 4.0, 1),
        to_fixed(hh + 4.0, 1),
        part(&ca, &r["a"]["lines"], 0.0),
        part(&cb, &r["b"]["lines"], dx_b)
    )
}

/// Fenster öffnen. settings: gespeicherte Werte (SlotOptions und theme, schon geprüft wie load() im Fenster),
/// done: wird mit {"o": Werte samt theme, "r": Ergebnis von slot_ornament} gerufen („Erstellen“)
#[wasm_bindgen]
pub fn open_slot_ornament_dialog(texts: &str, settings: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: SlotOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let raw: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
    let theme0 = raw["theme"].as_str().filter(|s| themes::is_theme(s)).unwrap_or("christmas").to_string();
    let sig = |v: f64| signal(v.to_string());
    let (pts, set_pts) = sig(init.points);
    let (size, set_size) = sig(init.size);
    let (th, set_th) = sig(init.t);
    let (cl, set_cl) = sig(init.clear);
    let (hd, set_hd) = sig(init.hole_d);
    let (theme, set_theme) = signal(theme0.clone());
    // Themen-Auswahl wie applyTheme(o.theme, o): Werte aus den Einstellungen, wenn sie in der Liste des Themas stehen
    let (shape, set_shape) = signal(themes::keep(&shapes_of(&theme0), &init.shape));
    let (deco, set_deco) = signal(themes::keep(&decos_of(&theme0), &init.deco));
    let (hanger, set_hanger) = signal(init.hanger.clone());
    let (border, set_border) = signal(init.border);
    let change_theme = move |v: String| {
        set_shape.set(themes::keep(&shapes_of(&v), &shape.get_untracked()));
        set_deco.set(themes::keep(&decos_of(&v), &deco.get_untracked()));
        set_theme.set(v);
    };
    // Grenzen und Vorgaben wie read() in slotOrnamentGen.ts (Vorgabe = gespeicherter Wert)
    let read = move || SlotOptions {
        shape: shape.get(),
        points: num(&pts.get(), init.points, 5.0, 12.0).round(),
        size: num(&size.get(), init.size, 20.0, 1000.0),
        t: num(&th.get(), init.t, 0.5, 20.0),
        clear: num(&cl.get(), init.clear, 0.0, 2.0),
        hanger: hanger.get(),
        hole_d: num(&hd.get(), init.hole_d, 1.0, 20.0),
        deco: deco.get(),
        border: border.get(),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = slot_ornament(&o).ok();
        (o, r)
    });
    let ok = move || result.get().1.map(|r| ok_of(&r)).unwrap_or(false);
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        if !ok_of(&r) {
            return;
        }
        let mut ov = serde_json::to_value(&o).unwrap_or(Value::Null);
        if let Some(m) = ov.as_object_mut() {
            m.insert("theme".into(), Value::String(theme.get_untracked()));
        }
        let out = serde_json::json!({ "o": ov, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Zeilen wie num()/sel() in slotOrnamentGen.ts; length = Feld ist eine Länge ohne Einheit in der Beschriftung (asLength)
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, length: bool, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="prop-row">{t(key)}<input id=id type="number" step=step min=min class="prop-input" data-unit=length.then_some("mm")
                prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /></label>
        }
    };
    let options = move |list: Vec<&'static str>, prefix: &'static str, val: ReadSignal<String>| {
        list.into_iter().map(|k| view! { <option value=k selected=move || val.get() == k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()
    };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="slot-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } if ev.key() == "Enter" { place(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:620px;">
                    <h3><span inner_html=icon.clone()></span>{t("so.title")}</h3>
                    <div class="dlg-hint">{t("so.desc")}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            <label class="prop-row">{t("deco.theme")}
                                <select id="so-theme" class="prop-input" style="width:auto;" prop:value=move || theme.get() on:change=move |ev| change_theme(event_target_value(&ev))>
                                    {options(themes::THEMES.to_vec(), "deco.theme.", theme)}
                                </select></label>
                            <label class="prop-row">{t("orn.shape")}
                                <select id="so-shape" class="prop-input" style="width:auto;" prop:value=move || shape.get() on:change=move |ev| set_shape.set(event_target_value(&ev))>
                                    {move || options(shapes_of(&theme.get()), "orn.shape.", shape)}
                                </select></label>
                            <div class="so-only-star" style=move || if shape.get() == "star" { "" } else { "display:none" }>
                                {num_row("so-pts", "orn.points", "1", "5", false, pts, set_pts)}
                            </div>
                            {num_row("so-size", "so.size", "1", "20", false, size, set_size)}
                            {num_row("so-t", "box.t", "0.1", "0.5", false, th, set_th)}
                            {num_row("so-clear", "so.clear", "0.05", "0", false, cl, set_cl)}
                            <label class="prop-row">{t("orn.hanger")}
                                <select id="so-hang" class="prop-input" style="width:auto;" prop:value=move || hanger.get() on:change=move |ev| set_hanger.set(event_target_value(&ev))>
                                    {options(HANGERS.to_vec(), "orn.hang.", hanger)}
                                </select></label>
                            {num_row("so-hd", "orn.holeD", "0.5", "1", true, hd, set_hd)}
                            <label class="prop-row">{t("orn.deco")}
                                <select id="so-deco" class="prop-input" style="width:auto;" prop:value=move || deco.get() on:change=move |ev| set_deco.set(event_target_value(&ev))>
                                    {move || options(decos_of(&theme.get()), "orn.deco.", deco)}
                                </select></label>
                            <label class="prop-row" style="cursor:pointer;"><span>{t("orn.border")}</span>
                                <input id="so-border" type="checkbox" style="width:auto;" prop:checked=move || border.get() on:change=move |ev| set_border.set(event_target_checked(&ev)) /></label>
                        </div>
                        <div class="box-prev">
                            <div id="so-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || result.get().1.map(|r| preview_svg(&r)).unwrap_or_default()></div>
                            <div id="so-info" class="dlg-hint">{move || result.get().1.map(|r| {
                                let f = |k: &str, n: usize| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), n);
                                tx.tv("so.info", &[("w", f("w", 1)), ("h", f("h", 1)), ("s", f("slotW", 2))])
                            })}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("so.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="so-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="so-ok" class="btn-primary" prop:disabled=move || !ok() on:click=move |_| place()>{format!("✔ {}", t("so.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
