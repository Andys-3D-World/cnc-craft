//! INFO & UPDATES: ABLAUF IN RUST – vorher src/ui/aboutDialog.ts (Knopf ⓘ oben rechts).
//!
//! Version, System, Update-Prüfung über GitHub Releases (update/updater.ts reicht die Hülle als `host` herein),
//! Lizenzen, Download, „Überspringen“ und das Update direkt aus der App (update.rs). Während ein Auftrag läuft, wird
//! nicht installiert. Das Fenster selbst zeichnet about.rs; gibt es ein Update, zeigt der Knopf „⬆ v…“ oben darauf.
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1};
use js_sys::{Date, Math, Object, Promise};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// `await v` (auch für einfache Werte)
async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn doc() -> web_sys::Document {
    web_sys::window().unwrap().document().unwrap()
}
fn log(f: &JsValue, m: JsValue) -> R<()> {
    fcall(f, &JsValue::NULL, &[m], "log").map(|_| ())
}
/// `(n / 1048576).toFixed(1).replace(".", ",") + " MB"`
fn mb(n: f64) -> R<String> {
    Ok(format!(
        "{} MB",
        jstr(&mc(&(n / 1048576.0).into(), "toFixed", &[1.into()])?).replacen('.', ",", 1)
    ))
}
fn os_name(os: &JsValue, arch: &JsValue) -> String {
    let o = jstr(os);
    let name = match o.as_str() {
        "macos" => "macOS".to_string(),
        "windows" => "Windows".to_string(),
        "linux" => "Linux".to_string(),
        _ if os.is_truthy() => o,
        _ => "?".to_string(),
    };
    if !arch.is_truthy() {
        return name;
    }
    let a = jstr(arch);
    format!("{name} ({})", if a == "aarch64" { "ARM / Apple Silicon" } else { a.as_str() })
}

fn show_pill(g: &G, r: &JsValue) -> R<()> {
    let Some(pill) = doc().get_element_by_id("update-pill") else { return Ok(()) };
    let latest = if r.is_truthy() { get(r, "latest") } else { JsValue::UNDEFINED };
    let tag = get(&latest, "tag_name");
    let show = r.is_truthy() && get(r, "newer").is_truthy() && latest.is_truthy() && tag != get(&g.v("updateSettings"), "skip");
    let style: JsValue = get(&pill, "style");
    set(&style, "display", if show { "" } else { "none" });
    if show {
        pill.set_text_content(Some(&format!("⬆ {}", jstr(&tag))));
        pill.set_attribute("data-tip", &jstr(&g.tw("upd.pillTip", &[("v", tag)])?))?;
    }
    Ok(())
}

/// Ein offenes Fenster: Rückmeldung an about.rs, gezeigte neue Version
struct Ab {
    g: Rc<G>,
    log: JsValue,
    cb: RefCell<JsValue>,
    cur: RefCell<JsValue>,
}
impl Ab {
    fn tell(&self, m: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(&m)?.into()], "cb").map(|_| ())
    }
    fn status(&self, text: JsValue) -> R<()> {
        self.tell(obj(&[("status", text)]))
    }
    fn card(&self, c: JsValue) -> R<()> {
        self.tell(obj(&[("card", c)]))
    }
    fn check_off(&self, off: bool) -> R<()> {
        self.tell(obj(&[("checkOff", off.into())]))
    }
    fn prog(&self, show: bool, text: JsValue) -> R<()> {
        self.tell(obj(&[("prog", obj(&[("show", show.into()), ("text", text)]))]))
    }
    fn inst_off(&self, off: bool) -> R<()> {
        self.tell(obj(&[("instOff", off.into())]))
    }
    fn after(&self, show: bool, text: JsValue) -> R<()> {
        self.tell(obj(&[("after", obj(&[("show", show.into()), ("text", text)]))]))
    }
    fn lic(&self, show: bool, text: JsValue, top: bool) -> R<()> {
        self.tell(obj(&[("lic", obj(&[("show", show.into()), ("text", text)]))]))?;
        if top {
            let f = Closure::once_into_js(|| {
                if let Some(l) = doc().get_element_by_id("about-lic") {
                    l.set_scroll_top(0);
                }
            });
            web_sys::window().unwrap().set_timeout_with_callback(f.unchecked_ref())?;
        }
        Ok(())
    }
    fn remove(&self) {
        crate::about::close_about();
    }

    fn show(&self, r: &JsValue) -> R<()> {
        let g = &self.g;
        *self.cur.borrow_mut() = JsValue::NULL;
        let latest = pget(r, "latest")?;
        if !latest.is_truthy() {
            self.status(g.t("upd.noReleases")?)?;
            return self.card(JsValue::NULL);
        }
        if !get(r, "newer").is_truthy() {
            self.status(g.tw("upd.upToDate", &[("v", get(r, "current"))])?)?;
            return self.card(JsValue::NULL);
        }
        *self.cur.borrow_mut() = r.clone();
        let tag = get(&latest, "tag_name");
        self.status(g.tw("upd.available", &[("v", tag.clone()), ("cur", get(r, "current"))])?)?;
        let name = get(&latest, "name");
        let pub_at = get(&latest, "published_at");
        let date: JsValue = if pub_at.is_truthy() {
            mc(&Date::new(&pub_at).into(), "toLocaleDateString", &[])?
        } else {
            "".into()
        };
        let body = get(&latest, "body");
        let body: JsValue = if body.is_truthy() {
            mc(&body, "slice", &[0.into(), 4000.into()])?
        } else {
            "".into()
        };
        let manifest = g.c("manifestAsset", &[r.clone()])?.is_truthy();
        let asset = get(r, "asset");
        let a: JsValue = if asset.is_truthy() {
            obj(&[("name", pget(&asset, "name")?), ("size", mb(jnum(&pget(&asset, "size")?))?.into())])
        } else {
            JsValue::NULL
        };
        let after = g.t(&format!("upd.after.{}", if asset.is_truthy() { "dl" } else { "page" }))?;
        self.card(obj(&[
            ("title", if name.is_truthy() { name } else { tag }),
            ("beta", get(&latest, "prerelease").is_truthy().into()),
            ("date", date),
            ("body", body),
            ("manifest", manifest.into()),
            ("asset", a),
            ("after", after),
        ]))
    }
}

