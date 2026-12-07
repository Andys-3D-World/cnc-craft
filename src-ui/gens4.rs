//! GENERATOR-KLEBER IN RUST, TEIL 4 – vorher src/editor/{candyHolder,shadowBox,smallParts,letterTopper,slotOrnament,wordTiles}Gen.ts:
//! gespeicherte Werte lesen, Texte, Fenster öffnen (Schrift nachzeichnen mit Zwischenspeicher, Schriftauswahl) und „Aufs Bett“.
//! Die Fenster selbst sind ch.rs, sb.rs, sp.rs, lt.rs, slot.rs, wt.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{fixed, get, obj};
use crate::gens1::{ks, load_with, parse};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Promise, JSON};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

fn prefixed(g: &G, pre: &str) -> R<Vec<String>> {
    Ok(Array::from(&g.c("keysWithPrefix", &[pre.into()])?).iter().map(|k| jstr(&k)).collect())
}
/// `{...s, k: v, …}` für jede Form aus toShapes
fn tag_all(made: &Array, shapes: Array, kv: &[(&str, JsValue)]) {
    for s in shapes.iter() {
        made.push(&spread_with(&s, kv));
    }
}
fn nonzero(v: &JsValue) -> R<bool> {
    let n = len(v)?;
    Ok(n != 0.0 && !n.is_nan())
}
/// Ebenen wie in den Fenstern: `lineL` stärkste zuerst, Schnitt = erste, Linien = letzte; Gravur = erste Füll-Ebene
struct Lay {
    cut: JsValue,
    mark: JsValue,
    eng: JsValue,
}
fn lay_last(g: &G) -> R<Lay> {
    let l = g.line_layers(true)?;
    let n = l.length();
    let eng = items(&g.c("getLayers", &[])?)?.iter().find(|x| get(x, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED);
    Ok(Lay { cut: l.get(0), mark: if n > 0 { l.get(n - 1) } else { JsValue::UNDEFINED }, eng })
}
/// wie `lay_last`, aber Linien = schwächste nach eigener Sortierung (aufsteigend, erste)
fn lay_asc(g: &G) -> R<Lay> {
    let eng = items(&g.c("getLayers", &[])?)?.iter().find(|x| get(x, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED);
    Ok(Lay { cut: g.cut_layer()?, mark: g.line_layers(false)?.get(0), eng })
}
fn pxa(m: &JsValue, dx: f64, dy: f64, k: f64) -> R<JsValue> {
    map_area(m, |x, y| ((x + dx) * k, (y + dy) * k))
}
fn pxl(pts: &JsValue, dx: f64, dy: f64, k: f64) -> R<JsValue> {
    map_pts(pts, |x, y| ((x + dx) * k, (y + dy) * k))
}
/// Gravurlinien: `createPolyline(pts, l.closed, "on-line", {...mark, millingDepth: -0.3, isScore: true, groupId, source})`
fn score_lines(g: &G, made: &Array, lines: &JsValue, dx: f64, dy: f64, mark: &JsValue, gid: &JsValue, source: &JsValue) -> R<()> {
    let k = g.mm();
    for l in items(lines)?.iter() {
        let ex = extra(mark, &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid.clone()), ("source", source.clone())]);
        made.push(&g.poly(pxl(&pget(&l, "pts")?, dx, dy, k)?, get(&l, "closed"), "on-line", &ex)?);
    }
    Ok(())
}
/// Gravur als Fläche: `{...s, groupId, source, millingMode: "pocket", millingDepth: -0.5}`
fn engrave(g: &G, made: &Array, area: &JsValue, dx: f64, dy: f64, eng: &JsValue, gid: &JsValue, source: &JsValue) -> R<()> {
    let sh = g.to_shapes(pxa(area, dx, dy, g.mm())?, layer_of(eng))?;
    tag_all(made, sh, &[("groupId", gid.clone()), ("source", source.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into())]);
    Ok(())
}
fn cut(g: &G, made: &Array, area: &JsValue, dx: f64, dy: f64, l: &JsValue, gid: &JsValue, source: &JsValue) -> R<()> {
    let sh = g.to_shapes(pxa(area, dx, dy, g.mm())?, layer_of(l))?;
    tag_all(made, sh, &[("groupId", gid.clone()), ("source", source.clone())]);
    Ok(())
}
fn gid(g: &G, pre: &str) -> R<JsValue> {
    Ok(format!("{pre}-{}", g.new_id()?).into())
}

// ------------------------------------------------------------------ Schrift nachzeichnen (mit Zwischenspeicher)

