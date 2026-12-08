//! VOM ENTWURF ZUR MASCHINE IN RUST – vorher src/jobFlow.ts (gleiche Fragen, gleiche Meldungen, gleiche Reihenfolge).
//!
//! „Zur Maschine“ macht aus der Zeichnung den Job und zeigt ihn in der Simulation. Gestartet wird nie von selbst:
//! Start bleibt immer ein eigener Klick. Vor dem Start wird geprüft, ob der Job noch zur Zeichnung passt
//! (Fingerabdruck, sonst der echte Vergleich des G-Codes) – sonst kommt die Frage „alter Job / neu erstellen“.
//! G-Code, Laden, Prüfen und Fragen kommen weiter aus dem Fenster (host); hier nur der Ablauf und was gebaut wurde.
use crate::fixw::{arr, get, obj, Host};
use crate::tcflow::promise_now;
use js_sys::{Array, Function, Object, Promise, Reflect, JSON};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    /// Zeilen des Jobs und G-Code, aus dem er gebaut wurde. Job aus einer Datei oder von Hand geändert: kein Vergleich
    static BUILT_LINES: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    static BUILT_GCODE: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    static BUILT_PRINT: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    /// Zweiseitig: für welche Seite der Job gebaut wurde (sonst null)
    static BUILT_SIDE: RefCell<JsValue> = RefCell::new(JsValue::NULL);
    static BUILDING: Cell<bool> = const { Cell::new(false) };
    static LAST_LOG: RefCell<JsValue> = RefCell::new(JsValue::NULL);
}

type R<T> = Result<T, JsValue>;

fn host() -> Option<Host> {
    HOST.with(|h| h.borrow().as_ref().map(|h| Host(h.0.clone())))
}
fn rd(c: &'static std::thread::LocalKey<RefCell<JsValue>>) -> JsValue {
    c.with(|v| v.borrow().clone())
}
fn wr(c: &'static std::thread::LocalKey<RefCell<JsValue>>, x: JsValue) {
    c.with(|v| *v.borrow_mut() = x);
}
fn set(o: &JsValue, k: &str, v: JsValue) {
    let _ = Reflect::set(o, &k.into(), &v);
}
fn type_err(s: &str) -> JsValue {
    js_sys::TypeError::new(s).into()
}
/// Funktion des Fensters rufen; ein Fehler (auch ein geworfener) kommt zurück
fn c(h: &Host, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&h.0, k).dyn_into().map_err(|_| type_err(&format!("{k} is not a function")))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn call_fn(f: &JsValue, args: &[JsValue]) -> R<JsValue> {
    let f: &Function = f.dyn_ref().ok_or_else(|| type_err("log is not a function"))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn t(h: &Host, k: &str) -> R<JsValue> {
    c(h, "t", &[k.into()])
}
fn tv(h: &Host, k: &str, v: &[(&str, JsValue)]) -> R<JsValue> {
    c(h, "t", &[k.into(), obj(v)])
}
/// `String(v)`
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        Reflect::get(&js_sys::global(), &"String".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
/// `Number(v)`
fn jnum(v: &JsValue) -> f64 {
    v.as_f64().unwrap_or_else(|| {
        Reflect::get(&js_sys::global(), &"Number".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|n| n.as_f64())
            .unwrap_or(f64::NAN)
    })
}
/// `await x` – auch wenn x kein Promise ist
async fn wait(x: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&x)).await
}
/// Ein Augenblick warten (wie `await` auf eine async-Funktion, die sofort fertig ist)
async fn tick() {
    let _ = JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await;
}
fn turn(h: &Host, two: &JsValue) -> R<JsValue> {
    t(
        h,
        if get(two, "flip").as_string().as_deref() == Some("lr") {
            "two.turnLr"
        } else {
            "two.turnFb"
        },
    )
}
fn choice(kv: &[(&str, JsValue)]) -> JsValue {
    obj(kv)
}
async fn ask(h: &Host, title: JsValue, text: JsValue, opts: Vec<JsValue>) -> R<JsValue> {
    let list: Array = opts.into_iter().collect();
    wait(c(h, "askChoice", &[title, text, list.into()])?).await
}

