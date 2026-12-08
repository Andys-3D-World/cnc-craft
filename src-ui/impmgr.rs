//! IMPORT-ZENTRALE – vorher in src/importers/importManager.ts.
//! Ein Knopf (oder Datei aufs Fenster ziehen) für alle Formate:
//!   Vektoren: SVG, DXF, PDF, AI, HPGL/PLT · 3D: STL, 3MF, OBJ, STEP (stlins.rs) · Bilder (Nachzeichnen, Gravur, Relief)
//!   G-Code (als Konturen) · Platinen · Projekt (.cncc: speichern, öffnen, Sicherung nach Absturz)
//! Nach dem Import: Linien zu Konturen verbinden, Außen/Innen nach Verschachtelung, jedes Teil eine Gruppe,
//! außerhalb des Betts nach X10/Y10 schieben.
//! Die Einlese-Programme und Bibliotheken bleiben, wo sie sind (Hülle src/importers/importManager.ts reicht sie herein).
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj};
use js_sys::{Array, Function, Math, Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;
type Fut<T> = Pin<Box<dyn Future<Output = R<T>>>>;

thread_local! {
    static HOST: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    /// {state, redraw, log, afterProjectLoad} aus initImports
    static CTX: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    static LAST_PATH: RefCell<JsValue> = const { RefCell::new(JsValue::NULL) };
    /// Nach dem Wiederherstellen: Pfad der ursprünglichen Datei als Vorschlag im Speichern-Dialog
    static SUGGESTED: RefCell<JsValue> = const { RefCell::new(JsValue::NULL) };
}

fn host() -> JsValue {
    HOST.with(|h| h.borrow().clone())
}
fn ctx() -> JsValue {
    CTX.with(|h| h.borrow().clone())
}
fn fn_err(k: &str) -> JsValue {
    js_sys::TypeError::new(&format!("{k} is not a function")).into()
}
fn hc(k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&host(), k).dyn_into().map_err(|_| fn_err(k))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k).dyn_into().map_err(|_| fn_err(k))?;
    f.apply(o, &args.iter().collect::<Array>())
}
fn call(f: &JsValue, args: &[JsValue]) -> R<JsValue> {
    let f: &Function = f.dyn_ref().ok_or_else(|| fn_err("callback"))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn t(k: &str) -> R<JsValue> {
    hc("t", &[k.into()])
}
fn tv(k: &str, vars: JsValue) -> R<JsValue> {
    hc("t", &[k.into(), vars])
}
fn ts(v: R<JsValue>) -> R<String> {
    v.map(|x| jstr(&x))
}
/// Logger aus ctx (wie `const { log } = ctx` zu Beginn)
fn logger() -> JsValue {
    get(&ctx(), "log")
}
fn log_with(l: &JsValue, s: impl Into<JsValue>) -> R<()> {
    call(l, &[s.into()]).map(|_| ())
}
fn redraw() -> R<()> {
    call(&get(&ctx(), "redraw"), &[]).map(|_| ())
}
fn state() -> JsValue {
    get(&ctx(), "state")
}
fn ext_list(k: &str) -> JsValue {
    get(&get(&host(), "IMPORT_EXTENSIONS"), k)
}
fn includes(list: &JsValue, v: &str) -> R<bool> {
    Ok(mc(list, "includes", &[v.into()])?.is_truthy())
}
fn reimport_exts() -> JsValue {
    get(&host(), "REIMPORT_EXTENSIONS")
}
fn fixed(x: f64, n: u8) -> String {
    js_sys::Number::from(x).to_fixed(n).map(String::from).unwrap_or_default()
}
/// `(name.split(".").pop() || "").toLowerCase()`
fn ext_of(name: &str) -> String {
    js_sys::JsString::from(name.rsplit('.').next().unwrap_or("")).to_lower_case().into()
}
/// `String(p).split(/[\\/]/).pop() || dflt`
fn base_name(p: &JsValue, dflt: &str) -> String {
    let s = jstr(p);
    let last = s.rsplit(['\\', '/']).next().unwrap_or("");
    if last.is_empty() {
        dflt.to_string()
    } else {
        last.to_string()
    }
}
fn path_of(sel: &JsValue) -> JsValue {
    if sel.is_object() {
        get(sel, "path")
    } else {
        sel.clone()
    }
}
/// `err instanceof Error ? err.message : String(err)`
fn err_msg(e: &JsValue) -> String {
    if e.is_instance_of::<js_sys::Error>() {
        jstr(&get(e, "message"))
    } else {
        jstr(e)
    }
}
fn js_err(msg: &JsValue) -> JsValue {
    js_sys::Error::new(&jstr(msg)).into()
}
fn upper(list: &JsValue) -> R<Array> {
    arr(list)
        .iter()
        .map(|e| match e.as_string() {
            Some(s) => Ok(JsValue::from(js_sys::JsString::from(s).to_upper_case())),
            None => mc(e, "toUpperCase", &[]),
        })
        .collect()
}
fn cat(a: &JsValue, b: &Array) -> Array {
    Array::from(a).concat(b)
}
fn filter(name: R<JsValue>, exts: JsValue) -> R<JsValue> {
    Ok(obj(&[("name", name?), ("extensions", exts)]))
}
fn now() -> f64 {
    mc(&get(&js_sys::global(), "performance"), "now", &[])
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}
/// `new Promise(r => setTimeout(r, 0))`
async fn yield_to_window() -> R<()> {
    let p = Promise::new(&mut |res, _| {
        if let Ok(f) = Reflect::get(&js_sys::global(), &"setTimeout".into()).and_then(|f| f.dyn_into::<Function>()) {
            let _ = f.call2(&JsValue::NULL, &res, &0.into());
        }
    });
    JsFuture::from(p).await.map(|_| ())
}
fn set(o: &JsValue, k: &str, v: &JsValue) -> R<()> {
    Reflect::set(o, &k.into(), v).map(|_| ())
}
fn spawn<F: Future<Output = R<JsValue>> + 'static>(f: F) -> Promise {
    future_to_promise(f)
}

// =====================================================================
// DATEIEN EINLESEN
// =====================================================================

