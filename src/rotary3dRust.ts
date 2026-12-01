/**
 * DREHACHSE + 3D-MODELL IN RUST (rotary3d.rs)
 *
 * Der Auftrag als Rohdaten (Kopf als JSON, dann die f32-Werte von Modell oder Höhenfeldern). Gerechnet wird nur in Rust:
 * in der App über die Brücke (rotaryRun, für die langen Rechnungen), sonst und sofort als WebAssembly (rotaryNow).
 * Die kurzen Zusammenfassungen (Anzahl, Prüfsumme über die f32-Bits) nutzt der Test.
 */
import { f32Hash } from "./relief/reliefRust.ts";
import { importInApp } from "./importers/importRust.ts";
import { rustNowBin } from "./wasm/rustNow.ts";
import type { Path3D } from "./cam3d.ts";
import type { CarveResult } from "./view3d/carveSim.ts";

/** Kopf als JSON (4 Byte Länge, little-endian), danach die Werte aller Felder hintereinander */
export function rotaryBody(head: unknown, ...data: Float32Array[]): Uint8Array {
  const h = new TextEncoder().encode(JSON.stringify(head));
  const n = data.reduce((s, d) => s + d.length, 0);
  const out = new Uint8Array(4 + h.length + n * 4);
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  let at = 4 + h.length;
  for (const d of data) { out.set(new Uint8Array(d.buffer, d.byteOffset, d.length * 4), at); at += d.length * 4; }
  return out;
}

export const pathSummary = (paths: Path3D[]) => paths.map(p => ({ kind: p.kind, layer: p.layer, top: p.top, n: p.pts.length, h: f32Hash(p.pts) }));
export const meshSummary = (m: { tris: Float32Array; maxR: number; scale: number }) => ({ tris: f32Hash(m.tris), n: m.tris.length, maxR: m.maxR, scale: m.scale });
export const previewSummary = (p: CarveResult) => ({ nx: p.nx, ny: p.ny, x0: p.x0, y0: p.y0, cell: p.cell, h: f32Hash(p.h), minZ: p.minZ, moves: p.moves });

/** Antwort von rotary3d_run: Kopf (JSON, auf 4 Byte aufgefüllt, davor u32 Länge) und die f32-Werte (Aufbau: rotary3d.rs run_raw) */
export function unpack(buf: ArrayBuffer): { head: any; data: Float32Array } {
  const n = new DataView(buf).getUint32(0, true);
  if (n % 4 || 4 + n > buf.byteLength || (buf.byteLength - 4 - n) % 4) throw new Error("rotary3d_run: broken answer");
  return { head: JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, n))), data: new Float32Array(buf.slice(4 + n)) };
}

/** Sofort in Rust (WebAssembly): derselbe Auftrag wie rotary3d_run; wirft, wenn Rust nicht antwortet */
export function rotaryNow(head: unknown, ...data: Float32Array[]): { head: any; data: Float32Array } {
  const r = rustNowBin("rotary3d_run", rotaryBody(head, ...data));
  if (!r) throw new Error("rotary 3D: no answer from Rust (WebAssembly)");
  return { head: r.head, data: new Float32Array(r.body) };
}

/** Rust rechnet den Auftrag: in der App über die Brücke (blockiert das Fenster nicht), sonst oder wenn sie scheitert sofort */
export async function rotaryRun(head: unknown, ...data: Float32Array[]): Promise<{ head: any; data: Float32Array }> {
  if (importInApp()) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      return unpack(await invoke<ArrayBuffer>("rotary3d_run", rotaryBody(head, ...data)));
    } catch (e) { console.warn("rotary3d_run over the bridge failed, Rust in the window calculates:", e); }
  }
  return rotaryNow(head, ...data);
}

/** Bahnen aus der Antwort (Kopf { paths: [{ kind, layer, top, n }] }, Punkte hintereinander) */
export function pathsFromRaw(r: { head: any; data: Float32Array }): Path3D[] {
  let at = 0;
  const out = (r.head.paths as { kind: number; layer: number; top: number; n: number }[]).map(p => {
    const pts = r.data.slice(at, at + p.n);
    at += p.n;
    return { kind: p.kind, layer: p.layer, top: p.top, pts };
  });
  if (at !== r.data.length) throw new Error("rotary3d_run: broken paths");
  return out;
}

/** gedrehte Modelle aus der Antwort (Kopf { each, count }) */
export function turnedFromRaw(r: { head: any; data: Float32Array }): Float32Array[] {
  const { each, count } = r.head as { each: number; count: number };
  if (r.data.length !== each * count) throw new Error("rotary3d_run: broken sides");
  return Array.from({ length: count }, (_, k) => r.data.slice(k * each, (k + 1) * each));
}
