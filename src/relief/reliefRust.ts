/**
 * RELIEF IN RUST (relief.rs)
 *
 * Der Auftrag als Rohdaten (Kopf als JSON, Grauwerte als f32). In der App baut Rust das Relief (relief_build) und schickt
 * Kopf, Höhenfeld und Netz als Rohdaten (reliefFromRaw); ohne Rust baut es das Fenster im Worker. Die Zusammenfassung
 * (Maße, Lage, flach, Prüfsummen über die f32-Bits von Feld und Fläche) nutzt der Zwillings-Test. Läuft auch in den Tests.
 */
import { fieldRange } from "./heightField.ts";
import type { ReliefBuilt, ReliefJob } from "./reliefBuild.ts";

/** FNV-1a, 32 bit, über die Bytes (f32 little-endian) */
export function f32Hash(v: Float32Array): number {
  const b = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 0x01000193) >>> 0;
  return h;
}

export function reliefSummary(r: ReliefBuilt) {
  const f = r.field;
  return { nx: f.nx, ny: f.ny, w: f.w, h: f.h, x0: r.x0, y0: r.y0, flat: r.flat, z: f32Hash(f.z), pos: f32Hash(r.pos), low: fieldRange(f) };
}

export function reliefBody(job: ReliefJob): Uint8Array {
  const head = job.kind === "image"
    ? { kind: "image", sw: job.sw, sh: job.sh, image: job.opts }
    : { kind: "vector", loops: job.loops, vector: job.opts };
  const h = new TextEncoder().encode(JSON.stringify(head));
  const gray = job.kind === "image" ? job.gray : new Float32Array(0);
  const out = new Uint8Array(4 + h.length + gray.length * 4);
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  out.set(new Uint8Array(gray.buffer, gray.byteOffset, gray.length * 4), 4 + h.length);
  return out;
}

/** Antwort von relief_build lesen (Aufbau siehe relief.rs build_raw); leer = kein Relief, kaputt = Fehler */
export function reliefFromRaw(buf: ArrayBuffer): ReliefBuilt | null {
  if (buf.byteLength === 0) return null;
  const n = new DataView(buf).getUint32(0, true);
  if (n % 4 || 4 + n > buf.byteLength || (buf.byteLength - 4 - n) % 4) throw new Error("relief_build: broken answer");
  const h = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, n)));
  const all = new Float32Array(buf, 4 + n);
  const cells = h.nx * h.ny;
  if (!(cells > 0) || all.length < cells || (all.length - cells) % 9) throw new Error("relief_build: broken answer");
  return { field: { nx: h.nx, ny: h.ny, w: h.w, h: h.h, z: all.slice(0, cells) }, pos: all.slice(cells), x0: h.x0, y0: h.y0, flat: !!h.flat };
}
