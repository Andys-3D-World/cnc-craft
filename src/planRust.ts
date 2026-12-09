/**
 * PLANUNG JE FORM IN RUST (cutplan.rs)
 *
 * Laser und Plasma lassen jede Form nur in Rust planen (plasmaCam.ts planShape, laserJob.ts, als WebAssembly): Richtung,
 * Startpunkt (von Hand oder schärfste Ecke), Anfahrbahn, Haltestege, Überlauf, Ausfahrbahn. Hier steht, was an der Form
 * für die Planung zählt, und für den Test (tests/cutPlanRust.test.ts) das Merken von Auftrag und Plan.
 */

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
