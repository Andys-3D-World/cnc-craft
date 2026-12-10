//! X/Y ANTASTEN: ABLAUF EINES VERSUCHS.
//!
//! Ein Versuch: Ecke außen/innen, Bohrung, Kante oder Mitte aus zwei Seiten antasten, danach den Nullpunkt setzen.
//! Die Fahrten rechnet xyprobe.rs, gesendet wird über pseq.rs (Machine). Der Stopp (abortProbe in src/probe.ts) wartet
//! nicht auf diesen Ablauf: er schickt den Jog-Abbruch sofort, danach kommt hier keine Fahrt mehr.
//! Gestartet wird ein Versuch nur aus dem Abschnitt nach der Rückfrage (xyprobew.rs).
//! host: t, machine, guard, step, settled, freshStatus, probeReady, o (Einstellungen des Abschnitts).
use crate::edcmd::{aw, jnum, jstr};
use crate::fixw::{fixed, get};
use crate::gglue::*;
use crate::pseq::Machine;
use crate::xyprobe::{self, Corner, Fail, XYOpts};
use js_sys::{Object, Reflect};
use wasm_bindgen::prelude::*;

/// Warum ein Versuch nicht klappte: ein Grund mit eigenem Text (xyp.err.…) oder ein Fehler aus dem Fenster
enum Err {
    Why(&'static str),
    Js(JsValue),
}
impl From<JsValue> for Err {
    fn from(e: JsValue) -> Self {
        Err::Js(e)
    }
}
type X<T> = Result<T, Err>;

/// Fahrten über die echte Verbindung (pseq.rs)
async fn drive<T>(g: &G, run: impl AsyncFnOnce(&mut Machine) -> Result<T, Fail>) -> X<T> {
    // der Antast-Teil (pseq.rs) meldet sich beim ersten Gebrauch an
    if !g.c("probeReady", &[])?.is_truthy() {
        return Err(Err::Why("lost"));
    }
    let mut m = Machine { err: JsValue::UNDEFINED };
    run(&mut m).await.map_err(|e| match e {
        Fail::Code(c) => Err::Why(c),
        Fail::Other => Err::Js(m.err.clone()),
        Fail::Replay(t) => Err::Js(t.into()),
    })
}
fn mpos(g: &G, i: u32) -> R<JsValue> {
    at(&pget(&pget(&g.v("machine"), "status")?, "mpos")?, i)
}
/// Nullpunkt setzen: gemessen wurde found, die Spitze steht still; Versatz aus der frischen Position
async fn set_zero(g: &G, found: (Option<f64>, Option<f64>), val: (f64, f64)) -> R<bool> {
    if !aw(g.c("settled", &[])?).await?.is_truthy() {
        return Ok(false);
    }
    aw(g.c("freshStatus", &[])?).await?;
    let pos = (jnum(&mpos(g, 0)?), jnum(&mpos(g, 1)?));
    // ohne gültige Lage wird nichts gesendet
    if !(pos.0.is_finite() && pos.1.is_finite() && val.0.is_finite() && val.1.is_finite()) {
        return Ok(false);
    }
    let Some(line) = xyprobe::zero_line(pos, found, val) else { return Ok(false) };
    if !aw(g.c("step", &["G21".into()])?).await?.is_truthy() {
        return Ok(false);
    }
    Ok(aw(g.c("step", &[line.into()])?).await?.is_truthy())
}
/// Kante → Seite: nach +X getastet ist die linke Seite usw.
pub fn side_of(dir: &str) -> &'static str {
    match dir {
        "xp" => "left",
        "xn" => "right",
        "yp" => "front",
        "yn" => "back",
        _ => "",
    }
}

