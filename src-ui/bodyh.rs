//! FENSTER „3D-KÖRPER“: ABLAUF IN RUST – vorher src/ui/bodyDialog.ts.
//!
//! Geschlossene Formen auswählen → „Auswahl hochziehen“: ein neuer Schritt in der Zeitleiste. Jeder Schritt nimmt die
//! Fläche dazu (Aufbauen) oder weg (Ausschneiden), ab einer Höhe um eine Höhe (negativ = nach unten). Vorschlag:
//! der erste Schritt baut die Platte in Materialdicke auf, jeder weitere schneidet 5 mm von der Oberkante aus.
//! Die Schritte hängen an der ersten Profil-Form (s.feat3d) – sie werden mit dem Projekt gespeichert, sind Teil von
//! Rückgängig und folgen jeder Änderung der Skizze. Speichern als binäres STL (Pfad aus dem Dialog, danach nie verändern).
//! Das Fenster zeichnet body.rs; Flächen, Körper, Fräsplan, Vorschau und STL kommen über den host (body3d.ts, solid.ts …).
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1, fr2};
use js_sys::{Array, Function, Map, Object, Promise, Reflect, Set};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn s(v: &str) -> JsValue {
    v.into()
}
fn pf(v: &str) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"parseFloat".into()).unwrap().unchecked_into();
    jnum(&f.call1(&JsValue::NULL, &v.into()).unwrap_or(JsValue::from(f64::NAN)))
}
/// `text.replace(",", ".")` (nur das erste Komma)
fn comma(v: &JsValue) -> R<String> {
    Ok(jstr(&mc(v, "replace", &[s(","), s(".")])?))
}
/// `String(+v.toFixed(n))`
fn fixed(v: &JsValue, n: u32) -> R<JsValue> {
    Ok(jstr(&jnum(&mc(v, "toFixed", &[n.into()])?).into()).into())
}
/// `+v.toFixed(n)`
fn round_to(v: &JsValue, n: u32) -> R<f64> {
    Ok(jnum(&mc(v, "toFixed", &[n.into()])?))
}
fn shapes(g: &G) -> R<JsValue> {
    pget(&g.c("app", &[])?, "shapes")
}
fn by_id(g: &G) -> R<Map> {
    let m = Map::new();
    for x in items(&shapes(g)?)?.iter() {
        m.set(&get(&x, "id"), &x);
    }
    Ok(m)
}
fn closed(g: &G, x: &JsValue) -> R<bool> {
    Ok(g.c("isClosedShape", &[x.clone()])?.is_truthy())
}
fn log(f: &JsValue, m: JsValue) -> R<()> {
    fcall(f, &JsValue::NULL, &[m], "log").map(|_| ())
}

/// Alle Schritte der Zeichnung in ihrer Reihenfolge: [{f, owner}]
fn all_features(g: &G) -> R<Array> {
    let out = Array::new();
    for x in items(&shapes(g)?)?.iter() {
        let fs = get(&x, "feat3d");
        if fs.is_truthy() {
            for f in items(&fs)?.iter() {
                out.push(&obj(&[("f", f), ("owner", x.clone())]));
            }
        }
    }
    let cmp = Closure::<dyn Fn(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| jnum(&get(&get(&a, "f"), "seq")) - jnum(&get(&get(&b, "f"), "seq")));
    mc(&out, "sort", &[cmp.as_ref().clone()])?;
    Ok(out)
}
fn active(all: &Array) -> Vec<JsValue> {
    all.iter().filter(|e| !get(&get(e, "f"), "off").is_truthy()).collect()
}

