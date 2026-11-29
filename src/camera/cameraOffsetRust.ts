/**
 * KAMERA-OFFSET IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (src-tauri/src/cameraoffset.rs)
 *
 * Gefahren und gesendet wird immer, was cameraOffset.ts im Fenster geplant hat. Erst danach rechnet Rust dieselben Aufrufe
 * im Hintergrund nach; das Fenster wartet nicht auf die Antwort, und Rust schickt nichts an die Maschine. Eine Abweichung
 * steht nur in der Konsole. Vorschau im Browser und Tests: nichts wird geprüft.
 */
import { checkImport, importInApp } from "../importers/importRust";

/** [Aufruf, Ergebnis des Fensters] – Aufruf = [Name, Argumente …] wie in tests/cameraOffsetRust.test.ts */
export function checkCamera(...pairs: [unknown[], unknown][]) {
  if (!importInApp() || !pairs.length) return;
  // so, wie es über JSON ankommt (Lagen sind eigene Kopien, falls der Zustand sich gleich ändert)
  const json = (v: unknown) => JSON.parse(JSON.stringify(v === undefined ? null : v));
  checkImport("camera_offset_check", { calls: pairs.map(p => json(p[0])) }, pairs.map(p => json(p[1])));
}

/** die Einstellungen, die topZFromSettings liest */
export function topZSettings(s: { get(k: string): string | undefined }): Record<string, string> {
  const out: Record<string, string> = {};
  for (const k of ["$22", "$23", "$27"]) { const v = s.get(k); if (typeof v === "string") out[k] = v; }
  return out;
}
