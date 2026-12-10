// Helper for the tests (not a test itself): generators whose TypeScript copy is deleted, calculated by Rust in the
// WebAssembly build (the same command and job as the dialogs send, src/dialogCalc.ts). npm test builds the file first.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadRustNow, rustNow } from "../src/wasm/rustNow.ts";
import type { BoxOptions, Panel } from "../src/box.ts";
import type { BirdhouseOptions, BirdPanel, BirdProblem } from "../src/birdhouse.ts";
import type { DividerOptions, DividerResult } from "../src/divider.ts";
import type { ShelfOptions, ShelfResult } from "../src/shelf.ts";
import type { JointOptions, JointResult } from "../src/joints.ts";
import type { FoldBoxOptions, FoldBoxResult } from "../src/foldBox.ts";
import type { CandyOptions, CandyResult } from "../src/candyHolder.ts";
import type { OrnamentText } from "../src/ornament.ts";
import type { ShapeBoxOptions, ShapeBoxResult } from "../src/shapeBox.ts";
import type { OrnamentOptions, OrnamentResult } from "../src/ornament.ts";
import type { PuzzleOptions, PuzzleResult } from "../src/puzzle.ts";
import type { SlotOrnamentOptions, SlotResult } from "../src/slotOrnament.ts";
import type { ShadowBoxOptions, ShadowBoxResult } from "../src/shadowBox.ts";
import type { MandalaOptions, Mandala } from "../src/mandala.ts";
import type { VentOptions, VentResult } from "../src/vent.ts";
import type { ScaleOptions, ScaleResult } from "../src/scales.ts";
import type { BridgeOptions, BridgeResult, XY as BridgeXY } from "../src/stencilBridge.ts";
import type { Pt as TexPt, TextureOpts } from "../src/deco/texture.ts";
import type { Plan as ReimportPlan } from "../src/reimportMatch.ts";
import { type TopperOptions, type TopperResult } from "../src/letterTopper.ts";

