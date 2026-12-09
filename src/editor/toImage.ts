/**
 * IN BILD UMWANDELN: Rechnung für die Bildgröße (Tests in tests/toImage.test.ts). Das Malen selbst macht editTools.ts.
 * Ein Bildpunkt entspricht einem Linienabstand beim Gravieren. Bei sehr großen Zeichnungen wird die Auflösung begrenzt.
 */
import { inputsOnly } from "./inputsOnly.ts";
/** Längste Bildseite: darüber wird es für den Speicher und die Vorschau zu viel */
export const MAX_IMAGE_PX = 8000;

export interface RasterPlan {
  pw: number; ph: number;
  dpi: number;         // wirklich verwendete Auflösung
  intervalMm: number;  // Größe eines Bildpunkts = Linienabstand
  limited: boolean;    // musste gegenüber dem Wunsch verkleinert werden
  toPixel: (x: number, y: number) => { x: number; y: number };
}

/** Welt-Rechteck + gewünschte DPI → Bildgröße und Umrechnung Welt-Pixel → Bildpunkt (Bild: Y nach unten) */
export function rasterPlan(b: { minX: number; minY: number; maxX: number; maxY: number }, wantDpi: number, maxPx = MAX_IMAGE_PX): RasterPlan {
  // Größe, Auflösung und Maßstab (Bildpunkte je Welt-Pixel, sx/sy; keine endliche Zahl als Text) rechnet nur Rust (inputs.rs)
  const r = inputsOnly<{ pw: number; ph: number; dpi: number; intervalMm: number; limited: boolean; sx: number | string; sy: number | string }>(
    { op: "rasterPlan", minX: b.minX, minY: b.minY, maxX: b.maxX, maxY: b.maxY, dpi: wantDpi, maxPx, scale: true });
  const sx = Number(r.sx), sy = Number(r.sy);
  return { pw: r.pw, ph: r.ph, dpi: r.dpi, intervalMm: r.intervalMm, limited: r.limited, toPixel: (x, y) => ({ x: (x - b.minX) * sx, y: (b.maxY - y) * sy }) };
}
