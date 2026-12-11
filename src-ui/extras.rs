//! WATCHED FOLDER AND PHONE VIEW (tab "Machine"): the two sections in the window. The work is done on the other side –
//! folder: src-tauri/src/watchdir.rs, phone: src-tauri/src/remote.rs. A click on a file loads it, nothing is started.
//! File names, addresses and errors only come in as text (textContent), never as HTML.
//! host: t, keysWithPrefix, invoke, listen, loadGcodeFromText, log
use crate::edcmd::{aw, doc, go, jnum, jstr};
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::{Array, Object, Reflect};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

const POLL_MS: i32 = 4000;
const SHOW: usize = 10;

thread_local! {
    /// newest file seen so far (ms); None = first look, nothing counts as new
    static NEWEST: RefCell<Option<f64>> = const { RefCell::new(None) };
    /// files that came in since the program start and were not loaded yet
    static FRESH: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// what the list shows now – only a change rebuilds it
    static SHOWN: RefCell<String> = const { RefCell::new(String::new()) };
    static HAS_DIR: RefCell<bool> = const { RefCell::new(false) };
}

fn by_id(id: &str) -> JsValue {
    mc(&doc(), "getElementById", &[id.into()]).unwrap_or(JsValue::NULL)
}
fn show(id: &str, on: bool) -> R<()> {
    let e = by_id(id);
    if e.is_truthy() {
        set(&pget(&e, "style")?, "display", if on { "" } else { "none" });
    }
    Ok(())
}
fn text(id: &str, s: &str) {
    let e = by_id(id);
    if e.is_truthy() {
        set(&e, "textContent", s);
    }
}
fn lg(g: &G, s: JsValue) -> R<()> {
    g.c("log", &[s]).map(|_| ())
}
fn on(target: &JsValue, ev: &str, f: impl Fn() + 'static) -> R<()> {
    if target.is_truthy() {
        let cb = Closure::<dyn Fn()>::new(f).into_js_value();
        mc(target, "addEventListener", &[ev.into(), cb])?;
    }
    Ok(())
}
async fn call(g: &G, cmd: &str, args: JsValue) -> R<JsValue> {
    aw(g.c("invoke", &[cmd.into(), args])?).await
}

// ---------------------------------------------------------------- watched folder

fn watch_show(g: &G, s: &JsValue) -> R<()> {
    let dir = pget(s, "dir")?;
    let has = dir.is_string();
    HAS_DIR.with(|h| *h.borrow_mut() = has);
    show("watch-clear", has)?;
    let err = pget(s, "error")?;
    text("watch-dir", &if !has {
        String::new()
    } else if err.is_string() {
        jstr(&g.tw("watch.err", &[("dir", dir.clone()), ("e", err)])?)
    } else {
        jstr(&dir)
    });
    let files = items(&pget(s, "files")?)?;
    let newest = files.iter().map(|f| pget(&f, "changed").map(|v| jnum(&v)).unwrap_or(0.0)).fold(0.0, f64::max);
    if let Some(old) = NEWEST.with(|n| *n.borrow()) {
        // oldest first, so the newest ends up as the last message
        for f in files.iter().collect::<Vec<_>>().iter().rev() {
            if jnum(&pget(f, "changed")?) > old {
                let name = jstr(&pget(f, "name")?);
                FRESH.with(|v| {
                    let mut v = v.borrow_mut();
                    v.retain(|x| *x != name);
                    v.push(name.clone());
                });
                lg(g, g.tw("watch.new", &[("name", name.into())])?)?;
            }
        }
    }
    NEWEST.with(|n| *n.borrow_mut() = has.then_some(newest));
    watch_list(g, has, &files)
}

