//! GEBURTSBUCHSTABE ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/birthLetterGen.ts` (Name, Schriften,
//! Buchstabe, Höhe, Dicke, Rand, Datum, Geburtsdaten, bis zu 3 Bilder, Motive, Vorschau, Hinweise). Rust rechnet den Buchstaben
//! (dicker machen, joints.rs), die Aufteilung (birthletter.rs), Symbole, Motive und die Vorschau.
//! Beim Fenster bleibt, was nur der Browser kann: `host.trace(text, font, bold, cb)` / `host.traceLine(text, cb)` zeichnen
//! Schrift nach ({area, lines, w, h}, links unten bei 0), `host.dateText(iso)` schreibt das Datum in der Sprache aus,
//! `host.pickImage(platz, cb)` / `host.dropImage(i)` laden und entfernen Bilder (Antwort: Liste {name, ratio, src}),
//! `host.fontPicker(el, font, cb)` baut die Schriftauswahl. „Aufs Bett“ gibt Werte und Teile zurück – das Fenster legt sie
//! (mit den Bildern) in die Zeichnung.
use crate::birthletter::{divider_lines, fit_lines, icon_lines, layout_birth, Bx, LayoutInput, Line, Size};
use crate::dlg::{self, bind, num, Texts};
use crate::gcodesim::{mn, mx};
use crate::joints::offset_area;
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::polyclip::Multi;
use leptos::html::{Div, Input};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const MOTIF_KINDS: [&str; 5] = ["heart", "star", "leaf", "flower", "butterfly"];
/// Vorgaben wie DEF in birthLetterGen.ts (read() fällt auf diese zurück)
const DEF_HEIGHT: f64 = 200.0;
const DEF_MARGIN: f64 = 5.0;
const DEF_BOLD: f64 = 7.0;
const DEF_NAME_SIZE: f64 = 16.0;
const DEF_INFO_SIZE: f64 = 4.0;
const DEF_MOTIF_COUNT: f64 = 14.0;
const DEF_MOTIF_SIZE: f64 = 9.0;

type XY = [f64; 2];

/// Werte in der Reihenfolge von read() in birthLetterGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    letter: String,
    letter_font: String,
    height: f64,
    margin: f64,
    bold: f64,
    name: String,
    name_font: String,
    name_size: f64,
    date: String,
    time: String,
    length: String,
    weight: String,
    feet: bool,
    info_size: f64,
    motifs: Vec<String>,
    motif_count: f64,
    motif_size: f64,
}

/// eigenes Bild, wie das Fenster es beschreibt (die Bytes bleiben dort)
#[derive(Deserialize, Clone, Debug, PartialEq)]
struct Pic {
    name: String,
    ratio: f64,
    src: String,
}

/// nachgezeichnete Schrift (traceArea / traceLine im alten Fenster)
#[derive(Deserialize, Clone, Debug, Default)]
struct Tr {
    #[serde(default)]
    area: Multi,
    #[serde(default)]
    lines: Vec<Line>,
    #[serde(default)]
    w: f64,
    #[serde(default)]
    h: f64,
}

/// fertiger Buchstabe (Built im alten Fenster); images: (Nummer des Bilds, Kästchen)
#[derive(Clone, Debug)]
struct Built {
    letter: Multi,
    name_area: Multi,
    lines: Vec<Line>,
    images: Vec<(usize, Bx)>,
    warnings: Vec<String>,
    w: f64,
    h: f64,
}
impl PartialEq for Built {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// höchstens n Zeichen (UTF-16 wie slice(0, n))
fn cut(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<u16>>())
}

fn map_mp(m: &Multi, f: impl Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| f(q)).collect()).collect()).collect()
}

