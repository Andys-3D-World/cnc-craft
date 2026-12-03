//! FAMILIEN-DEKO ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/familyGen.ts` (Felder, Grenzen beim
//! Einlesen, Vorschau wie aufgehängt, Hinweise), Rechnung aus familydeco.rs.
//! Die Schrift liest weiter das Fenster: `host.trace(text, font, bold, cb)` zeichnet einen Namen nach (traceName) und ruft
//! cb mit {area, lines}; `host.fontPicker(el, font, cb)` baut die Schriftauswahl. Jeder Name wird nur einmal nachgezeichnet.
//! „Aufs Bett“ gibt Werte und Ergebnis zurück – das Fenster legt die Teile in die Zeichnung.
use crate::dlg::{self, bind, num, Texts};
use crate::familydeco::{family_deco, FamilyOptions};
use crate::jsmath::to_fixed;
use crate::nameconnect::{bounds, union, ScoreLine};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use leptos::html::Div;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const LAYOUTS: [&str; 3] = ["branch", "joined", "tree"];
const BARS: [&str; 2] = ["plain", "branch"];
const INNERS: [&str; 2] = ["engrave", "score"];
const MOTIFS: [&str; 12] = ["ball", "star", "heart", "bell", "tree", "arch", "egg", "flower", "mitten", "stocking", "hat", "snowman"];
const MAX_NAMES: usize = 12;

/// Text-Schlüssel des Motivs wie motifKey() in familyDeco.ts
fn motif_key(m: &str) -> String {
    match m {
        "hat" => "fam.motif.hat".into(),
        "mitten" | "stocking" | "snowman" => format!("fbx.shape.{m}"),
        _ => format!("orn.shape.{m}"),
    }
}

/// Werte des Fensters (Opts in familyGen.ts)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    layout: String,
    motif: String,
    bar: String,
    size: f64,
    hole_d: f64,
    inner: String,
    family: String,
    names: String,
    font: String,
    bold: bool,
}

/// was das Fenster außerdem weiß
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ctx {
    bed_w: f64,
    bed_h: f64,
}

fn name_list(s: &str) -> Vec<String> {
    s.split('\n').map(|x| x.trim().chars().take(30).collect::<String>()).filter(|x| !x.is_empty()).collect()
}
fn cut(s: &str, n: usize) -> String {
    // wie slice(0, n) im Fenster (UTF-16-Einheiten)
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}
fn key(text: &str, font: &str, bold: bool) -> String {
    format!("{text}|{font}|{bold}")
}

