/**
 * 3MF UND OBJ IN RUST LESEN (src-tauri/src/meshimport.rs, Befehl import_mesh_data)
 *
 * In der App liest Rust die Datei und gibt die Dreiecke als Rohdaten zurück (f32, little endian, 9 Werte je Dreieck);
 * daraus wird das Modell. Ohne App, wenn Rust scheitert (kaputte Datei – dann kommt die übersetzte Meldung des Fensters)
 * oder die Antwort nicht taugt (leer, Rest, keine endlichen Zahlen), liest das Fenster selbst (meshImport.ts).
 */
import { importInApp } from "./importRust";
import { meshBody, meshFromPositions, positionsFromRaw, type StlMesh } from "../stlMesh";

/** Modell aus Rust; null = das Fenster liest selbst */
export async function meshInRust(kind: "3mf" | "obj", file: Uint8Array): Promise<StlMesh | null> {
  if (!importInApp()) return null;
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const pos = positionsFromRaw(await invoke<ArrayBuffer>("import_mesh_data", meshBody(kind, file)));
    if (!pos) { console.warn(`import_mesh_data: Rust answer not usable, the window reads the ${kind} file`); return null; }
    return meshFromPositions(pos, kind);
  } catch (e) {
    console.warn(`import_mesh_data failed in Rust, the window reads the ${kind} file:`, e);
    return null;
  }
}
