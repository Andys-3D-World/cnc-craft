//! MAKRO-KNÖPFE IM REITER „MASCHINE“: ABLAUF IN RUST – vorher src/ui/macroPanel.ts.
//!
//! Knöpfe bauen, sperren (macroBlock), Klick (Rückfrage beim ersten Mal und nach jeder Änderung, dann runMacro),
//! das Fenster „Makros bearbeiten“ (macrow.rs) anbinden: Zeilen prüfen, speichern, sichern, einlesen.
//! Gesendet wird weiter nur über runMacro/cancelMacro (macroRun.ts) – der Stopp hängt nicht an diesem Teil.
//! Namen und G-Code kommen nur per textContent/value/title ins Fenster, nie als HTML.
//! host: t, keysWithPrefix, machine, MACHINE_EVENT, MACRO_MAX, MACRO_NAME_MAX, macroLines, macroProblem, macroBlock,
//! sanitizeMacros, buildMacroFile, parseMacroFile, macroRunning, runningMacroId, runMacro, cancelMacro, toolChangeBusy,
//! probeRunning, askChoice, save, open, writeFile, readTextFile, newId.
use crate::edcmd::{aw, doc, jnum, jstr};
use crate::fixw::obj;
use crate::gglue::*;
use js_sys::{Array, Object, Promise, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

// Makros nach Ereignissen (Verbinden, Referenzfahrt, Job fertig)
#[path = "macroev.rs"]
mod macroev;

const KEY: &str = "cnc_craft_macros";

struct Ctx {
    g: G,
    log: JsValue,
}
fn lg(c: &Ctx, m: JsValue) -> R<()> {
    fcall(&c.log, &JsValue::NULL, &[m], "log").map(|_| ())
}
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}
fn by_id(id: &str) -> JsValue {
    mc(&doc(), "getElementById", &[id.into()]).unwrap_or(JsValue::NULL)
}
fn some(v: &JsValue) -> bool {
    !v.is_null() && !v.is_undefined()
}

/// gespeicherte Makros (bereinigt); bei Fehlern leer
fn load(c: &Ctx) -> Array {
    let r = (|| -> R<JsValue> {
        let raw = storage().and_then(|s| s.get_item(KEY).ok().flatten()).filter(|s| !s.is_empty()).unwrap_or_else(|| "[]".into());
        let v = JSON::parse(&raw)?;
        c.g.c("sanitizeMacros", &[v, false.into(), c.g.v("newId")])
    })();
    match r {
        Ok(v) if Array::is_array(&v) => v.unchecked_into(),
        Ok(v) => items(&v).unwrap_or_default(),
        Err(_) => Array::new(),
    }
}
fn store(list: &JsValue) {
    if let Ok(s) = JSON::stringify(list) {
        if let Some(st) = storage() {
            let _ = st.set_item(KEY, &String::from(s));
        }
    }
}

fn blocked(c: &Ctx) -> R<JsValue> {
    let m = c.g.v("machine");
    let connected = pget(&m, "connected")?;
    let state = pget(&pget(&m, "status")?, "state")?;
    let job = pget(&pget(&m, "job")?, "active")?;
    // toolChangeBusy() || probeRunning()
    let a = c.g.c("toolChangeBusy", &[])?;
    let busy = if a.is_truthy() { a } else { c.g.c("probeRunning", &[])? };
    c.g.c("macroBlock", &[obj(&[("connected", connected), ("state", state), ("jobActive", job), ("busy", busy)])])
}

fn render(c: &Rc<Ctx>) -> R<()> {
    let bx = by_id("macro-buttons");
    let empty = by_id("macro-empty");
    if !bx.is_truthy() {
        return Ok(());
    }
    let list = load(c);
    mc(&bx, "replaceChildren", &[])?;
    for m in list.iter() {
        let b = make_button(c, &m)?;
        mc(&bx, "appendChild", &[b])?;
    }
    if empty.is_truthy() {
        set(&pget(&empty, "style")?, "display", if list.length() > 0 { "none" } else { "" });
    }
    macroev::render(c)?;
    update(c)
}

