//! WORTPLÄTTCHEN-ANHÄNGER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/wordTilesGen.ts` (Wörter,
//! Familienname und Jahr, zwei Schriften, Form, Größe, Punkte, einzeln oder graviert, Würfel), Anordnung und Platten aus
//! wordtiles.rs, Buchstaben und Zahlen eingepasst mit ornament.rs (fitText, Herz-Motiv) – wie build() im alten Fenster.
//! Die Schrift liest weiter das Fenster: `host.trace(text, font, bold, cb)` zeichnet einen Text nach und ruft cb mit
//! {area, lines}; jeder Text nur einmal. `host.fontPicker(el, font, cb)` baut eine Schriftauswahl.
//! „Aufs Bett“ gibt Werte (mit Würfel-Zahl), Platten, Plättchen-Gravuren und Fuß-Text zurück – das Fenster legt sie ab.
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, to_fixed};
use crate::nameconnect::{union, Bounds, ScoreLine};
use crate::ornament::{fit_text, motif, round_rect, OrnamentText};
use crate::polyclip::Multi;
use crate::wordtiles::{run, Job, WordTileOptions};
use leptos::html::{Div, Textarea};
use leptos::prelude::*;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const HEART: &str = "♥";
/// Vorgaben wie DEF (read() fällt auf diese zurück)
const DEF_D: f64 = 90.0;
const DEF_FRAME: f64 = 4.0;
const DEF_FOOT: f64 = 30.0;
const DEF_HOLE: f64 = 4.0;
/// Punktwerte wie POINTS in wordTiles.ts
const POINTS_DE: [(&str, u32); 29] = [
    ("A", 1), ("B", 3), ("C", 4), ("D", 1), ("E", 1), ("F", 4), ("G", 2), ("H", 2), ("I", 1), ("J", 6), ("K", 4), ("L", 2), ("M", 3), ("N", 1),
    ("O", 2), ("P", 4), ("Q", 10), ("R", 1), ("S", 1), ("T", 1), ("U", 1), ("V", 6), ("W", 3), ("X", 8), ("Y", 10), ("Z", 3), ("Ä", 6), ("Ö", 8), ("Ü", 6),
];
const POINTS_EN: [(&str, u32); 26] = [
    ("A", 1), ("B", 3), ("C", 3), ("D", 2), ("E", 1), ("F", 4), ("G", 2), ("H", 4), ("I", 1), ("J", 8), ("K", 5), ("L", 1), ("M", 3), ("N", 1),
    ("O", 1), ("P", 3), ("Q", 10), ("R", 1), ("S", 1), ("T", 1), ("U", 1), ("V", 4), ("W", 4), ("X", 8), ("Y", 4), ("Z", 10),
];

/// Werte in der Reihenfolge von read() in wordTilesGen.ts, dahinter die Würfel-Zahl (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    words: String,
    line1: String,
    line2: String,
    tile_font: String,
    foot_font: String,
    shape: String,
    d: f64,
    frame: f64,
    footer: f64,
    hole_d: f64,
    points: String,
    separate: bool,
    seed: f64,
}

fn points(table: &str, ch: &str) -> Option<u32> {
    let l: &[(&str, u32)] = match table {
        "de" => &POINTS_DE,
        "en" => &POINTS_EN,
        _ => return None,
    };
    l.iter().find(|(c, _)| *c == ch).map(|(_, n)| *n).filter(|n| *n > 0)
}

/// Ein Text, den das Fenster nachzeichnen soll
#[derive(Clone, PartialEq)]
struct Want {
    text: String,
    font: String,
    bold: bool,
}
fn key(w: &Want) -> String {
    format!("{}\u{1}{}\u{1}{}", w.text, w.font, w.bold)
}

/// Gravuren je Plättchen und Fuß-Text (OrnamentText kennt keinen Vergleich – gilt immer als neu)
#[derive(Clone)]
struct Marks(Vec<OrnamentText>, OrnamentText);
impl PartialEq for Marks {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}
fn ot_json(t: &OrnamentText) -> Value {
    serde_json::json!({ "area": t.area, "lines": t.lines })
}