/// Updates suchen und zeigen
fn run(ab: Rc<Ab>) -> JsValue {
    go(async move {
        let g = ab.g.clone();
        ab.check_off(true)?;
        ab.status(g.t("upd.checking")?)?;
        ab.card(JsValue::NULL)?;
        *ab.cur.borrow_mut() = JsValue::NULL;
        let res: R<()> = async {
            let r = aw(g.c("checkForUpdate", &[])?).await?;
            // „Überspringen“ gilt nur für die automatische Prüfung – von Hand gesucht wird alles gezeigt
            ab.show(&r)
        }
        .await;
        let res = match res {
            Ok(()) => Ok(()),
            Err(e) => g.c("errorText", &[e]).and_then(|m| ab.status(m)),
        };
        ab.check_off(false)?;
        res
    })
}

/// Update direkt aus der App: laden, Unterschrift prüfen, installieren, neu starten (update.rs)
fn install(ab: Rc<Ab>) -> JsValue {
    go(async move {
        let g = ab.g.clone();
        let r = ab.cur.borrow().clone();
        let manifest = if r.is_truthy() { g.c("manifestAsset", &[r.clone()])? } else { r.clone() };
        if !r.is_truthy() || !manifest.is_truthy() {
            return Ok(());
        }
        if g.c("jobActive", &[])?.is_truthy() {
            return ab.prog(true, g.t("upd.jobRunning")?);
        }
        ab.inst_off(true)?;
        ab.prog(true, g.t("upd.installing")?)?;
        let on_prog = {
            let ab = ab.clone();
            fr1(move |e| {
                let p = pget(&e, "payload")?;
                let (done, total) = (get(&p, "done"), get(&p, "total"));
                let tail = if total.is_truthy() {
                    format!("{} %", jstr(&Math::round(jnum(&done) / jnum(&total) * 100.0).into()))
                } else {
                    mb(jnum(&done))?
                };
                ab.prog(true, format!("{} {tail}", jstr(&ab.g.t("upd.installing")?)).into())?;
                Ok(JsValue::UNDEFINED)
            })
        };
        let off = aw(g.c("listen", &["update-progress".into(), on_prog])?).await?;
        let res: R<()> = async {
            let res = aw(g.c(
                "invoke",
                &["update_install".into(), obj(&[("manifest", pget(&manifest, "browser_download_url")?)])],
            )?)
            .await?;
            let v = pget(&res, "version")?;
            if !v.is_truthy() {
                return ab.prog(true, g.tw("upd.upToDate", &[("v", get(&r, "current"))])?);
            }
            log(&ab.log, g.tw("upd.log.installed", &[("v", v)])?)?;
            // kept = Name der Kopie der bisherigen Version (nur Linux-AppImage, sonst leer)
            let kept_f = get(&res, "kept");
            let kept = if kept_f.is_truthy() {
                jstr(&g.tw("upd.keptOld", &[("f", kept_f)])?)
            } else {
                String::new()
            };
            if !kept.is_empty() {
                log(&ab.log, kept.clone().into())?;
            }
            let msg = format!(
                "{}{}",
                jstr(&g.t("upd.restarting")?),
                if kept.is_empty() { String::new() } else { format!(" {kept}") }
            );
            ab.prog(true, msg.into())?;
            // mit Kopie etwas länger warten, damit man den Dateinamen lesen kann
            let g2 = g.clone();
            let f = Closure::once_into_js(move || {
                let _ = g2.c("invoke", &["update_restart".into()]);
            });
            web_sys::window()
                .unwrap()
                .set_timeout_with_callback_and_timeout_and_arguments_0(f.unchecked_ref(), if kept.is_empty() { 1200 } else { 5000 })?;
            Ok(())
        }
        .await;
        let res = match res {
            Ok(()) => Ok(()),
            Err(e) => {
                let m = jstr(&e);
                (|| -> R<()> {
                    let text = match m.strip_prefix("keep-copy:") {
                        Some(rest) => g.tw("upd.keepErr", &[("e", mc(&rest.into(), "trim", &[])?)])?,
                        None => g.tw("upd.installErr", &[("e", m.clone().into())])?,
                    };
                    ab.prog(true, text)?;
                    ab.inst_off(false)
                })()
            }
        };
        fcall(&off, &JsValue::UNDEFINED, &[], "off")?;
        res
    })
}

