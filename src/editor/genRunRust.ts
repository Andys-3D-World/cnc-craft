/**
 * GENERATOR NOCHMAL BEARBEITEN GEGEN RUST PRÜFEN (src-tauri/src/genrun.rs)
 *
 * Beim Einfügen (kennzeichnen), beim Öffnen zum Bearbeiten (prüfen) und beim OK (übertragen, ersetzen, kennzeichnen)
 * rechnet Rust dasselbe nach; die Kennung des Laufs gibt das Fenster mit. Das Fenster vergleicht; benutzt wird weiter
 * sein Ergebnis. Zeichnungen über 20 000 Formen werden nicht verglichen.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";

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