/// Schritt → Fläche und Höhen (fehlende Profil-Formen fallen weg)
fn eval_feat(g: &G, f: &JsValue, by_id: &Map) -> R<JsValue> {
    let prof = pget(f, "profile")?;
    let sh = Array::new();
    for id in items(&prof)?.iter() {
        let x = by_id.get(&id);
        if x.is_truthy() && closed(g, &x)? {
            sh.push(&x);
        }
    }
    let (z0, z1) = z_range(jnum(&get(f, "z0")), jnum(&get(f, "h")));
    let edge = get(f, "edge");
    let edge = if edge.is_truthy() && jnum(&get(&edge, "size")) > 0.0 {
        edge
    } else {
        JsValue::UNDEFINED
    };
    let region = if sh.length() > 0 {
        g.c("regionOf", &[sh.clone().into()])?
    } else {
        Array::new().into()
    };
    Ok(obj(&[
        ("op", get(f, "op")),
        ("z0", z0.into()),
        ("z1", z1.into()),
        ("region", region),
        ("missing", (len(&prof)? - sh.length() as f64).into()),
        ("edge", edge),
    ]))
}
/// Von–bis in mm (unten zuerst); Höhe h nach oben oder (h < 0) nach unten
fn z_range(z0: f64, h: f64) -> (f64, f64) {
    if h >= 0.0 {
        (z0, z0 + h)
    } else {
        (z0 + h, z0)
    }
}
fn eval_all(g: &G, list: &[JsValue], by_id: &Map) -> R<Array> {
    let out = Array::new();
    for e in list {
        out.push(&eval_feat(g, &get(e, "f"), by_id)?);
    }
    Ok(out)
}
fn body_now_of(g: &G) -> R<JsValue> {
    let by = by_id(g)?;
    let feats = eval_all(g, &active(&all_features(g)?), &by)?;
    g.c("bodyShells", &[feats.into()])
}

/// Alle Schritte (für design3d.ts)
#[wasm_bindgen]
pub fn body_all_features(host: JsValue) -> Result<Array, JsValue> {
    all_features(&G(host))
}
/// Der Körper aus allen eingeschalteten Schritten (für design3d.ts)
#[wasm_bindgen]
pub fn body_now(host: JsValue) -> Result<JsValue, JsValue> {
    body_now_of(&G(host))
}

/// Neuer Schritt aus der Auswahl: erster = Aufbauen in Materialdicke, sonst Ausschneiden 5 mm ab Oberkante
fn add_from_selection(g: &G, lg: &JsValue) -> R<bool> {
    let sel: Vec<JsValue> = {
        let mut v = vec![];
        for x in items(&g.c("selectedShapes", &[])?)?.iter() {
            if closed(g, &x)? {
                v.push(x);
            }
        }
        v
    };
    if sel.is_empty() {
        log(lg, g.t("body.selectClosed")?)?;
        return Ok(false);
    }
    let all = all_features(g)?;
    let by = by_id(g)?;
    let top = jnum(&g.c("topOf", &[eval_all(g, &active(&all), &by)?.into()])?);
    let st = g.c("getStock", &[])?;
    let tk = jnum(&get(&st, "thick"));
    let thick = if tk > 0.0 { jnum(&get(&g.c("getStock", &[])?, "thick")) } else { 10.0 };
    let join = !(all.length() > 0 && top > 0.0);
    let seq = if all.length() > 0 {
        let mut m = f64::NEG_INFINITY;
        for e in all.iter() {
            let v = jnum(&get(&get(&e, "f"), "seq"));
            m = if v.is_nan() || m.is_nan() { f64::NAN } else { m.max(v) };
        }
        m
    } else {
        0.0
    };
    let profile = Array::new();
    for x in &sel {
        profile.push(&get(x, "id"));
    }
    let f = obj(&[
        ("id", format!("f-{}", jstr(&g.c("newId", &[])?)).into()),
        ("seq", (seq + 1.0).into()),
        ("op", s(if join { "join" } else { "cut" })),
        ("z0", (if join { 0.0 } else { top }).into()),
        ("h", (if join { thick } else { -(5f64.min(top)) }).into()),
        ("profile", profile.into()),
    ]);
    let owner = &sel[0];
    let old = get(owner, "feat3d");
    let next = if old.is_truthy() { Array::from(&old) } else { Array::new() };
    next.push(&f);
    set(owner, "feat3d", next);
    log(
        lg,
        g.tw(if join { "body.addedJoin" } else { "body.addedCut" }, &[("n", (sel.len() as f64).into())])?,
    )?;
    Ok(true)
}