/// Fingerabdruck von allem, was den G-Code beeinflusst: Zeichnung, gespeicherte Einstellungen, Felder rechts.
/// Gleich = kein neues Berechnen nötig. Anders heißt noch nicht geändert: Dann entscheidet der echte Vergleich.
fn fingerprint(h: &Host, shapes: &JsValue) -> R<JsValue> {
    let stored = Array::new();
    if let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let n = ls.length().unwrap_or(0);
        for i in 0..n {
            let k = ls.key(i).ok().flatten().unwrap_or_default();
            if k.starts_with("cnc_craft_") {
                let v = ls.get_item(&k).ok().flatten().unwrap_or_else(|| "null".into());
                stored.push(&format!("{k}={v}").into());
            }
        }
    }
    stored.sort();
    let fields = Array::new();
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Ok(nl) = doc.query_selector_all("#dynamic-right-panel input, #dynamic-right-panel select") {
            for i in 0..nl.length() {
                let e: JsValue = nl.item(i).map(JsValue::from).unwrap_or(JsValue::UNDEFINED);
                let ty = get(&e, "type").as_string().unwrap_or_default();
                fields.push(&if ty == "checkbox" || ty == "radio" {
                    get(&e, "checked")
                } else {
                    get(&e, "value")
                });
            }
        }
    }
    // Zweiseitig: Rohteil, Stifte und gezeigte Seite gehören dazu (ohne Zweiseitig ein leerer Text)
    let tw = c(h, "twoSidedFingerprint", &[])?;
    let all = Array::of4(shapes, &stored, &fields, &tw);
    Ok(JSON::stringify(&all)?.into())
}

/// Sicherheitsnetz: fertigen G-Code noch einmal lesen. Nur Hinweis, gestartet wird weiter nur von Hand
async fn warn_if_suspicious(h: &Host, gcode: &JsValue, log: &JsValue) -> R<()> {
    if get(&get(&h.0, "rotary"), "on").is_truthy() {
        return Ok(()); // Drehachse: Z und Bahnen bedeuten dort etwas anderes
    }
    let mode = c(h, "getMachineMode", &[])?;
    let kind = c(h, "lintKindOf", &[mode])?;
    let opts = obj(&[("kind", kind), ("sMax", get(&get(&h.0, "laserSettings"), "sMax"))]);
    let (h2, g, o) = (Host(h.0.clone()), gcode.clone(), opts);
    let run = Closure::once_into_js(move || c(&h2, "lintInRust", &[g, o]).unwrap_or_else(|e| Promise::reject(&e).into()));
    let list = wait(c(h, "slow", &["lint send".into(), run])?).await?;
    let l = arr(&list);
    if let Some(f) = l.first() {
        let msg = tv(
            h,
            "job.lintWarn",
            &[
                ("n", (l.len() as f64).into()),
                ("line", get(f, "line")),
                ("text", get(f, "text")),
                ("rule", get(f, "rule")),
            ],
        )?;
        call_fn(log, &[msg])?;
    }
    Ok(())
}

/// Name des Programms aus der Zeichnung – bei „Zweiseitig fräsen“ mit der gezeigten Seite
fn design_label(h: &Host) -> R<String> {
    // Stück eines geteilten Teils: mit seinem Namen (A1, B1 …), damit man die Programme nicht verwechselt
    let pc = c(h, "bedPiece", &[])?;
    if pc.is_truthy() {
        return Ok(format!("{} – {}", jstr(&t(h, "sim.currentDesign")?), jstr(&get(&pc, "name"))));
    }
    if c(h, "activeSetup", &[])?.is_truthy() {
        let side = c(h, "viewSide", &[])?;
        let s = t(
            h,
            if side.as_string().as_deref() == Some("front") {
                "two.front"
            } else {
                "two.back"
            },
        )?;
        let cur = jstr(&t(h, "sim.currentDesign")?);
        return Ok(format!("{cur} – {}", jstr(&s)));
    }
    Ok(jstr(&t(h, "sim.currentDesign")?))
}

