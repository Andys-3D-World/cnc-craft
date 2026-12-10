// Helper for the tests (not a test itself): small calculations of the laser, plasma and mill G-code that live only in
// Rust (lasergcode.rs, pocket.rs, millgcode.rs) – called as WebAssembly with the names the tests used for the former
// TypeScript (rapidAvoid.ts, cornerPower.ts, ringFill.ts, pocket.ts, adaptive.ts, driftPoints.ts; removed 1.12.2026).
import "./rustGen.ts"; // loads the WebAssembly
import { rustNow, rustNowBin, rustNowRaw } from "../src/wasm/rustNow.ts";
import type { MultiPolygon } from "polygon-clipping";
import { cmdLineNow, inputsOnly } from "../src/editor/inputsOnly.ts";
import { editMathOnly } from "../src/editor/editMathRust.ts";
import { pathOpNow } from "../src/editor/pathOpsRust.ts";
import { loadNow } from "../src/calcOpsRust.ts";
import { pathsFromRaw, rotaryNow } from "../src/rotary3dRust.ts";
import { shapeToPaths, MM_TO_PIXEL } from "../src/shapeTransform.ts";
import { cutDirOf, cutStartOf } from "../src/cutSetting.ts";
import { outline as tabOutline } from "../src/tabs.ts";
import type { IconKind, Line as BirthLine } from "../src/birthLetter.ts";
import type { LoadTool } from "../src/calcOpsRust.ts";
import type { EvalFeat, Slab } from "../src/editor/body3d.ts";
import type { JobAnchor, JobBox } from "../src/jobOrigin.ts";
import type { JoinResult } from "../src/editor/pathOpsRust.ts";
import type { HingeOptions, HingeResult } from "../src/livingHinge.ts";
import type { CutLimits, CutTool, ResolvedCut } from "../src/millProfiles.ts";
import type { ScoreLine } from "../src/nameConnect.ts";
import type { OrnamentBody, OrnamentOptions, OrnamentText } from "../src/ornament.ts";
import type { ShapeKind } from "../src/shapeBox.ts";
import type { SkinPlan, SkinProblem, SkinSettings } from "../src/onionSkin.ts";
import type { RasterSettings } from "../src/raster/dither.ts";
import type { HeightField } from "../src/relief/heightField.ts";
import type { RField } from "../src/rotary3d.ts";
import type { Path3D } from "../src/cam3d.ts";
import type { CarveResult } from "../src/view3d/carveSim.ts";
import type { KeepHit, KeepZone } from "../src/keepOut.ts";
import type { WrapError, WrapOptions } from "../src/rotaryWrap.ts";
import { wrapJob } from "../src/rotaryRust.ts";
import type { RotaryStock } from "../src/rotaryStock.ts";
import type { ExpBounds, ExpItem } from "../src/vectorExport.ts";
import type { DepthIssue, PinCut, PinIssue, PinObstacle, Removal, TwoSidedSetup } from "../src/twoSided.ts";
import type { Mat } from "../src/linkedCopies.ts";
import { weldMesh, type SliceResult, type StlMesh, type StlView, type ViewCoords, type WeldedMesh } from "../src/stlMesh.ts";
import type { ToolGeom } from "../src/toolGraphics.ts";
import { readFileSync } from "node:fs";

type Pt = { x: number; y: number };
function call<T>(cmd: string, args: Record<string, unknown>): T {
  const r = rustNow<T>(cmd, args);
  if (r === null) throw new Error(`${cmd} ${String(args.op)}: no answer from Rust`);
  return r;
}
const xy = (p: Pt) => ({ x: p.x, y: p.y });

/** Leerfahrten um fertig geschnittene Teile herum (RapidPlanner in lasergcode.rs) */
export class RapidPlanner {
  private cuts: Pt[][] = [];
  private margin: number;
  private bed: { w: number; h: number } | null;
  constructor(margin: number, bed?: { w: number; h: number } | null) { this.margin = margin; this.bed = bed ?? null; }
  addCut(loop: Pt[]) { this.cuts.push(loop.map(xy)); }
  route(a: Pt, b: Pt): Pt[] { return call("laser_parts", { op: "route", margin: this.margin, bed: this.bed ?? null, cuts: this.cuts, a: xy(a), b: xy(b) }); }
}

export interface CornerOpts { accel: number; deviation: number; minPct: number }
export const junctionSpeed = (a: Pt, b: Pt, c: Pt, v: number, o: CornerOpts): number => call("laser_parts", { op: "junction", a: xy(a), b: xy(b), c: xy(c), v, o });
export const cornerPowerPath = (pts: Pt[], closed: boolean, feed: number, s: number, o: CornerOpts): { x: number; y: number; s: number }[] =>
  call("laser_parts", { op: "corner", pts: pts.map(xy), closed, feed, s, o });

export const fillGroups = (polys: Pt[][]): { outer: Pt[]; holes: Pt[][] }[] => call("laser_parts", { op: "fillGroups", polys: polys.map(l => l.map(xy)) });
export const ringFill = (polys: Pt[][], interval: number): { paths: { pts: Pt[]; closed: boolean }[]; rest: Pt[][] } =>
  call("laser_parts", { op: "ringFill", polys: polys.map(l => l.map(xy)), interval });

export type PocketStrategy = "linear" | "spiral" | "adaptive";
export interface PocketPath { pts: Pt[]; closed: boolean; helix?: { x: number; y: number; r: number } }
export const pocketPaths = (outer: Pt[], islands: Pt[][], r: number, step: number, strategy: PocketStrategy, dir = ""): { paths: PocketPath[]; tooBig: boolean } =>
  call("pocket_parts", { op: "paths", outer: outer.map(xy), islands: islands.map(l => l.map(xy)), r, step, strategy, dir });
export const pocketWallPaths = (outer: Pt[], islands: Pt[][], r: number, dir = ""): PocketPath[] =>
  call("pocket_parts", { op: "wall", outer: outer.map(xy), islands: islands.map(l => l.map(xy)), r, dir });

/** Platzhalter für Mess-Punkte und das Einsetzen (place_drift_points in millgcode.rs; die Laufzeit schätzt Rust aus dem G-Code) */
export const DRIFT_SLOT = "(#drift-slot#)";
export const placeDriftPoints = (gcode: string, everyMin: number, marker: string): string => call("mill_parts", { op: "drift", gcode, everyMin, marker });

/** V-carve und Inlay-Bahnen (vcarve_paths in vcarve.rs; früher src/vcarve.ts) */
export interface VOptions { angle: number; tipDia: number; toolDia: number; maxDepth: number; start: number; step: number; outside: boolean; outsideLimit?: number }
export interface VPath { pts: Pt[]; closed: boolean; z: number }
export const vcarvePaths = (loops: Pt[][], o: VOptions): { paths: VPath[]; flat: boolean } => call("vcarve_parts", { loops: loops.map(l => l.map(xy)), o });
/** Konturen spiegeln (an der senkrechten Achse durch x0) */
export const mirrorX = <T extends { x: number }>(pts: T[], x0: number): T[] => pts.map(p => ({ ...p, x: 2 * x0 - p.x })).reverse();

/** Startecke einer Kontur (corner_index in cutplan.rs): die schärfste Ecke, bei gleich scharfen die erste */
export const cornerIndex = (loop: Pt[]): number => call("cutplan_parts", { op: "cornerIndex", pts: loop.map(xy) });
/** ab diesem Unterschied gilt eine Ecke als schärfer (CORNER_TIE in cutplan.rs) */
export const CORNER_TIE: number = call("cutplan_parts", { op: "cornerTie" });

/** Fräsrichtung (wants_ccw / orient_loop in millgcode.rs; früher src/millDir.ts) */
type Side = "outside" | "inside";
export const wantsCcw = (side: Side, dir: string): boolean | null => {
  if (dir !== "climb" && dir !== "conventional") return null; // Rust antwortet hier mit null – rustNow kann das nicht von „keine Antwort“ unterscheiden
  return call<boolean>("mill_parts", { op: "wantsCcw", side, dir });
};
export const orientLoop = <T extends Pt>(loop: T[], side: Side, dir: string): T[] => {
  const order = call<number[]>("mill_parts", { op: "orientLoop", pts: loop.map(xy), side, dir });
  return order.every((k, i) => k === i) ? loop : order.map(k => loop[k]);
};
/** Befehl für einen Vollkreis (wie in millgcode.rs): Standard = fallback */
export const circleCmd = (side: Side, dir: string, fallback: "G2" | "G3" = "G2"): "G2" | "G3" => { const c = wantsCcw(side, dir); return c === null ? fallback : c ? "G3" : "G2"; };
/** Bogen rückwärts fahren? (wie in millgcode.rs) */
export const arcNeedsReverse = (clockwise: boolean, side: Side, dir: string): boolean => { const c = wantsCcw(side, dir); return c !== null && c === clockwise; };

