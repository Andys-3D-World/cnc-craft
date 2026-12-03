//! ETIKETT, SCHLÜSSELANHÄNGER, BILDERRAHMEN ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie
//! `src/editor/smallPartsGen.ts` (Felder je Teil, Grenzen beim Einlesen, Vorschau mit Gravur, Hinweise), Teile aus
//! smallparts.rs, Text ins Textfeld eingepasst mit ornament.rs (fitText).
//! Die Schrift liest weiter das Fenster: `host.trace(text, font, cb)` zeichnet den Text nach und ruft cb mit
//! {area, lines}; `host.fontPicker(el, font, cb)` baut die Schriftauswahl. „OK“ gibt Werte, Text, Schrift, Teile und
//! Gravur zurück – das Fenster legt alles in die Zeichnung.
use crate::dlg::{self, bind, fix, num, Texts};
use crate::jsmath::{js_num, to_fixed};
use crate::nameconnect::bounds;
use crate::polyclip::Multi;
use crate::smallparts::{build, Job};
use leptos::html::Div;
use leptos::prelude::*;
use serde_json::{json, Map, Value};
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Ty {
    Num(f64, f64, f64, &'static str),
    Sel(&'static str, &'static [(&'static str, &'static str)]),
    Check(bool),
}
type Field = (&'static str, &'static str, Ty);

const KEY_SHAPES: [&str; 3] = ["pill", "round", "rect"];
const FRAME_STYLES: [&str; 3] = ["plain", "rounded", "scallop"];
const HOLES: [(&str, &str); 3] = [("0", "0"), ("1", "1"), ("2", "2")];

/// Felder je Teil wie FIELDS in smallPartsGen.ts
fn fields(kind: &str) -> Vec<Field> {
    match kind {
        "label" => vec![
            ("width", "part.width", Ty::Num(80.0, 10.0, 1000.0, "1")),
            ("height", "part.height", Ty::Num(30.0, 5.0, 1000.0, "1")),
            ("radius", "part.radius", Ty::Num(4.0, 0.0, 200.0, "0.5")),
            ("holes", "part.holes", Ty::Sel("1", &HOLES)),
            ("holeD", "part.holeD", Ty::Num(4.0, 0.5, 50.0, "0.5")),
        ],
        "keychain" => vec![
            ("shape", "part.shape", Ty::Sel("pill", &[])),
            ("width", "part.width", Ty::Num(60.0, 15.0, 300.0, "1")),
            ("height", "part.height", Ty::Num(22.0, 8.0, 200.0, "1")),
            ("holeD", "part.holeD", Ty::Num(5.0, 2.0, 30.0, "0.5")),
            ("ring", "part.ring", Ty::Num(3.0, 1.0, 20.0, "0.5")),
        ],
        _ => vec![
            ("photoW", "part.photoW", Ty::Num(100.0, 20.0, 1000.0, "1")),
            ("photoH", "part.photoH", Ty::Num(150.0, 20.0, 1000.0, "1")),
            ("border", "part.border", Ty::Num(20.0, 5.0, 200.0, "1")),
            ("overlap", "part.overlap", Ty::Num(4.0, 1.0, 30.0, "0.5")),
            ("clear", "part.clear", Ty::Num(0.5, 0.0, 5.0, "0.1")),
            ("style", "part.style", Ty::Sel("rounded", &[])),
            ("hanger", "part.hanger", Ty::Check(true)),
        ],
    }
}

fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Pfad wie dPath() in smallPartsGen.ts (Y nach unten gespiegelt, um dx verschoben)
fn d_path(m: &Multi, dx: f64) -> String {
    let mut s = String::new();
    for p in m {
        for r in p {
            for (i, q) in r.iter().enumerate() {
                s.push_str(&format!("{}{},{}", if i > 0 { "L" } else { "M" }, to_fixed(q[0] + dx, 2), to_fixed(-q[1], 2)));
            }
            s.push('Z');
        }
    }
    s
}

/// Vorschau wie preview() in smallPartsGen.ts
fn preview(parts: &[Value], engrave: &[Value]) -> String {
    let (mut x, mut y0, mut y1) = (0.0f64, f64::INFINITY, f64::NEG_INFINITY);
    let mut html = String::new();
    for (i, p) in parts.iter().enumerate() {
        let cut = multi(&p["cut"]);
        let b = bounds(&cut);
        let dx = x - b.x0;
        html.push_str(&format!(r##"<path d="{}" fill="#d8a56a" fill-rule="evenodd" stroke="#3a2412" stroke-width="0.3"/>"##, d_path(&cut, dx)));
        let area = engrave.get(i).map(|e| multi(&e["area"])).unwrap_or_default();
        if !area.is_empty() {
            html.push_str(&format!(r##"<path d="{}" fill="#5a3a1c" fill-rule="evenodd"/>"##, d_path(&area, dx)));
        }
        y0 = y0.min(-b.y1);
        y1 = y1.max(-b.y0);
        x += b.x1 - b.x0 + 6.0;
    }
    format!(r#"<svg viewBox="-2 {} {} {}" style="width:100%;height:280px;">{html}</svg>"#, js_num(y0 - 2.0), js_num(x - 2.0), js_num(y1 - y0 + 4.0))
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// Fenster öffnen. kind: "label" | "keychain" | "frame", saved: gemerkte Werte (auch text, font), host: {trace, fontPicker},
/// done: wird mit {"v": Werte, "text", "font", "r": Teile, "eng": Gravur je Teil} gerufen („OK“)
#[wasm_bindgen]
pub fn open_part_dialog(texts: &str, kind: &str, saved: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let kind: &'static str = match kind { "label" => "label", "keychain" => "keychain", _ => "frame" };
    let saved: Map<String, Value> = serde_json::from_str::<Value>(saved).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let has_text = kind != "frame";
    let flds = fields(kind);
    // Startwerte wie String(saved[id] ?? def) im alten Fenster
    let start = |id: &str, def: String| match saved.get(id) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => js_num(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Bool(b)) => b.to_string(),
        _ => def,
    };
    let sigs: Vec<(Field, RwSignal<String>, RwSignal<bool>)> = flds
        .iter()
        .map(|fd| {
            let (id, _, ty) = *fd;
            match ty {
                Ty::Num(def, ..) => (*fd, RwSignal::new(start(id, js_num(def))), RwSignal::new(false)),
                Ty::Sel(def, _) => (*fd, RwSignal::new(start(id, def.to_string())), RwSignal::new(false)),
                Ty::Check(def) => (*fd, RwSignal::new(String::new()), RwSignal::new(saved.get(id).map(|v| v == &Value::Bool(true)).unwrap_or(def))),
            }
        })
        .collect();
    let sigs = StoredValue::new(sigs);
    let text = RwSignal::new(saved.get("text").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| if kind == "keychain" { "Andreas".into() } else { String::new() }));
    let font = RwSignal::new(saved.get("font").and_then(|v| v.as_str()).unwrap_or("Open Sans").to_string());
    // wie read(): Zahl in die Grenzen, keine Zahl = Vorgabe
    let read = move || {
        let mut v = Map::new();
        sigs.with_value(|ss| {
            for ((id, _, ty), s, c) in ss {
                let val = match ty {
                    Ty::Check(_) => Value::Bool(c.get()),
                    Ty::Sel(..) => Value::String(s.get()),
                    Ty::Num(def, lo, hi, _) => {
                        let n = num(&s.get(), f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
                        json!(if n.is_finite() { n.max(*lo).min(*hi) } else { *def })
                    }
                };
                v.insert(id.to_string(), val);
            }
        });
        Value::Object(v)
    };
    let parts = Memo::new(move |_| {
        let v = read();
        let r = build(&Job { kind: kind.to_string(), v: v.clone() }).ok();
        (v, r)
    });
    // nachgezeichneter Text: (Text, Schrift, {area, lines}) – kommt vom Fenster, sobald es fertig ist
    let traced = RwSignal::new(None::<(String, String, Value)>);
    let pending_ok = StoredValue::new(false);
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    // Gravur je Teil wie im alten Fenster: nur mit Textfeld und wenn es Text gibt
    let engrave = move |r: &Value, txt: &Value| -> Vec<Value> {
        let has = txt["area"].as_array().map(|a| !a.is_empty()).unwrap_or(false) || txt["lines"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
        r["parts"].as_array().into_iter().flatten().map(|p| {
            if !p["textBox"].is_null() && has {
                crate::ornament::parts(&json!({ "op": "fitText", "text": txt, "box": p["textBox"], "pct": 100 })).unwrap_or_else(|_| json!({ "area": [], "lines": [] }))
            } else {
                json!({ "area": [], "lines": [] })
            }
        }).collect()
    };
    // was angezeigt wird: Teile und der zuletzt fertig nachgezeichnete Text (wie im alten Fenster erst, wenn beides da ist)
    let shown = Memo::new(move |_| {
        let (v, r) = parts.get();
        let r = r?;
        let txt = if has_text { traced.get()?.2 } else { json!({ "area": [], "lines": [] }) };
        let eng = engrave(&r, &txt);
        Some((v, r, eng))
    });
    let place = move || {
        let Some((v, r, eng)) = shown.get_untracked() else { return };
        let out = json!({ "v": v, "text": text.get_untracked(), "font": font.get_untracked(), "r": r, "eng": eng }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    let current = move || traced.with_untracked(|tr| tr.as_ref().map(|(a, b, _)| *a == text.get_untracked() && *b == font.get_untracked()).unwrap_or(false));
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if !has_text || current() { place() } else { pending_ok.set_value(true) }
    };
    if has_text {
        Effect::new(move |_| {
            let (s, f) = (text.get(), font.get());
            let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
            let (s2, f2) = (s.clone(), f.clone());
            let cb = Closure::once_into_js(move |json: String| {
                if text.try_get_untracked().as_deref() != Some(s2.as_str()) || font.try_get_untracked().as_deref() != Some(f2.as_str()) {
                    return; // inzwischen anderer Text oder andere Schrift
                }
                let v: Value = serde_json::from_str(&json).unwrap_or(json!({ "area": [], "lines": [] }));
                let _ = traced.try_set(Some((s2, f2, v)));
                if pending_ok.try_get_value() == Some(true) {
                    pending_ok.set_value(false);
                    place();
                }
            });
            let _ = tr.call3(&JsValue::NULL, &JsValue::from_str(&s), &JsValue::from_str(&f), &cb);
        });
    }
    let font_host = NodeRef::<Div>::new();
    Effect::new(move |_| {
        let Some(el) = font_host.get() else { return };
        let Some(fp) = host.with_value(|h| js_fn(h, "fontPicker")) else { return };
        let cb = Closure::<dyn FnMut(String)>::new(move |f: String| { let _ = font.try_set(f); }).into_js_value();
        let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&font.get_untracked()), &cb);
    });
    let info = move || {
        let Some((_, r, _)) = shown.get() else { return String::new() };
        let bs: Vec<_> = r["parts"].as_array().into_iter().flatten().map(|p| bounds(&multi(&p["cut"]))).collect();
        let w = bs.iter().map(|b| b.x1 - b.x0).fold(f64::NEG_INFINITY, f64::max);
        let h = bs.iter().map(|b| b.y1 - b.y0).fold(f64::NEG_INFINITY, f64::max);
        tx.tv("part.info", &[("n", bs.len().to_string()), ("w", fix(w, 1)), ("h", fix(h, 1))])
    };
    let warn = move || {
        let Some((_, r, _)) = shown.get() else { return String::new() };
        r["warnings"].as_array().into_iter().flatten().map(|w| t(w.as_str().unwrap_or(""))).collect::<Vec<_>>().join(" ")
    };
    let opts = move |id: &str, list: &'static [(&'static str, &'static str)]| -> Vec<(String, String)> {
        if !list.is_empty() {
            list.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()
        } else if id == "shape" {
            KEY_SHAPES.iter().map(|k| (k.to_string(), t(&format!("part.shape.{k}")))).collect()
        } else {
            FRAME_STYLES.iter().map(|k| (k.to_string(), t(&format!("part.style.{k}")))).collect()
        }
    };
    let row = move |fd: Field, s: RwSignal<String>, c: RwSignal<bool>| {
        let (id, key, ty) = fd;
        let eid = format!("sp-{id}");
        match ty {
            Ty::Num(_, lo, hi, step) => view! {
                <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num"><input id=eid type="number" min=js_num(lo) max=js_num(hi) step=step
                    use:bind=s.read_only() on:input=move |ev| s.set(event_target_value(&ev)) /><em>"mm"</em></span></label>
            }.into_any(),
            Ty::Sel(_, list) => view! {
                <label class="dlg-row"><span>{t(key)}</span><select id=eid prop:value=move || s.get() on:change=move |ev| s.set(event_target_value(&ev))>
                    {opts(id, list).into_iter().map(|(v, l)| { let v2 = v.clone(); view! { <option value=v selected=move || s.get() == v2>{l}</option> } }).collect_view()}
                </select></label>
            }.into_any(),
            Ty::Check(_) => view! {
                <label class="dlg-row" style="cursor:pointer;"><span>{t(key)}</span>
                    <input id=eid type="checkbox" style="width:auto;" prop:checked=move || c.get() on:change=move |ev| c.set(event_target_checked(&ev)) /></label>
            }.into_any(),
        }
    };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="part-dialog-overlay" class="dlg-overlay" data-preset=kind
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }>
                <div class="dlg-box" role="dialog">
                    <h3><span inner_html=icon.clone()></span>{t(&format!("part.{kind}.title"))}</h3>
                    <div class="dlg-hint">{t(&format!("part.{kind}.desc"))}</div>
                    <div class="box-grid">
                        <div class="box-fields">
                            {sigs.with_value(|ss| ss.iter().map(|(fd, s, c)| row(*fd, *s, *c)).collect_view())}
                            {has_text.then(|| view! {
                                <label class="dlg-row"><span>{t("part.text")}</span>
                                    <input id="sp-text" type="text" maxlength="40" use:bind=text.read_only() on:input=move |ev| text.set(event_target_value(&ev)) /></label>
                                <div class="dlg-row"><span>{t("text.font")}</span><div id="sp-font" style="width:170px;" node_ref=font_host></div></div>
                            })}
                        </div>
                        <div class="box-prev">
                            <div id="sp-svg" inner_html=move || shown.get().map(|(_, r, eng)| preview(r["parts"].as_array().map(|a| a.as_slice()).unwrap_or(&[]), &eng)).unwrap_or_default()></div>
                            <div id="sp-info" class="dlg-hint">{info}</div>
                            <div id="sp-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="sp-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="sp-ok" class="btn-primary" on:click=move |_| ok_click()>"✔"</button>
                    </div>
                </div>
            </div>
        }
    })
}
