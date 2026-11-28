/**
 * POLYGONE VERKNÜPFEN: STICHPROBE FÜR DEN RUST-ZWILLING
 *
 * Fast alle Generatoren rechnen mit polygon-clipping (union, intersection, xor, difference). In der App schaut dieses
 * Modul höchstens alle 3 Sekunden einem Aufruf zu (bis 20 000 Punkte): dieselbe Eingabe geht im Hintergrund an Rust
 * (src-tauri/src/polyclip.rs), das Ergebnis wird verglichen. Eine Abweichung steht nur in der Konsole und beim
 * Entwickeln im Terminal. Die Generatoren bekommen immer das Ergebnis von polygon-clipping – unverändert, auch einen
 * Fehler. Dafür werden die vier Funktionen der Bibliothek einmal beim Start umhüllt.
 * Vorschau im Browser und Tests: ohne Rust, nichts wird umhüllt.
 */
import polygonClipping from "polygon-clipping";
import { checkImport, importInApp } from "./importers/importRust.ts";
import { clipError, clipPoints, polyClipBody, type ClipOp } from "./polyClipRust.ts";

const GAP_MS = 3000;
const MAX_POINTS = 20000;
let installed = false;
let last = -Infinity;

export function installPolyClipCheck() {
  if (installed || !importInApp()) return;
  installed = true;
  const pc = polygonClipping as unknown as Record<ClipOp, (...g: unknown[]) => unknown>;
  for (const op of ["union", "intersection", "xor", "difference"] as ClipOp[]) {
    const orig = pc[op];
    pc[op] = (...geoms: unknown[]) => {
      const now = performance.now();
      if (now - last < GAP_MS) return orig(...geoms);
      const n = clipPoints(geoms);
      if (n < 0 || n > MAX_POINTS) return orig(...geoms);
      last = now;
      const body = polyClipBody([{ op, geoms }]);   // vorher: wer aufruft, darf die Eingabe danach ändern
      let res: unknown;
      try {
        res = orig(...geoms);
      } catch (e) {
        if (body) checkImport("polyclip_check", body, [{ err: clipError(e) }]);
        throw e;
      }
      if (body) checkImport("polyclip_check", body, [{ ok: JSON.parse(JSON.stringify(res)) }]);
      return res;
    };
  }
}
