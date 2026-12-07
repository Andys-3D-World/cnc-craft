//! NAMEN-GENERATOR: ALLES UM DAS FENSTER HERUM IN RUST – vorher src/editor/nameGen.ts (load, rustTexts, Raster der
//! Symbole, symbolArea, textRegion, svgRings, insertName, placeName). Das Fenster selbst ist name.rs.
//!
//! Gespeicherte Werte lesen (mit den Umzügen älterer Fassungen), Texte und Symbol-Raster fürs Fenster, Schrift-Konturen
//! (Gerade/Ungerade) als Fläche, Bibliotheks-Symbole über den SVG-Pfad abtasten, eigenes SVG einlesen, und „Aufs Bett“:
//! Schnitt, Gravur, eigenes Teil und Ritzlinien als Gruppen in die Bettmitte.
//! Die Hülle (nameGen.ts) reicht Einstellungen, Übersetzungen, Schrift, SVG-Leser und Formen-Bau herein.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{fixed, get, obj, Host};
use crate::polyclip::{self, Multi, Op};
use js_sys::{Array, Function, JsString, Math, Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

type R<T> = Result<T, JsValue>;

const KEY: &str = "cnc_craft_namegen";
const NAME_SYMBOLS: [&str; 12] = ["heart", "star5", "star6", "moon", "drop", "leaf", "paw", "flower", "tree", "cloud", "bolt", "check"];

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

// ------------------------------------------------------------------ Helfer

fn h() -> JsValue {
    HOST.with(|x| x.borrow().clone()).map(|h| h.0).unwrap_or(JsValue::UNDEFINED)
}
fn hv(k: &str) -> JsValue {
    get(&h(), k)
}
fn terr(m: &str) -> JsValue {
    js_sys::TypeError::new(m).into()
}
fn fcall(f: &JsValue, this: &JsValue, args: &[JsValue], name: &str) -> R<JsValue> {
    let f: Function = f.clone().dyn_into().map_err(|_| terr(&format!("{name} is not a function")))?;
    f.apply(this, &args.iter().collect::<Array>())
}
fn c(k: &str, args: &[JsValue]) -> R<JsValue> {
    fcall(&hv(k), &JsValue::NULL, args, k)
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    fcall(&pget(o, k)?, o, args, k)
}
/// `o.k` (wirft bei null/undefined wie JS)
fn pget(o: &JsValue, k: &str) -> R<JsValue> {
    if o.is_null() || o.is_undefined() {
        return Err(terr(&format!("Cannot read properties of {} (reading '{k}')", jstr(o))));
    }
    if o.is_object() || o.is_function() {
        return Ok(Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED));
    }
    if k == "length" {
        if let Some(s) = o.dyn_ref::<JsString>() {
            return Ok(s.length().into());
        }
    }
    Ok(JsValue::UNDEFINED)
}
fn set(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(o, &k.into(), &v.into());
}
fn t(k: &str) -> R<JsValue> {
    c("t", &[k.into()])
}
fn arr_of(v: &JsValue) -> R<Array> {
    if Array::is_array(v) {
        Ok(Array::from(v))
    } else {
        Err(terr("not an array"))
    }
}
fn len(v: &JsValue) -> f64 {
    jnum(&get(v, "length"))
}
fn is_finite_num(v: &JsValue) -> bool {
    v.as_f64().is_some_and(|x| x.is_finite())
}
/// `+v || d`
fn num_or(v: &JsValue, d: f64) -> f64 {
    let x = jnum(v);
    if x.is_nan() || x == 0.0 {
        d
    } else {
        x
    }
}
fn stringify(v: &JsValue) -> R<String> {
    Ok(JSON::stringify(v)?.as_string().unwrap_or_default())
}
fn xy(x: f64, y: f64) -> JsValue {
    Array::of2(&x.into(), &y.into()).into()
}
fn multi_js(m: &Multi) -> JsValue {
    m.iter()
        .map(|p| -> JsValue { p.iter().map(|r| -> JsValue { r.iter().map(|q| xy(q[0], q[1])).collect::<Array>().into() }).collect::<Array>().into() })
        .collect::<Array>()
        .into()
}
fn multi_of(v: &JsValue) -> R<Multi> {
    serde_json::from_str(&stringify(v)?).map_err(|e| JsValue::from(js_sys::Error::new(&e.to_string())))
}
fn find_by_id(list: &JsValue, id: &JsValue) -> JsValue {
    for q in Array::from(list).iter() {
        if get(&q, "id") == *id {
            return q;
        }
    }
    JsValue::UNDEFINED
}
/// Form aus der Bibliothek oder nameIcons.ts
fn symbol(id: &JsValue) -> JsValue {
    let s = find_by_id(&hv("SHAPES"), id);
    if s.is_truthy() {
        s
    } else {
        find_by_id(&hv("NAME_ICONS"), id)
    }
}

