/**
 * VERBUNDENE NAMEN – reine Geometrie (ohne Oberfläche, mit Tests in tests/nameConnect.test.ts)
 *
 * Für den Namen-Generator (editor/nameGen.ts):
 *  - Ritzlinien: wo sich Buchstaben (oder Symbole) überlappen, verschwinden ihre Kanten beim Vereinigen.
 *    Die Kante des späteren (oberen) Teils über den früheren bleibt als Gravurlinie erhalten – so bleibt der
 *    Name lesbar, obwohl er ein Stück ist. Verdeckt ein noch späteres Teil die Kante, fällt sie weg.
 *  - Wachsen: Fläche um d nach außen (Umriss um den Namen, Innenräume gefüllt) oder Fettung (Innenräume bleiben)
 *  - Skalieren für die fertige Breite
 * Alles in mm, Y nach oben. Flächen im Format von polygon-clipping. Gerechnet wird in Rust (nameconnect.rs);
 * hier bleiben nur Grenzen, Punkt-in-Fläche und Skalieren (Einzeiler, oft gebraucht).
 */
import type { MultiPolygon } from "polygon-clipping";
import { rustNow } from "./wasm/rustNow.ts";

export type XY = [number, number];
/** Gravurlinie: offen (Ritzlinie) oder geschlossen (Kontur als Linie) */
export interface ScoreLine { pts: XY[]; closed: boolean }

export function bounds(m: MultiPolygon) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const poly of m) for (const [x, y] of poly[0] || []) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  return { x0, y0, x1, y1 };
}

/** Punkt in Fläche (Gerade/Ungerade über alle Ringe) */
export function inRegion(m: MultiPolygon, x: number, y: number): boolean {
  let n = 0;
  for (const poly of m) for (const r of poly) {
    let inside = false;
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const [xi, yi] = r[i], [xj, yj] = r[j];
      if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    if (inside) n++;
  }
  return n % 2 === 1;
}

/** Ein Baustein in Rust (nameconnect.rs, sofort als WebAssembly). Wirft, wenn Rust nicht antwortet oder ablehnt. */
function nc<T>(fn: string, args: Record<string, unknown>): T {
  const r = rustNow<any>("nameconnect_parts", { fn, ...args });
  if (r === null || r === undefined) throw new Error(`nameconnect_parts ${fn}: Rust (WebAssembly) is not available`);
  if (r && typeof r === "object" && !Array.isArray(r) && typeof r.err === "string") throw new Error(r.err);
  return r as T;
}

/** Vereinigung (leere Listen erlaubt) – rechnet Rust */
export function union(list: MultiPolygon[]): MultiPolygon {
  return nc<MultiPolygon>("union", { list });
}

/**
 * Viele Flächen vereinigen: Koordinaten auf 1/1000 mm runden und in kleinen Paketen (Baum) vereinigen; was sich nicht
 * vereinigen lässt, bleibt weg (nur ein Stück Rand). Rechnet Rust.
 */
export function unionMany(parts: MultiPolygon[]): MultiPolygon {
  return nc<MultiPolygon>("unionMany", { parts });
}

/**
 * Fläche um d nach außen wachsen lassen: Fläche ∪ „Kapsel“ (Streifen mit runden Enden) entlang jeder Kante –
 * robust auch bei verschnörkelten Schriften, wo ein Versatz der Kontur scheitert. Rechnet Rust.
 * keepHoles = false: nur Außenkonturen (Innenräume gefüllt, für den Umriss);
 * keepHoles = true: auch Innenräume schrumpfen um d (Fettung – das o bleibt ein o).
 */
export function grow(m: MultiPolygon, d: number, keepHoles = false): MultiPolygon {
  if (!(d > 0)) return m;
  return nc<MultiPolygon>("grow", { m, d, keepHoles });
}

/**
 * Ritzlinien an Überlappungen. parts in Zeichen-Reihenfolge (später = oben). Rechnet Rust.
 * Ergebnis: Kanten eines Teils, die über einem früheren Teil liegen und nicht von einem späteren verdeckt sind.
 * margin: Linien halten so viel Abstand vom Rand der vereinten Fläche (der Laser soll die Schnittkante nicht treffen).
 */
export function overlapScores(parts: MultiPolygon[], margin = 0.3, minLen = 0.8): ScoreLine[] {
  return nc<ScoreLine[]>("overlapScores", { parts, margin, minLen });
}

/** Linien auf die Fläche beschneiden (z. B. nach dem Loch des Aufhängers) – rechnet Rust */
export function clipLines(lines: ScoreLine[], m: MultiPolygon, margin = 0): ScoreLine[] {
  return nc<ScoreLine[]>("clipLines", { lines, m, margin });
}

/** Konturen einer Fläche als geschlossene Gravurlinien – rechnet Rust */
export const outlineLines = (m: MultiPolygon): ScoreLine[] => nc<ScoreLine[]>("outlineLines", { m });

export const scaleArea = (m: MultiPolygon, k: number): MultiPolygon => m.map(p => p.map(r => r.map(([x, y]) => [x * k, y * k] as XY)));
export const scaleLines = (l: ScoreLine[], k: number): ScoreLine[] => l.map(s => ({ closed: s.closed, pts: s.pts.map(([x, y]) => [x * k, y * k] as XY) }));

/** Fläche um ihre Mitte drehen (Grad, gegen den Uhrzeigersinn) – rechnet Rust */
export function rotateArea(m: MultiPolygon, deg: number): MultiPolygon {
  if (!deg || !m.length) return m;
  return nc<MultiPolygon>("rotateArea", { m, deg });
}
