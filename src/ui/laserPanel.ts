/**
 * LASER-BEDIENUNG RECHTS (wie das "Cuts / Layers"-Fenster in LightBurn)
 *
 *  - Umschalter Fräse / Laser / Plasma (ganz oben im rechten Panel)
 *  - Reiter "Objekt": Liste der Laser-Ebenen
 *      Klick auf eine Ebene: ausgewählte Formen kommen auf diese Ebene
 *                            (ohne Auswahl: wird Standard-Ebene für alle Formen ohne Ebene)
 *      ✎ bearbeiten, ▲▼ Reihenfolge (= Laser-Reihenfolge), ＋ neue Ebene
 *  - Reiter "Fräsen": Laser-Einstellungen (S-Max, M4/M3)
 */
import { t } from "../i18n/i18n";
import { rustDraw } from "./rustLists";
import {
  getLayers, activeLayer, setActiveLayer, layerForShape, getLayer, layerInfo,
  openLayerDialog, moveLayer, laserSettings, setLaserSettings
} from "../laserLayers";
import { getMachineMode, setMachineMode, MachineMode } from "../machineMode";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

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

let lastSig = "";

export function initLaserPanel(redraw: () => void) {
  // den Abschnitt verdrahtet src-ui/laserw.rs
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), mode: getMachineMode, setMode: (m: MachineMode) => setMachineMode(m),
    getLayer, openLayerDialog, moveLayer, setActiveLayer, settings: laserSettings, set: (p: any) => setLaserSettings(p),
    selected: selectedShapes, refresh: (f: boolean) => refreshLaserPanel(f), redraw,
  };
  void loadRustUi().then(ui => ui!.laser_panel_init(host));
}

/** Liste neu zeichnen, wenn sich Auswahl/Zuordnung geändert hat (aus der Zeichenschleife) */
export function refreshLaserPanel(force = false) {
  const list = document.getElementById("laser-layer-list");
  const st = state();
  if (!list || !st) return;
  if (getMachineMode() !== "laser" && !force) return;
  const sig = st.selectedShapeIds.join(",") + "|" + st.shapes.length + "|"
    + st.shapes.map((s: any) => s.laserLayerId || "").join(",") + "|" + (activeLayer?.id || "");
  if (!force && sig === lastSig) return;
  lastSig = sig;

  const shapes = selectedShapes();
  const selLayers = new Set(shapes.map(s => layerForShape(s)?.id));
  const counts = new Map<string, number>();
  for (const s of st.shapes) { const l = layerForShape(s); if (l) counts.set(l.id, (counts.get(l.id) || 0) + 1); }

  const layers = getLayers();
  // die Zeilen zeichnet src-ui/jobw.rs; Klicks verdrahtet src-ui/laserw.rs (data-layer-id, data-act)
  rustDraw("mount_layer_rows", list, {
    kind: "layer", up: t("laser.upTip"), down: t("laser.downTip"), edit: t("laser.editTip"),
    rows: layers.map(l => ({
      id: l.id, sel: selLayers.has(l.id), tip: t(shapes.length ? "laser.rowTipAssign" : "laser.rowTipDefault"), color: l.color,
      mark: l.mode !== "line" ? "▦" : "", name: l.name, def: activeLayer && activeLayer.id === l.id ? t("laser.default") : "",
      info: layerInfo(l), count: String(counts.get(l.id) || ""),
    })),
  });

  const scope = document.getElementById("laser-layer-scope");
  if (scope) scope.textContent = shapes.length ? t("laser.scopeSelection", { n: shapes.length }) : t("laser.scopeDefault");
}
