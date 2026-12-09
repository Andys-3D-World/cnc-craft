/**
 * KAMERA-OFFSET IN RUST (src-tauri/src/cameraoffset.rs)
 *
 * Alles rund um Kamera-Offset und Fadenkreuz rechnet nur Rust: Messen, Versatz prüfen, der Nullpunkt-Befehl, der Fahrplan
 * („Nullpunkt mit der Kamera anfahren“, drivePlanInRust), „angekommen?“, Sperrgrund, Fadenkreuz im Bild. Ohne Antwort gilt
 * das Sichere: kein Plan (nichts fährt), Offset „nicht eingestellt“, gesperrt. Rust schickt selbst nichts an die Maschine.
 */

/** Sofort in Rust (cameraoffset.rs als WebAssembly, Aufruf [Name, Argumente …]); ohne Antwort ein Fehler */
export function camNow<T>(call: unknown[]): T {
  const c: unknown[] = JSON.parse(JSON.stringify(call));
  return rustOnly("camera_offset_check", { calls: [c] }, String(call[0]), (r: unknown) => (Array.isArray(r) && r.length === 1 ? r[0] : undefined), (x: unknown) => x !== undefined);
}
import { importInApp, readInRust } from "../importers/importRust";
import { rustNowReady, rustOnly } from "../wasm/rustNow";
import { type DrivePlan, type Offset } from "./cameraOffset";

const num = (x: unknown): x is number => typeof x === "number" && Number.isFinite(x);
const xyOk = (r: any) => !!r && num(r.x) && num(r.y);
/** Rust, und ohne brauchbare Antwort `none` */
function camOr<T>(call: unknown[], none: T, ok: (r: any) => boolean): T {
  try {
    const r = camNow<unknown>(call);
    if (ok(r)) return r as T;
  } catch { /* unten */ }
  console.warn(`camera ${String(call[0])}: no usable answer from Rust (WebAssembly)`);
  return none;
}

/** Fadenkreuz-Mitte im Bild (−0,5 … 0,5); ohne Antwort die Bildmitte */
export const clampCentre = (v: unknown): number => camOr(["clampCentre", v ?? null], 0, r => num(r) && r >= -0.5 && r <= 0.5);
/** Offset aus Eingabe oder Datei: Zahl oder null (= nicht eingestellt); ohne Antwort null – dann muss neu gemessen werden */
export const parseOffsetValue = (v: unknown): number | null => camOr(["parseOffsetValue", v ?? null], null, r => r === null || num(r));
/** Warum gerade kein Nullpunkt mit der Kamera gesetzt werden darf ("" = es darf); ohne Antwort gesperrt */
export const zeroBlockReason = (m: { connected: boolean; protocol: string; jobActive: boolean; state: string; otherBusy: boolean }): string =>
  camOr(["zeroBlockReason", m], "noRust", r => typeof r === "string");
/** Fadenkreuz → Bildschirm-Punkt in der Anzeige; ohne Antwort null (dann wird es nicht gezeichnet) */
export const crosshairToPixel = (cx: number, cy: number, viewW: number, viewH: number, imgW: number, imgH: number, rot180: boolean, mirror: boolean) =>
  camOr<{ x: number; y: number } | null>(["crosshairToPixel", cx, cy, viewW, viewH, imgW, imgH, rot180, mirror], null, xyOk);
/** Klick in der Anzeige → gespeicherte Mitte; ohne Antwort null (dann bleibt sie, wo sie war) */
export const pixelToCrosshair = (px: number, py: number, viewW: number, viewH: number, imgW: number, imgH: number, rot180: boolean, mirror: boolean) =>
  camOr<{ x: number; y: number } | null>(["pixelToCrosshair", px, py, viewW, viewH, imgW, imgH, rot180, mirror], null,
    r => xyOk(r) && Math.abs(r.x) <= 0.5 && Math.abs(r.y) <= 0.5);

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
