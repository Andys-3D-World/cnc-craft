/**
 * FALTSCHACHTEL AUS EINEM STÜCK (dünner Karton, Laser) – reine Geometrie, ohne Fenster, damit sie getestet werden kann.
 *
 * Die Schachtel rechnet nur noch Rust (src-tauri/src/foldbox.rs – in der App und als WebAssembly). Hier bleiben
 * Einstellungen, Innenmaße, Lagen und die Perforation.
 *
 * Zwei Bauarten, beide ohne Kleber:
 *  - "tuck": Steckschachtel. Vier Wände in einer Reihe, Deckel und Boden an der Rückwand mit Einsteckklappe,
 *    Staubklappen an den Seitenwänden. Die Naht schließt eine Klappe mit Laschen, die durch Schlitze in der Vorderwand gehen.
 *  - "tray": Schale mit Klappdeckel. Boden in der Mitte, vier Wände außen. Die Ecklaschen der Vorder-/Rückwand liegen
 *    in den doppelten Seitenwänden; deren Rückschlag steckt mit Laschen in Schlitzen im Boden.
 *
 * Maße: Faltlinien liegen in der Mitte des Materials. Zwischen zwei Faltlinien ist eine Wand also „Innenmaß + t“.
 * Was aufeinander liegt, kostet zusätzlich eine Dicke (z. B. Staubklappen unter dem Deckel, Klappe hinter der Wand).
 *
 * Koordinaten: mm, y nach oben, linke untere Ecke des Ganzen bei 0,0.
 */

export type XY = [number, number];
export type FoldStyle = "tuck" | "tray";
export type FoldOutput = "score" | "perforate";
export const FOLD_STYLES: FoldStyle[] = ["tuck", "tray"];
export const FOLD_OUTPUTS: FoldOutput[] = ["score", "perforate"];

export interface FoldBoxOptions {
  style: FoldStyle;
  width: number; depth: number; height: number;
  outside: boolean;    // Maße sind Außenmaße
  thickness: number;
  flap: number;        // gewünschte Klappenlänge
  clearance: number;   // Spiel je Seite
  lock: boolean;       // Einsteckklappe mit Lasche + Schlitz
  windowW: number; windowH: number;  // Fenster (0 = keines): Vorderwand bzw. Deckel
  hangD: number;       // Aufhängeloch in der Rückwand (0 = keines)
  foldOut: FoldOutput;
}

export interface FoldMsg { key: string; vars?: Record<string, string | number> }
export interface FoldPanel { name: string; x: number; y: number; w: number; h: number }
export interface FoldFlap { name: string; hinge: [XY, XY]; len: number }
export interface FoldLock {
  kind: "seam" | "tuck" | "return";
  at: XY;              // Mitte der Lasche an der Klappenkante
  neck: number;        // Länge bis zum Widerhaken
  tabW: number;        // Breite des Halses
  headW: number;       // breiteste Stelle
  slot: { x0: number; y0: number; x1: number; y1: number };
}
export interface FoldBoxResult {
  outline: XY[];       // Außenkontur, geschlossen (letzter Punkt ≠ erster)
  holes: XY[][];       // Schlitze, Fenster, Loch (geschlossen)
  folds: [XY, XY][];   // Faltlinien (offen, enden kurz vor der Kontur)
  dashes: [XY, XY][];  // dieselben Linien als Perforation
  panels: FoldPanel[];
  flaps: FoldFlap[];
  locks: FoldLock[];
  w: number; h: number;
  inner: { w: number; d: number; h: number };
  outer: { w: number; d: number; h: number };
  lengths: { tuck: number; side: number };  // tatsächliche Längen: Einsteckklappe, Staubklappe/Ecklasche
  errors: FoldMsg[];
  warnings: FoldMsg[];
}

export const FOLD_END_GAP = 0.5;  // Faltlinie endet so weit vor der Kontur (Laser fährt nie auf der Schnittkante)
export const PERF_CUT = 4;
export const PERF_BRIDGE = 2;
/** Innenmaße aus den eingegebenen Maßen */
export function innerSizes(o: FoldBoxOptions): { w: number; d: number; h: number } {
  const t = o.thickness;
  if (!o.outside) return { w: o.width, d: o.depth, h: o.height };
  return o.style === "tuck"
    ? { w: o.width - 2 * t, d: o.depth - 2 * t, h: o.height - 4 * t }
    : { w: o.width - 6 * t, d: o.depth - 2 * t, h: o.height - 2 * t };
}

/** Faltlinie als Perforation: Schnitte mit Stegen dazwischen, an beiden Enden immer ein Steg */
export function perforate(line: [XY, XY], cut = PERF_CUT, bridge = PERF_BRIDGE): [XY, XY][] {
  const [a, b] = line;
  const L = Math.hypot(b[0] - a[0], b[1] - a[1]);
  const at = (s: number): XY => [a[0] + (b[0] - a[0]) * s / L, a[1] + (b[1] - a[1]) * s / L];
  const n = Math.floor((L - bridge) / (cut + bridge));
  if (n < 1) return L > 2 * bridge + 1 ? [[at(bridge), at(L - bridge)]] : [];
  const start = (L - (n * cut + (n - 1) * bridge)) / 2;
  const out: [XY, XY][] = [];
  for (let i = 0; i < n; i++) { const s = start + i * (cut + bridge); out.push([at(s), at(s + cut)]); }
  return out;
}

/** Ebenen mit Faltlinien nach vorn, sonst bleibt die Reihenfolge: gefaltet wird, solange das Teil noch festliegt */
export function foldLayersFirst<T>(ordered: T[], isFold: (x: T) => boolean): T[] {
  return [...ordered.filter(isFold), ...ordered.filter(x => !isFold(x))];
}

