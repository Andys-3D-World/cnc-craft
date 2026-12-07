/**
 * BEMASSUNG UND BEDINGUNGEN
 *
 * Abstandsmaß (Bedingung): hängt an der abhängigen Form als „cons“:
 *   { axis: "x" | "y", ref: Bezugsform-ID, rk/ok: Bezugspunkt an Bezugsform/eigener Form
 *     (x: "l" links, "c" Mitte, "r" rechts – y: "b" unten, "c" Mitte, "t" oben),
 *     value: Abstand (Welt-Pixel, eigener Punkt − Bezugspunkt), pos: Lage der Maßlinie, lastRef: zuletzt gesehener
 *     Bezugspunkt, force: beim nächsten Lösen sofort durchsetzen, center: „mittig“ (ohne Maßlinie) }
 *   Wird die BEZUGSFORM verschoben/verändert, wandert die abhängige Form (mit ihrer Gruppe) mit.
 *   Wird die ABHÄNGIGE Form selbst verschoben, passt sich nur der Wert an – nichts springt zurück.
 * Größenmaß: „dims“ an der Form: { axis: "x" | "y", pos } – zeigt Breite/Höhe, Doppelklick = neue Größe.
 * Maße werden mit dem Projekt gespeichert und sind Teil von Rückgängig.
 *
 * Werkzeug „Bemaßung“ (D): Form A anklicken, Form B anklicken (Ecke/Kante/Mitte rastet ein), dann die Maßlinie
 * platzieren – Maus seitlich = senkrechtes Maß, Maus darüber/darunter = waagerechtes Maß. Dieselbe Form zweimal =
 * Größenmaß. Maßzahl anklicken = auswählen (Entf löscht), Doppelklick auf die Zahl = Wert eingeben.
 *
 * Lösen, Anlegen, Zeichnen, Anklicken und das Eingabefeld laufen in Rust (src-ui/dimtool.rs). Hier bleibt der
 * gemeinsame Zustand (dimTool, dimSel), den auch die Maus-Logik liest, und die Brücke zu den Modulen des Fensters.
 */
import { app, toScreen } from "./editorState";
import { Pt, MM_TO_PIXEL, shapeBounds, translateShape, scaleShape, shapeToPaths, pointInPath, pathArea, convertToPolyline, updatePolylineBounds } from "../shapeTransform";
import { dimSide, pickSegment, Segment } from "./lineDim";
import { intersections } from "./trim";
import { editMathNow, okXY, pointsSummary } from "./editMathRust";
import { fmtLenShort, unitName } from "../units";
import { rustUiNow } from "../rustUi";

type KX = "l" | "c" | "r";
type KY = "b" | "c" | "t";
export interface Cons { axis: "x" | "y"; ref: string; rk: KX | KY; ok: KX | KY; value: number; pos: number; lastRef?: number; force?: boolean; center?: boolean }
export interface SizeDim { axis: "x" | "y"; pos: number }
/** Längenmaß an einer Linie („Linie bemaßen“): Punkt-Nummern, n = Punktzahl beim Anlegen (ändert sie sich, gilt das Maß nicht mehr) */
export interface LineDim { i: number; j: number; moves: number; n: number; off: number }
export interface DimRef { kind: "cons" | "size" | "line"; shapeId: string; idx: number }
export type LineDimPick = { seg: Segment; a: Pt; b: Pt; moved: Pt } | { why: "curve" | "text" | "image" };

export const dimSel = { cur: null as DimRef | null };
export const dimTool = {
  a: null as null | { s: any; k: { kx: KX; ky: KY }; pt: Pt },
  b: null as null | { s: any; k: { kx: KX; ky: KY }; pt: Pt },
  mouse: { x: 0, y: 0 } as Pt
};
/** Hat die letzte Längenänderung die Form sich selbst kreuzen lassen? (Hinweis in der Konsole) */
export let lastLineDimCrossed = false;

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return {
    MM: MM_TO_PIXEL, app, toScreen, shapeBounds, translateShape, scaleShape, shapeToPaths, pointInPath, pathArea, convertToPolyline,
    updatePolylineBounds, dimSide, pickSegment, intersections, editMathNow, okXY, pointsSummary, fmtLenShort, unitName, dimSel, dimTool,
    setCrossed: (v: boolean) => { lastLineDimCrossed = v; },
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.dim_host(host()); }
  return u;
}

