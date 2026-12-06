/**
 * 3MF UND OBJ LESEN – nur in Rust (src-tauri/src/meshimport.rs)
 *
 * In der App liest Rust die Datei (Befehl import_mesh_data), sonst dieselbe Datei als WebAssembly (Befehl import_mesh).
 * Die Antwort sind die Dreiecke als Rohdaten (f32, little endian, 9 Werte je Dreieck); daraus wird das Modell.
 * Kaputte Dateien: Rust nennt nur die Fehler-Art (z. B. "badIndex line 3"), hier wird daraus die übersetzte Meldung –
 * nie Text aus der Datei.
 */
import { importInApp } from "./importRust.ts";
import { meshBody, meshFromPositions, positionsFromRaw, type StlMesh } from "../stlMesh.ts";
import { rustNowBin } from "../wasm/rustNow.ts";

/** wie OBJ_MAX_TRIANGLES in meshimport.rs */
const OBJ_MAX_TRIANGLES = 5_000_000;

type Tr = (key: string, params?: Record<string, string | number>) => string;

/** Fehler aus meshimport.rs → Meldung in der Sprache der Oberfläche (t aus i18n.ts wird übergeben, damit das hier
 * auch ohne Fenster in Tests läuft) */
export function meshErrorText(t: Tr, kind: "3mf" | "obj", e: string): string {
  const obj = /^(tooBigFile|tooMany|badNumber|badIndex|noVertices|noFaces)(?: line (\d+))?$/.exec(e);
  if (obj) return t("m3d.errObj." + obj[1], { line: Number(obj[2] ?? 0), n: OBJ_MAX_TRIANGLES.toLocaleString() });
  if (e === "noTriangles") return t("stl.errNoTriangles");
  const method = /^zip: method (\d+)$/.exec(e);
  if (method) return t("m3d.errZipMethod", { m: Number(method[1]) });
  if (/^(zip|inflate)\b/.test(e)) return t("m3d.errZip");
  return kind === "3mf" ? t("m3d.err3mf") : t("imp.error");
}

/** Modell aus Rust; wirft mit übersetzter Meldung */
export async function meshInRust(kind: "3mf" | "obj", file: Uint8Array): Promise<StlMesh> {
  const { t } = await import("../i18n/i18n");
  let raw: ArrayBuffer;
  if (importInApp()) {
    const { invoke } = await import("@tauri-apps/api/core");
    try { raw = await invoke<ArrayBuffer>("import_mesh_data", meshBody(kind, file)); }
    catch (e) { throw new Error(meshErrorText(t, kind, String(e))); }
  } else {
    const r = rustNowBin("import_mesh", meshBody(kind, file));
    if (!r) throw new Error(t("rust.missing"));
    if (typeof r.head?.err === "string") throw new Error(meshErrorText(t, kind, r.head.err));
    raw = r.body;
  }
  const pos = positionsFromRaw(raw);
  if (!pos) throw new Error(meshErrorText(t, kind, "noTriangles"));
  return meshFromPositions(pos, kind);
}