/// Vorschau wie previewSvg() in familyGen.ts
fn preview(r: &Value) -> String {
    let parts: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let m = |v: &Value| -> Multi { serde_json::from_value(v.clone()).unwrap_or_default() };
    let cuts: Vec<Multi> = parts.iter().map(|p| m(&p["cut"])).collect();
    let Ok(all) = union(&cuts) else { return String::new() };
    let b = bounds(&all);
    if !b.x0.is_finite() {
        return String::new();
    }
    let span = (b.x1 - b.x0).max(b.y1 - b.y0);
    let pad = span * 0.04 + 1.0;
    let sw = span / 400.0;
    let xy = |x: f64, y: f64| format!("{},{}", to_fixed(x - b.x0 + pad, 2), to_fixed(b.y1 - y + pad, 2));
    let d = |mm: &Multi| {
        let mut s = String::new();
        for poly in mm {
            for rg in poly {
                for (i, q) in rg.iter().enumerate() {
                    s.push_str(if i > 0 { "L" } else { "M" });
                    s.push_str(&xy(q[0], q[1]));
                }
                s.push('Z');
            }
        }
        s
    };
    let ln = |l: &ScoreLine| {
        let mut s = String::new();
        for (i, q) in l.pts.iter().enumerate() {
            s.push_str(if i > 0 { "L" } else { "M" });
            s.push_str(&xy(q[0], q[1]));
        }
        if l.closed {
            s.push('Z');
        }
        s
    };
    let threads: String = r["threads"].as_array().into_iter().flatten().map(|th| {
        let (a, c) = (&th[0], &th[1]);
        format!(
            r##"<path d="M{}L{}" stroke="#9aa3ad" stroke-width="{}" stroke-dasharray="{}"/>"##,
            xy(a[0].as_f64().unwrap_or(f64::NAN), a[1].as_f64().unwrap_or(f64::NAN)),
            xy(c[0].as_f64().unwrap_or(f64::NAN), c[1].as_f64().unwrap_or(f64::NAN)),
            to_fixed(sw, 2),
            to_fixed(sw * 4.0, 2)
        )
    }).collect();
    let body: String = parts.iter().zip(&cuts).map(|(p, c)| {
        let lines: Vec<ScoreLine> = serde_json::from_value(p["lines"].clone()).unwrap_or_default();
        format!(
            r##"<path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#ffd28a" stroke-width="{}"/><path d="{}" fill="#5a3a1c" fill-rule="evenodd"/><path d="{}" fill="none" stroke="#3ccf4e" stroke-width="{}" stroke-linecap="round"/>"##,
            d(c), to_fixed(sw, 2), d(&m(&p["engrave"])), lines.iter().map(|l| ln(l)).collect::<String>(), to_fixed(sw * 1.6, 2)
        )
    }).collect();
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:280px;\">\n    {threads}\n    {body}</svg>",
        to_fixed(b.x1 - b.x0 + 2.0 * pad, 2), to_fixed(b.y1 - b.y0 + 2.0 * pad, 2)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Fenster öffnen. settings: Werte (load() in familyGen.ts), ctx: {bedW, bedH}, host: {trace, fontPicker},
/// done: wird mit {"o": Werte, "r": Ergebnis von family_deco} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_family_dialog(texts: &str, settings: &str, ctx: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let o: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let layout = RwSignal::new(o.layout.clone());
    let motif = RwSignal::new(o.motif.clone());
    let bar = RwSignal::new(o.bar.clone());
    let inner = RwSignal::new(o.inner.clone());
    let family = RwSignal::new(o.family.clone());
    let names = RwSignal::new(o.names.clone());
    let size = RwSignal::new(crate::jsmath::js_num(o.size));
    let hd = RwSignal::new(crate::jsmath::js_num(o.hole_d));
    let font = RwSignal::new(o.font.clone());
    let bold = RwSignal::new(o.bold);
    let (def_size, def_hd) = (o.size, o.hole_d);
    // wie read(): Zahl größer 0, sonst der Startwert
    let read = move || {
        let n = |s: RwSignal<String>, d: f64| {
            let v = num(&s.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
            if v.is_finite() && v > 0.0 { v } else { d }
        };
        Opts {
            layout: layout.get(),
            motif: motif.get(),
            bar: bar.get(),
            inner: inner.get(),
            size: n(size, def_size),
            hole_d: n(hd, def_hd),
            family: cut(&family.get(), 40),
            names: cut(&names.get(), 600),
            font: font.get(),
            bold: bold.get(),
        }
    };
    // nachgezeichnete Namen (Text|Schrift|fett → Fläche und Linien), kommen vom Fenster
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Ergebnis zu den aktuellen Werten – None, solange noch ein Name nachgezeichnet wird
    let current = Memo::new(move |_| {
        let b = read();
        let list = name_list(&b.names);
        let (f, bd) = (b.font.clone(), b.bold);
        let get = |s: &str| -> Option<OrnamentText> {
            if s.trim().is_empty() {
                return Some(OrnamentText::default());
            }
            traced.with(|m| m.get(&key(s, &f, bd)).cloned())
        };
        let fam = get(&b.family)?;
        let nm: Option<Vec<OrnamentText>> = list.iter().take(MAX_NAMES).map(|x| get(x)).collect();
        let nm = nm?;
        let fo = FamilyOptions { layout: b.layout.clone(), motif: b.motif.clone(), bar: b.bar.clone(), size: b.size, hole_d: b.hole_d, inner: b.inner.clone() };
        let r = family_deco(&fo, &fam, &nm).unwrap_or_else(|e| serde_json::json!({ "parts": [], "threads": [], "error": e, "w": 0, "h": 0 }));
        Some((b, r, list.len()))
    });
    // angezeigt wird das letzte fertige Ergebnis (wie im alten Fenster, bis die Schrift da ist)
    let shown = Memo::new(move |prev: Option<&Option<(Opts, Value, usize)>>| current.get().or_else(|| prev.cloned().flatten()));
    let place = move || {
        let Some((b, r, _)) = current.get_untracked() else { return };
        if r["error"].as_str().map(|e| !e.is_empty()).unwrap_or(false) {
            return;
        }
        let out = serde_json::json!({ "o": b, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // fehlende Namen beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let b = read();
        let mut want: Vec<String> = vec![b.family.clone()];
        want.extend(name_list(&b.names).into_iter().take(MAX_NAMES));
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
        for s in want {
            if s.trim().is_empty() {
                continue;
            }
            let k = key(&s, &b.font, b.bold);
            if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
                continue;
            }
            asked.update_value(|a| { a.insert(k.clone()); });
            let cb = Closure::once_into_js(move |json: String| {
                let v: OrnamentText = serde_json::from_str(&json).unwrap_or_default();
                let _ = traced.try_update(|m| { m.insert(k, v); });
                if pending_ok.try_get_value() == Some(true) && current.try_get_untracked().flatten().is_some() {
                    pending_ok.set_value(false);
                    place();
                }
            });
            let _ = tr.call4(&JsValue::NULL, &JsValue::from_str(&s), &JsValue::from_str(&b.font), &JsValue::from_bool(b.bold), &cb);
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
        let cb = Closure::<dyn FnMut(String)>::new(move |f: String| { let _ = font.try_set(f); }).into_js_value();
        let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&font.get_untracked()), &cb);
    });
    let has_error = move || shown.with(|s| s.as_ref().map(|(_, r, _)| r["error"].as_str().map(|e| !e.is_empty()).unwrap_or(false)).unwrap_or(false));
    let info = move || {
        let Some((_, r, n_names)) = shown.get() else { return String::new() };
        let err = r["error"].as_str().unwrap_or("");
        if !err.is_empty() {
            return t(err);
        }
        let (w, h) = (r["w"].as_f64().unwrap_or(f64::NAN), r["h"].as_f64().unwrap_or(f64::NAN));
        let n = r["parts"].as_array().map(|a| a.len()).unwrap_or(0);
        let mut s = tx.tv("fam.info", &[("n", n.to_string()), ("w", to_fixed(w, 0)), ("h", to_fixed(h, 0))]);
        if n_names > MAX_NAMES {
            s.push_str(" · ");
            s.push_str(&tx.tv("fam.warn.many", &[("n", MAX_NAMES.to_string())]));
        }
        if w > ctx.bed_w || h > ctx.bed_h {
            s.push_str(" · ⚠ ");
            s.push_str(&t("fam.warn.bed"));
        }
        s
    };
    let sel = move |id: &'static str, key: &'static str, opts: Vec<(String, String)>, sig: RwSignal<String>, bar_only: bool| {
        view! {
            <label class=if bar_only { "dlg-row fam-bar-only" } else { "dlg-row " }
                style=move || if bar_only && layout.get() == "tree" { "display:none" } else { "" }><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| { let v2 = v.clone(); view! { <option value=v selected=move || sig.get() == v2>{l}</option> } }).collect_view()}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row "><span>{t(key)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /><em>"mm"</em></span></label>
        }
    };
    let list = move |l: &[&str], prefix: &str| l.iter().map(|k| (k.to_string(), t(&format!("{prefix}{k}")))).collect::<Vec<_>>();
    let names_ref = NodeRef::<leptos::html::Textarea>::new();
    // mehrzeiliges Feld: Wert einmal setzen (Namen sind fremder Text – nur als Wert, nie als HTML)
    Effect::new(move |_| {
        if let Some(el) = names_ref.get() {
            if el.value() != names.get_untracked() {
                el.set_value(&names.get_untracked());
            }
        }
    });
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="fam-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(780px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("fam.title")}</h3>
                    <div class="dlg-hint">{t("fam.desc")}</div>
                    <div style="display:grid;grid-template-columns:280px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            {sel("fam-layout", "fam.layout", list(&LAYOUTS, "fam.layout."), layout, false)}
                            <label class="dlg-row"><span>{t("fam.family")}</span>
                                <input id="fam-family" type="text" maxlength="40" style="width:160px;" use:bind=family.read_only() on:input=move |ev| family.set(event_target_value(&ev)) /></label>
                            <label class="dlg-row" style="align-items:start;"><span>{t("fam.names")}</span>
                                <textarea id="fam-names" rows="5" style="width:160px;resize:vertical;" node_ref=names_ref on:input=move |ev| names.set(event_target_value(&ev))></textarea></label>
                            {sel("fam-motif", "fam.motif", MOTIFS.iter().map(|k| (k.to_string(), t(&motif_key(k)))).collect(), motif, true)}
                            {sel("fam-bar", "fam.bar", list(&BARS, "fam.bar."), bar, true)}
                            {num_row("fam-size", "fam.size", "1", "20", size)}
                            {num_row("fam-hd", "orn.holeD", "0.5", "1", hd)}
                            <label class="dlg-row"><span>{t("text.font")}</span><div id="fam-font" style="width:160px;" node_ref=font_host></div></label>
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("text.bold")}</span>
                                <input id="fam-bold" type="checkbox" style="width:auto;" prop:checked=move || bold.get() on:change=move |ev| bold.set(event_target_checked(&ev)) /></label>
                            {sel("fam-inner", "orn.inner", list(&INNERS, "orn.inner."), inner, false)}
                        </div>
                        <div class="box-prev" style="min-height:280px;">
                            <div id="fam-svg" style="flex:1;display:flex;align-items:center;" inner_html=move || shown.with(|s| s.as_ref().filter(|(_, r, _)| r["error"].as_str().map(|e| e.is_empty()).unwrap_or(true)).map(|(_, r, _)| preview(r)).unwrap_or_default())></div>
                            <div id="fam-info" class="dlg-hint">{info}</div>
                        </div>
                    </div>
                    <div id="fam-note" class="dlg-hint">{move || format!("{} {}", t(&format!("fam.note.{}", layout.get())), t("fbx.note.fit"))}</div>
                    <div class="dlg-buttons">
                        <button id="fam-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="fam-ok" class="btn-primary" prop:disabled=has_error on:click=move |_| ok_click()>{format!("✔ {}", t("orn.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