struct Tile {
    ch: String,
    cx: f64,
    cy: f64,
    s: f64,
}
fn tiles_of(r: &Value) -> Vec<Tile> {
    r["tiles"].as_array().into_iter().flatten().map(|t| Tile {
        ch: t["ch"].as_str().unwrap_or("").to_string(),
        cx: t["cx"].as_f64().unwrap_or(f64::NAN),
        cy: t["cy"].as_f64().unwrap_or(f64::NAN),
        s: t["s"].as_f64().unwrap_or(f64::NAN),
    }).collect()
}
/// Umriss eines Plättchens wie tileOutline() (Quadrat mit leicht runden Ecken, ohne Schlusspunkt)
fn tile_outline(t: &Tile) -> Vec<[f64; 2]> {
    let m = round_rect(t.cx - t.s / 2.0, t.cy - t.s / 2.0, t.cx + t.s / 2.0, t.cy + t.s / 2.0, t.s * 0.08);
    let mut r = m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
    r.pop();
    r
}
fn bx(x0: f64, y0: f64, x1: f64, y1: f64) -> Bounds {
    Bounds { x0, y0, x1, y1 }
}
fn text_box(r: &Value) -> Bounds {
    let g = |k: &str| r["textBox"][k].as_f64().unwrap_or(f64::NAN);
    bx(g("x0"), g("y0"), g("x1"), g("y1"))
}

/// Welche Texte gebraucht werden (Buchstaben und Zahlen fett in der Plättchen-Schrift, Fuß-Zeilen) – wie build()
fn wanted(o: &Opts, r: &Value) -> Vec<Want> {
    let mut out = Vec::new();
    for tl in tiles_of(r) {
        if tl.ch == HEART {
            continue;
        }
        out.push(Want { text: tl.ch.clone(), font: o.tile_font.clone(), bold: true });
        if let Some(n) = points(&o.points, &tl.ch) {
            out.push(Want { text: n.to_string(), font: o.tile_font.clone(), bold: true });
        }
    }
    let (l1, l2) = (o.line1.trim(), o.line2.trim());
    if !l1.is_empty() {
        out.push(Want { text: l1.to_string(), font: o.foot_font.clone(), bold: false });
    }
    if !l2.is_empty() {
        out.push(Want { text: l2.to_string(), font: o.tile_font.clone(), bold: false });
    }
    out
}

/// Gravuren je Plättchen und der Fuß-Text – der Rest von build() im alten Fenster
fn marks(o: &Opts, r: &Value, tr: &HashMap<String, OrnamentText>) -> Option<Marks> {
    let get = |text: &str, font: &str, bold: bool| tr.get(&key(&Want { text: text.to_string(), font: font.to_string(), bold })).cloned();
    let has_table = o.points != "none";
    let mut tile_marks = Vec::new();
    for tl in tiles_of(r) {
        let s = tl.s;
        let mut parts: Vec<OrnamentText> = Vec::new();
        if tl.ch == HEART {
            parts.push(OrnamentText { area: motif("hearts", tl.cx, tl.cy, s * 0.62), lines: Vec::new() });
        } else {
            // Buchstabe etwas links oben, Zahl klein unten rechts (wie bei den Spielsteinen)
            let big = if has_table {
                bx(tl.cx - s * 0.36, tl.cy - s * 0.27, tl.cx + s * 0.22, tl.cy + s * 0.33)
            } else {
                bx(tl.cx - s * 0.33, tl.cy - s * 0.3, tl.cx + s * 0.33, tl.cy + s * 0.3)
            };
            parts.push(fit_text(&get(&tl.ch, &o.tile_font, true)?, big, 100.0));
            if let Some(n) = points(&o.points, &tl.ch) {
                let b = bx(tl.cx + s * 0.2, tl.cy - s * 0.42, tl.cx + s * 0.42, tl.cy - s * 0.2);
                parts.push(fit_text(&get(&n.to_string(), &o.tile_font, true)?, b, 100.0));
            }
        }
        let area = union(&parts.iter().map(|p| p.area.clone()).collect::<Vec<_>>()).ok()?;
        tile_marks.push(OrnamentText { area, lines: parts.into_iter().flat_map(|p| p.lines).collect() });
    }
    // Fuß: Familienname oben (größer), Jahr darunter
    let b = text_box(r);
    let (l1, l2) = (o.line1.trim(), o.line2.trim());
    let mut foot = OrnamentText::default();
    let split = b.y0 + (b.y1 - b.y0) * 0.36;
    let mut add = |tx: OrnamentText| -> Option<()> {
        foot.area = union(&[foot.area.clone(), tx.area]).ok()?;
        foot.lines.extend(tx.lines);
        Some(())
    };
    if !l1.is_empty() {
        let bb = if l2.is_empty() { bx(b.x0, b.y0, b.x1, b.y1) } else { bx(b.x0, split + (b.y1 - b.y0) * 0.04, b.x1, b.y1) };
        add(fit_text(&get(l1, &o.foot_font, false)?, bb, 100.0))?;
    }
    if !l2.is_empty() {
        let bb = if l1.is_empty() { bx(b.x0, b.y0, b.x1, b.y1) } else { bx(b.x0, b.y0, b.x1, split - (b.y1 - b.y0) * 0.02) };
        add(fit_text(&get(l2, &o.tile_font, false)?, bb, 100.0))?;
    }
    Some(Marks(tile_marks, foot))
}