/// `traceTextWithFont({text, font, heightMm: 10, bold, …, lineSpacing: 140})` als Anhänger-Text
async fn trace_plain(g: &G, text: JsValue, font: JsValue, bold: JsValue) -> R<JsValue> {
    let arg = obj(&[
        ("text", text),
        ("font", font),
        ("heightMm", 10.into()),
        ("bold", bold),
        ("italic", false.into()),
        ("align", "center".into()),
        ("lineSpacing", 140.into()),
        ("letterSpacing", 0.into()),
    ]);
    let r = JsFuture::from(Promise::resolve(&g.c("traceTextWithFont", &[arg])?)).await?;
    orn_text(&pget(&r, "traced")?)
}
type Cache = (Vec<String>, HashMap<String, String>);
thread_local! {
    static CACHE: RefCell<HashMap<&'static str, Cache>> = RefCell::new(HashMap::new());
}
fn cache_get(kind: &'static str, key: &str) -> Option<String> {
    CACHE.with(|c| c.borrow().get(kind).and_then(|(_, m)| m.get(key).cloned()))
}
/// merken; mehr als `limit` Einträge: den ältesten vergessen (wie die Map der alten Fenster)
fn cache_set(kind: &'static str, key: String, json: String, limit: Option<usize>) {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let (order, m) = c.entry(kind).or_default();
        if !m.contains_key(&key) {
            order.push(key.clone());
        }
        m.insert(key, json);
        if let Some(n) = limit {
            if m.len() > n {
                let old = order.remove(0);
                m.remove(&old);
            }
        }
    });
}
/// nachzeichnen mit Zwischenspeicher, Ergebnis als JSON an `cb` (bei Fehler leerer Text)
fn trace_cached(g: &G, kind: &'static str, key: String, limit: Option<usize>, text: JsValue, font: JsValue, bold: JsValue, cb: JsValue) {
    let g = g.clone();
    let fut = async move {
        if let Some(hit) = cache_get(kind, &key) {
            return JSON::parse(&hit);
        }
        let r = trace_plain(&g, text, font, bold).await?;
        cache_set(kind, key, stringify(&r)?, limit);
        Ok(r)
    };
    answer(fut, cb, EMPTY_TEXT);
}
/// Schriftwahl und Nachzeichnen für die Fenster (`trace(s, font, bold, cb)`)
fn font_host(g: &G, trace: JsValue) -> JsValue {
    obj(&[("trace", trace), ("fontPicker", g.v("createFontPicker"))])
}

// ===================================================================== Pralinen-Halter (candyHolderGen.ts)

