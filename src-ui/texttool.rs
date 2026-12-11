//! TEXT-WERKZEUG IN RUST – vorher src/editor/textTool.ts.
//!
//! Text in fräsbare Konturen umwandeln: Text sehr groß in ein unsichtbares Bild schreiben, die Kanten rechnet
//! imagetrace.rs (text_loops_now über das Rechen-WebAssembly), Ergebnis in mm, als Gruppe eingefügt.
//! Dazu: einzelne Buchstaben (Namen-Generator, Text auf Pfad), Einfügen, Bearbeiten per Doppelklick. Schrift wählen
//! (traceTextWithFont) und textShapes bleiben in textTool.ts: die braucht auch der Knoten-Editor ohne Fenster (Tests in Node).
//! Gleiche Reihenfolge der Rechnungen wie vorher, damit die Konturen Zahl für Zahl gleich bleiben.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Uint8Array, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

thread_local! {
    /// Einstellungen des letzten Textes (für den nächsten neuen Text)
    static LAST: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

fn last(g: &G) -> JsValue {
    LAST.with(|l| l.borrow_mut().get_or_insert_with(|| spread_with(&g.v("TEXT_DEFAULTS"), &[])).clone())
}
fn set_last(v: JsValue) {
    LAST.with(|l| *l.borrow_mut() = Some(v));
}

/// `a || b` für Zahlen (0 und NaN zählen als falsch)
fn or_num(a: f64, b: f64) -> f64 {
    if a == 0.0 || a.is_nan() {
        b
    } else {
        a
    }
}
fn max_of(list: &[f64], start: f64) -> f64 {
    list.iter().fold(start, |m, &v| Math::max(m, v))
}

fn font_css(p: &JsValue, family: &str, px: f64) -> String {
    format!(
        "{}{}{}px \"{}\", sans-serif",
        if get(p, "italic").is_truthy() { "italic " } else { "" },
        if get(p, "bold").is_truthy() { "bold " } else { "" },
        jstr(&px.into()),
        family.replace('"', "")
    )
}
fn canvas() -> R<HtmlCanvasElement> {
    let doc = web_sys::window().and_then(|w| w.document()).ok_or_else(|| terr("no document"))?;
    Ok(doc.create_element("canvas")?.unchecked_into())
}
fn ctx_of(c: &HtmlCanvasElement, read: bool) -> R<CanvasRenderingContext2d> {
    let ctx = if read {
        c.get_context_with_context_options("2d", &obj(&[("willReadFrequently", true.into())]))?
    } else {
        c.get_context("2d")?
    };
    Ok(ctx.ok_or_else(|| terr("no 2d context"))?.unchecked_into())
}
/// Breite/Höhe eines Bildes wie `canvas.width = v` (unsigned long)
fn to_u32(v: f64) -> u32 {
    if !v.is_finite() {
        return 0;
    }
    (v.trunc().rem_euclid(4294967296.0)) as u32
}
/// Rot-Kanal des Bildes als Grauwerte (weiß auf schwarz)
fn red_of(ctx: &CanvasRenderingContext2d, w: f64, h: f64) -> R<Vec<f32>> {
    let img = ctx.get_image_data(0.0, 0.0, w, h)?.data();
    let n = (w * h) as usize;
    Ok((0..n).map(|i| img.get(i * 4).copied().unwrap_or(0) as f32).collect())
}

/// Kanten im Bild → Konturen in mm (Y nach oben), Löcher erkannt – rechnet imagetrace.rs (text_loops_now).
/// shift: links unten auf 0/0 schieben, dazu Breite und Höhe
fn loops_in_rust(g: &G, val: &[f32], w: f64, h: f64, mm_per_px: f64, shift: bool) -> R<JsValue> {
    let head = jstr(&JSON::stringify(&obj(&[("w", w.into()), ("h", h.into()), ("mmPerPx", mm_per_px.into()), ("shift", shift.into())]))?.into());
    let hb = head.as_bytes();
    let mut body = Vec::with_capacity(4 + hb.len() + val.len() * 4);
    body.extend_from_slice(&(hb.len() as u32).to_le_bytes());
    body.extend_from_slice(hb);
    for v in val {
        body.extend_from_slice(&v.to_le_bytes());
    }
    let r = g.c("rustNowRaw", &["text_loops_now".into(), Uint8Array::from(&body[..]).into()])?;
    if !r.is_truthy() || !Array::is_array(&get(&r, "loops")) || !Array::is_array(&get(&r, "holes")) {
        return Err(js_sys::Error::new("text outlines: no answer from Rust (WebAssembly)").into());
    }
    Ok(r)
}

/// Text → Konturen in mm, Y nach oben, Nullpunkt = linke untere Ecke der Umriss-Box
fn trace_text(g: &G, p: &JsValue, family: &str) -> R<JsValue> {
    let raw = mc(&pget(p, "text")?, "replace", &[js_sys::RegExp::new("\r", "g").into(), "".into()])?;
    let lines: Vec<String> = Array::from(&mc(&raw, "split", &["\n".into()])?).iter().map(|l| jstr(&l)).collect();
    let height_mm = jnum(&get(p, "heightMm"));
    let letter = jnum(&get(p, "letterSpacing"));
    let probe = ctx_of(&canvas()?, false)?;
    probe.set_font(&font_css(p, family, 100.0));
    let cap = or_num(probe.measure_text("H")?.actual_bounding_box_ascent(), 72.0) / 100.0;

    // feste Breite: zu lange Zeilen an den Leerzeichen umbrechen (gemessen bei 100 Pixeln Schriftgröße)
    let width_mm = or_num(jnum(&get(p, "widthMm")), 0.0);
    let lines: Vec<String> = if width_mm > 0.0 {
        let ls = letter * (100.0 * cap) / height_mm;
        let mut w = |s: &str| -> f64 {
            let extra = if ls.is_nan() { 0.0 } else { ls * s.chars().count() as f64 };
            probe.measure_text(s).map(|m| m.width()).unwrap_or(0.0) + extra
        };
        lines.iter().flat_map(|l| crate::textwrap::wrap(l, width_mm * (100.0 * cap) / height_mm, &mut w)).collect()
    } else {
        lines
    };

    let mut font_px = 220.0;
    let measure = |px: f64| -> R<Vec<f64>> {
        probe.set_font(&font_css(p, family, px));
        let ls = letter * (px * cap) / height_mm;
        lines
            .iter()
            .map(|l| {
                if ls == 0.0 || ls.is_nan() {
                    return Ok(probe.measure_text(l)?.width());
                }
                let mut w = 0.0;
                for ch in l.chars() {
                    w += probe.measure_text(&ch.to_string())?.width() + ls;
                }
                Ok(w)
            })
            .collect()
    };
    let mut widths = measure(font_px)?;
    let max_canvas = 12000.0;
    let max_w = max_of(&widths, 1.0);
    if max_w + font_px > max_canvas {
        font_px = Math::max(40.0, Math::floor((font_px * (max_canvas - font_px)) / max_w));
        widths = measure(font_px)?;
    }

    let line_h = font_px * cap * (jnum(&get(p, "lineSpacing")) / 100.0);
    let pad = Math::ceil(font_px * 0.5);
    let text_w = max_of(&widths, 1.0);
    let w = Math::ceil(text_w + pad * 2.0 + font_px * 0.3);
    let h = Math::ceil(line_h * (lines.len() as f64 - 1.0) + font_px * 1.3 + pad * 2.0);

    let c = canvas()?;
    c.set_width(to_u32(w));
    c.set_height(to_u32(h));
    let ctx = ctx_of(&c, true)?;
    ctx.set_fill_style_str("#000");
    ctx.fill_rect(0.0, 0.0, w, h);
    ctx.set_fill_style_str("#fff");
    ctx.set_font(&font_css(p, family, font_px));
    ctx.set_text_baseline("alphabetic");
    let ls_px = letter * (font_px * cap) / height_mm;
    let align = get(p, "align");
    for (i, line) in lines.iter().enumerate() {
        let mut x = pad;
        if align == JsValue::from("center") {
            x = pad + (text_w - widths[i]) / 2.0;
        }
        if align == JsValue::from("right") {
            x = pad + (text_w - widths[i]);
        }
        let y = pad + font_px + i as f64 * line_h;
        if ls_px == 0.0 || ls_px.is_nan() {
            ctx.fill_text(line, x, y)?;
        } else {
            for ch in line.chars() {
                let s = ch.to_string();
                ctx.fill_text(&s, x, y)?;
                x += ctx.measure_text(&s)?.width() + ls_px;
            }
        }
    }
    let val = red_of(&ctx, w, h)?;
    let r = loops_in_rust(g, &val, w, h, height_mm / (font_px * cap), true)?;
    let or0 = |k: &str| {
        let v = get(&r, k);
        if v.is_null() || v.is_undefined() {
            JsValue::from(0)
        } else {
            v
        }
    };
    Ok(obj(&[("loops", get(&r, "loops")), ("holes", get(&r, "holes")), ("width", or0("width")), ("height", or0("height"))]))
}

/// Jeden Buchstaben einzeln nachzeichnen, an seiner Stelle im Schriftzug (eine Zeile). Leerzeichen liefern leere Einträge.
/// Gemeinsamer Nullpunkt = linke untere Ecke aller Buchstaben
fn trace_glyphs(g: &G, p: &JsValue, family: &str) -> R<JsValue> {
    let line = jstr(&mc(&pget(p, "text")?, "replace", &[js_sys::RegExp::new("\\s*\\n\\s*", "g").into(), " ".into()])?);
    let probe = ctx_of(&canvas()?, false)?;
    probe.set_font(&font_css(p, family, 100.0));
    let cap = or_num(probe.measure_text("H")?.actual_bounding_box_ascent(), 72.0) / 100.0;
    let font_px = 220.0;
    probe.set_font(&font_css(p, family, font_px));
    let mm_per_px = jnum(&get(p, "heightMm")) / (font_px * cap);
    let ls_px = jnum(&get(p, "letterSpacing")) / mm_per_px;
    let pad = Math::ceil(font_px * 0.15); // Rand – Schnörkel ragen manchmal über die gemessene Box hinaus
    let mut raw: Vec<(JsValue, JsValue)> = vec![];
    let mut x = 0.0;
    for ch in line.chars() {
        let s = ch.to_string();
        let m = probe.measure_text(&s)?;
        let left = Math::ceil(or_num(m.actual_bounding_box_left(), 0.0)) + pad;
        let right = Math::ceil(or_num(m.actual_bounding_box_right(), m.width())) + pad;
        let up = Math::ceil(or_num(m.actual_bounding_box_ascent(), font_px)) + pad;
        let down = Math::ceil(or_num(m.actual_bounding_box_descent(), 0.0)) + pad;
        let (w, h) = (Math::max(2.0, left + right), Math::max(2.0, up + down));
        let mut gl: (JsValue, JsValue) = (Array::new().into(), Array::new().into());
        if jnum(&pget(&mc(&JsValue::from(s.as_str()), "trim", &[])?, "length")?) > 0.0 {
            let c = canvas()?;
            c.set_width(to_u32(w));
            c.set_height(to_u32(h));
            let ctx = ctx_of(&c, true)?;
            ctx.set_fill_style_str("#000");
            ctx.fill_rect(0.0, 0.0, w, h);
            ctx.set_fill_style_str("#fff");
            ctx.set_font(&font_css(p, family, font_px));
            ctx.set_text_baseline("alphabetic");
            ctx.fill_text(&s, left, up)?;
            let val = red_of(&ctx, w, h)?;
            let r = loops_in_rust(g, &val, w, h, mm_per_px, false)?;
            // Bild-Ursprung → Schriftzug: Grundlinie bei y = 0, Zeichen-Anfang bei x
            let (ox, oy) = ((x - left) * mm_per_px, -down * mm_per_px);
            let loops = Array::new();
            for l in Array::from(&get(&r, "loops")).iter() {
                loops.push(&Array::from(&l).iter().map(|q| pt(jnum(&get(&q, "x")) + ox, jnum(&get(&q, "y")) + oy)).collect::<Array>());
            }
            gl = (loops.into(), get(&r, "holes"));
        }
        raw.push(gl);
        x += m.width() + ls_px;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (loops, _) in &raw {
        for l in Array::from(loops).iter() {
            for q in Array::from(&l).iter() {
                let (qx, qy) = (jnum(&get(&q, "x")), jnum(&get(&q, "y")));
                min_x = Math::min(min_x, qx);
                max_x = Math::max(max_x, qx);
                min_y = Math::min(min_y, qy);
                max_y = Math::max(max_y, qy);
            }
        }
    }
    let out = Array::new();
    if !min_x.is_finite() {
        for _ in &raw {
            out.push(&obj(&[("loops", Array::new().into()), ("holes", Array::new().into()), ("width", 0.into()), ("height", 0.into())]));
        }
        return Ok(out.into());
    }
    for (loops, holes) in &raw {
        let moved: Array = Array::from(loops)
            .iter()
            .map(|l| -> JsValue { Array::from(&l).iter().map(|q| pt(jnum(&get(&q, "x")) - min_x, jnum(&get(&q, "y")) - min_y)).collect::<Array>().into() })
            .collect();
        out.push(&obj(&[
            ("loops", moved.into()),
            ("holes", holes.clone()),
            ("width", (max_x - min_x).into()),
            ("height", (max_y - min_y).into()),
            ("baseline", (-min_y).into()),
        ]));
    }
    Ok(out.into())
}
fn family_or(p: &JsValue, family: &JsValue) -> String {
    jstr(&if family.is_undefined() { get(p, "font") } else { family.clone() })
}

/// `traceText(p, cssFamily = p.font)`
#[wasm_bindgen]
pub fn text_trace(host: JsValue, p: JsValue, family: JsValue) -> Result<JsValue, JsValue> {
    trace_text(&G(host), &p, &family_or(&p, &family))
}
/// `traceGlyphs(p, cssFamily = p.font)`
#[wasm_bindgen]
pub fn text_glyphs(host: JsValue, p: JsValue, family: JsValue) -> Result<JsValue, JsValue> {
    trace_glyphs(&G(host), &p, &family_or(&p, &family))
}
fn insert(g: &G, p: &JsValue, traced: &JsValue, x0: f64, y0: f64, mode: &JsValue) -> R<()> {
    set_last(spread_with(p, &[]));
    if len(&pget(traced, "loops")?)? == 0.0 {
        return Ok(());
    }
    let st = g.c("app", &[])?;
    let shapes = items(&g.c("textShapes", &[p.clone(), traced.clone(), x0.into(), y0.into(), mode.clone()])?)?;
    let all = Array::from(&pget(&st, "shapes")?).concat(&shapes);
    set(&st, "shapes", all);
    set(&st, "selectedShapeIds", shapes.iter().map(|s| get(&s, "id")).collect::<Array>());
    g.c("updateDimensionInputs", &[JsValue::NULL])?;
    g.c("redraw", &[])?;
    Ok(())
}

/// Fenster – txtw.rs; hier nur, was es aus dem Programm braucht
fn show_dialog(g: &G, initial: JsValue, on_ok: JsValue) -> R<()> {
    let h = g.0.clone();
    let picker = Closure::<dyn Fn(JsValue, JsValue, JsValue) -> R<JsValue>>::new(move |el: JsValue, font: JsValue, change: JsValue| {
        fcall(&get(&h, "createFontPicker"), &JsValue::NULL, &[el, font, change], "createFontPicker")
    })
    .into_js_value();
    let keys = ["t", "traceTextWithFont", "smallStart", "fmtLen", "unitName", "FALLBACK_FONT", "TEXT_DEFAULTS"];
    let o = obj(&[("initial", initial), ("onOk", on_ok), ("fontPicker", picker)]);
    for k in keys {
        set(&o, k, g.v(k));
    }
    crate::txtw::text_open(o)
}

/// Neuer Text an der Stelle `at` (Welt-Pixel, linke untere Ecke)
#[wasm_bindgen]
pub fn text_tool_open(host: JsValue, at: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (x, y) = (jnum(&pget(&at, "x")?), jnum(&pget(&at, "y")?));
    let g2 = g.clone();
    let ok = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |p: JsValue, traced: JsValue| insert(&g2, &p, &traced, x, y, &JsValue::NULL)).into_js_value();
    show_dialog(&g, spread_with(&last(&g), &[]), ok)
}
/// Schrift für den nächsten neuen Text (Schriften testen)
#[wasm_bindgen]
pub fn text_next_font(host: JsValue, font: JsValue) {
    let g = G(host);
    set_last(spread_with(&last(&g), &[("font", font)]));
}
/// Vorhandenen Text bearbeiten (Doppelklick)
#[wasm_bindgen]
pub fn text_tool_edit(host: JsValue, shape: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let st = g.c("app", &[])?;
    let gid = pget(&shape, "groupId")?;
    let members: Array = if gid.is_truthy() {
        items(&pget(&st, "shapes")?)?.iter().filter(|s| get(s, "groupId") == gid).collect()
    } else {
        Array::of1(&shape)
    };
    let b = g.c("groupBounds", &[members.clone().into()])?;
    if members.iter().any(|m| get(&m, "textPath").is_truthy()) {
        g.c("openTextOnPathEdit", &[members.into()])?; // Text auf Pfad hat sein eigenes Fenster
        return Ok(());
    }
    let params = spread_with(&g.v("TEXT_DEFAULTS"), &[]);
    let td = pget(&shape, "textData")?;
    if !(td.is_null() || td.is_undefined()) {
        Object::assign(params.unchecked_ref::<Object>(), td.unchecked_ref::<Object>());
    }
    let (x0, y0) = if b.is_truthy() { (jnum(&get(&b, "minX")), jnum(&get(&b, "minY"))) } else { (0.0, 0.0) };
    let mode = pget(&shape, "millingMode")?;
    let g2 = g.clone();
    let ok = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |p: JsValue, traced: JsValue| {
        let ids = js_sys::Set::new(&JsValue::UNDEFINED);
        for m in members.iter() {
            ids.add(&get(&m, "id"));
        }
        let keep: Array = items(&pget(&st, "shapes")?)?.iter().filter(|s| !ids.has(&get(s, "id"))).collect();
        set(&st, "shapes", keep);
        insert(&g2, &p, &traced, x0, y0, &mode)
    })
    .into_js_value();
    show_dialog(&g, params, ok)
}
