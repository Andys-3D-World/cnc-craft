/**
 * KAMERA-MATHEMATIK IN RUST (src-tauri/src/cameramath.rs, als WebAssembly)
 *
 * Was gespeichert und gebrannt wird – die Abbildung beim Speichern der Ausrichtung und der G-Code der Kreuze –, rechnet
 * nur Rust. Ohne brauchbare Antwort gibt es einen Fehler: dann wird nichts gespeichert und nichts gebrannt.
 * Das Fenster rechnet die Abbildung nur noch zum Zeichnen der Vorschau. Die Zusammenfassungen nutzt der Test
 * (tests/cameraRust.test.ts).
 */
import { rustOnly } from "../wasm/rustNow.ts";
import { applyH, goodQuad, homography, toNorm, fromNorm, distort, undistort } from "./cameraMath.ts";

type P2 = [number, number];

export function homographySummary(src: P2[], dst: P2[]) {
  const H = homography(src, dst);
  return { H, back: H ? src.map(([x, y]) => applyH(H, x, y)) : null, goodSrc: goodQuad(src), goodDst: goodQuad(dst) };
}
export function lensSummary(pts: P2[], ar: number, k1: number) {
  return pts.map(([u, v]) => {
    const n = toNorm(u, v, ar), d = distort(n[0], n[1], k1), un = undistort(d[0], d[1], k1);
    return { norm: n, dist: d, undist: un, back: fromNorm(un[0], un[1], ar) };
  });
}

/** Rechnen nur in Rust (cameramath.rs, camera_check als WebAssembly); usable prüft Rusts Antwort, sonst ein Fehler */
export function calcCamera<R>(job: Record<string, unknown> & { op: string }, usable: (r: R) => boolean): R {
  return rustOnly<R>("camera_check", { job: JSON.parse(JSON.stringify(job)) }, "camera " + job.op, (r: unknown) => r, usable);
}