/** Trochoidal fräsen (trochoid_plan / helix_z in millgcode.rs; früher src/trochoid.ts) */
export interface TroPlan { rho: number; loops: { c: Pt; start: Pt }[][]; full: boolean }
export const trochoidPlan = (poly: Pt[], side: Side, r: number, allow: number, o: { w: number; step: number; down: number }): TroPlan | null =>
  call<{ plan: TroPlan | null }>("mill_parts", { op: "trochoidPlan", poly: poly.map(xy), side, r, allow, o }).plan;
/** Höhen der Schraubenlinie; tan ≤ 0 = 3° */
export const helixZ = (zTop: number, z: number, rho: number, tan: number): number[] => call("mill_parts", { op: "helixZ", zTop, z, rho, tan });

/** Flöten (flute_frac / flute_passes in millgcode.rs; früher in src/fluting.ts) */
type FluteO = { in: number; out: number; start: number; end: number; linear: boolean };
export const fluteFrac = (s: number, l: number, o: FluteO): number => call("mill_parts", { op: "fluteFrac", s, l, o });
export const flutePasses = (path: Pt[], passes: number[], o: FluteO): { pts: { x: number; y: number; z: number }[]; top: number }[] =>
  call("mill_parts", { op: "flutePasses", path: path.map(xy), passes, o });

/** Gewinde fräsen (thread_path / resolve_thread in millgcode.rs; früher src/threadMill.ts) */
type ThreadP = { cx: number; cy: number; holeD: number; internal: boolean; D: number; pitch: number; toolPitch: number; toolD: number; length: number; left: boolean; passes?: number; springPass?: boolean; feed: number; plunge: number; safeZ: number };
export type ThreadParams = ThreadP;
export const threadPath = (p: ThreadP): { ok: true; lines: string[]; D: number; P: number; info: import("../src/threadMill.ts").ThreadInfo } | { ok: false; why: string } =>
  call("mill_parts", { op: "threadPath", p });
const THREAD_BLANK = { cx: 0, cy: 0, toolD: 0, length: 0, left: false, feed: 0, plunge: 0, safeZ: 0 };
export const resolveThread = (p: { D: number; holeD: number; pitch: number; toolPitch: number; internal: boolean }): { D: number; P: number } =>
  call("mill_parts", { op: "resolveThread", p: { ...THREAD_BLANK, ...p } });
export const threadDiameter = (p: { D: number; holeD: number; pitch: number; internal: boolean }): number => resolveThread({ ...p, toolPitch: 0 }).D;

/** Z je Durchgang beim Laser (z_depths in lasergcode.rs; früher src/zPerPass.ts) */
export const zDepths = (passes: number, step: number, thickness = 0): number[] => call("laser_parts", { op: "zDepths", passes, step, thickness });
/** Schritt bereinigt: 0…2 mm auf 0,01 mm */
export const cleanZStep = (v: unknown): number => zDepths(2, Number(v))[1];

/** Schnittwerte in die Grenzen von Maschine und Werkzeug (clamp_cut in cutdata.rs, über op "make"; früher clampCut in src/millProfiles.ts) */
export const clampCut = (v: { feedrate: number; rpm: number; stepZ: number; plungeFeed?: number }, tool: object, st: object) => {
  const r = call<{ feedrate: number; rpm: number; stepZ: number; plungeFeed: number; limited: boolean }>("cut_data_check", { job: JSON.parse(JSON.stringify({ op: "make", tool, v, label: "", src: "", st })) });
  return { feedrate: r.feedrate, rpm: r.rpm, stepZ: r.stepZ, plungeFeed: r.plungeFeed, limited: r.limited };
};

/** Magazin: nach einer Änderung neue Prüfung verlangen (forget_tests in magazine.rs; früher forgetTests in src/magazine.ts) */
export const forgetTests = <M>(prev: M, next: M): M => call("magazine_forget", { prev: JSON.parse(JSON.stringify(prev)), raw: JSON.parse(JSON.stringify(next)) });

/** Drehachse (rotarysim.rs radial_depth, rotarystock.rs face_at, rotarywrap.rs map_surface_y; früher in src/sim/rotarySim.ts, src/rotaryStock.ts, src/rotaryWrap.ts) */
export const radialDepth = (q: number, z: number, r: number): number => call("rotary_parts", { op: "radialDepth", q, z, r });
/** Fläche zu einer Stelle im Band (k) und Lage ihrer Mitte; das Rohteil braucht Flächen */
export const faceAt = (stock: object, u: number): { k: number; center: number } => call("rotary_parts", { op: "faceAt", stock, u });
export const mapSurfaceY = (y: number, o: object): number => call("rotary_parts", { op: "mapSurfaceY", y, o });
/** Laser-Prüfkarte: Strecke um den halben Versatz verschieben (shift_seg in lasergcode.rs; früher src/scanOffset.ts) */
export const shiftSeg = (seg: number[], mm: number): number[] => call("laser_parts", { op: "shiftSeg", seg, mm });

/** Kleine Rechnungen der Generatoren (boxgen.rs, slotparts.rs, foldbox.rs, joints.rs; früher in src/box.ts, divider.ts, shelf.ts, foldBox.ts, joints.ts) */
const gen = <T>(op: string, args: Record<string, unknown>): T => call("genhelp_parts", { op, ...JSON.parse(JSON.stringify(args)) });
export const cabinetDrawer = (o: object): { n: number; w: number; d: number; h: number } => gen("cabinetDrawer", { o });
export const hingeHoleD = (t: number, kerf: number): number => gen("hingeHoleD", { t, kerf });
export const resolveSizes = (text: string, count: number, space: number, t: number): { sizes: number[]; bad: boolean; given: number | null } => gen("resolveSizes", { text, count, space, t });
export const linePositions = (sizes: number[], t: number): number[] => gen("linePositions", { sizes, t });
export const innerSize = (o: object): { w: number; d: number; h: number } => gen("innerSize", { o });
export const shelfLevels = (o: object): number[] => gen("shelfLevels", { o });
export const foldInnerSizes = (o: object): { w: number; d: number; h: number } => gen("foldInnerSizes", { o });
type Ring = [number, number][];
export const addBones = (m: Ring[][], r: number, kind: string): { area: Ring[][]; n: number } => {
  const a = gen<{ area: Ring[][]; n: number } | { err: string }>("addBones", { m, r, kind });
  if ("err" in a) throw new Error(a.err);
  return a;
};

/** Deko (deco.rs; früher inradius/ridgeDepth in src/deco/ridge.ts und mouldLines in src/deco/moulding.ts) */
export const inradius = (loops: Pt[][]): number => gen("inradius", { loops });
export const ridgeDepth = (inr: number, o: object): { depth: number; flat: number; coneLimit: boolean } & Record<string, unknown> => gen("ridgeDepth", { inr, o });
/** Profilleiste: job wie mould_check in der App – mit dem Fräser (tool) statt einer Schneiden-Funktion */
export const mouldLines = (job: object): { lines: string[]; cut: number; air: number; lost: number } => call("mould_check", { job: JSON.parse(JSON.stringify(job)) });

/** Teilen in Stücke (splitpieces.rs; früher clipLine/inArea in src/seamSplit.ts) */
type XY2 = [number, number];
export const clipLine = (pts: XY2[], m: XY2[][][]): XY2[][] => gen("clipLine", { pts, m });
export const inArea = (m: XY2[][][], x: number, y: number): boolean => gen("inArea", { m, x, y });
/** Plasma-Punkte nacheinander zum jeweils nächsten (plasmagcode.rs; früher nearestOrder in src/plasmaSpot.ts) */
export const nearestOrder = (points: Pt[], from: Pt): Pt[] => gen("nearestOrder", { points: points.map(xy), from: xy(from) });
/** Ähnlichkeits-Abbildung von from auf to (reimport.rs; früher fitSimilar in src/reimportMatch.ts); null = keine */
export const fitSimilar = (from: Pt[], to: Pt[], tol: number): [number, number, number, number, number, number] | null =>
  gen<{ m: [number, number, number, number, number, number] | null }>("fitSimilar", { from: from.map(xy), to: to.map(xy), tol }).m;
/** Prüfkarte: Schnittbreite aus dem passenden Schlitz (testcard.rs; früher kerfFromFit in src/testCard.ts) */
export const kerfFromFit = (tab: number, slotWidth: number): number => gen("kerfFromFit", { tab, slotWidth });

/** Anfahren/Wegfahren beim Fräsen (milllead.rs; früher planLead/leadAtPoint in src/millLead.ts). free = welche Bahnen frei
 *  sind: "all", "none" oder { minY } (alle Punkte mindestens so hoch) – statt der Prüf-Funktion des Fensters */
type LeadFree = "all" | "none" | { minY: number };
type LeadMv = { from: Pt; to: Pt; pts: Pt[]; arc?: { cmd: "G2" | "G3"; i: number; j: number } };
type LeadPl = { start: Pt; in: LeadMv | null; out: LeadMv | null };
type LeadO = { in: boolean; out: boolean; type: "arc" | "line"; len: number };
export const planLead = (loop: Pt[], side: Side, o: LeadO, free: LeadFree): (LeadPl & { loop: Pt[] }) | null =>
  call<{ plan: (LeadPl & { loop: Pt[] }) | null }>("milllead_parts", { op: "planLead", loop: loop.map(xy), side, o, free }).plan;