fn make_button(c: &Rc<Ctx>, m: &JsValue) -> R<JsValue> {
    let b = mc(&doc(), "createElement", &["button".into()])?;
    set(&b, "className", "btn-secondary macro-btn");
    set(&pget(&b, "dataset")?, "macro", pget(m, "id")?);
    set(&b, "textContent", pget(m, "name")?);
    // zeigt immer, was der Knopf schickt
    let lines = c.g.c("macroLines", &[pget(m, "gcode")?])?;
    set(&b, "title", mc(&lines, "join", &["\n".into()])?);
    let id = pget(m, "id")?;
    let c2 = c.clone();
    let cb = Closure::<dyn Fn()>::new(move || {
        let _ = crate::edcmd::go(click(c2.clone(), id.clone()));
    })
    .into_js_value();
    mc(&b, "addEventListener", &["click".into(), cb])?;
    Ok(b)
}

/// Sperren und Abbrechen-Anzeige, ohne die Knöpfe neu zu bauen
fn update(c: &Ctx) -> R<()> {
    let why = blocked(c)?;
    let run = c.g.c("runningMacroId", &[])?;
    let list = mc(&doc(), "querySelectorAll", &[".macro-btn".into()])?;
    let n = jnum(&pget(&list, "length")?) as u32;
    for i in 0..n {
        let b = mc(&list, "item", &[i.into()])?;
        let mine = pget(&pget(&b, "dataset")?, "macro")? == run;
        let off = if run.is_truthy() { !mine } else { why != JsValue::from("") };
        set(&b, "disabled", off);
        mc(&pget(&b, "classList")?, "toggle", &["m-attention".into(), mine.into()])?;
        let want = pget(&pget(&b, "dataset")?, "macro")?;
        let mut label = JsValue::from("");
        for x in load(c).iter() {
            if pget(&x, "id")? == want {
                let nm = pget(&x, "name")?;
                if some(&nm) {
                    label = nm;
                }
                break;
            }
        }
        let text = if mine { JsValue::from(format!("■ {}", jstr(&label))) } else { label };
        set(&b, "textContent", text);
    }
    let edit = by_id("macro-edit");
    if edit.is_truthy() {
        set(&edit, "disabled", c.g.c("macroRunning", &[])?.is_truthy());
    }
    Ok(())
}
fn update_fn(c: &Rc<Ctx>) -> JsValue {
    let c2 = c.clone();
    Closure::<dyn Fn() -> R<()>>::new(move || update(&c2)).into_js_value()
}

async fn click(c: Rc<Ctx>, id: JsValue) -> R<()> {
    let g = &c.g;
    if g.c("runningMacroId", &[])? == id {
        aw(g.c("cancelMacro", &[c.log.clone()])?).await?;
        return Ok(());
    }
    if g.c("macroRunning", &[])?.is_truthy() {
        return Ok(());
    }
    let why = blocked(&c)?;
    if why.is_truthy() {
        return lg(&c, g.t(&format!("macro.block.{}", jstr(&why)))?);
    }
    let list = load(&c);
    let mut m = JsValue::UNDEFINED;
    for x in list.iter() {
        if pget(&x, "id")? == id {
            m = x;
            break;
        }
    }
    if !m.is_truthy() {
        return Ok(());
    }
    let pr = g.c("macroProblem", &[pget(&m, "gcode")?])?;
    let (problem, line) = (pget(&pr, "problem")?, pget(&pr, "line")?);
    if problem.is_truthy() {
        return lg(&c, g.tw(&format!("macro.err.{}", jstr(&problem)), &[("line", line), ("name", pget(&m, "name")?)])?);
    }
    let bad = calc_error(g, &m)?;
    if bad.is_truthy() {
        return lg(&c, bad);
    }
    if !pget(&m, "confirmed")?.is_truthy() {
        let lines = g.c("macroLines", &[pget(&m, "gcode")?])?;
        let title = g.tw("macro.confirmTitle", &[("name", pget(&m, "name")?)])?;
        let text = format!("{}\n\n{}", jstr(&g.t("macro.confirmText")?), jstr(&mc(&lines, "join", &["\n".into()])?));
        let choices = Array::of2(
            &obj(&[("key", "cancel".into()), ("label", g.t("dlg.cancel")?), ("cancel", true.into())]),
            &obj(&[("key", "run".into()), ("label", g.t("macro.confirmRun")?), ("primary", true.into())]),
        );
        let ok = aw(g.c("askChoice", &[title, text.into(), choices.into()])?).await?;
        if ok != JsValue::from("run") {
            return Ok(());
        }
        // Während das Fenster offen war, kann sich alles geändert haben
        let again = blocked(&c)?;
        if again.is_truthy() {
            return lg(&c, g.t(&format!("macro.block.{}", jstr(&again)))?);
        }
        set(&m, "confirmed", true);
        store(&list);
    }
    aw(g.c("runMacro", &[m, c.log.clone(), update_fn(&c)])?).await?;
    Ok(())
}

