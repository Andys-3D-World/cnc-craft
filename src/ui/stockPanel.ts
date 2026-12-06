/**
 * MATERIAL-PLATTE – Bedienung
 *
 *  - Abschnitt "Material-Platte" im Reiter Fräsen/Lasern/Plasma: Größe, Abstand, Anzeige,
 *    "Zeichnung als geschnitten markieren", "Letzte Markierung zurück", "Neue Platte"
 *  - Knopf "Auf freie Stelle" in der Werkzeugleiste: Auswahl automatisch in freien Bereich schieben
 *  - Abfrage beim Start / beim Wechsel der Maschinenart: "Liegt die Platte noch drauf?"
 *  - Nach einem Job an der Maschine: verbrauchte Fläche automatisch markieren
 */
import { t } from "../i18n/i18n";
import {
  getStock, hasUsedArea, usedPercent, newPlate, undoLastMark, markFromGcode, cutWidthFor,
  setStockPose, newOwnPlate, resetPlate, findFreeSpot, stockOptions, saveStockOptions, drawStockPreview, plateSnapshot, loadPlateSnapshot
} from "../stock";
import { getMachineMode, MachineMode } from "../machineMode";
import { translateShape, groupBounds } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { checkpoint } from "../editor/history";
import { generateGcodeFull } from "../cam";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

function state(): any { return (window as any).cncState; }
function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function stockSectionHtml(): string {
  return panelHtml("stockSection", t);
}

/** Knopf für die Werkzeugleiste */

const asked = new Set<MachineMode>();

export function initStockPanel(redraw: () => void, log: (s: string) => void) {
  // den Abschnitt verdrahtet src-ui/stockw.rs; Rechnen, Speichern und Platzieren bleiben hier
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log, state, mode: getMachineMode,
    getStock, hasUsedArea, usedPercent, newPlate, undoLastMark, markFromGcode, cutWidthFor, setStockPose, newOwnPlate, resetPlate,
    plateSnapshot, loadPlateSnapshot, stockOptions, saveStockOptions, groupBounds, updateDimensionInputs, checkpoint, redraw,
    gcode: (shapes: any[]) => generateGcodeFull(shapes, { preview: true }), place: () => placeSelection(redraw, log), ask: askIfNeeded,
  };
  void loadRustUi().then(ui => ui!.stock_panel_init(host));
}

function fmtDate(iso: string): string {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "";
  return d.toLocaleDateString() + " " + d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

/** Einmal pro Programmstart und Maschinenart: liegt die Platte noch drauf? */
function askIfNeeded() {
  const mode = getMachineMode();
  if (asked.has(mode)) return;
  asked.add(mode);
  if (!hasUsedArea(mode)) return;
  openPlateQuestion(mode);
}

export function openPlateQuestion(mode: MachineMode) {
  document.getElementById("stock-dialog-overlay")?.remove();
  const s = getStock(mode);
  const last = s.jobs[s.jobs.length - 1];
  const ov = document.createElement("div");
  ov.id = "stock-dialog-overlay";
  ov.className = "dlg-overlay";
  const askText = t("stock.askText", {
    mode: t("mode." + mode), w: s.w, h: s.h, p: usedPercent(s).toFixed(1),
    date: last ? fmtDate(last.date) : "–", label: last ? esc(last.label) : "–"
  });
  // das Gerüst zeichnet src-ui/jobdlg.rs (Übersetzungen mit <b>, der Name ist oben geschützt); Bild und Klicks bleiben hier
  rustUiNow()!.mount_plate_question(ov, JSON.stringify({ title: t("stock.askTitle"), text: askText, hint: t("stock.askHint"), keep: t("stock.keep"), fresh: t("stock.fresh") }));
  document.body.appendChild(ov);
  drawStockPreview(ov.querySelector("#stock-preview") as HTMLCanvasElement, mode);
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  (ov.querySelector("#stock-keep") as HTMLElement).onclick = () => { close(); window.dispatchEvent(new Event("cnc-redraw")); };
  (ov.querySelector("#stock-fresh") as HTMLElement).onclick = () => { newPlate(); close(); };
  setTimeout(() => (ov.querySelector("#stock-keep") as HTMLElement).focus(), 0);
}

/** Auswahl auf die nächste freie Stelle schieben */
async function placeSelection(redraw: () => void, log: (s: string) => void) {
  const st = state();
  const ids = new Set(st.selectedShapeIds);
  const sel = st.shapes.filter((s: any) => ids.has(s.id));
  if (!sel.length) { log(t("stock.placeSelectFirst")); return; }
  const others = st.shapes.filter((s: any) => !ids.has(s.id));
  const res = await findFreeSpot(sel, others);
  if (!res) { log(t("stock.placeNoRoom")); return; }
  sel.forEach((s: any) => translateShape(s, res.dx, res.dy));
  log(t("stock.placed", { n: sel.length }));
  redraw();
}
