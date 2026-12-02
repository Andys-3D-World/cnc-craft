//! LÜFTUNGSGITTER / LOCHMUSTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/ventGen.ts` (Klassen,
//! Kennungen, Grenzen beim Einlesen, Vorschau), Rechnung aus generators.rs. „Aufs Bett“ gibt Werte und Ergebnis an das
//! Fenster zurück – das legt die Formen in die Zeichnung. Nur Zeichnen – nichts geht an die Maschine.
use crate::dlg::{self, fix, num, Texts};
use crate::generators::{vent, VentOptions, VentResult, XY};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

const SHAPES: [&str; 2] = ["rect", "circle"];
const PATTERNS: [&str; 4] = ["hex", "round", "square", "slot"];

/// Vorschau wie previewSvg() in ventGen.ts (nur eigene Zahlen im Text)
fn preview_svg(r: &VentResult, o: &VentOptions) -> String {
    let w = o.width;
    let h = if o.shape == "circle" { o.width } else { o.height };
    let pad = w.max(h) * 0.04 + 1.0;
    let path = |pts: &[XY]| {
        let mut s = String::new();
        for (i, [x, y]) in pts.iter().enumerate() {
            s.push_str(&format!("{}{:.2},{:.2}", if i > 0 { "L" } else { "M" }, x + w / 2.0 + pad, h / 2.0 - y + pad));
        }
        s.push('Z');
        s
    };
    let sw = w.max(h) / 500.0;
    let inner: String = r.holes.iter().chain(r.mounts.iter()).map(|p| path(p)).collect();
    let body = match &r.outline {
        Some(out) => format!(r##"<path d="{}{}" fill="#8a8f9c" fill-rule="evenodd" stroke="#d0d4dc" stroke-width="{:.2}"/>"##, path(out), inner, sw),
        None => format!(r##"<path d="{}" fill="none" stroke="#d0d4dc" stroke-width="{:.2}"/>"##, inner, sw),
    };
    format!(r#"<svg viewBox="0 0 {:.2} {:.2}" style="width:100%;height:280px;">{}</svg>"#, w + 2.0 * pad, h + 2.0 * pad, body)
}

/// Fenster öffnen. settings: gespeicherte Werte (VentOptions), tool_d: Fräser-Ø beim Fräsen (sonst NaN),
/// done: wird mit {"o": VentOptions, "r": VentResult} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_vent_dialog(texts: &str, settings: &str, tool_d: f64, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: VentOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let def = (120.0, 80.0, 6.0, 6.0, 20.0, 1.5, 6.0); // width, height, margin, size, slotLength, web, mountInset (DEF in ventGen.ts)
    let sig = |v: f64| signal(v.to_string());
    let (w, set_w) = sig(init.width);
    let (hh, set_h) = sig(init.height);
    let (rad, set_r) = sig(init.radius);
    let (mar, set_m) = sig(init.margin);
    let (sz, set_s) = sig(init.size);
    let (web, set_web) = sig(init.web);
    let (sl, set_sl) = sig(init.slot_length);
    let (md, set_md) = sig(init.mount_d);
    let (mi, set_mi) = sig(init.mount_inset);
    let (shape, set_shape) = signal(init.shape.clone());
    let (pat, set_pat) = signal(init.pattern.clone());
    let (plate, set_plate) = signal(init.plate);
    let read = move || VentOptions {
        shape: shape.get(),
        pattern: pat.get(),
        plate: plate.get(),
        width: num(&w.get(), def.0, 10.0, 3000.0),
        height: num(&hh.get(), def.1, 10.0, 3000.0),
        radius: num(&rad.get(), 0.0, 0.0, 1000.0),
        margin: num(&mar.get(), def.2, 0.0, 500.0),
        size: num(&sz.get(), def.3, 0.3, 500.0),
        web: num(&web.get(), def.5, 0.3, 100.0),
        slot_length: num(&sl.get(), def.4, 1.0, 1000.0),
        mount_d: num(&md.get(), 0.0, 0.0, 50.0),
        mount_inset: num(&mi.get(), def.6, 1.0, 500.0),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = vent(&o);
        (o, r)
    });
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        if r.holes.is_empty() && r.mounts.is_empty() {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };

    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /><em>"mm"</em>
            </span></label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, list: &'static [&'static str], prefix: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {list.iter().map(|k| view! { <option value=*k selected=move || val.get() == *k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()}
                </select>
            </label>
        }
    };
    let hide = |on: bool| if on { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="vent-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(780px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("vent.title")}</h3>
                    <div class="dlg-hint">{t("vent.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {sel_row("vt-shape", "vent.shape", &SHAPES, "vent.shape.", shape, set_shape)}
                            {num_row("vt-w", "vent.width", "1", "10", w, set_w)}
                            <div class="vt-rect" style=move || hide(shape.get() == "rect")>
                                {num_row("vt-h", "vent.height", "1", "10", hh, set_h)}
                                {num_row("vt-r", "vent.radius", "0.5", "0", rad, set_r)}
                            </div>
                            {num_row("vt-m", "vent.margin", "0.5", "0", mar, set_m)}
                            {sel_row("vt-pat", "vent.pattern", &PATTERNS, "vent.pattern.", pat, set_pat)}
                            {num_row("vt-s", "vent.size", "0.1", "0.3", sz, set_s)}
                            {num_row("vt-web", "vent.web", "0.1", "0.3", web, set_web)}
                            <div class="vt-slot" style=move || hide(pat.get() == "slot")>{num_row("vt-sl", "vent.slotLength", "0.5", "1", sl, set_sl)}</div>
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("vent.plate")}</span>
                                <input id="vt-plate" type="checkbox" style="width:auto;" prop:checked=move || plate.get() on:change=move |ev| set_plate.set(event_target_checked(&ev)) /></label>
                            {num_row("vt-md", "vent.mountD", "0.1", "0", md, set_md)}
                            <div class="vt-mount" style=move || hide(result.get().0.mount_d > 0.0)>{num_row("vt-mi", "vent.mountInset", "0.5", "1", mi, set_mi)}</div>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="vt-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || { let (o, r) = result.get(); preview_svg(&r, &o) }></div>
                            <div id="vt-info" class="dlg-hint">{move || { let (_, r) = result.get(); tx.tv("vent.info", &[("n", r.holes.len().to_string()), ("p", fix(if r.open_area.is_finite() { r.open_area } else { 0.0 }, 0))]) }}</div>
                            <div id="vt-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (o, r) = result.get();
                                let mut warn: Vec<String> = r.warnings.iter().map(|k| t(k)).collect();
                                if tool_d.is_finite() && tool_d > o.size {
                                    warn.push(tx.tv("vent.warnTool", &[("tool", fix(tool_d, 2)), ("s", fix(o.size, 1))]));
                                }
                                warn.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="vt-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="vt-ok" class="btn-primary" prop:disabled=move || { let (_, r) = result.get(); r.holes.is_empty() && r.mounts.is_empty() }
                            on:click=move |_| place()>{format!("✔ {}", t("vent.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
