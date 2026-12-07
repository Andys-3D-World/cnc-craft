//! MATERIAL-VORLAGEN FÜR LASER UND PLASMA: BRÜCKE IN RUST – vorher src/ui/laserPresetDialog.ts,
//! plasmaPresetDialog.ts und ownPresetSection.ts.
//!
//! Laser: Laserart + Watt einstellen, dann je Material/Dicke/Arbeit mit ＋ eine Ebene mit Startwerten anlegen (Gravur-
//! Ebenen vor die Schneide-Ebenen). Plasma: Geräteklasse wählen, je Material und Blechdicke einen Schnitt anlegen.
//! Oben jeweils „Meine Vorlagen“ (ownPresets.ts). Die Werte selbst und ihre Umrechnung bleiben in laserPresets.ts /
//! plasmaPresets.ts; das Fenster ist presets.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Reflect, JSON};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const LASER_KEY: &str = "cnc_craft_laser_presets";
const PLASMA_KEY: &str = "cnc_craft_plasma_presets";

/// `String(Math.round(v * 100) / 100)`
fn f2(v: f64) -> JsValue {
    jstr(&(Math::round(v * 100.0) / 100.0).into()).into()
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}
/// `JSON.parse(localStorage.getItem(key) || "{}")`
fn stored(key: &str) -> R<JsValue> {
    let s = storage().and_then(|ls| ls.get_item(key).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "{}".into());
    JSON::parse(&s)
}
fn store(key: &str, v: &JsValue) {
    if let (Some(ls), Ok(s)) = (storage(), stringify(v)) {
        let _ = ls.set_item(key, &s);
    }
}
fn confirm(msg: &JsValue) -> bool {
    web_sys::window().map(|w| w.confirm_with_message(&jstr(msg)).unwrap_or(false)).unwrap_or(false)
}
/// `Number(x) || d`
fn num_or(v: &JsValue, d: f64) -> f64 {
    let n = jnum(v);
    if n == 0.0 || n.is_nan() { d } else { n }
}
fn texts(g: &G, prefixes: &[&str], extra: &[&str]) -> R<String> {
    let o = Object::new();
    let keys = Array::new();
    for p in prefixes {
        for k in items(&g.c("keysWithPrefix", &[(*p).into()])?)?.iter() {
            keys.push(&k);
        }
    }
    for k in extra {
        keys.push(&(*k).into());
    }
    for k in keys.iter() {
        Reflect::set(&o, &k, &g.c("t", &[k.clone()])?)?;
    }
    stringify(&o.into())
}
fn drop_overlay(id: &str) {
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(id)) {
        e.remove();
    }
}
fn find_id(list: &JsValue, id: &JsValue) -> R<Option<JsValue>> {
    for x in items(list)?.iter() {
        if pget(&x, "id")? == *id {
            return Ok(Some(x));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------------------------------------------
// „Meine Vorlagen“ (vorher ownPresetSection.ts)
// ---------------------------------------------------------------------------------------------------------------

/// Art der eigenen Vorlagen und was dazugehört
#[derive(Clone)]
struct Own {
    g: G,
    kind: &'static str,
    on_added: JsValue,
}

impl Own {
    /// Ebenen / Schnitte der Bibliothek: { id, name, values }
    fn sources(&self) -> R<Array> {
        let list = if self.kind == "laser" { self.g.c("getLayers", &[])? } else { self.g.c("getCuts", &[])? };
        let out = Array::new();
        for x in items(&list)?.iter() {
            out.push(&obj(&[("id", pget(&x, "id")?), ("name", pget(&x, "name")?), ("values", x)]));
        }
        Ok(out)
    }
    fn info(&self, d: &JsValue) -> R<JsValue> {
        if self.kind == "laser" {
            let n = |k: &str, def: f64| -> R<JsValue> { Ok(num_or(&pget(d, k)?, def).into()) };
            self.g.tw("own.laserInfo", &[("p", n("power", 0.0)?), ("v", n("speed", 0.0)?), ("n", n("passes", 1.0)?)])
        } else {
            plasma_info(&self.g, d)
        }
    }
    fn apply(&self, label: JsValue, data: &JsValue) -> R<()> {
        let o = Object::assign(&Object::new(), data.unchecked_ref());
        Reflect::set(&o, &"name".into(), &label)?;
        let made = self.g.c(if self.kind == "laser" { "addLayer" } else { "addCut" }, &[o.into()])?;
        fcall(&self.on_added, &JsValue::NULL, &[pget(&made, "id")?], "onAdded").map(|_| ())
    }
    fn own(&self) -> R<JsValue> {
        self.g.c("ownPresets", &[self.kind.into()])
    }
    fn data(&self) -> R<String> {
        let src = Array::new();
        for s in self.sources()?.iter() {
            src.push(&obj(&[("id", get(&s, "id")), ("name", get(&s, "name"))]));
        }
        let own = Array::new();
        for p in items(&self.own()?)?.iter() {
            own.push(&obj(&[("id", pget(&p, "id")?), ("label", pget(&p, "label")?), ("info", self.info(&pget(&p, "data")?)?)]));
        }
        stringify(&obj(&[("sources", src.into()), ("own", own.into())]))
    }
    /// Felder ownData / ownStore / ownApply / ownDel ins Objekt des Fensters
    fn put(&self, host: &JsValue) {
        let a = self.clone();
        set(host, "ownData", Closure::<dyn Fn() -> R<String>>::new(move || a.data()).into_js_value());
        let a = self.clone();
        // gibt true, wenn gespeichert (dann neu zeichnen)
        set(
            host,
            "ownStore",
            Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |id: JsValue| {
                let Some(s) = find_id(&a.sources()?.into(), &id)? else { return Ok(false) };
                a.g.c("addOwnPreset", &[a.kind.into(), get(&s, "name"), get(&s, "values")])?;
                Ok(true)
            })
            .into_js_value(),
        );
        let a = self.clone();
        set(
            host,
            "ownApply",
            Closure::<dyn Fn(JsValue) -> R<()>>::new(move |id: JsValue| {
                if let Some(p) = find_id(&a.own()?, &id)? {
                    a.apply(pget(&p, "label")?, &pget(&p, "data")?)?;
                }
                Ok(())
            })
            .into_js_value(),
        );
        let a = self.clone();
        set(
            host,
            "ownDel",
            Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |id: JsValue| {
                let Some(p) = find_id(&a.own()?, &id)? else { return Ok(false) };
                if !confirm(&a.g.tw("own.delConfirm", &[("name", pget(&p, "label")?)])?) {
                    return Ok(false);
                }
                a.g.c("removeOwnPreset", &[a.kind.into(), pget(&p, "id")?])?;
                Ok(true)
            })
            .into_js_value(),
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Laser
// ---------------------------------------------------------------------------------------------------------------

fn ref_watt(g: &G, kind: &JsValue) -> JsValue {
    Reflect::get(&g.v("REF_WATT"), kind).unwrap_or(JsValue::UNDEFINED)
}

/// gespeicherte Laserart und Watt
fn laser_load(g: &G) -> (JsValue, JsValue) {
    let r = (|| -> R<(JsValue, JsValue)> {
        let s = stored(LASER_KEY)?;
        let k = pget(&s, "kind")?;
        let kind: JsValue = if g.incl("LASER_KINDS", &k) { k } else { "diode".into() };
        let w = jnum(&pget(&s, "watt")?);
        let watt = if w > 0.0 { w.into() } else { ref_watt(g, &kind) };
        Ok((kind, watt))
    })();
    r.unwrap_or_else(|_| ("diode".into(), ref_watt(g, &"diode".into())))
}

/// Art und Watt aus den Feldern (ungültige Watt → übliche Leistung der Art)
fn read_kw(g: &G, kind_text: &JsValue, watt_text: &JsValue) -> (JsValue, JsValue) {
    let kind: JsValue = if g.incl("LASER_KINDS", kind_text) { kind_text.clone() } else { "diode".into() };
    let w = js_sys::parse_float(&jstr(watt_text));
    let watt = if w.is_finite() && w > 0.0 { w.into() } else { ref_watt(g, &kind) };
    (kind, watt)
}

/// Name der neuen Ebene, z. B. „Pappel-Sperrholz 3 mm schneiden“
fn laser_name(g: &G, p: &JsValue) -> R<JsValue> {
    let mat = g.t(&format!("llib.mat.{}", jstr(&pget(p, "mat")?)))?;
    let op = g.t(&format!("llib.pre.{}", jstr(&pget(p, "op")?)))?;
    let thick = pget(p, "thick")?;
    if jnum(&thick) > 0.0 {
        g.tw("llib.pre.nameThick", &[("m", mat), ("d", f2(jnum(&thick))), ("op", op)])
    } else {
        g.tw("llib.pre.name", &[("m", mat), ("op", op)])
    }
}

fn done_key(p: &JsValue, kind: &JsValue, watt: &JsValue) -> R<String> {
    Ok(format!("{}{}{}", jstr(&pget(p, "id")?), jstr(kind), jstr(watt)))
}

/// Zeilen der Liste: passende Vorlagen zuerst; done = schon angelegt (für diese Art + Watt)
fn laser_rows(g: &G, k: &JsValue, w: &JsValue, added: &HashSet<String>) -> R<String> {
    let (kind, watt) = read_kw(g, k, w);
    let mut list: Vec<(bool, JsValue)> = Vec::new();
    for p in items(&g.v("PRESETS"))?.iter() {
        list.push((!Reflect::get(&p, &kind).unwrap_or(JsValue::UNDEFINED).is_truthy(), p));
    }
    // stabil wie Array.prototype.sort
    list.sort_by_key(|(off, _)| *off);
    let rows = Array::new();
    for (_, p) in list {
        let v = g.c("presetValues", &[p.clone(), kind.clone(), watt.clone()])?;
        let done = added.contains(&done_key(&p, &kind, &watt)?);
        let vals: JsValue = if v.is_truthy() {
            let passes = pget(&v, "passes")?;
            let more = if jnum(&passes) > 1.0 { format!(" · {}×", jstr(&passes)) } else { String::new() };
            format!("{} % · {}{more}", jstr(&pget(&v, "power")?), jstr(&g.c("fmtFeed", &[pget(&v, "speed")?])?)).into()
        } else {
            g.t("llib.pre.unsuited")?
        };
        let weak = if v.is_truthy() && pget(&v, "weak")?.is_truthy() { g.t("llib.pre.weak")? } else { "".into() };
        let n = pget(&p, "note")?;
        let note = if n.is_truthy() { g.t(&jstr(&n))? } else { "".into() };
        rows.push(&obj(&[
            ("id", pget(&p, "id")?),
            ("cut", (pget(&p, "op")? == JsValue::from("cut")).into()),
            ("name", laser_name(g, &p)?),
            ("vals", vals),
            ("weak", weak),
            ("note", note),
            ("off", (!v.is_truthy() || done).into()),
            ("done", done.into()),
        ]));
    }
    let note = if kind == JsValue::from("fiber") { g.t("llib.pre.fiberNote")? } else { "".into() };
    stringify(&obj(&[("note", note), ("rows", rows.into())]))
}

/// Ebene aus einer Vorlage anlegen (Gravieren vor Schneiden); false = passt nicht
fn laser_add(g: &G, p: &JsValue, kind: &JsValue, watt: &JsValue, on_added: &JsValue) -> R<bool> {
    // Laserleistung und Tempo: Rust und Fenster rechnen beide, Rusts Werte gelten nur, wenn sie gleich sind (ruleSure)
    let (g1, p1, k1, w1) = (g.clone(), p.clone(), kind.clone(), watt.clone());
    let ts = Closure::<dyn Fn() -> R<JsValue>>::new(move || g1.c("presetValues", &[p1.clone(), k1.clone(), w1.clone()])).into_js_value();
    let call: Array = ["presetValues".into(), p.clone(), kind.clone(), watt.clone()].iter().collect();
    let v = g.c("ruleSure", &[call.into(), ts])?;
    if !v.is_truthy() {
        return Ok(false);
    }
    store(LASER_KEY, &obj(&[("kind", kind.clone()), ("watt", watt.clone())]));
    let engrave = pget(p, "op")? == JsValue::from("engrave");
    let (power, speed) = (pget(&v, "power")?, pget(&v, "speed")?);
    let layer = obj(&[
        ("name", laser_name(g, p)?),
        ("mode", (if engrave { "fill" } else { "line" }).into()),
        ("power", power.clone()),
        ("speed", speed.clone()),
        ("fillPower", power),
        ("fillSpeed", speed),
        ("passes", pget(&v, "passes")?),
        ("interval", Reflect::get(&g.v("LINE_INTERVAL"), kind).unwrap_or(JsValue::UNDEFINED)),
        ("angle", 0.into()),
        ("air", (!engrave).into()),
        ("leadIn", 0.into()),
        ("material", g.t(&format!("llib.mat.{}", jstr(&pget(p, "mat")?)))?),
        ("thickness", pget(p, "thick")?),
        ("notes", g.tw("llib.pre.layerNote", &[("kind", g.t(&format!("llib.pre.kind.{}", jstr(kind)))?), ("w", f2(jnum(watt)))])?),
    ]);
    let l = g.c("addLayer", &[layer])?;
    let id = pget(&l, "id")?;
    // Gravieren vor Schneiden: nach oben über alle Linien-Ebenen
    if engrave {
        for _ in 0..500 {
            let ls = items(&g.c("getLayers", &[])?)?;
            let i = ls.iter().position(|x| get(&x, "id") == id).map(|i| i as i64).unwrap_or(-1);
            if i <= 0 || pget(&ls.get(i as u32 - 1), "mode")? != JsValue::from("line") {
                break;
            }
            g.c("moveLayer", &[id.clone(), (-1).into()])?;
        }
    }
    fcall(on_added, &JsValue::NULL, &[id], "onAdded")?;
    Ok(true)
}

fn laser_host(g: &G, on_added: &JsValue) -> JsValue {
    let host: JsValue = Object::new().into();
    Own { g: g.clone(), kind: "laser", on_added: on_added.clone() }.put(&host);
    let added = Rc::new(RefCell::new(HashSet::<String>::new()));
    let g1 = g.clone();
    set(
        &host,
        "refWatt",
        Closure::<dyn Fn(JsValue) -> String>::new(move |k: JsValue| jstr(&ref_watt(&g1, &read_kw(&g1, &k, &"".into()).0))).into_js_value(),
    );
    let (g2, a2) = (g.clone(), added.clone());
    set(&host, "rows", Closure::<dyn Fn(JsValue, JsValue) -> R<String>>::new(move |k, w| laser_rows(&g2, &k, &w, &a2.borrow())).into_js_value());
    let (g3, a3, on3) = (g.clone(), added, on_added.clone());
    set(
        &host,
        "add",
        Closure::<dyn Fn(JsValue, JsValue, JsValue) -> R<bool>>::new(move |id, k, w| {
            let p = find_id(&g3.v("PRESETS"), &id)?;
            let (kind, watt) = read_kw(&g3, &k, &w);
            let Some(p) = p else { return Ok(false) };
            if !laser_add(&g3, &p, &kind, &watt, &on3)? {
                return Ok(false);
            }
            a3.borrow_mut().insert(done_key(&p, &kind, &watt)?);
            Ok(true)
        })
        .into_js_value(),
    );
    host
}

/// host: { t, keysWithPrefix, LASER_KINDS, REF_WATT, LINE_INTERVAL, PRESETS, presetValues, fmtFeed, ruleSure, addLayer,
/// getLayers, moveLayer, ownPresets, addOwnPreset, removeOwnPreset }
#[wasm_bindgen]
pub fn laser_presets_open(host: JsValue, on_added: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let (kind, watt) = laser_load(&g);
    drop_overlay("lpre-overlay");
    let tx = texts(&g, &["llib.pre.", "own."], &[])?;
    let init = stringify(&obj(&[("kind", kind), ("watt", jstr(&watt).into()), ("kinds", g.v("LASER_KINDS"))]))?;
    crate::presets::open_laser_presets(&tx, &init, laser_host(&g, &on_added))
}

// ---------------------------------------------------------------------------------------------------------------
// Plasma
// ---------------------------------------------------------------------------------------------------------------

fn plasma_name(g: &G, p: &JsValue) -> R<JsValue> {
    let m = g.t(&format!("plib.mat.{}", jstr(&pget(p, "mat")?)))?;
    g.tw("ppre.name", &[("m", m), ("d", f2(jnum(&pget(p, "thick")?))), ("a", pget(p, "amps")?)])
}
/// Kurzinfo für Vorlagen (eingebaut und eigene)
fn plasma_info(g: &G, d: &JsValue) -> R<JsValue> {
    let n = |k: &str| -> R<JsValue> { Ok(f2(num_or(&pget(d, k)?, 0.0))) };
    g.tw("ppre.info", &[("v", n("speed")?), ("k", n("kerf")?), ("h", n("pierceHeight")?), ("s", n("pierceDelay")?), ("c", n("cutHeight")?)])
}
/// Schnitt aus einer Vorlage anlegen
fn plasma_add(g: &G, p: &JsValue, on_added: &JsValue) -> R<()> {
    let k = |s: &str| pget(p, s);
    let c = g.c(
        "addCut",
        &[obj(&[
            ("name", plasma_name(g, p)?),
            ("speed", k("speed")?),
            ("kerf", k("kerf")?),
            ("pierceHeight", k("pierceHeight")?),
            ("pierceDelay", k("pierceDelay")?),
            ("cutHeight", k("cutHeight")?),
            ("leadIn", k("leadIn")?),
            ("material", g.t(&format!("plib.mat.{}", jstr(&k("mat")?)))?),
            ("thickness", k("thick")?),
            ("amps", k("amps")?),
            ("notes", g.t("ppre.cutNote")?),
        ])],
    )?;
    fcall(on_added, &JsValue::NULL, &[pget(&c, "id")?], "onAdded").map(|_| ())
}

fn plasma_host(g: &G, on_added: &JsValue) -> JsValue {
    let host: JsValue = Object::new().into();
    Own { g: g.clone(), kind: "plasma", on_added: on_added.clone() }.put(&host);
    let g1 = g.clone();
    set(&host, "ampsText", Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |a| g1.tw("ppre.ampsOpt", &[("a", a)])).into_js_value());
    let g2 = g.clone();
    set(
        &host,
        "rows",
        Closure::<dyn Fn(JsValue) -> R<String>>::new(move |a: JsValue| {
            let out = Array::new();
            for p in items(&g2.v("PLASMA_PRESETS"))?.iter() {
                if pget(&p, "amps")? == a {
                    out.push(&obj(&[("id", pget(&p, "id")?), ("name", plasma_name(&g2, &p)?), ("info", plasma_info(&g2, &p)?)]));
                }
            }
            stringify(&out.into())
        })
        .into_js_value(),
    );
    set(&host, "setAmps", Closure::<dyn Fn(JsValue)>::new(move |a: JsValue| store(PLASMA_KEY, &obj(&[("amps", a)]))).into_js_value());
    let (g3, on3) = (g.clone(), on_added.clone());
    set(
        &host,
        "add",
        Closure::<dyn Fn(JsValue) -> R<bool>>::new(move |id| {
            let p = find_id(&g3.v("PLASMA_PRESETS"), &id)?;
            if let Some(p) = &p {
                plasma_add(&g3, p, &on3)?;
            }
            Ok(p.is_some())
        })
        .into_js_value(),
    );
    host
}

fn plasma_amps(g: &G) -> JsValue {
    let r = (|| -> R<JsValue> {
        let a = pget(&stored(PLASMA_KEY)?, "amps")?;
        Ok(if g.incl("PLASMA_AMPS", &a) { a } else { 40.into() })
    })();
    r.unwrap_or_else(|_| 40.into())
}

/// host: { t, keysWithPrefix, PLASMA_PRESETS, PLASMA_AMPS, addCut, getCuts, ownPresets, addOwnPreset, removeOwnPreset }
#[wasm_bindgen]
pub fn plasma_presets_open(host: JsValue, on_added: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let amps = plasma_amps(&g);
    drop_overlay("ppre-overlay");
    let tx = texts(&g, &["ppre.", "own."], &["llib.pre.close", "llib.pre.add", "llib.pre.added"])?;
    let init = stringify(&obj(&[("amps", amps), ("list", g.v("PLASMA_AMPS"))]))?;
    crate::presets::open_plasma_presets(&tx, &init, plasma_host(&g, &on_added))
}

/// Einzelne Stücke (für den Vergleich mit der alten Fassung)
#[wasm_bindgen]
pub fn presets_parts(host: JsValue, on_added: JsValue) -> JsValue {
    let g = G(host);
    let (k, w) = laser_load(&g);
    obj(&[
        ("laser", laser_host(&g, &on_added)),
        ("plasma", plasma_host(&g, &on_added)),
        ("laserLoad", obj(&[("kind", k), ("watt", w)])),
        ("plasmaAmps", plasma_amps(&g)),
    ])
}
