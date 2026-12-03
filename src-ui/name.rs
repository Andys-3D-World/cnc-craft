//! NAMEN-GENERATOR ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/nameGen.ts` (Name, Schrift, Höhe,
//! fertige Breite, Abstand, Fettung, Ritzlinien, Verbindung, Symbole im Raster und in der Vorschau ziehen, eigenes SVG,
//! Innenteil, Aufhänger, Vorschau, Hinweise). Den Schriftzug rechnet Rust (buildAt/buildName aus nameGen.ts mit
//! nameconnect.rs, polyclip.rs, shapes.rs).
//! Beim Fenster bleibt, was nur der Browser kann: `host.traceGlyphs(tp, cb)` (jeder Buchstabe als Fläche oder null),
//! `host.traceText(tp, cb)` ({area, openFont}), `host.symbolArea(id)` (Symbol aus dem SVG-Pfad abgetastet, 100er-Feld),
//! `host.pickOwn(cb)` (eigenes SVG → Ringe), `host.svgPoint(svg, x, y)` (Mauszeiger → Vorschau-Maß) und
//! `host.fontPicker(el, font, cb)`. „Aufs Bett“ gibt Werte und Schriftzug zurück – das Fenster legt ihn in die Zeichnung.
use crate::dlg::{self, bind, num, Texts};
use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::{bounds, clip_lines, grow, outline_lines, overlap_scores, rotate_area, scale_area, scale_lines, union, ScoreLine};
use crate::polyclip::{self, Multi, Op};
use crate::shapes::{make_ellipse_points, make_rect_points, Pt};
use leptos::html::{Div, Input};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

type XY = [f64; 2];

/// Vorgaben wie DEF in nameGen.ts (read() fällt auf diese zurück)
const DEF_HEIGHT: f64 = 25.0;
const DEF_BAR: f64 = 4.0;
const DEF_OUTLINE: f64 = 2.5;
const DEF_HOLE: f64 = 4.0;

/// Symbol am Namen (NameSym)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Sym {
    id: String,
    a: f64,
    x: f64,
    y: f64,
    s: f64,
    r: f64,
}

/// Werte in der Reihenfolge von read() in nameGen.ts (so werden sie gespeichert)
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    text: String,
    font: String,
    bold: bool,
    height: f64,
    spacing: f64,
    connect: String,
    bar: f64,
    outline: f64,
    inner: String,
    syms: Vec<Sym>,
    hanger: String,
    hole_d: f64,
    score: bool,
    thicken: f64,
    width: f64,
    own: Vec<Vec<XY>>,
}

/// NameResult
#[derive(Clone, Debug)]
struct Res {
    cut: Multi,
    engrave: Multi,
    top: Multi,
    syms: Vec<Multi>,
    origin_r: f64,
    unit: f64,
    lines: Vec<ScoreLine>,
    lines_top: bool,
    pieces: usize,
    w: f64,
    h: f64,
    open_font: bool,
}
impl PartialEq for Res {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// Ergebnis einer Rechnung: es fehlt noch Schrift (Art "G"/"T" und Textparameter), Fehler oder fertig
enum Out {
    Need(String, String),
    Fail,
    Done(Res),
}

/// nachgezeichnete Schrift: Buchstaben einzeln (None = Einzellinien-Schrift) bzw. ganzer Text
#[derive(Clone, Debug, Default)]
struct Traced {
    glyphs: HashMap<String, Option<Vec<Multi>>>,
    text: HashMap<String, (Multi, bool)>,
}

fn pts_ring(p: &[Pt]) -> Vec<XY> {
    p.iter().map(|q| [q.x, q.y]).collect()
}
fn disk(cx: f64, cy: f64, r: f64) -> Multi {
    vec![vec![pts_ring(&make_ellipse_points(cx, cy, r, r))]]
}
fn rbox(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Multi {
    vec![vec![pts_ring(&make_rect_points(x0, y0, x1, y1, r))]]
}
fn diff(a: &Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() { polyclip::run(Op::Difference, &[a.clone(), b.clone()]) } else { Ok(a.clone()) }
}
/// nur die Außenkonturen (Innenräume gefüllt)
fn solid(m: &Multi) -> Result<Multi, String> {
    union(&m.iter().filter_map(|p| p.first().map(|r| vec![vec![r.clone()]])).collect::<Vec<Multi>>())
}
/// winzige Löcher füllen
fn drop_pinholes(m: &Multi, min_area: f64) -> Multi {
    let area = |r: &[XY]| {
        let mut a = 0.0;
        let n = r.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            a += r[j][0] * r[i][1] - r[i][0] * r[j][1];
            j = i;
        }
        (a / 2.0).abs()
    };
    m.iter().map(|p| {
        let mut q = vec![p[0].clone()];
        q.extend(p[1..].iter().filter(|h| area(h) >= min_area).cloned());
        q
    }).collect()
}
/// Grundlinie: Median der Unterkanten
fn baseline_of(m: &Multi) -> f64 {
    let mut ys: Vec<f64> = m.iter().map(|p| p.first().map(|r| r.iter().fold(f64::INFINITY, |a, q| mn(a, q[1]))).unwrap_or(f64::INFINITY)).filter(|y| y.is_finite()).collect();
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if ys.is_empty() { 0.0 } else { ys[ys.len() / 2] }
}
/// Fläche auf Höhe h bringen, unten links bei (x, y)
fn fit(m: &Multi, x: f64, y: f64, h: f64) -> Multi {
    let b = bounds(m);
    let k = h / mx(1e-6, b.y1 - b.y0);
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[px, py]| [x + (px - b.x0) * k, y + (py - b.y0) * k]).collect()).collect()).collect()
}
fn xor_all(rings: &[Vec<XY>]) -> Result<Multi, String> {
    if rings.len() == 1 {
        return Ok(vec![vec![rings[0].clone()]]);
    }
    polyclip::run(Op::Xor, &rings.iter().map(|r| vec![vec![r.clone()]]).collect::<Vec<Multi>>())
}
fn count_pieces(m: &Multi) -> usize {
    m.iter().filter(|p| p.first().map(|r| r.len() >= 3).unwrap_or(false)).count()
}