// ------------------------------------------------------------------ Werte

fn sym(id: &JsValue, a: f64, x: f64, y: f64, s: f64, r: f64) -> JsValue {
    obj(&[("id", id.clone()), ("a", a.into()), ("x", x.into()), ("y", y.into()), ("s", s.into()), ("r", r.into())])
}
fn def() -> JsValue {
    obj(&[
        ("text", "Andreas".into()),
        ("font", "Pacifico".into()),
        ("bold", false.into()),
        ("height", 25.0.into()),
        ("spacing", 0.0.into()),
        ("connect", "baseline".into()),
        ("bar", 4.0.into()),
        ("outline", 2.5.into()),
        ("inner", "engrave".into()),
        ("syms", Array::of1(&sym(&"heart".into(), 1.0, -0.06, 0.0, 1.0, 0.0)).into()),
        ("hanger", "none".into()),
        ("holeD", 4.0.into()),
        ("score", true.into()),
        ("thicken", 0.0.into()),
        ("width", 0.0.into()),
        ("own", Array::new().into()),
    ])
}

fn load_inner() -> R<JsValue> {
    let s = c("loadSettings", &[KEY.into()])?;
    let s = if s.is_truthy() { jstr(&s) } else { "{}".to_string() };
    let raw = JSON::parse(&s)?;
    // ältere Fassung: ein Symbol vorn und eins hinten
    if !Array::is_array(&pget(&raw, "syms")?) && (!pget(&raw, "front")?.is_undefined() || !pget(&raw, "back")?.is_undefined()) {
        if !raw.is_object() {
            return Err(terr("Cannot create property 'syms'"));
        }
        let l = Array::new();
        set(&raw, "syms", &l);
        let f = pget(&raw, "front")?;
        if f.is_truthy() {
            l.push(&sym(&f, 0.0, -1.0, 0.0, 1.0, 0.0));
        }
        let b = pget(&raw, "back")?;
        if b.is_truthy() {
            l.push(&sym(&b, 1.0, -0.06, 0.0, 1.0, 0.0));
        }
    }
    // ältere Fassung: Vorlagen Kugel/Stern (jetzt im Weihnachtsschmuck-Generator) → normaler Schriftzug
    if let Some(o) = raw.dyn_ref::<Object>() {
        let _ = Reflect::delete_property(o, &"template".into());
    }
    let md = c("matchDefaults", &[def(), raw])?;
    let o: JsValue = Object::assign(&Object::assign(&Object::new(), def().unchecked_ref()), md.unchecked_ref()).into();
    let own = Array::new();
    for r in arr_of(&pget(&o, "own")?)?.iter() {
        if !Array::is_array(&r) {
            continue;
        }
        let keep = Array::new();
        for q in Array::from(&r).iter() {
            if Array::is_array(&q) && is_finite_num(&Reflect::get(&q, &0.into())?) && is_finite_num(&Reflect::get(&q, &1.into())?) {
                keep.push(&q);
            }
        }
        own.push(&keep);
    }
    set(&o, "own", &own);
    let sv = pget(&o, "syms")?;
    let syms = Array::new();
    if Array::is_array(&sv) {
        for q in Array::from(&sv).iter() {
            if !q.is_truthy() || get(&q, "id").as_string().is_none() {
                continue;
            }
            let g = |k: &str| get(&q, k);
            syms.push(&sym(
                &g("id"),
                if g("a").is_truthy() { 1.0 } else { 0.0 },
                num_or(&g("x"), 0.0),
                num_or(&g("y"), 0.0),
                num_or(&g("s"), 1.0),
                num_or(&g("r"), 0.0),
            ));
        }
    }
    set(&o, "syms", &syms);
    Ok(o)
}
fn load() -> JsValue {
    load_inner().unwrap_or_else(|_| def())
}

