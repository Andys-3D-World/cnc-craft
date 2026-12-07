/**
 * MEHRERE BETTEN (wie die Druckplatten im Slicer)
 *
 * Ein Projekt kann mehrere Betten haben, auf der Zeichenfläche ist immer nur EIN Bett zu sehen.
 * Seine Formen liegen wie bisher in app().shapes – Zeichnen, Verschachteln, G-Code und Simulation
 * arbeiten also immer nur mit dem aktiven Bett. Die anderen Betten warten in ihrem eigenen Blatt.
 * Beim Wechseln wird getauscht (auch der Rückgängig-Verlauf, damit er nur im eigenen Bett wirkt).
 *
 * Gespeichert wird im Projekt: shapes = alle Formen hintereinander (ältere Versionen sehen so alles),
 * beds = [{ name, done, n, mode }] – n Formen je Bett in dieser Reihenfolge.
 *
 * Zustand, Leiste, Wechseln, Zweiseitig, Teilen und die Maus auf anderen Betten laufen in Rust (src-ui/bedst.rs).
 * Hier bleibt die Brücke zu den Modulen des Fensters.
 */
import { app, bedSizeMm, toWorld } from "./editorState";
import { isLight } from "../theme";
import { takeHistory, putHistory, checkpoint, checkpointTagged, setTagHook } from "./history";
import { solveConstraints } from "./dims";
import { markDirty } from "./projectDirty";
import { t } from "../i18n/i18n";
import { MM_TO_PIXEL, groupBounds, shapeBounds, translateShape, type Bounds } from "../shapeTransform";
import { tracePath } from "../render";
import { updateDimensionInputs } from "../uiInputs";
import { setStockBed, removeStockBed, hasUsedArea, newPlate } from "../stock";
import { cleanSetup, type Side, type TwoSidedSetup } from "../twoSided";
import { cleanSplit, type SplitSetup } from "../seamSplit";
import { stripLinks } from "../linkedCopies";
import { cleanChecked, refreshChecked } from "./linkRust";
import { getMachineMode, setMachineMode, MODE_CHANGED, MODE_ICON, type MachineMode } from "../machineMode";
import { rustOnly } from "../wasm/rustNow";
import { rustDraw } from "../ui/rustLists";
import { rustUiNow } from "../rustUi";

export interface BedPiece { of: string; name: string }
export interface SheetList { bed: number; hidden: boolean; side: Side | null; shapes: any[] }

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return {
    t, MM: MM_TO_PIXEL, MODE_CHANGED, MODE_ICON, app, bedSizeMm, toWorld, isLight, takeHistory, putHistory, checkpoint,
    checkpointTagged, setTagHook, solveConstraints, markDirty, groupBounds, shapeBounds, translateShape, tracePath,
    updateDimensionInputs, setStockBed, removeStockBed, hasUsedArea, newPlate, cleanSetup, cleanSplit, stripLinks, cleanChecked,
    refreshChecked, getMachineMode, setMachineMode, rustOnly, rustDraw,
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.bd_host(host()); }
  return u;
}

