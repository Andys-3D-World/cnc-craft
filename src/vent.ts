/**
 * LÜFTUNGSGITTER / LOCHMUSTER: eine Fläche voller Löcher – für Gehäuse, Lautsprecher, Lüfter (Fenster: editor/ventGen.ts)
 *
 * Fläche: Rechteck (mit Eckenradius) oder Kreis. Innen ein Rand ohne Löcher, dann das Muster:
 *   hex     Waben (Sechsecke, Schlüsselweite = Lochgröße)
 *   round   runde Löcher, versetzt (dichteste Packung)
 *   square  quadratische Löcher im Raster
 *   slot    Langlöcher in Reihen (Länge einstellbar)
 * Steg = Material zwischen zwei Löchern. Nur ganze Löcher, die vollständig im Lochfeld liegen. Das Muster wird
 * mittig ausgerichtet. Auf Wunsch die Platte selbst (Umriss) und Befestigungslöcher in den Ecken.
 *
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben, Mitte bei (0, 0).
 */
export type XY = [number, number];
export type VentShape = "rect" | "circle";
export const VENT_SHAPES: VentShape[] = ["rect", "circle"];
export type VentPattern = "hex" | "round" | "square" | "slot";
export const VENT_PATTERNS: VentPattern[] = ["hex", "round", "square", "slot"];

export interface VentOptions {
  shape: VentShape;
  width: number;       // Breite bzw. Durchmesser (mm)
  height: number;      // Höhe (Rechteck)
  radius: number;      // Eckenradius (Rechteck)
  margin: number;      // Rand ohne Löcher (mm)
  pattern: VentPattern;
  size: number;        // Lochgröße: Ø, Schlüsselweite, Kantenlänge bzw. Breite des Langlochs (mm)
  web: number;         // Steg zwischen den Löchern (mm)
  slotLength: number;  // Langloch: Länge (mm)
  plate: boolean;      // Umriss der Platte ausgeben
  mountD: number;      // Befestigungslöcher Ø (0 = keine)
  mountInset: number;  // Abstand Mitte Befestigungsloch zum Rand (mm)
}

export interface VentResult {
  outline: XY[] | null;   // Platte (geschlossen) oder null
  holes: XY[][];          // Löcher des Musters (geschlossen)
  mounts: XY[][];         // Befestigungslöcher (geschlossen)
  openArea: number;       // offene Fläche in % des Lochfelds
  warnings: string[];
}

