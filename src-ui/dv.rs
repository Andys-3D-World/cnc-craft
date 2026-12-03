//! FACHTEILER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/dividerGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, ein- und ausgeblendete Felder, „Maße der letzten Box“, Vorschau: Einsatz von oben mit Fachmaßen und
//! die Teile wie aufs Bett), Rechnung aus slotparts.rs. „Aufs Bett“ gibt Werte und Ergebnis an das Fenster zurück – das legt
//! die Teile in die Zeichnung.
use crate::dlg::{self, fix, num, Texts};
use crate::jsmath::{js_num, to_fixed};
use crate::slotparts::{divider, DividerOptions};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::prelude::*;

type XY = [f64; 2];

const OUTERS: [&str; 3] = ["none", "frame", "tray"];
const RELIEFS: [&str; 3] = ["dogbone", "tbone", "none"];

/// Werte des Fensters (DividerOptions in divider.ts) – eigene Fassung mit Vergleich und Ausgabe, gerechnet wird mit slotparts.rs
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    width: f64,
    depth: f64,
    height: f64,
    outside: bool,
    wall: f64,
    thickness: f64,
    cols: f64,
    rows: f64,
    col_sizes: String,
    row_sizes: String,
    clearance: f64,
    gap: f64,
    kerf: f64,
    tool: f64,
    relief: String,
    divider_height: f64,
    outer: String,
}

/// Maße der letzten Box (fromBox in divider.ts, vom Fenster gerechnet)
#[derive(Deserialize, Clone, Copy)]
struct BoxSize {
    width: f64,
    depth: f64,
    height: f64,
    thickness: f64,
}

/// was das Fenster außerdem weiß
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ctx {
    mill: bool,
    tool_d: f64,
    bed_w: f64,
    bed_h: f64,
    #[serde(rename = "box")]
    last_box: Option<BoxSize>,
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(n).collect()).unwrap_or_default()
}
/// String(Number(v.toFixed(n))) wie f() in dividerGen.ts
fn f(v: f64, d: usize) -> String {
    fix(v, d)
}
/// Abstand der Teile auf dem Bett: der Fräser muss zwischen ihnen durchpassen (gapFor)
fn gap_for(o: &Opts) -> f64 {
    (2.0 * o.tool + 1.0).max(6.0)
}

/// Teile in Reihen (Bettbreite) wie layoutParts in shelf.ts
fn layout(parts: &[Value], max_w: f64, gap: f64) -> (Vec<XY>, f64, f64) {
    let (mut at, mut x, mut y, mut row_h, mut w) = (vec![], 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for p in parts {
        let (sw, sh) = (n(&p["w"]), n(&p["h"]));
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

fn parts_of(r: &Value) -> Vec<Value> {
    r["parts"].as_array().cloned().unwrap_or_default()
}
fn errors_of(r: &Value) -> Vec<Value> {
    r["errors"].as_array().cloned().unwrap_or_default()
}

/// Meldung {key, vars} aus slotparts.rs in Text (msg() in dividerGen.ts)
fn msg(tx: &Texts, m: &Value) -> String {
    let key = m["key"].as_str().unwrap_or_default();
    let vars: Vec<(&str, String)> = m["vars"]
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.as_str(), v.as_f64().map(js_num).unwrap_or_else(|| v.as_str().unwrap_or_default().to_string()))).collect())
        .unwrap_or_default();
    if vars.is_empty() { tx.t(key) } else { tx.tv(key, &vars) }
}