/** Lösen (vor jedem Zeichnen, main.ts): true = etwas wurde verschoben */
export function solveConstraints(): boolean { return !!ui()?.dim_solve(); }
/** nächster der 9 Bezugspunkte (Ecken, Kantenmitten, Mitte) */
export function nearestAnchor(s: any, p: Pt): { kx: KX; ky: KY; pt: Pt } | null { return ui()?.dim_nearest(s, p) ?? null; }
/** Abstandsmaß: Form b hängt an Form a */
export function addDistance(a: any, ak: { kx: KX; ky: KY }, b: any, bk: { kx: KX; ky: KY }, axis: "x" | "y", pos: number) {
  ui()?.dim_add_distance(a, ak, b, bk, axis, pos);
}
export function addSize(s: any, axis: "x" | "y", pos: number) { ui()?.dim_add_size(s, axis, pos); }
/** Mittig fixieren: alle Teile außer der Bezugsform bleiben mittig darauf (x und y) */
export function centerOn(ref: any, others: any[]): number { return ui()?.dim_center_on(ref, others) ?? 0; }
/** Maßzahl unter der Maus (Bildschirm-Pixel) */
export function dimAt(sx: number, sy: number): DimRef | null { return ui()?.dim_label_at(sx, sy) ?? null; }
export function drawDims(ctx: CanvasRenderingContext2D) { ui()?.dim_draw(ctx); }
export function deleteDim(ref: DimRef): boolean { return !!ui()?.dim_delete(ref); }
/** Wert einer Maßzahl (mm) */
export function dimValue(ref: DimRef): number | null { return ui()?.dim_value_of(ref) ?? null; }
/** Neuen Wert (mm) setzen: Abstand → abhängige Form verschieben, Größe → Form skalieren */
export function setDimValue(ref: DimRef, mm: number): boolean { return !!ui()?.dim_set_value(ref, mm); }
/** Was träfe ein Klick? Nur gerade Stücke: Kurven mit Griffen, Texte und Bilder haben keine sinnvolle Einzelstrecke */
export function lineDimPick(s: any, at: Pt): LineDimPick | null { return ui()?.dim_line_pick(s, at) ?? null; }
/** Maß an der Linie anlegen (oder das vorhandene nehmen). Liefert die Maßzahl zum Bearbeiten */
export function addLineDim(s: any, at: Pt, offPx: number): DimRef | null { return ui()?.dim_add_line(s, at, offPx) ?? null; }
export function dimCancel() { const u = ui(); if (u) u.dim_cancel_tool(); else { dimTool.a = null; dimTool.b = null; } }
/** Form für die Bemaßung: Kontur unter der Maus, sonst die kleinste geschlossene Form, in der der Punkt liegt */
export function pickForDim(p: Pt, hit: any | null): any | null { return ui()?.dim_pick_for(p, hit) ?? hit; }
/** Klick im Bemaßungs-Werkzeug; hit = Form unter der Maus. Gibt true zurück, wenn ein Maß angelegt wurde */
export function dimClick(world: Pt, hit0: any | null): boolean { return !!ui()?.dim_click_at(world, hit0); }
/** Vorschau beim Anlegen */
export function drawDimPreview(ctx: CanvasRenderingContext2D) { ui()?.dim_preview(ctx); }
/** kleines Eingabefeld über der Maßzahl; done() danach (neu zeichnen, Verlauf) */
export function editDimValue(ref: DimRef, canvas: HTMLCanvasElement, done: () => void) { ui()?.dim_edit_value(ref, canvas, done); }
