//! WERKZEUG-EDITOR: ABLAUF IN RUST – vorher src/ui/toolEditor.ts.
//!
//! Gezeichnet wird in tooled.rs (Fenster aus dem CAM-Bereich und Reiter „Werkzeuge“); hier stehen die Rechnungen dazu
//! (Bilder, Belastung, Wählrad, Namensvorschlag, Prüfen, Speichern) und der Zustand des Reiters (gewähltes Werkzeug,
//! Filter nach Art, Suche, zugeklappte Gruppen). Die Bibliothek selbst (toolLibrary.ts) reicht die Hülle als `host` herein.
use crate::edcmd::{jnum, jstr, listen};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Math, Object, Reflect, RegExp, Set, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;

const FILTER_KEY: &str = "cnc_craft_tool_filter";
const CLOSED_KEY: &str = "cnc_craft_tool_groups_closed";

/// Zustand des Reiters „Werkzeuge“
struct Page {
    /// gerade bearbeitetes Werkzeug (null = neues)
    sel: JsValue,
    new: bool,
    /// Gerüst schon gezeichnet (Sprache gewechselt → neu aufbauen)
    skel: bool,
    filter: JsValue,
    search: JsValue,
    closed: Set,
}

thread_local! {
    static HOST: RefCell<Option<Rc<G>>> = const { RefCell::new(None) };
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

fn ls_get(k: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(k).ok()?
}
fn ls_set(k: &str, v: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(k, v);
    }
}
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}
/// `a ?? b`
fn nn(a: JsValue, b: JsValue) -> JsValue {
    if a.is_null() || a.is_undefined() {
        b
    } else {
        a
    }
}
/// `String(v).trim()` (Leerzeichen wie JS)
fn trim(v: &JsValue) -> R<JsValue> {
    mc(&JsValue::from(jstr(v)), "trim", &[])
}
/// `parseFloat(String(r[k]))`
fn pf(r: &JsValue, k: &str) -> f64 {
    let f: Function = Reflect::get(&js_sys::global(), &"parseFloat".into()).unwrap().unchecked_into();
    jnum(&f.call1(&JsValue::NULL, &jstr(&get(r, k)).into()).unwrap_or(JsValue::from(f64::NAN)))
}
fn host_set(host: JsValue) -> Rc<G> {
    let g = Rc::new(G(host));
    HOST.with(|h| *h.borrow_mut() = Some(g.clone()));
    PAGE.with(|p| {
        if p.borrow().is_none() {
            let saved = ls_get(FILTER_KEY).unwrap_or_default();
            let types = g.v("TOOL_TYPES");
            let filter: JsValue = if types.dyn_ref::<Array>().is_some_and(|a| a.includes(&saved.clone().into(), 0)) {
                saved.into()
            } else {
                "all".into()
            };
            let list = JSON::parse(&ls_get(CLOSED_KEY).unwrap_or_else(|| "[]".into())).unwrap_or_else(|_| Array::new().into());
            let closed = Reflect::construct(
                &Reflect::get(&js_sys::global(), &"Set".into()).unwrap().unchecked_into::<Function>(),
                &Array::of1(&list),
            )
            .map(|s| s.unchecked_into::<Set>())
            .unwrap_or_else(|_| Set::new(&JsValue::UNDEFINED));
            *p.borrow_mut() = Some(Page {
                sel: JsValue::NULL,
                new: false,
                skel: false,
                filter,
                search: "".into(),
                closed,
            });
        }
    });
    g
}
fn host() -> Rc<G> {
    HOST.with(|h| h.borrow().clone().unwrap())
}
fn pg<T>(f: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with(|p| f(p.borrow_mut().as_mut().unwrap()))
}
fn incl(g: &G, list: &str, v: &JsValue) -> bool {
    g.incl(list, v)
}
fn ts(g: &G, k: &str) -> R<String> {
    Ok(jstr(&g.t(k)?))
}
fn tws(g: &G, k: &str, kv: &[(&str, JsValue)]) -> R<String> {
    Ok(jstr(&g.tw(k, kv)?))
}
fn fmt(g: &G, v: JsValue) -> R<String> {
    Ok(jstr(&g.c("fmt", &[v])?))
}
fn list(g: &G, k: &str) -> R<Vec<JsValue>> {
    Ok(items(&g.v(k))?.iter().collect())
}
fn tools(g: &G) -> R<Vec<JsValue>> {
    Ok(items(&g.c("getTools", &[])?)?.iter().collect())
}
fn active(g: &G) -> R<JsValue> {
    g.c("activeTool", &[])
}
/// `activeTool?.id`
fn active_id(g: &G) -> R<JsValue> {
    let a = active(g)?;
    Ok(if a.is_null() || a.is_undefined() { JsValue::UNDEFINED } else { get(&a, "id") })
}
fn confirm(msg: &str) -> R<bool> {
    let w: JsValue = web_sys::window().unwrap().into();
    Ok(mc(&w, "confirm", &[msg.into()])?.is_truthy())
}

/// Vorschlag für den Namen, z. B. "3 mm Schaftfräser 2-schneidig" oder "V-Stichel 60° Ø6"
fn auto_name(g: &G, x: &JsValue) -> R<String> {
    let typ = g.c("toolTypeName", &[x.clone()])?;
    let ty = jstr(&get(x, "type"));
    if ["vbit", "chamfer", "countersink", "spotdrill"].contains(&ty.as_str()) {
        let a = fmt(g, get(x, "angle"))?;
        let d = fmt(g, get(x, "diameter"))?;
        return tws(g, "tl.autoNameAngle", &[("type", typ), ("a", a.into()), ("d", d.into())]);
    }
    if ty == "threadmill" {
        return if get(x, "threadSingle").is_truthy() {
            let d = fmt(g, get(x, "diameter"))?;
            tws(g, "tl.autoNameSingle", &[("type", typ), ("d", d.into())])
        } else {
            let pitch = get(x, "pitch");
            let p = fmt(g, if pitch.is_truthy() { pitch } else { 1.into() })?;
            let d = fmt(g, get(x, "diameter"))?;
            tws(g, "tl.autoNamePitch", &[("type", typ), ("p", p.into()), ("d", d.into())])
        };
    }
    let d = fmt(g, get(x, "diameter"))?;
    tws(g, "tl.autoName", &[("d", d.into()), ("type", typ), ("z", get(x, "flutes"))])
}