/// Vorschau wie previewSvg() in dividerGen.ts: links der Einsatz von oben (mit Fachmaßen), rechts die Teile wie auf dem Bett
fn preview_svg(r: &Value, o: &Opts, bed_w: f64) -> String {
    let parts = parts_of(r);
    let (at, lw, lh) = layout(&parts, bed_w, gap_for(o));
    let framed = o.outer != "none";
    let th = o.thickness;
    let (iw, id) = (n(&r["inner"]["w"]), n(&r["inner"]["d"]));
    let fw = iw + if framed { 2.0 * th } else { 0.0 };
    let fh = id + if framed { 2.0 * th } else { 0.0 };
    let gap = fw.max(fh) * 0.12;
    let w = fw + gap + lw;
    let h = fh.max(lh);
    let pad = w.max(h) * 0.03 + 1.0;
    let sw = to_fixed(w.max(h) / 500.0, 2);
    let x_ = |x: f64| to_fixed(x + pad, 2);
    let y_ = |y: f64| to_fixed(h - y + pad, 2);
    let rc = |x: f64, y: f64, rw: f64, rh: f64, fill: &str, stroke: &str| {
        format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw}\"/>",
            x_(x),
            y_(y + rh),
            to_fixed(rw, 2),
            to_fixed(rh, 2)
        )
    };
    let off = if framed { th } else { 0.0 };
    let mut plan = rc(0.0, 0.0, fw, fh, "rgba(168,116,63,0.14)", if framed { "#ffd28a" } else { "#8a7a60" });
    if framed {
        for (x, y, rw, rh) in [(0.0, 0.0, fw, th), (0.0, fh - th, fw, th), (0.0, 0.0, th, fh), (fw - th, 0.0, th, fh)] {
            plan.push_str(&rc(x, y, rw, rh, "#a8743f", "#ffd28a"));
        }
    }
    for y in nums(&r["yLines"]) {
        plan.push_str(&rc(off, off + y - th / 2.0, iw, th, "#c98a4b", "#ffd28a"));
    }
    for x in nums(&r["xLines"]) {
        plan.push_str(&rc(off + x - th / 2.0, off, th, id, "#a8743f", "#ffd28a"));
    }
    // Fachmaße: oben quer, links hoch – nur wenn die Zahl hineinpasst
    let fs = fw.min(fh) / 18.0;
    let label = |x: f64, y: f64, s: String| {
        format!(
            "<text x=\"{}\" y=\"{}\" fill=\"#e8e0d0\" font-size=\"{}\" text-anchor=\"middle\" dominant-baseline=\"middle\">{s}</text>",
            x_(x),
            y_(y),
            to_fixed(fs, 2)
        )
    };
    let (cols, rows) = (nums(&r["colSizes"]), nums(&r["rowSizes"]));
    let last_row = rows.last().copied().unwrap_or(f64::NAN);
    let mut cx = 0.0;
    for &c in &cols {
        if c > fs * 2.2 {
            plan.push_str(&label(off + cx + c / 2.0, off + id - last_row.min(fs), f(c, 1)));
        }
        cx += c + th;
    }
    let first_col = cols.first().copied().unwrap_or(f64::NAN);
    let mut cy = 0.0;
    for &c in &rows {
        if c > fs * 1.5 && first_col > fs * 2.2 {
            plan.push_str(&label(off + first_col / 2.0, off + cy + c / 2.0, f(c, 1)));
        }
        cy += c + th;
    }
    let mut body = String::new();
    for (i, p) in parts.iter().enumerate() {
        let a = at[i];
        let mut d = String::new();
        for poly in p["area"].as_array().into_iter().flatten() {
            for rg in poly.as_array().into_iter().flatten() {
                for (k, q) in rg.as_array().into_iter().flatten().enumerate() {
                    d.push_str(&format!("{}{},{}", if k > 0 { "L" } else { "M" }, x_(n(&q[0]) + a[0] + fw + gap), y_(n(&q[1]) + a[1])));
                }
                d.push('Z');
            }
        }
        let color = match p["kind"].as_str().unwrap_or_default() {
            "long" => "#c98a4b",
            "cross" => "#a8743f",
            "base" => "#7d6a4e",
            _ => "#b5803f",
        };
        body.push_str(&format!("<path d=\"{d}\" fill=\"{color}\" fill-rule=\"evenodd\" stroke=\"#ffd28a\" stroke-width=\"{sw}\"/>"));
    }
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:280px;\">{plan}{body}</svg>",
        to_fixed(w + 2.0 * pad, 2),
        to_fixed(h + 2.0 * pad, 2)
    )
}

