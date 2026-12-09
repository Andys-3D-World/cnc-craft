/**
 * TWO-SIDED MILLING – from the drawing to the two programs
 *
 * Each bed keeps two lists of shapes: front and back (editor/beds.ts). A program is built from one list only, in
 * the coordinates that list is drawn in – the G-code generator mirrors nothing. What belongs to a side – the pin holes
 * (front program), the note at the top of the program, the warnings that need both sides and the material left under
 * each cut with an onion skin – is worked out in Rust (src-tauri/src/twosidedjob.rs, here as WebAssembly). This file
 * hands over the drawing and the tools and puts the texts into the chosen language.
 */
import { t, tMm, ascii } from "./i18n/i18n";
import { bedSetup, twoSidedOn, viewSide, sideShapes } from "./editor/beds";
import { bedSizeMm } from "./editor/editorState";
import { isMill } from "./machineMode";
import { rotary } from "./rotary";
import { getTool, getTools, activeTool, type MillingTool } from "./toolLibrary";
import type { Side, TwoSidedSetup } from "./twoSided";
import { nonFinite } from "./camJob";
import { rustNow } from "./wasm/rustNow";

/** Setup of the active bed when two-sided milling applies (router only, no rotary axis) */
export function activeSetup(): TwoSidedSetup | null {
  if (!twoSidedOn() || !isMill() || rotary.on) return null;
  return bedSetup();
}

/** Everything that changes the two programs but is not a shape (for "is the built job still current?") */
export function twoSidedFingerprint(): string {
  const s = activeSetup();
  return s ? JSON.stringify([s, viewSide()]) : "";
}

/** Tool that drills the pin holes: the chosen one, otherwise the standard tool */
export function pinTool(s: TwoSidedSetup): MillingTool | null {
  return getTool(s.pinToolId) || activeTool || null;
}

/** A text from Rust: key and values (a value can be a text itself) */
type Tx = string | { $t: string; p?: Record<string, unknown> };
const say = (f: (key: string, p?: Record<string, string | number>) => string) => {
  const go = (w: Tx): string => typeof w === "string" ? w : f(w.$t, w.p
    ? Object.fromEntries(Object.entries(w.p).map(([k, v]) => [k, v && typeof v === "object" && "$t" in v ? go(v as Tx) : v])) as Record<string, string | number>
    : undefined);
  return go;
};

/** Ask Rust (twosidedjob.rs) with both sides of the drawing and the tool library – the same tools as the mill job */
function ask<T>(op: string, s: TwoSidedSetup, extra: Record<string, unknown> = {}): T {
  const lib = getTools();
  const at = activeTool ? lib.indexOf(activeTool) : -1;
  const list: MillingTool[] = activeTool && at < 0 ? [...lib, activeTool] : lib;
  const r = rustNow<T>("two_sided_job", {
    op, setup: s, front: sideShapes("front"), back: sideShapes("back"), bed: bedSizeMm(),
    lib: list, libLen: lib.length, active: activeTool ? (at < 0 ? lib.length : at) : null, ...extra,
  }, nonFinite);
  if (r === null) throw new Error(`two-sided ${op}: no answer from Rust (WebAssembly)`);
  return r;
}

/** Part boxes (front frame, mm) for the automatic pin layout */
export function partBoxes(s: TwoSidedSetup): { minX: number; minY: number; maxX: number; maxY: number }[] {
  // JSON has no NaN: a box of a shape with a broken coordinate comes back as null
  return ask<Record<"minX" | "minY" | "maxX" | "maxY", number | null>[]>("partBoxes", s)
    .map(b => ({ minX: b.minX ?? NaN, minY: b.minY ?? NaN, maxX: b.maxX ?? NaN, maxY: b.maxY ?? NaN }));
}

/** Warnings about the pins (texts for the panel, the console and the setup sheet) */
export function pinWarnings(s: TwoSidedSetup): string[] {
  return ask<Tx[]>("pinWarnings", s).map(say(t));
}

/** Warnings about the depths of both sides together */
export function depthWarnings(s: TwoSidedSetup): string[] {
  return ask<Tx[]>("depthWarnings", s).map(say(t));
}

/**
 * "Cut through" for the selected shapes of the shown side: depth = what is left after the other side's cut at the
 * same place, plus a little extra. Returns how many shapes were changed.
 */
export function setThroughDepth(selected: any[]): number {
  const s = activeSetup();
  if (!s) return 0;
  const depths = ask<(number | string | null)[]>("through", s, { selected, side: viewSide() });
  let n = 0;
  selected.forEach((shape, i) => {
    const d = depths[i];
    if (d === null || d === undefined) return;
    shape.millingDepth = typeof d === "string" ? Number(d) : d;
    n++;
  });
  return n;
}

export interface TwoSidedJob {
  side: Side;
  shapes: any[];      // the shapes of this side (as given for the shown side, the stored list for the other)
  stockUnder: Map<string, number>;   // onion skin: material left under each cut of this side that has one (by shape id)
  pins: any[];        // pin holes (front program only)
  header: string;     // comment lines for the top of the program
  warnings: string[];
}

/** What the program of one side is made of. null = two-sided milling is not in use (G-code as always) */
export function twoSidedJob(viewShapes: any[], side?: Side): TwoSidedJob | null {
  const s = activeSetup();
  if (!s) return null;
  const sd = side ?? viewSide();
  const shapes = sd === viewSide() ? viewShapes : sideShapes(sd);
  const r = ask<{ header: Tx[]; pins: any[]; stockUnder: [string, number][]; warnings: Tx[] }>("job", s, { side: sd });
  const gc = say(tMm);
  return {
    side: sd, shapes, stockUnder: new Map(r.stockUnder), pins: r.pins,
    header: r.header.map(h => `(${ascii(gc(h))})\n`).join(""), warnings: r.warnings.map(say(t)),
  };
}
