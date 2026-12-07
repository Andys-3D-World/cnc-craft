//! GENERATOR-KLEBER IN RUST, TEIL 1 – vorher src/editor/{vent,mandala,hinge,joint,shelf,scale}Gen.ts:
//! gespeicherte Werte lesen, Texte fürs Fenster, Fenster öffnen und „Aufs Bett“ (Formen bauen, Gruppe, Ebene, melden).
//! Die Fenster selbst sind vent.rs, mandala.rs, hinge.rs, joint.rs, shelf.rs, scale.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::get;
use crate::gglue::*;
use js_sys::{Array, Math, Promise, JSON};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

pub(crate) fn ks(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}
/// `load()`: Vorgabe kopieren, gespeicherte Werte prüfen; bei jedem Fehler die Vorgabe
pub(crate) fn load_with(g: &G, key: &str, def: fn() -> JsValue, f: impl Fn(&JsValue, &JsValue) -> R<()>) -> JsValue {
    (|| -> R<JsValue> {
        let s = g.raw(key)?;
        let o = def();
        f(&s, &o)?;
        Ok(o)
    })()
    .unwrap_or_else(|_| def())
}
pub(crate) fn parse(json: &str) -> R<(JsValue, JsValue)> {
    let v = JSON::parse(json)?;
    Ok((pget(&v, "o")?, pget(&v, "r")?))
}
/// `{x: (x + dx) * k, y: (y + dy) * k}` für jeden Punkt `[x, y]`
pub(crate) fn px(pts: &JsValue, dx: f64, dy: f64, k: f64) -> R<JsValue> {
    let out = Array::new();
    for q in items(pts)?.iter() {
        let (x, y) = pxy(&q)?;
        out.push(&pt((x + dx) * k, (y + dy) * k));
    }
    Ok(out.into())
}
/// Fläche verschieben und in Zeichen-Pixel: `m.map(poly => poly.map(rg => rg.map(([x, y]) => [(x + sx + dx) * k, (y + dy) * k])))`
pub(crate) fn px_area(m: &JsValue, sx: f64, dx: f64, dy: f64, k: f64) -> R<JsValue> {
    let out = Array::new();
    for p in items(m)?.iter() {
        let pp = Array::new();
        for rg in items(&p)?.iter() {
            let rr = Array::new();
            for q in items(&rg)?.iter() {
                let (x, y) = pxy(&q)?;
                rr.push(&xy((x + sx + dx) * k, (y + dy) * k));
            }
            pp.push(&rr);
        }
        out.push(&pp);
    }
    Ok(out.into())
}
/// Umriss-Box der Außenringe: `for (const poly of m) for (const [x, y] of poly[0])`
fn bbox(m: &JsValue) -> R<(f64, f64, f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in items(m)?.iter() {
        for q in items(&at(&p, 0)?)?.iter() {
            let (x, y) = pxy(&q)?;
            x0 = Math::min(x0, x);
            x1 = Math::max(x1, x);
            y0 = Math::min(y0, y);
            y1 = Math::max(y1, y);
        }
    }
    Ok((x0, y0, x1, y1))
}

// ===================================================================== Lüftungsgitter (ventGen.ts)

