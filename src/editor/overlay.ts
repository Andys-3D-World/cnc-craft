/**
 * ÜBERLAGERUNG: alles, was über die Formen gezeichnet wird, aber nicht zum
 * Werkstück gehört: Auswahlrahmen mit Griffen, Vorschau beim Zeichnen,
 * Fangpunkt-Markierung, Messlinie, Info-Text an der Maus, Statuszeile.
 *
 * Gezeichnet wird in Rust (src-ui/ovdraw.rs); hier nur die Brücke zu den Modulen des Fensters.
 */
import { app, toScreen, toWorld, fmtMm, options, bedSizeMm } from "./editorState";
import { live, pick, currentTool, toolHint, dragRect, dragPolygonPoints, dragSlotPoints, dragStarPoints, lineDimHover, measureText, previewCenterArc } from "./tools";
import { t } from "../i18n/i18n";
import { selectionBounds, selectionHandles, HANDLE_SIZE, selectedShapes } from "./selection";
import { shapeToPaths, makeEllipsePoints, makeRectPoints, arcGeometry, MM_TO_PIXEL } from "../shapeTransform";
import { berechne3PunktBogen } from "../arcEngine";
import { drawBezierOverlay } from "./bezier";
import { drawDims, drawDimPreview } from "./dims";
import { drawRotaryBand } from "../rotary";
import { isPlasma, isLaser } from "../machineMode";
import { livePreview } from "./livePreview";
import { trimHover } from "./trimTool";
import { cornerHover } from "./cornerTool";
import { drawConstraints } from "./constrainTool";
import { cutMark, hasCutSetting, MachineKind } from "../cutSetting";
import { unitName } from "../units";
import { drawLinkMarks } from "./linked";
import { rustUiNow } from "../rustUi";

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return {
    t, MM: MM_TO_PIXEL, HANDLE_SIZE, app, toScreen, toWorld, fmtMm, options, bedSizeMm, live, pick, currentTool, toolHint, dragRect,
    dragPolygonPoints, dragSlotPoints, dragStarPoints, lineDimHover, measureText, previewCenterArc, selectionBounds, selectionHandles,
    selectedShapes, shapeToPaths, makeEllipsePoints, makeRectPoints, arcGeometry, berechne3PunktBogen, drawBezierOverlay, drawDims,
    drawDimPreview, drawRotaryBand, isPlasma, isLaser, livePreview, trimHover, cornerHover, drawConstraints, cutMark, hasCutSetting,
    unitName, drawLinkMarks,
  };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.ovd_host(host()); }
  return u;
}

/** bar = false: ohne Statuszeile (Entwurf in 3D malt sie getrennt) */
export function drawOverlay(ctx: CanvasRenderingContext2D, canvas: HTMLCanvasElement, bar = true) { ui()?.ovd_draw(ctx, canvas, bar); }
export const machineKind = (): MachineKind => (ui()?.ovd_machine_kind() ?? "mill") as MachineKind;
export function drawStatusBar(ctx: CanvasRenderingContext2D, canvas: HTMLCanvasElement, tool: string) { ui()?.ovd_status_bar(ctx, canvas, tool); }
