/**
 * WERKZEUG-AUSWAHL IM CAM-BEREICH (wie in Estlcam)
 *
 * Rechte Seite, Reiter "Objekt":
 *   - Formen ausgewählt  -> das gewählte Werkzeug gilt für diese Formen (shape.toolId)
 *   - nichts ausgewählt  -> das gewählte Werkzeug wird Standard-Werkzeug
 *                           (gilt für alle Formen ohne eigenes Werkzeug)
 *   - ＋ neues Werkzeug, ✎ Werkzeug bearbeiten – ohne den Reiter "Werkzeuge" zu öffnen
 *
 * Rechte Seite, Reiter "Fräsen":
 *   - Liste der Werkzeuge, die im Auftrag benutzt werden, in Fräs-Reihenfolge
 *     (Klick = alle Formen mit diesem Werkzeug auswählen)
 */
import { t } from "../i18n/i18n";
import {
  getTools, getTool, activeTool, setActiveTool, toolForShape, toolLabel, toolInfo, toolColor,
  TOOLS_CHANGED, type MillingTool
} from "../toolLibrary";
import { openToolDialog } from "./toolEditor";
import { orderToolGroups } from "../cam";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

/** HTML für den Abschnitt im Reiter "Objekt" */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function toolPickerHtml(): string {
  return panelHtml("toolPicker", t);
}

/** HTML für den Abschnitt im Reiter "Fräsen" */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function toolSummaryHtml(): string {
  return panelHtml("toolSummary", t);
}

/** Auswahlfeld, Klicks und Liste macht src-ui/toolpkw.rs */
let rustRefresh: ((force: boolean) => void) | null = null;

/** Einmal beim Start aufrufen (nachdem das rechte Panel gezeichnet ist) */
export function initToolPicker(redraw: () => void) {
  const host = {
    t, redraw: () => redraw(), getTools: () => getTools(), getTool: (id: any) => getTool(id), activeTool: () => activeTool,
    setActiveTool: (id: string) => setActiveTool(id), toolForShape: (s: any) => toolForShape(s), toolLabel: (tl: MillingTool) => toolLabel(tl),
    toolInfo: (tl: MillingTool) => toolInfo(tl), toolColor: (tl: MillingTool) => toolColor(tl), orderToolGroups: (l: any[]) => orderToolGroups(l),
    openToolDialog: (tl: MillingTool | null, done: (tl: MillingTool | null) => void) => openToolDialog(tl, done), toolsChanged: TOOLS_CHANGED,
  };
  void loadRustUi().then(ui => { rustRefresh = ui!.tool_picker_init(host); });
}

/**
 * Aktualisiert Auswahlfeld, Info und Auftragsliste. Wird aus der Zeichenschleife aufgerufen
 * und macht nur etwas, wenn sich Auswahl/Werkzeuge geändert haben.
 */
export function refreshToolPicker(force = false) {
  rustRefresh?.(force);
}
