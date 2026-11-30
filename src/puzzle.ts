/**
 * PUZZLE-GENERATOR: Schnittlinien für ein Puzzle – z. B. über ein graviertes Bild (Fenster: editor/puzzleGen.ts)
 *
 * Raster aus Spalten × Reihen; jede innere Kante bekommt eine Nase (Hals + runder Kopf), zufällig nach der einen
 * oder anderen Seite, etwas verschoben und verschieden groß, die Rasterpunkte leicht verrückt – so sieht jedes Teil
 * anders aus. Nachbarteile teilen sich dieselbe Kante, also passen sie immer genau. Die Form der Nase ist für
 * CNC Craft gezeichnet (Bézier-Kurven), Zufall mit Startwert (seed) – dasselbe seed gibt dasselbe Puzzle.
 * Umriss: Rechteck, Rechteck mit runden Ecken, Oval oder Herz; bei Oval/Herz enden die Linien knapp hinter dem Rand.
 *
 * Ergebnis: geschlossener Umriss + offene Linien (je eine pro Reihe/Spalte). Nur Geometrie (Tests: `npm test`).
 * Alles in mm, Y nach oben, unten links bei (0, 0).
 */
import { type ScoreLine, type XY } from "./nameConnect.ts";

export type PuzzleShape = "rect" | "rounded" | "oval" | "heart";
export const PUZZLE_SHAPES: PuzzleShape[] = ["rect", "rounded", "oval", "heart"];

export interface PuzzleOptions {
  w: number; h: number;   // Größe (mm)
  cols: number; rows: number;
  shape: PuzzleShape;
  tab: number;            // Nasengröße in % (60 … 140)
  jitter: number;         // Unregelmäßigkeit in % (0 … 100)
  seed: number;
}

export interface PuzzleResult { outline: XY[]; lines: ScoreLine[]; pieceW: number; pieceH: number }
