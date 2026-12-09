/**
 * PLASMA: what happens to one shape – cut it, only spot its centre, or leave it out.
 *
 * Spotting = the torch fires for a moment over the centre of a hole without moving. That leaves a small mark to
 * drill the hole afterwards (holes much smaller than the sheet is thick do not come out round with plasma).
 *
 *   shape.plasmaOp  "cut" | "spot" | "skip" – missing or anything else = automatic
 *   automatic:      closed holes (cut on the inside) up to `spotMax` mm are spotted, everything else is cut.
 *                   spotMax 0 = automatic spotting off, so drawings without these settings give the same G-code as before.
 *
 * The decision is worked out only in Rust (plasmaspot.rs, via plasmaCam.ts shapeOp); here the setting and its limits.
 * No machine code in here – plasmaCam.ts writes the G-code.
 */
import { rustNow } from "./wasm/rustNow.ts";

export type PlasmaOp = "auto" | "cut" | "spot" | "skip";
export const PLASMA_OPS: PlasmaOp[] = ["auto", "cut", "spot", "skip"];
export interface XY { x: number; y: number }

/** Spot time: at least 20 ms (shorter and no arc starts), at most 2 s (longer burns a hole) */
export const SPOT_MS_MIN = 20, SPOT_MS_MAX = 2000;

let warned = false;
/** Setting of the shape, cleaned (it can come from a project file) – only Rust decides (plasmaspot.rs); without an answer "auto" */
export function plasmaOpOf(shape: any): PlasmaOp {
  const v = shape?.plasmaOp;
  let r: unknown[] | null = null;
  try { r = rustNow<unknown[]>("plasma_spot_check", { calls: [["opOf", { plasmaOp: typeof v === "string" ? v : null }]] }); } catch { r = null; }
  const x = Array.isArray(r) ? r[0] : null;
  if (typeof x === "string" && (PLASMA_OPS as string[]).includes(x)) return x as PlasmaOp;
  if (!warned) { warned = true; console.warn("plasmaOpOf: no usable answer from Rust (WebAssembly)"); }
  return "auto";
}
