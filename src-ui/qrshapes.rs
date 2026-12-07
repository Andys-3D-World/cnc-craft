//! FORMEN VON QR- UND STRICHCODES IN RUST – vorher codeShapes/qrShapes in src/editor/qrTool.ts.
//!
//! Der Code wird als geschlossene Umrisse eingefügt (Gruppe; shape.qrData merkt sich Text, Größe und Fehlerkorrektur).
//! Den Code selbst rechnen barcode.rs und qrencode.rs (über `qr_parts` / `barcode_parts`); hier werden daraus Formen,
//! linke untere Ecke bei (x0, y0) in Welt-Pixeln. null = Text passt nicht. Das Fenster ist qrw.rs.
use crate::edcmd::{jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Object, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::future_to_promise;

const DEF_HEIGHT: f64 = 15.0;

fn is_bars(d: &JsValue) -> bool {
    matches!(get(d, "kind").as_string().as_deref(), Some("code128" | "ean13"))
}
fn num(o: &JsValue, k: &str) -> R<f64> {
    Ok(jnum(&pget(o, k)?))
}
fn pt(x: f64, y: f64) -> JsValue {
    obj(&[("x", x.into()), ("y", y.into())])
}

/// `{ ...extra, groupId, qrData: { ...d }, source }`
fn props(extra: &JsValue, group_id: &JsValue, d: &JsValue, source: &str) -> R<JsValue> {
    let o = Object::assign(&Object::new(), extra.unchecked_ref());
    Reflect::set(&o, &"groupId".into(), group_id)?;
    Reflect::set(&o, &"qrData".into(), &Object::assign(&Object::new(), d.unchecked_ref()))?;
    Reflect::set(&o, &"source".into(), &source.into())?;
    Ok(o.into())
}

fn code_shapes(g: &G, d: &JsValue, code: &JsValue, x0: f64, y0: f64, extra: &JsValue) -> R<JsValue> {
    let gid = get(extra, "groupId");
    let group_id: JsValue = if gid.is_truthy() { gid } else { format!("qr-{}", jstr(&g.c("newId", &[])?)).into() };
    let mm = jnum(&g.v("MM"));
    let out = Array::new();
    if is_bars(d) {
        if !code.is_truthy() {
            return Ok(JsValue::NULL);
        }
        let m = (num(d, "size")? / num(code, "width")?) * mm;
        let hv = pget(d, "height")?;
        let hh = if hv.is_truthy() { jnum(&hv) } else { DEF_HEIGHT };
        let h = Math::max(1.0, hh) * mm;
        for k in items(&pget(code, "bars")?)?.iter() {
            let (kx, kw) = (num(&k, "x")?, num(&k, "w")?);
            let pts: Array = [(kx, 0.0), (kx + kw, 0.0), (kx + kw, 1.0), (kx, 1.0)].iter().map(|&(x, y)| pt(x0 + x * m, y0 + y * h)).collect();
            out.push(&g.c("createPolyline", &[pts.into(), true.into(), "on-line".into(), props(extra, &group_id, d, "Barcode")?])?);
        }
        return Ok(out.into());
    }
    let loops = if code.is_truthy() { pget(code, "outlines")? } else { JsValue::NULL };
    if !code.is_truthy() || !loops.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let size = num(code, "size")?;
    let md = (num(d, "size")? / size) * mm;
    for lp in items(&loops)?.iter() {
        let pts = Array::new();
        for q in items(&lp)?.iter() {
            pts.push(&pt(x0 + num(&q, "x")? * md, y0 + (size - num(&q, "y")?) * md));
        }
        out.push(&g.c("createPolyline", &[pts.into(), true.into(), "on-line".into(), props(extra, &group_id, d, "QR")?])?);
    }
    Ok(out.into())
}

#[wasm_bindgen]
pub fn qr_code_shapes(host: JsValue, d: JsValue, code: JsValue, x0: f64, y0: f64, extra: JsValue) -> Result<JsValue, JsValue> {
    code_shapes(&G(host), &d, &code, x0, y0, &extra)
}

/// Code rechnen (nur Rust) und Formen bauen; als Promise wie vorher (Fehler = abgelehntes Versprechen)
#[wasm_bindgen]
pub fn qr_shapes_rs(host: JsValue, d: JsValue, x0: f64, y0: f64, extra: JsValue) -> Promise {
    let g = G(host);
    let r: R<JsValue> = (|| {
        let (cmd, args) = if is_bars(&d) {
            ("barcode_parts", obj(&[("op", "bars".into()), ("kind", get(&d, "kind")), ("text", get(&d, "text"))]))
        } else {
            ("qr_parts", obj(&[("op", "encode".into()), ("text", get(&d, "text")), ("ecc", get(&d, "ecc"))]))
        };
        let r = g.c("rustNow", &[cmd.into(), args])?;
        // die Antwort ist verpackt ({ code }), damit „Text passt nicht“ (null) keine fehlende Antwort ist
        if !(r.is_truthy() && r.is_object() && Reflect::has(&r, &"code".into())?) {
            return Err(js_sys::Error::new(&format!("{cmd}: Rust (WebAssembly) is not available")).into());
        }
        code_shapes(&g, &d, &get(&r, "code"), x0, y0, &extra)
    })();
    future_to_promise(async move { r })
}