// ---------------- Bearbeiten ----------------

/// Zeilen aus dem Fenster → Makros; anderer Inhalt = beim nächsten Mal wieder zeigen und fragen
fn collect_rows(raw: &JsValue, before: &Array) -> R<Array> {
    let out = Array::new();
    let crlf = js_sys::RegExp::new("\\r\\n", "g");
    for r in items(raw)?.iter() {
        let gcode = mc(&pget(&r, "gcode")?, "replace", &[crlf.clone().into(), "\n".into()])?;
        let rid = pget(&r, "id")?;
        let mut old = JsValue::UNDEFINED;
        for x in before.iter() {
            if pget(&x, "id")? == rid {
                old = x;
                break;
            }
        }
        // !!old && old.confirmed && old.gcode === gcode
        let confirmed = if !old.is_truthy() {
            JsValue::FALSE
        } else {
            let oc = pget(&old, "confirmed")?;
            if !oc.is_truthy() {
                oc
            } else {
                (pget(&old, "gcode")? == gcode).into()
            }
        };
        let name = mc(&pget(&r, "name")?, "trim", &[])?;
        out.push(&obj(&[("id", rid), ("name", name), ("gcode", gcode), ("confirmed", confirmed)]));
    }
    Ok(out)
}
/// Fehlertext fürs Speichern, sonst ""
fn save_error(c: &Ctx, list: &Array) -> R<JsValue> {
    for m in list.iter() {
        if !pget(&m, "name")?.is_truthy() {
            return c.g.t("macro.err.noName");
        }
        let pr = c.g.c("macroProblem", &[pget(&m, "gcode")?])?;
        let problem = pget(&pr, "problem")?;
        if problem.is_truthy() {
            return c.g.tw(&format!("macro.err.{}", jstr(&problem)), &[("line", pget(&pr, "line")?), ("name", pget(&m, "name")?)]);
        }
        let bad = calc_error(&c.g, &m)?;
        if bad.is_truthy() {
            return Ok(bad);
        }
    }
    Ok("".into())
}
/// Rechnung, die sich nicht lesen lässt (macrocalc.rs): Meldung, sonst ""
fn calc_error(g: &G, m: &JsValue) -> R<JsValue> {
    for l in items(&g.c("macroLines", &[pget(m, "gcode")?])?)?.iter() {
        if crate::macrocalc::check(&jstr(&l)).is_err() {
            return g.tw("macro.err.calc", &[("line", l), ("name", pget(m, "name")?)]);
        }
    }
    Ok("".into())
}
fn json_filter() -> JsValue {
    Array::of1(&obj(&[("name", "JSON".into()), ("extensions", Array::of1(&"json".into()).into())])).into()
}
/// Sichern: Fehlertext oder ""
async fn export_rows(c: Rc<Ctx>, list: Array) -> R<JsValue> {
    let r: R<JsValue> = async {
        let opts = obj(&[("defaultPath", "cnc-craft-macros.json".into()), ("filters", json_filter())]);
        let path = aw(c.g.c("save", &[opts])?).await?;
        if !path.is_truthy() {
            return Ok("".into());
        }
        let text = jstr(&c.g.c("buildMacroFile", &[list.clone().into()])?);
        let bytes = js_sys::Uint8Array::from(text.as_bytes());
        aw(c.g.c("writeFile", &[path, bytes.into()])?).await?;
        lg(&c, c.g.tw("macro.exported", &[("n", list.length().into())])?)?;
        Ok("".into())
    }
    .await;
    Ok(match r {
        Ok(v) => v,
        Err(e) => jstr(&e).into(),
    })
}
/// Einlesen: neue Zeilen (höchstens bis MACRO_MAX) oder Fehlertext
async fn import_rows(c: Rc<Ctx>, count: JsValue) -> R<(Array, JsValue)> {
    let r: R<(Array, JsValue)> = async {
        let opts = obj(&[("multiple", false.into()), ("filters", json_filter())]);
        let path = aw(c.g.c("open", &[opts])?).await?;
        if !path.is_truthy() || !path.is_string() {
            return Ok((Array::new(), "".into()));
        }
        let text = aw(c.g.c("readTextFile", &[path])?).await?;
        let add = c.g.c("parseMacroFile", &[text, c.g.v("newId")])?;
        let room = jnum(&c.g.v("MACRO_MAX")) - jnum(&count);
        let keep = if room.is_nan() { f64::NAN } else { room.max(0.0) };
        let take: Array = mc(&add, "slice", &[0.into(), keep.into()])?.unchecked_into();
        let alen = jnum(&pget(&add, "length")?);
        let n = if alen.is_nan() || keep.is_nan() { f64::NAN } else { alen.min(keep) };
        lg(&c, c.g.tw("macro.imported", &[("n", n.into())])?)?;
        Ok((take, "".into()))
    }
    .await;
    match r {
        Ok(v) => Ok(v),
        Err(e) => {
            let msg = pget(&e, "message")?;
            let err = if msg == JsValue::from("invalid") { c.g.t("macro.err.file")? } else { jstr(&e).into() };
            Ok((Array::new(), err))
        }
    }
}
fn rows_json(list: &Array) -> R<Array> {
    let out = Array::new();
    for m in list.iter() {
        out.push(&obj(&[("id", pget(&m, "id")?), ("name", pget(&m, "name")?), ("gcode", pget(&m, "gcode")?)]));
    }
    Ok(out)
}

