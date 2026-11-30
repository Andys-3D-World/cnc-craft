/**
 * 3D-STECKANHÄNGER: zwei gleiche Teile, über Kreuz ineinander gesteckt (Fenster: editor/slotOrnamentGen.ts)
 *
 * Teil A hat einen Schlitz von oben bis zur Mitte, Teil B von unten bis zur Mitte – zusammengesteckt stehen sie im
 * rechten Winkel und ergeben eine räumliche Figur. Schlitzbreite = Materialstärke + Spiel. Das Loch zum Aufhängen
 * sitzt oben in Teil B (dessen Spitze bleibt ganz). Umrisse aus dem Deko-Anhänger (Schneeflocke, Tanne, Stern, Ei, Kürbis …),
 * Verzierung als ausgeschnittene Motive mit Abstand zum Schlitz, wahlweise eine gravierte Zierlinie am Rand.
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben, Mitte bei x = 0.
 */
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine } from "./nameConnect.ts";
import { SEASON_SHAPES, type SeasonShape } from "./seasonShapes.ts";
import type { OrnamentDeco, OrnamentHanger } from "./ornament.ts";

export type SlotShape = "snowflake" | "tree" | "star" | "ball" | "bell" | "heart" | SeasonShape;
export const SLOT_SHAPES: SlotShape[] = ["snowflake", "tree", "star", "ball", "bell", "heart", ...SEASON_SHAPES];

export interface SlotOrnamentOptions {
  shape: SlotShape;
  size: number;      // Höhe (mm)
  points: number;    // Zacken beim Stern
  t: number;         // Materialstärke (mm)
  clear: number;     // Spiel im Schlitz (mm)
  hanger: OrnamentHanger;
  holeD: number;
  deco: OrnamentDeco;
  border: boolean;   // gravierte Zierlinie am Rand
}

export interface SlotPiece { cut: MultiPolygon; lines: ScoreLine[] }
export interface SlotResult { a: SlotPiece; b: SlotPiece; mid: number; slotW: number; w: number; h: number }
