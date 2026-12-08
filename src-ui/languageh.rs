//! SPRACHPAKET LADEN UND ÜBERSETZUNGS-VORLAGE SPEICHERN: ABLAUF IN RUST – vorher src/ui/languageMenu.ts.
//!
//! Die Auswahl zeichnet topw.rs. Hier: „Sprachpaket laden…“ (JSON-Datei mit Übersetzungen hinzufügen) und
//! „Übersetzungs-Vorlage speichern…“ (alle Texte der aktuellen Sprache, fehlende auf Englisch). Dateidialog, Lesen,
//! Schreiben und die Sprachdaten kommen über den host aus i18n.ts und den Tauri-Plugins.
use crate::edcmd::{go, jstr};
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Function, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

async fn aw(v: JsValue) -> R<JsValue> {
    JsFuture::from(Promise::resolve(&v)).await
}
fn filters() -> JsValue {
    let ext = Array::of1(&"json".into());
    Array::of1(&obj(&[("name", "JSON".into()), ("extensions", ext.into())])).into()
}
/// `new globalThis[cls]()`
fn make(cls: &str, args: &[JsValue]) -> R<JsValue> {
    let c: Function = Reflect::get(&js_sys::global(), &cls.into())?.unchecked_into();
    Reflect::construct(&c, &args.iter().cloned().collect::<Array>())
}
/// Name der Sprache mit dieser Kennung, sonst die Kennung
fn lang_name(g: &G, code: &JsValue) -> R<JsValue> {
    for l in items(&g.c("availableLanguages", &[])?)?.iter() {
        if get(&l, "code") == *code {
            let n = get(&l, "name");
            return Ok(if n.is_truthy() { n } else { code.clone() });
        }
    }
    Ok(code.clone())
}

/// „Sprachpaket laden…“
#[wasm_bindgen]
pub fn lang_load_pack(host: JsValue, render: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        let run = async {
            let o = obj(&[
                ("multiple", false.into()),
                ("directory", false.into()),
                ("title", g.t("lang.load")?),
                ("filters", filters()),
            ]);
            let p = aw(g.c("open", &[o])?).await?;
            if !p.is_truthy() {
                return Ok(());
            }
            let path = if p.is_object() { pget(&p, "path")? } else { p };
            let bytes = aw(g.c("readFile", &[path])?).await?;
            let text = mc(&make("TextDecoder", &["utf-8".into()])?, "decode", &[bytes])?;
            let code = g.c("addCustomLanguage", &[text])?;
            g.c("setLanguage", &[code.clone()])?;
            fcall(&render, &JsValue::NULL, &[], "render")?;
            let name = lang_name(&g, &code)?;
            fcall(&log, &JsValue::NULL, &[g.tw("lang.loaded", &[("name", name)])?], "log")?;
            R::Ok(())
        };
        if let Err(err) = run.await {
            let msg = if err.is_instance_of::<js_sys::Error>() {
                jstr(&get(&err, "message"))
            } else {
                jstr(&err)
            };
            fcall(&log, &JsValue::NULL, &[format!("{} {}", jstr(&g.t("log.error")?), msg).into()], "log")?;
        }
        Ok(())
    })
}

/// „Übersetzungs-Vorlage speichern…“
#[wasm_bindgen]
pub fn lang_save_template(host: JsValue, log: JsValue) -> JsValue {
    let g = G(host);
    go(async move {
        let run = async {
            let code = g.c("currentLanguage", &[])?;
            let name = lang_name(&g, &code)?;
            let o = obj(&[
                ("title", g.t("lang.template")?),
                ("defaultPath", format!("cnc-craft-{}.json", jstr(&code)).into()),
                ("filters", filters()),
            ]);
            let p = aw(g.c("save", &[o])?).await?;
            if !p.is_truthy() {
                return Ok(());
            }
            let ps: JsValue = jstr(&p).into();
            let data = mc(&make("TextEncoder", &[])?, "encode", &[g.c("translationTemplate", &[code, name])?])?;
            aw(g.c("writeFile", &[ps.clone(), data])?).await?;
            fcall(&log, &JsValue::NULL, &[g.tw("lang.templateSaved", &[("p", ps)])?], "log")?;
            R::Ok(())
        };
        if let Err(err) = run.await {
            fcall(&log, &JsValue::NULL, &[format!("{} {}", jstr(&g.t("log.error")?), jstr(&err)).into()], "log")?;
        }
        Ok(())
    })
}
