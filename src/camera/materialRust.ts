/**
 * MATERIAL ERKENNEN IN RUST (src-tauri/src/materialdetect.rs)
 *
 * Nach „Material erkennen“ rechnet in der App Rust (detectInRust); seine Antwort (Platte und Löcher als Lauflängen, Ecken,
 * Anteil, Schwelle) wird wieder zum Ergebnis. Ohne Rust erkennt das Fenster. Die Bilder gehen als rohe RGBA-Bytes hin
 * (erst das Bild mit Material, dann das leere Bett), der Auftrag im Kopf „job“.
 */
import { importInApp, readInRust } from "../importers/importRust.ts";
import { detectMaterial, type DetectResult, type Img } from "./materialDetect.ts";

/** Maske als Lauflängen: abwechselnd 0 und 1, beginnt mit 0 */
export function maskRuns(m: Uint8Array): number[] {
  const runs: number[] = [];
  let cur = 0, n = 0;
  for (let i = 0; i < m.length; i++) {
    const v = m[i] ? 1 : 0;
    if (v === cur) { n++; continue; }
    runs.push(n); cur = v; n = 1;
  }
  runs.push(n);
  return runs;
}

export function detectSummary(r: DetectResult | null) {
  if (!r) return null;
  return { w: r.w, h: r.h, plate: maskRuns(r.plate), holes: maskRuns(r.holes), corners: r.corners.map(p => ({ x: p.x, y: p.y })),
    coverage: r.coverage, holeCount: r.holeCount, threshold: r.threshold, usedRef: r.usedRef };
}

export function detectJob(cur: Img, ref: Img | null, mmPerPx: number, sensitivity: number, minHoleMm2: number) {
  return { w: cur.w, h: cur.h, hasRef: !!ref, mmPerPx, sensitivity, minHoleMm2 };
}

/** Lauflängen (abwechselnd 0 und 1, beginnt mit 0) wieder zur Maske; null = passt nicht zur Größe */
export function runsToMask(runs: number[], n: number): Uint8Array | null {
  const m = new Uint8Array(n);
  let at = 0, v = 0;
  for (const r of runs) {
    if (!Number.isInteger(r) || r < 0 || at + r > n) return null;
    if (v) m.fill(1, at, at + r);
    at += r; v = 1 - v;
  }
  return at === n ? m : null;
}

/** Antwort von material_detect_check (detectSummary) wieder als Ergebnis; null = passt nicht */
export function detectFromSummary(x: any): DetectResult | null {
  if (!x || !Number.isInteger(x.w) || !Number.isInteger(x.h) || !Array.isArray(x.corners)) return null;
  const plate = runsToMask(x.plate, x.w * x.h), holes = runsToMask(x.holes, x.w * x.h);
  if (!plate || !holes || ![x.coverage, x.holeCount, x.threshold].every(Number.isFinite)) return null;
  return { w: x.w, h: x.h, plate, holes, corners: x.corners.map((p: any) => ({ x: p.x, y: p.y })), coverage: x.coverage, holeCount: x.holeCount, threshold: x.threshold, usedRef: !!x.usedRef };
}

/** Material erkennen: in der App über die Brücke (materialdetect.rs), sonst dieselbe Rust-Datei als WebAssembly (materialDetect.ts) */
export async function detectInRust(cur: Img, ref: Img | null, mmPerPx: number, sensitivity: number, minHoleMm2: number): Promise<DetectResult | null> {
  const ts = () => detectMaterial(cur, ref, mmPerPx, sensitivity, minHoleMm2);
  if (!importInApp() || (ref && (ref.w !== cur.w || ref.h !== cur.h))) return ts();
  const n = cur.w * cur.h * 4, body = new Uint8Array(ref ? 2 * n : n);
  body.set(cur.data.subarray(0, n), 0);
  if (ref) body.set(ref.data.subarray(0, n), n);
  const got = await readInRust<any>("material_detect_check", body, () => "window",
    { headers: { job: JSON.stringify(detectJob(cur, ref, mmPerPx, sensitivity, minHoleMm2)) }, usable: x => x === "window" || !!detectFromSummary(x) });
  return got === "window" ? ts() : detectFromSummary(got);
}

