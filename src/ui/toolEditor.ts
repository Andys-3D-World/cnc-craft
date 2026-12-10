/**
 * WERKZEUG-EDITOR – wie der Werkzeug-Dialog in Estlcam
 *
 *   - Art per Bild wählen: Schaftfräser, Kugelfräser, Torusfräser, V-Stichel, Fasenfräser,
 *     Senker, Bohrer, Anbohrer, Reibahle, Planfräser
 *   - Schneidenzahl, Spiral-Richtung, Schneidstoff, Maße passend zur Art, große Zeichnung mit Bemaßung
 *   - Schnittdaten (Drehzahl, Vorschub, Eintauchen, Zustellung) + Rechner nach Material
 *
 * Gezeichnet wird in src-ui/tooled.rs, Rechnungen und Ablauf des Reiters in src-ui/toolh.rs.
 * Benutzt an zwei Stellen:
 *   openToolDialog()  – Fenster (aus dem CAM-Bereich: ＋ / ✎)
 *   initToolPage()    – Reiter "Werkzeuge": Liste links, Editor rechts, Einstellungen
 */
import { RIGIDITIES, ROUTER_MODELS } from "../routerDial";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import {
  MillingTool, TOOL_TYPES, CONE_TYPES, cutDiameter, materialName, typeDefaults, typeGeom, MATERIALS,
  calcCutData, dialTextOk, routerDial, toolSettings, setToolSettings, getTools, getTool, addTool, updateTool, removeTool,
  duplicateTool, swapTools, activeTool, setActiveTool, toolNumber, toolColor, toolTypeName, fmt,
  sanitize, DEFAULT_PLUNGE, DEFAULT_RAMP, TOOLS_CHANGED
} from "../toolLibrary";
import { COATINGS, COATING_LABEL } from "../toolCoating";
import { openMaterialDb } from "./materialDbDialog";
import { loadNow } from "../calcOpsRust";
import { toolSideSvg, toolEndSvg, toolIconSvg, coneHeight } from "../toolGraphics";
import { fmtDia, fmtFeed, isInch } from "../units";

function host() {
  return { t, keysWithPrefix, parseDial: dialTextOk, RIGIDITIES, ROUTER_MODELS, TOOL_TYPES, CONE_TYPES, cutDiameter, materialName, TYPE_DEFAULTS: typeDefaults(), typeGeom,
    MATERIALS, calcCutData, routerDial, toolSettings, setToolSettings, getTools, getTool, addTool, updateTool, removeTool, duplicateTool, swapTools,
    activeTool: () => activeTool, setActiveTool, toolNumber, toolColor, toolTypeName, fmt, sanitize, DEFAULT_PLUNGE, DEFAULT_RAMP, TOOLS_CHANGED,
    COATINGS, COATING_LABEL, openMaterialDb, loadNow, toolSideSvg, toolEndSvg, toolIconSvg, coneHeight, fmtDia, fmtFeed, isInch };
}
/** gleich, wenn WebAssembly schon geladen ist – sonst nach dem Laden */
function withUi(f: (ui: any) => void) {
  const ui = rustUiNow();
  if (ui) f(ui);
  else void loadRustUi().then(u => { if (u) f(u); });
}

/**
 * Öffnet den Werkzeug-Dialog. Ohne Werkzeug = neues Werkzeug anlegen.
 * onDone bekommt das gespeicherte Werkzeug (oder null bei Abbruch/Löschen).
 */
export function openToolDialog(tool: MillingTool | null, onDone?: (tool: MillingTool | null) => void) {
  void loadRustUi().then(ui => ui?.tool_dialog_open(host(), tool, onDone));
}

/** Sprache gewechselt: Seite "Werkzeuge" komplett neu aufbauen */
export function renderToolTable() {
  withUi(ui => ui.tool_page_table(host()));
}

export function initToolPage() {
  withUi(ui => ui.tool_page_init(host()));
}
