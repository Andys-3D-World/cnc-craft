//! VOGELHAUS ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/birdhouseGen.ts` (Klassen, Kennungen,
//! Grenzen beim Einlesen, jede Art merkt sich ihre eigenen Werte, Vorschau der Platten), Rechnung aus birdhouse.rs.
//! Die 3D-Ansicht zeichnet weiter das Fenster (box3d.ts) wie beim Box-Generator (`host.mk3d`, `host.saveView`).
//! „Aufs Bett“ gibt die gemerkten Werte beider Arten und die Platten zurück – das Fenster legt sie in die Zeichnung.
use crate::birdhouse::BirdhouseOptions;
use crate::boxgen::Panel;
use crate::boxw::{call, layout};
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use leptos::html::Canvas;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::prelude::*;

const KINDS: [&str; 2] = ["nest", "ornament"];
const HOLE_SIZES: [&str; 5] = ["26", "28", "32", "34", "45"];
const HANGERS: [&str; 9] = ["ring", "arch", "point", "heart", "star", "crown", "wings", "tree", "none"];
const ENTRANCES: [&str; 13] = ["circle", "arch", "heart", "square", "triangle", "pentagon", "star", "diamond", "flower", "leaf", "tree", "clover", "none"];
const BASES: [&str; 10] = ["rect", "round", "oval", "wave", "circle", "flower", "rosette", "notched", "concave", "none"];
const ROOF_EDGES: [&str; 7] = ["plain", "scallops", "points", "teeth", "waves", "petals", "holes"];

/// Werte einer Art (BirdhouseOptions in birdhouse.ts) – mit Vergleich und Ausgabe; gerechnet wird mit birdhouse.rs
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    kind: String,
    w: f64,
    d: f64,
    h: f64,
    t: f64,
    finger: f64,
    kerf: f64,
    pitch: f64,
    overhang: f64,
    hole: f64,
    perch: bool,
    drain: bool,
    vent: bool,
    hang: bool,
    door: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    entrance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hanger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    frame: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_margin: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roof_tabs: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roof_edge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edge_count: Option<f64>,
}

/// Ergebnis von birdhouse.rs: Problem (leer = keins), Platten, Größe, Höhe des Einfluglochs
#[derive(Clone, PartialEq)]
struct All {
    problem: String,
    panels: Vec<Panel>,
    size: (f64, f64, f64),
    floor: f64,
}

/// wie birdhouse() in birdhouse.rs, aber bei einem Problem ohne Platten (die zeigt das Fenster dann nicht)
fn compute(o: &Opts) -> Option<All> {
    use crate::birdhouse::{bird_problem, birdhouse_panels, birdhouse_size, hole_floor};
    let b: BirdhouseOptions = serde_json::to_value(o).ok().and_then(|v| serde_json::from_value(v).ok())?;
    let problem = bird_problem(&b).to_string();
    if !problem.is_empty() {
        return Some(All { problem, panels: Vec::new(), size: (0.0, 0.0, 0.0), floor: 0.0 });
    }
    let sz = birdhouse_size(&b).ok()?;
    let n = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
    Some(All { problem, panels: birdhouse_panels(&b).ok()?, size: (n(&sz["W"]), n(&sz["D"]), n(&sz["H"])), floor: hole_floor(&b).ok()? })
}

