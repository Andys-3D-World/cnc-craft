/**
 * SCHABLONEN-STEGE – Fenster. Fenster, Vorschau und Übernahme liegen in Rust (src-ui/edtools2.rs),
 * die Stege rechnet stencilbridge.rs. Hier bleibt nur, was die Rust-Seite aus dem Programm braucht.
 */
import { app } from "./editorState";
import { selectedShapes } from "./selection";
import { livePreview } from "./livePreview";
import { createPolyline, MM_TO_PIXEL, shapeToPaths } from "../shapeTransform";
import { openToolPanel } from "../ui/toolPanel";
import { islandsInfo } from "../stencilBridge";
import { dialogCalc, rustOnly } from "../dialogCalc";
import { rustUiNow } from "../rustUi";
import { t } from "../i18n/i18n";

function host() {
  return { app, selectedShapes, shapeToPaths, MM_TO_PIXEL, islandsInfo, livePreview, dialogCalc, rustOnly, openToolPanel, createPolyline, t };
}

export function openStencilDialog(log: (s: string) => void, redraw: () => void, commit: () => void) {
  rustUiNow()?.stencil_open(host(), log, redraw, commit);
}
