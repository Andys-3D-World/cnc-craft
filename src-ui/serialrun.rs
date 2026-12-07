//! SERIENNUMMERN UND VARIABLER TEXT IN RUST – vorher das Bauen der Kopien in src/editor/serial.ts.
//!
//! Die Auswahl ist die Vorlage. Texte (textData) und QR-Codes (qrData) dürfen Platzhalter enthalten ({n}, {Spalte} …).
//! Daraus entstehen Kopien im Raster (nach rechts, dann nach oben); jede Kopie bekommt ihre eigenen Werte. Die Vorlage
//! wird zur 1. Kopie, andere Formen der Auswahl (Rahmen, Löcher …) werden einfach mitkopiert. Das Fenster baut serialw.rs.
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Promise, Reflect, Set};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

const KEEP: [&str; 4] = ["laserLayerId", "toolId", "plasmaCutId", "millingDepth"];

/// Vorlage zerlegen: Texte und QR-Codes (je Gruppe + Inhalt) und übrige Formen
struct Units {
    texts: Vec<Array>,
    qrs: Vec<Array>,
    others: Vec<JsValue>,
}
fn units(sel: &Array) -> R<Units> {
    let (mut texts, mut qrs): (Vec<(String, Array)>, Vec<(String, Array)>) = (Vec::new(), Vec::new());
    let mut others = Vec::new();
    let put = |list: &mut Vec<(String, Array)>, k: String, s: &JsValue| match list.iter().position(|e| e.0 == k) {
        Some(i) => {
            list[i].1.push(s);
        }
        None => {
            let a = Array::new();
            a.push(s);
            list.push((k, a));
        }
    };
    for s in sel.iter() {
        let gid = pget(&s, "groupId")?;
        let base = if gid.is_truthy() { gid } else { pget(&s, "id")? };
        let td = pget(&s, "textData")?;
        if td.is_truthy() {
            put(&mut texts, format!("{}{}", jstr(&base), stringify(&td)?), &s);
            continue;
        }
        let qd = pget(&s, "qrData")?;
        if qd.is_truthy() {
            put(&mut qrs, format!("{}{}", jstr(&base), stringify(&qd)?), &s);
        } else {
            others.push(s);
        }
    }
    Ok(Units { texts: texts.into_iter().map(|e| e.1).collect(), qrs: qrs.into_iter().map(|e| e.1).collect(), others })
}

/// `{ ...keepProps(s), groupId }`
fn keep_props(s: &JsValue, group_id: JsValue) -> R<JsValue> {
    let r = Object::new();
    for k in KEEP {
        let v = pget(s, k)?;
        if !v.is_undefined() {
            Reflect::set(&r, &k.into(), &v)?;
        }
    }
    Reflect::set(&r, &"groupId".into(), &group_id)?;
    Ok(r.into())
}
/// `{ ...data, text }`
fn with_text(data: &JsValue, text: JsValue) -> R<JsValue> {
    let o = Object::assign(&Object::new(), data.unchecked_ref());
    Reflect::set(&o, &"text".into(), &text)?;
    Ok(o.into())
}
async fn wait(p: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&p)).await
}

async fn make_copies(g: &G, sel: &Array, o: &JsValue, csv: &JsValue, n: f64) -> R<Array> {
    let u = units(sel)?;
    // erst alle Kopien an der Stelle der Vorlage bauen, dann nach der größten Kopie im Raster verteilen
    // (Werte aus der CSV können länger sein als die Platzhalter)
    let copies: Vec<Array> = {
        let mut out = Vec::new();
        let mut i = 0.0;
        while i < n {
            let vars = g.c("varsFor", &[i.into(), o.clone(), csv.clone()])?;
            let mut gids: HashMap<String, JsValue> = HashMap::new();
            let mut gid = |old: &JsValue| -> R<JsValue> {
                if !old.is_truthy() {
                    return Ok(JsValue::UNDEFINED);
                }
                let key = jstr(old);
                if let Some(v) = gids.get(&key) {
                    return Ok(v.clone());
                }
                let head = key.split('-').next().unwrap_or("").to_string();
                let v: JsValue = format!("{}-{}", head, jstr(&g.c("newId", &[])?)).into();
                gids.insert(key, v.clone());
                Ok(v)
            };
            let made = Array::new();
            for m in &u.texts {
                let tb = g.c("groupBounds", &[m.clone().into()])?;
                let m0 = m.get(0);
                let td = pget(&m0, "textData")?;
                let p = with_text(&td, g.c("fillIn", &[pget(&td, "text")?, vars.clone()])?)?;
                let res = wait(g.c("traceTextWithFont", &[p.clone()])?).await?;
                let traced = pget(&res, "traced")?;
                if crate::edcmd::jnum(&pget(&pget(&traced, "loops")?, "length")?) == 0.0 {
                    continue;
                }
                let extra = keep_props(&m0, gid(&pget(&m0, "groupId")?)?)?;
                let shapes = g.c(
                    "textShapes",
                    &[p, traced, pget(&tb, "minX")?, pget(&tb, "minY")?, pget(&m0, "millingMode")?, extra],
                )?;
                for s in items(&shapes)?.iter() {
                    made.push(&s);
                }
            }
            for m in &u.qrs {
                let qb = g.c("groupBounds", &[m.clone().into()])?;
                let m0 = m.get(0);
                let qd = pget(&m0, "qrData")?;
                let d = with_text(&qd, g.c("fillIn", &[pget(&qd, "text")?, vars.clone()])?)?;
                let extra = keep_props(&m0, gid(&pget(&m0, "groupId")?)?)?;
                let shapes = wait(g.c("qrShapes", &[d, pget(&qb, "minX")?, pget(&qb, "minY")?, extra])?).await?;
                if !shapes.is_truthy() {
                    return Err(js_sys::Error::new(&jstr(&g.t("qr.tooLong")?)).into());
                }
                for s in items(&shapes)?.iter() {
                    made.push(&s);
                }
            }
            for s in &u.others {
                let c = g.c("cloneShape", &[s.clone()])?;
                set(&c, "id", g.c("newId", &[])?);
                Reflect::delete_property(c.unchecked_ref::<Object>(), &"gen".into())?; // Kopie ist kein Generator-Lauf mehr
                let old = pget(&c, "groupId")?;
                if old.is_truthy() {
                    set(&c, "groupId", gid(&old)?);
                }
                made.push(&c);
            }
            out.push(made);
            i += 1.0;
        }
        out
    };
    let (mut w, mut h) = (0.0, 0.0);
    for c in &copies {
        let b = g.c("groupBounds", &[c.clone().into()])?;
        if b.is_truthy() {
            let n = |k: &str| -> R<f64> { Ok(crate::edcmd::jnum(&pget(&b, k)?)) };
            w = Math::max(w, n("maxX")? - n("minX")?);
            h = Math::max(h, n("maxY")? - n("minY")?);
        }
    }
    let mm = crate::edcmd::jnum(&g.v("MM_TO_PIXEL"));
    let on = |k: &str| crate::edcmd::jnum(&get(o, k));
    let (cw, ch) = (w + on("gap") * mm, h + on("gap") * mm);
    let cols = on("cols");
    let all = Array::new();
    for (i, c) in copies.iter().enumerate() {
        let i = i as f64;
        // nach rechts, dann nach oben (Nullpunkt liegt unten links)
        let (dx, dy) = ((i % cols) * cw, Math::floor(i / cols) * ch);
        if (dx != 0.0 && !dx.is_nan()) || (dy != 0.0 && !dy.is_nan()) {
            for s in c.iter() {
                g.c("translateShape", &[s, dx.into(), dy.into()])?;
            }
        }
        for s in c.iter() {
            all.push(&s);
        }
    }
    Ok(all)
}