export const leadAtPoint = (p: Pt, tIn: Pt, tOut: Pt, loop: Pt[], ccw: boolean, side: Side, o: LeadO, free: LeadFree): LeadPl | null =>
  call<{ plan: LeadPl | null }>("milllead_parts", { op: "leadAtPoint", p: xy(p), tIn: xy(tIn), tOut: xy(tOut), loop: loop.map(xy), ccw, side, o, free }).plan;
/** Foto-V-Carve: Tiefe für eine Nutbreite (photovcarve.rs; früher depthForWidth in src/photoVcarve.ts) */
export const depthForWidth = (w: number, o: object): number => gen("depthForWidth", { w, o });
/** Nutbreite bei einer Tiefe, Höhe des Kegels (photovcarve.rs; früher in src/photoVcarve.ts) */
export const widthAtDepth = (d: number, o: object): number => gen("widthAtDepth", { d, o });
export const coneDepth = (o: object): number => gen("coneDepth", { o });
/** Steifigkeit der Maschine → Faktor auf Zustellung (ap) und Zahnvorschub (fz) (cutdata.rs; früher rigidK in src/routerDial.ts) */
export const rigidK = (r: unknown): { ap: number; fz: number } => gen("rigidK", { r });
/** Striche auf dem Lineal (generators.rs; früher rulerTicks in src/scales.ts) */
export const rulerTicks = (unit: "mm" | "inch", length: number): { pos: number; level: number; label: string | null }[] => gen("rulerTicks", { unit, length });
/** Schattenbox: zu nahe kleine Ausschnitte füllen (shadowbox.rs; früher fillCloseHoles in src/shadowBox.ts) */
export const fillCloseHoles = (layer: XY2[][][]): XY2[][][] => gen("fillCloseHoles", { layer });
/** Geburtsbrief: Raster im Buchstaben (birthletter.rs; früher makeGrid/boxFits/widestBand/placeBox in src/birthLetter.ts).
 *  Das „Raster“ ist hier nur Fläche + Zellgröße – Rust baut es bei jeder Frage neu */
type BBox = { x: number; y: number; w: number; h: number };
export type BirthGrid = { m: XY2[][][]; cell: number };
export const makeGrid = (m: XY2[][][], cell: number): BirthGrid => ({ m, cell });
export const boxFits = (g: BirthGrid, b: BBox, margin = 0): boolean => call("birth_grid_parts", { op: "boxFits", ...g, b, margin });
export const widestBand = (g: BirthGrid, ratio: number, hMax: number, margin: number, preferY: number): BBox | null =>
  call<{ b: BBox | null }>("birth_grid_parts", { op: "widestBand", ...g, ratio, hMax, margin, preferY }).b;
export const placeBox = (g: BirthGrid, occupied: BBox[], w: number, h: number, margin: number, gap: number): BBox | null =>
  call<{ b: BBox | null }>("birth_grid_parts", { op: "placeBox", ...g, occupied, w, h, margin, gap }).b;

/** Laser-Testkarte (testcard.rs; früher buildCard und Helfer in src/testCard.ts). tr wie im Dialog: Schlüssel → Text,
 *  hier für alle Testkarten-Schlüssel der deutschen Sprachdatei gefragt */
const TCARD_KEYS = Object.keys(JSON.parse(readFileSync(new URL("../src/i18n/lang/de.json", import.meta.url), "utf8"))).filter(k => k.startsWith("tcard."));
type Card = import("../src/testCard.ts").CardResult;
export const buildCard = (o: object, tr: (k: string) => string): Card =>
  call("test_card", { o: JSON.parse(JSON.stringify(o)), tr: Object.fromEntries(TCARD_KEYS.map(k => [k, tr(k)])) });
export const wrapText = (s: string, w: number, h: number): string[] => gen("cardWrap", { s, w, h });
export const kerfSlots = (kerfMax: number, n = 7): { k: number; width: number }[] => gen("cardKerfSlots", { kerfMax, n });
export const focusAllowed = (o: object): boolean => gen<{ ok: boolean }>("cardFocus", { o }).ok;
export const scanSpeeds = (o: object): number[] => gen<{ speeds: number[] }>("cardFocus", { o }).speeds;
export const packPanels = (sizes: { id: string; w: number; h: number }[], w: number, h: number, gap = 4): { placed: { id: string; x: number; y: number; w: number; h: number }[]; left: string[] } =>
  gen("cardPack", { sizes: sizes.map(z => [z.id, z.w, z.h]), w, h, gap });

/** Verknüpfte Kopien (linkedcopies.rs; früher syncLinks/refreshLinks/relinkRun/cleanLinks … in src/linkedCopies.ts).
 *  Wie früher ändern sie die Listen an Ort und Stelle (dieselben Objekte, wo Rust dieselben Formen liefert) */
const inPlace = (list: any[], got: any[]) => {
  if (got.length === list.length && got.every((g, i) => (g && typeof g === "object") === (list[i] && typeof list[i] === "object") && (!g || typeof g !== "object" || g.id === list[i].id))) {
    got.forEach((g, i) => { if (!g || typeof g !== "object") { list[i] = g; return; } for (const k of Object.keys(list[i])) if (!(k in g)) delete list[i][k]; Object.assign(list[i], g); });
  } else list.splice(0, list.length, ...got);
};
const jcopy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));
type LinkRes = { changed: boolean; blocked: number; orphaned: number };
export const syncLinks = (shapes: any[], before: any[], others: any[][]): LinkRes => {
  const r = call<{ shapes: any[]; res: LinkRes }>("link_check", { job: { kind: "sync", shapes: jcopy(shapes), before: jcopy(before), others: jcopy(others) } });
  inPlace(shapes, r.shapes);
  return r.res;
};
/** „Index“ über alle Listen: Rust baut ihn selbst, hier nur die Listen */
export const shapeIndex = (lists: any[][]) => ({ lists });
export const refreshLinks = (list: any[], index: { lists: any[][] }): boolean => {
  const same = index.lists.indexOf(list);
  const r = call<{ list: any[]; changed: boolean }>("link_check", { job: { kind: "refresh", same, lists: jcopy(index.lists), ...(same < 0 ? { list: jcopy(list) } : {}) } });
  inPlace(list, r.list);
  return r.changed;
};
export const relinkRun = (lists: any[][], oldParts: any[], made: any[], newId: () => string): void => {
  const n = lists.reduce((s, l) => s + l.length, 0) + made.length, ids = Array.from({ length: 2 * n + 16 }, newId);
  const r = call<any[][]>("link_check", { job: { kind: "relink", lists: jcopy(lists), oldParts: jcopy(oldParts), made: jcopy(made), ids } });
  r.forEach((l, i) => inPlace(lists[i], l));
};
export const cleanLinks = (list: any[]): void => inPlace(list, call<any[]>("link_check", { job: { kind: "clean", list: jcopy(list) } }));
type StampInfo = { stamp: string; key: string; cp: Pt[] };
const stampOf = (s: any): StampInfo => call<StampInfo[]>("link_check", { job: { kind: "stamp", shapes: [jcopy(s)] } })[0];
export const sourceStamp = (s: any): string => stampOf(s).stamp;
export const settingsKey = (s: any): string => stampOf(s).key;
type M6 = [number, number, number, number, number, number];
export const fitRigid = (from: Pt[], to: Pt[], tol = 0.002): M6 | null => gen<{ m: M6 | null }>("linkFitRigid", { from: from.map(xy), to: to.map(xy), tol }).m;
export const placementOf = (src: any, copy: any): M6 | null => gen<{ m: M6 | null }>("linkPlacement", { src, copy }).m;
export const cleanMat = (v: unknown): M6 | null => gen<{ m: M6 | null }>("linkCleanMat", { v }).m;
export const materialize = (src: any, copy: any, m: M6): any => { const r = gen<any>("linkMaterialize", { src, copy, m }); inPlace([copy], [r]); return copy; };