/// Zeichnung als Job bereitlegen. true = Job liegt bereit. Startet nichts – Start bleibt ein eigener Klick.
async fn build_job(h: Host, shapes: JsValue, log: JsValue) -> R<JsValue> {
    // Zweiseitig: immer nur das Programm der gezeigten Seite – jede Seite wird für sich gebaut, geprüft und gestartet
    let two = c(&h, "activeSetup", &[])?;
    let side = if two.is_truthy() { c(&h, "viewSide", &[])? } else { JsValue::NULL };
    // Kennung der Zeichnung VOR dem Warten: der G-Code gehört zu diesem Stand, auch wenn inzwischen weitergezeichnet wird
    let print = fingerprint(&h, &shapes)?;
    let res = wait(c(&h, "generateGcodeFull", &[shapes])?).await?;
    let gcode = get(&res, "gcode");
    if !gcode.is_truthy() {
        call_fn(&log, &[get(&res, "none")])?;
        return Ok(false.into());
    }
    for w in arr(&get(&res, "warnings")) {
        call_fn(&log, &[format!("{} {}", jstr(&t(&h, "log.warning")?), jstr(&w)).into()])?;
    }
    for n in arr(&get(&res, "notes")) {
        call_fn(&log, &[n])?;
    }
    warn_if_suspicious(&h, &gcode, &log).await?;
    tick().await; // `await warnIfSuspicious(…)`
    BUILDING.with(|b| b.set(true));
    let (h2, g, l) = (Host(h.0.clone()), gcode.clone(), log.clone());
    let load = Closure::once_into_js(move || -> Result<JsValue, JsValue> {
        let label = design_label(&h2)?;
        c(&h2, "loadGcodeFromText", &[g, label.into(), l])
    });
    let ok = c(&h, "slow", &["job load".into(), load])?;
    BUILDING.with(|b| b.set(false));
    if ok.is_truthy() {
        let ss = get(&h.0, "streamState");
        let first = get(&res, "sectionTools");
        let f0 = if first.is_null() || first.is_undefined() {
            JsValue::UNDEFINED
        } else {
            Reflect::get(&first, &0.into())?
        };
        let id = if f0.is_null() || f0.is_undefined() {
            JsValue::UNDEFINED
        } else {
            get(&f0, "id")
        };
        set(&ss, "firstTool", if id.is_truthy() { id } else { "".into() });
        wr(&BUILT_LINES, get(&ss, "loadedLines"));
        wr(&BUILT_GCODE, gcode);
        wr(&BUILT_PRINT, print);
        wr(&BUILT_SIDE, side.clone());
    }
    wr(&LAST_LOG, log.clone());
    if ok.is_truthy() && two.is_truthy() && side.is_truthy() {
        let k = if side.as_string().as_deref() == Some("front") {
            "two.builtFront"
        } else {
            "two.builtBack"
        };
        let msg = tv(&h, k, &[("turn", turn(&h, &two)?)])?;
        call_fn(&log, &[msg])?;
    }
    Ok(ok)
}

/// Großes Teil teilen: fragen, bevor aus dem falschen Bett ein Programm wird. Ohne Fugen kommt keine Frage.
async fn split_ok(h: &Host) -> R<bool> {
    if c(h, "isSplitSource", &[])?.is_truthy() {
        let title = t(h, "seam.ask.srcTitle")?;
        let name = c(h, "bedName", &[])?;
        let text = tv(h, "seam.ask.srcText", &[("name", name)])?;
        let opts = vec![
            choice(&[
                ("key", "cancel".into()),
                ("label", t(h, "dlg.cancel")?),
                ("cancel", true.into()),
                ("primary", true.into()),
            ]),
            choice(&[("key", "ok".into()), ("label", t(h, "seam.ask.srcOk")?)]),
        ];
        let r = ask(h, title, text, opts).await?;
        return Ok(r.as_string().as_deref() == Some("ok"));
    }
    let pc = c(h, "pieceState", &[])?;
    if pc.is_truthy() && get(&pc, "stale").is_truthy() {
        // Laser/Plasma: statt eines Fräsers können sich Ebenen, Schnitte oder der Schnittspalt geändert haben
        let title = t(h, "seam.ask.staleTitle")?;
        let mill = c(h, "getMachineMode", &[])?.as_string().as_deref() == Some("mill");
        let name = get(&pc, "name");
        let source = get(&pc, "source");
        let src = if jnum(&source) >= 0.0 {
            c(h, "bedName", &[source])?
        } else {
            "".into()
        };
        let text = tv(
            h,
            if mill { "seam.ask.staleText" } else { "seam.ask.staleTextBeam" },
            &[("name", name), ("src", src)],
        )?;
        let opts = vec![
            choice(&[
                ("key", "cancel".into()),
                ("label", t(h, "dlg.cancel")?),
                ("cancel", true.into()),
                ("primary", true.into()),
            ]),
            choice(&[("key", "old".into()), ("label", t(h, "seam.ask.staleOld")?)]),
        ];
        let r = ask(h, title, text, opts).await?;
        return Ok(r.as_string().as_deref() == Some("old"));
    }
    Ok(true)
}

