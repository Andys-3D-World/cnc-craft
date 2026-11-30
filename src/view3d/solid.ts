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
import polygonClipping, { type MultiPolygon, type Polygon } from "polygon-clipping";
import type { Mesh } from "./viewer3d";
import { MM_TO_PIXEL, shapeToPaths } from "../shapeTransform.ts";
import { rustNow } from "../wasm/rustNow.ts";
import { partsForRust } from "./solidRust.ts";

export type SolidKind = "body" | "recess" | "raise";
export interface SolidPart { kind: SolidKind; value: number; shapes: any[] }
/** Dreiecke: je 9 Zahlen (3 Ecken × xyz), gegen den Uhrzeigersinn von außen gesehen */
export interface Shell { kind: SolidKind; tris: number[] }

/** Fläche der geschlossenen Formen nach Gerade/Ungerade (innere Konturen = Löcher) */
export function regionOf(shapes: any[]): MultiPolygon {
  const rings: Polygon[] = [];
  for (const s of shapes) for (const p of shapeToPaths(s)) {
    if (p.closed && p.pts.length >= 3) rings.push([p.pts.map(q => [q.x / MM_TO_PIXEL, q.y / MM_TO_PIXEL] as [number, number])]);
  }
  if (!rings.length) return [];
  return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1));
}

/** Dreiecke für die STL aus Gruppen von Formen – rechnet nur Rust (solid.rs, earcut.rs; sofort als WebAssembly) */
export function buildSolid(parts: SolidPart[]): Shell[] {
  const r = rustNow<Shell[] | { error: string }>("solid_check", { job: { op: "solid", parts: partsForRust(parts) } });
  if (!Array.isArray(r)) throw new Error(r?.error ?? "solid_check: Rust (WebAssembly) is not available");
  return r;
}

/** Für den Betrachter (Flächen-Normalen, Farbe je Art) */
export function shellMeshes(shells: Shell[]): Mesh[] {
  const color: Record<SolidKind, [number, number, number]> = { body: [0.86, 0.55, 0.22], recess: [0.86, 0.55, 0.22], raise: [0.35, 0.65, 0.95] };
  return shells.map(s => {
    const m: Mesh = { pos: s.tris, nrm: [], color: color[s.kind] };
    for (let i = 0; i < s.tris.length; i += 9) {
      const n = triNormal(s.tris, i);
      m.nrm.push(...n, ...n, ...n);
    }
    return m;
  });
}

function triNormal(t: number[], i: number): [number, number, number] {
  const ux = t[i + 3] - t[i], uy = t[i + 4] - t[i + 1], uz = t[i + 5] - t[i + 2];
  const vx = t[i + 6] - t[i], vy = t[i + 7] - t[i + 1], vz = t[i + 8] - t[i + 2];
  const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx, l = Math.hypot(nx, ny, nz) || 1;
  return [nx / l, ny / l, nz / l];
}

/** Binäres STL: 80 Byte Kopf, Anzahl, je Dreieck Normale + 3 Ecken (float32) + 2 Byte */
export function stlBinary(shells: Shell[], header = "CNC Craft STL"): Uint8Array {
  const n = shells.reduce((a, s) => a + s.tris.length / 9, 0);
  const buf = new ArrayBuffer(84 + n * 50), dv = new DataView(buf), u8 = new Uint8Array(buf);
  for (let i = 0; i < Math.min(80, header.length); i++) u8[i] = header.charCodeAt(i) & 0x7f;
  dv.setUint32(80, n, true);
  let o = 84;
  for (const s of shells) for (let i = 0; i < s.tris.length; i += 9) {
    const nm = triNormal(s.tris, i);
    for (const v of nm) { dv.setFloat32(o, v, true); o += 4; }
    for (let k = 0; k < 9; k++) { dv.setFloat32(o, s.tris[i + k], true); o += 4; }
    dv.setUint16(o, 0, true); o += 2;
  }
  return u8;
}

/** Größe aller Körper (mm) */
export function shellBounds(shells: Shell[]): { x0: number; y0: number; z0: number; x1: number; y1: number; z1: number } | null {
  let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
  for (const s of shells) for (let i = 0; i < s.tris.length; i += 3) {
    x0 = Math.min(x0, s.tris[i]); x1 = Math.max(x1, s.tris[i]);
    y0 = Math.min(y0, s.tris[i + 1]); y1 = Math.max(y1, s.tris[i + 1]);
    z0 = Math.min(z0, s.tris[i + 2]); z1 = Math.max(z1, s.tris[i + 2]);
  }
  return isFinite(x0) ? { x0, y0, z0, x1, y1, z1 } : null;
}