/** Richtung und Startpunkt von Hand (cutplan.rs; früher applyCut… in src/cutSetting.ts) */
const cutPlan = <T>(op: string, args: Record<string, unknown>): T => call("cutplan_parts", { op, ...JSON.parse(JSON.stringify(args)) });
export const orientClosed = (loop: Pt[], dir: "cw" | "ccw"): Pt[] => cutPlan("orientClosed", { pts: loop.map(xy), dir });
export const rotateLoopTo = (loop: Pt[], target: Pt): Pt[] => cutPlan("rotateLoopTo", { pts: loop.map(xy), target: xy(target) });
/** what counts for the planning of one shape (start, direction, tabs) */
function shapeCutData(shape: any) {
  const start = cutStartOf(shape);
  const first = start !== null ? shapeToPaths(shape)[0] : undefined;
  const manual = shape?.tabMode === "manual";
  return {
    dir: cutDirOf(shape), start,
    path: first ? { pts: first.pts.map(p => ({ x: p.x, y: p.y })), closed: !!first.closed } : null,
    px: MM_TO_PIXEL,
    tab: {
      len: Number(shape?.tabLen) || 0, mode: String(shape?.tabMode ?? ""), n: Number(shape?.tabN) || 0,
      list: Array.isArray(shape?.tabPts), pts: manual && Array.isArray(shape.tabPts) ? shape.tabPts.map((f: unknown) => Number(f)) : [],
      outline: manual ? (tabOutline(shape)?.map(p => ({ x: p.x, y: p.y })) ?? null) : null,
    },
  };
}
const applyOne = (pts: Pt[], closed: boolean, shape: any): Pt[] => cutPlan<Pt[][]>("applyCuts", { paths: [{ pts: pts.map(xy), closed, cut: shapeCutData(shape) }] })[0];
export const applyCutClosed = (loop: Pt[], shape: any): Pt[] => applyOne(loop, true, shape);
export const applyCutOpen = (pts: Pt[], shape: any): Pt[] => applyOne(pts, false, shape);
export const applyCut = (pts: Pt[], closed: boolean, shape: any): Pt[] => applyOne(pts, closed, shape);

/** Maschinengrenzen (softlimits.rs; früher scanJobExtents/checkLimits in src/softLimits.ts). Leere Achsen: ±unendlich */
const inf = (l: (number | null)[] | undefined, v: number) => (l ?? []).map(x => (x === null ? v : x));
export const scanJobExtents = (lines: string[], start: object = {}): any => {
  const e = gen<any>("scanJobExtents", { lines, start });
  return { ...e, min: inf(e.min, Infinity), max: inf(e.max, -Infinity), machMin: inf(e.machMin, Infinity), machMax: inf(e.machMax, -Infinity) };
};
export const checkLimits = (ext: object, env: object): any => gen("checkLimits", { ext, env });

/** Werkzeugmagazin: Fahrschritte (magazine.rs, magazine_check; früher getSteps/putSteps/lookSteps in src/magazine.ts) */
const MAG_ENV = { grbl: true, firmware: "grblHAL", homed: true, inches: false, sensor: true };
const magSteps = (what: string) => (m: any, slot: any): any[] => call<{ steps: any[] }>("magazine_check", JSON.parse(JSON.stringify({ m, slot, what, env: MAG_ENV }))).steps;
export const getSteps = magSteps("get");
export const putSteps = magSteps("put");
export const lookSteps = magSteps("look");
/** Werkzeugnummern der M6-Zeilen eines Programms (magazine.rs, magazine_start; früher toolNumbersIn in src/magazine.ts) */
export const toolNumbersIn = (lines: string[]): number[] =>
  call<{ nums: number[] }>("magazine_start", { m: call("magazine_clean", { raw: null }), text: lines.join("\n"), first: "", ids: [] }).nums;
/** Magazin-Regeln (magazine.rs, magazine_rules; früher rackProblem/rackBlocked in src/magazine.ts) */
const rules = (m: any, env: object) => call<{ problem: { why: string; n: number }; blocked: { why: string; n: number } }>("magazine_rules", JSON.parse(JSON.stringify({ m, env })));
export const rackProblem = (m: any) => rules(m, MAG_ENV).problem;
export const rackBlocked = (m: any, env: object) => rules(m, env).blocked;
/** Kleine Regeln und getippte Längen (rules.rs / units.rs; früher countPierces, haltLines, unitsOfSameSize, parseMeta, parseLen, fieldToMm) */
const rule1 = (c: unknown[]) => call<unknown[]>("rules_check", { calls: [c] })[0];
const units1 = (c: unknown[]) => call<unknown[]>("units_check", { calls: [c] })[0];
export const parseLen = (t: string, u: "mm" | "in" = "mm"): number => { const r = units1(["parseLen", t, u]); return typeof r === "number" ? r : NaN; };
export const fieldToMm = (t: string, u: "mm" | "in" = "mm"): string => units1(["fieldToMm", t, u]) as string;
export const haltLines = (lines: string[]): number[] => rule1(["haltLines", lines]) as number[];
export const countPierces = (lines: string[], ...range: number[]): number => rule1(["countPierces", lines, ...range]) as number;
export const unitsOfSameSize = (all: { key: string; w: number; h: number }[], refs: Set<string>, tol: number): Set<string> =>
  new Set(rule1(["unitsOfSameSize", all, [...refs], tol]) as string[]);
export const sameSize = (a: { w: number; h: number }, b: { w: number; h: number }, tol: number): boolean => rule1(["sameSize", a, b, tol]) as boolean;
export const parseMeta = (text: string | null): any => rule1(["syncMeta", text]);
/** Feste Spannplätze (places.rs, places_check; früher cleanPlace … zeroBlocked in src/places.ts) */
const placesJob = (job: object): any => call<any>("places_check", { job: JSON.parse(JSON.stringify(job)) });
type PXY = { x: number; y: number };
type PRect = { x: number; y: number; w: number; h: number };
const anyPlace = (o: object) => ({ x: 0, y: 0, corner: "bl", kind: "stop", clamp: "y", jawW: 1, jawD: 1, jawOff: 0, ...o });
const NO_STOCK = { x: 0, y: 0, w: 0, h: 0 };
const FREE = { connected: true, grbl: true, rotary: false, back: false, locked: false, homed: true, inches: false };
export const cleanPlaces = (raw: unknown): any[] => placesJob({ op: "clean", raw: raw ?? null });
export const cleanPlace = (raw: unknown): any => cleanPlaces([raw])[0] ?? null;
export const cornerPoint = (s: PRect, c: string): PXY => placesJob({ op: "view", place: anyPlace({ corner: c }), stock: s }).corner;
export const zeroFor = (p: object, s: PRect): PXY => placesJob({ op: "view", place: p, stock: s }).zero;
export const jaws = (p: object, s: PRect): { fixed: PRect; moving: PRect } | null => placesJob({ op: "view", place: p, stock: s }).jaws;
export const placeFromZero = (zero: PXY, s: PRect, c: string): PXY => placesJob({ op: "fromZero", zero, stock: s, corner: c });
// mit leerem Rohteil und Ecke unten links liegt der Nullpunkt genau auf der Stelle des Platzes
const calcAt = (zero: PXY, current: PXY, mpos: PXY) => placesJob({ op: "calc", place: anyPlace(zero), stock: NO_STOCK, current, mpos, block: FREE });
export const zeroCommandFor = (mpos: PXY, zero: PXY): string => calcAt(zero, { x: 0, y: 0 }, mpos).command;
export const zeroOffset = (current: PXY, want: PXY): { ok: boolean; dx: number; dy: number } => calcAt(want, current, { x: 0, y: 0 }).offset;
export const zeroBlocked = (b: typeof FREE): string => placesJob({ op: "blocked", block: b });
/** Zwiebelhaut-Regeln (onionskin.rs, skin_check; früher skinSettings … skinFeed in src/onionSkin.ts) */
const skin1 = (c: unknown[]) => call<unknown[]>("skin_check", { calls: [JSON.parse(JSON.stringify(c))] })[0] as any;
export const skinSettings = (shape: any): { h: number; cut: boolean; feed: number } | null => skin1(["settings", shape ?? null]);
export const skinFits = (shape: any): boolean => skin1(["fits", shape ?? null]);
export const skinRole = (shape: any): "skin" | "plain" | "ignored" => skin1(["role", shape ?? null]);
export const skinFeed = (s: { h: number; cut: boolean; feed: number }, normalFeed: number): number => skin1(["feed", s, normalFeed]);
export const depthPasses = (target: number, stepZ: number, from = 0): number[] => skin1(["passes", target, stepZ, from]);
/** Platine → Formen (pcbjob.rs, pcb_job_check; früher outlineLoops, placer, slotOutline in src/pcb/pcbJob.ts) */
const pcb1 = (c: unknown[]) => call<unknown[]>("pcb_job_check", { calls: [JSON.parse(JSON.stringify(c))] })[0] as any;
export const outlineLoops = (lines: [number, number][][], tol = 0.05): { loops: PXY[][]; open: number } => pcb1(["loops", lines, tol]);
export const slotOutline = (pts: [number, number][], d: number): PXY[] | null => pcb1(["slotOutline", pts, d]);
/** Datei-Koordinaten → Bett, wie es die Formen bekommen (eine Isolationslinie aus einem Punkt) */
export const placer = (box: { x0: number; y0: number; x1: number; y1: number }, at: PXY, mirror: boolean) => (p: PXY): PXY =>
  pcb1(["build", { box, holes: [], slots: [], loops: [] }, { at, mirror, iso: { lines: [{ pts: [p], closed: false, pass: 0 }], toolId: "", depth: 0 }, drill: null, outline: null }]).descs[0].pts[0];