/// Startwerte des Editors: das Werkzeug, oder ein neues der Art nt (Name leer, bekommt einen Vorschlag)
fn editor_src(g: &G, tool: &JsValue, nt: &JsValue) -> R<JsValue> {
    if tool.is_truthy() {
        return Ok(spread_with(tool, &[]));
    }
    let o: JsValue = obj(&[("id", "".into()), ("name", "".into()), ("type", nt.clone())]);
    let d = Reflect::get(&g.v("TYPE_DEFAULTS"), nt).unwrap_or(JsValue::UNDEFINED);
    if !d.is_null() && !d.is_undefined() {
        Object::assign(o.unchecked_ref::<Object>(), d.unchecked_ref::<Object>());
    }
    set(&o, "stepZ", 1.5);
    set(&o, "feedrate", 1000);
    set(&o, "rpm", 15000);
    set(&o, "plungeFeed", g.v("DEFAULT_PLUNGE"));
    set(&o, "rampAngle", g.v("DEFAULT_RAMP"));
    let src = g.c("sanitize", &[o])?;
    set(&src, "name", ""); // sanitize setzt "?" – neues Werkzeug bekommt einen Namensvorschlag
    Ok(src)
}

/// `(Math.round(v * 10 ** d) / 10 ** d).toLocaleString(undefined, { maximumFractionDigits: d })`
fn loc(v: f64, d: i32) -> R<String> {
    let k = 10f64.powi(d);
    let x = Math::round(v * k) / k;
    Ok(jstr(&mc(
        &x.into(),
        "toLocaleString",
        &[JsValue::UNDEFINED, obj(&[("maximumFractionDigits", d.into())])],
    )?))
}
fn loc_w(v: f64) -> R<String> {
    loc(v, if v < 10.0 { 1 } else { 0 })
}

/// Belastung bei voller Nutbreite (calcops.rs) als HTML, null = nichts zeigen
fn load_html(g: &G, t: &JsValue, mat: &JsValue) -> R<JsValue> {
    let st = g.v("toolSettings");
    let cd = g.c("calcCutData", &[t.clone(), mat.clone()])?;
    let r = g.c("loadNow", &[t.clone(), mat.clone(), cd, get(&st, "spindleW"), get(&st, "maxRpm")])?;
    if !r.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let name = g.c("materialName", &[mat.clone()])?;
    let fz = loc(jnum(&pget(&r, "fz")?), 4)?;
    let q = loc(jnum(&pget(&r, "q")?), 2)?;
    let mut out = format!(
        "<div>{}</div>",
        esc(&tws(g, "load.line", &[("mat", name), ("fz", fz.into()), ("q", q.into())])?)
    );
    let watt = pget(&r, "watt")?;
    if watt.is_truthy() {
        let a = loc_w(jnum(&at(&watt, 0)?))?;
        let b = loc_w(jnum(&at(&watt, 1)?))?;
        out.push_str(&format!("<div>{}", esc(&tws(g, "load.power", &[("a", a.into()), ("b", b.into())])?)));
        let avail = pget(&r, "avail")?;
        if avail.is_truthy() {
            let w = loc_w(jnum(&avail))?;
            out.push_str(&format!(" {}", esc(&tws(g, "load.avail", &[("w", w.into())])?)));
        }
        out.push_str("</div>");
    } else {
        out.push_str(&format!("<div class=\"te-load-dim\">{}</div>", esc(&ts(g, "load.noPower")?)));
    }
    for x in items(&pget(&r, "warn")?)?.iter() {
        out.push_str(&format!(
            "<div class=\"te-load-warn\">⚠ {}</div>",
            esc(&ts(g, &format!("load.warn.{}", jstr(&x)))?)
        ));
    }
    Ok(out.into())
}

/// Wählrad-Stellung zur Drehzahl, null = keine Anzeige
fn dial_text(g: &G, rpm: JsValue) -> R<JsValue> {
    let dial = g.c("routerDial", &[rpm])?;
    if !dial.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let out = get(&dial, "out");
    let k = if out.is_truthy() {
        format!("tl.dialOut.{}", jstr(&out))
    } else {
        "tl.dialPos".into()
    };
    g.tw(&k, &[("pos", get(&dial, "pos")), ("rpm", get(&dial, "rpm"))])
}

/// Prüfung beim Speichern: welches Feld ist falsch (ohne „#präfix“), None = alles gut
fn bad_field(g: &G, name: &JsValue, r: &JsValue, real_given: bool, t: &JsValue, ty: &JsValue) -> Option<&'static str> {
    if !name.is_truthy() {
        return Some("name");
    }
    let dia = pf(r, "dia");
    if !(dia > 0.0) {
        return Some("dia");
    }
    let w = pf(r, "wear");
    if w != 0.0 && !w.is_nan() && !(Math::abs(w) <= Math::min(1.0, dia / 2.0)) {
        return Some(if real_given { "real" } else { "wear" });
    }
    let tys = jstr(ty);
    if ["vbit", "chamfer", "taper"].contains(&tys.as_str()) && !(jnum(&get(t, "tipDia")) < jnum(&get(t, "diameter"))) {
        return Some("tip");
    }
    let angle = || pf(r, "angle");
    if (incl(g, "CONE_TYPES", ty) || tys == "threadmill") && !(angle() >= 10.0 && angle() <= 170.0) {
        return Some("angle");
    }
    if tys == "taper" && !(angle() >= 1.0 && angle() <= 60.0) {
        return Some("angle");
    }
    if tys == "threadmill" && !(pf(r, "pitch") >= 0.2 && pf(r, "pitch") <= 10.0) {
        return Some("pitch");
    }
    None
}