/// Formen, die zu keinem Schritt mehr gehören, werden wieder normal gefräst
fn release_sketch(g: &G) -> R<()> {
    let used = Set::new(&JsValue::UNDEFINED);
    for e in all_features(g)?.iter() {
        let p = get(&get(&e, "f"), "profile");
        if Array::is_array(&p) {
            for id in items(&p)?.iter() {
                used.add(&id);
            }
        } else {
            used.add(&p);
        }
    }
    for x in items(&shapes(g)?)?.iter() {
        if get(&x, "noMill").is_truthy() && !used.has(&get(&x, "id")) {
            let _ = Reflect::delete_property(x.unchecked_ref::<Object>(), &"noMill".into());
        }
    }
    Ok(())
}

/// Fräsformen aus dem Körper erzeugen (Rechnung: millPlan). Oberkante auf Z 0, vorherige Fräsformen (from3d) werden ersetzt,
/// die Skizzen-Formen werden „nicht fräsen“ (noMill). Erhebungen: Inseln gelten nur für ihre eigene Tasche (islandFor)
async fn make_mill_shapes(g: &G, lg: &JsValue) -> R<bool> {
    let st = g.c("app", &[])?;
    let entries = active(&all_features(g)?);
    let by = by_id(g)?;
    let feats = eval_all(g, &entries, &by)?;
    let plan = aw(g.c("bodyPlan", &[feats.into()])?).await?;
    let ops = items(&pget(&plan, "ops")?)?;
    if ops.length() == 0 {
        log(lg, g.t("body.millNone")?)?;
        return Ok(false);
    }
    let gid: JsValue = format!("grp-3d-{}", jstr(&g.c("newId", &[])?)).into();
    // Fasen: V-Fräser aus der Bibliothek (der erste passende), sonst Hinweis
    let cone = g.v("CONE_TYPES");
    let mut vbit = JsValue::UNDEFINED;
    for tl in items(&g.c("getTools", &[])?)?.iter() {
        let ty = get(&tl, "type");
        let a = get(&tl, "angle");
        let an = jnum(&a);
        if mc(&cone, "includes", &[ty.clone()])?.is_truthy() && an > 0.0 && an < 180.0 && ty != s("drill") && ty != s("spotdrill") {
            vbit = tl;
            break;
        }
    }
    let k = jnum(&g.v("MM_TO_PIXEL"));
    let made = Array::new();
    for o in ops.iter() {
        let ring = Array::new();
        for p in items(&pget(&o, "ring")?)?.iter() {
            ring.push(&obj(&[("x", (jnum(&at(&p, 0)?) * k).into()), ("y", (jnum(&at(&p, 1)?) * k).into())]));
        }
        let mode = get(&o, "mode");
        let extra = if mode == s("chamfer") {
            let w = get(&o, "width");
            let wv = if w.is_truthy() { w.clone() } else { 1.into() };
            let e = obj(&[
                ("groupId", gid.clone()),
                ("millingDepth", (-round_to(&wv, 4)?).into()),
                ("from3d", true.into()),
                ("chamferW", w),
                ("chamferSide", get(&o, "side")),
            ]);
            if vbit.is_truthy() {
                set(&e, "toolId", get(&vbit, "id"));
            }
            e
        } else {
            obj(&[
                ("groupId", gid.clone()),
                ("millingDepth", (-round_to(&pget(&o, "depth")?, 4)?).into()),
                ("from3d", true.into()),
            ])
        };
        made.push(&g.c("createPolyline", &[ring.into(), true.into(), mode, extra])?);
    }
    let by_key = Map::new();
    for (i, o) in ops.iter().enumerate() {
        let key = get(&o, "key");
        if key.is_truthy() {
            by_key.set(&key, &get(&made.get(i as u32), "id"));
        }
    }
    for (i, o) in ops.iter().enumerate() {
        let isl = get(&o, "islandOf");
        if isl.is_truthy() && by_key.has(&isl) {
            set(&made.get(i as u32), "islandFor", Array::of1(&by_key.get(&isl)));
        }
    }
    let sketch = Set::new(&JsValue::UNDEFINED);
    for e in &entries {
        for id in items(&get(&get(e, "f"), "profile"))?.iter() {
            sketch.add(&id);
        }
    }
    let next = Array::new();
    for x in items(&pget(&st, "shapes")?)?.iter() {
        if !get(&x, "from3d").is_truthy() {
            next.push(&x);
        }
    }
    for x in made.iter() {
        next.push(&x);
    }
    set(&st, "shapes", next.clone());
    for x in next.iter() {
        if sketch.has(&get(&x, "id")) {
            set(&x, "noMill", true);
        }
    }
    let ids = Array::new();
    for x in made.iter() {
        ids.push(&get(&x, "id"));
    }
    set(&st, "selectedShapeIds", ids);
    let tk = jnum(&get(&g.c("getStock", &[])?, "thick"));
    let thick = if tk.is_nan() { 0.0 } else { tk };
    let height = pget(&plan, "height")?;
    let h = round_to(&height, 2)?;
    log(lg, g.tw("body.millDone", &[("n", made.length().into()), ("h", h.into())])?)?;
    if thick > 0.0 && (thick - jnum(&height)).abs() > 0.01 {
        log(lg, g.tw("body.millThick", &[("h", h.into()), ("t", thick.into())])?)?;
    }
    for (k, key) in [("inner", "body.millInner"), ("raised", "body.millRaisedOk")] {
        let v = get(&plan, k);
        if v.is_truthy() {
            log(lg, g.tw(key, &[("n", v)])?)?;
        }
    }
    let chamfers = ops.iter().filter(|o| get(o, "mode") == s("chamfer")).count();
    if chamfers > 0 {
        let name = if vbit.is_truthy() { get(&vbit, "name") } else { JsValue::UNDEFINED };
        let name = if name.is_truthy() { name } else { s("") };
        let key = if vbit.is_truthy() { "body.millChamfer" } else { "body.millChamferNoTool" };
        log(lg, g.tw(key, &[("n", (chamfers as f64).into()), ("tool", name)])?)?;
    }
    for (k, key) in [("rounds", "body.millRounds"), ("edgeLow", "body.millEdgeLow")] {
        let v = get(&plan, k);
        if v.is_truthy() {
            log(lg, g.tw(key, &[("n", v)])?)?;
        }
    }
    Ok(true)
}