/** Haut-Hinweise im fertigen Programm (onionskin.rs „gcode“; früher skinNotePatterns/skinFromGcode in src/onionSkin.ts) */
export const skinNotePatterns = (notes: string[], cuts: string[]) => ({ notes, cuts });
export const skinFromGcode = (lines: string[], p: { notes: string[]; cuts: string[] }) => skin1(["gcode", lines, p.notes, p.cuts]);
/** Beschichtung aus einem Text (fusiontools.rs; früher coatingFromText in src/toolCoating.ts); keine = undefined */
export const coatingFromText = (s: string): string | undefined => rustNow<string>("genhelp_parts", { op: "coatingFromText", s }) ?? undefined;
/** Profilleiste und Grat (deco.rs; früher profileZ, cutterZ, lanes, leftover, offsetOpen, ridgeHeight, nesting in src/deco/) –
 *  o = Einstellungen wie MouldOpts, dazu toolSpec (der Fräser für Rust; die Form-Funktion shape bleibt hier) */
const look = (o: any) => { const { shape: _s, toolSpec, ...opts } = o; return { opts, tool: toolSpec }; };
export const profileZ = (kind: string, u: number, w: number, h: number): number => gen("profileZ", { kind, u, w, h });
export const ridgeHeight = (d: number, depth: number, o: { angle: number; tipDia: number }): number => gen("ridgeHeight", { d, depth, angle: o.angle, tipDia: o.tipDia });
export const lanes = (o: any): { u: number; z: number; from: number; finish: boolean }[] => gen("mouldLanes", { look: look(o) });
export const cutterZ = (u: number, o: any): number => gen("cutterZ", { u, look: look(o) });
export const leftover = (o: any) => (u: number): number => call<{ left: number[] }>("deco_preview", { kind: "mould", look: JSON.parse(JSON.stringify(look(o))), u0: u, u1: u, n: 1 }).left[0];
export const offsetOpen = (pts: { x: number; y: number }[], d: number): { x: number; y: number }[][] => gen("decoOffsetOpen", { pts, d });
export const decoNesting = (loops: { x: number; y: number }[][]): number[] => gen("decoNesting", { loops });
/** Plasma: schneiden, ankörnen oder auslassen (plasmaspot.rs; früher resolveOp/boxOf in src/plasmaSpot.ts) */
export const plasmaShapeOp = (shape: any, paths: { pts: { x: number; y: number }[]; closed: boolean }[], spotMax: number): { op: string; at?: { x: number; y: number } } =>
  call<unknown[]>("plasma_spot_check", { calls: [JSON.parse(JSON.stringify(["shapeOp", shape ?? null, paths, spotMax]))] })[0] as any;
export const resolveOp = (shape: any, paths: { pts: { x: number; y: number }[]; closed: boolean }[], spotMax: number): string => plasmaShapeOp(shape, paths, spotMax).op;

/** Drehbank (lathe.rs, lathesim.rs; früher makeGrid/toolEdge/dilate/sweep in src/lathe/turn.ts, LatheReplay/partMeshes in
 * src/lathe/latheSim.ts, entfernt 2.12.2026). Werkzeuge wie im Fenster vorbereitet (latheToolForRust) */
import { latheToolForRust } from "../src/lathe/latheRust.ts";
import type { LatheTool } from "../src/lathe/turn.ts";
import { latheSimJob } from "../src/lathe/latheSimRust.ts";
import type { TurnMove, TurnStock } from "../src/lathe/latheSim.ts";
export type LatheGrid = { z0: number; h: number; n: number };
const lp = <T>(op: string, args: Record<string, unknown>): T => call("lathe_parts", { op, ...args });
const nums = (v: (number | null)[]) => Float64Array.from(v, x => x ?? NaN);
export const latheGrid = (zMin: number, zMax: number, h: number): LatheGrid => lp("grid", { zMin, zMax, h });
/** Werkzeug-Unterkante über dem tiefsten Punkt an den Stellen dz (1e9 = nie) */
export const latheEdge = (t: LatheTool, dz: number[]): number[] => lp("edge", { tool: latheToolForRust(t), dz });
/** Umriss der gezeichneten Schneide (src-ui/lathemesh.rs, früher insertOutline in latheSim.ts) */
export const latheOutline = (t: LatheTool): [number, number][] => call("lathe_outline", { tool: { type: t.type, hand: t.hand, nose: t.nose, kappa: t.kappa, eps: t.eps, width: t.width, dia: t.dia } });
/** Maschine (Drehachse entlang Y) → intern (entlang X): remap_axes in rotarywrap.rs */
export const axesToInternal = (src: string[]): string[] => call("rotary_parts", { op: "axes", lines: src, toMachine: false });
export const latheRefDz = (t: LatheTool): number => lp("refDz", { tool: latheToolForRust(t) });
export const latheDilate = (p: ArrayLike<number>, grid: LatheGrid, t: LatheTool): Float64Array => nums(lp("dilate", { p: Array.from(p), grid, tool: latheToolForRust(t) }));
/** Restmaterial nach einer geraden Fahrt des tiefsten Punkts (ändert S) */
export function latheSweep(S: Float64Array, grid: LatheGrid, t: LatheTool, z1: number, r1: number, z2: number, r2: number) {
  S.set(nums(lp("sweep", { s: Array.from(S), grid, tool: latheToolForRust(t), z1, r1, z2, r2 })));
}
export type LatheMeshes = { raw: { data: number[]; index: number[] }; done: { data: number[]; index: number[] }; face: { data: number[]; index: number[] } };
/** Simulation: Stand nach jedem Ziel [Bewegung, Anteil] der Reihe nach, auf Wunsch mit den Netzen [ganz, aufgeschnitten] */
export function latheReplay(moves: TurnMove[], stock: TurnStock, targets: [number, number][], mesh = false, seg = 72) {
  const r = lp<{ grid: LatheGrid; warnings: number[]; states: { S: (number | null)[]; bore: (number | null)[]; mesh?: LatheMeshes[] }[] }>("replay", { job: latheSimJob(moves, stock, 1, targets), mesh, seg });
  return { g: r.grid, warnings: r.warnings, states: r.states.map(s => ({ S: nums(s.S), bore: nums(s.bore), mesh: s.mesh })) };
}
/** Zusammenfassung mit Prüfsummen (lathesim::run) */
export const latheSimRun = (job: unknown): unknown => lp("run", { job });

// ---- Generator noch einmal bearbeiten (genrun.rs, gen_run_check) – die Namen der früheren TypeScript-Fassung (genRun.ts) ----
/** Rusts Fassung an Ort und Stelle übernehmen (dieselben Objekte, wie im Fenster: takeOver.ts) */
function takeInPlace(list: any[], got: any[]) {
  if (!Array.isArray(got) || got.length !== list.length) throw new Error("gen_run_check: wrong answer");
  list.forEach((s, i) => { for (const k of Object.keys(s)) if (!(k in got[i])) delete s[k]; Object.assign(s, got[i]); });
}
let genRunNo = 0;
/** Lauf kennzeichnen; die Kennung ist fest („RUN-n“) statt zufällig */
export function tagRun(made: any[], type: string, settings: any, roles?: string[]): string | null {
  const id = "RUN-" + ++genRunNo;
  const r = call<any>("gen_run_check", { job: { op: "tag", made: jcopy(made), type, settings: jcopy(settings), id, ...(roles ? { roles } : {}) } });
  if (r.error) throw new Error("gen_run_check tag: error");
  takeInPlace(made, r.made);
  return r.id;
}
export const checkRun = (parts: any[]): any => {
  const r = call<any>("gen_run_check", { job: { op: "check", parts: jcopy(parts) } });
  if (r && r.error) throw new Error("gen_run_check check: error");
  return r;
};
export function carrySettings(old: any[], made: any[]) {
  takeInPlace(made, call<any[]>("gen_run_check", { job: { op: "carry", old: jcopy(old), made: jcopy(made) } }));
}
/** Lauf ersetzen: neue Liste aus denselben Objekten (die neuen gedreht/verschoben an Ort und Stelle) */
export function replaceRun(all: any[], oldIds: Set<string>, made: any[], angle = 0): any[] {
  const r = call<any>("gen_run_check", { job: { op: "replace", all: jcopy(all), oldIds: [...oldIds], made: jcopy(made), angle } });
  takeInPlace(made, r.made);
  const byId = new Map<unknown, any>(all.map(s => [s.id, s]));
  for (const m of made) byId.set(m.id, m);
  return r.list.map((x: any) => byId.get(x.id));
}

// ---- Fahren mit Gamepad, gedrückt halten, Pfeil-Knöpfe (jogrules.rs, jog_rules_check) – roh, ohne die Prüfungen der App ----
/** NaN wird null, ±Unendlich eine sehr große Zahl – wie in src/jogRulesRust.ts */
const jogJson = (_k: string, v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? (Number.isNaN(v) ? null : v > 0 ? 1e300 : -1e300) : v);
/** Eine Regel von Rust, mit den Namen der früheren TypeScript-Fassung (gamepadLogic.ts, holdJogLogic.ts) */
export const jogRust = (name: string) => (...args: unknown[]): any => {
  const r = rustNow<unknown[]>("jog_rules_check", { calls: [[name, ...args]] }, jogJson);
  if (!Array.isArray(r) || r.length !== 1) throw new Error("jog_rules_check " + name + ": no answer");
  return r[0];
};

