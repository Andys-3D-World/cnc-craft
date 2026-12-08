//! ANTASTEN / WERKZEUGLÄNGE: DIE ABLÄUFE IN RUST – vorher guarded/plateSeq/sensorSeq/mapSeq in src/ui/probePanel.ts.
//!
//! - Tasterplatte: antasten, Z = Plattendicke, hoch.
//! - Werkzeuglängensensor: hoch, zum Sensor (Maschinenkoordinaten), antasten, Z setzen, hoch.
//! - Oberfläche abtasten (Höhenkarte): Raster ab der aktuellen Position, Schlangenlinie, nach jedem Punkt um „Abstand“
//!   hoch, vor der Rückfahrt über den höchsten gemessenen Punkt.
//!
//! Die einzelnen Fahrten (step, settled, touch, touchAt, liftUp, preLift, sendG90Quiet), der Wächter und der Stopp
//! bleiben in probe.ts (dort Rust über pseq_*) und werden nur gerufen – der Stopp wartet nie auf diesen Ablauf.
//! Jede Zeile an die Maschine ist Zeichen für Zeichen wie vorher (Zahlen über JS `toFixed`).
//! host: t, machine, guard, probeSettings, step, settled, startGuard, stopGuard, freshStatus, touchAt, touch, liftUp,
//! preLift, sendG90Quiet, setHeightMap, setHeightMapEnabled, heightRange.
use crate::edcmd::{aw, jnum, jstr};
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::Array;
use wasm_bindgen::prelude::*;

/// Fahrt zwischen den Punkten (mm/min)
const MAP_FEED: f64 = 1000.0;

/// `v.toFixed(d)` wie in JS
fn fx(v: &JsValue, d: u32) -> R<String> {
    Ok(jstr(&mc(v, "toFixed", &[d.into()])?))
}
fn fxn(v: f64, d: u32) -> R<String> {
    fx(&v.into(), d)
}
/// `Math.max(a, b)` (NaN gewinnt)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}
fn lg(log: &JsValue, m: JsValue) -> R<()> {
    fcall(log, &JsValue::NULL, &[m], "log").map(|_| ())
}
async fn truthy(p: R<JsValue>) -> R<bool> {
    Ok(aw(p?).await?.is_truthy())
}
fn mpos(g: &G, i: u32) -> R<JsValue> {
    at(&pget(&pget(&g.v("machine"), "status")?, "mpos")?, i)
}

/// Ablauf mit Wächter: nie im relativen Modus stehen lassen, nach einem Auslösen den Hinweis. Promise → undefined
#[wasm_bindgen]
pub fn probe_guarded(host: JsValue, what: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    crate::tcflow::promise_now(async move {
        g.c("startGuard", &[])?;
        let r: R<()> = async { aw(fcall(&what, &JsValue::NULL, &[], "what")?).await.map(|_| ()) }.await;
        // catch: Fehler ins Protokoll; scheitert das selbst, läuft finally trotzdem und der Fehler kommt danach
        let caught: R<()> = match r {
            Err(e) => (|| lg(&log, format!("{} {}", jstr(&g.t("log.error")?), jstr(&e)).into()))(),
            Ok(()) => Ok(()),
        };
        let fin = async {
            g.c("stopGuard", &[])?;
            // nie im relativen Modus stehen lassen (nach einem Reset ist GRBL ohnehin wieder in G90)
            let m = g.v("machine");
            if pget(&m, "connected")?.is_truthy()
                && pget(&pget(&m, "status")?, "state")? != JsValue::from("Alarm")
                && !pget(&g.v("guard"), "tripped")?.is_truthy()
            {
                aw(g.c("sendG90Quiet", &[])?).await?;
            }
            if pget(&g.v("guard"), "tripped")?.is_truthy() {
                lg(&log, g.t("pr.unlockHint")?)?;
            }
            Ok::<JsValue, JsValue>(JsValue::UNDEFINED)
        };
        fin.await?;
        caught.map(|_| JsValue::UNDEFINED)
    })
    .into()
}

