/**
 * 3D-MODELLE: STEP (zusätzlich zu STL; 3MF und OBJ liest Rust – meshRust.ts)
 *
 * STEP – exakte CAD-Geometrie (B-Rep). Umrechnung in Dreiecke mit OpenCascade als WebAssembly
 *        (occt-import-js, LGPL-2.1, Dateien in public/occt/). Läuft in einem eigenen Thread
 *        (Web Worker), damit das Fenster nicht einfriert; wird erst beim ersten STEP geladen.
 */
import { StlMesh, meshFromPositions } from "../stlLoader";
import { t } from "../i18n/i18n";

// =====================================================================
// STEP (OpenCascade als WebAssembly)
// =====================================================================

const OCCT_DIR = "/occt/";
/** Feinheit der Dreiecke: Bruchteil der Modellgröße und Winkel (rad) */
export const STEP_PARAMS = { linearUnit: "millimeter", linearDeflectionType: "bounding_box_ratio", linearDeflection: 0.0005, angularDeflection: 0.1 };

let worker: Worker | null = null;

function runInWorker(bytes: Uint8Array): Promise<Float32Array> {
  return new Promise((resolve, reject) => {
    try {
      if (!worker) worker = new Worker(OCCT_DIR + "cnc-step-worker.js");
    } catch (e) { reject(e); return; }
    const w = worker;
    const done = () => { w.onmessage = null; w.onerror = null; };
    w.onmessage = (ev: MessageEvent) => {
      done();
      if (ev.data && ev.data.ok) resolve(ev.data.positions as Float32Array);
      else reject(new Error(ev.data?.error === "read" ? t("m3d.errStep") : String(ev.data?.error || "STEP")));
    };
    w.onerror = (ev) => { done(); worker?.terminate(); worker = null; reject(new Error(ev.message || "worker")); };
    const copy = bytes.slice();
    w.postMessage({ buffer: copy, params: STEP_PARAMS }, [copy.buffer]);
  });
}

/** Ausweg, falls Web Worker nicht gehen: OpenCascade im Hauptfenster laden */
let occtMain: Promise<any> | null = null;
function loadOcctMain(): Promise<any> {
  if (occtMain) return occtMain;
  occtMain = new Promise((resolve, reject) => {
    const go = () => (window as any).occtimportjs({ locateFile: (p: string) => OCCT_DIR + p }).then(resolve, reject);
    if ((window as any).occtimportjs) { go(); return; }
    const s = document.createElement("script");
    s.src = OCCT_DIR + "occt-import-js.js";
    s.onload = go;
    s.onerror = () => { occtMain = null; reject(new Error(t("m3d.errOcct"))); };
    document.head.appendChild(s);
  });
  return occtMain;
}

function flatten(result: any): Float32Array {
  if (!result || !result.success) throw new Error(t("m3d.errStep"));
  let total = 0;
  for (const m of result.meshes) total += m.index.array.length;
  const pos = new Float32Array(total * 3);
  let o = 0;
  for (const m of result.meshes) {
    const P = m.attributes.position.array, I = m.index.array;
    for (let i = 0; i < I.length; i++) { const k = I[i] * 3; pos[o++] = P[k]; pos[o++] = P[k + 1]; pos[o++] = P[k + 2]; }
  }
  return pos;
}

export async function parseStep(bytes: Uint8Array): Promise<StlMesh> {
  let positions: Float32Array;
  try {
    positions = await runInWorker(bytes);
  } catch (e) {
    // Datei kaputt -> Fehler zeigen; Worker-Problem -> im Hauptfenster versuchen
    if (e instanceof Error && e.message === t("m3d.errStep")) throw e;
    const occt = await loadOcctMain();
    positions = flatten(occt.ReadStepFile(bytes, STEP_PARAMS));
  }
  // leere Datei: meist eine Baugruppe, deren Teile in eigenen STEP-Dateien liegen
  if (!positions.length) throw new Error(t("m3d.errStepEmpty"));
  return meshFromPositions(positions, "step");
}

/** Alle 3D-Formate */
export const MODEL_EXTENSIONS = ["stl", "3mf", "obj", "step", "stp"];
