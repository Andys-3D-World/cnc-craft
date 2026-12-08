//! X/Y ANTASTEN: ABLAUF EINES VERSUCHS IN RUST – vorher xyWhat/xyAttempt/setZero in src/ui/xyProbePanel.ts.
//!
//! Ein Versuch: Ecke außen/innen, Bohrung, Kante oder Mitte aus zwei Seiten antasten, danach den Nullpunkt setzen.
//! Die Fahrten selbst (probeEdge, probeHole, probe…Corner in xyProbe.ts) und der Stopp (abortProbe) bleiben in TS und
//! werden nur gerufen – der Stopp wartet nie auf Rust. Jede Messung wird aufgezeichnet und von xyprobe.rs nachgespielt
//! (nur Vergleich). Den Nullpunkt-Befehl rechnet xyprobe.rs; ohne Antwort wird nichts gesendet.
//! Gestartet wird ein Versuch nur aus dem Abschnitt nach der Rückfrage (xyprobew.rs).
//! host: t, machine, guard, step, xyIO, settled, freshStatus, probeEdge, probeHole, probeInnerCorner, probeOuterCorner,
//! SIDE_OF, XYFail, recordXY, checkAfterNow, importInApp, checkImport, rustOnly, o (Einstellungen des Abschnitts).
use crate::edcmd::{aw, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::*;

/// `e instanceof cls`
fn instance_of(e: &JsValue, cls: &JsValue) -> bool {
    if !(e.is_object() || e.is_function()) || !cls.is_function() {
        return false;
    }
    let proto = get(cls, "prototype");
    let mut p: JsValue = Object::get_prototype_of(e).into();
    while !p.is_null() && !p.is_undefined() {
        if p == proto {
            return true;
        }
        p = Object::get_prototype_of(&p).into();
    }
    false
}
/// `v.toFixed(2)`
fn n2(v: &JsValue) -> R<JsValue> {
    mc(v, "toFixed", &[2.into()])
}
fn f1(f: impl Fn(JsValue) -> JsValue + 'static) -> JsValue {
    Closure::<dyn Fn(JsValue) -> JsValue>::new(f).into_js_value()
}

fn check_run(g: &G, args: JsValue, want: JsValue) -> R<()> {
    let ok = g.c("checkAfterNow", &["xy_probe_check".into(), args.clone(), want.clone(), "xyProbe".into()])?;
    if !ok.is_truthy() && g.c("importInApp", &[])?.is_truthy() {
        g.c("checkImport", &["xy_probe_check".into(), args, want])?;
    }
    Ok(())
}
/// Antasten mit Aufzeichnung: jeder Aufruf geht unverändert an die Maschine; danach vergleicht Rust (nur Vergleich)
async fn checked(g: &G, job: JsValue, run: impl FnOnce(JsValue) -> R<JsValue>) -> R<JsValue> {
    let rec = g.c("recordXY", &[g.v("xyIO")])?;
    let r: R<JsValue> = async { aw(run(pget(&rec, "io")?)?).await }.await;
    let args = || -> R<JsValue> { Ok(obj(&[("job", job.clone()), ("log", pget(&rec, "log")?)])) };
    match r {
        Ok(v) => {
            match args().and_then(|a| check_run(g, a, obj(&[("ok", v.clone())]))) {
                Ok(()) => Ok(v),
                // wie bisher: ein Fehler beim Vergleich landet im catch-Zweig
                Err(e) => {
                    check_run(g, args()?, obj(&[("err", fail_code(g, &e)?)]))?;
                    Err(e)
                }
            }
        }
        Err(e) => {
            check_run(g, args()?, obj(&[("err", fail_code(g, &e)?)]))?;
            Err(e)
        }
    }
}
fn fail_code(g: &G, e: &JsValue) -> R<JsValue> {
    Ok(if instance_of(e, &g.v("XYFail")) { pget(e, "code")? } else { "error".into() })
}
fn mpos(g: &G, i: u32) -> R<JsValue> {
    at(&pget(&pget(&g.v("machine"), "status")?, "mpos")?, i)
}
/// Nullpunkt setzen: gemessen wurde found, die Spitze steht still; Versatz aus der frischen Position
async fn set_zero(g: &G, found: JsValue, val: &JsValue) -> R<bool> {
    if !aw(g.c("settled", &[])?).await?.is_truthy() {
        return Ok(false);
    }
    aw(g.c("freshStatus", &[])?).await?;
    let pos = obj(&[("x", mpos(g, 0)?), ("y", mpos(g, 1)?)]);
    // Nullpunkt-Befehl: nur Rust (xyprobe). Ohne Antwort ein Fehler – der Ablauf fängt ihn ab, es wird nichts gesendet
    let job = obj(&[("job", obj(&[("kind", "zero".into()), ("pos", pos), ("found", found), ("val", val.clone())]))]);
    let ok = f1(|x: JsValue| (x.is_null() || x.is_string()).into());
    let line = g.c("rustOnly", &["xy_probe_check".into(), job, "zeroLine".into(), f1(|r| r), ok])?;
    if !line.is_truthy() {
        return Ok(false);
    }
    if !aw(g.c("step", &["G21".into()])?).await?.is_truthy() {
        return Ok(false);
    }
    Ok(aw(g.c("step", &[line])?).await?.is_truthy())
}
fn side_key(g: &G, dir: &JsValue) -> JsValue {
    Reflect::get(&g.v("SIDE_OF"), dir).unwrap_or(JsValue::UNDEFINED)
}

/// Der Ablauf, der die Maschine fährt
async fn what(g: &G, st: &JsValue, log: &JsValue) -> R<bool> {
    let o = g.v("o");
    let val = obj(&[("x", pget(&o, "vx")?), ("y", pget(&o, "vy")?)]);
    let opts = obj(&[("tip", pget(&o, "tip")?), ("side", pget(&o, "side")?), ("search", pget(&o, "search")?), ("along", pget(&o, "along")?)]);
    let kind = pget(&o, "kind")?;
    if kind == JsValue::from("outer") || kind == JsValue::from("inner") {
        let corner: JsValue = Object::assign(&Object::new(), &Object::from(pget(&o, "corner")?)).into();
        let job = obj(&[("kind", kind.clone()), ("corner", corner.clone()), ("opts", opts.clone())]);
        let f = if kind == JsValue::from("outer") { "probeOuterCorner" } else { "probeInnerCorner" };
        let r = checked(g, job, |io| g.c(f, &[io, corner, opts])).await?;
        if !set_zero(g, r, &val).await? {
            return Ok(false);
        }
        set(st, "result", g.tw("xyp.doneCorner", &[("x", n2(&pget(&o, "vx")?)?), ("y", n2(&pget(&o, "vy")?)?)])?);
    } else if kind == JsValue::from("hole") {
        let job = obj(&[("kind", "hole".into()), ("opts", opts.clone())]);
        let r = checked(g, job, |io| g.c("probeHole", &[io, opts])).await?;
        if !set_zero(g, r.clone(), &val).await? {
            return Ok(false);
        }
        let text = g.tw(
            "xyp.doneHole",
            &[("w", n2(&pget(&r, "w")?)?), ("h", n2(&pget(&r, "h")?)?), ("x", n2(&pget(&o, "vx")?)?), ("y", n2(&pget(&o, "vy")?)?)],
        )?;
        set(st, "result", text);
    } else {
        let dir = pget(&o, "dir")?;
        let job = obj(&[("kind", "edge".into()), ("dir", dir.clone()), ("opts", opts.clone())]);
        let e = checked(g, job, |io| g.c("probeEdge", &[io, dir, opts])).await?;
        let d = pget(&o, "dir")?;
        // o.dir[0] === "x"
        let is_x = d.is_string() && jstr(&d).starts_with('x');
        let axis: JsValue = if is_x { "X" } else { "Y" }.into();
        let v_of = |o: &JsValue| pget(o, if is_x { "vx" } else { "vy" });
        if pget(&o, "kind")? == JsValue::from("edge") {
            let found = obj(&[(if is_x { "x" } else { "y" }, e)]);
            if !set_zero(g, found, &val).await? {
                return Ok(false);
            }
            set(st, "result", g.tw("xyp.doneEdge", &[("axis", axis), ("v", n2(&v_of(&o)?)?)])?);
        } else {
            // neu referenziert: die alten Maschinen-Koordinaten gelten nicht mehr
            let home = pget(&g.v("machine"), "homeState")?;
            if pget(st, "homeAt")? != home {
                set(st, "sides", Object::new());
            }
            set(st, "homeAt", pget(&g.v("machine"), "homeState")?);
            let sides = pget(st, "sides")?;
            Reflect::set(&sides, &side_key(g, &pget(&o, "dir")?), &e)?;
            let copy: JsValue = Object::assign(&Object::new(), &Object::from(pget(st, "sides")?)).into();
            let job = obj(&[("job", obj(&[("kind", "sides".into()), ("s", copy)]))]);
            let c = g.c("rustOnly", &["xy_probe_check".into(), job, "sidesCentre".into(), f1(|r| r), f1(|_| true.into())])?;
            // sobald zwei gegenüberliegende Seiten da sind, ist diese Achse fertig
            let done = pget(&c, if is_x { "x" } else { "y" })?;
            if !done.is_undefined() {
                let found = obj(&[(if is_x { "x" } else { "y" }, pget(&c, if is_x { "x" } else { "y" })?)]);
                if !set_zero(g, found, &val).await? {
                    return Ok(false);
                }
            }
            if done.is_undefined() {
                let s = pget(st, "sides")?;
                let both = if is_x {
                    !pget(&s, "left")?.is_undefined() && !pget(&s, "right")?.is_undefined()
                } else {
                    !pget(&s, "front")?.is_undefined() && !pget(&s, "back")?.is_undefined()
                };
                if both {
                    Reflect::delete_property(&Object::from(pget(st, "sides")?), &side_key(g, &pget(&o, "dir")?))?;
                    return Err(Reflect::construct(&g.v("XYFail").into(), &Array::of1(&"size".into()))?);
                }
            }
            let text = if done.is_undefined() {
                let side = g.t(&format!("xyp.side.{}", jstr(&side_key(g, &pget(&o, "dir")?))))?;
                g.tw("xyp.sideOk", &[("side", side)])?
            } else {
                let w = pget(&c, if is_x { "w" } else { "h" })?;
                g.tw("xyp.doneMid", &[("axis", axis), ("w", n2(&w)?), ("v", n2(&v_of(&o)?)?)])?
            };
            set(st, "result", text);
            // nächste noch fehlende Seite vorschlagen
            let s = pget(st, "sides")?;
            for d in ["xp", "xn", "yp", "yn"] {
                if Reflect::get(&s, &side_key(g, &d.into()))?.is_undefined() {
                    set(&o, "dir", d);
                    break;
                }
            }
        }
    }
    let msg = format!("[X/Y] {}", jstr(&pget(st, "result")?));
    fcall(log, &JsValue::NULL, &[msg.into()], "log")?;
    Ok(true)
}

/// Ein Antast-Versuch mit eigenem Wächter; Fehler werden zur Ergebnis-Zeile. Promise → true/false
#[wasm_bindgen]
pub fn xyp_attempt(host: JsValue, st: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    crate::tcflow::promise_now(async move {
        let guard = g.v("guard");
        set(&guard, "own", true);
        let r = match what(&g, &st, &log).await {
            Ok(b) => Ok(JsValue::from(b)),
            Err(e) => (|| -> R<JsValue> {
                let text = if instance_of(&e, &g.v("XYFail")) { g.t(&format!("xyp.err.{}", jstr(&pget(&e, "code")?)))? } else { jstr(&e).into() };
                set(&st, "result", text);
                let msg = format!("[X/Y] {}", jstr(&pget(&st, "result")?));
                fcall(&log, &JsValue::NULL, &[msg.into()], "log")?;
                Ok(false.into())
            })(),
        };
        set(&guard, "own", false);
        r
    })
    .into()
}
