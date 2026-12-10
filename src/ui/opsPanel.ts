/**
 * BEARBEITUNGEN DER AUSWAHL (rechte Seite, Reiter „Objekt“, nur Fräse)
 *
 *   1. erste Bearbeitung = die Form selbst (Bahn-Korrektur, Werkzeug, Frästiefe wie bisher – nur angezeigt)
 *   2. … weitere Bearbeitungen (shape.ops): Art, Werkzeug, Tiefe bzw. Fasenbreite, ✕ entfernen
 *   ＋ Bearbeitung hinzufügen
 * Änderungen gelten für alle ausgewählten Formen (sie bekommen dieselbe Liste) – oder mit „Gilt für“ nur für die
 * Formen einer Art, z. B. nur die Löcher eines Teils (Fase an den Löchern, nicht am Umriss).
 * Außerdem „Werkzeuge zuweisen“: je Bearbeitungsart ein Werkzeug für die ganze Zeichnung bzw. Auswahl.
 * Liste auffrischen: src-ui/opsh.rs, zeichnen: src-ui/jobw.rs, Klicks: src-ui/opsw.rs.
 */
import { t } from "../i18n/i18n";
import { getTools, getTool, toolForShape, toolLabel } from "../toolLibrary";
import { rustOnly } from "../wasm/rustNow";
import { fmtLenShort, unitName } from "../units";
import { panelHtml } from "./panelTpl";
import { loadRustUi, rustUiNow } from "../rustUi";

/** weitere Bearbeitungen einer Form, bereinigt (milljob.rs) */
const extraOps = (s: any): any[] => rustOnly("mill_ops", { ops: s?.ops ?? null }, "mill ops");
const kindLabel = (k: string) => t("ops.kind." + k);
/** was src-ui/opsh.rs braucht (merkt sich dort auch „Gilt für“ und die letzte Signatur) */
const H = { t, state: () => (window as any).cncState, getTools, toolForShape, toolLabel, extraOps, fmtLenShort, unitName };

/** HTML für den Abschnitt im Reiter „Objekt“ */
// HTML aus Rust (src-wasm/panels.rs)
export function opsPanelHtml(): string {
  return panelHtml("opsPanel", t);
}

let redrawFn: () => void = () => {};
let logFn: (s: string) => void = () => {};

export function initOpsPanel(redraw: () => void, log: (s: string) => void) {
  redrawFn = redraw;
  logFn = log;
  // Lesen der Zeilen, Klicks und „Werkzeuge zuweisen“ macht src-ui/opsw.rs; die Liste zeichnet refreshOps
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => logFn(s), redraw: () => redrawFn(),
    refresh: (f: boolean) => refreshOps(f), targets: () => rustUiNow()!.ops_targets(H), extraOps,
    setFor: (k: string) => rustUiNow()!.ops_set_for(H, k), state: () => H.state(), kindLabel, tools: () => getTools(),
    toolLabel: (tl: any) => toolLabel(tl), getTool: (id: string) => getTool(id),
  };
  void loadRustUi().then(ui => ui!.ops_panel_init(host));
}

/** Liste an die Auswahl anpassen (aus der Zeichenschleife – macht nur bei Änderungen etwas) */
export function refreshOps(force = false) {
  rustUiNow()?.ops_refresh(H, force);
}
