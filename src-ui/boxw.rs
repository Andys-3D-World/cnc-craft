//! BOX-GENERATOR ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/boxGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, ein- und ausgeblendete Felder je Art, Prüfungen, Vorschau der Platten), Rechnung aus boxgen.rs.
//! Die 3D-Ansicht zeichnet weiter das Fenster (box3d.ts): `host.mk3d(canvas)` gibt eine Funktion `(panelsJson, t, explode)`
//! zurück, `host.saveView(mode)` merkt sich „2d“/„3d“. „Aufs Bett“ gibt Werte und Platten zurück – das Fenster legt sie
//! in die Zeichnung.
use crate::boxgen::{box_panels, dice_angle, dice_min_height, outer_size, BoxOptions, Panel};
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use leptos::html::Canvas;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

/// Auswahlliste nach Gruppen wie BOX_GROUPS in box.ts (jede Art genau einmal)
const GROUPS: [(&str, &[&str]); 5] = [
    ("plain", &["closed", "open", "handle", "planter", "scoop"]),
    ("lids", &["lidbox", "pulltop", "slide", "hingetop", "hingeduo"]),
    ("inside", &["tray", "traylid", "jewel", "drawer", "cabinet", "shelf", "slidebook"]),
    ("round", &["flex", "flexcup", "hex"]),
    ("special", &["lantern", "coin", "tissue", "bird", "dice", "money"]),
];
const LIDDED: [&str; 5] = ["closed", "lantern", "coin", "tissue", "bird"];

fn is_flex(ty: &str) -> bool {
    ty == "flex" || ty == "flexcup"
}

/// Werte des Fensters (BoxOptions in box.ts) – mit Vergleich und Ausgabe; gerechnet wird mit boxgen::BoxOptions
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Opts {
    w: f64,
    d: f64,
    h: f64,
    inner: bool,
    t: f64,
    finger: f64,
    lid: bool,
    kerf: f64,
    #[serde(rename = "type")]
    kind: String,
    nx: f64,
    ny: f64,
    overhang: f64,
    shelves: f64,
    radius: f64,
    sides: f64,
    tool: f64,
}
impl Opts {
    fn calc(&self) -> BoxOptions {
        BoxOptions {
            w: self.w,
            d: self.d,
            h: self.h,
            inner: self.inner,
            t: self.t,
            finger: self.finger,
            lid: self.lid,
            kerf: self.kerf,
            kind: Some(self.kind.clone()),
            nx: Some(self.nx),
            ny: Some(self.ny),
            overhang: Some(self.overhang),
            shelves: Some(self.shelves),
            radius: Some(self.radius),
            sides: Some(self.sides),
            tool: Some(self.tool),
        }
    }
}

/// Prüfungen der Maße ohne Platten – wie validSizes in boxGen.ts
fn valid_sizes(b: &Opts) -> bool {
    if !(b.t > 0.0) {
        return false;
    }
    let ty = b.kind.as_str();
    if ty == "money" {
        return if !b.inner { b.w.min(b.h) > 12.0 * b.t.max(3.0) } else { b.w.min(b.h) > 20.0 };
    }
    if b.w.min(b.d).min(b.h) <= if b.inner { 0.0 } else { 3.0 * b.t } {
        return false;
    }
    let (_, _, hh) = outer_size(&b.calc());
    if b.tool > 0.67 * b.t {
        return false;
    }
    if (ty == "hingetop" || ty == "hingeduo") && hh < 6.0 * b.t {
        return false;
    }
    if ty == "jewel" && hh < 9.0 * b.t + 3.0 {
        return false;
    }
    if ty == "slide" && hh < 6.0 * b.t + 2.0 {
        return false;
    }
    if is_flex(ty) && hh < 6.0 * b.t.max(2.0) + 8.0 {
        return false;
    }
    true
}

/// Prüfungen mit den fertigen Platten – wie validPanels in boxGen.ts
fn valid_panels(b: &Opts, ps: &[Panel]) -> bool {
    let ty = b.kind.as_str();
    let has = |n: &str| ps.iter().any(|p| p.name == n);
    if (ty == "hingetop" || ty == "hingeduo" || ty == "jewel") && !has("hingeLid") {
        return false;
    }
    if ty == "hex" && !ps.iter().any(|p| p.name == "hexWall" && p.w >= 3.0 * b.t && p.h > 3.0 * b.t) {
        return false;
    }
    if ty == "dice" && ps.iter().filter(|p| p.name == "ramp").count() < 2 {
        return false;
    }
    if (ty == "cabinet" || ty == "slidebook") && !has("drPlate") {
        return false;
    }
    true
}

