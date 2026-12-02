/**
 * TWO-SIDED MILLING – the maths (no UI, no DOM; tests in tests/twoSided.test.ts)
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

/** The line the stock is turned about: "lr" → x = at (runs along Y), "fb" → y = at (runs along X) */
export function flipLine(s: Pick<TwoSidedSetup, "flip" | "stock">): { along: "x" | "y"; at: number } {
  return s.flip === "lr" ? { along: "y", at: s.stock.x + s.stock.w / 2 } : { along: "x", at: s.stock.y + s.stock.h / 2 };
}

/** Where a point of the part lies once the stock is turned over (mm). Applying it twice gives the point back. */
export function mirrorPoint(p: Pt, s: Pick<TwoSidedSetup, "flip" | "stock">): Pt {
  const l = flipLine(s);
  return l.along === "y" ? { x: 2 * l.at - p.x, y: p.y } : { x: p.x, y: 2 * l.at - p.y };
}

/** Mirror a drawing shape (world pixels) in place – the same routine as the editor's own mirror command */
export function mirrorShape(shape: any, s: Pick<TwoSidedSetup, "flip" | "stock">): any {
  const l = flipLine(s), at = l.at * MM_TO_PIXEL;
  if (l.along === "y") scaleShape(shape, at, 0, -1, 1); else scaleShape(shape, 0, at, 1, -1);
  return shape;
}

/**
 * Move back shapes from one setup to another so they stay at the same place on the real part
 * (turn back with the old line, turn over with the new one). Front shapes never move.
 */
export function remapBackShape(shape: any, from: Pick<TwoSidedSetup, "flip" | "stock">, to: Pick<TwoSidedSetup, "flip" | "stock">): any {
  const a = flipLine(from), b = flipLine(to);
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

/** Distance of the pin centres from the stock edge for the automatic layout */
export const pinMargin = (dia: number) => Math.max(8, dia * 1.5);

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


/** Tolerance for "mirrored partner": a hundredth of a millimetre */
export const PIN_SYM_TOL = 0.01;

export function pinIssues(s: TwoSidedSetup, obstacles: PinObstacle[], bed: { w: number; h: number } | null): PinIssue[] {
  // nur Rust (twosided.rs)
  return two<PinIssue[]>("pinIssues", { setup: full(s), obstacles, bed });
}

export type PinCut = "drill" | "inside" | "pocket" | "tooBig";

/** How the pin hole is made with a given tool: drilled with a matching Ø, milled as a circle with a smaller one */
export function pinCut(pinDia: number, toolDia: number, toolIsDrill: boolean): PinCut {
  // nur Rust (twosided.rs)
  return two<PinCut>("pinCut", { pinDia, toolDia, toolDrill: toolIsDrill });
}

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

/** A web thinner than this counts as "almost through" */
export const MIN_WEB = 0.5;
/** Holding tabs thinner than this no longer hold */
export const MIN_TAB = 0.3;


/**
 * What front and back do together. T = stock thickness.
 *  looseFront: the front alone cuts a part free without tabs – after turning nothing lines it up
 *  loose:      front and back together cut a part free and neither leaves tabs
 *  tabsThin:   the two cuts overlap so far that less than MIN_TAB of the tabs is left
 *  through:    two cuts that each stop inside the material meet – a hole appears
 *  thin:       less than MIN_WEB is left between them
 * Tabs: where one side leaves a tab of height h and the cuts overlap by `over`, h − over of it is left.
 * Onion skin: a cut that leaves a skin on purpose is not "thin" as long as the whole skin is still there.
 */
export function depthIssues(list: Removal[], T: number): DepthIssue[] {
  // nur Rust (twosided.rs)
  return two<DepthIssue[]>("depthIssues", { list, t: T });
}

/** Deepest cut of the other side at this shape (0 = none) – what a through cut may subtract */
export function otherSideDepth(shape: Removal, others: Removal[]): number {
  // nur Rust (twosided.rs)
  return two<number>("otherSideDepth", { shape, others });
}

/** Overcut of a through cut: a little more than needed so no skin stays */
export const THROUGH_EXTRA = 0.2;

/** Depth (positive mm) that just cuts through when the other side already removed `otherDepth` at the same place */
export function throughDepth(T: number, otherDepth: number, extra = THROUGH_EXTRA): number {
  // nur Rust (twosided.rs)
  return two<number>("throughDepth", { t: T, other: otherDepth, extra });
}