/// Textparameter wie TextParams in buildAt() (als Schlüssel und für das Fenster)
fn tp_of(o: &Opts) -> String {
    let mut text = String::new();
    for (i, part) in o.text.split('\n').enumerate() {
        if i > 0 {
            text = text.trim_end().to_string();
            text.push(' ');
            text.push_str(part.trim_start());
        } else {
            text.push_str(part);
        }
    }
    let text = text.trim();
    json!({ "text": if text.is_empty() { " " } else { text }, "font": o.font, "heightMm": o.height, "bold": o.bold, "italic": false,
        "align": "left", "lineSpacing": 170, "letterSpacing": o.spacing })
    .to_string()
}

fn build_at(o: &Opts, tr: &Traced, sym_area: &dyn Fn(&str) -> Multi) -> Out {
    let tp = tp_of(o);
    macro_rules! tryf {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(_) => return Out::Fail,
            }
        };
    }
    let mut glyphs: Vec<Multi> = Vec::new();
    if o.score || o.thicken > 0.0 {
        match tr.glyphs.get(&tp) {
            None => return Out::Need("G".into(), tp),
            Some(g) => {
                if let Some(g) = g {
                    glyphs = g.iter().filter(|m| !m.is_empty()).map(|m| if o.thicken > 0.0 { grow(m, o.thicken, true) } else { m.clone() }).collect();
                }
            }
        }
    }
    let mut open_font = false;
    let letters: Multi = if !glyphs.is_empty() {
        tryf!(union(&glyphs))
    } else {
        let Some((area, open)) = tr.text.get(&tp) else { return Out::Need("T".into(), tp) };
        open_font = *open;
        let mut l = area.clone();
        if l.len() > 1 {
            l = tryf!(union(&[l]));
        }
        if o.thicken > 0.0 && !open_font {
            l = grow(&l, o.thicken, true);
        }
        l
    };
    let empty = Res { cut: vec![], engrave: vec![], top: vec![], syms: vec![], origin_r: 0.0, unit: 1.0, lines: vec![], lines_top: false, pieces: 0, w: 0.0, h: 0.0, open_font };
    if letters.is_empty() {
        return Out::Done(empty);
    }
    let lb = bounds(&letters);
    let base = baseline_of(&letters);
    let big_h = o.height;
    let (mut engrave, mut top): (Multi, Multi) = (vec![], vec![]);
    let (mut scores, mut lines): (Vec<ScoreLine>, Vec<ScoreLine>) = (vec![], vec![]);
    let mut hole: Multi = vec![];
    let mut sym_areas: Vec<Multi> = Vec::new();
    for q in &o.syms {
        let x = (if q.a != 0.0 { lb.x1 } else { lb.x0 }) + q.x * big_h;
        let y = base + q.y * big_h;
        let h = mx(0.1, q.s) * big_h;
        let raw = if q.id == "own" {
            if o.own.is_empty() { vec![] } else { tryf!(xor_all(&o.own)) }
        } else {
            sym_area(&q.id)
        };
        let shaped = if raw.is_empty() { raw } else { fit(&raw, x, y, h) };
        sym_areas.push(rotate_area(&shaped, q.r));
    }
    let mut parts: Vec<Multi> = vec![letters.clone()];
    parts.extend(sym_areas.iter().cloned());
    let sb = bounds(&tryf!(union(&parts)));
    let (x0, x1) = (sb.x0, sb.x1);
    if o.score && !glyphs.is_empty() {
        let mut all = glyphs.clone();
        all.extend(sym_areas.iter().cloned());
        scores = tryf!(overlap_scores(&all, 0.3, 0.8));
    }
    if o.connect == "baseline" {
        let bh = mx(0.5, o.bar);
        parts.push(rbox(x0 + bh / 2.0, base - bh * 0.6, x1 - bh / 2.0, base + bh * 0.4, bh / 2.0));
    }
    let mut shape = drop_pinholes(&tryf!(union(&parts)), mx(1.0, (big_h * 0.08).powi(2)));
    if o.connect == "outline" {
        engrave = if o.inner == "engrave" { shape.clone() } else { vec![] };
        if o.inner == "layer" {
            top = shape.clone();
        }
        if o.inner == "score" {
            lines = outline_lines(&shape);
            lines.extend(scores.iter().cloned());
        } else if o.inner == "layer" {
            lines = scores.clone();
        }
        let outer = tryf!(solid(&grow(&shape, mx(0.3, o.outline), false)));
        shape = if o.inner == "cut" { tryf!(diff(&outer, &tryf!(solid(&shape)))) } else { outer };
    } else {
        lines = scores.clone();
    }
    // Aufhänger
    let b = bounds(&shape);
    let r_in = mx(0.5, o.hole_d / 2.0);
    let r_out = r_in + mx(1.5, big_h * 0.08);
    let mid_y = base + big_h * 0.5;
    if o.hanger == "ringLeft" {
        let cx = b.x0 - r_out + r_out * 0.45;
        shape = tryf!(union(&[shape, disk(cx, mid_y, r_out)]));
        hole = disk(cx, mid_y, r_in);
    } else if o.hanger == "ringTop" {
        let mut hi = [(b.x0 + b.x1) / 2.0, b.y1];
        for poly in &shape {
            for q in poly.first().map(|r| r.as_slice()).unwrap_or(&[]) {
                if q[1] > hi[1] - 1e-9 {
                    hi = *q;
                }
            }
        }
        let (cx, cy) = (hi[0], hi[1] + r_out - r_out * 0.45);
        shape = tryf!(union(&[shape, disk(cx, cy, r_out)]));
        hole = disk(cx, cy, r_in);
    } else if o.hanger == "hole" {
        let mut x_in = f64::INFINITY;
        for poly in &shape {
            for rg in poly {
                let n = rg.len();
                let mut j = n.wrapping_sub(1);
                for i in 0..n {
                    let ([ax, ay], [bx, by]) = (rg[j], rg[i]);
                    if (ay > mid_y) != (by > mid_y) {
                        let x = ax + ((mid_y - ay) * (bx - ax)) / (by - ay);
                        x_in = mn(x_in, x);
                    }
                    j = i;
                }
            }
        }
        hole = disk((if x_in.is_finite() { x_in } else { b.x0 }) + r_out, mid_y, r_in);
    }
    let cut = tryf!(diff(&shape, &hole));
    let engrave = tryf!(diff(&engrave, &hole));
    let top = tryf!(diff(&top, &hole));
    let lines_top = !top.is_empty();
    let lines = clip_lines(&lines, if lines_top { &top } else { &cut }, 0.2);
    let all = bounds(&tryf!(union(&[cut.clone(), engrave.clone(), top.clone()])));
    let pieces = count_pieces(&cut);
    Out::Done(Res { cut, engrave, top, syms: sym_areas, origin_r: lb.x1, unit: big_h, lines, lines_top, pieces, w: all.x1 - all.x0, h: all.y1 - all.y0, open_font })
}