struct Ed {
    push: RefCell<JsValue>,
    on_key: RefCell<JsValue>,
}
fn ed_close(e: &Ed) {
    *e.push.borrow_mut() = JsValue::NULL;
    crate::macrow::close_macro_editor();
    let k = e.on_key.borrow().clone();
    let _ = mc(&doc(), "removeEventListener", &["keydown".into(), k, true.into()]);
}
fn tell(e: &Ed, v: &JsValue) -> R<()> {
    let p = e.push.borrow().clone();
    if some(&p) {
        fcall(&p, &JsValue::NULL, &[stringify(v)?.into()], "push")?;
    }
    Ok(())
}

async fn open_editor(c: Rc<Ctx>) -> R<()> {
    // wie bisher erst nach dem Laden des Rust-Teils (ein Schritt später)
    JsFuture::from(Promise::resolve(&JsValue::UNDEFINED)).await?;
    let g = &c.g;
    let ov = by_id("macro-dialog-overlay");
    if some(&ov) {
        mc(&ov, "remove", &[])?;
    }
    let before = load(&c);
    let e = Rc::new(Ed { push: RefCell::new(JsValue::NULL), on_key: RefCell::new(JsValue::UNDEFINED) });
    let e1 = e.clone();
    let on_key = Closure::<dyn Fn(JsValue)>::new(move |ev: JsValue| {
        if get_key(&ev) == "Escape" {
            let _ = mc(&ev, "preventDefault", &[]);
            let _ = mc(&ev, "stopPropagation", &[]);
            ed_close(&e1);
        }
    })
    .into_js_value();
    *e.on_key.borrow_mut() = on_key.clone();
    let texts: JsValue = Object::new().into();
    let keys = g.c("keysWithPrefix", &["macro.".into()])?;
    let mut all: Vec<JsValue> = items(&keys)?.iter().collect();
    all.push("dlg.cancel".into());
    for k in all {
        let v = g.c("t", &[k.clone()])?;
        js_sys::Reflect::set(&texts, &k, &v)?;
    }
    let data = obj(&[("rows", rows_json(&before)?.into()), ("max", g.v("MACRO_MAX")), ("nameMax", g.v("MACRO_NAME_MAX"))]);
    let e1 = e.clone();
    let bind = Closure::<dyn Fn(JsValue)>::new(move |cb: JsValue| *e1.push.borrow_mut() = cb).into_js_value();
    let (c1, e1, b1) = (c.clone(), e.clone(), before.clone());
    let save = Closure::<dyn Fn(JsValue) -> R<JsValue>>::new(move |json: JsValue| {
        let list = collect_rows(&JSON::parse(&jstr(&json))?, &b1)?;
        let err = save_error(&c1, &list)?;
        if err.is_truthy() {
            return Ok(err);
        }
        store(&list);
        ed_close(&e1);
        render(&c1)?;
        Ok("".into())
    })
    .into_js_value();
    let (c1, e1, b1) = (c.clone(), e.clone(), before.clone());
    let export = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |json: JsValue| {
        let list = collect_rows(&JSON::parse(&jstr(&json))?, &b1)?;
        let (c2, e2) = (c1.clone(), e1.clone());
        let _ = crate::edcmd::go(async move {
            let error = export_rows(c2, list).await?;
            if error.is_truthy() {
                tell(&e2, &obj(&[("error", error)]))?;
            }
            Ok(())
        });
        Ok(())
    })
    .into_js_value();
    let (c1, e1) = (c.clone(), e.clone());
    let import = Closure::<dyn Fn(JsValue)>::new(move |count: JsValue| {
        let (c2, e2) = (c1.clone(), e1.clone());
        let _ = crate::edcmd::go(async move {
            let (add, error) = import_rows(c2, count).await?;
            let err = if error.is_truthy() { error } else { JsValue::NULL };
            tell(&e2, &obj(&[("add", rows_json(&add)?.into()), ("error", err)]))?;
            Ok(())
        });
    })
    .into_js_value();
    let e1 = e.clone();
    let close = Closure::<dyn Fn()>::new(move || ed_close(&e1)).into_js_value();
    let host = obj(&[("bind", bind), ("newId", g.v("newId")), ("save", save), ("export", export), ("import", import), ("close", close)]);
    crate::macrow::open_macro_editor(&stringify(&texts)?, &stringify(&data)?, host)?;
    mc(&doc(), "addEventListener", &["keydown".into(), on_key, true.into()])?;
    Ok(())
}
fn get_key(ev: &JsValue) -> String {
    jstr(&js_sys::Reflect::get(ev, &"key".into()).unwrap_or(JsValue::UNDEFINED))
}