/// Info und Hinweise wie showResult() in dividerGen.ts (bei Fehlern: nur die Fehler als Hinweise)
fn notes(tx: &Texts, r: &Value, o: &Opts, bed: (f64, f64)) -> (Vec<String>, Vec<String>) {
    let errors = errors_of(r);
    if !errors.is_empty() {
        return (vec![], errors.iter().map(|e| msg(tx, e)).collect());
    }
    let parts = parts_of(r);
    let (_, lw, lh) = layout(&parts, bed.0, gap_for(o));
    let uniform = o.col_sizes.trim().is_empty() && o.row_sizes.trim().is_empty();
    let (cols, rows) = (nums(&r["colSizes"]), nums(&r["rowSizes"]));
    let cells = if uniform {
        tx.tv("div.infoCell", &[("w", f(cols.first().copied().unwrap_or(f64::NAN), 1)), ("d", f(rows.first().copied().unwrap_or(f64::NAN), 1))])
    } else {
        tx.tv("div.infoCells", &[("n", js_num((cols.len() * rows.len()) as f64))])
    };
    let info = vec![
        format!(
            "{} · {cells}",
            tx.tv("div.info", &[
                ("n", js_num(parts.len() as f64)),
                ("h", f(n(&r["partH"]), 1)),
                ("s", f(n(&r["slotDepth"]), 1)),
                ("w", f(lw, 0)),
                ("d", f(lh, 0)),
            ])
        ),
        tx.t("div.how"),
    ];
    let mut warn: Vec<String> = r["warnings"].as_array().into_iter().flatten().map(|m| msg(tx, m)).collect();
    if lw > bed.0 + 1e-6 || lh > bed.1 + 1e-6 {
        warn.push(tx.tv("div.warnBed", &[("w", f(bed.0, 0)), ("h", f(bed.1, 0))]));
    }
    (info, warn)
}