/// Texte für das Rust-Fenster
fn texts() -> R<String> {
    let out: JsValue = Object::new().into();
    let mut keys: Vec<JsValue> = Array::from(&c("keysWithPrefix", &["ng.".into()])?).iter().collect();
    keys.extend(["ngen.title", "text.font", "text.bold", "dlg.cancel"].iter().map(|k| JsValue::from(*k)));
    for k in keys {
        let v = c("t", &[k.clone()])?;
        let _ = Reflect::set(&out, &k, &v);
    }
    set(&out, "_icon", c("icon", &["nameGen".into(), 20.into()])?);
    stringify(&out)
}

/// Raster der Symbole für das Fenster
fn ctx() -> R<String> {
    let tiles = Array::new();
    let add = |id: JsValue, label: JsValue| {
        let s = symbol(&id);
        let d = if s.is_undefined() { JsValue::UNDEFINED } else { get(&s, "d") };
        let d = if d.is_truthy() { d } else { "".into() };
        tiles.push(&obj(&[("id", id), ("label", label), ("d", d)]));
    };
    for s in Array::from(&hv("NAME_ICONS")).iter() {
        let id = get(&s, "id");
        let label = c("t", &[format!("ng.ic.{}", jstr(&id)).into()])?;
        add(id, label);
    }
    for s in NAME_SYMBOLS {
        add(s.into(), t(&format!("sl.{s}"))?);
    }
    stringify(&obj(&[("tiles", tiles.into()), ("ownLabel", t("ng.ownSym")?)]))
}

// ------------------------------------------------------------------ Flächen

fn xor_all(rings: Vec<Vec<Vec<[f64; 2]>>>) -> R<Multi> {
    if rings.len() == 1 {
        return Ok(rings);
    }
    let geoms: Vec<Multi> = rings.into_iter().map(|p| vec![p]).collect();
    polyclip::run(Op::Xor, &geoms).map_err(|e| JsValue::from(js_sys::Error::new(&e)))
}

/// Text-Konturen (Gerade/Ungerade) als Fläche
fn text_region(tr: &JsValue) -> R<Multi> {
    let loops = arr_of(&pget(tr, "loops")?)?;
    let closed = pget(tr, "closed")?;
    let mut rings = vec![];
    for (i, l) in loops.iter().enumerate() {
        if !(len(&l) >= 3.0) {
            continue;
        }
        let ci = if closed.is_null() || closed.is_undefined() { JsValue::UNDEFINED } else { Reflect::get(&closed, &(i as u32).into()).unwrap_or(JsValue::UNDEFINED) };
        if ci.as_bool() == Some(false) {
            continue;
        }
        let ring: Vec<[f64; 2]> = Array::from(&l).iter().map(|p| [jnum(&get(&p, "x")), jnum(&get(&p, "y"))]).collect();
        rings.push(vec![ring]);
    }
    if rings.is_empty() {
        return Ok(vec![]);
    }
    xor_all(rings)
}

