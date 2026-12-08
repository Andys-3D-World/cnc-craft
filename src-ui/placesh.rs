//! FESTE SPANNPLÄTZE: SPERRGRUND, RECHNUNG, „NULLPUNKT HIERHER“ UND „BACKEN EINFÜGEN“ IN RUST – vorher src/ui/placesPanel.ts.
//!
//! „Nullpunkt hierher“ setzt X/Y mit einem G10-Befehl, es FÄHRT NICHTS, Z bleibt. Vor dem Senden wird nach der Rückfrage
//! alles noch einmal geprüft (andere Maschine, Job, Alarm, Rohteil). Den G10-Befehl selbst rechnet places.rs (über den
//! host `placesNow`) – er geht unverändert hinaus. Nur GRBL-Familie und nur nach der Referenzfahrt.
//! host: t, log, machine, sendAndWait, activeSetup, streamState, loadedJobSide, viewSide, wcsAvailable, wcsLocked, rotary(),
//! isPlasma, isLathe, reportsInches, zeroBlockedNow, placesNow, fromZeroNow, getStock, activePlace, askChoice, fmtLenU,
//! selectWcs, app, createPolyline, makeRectPoints, K, KEEP_MARGIN, checkpoint, redraw.
use crate::edcmd::{aw, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::Array;
use std::cell::Cell;
use wasm_bindgen::prelude::*;

thread_local! {
    /// G10 ist unterwegs: Nullpunkt gesperrt („busy“)
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// `x | 0` wie in JS
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}

fn machine(g: &G) -> JsValue {
    g.v("machine")
}
fn setting(g: &G, k: &str) -> R<JsValue> {
    mc(&pget(&machine(g), "settings")?, "get", &[k.into()])
}
/// `parseFloat(machine.settings.get(k) ?? "")`
fn num(g: &G, k: &str) -> R<f64> {
    let v = setting(g, k)?;
    let v = if v.is_null() || v.is_undefined() { JsValue::from("") } else { v };
    Ok(jnum(&crate::edcmd::global_fn("parseFloat").call1(&JsValue::NULL, &v)?))
}
/// wie in limitGuard.ts: Referenzfahrt eingeschaltet und seither kein Alarm
fn homed(g: &G) -> R<bool> {
    if (to_int32(num(g, "$22")?) & 1) != 1 {
        return Ok(false);
    }
    let hs = pget(&machine(g), "homeState")?;
    Ok(hs != JsValue::from("lost") && hs != JsValue::from("pending"))
}
fn status_xy(g: &G, k: &str, i: u32) -> R<f64> {
    Ok(jnum(&at(&pget(&pget(&machine(g), "status")?, k)?, i)?))
}
fn current_zero(g: &G) -> R<JsValue> {
    let x = status_xy(g, "mpos", 0)? - status_xy(g, "wpos", 0)?;
    let y = status_xy(g, "mpos", 1)? - status_xy(g, "wpos", 1)?;
    Ok(obj(&[("x", x.into()), ("y", y.into())]))
}
fn mpos_xy(g: &G) -> R<JsValue> {
    Ok(obj(&[("x", status_xy(g, "mpos", 0)?.into()), ("y", status_xy(g, "mpos", 1)?.into())]))
}
fn block_input(g: &G) -> R<JsValue> {
    let back = if g.c("activeSetup", &[])?.is_truthy() {
        let loaded = jnum(&pget(&pget(&g.v("streamState"), "loadedLines")?, "length")?);
        let side = if loaded != 0.0 && !loaded.is_nan() { g.c("loadedJobSide", &[])? } else { g.c("viewSide", &[])? };
        side == JsValue::from("back")
    } else {
        false
    };
    let m = machine(g);
    let connected = pget(&m, "connected")?;
    let grbl = g.c("wcsAvailable", &[])?;
    let on = get(&g.c("rotary", &[])?, "on");
    let rotary = if on.is_truthy() { JsValue::from(!g.c("isPlasma", &[])?.is_truthy()) } else { on };
    let locked = if BUSY.with(|b| b.get()) { JsValue::TRUE } else { g.c("wcsLocked", &[])? };
    let homed = homed(g)?;
    let inches = g.c("reportsInches", &[setting(g, "$13")?])?;
    Ok(obj(&[
        ("connected", connected),
        ("grbl", grbl),
        ("rotary", rotary),
        ("back", back.into()),
        ("locked", locked),
        ("homed", homed.into()),
        ("inches", inches),
    ]))
}
fn blocked(g: &G) -> R<JsValue> {
    g.c("zeroBlockedNow", &[block_input(g)?])
}
/// Rechnung für einen Platz (nur Rust, places.rs); s fehlt = aktuelles Rohteil
fn calc(g: &G, p: &JsValue, s: Option<JsValue>) -> R<JsValue> {
    let s = match s {
        Some(s) => s,
        None => g.c("getStock", &[])?,
    };
    g.c("placesNow", &[p.clone(), s, current_zero(g)?, mpos_xy(g)?, block_input(g)?])
}
fn log(g: &G, m: JsValue) -> R<()> {
    g.c("log", &[m]).map(|_| ())
}
/// $$ holen, falls noch unbekannt – ohne $22 wüssten wir nicht, ob die Maschine referenziert
async fn need_settings(g: &G) -> R<()> {
    if mc(&pget(&machine(g), "settings")?, "has", &["$22".into()])?.is_truthy() || g.c("wcsLocked", &[])?.is_truthy() {
        return Ok(());
    }
    if let Ok(p) = g.c("sendAndWait", &["$$".into(), 5000.into(), true.into()]) {
        let _ = aw(p).await; // dann gilt „nicht referenziert“
    }
    Ok(())
}
fn why_log(g: &G, why: &JsValue) -> R<()> {
    log(g, g.t(&format!("place.why.{}", jstr(why)))?)
}

/// X/Y-Nullpunkt auf den Platz setzen. Es fährt nichts; vor dem Senden wird alles noch einmal geprüft
async fn zero_here(g: &G) -> R<()> {
    let p = g.c("activePlace", &[])?;
    if !p.is_truthy() || BUSY.with(|b| b.get()) || g.c("isLathe", &[])?.is_truthy() {
        return Ok(());
    }
    need_settings(g).await?;
    let why = blocked(g)?;
    if why.is_truthy() {
        return why_log(g, &why);
    }
    let s = g.c("getStock", &[])?;
    let z = pget(&calc(g, &p, Some(s.clone()))?, "zero")?;
    let conn = pget(&machine(g), "port")?;
    let fmt = |v: JsValue| g.c("fmtLenU", &[v]);
    let wcs = {
        let a = pget(&p, "wcs")?;
        if a.is_truthy() {
            a
        } else {
            let b = pget(&machine(g), "wcs")?;
            if b.is_truthy() {
                b
            } else {
                "G54".into()
            }
        }
    };
    let text = g.tw(
        "place.ask",
        &[
            ("name", pget(&p, "name")?),
            ("corner", g.t(&format!("place.c.{}", jstr(&pget(&p, "corner")?)))?),
            ("w", fmt(pget(&s, "w")?)?),
            ("h", fmt(pget(&s, "h")?)?),
            ("x", fmt(pget(&z, "x")?)?),
            ("y", fmt(pget(&z, "y")?)?),
            ("wcs", wcs),
        ],
    )?;
    let choices = Array::of2(
        &obj(&[("key", "yes".into()), ("label", g.t("place.askYes")?), ("primary", true.into())]),
        &obj(&[("key", "no".into()), ("label", g.t("ko.cancel")?), ("cancel", true.into())]),
    );
    let go = aw(g.c("askChoice", &[g.t("place.zero")?, text, choices.into()])?).await?;
    if go != JsValue::from("yes") {
        return Ok(());
    }
    // während des Fensters kann sich alles geändert haben (andere Maschine, Job, Alarm, Rohteil)
    let q = g.c("activePlace", &[])?;
    let z2 = if q.is_truthy() { pget(&calc(g, &q, None)?, "zero")? } else { q.clone() };
    let changed = !q.is_truthy()
        || !z2.is_truthy()
        || pget(&q, "id")? != pget(&p, "id")?
        || pget(&machine(g), "port")? != conn
        || pget(&z2, "x")? != pget(&z, "x")?
        || pget(&z2, "y")? != pget(&z, "y")?;
    if changed {
        return log(g, g.t("place.changed")?);
    }
    let why = blocked(g)?;
    if why.is_truthy() {
        return why_log(g, &why);
    }
    let pw = pget(&p, "wcs")?;
    if pw.is_truthy() && pget(&machine(g), "wcs")? != pw {
        aw(g.c("selectWcs", &[pw.clone()])?).await?;
        if pget(&machine(g), "wcs")? != pw {
            return Ok(()); // selectWcs hat gemeldet, warum
        }
    }
    let why = blocked(g)?;
    if why.is_truthy() || pget(&machine(g), "port")? != conn {
        let w = if why.is_truthy() { why } else { "connect".into() };
        return why_log(g, &w);
    }
    BUSY.with(|b| b.set(true));
    let r: R<()> = async {
        // G10-Befehl aus der Lage von jetzt; das Rohteil ist dasselbe wie oben geprüft (z2 = z)
        let cmd = pget(&calc(g, &p, None)?, "command")?;
        let a = aw(g.c("sendAndWait", &[cmd, 4000.into(), true.into()])?).await?;
        let m = if pget(&a, "ok")?.is_truthy() { g.tw("place.done", &[("name", pget(&p, "name")?)])? } else { g.t("place.failed")? };
        log(g, m)
    }
    .await;
    let out = if r.is_err() { g.t("place.failed").and_then(|m| log(g, m)) } else { Ok(()) };
    BUSY.with(|b| b.set(false));
    out
}

/// Backen als Sperrzonen in die Zeichnung: Eilfahrten darüber werden angehoben. Früher eingefügte Backen werden ersetzt
fn insert_jaws(g: &G) -> R<()> {
    let p = g.c("activePlace", &[])?;
    let j = if p.is_truthy() { pget(&calc(g, &p, None)?, "jaws")? } else { p.clone() };
    if !p.is_truthy() || !j.is_truthy() {
        return Ok(());
    }
    let k = jnum(&g.v("K"));
    let margin = g.v("KEEP_MARGIN");
    let made = Array::new();
    for key in ["fixed", "moving"] {
        let r = pget(&j, key)?;
        let (x, y) = (jnum(&pget(&r, "x")?), jnum(&pget(&r, "y")?));
        let (rx, ry) = (&pget(&r, "x")? + &pget(&r, "w")?, &pget(&r, "y")? + &pget(&r, "h")?);
        let pts = g.c("makeRectPoints", &[(x * k).into(), (y * k).into(), (jnum(&rx) * k).into(), (jnum(&ry) * k).into()])?;
        let sh = g.c("createPolyline", &[pts, true.into(), "outside".into()])?;
        set(&sh, "keepOut", obj(&[("height", pget(&p, "jawZ")?), ("margin", margin.clone())]));
        set(&sh, "placeJaw", true);
        made.push(&sh);
    }
    let st = g.c("app", &[])?;
    let keep = mc(&pget(&st, "shapes")?, "filter", &[Closure::<dyn Fn(JsValue) -> bool>::new(|s: JsValue| !get(&s, "placeJaw").is_truthy()).into_js_value()])?;
    let all: Array = keep.unchecked_into::<Array>().concat(&made);
    set(&st, "shapes", all);
    set(&st, "selectedShapeIds", Array::new());
    g.c("checkpoint", &[])?;
    g.c("redraw", &[])?;
    let z = g.c("fmtLenU", &[&pget(&p, "jawZ")? + &margin])?;
    log(g, g.tw("place.jawsDone", &[("z", z)])?)
}

/// Rechnung für einen Platz (Ecken, Nullpunkt, G10-Befehl, Abweichung, Backen, Sperrgrund)
#[wasm_bindgen]
pub fn places_calc(host: JsValue, place: JsValue) -> Result<JsValue, JsValue> {
    calc(&G(host), &place, None)
}
/// Warum der Nullpunkt gerade nicht gesetzt werden darf ("" = darf)
#[wasm_bindgen]
pub fn places_blocked(host: JsValue) -> Result<JsValue, JsValue> {
    blocked(&G(host))
}
/// Referenzfahrt eingeschaltet und seither kein Alarm?
#[wasm_bindgen]
pub fn places_homed(host: JsValue) -> Result<bool, JsValue> {
    homed(&G(host))
}
/// Maschinen-Lage X/Y
#[wasm_bindgen]
pub fn places_mpos(host: JsValue) -> Result<JsValue, JsValue> {
    mpos_xy(&G(host))
}
/// Aus dem gesetzten Nullpunkt die Stelle einer Ecke
#[wasm_bindgen]
pub fn places_from_zero(host: JsValue, corner: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let z = current_zero(&g)?;
    let s = g.c("getStock", &[])?;
    g.c("fromZeroNow", &[z, s, corner])
}
/// $$ holen, falls $22 noch unbekannt (Promise)
#[wasm_bindgen]
pub fn places_need_settings(host: JsValue) -> JsValue {
    let g = G(host);
    crate::edcmd::go(async move { need_settings(&g).await })
}
/// „Nullpunkt hierher“ (Promise)
#[wasm_bindgen]
pub fn places_zero_here(host: JsValue) -> JsValue {
    let g = G(host);
    crate::edcmd::go(async move { zero_here(&g).await })
}
/// „Backen einfügen“
#[wasm_bindgen]
pub fn places_insert_jaws(host: JsValue) -> Result<(), JsValue> {
    insert_jaws(&G(host))
}
