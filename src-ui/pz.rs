//! PUZZLE ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/puzzleGen.ts` (Klassen, Kennungen, Grenzen
//! beim Einlesen, „über die Auswahl“, Bild unter den Linien, 🎲 neues Muster), Rechnung aus puzzle.rs.
//! Das Bild lädt weiter das Fenster (Dateiauswahl, Bilddaten): `pick` öffnet die Auswahl und meldet Name, Seitenverhältnis
//! und Vorschau zurück. „Erstellen“ gibt Werte und Ergebnis zurück – das Fenster legt Linien und Bild in die Zeichnung.
use crate::dlg::{self, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::puzzle::{puzzle, PuzzleOptions};
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::prelude::*;

/// PUZZLE_SHAPES aus puzzle.ts
const SHAPES: [&str; 4] = ["rect", "rounded", "oval", "heart"];

#[derive(Clone, PartialEq)]
struct Loaded {
    name: String,
    ratio: f64,
    src: String,
}
fn loaded_of(v: &Value) -> Option<Loaded> {
    let ratio = v["ratio"].as_f64()?;
    Some(Loaded { name: v["name"].as_str()?.to_string(), ratio, src: v["src"].as_str().unwrap_or("").to_string() })
}
/// Text für ein Attribut in innerHTML (die Bildquelle kommt vom Fenster, trotzdem sicher einsetzen)
fn attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().into_iter().flatten().map(|q| [q[0].as_f64().unwrap_or(f64::NAN), q[1].as_f64().unwrap_or(f64::NAN)]).collect()
}

