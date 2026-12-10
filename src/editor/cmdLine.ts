/**
 * BEFEHLSZEILE (wie in AutoCAD): Enter auf der leeren Zeichenfläche oder der Knopf in der Werkzeugleiste öffnet sie.
 * Die Zeile selbst ist ein Rust-Teil (src-ui/cmdl.rs), ihre Brücke zu den Zeichenwerkzeugen und Formen samt Strecken
 * ebenfalls (src-ui/cmdlhost.rs). Hier wird nur hineingereicht, was dafür gebraucht wird.
 */
import { t } from "../i18n/i18n";
import { isInch, fmtLenU } from "../units";
import { convertToPolyline, createCircle, makeRectPoints, rotateShape, scaleShape, shapeBounds, translateShape, updatePolylineBounds } from "../shapeTransform";
import { inBox, stretchPoints } from "./joinExplode";
import { pts as rustPts } from "./pathOpsRust";
import { readInRust } from "../importers/importRust";
import { syncPoints } from "./bezier";
import { app, options, saveOptions } from "./editorState";
import { addShapes, cancelCurrent, currentTool, drawingBase, finishLine, live, pick, placePoint, setTool } from "./tools";
import { selectedShapes } from "./selection";
import { commands, makeCopies } from "./commands";
import { rustUiNow } from "../rustUi";

export type CmdName =
  | "line" | "rect" | "circle" | "ellipse" | "polygon" | "star" | "slot" | "ring" | "arc" | "arcCenter" | "text" | "measure"
  | "move" | "copy" | "rotate" | "erase" | "undo" | "redo" | "offset" | "corner" | "chamfer" | "extend" | "extrude" | "body" | "join" | "explode" | "stretch" | "scale" | "ortho" | "trim" | "mirror" | "zoom" | "select" | "help";

function raw(redraw: () => void) {
  return {
    t, redraw, fmtLenU, currentTool, drawingBase, live, pick, setTool, cancelCurrent, finishLine, placePoint, selectedShapes, isInch,
    options, saveOptions, commands, createCircle, addShapes, makeCopies, translateShape, scaleShape, rotateShape, app, makeRectPoints,
    convertToPolyline, inBox, syncPoints, shapeBounds, rustPts, readInRust, stretchPoints, updatePolylineBounds,
  };
}

export function initCmdLine(redraw: () => void) { rustUiNow()?.cmdl_setup(raw(redraw)); }

export function toggleCmdLine() { rustUiNow()?.cmdl_toggle(); }
export function openCmdLine() { rustUiNow()?.cmdl_open(); }
/** Befehl von einem Knopf aus starten (Befehlszeile öffnet sich und fragt nach den Punkten) */
export function runCommand(cmd: CmdName) { rustUiNow()?.cmdl_run(cmd); }

