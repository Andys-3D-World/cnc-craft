//! UPDATE-PRÜFUNG ÜBER GITHUB RELEASES – vorher in src/update/updater.ts.
//!
//!   - Beim Start (höchstens einmal am Tag) oder per Knopf im Info-Fenster werden die Releases des Repositorys gelesen
//!     (GitHub-API, ohne Anmeldung, nur veröffentlichte – Entwürfe nicht). Beta-Versionen (Pre-Release) nur, wenn
//!     „Beta-Versionen anbieten“ an ist.
//!   - Ist eine neuere Version da, meldet ein Ereignis (UPDATE_EVENT) das Ergebnis; das Info-Fenster (abouth.rs) zeigt die
//!     Änderungen und lädt die passende Datei für dieses System herunter (Mac .dmg, Windows -setup.exe, Linux .AppImage).
//! Version und System kommen aus dem Rust-Teil der App (Befehl app_info). Die Hülle hält das Repository (UPDATE_REPO),
//! das Einstellungs-Objekt und das letzte Ergebnis: {invoke, openUrl, t, UPDATE_REPO, UPDATE_EVENT, updateSettings, setLast}
use crate::edcmd::{jnum, jstr};
use crate::fixw::{arr, get, obj};
use js_sys::{Array, Function, JsString, Object, Promise, Reflect, RegExp, JSON};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{future_to_promise, JsFuture};

type R<T> = Result<T, JsValue>;

const KEY_SET: &str = "cnc_craft_update_settings";
const KEY_LAST: &str = "cnc_craft_update_last_check";
const DAY: f64 = 20.0 * 3600.0 * 1000.0; // „einmal am Tag“ (mit etwas Luft)

thread_local! {
    static INFO: RefCell<Option<JsValue>> = const { RefCell::new(None) };
}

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
fn storage() -> R<JsValue> {
    Reflect::get(&js_sys::global(), &"localStorage".into())
}
fn ls_get(k: &str) -> R<JsValue> {
    mc(&storage()?, "getItem", &[k.into()])
}
fn ls_set(k: &str, v: &str) -> R<JsValue> {
    mc(&storage()?, "setItem", &[k.into(), v.into()])
}
fn js_trim(s: &str) -> String {
    JsString::from(s).trim().into()
}
fn re(src: &str, flags: &str) -> RegExp {
    RegExp::new(src, flags)
}
fn now() -> f64 {
    js_sys::Date::now()
}
fn type_err(m: &str) -> JsValue {
    js_sys::TypeError::new(m).into()
}

/// Repository, das tatsächlich benutzt wird (zum Ausprobieren: localStorage „cnc_craft_update_repo_test“)
fn repo(h: &JsValue) -> String {
    let test = ls_get("cnc_craft_update_repo_test").ok().filter(|v| v.is_truthy()).map(|v| jstr(&v)).unwrap_or_default();
    let own = get(h, "UPDATE_REPO");
    js_trim(&if own.is_truthy() { jstr(&own) } else { test })
}

#[wasm_bindgen]
pub fn upd_repo(h: JsValue) -> String {
    repo(&h)
}

fn load_settings(h: &JsValue) {
    let _ = (|| -> R<()> {
        let v = ls_get(KEY_SET)?;
        let text = if v.is_truthy() { jstr(&v) } else { "{}".into() };
        let parsed = JSON::parse(&text)?;
        Object::assign(&get(h, "updateSettings").dyn_into()?, &Object::from(parsed));
        Ok(())
    })(); // Standard
}

#[wasm_bindgen]
pub fn upd_save_settings(h: JsValue, s: JsValue) -> R<()> {
    let set: Object = get(&h, "updateSettings").dyn_into()?;
    Object::assign(&set, &Object::from(s));
    let _ = (|| -> R<()> {
        let text: String = JSON::stringify(&set)?.into();
        ls_set(KEY_SET, &text)?;
        Ok(())
    })();
    Ok(())
}

#[wasm_bindgen]
pub fn upd_enabled(repo: String) -> bool {
    re(r"^[\w.-]+\/[\w.-]+$", "").test(&js_trim(&repo))
}

