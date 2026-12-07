/**
 * FANG (EINRASTEN): Die Maus springt auf Endpunkte, Mittelpunkte, Kreismitten, Viertelpunkte, Schnittpunkte,
 * Lot- und Tangentenpunkte (die beiden nur beim Zeichnen vom letzten Punkt aus) oder auf das Raster.
 * Gerechnet wird in Rust (src-ui/snapw.rs, Schnitt-/Lot-/Tangentenpunkte in snapgeom.rs); hier bleibt die Brücke.
 */
import { app, options, screenDist } from "./editorState";
import { MM_TO_PIXEL, Pt, shapeBounds, arcGeometry } from "../shapeTransform";
import { primXY, primsNear } from "./snapGeom";
import { rustNow } from "../wasm/rustNow";
import { rustUiNow } from "../rustUi";

export type SnapKind = "none" | "point" | "mid" | "center" | "quad" | "int" | "perp" | "tan" | "grid";

export interface SnapResult { x: number; y: number; kind: SnapKind; }

function host() {
  return { app, options, screenDist, MM: MM_TO_PIXEL, shapeBounds, arcGeometry, primsNear, primXY, rustNow };
}

/**
 * @param wx, wy      Mausposition in Welt-Pixeln
 * @param exclude     Formen, die ignoriert werden (z.B. die gerade verschobenen)
 * @param extra       zusätzliche Fangpunkte (z.B. bereits gesetzte Punkte der aktuellen Linie)
 * @param from        letzter gesetzter Punkt beim Zeichnen: dann auch Lot- und Tangentenpunkte
 */
export function snapPoint(wx: number, wy: number, exclude?: Set<string>, extra: Pt[] = [], from?: Pt): SnapResult {
  return rustUiNow()?.snap_point_rs(host(), wx, wy, exclude, extra, from) ?? { x: wx, y: wy, kind: "none" };
}

/** Richtung auf 15°-Schritte einrasten (für Shift beim Zeichnen) */
export function snapAngle(fromX: number, fromY: number, x: number, y: number, stepDeg = 15): Pt {
  return rustUiNow()?.snap_angle_rs(fromX, fromY, x, y, stepDeg) ?? { x, y };
}
