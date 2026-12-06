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
  TOOLS_CHANGED, MillingTool
} from "../toolLibrary";
import { openToolDialog } from "./toolEditor";
import { orderToolGroups } from "../cam";
import { drawOptions, rustDraw, type SelOpt } from "./rustLists";
import { panelHtml } from "./panelTpl";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const DEFAULT = "__default__";
const MIXED = "__mixed__";

function state(): any {
  return (window as any).cncState;
}

function selectedShapes(): any[] {
  const st = state();
  if (!st) return [];
  const ids = new Set(st.selectedShapeIds);
  return st.shapes.filter((s: any) => ids.has(s.id));
}

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}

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

let lastSig = "";
/** Schalter „Rust“: Auswahlfeld, Klicks und Liste macht src-ui/toolpkw.rs */
let rustRefresh: ((force: boolean) => void) | null = null;

/** Einmal beim Start aufrufen (nachdem das rechte Panel gezeichnet ist) */
export function initToolPicker(redraw: () => void) {
  if (options.rust2d) {
    const host = {
      t, redraw: () => redraw(), getTools: () => getTools(), getTool: (id: any) => getTool(id), activeTool: () => activeTool,
      setActiveTool: (id: string) => setActiveTool(id), toolForShape: (s: any) => toolForShape(s), toolLabel: (tl: MillingTool) => toolLabel(tl),
      toolInfo: (tl: MillingTool) => toolInfo(tl), toolColor: (tl: MillingTool) => toolColor(tl), orderToolGroups: (l: any[]) => orderToolGroups(l),
      openToolDialog: (tl: MillingTool | null, done: (tl: MillingTool | null) => void) => openToolDialog(tl, done), toolsChanged: TOOLS_CHANGED,
    };
    void loadRustUi().then(ui => {
      if (ui?.tool_picker_init) rustRefresh = ui.tool_picker_init(host);
      else initToolPickerTs(redraw);
    });
    return;
  }
  initToolPickerTs(redraw);
}

function initToolPickerTs(redraw: () => void) {
  const sel = document.getElementById("cam-tool-select") as HTMLSelectElement | null;
  if (!sel) return;

  sel.addEventListener("change", () => {
    const v = sel.value;
    const shapes = selectedShapes();
    if (shapes.length) {
      if (v === MIXED) return;
      shapes.forEach(s => {
        if (v === DEFAULT) delete s.toolId;
        else s.toolId = v;
      });
      redraw();
    } else if (v !== DEFAULT && v !== MIXED) {
      setActiveTool(v);
    }
    sel.blur();
    refreshToolPicker(true);
  });

  // Restmaterial: zweites, kleineres Werkzeug für Ecken und enge Stellen (Taschen, Löcher)
  const rest = document.getElementById("cam-rest-select") as HTMLSelectElement | null;
  rest?.addEventListener("change", () => {
    if (rest.value === MIXED) return;
    selectedShapes().forEach(s => { if (rest.value) s.restToolId = rest.value; else delete s.restToolId; });
    rest.blur();
    refreshToolPicker(true);
    redraw();
  });

  document.getElementById("cam-tool-edit")?.addEventListener("click", () => {
    const tool = currentShownTool();
    if (tool) openToolDialog(tool, () => { refreshToolPicker(true); redraw(); });
  });

  document.getElementById("cam-tool-new")?.addEventListener("click", () => {
    openToolDialog(null, (tool) => {
      if (!tool) return;
      // Neues Werkzeug gleich benutzen: für die Auswahl, sonst als Standard
      const shapes = selectedShapes();
      if (shapes.length) shapes.forEach(s => { s.toolId = tool.id; });
      else setActiveTool(tool.id);
      refreshToolPicker(true);
      redraw();
    });
  });

  document.getElementById("cam-tool-summary")?.addEventListener("click", (e) => {
    const row = (e.target as HTMLElement).closest("[data-tool-id]") as HTMLElement | null;
    if (!row || !row.dataset.toolId) return;
    const id = row.dataset.toolId;
    const st = state();
    st.selectedShapeIds = st.shapes.filter((s: any) => toolForShape(s)?.id === id).map((s: any) => s.id);
    // zum Reiter "Objekt" wechseln, dort sieht man die Auswahl
    (document.querySelector('.rp-tab[data-rp="rp-object"]') as HTMLElement | null)?.click();
    redraw();
  });

  window.addEventListener(TOOLS_CHANGED, () => { refreshToolPicker(true); redraw(); });
  window.addEventListener("cnc-language-changed", () => refreshToolPicker(true));
  refreshToolPicker(true);
}

/** Werkzeug, das gerade im Feld steht (für ✎) */
function currentShownTool(): MillingTool | null {
  const shapes = selectedShapes();
  if (!shapes.length) return activeTool;
  const ids = new Set(shapes.map(s => toolForShape(s)?.id));
  if (ids.size !== 1) return null;
  return getTool([...ids][0] as string);
}