/// Symbol aus der Bibliothek als Fläche im 100er-Feld (y nach oben), abgetastet über den SVG-Pfad
fn symbol_area(id: &JsValue) -> R<Multi> {
    let s = symbol(id);
    if !s.is_truthy() {
        return Ok(vec![]);
    }
    let doc = crate::edcmd::doc();
    let ns: JsValue = "http://www.w3.org/2000/svg".into();
    let svg = mc(&doc, "createElementNS", &[ns.clone(), "svg".into()])?;
    mc(&svg, "setAttribute", &["style".into(), "position:absolute;left:-9999px;width:0;height:0;".into()])?;
    mc(&pget(&doc, "body")?, "appendChild", &[svg.clone()])?;
    let res = (|| -> R<Vec<Vec<Vec<[f64; 2]>>>> {
        let mut rings = vec![];
        let d = pget(&s, "d")?;
        let d: JsString = d.dyn_into().map_err(|_| terr("s.d.split is not a function"))?;
        let parts = d.split_by_pattern(&js_sys::RegExp::new("(?=M)", ""));
        for sub in parts.iter() {
            let sub = JsString::from(sub).trim();
            if sub.length() == 0 {
                continue;
            }
            let p = mc(&doc, "createElementNS", &[ns.clone(), "path".into()])?;
            mc(&p, "setAttribute", &["d".into(), sub.into()])?;
            mc(&svg, "appendChild", &[p.clone()])?;
            let l = jnum(&mc(&p, "getTotalLength", &[])?);
            let n = Math::max(24.0, Math::min(600.0, Math::ceil(l)));
            let mut pts = vec![];
            let mut i = 0.0;
            while i < n {
                let q = mc(&p, "getPointAtLength", &[((i / n) * l).into()])?;
                pts.push([jnum(&get(&q, "x")), -jnum(&get(&q, "y"))]);
                i += 1.0;
            }
            if pts.len() >= 3 {
                rings.push(vec![pts]);
            }
        }
        Ok(rings)
    })();
    let _ = mc(&svg, "remove", &[]);
    let rings = res?;
    if rings.is_empty() {
        Ok(vec![])
    } else {
        xor_all(rings)
    }
}

/// SVG-Text → geschlossene Konturen (mm, y nach oben), höchstens 400 Punkte je Kontur
fn svg_rings(text: &JsValue) -> R<Array> {
    let res = c("parseSvg", &[text.clone()])?;
    let mut rings: Vec<Array> = vec![];
    for p in arr_of(&pget(&res, "paths")?)?.iter() {
        let pts = pget(&p, "pts")?;
        if !(get(&p, "closed").is_truthy() && len(&pts) >= 3.0) {
            continue;
        }
        rings.push(Array::from(&pts).iter().map(|q| -> JsValue { Array::of2(&get(&q, "x"), &get(&q, "y")).into() }).collect());
    }
    for cc in arr_of(&pget(&res, "circles")?)?.iter() {
        let (cx, cy, r) = (jnum(&get(&cc, "cx")), jnum(&get(&cc, "cy")), jnum(&get(&cc, "r")));
        rings.push(
            (0..48)
                .map(|i| {
                    let a = (i as f64 / 48.0) * std::f64::consts::PI * 2.0;
                    xy(cx + r * Math::cos(a), cy + r * Math::sin(a))
                })
                .collect(),
        );
    }
    rings.truncate(200);
    Ok(rings
        .into_iter()
        .map(|r| -> JsValue {
            let k = Math::ceil(r.length() as f64 / 400.0);
            if k > 1.0 {
                r.iter().enumerate().filter(|(i, _)| (*i as f64) % k == 0.0).map(|(_, v)| v).collect::<Array>().into()
            } else {
                r.into()
            }
        })
        .collect())
}

// ------------------------------------------------------------------ Aufs Bett

/// stärkste (desc) bzw. schwächste Linien-Ebene, erste Füll-Ebene
fn line_layer(layers: &Array, desc: bool) -> R<JsValue> {
    let l: Array = layers.iter().filter(|x| get(x, "mode") == JsValue::from("line")).collect();
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(move |a: JsValue, b: JsValue| {
        let (pa, pb) = (jnum(&get(&a, "power")), jnum(&get(&b, "power")));
        if desc {
            pb - pa
        } else {
            pa - pb
        }
    });
    mc(&l, "sort", &[cmp.as_ref().clone()])?;
    Ok(l.get(0))
}

fn spread_with(s: &JsValue, kv: &[(&str, JsValue)]) -> JsValue {
    let o: JsValue = Object::assign(&Object::new(), s.unchecked_ref()).into();
    for (k, v) in kv {
        set(&o, k, v);
    }
    o
}