// ---- Kamera-Offset und Fadenkreuz (cameraoffset.rs, camera_offset_check) – roh, ohne die Prüfungen der App ----
/** Eine Rechnung von Rust, mit den Namen der früheren TypeScript-Fassung (camera/cameraOffset.ts) */
export const camRust = (name: string) => (...args: unknown[]): any => {
  const r = rustNow<unknown[]>("camera_offset_check", { calls: [[name, ...args]] }, jogJson);
  if (!Array.isArray(r) || r.length !== 1) throw new Error("camera_offset_check " + name + ": no answer");
  return r[0];
};

/** Stufe am Wählrad der Oberfräse (inputs.rs; früher dialTable/dialFor in src/routerDial.ts): null ohne brauchbare Tabelle */
export const dialRust = (model: string, own: string, rpm: number): { pos: number; rpm: number; out: string } | null =>
  rustNow("inputs_check", { job: { op: "dial", model, own, rpm } });

// ---- Zweiseitig fräsen (twosided.rs, two_sided_parts; früher src/twoSided.ts) ----
/** was der Test nicht angibt, ändert die Antwort nicht */
const twoFull = (s: Partial<TwoSidedSetup>) => ({ on: false, flip: "lr", stock: { x: 0, y: 0, w: 0, h: 0 }, thickness: 0, zRef: "spoil", pinsOn: true, pinDia: 0, pinDepth: 0, pins: [], pinsAuto: true, ...s, pinToolId: undefined });
export const pinMargin = (dia: number): number => call("two_sided_parts", { op: "pinMargin", dia });
export const pinIssues = (s: TwoSidedSetup, obstacles: PinObstacle[], bed: { w: number; h: number } | null): PinIssue[] => call("two_sided_parts", { op: "pinIssues", setup: twoFull(s), obstacles, bed });
export const pinCut = (pinDia: number, toolDia: number, toolDrill: boolean): PinCut => call("two_sided_parts", { op: "pinCut", pinDia, toolDia, toolDrill });
export const depthIssues = (list: Removal[], t: number): DepthIssue[] => call("two_sided_parts", { op: "depthIssues", list, t });
export const otherSideDepth = (shape: Removal, others: Removal[]): number => call("two_sided_parts", { op: "otherSideDepth", shape, others });
export const throughDepth = (t: number, other: number, extra = 0.2): number => call("two_sided_parts", { op: "throughDepth", t, other, extra });

// ---- Abbildungen der verknüpften Kopien (linkedcopies.rs, mat_parts; früher src/linkedCopies.ts) ----
export const IDENT: Mat = [1, 0, 0, 1, 0, 0];
export const compose = (p: Mat, q: Mat): Mat => call("mat_parts", { op: "compose", p, q });
export const invert = (m: Mat): Mat => call("mat_parts", { op: "invert", m });
export const applyPt = (m: Mat, p: Pt): Pt => call("mat_parts", { op: "point", m, p: xy(p) });
/** verschiebt/dreht/spiegelt s an Ort und Stelle */
export const applyRigid = (s: any, m: Mat): void => { Object.assign(s, call<any>("mat_parts", { op: "rigid", s, m })); };
export const controlPoints = (s: any): Pt[] => call("mat_parts", { op: "control", s });

/** Name eines Stücks (seamsplit.rs; früher src/seamSplit.ts) */
export const pieceName = (col: number, row: number): string => call("seam_parts", { op: "name", col, row });

// ---- Generator-Läufe (genrun.rs, gen_run_check; früher src/editor/genRun.ts) ----
export const sanitizeSettings = (v: any): Record<string, any> | null => rustNow("gen_run_check", { job: { op: "sanitize", v: v ?? null } });
export const roleOf = (shape: any): string => call("gen_run_check", { job: { op: "role", shape } });

/** Flächenmuster: Fläche aus Konturen (gerade/ungerade), um inset verkleinert (joints.rs offset_area; früher regionOf in src/deco/texture.ts) */
export const textureRegion = (loops: Pt[][], inset: number): number[][][][] =>
  gen("offsetArea", { m: loops.map(l => [[...l, l[0]].map(p => [p.x, p.y])]), d: -inset });

/** STL: Modell (Dreiecke, Größe, verschweißte Ecken), automatische Höhe der Ansicht, der Schnitt – für den Vergleich mit den festen Fällen */
export function stlCheck(mesh: StlMesh, view: StlView, height: number) {
  const welded = weldMesh(mesh), vc = viewCoords(welded, view);
  return { triangles: mesh.triangleCount, min: mesh.min, max: mesh.max, vertices: welded.vertexCount, best: findBestHeight(welded, vc), slice: sliceMesh(welded, vc, height) };
}
/** Kurzfassung einer Dreiecksliste: Anzahl, Größe, Prüfsumme (FNV-1a über die f32-Bits, wie summary in meshimport.rs) */
export function meshSummary(mesh: StlMesh) {
  const p = mesh.positions, bits = new Uint32Array(p.buffer, p.byteOffset, p.length);
  let h = 2166136261;
  for (const b of bits) h = Math.imul(h ^ b, 16777619) >>> 0;
  return { triangles: mesh.triangleCount, min: mesh.min, max: mesh.max, hash: h };
}
/** Höhe der Schneide über der Spitze im Abstand r von der Mitte, Infinity = außerhalb (carvesim.rs; früher profile in src/view3d/carveSim.ts) */
export const profile = (tool: ToolGeom | null) => (r: number): number => call<(number | null)[]>("tool_height", { tool, r: [r] })[0] ?? Infinity;

// ---- Einrichteblatt: Seite und Bilder (sheetpage.rs; früher src/setupSheet.ts und src/splitSheet.ts) ----
const sheet = <T>(job: Record<string, unknown>): T => call("setup_sheet_check", { job: JSON.parse(JSON.stringify(job)) });
export const jobSvg = (
  m: { n: number; x0: ArrayLike<number>; y0: ArrayLike<number>; x1: ArrayLike<number>; y1: ArrayLike<number>; cut: (i: number) => boolean },
  zones: { pts: Pt[] }[] = [], maxSegs = 6000, marks?: unknown
): string => {
  const segs: number[][] = [];
  for (let i = 0; i < m.n; i++) if (m.cut(i)) segs.push([m.x0[i], m.y0[i], m.x1[i], m.y1[i]]);
  return sheet({ op: "picture", segs, zones, maxSegs, marks });
};
/** Texte sheet.*: alle Schlüssel als sie selbst (Rust setzt fehlende Texte als Schlüssel ein) */
export const sheetHtml = (data: unknown): string => sheet({ op: "page", data, texts: {} });
export const sheetDocument = (body: string, title: string): string => sheet({ op: "document", body, title });
export const assemblySvg = (pieces: { name: string; region: unknown }[], current: string | null = null): string =>
  sheet({ op: "assembly", pieces: pieces.map(p => ({ name: p.name, region: p.region })), current });

// ---- 9.12.2026: the last functions of src/ that only the tests still called (the app asks Rust itself) ----

const jsonOf = <T>(v: T): T => JSON.parse(JSON.stringify(v));

/** arcs out of points (arcfit.rs; src/arcFit.ts keeps the G-code part) */
export const fitPathArcs = (pts: Pt[], closed: boolean, tol: number): { pts: Pt[]; bulges: number[] } => call("arcfit_parts", { op: "path", pts: pts.map(xy), closed, tol });
export const fitCircle = (pts: Pt[], tol: number): { cx: number; cy: number; r: number } | null => call<any>("arcfit_parts", { op: "circle", pts: pts.map(xy), tol }).c;

/** small drawings on the birth letter (birthletter.rs) */
export const ICON_KINDS: IconKind[] = ["clock", "ruler", "scale", "feet"];
export const iconLines = (kind: string): BirthLine[] => call("birth_lines", { op: "icon", kind });
export const dividerLines = (w: number, h: number): BirthLine[] => call("birth_lines", { op: "divider", w, h });
export const fitLines = (lines: BirthLine[], b: object): BirthLine[] => call("birth_lines", jsonOf({ op: "fit", lines, b }));

/** finished size of a box and the dice tower (boxgen.rs) */
const boxSize = (o: object) => gen<{ W: number; D: number; H: number; diceMin: number; diceDeg: number }>("boxSize", { o });
export const outerSize = (o: object): { W: number; D: number; H: number } => { const { W, D, H } = boxSize(o); return { W, D, H }; };
export const diceMinHeight = (o: object): number => boxSize(o).diceMin;
export const diceAngle = (o: object): number => boxSize(o).diceDeg;

export const suggestSize = (o: object): number | null => call<{ size: number | null }>("candy_suggest", { o }).size;
/** cutting load of a tool (cutload in calcops.rs) */
export const cutLoad = (tl: LoadTool, material: string, rec: { fz: number; stepZ: number }, spindleW = 0, maxRpm = 0) => loadNow(tl, material, rec, spindleW, maxRpm);

