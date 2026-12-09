/**
 * 3D-KÖRPER IN RUST (src-tauri/src/body3d.rs)
 *
 * Den Fräsplan („Fräsen“ im Körper-Dialog) rechnet nur Rust: in der App über die Brücke (bodyPlan), sonst als WebAssembly.
 */
import { importInApp, readInRust } from "../importers/importRust.ts";
import { millPlan, type EvalFeat } from "./body3d.ts";

export const featsForRust = (feats: EvalFeat[]) => JSON.parse(JSON.stringify(feats.map(f => ({ op: f.op, z0: f.z0, z1: f.z1, region: f.region, ...(f.edge ? { edge: f.edge } : {}) }))));

/** Fräsplan des Körpers: in der App von Rust (body3d.rs, body3d_check), sonst als WebAssembly (millPlan) */
export async function bodyPlan(feats: EvalFeat[]): Promise<ReturnType<typeof millPlan>> {
  if (!importInApp()) return millPlan(feats);
  const r = await readInRust<{ plan: ReturnType<typeof millPlan> } | null>("body3d_check", { job: { feats: featsForRust(feats) } }, () => null,
    { usable: x => !!x && Array.isArray(x.plan?.ops) && Number.isFinite(x.plan.height) && x.plan.ops.every(o => Array.isArray(o.ring)) });
  return r ? r.plan : millPlan(feats);
}