const CH_KEY: &str = "cnc_craft_candy_holder";
fn ch_load(g: &G) -> R<JsValue> {
    let r = (|| -> R<JsValue> {
        let raw = g.c("loadSettings", &[CH_KEY.into()])?;
        let src = if raw.is_truthy() { JSON::parse(&jstr(&raw))? } else { Object::new().into() };
        let o = g.c("candySettings", &[src])?;
        if !raw.is_truthy() {
            set(&o, "text", g.t("ch.textDefault")?);
        }
        Ok(o)
    })();
    match r {
        Ok(o) => Ok(o),
        Err(_) => g.c("candySettings", &[Object::new().into()]),
    }
}
fn ch_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "ch.")?;
    for p in ["deco.theme", "orn.shape.", "orn.topper.", "orn.deco.", "orn.hang.", "orn.inner."] {
        k.extend(prefixed(g, p)?);
    }
    k.extend(ks(&[
        "orn.shape", "orn.points", "orn.topper", "orn.deco", "orn.size", "orn.hanger", "orn.holeD", "orn.line2", "orn.line2Ph", "orn.textSize", "box.t", "text.font", "text.bold",
        "dlg.cancel",
    ]));
    g.texts(&k, "candyHolder")
}
/// Teile in einer Reihe (bei Bedarf umbrechen), je eine Gruppe mit Namen – gibt zurück, ob es übers Bett hinausgeht
fn ch_place(g: &G, r: &JsValue) -> R<bool> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let ly = lay_last(g)?;
    let k = g.mm();
    let made = Array::new();
    let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
    for p in items(&pget(r, "parts")?)?.iter() {
        let pc = pget(&p, "cut")?;
        let (x0, y0, x1, y1) = bounds_js(&pc)?;
        let (w, h) = (x1 - x0, y1 - y0);
        if x > 10.0 && x + w > bw - 5.0 {
            x = 10.0;
            y += row_h + 8.0;
            row_h = 0.0;
        }
        let (dx, dy) = (x - x0, y - y0);
        let gi = gid(g, "candy")?;
        let kind = pget(&p, "kind")?;
        let i1 = || -> R<JsValue> { Ok((jnum(&pget(&p, "index")?) + 1.0).into()) };
        let src = if kind == JsValue::from("middle") {
            g.tw("ch.part.middle", &[("i", i1()?), ("n", pget(r, "middle")?)])?
        } else if kind == JsValue::from("sideBar") {
            g.tw("ch.part.sideBar", &[("i", i1()?)])?
        } else {
            g.t(&format!("ch.part.{}", jstr(&kind)))?
        };
        let source = slice(&src, 40);
        cut(g, &made, &pc, dx, dy, &ly.cut, &gi, &source)?;
        engrave(g, &made, &pget(&p, "engrave")?, dx, dy, &ly.eng, &gi, &source)?;
        score_lines(g, &made, &pget(&p, "lines")?, dx, dy, &ly.mark, &gi, &source)?;
        // Schnitte der Biegezonen: offene Linien auf der Schnitt-Ebene
        let slits = pget(&p, "slits")?;
        if slits.is_truthy() {
            for l in items(&slits)?.iter() {
                let ex = extra(&ly.cut, &[("groupId", gi.clone()), ("source", source.clone())]);
                made.push(&g.poly(pxl(&pget(&l, "pts")?, dx, dy, k)?, false.into(), "on-line", &ex)?);
            }
        }
        x += w + 8.0;
        row_h = Math::max(row_h, h);
    }
    g.commit(&made)?;
    Ok(y + row_h > bh)
}
/// `v.toFixed(n)` (wirft wie JS, wenn v keine Zahl ist)
fn to_fixed(v: &JsValue, n: u8) -> R<String> {
    if v.as_f64().is_none() {
        return Err(terr("toFixed is not a function"));
    }
    Ok(fixed(jnum(v), n))
}
fn ch_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(CH_KEY, &o)?;
    let over = ch_place(g, &r)?;
    let n: JsValue = len(&pget(&r, "parts")?)?.into();
    let flex = pget(&r, "flex")?;
    let msg = if flex.is_truthy() {
        g.tw("ch.flex.done", &[("n", n), ("l", to_fixed(&pget(&flex, "length")?, 0)?.into())])?
    } else {
        let mm = to_fixed(&pget(&r, "total")?, 1)?;
        let mm = mm.strip_suffix(".0").map(str::to_string).unwrap_or(mm);
        g.tw("ch.done", &[("n", n), ("mm", mm.into())])?
    };
    log(lg, msg)?;
    if over {
        log(lg, g.t("sb.bigger")?)?;
    }
    done(dn)
}
#[wasm_bindgen]
pub fn candy_holder_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let init = ch_load(&g)?;
    // die Schrift liest weiter das Fenster: Text nachzeichnen und die Schriftauswahl
    let gt = g.clone();
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue, JsValue)>::new(move |text, line2, font, bold, cb: JsValue| {
        let gt = gt.clone();
        answer(async move { trace_orn(&gt, &text, &line2, font, bold, 140.0).await }, cb, EMPTY_TEXT);
    })
    .into_js_value();
    let ctx = obj(&[("router", g.mill()?.into())]);
    let g2 = g.clone();
    crate::ch::open_candy_holder_dialog(&ch_texts(&g)?, &stringify(&init)?, &stringify(&ctx)?, font_host(&g, trace), func(move |j| ch_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Schattenbox (shadowBoxGen.ts)

const SB_KEY: &str = "cnc_craft_shadowbox";
fn sb_def() -> JsValue {
    defobj(&[
        ("text", "".into()),
        ("line2", "".into()),
        ("font", "Pacifico".into()),
        ("bold", false.into()),
        ("textPos", "front".into()),
        ("theme", "christmas".into()),
        ("shape", "bell".into()),
        ("h", 220.into()),
        ("layers", 3.into()),
        ("frame", 9.into()),
        ("scene", "village".into()),
        ("seed", 1.into()),
        ("sky", "engrave".into()),
        ("bow", true.into()),
        ("stand", true.into()),
        ("t", 3.into()),
        ("gap", 6.into()),
        ("cable", true.into()),
    ])
}
fn one_of(v: &JsValue, list: &[&str]) -> bool {
    list.iter().any(|x| *v == JsValue::from(*x))
}
fn sb_load(g: &G) -> JsValue {
    load_with(g, SB_KEY, sb_def, |s, o| {
        for k in ["text", "line2", "font"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 60));
            }
        }
        take_bool(s, o, "bold")?;
        let tp = pget(s, "textPos")?;
        if one_of(&tp, &["front", "back"]) {
            set(o, "textPos", tp);
        }
        take_nums(s, o, &["h", "layers", "frame", "seed", "t", "gap"], false)?;
        for k in ["bow", "stand", "cable"] {
            take_bool(s, o, k)?;
        }
        g.take_enum(s, o, "shape", "BOX_SHAPES")?;
        let sc = pget(s, "scene")?;
        if sc != JsValue::from("none") && g.incl("SCENE_KINDS", &sc) {
            set(o, "scene", sc);
        }
        let th = pget(s, "theme")?;
        if g.c("isTheme", &[th.clone()])?.is_truthy() {
            set(o, "theme", th);
        }
        let sky = pget(s, "sky")?;
        if one_of(&sky, &["engrave", "cut", "none"]) {
            set(o, "sky", sky);
        }
        Ok(())
    })
}
fn sb_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "sb.")?;
    k.extend(prefixed(g, "deco.theme")?);
    k.extend(prefixed(g, "orn.scene.")?);
    k.extend(ks(&["orn.dice", "orn.line2", "orn.dropped", "box.t", "text.font", "text.bold", "dlg.cancel"]));
    g.texts(&k, "shadowBox")
}
/// Teile in einer Reihe (bei Bedarf umbrechen), links unten mit 10 mm Rand – (Anzahl, übers Bett hinaus)
fn sb_place(g: &G, r: &JsValue) -> R<(usize, bool)> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let ly = lay_asc(g)?;
    let source = g.t("sb.title")?;
    let empty: JsValue = Array::new().into();
    let mut parts: Vec<(JsValue, JsValue, JsValue)> = vec![];
    for l in items(&pget(r, "layers")?)?.iter() {
        parts.push((l, empty.clone(), empty.clone()));
    }
    parts.push((pget(r, "back")?, pget(r, "backEngrave")?, pget(r, "backLines")?));
    let foot = pget(r, "foot")?;
    if nonzero(&foot)? {
        parts.push((foot, empty.clone(), empty.clone()));
    }
    let made = Array::new();
    let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
    for (pc, pe, pl) in &parts {
        let (x0, y0, x1, y1) = bounds_js(pc)?;
        let (w, h) = (x1 - x0, y1 - y0);
        if x > 10.0 && x + w > bw - 5.0 {
            x = 10.0;
            y += row_h + 8.0;
            row_h = 0.0;
        }
        let (dx, dy) = (x - x0, y - y0);
        let gi = gid(g, "sbox")?;
        cut(g, &made, pc, dx, dy, &ly.cut, &gi, &source)?;
        engrave(g, &made, pe, dx, dy, &ly.eng, &gi, &source)?;
        score_lines(g, &made, pl, dx, dy, &ly.mark, &gi, &source)?;
        x += w + 8.0;
        row_h = Math::max(row_h, h);
    }
    g.commit(&made)?;
    Ok((parts.len(), y + row_h > bh))
}
fn sb_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(SB_KEY, &o)?;
    let (n, over) = sb_place(g, &r)?;
    log(lg, g.tw("sb.done", &[("n", (n as f64).into())])?)?;
    if over {
        log(lg, g.t("sb.bigger")?)?;
    }
    done(dn)
}
#[wasm_bindgen]
pub fn shadow_box_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let gt = g.clone();
    // mehr Zeilenabstand, damit der Steg unter der ersten Zeile nicht an der zweiten klebt
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue, JsValue)>::new(move |text, line2, font, bold, cb: JsValue| {
        let gt = gt.clone();
        answer(async move { trace_orn(&gt, &text, &line2, font, bold, 185.0).await }, cb, EMPTY_TEXT);
    })
    .into_js_value();
    let g2 = g.clone();
    crate::sb::open_shadow_box_dialog(&sb_texts(&g)?, &stringify(&sb_load(&g))?, font_host(&g, trace), func(move |j| sb_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Etikett, Schlüsselanhänger, Fotorahmen (smallPartsGen.ts)

fn sp_texts(g: &G, kind: &str) -> R<String> {
    let mut k = prefixed(g, "part.")?;
    k.extend(ks(&["text.font", "dlg.cancel"]));
    g.texts(&k, kind)
}
fn sp_place(g: &G, r: &JsValue, eng: &JsValue, source: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let ly = lay_last(g)?;
    let parts = items(&pget(r, "parts")?)?;
    // Teile nebeneinander; passt die Reihe nicht aufs Bett (z. B. Bilderrahmen), in mehrere Reihen umbrechen
    let boxes = Array::new();
    for p in parts.iter() {
        let (x0, y0, x1, y1) = bounds_js(&pget(&p, "cut")?)?;
        boxes.push(&obj(&[("x0", x0.into()), ("y0", y0.into()), ("x1", x1.into()), ("y1", y1.into())]));
    }
    let spots = g.c("rowLayout", &[boxes.into(), bw.into(), bh.into()])?;
    let made = Array::new();
    for (i, p) in parts.iter().enumerate() {
        let pc = pget(&p, "cut")?;
        let (x0, y0, _, _) = bounds_js(&pc)?;
        let sp = at(&spots, i as u32)?;
        let (dx, dy) = (jnum(&pget(&sp, "x")?) - x0, jnum(&pget(&sp, "y")?) - y0);
        let gi = gid(g, "part")?;
        cut(g, &made, &pc, dx, dy, &ly.cut, &gi, source)?;
        let e = at(eng, i as u32)?;
        let has = !(e.is_null() || e.is_undefined());
        if has && nonzero(&pget(&e, "area")?)? {
            engrave(g, &made, &pget(&e, "area")?, dx, dy, &ly.eng, &gi, source)?;
        }
        let lines = if has { pget(&e, "lines")? } else { JsValue::UNDEFINED };
        if lines.is_truthy() {
            score_lines(g, &made, &lines, dx, dy, &ly.mark, &gi, source)?;
        }
    }
    g.commit(&made)
}
fn sp_insert(g: &G, kind: &str, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let v = JSON::parse(json)?;
    let saved = spread_with(&pget(&v, "v")?, &[]);
    if kind != "frame" {
        set(&saved, "text", pget(&v, "text")?);
        set(&saved, "font", pget(&v, "font")?);
    }
    let r = pget(&v, "r")?;
    g.save(&format!("cnc_craft_part_{kind}"), &saved)?;
    sp_place(g, &r, &pget(&v, "eng")?, &g.t(&format!("part.{kind}.title"))?)?;
    log(lg, g.tw("part.done", &[("n", len(&pget(&r, "parts")?)?.into())])?)?;
    done(dn)
}
/// Etikett usw.: leerer Text = leer, sonst nachzeichnen (Zwischenspeicher „Schrift|Text“, ohne Grenze, nie fett)
fn sp_trace(g: &G) -> JsValue {
    let gt = g.clone();
    Closure::<dyn Fn(JsValue, JsValue, JsValue)>::new(move |s: JsValue, font: JsValue, cb: JsValue| match mc(&s, "trim", &[]).map(|v| !v.is_truthy()) {
        Ok(true) => answer(async { Ok(obj(&[("area", Array::new().into()), ("lines", Array::new().into())])) }, cb, EMPTY_TEXT),
        Ok(false) => trace_cached(&gt, "sp", format!("{}|{}", jstr(&font), jstr(&s)), None, s, font, false.into(), cb),
        Err(_) => answer(async { Err(JsValue::NULL) }, cb, EMPTY_TEXT),
    })
    .into_js_value()
}
/// Etikett ("label"), Schlüsselanhänger ("keychain") oder Fotorahmen ("frame")
#[wasm_bindgen]
pub fn small_part_gen_open(kind: String, host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let saved = (|| -> R<JsValue> {
        let s = g.raw(&format!("cnc_craft_part_{kind}"))?;
        Ok(if s.is_truthy() { s } else { Object::new().into() })
    })()
    .unwrap_or_else(|_| Object::new().into());
    let trace = sp_trace(&g);
    let g2 = g.clone();
    let k2 = kind.clone();
    crate::sp::open_part_dialog(&sp_texts(&g, &kind)?, &kind, &stringify(&saved)?, font_host(&g, trace), func(move |j| sp_insert(&g2, &k2, &j, &lg, &dn)))
}

// ===================================================================== Buchstaben-Stecker (letterTopperGen.ts)

const LT_KEY: &str = "cnc_craft_lettertopper";
fn lt_def() -> JsValue {
    defobj(&[
        ("shape", "oval".into()),
        ("edge", "scallop".into()),
        ("w", 48.into()),
        ("h", 60.into()),
        ("ring", 4.into()),
        ("mount", "stick".into()),
        ("stickW", 5.into()),
        ("stickL", 60.into()),
        ("holeD", 4.into()),
        ("thicken", 0.into()),
        ("text", "ABC".into()),
        ("single", false.into()),
        ("font", "Pacifico".into()),
        ("bold", false.into()),
    ])
}
fn lt_load(g: &G) -> JsValue {
    load_with(g, LT_KEY, lt_def, |s, o| {
        take_nums(s, o, &["w", "h", "ring", "stickW", "stickL", "holeD", "thicken"], false)?;
        for k in ["text", "font"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 80));
            }
        }
        take_bool(s, o, "single")?;
        take_bool(s, o, "bold")?;
        g.take_enum(s, o, "shape", "TOPPER_SHAPES")?;
        g.take_enum(s, o, "edge", "TOPPER_EDGES")?;
        g.take_enum(s, o, "mount", "TOPPER_MOUNTS")
    })
}
fn lt_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "lt.")?;
    k.extend(ks(&["text.font", "text.bold", "dlg.cancel"]));
    g.texts(&k, "letterTopper")
}
/// Stecker in Reihen aufs Bett (links unten, 10 mm Rand), jeder eine Gruppe
fn lt_place(g: &G, list: &JsValue, chars: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, _) = g.bed()?;
    let ly = lay_asc(g)?;
    let made = Array::new();
    let gap = 5.0;
    let (mut x, mut y, mut row_h) = (10.0f64, 10.0f64, 0.0f64);
    for (i, r) in items(list)?.iter().enumerate() {
        let rc = pget(&r, "cut")?;
        let (x0, y0, x1, y1) = bounds_js(&rc)?;
        let (w, h) = (x1 - x0, y1 - y0);
        if x > 10.0 && x + w > bw - 10.0 {
            x = 10.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        let (dx, dy) = (x - x0, y - y0);
        let gi = gid(g, "topper")?;
        let source = mc(&at(chars, i as u32)?, "slice", &[0.into(), 40.into()])?;
        cut(g, &made, &rc, dx, dy, &ly.cut, &gi, &source)?;
        score_lines(g, &made, &pget(&r, "lines")?, dx, dy, &ly.mark, &gi, &source)?;
        x += w + gap;
        row_h = Math::max(row_h, h);
    }
    g.commit(&made)
}
fn lt_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let v = JSON::parse(json)?;
    let (o, list, chars) = (pget(&v, "o")?, pget(&v, "list")?, pget(&v, "chars")?);
    g.save(LT_KEY, &o)?;
    lt_place(g, &list, &chars)?;
    log(lg, g.tw("lt.done", &[("n", len(&list)?.into())])?)?;
    done(dn)
}
/// Nachzeichnen mit Zwischenspeicher (Schlüssel `JSON.stringify([s, font, bold])`, höchstens `limit` Einträge)
fn keyed_trace(g: &G, kind: &'static str, limit: usize) -> JsValue {
    let gt = g.clone();
    Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue)>::new(move |s: JsValue, font: JsValue, bold: JsValue, cb: JsValue| {
        let key = stringify(&Array::of3(&s, &font, &bold).into()).unwrap_or_default();
        trace_cached(&gt, kind, key, Some(limit), s, font, bold, cb);
    })
    .into_js_value()
}
#[wasm_bindgen]
pub fn letter_topper_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::lt::open_letter_topper_dialog(&lt_texts(&g)?, &stringify(&lt_load(&g))?, font_host(&g, keyed_trace(&g, "lt", 200)), func(move |j| lt_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== 3D-Steckanhänger (slotOrnamentGen.ts)

const SO_KEY: &str = "cnc_craft_slotornament";
fn so_def() -> JsValue {
    defobj(&[
        ("theme", "christmas".into()),
        ("shape", "snowflake".into()),
        ("size", 90.into()),
        ("points", 6.into()),
        ("t", 3.into()),
        ("clear", 0.1.into()),
        ("hanger", "hole".into()),
        ("holeD", 3.into()),
        ("deco", "stars".into()),
        ("border", true.into()),
    ])
}
fn so_load(g: &G) -> JsValue {
    load_with(g, SO_KEY, so_def, |s, o| {
        let th = pget(s, "theme")?;
        if g.c("isTheme", &[th.clone()])?.is_truthy() {
            set(o, "theme", th);
        }
        take_nums(s, o, &["size", "points", "t", "clear", "holeD"], false)?;
        take_bool(s, o, "border")?;
        g.take_enum(s, o, "shape", "SLOT_SHAPES")?;
        let hg = pget(s, "hanger")?;
        if one_of(&hg, &["hole", "ring"]) {
            set(o, "hanger", hg);
        }
        g.take_enum(s, o, "deco", "ORNAMENT_DECOS")
    })
}
fn so_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "so.title", "so.desc", "deco.theme", "orn.shape", "orn.points", "so.size", "box.t", "so.clear", "orn.hanger", "orn.holeD", "orn.deco", "orn.border", "so.info", "so.hint",
        "so.create", "dlg.cancel",
    ]);
    k.extend(g.keys_of("THEMES", "deco.theme."));
    k.extend(g.keys_of("SLOT_SHAPES", "orn.shape."));
    k.extend(ks(&["orn.hang.hole", "orn.hang.ring"]));
    k.extend(g.keys_of("ORNAMENT_DECOS", "orn.deco."));
    g.texts(&k, "slotOrnament")
}
/// Beide Teile nebeneinander in die Bettmitte; Schnitt stärkste, Zierlinie schwächste Linien-Ebene
fn so_place(g: &G, r: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let ly = lay_asc(g)?;
    let source = g.t("so.title")?;
    let made = Array::new();
    let (a, b) = (pget(r, "a")?, pget(r, "b")?);
    let (ax0, ay0, ax1, ay1) = bounds_js(&pget(&a, "cut")?)?;
    let (bx0, _, bx1, _) = bounds_js(&pget(&b, "cut")?)?;
    let gap = 6.0;
    let total = ax1 - ax0 + gap + (bx1 - bx0);
    let x0 = bw / 2.0 - total / 2.0;
    let put = |pc: &JsValue, dx: f64, dy: f64| -> R<()> {
        let gi = gid(g, "slotorn")?;
        cut(g, &made, &pget(pc, "cut")?, dx, dy, &ly.cut, &gi, &source)?;
        score_lines(g, &made, &pget(pc, "lines")?, dx, dy, &ly.mark, &gi, &source)
    };
    put(&a, x0 - ax0, bh / 2.0 - (ay0 + ay1) / 2.0)?;
    put(&b, x0 + (ax1 - ax0) + gap - bx0, bh / 2.0 - (ay0 + ay1) / 2.0)?;
    g.commit(&made)
}
fn so_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(SO_KEY, &o)?;
    so_place(g, &r)?;
    log(lg, g.t("so.done")?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn slot_ornament_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::slot::open_slot_ornament_dialog(&so_texts(&g)?, &stringify(&so_load(&g))?, func(move |j| so_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Wortplättchen (wordTilesGen.ts)

const WT_KEY: &str = "cnc_craft_wordtiles";
fn wt_def() -> JsValue {
    defobj(&[
        ("shape", "round".into()),
        ("d", 90.into()),
        ("frame", 4.into()),
        ("footer", 30.into()),
        ("holeD", 4.into()),
        ("words", "<3 Don\n<3 Riley\nElesha".into()),
        ("line1", "The Carrs".into()),
        ("line2", "2026".into()),
        ("tileFont", "Open Sans".into()),
        ("footFont", "Great Vibes".into()),
        ("points", "en".into()),
        ("separate", true.into()),
    ])
}
fn wt_load(g: &G) -> JsValue {
    load_with(g, WT_KEY, wt_def, |s, o| {
        take_nums(s, o, &["d", "frame", "footer", "holeD"], true)?;
        for k in ["words", "line1", "line2", "tileFont", "footFont"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 300));
            }
        }
        let sh = pget(s, "shape")?;
        if one_of(&sh, &["round", "rect"]) {
            set(o, "shape", sh);
        }
        let p = pget(s, "points")?;
        if one_of(&p, &["de", "en", "none"]) {
            set(o, "points", p);
        }
        take_bool(s, o, "separate")?;
        let seed = jnum(&pget(s, "seed")?);
        if seed.is_finite() && seed >= 0.0 {
            set(o, "seed", seed);
        }
        Ok(())
    })
}
fn wt_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "wt.")?;
    k.extend(ks(&["dlg.cancel"]));
    g.texts(&k, "wordTiles")
}
/// Aufs Bett (links unten, 10 mm Rand): Grundplatte, daneben Rahmen, daneben die Plättchen im Raster – gibt die Zahl der Plättchen
fn wt_place(g: &G, r: &JsValue, marks: &JsValue, foot: &JsValue, o: &JsValue) -> R<f64> {
    g.c("app", &[])?;
    let (bw, _) = g.bed()?;
    let ly = lay_asc(g)?;
    let k = g.mm();
    let made = Array::new();
    let source = g.t("wt.title")?;
    let eng = |tx: &JsValue, dx: f64, dy: f64, gi: &JsValue| -> R<()> {
        engrave(g, &made, &pget(tx, "area")?, dx, dy, &ly.eng, gi, &source)?;
        score_lines(g, &made, &pget(tx, "lines")?, dx, dy, &ly.mark, gi, &source)
    };
    let mark = |pts: &JsValue, dx: f64, dy: f64, gi: &JsValue| -> R<()> {
        let ex = extra(&ly.mark, &[("millingDepth", (-0.2).into()), ("isScore", true.into()), ("groupId", gi.clone()), ("source", source.clone())]);
        made.push(&g.poly(pxl(pts, dx, dy, k)?, true.into(), "on-line", &ex)?);
        Ok(())
    };
    let back = pget(r, "back")?;
    let (bx0, by0, bx1, by1) = bounds_js(&back)?;
    let (w, h) = (bx1 - bx0, by1 - by0);
    // Grundplatte
    let (bx, by) = (10.0 - bx0, 10.0 - by0);
    let g_back = gid(g, "wtiles")?;
    cut(g, &made, &back, bx, by, &ly.cut, &g_back, &source)?;
    let tiles = items(&pget(r, "tiles")?)?;
    let separate = pget(o, "separate")?.is_truthy();
    for (i, tl) in tiles.iter().enumerate() {
        mark(&g.c("tileOutline", &[tl])?, bx, by, &g_back)?; // Hilfslinie bzw. Plättchen-Rand
        if !separate {
            eng(&at(marks, i as u32)?, bx, by, &g_back)?;
        }
    }
    // Rahmen daneben (bzw. darüber, wenn das Bett zu schmal ist)
    let side = 10.0 + 2.0 * w + 10.0 <= bw;
    let fx = (if side { 20.0 + w } else { 10.0 }) - bx0;
    let fy = (if side { 10.0 } else { 20.0 + h }) - by0;
    let g_front = gid(g, "wtiles")?;
    cut(g, &made, &pget(r, "front")?, fx, fy, &ly.cut, &g_front, &source)?;
    eng(foot, fx, fy, &g_front)?;
    // Plättchen einzeln: im Raster neben/über den Platten, jedes eine Gruppe
    if separate && tiles.length() > 0 {
        let s = jnum(&pget(&tiles.get(0), "s")?);
        let gap = Math::max(2.0, s * 0.25);
        let mut x = if side { 30.0 + 2.0 * w } else { 20.0 + w };
        let mut y = 10.0;
        let x0 = x;
        for (i, tl) in tiles.iter().enumerate() {
            if x + s > bw - 5.0 && x > x0 {
                x = x0;
                y += s + gap;
            }
            let dx = x + s / 2.0 - jnum(&pget(&tl, "cx")?);
            let dy = y + s / 2.0 - jnum(&pget(&tl, "cy")?);
            let gi = gid(g, "wtile")?;
            let ex = extra(&ly.cut, &[("groupId", gi.clone()), ("source", source.clone())]);
            made.push(&g.poly(pxl(&g.c("tileOutline", &[tl.clone()])?, dx, dy, k)?, true.into(), "outside", &ex)?);
            eng(&at(marks, i as u32)?, dx, dy, &gi)?;
            x += s + gap;
        }
    }
    g.commit(&made)?;
    Ok(tiles.length() as f64)
}
fn wt_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let v = JSON::parse(json)?;
    let o = pget(&v, "o")?;
    g.save(WT_KEY, &o)?;
    let n = wt_place(g, &pget(&v, "r")?, &pget(&v, "tileMarks")?, &pget(&v, "foot")?, &o)?;
    let key = if pget(&o, "separate")?.is_truthy() { "wt.done" } else { "wt.doneEng" };
    log(lg, g.tw(key, &[("n", n.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn word_tiles_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::wt::open_word_tiles_dialog(&wt_texts(&g)?, &stringify(&wt_load(&g))?, font_host(&g, keyed_trace(&g, "wt", 300)), func(move |j| wt_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== für den Vergleichstest

#[wasm_bindgen]
pub fn gens4_load(which: &str, host: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    Ok(match which {
        "candyHolder" => ch_load(&g)?,
        "shadowBox" => sb_load(&g),
        "letterTopper" => lt_load(&g),
        "slotOrnament" => so_load(&g),
        _ => wt_load(&g),
    })
}
#[wasm_bindgen]
pub fn gens4_texts(which: &str, host: JsValue) -> Result<String, JsValue> {
    let g = G(host);
    match which {
        "candyHolder" => ch_texts(&g),
        "shadowBox" => sb_texts(&g),
        "letterTopper" => lt_texts(&g),
        "slotOrnament" => so_texts(&g),
        "wordTiles" => wt_texts(&g),
        k => sp_texts(&g, k),
    }
}
/// Nachzeichnen wie im Fenster: kind = "lt" / "wt" (Schlüssel aus Text, Schrift, fett) oder "sp" (Etikett usw.); Versprechen mit dem JSON
#[wasm_bindgen]
pub fn gens4_trace(kind: String, host: JsValue, s: JsValue, font: JsValue, bold: JsValue) -> Promise {
    let g = G(host);
    Promise::new(&mut |res, _| {
        let cb: JsValue = res.into();
        let (s, font, bold) = (s.clone(), font.clone(), bold.clone());
        match kind.as_str() {
            "lt" => drop(fcall(&keyed_trace(&g, "lt", 200), &JsValue::NULL, &[s, font, bold, cb], "trace")),
            "wt" => drop(fcall(&keyed_trace(&g, "wt", 300), &JsValue::NULL, &[s, font, bold, cb], "trace")),
            _ => drop(fcall(&sp_trace(&g), &JsValue::NULL, &[s, font, cb], "trace")),
        }
    })
}
#[wasm_bindgen]
pub fn gens4_insert(which: &str, host: JsValue, json: &str, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    match which {
        "candyHolder" => ch_insert(&g, json, &lg, &dn),
        "shadowBox" => sb_insert(&g, json, &lg, &dn),
        "letterTopper" => lt_insert(&g, json, &lg, &dn),
        "slotOrnament" => so_insert(&g, json, &lg, &dn),
        "wordTiles" => wt_insert(&g, json, &lg, &dn),
        k => sp_insert(&g, k, json, &lg, &dn),
    }
}
