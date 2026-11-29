/**
 * 3D-KÖRPER GEGEN RUST PRÜFEN (src-tauri/src/body3d.rs)
 *
 * Scheiben (mit Fasen/Rundungen), Rauminhalt, Oberkante und Fräsplan rechnet Rust im Hintergrund ein zweites Mal; das
 * Fenster vergleicht. Angezeigt und gefräst wird weiter das TypeScript-Ergebnis. Die Zusammenfassung nutzt auch der Test.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import { millPlan, slabs, topOf, volume, type EvalFeat } from "./body3d.ts";

export const featsForRust = (feats: EvalFeat[]) => JSON.parse(JSON.stringify(feats.map(f => ({ op: f.op, z0: f.z0, z1: f.z1, region: f.region, ...(f.edge ? { edge: f.edge } : {}) }))));

export function bodySummary(feats: EvalFeat[]) {
  return JSON.parse(JSON.stringify({ slabs: slabs(feats), volume: volume(feats), top: topOf(feats), plan: millPlan(feats) }));
}

/** Auftrag wie `body3d::Job`; geht die Rechnung im Fenster schief, wird nichts verglichen */
export function checkBody(feats: EvalFeat[]) {
  if (!importInApp()) return;
  let want: unknown;
  try { want = bodySummary(feats); } catch { return; }
  checkImport("body3d_check", { job: { feats: featsForRust(feats) } }, want);
}
