/**
 * BEARBEITUNGEN DER AUSWAHL (rechte Seite, Reiter „Objekt“, nur Fräse)
 *
 *   1. erste Bearbeitung = die Form selbst (Bahn-Korrektur, Werkzeug, Frästiefe wie bisher – nur angezeigt)
 *   2. … weitere Bearbeitungen (shape.ops): Art, Werkzeug, Tiefe bzw. Fasenbreite, ✕ entfernen
 *   ＋ Bearbeitung hinzufügen
 * Änderungen gelten für alle ausgewählten Formen (sie bekommen dieselbe Liste) – oder mit „Gilt für“ nur für die
 * Formen einer Art, z. B. nur die Löcher eines Teils (Fase an den Löchern, nicht am Umriss).
 * Außerdem „Werkzeuge zuweisen“: je Bearbeitungsart ein Werkzeug für die ganze Zeichnung bzw. Auswahl.
 */
import { t } from "../i18n/i18n";
import { getTools, getTool, toolForShape, toolLabel } from "../toolLibrary";
import { CBORE_SCREWS, OP_KINDS, OpKind, extraOps } from "../ops";
import { type MillDir } from "../millDir";
import { fmtLenShort, unitName } from "../units";
import { drawOptions, rustDraw } from "./rustLists";
import { panelHtml } from "./panelTpl";
import { loadRustUi } from "../rustUi";

const MILL_DIRS: MillDir[] = ["", "climb", "conventional"];
/** Arten, bei denen die Fräsrichtung etwas bedeutet (Gewinde läuft immer im Gleichlauf, siehe threadMill.ts) */
const DIR_KINDS: OpKind[] = ["outside", "inside", "pocket", "chamfer"];

function state(): any { return (window as any).cncState; }
function selectedShapes(): any[] {
  const st = state();
  if (!st) return [];
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id) && s.type !== "image" && !s.keepOut);
}
const kindLabel = (k: string) => t("ops.kind." + k);
/** Texte der Liste für den Rust-Teil */
const OPS_TX = ["ops.firstTip", "ops.delTip", "ops.cw", "ops.cwTip", "ops.threadLen", "ops.threadLenTip", "ops.threadD", "ops.threadDTip",
  "ops.threadPitch", "ops.threadPitchTip", "ops.threadPasses", "ops.threadPassesTip", "ops.threadSpring", "ops.threadSpringTip",
  "ops.threadLeft", "ops.threadLeftTip", "ops.screw", "ops.screwTip", "ops.cboreD", "ops.cboreDTip", "ops.cboreDepthTip", "rp.depth",
  "rp.millDir", "rp.millDirTip"];
const modeOf = (s: any) => s.millingMode || "outside";

/** „Gilt für“: alle ausgewählten Formen oder nur die mit dieser ersten Bearbeitung */
let forKind = "all";
function targets(): any[] {
  const sel = selectedShapes();
  const only = sel.filter(s => modeOf(s) === forKind);
  return forKind !== "all" && only.length ? only : sel;
}

/** HTML für den Abschnitt im Reiter „Objekt“ */
// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function opsPanelHtml(): string {
  return panelHtml("opsPanel", t);
}

let lastSig = "";
let redrawFn: () => void = () => {};
let logFn: (s: string) => void = () => {};

export function initOpsPanel(redraw: () => void, log: (s: string) => void) {
  redrawFn = redraw;
  logFn = log;
  // Lesen der Zeilen, Klicks und „Werkzeuge zuweisen“ macht src-ui/opsw.rs; die Liste zeichnet refreshOps
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => logFn(s), redraw: () => redrawFn(),
    refresh: (f: boolean) => refreshOps(f), targets: () => targets(), extraOps: (s: any) => extraOps(s), screws: CBORE_SCREWS,
    setFor: (k: string) => { forKind = k; }, state: () => state(), opKinds: OP_KINDS, kindLabel, tools: () => getTools(),
    toolLabel: (tl: any) => toolLabel(tl), getTool: (id: string) => getTool(id),
  };
  void loadRustUi().then(ui => ui!.ops_panel_init(host));
}

/** Liste an die Auswahl anpassen (aus der Zeichenschleife – macht nur bei Änderungen etwas) */
export function refreshOps(force = false) {
  const list = document.getElementById("ops-list");
  if (!list) return;
  const sel = selectedShapes();
  // Arten in der Auswahl (z. B. 1 außen + 2 innen) → Auswahl „Gilt für“
  const kinds = new Map<string, number>();
  for (const s of sel) kinds.set(modeOf(s), (kinds.get(modeOf(s)) || 0) + 1);
  if (!kinds.has(forKind)) forKind = "all";
  const tg = targets();
  const s0 = tg[0];
  const sig = sel.map(s => s.id).join(",") + "|" + forKind + "|" + (s0 ? JSON.stringify([s0.millingMode, s0.toolId, s0.millingDepth, s0.ops]) : "") + "|" + getTools().length;
  if (!force && sig === lastSig) return;
  if (!force && list.contains(document.activeElement)) return; // nicht unter den Fingern neu zeichnen
  lastSig = sig;
  const forRow = document.getElementById("ops-for-row") as HTMLElement | null;
  const forSel = document.getElementById("ops-for") as HTMLSelectElement | null;
  if (forRow && forSel) {
    forRow.style.display = kinds.size > 1 ? "" : "none";
    drawOptions(forSel, [{ v: "all", l: t("ops.forAll", { n: sel.length }) },
      ...[...kinds.entries()].map(([k, n]) => ({ v: k, l: t("ops.forKind", { k: kindLabel(k), n }) }))]);
    forSel.value = forKind;
  }
  if (!s0) { list.innerHTML = ""; return; }
  const tools = getTools();
  const main = toolForShape(s0);
  const depth0 = typeof s0.millingDepth === "number" ? s0.millingDepth : -2;
  // die Liste zeichnet src-ui/jobw.rs; Lesen und Klicks macht src-ui/opsw.rs (data-del)
  rustDraw("mount_ops_list", list, {
    tx: Object.fromEntries(OPS_TX.map(k => [k, t(k)])),
    first: `${kindLabel(s0.millingMode || "outside")} · ${main ? toolLabel(main) : "–"} · ${fmtLenShort(Number(depth0), 3)} ${unitName()}`,
    rows: extraOps(s0).map(o => ({
      kind: o.kind,
      kinds: OP_KINDS.map(k => [k, kindLabel(k), k === o.kind]),
      tools: [["", t("ops.toolDefault"), false], ...tools.map(tl => [tl.id, toolLabel(tl), tl.id === o.toolId])],
      v: { cw: String(o.chamferW), depth: String(o.depth), td: String(o.threadD || 0), tp: String(o.threadPitch || 0), tn: String(o.threadPasses || 1), cd: String(o.cboreD) },
      spring: !!o.threadSpring, left: !!o.threadLeft,
      screws: CBORE_SCREWS.map(c => [c.id, c.d === o.cboreD && Math.abs(c.depth + o.depth) < 0.01]),
      dirs: DIR_KINDS.includes(o.kind) ? MILL_DIRS.map(d => [d, t("rp.millDir." + (d || "default")), d === (o.millDir || "")]) : [],
    })),
  });
  const scope = document.getElementById("ops-scope");
  if (scope) scope.textContent = tg.length > 1 ? t("ops.scope", { n: tg.length }) : "";
}