/// wie normalize(): links unten bei (0, 0), w/h = Breite/Höhe (nur Außenringe zählen)
fn normalize(area: &Multi, lines: &[Line]) -> (Multi, Vec<Line>, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut take = |[x, y]: XY| {
        x0 = mn(x0, x);
        x1 = mx(x1, x);
        y0 = mn(y0, y);
        y1 = mx(y1, y);
    };
    for p in area {
        for &q in &p[0] {
            take(q);
        }
    }
    for l in lines {
        for &q in &l.pts {
            take(q);
        }
    }
    if !x0.is_finite() {
        return (Vec::new(), Vec::new(), 0.0, 0.0);
    }
    let mv = |[x, y]: XY| [x - x0, y - y0];
    (map_mp(area, mv), lines.iter().map(|l| Line { closed: l.closed, pts: l.pts.iter().map(|&q| mv(q)).collect() }).collect(), x1 - x0, y1 - y0)
}

/// Geometrie aus (0 … w, 0 … h) ins Kästchen b, Seitenverhältnis bleibt
fn into(w: f64, h: f64, b: &Bx) -> impl Fn(XY) -> XY {
    let k = mn(b.w / w, b.h / h);
    let (ox, oy) = (b.x + (b.w - w * k) / 2.0, b.y + (b.h - h * k) / 2.0);
    move |[x, y]: XY| [ox + x * k, oy + y * k]
}

fn bx(v: &Value) -> Option<Bx> {
    serde_json::from_value(v.clone()).ok()
}

/// alle Texte, die nachgezeichnet sein müssen: (Schlüssel, Text, Schrift, fett) – Schrift None = Einzellinie
fn needed(o: &Opts, date_text: &str) -> Vec<(String, String, Option<String>, bool)> {
    let mut v = Vec::new();
    let letter = cut(&{
        let l = o.letter.trim();
        let n = o.name.trim();
        if !l.is_empty() { l.to_string() } else if !n.is_empty() { n.to_string() } else { "A".to_string() }
    }, 1)
    .to_uppercase();
    v.push((area_key(&letter, &o.letter_font, true), letter, Some(o.letter_font.clone()), true));
    let name = o.name.trim();
    if !name.is_empty() {
        v.push((area_key(name, &o.name_font, false), name.to_string(), Some(o.name_font.clone()), false));
    }
    if !date_text.is_empty() {
        v.push((line_key(date_text), date_text.to_string(), None, false));
    }
    for t in [&o.time, &o.length, &o.weight] {
        let t = t.trim();
        if !t.is_empty() {
            v.push((line_key(t), t.to_string(), None, false));
        }
    }
    v
}
fn area_key(text: &str, font: &str, bold: bool) -> String {
    format!("A\u{1}{text}\u{1}{font}\u{1}{bold}")
}
fn line_key(text: &str) -> String {
    format!("L\u{1}{text}")
}