/** slices of a body (body3d.rs) */
export const slabs = (feats: EvalFeat[]): Slab[] =>
  call<{ slabs: Slab[] }>("body3d_check", { job: { feats: jsonOf(feats.map(f => ({ op: f.op, z0: f.z0, z1: f.z1, region: f.region, ...(f.edge ? { edge: f.edge } : {}) }))) } }).slabs;

/** command line and typed numbers (inputs.rs) */
export const parseCommand = (word: string) => cmdLineNow(word, null, null, false).command;
export const parseConKind = (word: string) => cmdLineNow(word, null, null, false).con;
export const parsePoint = (text: string, last: Pt | null, mouseDir: number | null, inch: boolean): Pt | null => cmdLineNow(text, last, mouseDir, inch).point;
export const calc = (text: string): number => cmdLineNow(text, null, null, false).calc ?? NaN;
export const cmdLineSummary = (text: string, last: Pt | null, mouseDir: number | null, inch: boolean) => {
  const r = cmdLineNow(text, last, mouseDir, inch);
  return { command: r.command, con: r.con, len: r.len, angle: r.angle, calc: r.calc, point: r.point ? xy(r.point) : null };
};
export const starPoints = (cx: number, cy: number, r: number, n: number, inner: number, startAngle: number): Pt[] => inputsOnly({ op: "star", cx, cy, r, n, inner, a: startAngle });
export const slotPoints = (x0: number, y0: number, x1: number, y1: number): Pt[] => inputsOnly({ op: "slot", x0, y0, x1, y1 });
/** does the job fit into the stock (inputs.rs) */
export const countOutside = (boxes: object[], s: { x: number; y: number; w: number; h: number }): number =>
  inputsOnly<{ outside: number }>({ op: "stockFit", boxes: jsonOf(boxes), stock: { x: s.x, y: s.y, w: s.w, h: s.h }, gcode: "" }).outside;
export const deepestZ = (gcode: string): number =>
  inputsOnly<{ deepest: number | null }>({ op: "stockFit", boxes: [], stock: { x: 0, y: 0, w: 0, h: 0 }, gcode }).deepest ?? 0;
/** one straight piece of an outline gets a typed length (editmath.rs) */
export const setSegmentLength = (pts: Pt[], closed: boolean, seg: { i: number; j: number; moves: number }, length: number): Pt[] =>
  editMathOnly({ op: "lineDimSet", pts: pts.map(xy), closed, i: seg.i, j: seg.j, moves: seg.moves, length });

/** CSV and place holders (src-wasm/serialtext.rs) */
export const parseCsv = (text: string): { header: string[]; rows: string[][] } => call("serial_text", { op: "csv", text });
export const placeholderNames = (texts: string[]): string[] => call("serial_text", { op: "names", texts });

export const adaptFeed = (gcode: string, toolRadius: number, minPct: number): string => call("feed_adapt", { gcode, toolRadius, minPct });

/** start job here, two-device sync (rules.rs) */
const rule = <T>(...c: unknown[]): T => call<T[]>("rules_check", { calls: [jsonOf(c)] })[0];
export const JOB_ANCHORS: JobAnchor[] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];
export const anchorPoint = (b: JobBox, a: JobAnchor): Pt => rule("anchorPoint", b, a);
export const extentFromHead = (b: JobBox, a: JobAnchor): { left: number; right: number; down: number; up: number } => rule("extentFromHead", b, a);
export const syncFields = (x: any): { updated: number; device: string } => rule("syncFields", x ?? null);

/** joining open lines (pathops.rs); the shapes go over as their place in the list */
export function joinChains<T>(input: { ref: T; pts: Pt[] }[], tol: number, keepGaps = false): JoinResult<T> {
  const r = pathOpNow<{ closed: { pts: Pt[]; from: number[] }[]; left: { from: number[]; gap: number }[] }>({ op: "joinChains", items: input.map(i => i.pts.map(xy)), tol, keepGaps });
  const ref = (i: number) => input[i].ref;
  return { closed: r.closed.map(c => ({ pts: c.pts, from: c.from.map(ref) })), left: r.left.map(l => ({ from: l.from.map(ref), gap: l.gap })) };
}

/** area grown or shrunk by d (offset_area in joints.rs) */
export const offsetArea = (m: MultiPolygon, d: number): MultiPolygon => call("genhelp_parts", { op: "offsetArea", m, d });
/** offset polygons: points left out (polyoffset.rs) */
const thinned = (pts: Pt[], tol: number, closed: boolean): Pt[] => call<number[]>("polyoffset_parts", { op: "simplify", pts: pts.map(xy), tol, closed }).map(i => pts[i]);
export const simplifyPolygon = (pts: Pt[], tol: number): Pt[] => pts.length < 8 ? pts : thinned(pts, tol, true);
export const simplifyPolyline = (pts: Pt[], tol: number): Pt[] => pts.length < 3 ? pts : thinned(pts, tol, false);

/** living hinge (generators.rs) */
export const suggestForThickness = (t: number): Pick<HingeOptions, "spacing" | "cut" | "bridge" | "amplitude" | "slotWidth"> => call("gen_parts", { op: "suggest", t });
export const livingHinge = (o: HingeOptions): HingeResult => {
  const r = call<any>("gen_check", { job: { kind: "hinge", hinge: o } });
  if ("err" in r) throw new Error(`gen_check hinge: ${r.err}`);
  return r;
};

/** own cutting data of a shape (cutdata.rs, op "resolve"); null = the tool's values count */
export const resolveCut = (raw: unknown, tool: CutTool | null, st: CutLimits): ResolvedCut | null =>
  raw === undefined || raw === null ? null : rustNow<ResolvedCut | null>("cut_data_check", { job: jsonOf({ op: "resolve", raw, tool, st }) });

/** joining letters into one piece (nameconnect.rs) */
function nc<T>(fn: string, args: Record<string, unknown>): T {
  const r = call<any>("nameconnect_parts", { fn, ...args });
  if (r && typeof r === "object" && !Array.isArray(r) && typeof r.err === "string") throw new Error(r.err);
  return r as T;
}
export const union = (list: MultiPolygon[]): MultiPolygon => nc("union", { list });
export const unionMany = (parts: MultiPolygon[]): MultiPolygon => nc("unionMany", { parts });
export const grow = (m: MultiPolygon, d: number, keepHoles = false): MultiPolygon => (d > 0 ? nc("grow", { m, d, keepHoles }) : m);
export const overlapScores = (parts: MultiPolygon[], margin = 0.3, minLen = 0.8): ScoreLine[] => nc("overlapScores", { parts, margin, minLen });
export const clipLines = (lines: ScoreLine[], m: MultiPolygon, margin = 0): ScoreLine[] => nc("clipLines", { lines, m, margin });
export const outlineLines = (m: MultiPolygon): ScoreLine[] => nc("outlineLines", { m });
export const rotateArea = (m: MultiPolygon, deg: number): MultiPolygon => (!deg || !m.length ? m : nc("rotateArea", { m, deg }));

/** ornaments (ornament.rs) */
const orn = <T>(op: string, args: Record<string, unknown>): T => call("ornament_parts", { op, ...args });
export const ornamentBody = (o: OrnamentOptions): OrnamentBody => orn("ornamentBody", { o });
export const fitText = (text: OrnamentText, box: object, pct = 100): OrnamentText => orn("fitText", { text, box, pct });
export const lineBaselines = (m: MultiPolygon, count = 0): number[] => orn("lineBaselines", { m, count });
export const shapeOutline = (k: ShapeKind, points = 5): MultiPolygon => orn("shapeOutline", { kind: k, points });

/** passes of a cut with onion skin (onionskin.rs) */
export const skinPlan = (depth: number, stepZ: number, s: SkinSettings, stockUnder?: number): { plan: SkinPlan | null; problem: SkinProblem | null } =>
  call<any[]>("skin_check", { calls: [["plan", depth, stepZ, { h: s.h, cut: s.cut, feed: s.feed }, typeof stockUnder === "number" && Number.isFinite(stockUnder) ? stockUnder : null]] })[0];

/** head as JSON (length in front) and raw numbers after it */
function withHead(cmd: string, head: object, g: Float32Array): { head: any; body: ArrayBuffer } {
  const json = new TextEncoder().encode(JSON.stringify(head)), data = new Uint8Array(4 + json.length + g.byteLength);
  new DataView(data.buffer).setUint32(0, json.length, true);
  data.set(json, 4);
  data.set(new Uint8Array(g.buffer, g.byteOffset, g.byteLength), 4 + json.length);
  const r = rustNowBin(cmd, data);
  if (!r) throw new Error(`${cmd} ${String((head as any).op)}: no answer from Rust`);
  return r;
}
/** image engraving (imgraster.rs) */
export const removeBackground = (g: Float32Array, w: number, h: number, tol: number): Float32Array => new Float32Array(withHead("imgraster_parts", { op: "removeBg", w, h, tol }, g).body);
export const rasterize = (g: Float32Array, w: number, h: number, s: RasterSettings): Float32Array =>
  new Float32Array(withHead("imgraster_parts", { op: "rasterize", w, h, raster: { method: s.method, threshold: s.threshold, cell: s.cell, angle: s.angle } }, g).body);