/// Datei-Auswahl für alle Formate
async fn import_with_dialog() -> R<JsValue> {
    let x = get(&host(), "IMPORT_EXTENSIONS");
    let all: JsValue = mc(&Object::values(x.unchecked_ref::<Object>()).into(), "flat", &[])?;
    let title = t("imp.dlgTitle")?;
    let pcb = ext_list("pcb");
    let pcb_ext = Array::from(&pcb)
        .concat(&[JsValue::from("txt")].iter().collect())
        .concat(&upper(&pcb)?)
        .concat(&[JsValue::from("TXT")].iter().collect());
    let filters: Array = [
        filter(t("imp.fAll"), cat(&all, &upper(&all)?).into())?,
        filter(t("imp.fVector"), ext_list("vector"))?,
        filter(t("imp.fImage"), ext_list("image"))?,
        filter(t("imp.fModel"), ext_list("model"))?,
        filter(t("rp.gcode"), ext_list("gcode"))?,
        filter(t("pcb.filter"), pcb_ext.into())?,
        filter(t("imp.fProject"), ext_list("project"))?,
    ]
    .iter()
    .collect();
    let o = obj(&[
        ("multiple", true.into()),
        ("directory", false.into()),
        ("title", title),
        ("filters", filters.into()),
    ]);
    let sel = aw(hc("open", &[o])?).await?;
    if !sel.is_truthy() {
        return Ok(JsValue::UNDEFINED);
    }
    let list = if Array::is_array(&sel) { arr(&sel) } else { vec![sel] };
    for s in list {
        let p = path_of(&s);
        let r: R<()> = async {
            let bytes = aw(hc("readFile", &[p.clone()])?).await?;
            import_bytes(base_name(&p, "Datei"), bytes, p.clone()).await
        }
        .await;
        if let Err(err) = r {
            log_with(&logger(), format!("{} {}", ts(t("imp.error"))?, jstr(&err)))?;
        }
    }
    Ok(JsValue::UNDEFINED)
}

/// Datei-Inhalt importieren (vom Dialog oder per Drag & Drop). full_path = undefined, wenn unbekannt
fn import_bytes(name: String, bytes: JsValue, full_path: JsValue) -> Fut<()> {
    Box::pin(async move {
        let ext = ext_of(&name);
        let log = logger();
        let r: R<()> = async {
            // dieselbe Datei ist schon im Projekt: neu einlesen oder noch einmal einfügen?
            if includes(&reimport_exts(), &ext)? {
                let known = hc("knownSources", &[])?;
                if arr(&known)
                    .iter()
                    .any(|s| get(s, "name").as_string().as_deref() == Some(name.as_str()))
                {
                    let choices: Array = [
                        obj(&[("key", "cancel".into()), ("label", t("dlg.cancel")?), ("cancel", true.into())]),
                        obj(&[("key", "again".into()), ("label", t("reimp.askAgain")?)]),
                        obj(&[("key", "update".into()), ("label", t("reimp.askUpdate")?), ("primary", true.into())]),
                    ]
                    .iter()
                    .collect();
                    let title = t("reimp.askTitle")?;
                    let text = tv("reimp.askText", obj(&[("name", name.clone().into())]))?;
                    let r = aw(hc("askChoice", &[title, text, choices.into()])?).await?;
                    match r.as_string().as_deref() {
                        Some("cancel") => return Ok(()),
                        Some("update") => return reimport_bytes(name.clone(), name.clone(), bytes.clone()).await,
                        _ => {}
                    }
                }
            }
            let gcode = ext_list("gcode");
            let res: JsValue;
            if includes(&ext_list("vector"), &ext)? {
                res = parse_vector(&ext, &bytes).await?;
            } else if includes(&gcode, &ext)? && {
                // manche Platinen-Programme nennen ihre Bohrdatei .nc oder .tap
                let head = mc(&bytes, "subarray", &[0.into(), 4000.into()])?;
                hc("surelyExcellon", &[hc("decodeText", &[head])?])?.is_truthy() && hc("isMill", &[])?.is_truthy()
            } {
                aw(hc(
                    "openPcb",
                    &[name.clone().into(), bytes.clone(), log.clone(), get(&ctx(), "redraw")],
                )?)
                .await?;
                return Ok(());
            } else if includes(&gcode, &ext)? {
                res = aw(hc("parseGcode", &[hc("decodeText", &[bytes.clone()])?])?).await?;
            } else if includes(&ext_list("image"), &ext)? {
                // Bild: gravieren (Bild-Form) oder nachzeichnen (Konturen)
                let how = choose_image_use(&name).await?;
                match how.as_string().as_deref() {
                    _ if !how.is_truthy() => return Ok(()),
                    Some("engrave") => return insert_engrave_image(&name, &bytes).await,
                    Some("relief") => {
                        aw(hc("openReliefFromImage", &[name.clone().into(), bytes.clone(), log.clone()])?).await?;
                        return Ok(());
                    }
                    Some("vcarve") => {
                        aw(hc("openPhotoVcarve", &[name.clone().into(), bytes.clone(), log.clone()])?).await?;
                        return Ok(());
                    }
                    _ => {}
                }
                res = aw(hc("openImageTraceDialog", &[name.clone().into(), bytes.clone()])?).await?;
            } else if includes(&ext_list("model"), &ext)? {
                let c = ctx();
                aw(hc(
                    "openStlFromBytes",
                    &[name.clone().into(), bytes.clone(), get(&c, "state"), get(&c, "redraw"), log.clone()],
                )?)
                .await?;
                return Ok(());
            } else if includes(&ext_list("pcb"), &ext)? || ext == "txt" {
                if !hc("isMill", &[])?.is_truthy() {
                    log_with(&log, t("pcb.onlyMill")?)?;
                    return Ok(());
                }
                aw(hc(
                    "openPcb",
                    &[name.clone().into(), bytes.clone(), log.clone(), get(&ctx(), "redraw")],
                )?)
                .await?;
                return Ok(());
            } else if ext == "cncc" {
                let text = hc("decodeText", &[bytes.clone()])?;
                return load_project_text(text, name.clone(), full_path.clone(), None).await;
            } else if ext == "dwg" {
                return Err(js_err(&t("imp.errDwg")?));
            } else if ext == "eps" {
                return Err(js_err(&t("imp.errEps")?));
            } else {
                return Err(js_err(&tv("imp.errType", obj(&[("ext", ext.clone().into())]))?));
            }
            if !res.is_truthy() {
                return Ok(()); // Dialog abgebrochen
            }
            insert_result(res, &name, ext != "nc" && !includes(&gcode, &ext)?).await
        }
        .await;
        if let Err(err) = r {
            log_with(&log, format!("{} {name}: {}", ts(t("imp.error"))?, err_msg(&err)))?;
        }
        Ok(())
    })
}

