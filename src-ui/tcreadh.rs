//! LASER-TESTKARTE ABLESEN: BRÜCKE IN RUST – vorher latestCardOnBed/openTestCardRead in src/editor/testCardRead.ts.
//!
//! Nach dem Lasern: bestes Feld anklicken, Werte als eigene Vorlage speichern, Schnittbreite und Versatz hin/zurück in
//! die Einstellungen übernehmen. Alles kommt aus den Formen der Karte, nie aus einer Tabelle. Das Fenster ist tcw.rs;
//! hier wird die Karte auf dem Bett gesucht und Speichern samt Protokoll angeschlossen.
use crate::edcmd::jstr;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::*;

const CARD_TYPE: &str = "testCard";

/// Die zuletzt erstellte Karte auf diesem Bett: { shapes, settings } oder null
#[wasm_bindgen]
pub fn tc_latest_card(host: JsValue) -> Result<JsValue, JsValue> {
    let g = G(host);
    let all = items(&pget(&g.c("app", &[])?, "shapes")?)?;
    for i in (0..all.length()).rev() {
        if get(&get(&all.get(i), "gen"), "type").as_string().as_deref() != Some(CARD_TYPE) {
            continue;
        }
        let gi = g.c("readGen", &[all.get(i)])?;
        if !gi.is_null() && !gi.is_undefined() && get(&gi, "type").as_string().as_deref() == Some(CARD_TYPE) {
            let id = get(&gi, "id");
            let shapes: Array = all.iter().filter(|s| get(&get(s, "gen"), "id") == id).collect();
            return Ok(obj(&[("shapes", shapes.into()), ("settings", get(&gi, "s"))]));
        }
    }
    Ok(JsValue::NULL)
}

/// Gemessene Schnittbreite gilt auch für die Generatoren, die eine Schnittbreite fragen
fn kerf_into_generators(g: &G, k: &JsValue) {
    let list: [(&str, &[&str]); 3] = [("cnc_craft_box", &[]), ("cnc_craft_divider", &[]), ("cnc_craft_birdhouse", &["nest", "ornament"])];
    let Some(ls) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else { return };
    for (key, nested) in list {
        // Fehler (voller Speicher, gesperrt) sind egal
        let _ = (|| -> R<()> {
            let raw = ls.get_item(key)?.map(JsValue::from).unwrap_or(JsValue::NULL);
            let n: Array = nested.iter().map(|s| JsValue::from_str(s)).collect();
            let v = g.c("withKerf", &[raw, k.clone(), n.into()])?;
            ls.set_item(key, &jstr(&v))?;
            Ok(())
        })();
    }
}

#[wasm_bindgen]
pub fn tc_read_open(host: JsValue, shapes: JsValue, settings: JsValue, log: JsValue) -> Result<(), JsValue> {
    let g = G(host);
    if let Some(e) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("tc-read-overlay")) {
        e.remove();
    }
    let texts = Object::new();
    for k in items(&g.c("keysWithPrefix", &["tcard.".into()])?)?.iter() {
        Reflect::set(&texts, &k, &g.c("t", &[k.clone()])?)?;
    }
    let texts = stringify(&texts.into())?;
    let say = |g: &G, log: &JsValue, key: &str, kv: (&str, JsValue)| -> R<()> {
        fcall(log, &JsValue::NULL, &[g.tw(key, &[kv])?], "log").map(|_| ())
    };
    let (g1, l1) = (g.clone(), log.clone());
    let save = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |name: JsValue, preset: JsValue| {
        g1.c("addOwnPreset", &["laser".into(), name.clone(), preset])?;
        say(&g1, &l1, "tcard.saved", ("name", name))
    })
    .into_js_value();
    let (g2, l2) = (g.clone(), log.clone());
    let kerf = Closure::<dyn Fn(JsValue) -> R<()>>::new(move |k: JsValue| {
        g2.c("setLaserSettings", &[obj(&[("kerf", k.clone())])])?;
        kerf_into_generators(&g2, &k);
        say(&g2, &l2, "tcard.kerfSaved", ("k", k))
    })
    .into_js_value();
    let (g3, l3) = (g.clone(), log.clone());
    let scan = Closure::<dyn Fn(JsValue, JsValue) -> R<()>>::new(move |points: JsValue, list: JsValue| {
        g3.c("setLaserSettings", &[obj(&[("scanOffsets", points)])])?;
        say(&g3, &l3, "tcard.scanSaved", ("list", list))
    })
    .into_js_value();
    let cbs = obj(&[("save", save), ("kerf", kerf), ("scan", scan)]);
    crate::tcw::open_test_card_read(&texts, shapes, get(&settings, "material"), get(&settings, "thickness"), cbs)
}
