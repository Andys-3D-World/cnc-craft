//! WERKSTATT-SYNC (Bibliotheken zwischen Büro und Werkstatt gleich halten) – vorher in src/libSync.ts.
//!
//! Beide Rechner wählen denselben Ordner (NAS/Netzlaufwerk, Dropbox, USB-Stick). Darin legt der Rust-Teil der App
//! (src-tauri/src/libsync.rs) „cnc-craft-sync/tools.json“, „laser.json“ und „plasma.json“ an. Abgleich je Eintrag: der
//! neuere gewinnt, Gelöschtes bleibt gelöscht (Grabsteine, syncStamp.ts). Kein Netzwerk-Suchen, kein offener Port.
//! Ablauf: je Bibliothek lokaler Stand an libsync_sync -> gemischter Stand zurück; ändert sich hier etwas (oder erster
//! Abgleich): erst eine Sicherung (libsync_backup, Format wie die Bibliotheks-Sicherung); dann übernehmen (sanitize in
//! den Bibliotheken). Automatisch (wenn an): beim Wechsel ins Fenster, kurz nach Änderungen und jede Minute.
//! Hülle (einmal bei sync_init): {invoke, open, t, deviceId, getMeta, saveMeta, getTools, applySyncedTools, TOOLS_CHANGED,
//! getLayers, applySyncedLayers, LAYERS_CHANGED, getCuts, applySyncedCuts, PLASMA_CHANGED, buildLibFile, ALL_KINDS,
//! SYNC_CHANGED}
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj};
use js_sys::{Array, Function, JsString, Math, Object, Promise, Reflect, Set, JSON};
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

const KEY: &str = "cnc_craft_sync";
const FORMAT: &str = "cnc-craft-sync";
const KINDS: [&str; 3] = ["tools", "laser", "plasma"];
const INTERVAL_MS: i32 = 60_000;
const AFTER_CHANGE_MS: i32 = 8_000;