/// Einlese-Programm aufrufen (sofort); das Ergebnis kann ein Versprechen sein
fn parse_vector_call(ext: &str, bytes: &JsValue) -> R<JsValue> {
    let dec = || hc("decodeText", &[bytes.clone()]);
    Ok(match ext {
        "svg" => hc("parseSvg", &[dec()?])?,
        "dxf" => hc("parseDxf", &[dec()?])?,
        "pdf" | "ai" => hc("parsePdf", &[bytes.clone()])?,
        _ => hc("parseHpgl", &[dec()?])?,
    })
}
async fn parse_vector(ext: &str, bytes: &JsValue) -> R<JsValue> {
    aw(parse_vector_call(ext, bytes)?).await
}

/// Zeichnung neu einlesen: geänderte Datei wählen, mit den Formen von `source` vergleichen und fragen
async fn reimport_with_dialog(source: String) -> R<JsValue> {
    let model = includes(&ext_list("model"), &ext_of(&source))?;
    let list = ext_list(if model { "model" } else { "vector" });
    let title = tv("reimp.dlgTitle", obj(&[("name", source.clone().into())]))?;
    let filters: Array = [filter(
        t(if model { "imp.fModel" } else { "imp.fVector" }),
        cat(&list, &upper(&list)?).into(),
    )?]
    .iter()
    .collect();
    let o = obj(&[
        ("multiple", false.into()),
        ("directory", false.into()),
        ("title", title),
        ("filters", filters.into()),
    ]);
    let sel = aw(hc("open", &[o])?).await?;
    if !sel.is_truthy() {
        return Ok(JsValue::UNDEFINED);
    }
    let p = path_of(&sel);
    let name = base_name(&p, &source);
    let r: R<()> = async {
        let bytes = aw(hc("readFile", &[p.clone()])?).await?;
        reimport_bytes(source.clone(), name.clone(), bytes).await
    }
    .await;
    if let Err(err) = r {
        log_with(&logger(), format!("{} {name}: {}", ts(t("imp.error"))?, err_msg(&err)))?;
    }
    Ok(JsValue::UNDEFINED)
}

/// Inhalt der geänderten Datei mit den Formen von `source` vergleichen; geändert wird erst nach der Bestätigung
fn reimport_bytes(source: String, name: String, bytes: JsValue) -> Fut<()> {
    Box::pin(async move {
        let log = logger();
        let ext = ext_of(&name);
        let (n2, b2) = (name.clone(), bytes.clone());
        let as_new = Closure::<dyn FnMut()>::new(move || {
            let _ = import_fresh(n2.clone(), b2.clone());
        })
        .into_js_value();
        if includes(&ext_list("model"), &ext)? {
            // 3D-Modell: wieder mit Ansicht und Schnitthöhe, vorbelegt mit denen vom letzten Mal
            let ms = arr(&hc("shapesOf", &[source.clone().into()])?)
                .iter()
                .map(|s| hc("cleanImp", &[get(s, "imp")]).map(|c| get(&c, "m")))
                .collect::<R<Vec<_>>>()?;
            let last = ms.into_iter().find(|m| m.is_truthy()).unwrap_or(JsValue::NULL);
            let (src, nm, lg, an) = (source.clone(), name.clone(), log.clone(), as_new.clone());
            let take = Closure::<dyn FnMut(JsValue) -> Result<JsValue, JsValue>>::new(move |shapes: JsValue| {
                let o = obj(&[
                    ("source", src.clone().into()),
                    ("name", nm.clone().into()),
                    ("shapes", shapes),
                    ("mesh", true.into()),
                    ("warnings", Array::new().into()),
                    ("log", lg.clone()),
                    ("redraw", get(&ctx(), "redraw")),
                    ("asNew", an.clone()),
                ]);
                hc("openReimportPanel", &[o])
            })
            .into_js_value();
            let re = obj(&[("start", last), ("take", take)]);
            let c = ctx();
            aw(hc(
                "openStlFromBytes",
                &[
                    name.clone().into(),
                    bytes.clone(),
                    get(&c, "state"),
                    get(&c, "redraw"),
                    log.clone(),
                    re,
                ],
            )?)
            .await?;
            return Ok(());
        }
        let res = parse_vector(&ext, &bytes).await?;
        let Some(built) = build_shapes(&res, &source, true, false, JsValue::from("file")).await? else {
            log_with(&log, tv("imp.noShapes", obj(&[("name", name.clone().into())]))?)?;
            return Ok(());
        };
        let o = obj(&[
            ("source", source.into()),
            ("name", name.into()),
            ("shapes", get(&built, "shapes")),
            ("mesh", false.into()),
            ("warnings", get(&res, "warnings")),
            ("log", log),
            ("redraw", get(&ctx(), "redraw")),
            ("asNew", as_new),
        ]);
        hc("openReimportPanel", &[o])?;
        Ok(())
    })
}

