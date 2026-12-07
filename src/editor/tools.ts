/**
 * ZEICHEN- UND BEARBEITUNGS-WERKZEUGE (Maus-Logik)
 *
 *  Auswahl (V)   klicken, Rahmen ziehen, Formen verschieben, an den Griffen skalieren/drehen
 *  Hand (H)      Ansicht verschieben (auch: mittlere Maustaste oder Leertaste gedrückt halten)
 *  Linie (L)     Punkt für Punkt, Shift = 15°-Schritte, Doppelklick/Enter = fertig
 *  Rechteck (R)  ziehen, Shift = Quadrat, Strg/Alt = von der Mitte
 *  Kreis (C)     erster Punkt = Mitte, dann Radius ziehen/klicken oder Ø tippen (echter Kreis)
 *  Ellipse (E)   von der Mitte aus ziehen, Shift = Kreis, Strg/Alt = von der Ecke
 *  Polygon (P)   von der Mitte ziehen, Ecken-Anzahl in den Werkzeug-Optionen
 *  Stern         von der Mitte ziehen, Zacken und Innenradius in den Werkzeug-Optionen
 *  Langloch      Rahmen ziehen, die kurzen Seiten werden Halbkreise
 *  Ring          von der Mitte ziehen, Wandstärke in den Werkzeug-Optionen
 *  Bogen (A)     Start, Ende, Wölbung
 *  Bogen Mitte   Mittelpunkt, Start, Ende; Strg/Alt = andere Richtung
 *  Text (T)      klicken -> Text-Dialog
 *  Messen (M)    ziehen -> Abstand und Winkel
 *  Stege setzen  Klick auf eine Kontur setzt einen Haltesteg, Klick auf einen Steg entfernt ihn
 *  Punkte (N)    Knoten und Tangenten bearbeiten, Kurve zeichnen (B) – siehe bezier.ts
 *  Bemaßung (D)  Abstands- und Größenmaße, die beim Verschieben mitgehen – siehe dims.ts
 *
 * Die Maus-Logik läuft in Rust (src-ui/drawtools.rs). Hier bleibt der gemeinsame Zustand (live, pick, lineDimHover),
 * den auch das Zeichnen und die Befehlszeile lesen, und die Brücke zu den Werkzeugen des Fensters.
 */
import { isLinked } from "../linkedCopies";
import { app, options, ToolName, toWorld, screenDist, fmtMm } from "./editorState";
import { snapPoint, snapAngle, SnapResult } from "./snap";
import {
  hitTest, clickSelect, boxSelect, selectedShapes, selectionBounds,
  handleAt, insideSelectionBox, HandleName, HANDLE_CURSORS
} from "./selection";
import {
  Pt, Bounds, MM_TO_PIXEL, cloneShape, translateShape, scaleShape, rotateShape,
  createPolyline, createCircle, createArc, makeRectPoints, makeEllipsePoints, makePolygonPoints, newId
} from "../shapeTransform";
import { updateDimensionInputs } from "../uiInputs";
import { openTextDialog, editTextGroup } from "./textTool";
import { openQrDialog } from "./qrTool";
import { openEngraveDialog } from "../raster/engraveDialog";
import { addLineDim, addSize, dimAt, dimSel, dimClick, dimCancel, dimTool, deleteDim, editDimValue, lastLineDimCrossed, lineDimPick } from "./dims";
import { nodeEdit, nodeDown, nodeMove, nodeUp, nodeDblClick, nodeDelete, ensureBez, penDown, penMove, penUp, penFinish, penCancel, pen, nodeTarget } from "./bezier";
import { t } from "../i18n/i18n";
import { unitName } from "../units";
import { outline, outlineFraction, autoFractions, cumulative } from "../tabs";
import { toolLog, trimClick, trimMouseMove } from "./trimTool";
import { cornerClick, cornerHover, cornerMove, extendClick, extendMove } from "./cornerTool";
import { conAfterMove, conAfterNodeMove, conAt, conClick, conDeleteSelected, conEdit, conMove, conPrompt, conReset, conSnapshot, conTool, valueInput } from "./constrainTool";
import { centerArc, CenterArc, ringInner } from "./drawShapes";
import { rustUiNow } from "../rustUi";
import { inputsNow, okPts } from "./inputsRust";
import { fieldsFor, lockPoint } from "./typedValues";
import { orthoPoint } from "./joinExplode";
import { closeTypedBox, openTypedBox, typedLock, typedOpen } from "./typedBox";

