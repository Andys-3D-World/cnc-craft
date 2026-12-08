/**
 * LASER-BEDIENUNG RECHTS (wie das "Cuts / Layers"-Fenster in LightBurn)
 *
 *  - Umschalter Fräse / Laser / Plasma (ganz oben im rechten Panel)
 *  - Reiter "Objekt": Liste der Laser-Ebenen
 *      Klick auf eine Ebene: ausgewählte Formen kommen auf diese Ebene
 *                            (ohne Auswahl: wird Standard-Ebene für alle Formen ohne Ebene)
 *      ✎ bearbeiten, ▲▼ Reihenfolge (= Laser-Reihenfolge), ＋ neue Ebene
 *  - Reiter "Fräsen": Laser-Einstellungen (S-Max, M4/M3)
 * Liste auffrischen: src-ui/layerh.rs, Zeilen zeichnen: src-ui/jobw.rs, Klicks: src-ui/laserw.rs.
 */
import { t } from "../i18n/i18n";
import {
  getLayers, activeLayer, setActiveLayer, layerForShape, getLayer, layerInfo,
  openLayerDialog, moveLayer, laserSettings, setLaserSettings
} from "../laserLayers";
import { getMachineMode, setMachineMode, MachineMode } from "../machineMode";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

function state(): any {
  return (window as any).cncState;
}
function selectedShapes(): any[] {
  const st = state();
  if (!st) return [];
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id));
}

/** Umschalter ganz oben im rechten Panel */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function modeSwitchHtml(): string {
  return panelHtml("modeSwitch", t);
}

/** Reiter "Objekt" im Laser-Modus */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function laserLayersHtml(): string {
  return panelHtml("laserLayers", t);
}

/** Reiter "Fräsen" im Laser-Modus */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function laserSettingsHtml(): string {
  return panelHtml("laserSettings", t);
}

/** was src-ui/layerh.rs zum Auffrischen braucht (merkt sich dort auch die letzte Signatur) */
const H = { t, state, mode: getMachineMode, items: getLayers, active: () => activeLayer, forShape: layerForShape, info: layerInfo };

export function initLaserPanel(redraw: () => void) {
  // den Abschnitt verdrahtet src-ui/laserw.rs
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), mode: getMachineMode, setMode: (m: MachineMode) => setMachineMode(m),
    getLayer, openLayerDialog, moveLayer, setActiveLayer, settings: laserSettings, set: (p: any) => setLaserSettings(p),
    selected: selectedShapes, refresh: (f: boolean) => refreshLaserPanel(f), redraw,
  };
  void loadRustUi().then(ui => ui!.laser_panel_init(host));
}

/** Liste neu zeichnen, wenn sich Auswahl/Zuordnung geändert hat (aus der Zeichenschleife); rechnet src-ui/layerh.rs */
export function refreshLaserPanel(force = false) {
  rustUiNow()?.laser_refresh(H, force);
}
