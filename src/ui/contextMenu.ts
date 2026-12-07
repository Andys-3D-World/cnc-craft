/**
 * RECHTSKLICK-MENÜ AUF DER ZEICHENFLÄCHE
 *
 * Auf einer Form (bzw. in der Auswahl): Ausschneiden, Kopieren, Einfügen, Duplizieren, Löschen, Gruppieren,
 * Reihenfolge, Drehen/Spiegeln, Ausrichten, In Pfad umwandeln, Verbinden, Laser-Ebene bzw. Bearbeitungsart,
 * Auswahl exportieren. Auf leerer Fläche: Einfügen, Importieren, Alles auswählen, Alles exportieren, Alles zeigen.
 *
 * Inhalt, Untermenüs, Tastatur und Platz: src-ui/ctxh.rs; die Zeilen zeichnet src-ui/menuw.rs. Die Einträge rufen
 * dieselben Befehle wie die Knöpfe (editor/commands.ts, data-cmd) – keine eigene Logik.
 * Öffnen: tools.ts merkt beim Rechtsklick, ob gerade nichts gezeichnet wird (live.menuOk), mouseEngine.ts zeigt es.
 */
import { t } from "../i18n/i18n";
import { icon } from "./icons";
import { app } from "../editor/editorState";
import { rustUiNow } from "../rustUi";
import { hitTest, clickSelect, selectedShapes, insideSelectionBox } from "../editor/selection";
import { commands, hasClipboard } from "../editor/commands";
import { runInSelection } from "../editor/genEdit";
import { checkpoint } from "../editor/history";
import { getLayers } from "../laserLayers";
import { isLaser, isMill, isPlasma } from "../machineMode";
import { refreshLaserPanel } from "./laserPanel";
import { EXPORT_FORMATS, exportDrawing, formatLabel } from "./exportMenu";
import { linkState } from "../editor/linked";
import { canReimport, knownSources } from "./reimportPanel";

function host() {
  return { t, icon, app, hitTest, clickSelect, selectedShapes, insideSelectionBox, commands, hasClipboard, runInSelection, checkpoint, getLayers,
    isLaser, isMill, isPlasma, refreshLaserPanel, EXPORT_FORMATS, exportDrawing, formatLabel, linkState, canReimport, knownSources };
}

export function initCanvasMenu(redraw: () => void, appendToConsole: (s: string) => void) {
  rustUiNow()?.ctx_init(redraw, appendToConsole);
}

/** alle Menüs zu */
export function closeMenus() {
  rustUiNow()?.ctx_close_menus();
}

/**
 * Rechtsklick auf der Zeichenfläche: Form unter der Maus auswählen (falls noch nicht ausgewählt) und das
 * passende Menü zeigen. sx/sy = Canvas-Pixel, wx/wy = Welt-Pixel
 */
export function openCanvasMenu(clientX: number, clientY: number, sx: number, sy: number, wx: number, wy: number) {
  rustUiNow()?.ctx_canvas_menu(host(), clientX, clientY, sx, sy, wx, wy);
}

/** Export-Formate unter einem Knopf zeigen (Datei-Leiste, Strg+E) */
export function openExportMenu(anchor: HTMLElement | null) {
  rustUiNow()?.ctx_export_menu(host(), anchor);
}