/// build() aus birthLetterGen.ts; None = kein Buchstabe (Einzellinien-Schrift oder leer)
fn build(o: &Opts, date_text: &str, pics: &[Pic], tr: &HashMap<String, Tr>) -> Option<Built> {
    let need = needed(o, date_text);
    let get = |i: usize| tr.get(&need[i].0).cloned().unwrap_or_default();
    let l = get(0);
    if l.area.is_empty() {
        return None;
    }
    let mut k = o.height / mx(1e-6, l.h);
    let mut letter = map_mp(&l.area, |[x, y]| [x * k, y * k]);
    if o.bold > 0.0 {
        let grown = normalize(&offset_area(&letter, o.height * o.bold / 100.0).ok()?, &[]);
        k = o.height / mx(1e-6, grown.3);
        letter = map_mp(&grown.0, |[x, y]| [x * k, y * k]);
    }
    let big_h = o.height;
    let mut at = 1;
    let name = if o.name.trim().is_empty() { None } else { at += 1; Some(get(at - 1)) };
    let date = if date_text.is_empty() { None } else { at += 1; Some(get(at - 1)) };
    let icon_h = big_h * 0.07;
    let text_h = big_h * o.info_size / 100.0;
    let mut defs: Vec<(&str, Option<Tr>)> = Vec::new();
    for (icon, t) in [("clock", &o.time), ("ruler", &o.length), ("scale", &o.weight)] {
        if !t.trim().is_empty() {
            at += 1;
            defs.push((icon, Some(get(at - 1))));
        }
    }
    if o.feet {
        defs.push(("feet", None));
    }
    let sizes: Vec<(f64, f64)> = defs
        .iter()
        .map(|(_, t)| {
            let tw = t.as_ref().map(|t| text_h * t.w / mx(1e-6, t.h)).unwrap_or(0.0);
            (mx(icon_h, tw), icon_h + if t.is_some() { text_h * 1.4 } else { 0.0 })
        })
        .collect();
    let input = LayoutInput {
        letter: letter.clone(),
        height: big_h,
        margin: o.margin,
        name_ratio: name.as_ref().map(|n| n.w / mx(1e-6, n.h)).unwrap_or(0.0),
        name_size: o.name_size,
        date_ratio: date.as_ref().map(|d| d.w / mx(1e-6, d.h)).unwrap_or(0.0),
        date_size: o.info_size * 1.1,
        infos: sizes.iter().map(|&(w, h)| Size { w, h }).collect(),
        images: pics.iter().map(|p| Some(p.ratio)).collect(),
        image_max: 42.0,
        motifs: if o.motifs.is_empty() { 0.0 } else { o.motif_count },
        motif_size: o.motif_size,
    };
    let lay = layout_birth(&input);
    let mut lines: Vec<Line> = Vec::new();
    let mut name_area: Multi = Vec::new();
    let moved = |ls: &[Line], f: &dyn Fn(XY) -> XY| -> Vec<Line> { ls.iter().map(|l| Line { closed: l.closed, pts: l.pts.iter().map(|&q| f(q)).collect() }).collect() };
    if let (Some(n), Some(b)) = (&name, bx(&lay["name"])) {
        let f = into(n.w, n.h, &b);
        name_area = map_mp(&n.area, &f);
        lines.extend(moved(&n.lines, &f));
    }
    if let (Some(d), Some(b)) = (&date, bx(&lay["date"])) {
        let f = into(d.w, d.h, &b);
        lines.extend(moved(&d.lines, &f));
    }
    if let Some(d) = bx(&lay["divider"]) {
        lines.extend(moved(&divider_lines(d.w, d.h), &|[x, y]| [x + d.x, y + d.y]));
    }
    if let Some(infos) = lay["infos"].as_array() {
        for (i, v) in infos.iter().enumerate() {
            let Some(b) = bx(v) else { continue };
            let s = b.w / sizes[i].0;
            let ih = icon_h * s;
            lines.extend(fit_lines(&icon_lines(defs[i].0), &Bx { x: b.x, y: b.y + b.h - ih, w: b.w, h: ih }));
            if let Some(t) = &defs[i].1 {
                let f = into(t.w, t.h, &Bx { x: b.x, y: b.y, w: b.w, h: text_h * s });
                lines.extend(moved(&t.lines, &f));
            }
        }
    }
    if let Some(ms) = lay["motifs"].as_array() {
        for (i, v) in ms.iter().enumerate() {
            if let Some(b) = bx(v) {
                lines.extend(fit_lines(&icon_lines(&o.motifs[i % o.motifs.len()]), &b));
            }
        }
    }
    let images: Vec<(usize, Bx)> = lay["images"].as_array().map(|a| a.iter().enumerate().filter_map(|(i, v)| bx(v).map(|b| (i, b))).collect()).unwrap_or_default();
    let warnings = lay["warnings"].as_array().map(|a| a.iter().filter_map(|w| w.as_str().map(String::from)).collect()).unwrap_or_default();
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &letter {
        for &[x, y] in &p[0] {
            x1 = mx(x1, x);
            y1 = mx(y1, y);
        }
    }
    Some(Built { letter, name_area, lines, images, warnings, w: x1, h: y1 })
}

