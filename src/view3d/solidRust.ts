/**
 * KÖRPER FÜR DEN 3D-DRUCK IN RUST (src-tauri/src/solid.rs, earcut.rs)
 *
 * Beim Speichern einer STL (aus Gruppen von Formen oder aus dem 3D-Körper) rechnet in der App Rust die Dreiecke;
 * gespeichert wird sein Ergebnis (ohne Rust das des Fensters). Lange Texte (Bilddaten) gehen nicht mit.
 */
import { readInRust } from "../importers/importRust.ts";
import type { Shell, SolidPart } from "./solid.ts";

/** Form ohne lange Texte (Bilddaten) */
export const lean = (s: any) => Object.fromEntries(Object.entries(s).filter(([, v]) => !(typeof v === "string" && v.length > 10000)));
export const partsForRust = (parts: SolidPart[]) => JSON.parse(JSON.stringify(parts.map(p => ({ kind: p.kind, value: p.value, shapes: p.shapes.map(lean) }))));
export const shellsSummary = (shells: Shell[]) => shells.map(s => ({ kind: s.kind, tris: [...s.tris] }));

/** Auftrag wie `solid::Job` in Rust: in der App rechnet Rust die Dreiecke für die Datei, sonst gelten die des Fensters (shells) */
export async function solidInRust(job: Record<string, unknown> & { op: string }, shells: Shell[]): Promise<Shell[]> {
  return readInRust<Shell[]>("solid_check", { job }, () => shells,
    { usable: r => Array.isArray(r) && r.every(s => typeof s?.kind === "string" && Array.isArray(s.tris) && s.tris.length % 9 === 0 && s.tris.every(Number.isFinite)) });
}