/// Feldwerte (Texte) des Rust-Editors → Werkzeug
fn tool_from_raw(g: &G, r: &JsValue, id: &str) -> R<JsValue> {
    let v = |k: &str| -> JsValue { pf(r, k).into() };
    let name = trim(&get(r, "name"))?;
    let o = obj(&[
        ("id", if id.is_empty() { "x".into() } else { id.into() }),
        ("name", if name.is_truthy() { name } else { "?".into() }),
        ("type", get(r, "type")),
        ("diameter", v("dia")),
        ("shankDia", v("shank")),
        ("fluteLen", v("flutelen")),
        ("length", v("len")),
        ("angle", v("angle")),
        ("tipDia", v("tip")),
        ("cornerR", v("corner")),
        ("flutes", v("flutes")),
        ("pitch", v("pitch")),
        ("threadSingle", get(r, "single").is_truthy().into()),
        ("neckDia", v("neck")),
        ("wearOffset", v("wear")),
        ("helix", get(r, "helix")),
        ("toolMat", get(r, "tmat")),
        ("coating", get(r, "coat")),
        ("rpm", v("rpm")),
        ("feedrate", v("feed")),
        ("plungeFeed", v("plunge")),
        ("rampAngle", v("ramp")),
        ("stepZ", v("stepz")),
        ("notes", get(r, "notes")),
    ]);
    g.c("sanitize", &[o])
}

/// Was der Editor beim Speichern, Abbrechen und Löschen tut
struct H {
    compact: bool,
    new_type: JsValue,
    on_save: Box<dyn Fn(JsValue) -> R<()>>,
    on_cancel: Option<Box<dyn Fn() -> R<JsValue>>>,
    on_delete: Option<Box<dyn Fn() -> R<JsValue>>>,
}

fn type_button_html(g: &G, ty: &JsValue) -> R<String> {
    let geom = g.c("typeGeom", &[ty.clone()])?;
    let ico = jstr(&g.c("toolIconSvg", &[geom, 30.into(), 46.into()])?);
    Ok(format!("\n      {ico}<span>{}</span>", esc(&ts(g, &format!("tl.type.{}", jstr(ty)))?)))
}
fn rust_texts(g: &G) -> R<String> {
    let mut keys: Vec<JsValue> = vec![];
    for p in ["tl.", "tool."] {
        keys.extend(items(&g.c("keysWithPrefix", &[p.into()])?)?.iter());
    }
    for k in ["lib.namePh", "unit.rpm", "dlg.cancel", "load.tip", "matdb.btnTip"] {
        keys.push(k.into());
    }
    let out: JsValue = Object::new().into();
    for k in keys {
        let v = g.c("t", &[k.clone()])?;
        let _ = Reflect::set(&out, &k, &v);
    }
    stringify(&out)
}
fn mats(g: &G) -> R<JsValue> {
    let mut out = vec![];
    for m in list(g, "MATERIALS")? {
        let id = get(&m, "id");
        out.push(obj(&[("id", id.clone()), ("name", g.c("materialName", &[id])?)]));
    }
    Ok(out.into_iter().collect::<Array>().into())
}

/// Daten für den Rust-Editor
fn edit_data(g: &G, tool: &JsValue, h: &H) -> R<JsValue> {
    let nt = if h.new_type.is_truthy() { h.new_type.clone() } else { "endmill".into() };
    let src = editor_src(g, tool, &nt)?;
    let is_new = !tool.is_truthy();
    let s = |k: &str| -> JsValue { jstr(&get(&src, k)).into() };
    let tm = Reflect::get(&g.v("TYPE_DEFAULTS"), &"threadmill".into())?;
    let wear = get(&src, "wearOffset");
    let name = get(&src, "name");
    let last_auto: JsValue = if is_new {
        "".into()
    } else if name == JsValue::from(auto_name(g, &src)?) {
        name.clone()
    } else {
        JsValue::NULL
    };
    let real: JsValue = if wear.is_truthy() {
        let x = jnum(&get(&src, "diameter")) - jnum(&wear);
        jstr(&jnum(&mc(&x.into(), "toFixed", &[4.into()])?).into()).into()
    } else {
        "".into()
    };
    let tmat = if get(&src, "toolMat") == JsValue::from("hss") { "hss" } else { "carbide" };
    let coat = get(&src, "coating");
    let notes = get(&src, "notes");
    let v = obj(&[
        ("name", name.clone()),
        ("dia", s("diameter")),
        ("real", real),
        ("realPh", s("diameter")),
        ("wear", jstr(&nn(wear, 0.into())).into()),
        ("shank", s("shankDia")),
        ("flutelen", s("fluteLen")),
        ("len", s("length")),
        ("angle", s("angle")),
        ("neck", jstr(&nn(nn(get(&src, "neckDia"), get(&tm, "neckDia")), 0.into())).into()),
        ("pitch", jstr(&nn(nn(get(&src, "pitch"), get(&tm, "pitch")), 1.into())).into()),
        ("tip", s("tipDia")),
        ("corner", s("cornerR")),
        ("flutes", s("flutes")),
        ("helix", get(&src, "helix")),
        ("tmat", tmat.into()),
        ("coat", if coat.is_truthy() { coat } else { "none".into() }),
        ("rpm", s("rpm")),
        ("feed", s("feedrate")),
        ("plunge", jstr(&nn(get(&src, "plungeFeed"), g.v("DEFAULT_PLUNGE"))).into()),
        ("ramp", jstr(&nn(get(&src, "rampAngle"), 0.into())).into()),
        ("stepz", s("stepZ")),
        ("notes", if notes.is_truthy() { notes } else { "".into() }),
        ("mat", get(&g.v("toolSettings"), "material")),
    ]);
    let mut types = vec![];
    for ty in list(g, "TOOL_TYPES")? {
        let html = type_button_html(g, &ty)?;
        let tip = g.t(&format!("tl.typeTip.{}", jstr(&ty)))?;
        types.push(obj(&[("ty", ty), ("html", html.into()), ("tip", tip)]));
    }
    let labels = g.v("COATING_LABEL");
    let mut coats = vec![];
    for c in list(g, "COATINGS")? {
        let label = if c == JsValue::from("none") {
            g.t("tl.coat.none")?
        } else {
            Reflect::get(&labels, &c)?
        };
        coats.push(obj(&[("v", c), ("label", label)]));
    }
    Ok(obj(&[
        ("isNew", is_new.into()),
        ("compact", h.compact.into()),
        ("canDel", h.on_delete.is_some().into()),
        ("canCancel", h.on_cancel.is_some().into()),
        ("type", get(&src, "type")),
        ("lastAuto", last_auto),
        ("v", v),
        ("single", nn(get(&src, "threadSingle"), get(&tm, "threadSingle")).is_truthy().into()),
        ("types", types.into_iter().collect::<Array>().into()),
        ("cones", g.v("CONE_TYPES")),
        ("coats", coats.into_iter().collect::<Array>().into()),
        ("mats", mats(g)?),
    ]))
}

