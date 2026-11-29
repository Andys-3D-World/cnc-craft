/**
 * LASER-EBENEN UND PLASMA-SCHNITTE GEGEN RUST PRÜFEN (src-tauri/src/layercuts.rs)
 *
 * Beim Laden der Listen prüft Rust die Einträge ein zweites Mal, beim Laser-G-Code rechnet es effectiveLayer nach (eigene
 * Werte einer Form – Material-Testraster, Testkarte). Das Fenster vergleicht; benutzt wird weiter sein Ergebnis. Je Art
 * höchstens ein Vergleich pro Sekunde.
 */
import { checkImport, importInApp } from "./importers/importRust.ts";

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
