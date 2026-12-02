//! FLEX-SCHARNIER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/hingeGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, Vorschau, Vorschlag aus der Materialdicke), Rechnung aus generators.rs. „Aufs Bett“ gibt Werte und
//! Ergebnis an das Fenster zurück – das legt Platte und Schnitte in die Zeichnung.
use crate::dlg::{self, fix, num, Texts};
use crate::generators::{living_hinge, suggest_for_thickness, HingeOptions, HingeResult, XY};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

const PATTERNS: [&str; 3] = ["lines", "wave", "slots"];

/// Vorschau wie previewSvg() in hingeGen.ts
fn preview_svg(r: &HingeResult, o: &HingeOptions) -> String {
    let (w, h) = (o.width, o.height);
    let pad = w.max(h) * 0.04 + 1.0;
    let xy = |p: &XY| format!("{:.2},{:.2}", p[0] + pad, h - p[1] + pad);
    let sw = w.max(h) / 500.0;
    let lines: String = r.lines.iter().map(|l| {
        let mut s: String = l.pts.iter().enumerate().map(|(i, p)| format!("{}{}", if i > 0 { "L" } else { "M" }, xy(p))).collect();
        if l.closed {
            s.push('Z');
        }
        s
    }).collect();
    let zone = format!(r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#ffffff10"/>"##, r.x0 + pad, pad, r.x1 - r.x0, h);
    let panel = match &r.outline {
        Some(out) => {
            let d: String = out.iter().enumerate().map(|(i, p)| format!("{}{}", if i > 0 { "L" } else { "M" }, xy(p))).collect();
            format!(r##"<path d="{d}Z" fill="#c98a4b" stroke="#ffd28a" stroke-width="{:.2}"/>"##, sw)
        }
        None => format!(r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="none" stroke="#ffffff44" stroke-width="{:.2}" stroke-dasharray="{:.2}"/>"##, pad, pad, w, h, sw, sw * 6.0),
    };
    format!(
        "<svg viewBox=\"0 0 {:.2} {:.2}\" style=\"width:100%;height:280px;\">{panel}{zone}\n    <path d=\"{lines}\" fill=\"none\" stroke=\"#3a2412\" stroke-width=\"{:.2}\" stroke-linecap=\"round\"/></svg>",
        w + 2.0 * pad, h + 2.0 * pad, sw * 1.2
    )
}

/// Fenster öffnen. settings: gespeicherte Werte (HingeOptions), mill: Fräse eingestellt, tool_d: Fräser-Ø (sonst NaN),
/// done: wird mit {"o": HingeOptions, "r": HingeResult} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_hinge_dialog(texts: &str, settings: &str, mill: bool, tool_d: f64, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: HingeOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let sig = |v: f64| signal(v.to_string());
    let (w, set_w) = sig(init.width);
    let (hh, set_h) = sig(init.height);
    let (len, set_len) = sig(init.length);
    let (sp, set_sp) = sig(init.spacing);
    let (cut, set_cut) = sig(init.cut);
    let (br, set_br) = sig(init.bridge);
    let (amp, set_amp) = sig(init.amplitude);
    let (slw, set_slw) = sig(init.slot_width);
    let (th, set_th) = sig(init.thickness);
    let (pat, set_pat) = signal(init.pattern.clone());
    let (panel, set_panel) = signal(init.panel);
    // Vorgaben wie DEF in hingeGen.ts
    let read = move || HingeOptions {
        pattern: pat.get(),
        panel: panel.get(),
        width: num(&w.get(), 200.0, 10.0, 3000.0),
        height: num(&hh.get(), 100.0, 10.0, 3000.0),
        length: num(&len.get(), 60.0, 2.0, 3000.0),
        spacing: num(&sp.get(), 1.8, 0.3, 50.0),
        cut: num(&cut.get(), 18.0, 2.0, 1000.0),
        bridge: num(&br.get(), 3.0, 0.3, 100.0),
        amplitude: num(&amp.get(), 0.9, 0.1, 20.0),
        slot_width: num(&slw.get(), 0.8, 0.1, 20.0),
        thickness: num(&th.get(), 3.0, 0.3, 50.0),
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = living_hinge(&o);
        (o, r)
    });
    let suggest = move || {
        let s = suggest_for_thickness(result.get_untracked().0.thickness);
        let v = |k: &str| s[k].as_f64().map(|x| x.to_string()).unwrap_or_default();
        set_sp.set(v("spacing"));
        set_cut.set(v("cut"));
        set_br.set(v("bridge"));
        set_amp.set(v("amplitude"));
        set_slw.set(v("slotWidth"));
    };
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        if r.lines.is_empty() {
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
    let only = move |p: &'static str| move || if pat.get() == p { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="hinge-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(780px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("hinge.title")}</h3>
                    <div class="dlg-hint">{t("hinge.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            <label class="dlg-row"><span>{t("hinge.pattern")}</span>
                                <select id="hg-pat" style="width:auto;max-width:190px;" prop:value=move || pat.get() on:change=move |ev| set_pat.set(event_target_value(&ev))>
                                    {PATTERNS.iter().map(|v| view! { <option value=*v selected=move || pat.get() == *v>{t(&format!("hinge.pattern.{v}"))}</option> }).collect_view()}
                                </select></label>
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("hinge.panel")}</span>
                                <input id="hg-panel" type="checkbox" style="width:auto;" prop:checked=move || panel.get() on:change=move |ev| set_panel.set(event_target_checked(&ev)) /></label>
                            {num_row("hg-w", "hinge.width", "1", "10", w, set_w)}
                            {num_row("hg-h", "hinge.height", "1", "10", hh, set_h)}
                            {num_row("hg-len", "hinge.length", "1", "2", len, set_len)}
                            {num_row("hg-t", "hinge.thickness", "0.1", "0.3", th, set_th)}
                            <div class="dlg-row"><span></span><button id="hg-suggest" class="btn-secondary" style="width:auto;" on:click=move |_| suggest()>{t("hinge.suggest")}</button></div>
                            {num_row("hg-s", "hinge.spacing", "0.1", "0.3", sp, set_sp)}
                            {num_row("hg-c", "hinge.cut", "0.5", "2", cut, set_cut)}
                            {num_row("hg-b", "hinge.bridge", "0.1", "0.3", br, set_br)}
                            <div class="hg-only-wave" style=only("wave")>{num_row("hg-a", "hinge.amplitude", "0.1", "0.1", amp, set_amp)}</div>
                            <div class="hg-only-slots" style=only("slots")>{num_row("hg-sw", "hinge.slotWidth", "0.05", "0.1", slw, set_slw)}</div>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="hg-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || { let (o, r) = result.get(); preview_svg(&r, &o) }></div>
                            <div id="hg-info" class="dlg-hint">{move || {
                                let (_, r) = result.get();
                                let a = tx.tv("hinge.info", &[("n", r.columns.to_string()), ("cuts", r.lines.len().to_string()), ("len", fix(r.cut_length / 1000.0, 2))]);
                                let b = tx.tv("hinge.bend", &[("r90", fix(r.radius90, 1)), ("r180", fix(r.radius180, 1))]);
                                view! { <div>{a}</div><div>{b}</div> }
                            }}</div>
                            <div id="hg-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (o, r) = result.get();
                                let mut warn: Vec<String> = r.warnings.iter().map(|k| t(k)).collect();
                                if mill {
                                    warn.push(t("hinge.millNote"));
                                    if tool_d.is_finite() && o.spacing - tool_d < 1.0 {
                                        warn.push(tx.tv("hinge.warnTool", &[("tool", fix(tool_d, 2)), ("s", fix(o.spacing, 1))]));
                                    }
                                }
                                warn.into_iter().map(|s| view! { <div>{s}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="hg-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="hg-ok" class="btn-primary" prop:disabled=move || result.get().1.lines.is_empty() on:click=move |_| place()>{format!("✔ {}", t("hinge.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