fn open(g: Rc<G>, log_f: JsValue) -> JsValue {
    go(async move {
        if let Some(e) = doc().get_element_by_id("about-dialog-overlay") {
            e.remove();
        }
        let me = aw(g.c("appInfo", &[])?).await?;
        let on = g.c("updatesEnabled", &[])?.is_truthy();
        let ab = Rc::new(Ab {
            g: g.clone(),
            log: log_f,
            cb: RefCell::new(JsValue::NULL),
            cur: RefCell::new(JsValue::NULL),
        });
        let mut keys: Vec<JsValue> = vec![];
        for p in ["upd.", "about."] {
            keys.extend(items(&g.c("keysWithPrefix", &[p.into()])?)?.iter());
        }
        for k in ["bug.aboutTitle", "bug.aboutText", "bug.title", "store.title"] {
            keys.push(k.into());
        }
        let texts: JsValue = Object::new().into();
        for k in keys {
            let v = g.c("t", &[k.clone()])?;
            let _ = js_sys::Reflect::set(&texts, &k, &v);
        }
        let dir = g.c("settingsDir", &[])?;
        let us = g.v("updateSettings");
        let init = obj(&[
            ("ver", g.tw("upd.version", &[("v", pget(&me, "version")?)])?),
            ("os", os_name(&get(&me, "os"), &get(&me, "arch")).into()),
            ("on", on.into()),
            ("auto", get(&us, "auto")),
            ("betas", get(&us, "betas")),
            ("repo", g.c("updateRepo", &[])?),
            ("dir", if dir.is_truthy() { dir.clone() } else { "".into() }),
            ("store", g.t(if dir.is_truthy() { "store.info" } else { "store.noFile" })?),
        ]);
        let a = ab.clone();
        let bind = fr1(move |f| {
            *a.cb.borrow_mut() = f;
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let start = fr0(move || {
            if on {
                let lr = a.g.c("lastResult", &[])?;
                if lr.is_truthy() {
                    a.show(&lr)?;
                } else {
                    run(a.clone());
                }
            }
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let close = fr0(move || {
            a.remove();
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let check = fr0(move || {
            run(a.clone());
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let bug = fr0(move || {
            a.remove();
            a.g.c("openBugReportDialog", &[a.log.clone()])?;
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let kofi = fr0(move || {
            let g = a.g.clone();
            go(async move {
                let url = g.v("SUPPORT_URL");
                let ok = match g.c("openUrl", &[url.clone()]) {
                    Ok(p) => aw(p).await.is_ok(),
                    Err(_) => false,
                };
                if !ok {
                    let w: JsValue = web_sys::window().unwrap().into();
                    mc(&w, "open", &[url, "_blank".into()])?;
                }
                Ok(())
            });
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let lic = fr1(move |file| {
            let a = a.clone();
            go(async move {
                // Lizenztexte liegen in public/licenses/ (tools/licenses/generate.py) und kommen mit der App mit
                a.lic(true, "…".into(), false)?;
                let res: R<()> = async {
                    let w: JsValue = web_sys::window().unwrap().into();
                    let r = aw(mc(&w, "fetch", &[format!("/licenses/{}", jstr(&file)).into()])?).await?;
                    if !pget(&r, "ok")?.is_truthy() {
                        return Err(JsValue::from_str("not ok"));
                    }
                    let text = aw(mc(&r, "text", &[])?).await?;
                    a.lic(true, text, true)
                }
                .await;
                if res.is_err() {
                    a.lic(true, a.g.t("about.licError")?, false)?;
                }
                Ok(())
            });
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let auto = fr1(move |on| a.g.c("saveSettings", &[obj(&[("auto", on)])]));
        let a = ab.clone();
        let betas = fr1(move |on| {
            a.g.c("saveSettings", &[obj(&[("betas", on)])])?;
            run(a.clone());
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let repo = fr0(move || {
            let url = format!("https://github.com/{}/releases", jstr(&a.g.c("updateRepo", &[])?));
            let r = obj(&[
                ("current", "".into()),
                ("newer", false.into()),
                ("asset", JsValue::NULL),
                ("latest", obj(&[("html_url", url.into())])),
            ]);
            a.g.c("openDownload", &[r])?;
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let inst = fr0(move || {
            install(a.clone());
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let dl = fr0(move || {
            let a = a.clone();
            go(async move {
                let r = a.cur.borrow().clone();
                if !r.is_truthy() {
                    return Ok(());
                }
                aw(a.g.c("openDownload", &[r.clone()])?).await?;
                a.after(true, a.g.t("upd.after.dl")?)?;
                let name = pget(&get(&r, "asset"), "name")?;
                log(&a.log, a.g.tw("upd.log.download", &[("f", name)])?)
            });
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let page = fr0(move || {
            let a = a.clone();
            go(async move {
                let cur = a.cur.borrow().clone();
                if cur.is_truthy() {
                    aw(a.g.c("openDownload", &[spread_with(&cur, &[("asset", JsValue::NULL)])])?).await?;
                }
                Ok(())
            });
            Ok(JsValue::UNDEFINED)
        });
        let a = ab.clone();
        let skip = fr0(move || {
            let r = a.cur.borrow().clone();
            let latest = if r.is_null() || r.is_undefined() {
                JsValue::UNDEFINED
            } else {
                get(&r, "latest")
            };
            if !latest.is_truthy() {
                return Ok(JsValue::UNDEFINED);
            }
            let tag = get(&latest, "tag_name");
            a.g.c("saveSettings", &[obj(&[("skip", tag.clone())])])?;
            show_pill(&a.g, &r)?;
            a.status(a.g.tw("upd.skipped", &[("v", tag)])?)?;
            a.card(JsValue::NULL)?;
            *a.cur.borrow_mut() = JsValue::NULL;
            Ok(JsValue::UNDEFINED)
        });
        let host = obj(&[
            ("bind", bind),
            ("start", start),
            ("close", close),
            ("check", check),
            ("bug", bug),
            ("kofi", kofi),
            ("lic", lic),
            ("auto", auto),
            ("betas", betas),
            ("repo", repo),
            ("install", inst),
            ("dl", dl),
            ("page", page),
            ("skip", skip),
        ]);
        crate::about::open_about(&stringify(&texts)?, &stringify(&init)?, host)
    })
}

/// Fenster öffnen (ⓘ oder Knopf „⬆ v…“)
#[wasm_bindgen]
pub fn about_open(host: JsValue, log: JsValue) -> JsValue {
    open(Rc::new(G(host)), log)
}

/// Knöpfe ⓘ und „⬆ v…“ verbinden, Knopf „⬆ v…“ bei neuer Version zeigen
#[wasm_bindgen]
pub fn about_init(host: JsValue, log: JsValue) {
    let g = Rc::new(G(host));
    for id in ["about-btn", "update-pill"] {
        let (g, log) = (g.clone(), log.clone());
        crate::edcmd::listen(&crate::edcmd::byid(id), "click", move |_| {
            open(g.clone(), log.clone());
        });
    }
    let w: JsValue = web_sys::window().unwrap().into();
    let ev = jstr(&g.v("UPDATE_EVENT"));
    let g1 = g.clone();
    crate::edcmd::listen(&w, &ev, move |e| {
        let _ = show_pill(&g1, &get(&e, "detail"));
    });
    let g2 = g.clone();
    crate::edcmd::listen(&w, "cnc-language-changed", move |_| {
        if let Ok(lr) = g2.c("lastResult", &[]) {
            let _ = show_pill(&g2, &lr);
        }
    });
    // Prüfung schon fertig, bevor WebAssembly geladen war: Knopf „⬆ v…“ nachholen
    if let Ok(lr) = g.c("lastResult", &[]) {
        if lr.is_truthy() {
            let _ = show_pill(&g, &lr);
        }
    }
}
