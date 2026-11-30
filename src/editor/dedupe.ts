/**
 * DOPPELTE LINIEN ENTFERNEN (Rechnung, Tests in tests/dedupe.test.ts)
 *
 * Geschlossene Formen werden nur ganz entfernt, wenn eine andere dieselbe Form hat (auch andersherum gezeichnet oder mit
 * anderem Startpunkt). Sie werden nie aufgebrochen: Zwei Rechtecke mit gemeinsamer Kante bleiben Teile mit außen/innen.
 * Offene Linien verlieren die Stücke, die schon auf einer anderen Linie liegen; was übrig bleibt, bleibt als Teilstück.
 * Längere Linien bleiben stehen, kürzere fallen weg; bei gleicher Länge bleibt die zuerst gezeichnete.
 */
import type { Path } from "../shapeTransform.ts";
import type { Span } from "./trim.ts";
import { path, pathOpNow } from "./pathOpsRust.ts";

export interface DedupeItem<T> { ref: T; path: Path }
export interface DedupeResult<T> {
  removeWhole: T[];
  trims: { ref: T; keep: Span[]; path: Path }[];
  removed: Path[]; // was wegfällt, für die Vorschau
}


/** Doppelte finden – rechnet nur Rust (pathops.rs, sofort als WebAssembly); die Formen gehen als Stelle in der Liste hin */
export function findDuplicates<T>(items: DedupeItem<T>[], tol: number): DedupeResult<T> {
  const r = pathOpNow<{ removeWhole: number[]; trims: { ref: number; keep: Span[] }[]; removed: Path[] }>(
    { op: "dedupe", paths: items.map(i => path(i.path)), tol });
  return {
    removeWhole: r.removeWhole.map(i => items[i].ref),
    trims: r.trims.map(x => ({ ref: items[x.ref].ref, keep: x.keep, path: items[x.ref].path })),
    removed: r.removed,
  };
}