async fn app_info(h: &JsValue) -> JsValue {
    if let Some(i) = INFO.with(|i| i.borrow().clone()).filter(|i| i.is_truthy()) {
        return i;
    }
    let got = async { aw(hc(h, "invoke", &["app_info".into()])?).await }.await;
    let i = got.unwrap_or_else(|_| obj(&[("version", "0.0.0".into()), ("os", "".into()), ("arch", "".into())]));
    INFO.with(|x| *x.borrow_mut() = Some(i.clone()));
    // wie im alten Code: der zuletzt gespeicherte Wert gilt
    INFO.with(|x| x.borrow().clone()).unwrap_or(i)
}

#[wasm_bindgen]
pub fn upd_app_info(h: JsValue) -> Promise {
    future_to_promise(async move { Ok(app_info(&h).await) })
}

// --------------------------------------------------------------------- Versionen vergleichen

struct Ver {
    nums: [f64; 3],
    pre: Vec<String>,
}
/// "v0.2.0-beta.3" → {nums, pre}
fn parse_version(s: &JsValue) -> Option<Ver> {
    let t: String = JsString::from(jstr(s)).trim().into();
    let t: String = JsString::from(t).replace_by_pattern(&re("^v", "i"), "").into();
    let m = re(r"^(\d+)(?:\.(\d+))?(?:\.(\d+))?(?:-([0-9A-Za-z.-]+))?", "").exec(&t)?;
    let part = |i: u32| -> JsValue { m.get(i).into() };
    let num = |v: JsValue| if v.is_truthy() { jnum(&v) } else { 0.0 };
    let p4 = part(4);
    let pre = if p4.is_truthy() { jstr(&p4).split('.').map(String::from).collect() } else { vec![] };
    Some(Ver { nums: [jnum(&part(1)), num(part(2)), num(part(3))], pre })
}
fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
fn compare(a: &JsValue, b: &JsValue) -> f64 {
    let (Some(x), Some(y)) = (parse_version(a), parse_version(b)) else { return 0.0 };
    for i in 0..3 {
        if x.nums[i] != y.nums[i] {
            return x.nums[i] - y.nums[i];
        }
    }
    if x.pre.is_empty() && !y.pre.is_empty() {
        return 1.0; // fertige Version ist neuer als ihre Beta
    }
    if !x.pre.is_empty() && y.pre.is_empty() {
        return -1.0;
    }
    for i in 0..x.pre.len().max(y.pre.len()) {
        let (Some(p), Some(q)) = (x.pre.get(i), y.pre.get(i)) else {
            return if x.pre.get(i).is_none() { -1.0 } else { 1.0 };
        };
        let (pn, qn) = (is_digits(p), is_digits(q));
        let (pv, qv) = (jnum(&p.as_str().into()), jnum(&q.as_str().into()));
        if pn && qn && pv != qv {
            return pv - qv;
        }
        if pn != qn {
            return if pn { -1.0 } else { 1.0 };
        }
        if p != q {
            return if p < q { -1.0 } else { 1.0 };
        }
    }
    0.0
}

/// >0: a ist neuer als b
#[wasm_bindgen]
pub fn upd_compare(a: JsValue, b: JsValue) -> f64 {
    compare(&a, &b)
}

/// Passende Datei für dieses System
fn pick_asset(assets: &JsValue, os: &str, arch: &str) -> R<JsValue> {
    // `assets.filter` läuft erst im Zweig des Systems: unbekanntes System = null, auch ohne Liste
    if matches!(os, "macos" | "windows" | "linux") && !Array::is_array(assets) {
        return Err(type_err("assets.filter is not a function"));
    }
    let all = arr(assets);
    let has = |r: &str| -> Vec<JsValue> {
        let x = re(r, "i");
        all.iter().filter(|a| x.test(&jstr(&get(a, "name")))).cloned().collect()
    };
    let find = |list: &[JsValue], r: &str| -> Option<JsValue> {
        let x = re(r, "i");
        list.iter().find(|a| x.test(&jstr(&get(a, "name")))).cloned()
    };
    let aarch = arch == "aarch64";
    let out = match os {
        "macos" => {
            let dmg = has(r"\.dmg$");
            let own = if aarch { "aarch64|arm64" } else { "x64|x86_64|intel" };
            find(&dmg, own).or_else(|| find(&dmg, "universal"))
        }
        "windows" => {
            let win = if aarch { "arm64" } else { "x64|x86_64|amd64" };
            let (exe, msi) = (has(r"-setup\.exe$"), has(r"\.msi$"));
            find(&exe, win).or_else(|| find(&msi, win)).or_else(|| exe.first().cloned()).or_else(|| msi.first().cloned())
        }
        "linux" => {
            let lx = if aarch { "aarch64|arm64" } else { "amd64|x86_64" };
            let (app, deb) = (has(r"\.AppImage$"), has(r"\.deb$"));
            find(&app, lx).or_else(|| find(&deb, lx)).or_else(|| app.first().cloned()).or_else(|| deb.first().cloned())
        }
        _ => None,
    };
    // `x || null`: eine gefundene Datei ist immer ein Objekt
    Ok(out.filter(|v| v.is_truthy()).unwrap_or(JsValue::NULL))
}

