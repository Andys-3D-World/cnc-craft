/**
 * RE-IMPORT A DRAWING – window and canvas (matching: reimportMatch.ts, applying: reimportApply.ts, reading: importManager.ts)
 *
 *  - which file: the one of the selection, else a list of the drawings in the project
 *  - window next to the canvas with what would happen: changed, new, gone, unclear, unchanged; every entry can be
 *    clicked (bed and shape are shown), kinds and placed parts can be switched off, unclear ones are assigned by hand
 *  - canvas: changed = orange (old dashed), new = green, gone = red, unclear = violet with numbered candidates
 *  - nothing is changed before "Update drawing"; that is one undo step on all beds
 *
 * Selection, window and canvas are a Rust part (src-ui/reimppw.rs); here only the data and the plan. File and layer
 * names are foreign text. Nothing here goes to the machine.
 */
import { t } from "../i18n/i18n";
import { app, toScreen } from "../editor/editorState";
import { activeBed, bedCount, bedName, bedSplit, pieceBeds, replaceSheets, sheetLists, showSide, switchBed, viewSide, type SheetList } from "../editor/beds";
import { selectedShapes } from "../editor/selection";
import { groupBounds, isClosedShape, shapeBounds, shapeToPaths, MM_TO_PIXEL } from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { isLinked } from "../linkedCopies";
import { fmtLenShort, fmtLenU, unitName } from "../units";
import { candidates, cleanImp, countKinds, type Plan } from "../reimportMatch";
import { defaultChoices, placedShape, type Choices } from "../reimportApply";
import { applyInRust } from "../reimportApplyRust";
import { reimportWithDialog, REIMPORT_EXTENSIONS } from "../importers/importManager";
import { noWindowCopy, readInRust } from "../importers/importRust";
import { openToolPanel } from "./toolPanel";
import { icon } from "./icons";
import { loadRustUi } from "../rustUi";

const extOf = (n: string) => (n.split(".").pop() || "").toLowerCase();

// =====================================================================
// WHICH DRAWING
// =====================================================================

/** Can this shape be updated from its file? */
export function canReimport(s: any): boolean {
  return !!s && typeof s.source === "string" && REIMPORT_EXTENSIONS.includes(extOf(s.source)) && candidates([s], s.source).length === 1;
}

/** Imported drawings of the project (file name, number of shapes, beds) */
export function knownSources(): { name: string; n: number; beds: number[] }[] {
  const m = new Map<string, { name: string; n: number; beds: number[] }>();
  for (const l of sheetLists()) for (const s of l.shapes) {
    if (!canReimport(s)) continue;
    let e = m.get(s.source);
    if (!e) { e = { name: s.source, n: 0, beds: [] }; m.set(s.source, e); }
    e.n++;
    if (!e.beds.includes(l.bed)) e.beds.push(l.bed);
  }
  return [...m.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** All shapes of a drawing (all beds and sides) */
export function shapesOf(source: string): any[] {
  return sheetLists().flatMap(l => candidates(l.shapes, source));
}

/** Command: choose the drawing (or take the one of the selection), then its file */
export function openReimport(log: (s: string) => void) {
  void rustReimport().then(r => r!.open(log));
}

// =====================================================================
// WINDOW
// =====================================================================

export interface ReimportInput {
  source: string;               // name the shapes carry
  name: string;                 // file that was chosen
  shapes: any[];                // shapes of the file in the file frame
  mesh: boolean;
  warnings: string[];
  log: (s: string) => void;
  redraw: () => void;
  asNew: () => void;            // import normally instead
}

/** Plan: nur noch Rust (reimport.rs, reimport_check – in der App über die Brücke, in der Vorschau als WebAssembly) */
async function makePlan(lists: SheetList[], file: any[], opt: { source: string; unit: "before" | "file"; tol?: number }): Promise<Plan> {
  const job = JSON.stringify({ kind: "plan", lists: lists.map(l => ({ shapes: l.shapes })), file, ...opt });
  return readInRust<Plan>("reimport_check", { job: JSON.parse(job) }, noWindowCopy("reimport_check"),
    { usable: p => Array.isArray(p?.items) && Array.isArray(p.clusters) && Array.isArray(p.fresh) && Array.isArray(p.openNew) && Number.isFinite(p.unitFactor) && Number.isFinite(p.grow) });
}

export async function openReimportPanel(o: ReimportInput) {
  return (await rustReimport())!.openPanel(o);
}

// =====================================================================
// CANVAS
// =====================================================================

/** Called after the normal drawing (main.ts); without an open window nothing happens */
export function drawReimport(ctx: CanvasRenderingContext2D) {
  rustReimp?.draw(ctx);
}

// =====================================================================
// RUST: Auswahl, Fenster und Zeichnen macht src-ui/reimppw.rs
// =====================================================================

let rustReimp: { open: (log: (s: string) => void) => void; openPanel: (o: ReimportInput) => Promise<void>; draw: (ctx: CanvasRenderingContext2D) => void } | null = null;

function rustReimport(): Promise<typeof rustReimp> {
  return loadRustUi().then(ui => {
    if (!rustReimp) rustReimp = ui!.reimport_init({
      t, K: MM_TO_PIXEL, app: () => app(), toScreen: (x: number, y: number) => toScreen(x, y),
      activeBed: () => activeBed(), bedCount: () => bedCount(), bedName: (b: number) => bedName(b), bedSplit: (b: number) => bedSplit(b),
      pieceBeds: (id: string) => pieceBeds(id), replaceSheets: (a: SheetList[], l: any[], c: boolean[]) => replaceSheets(a, l, c),
      sheetLists: () => sheetLists(), showSide: (s: any) => showSide(s), switchBed: (b: number) => switchBed(b), viewSide: () => viewSide(),
      selectedShapes: () => selectedShapes(), groupBounds: (l: any[]) => groupBounds(l), isClosedShape: (s: any) => isClosedShape(s),
      shapeBounds: (s: any) => shapeBounds(s), shapeToPaths: (s: any) => shapeToPaths(s), updateDims: () => updateDimensionInputs(null),
      isLinked: (s: any) => isLinked(s), fmtLenShort: (v: number, d: number) => fmtLenShort(v, d), fmtLenU: (v: number, d: number) => fmtLenU(v, d),
      unitName: () => unitName(), cleanImp: (v: any) => cleanImp(v), countKinds: (p: Plan) => countKinds(p), defaultChoices: (p: Plan) => defaultChoices(p),
      placedShape: (p: Plan, c: number, nu: number) => placedShape(p, c, nu),
      applyInRust: (l: any[][], p: Plan, c: Choices, src: string) => applyInRust(l, p, c, src),
      reimportWithDialog: (n: string) => { void reimportWithDialog(n); }, knownSources: () => knownSources(), canReimport: (s: any) => canReimport(s),
      makePlan: (l: SheetList[], f: any[], o: any) => makePlan(l, f, o), openToolPanel: (o: any) => openToolPanel(o),
      icon: (n: string, px: number) => icon(n as any, px), confirm: (s: string) => window.confirm(s),
    });
    return rustReimp;
  });
}
