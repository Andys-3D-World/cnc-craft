//! STECKREGAL ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/shelfGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, Vorschau: Regal von vorne und die Teile wie aufs Bett), Rechnung aus slotparts.rs. „Aufs Bett“
//! gibt Werte und Ergebnis an das Fenster zurück – das legt die Teile in die Zeichnung.
use crate::dlg::{self, fix, num, Texts};
use crate::slotparts::{shelf, ShelfOptions};
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;

type XY = [f64; 2];

/// Teile in Reihen (Bettbreite) wie layoutParts in shelf.ts
fn layout(sizes: &[(f64, f64)], max_w: f64) -> (Vec<XY>, f64, f64) {
    let gap = 6.0;
    let (mut at, mut x, mut y, mut row_h, mut w) = (vec![], 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for &(sw, sh) in sizes {
        if x > 0.0 && x + sw > max_w {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        at.push([x, y]);
        x += sw + gap;
        row_h = row_h.max(sh);
        w = w.max(x - gap);
    }
    (at, w, y + row_h)
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// Vorschau wie previewSvg() in shelfGen.ts
fn preview_svg(r: &Value, o: &ShelfOptions, bed_w: f64) -> String {
    let parts = r["parts"].as_array().cloned().unwrap_or_default();
    let sizes: Vec<(f64, f64)> = parts.iter().map(|p| (n(&p["w"]), n(&p["h"]))).collect();
    let (at, lw, lh) = layout(&sizes, bed_w);
    let (fw, fh) = (o.width, o.height);
    let gap = fw.max(fh) * 0.15;
    let (w, h) = (fw + gap + lw, fh.max(lh));
    let pad = w.max(h) * 0.03 + 1.0;
    let sw = w.max(h) / 500.0;
    let fx = |x: f64| format!("{:.2}", x + pad);
    let fy = |y: f64| format!("{:.2}", h - y + pad);
    let rc = |x: f64, y: f64, rw: f64, rh: f64, fill: &str| {
        format!(r##"<rect x="{}" y="{}" width="{:.2}" height="{:.2}" fill="{}" stroke="#ffd28a" stroke-width="{:.2}"/>"##, fx(x), fy(y + rh), rw, rh, fill, sw)
    };
    let mut front = rc(o.overhang, 0.0, o.thickness, fh, "#a8743f") + &rc(fw - o.overhang - o.thickness, 0.0, o.thickness, fh, "#a8743f");
    for y in r["levels"].as_array().cloned().unwrap_or_default() {
        front += &rc(0.0, n(&y) - o.thickness / 2.0, fw, o.thickness, "#c98a4b");
    }
    let mut body = String::new();
    for (i, p) in parts.iter().enumerate() {
        let a = at[i];
        let mut d = String::new();
        for poly in p["area"].as_array().cloned().unwrap_or_default() {
            for ring in poly.as_array().cloned().unwrap_or_default() {
                for (k, q) in ring.as_array().cloned().unwrap_or_default().iter().enumerate() {
                    d.push_str(&format!("{}{},{}", if k > 0 { "L" } else { "M" }, fx(n(&q[0]) + a[0] + fw + gap), fy(n(&q[1]) + a[1])));
                }
                d.push('Z');
            }
        }
        let fill = if p["kind"] == "side" { "#a8743f" } else { "#c98a4b" };
        body += &format!(r##"<path d="{d}" fill="{fill}" fill-rule="evenodd" stroke="#ffd28a" stroke-width="{:.2}"/>"##, sw);
    }
    format!(r#"<svg viewBox="0 0 {:.2} {:.2}" style="width:100%;height:280px;">{front}{body}</svg>"#, w + 2.0 * pad, h + 2.0 * pad)
}

/// Fenster öffnen. settings: Werte (ShelfOptions, mit dem Fräser-Ø in tool), bed: Bettgröße in mm,
/// done: wird mit {"o": ShelfOptions, "r": Ergebnis von slotparts::shelf} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_shelf_dialog(texts: &str, settings: &str, bed_w: f64, bed_h: f64, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: ShelfOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let sig = |v: f64| signal(v.to_string());
    let (w, set_w) = sig(init.width);
    let (hh, set_h) = sig(init.height);
    let (dp, set_d) = sig(init.depth);
    let (sn, set_n) = sig(init.shelves);
    let (th, set_t) = sig(init.thickness);
    let (bt, set_b) = sig(init.bottom);
    let (tp, set_top) = sig(init.top);
    let (ov, set_o) = sig(init.overhang);
    let (cl, set_c) = sig(init.clearance);
    let (tool, set_tool) = sig(init.tool);
    let (relief, set_relief) = signal(if init.relief == "tbone" { "dogbone".to_string() } else { init.relief.clone() });
    let (feet, set_feet) = signal(init.feet);
    // Vorgaben wie DEF in shelfGen.ts
    let read = move || ShelfOptions {
        width: num(&w.get(), 600.0, 100.0, 5000.0),
        height: num(&hh.get(), 800.0, 100.0, 5000.0),
        depth: num(&dp.get(), 250.0, 50.0, 2000.0),
        shelves: num(&sn.get(), 4.0, 2.0, 10.0).round(),
        thickness: num(&th.get(), 18.0, 3.0, 60.0),
        bottom: num(&bt.get(), 80.0, 10.0, 2000.0),
        top: num(&tp.get(), 30.0, 10.0, 2000.0),
        overhang: num(&ov.get(), 20.0, 0.0, 500.0),
        clearance: num(&cl.get(), 0.3, 0.0, 5.0),
        tool: num(&tool.get(), 0.0, 0.0, 50.0),
        relief: relief.get(),
        feet: feet.get(),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = shelf(&o).ok();
        (o, r)
    });
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, unit: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /><em>{unit}</em>
            </span></label>
        }
    };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="shelf-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(820px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("shelf.title")}</h3>
                    <div class="dlg-hint">{t("shelf.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {num_row("sh-w", "shelf.width", "1", "100", "mm", w, set_w)}
                            {num_row("sh-h", "shelf.height", "1", "100", "mm", hh, set_h)}
                            {num_row("sh-d", "shelf.depth", "1", "50", "mm", dp, set_d)}
                            {num_row("sh-n", "shelf.shelves", "1", "2", "", sn, set_n)}
                            {num_row("sh-t", "shelf.thickness", "0.5", "3", "mm", th, set_t)}
                            {num_row("sh-b", "shelf.bottom", "1", "10", "mm", bt, set_b)}
                            {num_row("sh-top", "shelf.top", "1", "10", "mm", tp, set_top)}
                            {num_row("sh-o", "shelf.overhang", "1", "0", "mm", ov, set_o)}
                            {num_row("sh-c", "shelf.clearance", "0.05", "0", "mm", cl, set_c)}
                            {num_row("sh-tool", "joint.tool", "0.1", "0", "mm", tool, set_tool)}
                            <label class="dlg-row"><span>{t("joint.relief")}</span>
                                <select id="sh-rel" style="width:auto;" prop:value=move || relief.get() on:change=move |ev| set_relief.set(event_target_value(&ev))>
                                    {["dogbone", "none"].into_iter().map(|k| view! { <option value=k selected=move || relief.get() == k>{t(&format!("joint.relief.{k}"))}</option> }).collect_view()}
                                </select></label>
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("shelf.feet")}</span>
                                <input id="sh-feet" type="checkbox" style="width:auto;" prop:checked=move || feet.get() on:change=move |ev| set_feet.set(event_target_checked(&ev)) /></label>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="sh-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || {
                                let (o, r) = result.get();
                                r.map(|r| preview_svg(&r, &o, bed_w)).unwrap_or_default()
                            }></div>
                            <div id="sh-info" class="dlg-hint">{move || {
                                let (o, r) = result.get();
                                r.map(|r| {
                                    let parts = r["parts"].as_array().cloned().unwrap_or_default();
                                    let sizes: Vec<(f64, f64)> = parts.iter().map(|p| (n(&p["w"]), n(&p["h"]))).collect();
                                    let (_, lw, lh) = layout(&sizes, bed_w);
                                    let info = tx.tv("shelf.info", &[("n", parts.len().to_string()), ("s", fix(n(&r["spacing"]) - o.thickness, 1)), ("w", fix(lw, 0)), ("h", fix(lh, 0))]);
                                    view! { <div>{info}</div><div>{t("shelf.how")}</div> }
                                })
                            }}</div>
                            <div id="sh-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (_, r) = result.get();
                                let Some(r) = r else { return Vec::<String>::new().into_iter().map(|s| view! { <div>{s}</div> }).collect_view() };
                                let mut warn: Vec<String> = r["warnings"].as_array().cloned().unwrap_or_default().iter().filter_map(|k| k.as_str().map(|k| t(k))).collect();
                                let sizes: Vec<(f64, f64)> = r["parts"].as_array().cloned().unwrap_or_default().iter().map(|p| (n(&p["w"]), n(&p["h"]))).collect();
                                let (_, lw, lh) = layout(&sizes, bed_w);
                                if lw > bed_w + 1e-6 || lh > bed_h + 1e-6 {
                                    warn.push(tx.tv("shelf.warnBed", &[("w", fix(bed_w, 0)), ("h", fix(bed_h, 0))]));
                                }
                                warn.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="sh-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="sh-ok" class="btn-primary" on:click=move |_| place()>{format!("✔ {}", t("shelf.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
