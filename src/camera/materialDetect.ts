/**
 * MATERIAL ERKENNEN (Beta) – aus dem entzerrten Kamerabild (Bett von oben, siehe src-ui/camwarp.rs „bed“)
 *
 * Am zuverlässigsten mit einem Bild vom LEEREN Bett (Vergleichsbild):
 *   1. Unterschied je Pixel zwischen leerem Bett und Bett mit Material (Helligkeit vorher angeglichen,
 *      damit etwas anderes Licht nicht gleich als Material zählt)
 *   2. Schwelle automatisch (Otsu) – mit Empfindlichkeit verschiebbar
 *   3. Kleine Störungen weg (schließen/öffnen), größte zusammenhängende Fläche = Platte
 *   4. Löcher in der Platte (sehen aus wie leeres Bett) = verbrauchte Fläche
 *   5. Umriss: kleinstes umschließendes Rechteck (auch schräg liegend) → 4 Ecken in mm
 *
 * Ohne Vergleichsbild (Notbehelf): Helligkeit, Schwelle nach Otsu; Material ist die Klasse, die weniger
 * am Bildrand liegt. Klappt nur, wenn Platte und Bett sehr verschieden hell sind.
 *
 * Alles reine Rechnung auf Pixel-Feldern (kein DOM) – lässt sich ohne Kamera prüfen.
 * Bild-Zeile 0 = OBEN (wie im Canvas); mm: Nullpunkt links UNTEN (wie das Bett).
 */
import { rustNowRaw, rustNowReady } from "../wasm/rustNow.ts";
import { detectFromSummary } from "./materialRust.ts";

export interface Img { w: number; h: number; data: Uint8ClampedArray | Uint8Array } // RGBA

export interface DetectResult {
  w: number; h: number;          // Rastergröße (wie das Bild)
  plate: Uint8Array;             // 1 = Material (nach Aufräumen)
  holes: Uint8Array;             // 1 = Loch in der Platte (verbraucht)
  corners: { x: number; y: number }[]; // 4 Ecken der Platte in mm (gegen den Uhrzeigersinn)
  coverage: number;              // Anteil der Platte am Bild (0…1)
  holeCount: number;
  threshold: number;             // benutzte Schwelle
  usedRef: boolean;
}

/**
 * Material erkennen.
 * @param cur        Bett mit Material (entzerrt)
 * @param ref        leeres Bett (gleiche Größe) oder null
 * @param mmPerPx    Maßstab des Bildes
 * @param sensitivity -50…+50: höher = mehr wird als Material erkannt
 * @param minHoleMm2 kleinere Löcher werden ignoriert (Rauschen, Maserung)
 */
export function detectMaterial(cur: Img, ref: Img | null, mmPerPx: number, sensitivity = 0, minHoleMm2 = 30): DetectResult | null {
  const { w, h } = cur;
  const n = w * h;
  if (!n || (ref && (ref.w !== w || ref.h !== h))) return null;
  // nur Rust (materialdetect.rs, sofort als WebAssembly): Kopf mit dem Auftrag, dann das Bild mit Material und das leere Bett
  const head = new TextEncoder().encode(JSON.stringify({ w, h, hasRef: !!ref, mmPerPx, sensitivity, minHoleMm2 }));
  const n4 = n * 4, body = new Uint8Array(4 + head.length + (ref ? 2 * n4 : n4));
  new DataView(body.buffer).setUint32(0, head.length, true);
  body.set(head, 4);
  body.set(cur.data.subarray(0, n4), 4 + head.length);
  if (ref) body.set(ref.data.subarray(0, n4), 4 + head.length + n4);
  if (!rustNowReady()) throw new Error("material_now: Rust (WebAssembly) is not available");
  const r = rustNowRaw<any>("material_now", body);
  return r === null ? null : detectFromSummary(r);
}

/** Punkt im Viereck (beliebige Ecken-Reihenfolge, nicht überkreuzt) */
export function inQuad(x: number, y: number, q: { x: number; y: number }[]): boolean {
  let inside = false;
  for (let i = 0, j = q.length - 1; i < q.length; j = i++) {
    if (((q[i].y > y) !== (q[j].y > y)) && x < ((q[j].x - q[i].x) * (y - q[i].y)) / (q[j].y - q[i].y) + q[i].x) inside = !inside;
  }
  return inside;
}
