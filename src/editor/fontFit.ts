/**
 * PASST DER FRÄSER? – wie breit die Striche einer Schrift sind, gemessen an einem gemalten Beispiel (Maske).
 * Ergebnis: größter Kreis-Ø (im Verhältnis zur Schrifthöhe), mit dem fast die ganze Buchstabenfläche erreichbar ist.
 * Ecken werden mit einem runden Fräser nie ganz spitz – deshalb zählt die Fläche, nicht jeder Punkt. Ohne Oberfläche, mit Tests.
 */
import { calcNow, maskRuns } from "../calcOpsRust.ts";

/** Größter Fräser (Ø in Pixeln), der share der Fläche der Maske erreicht – rechnet nur Rust (calcops.rs) */
export const largestTool = (mask: Uint8Array, w: number, h: number, share = 0.93): number =>
  calcNow({ op: "largestTool", w, h, runs: maskRuns(mask), share });

/** für JSON: eine Zahl, die keine endliche ist, als Text (wie String()) – Rust liest sie mit Number() wie das Fenster */
const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
let warned = false;
/**
 * kleinste Schrifthöhe (mm, Höhe der Großbuchstaben), bei der ein Fräser mit d mm durchpasst – rechnet nur Rust (calcops.rs,
 * min_height; Infinity und NaN kommen als Text). Ohne Antwort Infinity: dann passt der Fräser nicht.
 */
export function minHeight(d: number, toolPx: number, capPx: number): number {
  let r: unknown = null;
  try { r = calcNow<unknown>({ op: "minHeight", d: plain(d), toolPx: plain(toolPx), capPx: plain(capPx) }); } catch { r = null; }
  if (typeof r === "number" || typeof r === "string") return Number(r);
  if (!warned) { warned = true; console.warn("minHeight: no usable answer from Rust (WebAssembly)"); }
  return Infinity;
}
