/**
 * RELIEF: volles Raster rechnen – nur in Rust (src-tauri/src/relief.rs). In der App über die Brücke (reliefDialog.ts,
 * relief_build), sonst und für die kleine Vorschau sofort als WebAssembly (dieselbe Rust-Datei).
 */
import type { HeightField } from "./heightField.ts";
import type { ImageReliefOpts } from "./imageRelief.ts";
import type { VPt, VectorReliefOpts } from "./vectorRelief.ts";
import { rustNowBin } from "../wasm/rustNow.ts";
import { reliefBody, reliefFromRaw } from "./reliefRust.ts";

export type ReliefJob =
  | { kind: "image"; gray: Float32Array; sw: number; sh: number; opts: ImageReliefOpts }
  | { kind: "vector"; loops: VPt[][]; opts: VectorReliefOpts };

export interface ReliefBuilt { field: HeightField; pos: Float32Array; x0: number; y0: number; flat: boolean }

/** Relief bauen (Feld und Netz); null = kein Relief (z. B. keine geschlossene Kontur) */
export function buildRelief(job: ReliefJob): ReliefBuilt | null {
  const r = rustNowBin("relief_now", reliefBody(job));
  if (!r) throw new Error("relief_now: Rust (WebAssembly) is not available");
  return reliefFromRaw(r.body);
}