thread_local! {
    static HOST: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    static LOG: RefCell<JsValue> = const { RefCell::new(JsValue::UNDEFINED) };
    static CFG: RefCell<JsValue> = RefCell::new(obj(&[("enabled", false.into()), ("folder", "".into()), ("name", "".into())]));
    static RUNNING: RefCell<Option<Promise>> = const { RefCell::new(None) };
    static APPLYING: Cell<bool> = const { Cell::new(false) };
    static CHANGE_TIMER: Cell<Option<JsValue>> = const { Cell::new(None) };
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn host() -> JsValue {
    HOST.with(|h| h.borrow().clone())
}
fn cfg() -> JsValue {
    CFG.with(|c| c.borrow().clone())
}
fn hc(k: &str, args: &[JsValue]) -> R<JsValue> {
    let f: Function = get(&host(), k)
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
fn gcall(name: &str, args: &[JsValue]) -> R<JsValue> {
    mc(&js_sys::global(), name, args)
}
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn t(k: &str, vars: Option<JsValue>) -> R<JsValue> {
    let mut a = vec![JsValue::from(k)];
    if let Some(v) = vars {
        a.push(v);
    }
    hc("t", &a)
}
fn log(s: &JsValue) -> R<()> {
    let l = LOG.with(|l| l.borrow().clone());
    let f: Function = l.dyn_into().map_err(|_| JsValue::from(js_sys::TypeError::new("log is not a function")))?;
    f.call1(&JsValue::NULL, s)?;
    Ok(())
}
fn type_err(m: &str) -> JsValue {
    js_sys::TypeError::new(m).into()
}
/// Fehlertext wie V8 bei `v.k(...)`, wenn v kein Feld ist: null/undefined lesen bzw. „… is not a function“
fn call_err(v: &JsValue, expr: &str, k: &str) -> JsValue {
    if v.is_null() || v.is_undefined() {
        type_err(&format!("Cannot read properties of {} (reading '{k}')", if v.is_null() { "null" } else { "undefined" }))
    } else {
        type_err(&format!("{expr}.{k} is not a function"))
    }
}
/// `v.k` lesen wie JS: bei null/undefined Fehler
fn read(v: &JsValue, k: &str) -> R<JsValue> {
    if v.is_null() || v.is_undefined() {
        return Err(call_err(v, "", k));
    }
    Ok(get(v, k))
}
/// `x.slice(0, 40)` in UTF-16-Zeichen wie JS
fn slice40(s: &str) -> String {
    JsString::from(s).slice(0, 40).into()
}
fn dispatch_changed() -> R<()> {
    let ctor: Function = Reflect::get(&js_sys::global(), &"CustomEvent".into())?.dyn_into()?;
    let e = Reflect::construct(&ctor, &Array::of1(&get(&host(), "SYNC_CHANGED")))?;
    gcall("dispatchEvent", &[e])?;
    Ok(())
}

fn load() {
    let _ = (|| -> R<()> {
        let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
        let v = mc(&ls, "getItem", &[KEY.into()])?;
        let c = JSON::parse(&if v.is_truthy() { jstr(&v) } else { "{}".into() })?;
        if c.is_null() || c.is_undefined() {
            return Err(type_err("Cannot read properties of null"));
        }
        let folder = get(&c, "folder");
        let name = get(&c, "name");
        let n = obj(&[
            ("enabled", get(&c, "enabled").is_truthy().into()),
            ("folder", if folder.is_string() { folder } else { "".into() }),
            ("name", if name.is_string() { slice40(&jstr(&name)).into() } else { "".into() }),
        ]);
        CFG.with(|x| *x.borrow_mut() = n);
        Ok(())
    })(); // Standardwerte
}

fn save() -> R<()> {
    let _ = (|| -> R<()> {
        let ls = Reflect::get(&js_sys::global(), &"localStorage".into())?;
        let text: String = JSON::stringify(&cfg())?.into();
        mc(&ls, "setItem", &[KEY.into(), text.into()])?;
        Ok(())
    })(); // gesperrt
    dispatch_changed()
}

fn set_config(c: &JsValue) -> R<()> {
    let cf = cfg();
    let set = |k: &str, v: JsValue| Reflect::set(&cf, &k.into(), &v).map(|_| ());
    let e = get(c, "enabled");
    if !e.is_undefined() {
        set("enabled", e.is_truthy().into())?;
    }
    // Pfad genau so behalten, wie der Dialog ihn geliefert hat
    let f = get(c, "folder");
    if !f.is_undefined() {
        set("folder", jstr(&f).into())?;
    }
    let n = get(c, "name");
    if !n.is_undefined() {
        set("name", slice40(&String::from(JsString::from(jstr(&n)).trim())).into())?;
    }
    save()
}

fn current(kind: &str) -> R<JsValue> {
    hc(match kind {
        "tools" => "getTools",
        "laser" => "getLayers",
        _ => "getCuts",
    }, &[])
}

/// Lokaler Stand im Sync-Format: lebende Einträge, Grabsteine, Reihenfolge
fn local_doc(kind: &str) -> R<String> {
    let dev = hc("deviceId", &[])?;
    let m = read(&hc("getMeta", &[])?, kind)?;
    // Einträge ohne Gerät stammen von hier (alte Bibliothek)
    let cur = current(kind)?;
    if !Array::is_array(&cur) {
        return Err(call_err(&cur, "current(kind)", "map"));
    }
    let alive: Array = Array::new();
    for x in arr(&cur) {
        let c = Object::assign(&Object::new(), &Object::from(x.clone()));
        let d = get(&x, "device");
        Reflect::set(&c, &"device".into(), if d.is_truthy() { &d } else { &dev })?;
        alive.push(&c);
    }
    let ids = Set::new(&JsValue::UNDEFINED);
    let order_ids = Array::new();
    for x in alive.iter() {
        ids.add(&get(&x, "id"));
        order_ids.push(&get(&x, "id"));
    }
    let tomb_src = read(&m, "tombstones")?;
    if !Array::is_array(&tomb_src) {
        return Err(call_err(&tomb_src, "m.tombstones", "filter"));
    }
    let entries = alive.clone();
    for x in arr(&tomb_src) {
        if !ids.has(&get(&x, "id")) {
            entries.push(&x);
        }
    }
    let order = get(&m, "order");
    let doc = obj(&[
        ("format", FORMAT.into()),
        ("entries", entries.into()),
        ("order", obj(&[("ids", order_ids.into()), ("updated", get(&order, "updated")), ("device", get(&order, "device"))])),
    ]);
    Ok(JSON::stringify(&doc)?.into())
}

/// Math.max(0, Math.round(+v) || 0)
fn whole(v: &JsValue) -> f64 {
    let r = Math::round(jnum(v));
    Math::max(0.0, if r == 0.0 || r.is_nan() { 0.0 } else { r })
}

fn apply(kind: &str, r: &JsValue) -> R<bool> {
    let entries = read(r, "entries")?;
    if !Array::is_array(&entries) {
        return Err(call_err(&entries, "r.entries", "filter"));
    }
    let list = arr(&entries);
    let alive: Array = list.iter().filter(|e| e.is_truthy() && !get(e, "deleted").is_truthy()).cloned().collect();
    let ro = get(r, "order");
    let ids = get(&ro, "ids");
    let order: Array = if Array::is_array(&ids) { arr(&ids).iter().map(|x| JsValue::from(jstr(x))).collect() } else { Array::new() };
    let fun = match kind {
        "tools" => "applySyncedTools",
        "laser" => "applySyncedLayers",
        _ => "applySyncedCuts",
    };
    if !hc(fun, &[alive.into(), order.into()])?.is_truthy() {
        return Ok(false);
    }
    let m = read(&hc("getMeta", &[])?, kind)?;
    let tombs: Array = list
        .iter()
        .filter(|e| e.is_truthy() && get(e, "deleted").is_truthy() && get(e, "id").is_string())
        .map(|e| {
            let d = get(e, "device");
            obj(&[
                ("id", jstr(&get(e, "id")).into()),
                ("deleted", true.into()),
                ("updated", whole(&get(e, "updated")).into()),
                ("device", jstr(&if d.is_truthy() { d } else { "".into() }).into()),
            ])
        })
        .collect();
    Reflect::set(&m, &"tombstones".into(), &tombs)?;
    let od = get(&ro, "device");
    let new_order = obj(&[("updated", whole(&get(&ro, "updated")).into()), ("device", jstr(&if od.is_truthy() { od } else { "".into() }).into())]);
    Reflect::set(&m, &"order".into(), &new_order)?;
    Ok(true)
}

fn err_text(e: &JsValue) -> R<String> {
    let s = jstr(e);
    let k = format!("sync.err.{s}");
    Ok(if jstr(&t(&k, None)?) != k { jstr(&t(&k, None)?) } else { s })
}
fn set_last_error(s: String) {
    LAST_ERROR.with(|l| *l.borrow_mut() = s);
}

/// Fehler merken und melden
fn fail(key: &str, e: &JsValue) -> R<()> {
    let le = err_text(e)?;
    set_last_error(le.clone());
    log(&t(key, Some(obj(&[("e", le.into())])))?)
}

/// added + updated + removed + copies (JS-Addition)
fn summary_n(r: &JsValue) -> R<f64> {
    let s = read(r, "summary")?;
    if s.is_null() || s.is_undefined() {
        return Err(call_err(&s, "", "added"));
    }
    Ok(jnum(&get(&s, "added")) + jnum(&get(&s, "updated")) + jnum(&get(&s, "removed")) + jnum(&get(&s, "copies")))
}

fn sync_args(kind: &str) -> R<JsValue> {
    let c = cfg();
    let local = local_doc(kind)?;
    Ok(obj(&[
        ("folder", get(&c, "folder")),
        ("kind", kind.into()),
        ("local", local.into()),
        ("device", hc("deviceId", &[])?),
        ("deviceName", get(&c, "name")),
        ("now", js_sys::Date::now().into()),
    ]))
}

/// Ein Abgleich: der Teil bis zum ersten Warten läuft sofort (wie die alte async-Funktion)
fn do_sync(manual: bool) -> Promise {
    if !get(&cfg(), "folder").is_truthy() {
        let r = if manual { t("sync.needFolder", None).and_then(|m| log(&m)) } else { Ok(()) };
        return match r {
            Ok(()) => Promise::resolve(&JsValue::from(false)),
            Err(e) => Promise::reject(&e),
        };
    }
    let meta = match hc("getMeta", &[]) {
        Ok(m) => m,
        Err(e) => return Promise::reject(&e),
    };
    let first = get(&meta, "lastSync") == JsValue::from(0);
    // Fehler schon beim ersten Aufruf: wie try/catch vor dem ersten Warten sofort melden
    let started = match sync_args(KINDS[0]).and_then(|a| hc("invoke", &["libsync_sync".into(), a])) {
        Ok(p) => Ok(p),
        Err(e) => {
            return match fail("sync.log.fail", &e) {
                Ok(()) => Promise::resolve(&JsValue::from(false)),
                Err(e) => Promise::reject(&e),
            }
        }
    };
    future_to_promise(async move {
        let mut results: Vec<(&str, JsValue)> = Vec::new();
        let fetched = async {
            let mut next = started;
            for (i, kind) in KINDS.iter().enumerate() {
                let r = aw(next?).await?;
                results.push((kind, r));
                if i + 1 < KINDS.len() {
                    next = sync_args(KINDS[i + 1]).and_then(|a| hc("invoke", &["libsync_sync".into(), a]));
                } else {
                    next = Ok(JsValue::UNDEFINED);
                }
            }
            Ok::<(), JsValue>(())
        }
        .await;
        if let Err(e) = fetched {
            fail("sync.log.fail", &e)?;
            return Ok(false.into());
        }
        let mut changes = 0;
        for (_, r) in &results {
            if summary_n(r)? > 0.0 {
                changes += 1;
            }
        }
        // vor jeder Änderung hier (und vor dem allerersten Abgleich) den alten Stand sichern
        if changes > 0 || first {
            let backed = async {
                let f = hc("buildLibFile", &[get(&host(), "ALL_KINDS"), "CNC Craft (sync)".into()])?;
                let data: String = JSON::stringify_with_replacer_and_space(&f, &JsValue::NULL, &2.into())?.into();
                let p = aw(hc("invoke", &["libsync_backup".into(), obj(&[("data", data.into())])])?).await?;
                if changes > 0 {
                    log(&t("sync.log.backup", Some(obj(&[("p", p)])))?)?;
                }
                Ok::<(), JsValue>(())
            }
            .await;
            if let Err(e) = backed {
                fail("sync.log.backupFail", &e)?;
                return Ok(false.into());
            }
        }
        APPLYING.with(|a| a.set(true));
        let applied = (|| -> R<()> {
            for (kind, r) in &results {
                let s = get(r, "summary");
                let part = format!("lib.io.part.{kind}");
                if get(&s, "broken").is_truthy() {
                    log(&t("sync.log.broken", Some(obj(&[("lib", t(&part, None)?)])))?)?;
                }
                let n = summary_n(r)?;
                if !apply(kind, r)? {
                    continue;
                }
                if n == 0.0 || n.is_nan() {
                    continue;
                }
                let mut what = Vec::new();
                for (k, key) in [("updated", "sync.n.updated"), ("added", "sync.n.added"), ("removed", "sync.n.removed"), ("copies", "sync.n.copies")] {
                    let v = get(&s, k);
                    if v.is_truthy() {
                        let x = jstr(&t(key, Some(obj(&[("n", v)])))?);
                        if !x.is_empty() {
                            what.push(x);
                        }
                    }
                }
                let lib = t(&part, None)?;
                let from = get(r, "from");
                let from = if from.is_truthy() { t("sync.from", Some(obj(&[("name", from)])))? } else { "".into() };
                log(&t("sync.log.changes", Some(obj(&[("lib", lib), ("what", what.join(", ").into()), ("from", from)])))?)?;
            }
            Ok(())
        })();
        APPLYING.with(|a| a.set(false));
        applied?;
        if changes == 0 && manual {
            log(&t("sync.log.upToDate", None)?)?;
        }
        Reflect::set(&meta, &"lastSync".into(), &js_sys::Date::now().into())?;
        hc("saveMeta", &[])?;
        set_last_error(String::new());
        Ok(true.into())
    })
}

fn sync_now(manual: bool) -> Promise {
    if let Some(p) = RUNNING.with(|r| r.borrow().clone()) {
        return p;
    }
    let inner = do_sync(manual);
    let p = future_to_promise(async move {
        let r = JsFuture::from(inner).await;
        RUNNING.with(|x| *x.borrow_mut() = None);
        dispatch_changed()?;
        r
    });
    RUNNING.with(|x| *x.borrow_mut() = Some(p.clone()));
    let _ = dispatch_changed();
    p
}

fn auto() {
    let c = cfg();
    if get(&c, "enabled").is_truthy() && get(&c, "folder").is_truthy() {
        let p = sync_now(false);
        // `void syncNow(false)`
        let _ = p;
    }
}

/// Nach einer Änderung hier kurz warten (mehrere Änderungen zusammen), dann abgleichen
fn on_local_change() {
    let c = cfg();
    if APPLYING.with(|a| a.get()) || !get(&c, "enabled").is_truthy() || !get(&c, "folder").is_truthy() {
        return;
    }
    if let Some(id) = CHANGE_TIMER.with(|t| t.take()) {
        let _ = gcall("clearTimeout", &[id]);
    }
    let f = Closure::once_into_js(|| {
        CHANGE_TIMER.with(|t| t.set(None));
        auto();
    });
    if let Ok(id) = gcall("setTimeout", &[f, AFTER_CHANGE_MS.into()]) {
        CHANGE_TIMER.with(|t| t.set(Some(id)));
    }
}

// ------------------------------------------------------------------ Einstiege

#[wasm_bindgen]
pub fn sync_init(h: JsValue, log_fn: JsValue) -> R<()> {
    HOST.with(|x| *x.borrow_mut() = h.clone());
    LOG.with(|l| *l.borrow_mut() = log_fn);
    load();
    let change = Closure::<dyn FnMut()>::new(on_local_change).into_js_value();
    for ev in ["TOOLS_CHANGED", "LAYERS_CHANGED", "PLASMA_CHANGED"] {
        gcall("addEventListener", &[get(&h, ev), change.clone()])?;
    }
    let focus = Closure::<dyn FnMut()>::new(|| {
        // nicht bei jedem kurzen Fensterwechsel: höchstens alle 10 s
        let last = hc("getMeta", &[]).map(|m| jnum(&get(&m, "lastSync"))).unwrap_or(f64::NAN);
        if js_sys::Date::now() - last > 10_000.0 {
            auto();
        }
    });
    gcall("addEventListener", &["focus".into(), focus.into_js_value()])?;
    let tick = Closure::<dyn FnMut()>::new(auto).into_js_value();
    gcall("setInterval", &[tick.clone(), INTERVAL_MS.into()])?;
    gcall("setTimeout", &[tick, 3000.into()])?; // kurz nach dem Start
    Ok(())
}
#[wasm_bindgen]
pub fn sync_config() -> JsValue {
    cfg()
}
#[wasm_bindgen]
pub fn sync_set_config(c: JsValue) -> R<()> {
    set_config(&c)
}
#[wasm_bindgen]
pub fn sync_last_error() -> String {
    LAST_ERROR.with(|l| l.borrow().clone())
}
#[wasm_bindgen]
pub fn sync_busy() -> bool {
    RUNNING.with(|r| r.borrow().is_some())
}
#[wasm_bindgen]
pub fn sync_now_js(manual: bool) -> Promise {
    sync_now(manual)
}
/// Ordner über den Dialog wählen (true = gewählt)
#[wasm_bindgen]
pub fn sync_choose_folder() -> Promise {
    future_to_promise(async move {
        let p = aw(hc("open", &[obj(&[("directory", true.into()), ("multiple", false.into()), ("title", t("sync.chooseTitle", None)?)])])?).await?;
        if !p.is_truthy() || Array::is_array(&p) {
            return Ok(false.into());
        }
        set_config(&obj(&[("folder", jstr(&p).into())]))?;
        Ok(true.into())
    })
}