/// Abschnitt anbinden: Bearbeiten-Knopf, Maschinen-Ereignis → Sperren, Knöpfe bauen
#[wasm_bindgen]
pub fn macro_init(host: JsValue, log: JsValue) -> Result<(), JsValue> {
    let c = Rc::new(Ctx { g: G(host), log });
    let edit = by_id("macro-edit");
    if some(&edit) {
        let c1 = c.clone();
        let cb = Closure::<dyn Fn()>::new(move || {
            let _ = crate::edcmd::go(open_editor(c1.clone()));
        })
        .into_js_value();
        mc(&edit, "addEventListener", &["click".into(), cb])?;
    }
    let c1 = c.clone();
    let upd = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |ev: JsValue| {
        let d = pget(&ev, "detail")?;
        if some(&d) {
            let ty = jstr(&pget(&d, "type")?);
            // Verbindung weg oder Board neu gestartet: gemerkte Positionen gelten nicht mehr
            if ty == "disconnected" || ty == "welcome" {
                let data = pget(&d, "data")?;
                let id = if some(&data) { pget(&data, "conn")?.as_string() } else { None };
                crate::macrun::forget(id.as_deref());
            }
        }
        update(&c1)?;
        macroev::on_machine(&c1, &ev)
    })
    .into_js_value();
    let w: JsValue = web_sys::window().unwrap().into();
    mc(&w, "addEventListener", &[c.g.v("MACHINE_EVENT"), upd])?;
    let c1 = c.clone();
    let lang = Closure::<dyn Fn() -> R<()>>::new(move || macroev::render(&c1)).into_js_value();
    mc(&w, "addEventListener", &["cnc-language-changed".into(), lang])?;
    render(&c)
}
