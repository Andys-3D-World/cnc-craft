//! 3D-MODELL IN SCHICHTEN – Fenster aus dem 3D-Import (stlw.rs): Materialdicke, Nummern, Anreiß-Linien, Passstifte, kleine
//! Vorschau, „Aufs Bett“. Gerechnet wird in src-tauri/src/meshlayers.rs. Eingefügt wird nur, gestartet wird nichts.
use crate::dlg;
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj, saved, store};
use crate::gglue::{defobj, set, spread_with, G, R};
use crate::meshlayers::{Layers, Opts, Pt};
use crate::stlslice::{View, Welded};
use js_sys::{Array, Reflect};
use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::prelude::*;

const SLOT: &str = "stllay";
const KEY: &str = "cnc_craft_stl_layers";
const MARGIN: f64 = 10.0;

/// was das 3D-Import-Fenster mitgibt
pub struct Ask {
    /// host aus src/stlInteraction.ts
    pub host: JsValue,
    /// Dateiname (nur für „Quelle“ der Formen)
    pub file: JsValue,
    pub mesh: Rc<Welded>,
    pub view: Rc<View>,
    /// Maßstab aus dem Import-Fenster (1 = wie in der Datei)
    pub scale: f64,
    /// nach „Aufs Bett“: Import-Fenster schließen
    pub done: Box<dyn Fn()>,
}

