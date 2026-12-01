/**
 * LASER-EBENEN, PLASMA-SCHNITTE, WERKZEUGE, FRÄS-PROFILE: gespeicherte Listen prüft nur Rust (layercuts.rs, cutdata.rs –
 * im Fenster als WebAssembly). Eine leere Kennung schreibt Rust als "x?"; die neue Kennung vergibt das Fenster.
 * checkLayerCuts: Vergleich, wo das Fenster noch selbst rechnet (eigene Werte einer Form beim Laser-G-Code).
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import { rustOnly } from "./wasm/rustNow.ts";

/** Liste nur in Rust prüfen (cmd + Auftrag); "x?" = leere Kennung → eine neue aus der Uhrzeit, wie früher im Fenster */
export function cleanListInRust<T extends { id: string }>(cmd: "layer_cuts_check" | "cut_data_check", job: Record<string, unknown>, label: string): T[] {
  let plain: unknown;
  try { plain = JSON.parse(JSON.stringify(job)); } catch { return []; }
  const list = rustOnly<T[]>(cmd, { job: plain }, label, (r: unknown) => r, Array.isArray);
  return list.map(e => (e.id === "x?" ? { ...e, id: "x" + Date.now().toString(36) } : e));
}

const last = new Map<string, number>();

/** Ergebnis für den Vergleich: eine leere Kennung bekommt im Fenster eine aus der Uhrzeit – Rust schreibt dafür "x?" */
export function listForRust<T extends { id: string }>(raw: unknown, list: T[]): T[] {
  const kept = Array.isArray(raw) ? raw.filter((x: any) => x && typeof x.id === "string") : [];
  return list.map((e, i) => (String((kept[i] as any)?.id).replace(/[^A-Za-z0-9_.-]/g, "_").slice(0, 64) ? e : { ...e, id: "x?" }));
}

/** job = Auftrag wie `layercuts::Job` (mit op), want = Ergebnis des Fensters */
export function checkLayerCuts(job: { op: string } & Record<string, unknown>, want: unknown) {
  if (!importInApp()) return;
  const now = Date.now();
  if (now - (last.get(job.op) ?? -Infinity) < 1000) return;
  last.set(job.op, now);
  try {
    checkImport("layer_cuts_check", { job: JSON.parse(JSON.stringify(job)) }, JSON.parse(JSON.stringify(want ?? null)));
  } catch { /* nicht als JSON darstellbar */ }
}