fn watch_list(g: &G, has: bool, files: &Array) -> R<()> {
    let bx = by_id("watch-list");
    if !bx.is_truthy() {
        return Ok(());
    }
    let key = format!("{has} {} {:?} {}", stringify(files)?, FRESH.with(|f| f.borrow().clone()), jstr(&g.t("watch.empty")?));
    if SHOWN.with(|s| *s.borrow() == key) {
        return Ok(());
    }
    SHOWN.with(|s| *s.borrow_mut() = key);
    mc(&bx, "replaceChildren", &[])?;
    if has && files.length() == 0 {
        let e = mc(&doc(), "createElement", &["div".into()])?;
        set(&e, "className", "dlg-hint");
        set(&e, "textContent", g.t("watch.empty")?);
        mc(&bx, "appendChild", &[e])?;
    }
    for f in files.iter().take(SHOW) {
        let name = jstr(&pget(&f, "name")?);
        let fresh = FRESH.with(|v| v.borrow().contains(&name));
        let b = mc(&doc(), "createElement", &["button".into()])?;
        set(&b, "className", if fresh { "btn-secondary watch-file m-attention" } else { "btn-secondary watch-file" });
        let when = js_sys::Date::new(&pget(&f, "changed")?);
        set(&b, "title", format!("{}\n{}", jstr(&g.t("watch.loadTip")?), jstr(&mc(&when, "toLocaleString", &[])?)));
        set(&b, "textContent", name.clone());
        let g2 = g.clone();
        on(&b, "click", move || {
            let _ = go(watch_load(g2.clone(), name.clone()));
        })?;
        mc(&bx, "appendChild", &[b])?;
    }
    Ok(())
}

async fn watch_load(g: G, name: String) -> R<()> {
    match call(&g, "watch_read", obj(&[("name", name.as_str().into())])).await {
        Ok(content) => {
            if g.c("loadGcodeFromText", &[content, name.as_str().into(), g.v("log"), true.into()])?.is_truthy() {
                FRESH.with(|f| f.borrow_mut().retain(|x| *x != name));
                watch_look(g, "watch_state").await;
            }
            Ok(())
        }
        Err(e) => lg(&g, g.tw("watch.readErr", &[("name", name.into()), ("e", jstr(&e).into())])?),
    }
}

async fn watch_look(g: G, cmd: &str) {
    // without the program around it (browser preview) there is no folder
    if let Ok(s) = call(&g, cmd, JsValue::UNDEFINED).await {
        let _ = watch_show(&g, &s);
    }
}

fn watch_init(g: &G) -> R<()> {
    for (id, cmd) in [("watch-choose", "watch_choose"), ("watch-clear", "watch_clear")] {
        let g2 = g.clone();
        on(&by_id(id), "click", move || {
            // another folder: its files are not "new"
            NEWEST.with(|n| *n.borrow_mut() = None);
            FRESH.with(|f| f.borrow_mut().clear());
            spawn_local(watch_look(g2.clone(), cmd));
        })?;
    }
    spawn_local(watch_look(g.clone(), "watch_state"));
    let g2 = g.clone();
    let tick = Closure::<dyn Fn()>::new(move || {
        let hidden = pget(&doc(), "hidden").is_ok_and(|v| v.is_truthy());
        if HAS_DIR.with(|h| *h.borrow()) && !hidden {
            spawn_local(watch_look(g2.clone(), "watch_state"));
        }
    })
    .into_js_value();
    let w: JsValue = web_sys::window().ok_or("no window")?.into();
    mc(&w, "setInterval", &[tick, POLL_MS.into()])?;
    Ok(())
}

// ---------------------------------------------------------------- phone view

/// Texts of the page on the phone: rem.page.* without the beginning
fn page_texts(g: &G) -> R<JsValue> {
    let o: JsValue = Object::new().into();
    for k in items(&g.c("keysWithPrefix", &["rem.page.".into()])?)?.iter() {
        let name = jstr(&k);
        Reflect::set(&o, &name.trim_start_matches("rem.page.").into(), &g.t(&name)?)?;
    }
    Ok(o)
}