/// Platten nebeneinander (Reihen) wie layout() in boxGen.ts
pub(crate) fn layout(ps: &[Panel], gap: f64, max_w: f64) -> Vec<(f64, f64)> {
    let (mut x, mut y, mut row_h) = (0.0, 0.0, 0.0f64);
    let mut pos = Vec::with_capacity(ps.len());
    for p in ps {
        if x > 0.0 && x + p.w > max_w {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        pos.push((x, y));
        x += p.w + gap;
        row_h = row_h.max(p.h);
    }
    pos
}

/// 2D-Vorschau wie panelsPreview() in boxGen.ts: viewBox und Inhalt des SVG
pub(crate) fn preview(tx: &Texts, ps: &[Panel], row_w: f64) -> (String, String) {
    let pos = layout(ps, 4.0, row_w);
    let (mut ww, mut hh) = (0.0f64, 0.0f64);
    for (i, p) in ps.iter().enumerate() {
        ww = ww.max(pos[i].0 + p.w);
        hh = hh.max(pos[i].1 + p.h);
    }
    let mut s = String::new();
    for (i, p) in ps.iter().enumerate() {
        let (px, py) = pos[i];
        let ring = |pts: &[crate::boxgen::Pt2]| {
            let mut r = String::new();
            for (k, q) in pts.iter().enumerate() {
                r.push_str(&format!("{}{},{}", if k > 0 { "L" } else { "M" }, to_fixed(px + q.x, 2), to_fixed(py + p.h - q.y, 2)));
            }
            r.push('Z');
            r
        };
        let mut d = ring(&p.pts);
        for hl in p.holes.iter().flatten() {
            d.push_str(&ring(hl));
        }
        let ln: String = p.lines.iter().flatten().map(|l| { let r = ring(l); r[..r.len() - 1].to_string() }).collect();
        s.push_str(&format!(r#"<path d="{d}" fill-rule="evenodd" class="box-panel"/>"#));
        if !ln.is_empty() {
            s.push_str(&format!(r#"<path d="{ln}" class="box-cut"/>"#));
        }
        s.push_str(&format!(
            r#"<text x="{}" y="{}" class="box-lbl" style="font-size:{}px">{}</text>"#,
            js_num(px + p.w / 2.0),
            js_num(py + p.h / 2.0),
            js_num(4f64.max(p.w.min(p.h) / 6.0)),
            tx.t(&format!("box.p.{}", p.name))
        ));
    }
    (format!("-2 -2 {} {}", js_num(ww + 4.0), js_num(hh + 4.0)), s)
}

pub(crate) fn call(host: &JsValue, name: &str, args: &[JsValue]) -> Option<JsValue> {
    let f: js_sys::Function = js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()?;
    let arr: js_sys::Array = args.iter().collect();
    f.apply(host, &arr).ok()
}

/// Fenster öffnen. settings: Werte (BoxOptions), view: "2d" | "3d", host: {mk3d(canvas), saveView(mode)},
/// done: wird mit {"o": BoxOptions, "r": Platten} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_box_dialog(texts: &str, settings: &str, view: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let o: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let sig = |v: f64| signal(js_num(v));
    let (w, set_w) = sig(o.w);
    let (d, set_d) = sig(o.d);
    let (h, set_h) = sig(o.h);
    let (th, set_th) = sig(o.t);
    let (fi, set_fi) = sig(o.finger);
    let (nx, set_nx) = sig(o.nx);
    let (ny, set_ny) = sig(o.ny);
    let (ov, set_ov) = sig(o.overhang);
    let (sh, set_sh) = sig(o.shelves);
    let (rad, set_rad) = sig(o.radius);
    let (sides, set_sides) = sig(o.sides);
    let (tool, set_tool) = sig(o.tool);
    let (kerf, set_kerf) = sig(o.kerf);
    let (inner, set_inner) = signal(o.inner);
    let (kind, set_kind) = signal(if o.kind.is_empty() { "closed".to_string() } else { o.kind.clone() });
    let (mode, set_mode) = signal(if view == "3d" { "3d" } else { "2d" }.to_string());
    let (explode, set_explode) = signal("0".to_string());
    let def = o.clone();
    // wie read() in boxGen.ts: keine Zahl oder kleiner 0 = alter Wert
    let read = move || {
        let n = |s: ReadSignal<String>, dv: f64| {
            let v = num(&s.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
            if v.is_finite() && v >= 0.0 { v } else { dv }
        };
        let ty = kind.get();
        Opts {
            w: n(w, def.w),
            d: n(d, def.d),
            h: n(h, def.h),
            inner: inner.get(),
            t: n(th, def.t),
            finger: n(fi, def.finger),
            lid: LIDDED.contains(&ty.as_str()),
            kerf: n(kerf, def.kerf),
            nx: js_round(n(nx, def.nx)),
            ny: js_round(n(ny, def.ny)),
            overhang: n(ov, def.overhang),
            shelves: 20f64.min(js_round(n(sh, def.shelves))),
            radius: n(rad, def.radius),
            sides: 3f64.max(12f64.min(js_round(n(sides, def.sides)))),
            tool: if is_flex(&ty) || ty == "money" { 0.0 } else { n(tool, def.tool) },
            kind: ty,
        }
    };
    // Platten nur bei gültigen Maßen, und nur, wenn auch die fertigen Platten passen
    let result = Memo::new(move |_| {
        let b = read();
        let ps = if valid_sizes(&b) { Some(box_panels(&b.calc())).filter(|ps| valid_panels(&b, ps)) } else { None };
        (b, ps)
    });
    let info = move || {
        let (b, ps) = result.get();
        match ps {
            Some(ps) => {
                let (ow, od, oh) = outer_size(&b.calc());
                let mut s = tx.tv("box.info", &[("n", ps.len().to_string()), ("w", to_fixed(ow, 1)), ("d", to_fixed(od, 1)), ("h", to_fixed(oh, 1))]);
                if b.kind == "dice" {
                    let ramps = ps.iter().filter(|p| p.name == "ramp").count();
                    s.push_str(" · ");
                    s.push_str(&tx.tv("box.dice.angle", &[("a", js_num(js_round(dice_angle(&b.calc())))), ("n", ramps.to_string())]));
                }
                s
            }
            None => {
                // Würfelturm: meist fehlt nur Höhe – sagen, wie viel (bei Innenmaßen ohne den Boden)
                let need = if b.kind == "dice" { dice_min_height(&b.calc()) - if b.inner { b.t } else { 0.0 } } else { 0.0 };
                if need > b.h {
                    tx.tv("box.dice.minH", &[("h", js_num(need))])
                } else if b.tool > 0.67 * b.t {
                    t("fbx.err.toolThick")
                } else {
                    t("box.tooSmall")
                }
            }
        }
    };
    // 3D: Ansicht aus dem Fenster, fertige Kiste ohne Schnittspalt (der ist zu klein zum Sehen)
    let canvas = NodeRef::<Canvas>::new();
    let host = StoredValue::new_local(host);
    let set3d = StoredValue::new_local(None::<js_sys::Function>);
    Effect::new(move |_| {
        let (b, ps) = result.get();
        let ex = num(&explode.get(), 0.0, f64::NEG_INFINITY, f64::INFINITY);
        if mode.get() != "3d" {
            return;
        }
        let Some(cv) = canvas.get() else { return };
        if set3d.with_value(|f| f.is_none()) {
            let f = host.with_value(|hst| call(hst, "mk3d", &[cv.into()])).and_then(|v| v.dyn_into::<js_sys::Function>().ok());
            set3d.set_value(f);
        }
        let (json, ex) = if ps.is_some() {
            let flat = Opts { kerf: 0.0, ..b.clone() };
            (serde_json::to_string(&box_panels(&flat.calc())).unwrap_or_else(|_| "[]".into()), if ex.is_finite() { ex } else { 0.0 })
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
    let done = StoredValue::new_local(done);
    let place = move || {
        let (b, ps) = result.get_untracked();
        let Some(ps) = ps else { return };
        let out = serde_json::json!({ "o": b, "r": ps }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Felder wie num() in boxGen.ts; vis: Feld nur bei passender Art (data-for / data-not)
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, length: bool, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="prop-row">{t(key)}<input id=id type="number" step=step min=min class="prop-input" data-unit=length.then_some("mm")
                use:bind=val on:input=move |ev| set.set(event_target_value(&ev)) /></label>
        }
    };
    let shown = move |on: &'static [&'static str], not: bool| {
        move || {
            let k = kind.get();
            if on.contains(&k.as_str()) != not { "" } else { "display:none" }
        }
    };
    let view_btn = move |m: &'static str, label: String| {
        view! {
            <button type="button" class="btn-secondary" data-view=m class:active=move || mode.get() == m on:click=move |_| switch(m)>{label}</button>
        }
    };
    let on3d = move || if mode.get() == "3d" { "" } else { "display:none" };
    let icon = t("_icon");
    let hint3d = t("box.view.hint");
    dlg::open(move || {
        view! {
            <div id="box-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } if ev.key() == "Enter" { place(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:560px;">
                    <h3><span inner_html=icon.clone()></span>{t("box.title")}</h3>
                    <div class="dlg-hint">{t("box.desc")}</div>
                    <label class="prop-row">{t("box.type")}
                        <select id="box-type" class="prop-input" style="width:auto;" prop:value=move || kind.get() on:change=move |ev| set_kind.set(event_target_value(&ev))>
                            {GROUPS.iter().map(|(g, list)| view! {
                                <optgroup label=t(&format!("box.group.{g}"))>
                                    {list.iter().map(|k| { let k = *k; view! { <option value=k selected=move || kind.get() == k>{t(&format!("box.type.{k}"))}</option> } }).collect_view()}
                                </optgroup>
                            }).collect_view()}
                        </select></label>
                    <div id="box-tdesc" class="dlg-hint">{move || t(&format!("box.tdesc.{}", kind.get()))}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            {num_row("box-w", "box.w", "1", "0", false, w, set_w)}
                            <div class="box-x" style=shown(&["hex", "money"], true)>{num_row("box-d", "box.d", "1", "0", false, d, set_d)}</div>
                            {num_row("box-h", "box.h", "1", "0", false, h, set_h)}
                            <label class="prop-row" style="cursor:pointer;"><span>{t("box.inner")}</span>
                                <input id="box-inner" type="checkbox" style="width:auto;" prop:checked=move || inner.get() on:change=move |ev| set_inner.set(event_target_checked(&ev)) /></label>
                            {num_row("box-t", "box.t", "0.1", "0.5", false, th, set_th)}
                            <div class="box-x" style=shown(&["money"], true)>{num_row("box-f", "box.finger", "0.5", "1", false, fi, set_fi)}</div>
                            <div class="box-x" style=shown(&["tray", "traylid", "jewel"], false)>
                                {num_row("box-nx", "box.nx", "1", "0", false, nx, set_nx)}{num_row("box-ny", "box.ny", "1", "0", false, ny, set_ny)}
                            </div>
                            <div class="box-x" style=shown(&["drawer", "slidebook"], false)>{num_row("box-ov", "box.overhang", "1", "0", false, ov, set_ov)}</div>
                            <div class="box-x" style=shown(&["shelf", "cabinet"], false)>{num_row("box-sh", "box.shelves", "1", "0", false, sh, set_sh)}</div>
                            <div class="box-x" style=shown(&["flex", "flexcup"], false)>{num_row("box-rad", "box.radius", "1", "2", false, rad, set_rad)}</div>
                            <div class="box-x" style=shown(&["hex"], false)>{num_row("box-sides", "box.sides", "1", "3", false, sides, set_sides)}</div>
                            <div class="box-x" style=shown(&["flex", "flexcup", "money"], true)>{num_row("box-tool", "box.tool", "0.5", "0", true, tool, set_tool)}</div>
                            {num_row("box-kerf", "box.kerf", "0.01", "0", false, kerf, set_kerf)}
                        </div>
                        <div class="box-prev">
                            <div class="box-view">
                                {view_btn("2d", t("box.view.flat"))}
                                {view_btn("3d", format!("🧊 {}", t("box.view.3d")))}
                            </div>
                            {move || {
                                let (b, ps) = result.get();
                                let (vb, body) = ps.map(|ps| preview(&tx, &ps, b.w.max(b.d) * 2.4)).unwrap_or_else(|| ("0 0 100 100".into(), String::new()));
                                view! { <svg id="box-svg" viewBox=vb style=move || if mode.get() == "2d" { "" } else { "display:none" } inner_html=body></svg> }
                            }}
                            <canvas id="box-3d" class="box-3d" title=hint3d.clone() node_ref=canvas style=on3d></canvas>
                            <label class="prop-row box-3d-only" style=on3d>{t("box.view.explode")}
                                <input id="box-explode" type="range" min="0" max="1" step="0.05" style="width:110px;" use:bind=explode
                                    on:input=move |ev| set_explode.set(event_target_value(&ev)) /></label>
                            <div class="dlg-hint box-3d-only" style=on3d>{hint3d.clone()}</div>
                            <div id="box-info" class="dlg-hint">{info}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("box.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="box-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="box-ok" class="btn-primary" prop:disabled=move || result.get().1.is_none() on:click=move |_| place()>{format!("✔ {}", t("box.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