/// Tasterplatte: antasten, Z = Plattendicke, hoch. Promise → true/false
#[wasm_bindgen]
pub fn probe_plate(host: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    crate::tcflow::promise_now(async move {
        let s = g.v("probeSettings");
        lg(&log, g.t("pr.plateStart")?)?;
        if !truthy(g.c("touch", &[])).await? {
            return Ok(false.into());
        }
        let line = format!("G10 L20 P0 Z{}", fx(&pget(&s, "plate")?, 3)?);
        if !truthy(g.c("step", &[line.into()])).await? {
            return Ok(false.into());
        }
        aw(g.c("liftUp", &[true.into()])?).await?;
        lg(&log, g.tw("pr.plateDone", &[("d", pget(&s, "plate")?)])?)?;
        Ok(true.into())
    })
    .into()
}

/// Werkzeuglängensensor: hoch, zum Sensor, antasten, Z setzen, hoch. Promise → true/false
#[wasm_bindgen]
pub fn probe_sensor(host: JsValue, z: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    crate::tcflow::promise_now(async move {
        let s = g.v("probeSettings");
        lg(&log, g.t("pr.sensorStart")?)?;
        let lifted = aw(g.c("preLift", &[])?).await?;
        if lifted.is_null() {
            return Ok(false.into());
        }
        lg(&log, g.tw("pr.phaseTravel", &[("x", pget(&s, "sx")?), ("y", pget(&s, "sy")?)])?)?;
        let travel = format!("G90 G53 G0 X{} Y{}", fx(&pget(&s, "sx")?, 3)?, fx(&pget(&s, "sy")?, 3)?);
        if !truthy(g.c("step", &[travel.into(), 60000.into()])).await? {
            return Ok(false.into());
        }
        if !truthy(g.c("settled", &[])).await? {
            return Ok(false.into());
        }
        // vorher hochgefahren → um so viel weiter nach unten suchen
        if !truthy(g.c("touch", &[lifted])).await? {
            return Ok(false.into());
        }
        if !truthy(g.c("step", &[format!("G10 L20 P0 Z{}", fx(&z, 3)?).into()])).await? {
            return Ok(false.into());
        }
        aw(g.c("liftUp", &[true.into()])?).await?;
        lg(&log, g.tw("pr.sensorDone", &[("z", fx(&z, 2)?.into())])?)?;
        Ok(true.into())
    })
    .into()
}

/// Z relativ hochfahren (away = Taster darf dabei noch geschlossen sein)
async fn up(g: &G, mm: f64, away: bool) -> R<bool> {
    if !(mm > 0.01) {
        return Ok(true);
    }
    let guard = g.v("guard");
    set(&guard, "away", away);
    let r: R<bool> = async {
        let line = format!("$J=G91 G21 Z{} F1000", fxn(mm, 3)?);
        Ok(truthy(g.c("step", &[line.into()])).await? && truthy(g.c("settled", &[])).await?)
    }
    .await;
    set(&guard, "away", false);
    r
}
async fn move_xy(g: &G, dx: f64, dy: f64) -> R<bool> {
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return Ok(true);
    }
    let line = format!("$J=G91 G21 X{} Y{} F{}", fxn(dx, 3)?, fxn(dy, 3)?, MAP_FEED);
    Ok(truthy(g.c("step", &[line.into(), 60000.into()])).await? && truthy(g.c("settled", &[])).await?)
}

