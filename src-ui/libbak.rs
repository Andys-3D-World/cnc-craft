//! SICHERUNG DER BIBLIOTHEKEN (Export / Import) – vorher in src/libraryBackup.ts.
//!
//! Fräswerkzeuge, Laser-Ebenen, Plasma-Schnitte und Drehmeißel liegen nur im Programm-Speicher. Nach einer
//! Neuinstallation, auf einem zweiten Rechner oder zum Weitergeben lassen sie sich als Datei sichern und wieder einlesen.
//! Dateiformat (JSON): { "format": "cnc-craft-library", "version": 1, "app", "created", "tools": {tools, settings, active,
//! profiles}, "laser": {layers, …}, "plasma": {cuts, …}, "lathe": {tools} } – ein oder alle Teile. Fräswerkzeuge auch aus
//! Fusion-360-Bibliotheken (.tools / .json). Beim Einlesen prüfen die Bibliotheken selbst jeden Wert (sanitize).
//! Einlesen: Hinzufügen (fehlende kommen dazu) oder Ersetzen (Liste, Einstellungen, Standard ersetzt) – Fenster askw.rs.
//! Hülle: {save, open, writeFile, readTextFile, readFile, t, exportToolLibrary, importToolLibrary, getTools, toolSettings,
//! isFusionLibrary, unzipJson, fusionTools, exportLaserLibrary, importLaserLibrary, getLayers, exportPlasmaLibrary,
//! importPlasmaLibrary, getCuts, exportLatheLibrary, importLatheLibrary, latheTools (Abruf), appInfo, exportMillProfiles,
//! importMillProfiles}
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj};
use js_sys::{Array, Function, Object, Promise, Reflect, RegExp, JSON};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

const LIB_FORMAT: &str = "cnc-craft-library";
const ALL_KINDS: [&str; 4] = ["tools", "laser", "plasma", "lathe"];