fn path(l: &[Pt], h: f64, closed: bool) -> String {
    let mut d = String::new();
    for (i, p) in l.iter().enumerate() {
        d += &format!("{}{:.2} {:.2}", if i == 0 { "M" } else { "L" }, p[0], h - p[1]);
    }
    if closed {
        d.push('Z');
    }
    d
}
/// Vorschau: blau = Außenkontur, gelb = Loch, grau = Anreiß-Linie und Nummer. Nur Zahlen, kein fremder Text
fn svg(l: &Layers) -> String {
    let (w, h) = (l.w + MARGIN, l.h + MARGIN);
    let (mut outer, mut hole, mut mark) = (String::new(), String::new(), String::new());
    for s in &l.sheets {
        s.outers.iter().for_each(|p| outer += &path(p, h, true));
        s.holes.iter().for_each(|p| hole += &path(p, h, true));
        s.pins.iter().for_each(|p| hole += &path(&circle(*p, 1.5), h, true));
        s.marks.iter().chain(&s.number).for_each(|p| mark += &path(p, h, false));
    }
    let line = |d: &str, c: &str, fill: &str| format!(r#"<path d="{d}" fill="{fill}" stroke="{c}" stroke-width="1.2" vector-effect="non-scaling-stroke"/>"#);
    format!(
        r#"<svg viewBox="0 0 {w:.1} {h:.1}" preserveAspectRatio="xMidYMid meet" style="width:100%;height:100%;display:block;">{}{}{}</svg>"#,
        line(&outer, "#3aa0ff", "rgba(0,122,204,0.15)"),
        line(&hole, "#ffc107", "none"),
        line(&mark, "#8a8aa0", "none")
    )
}
fn circle(c: Pt, r: f64) -> Vec<Pt> {
    (0..36)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 36.0;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// Formen in die Zeichnung: je Platte eine Gruppe – Anreißen zuerst, dann Löcher, Umriss zuletzt
fn insert(a: &Ask, l: &Layers, thickness: f64, pin_dia: f64) -> R<()> {
    let g = G(a.host.clone());
    let mode = jstr(&g.c("getMachineMode", &[])?);
    let (laser, plasma) = (mode == "laser", mode == "plasma");
    let k = g.mm();
    let any_marks = !plasma && l.sheets.iter().any(|s| !s.marks.is_empty() || !s.number.is_empty());
    let (mut cut_id, mut mark_id) = (JsValue::UNDEFINED, JsValue::UNDEFINED);
    if laser {
        let cut = g.cut_layer()?;
        if cut.is_truthy() {
            cut_id = get(&cut, "id");
        }
        if any_marks {
            let d = defobj(&[
                ("name", g.t("stl.lay.markLayer")?),
                ("power", 15.into()),
                ("speed", 1500.into()),
                ("passes", 1.into()),
                ("air", false.into()),
            ]);
            mark_id = get(&g.c("ensureLayerBefore", &["stl-mark".into(), d, cut_id.clone()])?, "id");
        }
    }
    let px = |p: &[Pt]| -> JsValue { p.iter().map(|q| obj(&[("x", (q[0] * k).into()), ("y", (q[1] * k).into())])).collect::<Array>().into() };
    let made = Array::new();
    for s in &l.sheets {
        let gid: JsValue = format!("sheet-{}", g.new_id()?).into();
        let base = defobj(&[("groupId", gid), ("source", a.file.clone())]);
        let with = |id: &JsValue, depth: f64| {
            let o = spread_with(&base, &[("millingDepth", depth.into())]);
            if id.is_truthy() {
                set(&o, "laserLayerId", id.clone());
            }
            o
        };
        let (cut, mark) = (with(&cut_id, -thickness), spread_with(&with(&mark_id, -thickness.min(0.3)), &[("isScore", true.into())]));
        if !plasma {
            for p in s.marks.iter().chain(&s.number) {
                made.push(&g.poly(px(p), false.into(), "on-line", &mark)?);
            }
        }
        for p in &s.holes {
            made.push(&g.poly(px(p), true.into(), "inside", &cut)?);
        }
        for p in &s.pins {
            made.push(&g.poly(px(&circle(*p, pin_dia / 2.0)), true.into(), "inside", &cut)?);
        }
        for p in &s.outers {
            made.push(&g.poly(px(p), true.into(), "outside", &cut)?);
        }
    }
    crate::stlins::add_made(&a.host, &made)?;
    let msg = g.tw("stl.lay.done", &[("n", (l.sheets.len() as f64).into()), ("t", thickness.into())])?;
    g.c("log", &[msg]).map(|_| ())
}

pub fn open(a: Ask) -> Result<(), JsValue> {
    let g = G(a.host.clone());
    let tx = {
        let g = g.clone();
        move |k: &str| g.t(k).ok().map(|v| jstr(&v)).unwrap_or_else(|| k.to_string())
    };
    let (bed_w, bed_h) = g.bed()?;
    let old = saved(KEY).unwrap_or_else(|| obj(&[]));
    let pos = |k: &str, d: f64| get(&old, k).as_f64().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(d);
    let flag = |k: &str, d: bool| get(&old, k).as_bool().unwrap_or(d);
    let thick = RwSignal::new(pos("t", 3.0));
    let pin_dia = RwSignal::new(pos("pin", 3.0));
    let numbers = RwSignal::new(flag("numbers", true));
    let outline = RwSignal::new(flag("outline", true));
    let pins = RwSignal::new(flag("pins", false));
    let a = StoredValue::new_local(Rc::new(a));
    let res: StoredValue<Option<Layers>, LocalStorage> = StoredValue::new_local(None);
    let (pic, info, warn, ok) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));

    Effect::new(move |_| {
        let o = (thick.get(), pin_dia.get(), numbers.get(), outline.get(), pins.get());
        let Some(a) = a.try_get_value() else { return };
        let r = crate::meshlayers::layers(
            &a.mesh,
            &a.view,
            &Opts { thickness: o.0, scale: a.scale, bed_w, gap: 4.0, margin: MARGIN, numbers: o.2, outline: o.3, pins: o.4, pin_dia: o.1, wall: 0.0, solid_ends: false, space: 0.0, bed_h: 0.0, split: false, hide_pins: false },
        );
        let g = G(a.host.clone());
        let tv = |k: &str, kv: &[(&str, JsValue)]| g.tw(k, kv).map(|v| jstr(&v)).unwrap_or_default();
        match r {
            Ok(l) => {
                pic.set(svg(&l));
                info.set(tv("stl.lay.info", &[("n", (l.sheets.len() as f64).into()), ("w", l.w.ceil().into()), ("h", l.h.ceil().into())]));
                let mut w: Vec<String> = vec![];
                if l.too_wide || l.h > bed_h - MARGIN + 1e-6 {
                    w.push(tv("stl.lay.bed", &[("w", bed_w.into()), ("h", bed_h.into())]));
                }
                if l.open > 0 {
                    w.push(tv("stl.lay.open", &[]));
                }
                if l.empty > 0 {
                    w.push(tv("stl.lay.empty", &[("n", (l.empty as f64).into())]));
                }
                if l.no_pins {
                    w.push(tv("stl.lay.noPins", &[]));
                }
                warn.set(w.join(" "));
                ok.set(!l.sheets.is_empty());
                res.set_value(Some(l));
            }
            Err(e) => {
                pic.set(String::new());
                info.set(String::new());
                warn.set(tv(&format!("stl.lay.err.{e}"), &[("n", (crate::meshlayers::MAX_LAYERS as f64).into())]));
                ok.set(false);
                res.set_value(None);
            }
        }
    });

    let place = move |_| {
        let Some(a) = a.try_get_value() else { return };
        store(
            KEY,
            &obj(&[
                ("t", thick.get_untracked().into()),
                ("pin", pin_dia.get_untracked().into()),
                ("numbers", numbers.get_untracked().into()),
                ("outline", outline.get_untracked().into()),
                ("pins", pins.get_untracked().into()),
            ]),
        );
        let made = res.with_value(|l| l.as_ref().map(|l| insert(&a, l, thick.get_untracked(), pin_dia.get_untracked())));
        match made {
            Some(Ok(())) => {
                dlg::close_slot(SLOT);
                (a.done)();
            }
            Some(Err(e)) => warn.set(jstr(&e)),
            None => {}
        }
    };
    let field = move |sig: RwSignal<f64>, id: &'static str, label: String, step: &'static str| {
        view! {
            <div class="dlg-row"><span>{label}</span><span class="dlg-num"><input id=id type="number" min="0.1" step=step class="prop-input"
                prop:value=sig.get_untracked().to_string()
                on:change=move |ev| {
                    let v = event_target(&ev);
                    let v: web_sys::Element = v;
                    let n = jnum(&Reflect::get(&v, &"value".into()).unwrap_or_default());
                    if n.is_finite() && n > 0.0 { sig.set(n); }
                }/><em>"mm"</em></span></div>
        }
    };
    let check = move |sig: RwSignal<bool>, id: &'static str, label: String| {
        view! { <label class="eng-ck"><input type="checkbox" id=id prop:checked=sig.get_untracked() on:change=move |ev| sig.set(event_target_checked(&ev))/>{format!(" {label}")}</label> }
    };
    dlg::open_slot(SLOT, move || {
        view! {
            <div id="stllay-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close_slot(SLOT); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close_slot(SLOT); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3>{tx("stl.lay.title")}</h3>
                    <div class="dlg-hint">{tx("stl.lay.hint")}</div>
                    <div style="display:flex;gap:14px;flex-wrap:wrap;margin-top:8px;">
                        <div style="flex:1 1 250px;min-width:230px;">
                            {field(thick, "stllay-t", tx("stl.lay.thick"), "0.1")}
                            {check(numbers, "stllay-num", tx("stl.lay.numbers"))}
                            {check(outline, "stllay-out", tx("stl.lay.outline"))}
                            {check(pins, "stllay-pins", tx("stl.lay.pins"))}
                            <div style:display=move || if pins.get() { "" } else { "none" }>{field(pin_dia, "stllay-pin", tx("stl.lay.pinDia"), "0.1")}</div>
                        </div>
                        <div style="flex:2 1 380px;min-width:280px;">
                            <div style="height:300px;border:1px solid var(--border-color);border-radius:8px;background:#121216;padding:6px;box-sizing:border-box;" inner_html=move || pic.get()></div>
                            <div class="dlg-hint" id="stllay-info">{move || info.get()}</div>
                        </div>
                    </div>
                    <div id="stllay-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{move || warn.get()}</div>
                    <div class="dlg-buttons">
                        <button id="stllay-ok" class="btn-primary" disabled=move || !ok.get() on:click=place>{tx("stl.lay.place")}</button>
                        <button id="stllay-close" class="btn-secondary" style="margin-left:auto;" on:click=move |_| dlg::close_slot(SLOT)>{tx("dlg.cancel")}</button>
                    </div>
                </div>
            </div>
        }
    })
}