pub(crate) fn fr0(f: impl Fn() -> R<JsValue> + 'static) -> JsValue {
    Closure::<dyn Fn() -> R<JsValue>>::new(f).into_js_value()
}
pub(crate) fn fr1(f: impl Fn(JsValue) -> R<JsValue> + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(f).into_js_value()
}
pub(crate) fn fr2(f: impl Fn(JsValue, JsValue) -> R<JsValue> + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue, JsValue) -> R<JsValue>>::new(f).into_js_value()
}

/// Rechnungen für den Rust-Editor (Bilder, Vorschläge, Rechner, Speichern)
fn edit_host(g: Rc<G>, tool: &JsValue, h: Rc<H>) -> JsValue {
    let tid = if tool.is_truthy() { jstr(&get(tool, "id")) } else { String::new() };
    let tid = if tid == "undefined" { String::new() } else { tid };
    let raw = |json: &JsValue| JSON::parse(&jstr(json));
    let refresh = {
        let (g, h, tid) = (g.clone(), h.clone(), tid.clone());
        fr1(move |json| {
            let r = raw(&json)?;
            let t = tool_from_raw(&g, &r, &tid)?;
            let ty = get(&r, "type");
            let cone = incl(&g, "CONE_TYPES", &ty);
            let (w, hh) = if h.compact { (210, 250) } else { (250, 300) };
            let side = g.c(
                "toolSideSvg",
                &[t.clone(), obj(&[("w", w.into()), ("h", hh.into()), ("dims", true.into()), ("t", g.v("t"))])],
            )?;
            let end = g.c("toolEndSvg", &[t.clone(), (if h.compact { 70 } else { 84 }).into()])?;
            let end_label = g.tw("tl.flutesN", &[("n", get(&t, "flutes"))])?;
            let load = load_html(&g, &t, &get(&r, "mat"))?;
            let dial = dial_text(&g, get(&t, "rpm"))?;
            let fl_ph: JsValue = if cone || ty == JsValue::from("taper") {
                fmt(&g, g.c("coneHeight", &[t.clone()])?)?.into()
            } else {
                "".into()
            };
            let auto = auto_name(&g, &t)?;
            Ok(stringify(&obj(&[
                ("side", side),
                ("end", end),
                ("endLabel", end_label),
                ("load", load),
                ("dial", dial),
                ("flPh", fl_ph),
                ("flutes", get(&t, "flutes")),
                ("auto", auto.into()),
            ]))?
            .into())
        })
    };
    let defaults = {
        let g = g.clone();
        fr1(move |ty| {
            let d = Reflect::get(&g.v("TYPE_DEFAULTS"), &ty).unwrap_or(JsValue::UNDEFINED);
            let s = |k: &str| -> R<JsValue> { Ok(jstr(&pget(&d, k)?).into()) };
            let opt = |k: &str| -> R<JsValue> {
                let x = pget(&d, k)?;
                Ok(if x.is_truthy() { jstr(&x).into() } else { JsValue::NULL })
            };
            let o = obj(&[
                ("angle", s("angle")?),
                ("tip", s("tipDia")?),
                ("corner", s("cornerR")?),
                ("flutes", s("flutes")?),
                ("pitch", opt("pitch")?),
                ("neck", opt("neckDia")?),
                ("single", nn(get(&d, "threadSingle"), JsValue::NULL)),
                ("helix", get(&d, "helix")),
                ("dia", s("diameter")?),
                ("shank", s("shankDia")?),
                ("len", s("length")?),
                ("flutelen", s("fluteLen")?),
                (
                    "prevDia",
                    if get(&d, "shankDia") == get(&d, "diameter") {
                        get(&d, "diameter")
                    } else {
                        JsValue::NULL
                    },
                ),
            ]);
            Ok(stringify(&o)?.into())
        })
    };
    let calc = {
        let (g, tid) = (g.clone(), tid.clone());
        fr1(move |json| {
            let r = raw(&json)?;
            let mat = get(&r, "mat");
            let t = tool_from_raw(&g, &r, &tid)?;
            let c = g.c("calcCutData", &[t.clone(), mat.clone()])?;
            let name = g.c("materialName", &[mat.clone()])?;
            let mut text = tws(&g, "tl.calcRes", &[("fz", get(&c, "fz")), ("z", get(&t, "flutes")), ("mat", name)])?;
            if get(&c, "limited").is_truthy() {
                text.push(' ');
                text.push_str(&ts(&g, "tl.calcLimited")?);
            }
            if get(&g.v("toolSettings"), "material") != mat {
                g.c("setToolSettings", &[obj(&[("material", mat)])])?;
            }
            let s = |k: &str| -> JsValue { jstr(&get(&c, k)).into() };
            Ok(stringify(&obj(&[
                ("rpm", s("rpm")),
                ("feed", s("feedrate")),
                ("plunge", s("plungeFeed")),
                ("stepz", s("stepZ")),
                ("text", text.into()),
            ]))?
            .into())
        })
    };
    let ok = {
        let (g, h, tid) = (g.clone(), h.clone(), tid.clone());
        fr1(move |json| {
            let r = raw(&json)?;
            let t = tool_from_raw(&g, &r, &tid)?;
            let name = trim(&get(&r, "name"))?;
            if let Some(bad) = bad_field(&g, &name, &r, get(&r, "real").is_truthy(), &t, &get(&r, "type")) {
                return Ok(bad.into());
            }
            let data = spread_with(&t, &[("name", name)]);
            let _ = Reflect::delete_property(data.unchecked_ref::<Object>(), &"id".into());
            (h.on_save)(data)?;
            Ok("".into())
        })
    };
    let cancel = {
        let h = h.clone();
        fr0(move || match &h.on_cancel {
            Some(f) => f(),
            None => Ok(JsValue::UNDEFINED),
        })
    };
    let del = {
        let h = h.clone();
        fr0(move || match &h.on_delete {
            Some(f) => f(),
            None => Ok(JsValue::UNDEFINED),
        })
    };
    obj(&[
        ("refresh", refresh),
        ("defaults", defaults),
        ("calc", calc),
        ("ok", ok),
        ("cancel", cancel),
        ("del", del),
    ])
}