fn rem_show(info: &JsValue) -> R<()> {
    let is_on = info.is_truthy();
    let cb = by_id("rem-on");
    if cb.is_truthy() {
        set(&cb, "checked", is_on);
    }
    show("rem-box", is_on)?;
    let qr = by_id("rem-qr");
    if qr.is_truthy() {
        mc(&qr, "replaceChildren", &[])?;
    }
    if !is_on {
        text("rem-url", "");
        text("rem-code", "");
        return Ok(());
    }
    text("rem-url", &jstr(&pget(info, "url")?));
    text("rem-code", &jstr(&pget(info, "code")?));
    let size = jnum(&pget(info, "qr_size")?);
    if qr.is_truthy() && size > 0.0 {
        let make = |tag: &str| mc(&doc(), "createElementNS", &["http://www.w3.org/2000/svg".into(), tag.into()]);
        let svg = make("svg")?;
        // four squares of white around it, or a camera does not find the code
        mc(&svg, "setAttribute", &["viewBox".into(), format!("-4 -4 {0} {0}", size + 8.0).into()])?;
        let p = make("path")?;
        mc(&p, "setAttribute", &["d".into(), pget(info, "qr")?])?;
        mc(&svg, "appendChild", &[p])?;
        mc(&qr, "appendChild", &[svg])?;
    }
    Ok(())
}

async fn rem_on(g: G) -> R<()> {
    let args = obj(&[("texts", page_texts(&g)?)]);
    match call(&g, "remote_start", args).await {
        Ok(i) => rem_show(&i),
        Err(e) => {
            rem_show(&JsValue::NULL)?;
            let k = format!("rem.err.{}", jstr(&e));
            let tx = jstr(&g.t(&k)?);
            lg(&g, if tx == k { jstr(&e).into() } else { tx.into() })
        }
    }
}

fn rem_init(g: &G) -> R<()> {
    let cb = by_id("rem-on");
    let (g2, c2) = (g.clone(), cb.clone());
    on(&cb, "change", move || {
        let g = g2.clone();
        if pget(&c2, "checked").is_ok_and(|v| v.is_truthy()) {
            let _ = go(rem_on(g));
        } else {
            let _ = go(async move {
                let _ = call(&g, "remote_stop", JsValue::UNDEFINED).await;
                rem_show(&JsValue::NULL)
            });
        }
    })?;
    // still on from before (window reloaded), or texts in another language: the same call gives the page the new texts
    let again = move |g: G| {
        let _ = go(async move {
            match call(&g, "remote_info", JsValue::UNDEFINED).await {
                Ok(i) if i.is_truthy() => rem_on(g).await,
                _ => Ok(()),
            }
        });
    };
    again(g.clone());
    let w: JsValue = web_sys::window().ok_or("no window")?.into();
    let g2 = g.clone();
    on(&w, "cnc-language-changed", move || again(g2.clone()))?;

    for (ev, key, stop) in [("remote-stop", "rem.log.stop", true), ("remote-pause", "rem.log.pause", false)] {
        let g2 = g.clone();
        let cb = Closure::<dyn Fn(JsValue)>::new(move |_| {
            if stop {
                // the machine was already told to stop (lib.rs, remote_act); the button ends what runs in the window
                let b = by_id("btn-job-stop");
                if b.is_truthy() {
                    let _ = mc(&b, "click", &[]);
                }
            }
            let _ = g2.t(key).and_then(|s| lg(&g2, s));
        })
        .into_js_value();
        let g3 = g.clone();
        spawn_local(async move {
            if let Ok(p) = g3.c("listen", &[ev.into(), cb]) {
                let _ = aw(p).await;
            }
        });
    }
    Ok(())
}

#[wasm_bindgen]
pub fn extras_init(host: JsValue) -> Result<(), JsValue> {
    crate::calcfld::init(); // Rechnen in Zahlenfeldern
    let g = G(host);
    watch_init(&g)?;
    rem_init(&g)
}
