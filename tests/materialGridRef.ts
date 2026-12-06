// Test helper: the former TypeScript grid of the material test (src/materialGrid.ts before the window moved to Rust).
// The app now uses only the Rust grid (src-tauri/src/testcard.rs); the tests keep this copy to check the test card and
// the pinned step values against it.
import type { MaterialTestOptions, GridCell, GridLabel } from "../src/materialGrid.ts";

/** Werte einer Stufe i von n zwischen a und b (gleichmäßig) */
export function step(a: number, b: number, i: number, n: number, digits: number): number {
  const v = n <= 1 ? a : a + ((b - a) * i) / (n - 1);
  const f = Math.pow(10, digits);
  return Math.round(v * f) / f;
}

/** Raster in mm (Y nach oben, linke untere Ecke des Feld-Blocks = 0,0) */
export function layoutTest(o: MaterialTestOptions): { cells: GridCell[]; labels: GridLabel[]; w: number; h: number } {
  const pitch = o.cell + o.gap;
  const h = o.rows * pitch - o.gap, w = o.cols * pitch - o.gap;
  const cells: GridCell[] = [];
  const labels: GridLabel[] = [];
  const rd = o.rowVar === "speed" ? 0 : 2;
  for (let r = 0; r < o.rows; r++) {
    const rv = step(o.rMin, o.rMax, r, o.rows, rd);
    const y = h - r * pitch - o.cell;
    for (let c = 0; c < o.cols; c++) {
      const p = step(o.pMin, o.pMax, c, o.cols, 1);
      cells.push({ x: c * pitch, y, power: p, speed: o.rowVar === "speed" ? rv : o.speed, interval: o.rowVar === "speed" ? o.interval : rv });
    }
    labels.push({ text: String(rv), x: -o.textH * 0.6, y: y + (o.cell - o.textH) / 2, align: "right" });
  }
  for (let c = 0; c < o.cols; c++)
    labels.push({ text: String(step(o.pMin, o.pMax, c, o.cols, 1)), x: c * pitch + o.cell / 2, y: h + o.textH * 0.6, align: "center", rot: o.cell < o.textH * 2.6 });
  // Achsen-Titel: oben links "%", darunter die Einheit der Zeilen
  labels.push({ text: o.rowVar === "speed" ? "mm/min" : "mm", x: -o.textH * 0.6, y: h + o.textH * 0.6, align: "right" });
  labels.push({ text: o.mode === "fill" && o.rowVar === "speed" ? `% ${o.interval}mm` : o.rowVar === "speed" ? "%" : `% ${o.speed}mm/min`,
    x: 0, y: h + o.textH * 2.2 + (o.cell < o.textH * 2.6 ? o.textH * 1.5 : 0), align: "left" });
  return { cells, labels, w, h };
}
