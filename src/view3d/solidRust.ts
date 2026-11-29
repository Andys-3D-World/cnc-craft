/**
 * KÖRPER FÜR DEN 3D-DRUCK GEGEN RUST PRÜFEN (src-tauri/src/solid.rs, earcut.rs)
 *
 * Beim Speichern einer STL (aus Gruppen von Formen oder aus dem 3D-Körper) rechnet Rust die Dreiecke im Hintergrund ein
 * zweites Mal; das Fenster vergleicht. Gespeichert wird weiter das TypeScript-Ergebnis. Lange Texte (Bilddaten) gehen
 * nicht mit.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import type { Shell, SolidPart } from "./solid.ts";

const lean = (s: any) => Object.fromEntries(Object.entries(s).filter(([, v]) => !(typeof v === "string" && v.length > 10000)));
export const partsForRust = (parts: SolidPart[]) => JSON.parse(JSON.stringify(parts.map(p => ({ kind: p.kind, value: p.value, shapes: p.shapes.map(lean) }))));
export const shellsSummary = (shells: Shell[]) => shells.map(s => ({ kind: s.kind, tris: [...s.tris] }));

/** Auftrag wie `solid::Job` in Rust */
export function checkSolid(job: Record<string, unknown> & { op: string }, shells: Shell[]) {
  if (importInApp()) checkImport("solid_check", { job }, shellsSummary(shells));
}