/// Ergebnis als eine Gruppe in die Bettmitte (Schnitt, Gravur, eigenes Teil 8 mm darüber, Ritzlinien)
fn place(r: &JsValue, o: &JsValue) -> R<()> {
    let st = c("app", &[])?;
    let bed = c("bedSizeMm", &[])?;
    let (cut, eng, top) = (pget(r, "cut")?, pget(r, "engrave")?, pget(r, "top")?);
    let u = crate::nameconnect::union(&[multi_of(&cut)?, multi_of(&eng)?, multi_of(&top)?]).map_err(|e| JsValue::from(js_sys::Error::new(&e)))?;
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
    let has_top = len(&top) != 0.0 && !len(&top).is_nan();
    let lift = if has_top { (y1 - y0 + 8.0) / 2.0 } else { 0.0 };
    let dx = jnum(&get(&bed, "w")) / 2.0 - (x0 + x1) / 2.0;
    let dy = jnum(&get(&bed, "h")) / 2.0 - (y0 + y1) / 2.0 - lift;
    let k = jnum(&hv("MM_TO_PIXEL"));
    let px = |m: &JsValue, up: f64| -> R<JsValue> {
        let out = Array::new();
        for p in arr_of(m)?.iter() {
            let pp = Array::new();
            for rg in arr_of(&p)?.iter() {
                let rr = Array::new();
                for q in arr_of(&rg)?.iter() {
                    let (x, y) = (jnum(&Reflect::get(&q, &0.into())?), jnum(&Reflect::get(&q, &1.into())?));
                    rr.push(&xy((x + dx) * k, (y + dy + up) * k));
                }
                pp.push(&rr);
            }
            out.push(&pp);
        }
        Ok(out.into())
    };
    let layers = arr_of(&c("getLayers", &[])?)?;
    let cut_l = line_layer(&layers, true)?;
    let eng_l = layers.iter().find(|l| get(l, "mode") == JsValue::from("fill")).unwrap_or(JsValue::UNDEFINED);
    let layer_of = |l: &JsValue| if l.is_truthy() { obj(&[("laserLayerId", get(l, "id"))]) } else { Object::new().into() };
    let source: JsValue = JsString::from(pget(o, "text")?).slice(0, 40).into();
    let group_id: JsValue = format!("name-{}", jstr(&c("newId", &[])?)).into();
    let made = Array::new();
    for s in arr_of(&c("toShapes", &[px(&cut, 0.0)?, layer_of(&cut_l)])?)?.iter() {
        made.push(&spread_with(&s, &[("groupId", group_id.clone()), ("source", source.clone())]));
    }
    for s in arr_of(&c("toShapes", &[px(&eng, 0.0)?, layer_of(&eng_l)])?)?.iter() {
        made.push(&spread_with(
            &s,
            &[("groupId", group_id.clone()), ("millingMode", "pocket".into()), ("millingDepth", (-0.5).into()), ("source", source.clone())],
        ));
    }
    let top_id: JsValue = format!("name-{}", jstr(&c("newId", &[])?)).into();
    for s in arr_of(&c("toShapes", &[px(&top, 2.0 * lift)?, layer_of(&cut_l)])?)?.iter() {
        made.push(&spread_with(&s, &[("groupId", top_id.clone()), ("source", source.clone())]));
    }
    let mark = line_layer(&layers, false)?;
    let lines_top = get(r, "linesTop").is_truthy();
    let up = if lines_top { 2.0 * lift } else { 0.0 };
    for l in arr_of(&pget(r, "lines")?)?.iter() {
        let pts = Array::new();
        for q in arr_of(&pget(&l, "pts")?)?.iter() {
            let (x, y) = (jnum(&Reflect::get(&q, &0.into())?), jnum(&Reflect::get(&q, &1.into())?));
            pts.push(&obj(&[("x", ((x + dx) * k).into()), ("y", ((y + dy + up) * k).into())]));
        }
        let extra: JsValue = Object::new().into();
        if mark.is_truthy() {
            set(&extra, "laserLayerId", get(&mark, "id"));
        }
        set(&extra, "millingDepth", -0.3);
        set(&extra, "isScore", true);
        set(&extra, "groupId", if lines_top { top_id.clone() } else { group_id.clone() });
        set(&extra, "source", source.clone());
        made.push(&c("createPolyline", &[pts.into(), get(&l, "closed"), "on-line".into(), extra])?);
    }
    let all = Array::new();
    for s in arr_of(&pget(&st, "shapes")?)?.iter() {
        all.push(&s);
    }
    for s in made.iter() {
        all.push(&s);
    }
    set(&st, "shapes", &all);
    set(&st, "selectedShapeIds", made.iter().map(|s| get(&s, "id")).collect::<Array>());
    Ok(())
}

