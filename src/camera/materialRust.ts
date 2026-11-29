/**
 * MATERIAL ERKENNEN GEGEN RUST PRÜFEN (src-tauri/src/materialdetect.rs)
 *
 * Nach „Material erkennen“ rechnet Rust dasselbe Bild im Hintergrund ein zweites Mal; das Fenster vergleicht Platte und
 * Löcher (als Lauflängen), Ecken, Anteil, Schwelle. Übernommen wird weiter das TypeScript-Ergebnis. Die Bilder gehen als
 * rohe RGBA-Bytes hin (erst das Bild mit Material, dann das leere Bett), der Auftrag im Kopf „job“.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import type { DetectResult, Img } from "./materialDetect.ts";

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

export function checkMaterial(cur: Img, ref: Img | null, mmPerPx: number, sensitivity: number, minHoleMm2: number, res: DetectResult | null) {
  if (!importInApp() || (ref && (ref.w !== cur.w || ref.h !== cur.h))) return;
  const n = cur.w * cur.h * 4, body = new Uint8Array(ref ? 2 * n : n);
  body.set(cur.data.subarray(0, n), 0);
  if (ref) body.set(ref.data.subarray(0, n), n);
  checkImport("material_detect_check", body, detectSummary(res), { job: JSON.stringify(detectJob(cur, ref, mmPerPx, sensitivity, minHoleMm2)) });
}