struct Ctl {
    g: G,
    log: JsValue,
    redraw: JsValue,
    shells: RefCell<JsValue>,
    first: Cell<bool>,
    entries: RefCell<Vec<JsValue>>,
    viewer: RefCell<JsValue>,
    cb: RefCell<JsValue>,
}
impl Ctl {
    fn tell(&self, k: &str, v: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(&obj(&[(k, v)]))?.into()], "cb").map(|_| ())
    }
    fn rebuild(&self) -> R<()> {
        let g = &self.g;
        let shells = body_now_of(g)?;
        *self.shells.borrow_mut() = shells.clone();
        let v3 = self.viewer.borrow().clone();
        let ok = !v3.is_null() && !v3.is_undefined() && get(&v3, "ok").is_truthy();
        if ok {
            mc(&v3, "setMeshes", &[g.c("shellMeshes", &[shells.clone()])?, (!self.first.get()).into()])?;
        }
        self.first.set(false);
        let b = g.c("shellBounds", &[shells.clone()])?;
        let by = by_id(g)?;
        let v = jnum(&g.c("volume", &[eval_all(g, &active(&all_features(g)?), &by)?.into()])?);
        let info = if !ok {
            g.t("v3d.noGl")?
        } else if b.is_truthy() {
            let d = |a: &str, c: &str| -> R<JsValue> { mc(&(jnum(&get(&b, a)) - jnum(&get(&b, c))).into(), "toFixed", &[1.into()]) };
            let vol = mc(&(v / 1000.0).into(), "toFixed", &[1.into()])?;
            g.tw("body.info", &[("w", d("x1", "x0")?), ("d", d("y1", "y0")?), ("h", d("z1", "z0")?), ("v", vol)])?
        } else {
            g.t("body.empty")?
        };
        let none = len(&shells)? == 0.0;
        let st = obj(&[
            ("info", info),
            ("stlOff", none.into()),
            ("millOff", (none || !g.c("isMill", &[])?.is_truthy()).into()),
        ]);
        self.tell("status", st)?;
        fcall(&self.redraw, &JsValue::NULL, &[], "redraw")?;
        Ok(())
    }
    fn list(&self) -> R<()> {
        let g = &self.g;
        let by = by_id(g)?;
        let all: Vec<JsValue> = all_features(g)?.iter().collect();
        let rows = Array::new();
        for (i, e) in all.iter().enumerate() {
            let f = get(e, "f");
            let ev = eval_feat(g, &f, &by)?;
            let missing = jnum(&get(&ev, "missing"));
            let mut hint = jstr(&g.tw("body.profile", &[("n", (len(&get(&f, "profile"))? - missing).into())])?);
            if missing != 0.0 && !missing.is_nan() {
                hint += &format!(" · ⚠ {}", jstr(&g.tw("body.missing", &[("n", missing.into())])?));
            }
            if len(&get(&ev, "region"))? == 0.0 {
                hint += &format!(" · ⚠ {}", jstr(&g.t("body.noArea")?));
            }
            let edge = get(&f, "edge");
            let kind = if edge.is_truthy() { get(&edge, "kind") } else { JsValue::UNDEFINED };
            let size = if edge.is_truthy() { get(&edge, "size") } else { JsValue::UNDEFINED };
            rows.push(&obj(&[
                ("no", ((i + 1) as f64).into()),
                ("on", (!get(&f, "off").is_truthy()).into()),
                ("op", get(&f, "op")),
                ("z0", fixed(&get(&f, "z0"), 3)?),
                ("h", fixed(&get(&f, "h"), 3)?),
                ("edge", if kind.is_truthy() { kind } else { s("") }),
                ("esize", fixed(&(if size.is_truthy() { size } else { 1.into() }), 3)?),
                ("hint", hint.into()),
            ]));
        }
        *self.entries.borrow_mut() = all;
        self.tell("rows", rows.into())
    }
    fn feat(&self, i: &JsValue) -> Option<JsValue> {
        let i = i.as_f64()?;
        if i < 0.0 || i.fract() != 0.0 {
            return None;
        }
        let e = self.entries.borrow().get(i as usize).cloned()?;
        Some(get(&e, "f"))
    }
    async fn stl(&self) -> R<()> {
        let g = &self.g;
        if len(&self.shells.borrow())? == 0.0 {
            return Ok(());
        }
        let run = async {
            let ext = Array::of1(&s("stl"));
            let o = obj(&[
                ("title", g.t("body.saveTitle")?),
                ("defaultPath", s("cnc-craft-body.stl")),
                ("filters", Array::of1(&obj(&[("name", s("STL")), ("extensions", ext.into())])).into()),
            ]);
            let p = aw(g.c("save", &[o])?).await?;
            if !p.is_truthy() {
                return Ok(());
            }
            let by = by_id(g)?;
            let feats = g.c("featsForRust", &[eval_all(g, &active(&all_features(g)?), &by)?.into()])?;
            let shells = self.shells.borrow().clone();
            let out = aw(g.c("solidInRust", &[obj(&[("op", s("body")), ("feats", feats)]), shells])?).await?;
            let data = g.c("stlBinary", &[out])?;
            let ps: JsValue = jstr(&p).into();
            aw(g.c("writeFile", &[ps.clone(), data.clone()])?).await?;
            log(&self.log, g.tw("stl.saved", &[("n", ((len(&data)? - 84.0) / 50.0).into()), ("p", ps)])?)?;
            R::Ok(())
        };
        if let Err(e) = run.await {
            log(&self.log, format!("{} {}", jstr(&g.t("log.error")?), jstr(&e)).into())?;
        }
        Ok(())
    }
}