/// Werte merken, Schriftzug aufs Bett, melden
fn insert(json: &str, log: &JsValue, done: &JsValue) -> R<()> {
    let v = JSON::parse(json)?;
    let (o, r) = (pget(&v, "o")?, pget(&v, "r")?);
    c("saveSettings", &[KEY.into(), o.clone()])?;
    place(&r, &o)?;
    let key = if len(&pget(&r, "top")?) != 0.0 && !len(&get(&r, "top")).is_nan() { "ng.doneLayer" } else { "ng.done" };
    let w = fixed(jnum(&pget(&r, "w")?), 1);
    let hh = fixed(jnum(&pget(&r, "h")?), 1);
    let msg = c("t", &[key.into(), obj(&[("w", w.into()), ("h", hh.into())])])?;
    fcall(log, &JsValue::NULL, &[msg], "log")?;
    fcall(done, &JsValue::NULL, &[], "done")?;
    Ok(())
}

// ------------------------------------------------------------------ Fenster-Brücke

fn trace(kind: &'static str, tp: JsValue, cb: JsValue) -> R<()> {
    let tpv = JSON::parse(&jstr(&tp))?;
    let p = c(if kind == "G" { "traceGlyphsWithFont" } else { "traceTextWithFont" }, &[tpv])?;
    spawn_local(async move {
        let fail = if kind == "G" { "null" } else { "{}" };
        match JsFuture::from(Promise::resolve(&p)).await {
            Ok(g) => {
                let out = (|| -> R<JsValue> {
                    if kind == "G" {
                        if !g.is_truthy() {
                            return Ok(JsValue::NULL);
                        }
                        let a = Array::new();
                        for x in arr_of(&g)?.iter() {
                            a.push(&multi_js(&text_region(&x)?));
                        }
                        Ok(a.into())
                    } else {
                        let tr = pget(&g, "traced")?;
                        let area = multi_js(&text_region(&tr)?);
                        let closed = pget(&tr, "closed")?;
                        let open = if closed.is_null() || closed.is_undefined() { false } else { Array::from(&closed).iter().any(|c| !c.is_truthy()) };
                        Ok(obj(&[("area", area), ("openFont", open.into())]))
                    }
                })();
                match out.and_then(|v| stringify(&v)) {
                    Ok(s) => {
                        let _ = fcall(&cb, &JsValue::NULL, &[s.into()], "cb");
                    }
                    Err(e) => web_sys::console::error_1(&e),
                }
            }
            Err(_) => {
                let _ = fcall(&cb, &JsValue::NULL, &[fail.into()], "cb");
            }
        }
    });
    Ok(())
}

fn pick_own(cb: JsValue, log: JsValue) -> R<()> {
    let doc = crate::edcmd::doc();
    let inp = mc(&doc, "createElement", &["input".into()])?;
    set(&inp, "type", "file");
    set(&inp, "accept", ".svg,image/svg+xml");
    let inp2 = inp.clone();
    let on = Closure::<dyn FnMut()>::new(move || {
        let (inp, cb, log) = (inp2.clone(), cb.clone(), log.clone());
        spawn_local(async move {
            let files = get(&inp, "files");
            let f = if files.is_null() || files.is_undefined() { JsValue::UNDEFINED } else { Reflect::get(&files, &0.into()).unwrap_or(JsValue::UNDEFINED) };
            if !f.is_truthy() {
                return;
            }
            let own: Array = match mc(&f, "text", &[]) {
                Ok(p) => match JsFuture::from(Promise::resolve(&p)).await {
                    Ok(txt) => svg_rings(&txt).unwrap_or_default(),
                    Err(_) => Array::new(),
                },
                Err(_) => Array::new(),
            };
            if own.length() == 0 {
                if let Ok(m) = t("ng.ownNone") {
                    let _ = fcall(&log, &JsValue::NULL, &[m], "log");
                }
            }
            if let Ok(s) = stringify(&own) {
                let _ = fcall(&cb, &JsValue::NULL, &[s.into()], "cb");
            }
        });
    });
    set(&inp, "onchange", on.into_js_value());
    mc(&inp, "click", &[])?;
    Ok(())
}

