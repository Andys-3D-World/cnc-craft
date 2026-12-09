/**
 * KÖRPER FÜR DEN 3D-DRUCK (STL)
 *
 * Aus 2D-Flächen werden geschlossene Körper (je Fläche Deckel, Boden, Wände – wasserdicht, Normalen nach außen).
 * Mehrere Körper dürfen sich berühren oder überlappen; der Slicer vereinigt sie.
 *  - Grundkörper: Fläche der Formen nach Gerade/Ungerade (Ausschnitte/Löcher bleiben frei), Höhe je Gruppe
 *  - Vertiefung: an diesen Stellen ist der Grundkörper nur (Höhe − Tiefe) hoch
 *  - Erhebung: steht um die Höhe über dem Grundkörper vor (ohne Grundkörper: frei stehend ab 0)
 * Koordinaten in mm: x rechts, y nach hinten, z nach oben (wie der 3D-Betrachter).
 */
import type { MultiPolygon } from "polygon-clipping";
import type { Mesh } from "./viewer3d";
import { rustNow, rustNowBin } from "../wasm/rustNow.ts";
import { lean, partsForRust } from "./solidRust.ts";

export type SolidKind = "body" | "recess" | "raise";
export interface SolidPart { kind: SolidKind; value: number; shapes: any[] }
/** Dreiecke: je 9 Zahlen (3 Ecken × xyz), gegen den Uhrzeigersinn von außen gesehen */
export interface Shell { kind: SolidKind; tris: number[] }

/** Fläche der geschlossenen Formen nach Gerade/Ungerade (innere Konturen = Löcher) – rechnet nur Rust (solid.rs) */
export function regionOf(shapes: any[]): MultiPolygon {
  const r = rustNow<{ region?: MultiPolygon; error?: string }>("solid_region", { shapes: JSON.parse(JSON.stringify(shapes.map(lean))) });
  if (!r?.region) throw new Error(r?.error ?? "solid_region: Rust (WebAssembly) is not available");
  return r.region;
}

/** Dreiecke für die STL aus Gruppen von Formen – rechnet nur Rust (solid.rs, earcut.rs; sofort als WebAssembly) */
export function buildSolid(parts: SolidPart[]): Shell[] {
  const r = rustNow<Shell[] | { error: string }>("solid_check", { job: { op: "solid", parts: partsForRust(parts) } });
  if (!Array.isArray(r)) throw new Error(r?.error ?? "solid_check: Rust (WebAssembly) is not available");
  return r;
}

/** Auftrag an src-wasm/shellout.rs: Kopf, dann die Dreiecke als f64 */
function shellJob(head: Record<string, unknown>, lists: number[][]): { head: any; body: ArrayBuffer } {
  const json = new TextEncoder().encode(JSON.stringify(head)), n = lists.reduce((a, l) => a + l.length, 0);
  const nums = new Float64Array(n), data = new Uint8Array(4 + json.length + n * 8);
  let at = 0;
  for (const l of lists) { nums.set(l, at); at += l.length; }
  new DataView(data.buffer).setUint32(0, json.length, true);
  data.set(json, 4);
  data.set(new Uint8Array(nums.buffer), 4 + json.length);
  const r = rustNowBin("shells", data);
  if (!r) throw new Error("shells: Rust (WebAssembly) is not available");
  return r;
}

/** Für den Betrachter (Flächen-Normalen aus Rust, Farbe je Art) */
export function shellMeshes(shells: Shell[]): Mesh[] {
  const color: Record<SolidKind, [number, number, number]> = { body: [0.86, 0.55, 0.22], recess: [0.86, 0.55, 0.22], raise: [0.35, 0.65, 0.95] };
  return shells.map(s => ({ pos: s.tris, nrm: new Float32Array(shellJob({ op: "normals" }, [s.tris]).body), color: color[s.kind] }));
}

/** Binäres STL (80 Byte Kopf, Anzahl, je Dreieck Normale + 3 Ecken) – schreibt Rust */
export function stlBinary(shells: Shell[], header = "CNC Craft STL"): Uint8Array {
  return new Uint8Array(shellJob({ op: "stl", header }, shells.map(s => s.tris)).body);
}

/** Größe aller Körper (mm); null = keine (Rust) */
export function shellBounds(shells: Shell[]): { x0: number; y0: number; z0: number; x1: number; y1: number; z1: number } | null {
  const b = shellJob({ op: "bounds" }, shells.map(s => s.tris)).head.b as number[] | null;
  return b && { x0: b[0], y0: b[1], z0: b[2], x1: b[3], y1: b[4], z1: b[5] };
}
