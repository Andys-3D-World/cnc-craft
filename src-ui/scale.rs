//! LINEAL / WINKELMESSER / ZIFFERBLATT ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/scaleGen.ts`
//! (Klassen, Kennungen, Grenzen beim Einlesen, Vorschau), Rechnung aus generators.rs. „Aufs Bett“ gibt Werte und Ergebnis
//! an das Fenster zurück – das setzt die Zahlen in Einzellinien-Schrift und legt alles in die Zeichnung.
use crate::dlg::{self, fix, num, Texts};
use crate::generators::{scale, ScaleOptions, ScaleResult, XY};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;

const KINDS: [&str; 3] = ["ruler", "protractor", "clock"];
const NUMERALS: [&str; 3] = ["arabic", "roman", "none"];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Vorschau wie previewSvg() in scaleGen.ts
fn preview_svg(r: &ScaleResult) -> String {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for [x, y] in &r.outline {
        x0 = x0.min(*x);
        x1 = x1.max(*x);
        y0 = y0.min(*y);
        y1 = y1.max(*y);
    }
    let pad = (x1 - x0).max(y1 - y0) * 0.04 + 1.0;
    let fx = |x: f64| format!("{:.2}", x - x0 + pad);
    let fy = |y: f64| format!("{:.2}", y1 - y + pad);
    let path = |pts: &[XY], close: bool| {
        let mut s = String::new();
        for (i, [x, y]) in pts.iter().enumerate() {
            s.push_str(&format!("{}{},{}", if i > 0 { "L" } else { "M" }, fx(*x), fy(*y)));
        }
        if close {
            s.push('Z');
        }
        s
    };
    let sw = (x1 - x0).max(y1 - y0) / 600.0;
    let txt: String = r.labels.iter().map(|l| {
        format!(
            "<text x=\"{x}\" y=\"{y}\" font-size=\"{:.2}\" text-anchor=\"middle\" dominant-baseline=\"central\"\n    transform=\"rotate({:.2} {x} {y})\" fill=\"#3a2412\" font-family=\"sans-serif\">{}</text>",
            l.h * 1.35, -l.angle * 180.0 / std::f64::consts::PI + 0.0, esc(&l.text), x = fx(l.x), y = fy(l.y)
        )
    }).collect();
    let holes: String = r.holes.iter().map(|h| path(h, true)).collect();
    let ticks: String = r.ticks.iter().map(|t| path(t, false)).collect();
    format!(
        "<svg viewBox=\"0 0 {:.2} {:.2}\" style=\"width:100%;height:280px;\">\n    <path d=\"{}{}\" fill=\"#c98a4b\" fill-rule=\"evenodd\" stroke=\"#ffd28a\" stroke-width=\"{:.2}\"/>\n    <path d=\"{}\" stroke=\"#3a2412\" stroke-width=\"{:.2}\" fill=\"none\"/>{}</svg>",
        x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad, path(&r.outline, true), holes, sw, ticks, sw * 1.4, txt
    )
}

/// Fenster öffnen. settings: gespeicherte Werte (ScaleOptions), done: wird mit {"o": ScaleOptions, "r": ScaleResult} gerufen
#[wasm_bindgen]
pub fn open_scale_dialog(texts: &str, settings: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: ScaleOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let sig = |v: f64| signal(v.to_string());
    let (len, set_len) = sig(init.length);
    let (wd, set_wd) = sig(init.width);
    let (hole, set_hole) = sig(init.hole_d);
    let (rad, set_rad) = sig(init.radius);
    let (dia, set_dia) = sig(init.diameter);
    let (ch, set_ch) = sig(init.center_hole);
    let (th, set_th) = sig(init.text_h);
    let (kind, set_kind) = signal(init.kind.clone());
    let (unit, set_unit) = signal(init.unit.clone());
    let (numerals, set_numerals) = signal(init.numerals.clone());
    // Vorgaben wie DEF in scaleGen.ts
    let read = move || {
        let u = if unit.get() == "inch" { "inch" } else { "mm" };
        ScaleOptions {
            kind: kind.get(),
            unit: u.to_string(),
            numerals: numerals.get(),
            length: num(&len.get(), 150.0, 1.0, if u == "inch" { 120.0 } else { 3000.0 }),
            width: num(&wd.get(), 25.0, 8.0, 300.0),
            hole_d: num(&hole.get(), 0.0, 0.0, 50.0),
            radius: num(&rad.get(), 60.0, 20.0, 1000.0),
            diameter: num(&dia.get(), 200.0, 40.0, 2000.0),
            center_hole: num(&ch.get(), 0.0, 0.0, 100.0),
            text_h: num(&th.get(), 3.0, 1.0, 200.0),
        }
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = scale(&o);
        (o, r)
    });
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, unit_id: Option<&'static str>, val: ReadSignal<String>, set: WriteSignal<String>| {
        let unit_text = move || if unit_id.is_some() && unit.get() == "inch" { "in" } else { "mm" };
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) />
                <em id=unit_id>{unit_text}</em>
            </span></label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, opts: Vec<(&'static str, String)>, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| view! { <option value=v selected=move || val.get() == v>{l}</option> }).collect_view()}
                </select>
            </label>
        }
    };
    let show = move |k: &'static str| move || if kind.get() == k { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="scale-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(780px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("scale.title")}</h3>
                    <div class="dlg-hint">{t("scale.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {sel_row("sc-kind", "scale.kind", KINDS.iter().map(|k| (*k, t(&format!("scale.kind.{k}")))).collect(), kind, set_kind)}
                            <div class="sc-k-ruler" style=show("ruler")>
                                {sel_row("sc-unit", "scale.unit", vec![("mm", "mm / cm".to_string()), ("inch", t("scale.inch"))], unit, set_unit)}
                                {num_row("sc-len", "scale.length", "1", "1", Some("sc-len-unit"), len, set_len)}
                                {num_row("sc-w", "scale.width", "1", "8", None, wd, set_wd)}
                                {num_row("sc-hole", "scale.holeD", "0.5", "0", None, hole, set_hole)}
                            </div>
                            <div class="sc-k-protractor" style=show("protractor")>{num_row("sc-r", "scale.radius", "1", "20", None, rad, set_rad)}</div>
                            <div class="sc-k-clock" style=show("clock")>
                                {num_row("sc-d", "scale.diameter", "1", "40", None, dia, set_dia)}
                                {sel_row("sc-num", "scale.numerals", NUMERALS.iter().map(|n| (*n, t(&format!("scale.numerals.{n}")))).collect(), numerals, set_numerals)}
                                {num_row("sc-ch", "scale.centerHole", "0.5", "0", None, ch, set_ch)}
                            </div>
                            {num_row("sc-th", "scale.textH", "0.5", "1", None, th, set_th)}
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="sc-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || { let (_, r) = result.get(); preview_svg(&r) }></div>
                            <div id="sc-info" class="dlg-hint">{move || { let (_, r) = result.get(); tx.tv("scale.info", &[("w", fix(r.w, 1)), ("h", fix(r.h, 1)), ("n", r.ticks.len().to_string())]) }}</div>
                            <div id="sc-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (_, r) = result.get();
                                r.warnings.iter().map(|k| view! { <div>{t(k)}</div> }).collect_view()
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="sc-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="sc-ok" class="btn-primary" on:click=move |_| place()>{format!("✔ {}", t("scale.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
