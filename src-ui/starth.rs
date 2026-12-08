//! STARTSEITE: ABLAUF IN RUST – vorher src/ui/startPage.ts.
//!
//! Zuletzt benutzte Projekte mit Bild. Beim Start nur, wenn es welche gibt, die Zeichnung leer ist und es nicht
//! abgeschaltet wurde. Über „Datei → Zuletzt benutzt“ jederzeit. Die Seite zeichnet menuw.rs; Liste, Freigabe,
//! Entfernen und Öffnen der Projekte kommen über den host (recent.ts, importManager.ts).
use crate::edcmd::{go, jnum, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::{fr0, fr1};
use js_sys::{Array, Date, Promise};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

const KEY: &str = "cnc_craft_start_page";

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn enabled() -> bool {
    match storage().map(|s| s.get_item(KEY)) {
        Some(Ok(v)) => v.as_deref() != Some("0"),
        _ => true,
    }
}
fn set_on(on: bool) {
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, if on { "1" } else { "0" });
    }
}
/// `/^data:image\/(jpeg|png);base64,[A-Za-z0-9+/=]+$/`
fn thumb_ok(t: &str) -> bool {
    let rest = t.strip_prefix("data:image/jpeg;base64,").or_else(|| t.strip_prefix("data:image/png;base64,"));
    rest.is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='))
}

struct Sp {
    g: G,
    ov: web_sys::HtmlElement,
    at_start: bool,
}
impl Sp {
    fn close(&self) {
        self.ov.remove();
    }
    fn date_of(&self, r: &JsValue) -> R<JsValue> {
        if !get(r, "exists").is_truthy() {
            return self.g.t("start.gone");
        }
        let d = Date::new(&(jnum(&get(r, "used")) * 1000.0).into());
        let o = obj(&[("dateStyle", "medium".into()), ("timeStyle", "short".into())]);
        mc(&d, "toLocaleString", &[self.g.c("currentLanguage", &[])?, o])
    }
}

fn fill(sp: &Rc<Sp>, l: JsValue) -> R<()> {
    let g = &sp.g;
    let cards = Array::new();
    for r in items(&l)?.iter() {
        let th = get(&r, "thumb");
        let thumb: JsValue = if thumb_ok(&jstr(&th)) { th } else { "".into() };
        cards.push(&obj(&[
            ("name", get(&r, "name")),
            ("sub", sp.date_of(&r)?),
            ("folder", get(&r, "folder")),
            ("path", get(&r, "path")),
            ("exists", get(&r, "exists")),
            ("thumb", thumb),
        ]));
    }
    let data = obj(&[
        ("title", g.t("start.title")?),
        ("newText", g.t(if sp.at_start { "start.new" } else { "dlg.close" })?),
        ("open", g.t("start.open")?),
        ("atStart", g.t("start.atStart")?),
        ("remove", g.t("start.remove")?),
        ("empty", g.t("start.empty")?),
        ("on", enabled().into()),
        ("cards", cards.into()),
    ]);
    let s = sp.clone();
    let new_click = fr0(move || {
        s.close();
        Ok(JsValue::UNDEFINED)
    });
    let s = sp.clone();
    let open_dlg = fr0(move || {
        s.close();
        s.g.c("openProjectWithDialog", &[])?;
        Ok(JsValue::UNDEFINED)
    });
    let toggle = fr1(|on| {
        set_on(on.is_truthy());
        Ok(JsValue::UNDEFINED)
    });
    let (s, ll) = (sp.clone(), l.clone());
    let open = fr1(move |i| {
        let (s, l) = (s.clone(), ll.clone());
        Ok(go(async move {
            let r = get(&l, &jstr(&i));
            let cards = s.ov.query_selector_all(".start-card")?;
            let card = cards.get(jnum(&i) as u32).and_then(|n| n.dyn_into::<web_sys::Element>().ok());
            if !r.is_truthy() {
                return Ok(());
            }
            if !aw(s.g.c("recentAllow", &[get(&r, "path")])?).await?.is_truthy() {
                if let Some(c) = &card {
                    if let Some(sub) = c.query_selector(".start-open span")? {
                        sub.set_text_content(Some(&jstr(&s.g.t("start.gone")?)));
                    }
                    c.class_list().add_1("gone")?;
                }
                return Ok(());
            }
            s.close();
            aw(s.g.c("openProjectPath", &[get(&r, "path")])?).await?;
            Ok(())
        }))
    });
    let (s, ll) = (sp.clone(), l.clone());
    let del = fr1(move |i| {
        let (s, l) = (s.clone(), ll.clone());
        Ok(go(async move {
            let r = get(&l, &jstr(&i));
            if !r.is_truthy() {
                return Ok(());
            }
            aw(s.g.c("recentRemove", &[get(&r, "path")])?).await?;
            let fresh = aw(s.g.c("recentList", &[])?).await?;
            fill(&s, fresh)
        }))
    });
    let host = obj(&[("newClick", new_click), ("openDlg", open_dlg), ("toggle", toggle), ("open", open), ("del", del)]);
    crate::menuw::mount_start_page(sp.ov.clone(), &stringify(&data)?, host)
}

/// Startseite öffnen. at_start: beim Programmstart (nur unter den Bedingungen oben); list: schon gelesene Liste (sonst lesen)
#[wasm_bindgen]
pub fn start_page_open(host: JsValue, at_start: bool, list: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        let shapes = || -> R<f64> { len(&pget(&g.v("state"), "shapes")?) };
        if at_start && (!enabled() || shapes()? != 0.0 || g.c("isDirty", &[])?.is_truthy()) {
            return Ok(());
        }
        let list = if list.is_null() || list.is_undefined() {
            aw(g.c("recentList", &[])?).await?
        } else {
            list
        };
        // wie bisher: ein Schritt für das Laden des Rust-Teils
        aw(JsValue::UNDEFINED).await?;
        let doc = web_sys::window().unwrap().document().unwrap();
        if at_start && (len(&list)? == 0.0 || shapes()? != 0.0 || doc.query_selector(".dlg-overlay")?.is_some()) {
            return Ok(());
        }
        if let Some(e) = doc.get_element_by_id("start-overlay") {
            e.remove();
        }
        let ov: web_sys::HtmlElement = doc.create_element("div")?.unchecked_into();
        ov.set_id("start-overlay");
        ov.set_class_name("dlg-overlay");
        let sp = Rc::new(Sp { g, ov: ov.clone(), at_start });
        fill(&sp, list)?;
        let (s, o) = (sp.clone(), ov.clone());
        crate::edcmd::listen(&ov.clone().into(), "mousedown", move |e| {
            if get(&e, "target") == JsValue::from(o.clone()) {
                s.close();
            }
        });
        let s = sp.clone();
        crate::edcmd::listen(&ov.clone().into(), "keydown", move |e| {
            let _ = mc(&e, "stopPropagation", &[]);
            if get(&e, "key") == JsValue::from("Escape") {
                s.close();
            }
        });
        doc.body().unwrap().append_child(&ov)?;
        let f = match ov.query_selector(".start-open:not(:disabled)")? {
            Some(e) => Some(e),
            None => ov.query_selector("[data-act=\"new\"]")?,
        };
        match f.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            Some(e) => e.focus()?,
            None => return Err(terr("Cannot read properties of null (reading 'focus')")),
        }
        Ok(())
    })
}
