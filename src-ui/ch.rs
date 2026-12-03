//! PRALINEN-HALTER ALS RUST-FENSTER (Schalter „Rust“). Gleiches Fenster wie `src/editor/candyHolderGen.ts` (Bauart Faltstreifen
//! oder Schichten, Thema filtert Formen, Aufsätze und Verzierungen, Grenzen wie candySettings(), beide Vorschauen, Fehler mit
//! Größen-Vorschlag, Hinweise), Rechnung aus candyholder.rs.
//! Die Schrift liest weiter das Fenster: `host.trace(text, line2, font, bold, cb)` zeichnet den Text nach (traceText) und ruft
//! cb mit {area, lines}; `host.fontPicker(el, font, cb)` baut die Schriftauswahl. „Aufs Bett“ gibt Werte und Ergebnis
//! zurück – das Fenster speichert, legt die Teile in die Zeichnung und meldet.
use crate::candyholder::{candy_holder, suggest_size, CandyOptions};
use crate::dlg::{self, bind, num, Texts};
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::nameconnect::{bounds, ScoreLine};
use crate::ornament::OrnamentText;
use crate::polyclip::Multi;
use crate::themes::{self, Key};
use leptos::html::Div;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

const BUILDS: [&str; 2] = ["flex", "layers"];
const HANGERS: [&str; 3] = ["hole", "ring", "none"];
const INNERS: [&str; 2] = ["engrave", "score"];
const MAX_COUNT: f64 = 6.0;

/// Werte wie CandySettings (Reihenfolge wie CANDY_DEFAULTS – so werden sie gespeichert)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Opts {
    build: String,
    band_len: f64,
    theme: String,
    shape: String,
    points: f64,
    topper: String,
    deco: String,
    size: f64,
    thickness: f64,
    fill: String,
    diameter: f64,
    fill_w: f64,
    fill_h: f64,
    depth: f64,
    clearance: f64,
    count: f64,
    bar: bool,
    bar_h: f64,
    hanger: String,
    hole_d: f64,
    inner: String,
    text_size: f64,
    router: bool,
    text: String,
    line2: String,
    font: String,
    bold: bool,
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    hi.min(lo.max(v))
}
/// slice(0, n) in UTF-16-Einheiten
fn cut(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}
/// Grenzen wie candySettings() in candyHolder.ts (die Auswahllisten liefern nur gültige Formen, Aufsätze, Verzierungen)
fn settle(mut o: Opts) -> Opts {
    o.points = js_round(clamp(o.points, 5.0, 12.0));
    o.size = clamp(o.size, 20.0, 1000.0);
    o.thickness = clamp(o.thickness, 0.5, 30.0);
    o.diameter = clamp(o.diameter, 3.0, 500.0);
    o.fill_w = clamp(o.fill_w, 3.0, 500.0);
    o.fill_h = clamp(o.fill_h, 3.0, 500.0);
    o.depth = clamp(o.depth, 0.5, 200.0);
    o.clearance = clamp(o.clearance, 0.0, 5.0);
    o.count = js_round(clamp(o.count, 1.0, MAX_COUNT));
    o.bar_h = clamp(o.bar_h, 1.0, 100.0);
    o.band_len = clamp(o.band_len, 4.0, 100.0);
    if !BUILDS.contains(&o.build.as_str()) {
        o.build = "flex".into();
    }
    o.hole_d = clamp(o.hole_d, 1.0, 30.0);
    o.text_size = clamp(o.text_size, 20.0, 100.0);
    if !themes::is_theme(&o.theme) {
        o.theme = "christmas".into();
    }
    if o.fill != "rect" {
        o.fill = "round".into();
    }
    if !HANGERS.contains(&o.hanger.as_str()) {
        o.hanger = "hole".into();
    }
    if !INNERS.contains(&o.inner.as_str()) {
        o.inner = "engrave".into();
    }
    o.text = cut(&o.text, 60);
    o.line2 = cut(&o.line2, 60);
    o.font = cut(&o.font, 60);
    o
}
fn candy(o: &Opts) -> Option<CandyOptions> {
    serde_json::from_value(serde_json::to_value(o).ok()?).ok()
}

