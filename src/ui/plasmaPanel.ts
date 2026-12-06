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
import { rustDraw } from "./rustLists";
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
import { loadRustUi } from "../rustUi";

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

let lastSig = "";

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

export function refreshPlasmaPanel(force = false) {
  const list = document.getElementById("plasma-cut-list");
  const st = state();
  if (!list || !st) return;
  if (getMachineMode() !== "plasma" && !force) return;
  const sig = st.selectedShapeIds.join(",") + "|" + st.shapes.length + "|"
    + st.shapes.map((s: any) => (s.plasmaCutId || "") + (s.plasmaOp || "")).join(",") + "|" + (activeCut?.id || "");
  if (!force && sig === lastSig) return;
  lastSig = sig;

  const shapes = selectedShapes();
  const selCuts = new Set(shapes.map(s => cutForShape(s)?.id));
  const counts = new Map<string, number>();
  for (const s of st.shapes) { const c = cutForShape(s); if (c) counts.set(c.id, (counts.get(c.id) || 0) + 1); }
  const cuts = getCuts();
  // die Zeilen zeichnet src-ui/jobw.rs; Klicks verdrahtet src-ui/plasmaw.rs (data-cut-id, data-act)
  rustDraw("mount_layer_rows", list, {
    kind: "cut", up: t("laser.upTip"), down: t("laser.downTip"), edit: t("plasma.editTip"),
    rows: cuts.map(c => ({
      id: c.id, sel: selCuts.has(c.id), tip: t(shapes.length ? "plasma.rowTipAssign" : "plasma.rowTipDefault"), color: c.color,
      mark: "", name: c.name, def: activeCut && activeCut.id === c.id ? t("laser.default") : "",
      info: cutInfo(c), count: String(counts.get(c.id) || ""),
    })),
  });
  const scope = document.getElementById("plasma-cut-scope");
  if (scope) scope.textContent = shapes.length ? t("plasma.scopeSelection", { n: shapes.length }) : t("plasma.scopeDefault");
  const opRow = document.getElementById("plasma-op-row"), opSel = document.getElementById("plasma-op") as HTMLSelectElement | null;
  if (opRow && opSel) {
    opRow.style.display = shapes.length ? "" : "none";
    const ops = new Set(shapes.map(plasmaOpOf));
    opSel.value = ops.size === 1 ? [...ops][0] : "";
  }
}