/// Der Ablauf, der die Maschine fährt
async fn what(g: &G, st: &JsValue, log: &JsValue) -> X<bool> {
    let o = g.v("o");
    let of = |k: &str| jnum(&get(&o, k));
    let val = (of("vx"), of("vy"));
    let opts = XYOpts { tip: of("tip"), side: of("side"), search: of("search"), along: of("along") };
    let kind = jstr(&get(&o, "kind"));
    let n2 = |v: f64| JsValue::from(fixed(v, 2));
    if kind == "outer" || kind == "inner" {
        let c = get(&o, "corner");
        let corner = Corner { cx: jnum(&get(&c, "cx")), cy: jnum(&get(&c, "cy")) };
        let outer = kind == "outer";
        let (x, y) = drive(g, async |m| {
            if outer {
                xyprobe::probe_outer_corner(m, corner, &opts).await
            } else {
                xyprobe::probe_inner_corner(m, corner, &opts).await
            }
        })
        .await?;
        if !set_zero(g, (Some(x), Some(y)), val).await? {
            return Ok(false);
        }
        set(st, "result", g.tw("xyp.doneCorner", &[("x", n2(of("vx"))), ("y", n2(of("vy")))])?);
    } else if kind == "hole" {
        let (x, y, w, h) = drive(g, async |m| xyprobe::probe_hole(m, &opts).await).await?;
        if !set_zero(g, (Some(x), Some(y)), val).await? {
            return Ok(false);
        }
        set(st, "result", g.tw("xyp.doneHole", &[("w", n2(w)), ("h", n2(h)), ("x", n2(of("vx"))), ("y", n2(of("vy")))])?);
    } else {
        let dir = jstr(&get(&o, "dir"));
        let e = drive(g, async |m| xyprobe::probe_edge(m, &dir, &opts).await).await?;
        // die Richtung kann inzwischen eine andere sein (Klick in die Skizze ist beim Fahren gesperrt)
        let is_x = dir.starts_with('x');
        let axis: JsValue = if is_x { "X" } else { "Y" }.into();
        let v_key = if is_x { "vx" } else { "vy" };
        let on_axis = |v: f64| if is_x { (Some(v), None) } else { (None, Some(v)) };
        if jstr(&get(&o, "kind")) == "edge" {
            if !set_zero(g, on_axis(e), val).await? {
                return Ok(false);
            }
            set(st, "result", g.tw("xyp.doneEdge", &[("axis", axis), ("v", n2(of(v_key)))])?);
        } else {
            // neu referenziert: die alten Maschinen-Koordinaten gelten nicht mehr
            let home = pget(&g.v("machine"), "homeState")?;
            if pget(st, "homeAt")? != home {
                set(st, "sides", Object::new());
            }
            set(st, "homeAt", home);
            let side = side_of(&dir);
            set(&get(st, "sides"), side, e);
            let s_of = |k: &str| get(&get(st, "sides"), k).as_f64();
            let c = xyprobe::sides_centre(s_of("left"), s_of("right"), s_of("front"), s_of("back"));
            // sobald zwei gegenüberliegende Seiten da sind, ist diese Achse fertig
            let done = c[if is_x { "x" } else { "y" }].as_f64();
            if let Some(v) = done {
                if !set_zero(g, on_axis(v), val).await? {
                    return Ok(false);
                }
            } else {
                let both = if is_x { ["left", "right"] } else { ["front", "back"] }.iter().all(|k| s_of(k).is_some());
                if both {
                    Reflect::delete_property(&Object::from(pget(st, "sides")?), &side.into())?;
                    return Err(Err::Why("size"));
                }
            }
            let text = if done.is_none() {
                let side = g.t(&format!("xyp.side.{side}"))?;
                g.tw("xyp.sideOk", &[("side", side)])?
            } else {
                let w = c[if is_x { "w" } else { "h" }].as_f64().unwrap_or(f64::NAN);
                g.tw("xyp.doneMid", &[("axis", axis), ("w", n2(w)), ("v", n2(of(v_key)))])?
            };
            set(st, "result", text);
            // nächste noch fehlende Seite vorschlagen
            for d in ["xp", "xn", "yp", "yn"] {
                if s_of(side_of(d)).is_none() {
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
                let text = match &e {
                    Err::Why(c) => g.t(&format!("xyp.err.{c}"))?,
                    Err::Js(e) => jstr(e).into(),
                };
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