/** Set by main.ts: a job is running on the selected machine / type the connected machine was connected as */
export function setBedGuards(running: () => boolean, connected: () => MachineMode | null) { ui()?.bd_guards(running, connected); }
export function bedName(i?: number): string { return ui()?.bd_name(i) ?? ""; }
export function bedCount(): number { return ui()?.bd_count() ?? 1; }
export function activeBed(): number { return ui()?.bd_active() ?? 0; }
/** Machine type of a bed */
export function bedMode(i?: number): MachineMode { return ui()?.bd_mode(i) ?? getMachineMode(); }
/** Next bed after `from` with the same machine type (-1 = none: make a new one) – nesting never spills onto another machine */
export function nextBedSameMode(from?: number): number { return ui()?.bd_next_same(from) ?? -1; }
/** All shape lists of all beds and sides (the active bed live) */
export function linkLists(): any[][] { return ui()?.bd_link_lists() ?? [app().shapes, []]; }
/** All lists except the drawing on screen (originals may lie there) */
export function otherLists(): any[][] { return ui()?.bd_other_lists() ?? [[]]; }
/** All shape lists with their place; pieces of a split part are left out (they are made from their original) */
export function sheetLists(): SheetList[] { return ui()?.bd_sheet_lists() ?? []; }
/** Put new lists in place (same order as sheetLists()); changed beds lose their "done" mark */
export function replaceSheets(old: SheetList[], next: any[][], dirty: boolean[]) { ui()?.bd_replace_sheets(old, next, dirty); }
/** Einstellungen des Bettes (null = nie eingerichtet) */
export function bedSetup(i?: number): TwoSidedSetup | null { return ui()?.bd_setup(i) ?? null; }
/** Zweiseitig ist für das aktive Bett eingeschaltet */
export function twoSidedOn(): boolean { return !!ui()?.bd_two_on(); }
/** Welche Seite die Zeichenfläche zeigt (ohne Zweiseitig immer die Vorderseite) */
export function viewSide(): Side { return (ui()?.bd_view_side() ?? "front") as Side; }
/** Formen der verdeckten Seite des aktiven Bettes */
export function hiddenShapes(): any[] { return ui()?.bd_hidden() ?? []; }
/** Formen einer Seite des aktiven Bettes */
export function sideShapes(side: Side): any[] { return ui()?.bd_side_shapes(side) ?? app().shapes; }
/** Verdeckte Seite ersetzen (Kopieren/Verschieben auf die andere Seite); ihr Rückgängig-Verlauf beginnt neu */
export function setHiddenShapes(list: any[]) { ui()?.bd_set_hidden(list); }
/** Einstellungen des aktiven Bettes setzen. Wird Zweiseitig ausgeschaltet, zeigt die Zeichenfläche wieder die Vorderseite */
export function setBedSetup(two: TwoSidedSetup | null) { ui()?.bd_set_setup(two); }
/** Zeichenfläche auf die andere Seite umschalten (wie ein Bett-Wechsel: jede Seite hat ihr eigenes Rückgängig) */
export function showSide(side: Side, force = false) { ui()?.bd_show_side(side, force); }
/** Fugen des Bettes (null = dieses Bett ist kein geteiltes Original) */
export function bedSplit(i?: number): SplitSetup | null { return ui()?.bd_split(i) ?? null; }
/** Stück-Angabe des Bettes (null = kein Stück) */
export function bedPiece(i?: number): BedPiece | null { return ui()?.bd_piece(i) ?? null; }
/** Bett, das das Original zu dieser Aufteilung trägt (−1 = gibt es nicht mehr) */
export function splitSource(id: string): number { return ui()?.bd_split_source(id) ?? -1; }
/** Betten der Stücke einer Aufteilung */
export function pieceBeds(id: string): number[] { return ui()?.bd_piece_beds(id) ?? []; }
/** Fugen des aktiven Bettes setzen (null = Aufteilung entfernen; die Stück-Betten bleiben als normale Betten) */
export function setBedSplit(split: SplitSetup | null) { ui()?.bd_set_split(split); }
/** Stücke des aktiven Bettes (Original) auf ihre Betten legen. Gibt die Anzahl der Betten zurück */
export function applyPieces(id: string, list: { name: string; shapes: any[] }[]): number { return ui()?.bd_apply_pieces(id, list) ?? 0; }
/** Rahmen um alle Betten (für „Alles zeigen“) */
export function allBedsBounds(): Bounds { return ui()?.bd_all_bounds() ?? { minX: Infinity, minY: Infinity, maxX: -Infinity, maxY: -Infinity }; }
export function switchBed(i: number): boolean { return !!ui()?.bd_switch(i); }
export function addBed(): number { return ui()?.bd_add() ?? 0; }
export function removeBed(i: number) { ui()?.bd_remove(i); }
/** Formen (mit ihren ganzen Gruppen) vom aktiven Bett auf ein anderes legen – Lage bleibt gleich */
export function moveToBed(ids: string[], target: number): number { return ui()?.bd_move_to(ids, target) ?? 0; }
/** Formen eines Bettes (das aktive zählt live) */
export function bedShapes(i: number): any[] { return ui()?.bd_shapes(i) ?? app().shapes; }
/** Alle Formen aller Betten (zum Speichern, Werkzeuge/Ebenen im Projekt) */
export function allShapes(): any[] { return ui()?.bd_all_shapes() ?? app().shapes; }
export function bedsForSave(): { name: string; done: boolean; n: number; mode: MachineMode; twoSided?: TwoSidedSetup; split?: SplitSetup; piece?: BedPiece }[] {
  return ui()?.bd_for_save() ?? [];
}
/** Projekt geladen: Formen nach den Angaben in `list` auf die Betten verteilen. `fallback` = Typ für Betten ohne Angabe */
export function loadBeds(shapes: any[], list?: any, activeIdx?: any, fallback?: MachineMode) { ui()?.bd_load(shapes, list, activeIdx, fallback); }
/** Dateiname für G-Code: bei mehreren Betten mit Bett-Namen */
export function gcodeFileName(): string { return ui()?.bd_file_name() ?? "cnc-auftrag.gcode"; }
export function initBeds(onRedraw: () => void, onLog: (s: string) => void, onFit: () => void) { ui()?.bd_init(onRedraw, onLog, onFit); }
/** Leiste neu zeichnen – nur wenn sich etwas geändert hat (wird bei jedem Neuzeichnen aufgerufen) */
export function refreshBeds() { ui()?.bd_refresh(); }
/** Sprache gewechselt → Leiste neu */
export function relabelBeds() { ui()?.bd_relabel(); }
/** Andere Betten als Daten (Rust zeichnet, src-ui/beds.rs); null = ein Bett */
export function otherBedsLook(): { beds: { r: number[]; fill: string; edge: string; line: string; sx: number; sy: number; shapes: any[] }[]; labels: { t: string; c: string; x: number; y: number }[] } | null {
  return ui()?.bd_other_look() ?? null;
}
/** Wird nach dem normalen Zeichnen aufgerufen (main.ts) – nur bei mehr als einem Bett */
export function drawOtherBeds(ctx: CanvasRenderingContext2D) { ui()?.bd_draw_other(ctx); }