/// 2D-Vorschau wie showResult() in birdhouseGen.ts: viewBox und Inhalt des SVG
fn preview(tx: &Texts, ps: &[Panel], o: &Opts) -> (String, String) {
    let pos = layout(ps, if o.kind == "ornament" { 2.0 } else { 4.0 }, o.w.max(o.d) * 5.0);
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
        s.push_str(&format!(r#"<path d="{d}" fill-rule="evenodd" class="box-panel"/>"#));
        // kleine Teile (Rahmen, Firstplatte) ohne Beschriftung – die würde die Form verdecken
        if p.w.min(p.h) > 12.0 {
            s.push_str(&format!(
                r#"<text x="{}" y="{}" class="box-lbl" style="font-size:{}px">{}</text>"#,
                js_num(px + p.w / 2.0),
                js_num(py + p.h / 2.0),
                js_num(2.5f64.max(p.w.min(p.h) / 7.0)),
                tx.t(&format!("bh.p.{}", p.name))
            ));
        }
    }
    (format!("-2 -2 {} {}", js_num(ww + 4.0), js_num(hh + 4.0)), s)
}

/// Fenster öffnen. store: {kind, nest: Werte, ornament: Werte} (load() in birdhouseGen.ts), view: "2d" | "3d",
/// host: {mk3d(canvas), saveView(mode)}, done: wird mit {"store": gemerkte Werte, "r": Platten} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_birdhouse_dialog(texts: &str, store: &str, view: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let st: Value = serde_json::from_str(store).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let first = if st["kind"] == "ornament" { "ornament" } else { "nest" };
    let get = |k: &str| serde_json::from_value::<Opts>(st[k].clone()).map_err(|e| JsValue::from_str(&e.to_string()));
    let saved = StoredValue::new((get("nest")?, get("ornament")?));
    let s = || signal(String::new());
    let (w, set_w) = s();
    let (d, set_d) = s();
    let (h, set_h) = s();
    let (pitch, set_pitch) = s();
    let (ov, set_ov) = s();
    let (th, set_th) = s();
    let (fi, set_fi) = s();
    let (kerf, set_kerf) = s();
    // wie im alten Fenster: die Auswahl ohne gesetzten Wert zeigt die erste Größe, das Breitenfeld bleibt leer
    let (hole, set_hole) = signal("26".to_string());
    let (hole_d, set_hole_d) = s();
    let (ent, set_ent) = s();
    let (hanger, set_hanger) = s();
    let (base, set_base) = s();
    let (bm, set_bm) = s();
    let (edge, set_edge) = s();
    let (ec, set_ec) = s();
    let b = |v: bool| signal(v);
    let (door, set_door) = b(false);
    let (frame, set_frame) = b(false);
    let (tabs, set_tabs) = b(false);
    let (perch, set_perch) = b(false);
    let (drain, set_drain) = b(false);
    let (vent, set_vent) = b(false);
    let (hang, set_hang) = b(false);
    let (kind, set_kind) = signal(first.to_string());
    let (mode, set_mode) = signal(if view == "3d" { "3d" } else { "2d" }.to_string());
    let (explode, set_explode) = signal("0".to_string());
    // Werte einer Art in die Felder schreiben – wie fill() in birdhouseGen.ts
    let fill = move |o: &Opts| {
        set_w.set(js_num(o.w));
        set_d.set(js_num(o.d));
        set_h.set(js_num(o.h));
        set_pitch.set(js_num(o.pitch));
        set_ov.set(js_num(o.overhang));
        set_th.set(js_num(o.t));
        set_fi.set(js_num(o.finger));
        set_kerf.set(js_num(o.kerf));
        if o.kind == "nest" { set_hole.set(js_num(o.hole)) } else { set_hole_d.set(js_num(o.hole)) }
        set_ent.set(o.entrance.clone().unwrap_or_else(|| "circle".into()));
        set_hanger.set(o.hanger.clone().unwrap_or_else(|| "ring".into()));
        set_base.set(o.base.clone().unwrap_or_else(|| "rect".into()));
        set_bm.set(js_num(o.base_margin.unwrap_or(5.0)));
        set_edge.set(o.roof_edge.clone().unwrap_or_else(|| "plain".into()));
        set_ec.set(js_num(o.edge_count.unwrap_or(0.0)));
        set_door.set(o.door);
        set_frame.set(o.frame.unwrap_or(false));
        set_tabs.set(o.roof_tabs.unwrap_or(false));
        set_perch.set(o.perch);
        set_drain.set(o.drain);
        set_vent.set(o.vent);
        set_hang.set(o.hang);
    };
    let of_kind = move |k: &str| saved.with_value(|(n, o)| if k == "ornament" { o.clone() } else { n.clone() });
    fill(&of_kind(first));
    // wie read() in birdhouseGen.ts: keine Zahl oder kleiner 0 = gemerkter Wert, sonst in die Grenzen
    let read = move || {
        let k = kind.get();
        let dv = of_kind(&k);
        let n = |s: ReadSignal<String>, def: f64, lo: f64, hi: f64| {
            let v = num(&s.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
            if v.is_finite() && v >= 0.0 { v.max(lo).min(hi) } else { def }
        };
        let orn = k == "ornament";
        Opts {
            w: n(w, dv.w, 0.0, 5000.0),
            d: n(d, dv.d, 0.0, 5000.0),
            h: n(h, dv.h, 0.0, 5000.0),
            t: n(th, dv.t, 0.5, 50.0),
            finger: n(fi, dv.finger, 1.0, 5000.0),
            kerf: n(kerf, dv.kerf, 0.0, 2.0),
            pitch: n(pitch, dv.pitch, 20.0, 60.0),
            overhang: n(ov, dv.overhang, 0.0, 200.0),
            hole: if orn {
                n(hole_d, dv.hole, 3.0, 500.0)
            } else {
                Some(num(&hole.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY)).filter(|v| *v != 0.0 && v.is_finite()).unwrap_or(dv.hole)
            },
            perch: perch.get(),
            drain: !orn && drain.get(),
            vent: !orn && vent.get(),
            hang: !orn && hang.get(),
            door: !orn && door.get(),
            entrance: Some(ent.get()),
            hanger: Some(hanger.get()),
            base: Some(base.get()),
            frame: Some(frame.get()),
            base_margin: Some(n(bm, dv.base_margin.unwrap_or(5.0), 0.0, 100.0)),
            roof_tabs: Some(tabs.get()),
            roof_edge: Some(edge.get()),
            edge_count: Some(js_round(n(ec, 0.0, 0.0, 200.0))),
            kind: k,
        }
    };
    let result = Memo::new(move |_| {
        let o = read();
        let r = compute(&o);
        (o, r)
    });
    let ok = move || result.with(|(_, r)| r.as_ref().map(|r| r.problem.is_empty()).unwrap_or(false));
    let change_kind = move |k: String| {
        // Werte der alten Art merken, die der neuen Art einsetzen
        let old = read_untracked(read);
        saved.update_value(|(n, o)| if old.kind == "ornament" { *o = old.clone() } else { *n = old.clone() });
        let k = if KINDS.contains(&k.as_str()) { k } else { "nest".into() };
        fill(&of_kind(&k));
        set_kind.set(k);
    };
    // 3D: Ansicht aus dem Fenster, Platten ohne Schnittspalt
    let canvas = NodeRef::<Canvas>::new();
    let host = StoredValue::new_local(host);
    let set3d = StoredValue::new_local(None::<js_sys::Function>);
    Effect::new(move |_| {
        let (o, r) = result.get();
        let ex = num(&explode.get(), 0.0, f64::NEG_INFINITY, f64::INFINITY);
        if mode.get() != "3d" {
            return;
        }
        let Some(cv) = canvas.get() else { return };
        if set3d.with_value(|f| f.is_none()) {
            let f = host.with_value(|hst| call(hst, "mk3d", &[cv.into()])).and_then(|v| v.dyn_into::<js_sys::Function>().ok());
            set3d.set_value(f);
        }
        let flat = if r.map(|r| r.problem.is_empty()).unwrap_or(false) { compute(&Opts { kerf: 0.0, ..o.clone() }) } else { None };
        let (json, ex) = match flat.filter(|f| f.problem.is_empty()) {
            Some(f) => (serde_json::to_string(&f.panels).unwrap_or_else(|_| "[]".into()), if ex.is_finite() { ex } else { 0.0 }),
            None => ("[]".to_string(), 0.0),
        };
        set3d.with_value(|f| {
            if let Some(f) = f {
                let _ = f.call3(&JsValue::NULL, &JsValue::from_str(&json), &JsValue::from_f64(o.t), &JsValue::from_f64(ex));
            }
        });
    });
    let switch = move |m: &'static str| {
        set_mode.set(m.to_string());
        host.with_value(|hst| call(hst, "saveView", &[JsValue::from_str(m)]));
    };
    let done = StoredValue::new_local(done);
    let place = move || {
        let (o, r) = result.get_untracked();
        let Some(r) = r.filter(|r| r.problem.is_empty()) else { return };
        saved.update_value(|(n, orn)| if o.kind == "ornament" { *orn = o.clone() } else { *n = o.clone() });
        let (n, orn) = saved.get_value();
        let out = serde_json::json!({ "store": { "kind": o.kind, "nest": n, "ornament": orn }, "r": r.panels }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="prop-row">{t(key)}<input id=id type="number" step=step min=min class="prop-input"
                use:bind=val on:input=move |ev| set.set(event_target_value(&ev)) /></label>
        }
    };
    let chk = move |id: &'static str, key: &'static str, val: ReadSignal<bool>, set: WriteSignal<bool>| {
        view! {
            <label class="prop-row" style="cursor:pointer;"><span>{t(key)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || val.get() on:change=move |ev| set.set(event_target_checked(&ev)) /></label>
        }
    };
    let sel = move |id: &'static str, key: &'static str, list: &'static [&'static str], prefix: &'static str, val: ReadSignal<String>, set: WriteSignal<String>| {
        view! {
            <label class="prop-row">{t(key)}
                <select id=id class="prop-input" style="width:auto;max-width:125px;" prop:value=move || val.get() on:change=move |ev| set.set(event_target_value(&ev))>
                    {list.iter().map(|k| { let k = *k; view! { <option value=k selected=move || val.get() == k>{t(&format!("{prefix}{k}"))}</option> } }).collect_view()}
                </select></label>
        }
    };
    let for_kind = move |k: &'static str| move || if kind.get() == k { "" } else { "display:none" };
    let view_btn = move |m: &'static str, label: String| {
        view! {
            <button type="button" class="btn-secondary" data-view=m class:active=move || mode.get() == m on:click=move |_| switch(m)>{label}</button>
        }
    };
    let on3d = move || if mode.get() == "3d" { "" } else { "display:none" };
    let hint = move || {
        let (o, _) = result.get();
        let mut s = t(if o.kind == "ornament" { "bh.hintOrn" } else if o.door { "bh.hintDoor" } else { "bh.hint" });
        if o.roof_tabs == Some(true) {
            s.push(' ');
            s.push_str(&t("bh.hintTabs"));
        }
        s
    };
    let info = move || {
        let (o, r) = result.get();
        let Some(r) = r else { return String::new() };
        if !r.problem.is_empty() {
            return t(&format!("bh.problem.{}", r.problem));
        }
        let (sw, sd, sh) = r.size;
        let mut s = tx.tv("bh.info", &[("n", r.panels.len().to_string()), ("w", to_fixed(sw, 0)), ("d", to_fixed(sd, 0)), ("h", to_fixed(sh, 0))]);
        if !(o.kind == "ornament" && o.entrance.as_deref() == Some("none")) {
            s.push_str(" · ");
            s.push_str(&tx.tv("bh.holeInfo", &[("d", js_num(o.hole)), ("h", js_num(js_round(r.floor)))]));
        }
        s
    };
    let icon = t("_icon");
    let hint3d = t("bh.view.hint");
    dlg::open(move || {
        view! {
            <div id="bird-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } if ev.key() == "Enter" { place(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:600px;">
                    <h3><span inner_html=icon.clone()></span>{t("bh.title")}</h3>
                    <div class="dlg-hint">{t("bh.desc")}</div>
                    <label class="prop-row">{t("bh.kind")}
                        <select id="bh-kind" class="prop-input" style="width:auto;max-width:125px;" prop:value=move || kind.get() on:change=move |ev| change_kind(event_target_value(&ev))>
                            {KINDS.iter().map(|k| { let k = *k; view! { <option value=k selected=move || kind.get() == k>{t(&format!("bh.kind.{k}"))}</option> } }).collect_view()}
                        </select></label>
                    <div id="bh-kdesc" class="dlg-hint">{move || t(&format!("bh.kdesc.{}", kind.get()))}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            {num_row("bh-w", "bh.w", "1", "0", w, set_w)}
                            {num_row("bh-d", "bh.d", "1", "0", d, set_d)}
                            {num_row("bh-h", "bh.h", "1", "0", h, set_h)}
                            {num_row("bh-pitch", "bh.pitch", "1", "20", pitch, set_pitch)}
                            {num_row("bh-ov", "bh.overhang", "1", "0", ov, set_ov)}
                            {sel("bh-edge", "bh.edge", &ROOF_EDGES, "bh.edge.", edge, set_edge)}
                            {num_row("bh-ec", "bh.edgeCount", "1", "0", ec, set_ec)}
                            {chk("bh-tabs", "bh.roofTabs", tabs, set_tabs)}
                            <div class="box-x" style=for_kind("nest")>{sel("bh-hole", "bh.hole", &HOLE_SIZES, "bh.hole.", hole, set_hole)}</div>
                            <div class="box-x" style=for_kind("ornament")>
                                {sel("bh-ent", "bh.entrance", &ENTRANCES, "bh.entrance.", ent, set_ent)}
                                {num_row("bh-holeD", "bh.holeD", "0.5", "3", hole_d, set_hole_d)}
                                {sel("bh-hanger", "bh.hanger", &HANGERS, "bh.hanger.", hanger, set_hanger)}
                                {sel("bh-base", "bh.base", &BASES, "bh.base.", base, set_base)}
                                {num_row("bh-bm", "bh.baseMargin", "0.5", "0", bm, set_bm)}
                            </div>
                            {num_row("bh-t", "box.t", "0.1", "0.5", th, set_th)}
                            {num_row("bh-f", "box.finger", "0.5", "1", fi, set_fi)}
                            {num_row("bh-kerf", "box.kerf", "0.01", "0", kerf, set_kerf)}
                            <div class="box-x" style=for_kind("nest")>{chk("bh-door", "bh.door", door, set_door)}</div>
                            <div class="box-x" style=for_kind("ornament")>{chk("bh-frame", "bh.frame", frame, set_frame)}</div>
                            {chk("bh-perch", "bh.perch", perch, set_perch)}
                            <div class="box-x" style=for_kind("nest")>
                                {chk("bh-drain", "bh.drain", drain, set_drain)}{chk("bh-vent", "bh.vent", vent, set_vent)}{chk("bh-hang", "bh.hang", hang, set_hang)}
                            </div>
                        </div>
                        <div class="box-prev">
                            <div class="box-view">
                                {view_btn("2d", t("box.view.flat"))}
                                {view_btn("3d", format!("🧊 {}", t("box.view.3d")))}
                            </div>
                            {move || {
                                let (o, r) = result.get();
                                let (vb, body) = r.filter(|r| r.problem.is_empty()).map(|r| preview(&tx, &r.panels, &o)).unwrap_or_else(|| ("0 0 100 100".into(), String::new()));
                                view! { <svg id="bh-svg" viewBox=vb style=move || if mode.get() == "2d" { "" } else { "display:none" } inner_html=body></svg> }
                            }}
                            <canvas id="bh-3d" class="box-3d" title=hint3d.clone() node_ref=canvas style=on3d></canvas>
                            <label class="prop-row box-3d-only" style=on3d>{t("box.view.explode")}
                                <input id="bh-explode" type="range" min="0" max="1" step="0.05" style="width:110px;" use:bind=explode
                                    on:input=move |ev| set_explode.set(event_target_value(&ev)) /></label>
                            <div class="dlg-hint box-3d-only" style=on3d>{hint3d.clone()}</div>
                            <div id="bh-info" class="dlg-hint">{info}</div>
                        </div>
                    </div>
                    <div id="bh-hint" class="dlg-hint">{hint}</div>
                    <div class="dlg-buttons">
                        <button id="bh-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="bh-ok" class="btn-primary" prop:disabled=move || !ok() on:click=move |_| place()>{format!("✔ {}", t("bh.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}

fn read_untracked<T>(f: impl Fn() -> T) -> T {
    leptos::prelude::untrack(f)
}
