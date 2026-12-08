/**
 * MATERIAL-PLATTE – Bedienung
 *
 *  - Abschnitt "Material-Platte" im Reiter Fräsen/Lasern/Plasma: Größe, Abstand, Anzeige,
 *    "Zeichnung als geschnitten markieren", "Letzte Markierung zurück", "Neue Platte"
 *  - Knopf "Auf freie Stelle" in der Werkzeugleiste: Auswahl automatisch in freien Bereich schieben
 *  - Abfrage beim Start / beim Wechsel der Maschinenart: "Liegt die Platte noch drauf?"
 *  - Nach einem Job an der Maschine: verbrauchte Fläche automatisch markieren
 * Abschnitt: src-ui/stockw.rs, Frage und freie Stelle: src-ui/stockh.rs; gerechnet wird in stock.ts.
 */
import { t } from "../i18n/i18n";
import {
  getStock, hasUsedArea, usedPercent, newPlate, undoLastMark, markFromGcode, cutWidthFor,
  setStockPose, newOwnPlate, resetPlate, findFreeSpot, stockOptions, saveStockOptions, drawStockPreview, plateSnapshot, loadPlateSnapshot
} from "../stock";
import { getMachineMode } from "../machineMode";
import { translateShape, groupBounds } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { checkpoint } from "../editor/history";
import { generateGcodeFull } from "../cam";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

function state(): any { return (window as any).cncState; }

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function stockSectionHtml(): string {
  return panelHtml("stockSection", t);
}

export function initStockPanel(redraw: () => void, log: (s: string) => void) {
  // den Abschnitt verdrahtet src-ui/stockw.rs; Rechnen, Speichern und Platzieren bleiben in stock.ts
  const host: any = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log, state, mode: getMachineMode,
    getStock, hasUsedArea, usedPercent, newPlate, undoLastMark, markFromGcode, cutWidthFor, setStockPose, newOwnPlate, resetPlate,
    plateSnapshot, loadPlateSnapshot, stockOptions, saveStockOptions, groupBounds, updateDimensionInputs, checkpoint, redraw,
    drawStockPreview, findFreeSpot, translateShape,
    gcode: (shapes: any[]) => generateGcodeFull(shapes, { preview: true }),
    place: () => rustUiNow()?.stock_place(host, redraw, log),
    ask: () => rustUiNow()?.stock_ask(host),
  };
  void loadRustUi().then(ui => ui!.stock_panel_init(host));
}
