/**
 * IN BILD UMWANDELN: Rechnung für die Bildgröße (Tests in tests/toImage.test.ts). Das Malen selbst macht editTools.ts.
 * Ein Bildpunkt entspricht einem Linienabstand beim Gravieren. Bei sehr großen Zeichnungen wird die Auflösung begrenzt.
 */
import { inputsOnly } from "./inputsOnly.ts";
/** Längste Bildseite: darüber wird es für den Speicher und die Vorschau zu viel */
const MM_TO_PX = 2; // Welt-Pixel je mm (wie shapeTransform.ts)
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
  // Größe und Auflösung rechnet Rust (inputs.rs); die Umrechnung ergibt sich daraus (Bildpunkte je Welt-Pixel)
  const r = inputsOnly<{ pw: number; ph: number; dpi: number; intervalMm: number; limited: boolean }>(
    { op: "rasterPlan", minX: b.minX, minY: b.minY, maxX: b.maxX, maxY: b.maxY, dpi: wantDpi, maxPx });
  const wMm = Math.max(0.01, (b.maxX - b.minX) / MM_TO_PX), hMm = Math.max(0.01, (b.maxY - b.minY) / MM_TO_PX);
  const sx = r.pw / wMm / MM_TO_PX, sy = r.ph / hMm / MM_TO_PX;
  return { pw: r.pw, ph: r.ph, dpi: r.dpi, intervalMm: r.intervalMm, limited: r.limited, toPixel: (x, y) => ({ x: (x - b.minX) * sx, y: (b.maxY - y) * sy }) };
}