type Mode =
  | "idle" | "panning" | "pressSelect" | "moving" | "scaling" | "rotating" | "boxselect"
  | "dragDraw";

export const live = {
  mode: "idle" as Mode,
  screen: { x: 0, y: 0 },
  world: { x: 0, y: 0 },          // Cursor nach Fang (für Zeichenwerkzeuge)
  raw: { x: 0, y: 0 },            // Cursor ohne Fang
  snap: null as SnapResult | null,
  downScreen: { x: 0, y: 0 },
  downWorld: { x: 0, y: 0 },
  shift: false, alt: false, ctrl: false,
  spaceDown: false,

  // Auswahl-Aktionen
  originals: new Map<string, any>(),
  pressHit: null as any,
  moveDelta: { x: 0, y: 0 },
  handle: null as HandleName | null,
  anchor: { x: 0, y: 0 },
  handlePoint: { x: 0, y: 0 },
  startBounds: null as Bounds | null,
  center: { x: 0, y: 0 },
  angle: 0,
  boxStart: { x: 0, y: 0 },
  grabPoint: { x: 0, y: 0 },     // Punkt, der beim Verschieben einrastet

  // Zeichnen
  points: [] as Pt[],            // Linie: gesetzte Punkte / Bogen: Start & Ende
  dragStart: null as Pt | null,  // Rechteck/Ellipse/Polygon/Messen
  clickDraw: false,              // Rechteck & Co. mit Klick, Klick statt Ziehen (zweiter Klick setzt)
  measure: null as { a: Pt; b: Pt } | null,

  hover: null as any,
  label: "" as string,           // Info-Text an der Maus (Länge, Größe, Winkel)
  menuOk: false                  // Rechtsklick ohne laufende Zeichnung: Menü zeigen
};

/**
 * Punkt abholen (Befehlszeile: Verschieben, Kopieren, Drehen, Kreis): solange hook gesetzt ist, liefert ein Linksklick
 * den gefangenen Punkt an hook statt an das Werkzeug. from: Bezugspunkt (Gummiband in der Vorschau, Lot/Tangente)
 */
export const pick = {
  hook: null as null | ((p: Pt) => void),
  from: null as Pt | null,
  move: null as null | ((p: Pt) => void),  // Maus bewegt (z. B. Vorschau beim Versatz)
  lines: null as null | Pt[][],             // Vorschau-Linien (gelb gestrichelt)
  cancel: null as null | (() => void)       // Esc / anderes Werkzeug
};
export const lineDimHover = { pick: null as null | { a: Pt; b: Pt; moved: Pt } };

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return {
    t, MM: MM_TO_PIXEL, live, pick, lineDimHover, options, pen, nodeEdit, dimSel, dimTool, conTool, cornerHover, HANDLE_CURSORS, okPts,
    get lastLineDimCrossed() { return lastLineDimCrossed; },
    isLinked, app, toWorld, screenDist, fmtMm, snapPoint, snapAngle, hitTest, clickSelect, boxSelect, selectedShapes, selectionBounds,
    handleAt, insideSelectionBox, cloneShape, translateShape, scaleShape, rotateShape, createPolyline, createCircle, createArc,
    makeRectPoints, makeEllipsePoints, makePolygonPoints, newId, updateDimensionInputs, openTextDialog, editTextGroup, openQrDialog,
    openEngraveDialog, addLineDim, addSize, dimAt, dimClick, dimCancel, deleteDim, editDimValue, lineDimPick, nodeDown, nodeMove, nodeUp,
    nodeDblClick, nodeDelete, ensureBez, penDown, penMove, penUp, penFinish, penCancel, nodeTarget, unitName, outline, outlineFraction,
    autoFractions, cumulative, toolLog, trimClick, trimMouseMove, cornerClick, cornerMove, extendClick, extendMove, conAfterMove,
    conAfterNodeMove, conAt, conClick, conDeleteSelected, conEdit, conMove, conPrompt, conReset, conSnapshot, valueInput, centerArc,
    ringInner, inputsNow, fieldsFor, lockPoint, orthoPoint, closeTypedBox, openTypedBox, typedLock, typedOpen,
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.dt_host(host()); }
  return u;
}

