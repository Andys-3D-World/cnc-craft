//! BUCHSTABEN-STECKER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/letterTopperGen.ts` (Zeichen,
//! A–Z/a–z/0–9, Rahmen, Rand, Halterung, Grenzen beim Einlesen, Vorschau aller Stecker, Hinweise), Rechnung aus lettertopper.rs.
//! Die Schrift liest weiter das Fenster: `host.trace(zeichen, font, bold, cb)` zeichnet ein Zeichen nach und ruft cb mit
//! {area, lines}; jedes Zeichen nur einmal. `host.fontPicker(el, font, cb)` baut die Schriftauswahl.
//! „Aufs Bett“ gibt Werte, Stecker und Zeichen zurück – das Fenster legt sie in die Zeichnung.
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, to_fixed};
use crate::lettertopper::{run, Job, TopperOptions};
use crate::nameconnect::{bounds, ScoreLine};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use leptos::html::{Div, Input};
use leptos::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const SHAPES: [&str; 5] = ["oval", "circle", "square", "hexagon", "heart"];
const EDGES: [&str; 4] = ["plain", "scallop", "beads", "double"];
const MOUNTS: [&str; 4] = ["stick", "hole", "garland", "none"];
/// Abstand der Stecker (mm), wie GAP im alten Fenster
const GAP: f64 = 5.0;
/// Vorgaben wie DEF (read() fällt auf diese zurück)
const DEF_W: f64 = 48.0;
const DEF_H: f64 = 60.0;
const DEF_RING: f64 = 4.0;
const DEF_SW: f64 = 5.0;
const DEF_SL: f64 = 60.0;
const DEF_HD: f64 = 4.0;

/// Werte in der Reihenfolge von read() in letterTopperGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    text: String,
    single: bool,
    font: String,
    bold: bool,
    thicken: f64,
    shape: String,
    edge: String,
    h: f64,
    w: f64,
    ring: f64,
    mount: String,
    stick_w: f64,
    stick_l: f64,
    hole_d: f64,
}

/// Die Stecker: jedes Zeichen einzeln (Leerzeichen zählen nicht) oder der ganze Text auf einem – items() im alten Fenster
fn items(o: &Opts) -> Vec<String> {
    let l: Vec<String> = if o.single {
        let t = o.text.trim();
        if t.is_empty() { Vec::new() } else { vec![t.to_string()] }
    } else {
        o.text.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_string()).collect()
    };
    l.into_iter().take(80).collect()
}
fn key(s: &str, o: &Opts) -> String {
    format!("{s}\u{1}{}\u{1}{}", o.font, o.bold)
}

