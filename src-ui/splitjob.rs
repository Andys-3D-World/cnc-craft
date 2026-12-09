//! GROSSES TEIL TEILEN – Bindeglied in Rust, vorher src/splitJob.ts (gleiche Aufrufe, gleiche Ergebnisse).
//!
//! Das Original bleibt auf seinem Bett (dort stehen die Fugen), jedes Stück bekommt ein eigenes Bett A1, B1 …
//! Hier: welche Maschinen-Art teilt, Einstellungen fürs Teilen (Fräser-Radius bzw. Schnittspalt), Fingerabdruck der
//! Werkzeuge, ob ein Stück noch zu seinem Original passt, Stücke erzeugen (an die Bett-Ecke, Bilder zuschneiden).
//! Gerechnet wird das Teilen selbst weiter in seamSplit.ts / splitBeamRust.ts (dort mit Tests) und in Rust
//! (splitpieces.rs, seamsplit.rs) – hier wird nur verbunden.
use crate::fixw::{arr, get, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Object, Promise, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    /// radiusOf als eine bleibende Fenster-Funktion (geht in die Einstellungen fürs Teilen)
    static RADIUS_OF: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

type R<T> = Result<T, JsValue>;

fn host() -> R<Host> {
    HOST.with(|h| h.borrow().as_ref().map(|h| Host(h.0.clone())))
        .ok_or_else(|| JsValue::from_str("splitjob: not ready"))
}
fn type_err(s: &str) -> JsValue {
    js_sys::TypeError::new(s).into()
}
/// Funktion des Fensters rufen; ein Fehler (auch ein geworfener) kommt zurück
fn c(h: &Host, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h.0, k).dyn_into().map_err(|_| type_err(&format!("{k} is not a function")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn global(name: &str) -> Function {
    Reflect::get(&js_sys::global(), &name.into())
        .unwrap_or(JsValue::UNDEFINED)
        .unchecked_into()
}
/// `Number(v)`
fn jnum(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        global("Number")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        global("String")
            .call1(&JsValue::NULL, v)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
fn nullish(v: &JsValue) -> bool {
    v.is_null() || v.is_undefined()
}
/// `{ ...o }`
fn spread(o: &JsValue) -> JsValue {
    if nullish(o) {
        return Object::new().into();
    }
    Object::assign(&Object::new(), o.unchecked_ref::<Object>()).into()
}
async fn tick() {
    let _ = JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await;
}
/// Bett-Nummer; ohne Angabe das aktive Bett (wie `i = activeBed()`)
fn bed_index(h: &Host, i: JsValue) -> R<JsValue> {
    if i.is_undefined() {
        c(h, "activeBed", &[])
    } else {
        Ok(i)
    }
}

/// Wirksamer Schneid-Radius einer Bearbeitung (wie cam.ts: ohne Werkzeug 3 mm Fräser)
fn radius_of(h: &Host, v: &JsValue) -> R<f64> {
    let mut tl = c(h, "getTool", &[get(v, "toolId")])?;
    if !tl.is_truthy() {
        tl = c(h, "activeTool", &[])?;
    }
    if !tl.is_truthy() {
        tl = arr(&c(h, "getTools", &[])?).into_iter().next().unwrap_or(JsValue::UNDEFINED);
    }
    if !tl.is_truthy() {
        return Ok(1.5);
    }
    let r = jnum(&c(h, "cutDiameter", &[tl.clone()])?) / 2.0;
    // Gravur mit V-Stichel: so breit wie der Kegel in dieser Tiefe schneidet
    let cone: Array = get(&h.0, "CONE_TYPES").unchecked_into();
    let angle = jnum(&get(&tl, "angle"));
    if get(v, "mode").as_string().as_deref() == Some("on-line") && cone.includes(&get(&tl, "type"), 0) && angle > 0.0 && angle < 180.0 {
        let tip = get(&tl, "tipDia");
        let tip = if tip.is_truthy() { jnum(&tip) } else { 0.0 };
        let depth = js_sys::Math::abs(jnum(&get(v, "depth")));
        return Ok(js_sys::Math::min(
            r,
            tip / 2.0 + depth * js_sys::Math::tan(angle / 2.0 * std::f64::consts::PI / 180.0),
        ));
    }
    Ok(r)
}

/// Womit gerade geschnitten wird
fn split_kind(h: &Host) -> R<JsValue> {
    let m = c(h, "getMachineMode", &[])?;
    Ok(match m.as_string().as_deref() {
        Some("lathe") => "mill".into(),
        Some("plotter") => "laser".into(),
        _ => m,
    })
}
fn beam(kind: &JsValue) -> bool {
    matches!(kind.as_string().as_deref(), Some("laser") | Some("plasma"))
}

/// Einstellungen fürs Teilen – je nach Maschinen-Art (shapes und setup braucht nur der Laser: Schneid-Ebenen)
fn split_options(h: &Host, shapes: &JsValue, setup: &JsValue) -> R<JsValue> {
    let kind = split_kind(h)?;
    if beam(&kind) {
        let bed = c(h, "bedSizeMm", &[])?;
        return c(h, "beamSplitOptions", &[kind, shapes.clone(), setup.clone(), bed]);
    }
    let el = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("dim-depth"));
    let d = match el {
        Some(e) => js_sys::parse_float(&get(&e.into(), "value").as_string().unwrap_or_default()),
        None => f64::NAN,
    };
    let bed = c(h, "bedSizeMm", &[])?;
    let radius = RADIUS_OF.with(|r| r.borrow().clone()).unwrap_or(JsValue::UNDEFINED);
    Ok(obj(&[
        ("bed", bed),
        ("radiusOf", radius),
        ("fallbackDepth", (if d.is_finite() { d } else { -2.0 }).into()),
    ]))
}

/// Werkzeuge gehören zum Fingerabdruck: ein anderer Fräser-Ø ändert die Verbindungen.
/// Laser/Plasma: Schnittspalt, Ebenen bzw. Schnitte und die gewählten Schneid-Ebenen.
fn tool_info(h: &Host, shapes: &JsValue, setup: &JsValue) -> R<JsValue> {
    let kind = split_kind(h)?;
    if kind.as_string().as_deref() != Some("mill") {
        let b = c(h, "beamsNow", &[kind, shapes.clone(), setup.clone()])?;
        return Ok(get(&b, "fingerprint"));
    }
    let mut parts = vec![];
    for tl in arr(&c(h, "getTools", &[])?) {
        let d = c(h, "cutDiameter", &[tl.clone()])?;
        parts.push(format!("{}:{}", jstr(&get(&tl, "id")), jstr(&d)));
    }
    let active = c(h, "activeTool", &[])?;
    let id = if nullish(&active) { JsValue::UNDEFINED } else { get(&active, "id") };
    let id = if nullish(&id) { String::new() } else { jstr(&id) };
    Ok(format!("{}|{}", parts.join(","), id).into())
}

fn fingerprint(h: &Host, shapes: &JsValue, setup: &JsValue) -> R<JsValue> {
    let info = tool_info(h, shapes, setup)?;
    c(h, "splitFingerprint", &[shapes.clone(), setup.clone(), info])
}

/// Ist das Bett ein Stück? Dann: zu welchem Original, und passt es noch dazu
fn piece_state(h: &Host, i: JsValue) -> R<JsValue> {
    let i = bed_index(h, i)?;
    let p = c(h, "bedPiece", &[i])?;
    if !p.is_truthy() {
        return Ok(JsValue::NULL);
    }
    let source = c(h, "splitSource", &[get(&p, "of")])?;
    let setup = if jnum(&source) >= 0.0 {
        c(h, "bedSplit", &[source.clone()])?
    } else {
        JsValue::NULL
    };
    let stale = if setup.is_truthy() {
        let made = get(&setup, "made");
        let shapes = c(h, "bedShapes", &[source.clone()])?;
        let info = tool_info(h, &c(h, "bedShapes", &[source.clone()])?, &setup)?;
        made != c(h, "splitFingerprint", &[shapes, setup.clone(), info])?
    } else {
        false
    };
    Ok(obj(&[
        ("name", get(&p, "name")),
        ("source", source),
        ("stale", stale.into()),
        ("setup", setup),
    ]))
}

/// Bilder, die über einer Fuge liegen (Laser), auf den Rahmen ihres Stücks zuschneiden. Lässt sich ein Bild nicht
/// zuschneiden, bleibt es ganz im Stück.
async fn crop_images(h: &Host, r: &JsValue) -> R<()> {
    let k = jnum(&get(&h.0, "MM_TO_PIXEL"));
    for p in arr(&get(r, "pieces")) {
        let out = Array::new();
        for s in arr(&get(&p, "shapes")) {
            let bx = get(&s, "cropMm");
            if !bx.is_truthy() {
                out.push(&s);
                continue;
            }
            let _ = Reflect::delete_property(s.unchecked_ref::<Object>(), &"cropMm".into());
            let area = obj(&[
                ("minX", (jnum(&get(&bx, "minX")) * k).into()),
                ("minY", (jnum(&get(&bx, "minY")) * k).into()),
                ("maxX", (jnum(&get(&bx, "maxX")) * k).into()),
                ("maxY", (jnum(&get(&bx, "maxY")) * k).into()),
            ]);
            let cut = match c(h, "cropImage", &[s.clone(), area]) {
                Ok(pr) => JsFuture::from(Promise::resolve(&pr)).await.unwrap_or(JsValue::NULL),
                Err(_) => JsValue::NULL,
            };
            if cut.is_truthy() {
                let _ = Reflect::delete_property(cut.unchecked_ref::<Object>(), &"cropMm".into());
            }
            out.push(if nullish(&cut) { &s } else { &cut });
        }
        set(&p, "shapes", out.into());
    }
    Ok(())
}

/// Stücke des aktiven Bettes (Original) erzeugen bzw. erneuern. Jedes Stück liegt danach an der Ecke seines Bettes
async fn make_pieces(h: Host, setup: JsValue, shapes: JsValue, mut r: JsValue) -> R<JsValue> {
    // r kommt schon von Rust (WebAssembly, splitDrawing). In der App teilt die Rust-Seite der App die Zeichnung noch einmal
    // (splitpieces.rs) und die Stücke werden aus dieser Antwort gebaut; passt die Antwort nicht, gelten die Stücke aus r
    if c(&h, "importInApp", &[])?.is_truthy() {
        let opts = split_options(&h, &shapes, &setup)?;
        let job = c(&h, "splitJobForRust", &[shapes.clone(), setup.clone(), opts])?;
        let none = Closure::<dyn FnMut() -> JsValue>::new(|| JsValue::NULL).into_js_value();
        let r0 = r.clone();
        let usable = Closure::<dyn FnMut(JsValue) -> bool>::new(move |x: JsValue| {
            x.is_truthy()
                && Array::is_array(&get(&x, "pieces"))
                && get(&x, "ok") == get(&r0, "ok")
                && get(&get(&x, "pieces"), "length") == get(&get(&r0, "pieces"), "length")
        })
        .into_js_value();
        let p = c(
            &h,
            "readInRust",
            &["split_pieces_check".into(), obj(&[("job", job)]), none, obj(&[("usable", usable)])],
        )?;
        let sum = JsFuture::from(Promise::resolve(&p)).await?;
        let pieces = if sum.is_truthy() {
            c(&h, "piecesFromSummary", &[sum, shapes.clone()])?
        } else {
            JsValue::NULL
        };
        if pieces.is_truthy() {
            let copy = spread(&r);
            set(&copy, "pieces", pieces);
            r = copy;
        }
    }
    let bed = c(&h, "bedSizeMm", &[])?;
    // an die Bett-Ecke: der Platzbedarf (mit Fräserbahn bzw. Anfahrbahn) beginnt bei 0 – ist noch Luft, 1 mm Abstand
    for p in arr(&get(&r, "pieces")) {
        c(&h, "placeAtCorner", &[p, bed.clone()])?;
    }
    crop_images(&h, &r).await?;
    tick().await; // `await cropImages(r)` wartet mindestens einen Augenblick
    let made = spread(&setup);
    let seams: Array = arr(&get(&setup, "seams")).iter().map(spread).collect();
    set(&made, "seams", seams.into());
    let fp = fingerprint(&h, &shapes, &setup)?;
    // ohne Fingerabdruck keine Stücke (sie gälten sofort als veraltet)
    if fp.as_string().is_none() {
        return Err(JsValue::from_str("split: no fingerprint (Rust)"));
    }
    set(&made, "made", fp);
    c(&h, "setBedSplit", &[made.clone()])?;
    let list: Array = arr(&get(&r, "pieces"))
        .iter()
        .map(|p| obj(&[("name", get(p, "name")), ("shapes", get(p, "shapes"))]))
        .collect();
    c(&h, "applyPieces", &[get(&made, "id"), list.into()])
}

/// host: getMachineMode, rotary, bedSizeMm, beamSplitOptions, beamsNow, splitDrawing, splitFingerprint, splitJobForRust,
/// piecesFromSummary, placeAtCorner, cropImage, getTool, activeTool(), getTools, cutDiameter, CONE_TYPES, activeBed,
/// applyPieces, bedPiece, bedShapes, bedSplit, pieceBeds, setBedSplit, splitSource, MM_TO_PIXEL, importInApp, readInRust
#[wasm_bindgen]
pub fn sj_init(h: JsValue) {
    HOST.with(|x| *x.borrow_mut() = Some(Host(h)));
    if RADIUS_OF.with(|r| r.borrow().is_none()) {
        let f = Closure::<dyn FnMut(JsValue) -> Result<f64, JsValue>>::new(|v: JsValue| radius_of(&host()?, &v)).into_js_value();
        RADIUS_OF.with(|r| *r.borrow_mut() = Some(f));
    }
}

#[wasm_bindgen]
pub fn sj_kind() -> R<JsValue> {
    split_kind(&host()?)
}
#[wasm_bindgen]
pub fn sj_options(shapes: JsValue, setup: JsValue) -> R<JsValue> {
    split_options(&host()?, &shapes, &setup)
}
/// Warum das Teilen hier nicht geht (Text-Schlüssel) oder null
#[wasm_bindgen]
pub fn sj_blocked() -> R<JsValue> {
    let h = host()?;
    Ok(if get(&get(&h.0, "rotary"), "on").is_truthy() {
        "seam.noRotary".into()
    } else {
        JsValue::NULL
    })
}
#[wasm_bindgen]
pub fn sj_compute(shapes: JsValue, setup: JsValue) -> R<JsValue> {
    let h = host()?;
    let opts = split_options(&h, &shapes, &setup)?;
    c(&h, "splitDrawing", &[shapes, setup, opts])
}
#[wasm_bindgen]
pub fn sj_make_pieces(setup: JsValue, shapes: JsValue, r: JsValue) -> Promise {
    match host() {
        Ok(h) => promise_now(make_pieces(h, setup, shapes, r)),
        Err(e) => Promise::reject(&e),
    }
}
#[wasm_bindgen]
pub fn sj_piece_state(i: JsValue) -> R<JsValue> {
    piece_state(&host()?, i)
}
/// Das Bett ist ein Original, für das Stücke erzeugt wurden
#[wasm_bindgen]
pub fn sj_is_source(i: JsValue) -> R<bool> {
    let h = host()?;
    let i = bed_index(&h, i)?;
    let s = c(&h, "bedSplit", &[i])?;
    if !s.is_truthy() {
        return Ok(false);
    }
    Ok(jnum(&get(&c(&h, "pieceBeds", &[get(&s, "id")])?, "length")) > 0.0)
}
/// Aufteilung des Originals, zu dem das Bett gehört (Original oder Stück) – fürs Einrichteblatt
#[wasm_bindgen]
pub fn sj_split_of_bed(i: JsValue) -> R<JsValue> {
    let h = host()?;
    let i = bed_index(&h, i)?;
    let own = c(&h, "bedSplit", &[i.clone()])?;
    if own.is_truthy() && get(&get(&own, "seams"), "length").is_truthy() {
        let shapes = c(&h, "bedShapes", &[i.clone()])?;
        let made = get(&own, "made");
        let stale = if made.is_truthy() {
            let s2 = c(&h, "bedShapes", &[i.clone()])?;
            let info = tool_info(&h, &c(&h, "bedShapes", &[i.clone()])?, &own)?;
            made != c(&h, "splitFingerprint", &[s2, own.clone(), info])?
        } else {
            false
        };
        return Ok(obj(&[
            ("setup", own),
            ("shapes", shapes),
            ("piece", JsValue::NULL),
            ("stale", stale.into()),
        ]));
    }
    let st = piece_state(&h, i)?;
    if !st.is_truthy() || !get(&st, "setup").is_truthy() {
        return Ok(JsValue::NULL);
    }
    let shapes = c(&h, "bedShapes", &[get(&st, "source")])?;
    Ok(obj(&[
        ("setup", get(&st, "setup")),
        ("shapes", shapes),
        ("piece", get(&st, "name")),
        ("stale", get(&st, "stale")),
    ]))
}