fn svg_point(svg: JsValue, x: JsValue, y: JsValue) -> R<JsValue> {
    let ctor: Function = Reflect::get(&js_sys::global(), &"DOMPoint".into())?.dyn_into()?;
    let p = Reflect::construct(&ctor, &Array::of2(&x, &y))?;
    let ctm = mc(&svg, "getScreenCTM", &[])?;
    let inv = if ctm.is_null() || ctm.is_undefined() { JsValue::UNDEFINED } else { mc(&ctm, "inverse", &[])? };
    let q = mc(&p, "matrixTransform", &[inv])?;
    Ok(Array::of2(&get(&q, "x"), &get(&q, "y")).into())
}

fn win_host(log: &JsValue) -> JsValue {
    let log2 = log.clone();
    obj(&[
        ("traceGlyphs", Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(|tp, cb| trace("G", tp, cb)).into_js_value()),
        ("traceText", Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(|tp, cb| trace("T", tp, cb)).into_js_value()),
        ("symbolArea", Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(|id: JsValue| Ok(JsValue::from(stringify(&multi_js(&symbol_area(&id)?))?))).into_js_value()),
        ("pickOwn", Closure::<dyn Fn(JsValue) -> R<()>>::new(move |cb| pick_own(cb, log2.clone())).into_js_value()),
        ("svgPoint", Closure::<dyn Fn(JsValue, JsValue, JsValue) -> R<JsValue>>::new(svg_point).into_js_value()),
        ("fontPicker", hv("createFontPicker")),
    ])
}

#[wasm_bindgen]
pub fn nmg_host(host: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(host)));
}
/// Fenster öffnen (Werte laden, Texte, Symbol-Raster); „Aufs Bett“ legt den Schriftzug in die Zeichnung
#[wasm_bindgen]
pub fn nmg_open(host: JsValue, log: JsValue, done: JsValue) -> Result<(), JsValue> {
    nmg_host(host);
    let settings = stringify(&load())?;
    let (log2, done2) = (log.clone(), done.clone());
    let fin = Closure::<dyn Fn(String) -> R<()>>::new(move |json: String| insert(&json, &log2, &done2)).into_js_value();
    crate::name::open_name_dialog(&texts()?, &settings, &ctx()?, win_host(&log), fin.unchecked_into())
}
#[wasm_bindgen]
pub fn nmg_load() -> JsValue {
    load()
}
#[wasm_bindgen]
pub fn nmg_texts() -> Result<String, JsValue> {
    texts()
}
#[wasm_bindgen]
pub fn nmg_ctx() -> Result<String, JsValue> {
    ctx()
}
#[wasm_bindgen]
pub fn nmg_symbol_area(id: JsValue) -> Result<String, JsValue> {
    stringify(&multi_js(&symbol_area(&id)?))
}
#[wasm_bindgen]
pub fn nmg_text_region(tr: JsValue) -> Result<String, JsValue> {
    stringify(&multi_js(&text_region(&tr)?))
}
#[wasm_bindgen]
pub fn nmg_svg_rings(text: JsValue) -> Result<JsValue, JsValue> {
    Ok(svg_rings(&text)?.into())
}
#[wasm_bindgen]
pub fn nmg_insert(json: &str, log: JsValue, done: JsValue) -> Result<(), JsValue> {
    insert(json, &log, &done)
}
