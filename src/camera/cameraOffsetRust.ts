/**
 * KAMERA-OFFSET IN RUST (src-tauri/src/cameraoffset.rs)
 *
 * Die Fahrt „Nullpunkt mit der Kamera anfahren“ plant in der App Rust (drivePlanInRust); gefahren wird nach seinem Plan.
 * Ohne Rust oder wenn Rust scheitert, plant das Fenster (cameraOffset.ts). Rust schickt selbst nichts an die Maschine.
 * Die übrigen Rechnungen (Messen, Vorschau im Fenster) vergleicht Rust weiter nur (checkCamera), sie fahren nicht.
 */
import { checkImport, importInApp, readInRust } from "../importers/importRust";
import { drivePlan, type DrivePlan, type Offset } from "./cameraOffset";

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

/** Fahrt planen: in der App Rust (camera_offset_check, Aufruf drivePlan), sonst das Fenster */
export async function drivePlanInRust(off: Offset, mpos: readonly number[], wpos: readonly number[], safeZ: number, topZ: number | null,
  bed: { w: number; h: number }, feed: number): Promise<DrivePlan> {
  const ts = () => drivePlan(off, mpos, wpos, safeZ, topZ, bed, feed);
  if (!importInApp()) return ts();
  const call = JSON.parse(JSON.stringify(["drivePlan", off, mpos, wpos, safeZ, topZ, bed, feed]));
  const r = await readInRust<[DrivePlan] | null>("camera_offset_check", { calls: [call] }, () => null, {
    usable: x => Array.isArray(x) && x.length === 1 && !!x[0] && typeof x[0].moveCmd === "string" && typeof x[0].zeroCmd === "string"
      && typeof x[0].liftCmd === "string" && Array.isArray(x[0].outside) && Number.isFinite(x[0].liftTo) && Array.isArray(x[0].target)
      // Z fährt vor der Fahrt nur hoch, nie runter (Sicherheitsregel) – sonst gilt der Plan des Fensters
      && x[0].liftTo >= mpos[2] - 1e-6
  });
  return r ? r[0] : ts();
}
