/**
 * SAME PATH? Reads a posted file back with the simulation's G-code reader and compares it with the neutral program.
 * The reader knows nothing about the post-processor, so a mistake in the translation (wrong unit, lost move, G0
 * instead of G1, arc turned the other way) shows up here. Used before a posted file is saved and in the tests.
 *
 * Compared are: every corner of the path and the middle of every move (with its kind: rapid, cut, travel), in order,
 * within `tol` mm, in both directions; every feed (F) and every spindle speed (S), word by word; the unit of the file.
 * Not compared: waiting times, comments, tool numbers.
 */
import { rustNow } from "../wasm/rustNow.ts";

export interface PathCheck {
  ok: boolean;
  /** what differs: "" = nothing */
  why: "" | "path" | "feed" | "speed" | "unit";
  /** largest distance between the two paths (mm) */
  maxDev: number;
  /** line (1-based) of the first difference – in the neutral program, or in the posted file when `inPosted` */
  line: number;
  inPosted: boolean;
}

/**
 * @param inch  unit the posted file is meant to have
 * @param tol   mm – 0.02 is far below anything a router can show and far above rounding to 4 decimals of an inch
 */
export function samePath(neutral: string, posted: string, inch: boolean, tol = 0.02): PathCheck {
  // nur Rust (pathcheck.rs, sofort als WebAssembly)
  const r = rustNow<PathCheck>("post_parts", { op: "same", neutral, posted, inch, tol });
  if (!r || typeof r.ok !== "boolean") throw new Error("post_parts: Rust (WebAssembly) is not available");
  return r;
}
