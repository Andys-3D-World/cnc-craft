//! FEHLER MELDEN: ABLAUF IN RUST – vorher src/ui/bugReportDialog.ts (aus dem ⓘ-Fenster).
//!
//! Sammelt Version, System, Maschine und die letzten Konsolenzeilen (bereinigt in bugrep.rs: keine IPs, WLAN-Namen,
//! Benutzernamen), baut den Bericht, kopiert ihn oder öffnet die Seite „Neues Issue“ – abschicken tut der Nutzer dort.
//! Das Fenster zeichnet bug.rs.
use crate::bugrep::{self, BugInfo, BugReport};
use crate::edcmd::{go, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::fr1;
use js_sys::{Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn window() -> JsValue {
    web_sys::window().unwrap().into()
}
/// `String(s).trim()`
fn trim(v: &JsValue) -> R<JsValue> {
    mc(v, "trim", &[])
}
/// `/^\d+\.\d+\.\d+\.\d+/`
fn starts_ip(p: &str) -> bool {
    let mut it = p.chars().peekable();
    for part in 0..4 {
        let mut n = 0;
        while it.peek().is_some_and(|c| c.is_ascii_digit()) {
            it.next();
            n += 1;
        }
        if n == 0 {
            return false;
        }
        if part < 3 && it.next() != Some('.') {
            return false;
        }
    }
    true
}

/// Text der Konsole (rechts unten), so wie er dort steht
fn console_lines() -> R<Vec<String>> {
    let doc = web_sys::window().unwrap().document().unwrap();
    let list = doc.query_selector_all("#console-log p")?;
    Ok((0..list.length()).map(|i| list.item(i).and_then(|p| p.text_content()).unwrap_or_default()).collect())
}

/// Text eines Werts (kein Text: leer)
fn sv(v: &JsValue) -> String {
    v.as_string().unwrap_or_default()
}

fn current_info(g: &G, version: String, os: String, arch: String) -> R<BugInfo> {
    let m = g.v("machine");
    let last = g.c("lastBoardInfo", &[])?;
    let has_last = !(last.is_null() || last.is_undefined());
    let info = get(&m, "info");
    let name = if info.is_null() || info.is_undefined() {
        JsValue::UNDEFINED
    } else {
        get(&info, "name")
    };
    let board = if name.is_truthy() {
        name
    } else if has_last && get(&last, "name").is_truthy() {
        get(&last, "name")
    } else {
        "".into()
    };
    let fw = get(&m, "firmware");
    let firmware = if fw.is_truthy() {
        trim(&format!("{} {}", jstr(&fw), jstr(&get(&m, "version"))).into())?
    } else if has_last && get(&last, "firmware").is_truthy() {
        get(&last, "firmware")
    } else {
        "".into()
    };
    let port = get(&m, "port");
    let p = if port.is_truthy() { jstr(&port) } else { String::new() };
    let net = p.starts_with("tcp://") || starts_ip(&p);
    let conn = if get(&m, "connected").is_truthy() {
        if net {
            "net"
        } else {
            "usb"
        }
    } else {
        ""
    };
    Ok(BugInfo {
        version,
        os,
        arch,
        mode: sv(&g.c("getMachineMode", &[])?),
        board: sv(&board),
        firmware: sv(&firmware),
        connection: conn.into(),
    })
}

/// Felder des Fensters → Bericht
fn make_report(raw: &JsValue, info: &BugInfo, lines: &[String]) -> R<BugReport> {
    let x = JSON::parse(&jstr(raw))?;
    let (s, on) = (|k: &str| sv(&get(&x, k)), |k: &str| get(&x, k).is_truthy());
    Ok(BugReport {
        title: s("title"),
        what: s("what"),
        steps: s("steps"),
        expected: s("expected"),
        area: s("area"),
        severity: s("sev"),
        info: on("sys").then(|| info.clone()),
        machine: on("mach") && on("sys"),
        console_lines: if on("con") { lines.to_vec() } else { Vec::new() },
    })
}

async fn copy_report(r: &BugReport) -> bool {
    let res: R<()> = async {
        let md: JsValue = bugrep::report_markdown(r).into();
        let clip = pget(&get(&window(), "navigator"), "clipboard")?;
        aw(mc(&clip, "writeText", &[md])?).await?;
        Ok(())
    }
    .await;
    res.is_ok()
}

struct Bug {
    g: Rc<G>,
    log: JsValue,
    cb: RefCell<JsValue>,
}
impl Bug {
    fn tell(&self, x: JsValue) -> R<()> {
        let cb = self.cb.borrow().clone();
        if cb.is_null() || cb.is_undefined() {
            return Ok(());
        }
        fcall(&cb, &JsValue::UNDEFINED, &[stringify(&x)?.into()], "cb").map(|_| ())
    }
    fn say(&self, s: JsValue) -> R<()> {
        self.tell(obj(&[("say", s)]))
    }
}

/// „Auf GitHub öffnen“: fehlendes Feld markieren, sonst Seite öffnen (und Fenster schließen)
fn open_issue(b: Rc<Bug>, r: BugReport) -> JsValue {
    go(async move {
        let g = b.g.clone();
        let title = !bugrep::is_blank(&r.title);
        if !title || bugrep::is_blank(&r.what) {
            b.tell(obj(&[("invalid", (if title { "bug-what" } else { "bug-title" }).into())]))?;
            return b.say(g.t("bug.need")?);
        }
        let (url, full) = bugrep::issue_url(&r, bugrep::MAX_URL);
        let url: JsValue = url.into();
        // passt nicht alles in die Adresse: kompletter Bericht liegt in der Zwischenablage
        if !full && copy_report(&r).await {
            b.say(g.t("bug.tooLong")?)?;
        }
        let ok = match g.c("openUrl", &[url.clone()]) {
            Ok(p) => aw(p).await.is_ok(),
            Err(_) => false,
        };
        if !ok {
            mc(&window(), "open", &[url, "_blank".into()])?;
        }
        fcall(&b.log, &JsValue::NULL, &[g.t("bug.log")?], "log")?;
        if full {
            b.tell(obj(&[("close", true.into())]))?;
        }
        Ok(())
    })
}

/// Fenster öffnen; Bericht bauen, Kopieren und Öffnen laufen hier, gezeichnet wird in bug.rs
#[wasm_bindgen]
pub fn bug_open(host: JsValue, log: JsValue) -> JsValue {
    let g = Rc::new(G(host));
    go(async move {
        let me = aw(g.c("appInfo", &[])?).await?;
        let (version, os, arch) = (sv(&pget(&me, "version")?), sv(&get(&me, "os")), sv(&get(&me, "arch")));
        let sys = format!("({} · {})", bugrep::clean_text(&version), bugrep::os_text(&os, &arch));
        let info = current_info(&g, version, os, arch)?;
        let lines = bugrep::console_tail(&console_lines()?, 50);
        let mt = bugrep::machine_text(&info);
        if let Some(e) = web_sys::window().unwrap().document().unwrap().get_element_by_id("bug-dialog-overlay") {
            e.remove();
        }
        let mut keys: Vec<JsValue> = items(&g.c("keysWithPrefix", &["bug.".into()])?)?.iter().collect();
        keys.push("dlg.cancel".into());
        let texts: JsValue = Object::new().into();
        for k in keys {
            let v = g.c("t", &[k.clone()])?;
            let _ = Reflect::set(&texts, &k, &v);
        }
        let list = |v: &[&str]| v.iter().map(|s| JsValue::from(*s)).collect::<js_sys::Array>();
        let init = obj(&[
            ("areas", list(&bugrep::AREAS).into()),
            ("sevs", list(&bugrep::SEVERITIES).into()),
            ("n", (lines.len() as u32).into()),
            ("sys", sys.into()),
            ("mach", (if mt.is_empty() { String::new() } else { format!("({mt})") }).into()),
        ]);
        let b = Rc::new(Bug {
            g: g.clone(),
            log,
            cb: RefCell::new(JsValue::NULL),
        });
        let x = b.clone();
        let bind = fr1(move |f| {
            *x.cb.borrow_mut() = f;
            Ok(JsValue::UNDEFINED)
        });
        let (ip, lp) = (info.clone(), lines.clone());
        let preview = fr1(move |raw| Ok(bugrep::report_markdown(&make_report(&raw, &ip, &lp)?).into()));
        let (x, ic, lc) = (b.clone(), info.clone(), lines.clone());
        let copy = fr1(move |raw| {
            let (x, ic, lc) = (x.clone(), ic.clone(), lc.clone());
            Ok(go(async move {
                let r = make_report(&raw, &ic, &lc)?;
                let ok = copy_report(&r).await;
                x.say(x.g.t(if ok { "bug.copied" } else { "bug.copyErr" })?)
            }))
        });
        let x = b.clone();
        let open = fr1(move |raw| Ok(open_issue(x.clone(), make_report(&raw, &info, &lines)?)));
        let host = obj(&[("bind", bind), ("preview", preview), ("copy", copy), ("open", open)]);
        crate::bug::open_bug_report(&stringify(&texts)?, &stringify(&init)?, host)
    })
}
