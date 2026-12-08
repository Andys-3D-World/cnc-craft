//! WERKSTATT-SYNC: ABLAUF DES EINSTELLUNGS-FENSTERS IN RUST – vorher src/ui/syncDialog.ts.
//!
//! Gemeinsamer Ordner, an/aus, Name dieses Rechners, „Jetzt abgleichen“, letzter Abgleich. Der Abgleich selbst läuft in
//! libSync.ts (host); das Fenster zeichnet sync.rs (fremder Text nur als Text).
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use crate::toolh::fr1;
use js_sys::{Date, Object, Promise};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

fn status_text(g: &G) -> R<JsValue> {
    let c = g.c("syncConfig", &[])?;
    if !get(&c, "folder").is_truthy() {
        return g.t("sync.noFolder");
    }
    if g.c("syncBusy", &[])?.is_truthy() {
        return g.t("sync.busy");
    }
    let err = g.c("syncLastError", &[])?;
    if err.is_truthy() {
        return g.tw("sync.lastError", &[("e", err)]);
    }
    let last = g.c("syncLastTime", &[])?;
    if last.is_truthy() {
        let time = mc(&Date::new(&last), "toLocaleString", &[])?;
        return g.tw("sync.last", &[("time", time)]);
    }
    g.t("sync.never")
}

/// Text für Knopf-Hinweis und Fenster: „Zuletzt abgeglichen: …“
#[wasm_bindgen]
pub fn sync_status_text(host: JsValue) -> Result<JsValue, JsValue> {
    status_text(&G(host))
}

fn alert(e: &JsValue) {
    let _ = web_sys::window().unwrap().alert_with_message(&jstr(e));
}

/// Fenster öffnen (Ordner wählen und Abgleichen über den host)
#[wasm_bindgen]
pub fn sync_dialog_open(host: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    if let Some(e) = web_sys::window().unwrap().document().unwrap().get_element_by_id("sync-overlay") {
        e.remove();
    }
    let texts: JsValue = Object::new().into();
    let mut keys: Vec<String> = items(&g.c("keysWithPrefix", &[JsValue::from("sync.")])?)?.iter().map(|k| jstr(&k)).collect();
    keys.push("dlg.close".into());
    for k in &keys {
        set(&texts, k, g.t(k)?);
    }
    let h = g.0.clone();
    let state = Closure::<dyn Fn() -> R<JsValue>>::new(move || {
        let g = G(h.clone());
        let c = g.c("syncConfig", &[])?;
        let folder = get(&c, "folder");
        let st = obj(&[
            ("folder", if folder.is_truthy() { folder } else { "".into() }),
            ("name", get(&c, "name")),
            ("enabled", get(&c, "enabled")),
            ("status", status_text(&g)?),
            ("err", g.c("syncLastError", &[])?.is_truthy().into()),
            ("busy", g.c("syncBusy", &[])?),
        ]);
        Ok(stringify(&st)?.into())
    })
    .into_js_value();
    let h = g.0.clone();
    let choose = fr1(move |cb| {
        let p = G(h.clone()).c("chooseSyncFolder", &[])?;
        spawn_local(async move {
            match JsFuture::from(Promise::resolve(&p)).await {
                Ok(ok) => {
                    if ok.is_truthy() {
                        if let Err(e) = fcall(&cb, &JsValue::UNDEFINED, &[], "cb") {
                            alert(&e);
                        }
                    }
                }
                Err(e) => alert(&e),
            }
        });
        Ok(JsValue::UNDEFINED)
    });
    let h = g.0.clone();
    let set_name = fr1(move |name| {
        G(h.clone()).c("setSyncConfig", &[obj(&[("name", name)])])?;
        Ok(JsValue::UNDEFINED)
    });
    let h = g.0.clone();
    let set_enabled = fr1(move |on| {
        let g = G(h.clone());
        g.c("setSyncConfig", &[obj(&[("enabled", on)])])?;
        if get(&g.c("syncConfig", &[])?, "enabled").is_truthy() {
            g.c("syncNow", &[false.into()])?;
        }
        Ok(JsValue::UNDEFINED)
    });
    let h = g.0.clone();
    let sync_now = fr1(move |name| {
        let g = G(h.clone());
        g.c("setSyncConfig", &[obj(&[("name", name)])])?;
        g.c("syncNow", &[true.into()])?;
        Ok(JsValue::UNDEFINED)
    });
    let host = obj(&[
        ("state", state),
        ("choose", choose),
        ("setName", set_name),
        ("setEnabled", set_enabled),
        ("syncNow", sync_now),
    ]);
    crate::sync::open_sync_dialog(&stringify(&texts)?, host)
}
