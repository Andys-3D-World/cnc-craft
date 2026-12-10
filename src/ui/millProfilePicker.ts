/**
 * MATERIAL-AUSWAHL IN DEN FRÄS-PARAMETERN (Reiter „Objekt“)
 *
 * Ein Klick wendet ein eigenes Profil oder ein Material aus der Datenbank auf die ausgewählten Formen an: Sie bekommen
 * eine Kopie der Werte (shape.cutData), das Werkzeug selbst bleibt unverändert. „Werte vom Werkzeug“ nimmt sie wieder weg.
 * Ablauf und Regeln: millProfiles.ts. Eingebaute Materialien werden je Form für ihr Werkzeug gerechnet (calcCutData).
 */
import { rustOnly } from "../wasm/rustNow";
import { t } from "../i18n/i18n";
import { MATERIALS, materialName, calcCutData, toolForShape, toolSettings, TOOLS_CHANGED, getTool, activeTool } from "../toolLibrary";
import { getMillProfiles, makeCutData, cleanCutData, MILL_PROFILES_CHANGED } from "../millProfiles";
import { openMaterialDb } from "./materialDbDialog";
import { fmtDia } from "../units";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

// HTML aus Rust (src-wasm/panels.rs)
export function millProfilePickerHtml(): string {
  return panelHtml("millProfilePicker", t);
}

/** Auswahlliste und Text anpassen – aus der Zeichenschleife, macht nur bei Änderungen etwas (src-ui/mprofw.rs) */
export function refreshMillProfilePicker(force = false) {
  rustRefresh?.(force);
}

/** Einmal beim Start (nachdem das rechte Panel gezeichnet ist) */
export function initMillProfilePicker(redraw: () => void) {
  // Liste, Text und Anwenden macht src-ui/mprofw.rs; die Werte rechnet weiter cutdata.rs
  const host = {
    t, redraw, profiles: () => getMillProfiles(), materials: () => MATERIALS, materialName: (id: string) => materialName(id),
    calcCutData: (tool: any, id: string) => calcCutData(tool, id, toolSettings), toolForShape: (s: any) => toolForShape(s),
    makeCutData: (tool: any, v: any, label: string, src: string) => makeCutData(tool, v, label, src, toolSettings),
    cleanCutData: (x: any) => cleanCutData(x), extraOps: (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops"), getTool: (id: string) => getTool(id), activeTool: () => activeTool,
    fmtDia: (d: number) => fmtDia(d), confirm: (s: string) => window.confirm(s), openDb: () => openMaterialDb(),
    ev: { profiles: MILL_PROFILES_CHANGED, tools: TOOLS_CHANGED },
  };
  void loadRustUi().then(ui => { rustRefresh = ui!.mill_profile_init(host); });
}

/** refresh aus src-ui/mprofw.rs */
let rustRefresh: ((force: boolean) => void) | null = null;
