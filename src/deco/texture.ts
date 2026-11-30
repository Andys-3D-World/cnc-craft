/**
 * FLÄCHENMUSTER (Zier-Fräsen, Laser-Gravur): eine Fläche mit Linien oder Punkten füllen – reine Geometrie
 * (Tests: tests/deco.test.ts). Koordinaten in mm. Die Fläche ist alles, was von einer ungeraden Zahl Konturen umschlossen ist
 * (Löcher bleiben frei). inset = Abstand vom Rand (mindestens der Fräser-Radius, sonst wird der Rand angeschnitten).
 */
import polygonClipping, { type MultiPolygon, type Polygon } from "polygon-clipping";
import { offsetArea, type XY } from "../joints.ts";

export interface Pt { x: number; y: number }
export type TextureKind = "lines" | "cross" | "diamond" | "waves" | "zigzag" | "brick" | "hex" | "scales" | "basket" | "rays" | "rings" | "dots" | "hammer";
export const TEXTURE_KINDS: TextureKind[] = ["lines", "cross", "diamond", "waves", "zigzag", "brick", "hex", "scales", "basket", "rays", "rings", "dots", "hammer"];
export interface TextureOpts { kind: TextureKind; spacing: number; angle: number; inset: number; seed: number }
export interface Texture { lines: { pts: Pt[]; closed: boolean }[]; dots: Pt[]; tooMany: boolean }

/** Fläche aus Konturen, um inset verkleinert */
export function regionOf(loops: Pt[][], inset: number): MultiPolygon {
  const rings = loops.filter(l => l.length >= 3).map(l => [[...l.map(p => [p.x, p.y] as XY), [l[0].x, l[0].y] as XY]] as Polygon);
  if (!rings.length) return [];
  const m = polygonClipping.xor(rings[0], ...rings.slice(1));
  return inset > 1e-6 ? offsetArea(m, -inset) : m;
}