/// Kopien bauen und die Vorlage ersetzen
async fn apply_copies(g: &G, sel: &Array, m: &JsValue, csv: &JsValue, n: f64, log: &JsValue, done: &JsValue) -> R<()> {
    let r: R<()> = async {
        let made = make_copies(g, sel, m, csv, n).await?;
        let st = g.c("app", &[])?;
        let ids = Set::new(&JsValue::UNDEFINED);
        for s in sel.iter() {
            ids.add(&pget(&s, "id")?);
        }
        let next = Array::new();
        for s in items(&pget(&st, "shapes")?)?.iter() {
            if !ids.has(&pget(&s, "id")?) {
                next.push(&s);
            }
        }
        for s in made.iter() {
            next.push(&s);
        }
        set(&st, "shapes", next);
        let sid: Array = made.iter().map(|s| get(&s, "id")).collect();
        set(&st, "selectedShapeIds", sid);
        fcall(log, &JsValue::NULL, &[g.tw("ser.done", &[("n", n.into())])?], "log")?;
        Ok(())
    }
    .await;
    if let Err(e) = r {
        let msg = get(&e, "message");
        let shown = if msg.is_truthy() { msg } else { e };
        fcall(log, &JsValue::NULL, &[g.tw("ser.error", &[("e", jstr(&shown).into())])?], "log")?;
    }
    fcall(done, &JsValue::NULL, &[], "done")?;
    Ok(())
}

#[wasm_bindgen]
pub fn ser_open(host: JsValue, log: JsValue, done: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    let sel = items(&g.c("selectedShapes", &[])?)?;
    // das Fenster baut serialw.rs (Platzhalter, CSV, Vorschau, Werte merken); hier das Bauen der Kopien
    let texts = Array::new();
    for s in sel.iter() {
        let td = get(&s, "textData");
        let a = if td.is_null() || td.is_undefined() { JsValue::UNDEFINED } else { get(&td, "text") };
        let v = if a.is_null() || a.is_undefined() {
            let qd = get(&s, "qrData");
            if qd.is_null() || qd.is_undefined() {
                JsValue::UNDEFINED
            } else {
                get(&qd, "text")
            }
        } else {
            a
        };
        if v.is_string() {
            texts.push(&v);
        }
    }
    let tx = Object::new();
    let keys: Array = items(&g.c("keysWithPrefix", &["ser.".into()])?)?.iter().collect();
    keys.push(&"dlg.cancel".into());
    for k in keys.iter() {
        Reflect::set(&tx, &k, &g.c("t", &[k.clone()])?)?;
    }
    let tx = stringify(&tx.into())?;
    let (g2, sel2, log2, done2) = (g.clone(), sel.clone(), log.clone(), done.clone());
    let create = Closure::<dyn Fn(JsValue, JsValue, JsValue)>::new(move |m: JsValue, csv: JsValue, n: JsValue| {
        let (g, sel, log, done) = (g2.clone(), sel2.clone(), log2.clone(), done2.clone());
        let n = crate::edcmd::jnum(&n);
        spawn_local(async move {
            let _ = apply_copies(&g, &sel, &m, &csv, n, &log, &done).await;
        });
    })
    .into_js_value();
    let cbs = obj(&[("log", log), ("pickCsv", g.v("pickCsv")), ("read", g.v("read")), ("create", create)]);
    crate::serialw::serial_open(texts.into(), sel.length(), &tx, cbs)?;
    Ok(())
}
