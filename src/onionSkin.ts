/**
 * ONION SKIN (router) – the rules are worked out only in Rust (src-tauri/src/onionskin.rs, here as WebAssembly);
 * tests in tests/onionSkin.test.ts and tests/onionSkinRust.test.ts
 *
 * When a part is cut out, the cut can stop a little above the underside of the material. The thin skin that is
 * left holds the part (and the waste piece inside a hole) instead of holding tabs. The user breaks or sands the
 * skin away afterwards – or lets the program cut it in a last light pass at the very end of the job.
 *
 * Per shape (like the holding tabs):
 *   skinH     thickness of the skin in mm (missing or 0 = off: G-code exactly as before)
 *   skinCut   true = cut the skin at the end of the job
 *   skinFeed  feed of that last pass in mm/min (missing = half the normal feed), never faster than the normal feed
 *
 * The router has no material thickness setting: the cut depth of the shape IS the underside of the material.
 * So the deepest normal pass ends at depth − skin, and the cutter never goes below the shape's cut depth.
 * Only two-sided milling knows the real thickness; there the skin is measured from the real underside
 * (`stockUnder`), so the small extra depth of a through cut does not eat the skin.
 */

import { rustNow } from "./wasm/rustNow.ts";

export const SKIN_DEFAULT = 0.3;
export const SKIN_MIN = 0.05;
export const SKIN_MAX = 3;
/** Slowest feed of the last pass (mm/min) */
export const SKIN_FEED_MIN = 10;

export interface SkinSettings { h: number; cut: boolean; feed: number }   // feed 0 = automatic

export interface SkinPlan {
  floor: number;       // Z of the deepest normal pass (negative)
  through: number;     // Z of the shape's cut depth – the last pass ends here, nothing ever goes deeper
  stock: number;       // underside of the material as a positive depth (what the skin is measured from)
  skin: number;        // thickness of the skin that is really left (mm)
  passes: number[];    // normal passes, the last one is `floor`
  final: number[];     // passes of the last cut from `floor` down to `through` ([] = the skin stays)
}

/**
 * Why a skin cannot be made as asked:
 *   "tooThick"    the skin is as thick as the cut is deep → nothing would be cut; the shape is left out
 *   "notThrough"  the cut does not reach the underside (only known with two-sided milling) → cut as always, no skin
 *   "thick"       the skin is thicker than one depth step (just a note; the last cut then takes several steps)
 */
export type SkinProblem = "tooThick" | "notThrough" | "thick";

/**
 * What the skin means for one shape (or the copy made for a further operation, opOf = original):
 *   role      "skin" this cut gets the skin, "plain" cut as always (no skin, another kind of cut, or a shallower contour
 *             of a shape whose deeper contour gets it), "ignored" a skin is set but nothing of this shape can use it
 *   fits      can this shape be cut out with a skin at all (closed, outside or inside, also by a further operation)
 *   settings  its settings, cleaned (they can come from a project file); null = no onion skin
 */
export interface SkinFacts { role: "skin" | "plain" | "ignored"; fits: boolean; settings: SkinSettings | null }

/** Only what the rules look at: Rust gets no point lists (a polyline only needs "at least 3 points") */
function slim(s: any): any {
  if (!s || typeof s !== "object") return s;
  const o: any = {};
  for (const k of ["type", "closed", "millingMode", "millingDepth", "skinH", "skinCut", "skinFeed"]) if (k in s) o[k] = s[k];
  if ("points" in s) o.points = Array.isArray(s.points) ? s.points.slice(0, 3) : s.points;
  // a depth that is not a number stays "not a number" (JSON would make it null, and null means "no depth" there)
  if ("ops" in s) o.ops = Array.isArray(s.ops) ? s.ops.map((x: any) => x && typeof x === "object" && typeof x.depth === "number" && !Number.isFinite(x.depth) ? { ...x, depth: "NaN" } : x) : s.ops;
  if ("restOf" in s) o.restOf = !!s.restOf;
  if ("opOf" in s) o.opOf = slim(s.opOf);
  return o;
}

const factsOk = (r: any, n: number) => Array.isArray(r) && r.length === n && r.every((f: any) => !!f && ["skin", "plain", "ignored"].includes(f.role) &&
  typeof f.fits === "boolean" && (f.settings === null || (Number.isFinite(f.settings?.h) && typeof f.settings.cut === "boolean" && Number.isFinite(f.settings.feed))));