#[wasm_bindgen]
pub fn upd_pick_asset(assets: JsValue, os: String, arch: String) -> R<JsValue> {
    pick_asset(&assets, &os, &arch)
}

fn custom(name: &str, detail: &JsValue) -> R<()> {
    // new CustomEvent(name, { detail })
    let ctor: Function = Reflect::get(&js_sys::global(), &"CustomEvent".into())?.dyn_into()?;
    let e = Reflect::construct(&ctor, &Array::of2(&name.into(), &obj(&[("detail", detail.clone())])))?;
    mc(&js_sys::global(), "dispatchEvent", &[e])?;
    Ok(())
}

/// Releases lesen und das neueste passende heraussuchen
async fn check(h: &JsValue, repo: &str) -> R<JsValue> {
    let me = app_info(h).await;
    let url = format!("https://api.github.com/repos/{}/releases?per_page=20", js_trim(repo));
    let init = obj(&[("headers", obj(&[("Accept", "application/vnd.github+json".into())]))]);
    let fetch: Function = Reflect::get(&js_sys::global(), &"fetch".into())?.dyn_into()?;
    let res = aw(fetch.call2(&js_sys::global(), &url.into(), &init)?).await?;
    let status = jnum(&get(&res, "status"));
    if status == 404.0 {
        return Err(js_sys::Error::new("repo-not-found").into());
    }
    if status == 403.0 || status == 429.0 {
        return Err(js_sys::Error::new("rate-limit").into());
    }
    if !get(&res, "ok").is_truthy() {
        return Err(js_sys::Error::new(&format!("http-{}", jstr(&get(&res, "status")))).into());
    }
    let list = aw(mc(&res, "json", &[])?).await?;
    let set = get(h, "updateSettings");
    let betas = get(&set, "betas").is_truthy();
    let mut usable = Vec::new();
    for r in arr(&list) {
        if r.is_null() || r.is_undefined() {
            return Err(type_err("Cannot read properties of null (reading 'draft')"));
        }
        if !get(&r, "draft").is_truthy() && (betas || !get(&r, "prerelease").is_truthy()) && parse_version(&get(&r, "tag_name")).is_some() {
            usable.push(r);
        }
    }
    // Array.prototype.sort wie bisher (gleiche Reihenfolge auch bei gleich alten Versionen)
    let usable: Array = usable.into_iter().collect();
    let cmp = Closure::<dyn FnMut(JsValue, JsValue) -> f64>::new(|a: JsValue, b: JsValue| compare(&get(&b, "tag_name"), &get(&a, "tag_name")));
    mc(&usable, "sort", &[cmp.as_ref().clone()])?;
    let latest = if usable.length() > 0 && usable.get(0).is_truthy() { usable.get(0) } else { JsValue::NULL };
    let version = get(&me, "version");
    let newer = latest.is_truthy() && compare(&get(&latest, "tag_name"), &version) > 0.0;
    let asset = if latest.is_truthy() {
        let a = get(&latest, "assets");
        let a = if a.is_truthy() { a } else { Array::new().into() };
        pick_asset(&a, &jstr(&get(&me, "os")), &jstr(&get(&me, "arch")))?
    } else {
        JsValue::NULL
    };
    let result = obj(&[("current", version), ("latest", latest), ("newer", newer.into()), ("asset", asset)]);
    hc(h, "setLast", &[result.clone()])?;
    let _ = ls_set(KEY_LAST, &jstr(&now().into()));
    custom(&jstr(&get(h, "UPDATE_EVENT")), &result)?;
    Ok(result)
}

