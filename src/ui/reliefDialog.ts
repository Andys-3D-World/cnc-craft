/**
 * RELIEF-DIALOG (Fräse): aus einem Bild oder aus geschlossenen Konturen eine Reliefoberfläche machen.
 * Ablauf und 3D-Vorschau: src-ui/rlfh.rs, Formular: src-ui/relief.rs. „Weiter“ rechnet das volle Raster und öffnet den
 * normalen 3D-Fräsen-Dialog (cam3dDialog.ts): Schruppen, Schlichten, Simulation und Warnungen wie bei einem STL-Modell.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { isMill } from "../machineMode";
import { isClosedShape, shapeToPaths, MM_TO_PIXEL } from "../shapeTransform";
import { loadImage, toGray } from "../importers/imageTrace";
import { Viewer3D } from "../view3d/viewer3d";
import { lookOn } from "../view3d/look";
import { MATERIALS, materialView } from "../materialView";
import { openCam3D } from "./cam3dDialog";
import { fieldPreviewTris, fieldRange, gridFor } from "../relief/heightField.ts";
import { grayToField, resampleGray, DEFAULT_IMAGE_RELIEF } from "../relief/imageRelief.ts";
import { loopBounds, loopsToField } from "../relief/vectorRelief.ts";
import { buildRelief } from "../relief/reliefBuild.ts";
import { reliefBody, reliefFromRaw } from "../relief/reliefRust.ts";
import { importInApp } from "../importers/importRust";
import { loadRustUi } from "../rustUi";

function host() {
  return { t, keysWithPrefix, state, isMill, isClosedShape, shapeToPaths, MM_TO_PIXEL, loadImage, toGray, newViewer: (cv: HTMLCanvasElement) => new Viewer3D(cv),
    lookOn, MATERIALS, materialView, openCam3D, fieldPreviewTris, fieldRange, gridFor, grayToField, resampleGray, DEFAULT_IMAGE_RELIEF, loopBounds, loopsToField,
    buildRelief, reliefBody, reliefFromRaw, importInApp,
    invoke: async (cmd: string, body: Uint8Array) => (await import("@tauri-apps/api/core")).invoke<ArrayBuffer>(cmd, body) };
}

/** Bild als Relief (aus dem Import) */
export async function openReliefFromImage(name: string, bytes: Uint8Array, log: (s: string) => void) {
  await (await loadRustUi())?.relief_from_image(host(), name, bytes, log);
}

/** Ausgewählte geschlossene Formen als erhabenes Relief */
export function openReliefFromSelection(log: (s: string) => void) {
  void loadRustUi().then(ui => ui?.relief_from_selection(host(), log));
}