assert.ok(await loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm – npm test builds it");

/** command + job → Rust's answer (fails the test when Rust gives none) */
export function rust<T>(cmd: string, args: unknown): T {
  const r = rustNow<T>(cmd, args);
  assert.ok(r !== null, `${cmd}: Rust answers`);
  return r as T;
}

/** box generator (boxgen.rs) */
export const boxPanels = (o: BoxOptions): Panel[] => rust<Panel[]>("box_check", { o });

/** birdhouse (birdhouse.rs): problem, panels, finished size and entrance floor in one answer */
type Bird = { problem: BirdProblem; panels: BirdPanel[]; size: { W: number; D: number; H: number }; floor: number };
export const birdhouse = (o: BirdhouseOptions): Bird => rust<Bird>("birdhouse_check", { o });
export const birdhousePanels = (o: BirdhouseOptions) => birdhouse(o).panels;
export const birdProblem = (o: BirdhouseOptions) => birdhouse(o).problem;
export const birdhouseSize = (o: BirdhouseOptions) => birdhouse(o).size;
export const holeFloor = (o: BirdhouseOptions) => birdhouse(o).floor;

/** compartment divider (slotparts.rs); { err } when Rust refuses (as the window's exception used to be) */
export const divider = (o: DividerOptions): DividerResult => rust<DividerResult>("divider_check", { o });

/** slot-together shelf, wood joint, one-piece folding box (slotparts.rs, joints.rs, foldbox.rs) */
export const shelf = (o: ShelfOptions): ShelfResult => rust<ShelfResult>("shelf_check", { o });
export const joint = (o: JointOptions): JointResult => rust<JointResult>("joint_check", { o });
export const foldBox = (o: FoldBoxOptions): FoldBoxResult => rust<FoldBoxResult>("fold_box_check", { o });

/** candy holder (candyholder.rs, with the text the window read) and shape box (shapebox.rs) */
export const candyHolder = (o: CandyOptions, text: OrnamentText = { area: [], lines: [] }): CandyResult => rust<CandyResult>("candy_holder_check", { job: { o, text } });
export const shapeBox = (o: ShapeBoxOptions): ShapeBoxResult => rust<ShapeBoxResult>("shape_box_check", { job: { o } });

/** ornament (ornament.rs), family decoration (familydeco.rs), birth letter layout (birthletter.rs) */
export const ornament = (o: OrnamentOptions, text: OrnamentText): OrnamentResult => rust<OrnamentResult>("ornament_check", { job: { o, text } });
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const familyDeco = (o: any, family: OrnamentText, names: OrnamentText[]): any => rust("family_deco_check", { job: { o, family, names } });
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const layoutBirth = (inp: any): any => rust("birth_layout_check", { inp });
/** letter topper (lettertopper.rs): the frame (here only its hanging holes) and the topper from the options the frame
 *  was made with – one letter per call */
export const topperFrame = (o: TopperOptions) => ({ ...rust<{ holeAt: [number, number][]; holeR: number; open: { x0: number; y0: number; x1: number; y1: number } }>("genhelp_parts", { op: "topperFrame", o }), madeWith: o });
export const topper = (frame: { madeWith: TopperOptions }, _o: TopperOptions, text: OrnamentText): TopperResult =>
  rust<TopperResult[]>("letter_topper_check", { job: { o: frame.madeWith, texts: [text] } })[0];

/** puzzle (puzzle.rs), two-piece slot ornament (ornament.rs), shadow box (shadowbox.rs), mandala (generators.rs) */
export const puzzle = (o: PuzzleOptions): PuzzleResult => rust<PuzzleResult>("puzzle_check", { o });
export const slotOrnament = (o: SlotOrnamentOptions): SlotResult => rust<SlotResult>("slot_ornament_check", { o });
export const shadowBox = (o: ShadowBoxOptions, text: OrnamentText = { area: [], lines: [] }): ShadowBoxResult => rust<ShadowBoxResult>("shadow_box_check", { job: { o, text } });
export const mandala = (o: MandalaOptions): Mandala => rust<Mandala>("gen_check", { job: { kind: "mandala", mandala: o } });

/** vent grille and scales (generators.rs), stencil bridges (stencilbridge.rs), surface pattern (deco.rs) */
export const vent = (o: VentOptions): VentResult => rust<VentResult>("gen_check", { job: { kind: "vent", vent: o } });
export const scale = (o: ScaleOptions): ScaleResult => rust<ScaleResult>("gen_check", { job: { kind: "scale", scale: o } });
export const bridgeIslands = (loops: BridgeXY[][], o: BridgeOptions): BridgeResult => rust<BridgeResult>("stencil_check", { job: { loops, o } });
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const makeTexture = (loops: TexPt[][], o: TextureOpts): any => rust("texture_check", { loops, o });

/** re-import plan (reimport.rs): lists of the beds, shapes of the new file, options */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export const planReimport = (lists: { shapes: any[] }[], file: any[], opt: Record<string, unknown>): ReimportPlan =>
  rust<ReimportPlan>("reimport_check", { job: JSON.parse(JSON.stringify({ kind: "plan", lists: lists.map(l => ({ shapes: l.shapes })), file, ...opt })) });

/** pinned answer vs Rust's: same keys (any order), numbers to 1e-9 relative (as `cargo test`), the rest exactly */
export function near(a: unknown, b: unknown, at = ""): void {
  if (typeof a === "number" && typeof b === "number") { assert.ok(Math.abs(a - b) <= 1e-9 * (1 + Math.abs(b)), `${at}: ${a} vs ${b}`); return; }
  if (Array.isArray(a) && Array.isArray(b)) { assert.equal(a.length, b.length, at + " length"); a.forEach((x, i) => near(x, b[i], `${at}[${i}]`)); return; }
  if (a && b && typeof a === "object" && typeof b === "object") {
    assert.deepEqual(Object.keys(a).sort(), Object.keys(b).sort(), at + " keys");
    for (const k of Object.keys(a)) near((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], `${at}.${k}`);
    return;
  }
  assert.deepEqual(a, b, at);
}

// ---- seam split (src/seamSplit.ts – the joint geometry is only in Rust, seamsplit.rs) ----
import type { Seam, SplitKind, Profile, Feature } from "../src/seamSplit.ts";
const profileArgs = new WeakMap<object, unknown>();
/** smallest arc of a seam line for this cutter Ø (laser/plasma: kerf) */
export const minCurveRadius = (toolDia: number, kind: SplitKind = "mill") => rust<number>("seam_geom", { op: "radius", toolDia, kind });
/** sizes of the joint of a seam */
export function seamProfile(seam: Seam, toolDia: number, index = 0, kind: SplitKind = "mill"): Profile {
  const p = rust<Profile>("seam_geom", { op: "profile", seam, toolDia, index, kind });
  profileArgs.set(p, { seam, toolDia, index, kind });
  return p;
}
/** dividing line of the seam with these joints, moved by d, from u0 to u1 (profile from seamProfile above) */
export function seamPath(p: Profile, feats: Feature[], d: number, u0: number, u1: number): [number, number][] {
  const a = profileArgs.get(p);
  assert.ok(a, "seamPath: profile must come from seamProfile");
  return rust("seam_geom", { op: "path", ...(a as object), feats, d, u0, u1 });
}

// ---- word tiles (src/wordTiles.ts keeps only data and the tile outline; wordtiles.rs calculates) ----
import type { TileLayout, WordTileOptions, WordTileResult } from "../src/wordTiles.ts";
type WireLayout = Omit<TileLayout, "cells"> & { cells: [number, number, string][] };
const toLayout = (l: WireLayout): TileLayout => ({ ...l, cells: new Map(l.cells.map(([x, y, ch]) => [`${x},${y}`, ch])) });
/** text → words (upper case, ♥, at most 12) */
export const parseWords = (text: string) => rust<string[]>("word_tiles_parts", { op: "words", text });
/** one try with this seed */
export const layoutWords = (words: string[], seed = 0, aspect = 1) => toLayout(rust<WireLayout>("word_tiles_parts", { op: "layout", words, seed, aspect }));
/** the best of many tries */
export const bestLayout = (words: string[], aspect = 1) => toLayout(rust<WireLayout>("word_tiles_parts", { op: "layout", words, aspect, best: true }));
/** what the dialog gets: plates and tiles plus the layout (seed 0 = the best layout) */
export function wordTiles(o: WordTileOptions & { words: string }, seed = 0): { r: WordTileResult; lay: TileLayout } {
  const w = rust<{ r: WordTileResult; lay: WireLayout }>("word_tiles_check", { job: { o, seed } });
  return { r: w.r, lay: toLayout(w.lay) };
}

// ---- small parts (smallparts.rs, also the row layout on the bed; src/smallParts.ts keeps types) ----
import type { SmallResult, LabelOptions, KeychainOptions, FrameOptions } from "../src/smallParts.ts";
const smallPart = (kind: string, v: object) => rust<SmallResult>("small_parts_check", { job: { kind, v } });
export const labelPart = (o: LabelOptions) => smallPart("label", o);
export const keychainPart = (o: KeychainOptions) => smallPart("keychain", o);
export const framePart = (o: FrameOptions) => smallPart("frame", o);

// ---- gears (geargen.rs; src/gear.ts keeps types and tables, the belt and chain tables are Rust data) ----
import type { GearOptions, GearResult, GearDims, XY as GearXY } from "../src/gear.ts";
const gearPart = <T>(op: string, a: object) => rust<T>("gear_parts", { op, ...a });
/** one or two gears like gear() used to give in the window */
export const gear = (o: GearOptions) => gearPart<GearResult>("gear", { o });
export const gearDims = (z: number, m: number, alpha: number, x = 0) => gearPart<GearDims>("dims", { z, m, alpha, x });
export const gearOutline = (z: number, m: number, alpha: number, backlash: number, x: number, rot = 0) =>
  gearPart<{ pts: GearXY[]; rootGap: number; pointed: boolean }>("outline", { z, m, alpha, backlash, x, rot });
export const toothHalfAngle = (z: number, m: number, alpha: number, backlash: number, x: number, rAt: number) => gearPart<number>("halfAngle", { z, m, alpha, backlash, x, rAt });
export const keyFor = (d: number) => gearPart<{ key: { b: number; t2: number } | null }>("key", { d }).key;
export const noUndercutShift = (z: number, alpha: number) => gearPart<number>("undercut", { z, alpha });
export const boreArea = (o: Pick<GearOptions, "bore" | "boreD" | "keyAuto" | "keyW" | "keyDepth" | "flat">) =>
  gearPart<{ area: [number, number][][][]; reach: number; key: { b: number; t2: number } | null }>("bore", { o: { teeth: 20, module: 1, pressureAngle: 20, backlash: 0, shift: 0, holes: 0, pair: false, teeth2: 20, ...o } });
export type BeltProfile = "gt2" | "htd3m" | "htd5m" | "t5";
export interface RackOptions { module: number; pressureAngle: number; backlash: number; teeth: number; back: number }
export const rackOutline = (o: RackOptions) => gearPart<{ pts: GearXY[]; rootGap: number; length: number; height: number }>("rack", o);
/** pinion on a rack: gear outline turned so a gap meets the first tooth, centre m·z/2 above the pitch line */
export function rackPinion(o: RackOptions, z: number): { pts: GearXY[]; at: GearXY } {
  const n = Math.max(1, Math.round(o.teeth));
  return { pts: gearOutline(z, o.module, o.pressureAngle, o.backlash, 0, -Math.PI / 2 + Math.PI / z).pts, at: [Math.floor((n - 1) / 2) * Math.PI * o.module, o.module * z / 2] };
}
export const pulleyOD = (profile: BeltProfile, z: number) => gearPart<number>("pulleyOD", { profile, z });
export const pulleyArea = (profile: BeltProfile, z: number) => gearPart<[number, number][][][]>("pulleyArea", { profile, z });
export const sprocketDims = (p: number, d1: number, z: number) => gearPart<{ ri: number; D: number; da: number; df: number }>("sprocketDims", { p, d1, z });
export const sprocketArea = (p: number, d1: number, z: number) => gearPart<[number, number][][][]>("sprocketArea", { p, d1, z });

// ---- QR codes and barcodes (qrencode.rs, barcode.rs; src/editor/qrcode.ts and barcode.ts keep only the types) ----
import type { QrEcc, QrCode } from "../src/editor/qrcode.ts";
import type { Bars } from "../src/editor/barcode.ts";
export const encodeQr = (text: string, ecc: QrEcc) => rust<{ code: (QrCode & { outlines: { x: number; y: number }[][] }) | null }>("qr_parts", { op: "encode", text, ecc }).code;
export const qrPenalty = (rows: string[]) => rust<number>("qr_parts", { op: "penalty", rows });
export const code128 = (text: string) => rust<{ code: Bars | null }>("barcode_parts", { op: "bars", kind: "code128", text }).code;
export const ean13 = (text: string) => rust<{ code: Bars | null }>("barcode_parts", { op: "bars", kind: "ean13", text }).code;
export const code128Values = (text: string) => rust<{ values: number[] | null }>("barcode_parts", { op: "values", text }).values;
export const eanCheck = (d12: string) => rust<number>("barcode_parts", { op: "eanCheck", d12 });
export const CODE128 = rust<string[]>("barcode_parts", { op: "table" });

/** cuts of one hinge column (generators.rs) */
export const columnSegments = (height: number, cut: number, bridge: number, shifted: boolean, margin: number) =>
  rust<[number, number][]>("gen_parts", { op: "columns", height, cut, bridge, shifted, margin });

// ---- photo V-carve (photovcarve.rs works on a brightness grid) ----
import { photoRun, type PhotoOpts } from "../src/photoVcarve.ts";
/** sample dark(u, v) (mm in the picture, v up) on a fine grid like the dialog does, then let Rust plan the lines and the G-code */
export function photoFromFn(dark: (u: number, v: number) => number, o: PhotoOpts, feed = 1000, plunge = 300, safeZ = 5) {
  const nx = Math.max(2, Math.min(1500, Math.round(o.w / 0.05) + 1)), ny = Math.max(2, Math.min(1500, Math.round(o.h / 0.05) + 1));
  const g = new Float32Array(nx * ny);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) g[j * nx + i] = Math.max(0, Math.min(1, dark(i / (nx - 1) * o.w, (1 - j / (ny - 1)) * o.h)));
  return photoRun(g, nx, ny, o, feed, plunge, safeZ);
}

