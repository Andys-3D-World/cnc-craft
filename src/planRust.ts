/**
 * PLANUNG JE FORM IN RUST (cutplan.rs)
 *
 * Laser und Plasma lassen jede Form nur in Rust planen (plasmaCam.ts planShape, laserJob.ts, als WebAssembly): Richtung,
 * Startpunkt (von Hand oder schärfste Ecke), Anfahrbahn, Haltestege, Überlauf, Ausfahrbahn. Hier steht, was an der Form
 * für die Planung zählt, und für den Test (tests/cutPlanRust.test.ts) das Merken von Auftrag und Plan.
 */
import { MM_TO_PIXEL, shapeToPaths, type Pt } from "./shapeTransform.ts";
import { cutDirOf, cutStartOf } from "./cutSetting.ts";
import { outline } from "./tabs.ts";

/** Was an der Form für die Planung zählt (gesetzte Richtung/Start, Haltestege) – für cutplan.rs */
export function shapeCutData(shape: any) {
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
      outline: manual ? (outline(shape)?.map(p => ({ x: p.x, y: p.y })) ?? null) : null,
    },
  };
}

export interface PlanRecord { plasma: { input: unknown; plan: unknown }[]; laser: { input: unknown; out: unknown }[] }
let rec: PlanRecord | null = null;
let sink: ((r: PlanRecord) => void) | null = null;
/** Für Tests (tests/cutPlanRust.test.ts): das Gemerkte bekommen statt es an Rust zu schicken – auch ohne App */
export function setPlanSink(f: ((r: PlanRecord) => void) | null) { sink = f; }

/** Merken ein (nur für den Test); finishPlanRecord() gibt alles an ihn */
export function startPlanRecord() { rec = sink ? { plasma: [], laser: [] } : null; }
export const planRecording = () => rec !== null;
export function notePlasmaPlan(input: unknown, plan: unknown) { rec?.plasma.push({ input, plan: structuredClone(plan) }); }
export function noteLaserLayer(input: unknown, out: unknown) { rec?.laser.push({ input, out: structuredClone(out) }); }
export function finishPlanRecord() {
  const r = rec;
  rec = null;
  if (!r || (!r.plasma.length && !r.laser.length)) return;
  sink?.(r);
}

/** Punkte als einfache Objekte (ohne weitere Felder) */
export const plain = (pts: Pt[]) => pts.map(p => ({ x: p.x, y: p.y }));
