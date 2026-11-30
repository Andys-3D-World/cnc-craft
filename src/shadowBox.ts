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
import { type XY } from "./nameConnect.ts";
import { thinnestWeb } from "./genCheck.ts";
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

/** Schmalste Stelle zwischen zwei Ausschnitten einer Schicht (mm) */
const MIN_WEB = 1;
/** Kleinere Ausschnitte (mm²) würden nur als Krümel herausfallen */
const MIN_HOLE = 2;

/**
 * Kleine Ausschnitte, die zu nah an einem anderen liegen, füllen: Dazwischen stünde ein Steg, der bricht.
 * Füllen statt Wegschneiden: So bleibt die Schicht aus einem Stück und nichts fällt ab.
 */
export function fillCloseHoles(layer: MultiPolygon): MultiPolygon {
  const asPath = (r: XY[]) => ({ closed: true, pts: r.slice(0, -1).map(([x, y]) => ({ x, y })) });
  const size = (r: XY[]) => { let a = 0; for (let i = 0; i + 1 < r.length; i++) a += r[i][0] * r[i + 1][1] - r[i + 1][0] * r[i][1]; return Math.abs(a) / 2; };
  return layer.map(poly => {
    const [outer, ...holes] = poly;
    let kept = [...holes].sort((a, b) => size(a) - size(b));
    for (const h of [...kept]) {
      const others = kept.filter(o => o !== h);
      const close = [outer, ...others].some(o => thinnestWeb([asPath(h), asPath(o)], MIN_WEB) !== null);
      // der größte Ausschnitt ist das Fenster selbst: der bleibt immer
      if (others.length && (size(h) < MIN_HOLE || close)) kept = others;
    }
    return [outer, ...kept];
  });
}

/** Spiel im Schlitz (mm) */
export const SLOT_CLEAR = 0.15;