// ---- candy holder helpers (candyholder.rs) ----
import type { CandyOptions } from "../src/candyHolder.ts";
type CandyCell = { cx: number; cy: number; hw: number; hh: number; r: number };
const candy = <T>(op: string, a: object) => rust<T>("candy_parts", { op, ...a });
export const middleLayers = (depth: number, clearance: number, thickness: number) => candy<number>("middleLayers", { depth, clearance, thickness });
export const minWall = (t: number) => candy<number>("minWall", { t });
export const safeCornerR = (c: number) => candy<number>("safeCornerR", { c });
export const windowSize = (o: CandyOptions) => candy<{ w: number; h: number }>("windowSize", { o });
export const windowOf = (p: CandyCell, o: CandyOptions) => candy<CandyCell>("windowOf", { p, o });
export const edgeGap = (outline: [number, number][][][], cells: CandyCell[]) => candy<number>("edgeGap", { outline, cells });
export const holeGap = (cells: CandyCell[], at: [number, number] | undefined, r: number) => candy<number>("holeGap", { cells, at: at ?? null, r });
export const foldAngle = (floor: number, band: number, panel: number) => candy<{ a: number | null }>("foldAngle", { floor, band, panel }).a;
export const foldProfile = (floor: number, band: number, panel: number, angle: number) => candy<[number, number][]>("foldProfile", { floor, band, panel, angle });
export const tentGap = (profile: [number, number][], thickness: number, pts: [number, number][]) => candy<number>("tentGap", { profile, thickness, pts });