/// previewSvg() aus birthLetterGen.ts
fn preview(b: &Built, pics: &[Pic]) -> String {
    let pad = mx(b.w, b.h) * 0.03 + 1.0;
    let xx = |x: f64| to_fixed(x + pad, 2);
    let yy = |y: f64| to_fixed(b.h - y + pad, 2);
    let d = |m: &Multi| -> String {
        let mut s = String::new();
        for p in m {
            for r in p {
                for (i, &[x, y]) in r.iter().enumerate() {
                    s.push_str(&format!("{}{},{}", if i > 0 { "L" } else { "M" }, xx(x), yy(y)));
                }
                s.push('Z');
            }
        }
        s
    };
    let ln: String = b
        .lines
        .iter()
        .map(|l| {
            let mut s: String = l.pts.iter().enumerate().map(|(i, &[x, y])| format!("{}{},{}", if i > 0 { "L" } else { "M" }, xx(x), yy(y))).collect();
            if l.closed {
                s.push('Z');
            }
            s
        })
        .collect();
    let sw = mx(b.w, b.h) / 500.0;
    let imgs: String = b
        .images
        .iter()
        .filter_map(|(i, bx)| pics.get(*i).map(|p| (p, bx)))
        .map(|(p, bx)| {
            format!(
                r#"<image href="{}" x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="xMidYMid meet" style="mix-blend-mode:multiply;opacity:.85"/>"#,
                p.src,
                xx(bx.x),
                yy(bx.y + bx.h),
                to_fixed(bx.w, 2),
                to_fixed(bx.h, 2)
            )
        })
        .collect();
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:340px;\">\n    <path d=\"{}\" fill=\"#e6c9a0\" fill-rule=\"evenodd\" stroke=\"#ffd28a\" stroke-width=\"{}\"/>{}\n    <path d=\"{}\" fill=\"#5a3a1c\" fill-rule=\"evenodd\"/>\n    <path d=\"{}\" fill=\"none\" stroke=\"#5a3a1c\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>",
        to_fixed(b.w + 2.0 * pad, 2),
        to_fixed(b.h + 2.0 * pad, 2),
        d(&b.letter),
        to_fixed(sw, 2),
        imgs,
        d(&b.name_area),
        ln,
        to_fixed(sw * 1.2, 2)
    )
}

