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
export type PlasmaOp = "auto" | "cut" | "spot" | "skip";
export const PLASMA_OPS: PlasmaOp[] = ["auto", "cut", "spot", "skip"];
export interface XY { x: number; y: number }

/** Spot time: at least 20 ms (shorter and no arc starts), at most 2 s (longer burns a hole) */
export const SPOT_MS_MIN = 20, SPOT_MS_MAX = 2000;

/** Setting of the shape, cleaned (it can come from a project file) */
export function plasmaOpOf(shape: any): PlasmaOp {
  const v = shape?.plasmaOp;
  return v === "cut" || v === "spot" || v === "skip" ? v : "auto";
}
