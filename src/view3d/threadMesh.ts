/**
 * GEWINDEGÄNGE IN DER 3D-ANSICHT
 *
 * Das Fräsergebnis (carveSim.ts) ist ein Höhenraster – seitliche Rillen in einer Wand kann es nicht zeigen.
 * Dort sieht ein Gewinde aus wie ein glattes Loch (Ø = Nenn-Ø) bzw. ein glatter Bolzen (Ø = Kern-Ø).
 * Diese Datei legt deshalb an jedes gefräste Gewinde (cam.ts → lastThreads) die Gewindeflanken als eigenes Netz:
 * eine Fläche um die Achse, deren Radius mit Höhe und Winkel dem ISO-Profil (60°) folgt – innen stehen die
 * Spitzen bis zum Kernloch nach innen, außen bis zum Nenn-Ø nach außen. Dazu Ringe oben und unten.
 * Gerechnet wird in Rust (src-wasm/partsmesh.rs: thread_radius, threads).
 */
import type { Mesh } from "./viewer3d";
import type { ThreadInfo } from "../threadMill";
import { threadsRust } from "./partsRust.ts";

export function threadMeshes(threads: ThreadInfo[], top: number, color: [number, number, number]): Mesh[] {
  // Rust (src-wasm/partsmesh.rs) rechnet die Flanken
  const rs = threadsRust(threads, top);
  if (rs) {
    const out: Mesh[] = [];
    for (const t of rs) {
      const caps: Mesh = { pos: Array.from(t.caps), nrm: [], color };
      const half = t.caps.length / 6;
      for (let k = 0; k < t.caps.length / 3; k++) caps.nrm.push(0, 0, k < half ? 1 : -1);
      out.push({ pos: Array.from(t.wall), nrm: Array.from(t.wallN), color }, caps);
    }
    return out;
  }
  return [];   // Rust antwortet nicht: keine Flanken
}
