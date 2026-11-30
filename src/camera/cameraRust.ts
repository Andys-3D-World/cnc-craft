/**
 * KAMERA-MATHEMATIK GEGEN RUST PRÜFEN (src-tauri/src/cameramath.rs)
 *
 * Homographie und Viereck-Prüfung beim Speichern der Ausrichtung, Positionen und G-Code der Kreuze beim Brennen rechnet
 * Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Gespeichert und gebrannt wird weiter das TypeScript-Ergebnis.
 * Die Zusammenfassungen hier nutzt auch der Test (tests/cameraRust.test.ts).
 */
import { checkImport, importInApp, readInRust } from "../importers/importRust.ts";
import { applyH, goodQuad, homography, markGcode, markPositions, toNorm, fromNorm, distort, undistort } from "./cameraMath.ts";

type P2 = [number, number];

export function homographySummary(src: P2[], dst: P2[]) {
  const H = homography(src, dst);
  return { H, back: H ? src.map(([x, y]) => applyH(H, x, y)) : null, goodSrc: goodQuad(src), goodDst: goodQuad(dst) };
}
export function marksSummary(bedW: number, bedH: number, points: P2[], power: number, speed: number, size: number, sMax: number, dynamic: boolean) {
  return { points: markPositions(bedW, bedH), gcode: markGcode(points, power, speed, size, sMax, dynamic) };
}
export function lensSummary(pts: P2[], ar: number, k1: number) {
  return pts.map(([u, v]) => {
    const n = toNorm(u, v, ar), d = distort(n[0], n[1], k1), un = undistort(d[0], d[1], k1);
    return { norm: n, dist: d, undist: un, back: fromNorm(un[0], un[1], ar) };
  });
}

/** Auftrag wie `cameramath::Job` in Rust; `want` = Zusammenfassung des TypeScript-Ergebnisses */
export function checkCamera(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("camera_check", { job }, want);
}

/** Rechnen: in der App Rust (cameramath.rs, camera_check), sonst das Fenster (ts); usable prüft Rusts Antwort */
export async function calcCamera<R>(job: Record<string, unknown> & { op: string }, ts: () => R, usable: (r: R) => boolean): Promise<R> {
  if (!importInApp()) return ts();
  return readInRust<R>("camera_check", { job: JSON.parse(JSON.stringify(job)) }, ts, { usable });
}