#[wasm_bindgen]
pub fn upd_check(h: JsValue, repo: String) -> Promise {
    future_to_promise(async move { check(&h, &repo).await })
}

#[wasm_bindgen]
pub fn upd_error_text(h: JsValue, e: JsValue) -> R<JsValue> {
    let m = if e.is_instance_of::<js_sys::Error>() { jstr(&get(&e, "message")) } else { jstr(&e) };
    let key = match m.as_str() {
        "repo-not-found" => "upd.err.repo",
        "rate-limit" => "upd.err.rate",
        _ => "upd.err.net",
    };
    hc(&h, "t", &[key.into()])
}

/// latest.json im Release = Update direkt aus der App möglich (signiert, update.rs)
#[wasm_bindgen]
pub fn upd_manifest_asset(r: JsValue) -> R<JsValue> {
    if r.is_null() || r.is_undefined() {
        return Err(type_err("Cannot read properties of null (reading 'latest')"));
    }
    let latest = get(&r, "latest");
    if latest.is_null() || latest.is_undefined() {
        return Ok(JsValue::NULL);
    }
    let assets = get(&latest, "assets");
    if assets.is_null() || assets.is_undefined() {
        return Ok(JsValue::NULL);
    }
    let found = mc(&assets, "find", &[Closure::<dyn FnMut(JsValue) -> bool>::new(|a: JsValue| get(&a, "name").as_string().as_deref() == Some("latest.json")).into_js_value()])?;
    Ok(if found.is_truthy() { found } else { JsValue::NULL })
}

/// Download im Browser starten (oder Release-Seite, wenn keine passende Datei dabei ist)
#[wasm_bindgen]
pub fn upd_open_download(h: JsValue, r: JsValue) -> Promise {
    future_to_promise(async move {
        let a = get(&r, "asset");
        let url = if a.is_truthy() {
            get(&a, "browser_download_url")
        } else {
            let l = get(&r, "latest");
            if l.is_null() || l.is_undefined() { JsValue::UNDEFINED } else { get(&l, "html_url") }
        };
        if !url.is_truthy() {
            return Ok(JsValue::UNDEFINED);
        }
        let opened = async { aw(hc(&h, "openUrl", std::slice::from_ref(&url))?).await }.await;
        if opened.is_err() {
            mc(&js_sys::global(), "open", &[url, "_blank".into()])?;
        }
        Ok(JsValue::UNDEFINED)
    })
}

/// Beim Start: einmal am Tag still prüfen
#[wasm_bindgen]
pub fn upd_init(h: JsValue, log: JsValue) -> R<()> {
    load_settings(&h);
    let set = get(&h, "updateSettings");
    if !upd_enabled(repo(&h)) || !get(&set, "auto").is_truthy() {
        return Ok(());
    }
    let last = ls_get(KEY_LAST).map(|v| jnum(&if v.is_truthy() { v } else { 0.into() })).unwrap_or(0.0);
    if now() - last < DAY {
        return Ok(());
    }
    let f = Closure::once_into_js(move || {
        wasm_bindgen_futures::spawn_local(async move {
            let Ok(r) = check(&h, &repo(&h)).await else { return }; // offline o. Ä. – beim Start nicht stören
            let latest = get(&r, "latest");
            if get(&r, "newer").is_truthy() && latest.is_truthy() && get(&latest, "tag_name") != get(&get(&h, "updateSettings"), "skip") {
                if let Ok(msg) = hc(&h, "t", &["upd.log.found".into(), obj(&[("v", get(&latest, "tag_name"))])]) {
                    if let Some(l) = log.dyn_ref::<Function>() {
                        let _ = l.call1(&JsValue::NULL, &msg);
                    }
                }
            }
        });
    });
    let st: Function = Reflect::get(&js_sys::global(), &"setTimeout".into())?.dyn_into()?;
    st.call2(&js_sys::global(), &f, &4000.into())?;
    Ok(())
}