fn hc(h: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(h, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(&JsValue::NULL, &args.iter().collect::<Array>())
}
fn mc(o: &JsValue, k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(o, k)
        .dyn_into()
        .map_err(|_| JsValue::from(js_sys::TypeError::new(&format!("{k} is not a function"))))?;
    f.apply(o, &args.iter().collect::<Array>())
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn setp(o: &JsValue, k: &str, v: JsValue) -> R<()> {
    Reflect::set(o, &k.into(), &v)?;
    Ok(())
}
fn t(h: &JsValue, k: &str, vars: Option<JsValue>) -> R<JsValue> {
    let mut a = vec![JsValue::from(k)];
    if let Some(v) = vars {
        a.push(v);
    }
    hc(h, "t", &a)
}
fn invalid() -> JsValue {
    js_sys::Error::new("lib-invalid").into()
}
fn kinds_of(v: &JsValue) -> Vec<JsValue> {
    arr(v)
}
fn includes(kinds: &[JsValue], k: &str) -> bool {
    kinds.iter().any(|x| x.as_string().as_deref() == Some(k))
}
/// `Array.isArray(f.part?.list) ? length : 0`
fn count(f: &JsValue, part: &str, list: &str) -> f64 {
    let p = get(f, part);
    if p.is_null() || p.is_undefined() {
        return 0.0;
    }
    let l = get(&p, list);
    if Array::is_array(&l) {
        Array::from(&l).length() as f64
    } else {
        0.0
    }
}

/// Anzahl Einträge je Teil (für Meldungen)
fn lib_counts(f: &JsValue) -> JsValue {
    obj(&[
        ("tools", count(f, "tools", "tools").into()),
        ("laser", count(f, "laser", "layers").into()),
        ("plasma", count(f, "plasma", "cuts").into()),
        ("lathe", count(f, "lathe", "tools").into()),
    ])
}

/// "12 Werkzeuge, 3 Laser-Ebenen"
fn counts_text(h: &JsValue, c: &JsValue, kinds: &[JsValue]) -> R<String> {
    let mut parts = Vec::new();
    for k in kinds {
        let v = get(c, &jstr(k));
        let v = if v.is_truthy() { v } else { 0.into() };
        if jnum(&v) > 0.0 {
            parts.push(jstr(&t(h, &format!("lib.io.n.{}", jstr(k)), Some(obj(&[("n", v)])))?));
        }
    }
    Ok(parts.join(", "))
}
fn all_kinds() -> Vec<JsValue> {
    ALL_KINDS.iter().map(|k| JsValue::from(*k)).collect()
}

/// Sicherung der gewünschten Teile zusammenstellen
fn build_lib_file(h: &JsValue, kinds: &[JsValue], app_name: &JsValue) -> R<JsValue> {
    let created = js_sys::Date::new_0().to_iso_string();
    let f = obj(&[("format", LIB_FORMAT.into()), ("version", 1.into()), ("app", app_name.clone()), ("created", created.into())]);
    if includes(kinds, "tools") {
        let tools = Object::assign(&Object::new(), &Object::from(hc(h, "exportToolLibrary", &[])?));
        setp(&tools, "profiles", hc(h, "exportMillProfiles", &[])?)?;
        setp(&f, "tools", tools.into())?;
    }
    if includes(kinds, "laser") {
        setp(&f, "laser", hc(h, "exportLaserLibrary", &[])?)?;
    }
    if includes(kinds, "plasma") {
        setp(&f, "plasma", hc(h, "exportPlasmaLibrary", &[])?)?;
    }
    if includes(kinds, "lathe") {
        setp(&f, "lathe", hc(h, "exportLatheLibrary", &[])?)?;
    }
    Ok(f)
}

/// typeof x === "object" && x (auch Listen)
fn is_obj(x: &JsValue) -> bool {
    x.is_object()
}

/// Datei-Inhalt lesen. Nimmt auch eine nackte Liste und errät die Art an den Feldern. Wirft Error("lib-invalid")
async fn parse_lib_file(h: &JsValue, text: &JsValue) -> R<JsValue> {
    let data = (|| -> R<JsValue> {
        // `text.replace(/^\uFEFF/, "")` – kein Text: Fehler wie im alten Code
        let Some(raw) = text.as_string() else { return Err(js_sys::TypeError::new("text.replace is not a function").into()) };
        let clean: String = js_sys::JsString::from(raw).replace_by_pattern(&RegExp::new("^\u{FEFF}", ""), "").into();
        JSON::parse(&clean)
    })()
    .map_err(|_| invalid())?;
    let f = obj(&[("format", LIB_FORMAT.into()), ("version", 1.into())]);
    let has = |o: &JsValue, k: &str| Reflect::has(o, &k.into()).unwrap_or(false);
    if Array::is_array(&data) {
        let first = Array::from(&data).iter().find(|x| x.is_truthy() && is_obj(x)).unwrap_or_else(|| Object::new().into());
        // `"kerf" in first` – first ist immer ein Objekt
        if has(&first, "kerf") || has(&first, "pierceDelay") {
            setp(&f, "plasma", obj(&[("cuts", data.clone())]))?;
        } else if has(&first, "power") || has(&first, "interval") {
            setp(&f, "laser", obj(&[("layers", data.clone())]))?;
        } else if has(&first, "kappa") && has(&first, "vcPct") {
            setp(&f, "lathe", obj(&[("tools", data.clone())]))?;
        } else if has(&first, "diameter") || has(&first, "feedrate") {
            setp(&f, "tools", obj(&[("tools", data.clone())]))?;
        }
    } else if hc(h, "isFusionLibrary", std::slice::from_ref(&data))?.is_truthy() {
        let material = get(&get(h, "toolSettings"), "material");
        let r = aw(hc(h, "fusionTools", &[data.clone(), material])?).await?; // in der App liest Rust die Liste (fusiontools.rs)
        setp(&f, "app", "Fusion 360".into())?;
        setp(&f, "tools", obj(&[("tools", get(&r, "tools"))]))?;
        setp(&f, "fusionSkipped", get(&r, "skipped"))?;
    } else if data.is_truthy() && is_obj(&data) {
        let format = get(&data, "format");
        if format.is_truthy() && format.as_string().as_deref() != Some(LIB_FORMAT) {
            return Err(invalid());
        }
        let s = |k: &str| {
            let v = get(&data, k);
            if v.is_string() { v } else { JsValue::UNDEFINED }
        };
        setp(&f, "app", s("app"))?;
        setp(&f, "created", s("created"))?;
        for (part, list) in [("tools", "tools"), ("laser", "layers"), ("plasma", "cuts"), ("lathe", "tools")] {
            let p = get(&data, part);
            if p.is_truthy() && Array::is_array(&get(&p, list)) {
                setp(&f, part, p)?;
            }
        }
    }
    let c = lib_counts(&f);
    if ALL_KINDS.iter().all(|k| jnum(&get(&c, k)) == 0.0) {
        return Err(invalid());
    }
    // IDs als Text, sonst verwirft sanitize die Einträge
    let fix_ids = |list: &JsValue, prefix: &str| -> R<()> {
        for (i, x) in arr(list).iter().enumerate() {
            if x.is_truthy() && is_obj(x) && !get(x, "id").is_string() {
                let id = get(x, "id");
                let v = if id.is_null() || id.is_undefined() { format!("{prefix}{}", i + 1) } else { jstr(&id) };
                setp(x, "id", v.into())?;
            }
        }
        Ok(())
    };
    for (part, list, prefix) in [("tools", "tools", "t"), ("laser", "layers", "L"), ("plasma", "cuts", "P")] {
        let p = get(&f, part);
        if p.is_truthy() {
            fix_ids(&get(&p, list), prefix)?;
        }
    }
    Ok(f)
}

/// Teile aus der Datei übernehmen. Gibt je Teil die Anzahl übernommener Einträge zurück
fn apply_lib_file(h: &JsValue, f: &JsValue, kinds: &[JsValue], replace: &JsValue) -> R<JsValue> {
    let r = Object::new();
    let tools = get(f, "tools");
    if includes(kinds, "tools") && tools.is_truthy() {
        setp(&r, "tools", hc(h, "importToolLibrary", &[tools.clone(), replace.clone()])?)?;
        // ältere Dateien haben keine Liste: dann bleibt alles, wie es ist
        hc(h, "importMillProfiles", &[get(&tools, "profiles"), replace.clone()])?;
    }
    for (part, fun) in [("laser", "importLaserLibrary"), ("plasma", "importPlasmaLibrary"), ("lathe", "importLatheLibrary")] {
        let p = get(f, part);
        if includes(kinds, part) && p.is_truthy() {
            setp(&r, part, hc(h, fun, &[p, replace.clone()])?)?;
        }
    }
    Ok(r.into())
}

fn today() -> String {
    let d = js_sys::Date::new_0();
    format!("{}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date())
}
fn log_to(log: &JsValue, s: &JsValue) -> R<()> {
    let f: Function = log.clone().dyn_into().map_err(|_| JsValue::from(js_sys::TypeError::new("log is not a function")))?;
    f.call1(&JsValue::NULL, s)?;
    Ok(())
}
fn alert(s: &JsValue) -> R<()> {
    mc(&js_sys::global(), "alert", std::slice::from_ref(s))?;
    Ok(())
}

/// Bibliothek(en) als Datei speichern
async fn export_library(h: JsValue, kinds: Vec<JsValue>, log: JsValue) -> R<()> {
    let run = async {
        let single = if kinds.len() == 1 { Some(jstr(&kinds[0])) } else { None };
        let part = match &single {
            Some(s) if !s.is_empty() => t(&h, &format!("lib.io.file.{s}"), None)?,
            _ => t(&h, "lib.io.file.all", None)?,
        };
        let name = format!("cnc-craft-{}-{}.json", jstr(&part), today());
        let title = match &single {
            Some(s) if !s.is_empty() => t(&h, &format!("lib.io.exportTitle.{s}"), None)?,
            _ => t(&h, "lib.io.backupTitle", None)?,
        };
        let filter = obj(&[("name", t(&h, "lib.io.filter", None)?), ("extensions", Array::of1(&"json".into()).into())]);
        let opts = obj(&[("title", title), ("defaultPath", name.into()), ("filters", Array::of1(&filter).into())]);
        let p = aw(hc(&h, "save", &[opts])?).await?;
        if !p.is_truthy() {
            return Ok(());
        }
        let mut app_name = JsValue::from("CNC Craft");
        if let Ok(info) = async { aw(hc(&h, "appInfo", &[])?).await }.await {
            if !info.is_null() && !info.is_undefined() {
                app_name = format!("CNC Craft {}", jstr(&get(&info, "version"))).into();
            }
        }
        let f = build_lib_file(&h, &kinds, &app_name)?;
        let text = format!("{}\n", jstr(&JSON::stringify_with_replacer_and_space(&f, &JsValue::NULL, &2.into())?.into()));
        let enc_ctor: Function = Reflect::get(&js_sys::global(), &"TextEncoder".into())?.dyn_into()?;
        let enc = Reflect::construct(&enc_ctor, &Array::new())?;
        let bytes = mc(&enc, "encode", &[text.into()])?;
        let path = jstr(&p);
        aw(hc(&h, "writeFile", &[path.as_str().into(), bytes])?).await?;
        let what = counts_text(&h, &lib_counts(&f), &kinds)?;
        log_to(&log, &t(&h, "lib.io.saved", Some(obj(&[("what", what.into()), ("p", path.into())])))?)?;
        Ok::<(), JsValue>(())
    };
    if let Err(e) = run.await {
        let msg = format!("{} {}", jstr(&t(&h, "log.error", None)?), jstr(&e));
        log_to(&log, &msg.into())?;
    }
    Ok(())
}

/// Kleines Fenster: Hinzufügen / Ersetzen / Abbrechen. true = ersetzen, false = hinzufügen, null = Abbruch
async fn ask_import_mode(h: &JsValue, f: &JsValue, kinds: &[JsValue]) -> R<JsValue> {
    let len = |v: JsValue| get(&v, "length");
    let now = obj(&[
        ("tools", len(hc(h, "getTools", &[])?)),
        ("laser", len(hc(h, "getLayers", &[])?)),
        ("plasma", len(hc(h, "getCuts", &[])?)),
        ("lathe", len(hc(h, "latheTools", &[])?)),
    ]);
    let (h2, f2, k2) = (h.clone(), f.clone(), kinds.to_vec());
    let p = Promise::new(&mut |resolve, _reject| {
        let (h, f, kinds) = (h2.clone(), f2.clone(), k2.clone());
        let now = now.clone();
        // wie `loadRustUi().then(...)`: die Texte entstehen erst im nächsten Schritt
        wasm_bindgen_futures::spawn_local(async move {
            let open = || -> R<()> {
                let in_file = t(&h, "lib.io.inFile", Some(obj(&[("what", counts_text(&h, &lib_counts(&f), &kinds)?.into())])))?;
                let replace_desc = t(&h, "lib.io.replaceDesc", Some(obj(&[("what", counts_text(&h, &now, &kinds)?.into())])))?;
                crate::askw::lib_ask_open(obj(&[
                    ("t", get(&h, "t")),
                    ("inFile", in_file),
                    ("replaceDesc", replace_desc),
                    ("app", get(&f, "app")),
                    ("created", get(&f, "created")),
                    ("resolve", resolve.clone().into()),
                ]))
            };
            if let Err(e) = open() {
                // wie ein Fehler in `.then(...)`: gemeldet, die Frage bleibt offen
                let c = get(&js_sys::global(), "console");
                let _ = mc(&c, "error", &[e]);
            }
        });
    });
    aw(p.into()).await
}

/// Datei wählen und einlesen. kinds = welche Teile hier übernommen werden dürfen
async fn import_library(h: JsValue, kinds: Vec<JsValue>, log: JsValue) -> R<()> {
    let read = async {
        let title = if kinds.len() == 1 {
            t(&h, &format!("lib.io.importTitle.{}", jstr(&kinds[0])), None)?
        } else {
            t(&h, "lib.io.restoreTitle", None)?
        };
        let filters = if includes(&kinds, "tools") {
            obj(&[("name", t(&h, "lib.io.filterFusion", None)?), ("extensions", ["json", "tools"].iter().map(|s| JsValue::from(*s)).collect::<Array>().into())])
        } else {
            obj(&[("name", t(&h, "lib.io.filter", None)?), ("extensions", Array::of1(&"json".into()).into())])
        };
        let opts = obj(&[("multiple", false.into()), ("directory", false.into()), ("title", title), ("filters", Array::of1(&filters).into())]);
        let p = aw(hc(&h, "open", &[opts])?).await?;
        if !p.is_truthy() {
            return Ok(None);
        }
        let path = jstr(&if p.is_object() { get(&p, "path") } else { p });
        // Fusion 360 „.tools“ = ZIP mit tools.json
        let text = if RegExp::new(r"\.tools$", "i").test(&path) {
            let bytes = aw(hc(&h, "readFile", &[path.as_str().into()])?).await?;
            aw(hc(&h, "unzipJson", &[bytes])?).await?
        } else {
            aw(hc(&h, "readTextFile", &[path.as_str().into()])?).await?
        };
        let f = parse_lib_file(&h, &text).await?;
        let skipped = get(&f, "fusionSkipped");
        if skipped.is_truthy() {
            log_to(&log, &t(&h, "lib.io.fusionSkipped", Some(obj(&[("n", skipped)])))?)?;
        }
        Ok::<Option<JsValue>, JsValue>(Some(f))
    };
    let f = match read.await {
        Ok(Some(f)) => f,
        Ok(None) => return Ok(()),
        Err(e) => {
            let m = if e.is_instance_of::<js_sys::Error>() { jstr(&get(&e, "message")) } else { jstr(&e) };
            let text: JsValue = if m == "lib-invalid" { t(&h, "lib.io.invalid", None)? } else { format!("{} {m}", jstr(&t(&h, "log.error", None)?)).into() };
            log_to(&log, &text)?;
            alert(&text)?;
            return Ok(());
        }
    };
    let in_file = lib_counts(&f);
    let usable: Vec<JsValue> = kinds.iter().filter(|k| jnum(&get(&in_file, &jstr(k))) > 0.0).cloned().collect();
    if usable.is_empty() {
        let what = t(&h, &format!("lib.io.part.{}", kinds.first().map(jstr).unwrap_or_else(|| "undefined".into())), None)?;
        let has = counts_text(&h, &in_file, &all_kinds())?;
        let msg = t(&h, "lib.io.nothing", Some(obj(&[("what", what), ("has", has.into())])))?;
        log_to(&log, &msg)?;
        alert(&msg)?;
        return Ok(());
    }
    let replace = ask_import_mode(&h, &f, &usable).await?;
    if replace.is_null() {
        return Ok(());
    }
    let r = apply_lib_file(&h, &f, &usable, &replace)?;
    let done = counts_text(&h, &r, &usable)?;
    let msg = if !done.is_empty() {
        t(&h, if replace.is_truthy() { "lib.io.replaced" } else { "lib.io.added" }, Some(obj(&[("what", done.into())])))?
    } else {
        t(&h, "lib.io.allKnown", None)?
    };
    log_to(&log, &msg)
}

// ------------------------------------------------------------------ Einstiege

#[wasm_bindgen]
pub fn lib_counts_of(f: JsValue) -> JsValue {
    lib_counts(&f)
}
#[wasm_bindgen]
pub fn lib_build_file(h: JsValue, kinds: JsValue, app_name: JsValue) -> R<JsValue> {
    build_lib_file(&h, &kinds_of(&kinds), &app_name)
}
#[wasm_bindgen]
pub fn lib_parse_file(h: JsValue, text: JsValue) -> Promise {
    future_to_promise(async move { parse_lib_file(&h, &text).await })
}
#[wasm_bindgen]
pub fn lib_apply_file(h: JsValue, f: JsValue, kinds: JsValue, replace: JsValue) -> R<JsValue> {
    apply_lib_file(&h, &f, &kinds_of(&kinds), &replace)
}
#[wasm_bindgen]
pub fn lib_counts_text(h: JsValue, c: JsValue, kinds: JsValue) -> R<String> {
    let k = if kinds.is_undefined() { all_kinds() } else { kinds_of(&kinds) };
    counts_text(&h, &c, &k)
}
#[wasm_bindgen]
pub fn lib_export(h: JsValue, kinds: JsValue, log: JsValue) -> Promise {
    future_to_promise(async move {
        export_library(h, kinds_of(&kinds), log).await?;
        Ok(JsValue::UNDEFINED)
    })
}
#[wasm_bindgen]
pub fn lib_import(h: JsValue, kinds: JsValue, log: JsValue) -> Promise {
    future_to_promise(async move {
        import_library(h, kinds_of(&kinds), log).await?;
        Ok(JsValue::UNDEFINED)
    })
}
