/**
 * ZAHNRAD-GENERATOR: Stirnräder mit Evolventen-Verzahnung zum Lasern oder Fräsen (Fenster: editor/gearGen.ts)
 *
 * Maße wie in der Mechanik üblich: Modul m, Zähnezahl z, Eingriffswinkel α (meist 20°).
 *   Teilkreis d = m·z, Grundkreis db = d·cos α, Kopfkreis da = d + 2m(1 + x), Fußkreis df = d − 2m(1,25 − x)
 *   (x = Profilverschiebung, Kopfspiel 0,25·m). Zahnflanken = Evolvente des Grundkreises; liegt der Fußkreis
 *   unter dem Grundkreis, geht die Flanke dort gerade (radial) bis zum Fuß.
 * Flankenspiel: der Zahn wird auf dem Teilkreis um die Hälfte des Spiels dünner – zwei Räder mit derselben
 * Einstellung haben zusammen genau das eingestellte Spiel.
 * Gegenrad (auf Wunsch): Profilverschiebung −x (V-Null), dann bleibt der Achsabstand a = m·(z1 + z2) / 2.
 *
 * Bohrung in der Mitte: keine, rund, mit Passfedernut (Maße nach DIN 6885-1 als Vorschlag) oder mit Abflachung
 * (D-Welle, z. B. Schrittmotor). Dazu auf Wunsch runde Erleichterungslöcher zwischen Nabe und Zahnkranz.
 *
 * Gerechnet wird nur in Rust (src-tauri/src/geargen.rs); hier bleiben Typen und die Nut-Tabelle für die Info-Texte.
 * Alles in mm, Y nach oben, Radmitte bei (0, 0), Zahn 0 zeigt nach +X, die Nut zeigt nach +Y.
 */
import type { MultiPolygon } from "polygon-clipping";

export type XY = [number, number];
export type BoreKind = "none" | "round" | "key" | "dflat";
export const BORE_KINDS: BoreKind[] = ["none", "round", "key", "dflat"];

export interface GearOptions {
  teeth: number;          // Zähnezahl (6 … 300)
  module: number;         // Modul m (mm)
  pressureAngle: number;  // Eingriffswinkel α (°)
  backlash: number;       // Flankenspiel gesamt (mm, auf dem Teilkreis)
  shift: number;          // Profilverschiebung x (× m)
  bore: BoreKind;
  boreD: number;          // Bohrung Ø (mm)
  keyAuto: boolean;       // Nutmaße nach DIN 6885 aus dem Ø
  keyW: number;           // Nutbreite b (mm)
  keyDepth: number;       // Nuttiefe in der Nabe t2 (mm, ab Bohrungsrand)
  flat: number;           // D-Welle: Maß von der Abflachung bis zur gegenüberliegenden Seite (mm)
  holes: number;          // Erleichterungslöcher (0 = keine, sonst 3 … 12)
  pair: boolean;          // Gegenrad dazu
  teeth2: number;         // Zähnezahl Gegenrad
}

export interface GearDims { z: number; m: number; x: number; d: number; db: number; da: number; df: number; p: number }

export interface GearPart {
  dims: GearDims;
  area: MultiPolygon;     // fertiges Teil (Außenkontur + Bohrung + Löcher), um die eigene Mitte
  outline: XY[];          // nur die Zahnkontur (geschlossen: letzter Punkt = erster)
  rootGap: number;        // Breite der Zahnlücke am Fußkreis (mm) – so dick darf ein Fräser höchstens sein
  pointed: boolean;       // Zähne wären spitz → Kopfkreis gekürzt
  holes: number;          // wirklich gesetzte Erleichterungslöcher
}

export interface GearResult {
  gears: GearPart[];      // 1 oder 2 Räder
  centerDist: number;     // Achsabstand (mm), 0 ohne Gegenrad
  /** Lage für die Vorschau im Eingriff: Mitte und Drehung (rad) je Rad – die Drehung steckt schon in `area` */
  mesh: XY[];
  key: KeySize | null;    // verwendete Nutmaße
  warnings: string[];     // Übersetzungs-Schlüssel
  undercutX: number;      // Profilverschiebung, ab der kein Unterschnitt mehr entsteht (für den Hinweis)
}

/** Passfeder nach DIN 6885-1 (Form A): Wellen-Ø-Bereich, Breite b, Höhe h, Nuttiefe Welle t1, Nabe t2 */
export interface KeySize { dMin: number; dMax: number; b: number; h: number; t1: number; t2: number }
export const DIN6885: KeySize[] = [
  { dMin: 6, dMax: 8, b: 2, h: 2, t1: 1.2, t2: 1.0 },
  { dMin: 8, dMax: 10, b: 3, h: 3, t1: 1.8, t2: 1.4 },
  { dMin: 10, dMax: 12, b: 4, h: 4, t1: 2.5, t2: 1.8 },
  { dMin: 12, dMax: 17, b: 5, h: 5, t1: 3.0, t2: 2.3 },
  { dMin: 17, dMax: 22, b: 6, h: 6, t1: 3.5, t2: 2.8 },
  { dMin: 22, dMax: 30, b: 8, h: 7, t1: 4.0, t2: 3.3 },
  { dMin: 30, dMax: 38, b: 10, h: 8, t1: 5.0, t2: 3.3 },
  { dMin: 38, dMax: 44, b: 12, h: 8, t1: 5.0, t2: 3.3 },
  { dMin: 44, dMax: 50, b: 14, h: 9, t1: 5.5, t2: 3.8 },
  { dMin: 50, dMax: 58, b: 16, h: 10, t1: 6.0, t2: 4.3 },
  { dMin: 58, dMax: 65, b: 18, h: 11, t1: 7.0, t2: 4.4 },
  { dMin: 65, dMax: 75, b: 20, h: 12, t1: 7.5, t2: 4.9 },
  { dMin: 75, dMax: 85, b: 22, h: 14, t1: 9.0, t2: 5.4 },
  { dMin: 85, dMax: 95, b: 25, h: 14, t1: 9.0, t2: 5.4 },
  { dMin: 95, dMax: 110, b: 28, h: 16, t1: 10.0, t2: 6.4 },
];

/** Passfeder für einen Wellen-Ø (Bereich „über dMin bis dMax“), null außerhalb der Tabelle */
export function keyFor(d: number): KeySize | null {
  if (d < DIN6885[0].dMin) return null;
  return DIN6885.find(k => d <= k.dMax) ?? null;
}