/// f() im alten Fenster: eine Nachkommastelle, ohne „.0“
fn f1(v: f64) -> String {
    js_num(to_fixed(v, 1).parse::<f64>().unwrap_or(f64::NAN))
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

fn pics_of(json: &str) -> Option<Vec<Pic>> {
    serde_json::from_str(json).ok()
}

/// Fenster öffnen. settings: Werte (load() in birthLetterGen.ts, Datum schon gesetzt), pics: Liste {name, ratio, src},
/// host: siehe oben, done: wird mit {"o": Werte, "b": {letter, nameArea, lines, images: [{i, box}], w, h}} gerufen
#[wasm_bindgen]
pub fn open_birth_letter_dialog(texts: &str, settings: &str, pics: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let fv = |k: &str| js_num(raw[k].as_f64().unwrap_or(f64::NAN));
    let name = RwSignal::new(s("name"));
    let name_font = RwSignal::new(s("nameFont"));
    let ns = RwSignal::new(fv("nameSize"));
    let letter = RwSignal::new(s("letter"));
    let letter_font = RwSignal::new(s("letterFont"));
    let hgt = RwSignal::new(fv("height"));
    let bold = RwSignal::new(fv("bold"));
    let margin = RwSignal::new(fv("margin"));
    let date = RwSignal::new(s("date"));
    let time = RwSignal::new(s("time"));
    let len = RwSignal::new(s("length"));
    let wt = RwSignal::new(s("weight"));
    let feet = RwSignal::new(raw["feet"].as_bool().unwrap_or(false));
    let is = RwSignal::new(fv("infoSize"));
    let motifs = RwSignal::new(raw["motifs"].as_array().map(|a| a.iter().filter_map(|m| m.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default());
    let mc = RwSignal::new(fv("motifCount"));
    let msz = RwSignal::new(fv("motifSize"));
    let pics = RwSignal::new(pics_of(pics).unwrap_or_default());
    // wie read(): Grenzen, Vorgabe = DEF
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64, hi: f64| num(&sg.get(), d, lo, hi);
        Opts {
            letter: cut(letter.get().trim(), 1),
            letter_font: letter_font.get(),
            height: n(hgt, DEF_HEIGHT, 60.0, 1500.0),
            margin: n(margin, DEF_MARGIN, 1.0, 50.0),
            bold: n(bold, DEF_BOLD, 0.0, 25.0),
            name: cut(&name.get(), 40),
            name_font: name_font.get(),
            name_size: n(ns, DEF_NAME_SIZE, 5.0, 40.0),
            date: date.get(),
            time: cut(&time.get(), 20),
            length: cut(&len.get(), 20),
            weight: cut(&wt.get(), 20),
            feet: feet.get(),
            info_size: n(is, DEF_INFO_SIZE, 1.0, 15.0),
            motifs: MOTIF_KINDS.iter().filter(|m| motifs.with(|l| l.iter().any(|x| x == *m))).map(|m| m.to_string()).collect(),
            motif_count: js_round(n(mc, DEF_MOTIF_COUNT, 0.0, 60.0)),
            motif_size: n(msz, DEF_MOTIF_SIZE, 3.0, 60.0),
        }
    };
    let host = StoredValue::new_local(host);
    let date_text = Memo::new(move |_| {
        let iso = date.get();
        host.with_value(|h| js_fn(h, "dateText")).and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&iso)).ok()).and_then(|v| v.as_string()).unwrap_or_default()
    });
    let traced = RwSignal::new(HashMap::<String, Tr>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Ergebnis: None, solange Schrift noch nachgezeichnet wird; Some(None) = kein Buchstabe
    let current = Memo::new(move |_| {
        let o = read();
        let dt = date_text.get();
        let need = needed(&o, &dt);
        if !traced.with(|m| need.iter().all(|(k, ..)| m.contains_key(k))) {
            return None;
        }
        let b = pics.with(|p| traced.with(|m| build(&o, &dt, p, m)));
        Some((o, b))
    });
    let shown = Memo::new(move |prev: Option<&Option<Option<Built>>>| match current.get() {
        Some((_, b)) => Some(b),
        None => prev.cloned().flatten(),
    });
    let place = move || {
        let Some((o, Some(b))) = current.get_untracked() else { return };
        let out = json!({
            "o": o,
            "b": {
                "letter": b.letter, "nameArea": b.name_area, "lines": b.lines,
                "images": b.images.iter().map(|(i, bx)| json!({ "i": i, "box": bx })).collect::<Vec<_>>(),
                "w": b.w, "h": b.h,
            }
        })
        .to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // fehlende Texte beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let o = read();
        let dt = date_text.get();
        for (k, text, font, bold) in needed(&o, &dt) {
            if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
                continue;
            }
            let Some(tr) = host.with_value(|h| js_fn(h, if font.is_some() { "trace" } else { "traceLine" })) else { continue };
            asked.update_value(|a| {
                a.insert(k.clone());
            });
            let cb = Closure::once_into_js(move |json: String| {
                let v: Tr = serde_json::from_str(&json).unwrap_or_default();
                let _ = traced.try_update(|m| {
                    m.insert(k, v);
                });
                if pending_ok.try_get_value() == Some(true) && current.try_get_untracked().flatten().is_some() {
                    pending_ok.set_value(false);
                    place();
                }
            });
            let _ = match font {
                Some(f) => tr.call4(&JsValue::NULL, &JsValue::from_str(&text), &JsValue::from_str(&f), &JsValue::from_bool(bold), &cb),
                None => tr.call2(&JsValue::NULL, &JsValue::from_str(&text), &cb),
            };
        }
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if current.get_untracked().is_some() { place() } else { pending_ok.set_value(true) }
    };
    let font_picker = move |node: NodeRef<Div>, sig: RwSignal<String>| {
        Effect::new(move |_| {
            let Some(el) = node.get() else { return };
            let Some(fp) = host.with_value(|h| js_fn(h, "fontPicker")) else { return };
            let cb = Closure::<dyn FnMut(String)>::new(move |v: String| {
                let _ = sig.try_set(v);
            })
            .into_js_value();
            let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&sig.get_untracked()), &cb);
        });
    };
    let nfont = NodeRef::<Div>::new();
    let lfont = NodeRef::<Div>::new();
    font_picker(nfont, name_font);
    font_picker(lfont, letter_font);
    let name_ref = NodeRef::<Input>::new();
    Effect::new(move |_| {
        if let Some(el) = name_ref.get() {
            let _ = el.focus();
            el.select();
        }
    });
    let pick = move |i: usize| {
        let Some(f) = host.with_value(|h| js_fn(h, "pickImage")) else { return };
        let cb = Closure::once_into_js(move |json: String| {
            if let Some(l) = pics_of(&json) {
                let _ = pics.try_set(l);
            }
        });
        let _ = f.call2(&JsValue::NULL, &JsValue::from_f64(i as f64), &cb);
    };
    let drop_pic = move |i: usize| {
        let l = host.with_value(|h| js_fn(h, "dropImage")).and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_f64(i as f64)).ok()).and_then(|v| v.as_string());
        if let Some(l) = l.as_deref().and_then(pics_of) {
            pics.set(l);
        }
    };
    let svg = move || shown.with(|sh| match sh {
        Some(Some(b)) => pics.with(|p| preview(b, p)),
        _ => String::new(),
    });
    let info = move || shown.with(|sh| match sh {
        Some(Some(b)) => tx.tv("birth.info", &[("w", f1(b.w)), ("h", f1(b.h))]),
        _ => String::new(),
    });
    let warn = move || shown.with(|sh| match sh {
        Some(Some(b)) => b.warnings.iter().map(|w| format!("<div>{}</div>", t(w))).collect::<String>(),
        Some(None) => format!("<div>{}</div>", t("birth.warnLetter")),
        None => String::new(),
    });
    let ok_off = move || matches!(shown.get(), Some(None));
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, unit: &'static str, sg: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sg.read_only() on:input=move |ev| sg.set(event_target_value(&ev)) /><em>{unit}</em></span></label>
        }
    };
    let txt = move |id: &'static str, key: &'static str, ph: &'static str, sg: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><input id=id type="text" maxlength="40" style="width:160px;" placeholder=(!ph.is_empty()).then(|| t(ph))
                use:bind=sg.read_only() on:input=move |ev| sg.set(event_target_value(&ev)) /></label>
        }
    };
    let img_row = move |i: usize| {
        view! {
            <div class="dlg-row"><button id=format!("bl-img{i}") class="btn-secondary" style=move || if i <= pics.with(|p| p.len()) { "width:auto;" } else { "width:auto;display:none" }
                on:click=move |_| pick(i)>{format!("📷 {}", tx.tv("birth.imageLoad", &[("n", (i + 1).to_string())]))}</button>
            <span id=format!("bl-imgname{i}") class="dlg-hint" style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;margin-left:6px;">
                {move || pics.with(|p| p.get(i).map(|p| p.name.clone()).unwrap_or_default())}</span>
            <button id=format!("bl-imgdel{i}") class="btn-secondary" style=move || if pics.with(|p| p.len() > i) { "width:auto;" } else { "width:auto;display:none" }
                on:click=move |_| drop_pic(i)>"✕"</button></div>
        }
    };
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="birth-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("birth.title")}</h3>
                    <div class="dlg-hint">{t("birth.desc")}</div>
                    <div style="display:grid;grid-template-columns:320px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields" style="max-height:62vh;overflow:auto;padding-right:4px;">
                            <label class="dlg-row"><span>{t("birth.name")}</span><input id="bl-name" type="text" maxlength="40" style="width:160px;" node_ref=name_ref
                                use:bind=name.read_only() on:input=move |ev| name.set(event_target_value(&ev)) /></label>
                            <label class="dlg-row"><span>{t("birth.nameFont")}</span><div id="bl-nfont" style="width:160px;" node_ref=nfont></div></label>
                            {num_row("bl-ns", "birth.nameSize", "1", "5", "%", ns)}
                            <label class="dlg-row"><span>{t("birth.letter")}</span><input id="bl-letter" type="text" maxlength="1" style="width:50px;" placeholder=t("birth.letterAuto")
                                use:bind=letter.read_only() on:input=move |ev| letter.set(event_target_value(&ev)) /></label>
                            <label class="dlg-row"><span>{t("birth.letterFont")}</span><div id="bl-lfont" style="width:160px;" node_ref=lfont></div></label>
                            {num_row("bl-h", "birth.height", "1", "60", "mm", hgt)}
                            {num_row("bl-bold", "birth.bold", "0.5", "0", "%", bold)}
                            {num_row("bl-m", "birth.margin", "0.5", "1", "mm", margin)}
                            <label class="dlg-row"><span>{t("birth.date")}</span><input id="bl-date" type="date" style="width:160px;"
                                use:bind=date.read_only() on:change=move |ev| date.set(event_target_value(&ev)) /></label>
                            {txt("bl-time", "birth.time", "birth.timePh", time)}
                            {txt("bl-len", "birth.length", "birth.lengthPh", len)}
                            {txt("bl-wt", "birth.weight", "birth.weightPh", wt)}
                            <label class="dlg-row" style="cursor:pointer;"><span>{t("birth.feet")}</span>
                                <input id="bl-feet" type="checkbox" style="width:auto;" prop:checked=move || feet.get() on:change=move |ev| feet.set(event_target_checked(&ev)) /></label>
                            {num_row("bl-is", "birth.infoSize", "0.5", "1", "%", is)}
                            <div class="dlg-row"><span>{t("birth.images")}</span><span></span></div>
                            {img_row(0)}{img_row(1)}{img_row(2)}
                            <div class="dlg-hint">{t("birth.imagesHint")}</div>
                            <div class="dlg-row"><span>{t("birth.motifs")}</span><span></span></div>
                            <div style="display:flex;flex-wrap:wrap;gap:6px 12px;">
                                {MOTIF_KINDS.iter().map(|m| { let m = *m; view! {
                                    <label style="cursor:pointer;display:flex;gap:4px;align-items:center;"><input type="checkbox" class="bl-motif" value=m style="width:auto;"
                                        prop:checked=move || motifs.with(|l| l.iter().any(|x| x == m))
                                        on:change=move |ev| { let on = event_target_checked(&ev); motifs.update(|l| { l.retain(|x| x != m); if on { l.push(m.to_string()); } }); } />
                                        {t(&format!("birth.motif.{m}"))}</label>
                                } }).collect_view()}
                            </div>
                            {num_row("bl-mc", "birth.motifCount", "1", "0", "", mc)}
                            {num_row("bl-msz", "birth.motifSize", "0.5", "3", "mm", msz)}
                        </div>
                        <div class="box-prev" style="min-height:360px;"><div id="bl-svg" style="flex:1;display:flex;align-items:center;" inner_html=svg></div>
                            <div id="bl-info" class="dlg-hint">{info}</div><div id="bl-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);" inner_html=warn></div></div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="bl-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="bl-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("birth.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
