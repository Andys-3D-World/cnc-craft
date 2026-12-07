//! GENERATOR-KLEBER IN RUST, TEIL 3 – vorher src/editor/{box,shapeBox,ornament,gear}Gen.ts:
//! gespeicherte Werte lesen, Texte, Fenster öffnen (mit den Rückrufen, die nur der Browser kann) und „Aufs Bett“.
//! Die Fenster selbst sind boxw.rs, fbx.rs, orn.rs, gear.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{fixed, get, obj};
use crate::gens1::{ks, parse, px_area};
use crate::gglue::*;
use js_sys::{Array, JsString, Math, Object, Promise};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

fn rnd_id() -> R<String> {
    let s: JsString = js_sys::Number::from(Math::random()).to_string_with_radix(36)?;
    Ok(String::from(s.slice(2, 10)))
}
fn prefixed(g: &G, pre: &str) -> R<Vec<String>> {
    Ok(Array::from(&g.c("keysWithPrefix", &[pre.into()])?).iter().map(|k| jstr(&k)).collect())
}
/// `{...s, k: v, …}` für jede Form aus toShapes
fn tag_all(made: &Array, shapes: Array, kv: &[(&str, JsValue)]) {
    for s in shapes.iter() {
        made.push(&spread_with(&s, kv));
    }
}
/// `s.slice(0, n)` wie JS (TypeError, wenn es keine Zeichenkette ist und kein slice hat)
fn sslice(v: &JsValue, n: u32) -> R<JsValue> {
    mc(v, "slice", &[0.into(), n.into()])
}

// ===================================================================== Box (boxGen.ts)

