/**
 * PASST DER FRÄSER? – wie breit die Striche einer Schrift sind, gemessen an einem gemalten Beispiel (Maske).
 * Ergebnis: größter Kreis-Ø (im Verhältnis zur Schrifthöhe), mit dem fast die ganze Buchstabenfläche erreichbar ist.
 * Ecken werden mit einem runden Fräser nie ganz spitz – deshalb zählt die Fläche, nicht jeder Punkt. Ohne Oberfläche, mit Tests.
 */
import { calcNow, maskRuns } from "../calcOpsRust.ts";

/** Größter Fräser (Ø in Pixeln), der share der Fläche der Maske erreicht – rechnet nur Rust (calcops.rs) */
export const largestTool = (mask: Uint8Array, w: number, h: number, share = 0.93): number =>
  calcNow({ op: "largestTool", w, h, runs: maskRuns(mask), share });

/** kleinste Schrifthöhe (mm, Höhe der Großbuchstaben), bei der ein Fräser mit d mm durchpasst */
export const minHeight = (d: number, toolPx: number, capPx: number) => (toolPx > 0.5 && capPx > 0 ? d * capPx / toolPx : Infinity);