/// Fenster öffnen; add_selection: die ausgewählten geschlossenen Formen gleich als neuen Schritt anlegen
#[wasm_bindgen]
pub fn body_dialog_open(host: JsValue, lg: JsValue, add_selection: bool, redraw: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        if add_selection && !add_from_selection(&g, &lg)? {
            if all_features(&g)?.length() == 0 {
                return Ok(());
            }
        } else if !add_selection && all_features(&g)?.length() == 0 {
            let mut any = false;
            for x in items(&g.c("selectedShapes", &[])?)?.iter() {
                if closed(&g, &x)? {
                    any = true;
                    break;
                }
            }
            if !any {
                log(&lg, g.t("body.none")?)?;
                return Ok(());
            }
        }
        // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
        aw(JsValue::UNDEFINED).await?;
        open(g, lg, redraw)
    })
}

fn open(g: G, lg: JsValue, redraw: JsValue) -> R<()> {
    let doc = web_sys::window().unwrap().document().unwrap();
    if let Some(e) = doc.get_element_by_id("body-dialog-overlay") {
        e.remove();
    }
    let texts: JsValue = Object::new().into();
    let mut keys: Vec<String> = items(&g.c("keysWithPrefix", &[s("body.")])?)?.iter().map(|k| jstr(&k)).collect();
    keys.push("dlg.close".into());
    for k in &keys {
        set(&texts, k, g.t(k)?);
    }
    let mut add_off = true;
    for x in items(&g.c("selectedShapes", &[])?)?.iter() {
        if closed(&g, &x)? {
            add_off = false;
            break;
        }
    }
    let c = Rc::new(Ctl {
        g,
        log: lg,
        redraw,
        shells: RefCell::new(Array::new().into()),
        first: Cell::new(true),
        entries: RefCell::new(vec![]),
        viewer: RefCell::new(JsValue::NULL),
        cb: RefCell::new(JsValue::NULL),
    });
    let x = c.clone();
    let bind = fr1(move |f| {
        *x.cb.borrow_mut() = f;
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let start = fr0(move || {
        let doc = web_sys::window().unwrap().document().unwrap();
        if let Some(cv) = doc.get_element_by_id("body-cv") {
            let cls: Function = x.g.v("Viewer3D").unchecked_into();
            *x.viewer.borrow_mut() = Reflect::construct(&cls, &Array::of1(&cv))?;
        }
        x.list()?;
        x.rebuild()?;
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let on = fr2(move |i, b| {
        let Some(f) = x.feat(&i) else { return Ok(JsValue::UNDEFINED) };
        let off = if b.is_truthy() { JsValue::UNDEFINED } else { true.into() };
        set(&f, "off", off.clone());
        if !off.is_truthy() {
            let _ = Reflect::delete_property(f.unchecked_ref::<Object>(), &"off".into());
        }
        x.rebuild()?;
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let op = fr2(move |i, v| {
        let Some(f) = x.feat(&i) else { return Ok(JsValue::UNDEFINED) };
        set(&f, "op", v);
        x.rebuild()?;
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let num = Closure::<dyn Fn(JsValue, JsValue, JsValue) -> R<JsValue>>::new(move |i: JsValue, key: JsValue, text: JsValue| {
        let f = x.feat(&i);
        let v = pf(&comma(&text)?);
        if let Some(f) = f {
            if v.is_finite() && (key != s("h") || v != 0.0) {
                set(&f, &jstr(&key), v);
                x.rebuild()?;
            }
        }
        Ok(JsValue::UNDEFINED)
    })
    .into_js_value();
    let x = c.clone();
    let edge = Closure::<dyn Fn(JsValue, JsValue, JsValue) -> R<JsValue>>::new(move |i: JsValue, kind: JsValue, size_text: JsValue| {
        let Some(f) = x.feat(&i) else { return Ok(false.into()) };
        let size = pf(&comma(&size_text)?);
        if !kind.is_truthy() {
            let _ = Reflect::delete_property(f.unchecked_ref::<Object>(), &"edge".into());
        } else {
            set(
                &f,
                "edge",
                obj(&[("kind", kind), ("size", (if size.is_finite() && size > 0.0 { size } else { 1.0 }).into())]),
            );
        }
        x.rebuild()?;
        Ok(get(&f, "edge").is_truthy().into())
    })
    .into_js_value();
    let x = c.clone();
    let del = fr1(move |i| {
        let e = i
            .as_f64()
            .filter(|i| *i >= 0.0 && i.fract() == 0.0)
            .and_then(|i| x.entries.borrow().get(i as usize).cloned());
        let Some(e) = e else { return Ok(JsValue::UNDEFINED) };
        let (owner, f) = (get(&e, "owner"), get(&e, "f"));
        let keep = Array::new();
        for y in items(&get(&owner, "feat3d"))?.iter() {
            if y != f {
                keep.push(&y);
            }
        }
        let empty = keep.length() == 0;
        set(&owner, "feat3d", keep);
        if empty {
            let _ = Reflect::delete_property(owner.unchecked_ref::<Object>(), &"feat3d".into());
        }
        release_sketch(&x.g)?;
        x.g.c("checkpoint", &[])?;
        x.list()?;
        x.rebuild()?;
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let add = fr0(move || {
        if add_from_selection(&x.g, &x.log)? {
            x.g.c("checkpoint", &[])?;
            x.list()?;
            x.rebuild()?;
        }
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let mill = fr0(move || {
        let x = x.clone();
        let _ = go(async move {
            if make_mill_shapes(&x.g, &x.log).await? {
                x.g.c("checkpoint", &[])?;
                fcall(&x.redraw, &JsValue::NULL, &[], "redraw")?;
            }
            Ok(())
        });
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let stl = fr0(move || {
        let x = x.clone();
        let _ = go(async move { x.stl().await });
        Ok(JsValue::UNDEFINED)
    });
    let x = c.clone();
    let close = fr0(move || {
        let v = x.viewer.borrow().clone();
        if !v.is_null() && !v.is_undefined() {
            mc(&v, "destroy", &[])?;
        }
        x.g.c("checkpoint", &[])?;
        Ok(JsValue::UNDEFINED)
    });
    let host = obj(&[
        ("bind", bind),
        ("start", start),
        ("on", on),
        ("op", op),
        ("num", num),
        ("edge", edge),
        ("del", del),
        ("add", add),
        ("mill", mill),
        ("stl", stl),
        ("close", close),
    ]);
    crate::body::open_body(&stringify(&texts)?, &stringify(&obj(&[("addOff", add_off.into())]))?, host)
}

#[cfg(test)]
mod tests {
    #[test]
    fn z_range_up_and_down() {
        assert_eq!(super::z_range(0.0, 10.0), (0.0, 10.0));
        assert_eq!(super::z_range(10.0, -4.0), (6.0, 10.0));
    }
}
