/**
 * SCHNITTWERTE GEGEN RUST PRÜFEN (src-tauri/src/cutdata.rs)
 *
 * Rust rechnet nach: Werkzeug-Liste und Material-Liste beim Laden, Fräs-Profile beim Laden/Einlesen, den Schnittwert-Rechner
 * im Werkzeug-Fenster, das Anwenden eines Profils und das Auflösen der Werte einer Form für den G-Code. Das Fenster
 * vergleicht; benutzt werden weiter seine Werte. Je Art höchstens ein Vergleich pro Sekunde (der G-Code löst jede Form auf).
 */
import { checkImport, importInApp } from "./importers/importRust.ts";

const last = new Map<string, number>();

/** job = Auftrag wie `cutdata::Job` (mit op), want = Ergebnis des Fensters */
export function checkCutData(job: { op: string } & Record<string, unknown>, want: unknown) {
  if (!importInApp()) return;
  const now = Date.now();
  if (now - (last.get(job.op) ?? -Infinity) < 1000) return;
  last.set(job.op, now);
  try {
    checkImport("cut_data_check", { job: JSON.parse(JSON.stringify(job)) }, JSON.parse(JSON.stringify(want ?? null)));
  } catch { /* nicht als JSON darstellbar */ }
}