/** Onion skin rules for these shapes – only Rust (onionskin.rs, as WebAssembly). null = no usable answer */
export function skinFacts(shapes: any[]): SkinFacts[] | null {
  const r = rustNow<unknown[]>("skin_check", { calls: [["facts", JSON.parse(JSON.stringify(shapes.map(slim)))]] })?.[0];
  return factsOk(r, shapes.length) ? (r as SkinFacts[]) : null;
}

/** The same for one shape that goes into a job: without an answer the job is not built (the G-code is Rust anyway) */
export function skinFactsSure(shape: any): SkinFacts {
  const f = skinFacts([shape]);
  if (!f) throw new Error("onion skin: no usable answer from Rust (WebAssembly)");
  return f[0];
}

/**
 * Passes of a cut with onion skin – only Rust (the same plan the G-code uses).
 * @param depth       cut depth of the shape (negative, like millingDepth)
 * @param stepZ       depth per pass (positive)
 * @param stockUnder  two-sided milling: material left under the top at this place, positive mm. Missing = the cut depth is the underside
 */
export function skinPlan(depth: number, stepZ: number, s: SkinSettings, stockUnder?: number): { plan: SkinPlan | null; problem: SkinProblem | null } {
  const under = typeof stockUnder === "number" && Number.isFinite(stockUnder) ? stockUnder : null;
  const r = rustNow<any[]>("skin_check", { calls: [["plan", depth, stepZ, { h: s.h, cut: s.cut, feed: s.feed }, under]] })?.[0];
  if (!r || !("plan" in r) || (r.plan !== null && !(Number.isFinite(r.plan.floor) && Number.isFinite(r.plan.skin) && Array.isArray(r.plan.passes))))
    throw new Error("onion skin plan: no usable answer from Rust (WebAssembly)");
  return r;
}

// ---------------------------------------------------------------------
// The notes in the G-code – the simulation and the setup sheet read the onion skin from them, so it also works
// for a program that was saved and loaded again
// ---------------------------------------------------------------------

export interface SkinNotePatterns { note: RegExp[]; cut: RegExp[] }

const NUM = "\\d+(?:\\.\\d+)?";
const literal = (s: string) => s.toLowerCase().replace(/[.*+?^$()|[\]\\]/g, "\\$&");

/**
 * Patterns from the texts of the two notes (every built-in language, already turned to plain ASCII like the
 * G-code comments): `note` = "onion skin {h} mm …, material {t} mm" at a shape, `cut` = the heading of a last pass.
 */
export function skinNotePatterns(noteTexts: string[], cutTexts: string[]): SkinNotePatterns {
  const uniq = (a: string[]) => [...new Set(a)];
  return {
    note: uniq(noteTexts).filter(s => s.includes("{t}") && s.includes("{h}")).map(s => new RegExp(
      literal(s).replace(/\{t\}/g, `(?<t>${NUM})`).replace(/\{h\}/g, `(?<h>${NUM})`).replace(/\{\w+\}/g, ".*?"))),
    cut: uniq(cutTexts).map(s => new RegExp(literal(s).replace(/\{\w+\}/g, NUM))),
  };
}

/** What a program says about its onion skins */
export interface SkinInfo {
  stock: number;     // thickest material named (mm) – the simulation shows the skin against it
  hMin: number;      // thinnest and thickest skin (mm)
  hMax: number;
  shapes: number;    // cuts that leave a skin
  cut: number;       // of those: cut through at the end of the program
}

/** Read the notes. null = the program has no onion skin. Only comment lines are looked at (fast on long programs) */
export function skinFromGcode(lines: ArrayLike<string>, pats: SkinNotePatterns): SkinInfo | null {
  const info: SkinInfo = { stock: 0, hMin: Infinity, hMax: 0, shapes: 0, cut: 0 };
  if (!pats.note.length) return null;
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    if (!raw || raw.charCodeAt(0) !== 40) continue;   // "("
    const txt = raw.toLowerCase();
    let hit = false;
    for (const r of pats.note) {
      const m = txt.match(r);
      if (!m?.groups) continue;
      const t = parseFloat(m.groups.t), h = parseFloat(m.groups.h);
      if (!(t > 0) || !(h > 0)) continue;
      info.shapes++;
      info.stock = Math.max(info.stock, t);
      info.hMin = Math.min(info.hMin, h);
      info.hMax = Math.max(info.hMax, h);
      hit = true;
      break;
    }
    if (!hit && pats.cut.some(r => r.test(txt))) info.cut++;
  }
  return info.shapes ? info : null;
}