/// Vorschau wie previewSvg() in wordTilesGen.ts
fn preview(o: &Opts, r: &Value, tile_marks: &[OrnamentText], foot: &OrnamentText) -> String {
    let rr = o.d / 2.0;
    let pad = 3.0;
    let v = |y: f64| to_fixed(rr + 8.0 - y, 2);
    let h = |x: f64| to_fixed(x + rr + pad, 2);
    let d = |m: &Multi| {
        let mut s = String::new();
        for p in m {
            for rg in p {
                for (i, q) in rg.iter().enumerate() {
                    s.push_str(if i > 0 { "L" } else { "M" });
                    s.push_str(&format!("{},{}", h(q[0]), v(q[1])));
                }
                s.push('Z');
            }
        }
        s
    };
    let ln = |ls: &[ScoreLine]| {
        let mut s = String::new();
        for l in ls {
            for (i, q) in l.pts.iter().enumerate() {
                s.push_str(if i > 0 { "L" } else { "M" });
                s.push_str(&format!("{},{}", h(q[0]), v(q[1])));
            }
            if l.closed {
                s.push('Z');
            }
        }
        s
    };
    let m = |k: &str| -> Multi { serde_json::from_value(r[k].clone()).unwrap_or_default() };
    let tiles: Multi = tiles_of(r).iter().map(|tl| {
        let mut o = tile_outline(tl);
        if let Some(f) = o.first().copied() {
            o.push(f);
        }
        vec![o]
    }).collect();
    let marks: Multi = tile_marks.iter().flat_map(|m| m.area.clone()).collect();
    let mlines: Vec<ScoreLine> = tile_marks.iter().flat_map(|m| m.lines.clone()).collect();
    let sw = to_fixed(o.d / 300.0, 2);
    format!(
        r##"<svg viewBox="0 0 {} {}" style="width:100%;max-height:330px;">
    <path d="{}" fill="#6b4423" fill-rule="evenodd"/>
    <path d="{}" fill="#efdcb4" stroke="#b89a6a" stroke-width="{sw}"/>
    <path d="{}" fill="#3b2a18" fill-rule="evenodd"/>
    <path d="{}" fill="none" stroke="#3b2a18" stroke-width="{sw}"/>
    <path d="{}" fill="#d7b27f" fill-rule="evenodd" stroke="#8a6a40" stroke-width="{sw}"/>
    <path d="{}" fill="#5a3a1c" fill-rule="evenodd"/>
    <path d="{}" fill="none" stroke="#5a3a1c" stroke-width="{sw}"/></svg>"##,
        js_num(o.d + 2.0 * pad),
        js_num(o.d + 16.0),
        d(&m("back")),
        d(&tiles),
        d(&marks),
        ln(&mlines),
        d(&m("front")),
        d(&foot.area),
        ln(&foot.lines)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Fenster öffnen. settings: Werte (load() in wordTilesGen.ts), host: {trace, fontPicker},
/// done: wird mit {"o": Werte samt seed, "r": Platten, "tileMarks": [...], "foot": {...}} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_word_tiles_dialog(texts: &str, settings: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let f = |k: &str| js_num(raw[k].as_f64().unwrap_or(f64::NAN));
    let words = RwSignal::new(s("words"));
    let l1 = RwSignal::new(s("line1"));
    let l2 = RwSignal::new(s("line2"));
    let tile_font = RwSignal::new(s("tileFont"));
    let foot_font = RwSignal::new(s("footFont"));
    let shape = RwSignal::new(s("shape"));
    let d = RwSignal::new(f("d"));
    let frame = RwSignal::new(f("frame"));
    let foot = RwSignal::new(f("footer"));
    let hole = RwSignal::new(f("holeD"));
    let pts = RwSignal::new(s("points"));
    let mode = RwSignal::new(if raw["separate"].as_bool().unwrap_or(false) { "sep".to_string() } else { "eng".to_string() });
    // gewürfelte Anordnung bleibt beim Bearbeiten erhalten
    let seed = RwSignal::new({
        let v = raw["seed"].as_f64().unwrap_or(0.0);
        if v != 0.0 && v.is_finite() { v } else { 0.0 }
    });
    // wie read(): Grenzen, Vorgabe = DEF
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64, hi: f64| num(&sg.get(), d, lo, hi);
        Opts {
            words: words.get(),
            line1: l1.get(),
            line2: l2.get(),
            tile_font: tile_font.get(),
            foot_font: foot_font.get(),
            shape: shape.get(),
            d: n(d, DEF_D, 40.0, 1000.0),
            frame: n(frame, DEF_FRAME, 1.5, 50.0),
            footer: n(foot, DEF_FOOT, 15.0, 45.0),
            hole_d: n(hole, DEF_HOLE, 1.5, 20.0),
            points: pts.get(),
            separate: mode.get() == "sep",
            seed: seed.get(),
        }
    };
    // Anordnung und Platten (ohne Schrift)
    let wire = Memo::new(move |_| {
        let o = read();
        let wo = WordTileOptions { shape: o.shape.clone(), d: o.d, frame: o.frame, footer: o.footer, hole_d: o.hole_d, words: o.words.clone() };
        let w = run(&Job { o: wo, seed: o.seed }).ok();
        (o, w)
    });
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Ergebnis: None, solange ein Text noch nachgezeichnet wird; Some((o, None)) wenn Rust scheitert
    let current = Memo::new(move |_| {
        let (o, w) = wire.get();
        let Some(w) = w else { return Some((o, None)) };
        let mk = traced.with(|m| marks(&o, &w["r"], m))?;
        Some((o, Some((w, mk))))
    });
    type Shown = (Opts, Value, Marks);
    let shown = Memo::new(move |prev: Option<&Option<Shown>>| match current.get() {
        Some((o, Some((w, mk)))) => Some((o, w, mk)),
        _ => prev.cloned().flatten(),
    });
    let tile_count = |w: &Value| w["r"]["tiles"].as_array().map(|a| a.len()).unwrap_or(0);
    let place = move || {
        let Some((o, Some((w, Marks(tm, ft))))) = current.get_untracked() else { return };
        if tile_count(&w) == 0 {
            return;
        }
        let out = serde_json::json!({ "o": o, "r": w["r"], "tileMarks": tm.iter().map(ot_json).collect::<Vec<_>>(), "foot": ot_json(&ft) }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // fehlende Texte beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let (o, w) = wire.get();
        let Some(w) = w else { return };
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
        for want in wanted(&o, &w["r"]) {
            let k = key(&want);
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
            let _ = tr.call4(&JsValue::NULL, &JsValue::from_str(&want.text), &JsValue::from_str(&want.font), &JsValue::from_bool(want.bold), &cb);
        }
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if current.get_untracked().is_some() { place() } else { pending_ok.set_value(true) }
    };
    let (tf_host, ff_host) = (NodeRef::<Div>::new(), NodeRef::<Div>::new());
    for (nr, sig) in [(tf_host, tile_font), (ff_host, foot_font)] {
        Effect::new(move |_| {
            let Some(el) = nr.get() else { return };
            let Some(fp) = host.with_value(|h| js_fn(h, "fontPicker")) else { return };
            let cb = Closure::<dyn FnMut(String)>::new(move |v: String| {
                let _ = sig.try_set(v);
            })
            .into_js_value();
            let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&sig.get_untracked()), &cb);
        });
    }
    // Wörter: Wert einmal setzen (Namen sind fremder Text – nur als Wert) und gleich bereit zum Tippen
    let words_ref = NodeRef::<Textarea>::new();
    Effect::new(move |_| {
        if let Some(el) = words_ref.get() {
            if el.value() != words.get_untracked() {
                el.set_value(&words.get_untracked());
            }
            let _ = el.focus();
        }
    });
    let info = move || shown.with(|s| s.as_ref().map(|(o, w, _)| {
        let tiles = tiles_of(&w["r"]);
        match tiles.first() {
            Some(tl) => tx.tv("wt.info", &[("n", tiles.len().to_string()), ("s", to_fixed(tl.s, 1)), ("d", js_num(o.d))]),
            None => t("wt.empty"),
        }
    }).unwrap_or_default());
    // nicht untergebrachte Wörter: fremder Text – nur als Text
    let warn = move || shown.with(|s| s.as_ref().map(|(_, w, _)| {
        let un: Vec<&str> = w["lay"]["unplaced"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        if un.is_empty() { String::new() } else { tx.tv("wt.unplaced", &[("w", un.join(", "))]) }
    }).unwrap_or_default());
    let ok_off = move || shown.with(|s| s.as_ref().map(|(_, w, _)| tile_count(w) == 0).unwrap_or(false));
    let sel = move |id: &'static str, label: &'static str, list: Vec<(&'static str, String)>, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {list.into_iter().map(|(v, l)| view! { <option value=v selected=move || sig.get() == v>{l}</option> }).collect_view()}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, label: &'static str, step: &'static str, min: &'static str, unit: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /><em>{unit}</em></span></label>
        }
    };
    let txt_row = move |id: &'static str, label: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><input id=id type="text" maxlength="40" style="width:170px;"
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /></label>
        }
    };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="wt-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("wt.title")}</h3>
                    <div class="dlg-hint">{t("wt.desc")}</div>
                    <div style="display:grid;grid-template-columns:310px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            <div class="dlg-row"><span>{t("wt.words")}</span></div>
                            <textarea id="wt-words" rows="4" style="width:100%;box-sizing:border-box;font-size:0.95rem;" node_ref=words_ref
                                on:input=move |ev| words.set(event_target_value(&ev))></textarea>
                            <div class="dlg-hint" style="margin:2px 0 6px;">{t("wt.wordsHint")}</div>
                            {txt_row("wt-l1", "wt.line1", l1)}
                            {txt_row("wt-l2", "wt.line2", l2)}
                            <label class="dlg-row"><span>{t("wt.tileFont")}</span><div id="wt-tf" style="width:170px;" node_ref=tf_host></div></label>
                            <label class="dlg-row"><span>{t("wt.footFont")}</span><div id="wt-ff" style="width:170px;" node_ref=ff_host></div></label>
                            {sel("wt-shape", "wt.shape", vec![("round", t("wt.shape.round")), ("rect", t("wt.shape.rect"))], shape)}
                            {num_row("wt-d", "wt.d", "1", "40", "mm", d)}
                            {num_row("wt-frame", "wt.frame", "0.5", "1.5", "mm", frame)}
                            {num_row("wt-foot", "wt.footer", "1", "15", "%", foot)}
                            {num_row("wt-hole", "wt.holeD", "0.5", "1.5", "mm", hole)}
                            {sel("wt-points", "wt.points", vec![("en", t("wt.points.en")), ("de", t("wt.points.de")), ("none", t("wt.points.none"))], pts)}
                            {sel("wt-mode", "wt.mode", vec![("sep", t("wt.mode.sep")), ("eng", t("wt.mode.eng"))], mode)}
                            <button id="wt-dice" class="btn-secondary" type="button" style="width:100%;margin-top:6px;"
                                on:click=move |_| seed.set(1.0 + (js_sys::Math::random() * 99999.0).floor())>{format!("🎲 {}", t("wt.dice"))}</button>
                        </div>
                        <div class="box-prev" style="min-height:300px;">
                            <div id="wt-svg" style="flex:1;display:flex;align-items:center;"
                                inner_html=move || shown.with(|s| s.as_ref().map(|(o, w, mk)| preview(o, &w["r"], &mk.0, &mk.1)).unwrap_or_default())></div>
                            <div id="wt-info" class="dlg-hint">{info}</div>
                            <div id="wt-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{t("wt.hint")}</div>
                    <div class="dlg-buttons">
                        <button id="wt-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="wt-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("wt.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
