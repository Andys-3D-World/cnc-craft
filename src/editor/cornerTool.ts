/**
 * WERKZEUGE „ECKE“ UND „VERLÄNGERN“: der Maus-Teil liegt in Rust (src-ui/cornertool.rs), gerechnet wird in snapgeom.rs
 * (über cornerOps.ts bzw. snap_check). Hier bleiben die Vorschau-Werte für die Überlagerung und was Rust braucht.
 *
 *  Ecke        Klick auf eine Ecke: nur diese wird verrundet (oder gefast). Radius und Fase in der Werkzeugleiste.
 *  Verlängern  Klick nahe am Ende einer offenen Linie: das Ende läuft geradeaus bis zur nächsten Form (gelb gestrichelt).
 */
import { app, options, screenDist } from "./editorState";
import { hitTest } from "./selection";
import { MM_TO_PIXEL, Pt, convertToPolyline, makeRectPoints, updatePolylineBounds } from "../shapeTransform";
import { extendTo, filletCorner, nearestCorner } from "./cornerOps";
import { primXY, primsNear } from "./snapGeom";
import { toolLog } from "./trimTool";
import { t } from "../i18n/i18n";
import { fmtLenU } from "../units";
import { readInRust } from "../importers/importRust";
import { rustUiNow } from "../rustUi";

export const cornerHover = {
  corner: null as Pt | null,      // Ecke unter der Maus
  piece: null as Pt[] | null,     // neue Rundung/Fase (Vorschau)
  ext: null as { a: Pt; b: Pt } | null // Verlängerung (Vorschau)
};

function host() {
  return {
    app, options, screenDist, hitTest, MM_TO_PIXEL, convertToPolyline, makeRectPoints, updatePolylineBounds, extendTo, filletCorner,
    nearestCorner, primXY, primsNear, toolLog, t, fmtLenU, readInRust, cornerHover
  };
}

export function cornerMove(world: Pt) { rustUiNow()?.corner_move(host(), world); }
/** true = es wurde etwas geändert */
export function cornerClick(world: Pt): Promise<boolean> { return rustUiNow()?.corner_click(host(), world) ?? Promise.resolve(false); }
export function extendMove(world: Pt) { rustUiNow()?.extend_move(host(), world); }
export function extendClick(world: Pt): Promise<boolean> { return rustUiNow()?.extend_click(host(), world) ?? Promise.resolve(false); }
