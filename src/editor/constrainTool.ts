/**
 * WERKZEUG „BEDINGUNG“ (Rechnung in sketchSolve.ts / sketchsolve.rs)
 *
 * Art oben in der Leiste wählen, dann Strecke(n), Punkte oder Kreise anklicken:
 *   Waagerecht, Senkrecht            eine Strecke
 *   Parallel, Rechtwinklig, Winkel   zwei Strecken (Winkel: Wert eingeben)
 *   Gleich lang                      zwei Strecken oder zwei Kreise (gleicher Radius)
 *   Länge                            eine Strecke (Länge) oder ein Kreis (Durchmesser) – Wert eingeben
 *   Punkte verbinden                 zwei Punkte (Ecken, Linienenden, Kreismitten)
 *   Auf Linie/Kreis                  ein Punkt, dann eine Strecke oder ein Kreis
 *   Festhalten                       ein Punkt bleibt, wo er ist
 *   Tangential                       Strecke + Kreis oder zwei Kreise
 *   Gleiche Mitte                    zwei Kreise
 * Gespeichert an der Form (s.gcons, mit dem Projekt und Teil von Rückgängig).
 *
 * Anklicken, Lösen, Zeichen und das Eingabefeld laufen in Rust (src-ui/contool.rs). Hier bleibt der gemeinsame
 * Zustand (conTool), den auch die Maus-Logik und das Zeichnen lesen, und die Brücke zu den Modulen des Fensters.
 */
import { app, options, screenDist, toScreen } from "./editorState";
import { MM_TO_PIXEL, Pt, arcGeometry, convertToPolyline, makeRectPoints, shapeBounds, updatePolylineBounds } from "../shapeTransform";
import { CirRef, GCon, PtRef, SegRef, circumcircle, freedom, idsOf, satisfied, solve } from "./sketchSolve";
import { readInRust } from "../importers/importRust";
import { rustNow } from "../wasm/rustNow";
import { syncPoints } from "./bezier";
import { toolLog } from "./trimTool";
import { t } from "../i18n/i18n";
import { fmtLenShort, fmtLenU, isInch } from "../units";
import { typedAngle, typedLen } from "./typedValues";
import { rustUiNow } from "../rustUi";

export type ConKind = "h" | "v" | "par" | "perp" | "eq" | "len" | "ang" | "coin" | "on" | "fix" | "tan" | "conc";
export const CON_KINDS: ConKind[] = ["h", "v", "par", "perp", "eq", "len", "ang", "coin", "on", "fix", "tan", "conc"];
type Stored = GCon & { ns: Record<string, number> };
type Pick = { t: "seg"; ref: SegRef } | { t: "pt"; ref: PtRef } | { t: "cir"; ref: CirRef };

export const conTool = {
  picks: [] as Pick[],
  hover: null as null | { pick: Pick; a?: Pt; b?: Pt; p?: Pt; c?: Pt; r?: number },
  sel: null as null | { owner: string; idx: number }
};

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return {
    t, MM: MM_TO_PIXEL, conTool, options, app, screenDist, toScreen, arcGeometry, convertToPolyline, makeRectPoints, shapeBounds,
    updatePolylineBounds, circumcircle, freedom, idsOf, satisfied, solve, readInRust, rustNow, syncPoints, toolLog, fmtLenShort,
    fmtLenU, isInch, typedAngle, typedLen,
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.con_host(host()); }
  return u;
}

export function conReset() { conTool.picks = []; conTool.hover = null; }
if (typeof window !== "undefined") window.addEventListener("cnc-con-kind", conReset);

/** Kopie der Punktliste (zum Zurücksetzen, wenn das Nachrechnen nicht geht) */
export const conSnapshot = (s: any): Pt[] => ui()?.con_snapshot(s) ?? [];
export function allCons(): { owner: any; idx: number; c: Stored }[] { return ui()?.con_all() ?? []; }
export const hasCons = (id: string): boolean => !!ui()?.con_has(id);
export function conMove(world: Pt) { ui()?.con_move_at(world); }
/** Klick mit dem Werkzeug: true = Zeichnung geändert. ask: Wert-Eingabe an der Maus (Text, null = abgebrochen) */
export async function conClick(world: Pt, ask: (initial: string, done: (text: string | null) => void) => void): Promise<boolean> {
  return (await ui()?.con_click_at(world, ask)) ?? false;
}
/** Bedingung setzen und lösen. heavyIds: diese Formen bleiben eher stehen (die zuerst angeklickte) */
export async function addCon(c: GCon, heavyIds: string[]): Promise<boolean> { return (await ui()?.con_add(c, heavyIds)) ?? false; }
/** Nach dem Ziehen eines Punkts: die Bedingungen nachrechnen, der gezogene Punkt bleibt bei der Maus */
export function conAfterNodeMove(id: string, idx: number, prev: Pt[]) { ui()?.con_after_node(id, idx, prev); }
/** Nach dem Verschieben mit der Auswahl: verbundene Formen folgen (die verschobenen bleiben, wo sie hingelegt wurden) */
export function conAfterMove(ids: string[]): Promise<void> | null { return ui()?.con_after_moved(ids) ?? null; }
export function conAt(sx: number, sy: number): { owner: string; idx: number } | null { return ui()?.con_glyph_at(sx, sy) ?? null; }
export function drawConstraints(ctx: CanvasRenderingContext2D, tool: string) { ui()?.con_draw(ctx, tool); }
/** Text für die Statuszeile: was als Nächstes angeklickt wird */
export function conPrompt(): string { return ui()?.con_prompt_text() ?? ""; }
export function conDeleteSelected(): boolean { return !!ui()?.con_delete_sel(); }
/** Doppelklick auf ein Zeichen: Länge/Durchmesser/Winkel neu eingeben, sonst die Bedingung wieder herstellen */
export function conEdit(ref: { owner: string; idx: number }, ask: (initial: string, done: (text: string | null) => void) => void, done: () => void) {
  ui()?.con_edit_at(ref, ask, done);
}
/** kleines Eingabefeld an der Maus (Bildschirm-Koordinaten); done(null) = abgebrochen */
export function valueInput(clientX: number, clientY: number, initial: string, done: (text: string | null) => void) {
  ui()?.con_value_input(clientX, clientY, initial, done);
}
