/**
 * KAMERA-OFFSET IN RUST (src-tauri/src/cameraoffset.rs)
 *
 * Die Fahrt „Nullpunkt mit der Kamera anfahren“ plant in der App Rust (drivePlanInRust); gefahren wird nach seinem Plan.
 * Ohne Rust oder wenn Rust scheitert, plant das Fenster (cameraOffset.ts). Rust schickt selbst nichts an die Maschine.
 * Mit Rust im Fenster (WebAssembly) rechnen Rust und das Fenster sofort beide (camNow): Messen, Versatz prüfen, der
 * Nullpunkt-Befehl, der Fahrplan, „angekommen?“ – Rusts Antwort gilt nur, wenn sie gleich ist. checkCamera bleibt für
 * den Fall ohne WebAssembly (dann vergleicht Rust in der App später).
 */

/** Sofort in Rust (cameraoffset.rs als WebAssembly, Aufruf [Name, Argumente …]); ohne Antwort ein Fehler */
export function camNow<T>(call: unknown[]): T {
  const c: unknown[] = JSON.parse(JSON.stringify(call));
  return rustOnly("camera_offset_check", { calls: [c] }, String(call[0]), (r: unknown) => (Array.isArray(r) && r.length === 1 ? r[0] : undefined), (x: unknown) => x !== undefined);
}
import { checkImport, importInApp, readInRust } from "../importers/importRust";
import { rustNowReady, rustOnly } from "../wasm/rustNow";
import { type DrivePlan, type Offset } from "./cameraOffset";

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

/**
 * Darf der Plan gefahren werden? Vollständig, und Z fährt vor der Fahrt nur hoch, nie runter (Sicherheitsregel:
 * automatisch geht Z nur nach oben) – sonst wird nicht gefahren.
 */
export function drivePlanSafe(p: any, mpos: readonly number[]): p is DrivePlan {
  return !!p && typeof p.moveCmd === "string" && typeof p.zeroCmd === "string" && typeof p.liftCmd === "string" && Array.isArray(p.outside)
    && Number.isFinite(p.liftTo) && Array.isArray(p.target) && p.liftTo >= mpos[2] - 1e-6;
}

/**
 * Fahrt planen – nur Rust (cameraoffset.rs): sofort als WebAssembly, ohne sie in der App über die Brücke. Wirft, wenn
 * kein sicherer Plan da ist (dann fährt nichts).
 */
export async function drivePlanInRust(off: Offset, mpos: readonly number[], wpos: readonly number[], safeZ: number, topZ: number | null,
  bed: { w: number; h: number }, feed: number): Promise<DrivePlan> {
  const call = JSON.parse(JSON.stringify(["drivePlan", off, mpos, wpos, safeZ, topZ, bed, feed]));
  let plan: unknown = null;
  if (rustNowReady()) plan = camNow<DrivePlan>(call);
  else if (importInApp()) {
    const r = await readInRust<[DrivePlan] | null>("camera_offset_check", { calls: [call] }, () => null, { usable: x => Array.isArray(x) && x.length === 1 });
    plan = r ? r[0] : null;
  }
  if (!drivePlanSafe(plan, mpos)) throw new Error("camera drive: no safe plan from Rust – not driving");
  return plan;
}
