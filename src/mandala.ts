/**
 * MANDALA-GENERATOR – nur die Geometrie (Fenster: editor/mandalaGen.ts)
 *
 * Eine runde Scheibe mit Mustern in Ringen, n-fach drehsymmetrisch. Jeder Ring bekommt eine Musterform
 * (Blatt, Tropfen, Kreis, Raute, Bogen, Spitze, Zwiebel, Sanduhr, Langloch, Fächer), die n- oder 2n-mal im Kreis
 * wiederholt wird – zufällig je Ring („mixed“) oder überall dieselbe Form.
 * Alle Muster bleiben um die Stegbreite voneinander und vom Rand entfernt – beim Ausschneiden hält das Teil zusammen.
 * Die Form eines Musters entsteht aus einer Breiten-Kurve entlang des Radius: an jedem Radius höchstens so breit,
 * wie das Kreisstück (Sektor) minus Steg erlaubt.
 * Zufall nur über `seed` (gleiche Zahl = gleiches Mandala). Alle Maße in mm, Mittelpunkt (0, 0).
 * Keine Abhängigkeiten (Tests: `npm test`).
 */

export type Pt = { x: number; y: number };
export type MandalaEdge = "round" | "wavy" | "petals" | "zigzag" | "lace";
export type MandalaCenter = "hole" | "flower" | "none" | "star" | "dots";
export type Motif = "petal" | "drop" | "circle" | "diamond" | "arch" | "spike" | "onion" | "hourglass" | "capsule" | "fan";
export const MOTIFS: Motif[] = ["petal", "drop", "circle", "diamond", "arch", "spike", "onion", "hourglass", "capsule", "fan"];
export const MANDALA_EDGES: MandalaEdge[] = ["round", "wavy", "petals", "zigzag", "lace"];
export const MANDALA_CENTERS: MandalaCenter[] = ["hole", "flower", "none", "star", "dots"];

export interface MandalaOptions {
  d: number;            // Durchmesser (mm)
  n: number;            // Symmetrie (Anzahl Wiederholungen im Kreis, 4 … 36)
  rings: number;        // Anzahl Ringe (1 … 8)
  web: number;          // Stegbreite: kleinster Abstand zwischen zwei Löchern und zum Rand (mm)
  edge: MandalaEdge;
  center: MandalaCenter;
  seed: number;
  motif?: Motif | "mixed"; // Musterform für alle Ringe (Standard: zufällig je Ring)
}

export interface Mandala { outer: Pt[]; holes: Pt[][]; motifs: Motif[] }