/// `onDone?.(x())` – ohne onDone wird x auch nicht gerechnet (wie JS)
fn done(on_done: &JsValue, x: impl FnOnce() -> R<JsValue>) -> R<JsValue> {
    if on_done.is_null() || on_done.is_undefined() {
        return Ok(JsValue::UNDEFINED);
    }
    let v = x()?;
    fcall(on_done, &JsValue::UNDEFINED, &[v], "onDone")
}

/// Werkzeug-Dialog (aus dem CAM-Bereich). Ohne Werkzeug = neues Werkzeug anlegen.
/// onDone bekommt das gespeicherte Werkzeug (oder null bei Abbruch/Löschen).
#[wasm_bindgen]
pub fn tool_dialog_open(host: JsValue, tool: JsValue, on_done: JsValue) -> Result<(), JsValue> {
    let g = host_set(host);
    if let Some(e) = web_sys::window().unwrap().document().unwrap().get_element_by_id("tool-dialog-overlay") {
        e.remove();
    }
    let has = tool.is_truthy();
    let on_save: Box<dyn Fn(JsValue) -> R<()>> = {
        let (g, tool, on_done) = (g.clone(), tool.clone(), on_done.clone());
        Box::new(move |data| {
            if tool.is_truthy() {
                let id = pget(&tool, "id")?;
                g.c("updateTool", &[id.clone(), data])?;
                done(&on_done, || g.c("getTool", &[id]))?;
            } else {
                done(&on_done, || g.c("addTool", &[data]))?;
            }
            Ok(())
        })
    };
    let on_cancel: Box<dyn Fn() -> R<JsValue>> = {
        let on_done = on_done.clone();
        Box::new(move || done(&on_done, || Ok(JsValue::NULL)))
    };
    let on_delete: Option<Box<dyn Fn() -> R<JsValue>>> = if has && len(&g.c("getTools", &[])?)? > 1.0 {
        let (g, tool, on_done) = (g.clone(), tool.clone(), on_done.clone());
        Some(Box::new(move || {
            if !confirm(&tws(&g, "tool.confirmDelete", &[("name", get(&tool, "name"))])?)? {
                return Ok(false.into());
            }
            g.c("removeTool", &[get(&tool, "id")])?;
            done(&on_done, || Ok(JsValue::NULL))?;
            Ok(true.into())
        }))
    } else {
        None
    };
    let h = Rc::new(H {
        compact: true,
        new_type: JsValue::UNDEFINED,
        on_save,
        on_cancel: Some(on_cancel),
        on_delete,
    });
    let texts = rust_texts(&g)?;
    let title = ts(&g, if has { "tool.editTitle" } else { "tool.newTitle" })?;
    let edit = stringify(&edit_data(&g, &tool, &h)?)?;
    let eh = edit_host(g, &tool, h);
    crate::tooled::open_tool_dialog(&texts, &title, &edit, eh)
}

// ---------------------------------------------------------------------
// Seite "Werkzeuge"
// ---------------------------------------------------------------------

fn set_type_filter(f: JsValue) {
    ls_set(FILTER_KEY, &jstr(&f));
    pg(|p| p.filter = f);
}
fn present_types(g: &G, tools: &[JsValue]) -> R<Vec<JsValue>> {
    Ok(list(g, "TOOL_TYPES")?
        .into_iter()
        .filter(|ty| tools.iter().any(|tl| get(tl, "type") == *ty))
        .collect())
}