/// Vorschau wie previewSvg() in letterTopperGen.ts (höchstens 6 je Reihe)
fn preview(list: &[Value]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let cuts: Vec<Multi> = list.iter().map(|r| serde_json::from_value(r["cut"].clone()).unwrap_or_default()).collect();
    let bs: Vec<_> = cuts.iter().map(bounds).collect();
    let cols = list.len().min(6);
    let cw = bs.iter().map(|b| b.x1 - b.x0).fold(f64::NEG_INFINITY, f64::max) + GAP;
    let ch = bs.iter().map(|b| b.y1 - b.y0).fold(f64::NEG_INFINITY, f64::max) + GAP;
    let rows = list.len().div_ceil(cols);
    let sw = cw.max(ch) / 250.0;
    let body: String = list.iter().enumerate().map(|(i, r)| {
        let b = &bs[i];
        let ox = (i % cols) as f64 * cw + (cw - GAP - (b.x1 - b.x0)) / 2.0 - b.x0;
        let oy = (i / cols) as f64 * ch + b.y1;
        let xy = |x: f64, y: f64| format!("{},{}", to_fixed(x + ox, 2), to_fixed(oy - y, 2));
        let mut d = String::new();
        for p in &cuts[i] {
            for rg in p {
                for (k, q) in rg.iter().enumerate() {
                    d.push_str(if k > 0 { "L" } else { "M" });
                    d.push_str(&xy(q[0], q[1]));
                }
                d.push('Z');
            }
        }
        let lines: Vec<ScoreLine> = serde_json::from_value(r["lines"].clone()).unwrap_or_default();
        let mut ln = String::new();
        for l in &lines {
            for (k, q) in l.pts.iter().enumerate() {
                ln.push_str(if k > 0 { "L" } else { "M" });
                ln.push_str(&xy(q[0], q[1]));
            }
            if l.closed {
                ln.push('Z');
            }
        }
        format!(
            r##"<path d="{d}" fill="#c98a4b" fill-rule="evenodd" stroke="#ffd28a" stroke-width="{}"/><path d="{ln}" fill="none" stroke="#3ccf4e" stroke-width="{}"/>"##,
            to_fixed(sw, 2),
            to_fixed(sw * 1.4, 2)
        )
    }).collect();
    format!(
        "<svg viewBox=\"{} {} {} {}\" style=\"width:100%;max-height:300px;\">{body}</svg>",
        js_num(-GAP / 2.0),
        js_num(-GAP / 2.0),
        js_num(cols as f64 * cw),
        js_num(rows as f64 * ch)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Fenster öffnen. settings: Werte (load() in letterTopperGen.ts), host: {trace, fontPicker},
/// done: wird mit {"o": Werte, "list": Stecker, "chars": Zeichen} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_letter_topper_dialog(texts: &str, settings: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| js_num(raw[k].as_f64().unwrap_or(f64::NAN));
    let b = |k: &str| raw[k].as_bool().unwrap_or(false);
    let text = RwSignal::new(s("text"));
    let single = RwSignal::new(b("single"));
    let font = RwSignal::new(s("font"));
    let bold = RwSignal::new(b("bold"));
    let thick = RwSignal::new(f("thicken"));
    let shape = RwSignal::new(s("shape"));
    let edge = RwSignal::new(s("edge"));
    let h = RwSignal::new(f("h"));
    let w = RwSignal::new(f("w"));
    let ring = RwSignal::new(f("ring"));
    let mount = RwSignal::new(s("mount"));
    let sw = RwSignal::new(f("stickW"));
    let sl = RwSignal::new(f("stickL"));
    let hd = RwSignal::new(f("holeD"));
    // wie read(): Grenzen, Vorgabe = DEF
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64, hi: f64| num(&sg.get(), d, lo, hi);
        Opts {
            text: text.get(),
            single: single.get(),
            font: font.get(),
            bold: bold.get(),
            thicken: n(thick, 0.0, 0.0, 5.0),
            shape: shape.get(),
            edge: edge.get(),
            h: n(h, DEF_H, 20.0, 1000.0),
            w: n(w, DEF_W, 20.0, 1000.0),
            ring: n(ring, DEF_RING, 1.5, 100.0),
            mount: mount.get(),
            stick_w: n(sw, DEF_SW, 2.0, 50.0),
            stick_l: n(sl, DEF_SL, 5.0, 1000.0),
            hole_d: n(hd, DEF_HD, 1.0, 30.0),
        }
    };
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Ergebnis zu den aktuellen Werten: None, solange ein Zeichen noch nachgezeichnet wird
    let current = Memo::new(move |_| {
        let o = read();
        let chars = items(&o);
        let texts: Option<Vec<OrnamentText>> = traced.with(|m| chars.iter().map(|c| m.get(&key(c, &o)).cloned()).collect());
        let texts = texts?;
        let to = TopperOptions {
            shape: o.shape.clone(),
            edge: o.edge.clone(),
            w: o.w,
            h: o.h,
            ring: o.ring,
            mount: o.mount.clone(),
            stick_w: o.stick_w,
            stick_l: o.stick_l,
            hole_d: o.hole_d,
            thicken: o.thicken,
        };
        let list = run(&Job { o: to, texts }).ok().and_then(|v| v.as_array().cloned());
        Some((o, chars, list))
    });
    // angezeigt wird das letzte fertige Ergebnis (bis die Schrift da ist bzw. wenn Rust scheitert)
    let shown = Memo::new(move |prev: Option<&Option<(Vec<String>, Vec<Value>)>>| match current.get() {
        Some((_, chars, Some(l))) => Some((chars, l)),
        _ => prev.cloned().flatten(),
    });
    let place = move || {
        let Some((o, chars, Some(list))) = current.get_untracked() else { return };
        if list.is_empty() {
            return;
        }
        let out = serde_json::json!({ "o": o, "list": list, "chars": chars }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // fehlende Zeichen beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let o = read();
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
        for c in items(&o) {
            let k = key(&c, &o);
            if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
                continue;
            }
            asked.update_value(|a| {
                a.insert(k.clone());
            });
            let cb = Closure::once_into_js(move |json: String| {
                let v: OrnamentText = serde_json::from_str(&json).unwrap_or_default();
                let _ = traced.try_update(|m| {
                    m.insert(k, v);
                });
                if pending_ok.try_get_value() == Some(true) && current.try_get_untracked().flatten().is_some() {
                    pending_ok.set_value(false);
                    place();
                }
            });
            let _ = tr.call4(&JsValue::NULL, &JsValue::from_str(&c), &JsValue::from_str(&o.font), &JsValue::from_bool(o.bold), &cb);
        }
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if current.get_untracked().is_some() { place() } else { pending_ok.set_value(true) }
    };
    let font_host = NodeRef::<Div>::new();
    Effect::new(move |_| {
        let Some(el) = font_host.get() else { return };
        let Some(fp) = host.with_value(|h| js_fn(h, "fontPicker")) else { return };
        let cb = Closure::<dyn FnMut(String)>::new(move |v: String| {
            let _ = font.try_set(v);
        })
        .into_js_value();
        let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&font.get_untracked()), &cb);
    });
    // Zeichen gleich bereit zum Tippen (wie im alten Fenster)
    let text_ref = NodeRef::<Input>::new();
    Effect::new(move |_| {
        if let Some(el) = text_ref.get() {
            let _ = el.focus();
            el.select();
        }
    });
    let info = move || shown.with(|s| s.as_ref().map(|(_, l)| match l.first() {
        Some(r) => {
            let g = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
            tx.tv("lt.info", &[("n", l.len().to_string()), ("w", g("w")), ("h", g("h"))])
        }
        None => t("lt.empty"),
    }).unwrap_or_default());
    // die Zeichen sind fremder Text – sie landen nur als Text im Fenster
    let warn = move || shown.with(|s| s.as_ref().map(|(chars, l)| {
        let loose: Vec<&str> = chars.iter().enumerate()
            .filter(|(i, _)| l.get(*i).map(|r| r["dropped"].as_f64().map(|d| d != 0.0 && !d.is_nan()).unwrap_or(false)).unwrap_or(false))
            .map(|(_, c)| c.as_str()).collect();
        if loose.is_empty() { String::new() } else { tx.tv("lt.dropped", &[("c", loose.join(" "))]) }
    }).unwrap_or_default());
    let ok_off = move || shown.with(|s| s.as_ref().map(|(_, l)| l.is_empty()).unwrap_or(false));
    let sel = move |id: &'static str, label: &'static str, list: &'static [&'static str], prefix: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {list.iter().map(|k| view! { <option value=*k selected=move || sig.get() == *k>{t(&format!("{prefix}{k}"))}</option> }).collect_view()}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, label: &'static str, step: &'static str, min: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /><em>"mm"</em></span></label>
        }
    };
    let chk = move |id: &'static str, label: &'static str, sig: RwSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;"><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sig.get() on:change=move |ev| sig.set(event_target_checked(&ev)) /></label>
        }
    };
    let fill = move |label: &'static str, v: &'static str| {
        view! { <button type="button" class="btn-secondary" data-fill=v on:click=move |_| text.set(v.to_string())>{label}</button> }
    };
    let show = |on: bool| if on { "" } else { "display:none" };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="lt-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(820px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("lt.title")}</h3>
                    <div class="dlg-hint">{t("lt.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            <input id="lt-text" type="text" maxlength="80" style="width:100%;box-sizing:border-box;font-size:1rem;" node_ref=text_ref
                                use:bind=text.read_only() on:input=move |ev| text.set(event_target_value(&ev)) />
                            <div style="display:flex;gap:4px;margin:4px 0;">
                                {fill("A–Z", "ABCDEFGHIJKLMNOPQRSTUVWXYZ")}
                                {fill("a–z", "abcdefghijklmnopqrstuvwxyz")}
                                {fill("0–9", "0123456789")}
                            </div>
                            {chk("lt-single", "lt.single", single)}
                            <label class="dlg-row"><span>{t("text.font")}</span><div id="lt-font" style="width:170px;" node_ref=font_host></div></label>
                            {chk("lt-bold", "text.bold", bold)}
                            {num_row("lt-thick", "lt.thicken", "0.1", "0", thick)}
                            {sel("lt-shape", "lt.shape", &SHAPES, "lt.shape.", shape)}
                            {sel("lt-edge", "lt.edge", &EDGES, "lt.edge.", edge)}
                            {num_row("lt-h", "lt.h", "1", "20", h)}
                            <div class="lt-only-w" style=move || show(matches!(shape.get().as_str(), "oval" | "square"))>{num_row("lt-w", "lt.w", "1", "20", w)}</div>
                            {num_row("lt-ring", "lt.ring", "0.5", "1.5", ring)}
                            {sel("lt-mount", "lt.mount", &MOUNTS, "lt.mount.", mount)}
                            <div class="lt-only-stick" style=move || show(mount.get() == "stick")>
                                {num_row("lt-sw", "lt.stickW", "0.5", "2", sw)}{num_row("lt-sl", "lt.stickL", "5", "5", sl)}
                            </div>
                            <div class="lt-only-hole" style=move || show(matches!(mount.get().as_str(), "hole" | "garland"))>{num_row("lt-hd", "lt.holeD", "0.5", "1", hd)}</div>
                        </div>
                        <div class="box-prev" style="min-height:280px;">
                            <div id="lt-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || shown.with(|s| s.as_ref().map(|(_, l)| preview(l)).unwrap_or_default())></div>
                            <div id="lt-info" class="dlg-hint">{info}</div>
                            <div id="lt-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="lt-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="lt-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("lt.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
