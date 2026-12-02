//! HOLZVERBINDUNGEN ALS RUST-FENSTER (Schalter „Rust“): Fingerzinken oder Schwalbenschwanz. Gleiches Fenster wie
//! `src/editor/jointGen.ts` (Klassen, Kennungen, Grenzen beim Einlesen, Vorschau beider Teile), Rechnung aus joints.rs.
//! „Aufs Bett“ gibt Werte und Ergebnis an das Fenster zurück – das legt die Teile in die Zeichnung.
use crate::dlg::{self, fix, num, Texts};
use crate::joints::{joint, JointOptions};
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;

const KINDS: [&str; 2] = ["finger", "dovetail"];
const RELIEFS: [&str; 3] = ["dogbone", "tbone", "none"];

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// Umriss-Box der Außenringe einer Fläche (wie bbox() in jointGen.ts)
fn bbox(m: &Value) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for poly in m.as_array().into_iter().flatten() {
        for q in poly[0].as_array().into_iter().flatten() {
            let (x, y) = (n(&q[0]), n(&q[1]));
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    b
}
fn empty(m: &Value) -> bool {
    m.as_array().map(|a| a.is_empty()).unwrap_or(true)
}

/// Vorschau wie previewSvg() in jointGen.ts
fn preview_svg(r: &Value) -> String {
    let (ba, bb) = (bbox(&r["a"]), bbox(&r["b"]));
    let (x0, y0, x1, y1) = (ba[0].min(bb[0]), ba[1].min(bb[1]), ba[2].max(bb[2]), ba[3].max(bb[3]));
    if !x0.is_finite() {
        return String::new();
    }
    let pad = (x1 - x0).max(y1 - y0) * 0.04 + 1.0;
    let xy = |x: f64, y: f64| format!("{:.2},{:.2}", x - x0 + pad, y1 - y + pad);
    let d = |m: &Value| {
        let mut s = String::new();
        for poly in m.as_array().into_iter().flatten() {
            for rg in poly.as_array().into_iter().flatten() {
                for (i, q) in rg.as_array().into_iter().flatten().enumerate() {
                    s.push_str(&format!("{}{}", if i > 0 { "L" } else { "M" }, xy(n(&q[0]), n(&q[1]))));
                }
                s.push('Z');
            }
        }
        s
    };
    let sw = (x1 - x0).max(y1 - y0) / 400.0;
    format!(
        "<svg viewBox=\"0 0 {:.2} {:.2}\" style=\"width:100%;height:280px;\">\n    <path d=\"{}\" fill=\"#c98a4b\" fill-rule=\"evenodd\" stroke=\"#ffd28a\" stroke-width=\"{:.2}\"/>\n    <path d=\"{}\" fill=\"#6f9fd8\" fill-rule=\"evenodd\" stroke=\"#bcd8ff\" stroke-width=\"{:.2}\"/></svg>",
        x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad, d(&r["a"]), sw, d(&r["b"]), sw
    )
}

/// Fenster öffnen. settings: Werte (JointOptions, mit dem Fräser-Ø in tool), done: wird mit {"o": JointOptions, "r": Ergebnis
/// von joints::joint} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_joint_dialog(texts: &str, settings: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: JointOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let sig = |v: f64| signal(v.to_string());
    let (w, set_w) = sig(init.width);
    let (th, set_th) = sig(init.thickness);
    let (cnt, set_cnt) = sig(init.count);
    let (la, set_la) = sig(init.length_a);
    let (lb, set_lb) = sig(init.length_b);
    let (tool, set_tool) = sig(init.tool);
    let (cl, set_cl) = sig(init.clearance);
    let (ang, set_ang) = sig(init.angle);
    let (dep, set_dep) = sig(init.depth);
    let (kind, set_kind) = signal(init.kind.clone());
    let (relief, set_relief) = signal(init.relief.clone());
    // Vorgaben wie DEF in jointGen.ts
    let read = move || JointOptions {
        kind: kind.get(),
        relief: relief.get(),
        width: num(&w.get(), 100.0, 10.0, 3000.0),
        thickness: num(&th.get(), 12.0, 1.0, 200.0),
        count: num(&cnt.get(), 5.0, 1.0, 101.0).round(),
        length_a: num(&la.get(), 80.0, 5.0, 3000.0),
        length_b: num(&lb.get(), 80.0, 5.0, 3000.0),
        tool: num(&tool.get(), 0.0, 0.0, 50.0),
        clearance: num(&cl.get(), 0.1, 0.0, 5.0),
        angle: num(&ang.get(), 10.0, 3.0, 30.0),
        depth: num(&dep.get(), 15.0, 2.0, 500.0),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = joint(&o).ok();
        (o, r)
    });
    let ok = move || result.get().1.map(|r| !empty(&r["a"]) && !empty(&r["b"])).unwrap_or(false);
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        if empty(&r["a"]) || empty(&r["b"]) {
            return;
        }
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
    let sel_row = move |id: &'static str, key: &'static str, list: &'static [&'static str], prefix: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {list.iter().map(|k| view! { <option value=*k selected=move || val.get() == *k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()}
                </select>
            </label>
        }
    };
    let only = move |k: &'static str| move || if kind.get() == k { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="joint-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(780px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("joint.title")}</h3>
                    <div class="dlg-hint">{t("joint.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {sel_row("jt-kind", "joint.kind", &KINDS, "joint.kind.", kind, set_kind)}
                            {num_row("jt-w", "joint.width", "1", "10", "mm", w, set_w)}
                            {num_row("jt-t", "joint.thickness", "0.5", "1", "mm", th, set_th)}
                            {num_row("jt-n", "joint.count", "1", "1", "", cnt, set_cnt)}
                            {num_row("jt-la", "joint.lengthA", "1", "5", "mm", la, set_la)}
                            {num_row("jt-lb", "joint.lengthB", "1", "5", "mm", lb, set_lb)}
                            {num_row("jt-tool", "joint.tool", "0.1", "0", "mm", tool, set_tool)}
                            {num_row("jt-cl", "joint.clearance", "0.05", "0", "mm", cl, set_cl)}
                            <div class="jt-k-finger" style=only("finger")>{sel_row("jt-rel", "joint.relief", &RELIEFS, "joint.relief.", relief, set_relief)}</div>
                            <div class="jt-k-dovetail" style=only("dovetail")>
                                {num_row("jt-ang", "joint.angle", "0.5", "3", "°", ang, set_ang)}
                                {num_row("jt-dep", "joint.depth", "0.5", "2", "mm", dep, set_dep)}
                            </div>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="jt-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || result.get().1.map(|r| preview_svg(&r)).unwrap_or_default()></div>
                            <div id="jt-info" class="dlg-hint">{move || {
                                let (o, r) = result.get();
                                r.map(|r| {
                                    let segs = n(&r["segments"]);
                                    let info = if o.kind == "finger" {
                                        tx.tv("joint.infoFinger", &[("n", segs.to_string()), ("s", fix(o.width / segs, 2)), ("b", n(&r["bones"]).to_string())])
                                    } else {
                                        tx.tv("joint.infoDove", &[("n", segs.to_string())])
                                    };
                                    let how = t(if o.kind == "finger" { "joint.howFinger" } else { "joint.howDove" });
                                    view! { <div>{info}</div><div>{how}</div> }
                                })
                            }}</div>
                            <div id="jt-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (_, r) = result.get();
                                let warn: Vec<String> = r.map(|r| r["warnings"].as_array().cloned().unwrap_or_default().iter().filter_map(|k| k.as_str().map(|k| t(k))).collect()).unwrap_or_default();
                                warn.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="jt-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="jt-ok" class="btn-primary" prop:disabled=move || !ok() on:click=move |_| place()>{format!("✔ {}", t("joint.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