/// Inhalt der Vorschau wie showResult() in puzzleGen.ts: Umriss, Bild (beschnitten, wenn „nur im Puzzle“), Linien
fn preview(r: &Value, p: &PuzzleOptions, pic: Option<&str>, clip: bool) -> String {
    let d = |ps: &[[f64; 2]], close: bool| {
        let mut s: String = ps.iter().enumerate().map(|(k, q)| format!("{}{},{}", if k > 0 { "L" } else { "M" }, to_fixed(q[0], 2), to_fixed(p.h - q[1], 2))).collect();
        if close {
            s.push('Z');
        }
        s
    };
    let outline = d(&pts(&r["outline"]), true);
    let lines: String = r["lines"].as_array().into_iter().flatten().map(|l| d(&pts(&l["pts"]), false)).collect();
    let mut s = format!(r#"<path d="{outline}" class="box-panel"></path>"#);
    if let Some(src) = pic {
        let cp = if clip { r#" clip-path="url(#pz-clip-path)""# } else { "" };
        s.push_str(&format!(
            r#"<image href="{}" x="0" y="0" width="{}" height="{}" preserveAspectRatio="none" opacity="0.85"{cp}></image>"#,
            attr(src),
            js_num(p.w),
            js_num(p.h)
        ));
    }
    s.push_str(&format!(r##"<path d="{lines}" fill="none" stroke="#5a3a1c" stroke-width="{}"></path>"##, to_fixed(p.w.max(p.h) / 300.0, 2)));
    if pic.is_some() && clip {
        s.push_str(&format!(r#"<clipPath id="pz-clip-path"><path d="{outline}"></path></clipPath>"#));
    }
    s
}

/// Fenster öffnen. settings: Werte wie load() samt over/clip (bei Auswahl schon deren Größe), sel: Auswahl {x,y,w,h} in mm
/// oder null, ctx: {"img": Quelle des einzelnen ausgewählten Bildes oder null, "selImg": genau ein Bild ausgewählt,
/// "loaded": schon geladenes Bild {name, ratio, src} oder null}. pick(cb): Bild wählen, cb(JSON {name, ratio, src}).
/// done: {"o": Werte (PuzzleOptions + over/clip; Höhe beim geladenen Bild genau nach dem Seitenverhältnis), "r": Ergebnis}
#[wasm_bindgen]
pub fn open_puzzle_dialog(texts: &str, settings: &str, sel: &str, ctx: &str, pick: js_sys::Function, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: PuzzleOptions = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let raw: Value = serde_json::from_str(settings).unwrap_or(Value::Null);
    let sv: Value = serde_json::from_str(sel).unwrap_or(Value::Null);
    let sel: Option<(f64, f64)> = match (sv["w"].as_f64(), sv["h"].as_f64()) {
        (Some(w), Some(h)) => Some((w, h)),
        _ => None,
    };
    let cx: Value = serde_json::from_str(ctx).unwrap_or(Value::Null);
    let img: Option<String> = cx["img"].as_str().map(|s| s.to_string());
    let sel_img = cx["selImg"].as_bool().unwrap_or(false);
    let sig = |v: f64| signal(js_num(v));
    let (w, set_w) = sig(init.w);
    let (h, set_h) = sig(init.h);
    let (cols, set_cols) = sig(init.cols);
    let (rows, set_rows) = sig(init.rows);
    let (tab, set_tab) = sig(init.tab);
    let (jit, set_jit) = sig(init.jitter);
    let (shape, set_shape) = signal(init.shape.clone());
    let (seed, set_seed) = signal(init.seed);
    let (over, set_over) = signal(sel.is_some() && raw["over"].as_bool().unwrap_or(true));
    let (clip, set_clip) = signal(raw["clip"].as_bool().unwrap_or(true));
    let (loaded, set_loaded) = signal(loaded_of(&cx["loaded"]));
    // read() in puzzleGen.ts (Vorgabe = gespeicherter Wert); dazu, was preview() daraus macht
    let opts = Memo::new(move |_| {
        let mut p = PuzzleOptions {
            w: num(&w.get(), init.w, 10.0, 5000.0),
            h: num(&h.get(), init.h, 10.0, 5000.0),
            cols: num(&cols.get(), init.cols, 1.0, 60.0).round(),
            rows: num(&rows.get(), init.rows, 1.0, 60.0).round(),
            shape: shape.get(),
            tab: num(&tab.get(), init.tab, 60.0, 140.0),
            jitter: num(&jit.get(), init.jitter, 0.0, 100.0),
            seed: seed.get(),
        };
        let lo = loaded.get();
        let ov = lo.is_none() && over.get();
        if let (true, Some((sw, sh))) = (ov, sel) {
            p.w = sw;
            p.h = sh;
        }
        if let Some(l) = &lo {
            p.h = js_round(p.w * l.ratio * 10.0) / 10.0;
        }
        (p, ov)
    });
    // Felder nachziehen wie preview(): Größe der Auswahl, beim geladenen Bild die Höhe
    Effect::new(move |_| {
        let (p, ov) = opts.get();
        if let (true, Some((sw, sh))) = (ov, sel) {
            set_w.set(js_num(js_round(sw * 10.0) / 10.0));
            set_h.set(js_num(js_round(sh * 10.0) / 10.0));
        }
        if loaded.get_untracked().is_some() {
            set_h.set(js_num(p.h));
        }
    });
    let result = Memo::new(move |_| puzzle(&opts.get().0));
    let pick = StoredValue::new_local(pick);
    let load_image = move || {
        let cb = Closure::once_into_js(move |s: String| {
            if let Ok(v) = serde_json::from_str::<Value>(&s) {
                if let Some(l) = loaded_of(&v) {
                    let _ = set_loaded.try_set(Some(l));
                }
            }
        });
        let _ = pick.with_value(|f| f.call1(&JsValue::NULL, &cb));
    };
    let done = StoredValue::new_local(done);
    let place = move || {
        // wie „Erstellen“ im Fenster: Höhe beim geladenen Bild genau nach dem Seitenverhältnis, dann noch einmal rechnen
        let (mut p, ov) = opts.get_untracked();
        if let Some(l) = loaded.get_untracked() {
            p.h = p.w * l.ratio;
        }
        let r = puzzle(&p);
        let mut o = serde_json::to_value(&p).unwrap_or(Value::Null);
        if let Some(m) = o.as_object_mut() {
            m.insert("over".into(), Value::Bool(ov));
            m.insert("clip".into(), Value::Bool(clip.get_untracked()));
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, val: ReadSignal<String>, set: WriteSignal<String>, off: Signal<bool>| {
        view! {
            <label class="prop-row">{t(key)}<input id=id type="number" step=step min=min class="prop-input" prop:disabled=move || off.get()
                prop:value=move || val.get() on:input=move |ev| set.set(event_target_value(&ev)) /></label>
        }
    };
    let never = Signal::derive(|| false);
    let w_off = Signal::derive(move || opts.get().1);
    let h_off = Signal::derive(move || opts.get().1 || loaded.get().is_some());
    let icon = t("_icon");
    let hint = t(if sel.is_some() { "pz.hintSel" } else { "pz.hint" });
    dlg::open(move || {
        view! {
            <div id="puzzle-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } if ev.key() == "Enter" { place(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:620px;">
                    <h3><span inner_html=icon.clone()></span>{t("pz.title")}</h3>
                    <div class="dlg-hint">{t("pz.desc")}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            <button id="pz-load" class="btn-secondary" type="button" style="width:100%;margin-bottom:6px;" on:click=move |_| load_image()>{format!("📷 {}", t("pz.load"))}</button>
                            <div id="pz-loaded" class="dlg-hint" style=move || if loaded.get().is_some() { "" } else { "display:none;" }>
                                {move || loaded.get().map(|l| format!("📷 {}", l.name)).unwrap_or_default()}
                            </div>
                            <label class="prop-row pz-only-sel" style=move || if loaded.get().is_some() { "cursor:pointer;display:none;" } else { "cursor:pointer;" }>
                                <span>{t("pz.over")}</span>
                                <input id="pz-over" type="checkbox" style="width:auto;" prop:disabled=sel.is_none() prop:checked=move || over.get()
                                    on:change=move |ev| set_over.set(event_target_checked(&ev)) /></label>
                            <label class="prop-row pz-only-img" title=t("pz.clipTip")
                                style=move || if loaded.get().is_some() || (sel_img && opts.get().1) { "cursor:pointer;" } else { "cursor:pointer;display:none;" }>
                                <span>{t("pz.clip")}</span>
                                <input id="pz-clip" type="checkbox" style="width:auto;" prop:checked=move || clip.get() on:change=move |ev| set_clip.set(event_target_checked(&ev)) /></label>
                            {num_row("pz-w", "pz.w", "1", "10", w, set_w, w_off)}
                            {num_row("pz-h", "pz.h", "1", "10", h, set_h, h_off)}
                            <label class="prop-row">{t("pz.shape")}
                                <select id="pz-shape" class="prop-input" style="width:auto;" prop:value=move || shape.get() on:change=move |ev| set_shape.set(event_target_value(&ev))>
                                    {SHAPES.iter().map(|k| view! { <option value=*k selected=move || shape.get() == *k>{t(&format!("pz.shape.{k}"))}</option> }).collect_view()}
                                </select></label>
                            {num_row("pz-cols", "pz.cols", "1", "1", cols, set_cols, never)}
                            {num_row("pz-rows", "pz.rows", "1", "1", rows, set_rows, never)}
                            {num_row("pz-tab", "pz.tab", "5", "60", tab, set_tab, never)}
                            {num_row("pz-jit", "pz.jitter", "5", "0", jit, set_jit, never)}
                            <button id="pz-dice" class="btn-secondary" type="button" style="width:100%;margin-top:6px;"
                                on:click=move |_| set_seed.set(1.0 + (js_sys::Math::random() * 99999.0).floor())>{format!("🎲 {}", t("pz.dice"))}</button>
                        </div>
                        <div class="box-prev">
                            <svg id="pz-svg" viewBox=move || { let p = opts.get().0; format!("-2 -2 {} {}", js_num(p.w + 4.0), js_num(p.h + 4.0)) }
                                inner_html=move || {
                                    let (p, ov) = opts.get();
                                    let lo = loaded.get();
                                    let pic = lo.as_ref().map(|l| l.src.clone()).or_else(|| if ov { img.clone() } else { None }).filter(|s| !s.is_empty());
                                    preview(&result.get(), &p, pic.as_deref(), clip.get() && (lo.is_some() || sel_img))
                                }></svg>
                            <div id="pz-info" class="dlg-hint">{move || {
                                let (p, _) = opts.get();
                                let r = result.get();
                                let f = |k: &str| to_fixed(r[k].as_f64().unwrap_or(f64::NAN), 1);
                                tx.tv("pz.info", &[("n", js_num(p.cols * p.rows)), ("w", f("pieceW")), ("h", f("pieceH")), ("W", to_fixed(p.w, 0)), ("H", to_fixed(p.h, 0))])
                            }}</div>
                        </div>
                    </div>
                    <div class="dlg-hint">{hint.clone()}</div>
                    <div class="dlg-buttons">
                        <button id="pz-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="pz-ok" class="btn-primary" on:click=move |_| place()>{format!("✔ {}", t("pz.create"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
