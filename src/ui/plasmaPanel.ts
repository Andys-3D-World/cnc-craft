/**
 * PLASMA-BEDIENUNG RECHTS
 *
 *  - Reiter "Objekt": Liste der Plasma-Schnitte (wie die Laser-Ebenen)
 *      Klick: ausgewählte Formen bekommen diesen Schnitt (ohne Auswahl: Standard-Schnitt)
 *      Doppelklick / ✎: bearbeiten, ▲▼ Reihenfolge, ＋ neuer Schnitt
 *    Die Bahn-Korrektur (außen/innen/auf Linie) kommt vom Fräsen und gilt auch hier.
 *  - Reiter "Plasma": Maschinen-Einstellungen (Sicherheitshöhe, Z-Achse, Abtasten, Überlauf)
 *    und Höhenregelung (THC: keine / externe Box über M8/M7 / grblHAL-Plugin),
 *    Anti-Dive und kleine Löcher (ohne THC, langsamer)
 */
import { t } from "../i18n/i18n";
import {
  getCuts, activeCut, setActiveCut, cutForShape, getCut, cutInfo, openCutDialog, moveCut,
  plasmaSettings, setPlasmaSettings
} from "../plasmaCuts";
import { getMachineMode } from "../machineMode";
import { PLASMA_OPS, plasmaOpOf } from "../plasmaSpot";
import { checkpoint } from "../editor/history";
import { addPierces, loadPierces, resetPierces, setPierceLimit } from "../pierceCount";
import { ruleNow } from "../ruleCheckRust";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

function state(): any { return (window as any).cncState; }
function selectedShapes(): any[] {
  const st = state();
  if (!st) return [];
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id));
}

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function plasmaCutsHtml(): string {
  return panelHtml("plasmaCuts", t);
}

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function plasmaSettingsHtml(): string {
  return panelHtml("plasmaSettings", t);
}

/** was src-ui/layerh.rs zum Auffrischen braucht (merkt sich dort auch die letzte Signatur) */
const H = { t, state, mode: getMachineMode, items: getCuts, active: () => activeCut, forShape: cutForShape, info: cutInfo, opOf: plasmaOpOf };

export function initPlasmaPanel(redraw: () => void, log: (s: string) => void = () => {}) {
  // den Abschnitt verdrahtet src-ui/plasmaw.rs (Liste, Einstellungen, THC, Einstiche)
  const host = {
    settings: plasmaSettings, set: (p: any) => setPlasmaSettings(p), t: (k: string, v?: Record<string, string | number>) => t(k, v), log, redraw,
    refresh: (f: boolean) => refreshPlasmaPanel(f), selected: selectedShapes, getCut, openCutDialog, moveCut, setActiveCut, ops: PLASMA_OPS, checkpoint,
    loadPierces, addPierces, resetPierces, setPierceLimit,
    countPierces: (lines: string[], from: number, to: number, most: number) =>
      ruleNow(["countPierces", lines, from, to], 0, r => Number.isInteger(r) && r >= 0 && r <= most),
  };
  void loadRustUi().then(ui => ui!.plasma_panel_init(host));
}

/** Liste neu zeichnen, wenn sich Auswahl/Zuordnung geändert hat (aus der Zeichenschleife); rechnet src-ui/layerh.rs */
export function refreshPlasmaPanel(force = false) {
  rustUiNow()?.plasma_refresh(H, force);
}