/** Hinweis in der Statuszeile für jedes Werkzeug (übersetzt) */
export function toolHint(name: ToolName): string { return ui()?.dt_hint(name) ?? ""; }
export function initTools(canvas: HTMLCanvasElement, redraw: () => void) { ui()?.dt_init(canvas, redraw); }
export function currentTool(): ToolName { return (ui()?.dt_current_tool() ?? "select") as ToolName; }
export function setTool(name: ToolName) { ui()?.dt_set_tool(name); }
/** Bricht laufende Aktionen ab (Linie, Bogen, Ziehen) */
export function cancelCurrent() { ui()?.dt_cancel(); }
export function addShapes(shapes: any[]) { ui()?.dt_add_shapes(shapes); }
export function onMouseDown(e: MouseEvent, sx: number, sy: number) { ui()?.dt_down(e, sx, sy); }
export function onMouseMove(e: MouseEvent, sx: number, sy: number) { ui()?.dt_move(e, sx, sy); }
export function onMouseUp(e: MouseEvent, sx: number, sy: number) { ui()?.dt_up(e, sx, sy); }
export function onDoubleClick(_e: MouseEvent, sx: number, sy: number) { ui()?.dt_dbl(sx, sy); }
/** Gibt true zurück, wenn die Taste verarbeitet wurde */
export function onToolKey(e: KeyboardEvent): boolean { return !!ui()?.dt_key(e); }
export function updateCursor() { ui()?.dt_cursor(); }
export function measureText(a: Pt, b: Pt): string { return ui()?.dt_measure_text(a, b) ?? ""; }
/** Rechteck aus Ziehpunkt und Maus, mit Shift (quadratisch) und Strg/Alt (von der Mitte, bei der Ellipse von der Ecke) */
export function dragRect(): { x0: number; y0: number; x1: number; y1: number } { return ui()?.dt_drag_rect(); }
/** Stern-Vorschau/-Erzeugung: wie beim Polygon zeigt die erste Spitze zur Maus */
export function dragStarPoints(_check = false): Pt[] { return ui()?.dt_star_points() ?? []; }
export function dragSlotPoints(_check = false): Pt[] { return ui()?.dt_slot_points() ?? []; }
/** Bogen mit Mittelpunkt: nach Mitte und Start gesetzt, das Ende folgt der Maus */
export function previewCenterArc(): CenterArc | null { return ui()?.dt_center_arc() ?? null; }
/** Polygon-Vorschau/-Erzeugung aus Ziehpunkt und Maus */
export function dragPolygonPoints(): Pt[] { return ui()?.dt_polygon_points() ?? []; }
export function finishLine(close: boolean) { ui()?.dt_finish_line(close); }
/** Bezugspunkt für „@“ in der Befehlszeile: letzter Punkt der laufenden Zeichnung, null = es wird nichts gezeichnet */
export function drawingBase(): Pt | null { return ui()?.dt_drawing_base() ?? null; }
/** Wie ein Klick an Stelle p (Welt-Pixel) mit dem aktuellen Zeichenwerkzeug – für getippte Punkte. false = Werkzeug zeichnet nicht */
export function placePoint(p: Pt): boolean { return !!ui()?.dt_place_point(p); }