fn key(o: &Opts) -> String {
    format!("{}\u{1}{}\u{1}{}\u{1}{}", o.text, o.line2, o.font, o.bold)
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}
fn multi(v: &Value) -> Multi {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn lines(v: &Value) -> Vec<ScoreLine> {
    serde_json::from_value(v.clone()).unwrap_or_default()
}
fn fnum(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
/// toFixed(1) ohne „.0“ am Ende (wie .replace(/\.0$/, ""))
fn mm1(v: f64) -> String {
    let s = to_fixed(v, 1);
    s.strip_suffix(".0").map(|x| x.to_string()).unwrap_or(s)
}
fn path_d(m: &Multi, xy: &dyn Fn(f64, f64) -> String) -> String {
    let mut s = String::new();
    for poly in m {
        for rg in poly {
            for (k, q) in rg.iter().enumerate() {
                s.push_str(if k > 0 { "L" } else { "M" });
                s.push_str(&xy(q[0], q[1]));
            }
            s.push('Z');
        }
    }
    s
}
fn path_l(ls: &[ScoreLine], xy: &dyn Fn(f64, f64) -> String) -> String {
    let mut s = String::new();
    for l in ls {
        for (k, q) in l.pts.iter().enumerate() {
            s.push_str(if k > 0 { "L" } else { "M" });
            s.push_str(&xy(q[0], q[1]));
        }
        if l.closed {
            s.push('Z');
        }
    }
    s
}

/// Vorschau Schichten wie previewSvg(): Front, eine Mittelschicht (× Anzahl), Rückwand; gestrichelt die Füllung
fn preview_layers(r: &Value, t: &dyn Fn(&str) -> String) -> String {
    let b = bounds(&multi(&r["outline"]));
    if !b.x0.is_finite() {
        return String::new();
    }
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    let gap = 4f64.max(w * 0.08);
    let head = 6f64.max(h * 0.09);
    let parts: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let (Some(front), Some(back)) = (parts.first(), parts.last()) else { return String::new() };
    let mid = parts.iter().find(|p| p["kind"] == "middle");
    let mut tiles: Vec<(&Value, String, bool)> = vec![(front, t("ch.prev.front"), true)];
    if let Some(m) = mid {
        tiles.push((m, format!("{} × {}", t("ch.prev.middle"), js_num(fnum(&r["middle"]))), true));
    }
    tiles.push((back, t("ch.prev.back"), false));
    let sw = to_fixed(w.max(h) / 300.0, 2);
    let dash = to_fixed(sw.parse::<f64>().unwrap_or(f64::NAN) * 4.0, 2);
    let size = to_fixed(3f64.max(h * 0.055), 1);
    let sweets = multi(&r["sweets"]);
    let body: String = tiles.iter().enumerate().map(|(i, (p, label, ghost))| {
        let ox = i as f64 * (w + gap);
        let xy = |x: f64, y: f64| format!("{},{}", to_fixed(x - b.x0 + ox, 2), to_fixed(b.y1 - y + head, 2));
        let g = if *ghost {
            format!(r##"<path d="{}" fill="none" stroke="#7fb4ff" stroke-width="{sw}" stroke-dasharray="{dash}"/>"##, path_d(&sweets, &xy))
        } else {
            String::new()
        };
        format!(
            r##"<text x="{}" y="{}" text-anchor="middle" font-size="{size}" fill="currentColor">{}</text>
      <path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="{sw}"/>
      <path d="{}" fill="#5a3a1c" fill-rule="evenodd"/>
      <path d="{}" fill="none" stroke="#3ccf4e" stroke-width="{sw}"/>
      {g}"##,
            to_fixed(ox + w / 2.0, 1),
            to_fixed(head * 0.6, 1),
            esc(label),
            path_d(&multi(&p["cut"]), &xy),
            path_d(&multi(&p["engrave"]), &xy),
            path_l(&lines(&p["lines"]), &xy)
        )
    }).collect();
    let n = tiles.len() as f64;
    format!(
        "<svg viewBox=\"0 0 {} {}\" style=\"width:100%;max-height:300px;\">{body}</svg>",
        to_fixed(n * w + (n - 1.0) * gap, 1),
        to_fixed(h + head + 1.0, 1)
    )
}

/// Vorschau Faltstreifen wie previewFlexSvg(): der flache Streifen und daneben das gefaltete Zelt von der Seite
fn preview_flex(r: &Value, t: &dyn Fn(&str) -> String) -> String {
    let fx = &r["flex"];
    let parts: Vec<&Value> = r["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let (false, Some(strip)) = (fx.is_null(), parts.first()) else { return String::new() };
    let scut = multi(&strip["cut"]);
    let sb = bounds(&scut);
    let (w, h) = (sb.x1 - sb.x0, sb.y1 - sb.y0);
    let profile: Vec<[f64; 2]> = serde_json::from_value(fx["profile"].clone()).unwrap_or_default();
    let floor = fnum(&fx["floor"]);
    let tent_w = profile.iter().map(|p| p[0]).fold(floor / 2.0, |a, b| a.max(b)) * 2.0 + 6.0;
    let gap = 10f64.max(w * 0.25);
    let head = 8f64.max(h * 0.07);
    let bars: Vec<&&Value> = parts.iter().filter(|p| p["kind"] == "sideBar").collect();
    let bar_w = if bars.is_empty() { 0.0 } else { floor };
    let total_w = w + gap + tent_w.max(bar_w);
    let size = to_fixed(4f64.max(h * 0.042), 1);
    let sw = to_fixed(total_w.max(h) / 400.0, 2);
    let sxy = |x: f64, y: f64| format!("{},{}", to_fixed(x - sb.x0, 2), to_fixed(sb.y1 - y + head, 2));
    // Zelt: Boden unten, gleicher Maßstab
    let tx = w + gap + tent_w.max(bar_w) / 2.0;
    let ty = head + (h - 2.0).min(fnum(&fx["height"]) + 4.0);
    let tp = |x: f64, y: f64| format!("{},{}", to_fixed(tx + x, 2), to_fixed(ty - y, 2));
    let mut full: Vec<[f64; 2]> = profile.iter().rev().map(|q| [-q[0], q[1]]).collect();
    full.extend(profile.iter().skip(1).copied());
    let tent: String = full.iter().enumerate().map(|(i, q)| format!("{}{}", if i > 0 { "L" } else { "M" }, tp(q[0], q[1]))).collect();
    let sweet_pts: Vec<[f64; 2]> = serde_json::from_value(fx["sweet"].clone()).unwrap_or_default();
    let sweet: String = sweet_pts.iter().enumerate().map(|(i, q)| format!("{}{}", if i > 0 { "L" } else { "M" }, tp(q[0], q[1]))).collect::<String>() + "Z";
    let total = fnum(&r["total"]);
    // Seitensteg im Zelt von der Seite: steht auf dem Boden
    let bars_svg = bars.first().map(|b0| {
        let bt = |x: f64, y: f64| tp(x - floor / 2.0, y + total / 2.0);
        format!(r##"<path d="{}" fill="#c98a4b" fill-opacity="0.55" stroke="#5a3a1c" stroke-width="{sw}"/>"##, path_d(&multi(&b0["cut"]), &bt))
    }).unwrap_or_default();
    let dash = to_fixed(sw.parse::<f64>().unwrap_or(f64::NAN) * 4.0, 2);
    let tent_svg = if tent.is_empty() { String::new() } else {
        format!(r##"<path d="{tent}" fill="none" stroke="#c98a4b" stroke-width="{}" stroke-linejoin="round"/>"##, to_fixed(total, 2))
    };
    let sweet_svg = if tent.is_empty() { String::new() } else {
        format!(r##"<path d="{sweet}" fill="none" stroke="#7fb4ff" stroke-width="{sw}" stroke-dasharray="{dash}"/>"##)
    };
    let slits = lines(&strip["slits"]);
    format!(
        r##"<svg viewBox="0 0 {} {}" style="width:100%;max-height:330px;">
    <text x="{}" y="{}" text-anchor="middle" font-size="{size}" fill="currentColor">{}</text>
    <text x="{}" y="{}" text-anchor="middle" font-size="{size}" fill="currentColor">{}</text>
    <path d="{}" fill="#c98a4b" fill-rule="evenodd" stroke="#5a3a1c" stroke-width="{sw}"/>
    <path d="{}" fill="#5a3a1c" fill-rule="evenodd"/>
    <path d="{}" fill="none" stroke="#3ccf4e" stroke-width="{sw}"/>
    <path d="{}" fill="none" stroke="#5a3a1c" stroke-width="{sw}"/>
    {tent_svg}
    {sweet_svg}
    {bars_svg}</svg>"##,
        to_fixed(total_w, 1),
        to_fixed(h + head + 1.0, 1),
        to_fixed(w / 2.0, 1),
        to_fixed(head * 0.65, 1),
        esc(&t("ch.prev.strip")),
        to_fixed(tx, 1),
        to_fixed(head * 0.65, 1),
        esc(&t("ch.prev.tent")),
        path_d(&scut, &sxy),
        path_d(&multi(&strip["engrave"]), &sxy),
        path_l(&lines(&strip["lines"]), &sxy),
        path_l(&slits, &sxy)
    )
}

fn js_fn(host: &JsValue, name: &str) -> Option<js_sys::Function> {
    js_sys::Reflect::get(host, &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// was das Fenster außerdem weiß
#[derive(Deserialize)]
struct Ctx {
    /// Fräse: Innenecken brauchen den Radius des Fräsers
    router: bool,
}

/// Fenster öffnen. settings: Werte (load() in candyHolderGen.ts), ctx: {router}, host: {trace, fontPicker},
/// done: wird mit {"o": Werte, "r": Ergebnis von candy_holder()} gerufen („Aufs Bett“)
#[wasm_bindgen]
pub fn open_candy_holder_dialog(texts: &str, settings: &str, ctx: &str, host: JsValue, done: js_sys::Function) -> Result<(), JsValue> {
    let tx = Texts::parse(texts)?;
    let t = move |k: &str| tx.t(k);
    let init: Opts = serde_json::from_str(settings).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let ctx: Ctx = serde_json::from_str(ctx).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let init = StoredValue::new(init);
    let iv = init.get_value();
    let sv = |v: f64| RwSignal::new(js_num(v));
    let build = RwSignal::new(iv.build.clone());
    let band = sv(iv.band_len);
    let theme = RwSignal::new(iv.theme.clone());
    // eine gespeicherte Form außerhalb des Themas bleibt wählbar (bis das Thema wechselt)
    let extra = RwSignal::new((!themes::list(&iv.theme, Key::Shapes).contains(&iv.shape.as_str())).then(|| iv.shape.clone()));
    let shapes_of = move |th: &str| {
        let mut l: Vec<String> = themes::list(th, Key::Shapes).into_iter().map(|s| s.to_string()).collect();
        if let Some(x) = extra.get() {
            if !l.contains(&x) {
                l.push(x);
            }
        }
        l
    };
    let with_none = |th: &str, k: Key| {
        let mut l = vec!["none".to_string()];
        l.extend(themes::list(th, k).into_iter().map(|s| s.to_string()));
        l
    };
    let keep = |l: &[String], cur: &str| if l.iter().any(|x| x == cur) { cur.to_string() } else { l.first().cloned().unwrap_or_default() };
    let shape = RwSignal::new(iv.shape.clone());
    let topper = RwSignal::new(keep(&with_none(&iv.theme, Key::Toppers), &iv.topper));
    let deco = RwSignal::new(keep(&with_none(&iv.theme, Key::Decos), &iv.deco));
    let pts = sv(iv.points);
    let size = sv(iv.size);
    let th = sv(iv.thickness);
    let fill = RwSignal::new(iv.fill.clone());
    let dia = sv(iv.diameter);
    let fw = sv(iv.fill_w);
    let fh = sv(iv.fill_h);
    let depth = sv(iv.depth);
    let clear = sv(iv.clearance);
    let count = sv(iv.count);
    let bar = RwSignal::new(iv.bar);
    let barh = sv(iv.bar_h);
    let hang = RwSignal::new(iv.hanger.clone());
    let hd = sv(iv.hole_d);
    let text = RwSignal::new(iv.text.clone());
    let line2 = RwSignal::new(iv.line2.clone());
    let font = RwSignal::new(iv.font.clone());
    let bold = RwSignal::new(iv.bold);
    let ts = sv(iv.text_size);
    let inner = RwSignal::new(iv.inner.clone());
    let change_theme = move |v: String| {
        extra.set(None);
        let l: Vec<String> = themes::list(&v, Key::Shapes).into_iter().map(|s| s.to_string()).collect();
        shape.set(keep(&l, &shape.get_untracked()));
        topper.set(keep(&with_none(&v, Key::Toppers), &topper.get_untracked()));
        deco.set(keep(&with_none(&v, Key::Decos), &deco.get_untracked()));
        theme.set(v);
    };
    let router = ctx.router;
    // wie read(): Zahl oder der geladene Wert, dann die Grenzen von candySettings()
    let read = move || {
        let i = init.get_value();
        let n = |sg: RwSignal<String>, d: f64| num(&sg.get(), d, f64::NEG_INFINITY, f64::INFINITY);
        settle(Opts {
            build: build.get(),
            band_len: n(band, i.band_len),
            theme: theme.get(),
            shape: shape.get(),
            points: n(pts, i.points),
            topper: topper.get(),
            deco: deco.get(),
            size: n(size, i.size),
            thickness: n(th, i.thickness),
            fill: fill.get(),
            diameter: n(dia, i.diameter),
            fill_w: n(fw, i.fill_w),
            fill_h: n(fh, i.fill_h),
            depth: n(depth, i.depth),
            clearance: n(clear, i.clearance),
            count: n(count, i.count),
            bar: bar.get(),
            bar_h: n(barh, i.bar_h),
            hanger: hang.get(),
            hole_d: n(hd, i.hole_d),
            inner: inner.get(),
            text_size: n(ts, i.text_size),
            router,
            text: text.get(),
            line2: line2.get(),
            font: font.get(),
            bold: bold.get(),
        })
    };
    let traced = RwSignal::new(HashMap::<String, OrnamentText>::new());
    let asked = StoredValue::new(std::collections::HashSet::<String>::new());
    let host = StoredValue::new_local(host);
    let done = StoredValue::new_local(done);
    let pending_ok = StoredValue::new(false);
    let no_text = |o: &Opts| [&o.text, &o.line2].iter().all(|x| x.trim().is_empty());
    // Ergebnis: None, solange der Text noch nachgezeichnet wird; Some((o, None)) wenn Rust scheitert
    let current = Memo::new(move |_| {
        let o = read();
        let txt = if no_text(&o) { OrnamentText::default() } else { traced.with(|m| m.get(&key(&o)).cloned())? };
        let r = candy(&o).and_then(|co| {
            let mut r = candy_holder(&co, &txt).ok()?;
            // Größen-Vorschlag nur, wenn die Größe hilft (Fehler außer „zu viele“)
            let helps = r["msgs"].as_array().into_iter().flatten().any(|m| m["level"] == "error" && m["key"] != "ch.msg.tooMany");
            let s = if helps { suggest_size(&co).ok().flatten() } else { None };
            r["_suggest"] = s.map(Value::from).unwrap_or(Value::Null);
            Some(r)
        });
        Some((o, r))
    });
    let shown = Memo::new(move |prev: Option<&Option<(Opts, Value)>>| match current.get() {
        Some((o, Some(r))) => Some((o, r)),
        _ => prev.cloned().flatten(),
    });
    let place = move || {
        let Some((o, Some(mut r))) = current.get_untracked() else { return };
        if r["ok"].as_bool() != Some(true) {
            return;
        }
        if let Some(m) = r.as_object_mut() {
            m.remove("_suggest");
        }
        let out = serde_json::json!({ "o": o, "r": r }).to_string();
        let _ = done.with_value(|f| f.call1(&JsValue::NULL, &JsValue::from_str(&out)));
        dlg::close();
    };
    // Text beim Fenster nachzeichnen lassen (jede Kombination nur einmal)
    Effect::new(move |_| {
        let o = read();
        if no_text(&o) {
            return;
        }
        let k = key(&o);
        if traced.with_untracked(|m| m.contains_key(&k)) || asked.with_value(|a| a.contains(&k)) {
            return;
        }
        let Some(tr) = host.with_value(|h| js_fn(h, "trace")) else { return };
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
        let args = js_sys::Array::new();
        for v in [JsValue::from_str(&o.text), JsValue::from_str(&o.line2), JsValue::from_str(&o.font), JsValue::from_bool(o.bold), cb] {
            args.push(&v);
        }
        let _ = tr.apply(&JsValue::NULL, &args);
    });
    let ok_click = move || {
        // wie im alten Fenster: erst fertig rechnen (auch den Text), dann einfügen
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
    // Meldung mit ihren Werten (Zahlen wie im Fenster)
    let msg = move |m: &Value| {
        let vars: Vec<(String, String)> = m["vars"].as_object().map(|o| o.iter().map(|(k, v)| {
            (k.clone(), match v { Value::String(s) => s.clone(), Value::Number(_) => js_num(fnum(v)), other => other.to_string() })
        }).collect()).unwrap_or_default();
        let refs: Vec<(&str, String)> = vars.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        tx.tv(m["key"].as_str().unwrap_or(""), &refs)
    };
    let info = move || shown.with(|s| s.as_ref().map(|(o, r)| {
        let n = r["parts"].as_array().map(|a| a.len()).unwrap_or(0).to_string();
        if o.build == "flex" {
            let f = &r["flex"];
            if f.is_null() { String::new() } else {
                tx.tv("ch.flex.info", &[("n", n), ("w", to_fixed(fnum(&f["width"]), 0)), ("l", to_fixed(fnum(&f["length"]), 0)), ("f", to_fixed(fnum(&f["floor"]), 1)), ("h", to_fixed(fnum(&f["height"]), 0))])
            }
        } else {
            tx.tv("ch.info", &[("m", js_num(fnum(&r["middle"]))), ("n", n), ("mm", mm1(fnum(&r["total"]))), ("w", to_fixed(fnum(&r["w"]), 0)), ("h", to_fixed(fnum(&r["h"]), 0))])
        }
    }).unwrap_or_default());
    // Meldungen sind eigene Texte, werden aber trotzdem maskiert (wie im alten Fenster)
    let errs = move || shown.with(|s| s.as_ref().map(|(_, r)| {
        let mut l: Vec<String> = r["msgs"].as_array().into_iter().flatten().filter(|m| m["level"] == "error").map(msg).collect();
        if let Some(sz) = r["_suggest"].as_f64() {
            l.push(tx.tv("ch.msg.trySize", &[("s", js_num(sz))]));
        }
        l.iter().map(|x| format!("<div>{}</div>", esc(x))).collect::<String>()
    }).unwrap_or_default());
    let warns = move || shown.with(|s| s.as_ref().map(|(_, r)| {
        r["msgs"].as_array().into_iter().flatten().filter(|m| m["level"] == "warn").map(|m| format!("<div>{}</div>", esc(&msg(m)))).collect::<String>()
    }).unwrap_or_default());
    let ok_off = move || shown.with(|s| s.as_ref().map(|(_, r)| r["ok"].as_bool() != Some(true)).unwrap_or(false));
    let preview = move || shown.with(|s| s.as_ref().map(|(o, r)| if o.build == "flex" { preview_flex(r, &t) } else { preview_layers(r, &t) }).unwrap_or_default());
    let opts = move |list: Vec<String>, prefix: &'static str, sig: RwSignal<String>| {
        list.into_iter().map(|k| {
            let label = t(&format!("{prefix}{k}"));
            let k2 = k.clone();
            view! { <option value=k selected=move || sig.get() == k2>{label}</option> }
        }).collect_view()
    };
    let sel = move |id: &'static str, label: &'static str, list: &'static [&'static str], prefix: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span>
                <select id=id style="width:auto;max-width:190px;" prop:value=move || sig.get() on:change=move |ev| sig.set(event_target_value(&ev))>
                    {opts(list.iter().map(|s| s.to_string()).collect(), prefix, sig)}
                </select></label>
        }
    };
    let num_row = move |id: &'static str, label: &'static str, step: &'static str, min: &'static str, unit: &'static str, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><span class="dlg-num"><input id=id type="number" min=min step=step
                max=(id == "ch-count").then_some("6") use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /><em>{unit}</em></span></label>
        }
    };
    let chk = move |id: &'static str, label: &'static str, sig: RwSignal<bool>| {
        view! {
            <label class="dlg-row" style="cursor:pointer;"><span>{t(label)}</span>
                <input id=id type="checkbox" style="width:auto;" prop:checked=move || sig.get() on:change=move |ev| sig.set(event_target_checked(&ev)) /></label>
        }
    };
    let txt_row = move |id: &'static str, label: &'static str, ph: Option<String>, sig: RwSignal<String>| {
        view! {
            <label class="dlg-row"><span>{t(label)}</span><input id=id type="text" maxlength="40" style="width:170px;" placeholder=ph
                use:bind=sig.read_only() on:input=move |ev| sig.set(event_target_value(&ev)) /></label>
        }
    };
    let show = |on: bool| if on { "" } else { "display:none" };
    let flex = move || build.get() == "flex";
    let icon = t("_icon");
    dlg::open(move || {
        view! {
            <div id="ch-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev| { ev.stop_propagation(); if ev.key() == "Escape" { dlg::close(); } }
                on:mousedown=move |ev| { if ev.target() == ev.current_target() { dlg::close(); } }>
                <div class="dlg-box" role="dialog" style="width:min(860px, calc(100vw - 32px));">
                    <h3><span inner_html=icon.clone()></span>{t("ch.title")}</h3>
                    <div class="dlg-hint">{t("ch.desc")}</div>
                    <div style="display:grid;grid-template-columns:290px 1fr;gap:12px;align-items:start;">
                        <div class="box-fields" style="max-height:62vh;overflow-y:auto;">
                            {sel("ch-build", "ch.build", &BUILDS, "ch.build.", build)}
                            <label class="dlg-row"><span>{t("deco.theme")}</span>
                                <select id="ch-theme" style="width:auto;max-width:190px;" prop:value=move || theme.get() on:change=move |ev| change_theme(event_target_value(&ev))>
                                    {opts(themes::THEMES.iter().map(|s| s.to_string()).collect(), "deco.theme.", theme)}
                                </select></label>
                            <label class="dlg-row"><span>{t("orn.shape")}</span>
                                <select id="ch-shape" style="width:auto;max-width:190px;" prop:value=move || shape.get() on:change=move |ev| shape.set(event_target_value(&ev))>
                                    {move || opts(shapes_of(&theme.get()), "orn.shape.", shape)}
                                </select></label>
                            <div class="ch-only-star" style=move || show(shape.get() == "star")>{num_row("ch-pts", "orn.points", "1", "5", "", pts)}</div>
                            <label class="dlg-row"><span>{t("orn.topper")}</span>
                                <select id="ch-topper" style="width:auto;max-width:190px;" prop:value=move || topper.get() on:change=move |ev| topper.set(event_target_value(&ev))>
                                    {move || opts(with_none(&theme.get(), Key::Toppers), "orn.topper.", topper)}
                                </select></label>
                            <label class="dlg-row"><span>{t("orn.deco")}</span>
                                <select id="ch-deco" style="width:auto;max-width:190px;" prop:value=move || deco.get() on:change=move |ev| deco.set(event_target_value(&ev))>
                                    {move || opts(with_none(&theme.get(), Key::Decos), "orn.deco.", deco)}
                                </select></label>
                            {num_row("ch-size", "orn.size", "1", "20", "mm", size)}
                            {num_row("ch-t", "box.t", "0.1", "0.5", "", th)}
                            {sel("ch-fill", "ch.fill", &["round", "rect"], "ch.fill.", fill)}
                            <div class="ch-only-round" style=move || show(fill.get() == "round")>{num_row("ch-d", "ch.diameter", "0.5", "3", "mm", dia)}</div>
                            <div class="ch-only-rect" style=move || show(fill.get() == "rect")>
                                {num_row("ch-w", "ch.fillW", "0.5", "3", "mm", fw)}{num_row("ch-h", "ch.fillH", "0.5", "3", "mm", fh)}
                            </div>
                            <div class="ch-only-depth" style=move || show(!flex() || fill.get() == "rect")>{num_row("ch-depth", "ch.depth", "0.5", "0.5", "mm", depth)}</div>
                            {num_row("ch-clear", "ch.clearance", "0.05", "0", "mm", clear)}
                            {num_row("ch-count", "ch.count", "1", "1", "", count)}
                            <div class="ch-only-flex" style=move || show(flex())>{num_row("ch-band", "ch.bandLen", "0.5", "4", "mm", band)}</div>
                            <label class="dlg-row" style="cursor:pointer;"><span id="ch-bar-label">{move || t(if flex() { "ch.barSide" } else { "ch.bar" })}</span>
                                <input id="ch-bar" type="checkbox" style="width:auto;" prop:checked=move || bar.get() on:change=move |ev| bar.set(event_target_checked(&ev)) /></label>
                            <div class="ch-only-bar" style=move || show(bar.get())>{num_row("ch-barh", "ch.barH", "0.5", "1", "mm", barh)}</div>
                            {sel("ch-hang", "orn.hanger", &HANGERS, "orn.hang.", hang)}
                            <div class="ch-only-hole" style=move || show(hang.get() != "none")>{num_row("ch-hd", "orn.holeD", "0.5", "1", "mm", hd)}</div>
                            {txt_row("ch-text", "ch.text", None, text)}
                            {txt_row("ch-line2", "orn.line2", Some(t("orn.line2Ph")), line2)}
                            <div class="ch-only-text" style=move || show(!format!("{}{}", text.get(), line2.get()).trim().is_empty())>
                                <label class="dlg-row"><span>{t("text.font")}</span><div id="ch-font" style="width:170px;" node_ref=font_host></div></label>
                                {chk("ch-bold", "text.bold", bold)}
                                {num_row("ch-ts", "orn.textSize", "5", "20", "%", ts)}
                                {sel("ch-inner", "ch.inner", &INNERS, "orn.inner.", inner)}
                            </div>
                        </div>
                        <div class="box-prev" style="min-height:280px;">
                            <div id="ch-svg" style="flex:1;display:flex;align-items:center;" inner_html=preview></div>
                            <div id="ch-info" class="dlg-hint">{info}</div>
                            <div id="ch-err" class="dlg-hint" style="color:var(--lt-red, #ff6b6b);" inner_html=errs></div>
                            <div id="ch-warn" class="dlg-hint" style="color:var(--lt-amber, #ffb454);" inner_html=warns></div>
                            <div class="dlg-hint ch-only-layers" style=move || format!("margin-top:6px;{}", if flex() { "display:none" } else { "" })>{t("ch.how")}</div>
                            <div class="dlg-hint ch-only-flex" style=move || format!("margin-top:6px;{}", if flex() { "" } else { "display:none" })>{t("ch.flex.how")}</div>
                            <div class="dlg-hint" style="margin-top:6px;">{format!("⚠️ {}", t("ch.food"))}</div>
                            <div class="dlg-hint" style="margin-top:6px;">{t("ch.testPiece")}</div>
                        </div>
                    </div>
                    <div class="dlg-buttons">
                        <button id="ch-cancel" class="btn-secondary" on:click=move |_| dlg::close()>{t("dlg.cancel")}</button>
                        <button id="ch-ok" class="btn-primary" prop:disabled=ok_off on:click=move |_| ok_click()>{format!("✔ {}", t("ch.place"))}</button>
                    </div>
                </div>
            </div>
        }
    })
}