/// buildName(): mit fertiger Breite zweimal rechnen und genau skalieren
fn build_name(o: &Opts, tr: &Traced, sym_area: &dyn Fn(&str) -> Multi) -> Out {
    let r1 = match build_at(o, tr, sym_area) {
        Out::Done(r) => r,
        other => return other,
    };
    if !(o.width > 0.0) || !(r1.w > 0.0) {
        return Out::Done(r1);
    }
    let k1 = o.width / r1.w;
    let o2 = Opts { height: o.height * k1, spacing: o.spacing * k1, ..o.clone() };
    let r = match build_at(&o2, tr, sym_area) {
        Out::Done(r) => r,
        other => return other,
    };
    if !(r.w > 0.0) {
        return Out::Done(r);
    }
    let k = o.width / r.w;
    Out::Done(Res {
        cut: scale_area(&r.cut, k),
        engrave: scale_area(&r.engrave, k),
        top: scale_area(&r.top, k),
        lines: scale_lines(&r.lines, k),
        syms: r.syms.iter().map(|m| scale_area(m, k)).collect(),
        origin_r: r.origin_r * k,
        unit: r.unit * k,
        w: r.w * k,
        h: r.h * k,
        ..r
    })
}

/// previewSvg() aus nameGen.ts
fn preview(r: &Res, sel: i64) -> String {
    let Ok(u) = union(&[r.cut.clone(), r.engrave.clone(), r.top.clone()]) else { return String::new() };
    let b = bounds(&u);
    if !b.x0.is_finite() {
        return String::new();
    }
    let pad = mx(b.x1 - b.x0, b.y1 - b.y0) * 0.04 + 1.0;
    let pt = |i: usize, x: f64, y: f64| format!("{}{},{}", if i > 0 { "L" } else { "M" }, to_fixed(x - b.x0 + pad, 2), to_fixed(b.y1 - y + pad, 2));
    let d = |m: &Multi| -> String {
        m.iter().map(|p| p.iter().map(|rg| rg.iter().enumerate().map(|(i, &[x, y])| pt(i, x, y)).collect::<String>() + "Z").collect::<String>()).collect()
    };
    let ln: String = r.lines.iter().map(|l| l.pts.iter().enumerate().map(|(i, &[x, y])| pt(i, x, y)).collect::<String>() + if l.closed { "Z" } else { "" }).collect();
    let sw = mx(b.x1 - b.x0, b.y1 - b.y0) / 400.0;
    let syms: String = r
        .syms
        .iter()
        .enumerate()
        .map(|(i, m)| {
            format!(
                "<path class=\"ng-sym\" data-i=\"{i}\" d=\"{}\" fill=\"rgba(255,255,255,0.01)\" fill-rule=\"evenodd\" style=\"cursor:move;\"\n      stroke=\"{}\" stroke-width=\"{}\" stroke-dasharray=\"{}\"/>",
                d(m),
                if i as i64 == sel { "#4ea8ff" } else { "none" },
                to_fixed(sw * 2.0, 2),
                to_fixed(sw * 6.0, 2)
            )
        })
        .collect();
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;height:240px;\">\n    <path d=\"{}\" fill=\"#c98a4b\" fill-rule=\"evenodd\" stroke=\"#ffd28a\" stroke-width=\"{}\"/>\n    <path d=\"{}\" fill=\"#5a3a1c\" fill-rule=\"evenodd\"/>\n    <path d=\"{}\" fill=\"#efdcb4\" fill-rule=\"evenodd\" stroke=\"#5a3a1c\" stroke-width=\"{}\"/>\n    <path d=\"{}\" fill=\"none\" stroke=\"#3ccf4e\" stroke-width=\"{}\" stroke-linecap=\"round\"/>\n    {}</svg>",
        to_fixed(b.x1 - b.x0 + 2.0 * pad, 2),
        to_fixed(b.y1 - b.y0 + 2.0 * pad, 2),
        d(&r.cut),
        to_fixed(sw, 2),
        d(&r.engrave),
        d(&r.top),
        to_fixed(sw * 1.5, 2),
        ln,
        to_fixed(sw * 1.6, 2),
        syms
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

fn multi_of(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// Fenster öffnen. settings: Werte (load() in nameGen.ts), ctx: {tiles: [{id, label, d}], ownLabel}, host: siehe oben,
/// done: wird mit {"o": Werte, "r": {cut, engrave, top, lines, linesTop, w, h}} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_name_dialog(texts: &str, settings: &str, ctx: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let raw: Value = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let cx: Value = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let s = |k: &str| raw[k].as_str().unwrap_or("").to_string();
    let fv = |k: &str| js_num(raw[k].as_f64().unwrap_or(f64::NAN));
    let b = |k: &str| raw[k].as_bool().unwrap_or(false);
    let text = RwSignal::new(s("text"));
    let font = RwSignal::new(s("font"));
    let bold = RwSignal::new(b("bold"));
    let h = RwSignal::new(fv("height"));
    let w = RwSignal::new(fv("width"));
    let sp = RwSignal::new(fv("spacing"));
    let thick = RwSignal::new(fv("thicken"));
    let score = RwSignal::new(b("score"));
    let con = RwSignal::new(s("connect"));
    let bar = RwSignal::new(fv("bar"));
    let out = RwSignal::new(fv("outline"));
    let inner = RwSignal::new(s("inner"));
    let hang = RwSignal::new(s("hanger"));
    let hd = RwSignal::new(fv("holeD"));
    let syms = RwSignal::new(serde_json::from_value::<Vec<Sym>>(raw["syms"].clone()).unwrap_or_default());
    let own = RwSignal::new(serde_json::from_value::<Vec<Vec<XY>>>(raw["own"].clone()).unwrap_or_default());
    let sel = RwSignal::new(-1i64);
    let ss = RwSignal::new(String::new());
    let sr = RwSignal::new(String::new());
    // wie read(): Untergrenzen, Vorgabe = DEF
    let read = move || {
        let n = |sg: RwSignal<String>, d: f64, lo: f64| num(&sg.get(), d, lo, f64::INFINITY);
        Opts {
            text: text.get(),
            font: font.get(),
            bold: bold.get(),
            height: n(h, DEF_HEIGHT, 3.0),
            spacing: n(sp, 0.0, -20.0),
            connect: con.get(),
            bar: n(bar, DEF_BAR, 0.5),
            outline: n(out, DEF_OUTLINE, 0.3),
            inner: inner.get(),
            syms: syms.get(),
            hanger: hang.get(),
            hole_d: n(hd, DEF_HOLE, 1.0),
            score: score.get(),
            thicken: mn(5.0, n(thick, 0.0, 0.0)),
            width: n(w, 0.0, 0.0),
            own: own.get(),
        }
    };
    let host = StoredValue::new_local(host);
    let traced = RwSignal::new(Traced::default());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let sym_cache = StoredValue::new(HashMap::<String, Multi>::new());
    let sym_area = move |id: &str| -> Multi {
        if let Some(m) = sym_cache.with_value(|c| c.get(id).cloned()) {
            return m;
        }
        let m = host
            .with_value(|hst| js_fn(hst, "symbolArea"))
            .and_then(|f| f.call1(&JsValue::NULL, &JsValue::from_str(id)).ok())
            .and_then(|v| v.as_string())
            .and_then(|s| serde_json::from_str::<Multi>(&s).ok())
            .unwrap_or_default();
        sym_cache.update_value(|c| {
            c.insert(id.to_string(), m.clone());
        });
        m
    };
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    // Rechnung zu den aktuellen Werten: Err(Art, tp) = Schrift fehlt noch, Ok(None) = kein Name, Ok(Some(None)) = Fehler
    let current = Memo::new(move |_| {
        let o = read();
        if o.text.trim().is_empty() {
            return Ok((o, None));
        }
        let r = traced.with(|tr| build_name(&o, tr, &sym_area));
        match r {
            Out::Need(k, tp) => Err((k, tp)),
            Out::Fail => Ok((o, Some(None))),
            Out::Done(r) => Ok((o, Some(Some(r)))),
        }
    });
    // angezeigt wird das letzte fertige Ergebnis; ein Fehler lässt die Vorschau wie sie ist (wie im alten Fenster)
    let shown = Memo::new(move |prev: Option<&Option<Option<Res>>>| match current.get() {
        Ok((_, None)) => Some(None),
        Ok((_, Some(Some(r)))) => Some(Some(r)),
        _ => prev.cloned().flatten(),
    });
    let place = move || {
        let Ok((o, Some(Some(r)))) = current.get_untracked() else { return };
        if r.cut.is_empty() {
            return;
        }
        let out = json!({ "o": o, "r": { "cut": r.cut, "engrave": r.engrave, "top": r.top, "lines": r.lines, "linesTop": r.lines_top, "w": r.w, "h": r.h } }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // fehlende Schrift beim Fenster nachzeichnen lassen
    Effect::new(move |_| {
        let Err((kind, tp)) = current.get() else { return };
        let k = format!("{kind}{tp}");
        if asked.with_value(|a| a.contains(&k)) {
            return;
        }
        let Some(f) = host.with_value(|hst| js_fn(hst, if kind == "G" { "traceGlyphs" } else { "traceText" })) else { return };
        asked.update_value(|a| {
            a.insert(k);
        });
        let tp2 = tp.clone();
        let cb = Closure::once_into_js(move |json: String| {
            let v: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
            let _ = traced.try_update(|tr| {
                if kind == "G" {
                    let g = v.as_array().map(|a| a.iter().map(multi_of).collect::<Vec<Multi>>());
                    tr.glyphs.insert(tp2, g);
                } else {
                    tr.text.insert(tp2, (multi_of(&v["area"]), v["openFont"].as_bool().unwrap_or(false)));
                }
            });
            if pending_ok.try_get_value() == Some(true) && matches!(current.try_get_untracked(), Some(Ok(_))) {
                pending_ok.set_value(false);
                place();
            }
        });
        let _ = f.call2(&JsValue::NULL, &JsValue::from_str(&tp), &cb);
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch die Schrift), dann einfügen
        if current.get_untracked().is_ok() { place() } else { pending_ok.set_value(true) }
    };
    let font_host = NodeRef::<Div>::new();
    Effect::new(move |_| {
        let Some(el) = font_host.get() else { return };
        let Some(fp) = host.with_value(|hst| js_fn(hst, "fontPicker")) else { return };
        let cb = Closure::<dyn FnMut(String)>::new(move |v: String| {
            let _ = font.try_set(v);
        })
        .into_js_value();
        let _ = fp.call3(&JsValue::NULL, &el.into(), &JsValue::from_str(&font.get_untracked()), &cb);
    });
    let text_ref = NodeRef::<Input>::new();
    Effect::new(move |_| {
        if let Some(el) = text_ref.get() {
            let _ = el.focus();
            el.select();
        }
    });
    // Größe/Drehung des gewählten Symbols in die Felder (nicht, während dort getippt wird) – wie sync()
    let focused = |id: &str| document().active_element().map(|e| e.id() == id).unwrap_or(false);
    Effect::new(move |_| {
        let _ = read();
        let (a, b) = (ss.get(), sr.get());
        let i = sel.get();
        let Some(q) = syms.with(|l| if i >= 0 { l.get(i as usize).cloned() } else { None }) else { return };
        let (vs, vr) = (js_num(js_round(q.s * 100.0)), js_num(js_round(q.r)));
        if !focused("ng-ss") && a != vs {
            ss.set(vs);
        }
        if !focused("ng-sr") && b != vr {
            sr.set(vr);
        }
    });
    // Symbol hinzufügen: hinten an den Namen bzw. hinter das letzte Symbol, leicht überlappend
    let add_sym = move |id: String| {
        let mut x = -0.06;
        if let Some(Some(r)) = shown.get_untracked() {
            if r.unit > 0.0 {
                let Ok(u) = union(&[r.cut.clone(), r.top.clone()]) else { return };
                let b = bounds(&u);
                x = (b.x1 - r.origin_r) / r.unit - 0.12;
            }
        }
        syms.update(|l| l.push(Sym { id, a: 1.0, x, y: 0.0, s: 1.0, r: 0.0 }));
        sel.set(syms.with_untracked(|l| l.len() as i64 - 1));
    };
    let tile_click = move |id: String| {
        if id == "own" {
            let Some(f) = host.with_value(|hst| js_fn(hst, "pickOwn")) else { return };
            let cb = Closure::once_into_js(move |json: String| {
                // wie im alten Fenster: die neue Datei ersetzt das eigene Symbol, auch wenn sie keine Form hat
                let rings: Vec<Vec<XY>> = serde_json::from_str(&json).unwrap_or_default();
                let empty = rings.is_empty();
                let _ = own.try_set(rings);
                if !empty {
                    add_sym("own".to_string());
                }
            });
            let _ = f.call1(&JsValue::NULL, &cb);
        } else {
            add_sym(id);
        }
    };
    // Symbole in der Vorschau anklicken (auswählen) und ziehen (verschieben)
    let prev_ref = NodeRef::<Div>::new();
    let drag = StoredValue::new(None::<(WindowListenerHandle, WindowListenerHandle)>);
    let on_down = move |e: leptos::ev::PointerEvent| {
        let el = e.target().and_then(|t| t.dyn_into::<leptos::web_sys::Element>().ok()).and_then(|t| t.closest(".ng-sym").ok().flatten());
        let svg = prev_ref.get_untracked().and_then(|d| d.query_selector("svg").ok().flatten());
        let unit = shown.with_untracked(|s| s.as_ref().and_then(|r| r.as_ref().map(|r| r.unit)));
        let (Some(el), Some(svg), Some(unit)) = (el, svg, unit) else {
            if sel.get_untracked() >= 0 {
                sel.set(-1);
            }
            return;
        };
        e.prevent_default();
        let i: i64 = el.get_attribute("data-i").and_then(|v| v.parse().ok()).unwrap_or(-1);
        if i < 0 || syms.with_untracked(|l| l.get(i as usize).is_none()) {
            return;
        }
        if let Some(d) = prev_ref.get_untracked() {
            let n = shown.with_untracked(|s| s.as_ref().and_then(|r| r.as_ref().map(|r| r.syms.len())).unwrap_or(0));
            for k in 0..n {
                if let Ok(Some(p)) = d.query_selector(&format!(".ng-sym[data-i=\"{k}\"]")) {
                    let _ = p.set_attribute("stroke", if p == el { "#4ea8ff" } else { "none" });
                }
            }
        }
        let at = move |x: i32, y: i32| -> (f64, f64) {
            let v = host.with_value(|hst| js_fn(hst, "svgPoint")).and_then(|f| {
                let args = js_sys::Array::of3(&svg.clone().into(), &JsValue::from(x), &JsValue::from(y));
                f.apply(&JsValue::NULL, &args).ok()
            });
            let a = v.map(|v| js_sys::Array::from(&v)).unwrap_or_default();
            (a.get(0).as_f64().unwrap_or(f64::NAN), a.get(1).as_f64().unwrap_or(f64::NAN))
        };
        let (sx, sy) = at(e.client_x(), e.client_y());
        let delta = StoredValue::new((0.0f64, 0.0f64));
        let el2 = el.clone();
        let mv = window_event_listener(leptos::ev::pointermove, move |ev| {
            let (x, y) = at(ev.client_x(), ev.client_y());
            let (dx, dy) = (x - sx, y - sy);
            delta.set_value((dx, dy));
            let _ = el2.set_attribute("transform", &format!("translate({} {})", js_num(dx), js_num(dy)));
        });
        let up = window_event_listener(leptos::ev::pointerup, move |_| {
            if let Some((a, b)) = drag.try_update_value(|d| d.take()).flatten() {
                a.remove();
                b.remove();
            }
            let (dx, dy) = delta.get_value();
            sel.set(i);
            if dx.abs() + dy.abs() > 0.01 {
                syms.update(|l| {
                    if let Some(q) = l.get_mut(i as usize) {
                        q.x += dx / unit;
                        q.y -= dy / unit;
                    }
                });
            }
        });
        drag.set_value(Some((mv, up)));
    };
    let svg_html = move || shown.with(|s| match s {
        Some(Some(r)) => preview(r, sel.get()),
        _ => String::new(),
    });
    let info = move || shown.with(|s| match s {
        Some(Some(r)) if !r.cut.is_empty() => {
            let mut v = tx.tv("ng.info", &[("w", to_fixed(r.w, 1)), ("h", to_fixed(r.h, 1))]);
            if !r.lines.is_empty() {
                v.push_str(" · ");
                v.push_str(&tx.tv("ng.lines", &[("n", r.lines.len().to_string())]));
            }
            v
        }
        _ => String::new(),
    });
    let warn = move || shown.with(|s| match s {
        Some(Some(r)) if r.open_font => t("ng.openFont"),
        Some(Some(r)) if r.pieces > 1 => tx.tv("ng.pieces", &[("n", r.pieces.to_string())]),
        _ => String::new(),
    });
    let ok_off = move || shown.with(|s| matches!(s, Some(None)) || matches!(s, Some(Some(r)) if r.cut.is_empty()));
    let sel_row = move |id: &'static str, key: &'static str, opts: Vec<(&'static str, String)>, sg: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sg.get() on:change=move |ev| sg.set(event_target_value(&ev))>
                    {opts.into_iter().map(|(v, l)| view! { <option value=v selected=move || sg.get() == v>{l}</option> }).collect_view()}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, key: &'static str, step: &'static str, min: &'static str, sg: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(key)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                use:bind=sg.read_only() on:input=move |ev| sg.set(event_target_value(&ev)) /><em>"mm"</em></span></label>
        }
    };
    let chk = move |id: &'static str, label: &'static str, tip: Option<String>, sg: RwSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;" title=tip><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sg.get() on:change=move |ev| sg.set(event_target_checked(&ev)) /></label>
        }
    };
    let show = |on: bool| if on { "" } else { "display:none" };
    // fertige Breite bestimmt dann die Höhe
    let h_off = move || read().width > 0.0;
    let tiles: Vec<(String, String, String)> = cx["tiles"]
        .as_array()
        .map(|a| a.iter().map(|v| (v["id"].as_str().unwrap_or("").to_string(), v["label"].as_str().unwrap_or("").to_string(), v["d"].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let own_label = cx["ownLabel"].as_str().unwrap_or("").to_string();
    let tile_style = "width:36px;height:36px;padding:4px;display:flex;align-items:center;justify-content:center;";
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="name-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("ngen.title")}</h3>
                    <div class="dlg-hint">{t("ng.desc")}</div>
                    <div style="display:grid;grid-template-columns:300px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields">
                            <input id="ng-text" type="text" maxlength="60" style="width:100%;box-sizing:border-box;font-size:1rem;" node_ref=text_ref
                                use:bind=text.read_only() on:input=move |ev| text.set(event_target_value(&ev)) />
                            <label class="dlg-row"><span>{t("text.font")}</span><div id="ng-font" style="width:170px;" node_ref=font_host></div></label>
                            {chk("ng-bold", "text.bold", None, bold)}
                            <label class="dlg-row"><span>{t("ng.height")}</span><span class="dlg-num"><input id="ng-h" type="number" min="3" step="1"
                                prop:disabled=h_off
                                use:bind=h.read_only() on:input=move |ev| h.set(event_target_value(&ev)) /><em>"mm"</em></span></label>
                            {num_row("ng-w", "ng.width", "1", "0", w)}
                            {num_row("ng-sp", "ng.spacing", "0.1", "-20", sp)}
                            {num_row("ng-thick", "ng.thicken", "0.1", "0", thick)}
                            {chk("ng-score", "ng.score", Some(t("ng.scoreTip")), score)}
                            <div>
                                {sel_row("ng-con", "ng.connect", vec![("none", t("ng.con.none")), ("baseline", t("ng.con.baseline")), ("outline", t("ng.con.outline"))], con)}
                                <div class="ng-only-bar" style=move || show(con.get() == "baseline")>{num_row("ng-bar", "ng.bar", "0.5", "0", bar)}</div>
                                <div class="ng-only-outline" style=move || show(con.get() == "outline")>{num_row("ng-out", "ng.outline", "0.5", "0", out)}</div>
                                <div class="dlg-row" style="margin-top:6px;"><span>{t("ng.symbols")}</span></div>
                                <div id="ng-grid" style="display:flex;flex-wrap:wrap;gap:4px;max-height:120px;overflow-y:auto;">
                                    {tiles.iter().map(|(id, label, d)| { let idc = id.clone(); view! {
                                        <button type="button" class="ng-tile" data-id=id.clone() title=label.clone() style=tile_style on:click=move |_| tile_click(idc.clone())>
                                            <svg viewBox="0 0 100 100" width="26" height="26"><path d=d.clone() fill="currentColor" fill-rule="evenodd"/></svg></button>
                                    } }).collect_view()}
                                    <button type="button" class="ng-tile" data-id="own" title=own_label.clone() style=tile_style on:click=move |_| tile_click("own".into())>
                                        <span style="font-size:0.62rem;line-height:1;">"SVG"<br/>"+"</span></button>
                                </div>
                                <div class="dlg-hint" style="margin:4px 0;">{t("ng.symHint")}</div>
                                <div id="ng-symsel" style=move || show({ let i = sel.get(); i >= 0 && syms.with(|l| l.len() as i64 > i) })>
                                    <label class="dlg-row"><span>{t("ng.symSize")}</span><span class="dlg-num"><input id="ng-ss" type="number" min="10" max="400" step="5"
                                        use:bind=ss.read_only() on:input=move |ev| {
                                            let raw = event_target_value(&ev);
                                            let v = num(&raw, f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
                                            ss.set(raw);
                                            let i = sel.get_untracked();
                                            if i >= 0 && v >= 10.0 {
                                                syms.update(|l| if let Some(q) = l.get_mut(i as usize) { q.s = mn(4.0, v / 100.0); });
                                            }
                                        } /><em>"%"</em></span></label>
                                    <label class="dlg-row"><span>{t("ng.symRot")}</span><span class="dlg-num"><input id="ng-sr" type="number" step="15"
                                        use:bind=sr.read_only() on:input=move |ev| {
                                            let raw = event_target_value(&ev);
                                            let v = num(&raw, f64::NAN, f64::NEG_INFINITY, f64::INFINITY);
                                            sr.set(raw);
                                            let i = sel.get_untracked();
                                            if i >= 0 && v.is_finite() {
                                                syms.update(|l| if let Some(q) = l.get_mut(i as usize) { q.r = v; });
                                            }
                                        } /><em>"°"</em></span></label>
                                    <div class="dlg-row"><span></span><button id="ng-sdel" type="button" class="btn-secondary" on:click=move |_| {
                                        let i = sel.get_untracked();
                                        if i >= 0 && syms.with_untracked(|l| l.len() as i64 > i) {
                                            syms.update(|l| { l.remove(i as usize); });
                                            sel.set(-1);
                                        }
                                    }>{format!("🗑 {}", t("ng.symDel"))}</button></div>
                                </div>
                            </div>
                            <div class="ng-only-inner" style=move || show(con.get() == "outline")>
                                {sel_row("ng-inner", "ng.inner", vec![("engrave", t("ng.inner.engrave")), ("cut", t("ng.inner.cut")), ("layer", t("ng.inner.layer")), ("score", t("ng.inner.score"))], inner)}
                            </div>
                            {sel_row("ng-hang", "ng.hanger", vec![("none", t("ng.hang.none")), ("ringLeft", t("ng.hang.ringLeft")), ("ringTop", t("ng.hang.ringTop")), ("hole", t("ng.hang.hole"))], hang)}
                            <div class="ng-only-hole" style=move || show(hang.get() != "none")>{num_row("ng-hd", "ng.holeD", "0.5", "1", hd)}</div>
                        </div>
                        <div class="box-prev" style="min-height:280px;"><div id="ng-svg" style="flex:1;display:flex;align-items:center;" node_ref=prev_ref
                            on:pointerdown=on_down inner_html=svg_html></div>
                            <div id="ng-info" class="dlg-hint">{info}</div><div id="ng-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);">{warn}</div></div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="ng-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="ng-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("ng.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
