/**
 * FUSION-360-WERKZEUGE IN RUST (src-tauri/src/fusiontools.rs)
 *
 * Beim Einlesen einer Fusion-Bibliothek liest in der App Rust die Liste und seine Werkzeuge werden übernommen (fusionTools);
 * ohne Rust liest das Fenster. fusionSummary nutzt der Zwillings-Test.
 */
import { importInApp, readInRust } from "./importers/importRust.ts";
import { fusionToTools, isFusionLibrary } from "./fusionTools.ts";

/** Antwort wie `fusiontools::run` */
export function fusionSummary(data: unknown, material: string) {
  const r = fusionToTools(data, material);
  return JSON.parse(JSON.stringify({ isLibrary: isFusionLibrary(data), tools: r.tools, skipped: r.skipped }));
}

/** Werkzeuge aus einer Fusion-Bibliothek: in der App liest Rust (fusiontools.rs), sonst das Fenster */
export async function fusionTools(data: unknown, material: string): Promise<{ tools: any[]; skipped: number }> {
  const ts = () => fusionToTools(data, material);
  if (!importInApp()) return ts();
  let job: unknown;
  try { job = JSON.parse(JSON.stringify({ data, material })); } catch { return ts(); }
  const r = await readInRust<{ tools: any[]; skipped: number } | null>("fusion_tools_check", { job }, () => null,
    { usable: x => !!x && Array.isArray(x.tools) && Number.isFinite(x.skipped) });
  return r ?? ts();
}
