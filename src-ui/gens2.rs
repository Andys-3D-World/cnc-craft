//! GENERATOR-KLEBER IN RUST, TEIL 2 – vorher src/editor/{birdhouse,divider,family,foldBox,testCard}Gen.ts:
//! gespeicherte Werte lesen, Texte, Fenster öffnen (mit den Rückrufen, die nur der Browser kann) und „Aufs Bett“.
//! Die Fenster selbst sind bh.rs, dv.rs, fam.rs, fold.rs, tc.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gens1::{ks, load_with, parse, px, px_area};
use crate::gglue::*;
use crate::polyclip::Multi;
use js_sys::{Array, Function, JsString, Math, Object, Promise, Reflect, JSON};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

fn rnd_id() -> R<String> {
    let s: JsString = js_sys::Number::from(Math::random()).to_string_with_radix(36)?;
    Ok(String::from(s.slice(2, 10)))
}
fn local_get(k: &str) -> R<JsValue> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
    mc(&ls, "getItem", &[k.into()])
}
fn local_set(k: &str, v: &str) -> R<()> {
    let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
    mc(&ls, "setItem", &[k.into(), v.into()]).map(|_| ())
}
fn multi_of(v: &JsValue) -> R<Multi> {
    serde_json::from_str(&stringify(v)?).map_err(|e| JsValue::from(js_sys::Error::new(&e.to_string())))
}
/// `Object.fromEntries(keys.map(k => [k, t(k)]))` ohne Bild, als JSON
fn texts_plain(g: &G, keys: &[String]) -> R<String> {
    let out: JsValue = Object::new().into();
    for k in keys {
        let v = g.t(k)?;
        set(&out, k, v);
    }
    stringify(&out)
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

// ===================================================================== Vogelhaus (birdhouseGen.ts)

const BH_KEY: &str = "cnc_craft_birdhouse";
const VIEW_KEY: &str = "cnc_craft_box_view";
fn bh_def(kind: &str) -> JsValue {
    if kind == "nest" {
        defobj(&[
            ("w", 120.into()),
            ("d", 120.into()),
            ("h", 180.into()),
            ("t", 6.into()),
            ("finger", 15.into()),
            ("kerf", 0.1.into()),
            ("pitch", 40.into()),
            ("overhang", 20.into()),
            ("hole", 32.into()),
            ("perch", false.into()),
            ("drain", true.into()),
            ("vent", true.into()),
            ("hang", true.into()),
            ("door", false.into()),
            ("kind", "nest".into()),
            ("roofTabs", true.into()),
            ("roofEdge", "plain".into()),
            ("edgeCount", 0.into()),
        ])
    } else {
        defobj(&[
            ("w", 40.into()),
            ("d", 34.into()),
            ("h", 32.into()),
            ("t", 3.into()),
            ("finger", 8.into()),
            ("kerf", 0.1.into()),
            ("pitch", 45.into()),
            ("overhang", 4.into()),
            ("hole", 14.into()),
            ("perch", true.into()),
            ("drain", false.into()),
            ("vent", false.into()),
            ("hang", false.into()),
            ("door", false.into()),
            ("kind", "ornament".into()),
            ("hanger", "ring".into()),
            ("entrance", "circle".into()),
            ("frame", true.into()),
            ("base", "rect".into()),
            ("baseMargin", 5.into()),
            ("roofTabs", true.into()),
            ("roofEdge", "scallops".into()),
            ("edgeCount", 0.into()),
        ])
    }
}
fn bh_clean(g: &G, s: &JsValue, kind: &str) -> R<JsValue> {
    let o = bh_def(kind);
    if !s.is_truthy() || !s.is_object() {
        return Ok(o);
    }
    take_nums(s, &o, &["w", "d", "h", "t", "finger", "kerf", "pitch", "overhang", "hole", "baseMargin", "edgeCount"], false)?;
    for k in ["perch", "drain", "vent", "hang", "door", "frame", "roofTabs"] {
        take_bool(s, &o, k)?;
    }
    g.take_enum(s, &o, "hanger", "HANGERS")?;
    g.take_enum(s, &o, "entrance", "ENTRANCES")?;
    g.take_enum(s, &o, "base", "BASES")?;
    g.take_enum(s, &o, "roofEdge", "ROOF_EDGES")?;
    if kind == "nest" && !g.incl("HOLE_SIZES", &get(&o, "hole")) {
        set(&o, "hole", 32);
    }
    set(&o, "kind", kind);
    Ok(o)
}
fn bh_load(g: &G) -> JsValue {
    let store = |kind: JsValue, n: R<JsValue>, o: R<JsValue>| -> R<JsValue> { Ok(defobj(&[("kind", kind), ("nest", n?), ("ornament", o?)])) };
    (|| -> R<JsValue> {
        let s = g.raw(BH_KEY)?;
        // ältere Version: ein einzelner Nistkasten ohne „kind“
        if !pget(&s, "nest")?.is_truthy() && !pget(&s, "ornament")?.is_truthy() {
            return store("nest".into(), bh_clean(g, &s, "nest"), bh_clean(g, &JsValue::NULL, "ornament"));
        }
        let k = pget(&s, "kind")?;
        let kind = if k == JsValue::from("nest") || k == JsValue::from("ornament") { k } else { "nest".into() };
        store(kind, bh_clean(g, &pget(&s, "nest")?, "nest"), bh_clean(g, &pget(&s, "ornament")?, "ornament"))
    })()
    .or_else(|_| store("nest".into(), bh_clean(g, &JsValue::NULL, "nest"), bh_clean(g, &JsValue::NULL, "ornament")))
    .unwrap_or(JsValue::NULL)
}
fn bh_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "bh.")?;
    k.extend(ks(&["box.t", "box.finger", "box.kerf", "box.view.flat", "box.view.3d", "box.view.explode", "dlg.cancel"]));
    g.texts(&k, "birdhouse")
}
/// Platten aufs Bett legen, Werte merken, melden
fn bh_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let v = JSON::parse(json)?;
    let (store, ps) = (pget(&v, "store")?, pget(&v, "r")?);
    let n = len(&ps)?;
    if n == 0.0 || n.is_nan() {
        return Ok(());
    }
    g.save(BH_KEY, &store)?;
    let (bw, _) = g.bed()?;
    let list = items(&ps)?;
    let mut mw = f64::NEG_INFINITY;
    for p in list.iter() {
        mw = Math::max(mw, jnum(&pget(&p, "w")?));
    }
    let pos = g.c("layout", &[ps.clone(), 5.into(), Math::max(bw - 20.0, mw).into()])?;
    let k = g.mm();
    let made = Array::new();
    for (i, p) in list.iter().enumerate() {
        let at_i = at(&pos, i as u32)?;
        let (bx, by) = (jnum(&pget(&at_i, "x")?), jnum(&pget(&at_i, "y")?));
        let to_w = |pts: &JsValue| -> R<JsValue> {
            let out = Array::new();
            for q in items(pts)?.iter() {
                out.push(&pt((10.0 + bx + jnum(&get(&q, "x"))) * k, (10.0 + by + jnum(&get(&q, "y"))) * k));
            }
            Ok(out.into())
        };
        // Platte + ihre Löcher als Gruppe – sie bewegen sich zusammen
        let holes = pget(&p, "holes")?;
        let hl = if holes.is_null() || holes.is_undefined() { JsValue::UNDEFINED } else { pget(&holes, "length")? };
        let ex = if hl.is_truthy() {
            let src = g.t("bh.title")?;
            defobj(&[("source", src), ("groupId", format!("bird-{}", rnd_id()?).into())])
        } else {
            defobj(&[("source", g.t("bh.title")?)])
        };
        made.push(&g.poly(to_w(&pget(&p, "pts")?)?, true.into(), "outside", &ex)?);
        if holes.is_truthy() {
            for h in items(&holes)?.iter() {
                made.push(&g.poly(to_w(&h)?, true.into(), "inside", &ex)?);
            }
        }
    }
    g.c("app", &[])?;
    g.commit(&made)?;
    log(lg, g.tw("bh.done", &[("n", n.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn birdhouse_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let view = if local_get(VIEW_KEY).map(|v| v == JsValue::from("3d")).unwrap_or(false) { "3d" } else { "2d" };
    // die 3D-Ansicht zeichnet weiter box3d.ts – das Rust-Fenster gibt nur die Leinwand und die Platten
    let ctor = g.v("Box3DView");
    let mk3d = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |canvas: JsValue| {
        let c: Function = ctor.clone().dyn_into()?;
        let v = Reflect::construct(&c, &Array::of1(&canvas))?;
        Ok(Closure::<dyn Fn(String, JsValue, JsValue) -> R<JsValue>>::new(move |json: String, th: JsValue, ex: JsValue| {
            mc(&v, "setPanels", &[JSON::parse(&json)?, th, ex])
        })
        .into_js_value())
    })
    .into_js_value();
    let save_view = Closure::<dyn Fn(String)>::new(|m: String| {
        let _ = local_set(VIEW_KEY, &m);
    })
    .into_js_value();
    let whost = obj(&[("mk3d", mk3d), ("saveView", save_view)]);
    let g2 = g.clone();
    crate::bh::open_birdhouse_dialog(&bh_texts(&g)?, &stringify(&bh_load(&g))?, view, whost, func(move |j| bh_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Fächer-Einsatz (dividerGen.ts)

const DIV_KEY: &str = "cnc_craft_divider";
fn div_def() -> JsValue {
    defobj(&[
        ("width", 200.into()),
        ("depth", 150.into()),
        ("height", 50.into()),
        ("outside", false.into()),
        ("wall", 3.into()),
        ("thickness", 3.into()),
        ("cols", 4.into()),
        ("rows", 3.into()),
        ("colSizes", "".into()),
        ("rowSizes", "".into()),
        ("clearance", 0.2.into()),
        ("gap", 0.5.into()),
        ("kerf", 0.1.into()),
        ("tool", 0.into()),
        ("relief", "dogbone".into()),
        ("dividerHeight", 0.into()),
        ("outer", "none".into()),
    ])
}
fn div_load(g: &G) -> JsValue {
    load_with(g, DIV_KEY, div_def, |s, o| {
        take_nums(s, o, &["width", "depth", "height", "wall", "thickness", "cols", "rows", "clearance", "gap", "kerf", "dividerHeight"], false)?;
        take_bool(s, o, "outside")?;
        for k in ["colSizes", "rowSizes"] {
            let v = pget(s, k)?;
            if v.is_string() {
                set(o, k, slice(&v, 200));
            }
        }
        g.take_enum(s, o, "relief", "RELIEFS")?;
        g.take_enum(s, o, "outer", "DIVIDER_OUTERS")
    })
}
/// Letzte Box aus dem Box-Generator (wird dort beim Erstellen gespeichert)
fn last_box(g: &G) -> JsValue {
    (|| -> R<JsValue> {
        let s = local_get("cnc_craft_box")?;
        let s = JSON::parse(&if s.is_truthy() { jstr(&s) } else { "null".to_string() })?;
        if s.is_truthy() {
            g.c("fromBox", &[s])
        } else {
            Ok(JsValue::NULL)
        }
    })()
    .unwrap_or(JsValue::NULL)
}
fn div_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "div.")?;
    k.extend(ks(&["joint.relief", "joint.relief.dogbone", "joint.relief.tbone", "joint.relief.none", "dlg.cancel"]));
    g.texts(&k, "divider")
}
/// Teile in Reihen (Bettbreite), zusammen mittig – passt es nicht, ab der linken unteren Ecke
fn rows_place(g: &G, parts: &JsValue, gap: Option<f64>, gid: &str, src: &dyn Fn(&JsValue) -> R<JsValue>) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let mut args = vec![parts.clone(), bw.into()];
    if let Some(gp) = gap {
        args.push(gp.into());
    }
    let lay = g.c("layoutParts", &args)?;
    let ox = Math::max(0.0, (bw - jnum(&pget(&lay, "w")?)) / 2.0);
    let oy = Math::max(0.0, (bh - jnum(&pget(&lay, "h")?)) / 2.0);
    let cut_l = g.cut_layer()?;
    let k = g.mm();
    let lat = pget(&lay, "at")?;
    let made = Array::new();
    for (i, p) in items(parts)?.iter().enumerate() {
        let (ax, ay) = pxy(&at(&lat, i as u32)?)?;
        let out = Array::new();
        for poly in items(&pget(&p, "area")?)?.iter() {
            let pp = Array::new();
            for rg in items(&poly)?.iter() {
                let rr = Array::new();
                for q in items(&rg)?.iter() {
                    let (x, y) = pxy(&q)?;
                    rr.push(&xy((x + ax + ox) * k, (y + ay + oy) * k));
                }
                pp.push(&rr);
            }
            out.push(&pp);
        }
        let id: JsValue = format!("{gid}-{}", g.new_id()?).into();
        let source = slice(&src(&p)?, 40);
        tag_all(&made, g.to_shapes(out.into(), layer_of(&cut_l))?, &[("groupId", id), ("source", source)]);
    }
    g.commit(&made)
}
fn div_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    let e = len(&pget(&r, "errors")?)?;
    if e != 0.0 && !e.is_nan() {
        return Ok(());
    }
    g.save(DIV_KEY, &o)?;
    let gap = Math::max(6.0, 2.0 * jnum(&pget(&o, "tool")?) + 1.0);
    let parts = pget(&r, "parts")?;
    rows_place(g, &parts, Some(gap), "divider", &|p| g.t(&format!("div.part.{}", jstr(&pget(p, "kind")?))))?;
    log(lg, g.tw("div.done", &[("n", len(&parts)?.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn divider_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let mill = g.mill()?;
    let tool = g.tool(mill)?;
    let (bw, bh) = g.bed()?;
    let d = if tool.is_truthy() { get(&tool, "diameter") } else { JsValue::UNDEFINED };
    let tool_d = if tool.is_truthy() && jnum(&d) > 0.0 { d } else { 6.into() };
    let ctx = defobj(&[("mill", mill.into()), ("toolD", tool_d), ("bedW", bw.into()), ("bedH", bh.into()), ("box", last_box(&g))]);
    let g2 = g.clone();
    crate::dv::open_divider_dialog(&div_texts(&g)?, &stringify(&div_load(&g))?, &stringify(&ctx)?, func(move |j| div_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Familien-Schmuck (familyGen.ts)

const FAM_KEY: &str = "cnc_craft_family";
fn fam_def() -> JsValue {
    defobj(&[
        ("layout", "branch".into()),
        ("motif", "ball".into()),
        ("bar", "branch".into()),
        ("size", 50.into()),
        ("holeD", 4.into()),
        ("inner", "engrave".into()),
        ("family", "".into()),
        ("names", "".into()),
        ("font", "Pacifico".into()),
        ("bold", false.into()),
    ])
}
fn fam_load(g: &G) -> R<JsValue> {
    let raw = (|| -> R<JsValue> { g.raw(FAM_KEY) })().unwrap_or_else(|_| Object::new().into());
    let fam = g.t("fam.defaultFamily")?;
    let md = g.c("matchDefaults", &[fam_def(), raw])?;
    let o: JsValue = Object::assign(&Object::new(), fam_def().unchecked_ref()).into();
    set(&o, "family", fam);
    set(&o, "names", "Anna\nBen\nClara\nDavid");
    Object::assign(o.unchecked_ref::<Object>(), md.unchecked_ref::<Object>());
    for (k, list, d) in [("layout", "FAMILY_LAYOUTS", "branch"), ("motif", "FAMILY_MOTIFS", "ball"), ("bar", "FAMILY_BARS", "branch"), ("inner", "FAMILY_INNERS", "engrave")] {
        if !g.incl(list, &get(&o, k)) {
            set(&o, k, d);
        }
    }
    if !(jnum(&get(&o, "size")) > 0.0) {
        set(&o, "size", 50);
    }
    if !(jnum(&get(&o, "holeD")) > 0.0) {
        set(&o, "holeD", 4);
    }
    set(&o, "family", mc(&get(&o, "family"), "slice", &[0.into(), 40.into()]).or_else(|_| str_slice(&get(&o, "family"), 40))?);
    set(&o, "names", mc(&get(&o, "names"), "slice", &[0.into(), 600.into()]).or_else(|_| str_slice(&get(&o, "names"), 600))?);
    Ok(o)
}
/// `s.slice(0, n)` für Zeichenketten (TypeError sonst, wie JS)
fn str_slice(s: &JsValue, n: u32) -> R<JsValue> {
    match s.dyn_ref::<JsString>() {
        Some(j) => Ok(j.slice(0, n).into()),
        None => Err(terr("slice is not a function")),
    }
}
fn fam_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "fam.")?;
    k.extend(prefixed(g, "orn.shape.")?);
    k.extend(prefixed(g, "orn.inner.")?);
    k.extend(prefixed(g, "fbx.shape.")?);
    k.extend(ks(&["orn.holeD", "orn.inner", "orn.place", "fbx.note.fit", "text.font", "text.bold", "dlg.cancel"]));
    g.texts(&k, "family")
}
/// Teile aufs Bett, so wie in der Vorschau: Schnitt stärkste Linien-Ebene, Gravur Füll-Ebene, Linien schwächste Linien-Ebene
fn fam_place(g: &G, r: &JsValue, source: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let parts = items(&pget(r, "parts")?)?;
    let mut cuts = vec![];
    for p in parts.iter() {
        cuts.push(multi_of(&pget(&p, "cut")?)?);
    }
    let u = crate::nameconnect::union(&cuts).map_err(|e| JsValue::from(js_sys::Error::new(&e)))?;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &u {
        if let Some(r0) = p.first() {
            for &[x, y] in r0 {
                x0 = Math::min(x0, x);
                x1 = Math::max(x1, x);
                y0 = Math::min(y0, y);
                y1 = Math::max(y1, y);
            }
        }
    }
    let dx = bw / 2.0 - (x0 + x1) / 2.0;
    let dy = bh / 2.0 - (y0 + y1) / 2.0;
    let k = g.mm();
    let layers = items(&g.c("getLayers", &[])?)?;
    let cut_l = g.cut_layer()?;
    let eng_l = layers.iter().find(|l| get(l, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED);
    let mark = g.line_layers(false)?.get(0);
    let made = Array::new();
    for p in parts.iter() {
        let gid: JsValue = format!("family-{}", g.new_id()?).into();
        tag_all(&made, g.to_shapes(px_area(&pget(&p, "cut")?, 0.0, dx, dy, k)?, layer_of(&cut_l))?, &[("groupId", gid.clone()), ("source", source.clone())]);
        tag_all(
            &made,
            g.to_shapes(px_area(&pget(&p, "engrave")?, 0.0, dx, dy, k)?, layer_of(&eng_l))?,
            &[("groupId", gid.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into()), ("source", source.clone())],
        );
        for l in items(&pget(&p, "lines")?)?.iter() {
            let pts = Array::new();
            for q in items(&pget(&l, "pts")?)?.iter() {
                let (x, y) = pxy(&q)?;
                pts.push(&pt((x + dx) * k, (y + dy) * k));
            }
            let ex = extra(&mark, &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid.clone()), ("source", source.clone())]);
            made.push(&g.poly(pts.into(), get(&l, "closed"), "on-line", &ex)?);
        }
    }
    g.commit(&made)
}
fn fam_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(FAM_KEY, &o)?;
    let f = mc(&pget(&o, "family")?, "trim", &[]).or_else(|_| match pget(&o, "family")?.dyn_ref::<JsString>() {
        Some(s) => Ok(s.trim().into()),
        None => Err(terr("trim is not a function")),
    })?;
    let src = if f.is_truthy() { f } else { g.t("fam.title")? };
    fam_place(g, &r, &slice(&src, 40))?;
    log(lg, g.tw("fam.done", &[("n", len(&pget(&r, "parts")?)?.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn family_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (bw, bh) = g.bed()?;
    // die Schrift liest weiter das Fenster: Namen nachzeichnen und die Schriftauswahl
    let tn = g.v("traceName");
    let trace = Closure::<dyn Fn(JsValue, JsValue, JsValue, JsValue) -> R<()>>::new(move |text, font, bold, cb: JsValue| {
        let arg = defobj(&[("text", text), ("line2", "".into()), ("font", font), ("bold", bold), ("layers", 1.into())]);
        let p = fcall(&tn, &JsValue::NULL, &[arg], "traceName")?;
        spawn_local(async move {
            let s = match JsFuture::from(Promise::resolve(&p)).await {
                Ok(r) => stringify(&r),
                Err(_) => stringify(&defobj(&[("area", Array::new().into()), ("lines", Array::new().into())])),
            };
            if let Ok(s) = s {
                let _ = fcall(&cb, &JsValue::NULL, &[s.into()], "cb");
            }
        });
        Ok(())
    })
    .into_js_value();
    let whost = obj(&[("trace", trace), ("fontPicker", g.v("createFontPicker"))]);
    let ctx = stringify(&defobj(&[("bedW", bw.into()), ("bedH", bh.into())]))?;
    let g2 = g.clone();
    crate::fam::open_family_dialog(&fam_texts(&g)?, &stringify(&fam_load(&g)?)?, &ctx, whost, func(move |j| fam_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Faltschachtel (foldBoxGen.ts)

const FOLD_KEY: &str = "cnc_craft_fold_box";
const FOLD_LAYER: &str = "FOLD-SCORE";
const PERF_LAYER: &str = "FOLD-PERF";
fn fold_def() -> JsValue {
    defobj(&[
        ("style", "tuck".into()),
        ("width", 80.into()),
        ("depth", 40.into()),
        ("height", 120.into()),
        ("outside", false.into()),
        ("thickness", 0.5.into()),
        ("flap", 20.into()),
        ("clearance", 0.3.into()),
        ("lock", true.into()),
        ("windowW", 0.into()),
        ("windowH", 0.into()),
        ("hangD", 0.into()),
        ("foldOut", "score".into()),
    ])
}
fn fold_load(g: &G) -> JsValue {
    (|| -> R<JsValue> {
        let raw = g.raw(FOLD_KEY)?;
        let md = g.c("matchDefaults", &[fold_def(), raw])?;
        let o: JsValue = Object::assign(&Object::assign(&Object::new(), fold_def().unchecked_ref()), md.unchecked_ref()).into();
        let d = fold_def();
        for k in ["width", "depth", "height", "thickness", "flap", "clearance", "windowW", "windowH", "hangD"] {
            if jnum(&get(&o, k)) < 0.0 {
                set(&o, k, get(&d, k));
            }
        }
        if !g.incl("FOLD_STYLES", &get(&o, "style")) {
            set(&o, "style", "tuck");
        }
        if !g.incl("FOLD_OUTPUTS", &get(&o, "foldOut")) {
            set(&o, "foldOut", "score");
        }
        Ok(o)
    })()
    .unwrap_or_else(|_| fold_def())
}
fn is_fold_layer(g: &G, l: &JsValue) -> R<bool> {
    let (id, name) = (get(l, "id"), get(l, "name"));
    Ok(id == JsValue::from(FOLD_LAYER) || id == JsValue::from(PERF_LAYER) || name == g.t("fold.layerScore")? || name == g.t("fold.layerPerf")?)
}
/// Die normale Schnitt-Ebene: die stärkste Linien-Ebene, die keine Falz-Ebene ist
fn find_cut_layer(g: &G) -> R<JsValue> {
    let l = Array::new();
    for x in items(&g.c("getLayers", &[])?)?.iter() {
        if get(&x, "mode") == JsValue::from("line") && !is_fold_layer(g, &x)? {
            l.push(&x);
        }
    }
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&get(&b, "power")) - jnum(&get(&a, "power")));
    mc(&l, "sort", &[cmp.as_ref().clone()])?;
    Ok(l.get(0))
}
fn fold_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "fold.title", "fold.desc", "fold.modePlasma", "fold.modeMill", "fold.style", "fold.sizeMode", "fold.inside", "fold.outside", "fold.width",
        "fold.depth", "fold.height", "fold.thickness", "fold.flap", "fold.clearance", "fold.lockTip", "fold.lock", "fold.windowW", "fold.windowH",
        "fold.hang", "fold.foldOut", "fold.legendCut", "fold.legendFold", "fold.info", "fold.infoPerf", "fold.infoLayer", "fold.warnBed",
        "fold.warnPower", "fold.warnPerf", "fold.place", "dlg.cancel",
    ]);
    k.extend(g.keys_of("FOLD_STYLES", "fold.style."));
    k.extend(g.keys_of("FOLD_STYLES", "fold.how."));
    k.extend(g.keys_of("FOLD_OUTPUTS", "fold.foldOut."));
    k.extend(ks(&[
        "fold.err.flapShort", "fold.err.geometry", "fold.err.hang", "fold.err.narrow", "fold.err.small", "fold.err.thickForSize",
        "fold.err.thickness", "fold.err.tooThick", "fold.err.window", "fold.warn.dustLong", "fold.warn.flapShort", "fold.warn.thick",
        "fold.warn.tuckLong", "fold.warn.windowHalf",
    ]));
    g.texts(&k, "foldBox")
}
/// Laser-Ebenen, die das Fenster zeigt (Name, Leistung, Tempo)
fn fold_layers(g: &G) -> R<JsValue> {
    let cut = find_cut_layer(g)?;
    let info = |perf: bool| -> R<JsValue> {
        let key = if perf { "fold.layerPerf" } else { "fold.layerScore" };
        let mut ex = g.c("getLayer", &[(if perf { PERF_LAYER } else { FOLD_LAYER }).into()])?;
        if !ex.is_truthy() {
            let want = g.t(key)?;
            ex = items(&g.c("getLayers", &[])?)?.iter().find(|l| get(l, "name") == want).unwrap_or(JsValue::UNDEFINED);
        }
        let has = ex.is_truthy();
        let or = |k: &str, d: f64| -> JsValue {
            if cut.is_null() || cut.is_undefined() {
                return d.into();
            }
            let v = get(&cut, k);
            if v.is_null() || v.is_undefined() {
                d.into()
            } else {
                v
            }
        };
        let name = if has { get(&ex, "name") } else { g.t(key)? };
        let power = if has { get(&ex, "power") } else if perf { or("power", 100.0) } else { 15.into() };
        let speed = if has { get(&ex, "speed") } else if perf { or("speed", 300.0) } else { 1500.into() };
        Ok(defobj(&[("name", name), ("power", power), ("speed", speed)]))
    };
    let cut_power = if cut.is_truthy() { get(&cut, "power") } else { JsValue::NULL };
    Ok(defobj(&[("score", info(false)?), ("perf", info(true)?), ("cutPower", cut_power)]))
}
fn fold_place(g: &G, r: &JsValue, o: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let ox = Math::max(0.0, (bw - jnum(&pget(r, "w")?)) / 2.0);
    let oy = Math::max(0.0, (bh - jnum(&pget(r, "h")?)) / 2.0);
    let laser = g.c("getMachineMode", &[])? == JsValue::from("laser");
    let perf = laser && pget(o, "foldOut")? == JsValue::from("perforate");
    let k = g.mm();
    let (mut cut_id, mut fold_id) = (JsValue::UNDEFINED, JsValue::UNDEFINED);
    if laser {
        let mut cut = find_cut_layer(g)?;
        if !cut.is_truthy() {
            let d = defobj(&[
                ("name", g.t("laser.defCut")?),
                ("mode", "line".into()),
                ("power", 100.into()),
                ("speed", 300.into()),
                ("passes", 1.into()),
                ("air", true.into()),
            ]);
            cut = g.c("addLayer", &[d])?;
        }
        cut_id = pget(&cut, "id")?;
        let l = if perf {
            let d = defobj(&[
                ("name", g.t("fold.layerPerf")?),
                ("power", get(&cut, "power")),
                ("speed", get(&cut, "speed")),
                ("passes", get(&cut, "passes")),
                ("air", get(&cut, "air")),
            ]);
            g.c("ensureLayerBefore", &[PERF_LAYER.into(), d, get(&cut, "id")])?
        } else {
            let d = defobj(&[("name", g.t("fold.layerScore")?), ("power", 15.into()), ("speed", 1500.into()), ("passes", 1.into()), ("air", false.into())]);
            g.c("ensureLayerBefore", &[FOLD_LAYER.into(), d, get(&cut, "id")])?
        };
        fold_id = pget(&l, "id")?;
    }
    // Tiefen für die Fräse: Kontur ganz durch, Falz nur flach
    let gid: JsValue = format!("foldbox-{}", g.new_id()?).into();
    let source = slice(&g.t("fold.title")?, 40);
    let lid = |id: &JsValue| if id.is_truthy() { obj(&[("laserLayerId", id.clone())]) } else { Object::new().into() };
    let th = jnum(&pget(o, "thickness")?);
    let cut_ex = spread_with(&defobj(&[("groupId", gid.clone()), ("source", source.clone())]), &[]);
    Object::assign(cut_ex.unchecked_ref::<Object>(), lid(&cut_id).unchecked_ref::<Object>());
    set(&cut_ex, "millingDepth", -th);
    let fold_ex = defobj(&[("groupId", gid), ("source", source)]);
    Object::assign(fold_ex.unchecked_ref::<Object>(), lid(&fold_id).unchecked_ref::<Object>());
    set(&fold_ex, "millingDepth", -Math::min(0.3, th * 0.4));
    set(&fold_ex, "foldLine", true);
    let to_w = |pts: &JsValue| px(pts, ox, oy, k);
    let made = Array::new();
    // Perforation ist kein Anritzen: andere Rolle
    for ab in items(&pget(r, if perf { "dashes" } else { "folds" })?)?.iter() {
        let seg: JsValue = Array::of2(&at(&ab, 0)?, &at(&ab, 1)?).into();
        let ex = if perf { fold_ex.clone() } else { spread_with(&fold_ex, &[("isScore", true.into())]) };
        made.push(&g.poly(to_w(&seg)?, false.into(), "on-line", &ex)?);
    }
    for h in items(&pget(r, "holes")?)?.iter() {
        made.push(&g.poly(to_w(&h)?, true.into(), "inside", &cut_ex)?);
    }
    made.push(&g.poly(to_w(&pget(r, "outline")?)?, true.into(), "outside", &cut_ex)?);
    g.commit(&made)
}
fn fold_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(FOLD_KEY, &o)?;
    fold_place(g, &r, &o)?;
    let w = fnum(jnum(&pget(&r, "w")?), 0);
    let h = fnum(jnum(&pget(&r, "h")?), 0);
    log(lg, g.tw("fold.done", &[("w", w.into()), ("h", h.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn fold_box_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (bw, bh) = g.bed()?;
    let mode = jstr(&g.c("getMachineMode", &[])?);
    let g2 = g.clone();
    crate::fold::open_fold_box_dialog(
        &fold_texts(&g)?,
        &stringify(&fold_load(&g))?,
        &mode,
        bw,
        bh,
        &stringify(&fold_layers(&g)?)?,
        func(move |j| fold_insert(&g2, &j, &lg, &dn)),
    )
}

// ===================================================================== Material-Testkarte (testCardGen.ts)

const TC_KEY: &str = "cnc_craft_test_card";
fn clean_card(g: &G, raw: &JsValue) -> R<JsValue> {
    let def = g.v("DEFAULT_CARD");
    let md = g.c("matchDefaults", &[def.clone(), raw.clone()])?;
    let o: JsValue = Object::assign(&Object::assign(&Object::new(), def.unchecked_ref()), md.unchecked_ref()).into();
    let p = get(&o, "panels");
    let src = if Array::is_array(&p) { p } else { get(&def, "panels") };
    let keep: Array = items(&src)?.iter().filter(|x| g.incl("PANEL_IDS", x)).collect();
    set(&o, "panels", keep);
    if !g.incl("LASER_TYPES", &get(&o, "laserType")) {
        set(&o, "laserType", "other");
    }
    set(&o, "material", slice(&jstr(&get(&o, "material")).into(), 60));
    set(&o, "machine", slice(&jstr(&get(&o, "machine")).into(), 60));
    Ok(o)
}
fn tc_load(g: &G) -> JsValue {
    (|| -> R<JsValue> { clean_card(g, &g.raw(TC_KEY)?) })().unwrap_or_else(|_| Object::assign(&Object::new(), g.v("DEFAULT_CARD").unchecked_ref()).into())
}
fn valid_card(o: &JsValue) -> bool {
    let ok = |k: &str, lo: f64, hi: f64| get(o, k).as_f64().is_some_and(|v| v.is_finite() && v >= lo && v <= hi);
    let pw = |k: &str| ok(k, 0.0, 100.0);
    let sp = |k: &str| ok(k, 1.0, 100000.0);
    ok("cardW", 30.0, 2000.0)
        && ok("cardH", 30.0, 2000.0)
        && ok("thickness", 0.0, 50.0)
        && ok("laserW", 0.0, 100000.0)
        && pw("ePMin")
        && pw("ePMax")
        && ok("eCols", 1.0, 15.0)
        && sp("eSMin")
        && sp("eSMax")
        && ok("eRows", 1.0, 15.0)
        && ok("interval", 0.01, 10.0)
        && pw("cPMin")
        && pw("cPMax")
        && ok("cCols", 1.0, 15.0)
        && sp("cSMin")
        && sp("cSMax")
        && ok("cRows", 1.0, 15.0)
        && pw("refPower")
        && sp("refSpeed")
        && pw("cutPower")
        && sp("cutSpeed")
        && ok("iMin", 0.01, 10.0)
        && ok("iMax", 0.01, 10.0)
        && ok("scanMax", 0.01, 2.0)
        && ok("kerfMax", 0.05, 1.0)
        && pw("textPower")
        && sp("textSpeed")
        && ok("cell", 3.0, 40.0)
}
fn layer_data(o: &JsValue, role: &str) -> JsValue {
    let g = |k: &str| get(o, k);
    match role {
        "text" => defobj(&[("mode", "line".into()), ("power", g("textPower")), ("speed", g("textSpeed")), ("passes", 1.into())]),
        "engrave" => defobj(&[
            ("mode", "fill".into()),
            ("power", g("refPower")),
            ("speed", g("refSpeed")),
            ("interval", g("interval")),
            ("passes", 1.into()),
            ("air", false.into()),
        ]),
        "line" => defobj(&[("mode", "line".into()), ("power", g("refPower")), ("speed", g("refSpeed")), ("passes", 1.into()), ("air", false.into())]),
        "cut" => defobj(&[("mode", "line".into()), ("power", g("cutPower")), ("speed", g("cutSpeed")), ("passes", 1.into()), ("air", g("cutAir"))]),
        _ => JsValue::UNDEFINED,
    }
}
async fn tc_insert_card(g: &G, o: &JsValue, card: &JsValue) -> R<f64> {
    let k = g.mm();
    let to_w = |pts: &JsValue| px(&{
        let a = Array::new();
        for q in items(pts)?.iter() {
            a.push(&xy(jnum(&get(&q, "x")), jnum(&get(&q, "y"))));
        }
        JsValue::from(a)
    }, 10.0, 10.0, k);
    let mut ids: HashMap<String, JsValue> = HashMap::new();
    let mut id = |role: &JsValue| -> R<JsValue> {
        let r = jstr(role);
        if let Some(v) = ids.get(&r) {
            if !v.is_null() && !v.is_undefined() {
                return Ok(v.clone());
            }
        }
        let l = g.c("ensureLayer", &[g.t(&format!("tcard.layer.{r}"))?, layer_data(o, &r)])?;
        let v = pget(&l, "id")?;
        ids.insert(r, v.clone());
        Ok(v)
    };
    let gid: JsValue = format!("tcard-{}", g.new_id()?).into();
    let src = g.t("tcard.title")?;
    let made = Array::new();
    for it in items(&pget(card, "items")?)?.iter() {
        if get(&it, "kind") == JsValue::from("poly") {
            let pts = to_w(&get(&it, "pts"))?;
            let ex = defobj(&[("groupId", gid.clone()), ("source", src.clone()), ("laserLayerId", id(&get(&it, "role"))?), ("laserOverride", get(&it, "ov"))]);
            let cell = get(&it, "cell");
            if cell.is_truthy() {
                set(&ex, "cardCell", cell);
            }
            made.push(&g.poly(pts, get(&it, "closed"), "on-line", &ex)?);
            continue;
        }
        let tp = defobj(&[
            ("text", get(&it, "text")),
            ("font", "".into()),
            ("heightMm", get(&it, "h")),
            ("bold", false.into()),
            ("italic", false.into()),
            ("align", "left".into()),
            ("lineSpacing", 170.into()),
            ("letterSpacing", 0.into()),
        ]);
        let tr = JsFuture::from(Promise::resolve(&g.c("traceSingleLine", &[tp])?)).await?;
        let ln = len(&pget(&tr, "loops")?)?;
        if ln == 0.0 || ln.is_nan() {
            continue;
        }
        let lb = defobj(&[("text", get(&it, "text")), ("x", get(&it, "x")), ("y", get(&it, "y")), ("align", get(&it, "align")), ("rot", get(&it, "rot"))]);
        let closed = pget(&tr, "closed")?;
        for (i, pts) in items(&g.c("labelLoops", &[lb, tr.clone()])?)?.iter().enumerate() {
            let w = to_w(&pts)?;
            let ci = if closed.is_null() || closed.is_undefined() { JsValue::UNDEFINED } else { at(&closed, i as u32)? };
            let ci = if ci.is_null() || ci.is_undefined() { false.into() } else { ci };
            let ex = defobj(&[("groupId", gid.clone()), ("source", src.clone()), ("laserLayerId", id(&"text".into())?), ("laserOverride", get(&it, "ov"))]);
            made.push(&g.poly(w, ci, "on-line", &ex)?);
        }
    }
    g.c("app", &[])?;
    g.commit(&made)?;
    Ok(made.length() as f64)
}
async fn tc_place(g: G, m: JsValue, card: JsValue, lg: JsValue, dn: JsValue) -> R<()> {
    g.save(TC_KEY, &m)?;
    let res = async {
        let n = tc_insert_card(&g, &m, &card).await?;
        log(&lg, g.tw("tcard.done", &[("n", n.into()), ("p", len(&pget(&card, "placed")?)?.into())])?)?;
        let left = pget(&card, "left")?;
        let ll = len(&left)?;
        if ll != 0.0 && !ll.is_nan() {
            let mut names = vec![];
            for p in items(&left)?.iter() {
                names.push(jstr(&g.t(&format!("tcard.p.{}", jstr(&p)))?));
            }
            let msg = jstr(&g.tw("tcard.w.left", &[("list", names.join(", ").into())])?);
            log(&lg, format!("⚠ {msg}").into())?;
        }
        Ok::<(), JsValue>(())
    }
    .await;
    if res.is_err() {
        log(&lg, g.t("mt.fontError")?)?;
    }
    done(&dn)
}
fn tc_texts(g: &G) -> R<String> {
    let mut k = prefixed(g, "tcard.")?;
    k.extend(ks(&["mt.cell", "mt.pMin", "mt.pMax", "mt.cols", "mt.rows", "mt.labelPower", "mt.labelSpeed", "laser.interval", "dlg.cancel"]));
    texts_plain(g, &k)
}
/// Z-Achse: verbundenes Board sagt keine Z-Strecke -> keine Fokus-Leiter
fn no_z(g: &G) -> R<JsValue> {
    let m = g.v("machine");
    let c = pget(&m, "connected")?;
    if !c.is_truthy() {
        return Ok(c);
    }
    let v = mc(&pget(&m, "settings")?, "get", &["$132".into()])?;
    let v = if v.is_null() || v.is_undefined() { JsValue::from("1") } else { v };
    let f = js_sys::parse_float(&jstr(&v));
    Ok((!(f > 0.0)).into())
}
fn tc_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<JsValue> {
    let (o, r) = parse(json)?;
    if !valid_card(&o) {
        return Ok(JsValue::UNDEFINED);
    }
    let (g, lg, dn) = (g.clone(), lg.clone(), dn.clone());
    Ok(wasm_bindgen_futures::future_to_promise(async move { tc_place(g, o, r, lg, dn).await.map(|_| JsValue::UNDEFINED) }).into())
}
#[wasm_bindgen]
pub fn test_card_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (bw, bh) = g.bed()?;
    let ctx = defobj(&[
        ("notLaser", (!g.c("isLaser", &[])?.is_truthy()).into()),
        ("hasOld", g.c("latestCardOnBed", &[])?.is_truthy().into()),
        ("bedW", bw.into()),
        ("bedH", bh.into()),
    ]);
    // noZ fragt das Rust-Fenster bei jeder Änderung; read öffnet das Ablese-Fenster der letzten Karte
    let (g3, g4, lg4) = (g.clone(), g.clone(), lg.clone());
    let nz = Closure::<dyn Fn() -> R<JsValue>>::new(move || no_z(&g3)).into_js_value();
    let rd = Closure::<dyn Fn() -> R<()>>::new(move || {
        let c = g4.c("latestCardOnBed", &[])?;
        if c.is_truthy() {
            g4.c("openTestCardRead", &[get(&c, "shapes"), get(&c, "settings"), lg4.clone()])?;
        }
        Ok(())
    })
    .into_js_value();
    let whost = obj(&[("noZ", nz), ("read", rd)]);
    let g2 = g.clone();
    crate::tc::open_test_card_dialog(&tc_texts(&g)?, &stringify(&tc_load(&g))?, &stringify(&ctx)?, whost, func(move |j| {
        let p = tc_insert(&g2, &j, &lg, &dn)?;
        if let Ok(p) = p.dyn_into::<Promise>() {
            spawn_local(async move {
                if let Err(e) = JsFuture::from(p).await {
                    web_sys::console::error_1(&e);
                }
            });
        }
        Ok(())
    }))
}

// ===================================================================== für den Vergleichstest

#[wasm_bindgen]
pub fn gens2_load(which: &str, host: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    Ok(match which {
        "birdhouse" => bh_load(&g),
        "divider" => div_load(&g),
        "family" => fam_load(&g)?,
        "foldBox" => fold_load(&g),
        _ => tc_load(&g),
    })
}
#[wasm_bindgen]
pub fn gens2_texts(which: &str, host: JsValue) -> Result<String, JsValue> {
    let g = G(host);
    match which {
        "birdhouse" => bh_texts(&g),
        "divider" => div_texts(&g),
        "family" => fam_texts(&g),
        "foldBox" => fold_texts(&g),
        _ => tc_texts(&g),
    }
}
/// Fenster-Zusätze: Faltschachtel-Ebenen, letzte Box (Teiler), noZ, Karte gültig
#[wasm_bindgen]
pub fn gens2_extra(which: &str, host: JsValue, arg: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "foldLayers" => fold_layers(&g),
        "lastBox" => Ok(last_box(&g)),
        "noZ" => no_z(&g),
        _ => Ok(valid_card(&arg).into()),
    }
}
#[wasm_bindgen]
pub fn gens2_insert(which: &str, host: JsValue, json: &str, lg: JsValue, dn: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "birdhouse" => bh_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "divider" => div_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "family" => fam_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "foldBox" => fold_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        _ => tc_insert(&g, json, &lg, &dn),
    }
}
