/**
 * SCHATTENBOX / LICHTBOGEN: mehrere Schichten mit Landschaft hintereinander, Licht (LED) dahinter
 * (Fenster: editor/shadowBoxGen.ts)
 *
 * Aufbau von vorn nach hinten:
 *  - n Landschafts-Schichten: Rahmen (gleicher Umriss) + Landschaft unten im Fenster. Vorn große Bäume/Häuser tief
 *    unten, nach hinten kleiner und höher – so entsteht Tiefe. Fenster und Türen sind ausgeschnitten (Licht).
 *  - Grundplatte: voller Umriss, Himmel mit Sternen und Mond (graviert oder ausgeschnitten), optional Schleife oben
 *    und ein Loch fürs LED-Kabel.
 *  - Text (optional): vorn stehend – die Buchstaben stehen in der vordersten Schicht auf einem Steg von Rand zu Rand
 *    (je Zeile einer), im Himmel über der Landschaft – oder hinten auf die Grundplatte graviert.
 *  - Standfuß (optional): Platte mit Schlitzen; jede Schicht hat unten zwei Zapfen, die genau hineinpassen.
 *    Ohne Fuß werden die Schichten mit Abstandshaltern aufeinandergeklebt.
 * Umriss aus dem Weihnachtsschmuck (Glocke, Kugel, Bogen, Herz, Tannenbaum). Alles für CNC Craft gezeichnet.
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben; Umriss unten bei y = 0, Mitte bei x = 0.
 * Der Fuß wird von oben gesehen gezeichnet: x = Breite, y = Tiefe (0 = vorn).
 */
import type { MultiPolygon } from "polygon-clipping";
import { type ScoreLine } from "./nameConnect.ts";
import { type SceneKind } from "./landscape.ts";
import { type Theme } from "./themes.ts";

export type BoxShape = "arch" | "bell" | "ball" | "heart" | "tree" | "egg" | "pumpkin" | "ghost";
export const BOX_SHAPES: BoxShape[] = ["arch", "bell", "ball", "heart", "tree", "egg", "pumpkin", "ghost"];
export type Sky = "engrave" | "cut" | "none";

export interface ShadowBoxOptions {
  shape: BoxShape;
  h: number;          // Höhe des Umrisses (mm)
  layers: number;     // Landschafts-Schichten (2 … 5)
  frame: number;      // Rahmenbreite (mm)
  scene: SceneKind;   // trees / village / hills
  seed: number;
  sky: Sky;           // Sterne und Mond auf der Grundplatte
  bow: boolean;       // Schleife oben auf der Grundplatte
  stand: boolean;     // Standfuß mit Schlitzen
  t: number;          // Materialstärke (mm)
  gap: number;        // Abstand zwischen den Schichten im Fuß (mm)
  cable: boolean;     // Loch fürs LED-Kabel in der Grundplatte
  textPos?: "none" | "front" | "back"; // Text vorn stehend oder hinten graviert
  textLines?: number; // Anzahl Textzeilen (für die Stege)
  theme?: Theme;      // Himmel: Weihnachten = Sterne + Mondsichel, Halloween = Fledermäuse + Vollmond, Ostern = Schmetterlinge + Sonne …
}

export interface ShadowBoxResult {
  layers: MultiPolygon[];   // vorn → hinten, je ein Teil
  back: MultiPolygon;       // Grundplatte (Schnitt)
  backEngrave: MultiPolygon;
  foot: MultiPolygon;       // Standfuß von oben (leer ohne Fuß)
  tabs: { x: number; w: number }[]; // Zapfen (Mitte x, Breite) – gleich für alle Schichten
  slots: { y: number }[];   // Schlitze im Fuß: Vorderkante je Schicht (inkl. Grundplatte)
  w: number; h: number;     // Größe einer Schicht (ohne Zapfen/Schleife)
  backLines: ScoreLine[];   // Text in Einzellinien-Schrift (graviert)
  dropped: number;          // Text vorn: lose Teilchen (z. B. i-Punkte), die wegfallen
}

/** Spiel im Schlitz (mm) */
export const SLOT_CLEAR = 0.15;