const BOX_KEY: &str = "cnc_craft_box";
fn box_def() -> JsValue {
    defobj(&[
        ("w", 100.into()),
        ("d", 80.into()),
        ("h", 50.into()),
        ("inner", false.into()),
        ("t", 3.into()),
        ("finger", 9.into()),
        ("lid", true.into()),
        ("kerf", 0.1.into()),
        ("type", "closed".into()),
        ("nx", 1.into()),
        ("ny", 2.into()),
        ("overhang", 5.into()),
        ("shelves", 2.into()),
        ("radius", 15.into()),
        ("sides", 6.into()),
        ("tool", 0.into()),
    ])
}
fn box_load(g: &G) -> JsValue {
    crate::gens1::load_with(g, BOX_KEY, box_def, |s, o| {
        take_nums(s, o, &["w", "d", "h", "t", "finger", "kerf", "nx", "ny", "overhang", "shelves", "radius", "sides", "tool"], false)?;
        take_bool(s, o, "inner")?;
        take_bool(s, o, "lid")?;
        let ty = pget(s, "type")?;
        let v = if g.incl("BOX_TYPES", &ty) {
            ty
        } else if get(o, "lid").is_truthy() {
            "closed".into()
        } else {
            "open".into()
        };
        set(o, "type", v);
        Ok(())
    })
}
fn box_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "box.")?;
    k.extend(ks(&["fbx.err.toolThick", "dlg.cancel"]));
    g.texts(&k, "boxgen")
}
/// Platten aufs Bett legen: Platte + ihre Ausschnitte als Gruppe – sie bewegen sich zusammen
fn panels_to_bed(g: &G, ps: &JsValue, source: &JsValue) -> R<()> {
    let (bw, _) = g.bed()?;
    let list = items(ps)?;
    let mut mw = f64::NEG_INFINITY;
    for p in list.iter() {
        mw = Math::max(mw, jnum(&pget(&p, "w")?));
    }
    let pos = rows_layout(ps, 5.0, Math::max(bw - 20.0, mw))?;
    g.c("app", &[])?;
    let k = g.mm();
    let made = Array::new();
    for (i, p) in list.iter().enumerate() {
        let (bx, by) = pos[i];
        let to_w = |pts: &JsValue| -> R<JsValue> {
            let out = Array::new();
            for q in items(pts)?.iter() {
                out.push(&pt((10.0 + bx + jnum(&get(&q, "x"))) * k, (10.0 + by + jnum(&get(&q, "y"))) * k));
            }
            Ok(out.into())
        };
        let (holes, lines) = (pget(&p, "holes")?, pget(&p, "lines")?);
        let n_of = |v: &JsValue| -> R<JsValue> { if v.is_null() || v.is_undefined() { Ok(JsValue::UNDEFINED) } else { pget(v, "length") } };
        let grouped = n_of(&holes)?.is_truthy() || n_of(&lines)?.is_truthy();
        let ex = if grouped {
            defobj(&[("source", source.clone()), ("groupId", format!("box-{}", rnd_id()?).into())])
        } else {
            defobj(&[("source", source.clone())])
        };
        made.push(&g.poly(to_w(&pget(&p, "pts")?)?, true.into(), "outside", &ex)?);
        if holes.is_truthy() {
            for h in items(&holes)?.iter() {
                made.push(&g.poly(to_w(&h)?, true.into(), "inside", &ex)?);
            }
        }
        if lines.is_truthy() {
            for l in items(&lines)?.iter() {
                made.push(&g.poly(to_w(&l)?, false.into(), "on-line", &ex)?);
            }
        }
    }
    g.commit(&made)
}
fn box_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, ps) = parse(json)?;
    let n = len(&ps)?;
    if n == 0.0 || n.is_nan() {
        return Ok(());
    }
    g.save(BOX_KEY, &o)?;
    panels_to_bed(g, &ps, &g.t("box.title")?)?;
    log(lg, g.tw("box.done", &[("n", n.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn box_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::boxw::open_box_dialog(&box_texts(&g)?, &stringify(&box_load(&g))?, view_mode(), view_host(&g), func(move |j| box_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Formbox (shapeBoxGen.ts)

const SB_KEY: &str = "cnc_craft_shape_box";
fn sbx_def() -> JsValue {
    defobj(&[
        ("kind", "heart".into()),
        ("w", 120.into()),
        ("d", 100.into()),
        ("keep", true.into()),
        ("h", 60.into()),
        ("t", 3.into()),
        ("kerf", 0.1.into()),
        ("finger", 10.into()),
        ("rim", 3.into()),
        ("bend", 9.into()),
        ("tool", 0.into()),
        ("wall", "flex".into()),
        ("lid", true.into()),
        ("points", 5.into()),
        ("text", "A".into()),
        ("font", "Open Sans".into()),
        ("bold", true.into()),
        ("custom", Array::new().into()),
    ])
}
fn sbx_load(g: &G) -> R<JsValue> {
    let raw = g.raw(SB_KEY).unwrap_or_else(|_| Object::new().into());
    let o = spread_with(&sbx_def(), &[]);
    if g.mill()? {
        set(&o, "wall", "segments");
    }
    let md = g.c("matchDefaults", &[sbx_def(), raw])?;
    Object::assign(o.unchecked_ref::<Object>(), md.unchecked_ref::<Object>());
    if !g.incl("SHAPE_KINDS", &get(&o, "kind")) {
        set(&o, "kind", "heart");
    }
    if !g.incl("WALL_KINDS", &get(&o, "wall")) {
        set(&o, "wall", "flex");
    }
    let d = sbx_def();
    for k in ["w", "d", "h", "t", "finger", "rim", "bend"] {
        if !(jnum(&get(&o, k)) > 0.0) {
            set(&o, k, get(&d, k));
        }
    }
    for k in ["kerf", "tool"] {
        if !(jnum(&get(&o, k)) >= 0.0) {
            set(&o, k, get(&d, k));
        }
    }
    set(&o, "text", sslice(&get(&o, "text"), 2)?);
    Ok(o)
}
/// Geschlossene Konturen der Auswahl als Fläche (gerade/ungerade), in mm
pub(crate) fn selection_area(g: &G) -> R<JsValue> {
    let k = g.mm();
    let mut rings = vec![];
    for s in items(&g.c("selectedShapes", &[])?)?.iter() {
        for p in items(&g.c("shapeToPaths", &[s])?)?.iter() {
            if !pget(&p, "closed")?.is_truthy() || len(&pget(&p, "pts")?)? < 3.0 {
                continue;
            }
            let mut r: Vec<[f64; 2]> = vec![];
            for q in items(&pget(&p, "pts")?)?.iter() {
                r.push([jnum(&pget(&q, "x")?) / k, jnum(&pget(&q, "y")?) / k]);
            }
            r.push(r[0]);
            rings.push(vec![r]);
        }
    }
    if rings.is_empty() {
        return Ok(Array::new().into());
    }
    Ok(xor_all(rings).map(|m| multi_js(&m)).unwrap_or_else(|_| Array::new().into()))
}
/// Buchstabe/Ziffer als Fläche (Einzellinien-Schrift hat keine)
async fn letter_area(g: G, text: JsValue, font: JsValue, bold: JsValue) -> R<JsValue> {
    let arg = obj(&[
        ("text", text),
        ("font", font),
        ("heightMm", 100.into()),
        ("bold", bold),
        ("italic", false.into()),
        ("align", "center".into()),
        ("lineSpacing", 140.into()),
        ("letterSpacing", 0.into()),
    ]);
    let r = JsFuture::from(Promise::resolve(&g.c("traceTextWithFont", &[arg])?)).await?;
    let tr = pget(&r, "traced")?;
    let closed = pget(&tr, "closed")?;
    if !(closed.is_null() || closed.is_undefined())
        && mc(&closed, "some", &[Closure::<dyn FnMut(JsValue) -> bool>::new(|c: JsValue| !c.is_truthy()).into_js_value()])?.is_truthy()
    {
        return Ok(Array::new().into());
    }
    let mut rings = vec![];
    for l in items(&pget(&tr, "loops")?)?.iter() {
        if !(len(&l)? >= 3.0) {
            continue;
        }
        let mut r: Vec<[f64; 2]> = vec![];
        for p in items(&l)?.iter() {
            r.push([jnum(&get(&p, "x")), jnum(&get(&p, "y"))]);
        }
        r.push(r[0]);
        rings.push(vec![r]);
    }
    if rings.is_empty() {
        return Ok(Array::new().into());
    }
    Ok(multi_js(&xor_all(rings)?))
}
fn sbx_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "fbx.")?;
    k.extend(prefixed(g, "orn.shape.")?);
    k.extend(prefixed(g, "box.p.")?);
    k.extend(prefixed(g, "box.view.")?);
    k.extend(ks(&["box.t", "box.tool", "box.kerf", "box.create", "text.bold", "dlg.cancel"]));
    g.texts(&k, "shapeBox")
}
fn sbx_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(SB_KEY, &o)?;
    let ps = pget(&r, "panels")?;
    panels_to_bed(g, &ps, &g.t("fbx.title")?)?;
    log(lg, g.tw("box.done", &[("n", len(&ps)?.into())])?)?;
    done(dn)
}
/// eigene Form aus der Auswahl: `packArea(sizedArea(fromSel, 100))`, sonst `[]`
fn take_of(g: &G) -> R<JsValue> {
    let from = selection_area(g)?;
    if len(&from)? > 0.0 {
        let sized = g.c("sizedArea", &[from, 100.into()])?;
        g.c("packArea", &[sized])
    } else {
        Ok(Array::new().into())
    }
}
#[wasm_bindgen]
pub fn shape_box_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let take = take_of(&g)?;
    let (bw, bh) = g.bed()?;
    // die Schrift und die 3D-Ansicht bleiben beim Fenster
    let gt = g.clone();
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue)>::new(move |text, font, bold, cb: JsValue| {
        answer(letter_area(gt.clone(), text, font, bold), cb, "[]");
    })
    .into_js_value();
    let whost = view_host(&g);
    set(&whost, "trace", trace);
    set(&whost, "fontPicker", g.v("createFontPicker"));
    let ctx = defobj(&[("bedW", bw.into()), ("bedH", bh.into()), ("take", take)]);
    let g2 = g.clone();
    crate::fbx::open_shape_box_dialog(&sbx_texts(&g)?, &stringify(&sbx_load(&g)?)?, &stringify(&ctx)?, view_mode(), whost, func(move |j| sbx_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Deko-Anhänger (ornamentGen.ts)

const ORN_KEY: &str = "cnc_craft_ornament";
fn orn_def() -> JsValue {
    defobj(&[
        ("theme", "christmas".into()),
        ("shape", "ball".into()),
        ("size", 80.into()),
        ("points", 5.into()),
        ("hanger", "hole".into()),
        ("holeD", 4.into()),
        ("inner", "engrave".into()),
        ("textSize", 100.into()),
        ("border", false.into()),
        ("deco", "none".into()),
        ("vertical", false.into()),
        ("layers", 1.into()),
        ("scene", "trees".into()),
        ("seed", 1.into()),
        ("topper", "none".into()),
        ("text", "Andreas".into()),
        ("line2", "".into()),
        ("font", "Pacifico".into()),
        ("bold", false.into()),
    ])
}
fn orn_load(g: &G) -> JsValue {
    crate::gens1::load_with(g, ORN_KEY, orn_def, |s, o| {
        take_nums(s, o, &["size", "points", "holeD", "textSize"], true)?;
        for k in ["text", "line2", "font"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 60));
            }
        }
        for k in ["bold", "border", "vertical"] {
            take_bool(s, o, k)?;
        }
        let l = pget(s, "layers")?;
        if l == JsValue::from(2) || l == JsValue::from(3) {
            set(o, "layers", l);
        }
        g.take_enum(s, o, "topper", "ORNAMENT_TOPPERS")?;
        g.take_enum(s, o, "scene", "SCENE_KINDS")?;
        let th = pget(s, "theme")?;
        if g.c("isTheme", &[th.clone()])?.is_truthy() {
            set(o, "theme", th);
        }
        let seed = jnum(&pget(s, "seed")?);
        if seed.is_finite() && seed > 0.0 {
            set(o, "seed", seed);
        }
        let sh = pget(s, "shape")?;
        if g.incl("ORNAMENT_SHAPES", &sh) || sh == JsValue::from("custom") {
            set(o, "shape", sh);
        }
        let c = pget(s, "custom")?;
        if Array::is_array(&c) {
            set(o, "custom", c);
        }
        let hg = pget(s, "hanger")?;
        if ["hole", "ring", "none"].iter().any(|x| hg == JsValue::from(*x)) {
            set(o, "hanger", hg);
        }
        let inn = pget(s, "inner")?;
        if ["engrave", "cut", "band", "score", "layer"].iter().any(|x| inn == JsValue::from(*x)) {
            set(o, "inner", inn);
        }
        g.take_enum(s, o, "deco", "ORNAMENT_DECOS")
    })
}
fn orn_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "orn.")?;
    k.extend(prefixed(g, "deco.theme")?);
    k.extend(ks(&["fbx.take", "fbx.customSet", "fbx.customNone", "text.font", "text.bold", "dlg.cancel"]));
    g.texts(&k, "ornament")
}
/// Anhänger als Gruppe in die Bettmitte; „Eigenes Teil“: der Name als zweite Gruppe 8 mm darüber;
/// zwei Schichten: die Grundplatte als eigene Gruppe rechts neben dem Rahmen
fn orn_place(g: &G, r: &JsValue, name: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let (cut, top) = (pget(r, "cut")?, pget(r, "top")?);
    let u = crate::nameconnect::union(&[multi_of(&cut)?, multi_of(&top)?]).map_err(|e| JsValue::from(js_sys::Error::new(&e)))?;
    let (x0, y0, x1, y1) = bounds_js(&multi_js(&u))?;
    let lift = if len(&top)? != 0.0 && !len(&top)?.is_nan() { (y1 - y0 + 8.0) / 2.0 } else { 0.0 };
    let dx = bw / 2.0 - (x0 + x1) / 2.0;
    let dy = bh / 2.0 - (y0 + y1) / 2.0 - lift;
    let k = g.mm();
    let layers = items(&g.c("getLayers", &[])?)?;
    let cut_l = g.cut_layer()?;
    let eng_l = layers.iter().find(|l| get(l, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED);
    let mark = g.line_layers(false)?.get(0);
    let source = slice(name, 40);
    let gid: JsValue = format!("ornament-{}", g.new_id()?).into();
    let top_id: JsValue = format!("ornament-{}", g.new_id()?).into();
    let made = Array::new();
    let px = |m: &JsValue, up: f64| map_area(m, |x, y| ((x + dx) * k, (y + dy + up) * k));
    tag_all(&made, g.to_shapes(px(&cut, 0.0)?, layer_of(&cut_l))?, &[("groupId", gid.clone()), ("source", source.clone())]);
    tag_all(
        &made,
        g.to_shapes(px(&pget(r, "engrave")?, 0.0)?, layer_of(&eng_l))?,
        &[("groupId", gid.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into()), ("source", source.clone())],
    );
    tag_all(&made, g.to_shapes(px(&top, 2.0 * lift)?, layer_of(&cut_l))?, &[("groupId", top_id), ("source", source.clone())]);
    let score = |gid: &JsValue| extra(&mark, &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid.clone()), ("source", source.clone())]);
    for l in items(&pget(r, "lines")?)?.iter() {
        let pts = map_pts(&pget(&l, "pts")?, |x, y| ((x + dx) * k, (y + dy) * k))?;
        made.push(&g.poly(pts, get(&l, "closed"), "on-line", &score(&gid))?);
    }
    let back = pget(r, "back")?;
    if len(&back)? != 0.0 && !len(&back)?.is_nan() {
        // Grundplatte rechts daneben (8 mm Abstand); das Ganze bleibt mittig
        let (bx0, _, bx1, _) = bounds_js(&back)?;
        let sx = bx1 - bx0 + 8.0;
        let back_id: JsValue = format!("ornament-{}", g.new_id()?).into();
        for s in made.iter() {
            g.c("translateShape", &[s, (-sx / 2.0 * k).into(), 0.into()])?;
        }
        let bx = |m: &JsValue| map_area(m, |x, y| ((x + dx + sx / 2.0) * k, (y + dy) * k));
        tag_all(&made, g.to_shapes(bx(&back)?, layer_of(&cut_l))?, &[("groupId", back_id.clone()), ("source", source.clone())]);
        tag_all(
            &made,
            g.to_shapes(bx(&pget(r, "backEngrave")?)?, layer_of(&eng_l))?,
            &[("groupId", back_id.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into()), ("source", source.clone())],
        );
        for l in items(&pget(r, "backLines")?)?.iter() {
            let pts = map_pts(&pget(&l, "pts")?, |x, y| ((x + dx + sx / 2.0) * k, (y + dy) * k))?;
            made.push(&g.poly(pts, get(&l, "closed"), "on-line", &score(&back_id))?);
        }
    }
    g.commit(&made)
}
fn orn_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(ORN_KEY, &o)?;
    let tn = mc(&pget(&o, "text")?, "trim", &[])?;
    let name = if tn.is_truthy() { tn } else { g.t("orn.title")? };
    orn_place(g, &r, &name)?;
    let nz = |k: &str| -> R<bool> {
        let n = len(&pget(&r, k)?)?;
        Ok(n != 0.0 && !n.is_nan())
    };
    let key = if nz("back")? {
        "orn.doneTwo"
    } else if nz("top")? {
        "orn.doneLayer"
    } else {
        "orn.done"
    };
    let tf = |k: &str| -> R<JsValue> {
        let v = pget(&r, k)?;
        if v.as_f64().is_none() {
            return Err(terr("toFixed is not a function"));
        }
        Ok(fixed(jnum(&v), 1).into())
    };
    log(lg, g.tw(key, &[("w", tf("w")?), ("h", tf("h")?)])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn ornament_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    // Eigene Form: gewählte Kontur beim Öffnen (beim Bearbeiten ist die Auswahl leer – dann gilt die gespeicherte)
    let take = take_of(&g)?;
    // die Schrift liest weiter das Fenster: Namen nachzeichnen und die Schriftauswahl
    let gt = g.clone();
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue, JsValue, JsValue)>::new(move |text, line2, font, bold, layers: JsValue, cb: JsValue| {
        let gt = gt.clone();
        let sp = if layers != JsValue::from(1) { 185.0 } else { 140.0 };
        answer(async move { trace_orn(&gt, &text, &line2, font, bold, sp).await }, cb, EMPTY_TEXT);
    })
    .into_js_value();
    let whost = obj(&[("trace", trace), ("fontPicker", g.v("createFontPicker"))]);
    let g2 = g.clone();
    crate::orn::open_ornament_dialog(&orn_texts(&g)?, &stringify(&orn_load(&g))?, &stringify(&obj(&[("take", take)]))?, whost, func(move |j| orn_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Zahnrad (gearGen.ts)

const GEAR_KEY: &str = "cnc_craft_gear";
fn gear_def() -> JsValue {
    defobj(&[
        ("kind", "spur".into()),
        ("teeth", 20.into()),
        ("module", 2.into()),
        ("pressureAngle", 20.into()),
        ("backlash", 0.1.into()),
        ("shift", 0.into()),
        ("bore", "round".into()),
        ("boreD", 8.into()),
        ("keyAuto", true.into()),
        ("keyW", 3.into()),
        ("keyDepth", 1.4.into()),
        ("flat", 4.5.into()),
        ("holes", 0.into()),
        ("pair", false.into()),
        ("teeth2", 40.into()),
        ("rackBack", 6.into()),
        ("belt", "gt2".into()),
        ("flanges", false.into()),
        ("chain", "08B".into()),
    ])
}
fn gear_load(g: &G) -> JsValue {
    crate::gens1::load_with(g, GEAR_KEY, gear_def, |s, o| {
        for k in ["teeth", "module", "pressureAngle", "backlash", "shift", "boreD", "keyW", "keyDepth", "flat", "holes", "teeth2", "rackBack"] {
            let v = jnum(&pget(s, k)?);
            if v.is_finite() {
                set(o, k, v);
            }
        }
        for k in ["keyAuto", "pair", "flanges"] {
            take_bool(s, o, k)?;
        }
        g.take_enum(s, o, "bore", "BORE_KINDS")?;
        let kind = pget(s, "kind")?;
        if ["spur", "rack", "pulley", "sprocket"].iter().any(|x| kind == JsValue::from(*x)) {
            set(o, "kind", kind);
        }
        g.take_enum(s, o, "belt", "BELT_PROFILES")?;
        let ch = pget(s, "chain")?;
        if items(&g.v("CHAINS"))?.iter().any(|c| get(&c, "id") == ch) {
            set(o, "chain", ch);
        }
        Ok(())
    })
}
/// `String(Number(v.toFixed(n)))` (wirft wie JS, wenn v keine Zahl ist)
fn gf(v: &JsValue, n: u8) -> R<JsValue> {
    if v.as_f64().is_none() {
        return Err(terr(&format!("Cannot read properties of {} (reading 'toFixed')", jstr(v))));
    }
    Ok(fnum(jnum(v), n).into())
}
/// Teilenamen eines Laufs (die Hinweise rechnet und zeigt das Fenster selbst – hier nur, was „Aufs Bett“ braucht)
fn gear_labels(g: &G, o: &JsValue, fx: &JsValue) -> R<Vec<String>> {
    let key_auto = pget(o, "bore")? == JsValue::from("key") && pget(o, "keyAuto")?.is_truthy();
    let din = if key_auto { g.c("keyFor", &[pget(o, "boreD")?])? } else { JsValue::NULL };
    let key_info = || -> R<()> {
        let key = pget(fx, "key")?;
        if key.is_truthy() {
            g.tw("gear.keyInfo", &[("b", gf(&pget(&key, "b")?, 2)?), ("t2", gf(&pget(&key, "t2")?, 2)?)])?;
            if din.is_truthy() {
                g.tw("gear.keyNote", &[("h", gf(&pget(&din, "h")?, 2)?)])?;
            }
        }
        Ok(())
    };
    let wheel_notes = || -> R<()> {
        key_info()?;
        if pget(fx, "boreTooClose")?.is_truthy() {
            g.t("gear.warnBore")?;
        }
        if pget(fx, "holesMissing")?.is_truthy() {
            g.t("gear.warnHoles")?;
        }
        Ok(())
    };
    let module = pget(o, "module")?;
    let mut labels = vec![];
    let spur = pget(fx, "spur")?;
    if spur.is_truthy() {
        let dims = pget(&spur, "dims")?;
        let g1 = at(&dims, 0)?;
        g.tw("gear.info", &[("d", gf(&pget(&g1, "d")?, 2)?), ("da", gf(&pget(&g1, "da")?, 2)?), ("df", gf(&pget(&g1, "df")?, 2)?), ("p", gf(&pget(&g1, "p")?, 2)?)])?;
        let g2 = at(&dims, 1)?;
        if g2.is_truthy() {
            let i = jnum(&pget(&g2, "z")?) / jnum(&pget(&g1, "z")?);
            g.tw("gear.info2", &[("z", pget(&g2, "z")?), ("d", gf(&pget(&g2, "d")?, 2)?), ("a", gf(&pget(&spur, "centerDist")?, 2)?), ("i", gf(&i.into(), 3)?)])?;
        }
        key_info()?;
        let ux = Math::max(0.0, jnum(&pget(&spur, "undercutX")?));
        for w in items(&pget(&spur, "warnings")?)?.iter() {
            g.c("t", &[w, obj(&[("x", gf(&ux.into(), 2)?)])])?;
        }
        for d in items(&dims)?.iter() {
            labels.push(format!("z{} m{}", jstr(&pget(&d, "z")?), jstr(&gf(&pget(&d, "m")?, 2)?)));
        }
    } else {
        if key_auto && !din.is_truthy() {
            g.t("gear.warnNoDin")?;
        }
        let (rack, pulley, sprocket) = (pget(fx, "rack")?, pget(fx, "pulley")?, pget(fx, "sprocket")?);
        if rack.is_truthy() {
            let p = std::f64::consts::PI * jnum(&module);
            g.tw("gear.rackInfo", &[("l", gf(&pget(&rack, "length")?, 1)?), ("h", gf(&pget(&rack, "height")?, 1)?), ("p", gf(&p.into(), 2)?)])?;
            labels.push(format!("rack m{}", jstr(&gf(&module, 2)?)));
            let pin = pget(&rack, "pinion")?;
            if pin.is_truthy() {
                labels.push(format!("z{} m{}", jstr(&pget(&pin, "z")?), jstr(&gf(&module, 2)?)));
                let d = jnum(&module) * jnum(&pget(&pin, "z")?);
                g.tw("gear.pinionInfo", &[("z", pget(&pin, "z")?), ("d", gf(&d.into(), 2)?), ("h", gf(&pget(&pin, "h")?, 2)?)])?;
                wheel_notes()?;
                if jnum(&pget(&pin, "z")?) < 17.0 {
                    g.t("gear.warnUndercutPinion")?;
                }
            }
        } else if pulley.is_truthy() {
            let belt = pget(o, "belt")?;
            labels.push(format!("{} z{}", jstr(&g.t(&format!("gear.belt.{}", jstr(&belt)))?), jstr(&pget(&pulley, "z")?)));
            let pitch = pget(&pget(&g.v("BELTS"), &jstr(&belt))?, "pitch")?;
            g.tw("gear.pulleyInfo", &[("od", gf(&pget(&pulley, "od")?, 2)?), ("d", gf(&pget(&pulley, "d")?, 2)?), ("p", gf(&pitch, 2)?)])?;
            if pget(o, "flanges")?.is_truthy() {
                let fl = jstr(&g.t("gear.flange")?);
                labels.push(fl.clone());
                labels.push(fl);
                let od = jnum(&pget(&pulley, "od")?) + 4.0;
                g.tw("gear.flangeInfo", &[("d", gf(&od.into(), 2)?)])?;
            }
            wheel_notes()?;
            g.t("gear.pulleyNote")?;
        } else if sprocket.is_truthy() {
            let chains = items(&g.v("CHAINS"))?;
            let want = pget(o, "chain")?;
            let ch = chains.iter().find(|c| get(c, "id") == want).unwrap_or_else(|| chains.get(0));
            labels.push(format!("{} z{}", jstr(&pget(&ch, "id")?), jstr(&pget(&sprocket, "z")?)));
            g.tw(
                "gear.sprocketInfo",
                &[("d", gf(&pget(&sprocket, "D")?, 2)?), ("da", gf(&pget(&sprocket, "da")?, 2)?), ("df", gf(&pget(&sprocket, "df")?, 2)?), ("p", gf(&pget(&ch, "p")?, 3)?), ("d1", gf(&pget(&ch, "d1")?, 2)?)],
            )?;
            wheel_notes()?;
        }
    }
    Ok(labels)
}
/// `bbox(m)` des Zahnrad-Fensters (über `poly[0]`, wirft bei leerem Polygon wie JS)
fn gbox(m: &JsValue) -> R<(f64, f64, f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for poly in items(m)?.iter() {
        for q in items(&at(&poly, 0)?)?.iter() {
            let (x, y) = pxy(&q)?;
            x0 = Math::min(x0, x + 0.0);
            x1 = Math::max(x1, x + 0.0);
            y0 = Math::min(y0, y + 0.0);
            y1 = Math::max(y1, y + 0.0);
        }
    }
    Ok((x0, y0, x1, y1))
}
/// Teile nebeneinander (5 mm Abstand) in die Bettmitte, je Teil eine Gruppe
fn gear_place(g: &G, parts: &[(JsValue, String)]) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let gap = 5.0;
    let mut bs = vec![];
    for (a, _) in parts {
        bs.push(gbox(a)?);
    }
    let total = bs.iter().fold(0.0, |s, b| s + (b.2 - b.0)) + gap * (parts.len() as f64 - 1.0);
    let cut_l = g.cut_layer()?;
    let mut x = bw / 2.0 - total / 2.0;
    let k = g.mm();
    let made = Array::new();
    for (i, (area, label)) in parts.iter().enumerate() {
        let b = bs[i];
        let dx = x - b.0;
        let dy = bh / 2.0 - (b.1 + b.3) / 2.0;
        x += b.2 - b.0 + gap;
        let px = px_area(area, 0.0, dx, dy, k)?;
        let gid: JsValue = format!("gear-{}", g.new_id()?).into();
        let source = slice(&label.into(), 40);
        tag_all(&made, g.to_shapes(px, layer_of(&cut_l))?, &[("groupId", gid), ("source", source)]);
    }
    g.commit(&made)
}
fn gear_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, fx) = parse(json)?;
    let labels = gear_labels(g, &o, &fx)?;
    let mut parts = vec![];
    for (i, p) in items(&pget(&fx, "parts")?)?.iter().enumerate() {
        parts.push((pget(&p, "area")?, labels.get(i).cloned().unwrap_or_default()));
    }
    let n0 = match parts.first() {
        Some((a, _)) => len(a)?,
        None => 0.0,
    };
    if n0 == 0.0 || n0.is_nan() {
        return Ok(());
    }
    g.save(GEAR_KEY, &o)?;
    gear_place(g, &parts)?;
    let what = g.t(&format!("gear.kind.{}", jstr(&pget(&o, "kind")?)))?;
    log(lg, g.tw("gear.placed", &[("n", (parts.len() as f64).into()), ("what", what)])?)?;
    done(dn)
}
fn gear_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "gear.")?;
    k.extend(ks(&["dlg.cancel"]));
    g.texts(&k, "gear")
}
#[wasm_bindgen]
pub fn gear_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let mill = g.mill()?;
    let tool = g.tool(mill)?;
    let ctx = defobj(&[("mill", mill.into()), ("tool", if tool.is_truthy() { get(&tool, "diameter") } else { JsValue::NULL })]);
    let g2 = g.clone();
    crate::gear::open_gear_dialog(&gear_texts(&g)?, &stringify(&gear_load(&g))?, &stringify(&ctx)?, func(move |j| gear_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== für den Vergleichstest

#[wasm_bindgen]
pub fn gens3_load(which: &str, host: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    Ok(match which {
        "box" => box_load(&g),
        "shapeBox" => sbx_load(&g)?,
        "ornament" => orn_load(&g),
        _ => gear_load(&g),
    })
}
#[wasm_bindgen]
pub fn gens3_texts(which: &str, host: JsValue) -> Result<String, JsValue> {
    let g = G(host);
    match which {
        "box" => box_texts(&g),
        "shapeBox" => sbx_texts(&g),
        "ornament" => orn_texts(&g),
        _ => gear_texts(&g),
    }
}
/// Zusätze: Auswahl als Fläche, Buchstabe als Fläche, Anhänger-Text, Platten-Reihen (geben Versprechen bei Schrift)
#[wasm_bindgen]
pub fn gens3_extra(which: &str, host: JsValue, a: JsValue, b: JsValue, c: JsValue, d: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "selection" => selection_area(&g),
        "take" => take_of(&g),
        "letter" => Ok(wasm_bindgen_futures::future_to_promise(letter_area(g, a, b, c)).into()),
        "trace" => {
            // a = Text, b = zweite Zeile, c = Schrift, d = [fett, Zeilenabstand]
            let (bold, sp) = (at(&d, 0)?, jnum(&at(&d, 1)?));
            Ok(wasm_bindgen_futures::future_to_promise(async move { trace_orn(&g, &a, &b, c, bold, sp).await }).into())
        }
        "ornText" => orn_text(&a),
        _ => {
            let pos = rows_layout(&a, jnum(&b), jnum(&c))?;
            Ok(pos.iter().map(|(x, y)| pt(*x, *y)).collect::<Array>().into())
        }
    }
}
#[wasm_bindgen]
pub fn gens3_insert(which: &str, host: JsValue, json: &str, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    match which {
        "box" => box_insert(&g, json, &lg, &dn),
        "shapeBox" => sbx_insert(&g, json, &lg, &dn),
        "ornament" => orn_insert(&g, json, &lg, &dn),
        _ => gear_insert(&g, json, &lg, &dn),
    }
}
