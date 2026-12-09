//! FRÄSER-BILDER SOFORT (src-tauri/src/toolmesh.rs als WebAssembly): Netz für die Simulation, Bohrer für die Drehbank
//! und Bilder für die Werkzeug-Bibliothek. Bisher kam das in der App über einen Tauri-Befehl einen Augenblick später
//! (erst nichts, dann neu zeichnen) und im Browser aus TypeScript; jetzt direkt, sobald die Rust-Oberfläche geladen ist.
//! Gleiche Rechnung, gleiche Antwort (Bytes) wie toolmesh_mill / toolmesh_cutter / toolmesh_picture in lib.rs.

use crate::toolmesh::{mill_bytes, picture, MillJob, PictureJob};
use wasm_bindgen::prelude::*;

fn job<T: serde::de::DeserializeOwned>(s: &str) -> Result<T, JsValue> {
    serde_json::from_str(s).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Fräser + Schaft + Spannmutter + Spindelnase: Anzahl Zahlen des festen Teils (u32), dann fester, dann durchsichtiger Teil
#[wasm_bindgen]
pub fn tool_mill(j: &str) -> Result<Vec<u8>, JsValue> {
    Ok(mill_bytes(&job::<MillJob>(j)?))
}

/// Futter, Reitstock und Werkzeug der Drehbank (lathemesh.rs; die Datei rechnet auch im Rechenkern src-wasm)
#[wasm_bindgen]
pub fn lathe_part(name: &str, spec: &str) -> Result<Vec<u8>, JsValue> {
    crate::lathemesh::part_bytes(name, spec).map_err(|e| JsValue::from_str(&e))
}

/// Bild für die Bibliothek: RGBA-Bytes, w × h
#[wasm_bindgen]
pub fn tool_picture(j: &str) -> Result<Vec<u8>, JsValue> {
    picture(&job::<PictureJob>(j)?).map_err(|e| JsValue::from_str(&e))
}
