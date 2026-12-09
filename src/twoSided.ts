/**
 * TWO-SIDED MILLING – types and calls (no UI, no DOM; tests in tests/twoSided.test.ts). The maths is only in Rust (twosided.rs)
 *
 * Mill one side, turn the stock over, mill the other side. Dowel pins in the spoilboard line both sides up.
 *
 * How it fits together:
 *  - The stock is a rectangle (lower-left corner x/y, size w/h, thickness) in job coordinates (mm, Y up).
 *  - It is turned over about its own centre line: "lr" = left edge goes right (like a book page, the line runs
 *    along Y), "fb" = front edge goes back (the line runs along X). The stock lands on the same footprint.
 *  - Front shapes are stored as the machine sees them with the front up, back shapes as the machine sees them
 *    after turning. So the G-code of a side never mirrors anything. A point of the real part that sits at p with
 *    the front up sits at mirrorPoint(p) with the back up. That is used to show the other side as a ghost,
 *    to copy shapes to the other side and to compare depths.
 *  - Pin holes are drilled by the front program through the stock into the spoilboard. After turning, a hole
 *    drilled at p lies at mirrorPoint(p). The stock only fits back on the pins when every pin has a partner
 *    there: on the turning line, or in mirrored pairs.
 *  - X/Y zero never changes between the sides (the pins sit in the spoilboard). Z zero is the stock's nominal
 *    top on both sides: with zRef "spoil" the user touches the spoilboard and sets Z to −thickness.
 */
import { scaleShape, MM_TO_PIXEL } from "./shapeTransform.ts";
import { rustNow, rustOnly } from "./wasm/rustNow.ts";

export type Side = "front" | "back";
export type Flip = "lr" | "fb";
export type ZRef = "spoil" | "top";
export interface Pt { x: number; y: number }
export interface StockRect { x: number; y: number; w: number; h: number }

export interface TwoSidedSetup {
  on: boolean;
  flip: Flip;
  stock: StockRect;      // mm, lower-left corner and size
  thickness: number;     // mm
  zRef: ZRef;
  pinsOn: boolean;       // front program drills the pin holes
  pinDia: number;        // mm
  pinDepth: number;      // mm into the spoilboard
  pins: Pt[];            // mm, as seen with the front up
  pinsAuto: boolean;     // positions follow the stock until the user edits them
  pinToolId?: string;
}

export const MAX_PINS = 12;

export function defaultSetup(): TwoSidedSetup {
  const s: TwoSidedSetup = {
    on: false, flip: "lr", stock: { x: 20, y: 20, w: 200, h: 150 }, thickness: 18, zRef: "spoil",
    pinsOn: true, pinDia: 6, pinDepth: 8, pins: [], pinsAuto: true,
  };
  s.pins = defaultPins(s, []);
  return s;
}

/** Setup from a project file: only known fields, numbers in sane ranges */
export function cleanSetup(raw: any): TwoSidedSetup | null {
  if (!raw || typeof raw !== "object") return null;
  // nur Rust (twosided.rs, als WebAssembly)
  return rustOnly<TwoSidedSetup | null>("two_sided_clean", { raw: JSON.parse(JSON.stringify(raw)) }, "cleanSetup", (x: unknown) => x,
    (x: any) => x === null || (!!x && typeof x === "object" && Array.isArray(x.pins)));
}

export const cloneSetup = (s: TwoSidedSetup): TwoSidedSetup => ({ ...s, stock: { ...s.stock }, pins: s.pins.map(p => ({ ...p })) });

/** The line the stock is turned about: "lr" → x = at (runs along Y), "fb" → y = at (runs along X). null = no answer from Rust */
export function flipLine(s: Pick<TwoSidedSetup, "flip" | "stock">): { along: "x" | "y"; at: number } | null {
  // nur Rust (twosided.rs)
  const l = rustNow<{ along: "x" | "y"; at: number }>("two_sided_parts", { op: "flipLine", flip: s.flip, stock: s.stock });
  return l && (l.along === "x" || l.along === "y") && Number.isFinite(l.at) ? l : null;
}

/** Where a point of the part lies once the stock is turned over (mm). Applying it twice gives the point back. null = no answer */
export function mirrorPoint(p: Pt, s: Pick<TwoSidedSetup, "flip" | "stock">): Pt | null {
  // nur Rust (twosided.rs)
  const q = rustNow<Pt>("two_sided_parts", { op: "mirror", p: { x: p.x, y: p.y }, setup: full({ flip: s.flip, stock: s.stock }) });
  return q && Number.isFinite(q.x) && Number.isFinite(q.y) ? q : null;
}