/// Ganz normal einfügen (aus dem Vergleich heraus, wenn die Datei nichts mehr mit der alten zu tun hat)
fn import_fresh(name: String, bytes: JsValue) -> Promise {
    // wie die alte async-Funktion: der erste Aufruf (Öffnen bzw. Einlesen) läuft sofort
    let ext = ext_of(&name);
    let model = includes(&ext_list("model"), &ext);
    let started: R<(bool, JsValue)> = model.and_then(|m| {
        if m {
            let c = ctx();
            let args = [
                name.clone().into(),
                bytes.clone(),
                get(&c, "state"),
                get(&c, "redraw"),
                get(&c, "log"),
            ];
            hc("openStlFromBytes", &args).map(|p| (true, p))
        } else {
            parse_vector_call(&ext, &bytes).map(|p| (false, p))
        }
    });
    future_to_promise(async move {
        let r: R<()> = async {
            let (m, p) = started?;
            let v = aw(p).await?;
            if !m {
                insert_result(v, &name, true).await?;
                hc("checkpoint", &[])?;
            }
            Ok(())
        }
        .await;
        if let Err(err) = r {
            log_with(&logger(), format!("{} {name}: {}", ts(t("imp.error"))?, err_msg(&err)))?;
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Kleines Fenster: Bild gravieren oder nachzeichnen? (Fenster askw.rs, einen Takt später wie `loadRustUi().then`)
async fn choose_image_use(name: &str) -> R<JsValue> {
    let name = name.to_string();
    let p = Promise::new(&mut |resolve, _| {
        let (n, r) = (name.clone(), resolve.clone());
        let _ = future_to_promise(async move {
            let mill = hc("isMill", &[])?;
            crate::askw::imguse_open(obj(&[
                ("t", get(&host(), "t")),
                ("name", n.into()),
                ("mill", mill),
                ("resolve", r.into()),
            ]))?;
            Ok(JsValue::UNDEFINED)
        });
    });
    JsFuture::from(p).await
}

/// Bild als Gravur-Form einfügen (unten links mit 10 mm Rand, höchstens halb so breit wie das Bett) und Einstellungen öffnen
async fn insert_engrave_image(name: &str, bytes: &JsValue) -> R<()> {
    let (st, log) = (state(), logger());
    let bed = hc("bedSizeMm", &[])?;
    let w = Math::min(100.0, Math::max(20.0, jnum(&get(&bed, "w")) / 2.0 - 10.0));
    let shape = aw(hc(
        "createImageShape",
        &[name.into(), bytes.clone(), w.into(), 10.into(), 10.into()],
    )?)
    .await?;
    // Bilder in die Gravier-Ebene (Füllen) – nicht in die Schneid-Ebene mit voller Leistung
    if let Some(l) = arr(&hc("getLayers", &[])?)
        .into_iter()
        .find(|l| get(l, "mode").as_string().as_deref() == Some("fill"))
    {
        set(&shape, "laserLayerId", &get(&l, "id"))?;
    }
    let all = Array::from(&get(&st, "shapes"));
    all.push(&shape);
    set(&st, "shapes", &all)?;
    set(&st, "selectedShapeIds", &[get(&shape, "id")].iter().collect::<Array>())?;
    hc("updateDimensionInputs", &[JsValue::NULL])?;
    redraw()?;
    let mm = jnum(&get(&host(), "MM_TO_PIXEL"));
    let (sw, sh) = (fixed(jnum(&get(&shape, "w")) / mm, 1), fixed(jnum(&get(&shape, "h")) / mm, 1));
    log_with(
        &log,
        tv("img.inserted", obj(&[("name", name.into()), ("w", sw.into()), ("h", sh.into())]))?,
    )?;
    if !hc("isLaser", &[])?.is_truthy() {
        log_with(&log, t("img.notLaser")?)?;
    }
    let done = Closure::<dyn FnMut() -> Result<(), JsValue>>::new(|| {
        hc("updateDimensionInputs", &[JsValue::NULL])?;
        redraw()
    })
    .into_js_value();
    hc("openEngraveDialog", &[shape, log, done])?;
    Ok(())
}

// =====================================================================
// ERGEBNIS IN DEN ARBEITSBEREICH EINFÜGEN
// =====================================================================

/// Lange Arbeit in Häppchen: nach 30 ms kommt das Fenster kurz dran
struct Breathe(f64);
impl Breathe {
    async fn run(&mut self) -> R<()> {
        if now() - self.0 > 30.0 {
            yield_to_window().await?;
            self.0 = now();
        }
        Ok(())
    }
}

struct Closed {
    key: String,
    area: f64,
    probe: (f64, f64),
    bx: [f64; 4],
    /// Pfad (pointInPath) oder Kreis (cx, cy, r)
    path: Option<JsValue>,
    circ: (f64, f64, f64),
}
impl Closed {
    fn inside(&self, q: (f64, f64)) -> R<bool> {
        match &self.path {
            Some(pts) => Ok(hc("pointInPath", &[q.0.into(), q.1.into(), pts.clone()])?.is_truthy()),
            None => Ok(Math::hypot(q.0 - self.circ.0, q.1 - self.circ.1) < self.circ.2),
        }
    }
}

/// Formen aus dem Ergebnis einer Datei. place: aufs Bett (sonst wie in der Datei), run = Kennung dieses Imports
/// (null = ohne Herkunft). Liefert {shapes, parts, texts, bounds, inside, open} oder None
async fn build_shapes(res: &JsValue, name: &str, auto_modes: bool, place: bool, run: JsValue) -> R<Option<JsValue>> {
    // Text in Konturen umwandeln (DXF-Texte). Jeder Text bleibt als Ganzes zusammen; gleiche Texte nur einmal nachzeichnen
    let text_paths = Array::new();
    let mut traced: HashMap<String, JsValue> = HashMap::new();
    let mut br = Breathe(now());
    for (text_idx, tx) in arr(&get(res, "texts")).into_iter().enumerate() {
        br.run().await?;
        let f = get(&tx, "font");
        let font = if f.is_truthy() { f } else { "Arial".into() };
        let key = format!("{}\u{0}{}\u{0}{}", jstr(&font), jstr(&get(&tx, "height")), jstr(&get(&tx, "text")));
        let tr = match traced.get(&key).filter(|v| !v.is_undefined()) {
            Some(v) => v.clone(),
            None => {
                let o = obj(&[
                    ("text", get(&tx, "text")),
                    ("font", font.clone()),
                    ("heightMm", get(&tx, "height")),
                    ("bold", false.into()),
                    ("italic", false.into()),
                    ("align", "left".into()),
                    ("lineSpacing", 170.into()),
                    ("letterSpacing", 0.into()),
                ]);
                let v = hc("traceText", &[o]).unwrap_or(JsValue::NULL); // Schrift nicht verfügbar
                traced.insert(key, v.clone());
                v
            }
        };
        if !tr.is_truthy() {
            continue;
        }
        let rad = jnum(&get(&tx, "rotation")) * std::f64::consts::PI / 180.0;
        let (c, s) = (Math::cos(rad), Math::sin(rad));
        let (tx0, ty0) = (get(&tx, "x"), get(&tx, "y"));
        let keys = get(&tx, "keys");
        for (k, lp) in arr(&get(&tr, "loops")).into_iter().enumerate() {
            let mapped = if keys.is_null() || keys.is_undefined() {
                JsValue::UNDEFINED
            } else {
                let kk = k;
                let m = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |key: JsValue| JsValue::from(format!("{}#{kk}", jstr(&key))));
                let r = mc(&keys, "map", &[m.as_ref().clone()])?;
                drop(m);
                r
            };
            let pts: Array = arr(&lp)
                .iter()
                .map(|q| {
                    let (qx, qy) = (jnum(&get(q, "x")), jnum(&get(q, "y")));
                    obj(&[
                        ("x", (jnum(&tx0) + qx * c - qy * s).into()),
                        ("y", (jnum(&ty0) + qx * s + qy * c).into()),
                    ])
                })
                .collect();
            text_paths.push(&obj(&[
                ("textIdx", (text_idx as f64).into()),
                ("keys", mapped),
                ("layer", get(&tx, "layer")),
                ("pts", pts.into()),
                ("closed", true.into()),
            ]));
        }
    }

    let paths = hc("joinPaths", &[get(res, "paths"), 0.01.into()])?;
    let all = Object::assign(&Object::new(), &res.clone().unchecked_into());
    set(&all, "paths", &Array::from(&paths).concat(&text_paths))?;
    let b = hc("resultBounds", &[all.into()])?;
    if !b.is_truthy() {
        return Ok(None);
    }
    let bn = |k: &str| jnum(&get(&b, k));

    // Platzierung: liegt alles auf dem Bett, bleibt es, wo es ist. Sonst nach X10/Y10
    let bed = hc("bedSizeMm", &[])?;
    let (bw, bh) = (jnum(&get(&bed, "w")), jnum(&get(&bed, "h")));
    let inside = bn("minX") >= -1e-6 && bn("minY") >= -1e-6 && bn("maxX") <= bw + 1e-6 && bn("maxY") <= bh + 1e-6;
    let (dx, dy) = if inside || !place {
        (0.0, 0.0)
    } else {
        (10.0 - bn("minX"), 10.0 - bn("minY"))
    };
    let mm = jnum(&get(&host(), "MM_TO_PIXEL"));
    let pmap = |pts: &JsValue| -> Array {
        arr(pts)
            .iter()
            .map(|p| {
                obj(&[
                    ("x", ((jnum(&get(p, "x")) + dx) * mm).into()),
                    ("y", ((jnum(&get(p, "y")) + dy) * mm).into()),
                ])
            })
            .collect()
    };

    // Außen/Innen automatisch: Verschachtelungstiefe jeder geschlossenen Kontur
    let mut closed: Vec<Closed> = vec![];
    let path_list = arr(&paths);
    for (idx, p) in path_list.iter().enumerate() {
        let pts = get(p, "pts");
        if !get(p, "closed").is_truthy() || len(&pts) < 3.0 {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for q in arr(&pts) {
            let (qx, qy) = (jnum(&get(&q, "x")), jnum(&get(&q, "y")));
            x0 = Math::min(x0, qx);
            y0 = Math::min(y0, qy);
            x1 = Math::max(x1, qx);
            y1 = Math::max(y1, qy);
        }
        let first = Reflect::get(&pts, &0.into())?;
        closed.push(Closed {
            key: format!("path{idx}"),
            area: Math::abs(jnum(&hc("pathArea", &[pts.clone()])?)),
            probe: (jnum(&get(&first, "x")), jnum(&get(&first, "y"))),
            bx: [x0, y0, x1, y1],
            path: Some(pts),
            circ: (0.0, 0.0, 0.0),
        });
    }
    let circles = arr(&get(res, "circles"));
    for (idx, c) in circles.iter().enumerate() {
        let (cx, cy, r) = (jnum(&get(c, "cx")), jnum(&get(c, "cy")), jnum(&get(c, "r")));
        closed.push(Closed {
            key: format!("circle{idx}"),
            area: std::f64::consts::PI * r * r,
            probe: (cx + r, cy),
            bx: [cx - r, cy - r, cx + r, cy + r],
            path: None,
            circ: (cx, cy, r),
        });
    }
    // wie `closed.sort((a, b2) => b2.area - a.area)` (Array.prototype.sort)
    let areas: Vec<f64> = closed.iter().map(|c| c.area).collect();
    let order: Array = (0..closed.len()).map(|i| JsValue::from(i as f64)).collect();
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(move |a: JsValue, b: JsValue| {
        let (a, b) = (a.as_f64().unwrap_or(0.0) as usize, b.as_f64().unwrap_or(0.0) as usize);
        areas[b] - areas[a]
    });
    mc(&order, "sort", &[cmp.as_ref().clone()])?;
    drop(cmp);
    let mut slots: Vec<Option<Closed>> = closed.into_iter().map(Some).collect();
    let closed: Vec<Closed> = order
        .iter()
        .filter_map(|i| slots[i.as_f64().unwrap_or(0.0) as usize].take())
        .collect();
    let mut depth: HashMap<String, f64> = HashMap::new();
    for (i, cl) in closed.iter().enumerate() {
        let mut d = 0.0;
        for o in &closed[..i] {
            let [x0, y0, x1, y1] = o.bx;
            if cl.probe.0 < x0 || cl.probe.0 > x1 || cl.probe.1 < y0 || cl.probe.1 > y1 {
                continue;
            }
            if o.area > cl.area && o.inside(cl.probe)? {
                d += 1.0;
            }
        }
        depth.insert(cl.key.clone(), d);
    }
    let mode_for = |key: &str| -> &'static str {
        if !auto_modes {
            return "on-line";
        }
        let d = depth.get(key).copied().unwrap_or(0.0);
        if d % 2.0 == 0.0 {
            "outside"
        } else {
            "inside"
        }
    };

    // Herkunft: wo die Form in der Datei liegt (Bett → Datei nur verschoben), Kennung und Ebene
    let to_file: Array = [1.0, 0.0, 0.0, 1.0, -dx * mm, -dy * mm].iter().map(|x| JsValue::from(*x)).collect();
    let stamp = |s: &JsValue, o: &JsValue| -> R<()> {
        if run.is_truthy() {
            let truthy = |v: f64| v != 0.0 && !v.is_nan();
            let tf = if truthy(dx) || truthy(dy) {
                to_file.clone().into()
            } else {
                JsValue::NULL
            };
            hc(
                "stampImport",
                &[
                    s.clone(),
                    tf,
                    obj(&[("f", run.clone()), ("k", get(o, "keys")), ("l", get(o, "layer"))]),
                ],
            )?;
        }
        Ok(())
    };
    let shapes = Array::new();
    for (idx, p) in path_list.iter().enumerate() {
        br.run().await?;
        let pts = get(p, "pts");
        if len(&pts) < 2.0 {
            continue;
        }
        let cl = get(p, "closed");
        let mode = if cl.is_truthy() {
            mode_for(&format!("path{idx}"))
        } else {
            "on-line"
        };
        let s = hc(
            "createPolyline",
            &[pmap(&pts).into(), cl, mode.into(), obj(&[("source", name.into())])],
        )?;
        shapes.push(&s);
        stamp(&s, p)?;
    }
    for (idx, c) in circles.iter().enumerate() {
        br.run().await?;
        let (cx, cy, r) = (jnum(&get(c, "cx")), jnum(&get(c, "cy")), jnum(&get(c, "r")));
        let s = hc(
            "createCircle",
            &[
                ((cx + dx) * mm).into(),
                ((cy + dy) * mm).into(),
                (r * mm).into(),
                mode_for(&format!("circle{idx}")).into(),
            ],
        )?;
        set(&s, "source", &name.into())?;
        stamp(&s, c)?;
        shapes.push(&s);
    }
    // Jedes Teil (Außenkontur + Löcher) wird eine eigene Gruppe -> einzeln verschiebbar
    let parts = aw(hc("checkedPartGroups", &[shapes.clone().into(), get(&host(), "assignPartGroups")])?).await?;
    let mut groups: HashMap<u64, JsValue> = HashMap::new();
    for p in text_paths.iter() {
        br.run().await?;
        let ti = jnum(&get(&p, "textIdx"));
        let gid = match groups.get(&ti.to_bits()) {
            Some(g) => g.clone(),
            None => {
                let g = JsValue::from(format!("text-{}", jstr(&hc("newId", &[])?)));
                groups.insert(ti.to_bits(), g.clone());
                g
            }
        };
        let s = hc(
            "createPolyline",
            &[
                pmap(&get(&p, "pts")).into(),
                true.into(),
                "on-line".into(),
                obj(&[("groupId", gid), ("isText", true.into()), ("source", name.into())]),
            ],
        )?;
        shapes.push(&s);
        stamp(&s, &p)?;
    }
    let open = path_list.iter().filter(|p| !get(p, "closed").is_truthy()).count() as f64;
    Ok(Some(obj(&[
        ("shapes", shapes.into()),
        ("parts", parts),
        ("texts", (groups.len() as f64).into()),
        ("bounds", b),
        ("inside", inside.into()),
        ("open", open.into()),
    ])))
}
fn len(v: &JsValue) -> f64 {
    jnum(&get(v, "length"))
}

async fn insert_result(res: JsValue, name: &str, auto_modes: bool) -> R<()> {
    let (st, log) = (state(), logger());
    let run = if includes(&reimport_exts(), &ext_of(name))? {
        hc("newId", &[])?
    } else {
        JsValue::NULL
    };
    let warn = |log: &JsValue| -> R<()> {
        let note = ts(t("log.note"))?;
        for w in arr(&get(&res, "warnings")) {
            log_with(log, format!("{note} {}", jstr(&w)))?;
        }
        Ok(())
    };
    let Some(built) = build_shapes(&res, name, auto_modes, true, run).await? else {
        log_with(&log, tv("imp.noShapes", obj(&[("name", name.into())]))?)?;
        return warn(&log);
    };
    let shapes = get(&built, "shapes");
    let b = get(&built, "bounds");
    let bn = |k: &str| jnum(&get(&b, k));
    let inside = get(&built, "inside").is_truthy();
    let open = get(&built, "open");
    let bed = hc("bedSizeMm", &[])?;

    set(&st, "shapes", &Array::from(&get(&st, "shapes")).concat(&Array::from(&shapes)))?;
    set(
        &st,
        "selectedShapeIds",
        &arr(&shapes).iter().map(|s| get(s, "id")).collect::<Array>(),
    )?;
    hc("updateDimensionInputs", &[JsValue::NULL])?;
    redraw()?;

    let (w, h) = (fixed(bn("maxX") - bn("minX"), 1), fixed(bn("maxY") - bn("minY"), 1));
    log_with(&log, format!("[Import] {name}: {}", jstr(&get(&res, "info"))))?;
    let parts = jnum(&get(&built, "parts")) + jnum(&get(&built, "texts"));
    let mut msg = ts(tv(
        "imp.inserted",
        obj(&[
            ("parts", parts.into()),
            ("n", len(&shapes).into()),
            ("w", w.into()),
            ("h", h.into()),
        ]),
    ))?;
    if open.is_truthy() && jnum(&open) != 0.0 {
        msg.push_str(", ");
        msg.push_str(&ts(tv("imp.openLines", obj(&[("n", open)])))?);
    }
    if !inside {
        msg.push(' ');
        msg.push_str(&ts(t("imp.moved"))?);
    }
    log_with(&log, msg)?;
    let texts = len(&get(&res, "texts"));
    if texts != 0.0 && !texts.is_nan() {
        log_with(&log, tv("imp.texts", obj(&[("n", texts.into())]))?)?;
    }
    if bn("maxX") - bn("minX") > jnum(&get(&bed, "w")) || bn("maxY") - bn("minY") > jnum(&get(&bed, "h")) {
        log_with(&log, t("imp.tooLarge")?)?;
    }
    warn(&log)
}

// =====================================================================
// PROJEKT SPEICHERN / ÖFFNEN (.cncc)
// =====================================================================

/// Alles, was in eine .cncc-Datei gehört (auch für die automatische Sicherung). Reihenfolge der Felder wie bisher
fn project_data() -> R<Object> {
    let bed = hc("bedSizeMm", &[])?;
    let beds = hc("bedsForSave", &[])?;
    let all = hc("allShapes", &[])?;
    let o = Object::new();
    let s = |k: &str, v: JsValue| set(&o, k, &v);
    s("format", "cnc-craft-project".into())?;
    s("version", 1.into())?;
    s("saved", js_sys::Date::new_0().to_iso_string().into())?;
    s("bed", obj(&[("w", get(&bed, "w")), ("h", get(&bed, "h"))]))?;
    s("shapes", all.clone())?;
    s("tools", hc("toolsUsedBy", &[all.clone()])?)?;
    s("machineMode", hc("getMachineMode", &[])?)?;
    let lathe = mc(
        &beds,
        "some",
        &[
            Closure::<dyn FnMut(JsValue) -> bool>::new(|b: JsValue| get(&b, "mode").as_string().as_deref() == Some("lathe"))
                .into_js_value(),
        ],
    )?;
    if lathe.is_truthy() {
        s("lathe", hc("latheSettings", &[])?)?;
    }
    s("laserLayers", hc("layersUsedBy", &[all.clone()])?)?;
    s("plasmaCuts", hc("cutsUsedBy", &[all])?)?;
    s("beds", beds)?;
    s("activeBed", hc("activeBed", &[])?)?;
    s("nodeGraph", hc("graphForProject", &[])?)?;
    Ok(o)
}

/// `lastProjectPath || suggestedPath` (null, wenn keins)
fn path_or_suggested() -> JsValue {
    let l = LAST_PATH.with(|x| x.borrow().clone());
    if l.is_truthy() {
        return l;
    }
    SUGGESTED.with(|x| x.borrow().clone())
}

async fn save_project(save_as: bool) -> R<bool> {
    let log = logger();
    let mut p = if save_as {
        JsValue::NULL
    } else {
        LAST_PATH.with(|x| x.borrow().clone())
    };
    if !p.is_truthy() {
        let title = t("proj.saveTitle")?;
        let sg = SUGGESTED.with(|x| x.borrow().clone());
        let def = if sg.is_truthy() {
            sg
        } else {
            JsValue::from(format!("{}.cncc", ts(t("proj.defaultName"))?))
        };
        let filters: Array = [filter(
            t("imp.fProject"),
            ["cncc"].iter().map(|x| JsValue::from(*x)).collect::<Array>().into(),
        )?]
        .iter()
        .collect();
        let o = obj(&[("title", title), ("defaultPath", def), ("filters", filters.into())]);
        let sel = aw(hc("save", &[o])?).await?;
        if !sel.is_truthy() {
            return Ok(false);
        }
        // Genau den gewählten Pfad nehmen: nur der ist zum Schreiben freigegeben (keine Endung anhängen)
        p = jstr(&sel).into();
    }
    let r: R<()> = async {
        let text = JSON::stringify(&project_data()?.into())?;
        let enc = Reflect::construct(&get(&js_sys::global(), "TextEncoder").dyn_into::<Function>()?, &Array::new())?;
        let data = mc(&enc, "encode", &[text.into()])?;
        aw(hc("writeFile", &[p.clone(), data])?).await?;
        LAST_PATH.with(|x| *x.borrow_mut() = p.clone());
        SUGGESTED.with(|x| *x.borrow_mut() = JsValue::NULL);
        hc("noteRecent", &[p.clone()])?;
        hc("markClean", &[])?;
        let _ = hc("clearRecovery", &[])?;
        log_with(&log, tv("proj.saved", obj(&[("p", p.clone())]))?)?;
        Ok(())
    }
    .await;
    match r {
        Ok(()) => Ok(true),
        Err(err) => {
            log_with(&log, tv("proj.saveError", obj(&[("e", jstr(&err).into())]))?)?;
            Ok(false)
        }
    }
}

/// Vor dem Schließen/Öffnen: bei ungespeicherten Änderungen fragen. true = weitermachen
async fn guard_unsaved() -> R<bool> {
    if !hc("isDirty", &[])?.is_truthy() {
        return Ok(true);
    }
    let r = aw(hc("askUnsaved", &[])?).await?;
    match r.as_string().as_deref() {
        Some("cancel") => Ok(false),
        Some("save") => save_project(false).await,
        _ => Ok(true),
    }
}

/// Projekt laden. recovered: None = normales Öffnen, Some(path) = aus der Sicherung (path null oder Text)
fn load_project_text(text: JsValue, name: String, full_path: JsValue, recovered: Option<JsValue>) -> Fut<()> {
    Box::pin(async move {
        let log = logger();
        let data = JSON::parse(&jstr(&text)).map_err(|_| t("proj.errBroken").map(|m| js_err(&m)).unwrap_or_else(|e| e))?;
        let fmt_ok = !data.is_null() && !data.is_undefined() && get(&data, "format").as_string().as_deref() == Some("cnc-craft-project");
        if !fmt_ok || !Array::is_array(&get(&data, "shapes")) {
            return Err(js_err(&t("proj.errInvalid")?));
        }
        if !guard_unsaved().await? {
            return Ok(());
        }
        let shapes = get(&data, "shapes");
        // Werkzeuge, Ebenen, Schnitte aus dem Projekt übernehmen, falls sie hier fehlen
        for (merge, src, key) in [
            ("mergeProjectTools", "tools", "tool.importedFromProject"),
            ("mergeProjectLayers", "laserLayers", "laser.importedFromProject"),
            ("mergeProjectCuts", "plasmaCuts", "plasma.importedFromProject"),
        ] {
            let n = hc(merge, &[get(&data, src), shapes.clone()])?;
            if n.is_truthy() {
                log_with(&log, tv(key, obj(&[("n", n)]))?)?;
            }
        }
        // Maschinenart je Bett: Betten ohne (alte Dateien) nehmen die der Datei
        let mm = get(&data, "machineMode");
        let file_mode = if mc(&get(&host(), "MODES"), "includes", &[mm.clone()])?.is_truthy() {
            mm
        } else {
            hc("getMachineMode", &[])?
        };
        let lathe = get(&data, "lathe");
        if lathe.is_truthy() {
            let beds = get(&data, "beds");
            let any_lathe = file_mode.as_string().as_deref() == Some("lathe")
                || (Array::is_array(&beds) && arr(&beds).iter().any(|b| get(b, "mode").as_string().as_deref() == Some("lathe")));
            if any_lathe {
                hc("setLatheSettings", &[lathe])?;
                let ev = web_sys::Event::new("cnc-lathe-changed")?;
                mc(&js_sys::global(), "dispatchEvent", &[ev.into()])?;
            }
        }
        hc(
            "loadBeds",
            &[shapes.clone(), get(&data, "beds"), get(&data, "activeBed"), file_mode],
        )?;
        hc("loadProjectGraph", &[get(&data, "nodeGraph")])?;
        let bed = get(&data, "bed");
        if bed.is_truthy() {
            let doc = web_sys::window().and_then(|w| w.document());
            for (id, k) in [("bed-w", "w"), ("bed-h", "h")] {
                if let Some(el) = doc.as_ref().and_then(|d| d.get_element_by_id(id)) {
                    set(&el, "value", &jstr(&get(&bed, k)).into())?;
                    el.dispatch_event(&web_sys::Event::new("input")?)?;
                }
            }
        }
        let fp = if full_path.is_truthy() { full_path.clone() } else { JsValue::NULL };
        LAST_PATH.with(|x| *x.borrow_mut() = fp);
        if full_path.is_truthy() {
            hc("noteRecent", &[full_path.clone()])?;
        }
        let sg = match &recovered {
            Some(r) if r.is_truthy() => r.clone(),
            _ => JsValue::NULL,
        };
        SUGGESTED.with(|x| *x.borrow_mut() = sg);
        hc("updateDimensionInputs", &[JsValue::NULL])?;
        call(&get(&ctx(), "afterProjectLoad"), &[])?;
        redraw()?;
        if recovered.is_some() {
            hc("markDirty", &[])?; // wiederhergestellt: noch nicht gespeichert
        } else {
            hc("markClean", &[])?;
            let _ = hc("clearRecovery", &[])?;
        }
        log_with(&log, tv("proj.opened", obj(&[("name", name.into()), ("n", len(&shapes).into())]))?)?;
        Ok(())
    })
}

async fn restore_recovered(text: JsValue) -> R<JsValue> {
    let mut path = JsValue::NULL;
    if let Ok(d) = JSON::parse(&jstr(&text)) {
        let rp = get(&d, "recoveryPath");
        if rp.is_string() {
            path = rp;
        }
    }
    let r: R<()> = async {
        let name = match path.as_string() {
            Some(p) => {
                let last = p.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                if last.is_empty() {
                    ts(t("proj.recovered"))?
                } else {
                    last
                }
            }
            None => ts(t("proj.recovered"))?,
        };
        load_project_text(text.clone(), name, JsValue::UNDEFINED, Some(path.clone())).await
    }
    .await;
    if let Err(err) = r {
        log_with(&logger(), tv("proj.openError", obj(&[("e", jstr(&err).into())]))?)?;
    }
    Ok(JsValue::UNDEFINED)
}

async fn open_project_with_dialog() -> R<JsValue> {
    let title = t("proj.openTitle")?;
    let filters: Array = [filter(
        t("imp.fProject"),
        ["cncc"].iter().map(|x| JsValue::from(*x)).collect::<Array>().into(),
    )?]
    .iter()
    .collect();
    let o = obj(&[
        ("multiple", false.into()),
        ("directory", false.into()),
        ("title", title),
        ("filters", filters.into()),
    ]);
    let sel = aw(hc("open", &[o])?).await?;
    if !sel.is_truthy() {
        return Ok(JsValue::UNDEFINED);
    }
    let p = path_of(&sel);
    open_path(p, "Projekt").await
}

async fn open_path(p: JsValue, dflt: &str) -> R<JsValue> {
    let r: R<()> = async {
        let bytes = aw(hc("readFile", &[p.clone()])?).await?;
        let text = hc("decodeText", &[bytes])?;
        load_project_text(text, base_name(&p, dflt), p.clone(), None).await
    }
    .await;
    if let Err(err) = r {
        log_with(&logger(), tv("proj.openError", obj(&[("e", jstr(&err).into())]))?)?;
    }
    Ok(JsValue::UNDEFINED)
}

// =====================================================================
// AUSSEN SICHTBAR (Hülle src/importers/importManager.ts)
// =====================================================================

/// Bibliotheken und Einlese-Programme (einmal beim Laden der Hülle)
#[wasm_bindgen]
pub fn imp_host(h: JsValue) {
    HOST.with(|x| *x.borrow_mut() = h);
}
/// initImports(state, redraw, log, afterProjectLoad)
#[wasm_bindgen]
pub fn imp_init(c: JsValue) {
    CTX.with(|x| *x.borrow_mut() = c);
}
/// Dateiname des Projekts (für den Fenstertitel), leer wenn noch nie gespeichert
#[wasm_bindgen]
pub fn imp_project_name() -> String {
    let p = path_or_suggested();
    let s = if p.is_truthy() { jstr(&p) } else { String::new() };
    s.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}
#[wasm_bindgen]
pub fn imp_with_dialog() -> Promise {
    spawn(import_with_dialog())
}
#[wasm_bindgen]
pub fn imp_bytes(name: String, bytes: JsValue, full_path: JsValue) -> Promise {
    let f = import_bytes(name, bytes, full_path);
    spawn(async move {
        f.await?;
        Ok(JsValue::UNDEFINED)
    })
}
#[wasm_bindgen]
pub fn imp_reimport_with_dialog(source: String) -> Promise {
    spawn(reimport_with_dialog(source))
}
#[wasm_bindgen]
pub fn imp_reimport_bytes(source: String, name: String, bytes: JsValue) -> Promise {
    let f = reimport_bytes(source, name, bytes);
    spawn(async move {
        f.await?;
        Ok(JsValue::UNDEFINED)
    })
}
#[wasm_bindgen]
pub fn imp_project_data() -> R<JsValue> {
    project_data().map(Into::into)
}
/// Automatische Sicherung: Projekt + Pfad der Datei, zu der es gehört
#[wasm_bindgen]
pub fn imp_recovery_text() -> R<String> {
    let o = project_data()?;
    set(&o, "recoveryPath", &path_or_suggested())?;
    Ok(jstr(&JSON::stringify(&o)?.into()))
}
#[wasm_bindgen]
pub fn imp_save_project(save_as: bool) -> Promise {
    spawn(async move { save_project(save_as).await.map(JsValue::from) })
}
#[wasm_bindgen]
pub fn imp_guard_unsaved() -> Promise {
    spawn(async move { guard_unsaved().await.map(JsValue::from) })
}
#[wasm_bindgen]
pub fn imp_restore_recovered(text: JsValue) -> Promise {
    spawn(restore_recovered(text))
}
#[wasm_bindgen]
pub fn imp_open_project_with_dialog() -> Promise {
    spawn(open_project_with_dialog())
}
/// Projekt aus „Zuletzt benutzt“ (recent hat die Datei schon freigegeben)
#[wasm_bindgen]
pub fn imp_open_project_path(p: JsValue) -> Promise {
    spawn(async move { open_path(p, "Projekt").await })
}