/// Passt das Werkzeug zur Suche? Alle Wörter müssen vorkommen (Name, Notiz, Art, Ø, T-Nummer)
fn matches_search(g: &G, tl: &JsValue) -> R<bool> {
    let search = pg(|p| p.search.clone());
    let comma = || RegExp::new(",", "g");
    let s = mc(&mc(&search, "toLowerCase", &[])?, "replace", &[comma().into(), ".".into()])?;
    let words: Vec<JsValue> = items(&mc(&s, "split", &[RegExp::new("\\s+", "").into()])?)?
        .iter()
        .filter(|w| w.is_truthy())
        .collect();
    if words.is_empty() {
        return Ok(true);
    }
    let notes = get(tl, "notes");
    let d = fmt(g, get(tl, "diameter"))?;
    let hay = format!(
        "t{} {} {} {} ø{d} {d}mm",
        jstr(&g.c("toolNumber", &[tl.clone()])?),
        jstr(&get(tl, "name")),
        if notes.is_truthy() { jstr(&notes) } else { String::new() },
        jstr(&g.c("toolTypeName", &[tl.clone()])?),
    );
    let hay = mc(&mc(&hay.into(), "toLowerCase", &[])?, "replace", &[comma().into(), ".".into()])?;
    for w in words {
        if !mc(&hay, "includes", &[w])?.is_truthy() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Sichtbare Werkzeuge in Anzeige-Reihenfolge; grouped = in "Alle" nach Art gruppiert
fn visible(g: &G, tools: &[JsValue], types: &[JsValue]) -> R<(Vec<JsValue>, bool)> {
    let filter = pg(|p| p.filter.clone());
    let all = filter == JsValue::from("all");
    let grouped = all && types.len() > 1;
    let mut vis = vec![];
    for tl in tools {
        if (all || get(tl, "type") == filter) && matches_search(g, tl)? {
            vis.push(tl.clone());
        }
    }
    if grouped {
        vis = types
            .iter()
            .flat_map(|ty| vis.iter().filter(|tl| get(tl, "type") == *ty).cloned().collect::<Vec<_>>())
            .collect();
    }
    Ok((vis, grouped))
}

/// Nachbar für ▲▼ in der sichtbaren Liste (in Gruppen nur innerhalb derselben Art)
fn move_neighbor(g: &G, tools: &[JsValue], types: &[JsValue], dir: i64) -> R<Option<JsValue>> {
    let (vis, grouped) = visible(g, tools, types)?;
    let sel = pg(|p| p.sel.clone());
    let Some(i) = vis.iter().position(|tl| get(tl, "id") == sel) else {
        return Ok(None);
    };
    let j = i as i64 + dir;
    if j < 0 || j as usize >= vis.len() {
        return Ok(None);
    }
    let n = &vis[j as usize];
    if !n.is_truthy() || (grouped && get(n, "type") != get(&vis[i], "type")) {
        return Ok(None);
    }
    Ok(Some(n.clone()))
}

fn icon10(g: &G, ty: &JsValue) -> R<String> {
    let geom = g.c("typeGeom", &[ty.clone()])?;
    Ok(jstr(&g.c("toolIconSvg", &[geom, 10.into(), 20.into()])?))
}

/// Liste, Filter und Einstellungen für den Rust-Reiter
fn page_state(g: &G) -> R<JsValue> {
    let tools = tools(g)?;
    let types = present_types(g, &tools)?;
    let filter = pg(|p| p.filter.clone());
    if filter != JsValue::from("all") && !types.contains(&filter) {
        set_type_filter("all".into());
    }
    let filter = pg(|p| p.filter.clone());
    let chip = |f: JsValue, label: String, n: usize, ico: String| -> R<JsValue> {
        let tip = if f == JsValue::from("all") { JsValue::NULL } else { g.t("tl.filterTip")? };
        Ok(obj(&[
            ("f", f.clone()),
            ("on", (filter == f).into()),
            ("tip", tip),
            ("html", format!("{ico}<span>{}</span><em>{n}</em>", esc(&label)).into()),
        ]))
    };
    let mut chips = vec![];
    if types.len() > 1 {
        chips.push(chip("all".into(), ts(g, "tl.filterAll")?, tools.len(), String::new())?);
        for ty in &types {
            let label = ts(g, &format!("tl.type.{}", jstr(ty)))?;
            let n = tools.iter().filter(|tl| get(tl, "type") == *ty).count();
            let ico = icon10(g, ty)?;
            chips.push(chip(ty.clone(), label, n, ico)?);
        }
    }
    let (vis, grouped) = visible(g, &tools, &types)?;
    let (is_new, sel) = pg(|p| (p.new, p.sel.clone()));
    let aid = active_id(g)?;
    let cones = g.v("CONE_TYPES");
    let item = |tl: &JsValue| -> R<JsValue> {
        let def = aid == get(tl, "id");
        let color = g.c("toolColor", &[tl.clone()])?;
        let icon = g.c("toolIconSvg", &[tl.clone(), 22.into(), 44.into(), color])?;
        let color = g.c("toolColor", &[tl.clone()])?;
        let no = format!("T{}", jstr(&g.c("toolNumber", &[tl.clone()])?));
        let ty = get(tl, "type");
        let is_cone = cones.dyn_ref::<Array>().is_some_and(|a| a.includes(&ty, 0));
        let mut info = format!(
            "{} · {}",
            jstr(&g.c("toolTypeName", &[tl.clone()])?),
            jstr(&g.c("fmtDia", &[get(tl, "diameter")])?)
        );
        if get(tl, "wearOffset").is_truthy() && !is_cone && ty != JsValue::from("taper") {
            let d = fmt(g, g.c("cutDiameter", &[tl.clone()])?)?;
            info.push_str(&format!(" ({})", tws(g, "tl.wearInfo", &[("d", d.into())])?));
        }
        info.push_str(&format!(" · {}", tws(g, "tl.flutesN", &[("n", get(tl, "flutes"))])?));
        if ty == JsValue::from("threadmill") {
            let x = if get(tl, "threadSingle").is_truthy() {
                ts(g, "tl.single")?
            } else {
                let p = get(tl, "pitch");
                format!("P{}", fmt(g, if p.is_truthy() { p } else { 1.into() })?)
            };
            info.push_str(&format!(" · {x}"));
        }
        let coat = get(tl, "coating");
        if coat.is_truthy() && coat != JsValue::from("none") {
            info.push_str(&format!(" · {}", jstr(&Reflect::get(&g.v("COATING_LABEL"), &coat)?)));
        }
        let feed = if g.c("isInch", &[])?.is_truthy() {
            jstr(&g.c("fmtFeed", &[get(tl, "feedrate")])?)
        } else {
            format!("F{}", jstr(&get(tl, "feedrate")))
        };
        info.push_str(&format!(" · S{} · {feed}", jstr(&get(tl, "rpm"))));
        let tip = g.t(if def { "tl.isDefault" } else { "tl.makeDefault" })?;
        Ok(obj(&[
            ("kind", "i".into()),
            ("id", get(tl, "id")),
            ("sel", (!is_new && get(tl, "id") == sel).into()),
            ("def", def.into()),
            ("icon", icon),
            ("color", color),
            ("no", no.into()),
            ("name", get(tl, "name")),
            ("info", info.into()),
            ("tip", tip),
        ]))
    };
    let mut rows = vec![];
    if grouped {
        let (search, closed) = pg(|p| (p.search.clone(), p.closed.clone()));
        let searching = trim(&search)?.is_truthy();
        for ty in &types {
            let gl: Vec<&JsValue> = vis.iter().filter(|tl| get(tl, "type") == *ty).collect();
            if gl.is_empty() {
                continue;
            }
            let open = searching || !closed.has(ty);
            let html = format!(
                "<span class=\"tlp-caret\">{}</span>{}<span>{}</span><em>{}</em>",
                if open { "▾" } else { "▸" },
                icon10(g, ty)?,
                esc(&ts(g, &format!("tl.type.{}", jstr(ty)))?),
                gl.len()
            );
            rows.push(obj(&[("kind", "g".into()), ("ty", ty.clone()), ("open", open.into()), ("html", html.into())]));
            if open {
                for tl in gl {
                    rows.push(item(tl)?);
                }
            }
        }
    } else {
        for tl in &vis {
            rows.push(item(tl)?);
        }
    }
    let st = g.v("toolSettings");
    let s = |k: &str| -> JsValue { jstr(&get(&st, k)).into() };
    let up_off = is_new || move_neighbor(g, &tools, &types, -1)?.is_none();
    let down_off = is_new || move_neighbor(g, &tools, &types, 1)?.is_none();
    Ok(obj(&[
        ("chips", chips.into_iter().collect::<Array>().into()),
        ("rows", rows.into_iter().collect::<Array>().into()),
        ("isNew", is_new.into()),
        ("maxrpm", s("maxRpm")),
        ("minrpm", s("minRpm")),
        ("maxfeed", s("maxFeed")),
        ("spindle", s("spindleW")),
        ("mat", get(&st, "material")),
        ("mats", mats(g)?),
        ("rigid", get(&st, "rigid")),
        ("router", get(&st, "router")),
        ("dial", get(&st, "dial")),
        ("dialRow", (get(&st, "router") == JsValue::from("own")).into()),
        ("dupOff", (is_new || !sel.is_truthy()).into()),
        ("upOff", up_off.into()),
        ("downOff", down_off.into()),
    ]))
}

/// Editor des Reiters: Kopf, Daten und Rechnungen
fn page_editor(g: &Rc<G>) -> R<(JsValue, JsValue, JsValue, bool)> {
    let (is_new, sel) = pg(|p| (p.new, p.sel.clone()));
    let tool = if is_new { JsValue::NULL } else { g.c("getTool", &[sel])? };
    let h = Rc::new(page_handlers(g, &tool)?);
    let head = if tool.is_truthy() {
        obj(&[
            ("color", g.c("toolColor", &[tool.clone()])?),
            ("no", format!("T{}", jstr(&g.c("toolNumber", &[tool.clone()])?)).into()),
            ("name", get(&tool, "name")),
        ])
    } else {
        JsValue::NULL
    };
    let data = edit_data(g, &tool, &h)?;
    let eh = edit_host(g.clone(), &tool, h);
    Ok((head, data, eh, is_new))
}
fn page_handlers(g: &Rc<G>, tool: &JsValue) -> R<H> {
    let on_save: Box<dyn Fn(JsValue) -> R<()>> = {
        let (g, tool) = (g.clone(), tool.clone());
        Box::new(move |data| {
            if tool.is_truthy() {
                let id = pget(&tool, "id")?;
                g.c("updateTool", &[id.clone(), data.clone()])?;
                pg(|p| p.sel = id);
            } else {
                let n = g.c("addTool", &[data.clone()])?;
                let id = pget(&n, "id")?;
                pg(|p| {
                    p.sel = id;
                    p.new = false;
                });
            }
            // Art geändert/neu: Filter folgt, damit das Werkzeug sichtbar bleibt
            let filter = pg(|p| p.filter.clone());
            let ty = get(&data, "type");
            if filter != JsValue::from("all") && ty.is_truthy() && ty != filter {
                set_type_filter(ty);
            }
            render(true)
        })
    };
    let (filter, is_new) = pg(|p| (p.filter.clone(), p.new));
    let on_cancel: Option<Box<dyn Fn() -> R<JsValue>>> = if is_new {
        Some(Box::new(move || {
            pg(|p| p.new = false);
            render(true)?;
            Ok(JsValue::UNDEFINED)
        }))
    } else {
        None
    };
    let on_delete: Option<Box<dyn Fn() -> R<JsValue>>> = if tool.is_truthy() && len(&g.c("getTools", &[])?)? > 1.0 {
        let (g, tool) = (g.clone(), tool.clone());
        Some(Box::new(move || {
            if !confirm(&tws(&g, "tool.confirmDelete", &[("name", get(&tool, "name"))])?)? {
                return Ok(false.into());
            }
            g.c("removeTool", &[get(&tool, "id")])?;
            pg(|p| p.sel = JsValue::NULL);
            render(true)?;
            Ok(true.into())
        }))
    } else {
        None
    };
    Ok(H {
        compact: false,
        new_type: if filter == JsValue::from("all") { JsValue::UNDEFINED } else { filter },
        on_save,
        on_cancel,
        on_delete,
    })
}

fn page_host(g: &Rc<G>) -> JsValue {
    let gg = g.clone();
    let chip = fr1(|f| chip_click(f).map(|_| JsValue::UNDEFINED));
    let search = fr1(|v| {
        pg(|p| p.search = v);
        render(false).map(|_| JsValue::UNDEFINED)
    });
    let group = fr1(|ty| group_click(ty).map(|_| JsValue::UNDEFINED));
    let select = fr1(|id| {
        pg(|p| {
            p.sel = id;
            p.new = false;
        });
        render(true).map(|_| JsValue::UNDEFINED)
    });
    let def = {
        let g = gg.clone();
        fr1(move |id| g.c("setActiveTool", &[id]).map(|_| JsValue::UNDEFINED))
    };
    let add = fr0(|| {
        pg(|p| p.new = true);
        render(true).map(|_| JsValue::UNDEFINED)
    });
    let dup = fr0(|| dup_click().map(|_| JsValue::UNDEFINED));
    let up = fr0(|| move_click(-1).map(|_| JsValue::UNDEFINED));
    let down = fr0(|| move_click(1).map(|_| JsValue::UNDEFINED));
    let setting = {
        let g = gg.clone();
        fr2(move |key, v| {
            let text = ["material", "rigid", "router", "dial"].contains(&jstr(&key).as_str());
            let val: JsValue = if text { v } else { pf(&obj(&[("v", v)]), "v").into() };
            let o: JsValue = Object::new().into();
            let _ = Reflect::set(&o, &key, &val);
            g.c("setToolSettings", &[o])
        })
    };
    let dial_ok = {
        let g = gg.clone();
        fr1(move |v| Ok(g.c("parseDial", &[v])?.is_truthy().into()))
    };
    let matdb = {
        let g = gg.clone();
        fr0(move || g.c("openMaterialDb", &[]))
    };
    let all = fr0(|| all_click().map(|_| JsValue::UNDEFINED));
    obj(&[
        ("chip", chip),
        ("search", search),
        ("group", group),
        ("select", select),
        ("def", def),
        ("add", add),
        ("dup", dup),
        ("up", up),
        ("down", down),
        ("setting", setting),
        ("dialOk", dial_ok),
        ("matdb", matdb),
        ("all", all),
    ])
}

// Aktionen des Reiters (vom Rust-Reiter gerufen)
fn chip_click(f: JsValue) -> R<()> {
    let g = host();
    set_type_filter(f.clone());
    // gewähltes Werkzeug passt nicht zum Filter: erstes passendes zeigen; neues Werkzeug bekommt die Art des Filters
    let (is_new, sel) = pg(|p| (p.new, p.sel.clone()));
    let st = g.c("getTool", &[sel.clone()])?;
    let st_ty = if st.is_null() || st.is_undefined() {
        JsValue::UNDEFINED
    } else {
        get(&st, "type")
    };
    let swap = !is_new && f != JsValue::from("all") && st_ty != f;
    if swap {
        let first = tools(&g)?.into_iter().find(|tl| get(tl, "type") == f);
        let id = first.map(|tl| get(&tl, "id")).unwrap_or(JsValue::UNDEFINED);
        pg(|p| p.sel = if id.is_truthy() { id } else { sel });
    }
    render(is_new || swap)
}
fn group_click(ty: JsValue) -> R<()> {
    let closed = pg(|p| p.closed.clone());
    if !closed.delete(&ty) {
        closed.add(&ty);
    }
    let list = Array::from(&closed);
    ls_set(CLOSED_KEY, &stringify(&list.into())?);
    render(false)
}
fn dup_click() -> R<()> {
    let g = host();
    let sel = pg(|p| p.sel.clone());
    if !sel.is_truthy() {
        return Ok(());
    }
    let c = g.c("duplicateTool", &[sel])?;
    if c.is_truthy() {
        pg(|p| p.sel = get(&c, "id"));
        render(true)?;
    }
    Ok(())
}
/// ▲▼ tauscht mit dem Nachbarn in der sichtbaren Liste (gefiltert/gruppiert: gleiche Art)
fn move_click(dir: i64) -> R<()> {
    let g = host();
    let tools = tools(&g)?;
    let sel = pg(|p| p.sel.clone());
    let n = if sel.is_truthy() {
        let types = present_types(&g, &tools)?;
        move_neighbor(&g, &tools, &types, dir)?
    } else {
        None
    };
    if let Some(n) = n {
        if sel.is_truthy() {
            g.c("swapTools", &[sel, get(&n, "id")])?;
        }
    }
    render(true)
}
/// Alle Werkzeuge für das gewählte Material neu berechnen
fn all_click() -> R<()> {
    let g = host();
    let mat = get(&g.v("toolSettings"), "material");
    let name = g.c("materialName", &[mat.clone()])?;
    let n = len(&g.c("getTools", &[])?)?;
    if !confirm(&tws(&g, "tl.set.allConfirm", &[("mat", name), ("n", n.into())])?)? {
        return Ok(());
    }
    for tl in tools(&g)? {
        let r = g.c("calcCutData", &[tl.clone(), mat.clone()])?;
        let data = obj(&[
            ("rpm", get(&r, "rpm")),
            ("feedrate", get(&r, "feedrate")),
            ("plungeFeed", get(&r, "plungeFeed")),
            ("stepZ", get(&r, "stepZ")),
        ]);
        g.c("updateTool", &[get(&tl, "id"), data])?;
    }
    render(true)
}

/// Seite neu zeichnen. with_editor=false: nur Liste/Einstellungen (Editor-Eingaben bleiben stehen)
fn render(with_editor: bool) -> R<()> {
    let g = host();
    let page = web_sys::window().unwrap().document().unwrap().get_element_by_id("tool-page");
    let Some(page) = page else { return Ok(()) };
    let tools = items(&g.c("getTools", &[])?)?;
    let (is_new, sel) = pg(|p| (p.new, p.sel.clone()));
    if !is_new && (!sel.is_truthy() || !g.c("getTool", &[sel])?.is_truthy()) {
        let aid = active_id(&g)?;
        let first = tools.get(0);
        let fid = if first.is_null() || first.is_undefined() {
            JsValue::UNDEFINED
        } else {
            get(&first, "id")
        };
        let id = if aid.is_truthy() {
            aid
        } else if fid.is_truthy() {
            fid
        } else {
            JsValue::NULL
        };
        pg(|p| p.sel = id);
    }
    // Stand jetzt festhalten, gezeichnet wird im nächsten Mikroschritt (wie vorher nach dem Laden)
    let st = stringify(&page_state(&g)?)?;
    let ed = if with_editor { Some(page_editor(&g)?) } else { None };
    spawn_local(async move {
        let _ = draw(&g, page, st, ed);
    });
    Ok(())
}
fn draw(g: &Rc<G>, page: web_sys::Element, st: String, ed: Option<(JsValue, JsValue, JsValue, bool)>) -> R<()> {
    let skel = pg(|p| p.skel);
    if !skel || page.query_selector(".tlp")?.is_none() {
        let mut rigids = vec![];
        for r in list(g, "RIGIDITIES")? {
            let label = g.t(&format!("tl.rigid.{}", jstr(&r)))?;
            rigids.push(obj(&[("v", r), ("label", label)]));
        }
        let mut routers = vec![];
        for r in list(g, "ROUTER_MODELS")? {
            let label = g.t(&format!("tl.router.{}", jstr(&r)))?;
            routers.push(obj(&[("v", r), ("label", label)]));
        }
        let init = stringify(&obj(&[
            ("rigids", rigids.into_iter().collect::<Array>().into()),
            ("routers", routers.into_iter().collect::<Array>().into()),
        ]))?;
        let texts = rust_texts(g)?;
        crate::tooled::mount_tool_page(page.clone().unchecked_into(), &texts, &init, page_host(g))?;
        pg(|p| p.skel = true);
    }
    crate::tooled::tool_page_state(&st)?;
    if let Some((head, data, host, focus)) = ed {
        let json = stringify(&obj(&[("head", head), ("edit", data), ("focus", focus.into())]))?;
        crate::tooled::tool_page_editor(&json, host)?;
    }
    Ok(())
}

/// Sprache gewechselt: Seite komplett neu aufbauen
#[wasm_bindgen]
pub fn tool_page_table(host: JsValue) -> Result<(), JsValue> {
    host_set(host);
    if let Some(page) = web_sys::window().unwrap().document().unwrap().get_element_by_id("tool-page") {
        page.set_inner_html("");
    }
    pg(|p| p.skel = false);
    render(true)
}

#[wasm_bindgen]
pub fn tool_page_init(host: JsValue) -> Result<(), JsValue> {
    let g = host_set(host);
    let ev = jstr(&g.v("TOOLS_CHANGED"));
    listen(&web_sys::window().unwrap().into(), &ev, |_| {
        let _ = render(false);
    });
    render(true)
}