/** Wendelinie oder ein Fehler – nie still ungespiegelt weiter */
function lineOf(s: Pick<TwoSidedSetup, "flip" | "stock">): { along: "x" | "y"; at: number } {
  const l = flipLine(s);
  if (!l) throw new Error("flipLine: no answer from Rust (WebAssembly)");
  return l;
}

/** Mirror a drawing shape (world pixels) in place – the same routine as the editor's own mirror command. Throws without Rust */
export function mirrorShape(shape: any, s: Pick<TwoSidedSetup, "flip" | "stock">): any {
  const l = lineOf(s), at = l.at * MM_TO_PIXEL;
  if (l.along === "y") scaleShape(shape, at, 0, -1, 1); else scaleShape(shape, 0, at, 1, -1);
  return shape;
}

/**
 * Move back shapes from one setup to another so they stay at the same place on the real part
 * (turn back with the old line, turn over with the new one). Front shapes never move.
 */
export function remapBackShape(shape: any, from: Pick<TwoSidedSetup, "flip" | "stock">, to: Pick<TwoSidedSetup, "flip" | "stock">): any {
  const a = lineOf(from), b = lineOf(to);
  if (a.along === b.along && Math.abs(a.at - b.at) < 1e-9) return shape;
  return mirrorShape(mirrorShape(shape, from), to);
}

const two = <T>(op: string, args: Record<string, unknown>): T => {
  const r = rustNow<T>("two_sided_parts", { op, ...JSON.parse(JSON.stringify(args)) });
  if (r === null) throw new Error(`two-sided ${op}: no answer from Rust (WebAssembly)`);
  return r;
};
/** Rust wants a complete setup: what the caller does not give comes from the defaults (they do not change the answer) */
const BASE: TwoSidedSetup = { on: false, flip: "lr", stock: { x: 0, y: 0, w: 0, h: 0 }, thickness: 0, zRef: "spoil", pinsOn: true, pinDia: 0, pinDepth: 0, pins: [], pinsAuto: true };
const full = (s: Partial<TwoSidedSetup>) => ({ ...BASE, ...s, pinToolId: undefined });

// ---------------------------------------------------------------------
// Dowel pins
// ---------------------------------------------------------------------

export interface Box { minX: number; minY: number; maxX: number; maxY: number }

/**
 * Sensible positions: two pins on the turning line near both ends of the stock. If one of them would sit in a
 * part (boxes in mm, front frame), four pins in the corners instead (two mirrored pairs).
 */
export function defaultPins(s: Pick<TwoSidedSetup, "flip" | "stock" | "pinDia">, parts: Box[]): Pt[] {
  // nur Rust (twosided.rs)
  return two<Pt[]>("defaultPins", { setup: full(s), parts });
}

/** A cut path of either side, in mm, already in the front frame. grow = how far the cut reaches beyond the line */
export interface PinObstacle { pts: Pt[]; closed: boolean; grow: number }

export type PinIssueCode = "few" | "asym" | "inPart" | "offStock" | "offBed" | "close";
export interface PinIssue { code: PinIssueCode; pin: number }  // pin = 1-based number, 0 = all

export type PinCut = "drill" | "inside" | "pocket" | "tooBig";

// ---------------------------------------------------------------------
// Depths of both sides together
// ---------------------------------------------------------------------

/**
 * One cut of one side, in mm, in the FRONT frame (back cuts mirrored back by the caller).
 * area = everything inside pts is removed (pocket, facing, drilled hole), groove = a slot of `width` along pts.
 */
export interface Removal {
  side: Side;
  n: number;               // shape number for messages (1-based, per side)
  kind: "area" | "groove";
  pts: Pt[];
  closed: boolean;
  depth: number;           // mm, positive
  width: number;           // groove: cutter Ø
  outline: boolean;        // cut around a part (mode "outside", closed): cutting it through sets the part free
  tabH: number;            // height of holding tabs above the bottom of this cut, 0 = none
  skin?: number;           // onion skin this cut leaves on purpose (mm, onionSkin.ts) – depth already ends above it
}

export type DepthIssueCode = "looseFront" | "loose" | "tabsThin" | "through" | "thin";
export interface DepthIssue { code: DepthIssueCode; front: number; back: number; left: number }
