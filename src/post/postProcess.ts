/**
 * POST-PROCESSOR: turns CNC Craft's neutral router program (millimetres, written for GRBL) into a file for another
 * controller, described by a PostDef (posts.ts). No screen, no settings – text in, text out.
 *
 * What it reads is only what CNC Craft itself writes: G0–G3 with X Y Z I J F, G4 P, G17, G21, G90, G54–G59,
 * M0/M1, M3/M4 S, M5, M6 T, M7–M9, M2/M30 and comments in brackets. Anything else stops the translation with the line
 * number – better no file than a file with a line nobody checked.
 *
 * Rules:
 *  - GRBL in millimetres: the program comes back unchanged, character for character.
 *  - Inches: X Y Z I J are divided by 25.4 and written with 4 decimals, F with 2. S, P and tool numbers stay.
 *  - Arcs: after rounding, the centre is put back onto the line of equal distance to start and end and written with
 *    one decimal more (I J), so both radii match again (Mach3 allows 0.0002 inch / 0.002 mm, LinuxCNC 0.0005 inch /
 *    0.005 mm). In millimetres X Y Z keep their text, only I and J are written again. An arc that becomes shorter
 *    than one step of the last decimal would read as a full circle – it is written as a straight line instead.
 *  - Tool table: the first tool is loaded and its length switched on (T… M6, G43 H…) BEFORE the first move. The start
 *    line cancels the tool length (G49); a Z move before G43 would otherwise sit a whole tool length too low.
 *  - No tool table: no T, M6, G43 or G49 at all. The tool change is a pause (M0).
 *  - Rotary axis (A): not translated yet – the feed of a turning axis means something different on each controller.
 */
import { rustNow } from "../wasm/rustNow.ts";
import type { PostDef } from "./posts.ts";

export interface PostOptions {
  inch: boolean;
  /** tool lengths from the controller's tool table (T… M6, G43 H…); false = pause, nothing about tool lengths */
  toolTable: boolean;
  /** comment lines for the top of the file: plain ASCII, no brackets */
  info?: string[];
  /** comment for the unit line of a program that keeps its own start (GRBL in inches) */
  inchNote?: string;
}

export type PostErrorCode = "rotary" | "unknown" | "relative" | "inchInput" | "noTool" | "arc" | "afterEnd" | "noEnd";
export interface PostError { code: PostErrorCode; line: number; text: string }
export interface PostResult { gcode: string; error?: PostError }


/** number with a fixed count of decimals, never "-0.000" */
export function fixed(v: number, d: number): string {
  const s = v.toFixed(d);
  return /^-0\.?0*$/.test(s) ? s.slice(1) : s;
}

export function postProcess(neutral: string, def: PostDef, o: PostOptions): PostResult {
  // nur Rust (postproc.rs, sofort als WebAssembly; in der App über die Brücke mit Rückprüfung, postExport.ts)
  const r = rustNow<PostResult>("post_parts", { op: "process", neutral, def, o });
  if (!r || typeof r.gcode !== "string") throw new Error("post_parts: Rust (WebAssembly) is not available");
  return r;
}
