/**
 * ZEICHNUNG EXPORTIEREN (Datei-Leiste ⤴, Strg+E, Rechtsklick → Exportieren)
 *
 * Auswahl (ohne Auswahl: alles) als SVG, DXF, PDF oder PLT speichern. Die Formen werden hier in neutrale
 * Elemente in mm umgewandelt (Y nach oben), das Schreiben macht vectorExport.ts.
 * Ebenen: Laser = Laser-Ebene (Name + Farbe), Fräse = Bearbeitungsart, Plasma = eine Ebene.
 * Gespeichert wird über den Dialog – den Pfad danach nie verändern (der Dialog gibt genau diesen frei).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { app } from "../editor/editorState";
import { loadRustUi, rustUiNow } from "../rustUi";
import { selectedShapes } from "../editor/selection";
import { MM_TO_PIXEL, arcGeometry, shapeToPaths } from "../shapeTransform";
import { layerForShape } from "../laserLayers";
import { isLaser, isPlasma } from "../machineMode";
import { modeColor } from "../render";
import { ExpItem, ExpResult, toSvg, toDxf, toPdf, toHpgl, curveItems } from "../vectorExport";
import { readInRust } from "../importers/importRust";

export type ExportFormat = "svg" | "dxf" | "pdf" | "plt";
export const EXPORT_FORMATS: ExportFormat[] = ["svg", "dxf", "pdf", "plt"];

const WRITERS: Record<ExportFormat, (items: ExpItem[]) => ExpResult> = { svg: toSvg, dxf: toDxf, pdf: toPdf, plt: toHpgl };
const NAMES: Record<ExportFormat, string> = { svg: "SVG", dxf: "DXF", pdf: "PDF", plt: "PLT / HPGL" };

/** Formen -> Export-Elemente (mm, Y oben) */
export function shapesToItems(allShapes: any[]): ExpItem[] {
  // src-ui/exportw.rs
  return rustUiNow()!.export_shape_items(exportHost(), allShapes);
}

/** Was der Rust-Teil braucht: Ebenen, Farben, Pfade, Kurven, Dialog und Schreiben */
function exportHost() {
  return {
    t, K: MM_TO_PIXEL, app: () => app(), selectedShapes: () => selectedShapes(), isLaser: () => isLaser(), isPlasma: () => isPlasma(),
    layerForShape: (s: any) => layerForShape(s), modeColor: (m: string | undefined) => modeColor(m), arcGeometry: (s: any) => arcGeometry(s),
    shapeToPaths: (s: any) => shapeToPaths(s), curveItems: (l: ExpItem[]) => curveItems(l), names: NAMES,
    save: (o: any) => save(o),
    write: (format: ExportFormat, raw: ExpItem[], items: ExpItem[]) => readInRust<ExpResult>("vector_export", { items: raw, format }, () => WRITERS[format](items),
      { usable: x => typeof x?.data === "string" && Number.isFinite(x.skippedImages ?? 0) }),
    writeFile: (p: string, text: string) => writeFile(p, new TextEncoder().encode(text)),
  };
}

export function formatLabel(f: ExportFormat): string {
  return t(`exp.${f}`);
}

/** Auswahl bzw. alles im gewählten Format speichern. all = true: immer alles */
export async function exportDrawing(format: ExportFormat, all: boolean, log: (s: string) => void) {
  const ui = await loadRustUi();
  return ui!.export_drawing(exportHost(), format, all, log);
}
