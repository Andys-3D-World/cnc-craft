/**
 * WORTPLÄTTCHEN-ANHÄNGER: Namen als Buchstaben-Plättchen, wie ein kleines Kreuzworträtsel ineinander gelegt
 * (Fenster: editor/wordTilesGen.ts)
 *
 * Aufbau (drei Teile zum Aufeinanderkleben):
 *  - Grundplatte (rund oder eckig) mit Öse und Loch – hier liegen die Plättchen drauf
 *  - Rahmen: Ring am Rand + Fußteil mit welliger Oberkante, darin Familienname und Jahr (graviert)
 *  - Plättchen: Quadrate mit Buchstabe und kleiner Punktzahl – einzeln ausgeschnitten (Hilfslinien auf der
 *    Grundplatte zeigen, wo sie hinkommen) oder direkt auf die Grundplatte graviert
 *
 * Anordnung: das längste Wort waagerecht, dann immer das Wort an der Stelle, die das Ganze am kompaktesten hält.
 * Regeln wie beim Kreuzworträtsel: Wörter kreuzen sich nur an gleichen Buchstaben, sonst berühren sie sich nicht.
 * Mit „seed“ ≠ 0 wird unter gleich guten Stellen zufällig gewählt (andere Anordnung).
 *
 * Gerechnet wird nur in Rust (src-tauri/src/wordtiles.rs, der Umriss eines Plättchens über round_rect in ornament.rs); hier
 * bleiben Typen und Punktwerte. Alles in mm, Y nach oben, Mitte der Platte bei (0, 0).
 * Raster der Plättchen: x nach rechts, y nach UNTEN (Zeilen wie beim Lesen).
 */
import type { MultiPolygon } from "polygon-clipping";
import { type XY } from "./nameConnect.ts";
import { rustNow } from "./wasm/rustNow.ts";

export type Dir = "h" | "v";
export interface Placed { word: string; x: number; y: number; dir: Dir }
export interface TileLayout {
  cells: Map<string, string>;   // "x,y" → Zeichen
  placed: Placed[];
  unplaced: string[];           // Wörter ohne gemeinsamen Buchstaben – passen nicht ins Rätsel
  x0: number; y0: number; x1: number; y1: number; // belegte Zellen (einschließlich)
}

/** Punktwerte (wie bei den bekannten Brettspielen); ♥ und unbekannte Zeichen: keine Zahl */
export const POINTS: Record<"de" | "en", Record<string, number>> = {
  de: { A: 1, B: 3, C: 4, D: 1, E: 1, F: 4, G: 2, H: 2, I: 1, J: 6, K: 4, L: 2, M: 3, N: 1, O: 2, P: 4, Q: 10, R: 1, S: 1, T: 1,
    U: 1, V: 6, W: 3, X: 8, Y: 10, Z: 3, Ä: 6, Ö: 8, Ü: 6 },
  en: { A: 1, B: 3, C: 3, D: 2, E: 1, F: 4, G: 2, H: 4, I: 1, J: 8, K: 5, L: 1, M: 3, N: 1, O: 1, P: 3, Q: 10, R: 1, S: 1, T: 1,
    U: 1, V: 4, W: 4, X: 8, Y: 4, Z: 10 },
};
export const HEART = "♥";

export type TileShape = "round" | "rect";
export interface WordTileOptions {
  shape: TileShape;
  d: number;        // Durchmesser bzw. Breite (mm)
  frame: number;    // Breite des Rings (mm)
  footer: number;   // Höhe des Fußteils in % der Innenhöhe (15 … 40)
  holeD: number;    // Loch-Ø der Öse
}
export interface Box { x0: number; y0: number; x1: number; y1: number }
export interface Tile { ch: string; cx: number; cy: number; s: number }
export interface WordTileResult {
  back: MultiPolygon;   // Grundplatte mit Loch
  front: MultiPolygon;  // Rahmen: Ring + Fußteil, mit Loch
  textBox: Box;         // Platz für Familienname und Jahr im Fußteil
  tiles: Tile[];        // Mitte und Seitenlänge jedes Plättchens (auf der Grundplatte)
  holeAt: XY; holeR: number;
}

/** Lücke zwischen den Plättchen in Teilen der Seitenlänge */
export const TILE_GAP = 0.1;

let warned = false;
/** Umriss eines Plättchens (Quadrat mit leicht runden Ecken, round_rect in ornament.rs); ohne Antwort aus Rust null – dann wird nichts gelegt */
export function tileOutline(t: Tile): XY[] | null {
  const m = rustNow<MultiPolygon>("ornament_parts", { op: "roundRect", x0: t.cx - t.s / 2, y0: t.cy - t.s / 2, x1: t.cx + t.s / 2, y1: t.cy + t.s / 2, r: t.s * 0.08 });
  const ring = Array.isArray(m) && Array.isArray(m[0]) ? m[0][0] : undefined;
  if (Array.isArray(ring) && ring.length > 3) return ring.slice(0, -1) as XY[];
  if (!warned) { warned = true; console.warn("tileOutline: no usable answer from Rust (WebAssembly)"); }
  return null;
}