/// Zweiseitig, Rückseite: vor dem Bauen fragen, ob das Rohteil gewendet auf den Stiften liegt. Ohne Ja kein Job.
async fn ok_to_build(h: &Host) -> R<bool> {
    let ok = split_ok(h).await?;
    tick().await; // `await splitOk()`
    if !ok {
        return Ok(false);
    }
    let two = c(h, "activeSetup", &[])?;
    if !two.is_truthy() || c(h, "viewSide", &[])?.as_string().as_deref() != Some("back") {
        return Ok(true);
    }
    let pins = get(&two, "pins");
    let n = if pins.is_null() || pins.is_undefined() {
        return Err(type_err("Cannot read properties of undefined (reading 'length')"));
    } else {
        get(&pins, "length")
    };
    let lines = [
        t(h, "two.ask.step1")?,
        tv(h, "two.ask.step2", &[("turn", turn(h, &two)?)])?,
        tv(
            h,
            if get(&two, "pinsOn").is_truthy() {
                "two.ask.step3"
            } else {
                "two.ask.step3NoPins"
            },
            &[("n", n), ("d", get(&two, "pinDia"))],
        )?,
        t(h, "two.ask.step4")?,
        tv(
            h,
            if get(&two, "zRef").as_string().as_deref() == Some("spoil") {
                "two.ask.zSpoil"
            } else {
                "two.ask.zTop"
            },
            &[("t", get(&two, "thickness"))],
        )?,
        "".into(),
        t(h, "two.ask.noStart")?,
    ];
    let text = lines.iter().map(jstr).collect::<Vec<_>>().join("\n");
    let title = t(h, "two.ask.title")?;
    let opts = vec![
        choice(&[("key", "cancel".into()), ("label", t(h, "dlg.cancel")?), ("cancel", true.into())]),
        choice(&[("key", "ok".into()), ("label", t(h, "two.ask.ok")?), ("primary", true.into())]),
    ];
    let r = ask(h, title, text.into(), opts).await?;
    Ok(r.as_string().as_deref() == Some("ok"))
}

/// Vor dem Start: Passt der Job noch zur Zeichnung? Sonst fragen. false = nicht starten.
/// Neu erstellen startet ebenfalls nicht: den neuen Job soll man sich erst ansehen.
async fn ok_to_start(h: Host, shapes: JsValue, log: JsValue, on_rebuilt: JsValue) -> R<bool> {
    let ss = get(&h.0, "streamState");
    let lines = rd(&BUILT_LINES);
    if get(&ss, "isRunning").is_truthy() || !rd(&BUILT_GCODE).is_truthy() || !Object::is(&get(&ss, "loadedLines"), &lines) {
        return Ok(true);
    }
    // Zweiseitig: mit der Seite vergleichen, für die gebaut wurde – auch wenn inzwischen die andere gezeigt wird
    if fingerprint(&h, &shapes)? == rd(&BUILT_PRINT) {
        return Ok(true);
    }
    let side = rd(&BUILT_SIDE);
    let opts = if side.is_truthy() {
        obj(&[("side", side)])
    } else {
        Object::new().into()
    };
    let again = wait(c(&h, "generateGcodeChecked", &[shapes.clone(), opts])?).await?;
    if again == rd(&BUILT_GCODE) {
        return Ok(true);
    }
    let title = t(&h, "job.staleTitle")?;
    let text = t(&h, "job.staleText")?;
    let opts = vec![
        choice(&[("key", "old".into()), ("label", t(&h, "job.staleOld")?)]),
        choice(&[("key", "cancel".into()), ("label", t(&h, "dlg.cancel")?), ("cancel", true.into())]),
        choice(&[
            ("key", "rebuild".into()),
            ("label", t(&h, "job.staleRebuild")?),
            ("primary", true.into()),
        ]),
    ];
    let r = ask(&h, title, text, opts).await?;
    let r = r.as_string();
    // Neu erstellen baut die gezeigte Seite – bei der Rückseite erst nach der Frage, ob gewendet wurde
    if r.as_deref() == Some("rebuild") {
        let ok = ok_to_build(&h).await?;
        tick().await; // `await okToBuild()`
        if ok {
            let built = build_job(Host(h.0.clone()), shapes, log).await?;
            tick().await; // `await buildJob(…)`
            if built.is_truthy() {
                call_fn(&on_rebuilt, &[])?;
            }
        }
    }
    Ok(r.as_deref() == Some("old"))
}

