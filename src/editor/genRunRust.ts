/**
 * GENERATOR NOCHMAL BEARBEITEN IN RUST (src-tauri/src/genrun.rs, im Fenster als WebAssembly)
 *
 * Kennzeichnen beim Einfügen (tagNow) und Prüfen beim Öffnen zum Bearbeiten (checkRunNow) macht Rust sofort; die Kennung
 * des Laufs gibt das Fenster mit. Ersetzen beim OK bleibt im Fenster (die ganze Zeichnung mit Bilddaten müsste hin und
 * zurück und die Formen blieben nicht dieselben Objekte) – Rust rechnet es in der App nach (checkGenRun).
 * Zeichnungen über 20 000 Formen: nur das Fenster.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import { rustNow, rustOnly } from "../wasm/rustNow.ts";
import { plainData } from "../reimportApplyRust.ts";
import { takeOver } from "../takeOver.ts";
import { newId } from "../shapeTransform.ts";

export const copy = (v: unknown) => JSON.parse(JSON.stringify(v ?? null));

/** job = Auftrag wie `genrun::Job` (schon als JSON-Kopie), want = Ergebnis des Fensters */
export function checkGenRun(job: Record<string, unknown>, want: unknown) {
  if (!importInApp()) return;
  try { checkImport("gen_run_check", { job }, copy(want)); } catch { /* nicht als JSON darstellbar */ }
}

/** Fenster-Ergebnis als Antwort wie in Rust (ein Fehler im Fenster = { error: true }) */
export function genRunWant<T>(f: () => T): T | { error: true } {
  try { return f(); } catch { return { error: true }; }
}

export const tooBig = (list: unknown[]) => list.length > 20000;

/** Lauf kennzeichnen: Rust schreibt die Kennzeichen in made (an Ort und Stelle übernommen); sonst ts (tagRun im Fenster) */
export function tagNow(made: any[], type: string, settings: unknown, ts: () => string | null): string | null {
  if (tooBig(made) || !made.every(plainData) || !plainData(settings)) return ts();
  const id = newId();
  const r = rustNow<any>("gen_run_check", { job: { op: "tag", made, type, settings, id } });
  if (r && !r.error && (r.id === null || r.id === id) && takeOver(made, r.made)) return r.id;
  return ts();
}

/**
 * Lauf prüfen (was wurde von Hand geändert, um welchen Winkel gedreht): nur Rust – der Winkel dreht beim Ersetzen die
 * neuen Teile. ts nur für Läufe, die sich nicht als Daten übergeben lassen (sehr groß oder mit Funktionen darin)
 */
export function checkRunNow<T>(parts: any[], ts: () => T): T {
  if (tooBig(parts) || !parts.every(plainData)) return ts();
  return rustOnly("gen_run_check", { job: { op: "check", parts } }, "genRunCheck");
}
