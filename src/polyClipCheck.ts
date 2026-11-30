/**
 * POLYGONE VERKNÜPFEN IN RUST (polyclip.rs als WebAssembly)
 *
 * Fast alle Generatoren rechnen mit polygon-clipping (union, intersection, xor, difference). Beim Start werden die vier
 * Funktionen der Bibliothek einmal umhüllt: jeder Aufruf geht sofort an Rust (dieselbe Datei wie in der App, als
 * WebAssembly – wasm/rustNow.ts), die Koordinaten bitgenau als Rohdaten (polyClipRust.ts). Ohne WebAssembly, bei einer
 * Eingabe, die Rust nicht lesen kann, oder wenn Rust ablehnt, rechnet polygon-clipping wie bisher – auch derselbe Fehler
 * kommt dann von dort. Dass beide gleich rechnen, zeigen die Zwillings-Tests (polyclip-Fälle, auch im WebAssembly-Bau).
 */
import polygonClipping from "polygon-clipping";
import { polyClipBody, type ClipOp, type ClipResult } from "./polyClipRust.ts";
import { rustNowRaw } from "./wasm/rustNow.ts";

let installed = false;

/** Ergebnis von Rust für einen Aufruf, oder undefined (dann rechnet polygon-clipping) */
export function clipInRust(op: ClipOp, geoms: unknown[]): unknown {
  const body = polyClipBody([{ op, geoms }]);   // vorher: wer aufruft, darf die Eingabe danach ändern
  if (!body) return undefined;
  const r = rustNowRaw<ClipResult[]>("polyclip", body);
  const one = Array.isArray(r) && r.length === 1 ? r[0] : null;
  return one && "ok" in one && Array.isArray(one.ok) ? one.ok : undefined;
}

export function installPolyClipCheck() {
  if (installed) return;
  installed = true;
  const pc = polygonClipping as unknown as Record<ClipOp, (...g: unknown[]) => unknown>;
  for (const op of ["union", "intersection", "xor", "difference"] as ClipOp[]) {
    const orig = pc[op];
    pc[op] = (...geoms: unknown[]) => {
      const r = clipInRust(op, geoms);
      return r !== undefined ? r : orig(...geoms);
    };
  }
}