/** relief (relief.rs) */
const loopsJson = (loops: Pt[][]) => loops.map(l => l.map(xy));
export const blur = (a: Float32Array, nx: number, ny: number, sigmaX: number, sigmaY: number) => a.set(call<number[]>("relief_parts", { op: "blur", a: Array.from(a), nx, ny, sx: sigmaX, sy: sigmaY }));
export const fieldToMesh = (f: HeightField): Float32Array =>
  new Float32Array(withHead("relief_field", { op: "mesh", nx: f.nx, ny: f.ny, w: f.w, h: f.h }, f.z instanceof Float32Array ? f.z : Float32Array.from(f.z)).body);
export const insideMask = (loops: Pt[][], x0: number, y0: number, dx: number, dy: number, nx: number, ny: number): Uint8Array =>
  Uint8Array.from(call<number[]>("relief_parts", { op: "insideMask", loops: loopsJson(loops), x0, y0, dx, dy, nx, ny }));
export const contourDistance = (loops: Pt[][], x0: number, y0: number, dx: number, dy: number, nx: number, ny: number): Float32Array =>
  Float32Array.from(call<number[]>("relief_parts", { op: "contourDistance", loops: loopsJson(loops), x0, y0, dx, dy, nx, ny }));

/** rotary axis with a model (rotary3d.rs) */
const fieldHead = (f: RField) => ({ x0: f.x0, dx: f.dx, nx: f.nx, nt: f.nt });
export const rotateX = (pos: Float32Array, deg: number): Float32Array => rotaryNow({ kind: "rotate", degs: [deg] }, pos).data;
export const thin3 = (pts: number[][], tol: number): number[][] => pts.length < 3 ? pts : call("rotary3d_parts", { op: "thin", pts: pts.map(p => [p[0], p[1], p[2]]), tol });
export const roughRotary = (f: RField, R: number, stepDown: number, core: number, tol = 0.01): Path3D[] =>
  pathsFromRaw(rotaryNow({ kind: "rough", r: R, ...fieldHead(f), stepDown, core, tol }, f.h));
export const finishRotary = (f: RField, R: number, dir: "x" | "around", stepOver: number, tol: number, levelStep = 0): Path3D[] =>
  pathsFromRaw(rotaryNow({ kind: "finish", r: R, ...fieldHead(f), dir, stepOver, tol, levelStep }, f.h));
export function chainRotary(paths: Path3D[], R: number): void {
  const r = pathsFromRaw(rotaryNow({ kind: "chain", r: R, paths: paths.map(p => ({ kind: p.kind, layer: p.layer, top: p.top, n: p.pts.length })) }, ...paths.map(p => p.pts)));
  r.forEach((q, k) => { paths[k].pts = q.pts; });
}
export function fieldPreview(f: RField, R: number): CarveResult {
  const r = rotaryNow({ kind: "preview", r: R, ...fieldHead(f) }, f.h);
  return { nx: r.head.nx, ny: r.head.ny, x0: r.head.x0, y0: r.head.y0, cell: r.head.cell, h: r.data, minZ: r.head.minZ, moves: r.head.moves };
}
/** rotary axis: distance axis – surface in the direction phi (rotarystock.rs; numbers that are not finite come as text) */
export const surfaceRadius = (s: RotaryStock, along: number, phi: number): number => Number(call("rotary_parts", { op: "stock", what: "surfaceRadius", stock: jsonOf(s), along, phi }));

/** vector export (vexport.rs) */
export const exportBounds = (items: ExpItem[]): ExpBounds | null => call<{ b: ExpBounds | null }>("vexport_parts", { op: "bounds", items }).b;
export const aciColor = (hex: string): number => call("vexport_parts", { op: "aci", hex });
export const dxfLayerName = (name: string): string => call("vexport_parts", { op: "layerName", name });


/** allowed range of a machine axis (softlimits.rs) */
export const axisRange = (travel: number, mpos: number, inverted: boolean, pulloff = 1): [number, number] | null =>
  gen<{ r: [number, number] | null }>("axisRange", { travel, mpos, inverted, pulloff }).r;

/** STL session (stlslice.rs): the mesh goes over once, then range, slice, best height, features */
let openMesh: WeldedMesh | null = null;
function stlRun<T>(mesh: WeldedMesh, job: Record<string, unknown> & { op: string }): T {
  if (openMesh !== mesh) {
    const nv = mesh.vertexCount, nt = mesh.triangleCount;
    const buf = new ArrayBuffer(8 + nv * 24 + nt * 12), dv = new DataView(buf);
    dv.setUint32(0, nv, true); dv.setUint32(4, nt, true);
    new Float64Array(buf, 8, nv).set(mesh.x.subarray(0, nv));
    new Float64Array(buf, 8 + nv * 8, nv).set(mesh.y.subarray(0, nv));
    new Float64Array(buf, 8 + nv * 16, nv).set(mesh.z.subarray(0, nv));
    new Uint32Array(buf, 8 + nv * 24, nt * 3).set(mesh.tris.subarray(0, nt * 3));
    if (!rustNowRaw<{ ok: boolean }>("stl_open", new Uint8Array(buf))?.ok) throw new Error("stl_open: no answer from Rust");
    openMesh = mesh;
  }
  return call("stl_run", job);
}
export const viewCoords = (mesh: WeldedMesh, view: StlView): ViewCoords => {
  const r = stlRun<{ minW: number | null; maxW: number | null }>(mesh, { op: "range", view });
  return { view, minW: r.minW ?? Infinity, maxW: r.maxW ?? -Infinity };
};
const uv = (r: any) => ({ ...r, minU: r.minU ?? Infinity, minV: r.minV ?? Infinity, maxU: r.maxU ?? -Infinity, maxV: r.maxV ?? -Infinity });
export const sliceMesh = (mesh: WeldedMesh, vc: ViewCoords, height: number): SliceResult => uv(stlRun(mesh, { op: "slice", view: vc.view, height }));
export const findBestHeight = (mesh: WeldedMesh, vc: ViewCoords, samples = 40): number => stlRun(mesh, { op: "best", view: vc.view, samples });
export interface MeshFeature { kind: "outside" | "inside" | "pocket"; depth: number; points: Pt[] }
export const recognizeFeatures = (mesh: WeldedMesh, vc: ViewCoords): { features: MeshFeature[]; thickness: number; steps: number; fromBelow: number; open: number; minU: number; minV: number; maxU: number; maxV: number } =>
  uv(stlRun(mesh, { op: "features", view: vc.view }));
/** does a milling profile fit this diameter (cutdata.rs, op "fits") */
export const profileFitsDiameter = (profile: object, diameter: number): boolean => call("cut_data_check", { job: { op: "fits", profile, diameter } });

// ---- Print & Cut und schiefe Platte (editmath.rs) ----
type AlignPt = { x: number; y: number };
export interface Align { order?: number[]; fit: { angle: number; lengthError: number }; problem: string; moved: AlignPt[] }
export const markAlign = (a1: AlignPt, a2: AlignPt, b1: AlignPt, b2: AlignPt, unitsPerMm = 1, probe: AlignPt[] = []): Align =>
  editMathOnly({ op: "printCut", marks: [a1, a2], b1, b2, unitsPerMm, probe });
export const plateAlign = (c: AlignPt, e: AlignPt, probe: AlignPt[] = []): Align => editMathOnly({ op: "plate", c, e, unitsPerMm: 1, probe });

/** Steps after the G-code (gcodefinish.rs): arc fitting, keep-out zones, rotary axis – one step alone */
const finishStep = (gcode: string, steps: object) => {
  const r = rustNow<any>("gcode_finish", { gcode, steps });
  if (!r) throw new Error("gcode_finish: no answer from Rust");
  return r;
};
export function fitArcs(gcode: string, tol = 0.01): { gcode: string; before: number; after: number; arcs: number } {
  const r = finishStep(gcode, { arc: { tol } });
  return { gcode: r.gcode, ...r.arc };
}
export function applyKeepOuts(gcode: string, zones: KeepZone[], o: { radius: number; note: string }): { gcode: string; raised: number; hits: KeepHit[]; unsure: boolean } {
  const r = finishStep(gcode, { keep: { zones, ...o } });
  return { gcode: r.gcode, ...r.keep };
}
export function wrapGcode(src: string[], o: WrapOptions): { ok: true; lines: string[] } | { ok: false; error: WrapError; line: number } {
  const r = finishStep(src.join("\n"), { rotary: { options: wrapJob(o), head: [] } });
  return r.gcode === null ? { ok: false, ...r.rotaryError } : { ok: true, lines: r.gcode.split("\n") };
}