/// host: t, generateGcodeChecked, generateGcodeFull, loadGcodeFromText, streamState, askChoice, lintKindOf, lintInRust,
/// getMachineMode, laserSettings, rotary, activeSetup, twoSidedFingerprint, viewSide, bedName, bedPiece, isSplitSource,
/// pieceState, slow
#[wasm_bindgen]
pub fn jobflow_init(h: JsValue) {
    let first = HOST.with(|x| x.borrow_mut().replace(Host(h)).is_none());
    if !first {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    let loaded = Closure::<dyn FnMut(JsValue)>::new(|_e: JsValue| {
        if !BUILDING.with(|b| b.get()) {
            for c in [&BUILT_LINES, &BUILT_GCODE, &BUILT_PRINT, &BUILT_SIDE] {
                wr(c, JsValue::NULL);
            }
        }
    });
    let _ = w.add_event_listener_with_callback("cnc-job-loaded", loaded.as_ref().unchecked_ref());
    loaded.forget();
    // Zweiseitig: Vorderseite fertig → sagen, was als Nächstes kommt. Mehr passiert nicht: das Programm der Rückseite
    // wird erst nach Wenden, Umschalten auf „Rückseite“, „Zur Maschine“ und der Rückfrage geladen – und nie von selbst gestartet
    let done = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        let Some(h) = host() else { return };
        let d = get(&e, "detail");
        let d = if d.is_truthy() { d } else { Object::new().into() };
        let Ok(two) = c(&h, "activeSetup", &[]) else { return };
        let lines = rd(&BUILT_LINES);
        if !two.is_truthy()
            || get(&d, "aborted").is_truthy()
            || rd(&BUILT_SIDE).as_string().as_deref() != Some("front")
            || !lines.is_truthy()
            || !Object::is(&get(&d, "lines"), &lines)
        {
            return;
        }
        let log = rd(&LAST_LOG);
        if log.is_null() || log.is_undefined() {
            return;
        }
        if let Ok(turn) = turn(&h, &two) {
            if let Ok(msg) = tv(&h, "two.frontDone", &[("turn", turn)]) {
                let _ = call_fn(&log, &[msg]);
            }
        }
    });
    let _ = w.add_event_listener_with_callback("cnc-job-done", done.as_ref().unchecked_ref());
    done.forget();
}

/// Zweiseitig: Seite des geladenen Jobs, wenn er aus der Zeichnung gebaut wurde (sonst null)
#[wasm_bindgen]
pub fn jobflow_loaded_side() -> JsValue {
    let Some(h) = host() else { return JsValue::NULL };
    let lines = rd(&BUILT_LINES);
    if lines.is_truthy() && Object::is(&get(&get(&h.0, "streamState"), "loadedLines"), &lines) {
        rd(&BUILT_SIDE)
    } else {
        JsValue::NULL
    }
}

#[wasm_bindgen]
pub fn jobflow_design_label() -> Result<String, JsValue> {
    let h = host().ok_or_else(|| type_err("jobflow not ready"))?;
    design_label(&h)
}

#[wasm_bindgen]
pub fn jobflow_build(shapes: JsValue, log: JsValue) -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::FALSE);
    };
    promise_now(build_job(h, shapes, log))
}

#[wasm_bindgen]
pub fn jobflow_split_ok() -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::FALSE);
    };
    promise_now(async move { Ok(split_ok(&h).await?.into()) })
}

#[wasm_bindgen]
pub fn jobflow_ok_to_build() -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::FALSE);
    };
    promise_now(async move { Ok(ok_to_build(&h).await?.into()) })
}

#[wasm_bindgen]
pub fn jobflow_ok_to_start(shapes: JsValue, log: JsValue, on_rebuilt: JsValue) -> Promise {
    let Some(h) = host() else {
        return Promise::resolve(&JsValue::FALSE);
    };
    promise_now(async move { Ok(ok_to_start(h, shapes, log, on_rebuilt).await?.into()) })
}