// ---- season shapes and landscapes (seasonshapes.rs, landscape.rs) and ornament helpers (ornament.rs) ----
import type { SceneOptions } from "../src/landscape.ts";
import type { SeasonShape, SeasonMotif, SeasonTopper, Item } from "../src/seasonShapes.ts";
import type { MultiPolygon } from "polygon-clipping";
const season = <T>(fn: string, a: object): T => {
  const r = rust<any>("season_parts", { fn, ...a });
  if (r && typeof r === "object" && !Array.isArray(r) && typeof r.err === "string") throw new Error(r.err);
  return r as T;
};
export const scene = (o: SceneOptions) => season<{ area: MultiPolygon; lights: MultiPolygon }>("scene", { o });
/** the first n random numbers of the landscape's generator with this seed */
export const rngFirst = (seed: number, n = 5) => season<number[]>("rng", { seed, n });
export const seasonOutline = (kind: SeasonShape) => season<MultiPolygon>("outline", { kind });
export const seasonMotif = (kind: SeasonMotif) => season<MultiPolygon>("motif", { kind });
export const seasonTopper = (kind: SeasonTopper, top: number, S: number) => season<MultiPolygon>("topper", { kind, top, S });
export const seasonItem = (kind: string, x: number, y: number, h: number) => season<Item>("item", { kind, x, y, h });
export const smoothHalf = (right: [number, number, boolean?][], seg = 10) => season<[number, number][]>("smoothHalf", { right, seg });
