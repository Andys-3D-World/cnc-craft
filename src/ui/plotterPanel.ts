/**
 * PLOTTER SECTION (right panel, machine type "Plotter") – settings, pen of the selected shapes, preview, save file
 *
 * All calculation is in Rust (src-tauri/src/plotter.rs, via plotterJob.ts). The fields are wired in src-ui/plotw.rs, the
 * rest of the section (result line, canvas preview, saving, ports, asking before sending) in src-ui/plotph.rs.
 * Browser preview: no Rust → the section says „only in the app“.
 * Sending to a cutting plotter over USB/serial (plotterSend.ts, plotsend.rs): only after the button and a yes in the
 * question; Stop here and in the job bar ends the sending after one small piece (then knife up). The Stop button is
 * wired right here to stopSend, so it never depends on the Rust part.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { isPlotter } from "../machineMode";
import { app, bedSizeMm } from "../editor/editorState";
import { MM_TO_PIXEL } from "../shapeTransform";
import { fmtLenU } from "../units";
import {
  plotterSettings, setPlotterSettings, plotterJob, askPlotter, plotterWarnTexts, plotterInApp, penOf, sendBlock, PLOTTER_CHANGED,
} from "../plotterJob";
import { sendSettings, setSendSettings, sendState, startSend, stopSend, initPlotterSend, PLOTTER_SEND_EVENT, listUsbPlotters, isUsbPort } from "../plotterSend";
import { listPorts } from "../machine";
import { askChoice } from "./unsavedDialog";
import { profiles } from "../machines/profiles";
import { rustDraw } from "./rustLists";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

/** Tab "Object": pen of the selected shapes (pen plotter only) */
// HTML aus Rust (src-wasm/panels.rs)
export function plotterPenHtml(): string {
  return panelHtml("plotterPen", t);
}

/** Tab "Job": the plotter settings and the output */
// HTML aus Rust (src-wasm/panels.rs)
export function plotterSettingsHtml(): string {
  return panelHtml("plotterSettings", t);
}

let hostObj: Record<string, unknown> | null = null;
/** Brücke zu Rust; erst beim ersten Gebrauch gebaut (die Profile kommen aus dem WebAssembly, das beim Laden der Datei noch fehlt) */
const host = () => hostObj ??= {
  t, isPlotter, app, bedSizeMm, K: MM_TO_PIXEL, fmtLenU, plotterSettings: () => plotterSettings, setPlotterSettings, plotterJob, askPlotter,
  plotterWarnTexts, plotterInApp, penOf, PLOTTER_CHANGED, sendBlock, sendSettings: () => sendSettings, setSendSettings, sendState, startSend,
  initPlotterSend, PLOTTER_SEND_EVENT, listUsbPlotters, isUsbPort, listPorts, askChoice, PROFILES: profiles(), rustDraw, save, writeFile,
};

export function initPlotterPanel(redraw: () => void, log: (s: string) => void) {
  // Stopp zuerst und ohne Rust
  document.getElementById("plt-send-stop")?.addEventListener("click", () => stopSend());
  const now = rustUiNow();
  if (now) now.plot_init(host(), redraw, log);
  else void loadRustUi().then(ui => ui!.plot_init(host(), redraw, log));
}

/** after every paint: pen field follows the selection */
export function refreshPlotterPanel() {
  rustUiNow()?.plot_refresh();
}

/** Canvas: the computed path (knife path with swivel loops) over the shapes; pen-up moves dashed */
export function drawPlotterPreview(ctx: CanvasRenderingContext2D) {
  rustUiNow()?.plot_preview(ctx);
}
