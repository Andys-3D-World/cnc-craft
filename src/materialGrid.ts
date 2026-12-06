/**
 * RASTER DES MATERIAL-TESTS – Typen und das Legen der Beschriftung; das Raster selbst rechnet Rust (testcard.rs).
 * Von links nach rechts steigt die Leistung, von oben nach unten die Geschwindigkeit bzw. der Linienabstand.
 */
export type RowVar = "speed" | "interval";

export interface MaterialTestOptions {
  mode: "fill" | "line";
  rowVar: RowVar;       // was sich von oben nach unten ändert
  cols: number;         // Spalten = Leistungsstufen
  pMin: number; pMax: number;
  rows: number;         // Zeilen = Geschwindigkeits- bzw. Abstandsstufen
  rMin: number; rMax: number;
  speed: number;        // feste Geschwindigkeit, wenn die Zeilen den Linienabstand ändern
  interval: number;     // fester Linienabstand, wenn die Zeilen die Geschwindigkeit ändern
  passes: number;
  cell: number;         // Feldgröße in mm
  gap: number;          // Abstand zwischen den Feldern in mm
  labels: boolean;
  textH: number;        // Schrifthöhe der Beschriftung in mm
  labelPower: number;
  labelSpeed: number;
}

export interface GridCell { x: number; y: number; power: number; speed: number; interval: number }
export interface GridLabel { text: string; x: number; y: number; align: "right" | "center" | "left"; rot?: boolean }

/** Linien einer Beschriftung an ihren Platz legen. Senkrecht (rot) = 90° gedreht, von unten nach oben lesbar */
export function labelLoops(lb: GridLabel, tr: { loops: { x: number; y: number }[][]; width: number; height: number }): { x: number; y: number }[][] {
  const w = lb.rot ? tr.height : tr.width;
  const x0 = lb.align === "right" ? lb.x - w : lb.align === "center" ? lb.x - w / 2 : lb.x;
  return tr.loops.map(loop => loop.map(q => lb.rot ? { x: x0 + tr.height - q.y, y: lb.y + q.x } : { x: x0 + q.x, y: lb.y + q.y }));
}