/// Fenster öffnen. settings: Werte (DividerOptions), ctx: {mill, toolD, bedW, bedH, box: Maße der letzten Box oder null},
/// done: wird mit {"o": DividerOptions, "r": Ergebnis von slotparts::divider} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_divider_dialog(texts: &str, settings: &str, ctx: &str, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let bed = (ctx.bed_w, ctx.bed_h);
    let last_box = ctx.last_box;
    let sig = |v: f64| signal(js_num(v));
    let (w, set_w) = sig(init.width);
    let (d, set_d) = sig(init.depth);
    let (h, set_h) = sig(init.height);
    let (wall, set_wall) = sig(init.wall);
    let (th, set_th) = sig(init.thickness);
    let (cols, set_cols) = sig(init.cols);
    let (rows, set_rows) = sig(init.rows);
    let (dh, set_dh) = sig(init.divider_height);
    let (cl, set_cl) = sig(init.clearance);
    let (gap, set_gap) = sig(init.gap);
    let (kerf, set_kerf) = sig(init.kerf);
    let (tool, set_tool) = sig(ctx.tool_d);
    let (cs, set_cs) = signal(init.col_sizes.clone());
    let (rs, set_rs) = signal(init.row_sizes.clone());
    let (size, set_size) = signal(if init.outside { "out" } else { "in" }.to_string());
    let (outer, set_outer) = signal(init.outer.clone());
    let (by, set_by) = signal(if ctx.mill { "mill" } else { "laser" }.to_string());
    let (relief, set_relief) = signal(init.relief.clone());
    // Grenzen und Vorgaben wie read() in dividerGen.ts
    let read = move || {
        let milling = by.get() == "mill";
        Opts {
            width: num(&w.get(), 0.0, 0.0, 5000.0),
            depth: num(&d.get(), 0.0, 0.0, 5000.0),
            height: num(&h.get(), 0.0, 0.0, 2000.0),
            outside: size.get() == "out",
            wall: num(&wall.get(), 0.0, 0.0, 200.0),
            thickness: num(&th.get(), 0.0, 0.0, 100.0),
            cols: num(&cols.get(), 1.0, 1.0, 100.0).round(),
            rows: num(&rows.get(), 1.0, 1.0, 100.0).round(),
            col_sizes: cs.get(),
            row_sizes: rs.get(),
            clearance: num(&cl.get(), 0.0, 0.0, 5.0),
            gap: num(&gap.get(), 0.0, 0.0, 20.0),
            kerf: if milling { 0.0 } else { num(&kerf.get(), 0.0, 0.0, 5.0) },
            tool: if milling { num(&tool.get(), 0.0, 0.0, 50.0) } else { 0.0 },
            relief: relief.get(),
            divider_height: num(&dh.get(), 0.0, 0.0, 2000.0),
            outer: outer.get(),
        }
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = serde_json::to_value(&o).ok().and_then(|v| serde_json::from_value::<DividerOptions>(v).ok()).and_then(|x| divider(&x).ok());
        (o, r)
    });
    let ok = move || result.get().1.map(|r| errors_of(&r).is_empty()).unwrap_or(false);
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r else { return };
        if !errors_of(&r).is_empty() {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let from_box = move || {
        let Some(b) = last_box else { return };
        set_w.set(f(b.width, 2));
        set_d.set(f(b.depth, 2));
        set_h.set(f(b.height, 2));
        set_th.set(f(b.thickness, 2));
        set_size.set("in".into());
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, unit: &'static str, cls: &'static str, val: ReadSignal<String>, set: WriteSignal<String>, off: Signal<bool>, vis: Signal<bool>| {
        view! {
            <label class=if cls.is_empty() { "dlg-row".to_string() } else { format!("dlg-row {cls}") } style=move || if vis.get() { "" } else { "display:none" }><span>{t(key)}</span><span class="dlg-num">
                <input id=id type="number" min=min step=step prop:value=move || val.get() prop:disabled=move || off.get()
                    on:input=move |ev| set.set(event_target_value(&ev)) /><em>{unit}</em>
            </span></label>
        }
    };
    let never = Signal::derive(|| false);
    let always = Signal::derive(|| true);
    let txt_row = move |id: &'static str, key: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <input id=id type="text" maxlength="200" placeholder="40; 60; *" style="width:110px;" prop:value=move || val.get()
                    on:input=move |ev| set.set(event_target_value(&ev)) /></label>
        }
    };
    let sel_row = move |id: &'static str, key: &'static str, cls: &'static str, opts: Vec<(String, String)>, val: ReadSignal<String>, set: WriteSignal<String>, vis: Signal<bool>| {
        view! {
            <label class=if cls.is_empty() { "dlg-row".to_string() } else { format!("dlg-row {cls}") } style=move || if vis.get() { "" } else { "display:none" }><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| { let v2 = v.clone(); view! { <option value=v selected=move || val.get() == v2>{l}</option> } }).collect_view()}
                </select>
            </label>
        }
    };
    let pairs = move |list: &[(&str, &str)]| list.iter().map(|(v, k)| (v.to_string(), t(k))).collect::<Vec<_>>();
    let wall_on = Signal::derive(move || size.get() == "out" && outer.get() == "none");
    let gap_on = Signal::derive(move || outer.get() == "none");
    let mill_on = Signal::derive(move || by.get() == "mill");
    let laser_on = Signal::derive(move || by.get() != "mill");
    let cols_off = Signal::derive(move || !cs.get().trim().is_empty());
    let rows_off = Signal::derive(move || !rs.get().trim().is_empty());
    let box_tip = t(if last_box.is_some() { "div.fromBoxTip" } else { "div.fromBoxNone" });
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="divider-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("div.title")}</h3>
                    <div class="dlg-hint">{t("div.desc")}</div>
                    <div style="display:grid;grid-template-columns:340px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields" style="max-height:62vh;overflow:auto;">
                            {sel_row("dv-size", "div.sizeMode", "", pairs(&[("in", "div.inside"), ("out", "div.outside")]), size, set_size, always)}
                            {num_row("dv-w", "div.width", "1", "1", "mm", "", w, set_w, never, always)}
                            {num_row("dv-d", "div.depth", "1", "1", "mm", "", d, set_d, never, always)}
                            {num_row("dv-h", "div.height", "1", "1", "mm", "", h, set_h, never, always)}
                            {num_row("dv-wall", "div.wall", "0.5", "0", "mm", "dv-wall-row", wall, set_wall, never, wall_on)}
                            <button id="dv-frombox" type="button" class="btn-secondary" style="width:100%;margin:2px 0 6px;" prop:disabled=last_box.is_none()
                                title=box_tip on:click=move |_| from_box()>{format!("📦 {}", t("div.fromBox"))}</button>
                            {num_row("dv-t", "div.thickness", "0.1", "0.5", "mm", "", th, set_th, never, always)}
                            {num_row("dv-c", "div.cols", "1", "1", "", "", cols, set_cols, cols_off, always)}
                            {txt_row("dv-cs", "div.colSizes", cs, set_cs)}
                            {num_row("dv-r", "div.rows", "1", "1", "", "", rows, set_rows, rows_off, always)}
                            {txt_row("dv-rs", "div.rowSizes", rs, set_rs)}
                            {num_row("dv-dh", "div.dividerHeight", "1", "0", "mm", "", dh, set_dh, never, always)}
                            {sel_row("dv-outer", "div.outer", "", OUTERS.iter().map(|k| (k.to_string(), t(&format!("div.outer.{k}")))).collect(), outer, set_outer, always)}
                            {num_row("dv-cl", "div.clearance", "0.05", "0", "mm", "", cl, set_cl, never, always)}
                            {num_row("dv-gap", "div.gap", "0.1", "0", "mm", "dv-gap-row", gap, set_gap, never, gap_on)}
                            {sel_row("dv-by", "div.cutBy", "", pairs(&[("laser", "div.cutBy.laser"), ("mill", "div.cutBy.mill")]), by, set_by, always)}
                            {num_row("dv-k", "div.kerf", "0.01", "0", "mm", "dv-laser", kerf, set_kerf, never, laser_on)}
                                {num_row("dv-tool", "div.tool", "0.1", "0.1", "mm", "dv-mill", tool, set_tool, never, mill_on)}
                                {sel_row("dv-rel", "joint.relief", "dv-mill", RELIEFS.iter().map(|k| (k.to_string(), t(&format!("joint.relief.{k}")))).collect(), relief, set_relief, mill_on)}
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="dv-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || {
                                let (o, r) = result.get();
                                r.filter(|r| errors_of(r).is_empty()).map(|r| preview_svg(&r, &o, bed.0)).unwrap_or_default()
                            }></div>
                            <div id="dv-info" class="dlg-hint">{move || {
                                let (o, r) = result.get();
                                r.map(|r| notes(&tx, &r, &o, bed).0.into_iter().map(|s| view! { <div>{s}</div> }).collect_view())
                            }}</div>
                            <div id="dv-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || {
                                let (o, r) = result.get();
                                r.map(|r| notes(&tx, &r, &o, bed).1.into_iter().map(|s| view! { <div>{s}</div> }).collect_view())
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="dv-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="dv-ok" class="btn-primary" prop:disabled=move || !ok() on:click=move |_| place()>{format!("✔ {}", t("div.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
