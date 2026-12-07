/**
 * ZWEISEITIG FRÄSEN – Bedienung (Rechnung: twoSided.ts, Programme: twoSidedJob.ts, Seiten je Bett: editor/beds.ts)
 *
 *  - Abschnitt „Zweiseitig fräsen“ im Reiter Fräsen: Einrichten, Seite zeigen, Auswahl auf die andere Seite
 *    kopieren/verschieben, Tiefe „durchfräsen“, beide Seiten prüfen
 *  - Fenster „Einrichten“: Rohteil, Wenderichtung, Z-Nullpunkt, Passstifte – mit Live-Vorschau auf der Zeichenfläche
 *  - Zeichenfläche: Rohteil, Wendelinie, Stifte und die andere Seite blass und gespiegelt
 *
 * Hier wird nichts an die Maschine geschickt. Ablauf, Statuszeile und Bild: src-ui/twoh.rs; Fenster und Knöpfe zeichnet
 * Rust (src-ui/twow.rs, twosidedw.rs).
 */
import { dropLinks } from "../editor/linked";
import { isLinked, unlinkShapes } from "../linkedCopies";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi, rustUiNow } from "../rustUi";
import { app, bedSizeMm } from "../editor/editorState";
import { bedSetup, hiddenShapes, setBedSetup, setHiddenShapes, showSide, sideShapes, twoSidedOn, viewSide } from "../editor/beds";
import { putHistory } from "../editor/history";
import { selectedShapes } from "../editor/selection";
import { makeCopies } from "../editor/commands";
import { isLight } from "../theme";
import { tracePath } from "../render";
import { MM_TO_PIXEL, cloneShape, groupBounds } from "../shapeTransform";
import * as toolLib from "../toolLibrary";
import { updateDimensionInputs } from "../uiInputs";
import { fmtLenShort, unitName } from "../units";
import { openToolPanel } from "./toolPanel";
import { cloneSetup, defaultPins, defaultSetup, flipLine, mirrorPoint, mirrorShape, remapBackShape, MAX_PINS, type Side, type TwoSidedSetup } from "../twoSided";
import { activeSetup, depthWarnings, partBoxes, pinWarnings, setThroughDepth } from "../twoSidedJob";
import { panelHtml } from "./panelTpl";

let redraw = () => {};
let log: (s: string) => void = () => {};

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function twoSidedSectionHtml(): string {
  return panelHtml("twoSidedSection", t);
}

/** was src-ui/twoh.rs braucht */
const H = {
  t, keysWithPrefix, log: (s: string) => log(s), redraw: () => redraw(), app, bedSizeMm, bedSetup, hiddenShapes, setBedSetup, setHiddenShapes, sideShapes,
  twoSidedOn, viewSide, putHistory, isLight, tracePath, MM_TO_PIXEL, cloneShape, groupBounds, getTools: toolLib.getTools, cutDiameter: toolLib.cutDiameter,
  get activeTool() { return toolLib.activeTool; }, fmtLenShort, unitName, openToolPanel, cloneSetup, defaultPins, defaultSetup, flipLine, mirrorPoint,
  mirrorShape, remapBackShape, MAX_PINS, activeSetup, depthWarnings, partBoxes, pinWarnings,
};

export function openTwoSidedDialog() {
  rustUiNow()?.two_sided_open(H);
}

/** Abschnitt auffrischen – wird bei jedem Neuzeichnen aufgerufen, tut nur etwas, wenn sich etwas geändert hat */
export function refreshTwoSided(force = false) {
  rustUiNow()?.two_sided_refresh(H, force);
}

export function initTwoSidedPanel(onRedraw: () => void, onLog: (s: string) => void) {
  redraw = onRedraw;
  log = onLog;
  // die Knöpfe verdrahtet src-ui/twosidedw.rs; Spiegeln, Kopieren und Prüfen rechnen weiter hier
  const host = {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), redraw: () => redraw(),
    refresh: (f: boolean) => refreshTwoSided(f), openDialog: () => openTwoSidedDialog(), showSide: (x: Side) => showSide(x),
    activeSetup: () => activeSetup(), selected: () => selectedShapes(), state: () => app(), cloneShape: (x: any) => cloneShape(x),
    makeCopies: (l: any[], off: number) => makeCopies(l, off), mirrorShape: (c: any, s: TwoSidedSetup) => mirrorShape(c, s),
    dropLinks: (l: any[]) => dropLinks(l), isLinked: (x: any) => isLinked(x), unlink: (l: any[]) => unlinkShapes(l),
    viewSide: () => viewSide(), hiddenShapes: () => hiddenShapes(), setHiddenShapes: (l: any[]) => setHiddenShapes(l),
    setThroughDepth: (l: any[]) => setThroughDepth(l), updateDims: () => updateDimensionInputs(null),
    pinWarnings: (s: TwoSidedSetup) => pinWarnings(s), depthWarnings: (s: TwoSidedSetup) => depthWarnings(s),
  };
  void loadRustUi().then(ui => ui!.two_sided_panel_init(host));
}

/** Wird nach dem normalen Zeichnen aufgerufen (main.ts) – ohne Zweiseitig passiert nichts */
export function drawTwoSided(ctx: CanvasRenderingContext2D) {
  rustUiNow()?.two_sided_draw(H, ctx);
}