const VENT_KEY: &str = "cnc_craft_vent";
fn vent_def() -> JsValue {
    defobj(&[
        ("shape", "rect".into()),
        ("width", 120.into()),
        ("height", 80.into()),
        ("radius", 6.into()),
        ("margin", 6.into()),
        ("pattern", "hex".into()),
        ("size", 6.into()),
        ("web", 1.5.into()),
        ("slotLength", 20.into()),
        ("plate", true.into()),
        ("mountD", 4.into()),
        ("mountInset", 6.into()),
    ])
}
fn vent_load(g: &G) -> JsValue {
    load_with(g, VENT_KEY, vent_def, |s, o| {
        take_nums(s, o, &["width", "height", "radius", "margin", "size", "web", "slotLength", "mountD", "mountInset"], false)?;
        g.take_enum(s, o, "shape", "VENT_SHAPES")?;
        g.take_enum(s, o, "pattern", "VENT_PATTERNS")?;
        take_bool(s, o, "plate")
    })
}
fn vent_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "vent.title", "vent.desc", "vent.shape", "vent.width", "vent.height", "vent.radius", "vent.margin", "vent.pattern", "vent.size",
        "vent.web", "vent.slotLength", "vent.plate", "vent.mountD", "vent.mountInset", "vent.info", "vent.warnTool", "vent.warnMount",
        "vent.warnNone", "vent.warnWeb", "vent.place", "dlg.cancel",
    ]);
    k.extend(g.keys_of("VENT_SHAPES", "vent.shape."));
    k.extend(g.keys_of("VENT_PATTERNS", "vent.pattern."));
    g.texts(&k, "vent")
}
/// Löcher (innen) und Umriss (außen) als eine Gruppe in die Bettmitte – erst die Löcher, dann der Umriss
fn vent_place(g: &G, r: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let k = g.mm();
    let p = |pts: &JsValue| -> R<JsValue> { px(&drop_last(pts)?.into(), bw / 2.0, bh / 2.0, k) };
    let cut_l = g.cut_layer()?;
    let ex = extra(&cut_l, &[("groupId", format!("vent-{}", g.new_id()?).into()), ("source", slice(&g.t("vent.title")?, 40))]);
    let made = Array::new();
    for h in items(&pget(r, "holes")?)?.iter().chain(items(&pget(r, "mounts")?)?.iter()) {
        made.push(&g.poly(p(&h)?, true.into(), "inside", &ex)?);
    }
    let ol = pget(r, "outline")?;
    if ol.is_truthy() {
        made.push(&g.poly(p(&ol)?, true.into(), "outside", &ex)?);
    }
    g.commit(&made)
}
fn vent_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(VENT_KEY, &o)?;
    vent_place(g, &r)?;
    log(lg, g.tw("vent.done", &[("n", len(&pget(&r, "holes")?)?.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn vent_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let tool = g.tool(g.mill()?)?;
    let d = if tool.is_truthy() { jnum(&get(&tool, "diameter")) } else { f64::NAN };
    let g2 = g.clone();
    crate::vent::open_vent_dialog(&vent_texts(&g)?, &stringify(&vent_load(&g))?, d, func(move |j| vent_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Mandala (mandalaGen.ts)

const MAND_KEY: &str = "cnc_craft_mandala";
fn mand_def() -> JsValue {
    defobj(&[
        ("d", 150.into()),
        ("n", 12.into()),
        ("rings", 4.into()),
        ("web", 2.into()),
        ("edge", "petals".into()),
        ("center", "flower".into()),
        ("seed", 1.into()),
        ("engrave", false.into()),
        ("motif", "mixed".into()),
    ])
}
fn mand_styles(g: &G) -> Array {
    let a = Array::of1(&"mixed".into());
    for m in Array::from(&g.v("MOTIFS")).iter() {
        a.push(&m);
    }
    a
}
fn mand_load(g: &G) -> JsValue {
    load_with(g, MAND_KEY, mand_def, |s, o| {
        take_nums(s, o, &["d", "n", "rings", "web", "seed"], true)?;
        g.take_enum(s, o, "edge", "MANDALA_EDGES")?;
        g.take_enum(s, o, "center", "MANDALA_CENTERS")?;
        let m = pget(s, "motif")?;
        if mand_styles(g).includes(&m, 0) {
            set(o, "motif", m);
        }
        take_bool(s, o, "engrave")
    })
}
fn mand_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "mand.title", "mand.desc", "mand.d", "mand.n", "mand.rings", "mand.web", "mand.motif", "mand.edge", "mand.center", "mand.engrave",
        "mand.dice", "mand.hint", "mand.create", "mand.info", "dlg.cancel",
    ]);
    k.extend(mand_styles(g).iter().map(|s| format!("mand.motif.{}", jstr(&s))));
    k.extend(g.keys_of("MANDALA_EDGES", "mand.edge."));
    k.extend(g.keys_of("MANDALA_CENTERS", "mand.center."));
    g.texts(&k, "mandala")
}
/// Fertiges Mandala links unten aufs Bett (10 mm Rand); größer als das Bett: Hinweis
fn mand_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (m, res) = parse(json)?;
    g.save(MAND_KEY, &m)?;
    let (bw, bh) = g.bed()?;
    let md = pget(&m, "d")?;
    let rr = jnum(&md) / 2.0;
    let (cx, cy) = (10.0 + rr, 10.0 + rr);
    if jnum(&md) + 20.0 > Math::min(bw, bh) {
        log(lg, g.tw("mand.bigger", &[("d", md.clone())])?)?;
    }
    let k = g.mm();
    let to_w = |pts: &JsValue| -> R<JsValue> {
        let out = Array::new();
        for q in items(pts)?.iter() {
            out.push(&pt((cx + jnum(&get(&q, "x"))) * k, (cy + jnum(&get(&q, "y"))) * k));
        }
        Ok(out.into())
    };
    let rnd = js_sys::Number::from(Math::random()).to_string_with_radix(36)?;
    let gid = format!("mandala-{}", String::from(js_sys::JsString::from(rnd).slice(2, 10)));
    let ex = defobj(&[("source", g.t("mand.title")?), ("groupId", gid.into())]);
    let made = Array::new();
    made.push(&g.poly(to_w(&pget(&res, "outer")?)?, true.into(), "outside", &ex)?);
    let holes = pget(&res, "holes")?;
    let mode = if pget(&m, "engrave")?.is_truthy() { "on-line" } else { "inside" };
    for h in items(&holes)?.iter() {
        made.push(&g.poly(to_w(&h)?, true.into(), mode, &ex)?);
    }
    g.commit(&made)?;
    log(lg, g.tw("mand.done", &[("n", len(&holes)?.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn mandala_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::mandala::open_mandala_dialog(&mand_texts(&g)?, &stringify(&mand_load(&g))?, func(move |j| mand_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Biegescharnier (hingeGen.ts)

const HINGE_KEY: &str = "cnc_craft_hinge";
fn hinge_def() -> JsValue {
    defobj(&[
        ("pattern", "lines".into()),
        ("width", 200.into()),
        ("height", 100.into()),
        ("panel", true.into()),
        ("length", 60.into()),
        ("spacing", 1.8.into()),
        ("cut", 18.into()),
        ("bridge", 3.into()),
        ("amplitude", 0.9.into()),
        ("slotWidth", 0.8.into()),
        ("thickness", 3.into()),
    ])
}
fn hinge_load(g: &G) -> JsValue {
    load_with(g, HINGE_KEY, hinge_def, |s, o| {
        take_nums(s, o, &["width", "height", "length", "spacing", "cut", "bridge", "amplitude", "slotWidth", "thickness"], true)?;
        take_bool(s, o, "panel")?;
        g.take_enum(s, o, "pattern", "HINGE_PATTERNS")
    })
}
fn hinge_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "hinge.title", "hinge.desc", "hinge.pattern", "hinge.panel", "hinge.width", "hinge.height", "hinge.length", "hinge.thickness",
        "hinge.suggest", "hinge.spacing", "hinge.cut", "hinge.bridge", "hinge.amplitude", "hinge.slotWidth", "hinge.info", "hinge.bend",
        "hinge.millNote", "hinge.warnTool", "hinge.warnLength", "hinge.warnStrip", "hinge.warnBridge", "hinge.warnStiff", "hinge.warnShort",
        "hinge.place", "dlg.cancel",
    ]);
    k.extend(g.keys_of("HINGE_PATTERNS", "hinge.pattern."));
    g.texts(&k, "hinge")
}
/// Platte + Schnitte als eine Gruppe in die Bettmitte; erst die Schnitte, dann der Umriss
fn hinge_place(g: &G, r: &JsValue, o: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let dx = bw / 2.0 - jnum(&pget(o, "width")?) / 2.0;
    let dy = bh / 2.0 - jnum(&pget(o, "height")?) / 2.0;
    let k = g.mm();
    let cut_l = g.cut_layer()?;
    let gid = format!("hinge-{}", g.new_id()?);
    let ex = extra(&cut_l, &[("groupId", gid.into()), ("source", g.t("hinge.title")?)]);
    let made = Array::new();
    for l in items(&pget(r, "lines")?)?.iter() {
        let closed = pget(&l, "closed")?;
        let pts = pget(&l, "pts")?;
        let pts: JsValue = if closed.is_truthy() { drop_last(&pts)?.into() } else { pts };
        made.push(&g.poly(px(&pts, dx, dy, k)?, closed.clone(), if closed.is_truthy() { "inside" } else { "on-line" }, &ex)?);
    }
    let ol = pget(r, "outline")?;
    if ol.is_truthy() {
        made.push(&g.poly(px(&drop_last(&ol)?.into(), dx, dy, k)?, true.into(), "outside", &ex)?);
    }
    g.commit(&made)
}
fn hinge_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(HINGE_KEY, &o)?;
    hinge_place(g, &r, &o)?;
    let n = len(&pget(&r, "lines")?)?;
    let w = fnum(jnum(&pget(&o, "width")?), 1);
    let h = fnum(jnum(&pget(&o, "height")?), 1);
    log(lg, g.tw("hinge.done", &[("n", n.into()), ("w", w.into()), ("h", h.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn hinge_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let mill = g.mill()?;
    let tool = g.tool(mill)?;
    let d = if tool.is_truthy() { jnum(&get(&tool, "diameter")) } else { f64::NAN };
    let g2 = g.clone();
    crate::hinge::open_hinge_dialog(&hinge_texts(&g)?, &stringify(&hinge_load(&g))?, mill, d, func(move |j| hinge_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Holzverbindung (jointGen.ts)

const JOINT_KEY: &str = "cnc_craft_joint";
fn joint_def() -> JsValue {
    defobj(&[
        ("kind", "finger".into()),
        ("width", 100.into()),
        ("thickness", 12.into()),
        ("count", 5.into()),
        ("lengthA", 80.into()),
        ("lengthB", 80.into()),
        ("tool", 6.into()),
        ("clearance", 0.1.into()),
        ("relief", "dogbone".into()),
        ("angle", 10.into()),
        ("depth", 15.into()),
    ])
}
fn joint_load(g: &G) -> JsValue {
    load_with(g, JOINT_KEY, joint_def, |s, o| {
        take_nums(s, o, &["width", "thickness", "count", "lengthA", "lengthB", "clearance", "angle", "depth"], false)?;
        g.take_enum(s, o, "kind", "JOINT_KINDS")?;
        g.take_enum(s, o, "relief", "RELIEFS")
    })
}
fn joint_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "joint.title", "joint.desc", "joint.kind", "joint.width", "joint.thickness", "joint.count", "joint.lengthA", "joint.lengthB",
        "joint.tool", "joint.clearance", "joint.relief", "joint.angle", "joint.depth", "joint.infoFinger", "joint.infoDove",
        "joint.howFinger", "joint.howDove", "joint.warnNarrow", "joint.warnNoRelief", "joint.warnTool", "joint.place", "dlg.cancel",
    ]);
    k.extend(g.keys_of("JOINT_KINDS", "joint.kind."));
    k.extend(g.keys_of("RELIEFS", "joint.relief."));
    g.texts(&k, "joint")
}
/// `init.tool = tool && tool.diameter > 0 ? tool.diameter : 0` (Joint und Regal)
fn with_tool(g: &G, init: &JsValue) -> R<()> {
    let tool = g.tool(g.mill()?)?;
    let d = if tool.is_truthy() { get(&tool, "diameter") } else { JsValue::UNDEFINED };
    set(init, "tool", if tool.is_truthy() && jnum(&d) > 0.0 { d } else { 0.into() });
    Ok(())
}
/// Teil A links, Teil B rechts mit 10 mm Abstand, zusammen in der Bettmitte
fn joint_place(g: &G, r: &JsValue, name: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let (ra, rb) = (pget(r, "a")?, pget(r, "b")?);
    let ba = bbox(&ra)?;
    let bb = bbox(&rb)?;
    let gap = 10.0;
    let shift_b = ba.2 + gap - bb.0;
    let total = ba.2 - ba.0 + gap + bb.2 - bb.0;
    let dx = bw / 2.0 - total / 2.0 - ba.0;
    let dy = bh / 2.0 - (Math::min(ba.1, bb.1) + Math::max(ba.3, bb.3)) / 2.0;
    let cut_l = g.cut_layer()?;
    let k = g.mm();
    let made = Array::new();
    for (m, sx, tag) in [(ra, 0.0, "A"), (rb, shift_b, "B")] {
        let area = px_area(&m, sx, dx, dy, k)?;
        let gid: JsValue = format!("joint-{}", g.new_id()?).into();
        let source = slice(&format!("{} {tag}", jstr(name)).into(), 40);
        for s in g.to_shapes(area, layer_of(&cut_l))?.iter() {
            made.push(&spread_with(&s, &[("groupId", gid.clone()), ("source", source.clone())]));
        }
    }
    g.commit(&made)
}
fn joint_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(JOINT_KEY, &o)?;
    let kind = format!("joint.kind.{}", jstr(&pget(&o, "kind")?));
    joint_place(g, &r, &g.t(&kind)?)?;
    log(lg, g.tw("joint.done", &[("what", g.t(&kind)?)])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn joint_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let init = joint_load(&g);
    with_tool(&g, &init)?;
    let g2 = g.clone();
    crate::joint::open_joint_dialog(&joint_texts(&g)?, &stringify(&init)?, func(move |j| joint_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Regal (shelfGen.ts)

const SHELF_KEY: &str = "cnc_craft_shelf";
fn shelf_def() -> JsValue {
    defobj(&[
        ("width", 600.into()),
        ("height", 800.into()),
        ("depth", 250.into()),
        ("shelves", 4.into()),
        ("thickness", 18.into()),
        ("bottom", 80.into()),
        ("top", 30.into()),
        ("overhang", 20.into()),
        ("clearance", 0.3.into()),
        ("tool", 6.into()),
        ("relief", "dogbone".into()),
        ("feet", true.into()),
    ])
}
fn shelf_load(g: &G) -> JsValue {
    load_with(g, SHELF_KEY, shelf_def, |s, o| {
        take_nums(s, o, &["width", "height", "depth", "shelves", "thickness", "bottom", "top", "overhang", "clearance"], false)?;
        g.take_enum(s, o, "relief", "RELIEFS")?;
        take_bool(s, o, "feet")
    })
}
fn shelf_texts(g: &G) -> R<String> {
    g.texts(
        &ks(&[
            "shelf.title", "shelf.desc", "shelf.width", "shelf.height", "shelf.depth", "shelf.shelves", "shelf.thickness", "shelf.bottom",
            "shelf.top", "shelf.overhang", "shelf.clearance", "joint.tool", "joint.relief", "joint.relief.dogbone", "joint.relief.none",
            "shelf.feet", "shelf.info", "shelf.how", "shelf.warnBed", "shelf.place", "dlg.cancel", "shelf.warnFeet", "shelf.warnSpacing",
            "shelf.warnEdge", "shelf.warnOverhang", "shelf.warnTool", "shelf.warnNoRelief",
        ]),
        "shelf",
    )
}
/// Teile in Reihen (Bettbreite), zusammen mittig – passt es nicht, ab der linken unteren Ecke
fn shelf_place(g: &G, r: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let parts = pget(r, "parts")?;
    let lay = g.c("layoutParts", &[parts.clone(), bw.into()])?;
    let ox = Math::max(0.0, (bw - jnum(&pget(&lay, "w")?)) / 2.0);
    let oy = Math::max(0.0, (bh - jnum(&pget(&lay, "h")?)) / 2.0);
    let cut_l = g.cut_layer()?;
    let k = g.mm();
    let lat = pget(&lay, "at")?;
    let made = Array::new();
    for (i, p) in items(&parts)?.iter().enumerate() {
        let (ax, ay) = pxy(&at(&lat, i as u32)?)?;
        // (x + ax + ox) wie im alten Fenster: erst ax, dann ox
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
        let gid: JsValue = format!("shelf-{}", g.new_id()?).into();
        let side = pget(&p, "kind")? == JsValue::from("side");
        let source = slice(&g.t(if side { "shelf.side" } else { "shelf.board" })?, 40);
        for s in g.to_shapes(out.into(), layer_of(&cut_l))?.iter() {
            made.push(&spread_with(&s, &[("groupId", gid.clone()), ("source", source.clone())]));
        }
    }
    g.commit(&made)
}
fn shelf_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(SHELF_KEY, &o)?;
    shelf_place(g, &r)?;
    log(lg, g.tw("shelf.done", &[("n", len(&pget(&r, "parts")?)?.into())])?)?;
    done(dn)
}
#[wasm_bindgen]
pub fn shelf_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let init = shelf_load(&g);
    with_tool(&g, &init)?;
    let (bw, bh) = g.bed()?;
    let g2 = g.clone();
    crate::shelf::open_shelf_dialog(&shelf_texts(&g)?, &stringify(&init)?, bw, bh, func(move |j| shelf_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== Maßstab, Winkelmesser, Uhr (scaleGen.ts)

const SCALE_KEY: &str = "cnc_craft_scale";
fn scale_def() -> JsValue {
    defobj(&[
        ("kind", "ruler".into()),
        ("unit", "mm".into()),
        ("length", 150.into()),
        ("width", 25.into()),
        ("holeD", 6.into()),
        ("radius", 60.into()),
        ("diameter", 200.into()),
        ("numerals", "arabic".into()),
        ("centerHole", 8.into()),
        ("textH", 3.into()),
    ])
}
fn scale_load(g: &G) -> JsValue {
    load_with(g, SCALE_KEY, scale_def, |s, o| {
        take_nums(s, o, &["length", "width", "holeD", "radius", "diameter", "centerHole", "textH"], false)?;
        g.take_enum(s, o, "kind", "SCALE_KINDS")?;
        g.take_enum(s, o, "numerals", "NUMERALS")?;
        let u = pget(s, "unit")?;
        if u == JsValue::from("mm") || u == JsValue::from("inch") {
            set(o, "unit", u);
        }
        Ok(())
    })
}
fn scale_texts(g: &G) -> R<String> {
    let mut k = ks(&[
        "scale.title", "scale.desc", "scale.kind", "scale.unit", "scale.inch", "scale.length", "scale.width", "scale.holeD", "scale.radius",
        "scale.diameter", "scale.numerals", "scale.centerHole", "scale.textH", "scale.info", "scale.warnNarrow", "scale.warnHole",
        "scale.warnBig", "scale.place", "dlg.cancel",
    ]);
    k.extend(g.keys_of("SCALE_KINDS", "scale.kind."));
    k.extend(g.keys_of("NUMERALS", "scale.numerals."));
    g.texts(&k, "scale")
}
async fn scale_place(g: &G, r: &JsValue, name: &JsValue) -> R<()> {
    g.c("app", &[])?;
    let (bw, bh) = g.bed()?;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let outline = pget(r, "outline")?;
    for q in items(&outline)?.iter() {
        let (x, y) = pxy(&q)?;
        x0 = Math::min(x0, x);
        x1 = Math::max(x1, x);
        y0 = Math::min(y0, y);
        y1 = Math::max(y1, y);
    }
    let dx = bw / 2.0 - (x0 + x1) / 2.0;
    let dy = bh / 2.0 - (y0 + y1) / 2.0;
    let k = g.mm();
    let lines = g.line_layers(true)?;
    let cut_l = lines.get(0);
    let mark_l = if lines.length() == 0 { JsValue::UNDEFINED } else { lines.get(lines.length() - 1) };
    let gid: JsValue = format!("scale-{}", g.new_id()?).into();
    let source = slice(name, 40);
    let cut = extra(&cut_l, &[("groupId", gid.clone()), ("source", source.clone())]);
    let mark = extra(&mark_l, &[("millingDepth", (-0.3).into()), ("isScore", true.into()), ("groupId", gid), ("source", source)]);
    let made = Array::new();
    for tk in items(&pget(r, "ticks")?)?.iter() {
        made.push(&g.poly(px(&tk, dx, dy, k)?, false.into(), "on-line", &mark)?);
    }
    // Zahlen: jede Zeichenfolge einmal nachzeichnen, dann je Stelle verschieben und drehen
    let mut cache: HashMap<String, JsValue> = HashMap::new();
    for l in items(&pget(r, "labels")?)?.iter() {
        let key = format!("{}|{}", jstr(&get(&l, "text")), jstr(&get(&l, "h")));
        let tr = match cache.get(&key) {
            Some(t) if t.is_truthy() => t.clone(),
            _ => {
                let tp = defobj(&[
                    ("text", get(&l, "text")),
                    ("font", "".into()),
                    ("heightMm", get(&l, "h")),
                    ("bold", false.into()),
                    ("italic", false.into()),
                    ("align", "left".into()),
                    ("lineSpacing", 170.into()),
                    ("letterSpacing", 0.into()),
                ]);
                let t = JsFuture::from(Promise::resolve(&g.c("traceSingleLine", &[tp])?)).await?;
                cache.insert(key, t.clone());
                t
            }
        };
        let ang = jnum(&get(&l, "angle"));
        let (c, s) = (Math::cos(ang), Math::sin(ang));
        let cw = jnum(&pget(&tr, "width")?) / 2.0;
        let ch = jnum(&pget(&tr, "height")?) / 2.0;
        let (lx, ly) = (jnum(&get(&l, "x")), jnum(&get(&l, "y")));
        let closed = pget(&tr, "closed")?;
        for (i, lp) in items(&pget(&tr, "loops")?)?.iter().enumerate() {
            let pts = Array::new();
            for q in items(&lp)?.iter() {
                let x = jnum(&get(&q, "x")) - cw;
                let y = jnum(&get(&q, "y")) - ch;
                pts.push(&xy(lx + x * c - y * s, ly + x * s + y * c));
            }
            if pts.length() >= 2 {
                let ci = if closed.is_null() || closed.is_undefined() { JsValue::UNDEFINED } else { at(&closed, i as u32)? };
                let ci = if ci.is_null() || ci.is_undefined() { false.into() } else { ci };
                made.push(&g.poly(px(&pts.into(), dx, dy, k)?, ci, "on-line", &mark)?);
            }
        }
    }
    for h in items(&pget(r, "holes")?)?.iter() {
        made.push(&g.poly(px(&drop_last(&h)?.into(), dx, dy, k)?, true.into(), "inside", &cut)?);
    }
    made.push(&g.poly(px(&drop_last(&outline)?.into(), dx, dy, k)?, true.into(), "outside", &cut)?);
    g.commit(&made)
}
async fn scale_finish(g: G, o: JsValue, r: JsValue, lg: JsValue, dn: JsValue) -> R<()> {
    let kind = format!("scale.kind.{}", jstr(&pget(&o, "kind")?));
    scale_place(&g, &r, &g.t(&kind)?).await?;
    let w = fnum(jnum(&pget(&r, "w")?), 1);
    let h = fnum(jnum(&pget(&r, "h")?), 1);
    log(&lg, g.tw("scale.done", &[("what", g.t(&kind)?), ("w", w.into()), ("h", h.into())])?)?;
    done(&dn)
}
fn scale_insert(g: &G, json: &str, lg: &JsValue, dn: &JsValue) -> R<()> {
    let (o, r) = parse(json)?;
    g.save(SCALE_KEY, &o)?;
    let (g, lg, dn) = (g.clone(), lg.clone(), dn.clone());
    spawn_local(async move {
        if let Err(e) = scale_finish(g, o, r, lg, dn).await {
            web_sys::console::error_1(&e);
        }
    });
    Ok(())
}
#[wasm_bindgen]
pub fn scale_gen_open(host: JsValue, lg: JsValue, dn: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let g2 = g.clone();
    crate::scale::open_scale_dialog(&scale_texts(&g)?, &stringify(&scale_load(&g))?, func(move |j| scale_insert(&g2, &j, &lg, &dn)))
}

// ===================================================================== für den Vergleichstest

#[wasm_bindgen]
pub fn gens1_load(which: &str, host: JsValue) -> JsValue {
    let g = G(host);
    match which {
        "vent" => vent_load(&g),
        "mandala" => mand_load(&g),
        "hinge" => hinge_load(&g),
        "joint" => joint_load(&g),
        "shelf" => shelf_load(&g),
        _ => scale_load(&g),
    }
}
#[wasm_bindgen]
pub fn gens1_texts(which: &str, host: JsValue) -> Result<String, JsValue> {
    let g = G(host);
    match which {
        "vent" => vent_texts(&g),
        "mandala" => mand_texts(&g),
        "hinge" => hinge_texts(&g),
        "joint" => joint_texts(&g),
        "shelf" => shelf_texts(&g),
        _ => scale_texts(&g),
    }
}
/// „Aufs Bett“ (Maßstab: gibt ein Versprechen zurück, das nach dem Einfügen erfüllt ist)
#[wasm_bindgen]
pub fn gens1_insert(which: &str, host: JsValue, json: &str, lg: JsValue, dn: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    match which {
        "vent" => vent_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "mandala" => mand_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "hinge" => hinge_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "joint" => joint_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        "shelf" => shelf_insert(&g, json, &lg, &dn).map(|_| JsValue::UNDEFINED),
        _ => {
            let (o, r) = parse(json)?;
            g.save(SCALE_KEY, &o)?;
            Ok(wasm_bindgen_futures::future_to_promise(async move { scale_finish(g, o, r, lg, dn).await.map(|_| JsValue::UNDEFINED) }).into())
        }
    }
}
#[wasm_bindgen]
pub fn gens1_with_tool(host: JsValue, init: JsValue) -> Result<(), JsValue> {
    with_tool(&G(host), &init)
}