async fn map_seq(g: &G, nx: f64, ny: f64, dx: f64, dy: f64, hop: f64, cancelled: &JsValue, log: &JsValue) -> R<bool> {
    let s = g.v("probeSettings");
    // Lage des ersten Punkts in Werkstück-Koordinaten (zwei frische Berichte, damit der Versatz sicher stimmt)
    aw(g.c("freshStatus", &[])?).await?;
    aw(g.c("freshStatus", &[])?).await?;
    let wpos = pget(&pget(&g.v("machine"), "status")?, "wpos")?;
    let (ox, oy) = (at(&wpos, 0)?, at(&wpos, 1)?);
    let n = nx * ny;
    lg(log, g.tw("hm.start", &[("n", n.into()), ("x", fx(&ox, 2)?.into()), ("y", fx(&oy, 2)?.into())])?)?;
    let len = n as usize;
    let mut z: Vec<JsValue> = vec![JsValue::from(f64::NAN); len];
    let (mut ci, mut cj, mut k, mut top) = (0.0f64, 0.0f64, 0.0f64, f64::NEG_INFINITY);
    let (nxi, nyi) = (nx as i64, ny as i64);
    for j in 0..nyi {
        // Schlangenlinie
        let cols: Vec<i64> = (0..nxi).map(|i| if j % 2 != 0 { nxi - 1 - i } else { i }).collect();
        for i in cols {
            if fcall(cancelled, &JsValue::NULL, &[], "cancelled")?.is_truthy() {
                lg(log, g.t("hm.cancelled")?)?;
                up(g, jmax(0.0, top + hop - jnum(&mpos(g, 2)?)), false).await?;
                return Ok(false);
            }
            let (fi, fj) = (i as f64, j as f64);
            if !move_xy(g, (fi - ci) * dx, (fj - cj) * dy).await? {
                return Ok(false);
            }
            ci = fi;
            cj = fj;
            k += 1.0;
            // erster Punkt: normaler Suchweg; danach höchstens Abstand + 5 mm (die Oberfläche liegt ja ungefähr gleich hoch)
            let travel = if k == 1.0 { jmax(1.0, jnum(&pget(&s, "travel")?)) } else { hop + 5.0 };
            let zc = aw(g.c("touchAt", &[travel.into(), true.into()])?).await?;
            if zc.is_null() {
                let x = &ox + &JsValue::from(fi * dx);
                let y = &oy + &JsValue::from(fj * dy);
                lg(log, g.tw("hm.failedAt", &[("k", k.into()), ("x", fx(&x, 1)?.into()), ("y", fx(&y, 1)?.into())])?)?;
                up(g, hop, true).await?;
                return Ok(false);
            }
            if k == 1.0 && pget(&s, "mzero")?.is_truthy() && !truthy(g.c("step", &["G10 L20 P0 Z0".into()])).await? {
                return Ok(false);
            }
            let idx = (fj * nx + fi) as usize;
            if idx < z.len() {
                z[idx] = zc.clone();
            }
            top = jmax(top, jnum(&zc));
            let d = jnum(&zc) - jnum(&z[0]);
            lg(log, g.tw("hm.point", &[("k", k.into()), ("n", n.into()), ("z", fxn(d, 3)?.into())])?)?;
            if !up(g, hop, true).await? {
                return Ok(false);
            }
        }
    }
    // zurück zum ersten Punkt – vorher über den höchsten gemessenen Punkt
    if !up(g, jmax(0.0, top + hop - jnum(&mpos(g, 2)?)), false).await? {
        return Ok(false);
    }
    if !move_xy(g, -ci * dx, -cj * dy).await? {
        return Ok(false);
    }
    let z0 = z.first().map(jnum).unwrap_or(f64::NAN);
    let zs = Array::new();
    for v in &z {
        zs.push(&jnum(&JsValue::from_str(&fxn(jnum(v) - z0, 4)?)).into());
    }
    let date = js_sys::Date::new_0().to_iso_string();
    let m = obj(&[
        ("x0", ox),
        ("y0", oy),
        ("dx", dx.into()),
        ("dy", dy.into()),
        ("nx", nx.into()),
        ("ny", ny.into()),
        ("z", zs.into()),
        ("date", date.into()),
    ]);
    g.c("setHeightMap", &[m.clone()])?;
    g.c("setHeightMapEnabled", &[true.into()])?;
    let r = g.c("heightRange", &[m])?;
    let (min, max) = (pget(&r, "min")?, pget(&r, "max")?);
    lg(log, g.tw("hm.done", &[("n", n.into()), ("min", fx(&min, 3)?.into()), ("max", fx(&max, 3)?.into())])?)?;
    let spread = jnum(&max) - jnum(&min);
    if spread > hop * 0.8 {
        lg(log, g.tw("hm.bigSpread", &[("d", fxn(spread, 2)?.into())])?)?;
    }
    if !pget(&s, "mzero")?.is_truthy() {
        lg(log, g.t("hm.zeroHint")?)?;
    }
    Ok(true)
}

/// Oberfläche abtasten; cancelled() wird vor jedem Punkt gefragt. Promise → true/false
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn probe_map(host: JsValue, nx: f64, ny: f64, dx: f64, dy: f64, hop: f64, cancelled: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    crate::tcflow::promise_now(async move { Ok(map_seq(&g, nx, ny, dx, dy, hop, &cancelled, &log).await?.into()) }).into()
}