/**
 * Aktualisiert Auswahlfeld, Info und Auftragsliste. Wird aus der Zeichenschleife aufgerufen
 * und macht nur etwas, wenn sich Auswahl/Werkzeuge geändert haben.
 */
export function refreshToolPicker(force = false) {
  if (rustRefresh) { rustRefresh(force); return; }
  const st = state();
  const sel = document.getElementById("cam-tool-select") as HTMLSelectElement | null;
  if (!st || !sel) return;
  const shapes = selectedShapes();
  const sig = st.selectedShapeIds.join(",") + "|" + st.shapes.length + "|"
    + st.shapes.map((s: any) => (s.toolId || "") + (s.millingMode || "") + (s.restToolId || "")).join(",") + "|" + (activeTool?.id || "");
  if (!force && sig === lastSig) return;
  lastSig = sig;

  const tools = getTools();
  const def = activeTool;

  // ---- Auswahlfeld ----
  let value: string;
  let shown: MillingTool | null;
  const opts: SelOpt[] = [];
  if (shapes.length) {
    const own = new Set(shapes.map(s => (getTool(s.toolId) ? s.toolId : "")));
    if (own.size > 1) { value = MIXED; shown = null; }
    else { const only = [...own][0] as string; value = only || DEFAULT; shown = only ? getTool(only) : def; }
    if (value === MIXED) opts.push({ v: MIXED, l: t("tool.mixed"), dis: true });
    opts.push({ v: DEFAULT, l: t("tool.useDefault", { name: def ? toolLabel(def) : "–" }) });
  } else {
    value = def?.id || "";
    shown = def;
  }
  tools.forEach(tl => opts.push({ v: tl.id, l: toolLabel(tl) }));
  // Schalter „Rust“: Einträge zeichnet src-ui/jobw.rs
  drawOptions(sel, opts);
  sel.value = value;

  // ---- Restmaterial ----
  const rest = document.getElementById("cam-rest-select") as HTMLSelectElement | null;
  if (rest && shapes.length) {
    const ids = new Set(shapes.map(s => (getTool(s.restToolId) ? s.restToolId : "")));
    const rv = ids.size > 1 ? MIXED : [...ids][0] as string;
    drawOptions(rest, [
      ...(rv === MIXED ? [{ v: MIXED, l: t("tool.mixed"), dis: true }] : []),
      { v: "", l: t("tool.restNone") },
      ...tools.map(tl => ({ v: tl.id, l: toolLabel(tl) })),
    ]);
    rest.value = rv;
  }

  // ---- Info + Geltungsbereich ----
  const info = document.getElementById("cam-tool-info");
  if (info) info.textContent = shown ? toolInfo(shown) : t("tool.mixedInfo");
  const scope = document.getElementById("cam-tool-scope");
  if (scope) {
    scope.textContent = shapes.length
      ? t("tool.scopeSelection", { n: shapes.length })
      : t("tool.scopeDefault");
  }
  const sw = document.getElementById("cam-tool-swatch");
  if (sw) sw.style.background = shown ? toolColor(shown) : "conic-gradient(#ff9f43 0 33%, #c084fc 0 66%, #a3e635 0)";
  const edit = document.getElementById("cam-tool-edit") as HTMLButtonElement | null;
  if (edit) edit.disabled = !shown;

  renderSummary();
}

/** Werkzeuge im Auftrag (Reiter "Fräsen") */
function renderSummary() {
  const box = document.getElementById("cam-tool-summary");
  const st = state();
  if (!box || !st) return;
  const groups = orderToolGroups(st.shapes);
  if (rustDraw("mount_tool_summary", box, {
    none: t("tool.noShapes"),
    rows: groups.map(g => ({ id: g.tool ? g.tool.id : "", tip: g.tool ? t("tool.selectByTool") : null, color: g.tool ? toolColor(g.tool) : "var(--accent-color)", name: g.tool ? toolLabel(g.tool) : "–", count: t("tool.shapeCount", { n: g.shapes.length }) })),
    hint: groups.length > 1 ? t("tool.changesHint", { n: groups.length - 1 }) : "",
  })) return;
  if (!groups.length) { box.innerHTML = `<div class="tool-scope">${esc(t("tool.noShapes"))}</div>`; return; }
  box.innerHTML = groups.map((g, i) => `
    <div class="tool-sum-row" data-tool-id="${g.tool ? g.tool.id : ""}" ${g.tool ? `data-tip="${esc(t("tool.selectByTool"))}"` : ""}>
      <span class="tool-sum-n" style="background:${g.tool ? toolColor(g.tool) : "var(--accent-color)"}">${i + 1}</span>
      <span class="tool-sum-name">${esc(g.tool ? toolLabel(g.tool) : "–")}</span>
      <span class="tool-sum-count">${esc(t("tool.shapeCount", { n: g.shapes.length }))}</span>
    </div>`).join("")
    + (groups.length > 1 ? `<div class="tool-scope">⏸ ${esc(t("tool.changesHint", { n: groups.length - 1 }))}</div>` : "");
}
