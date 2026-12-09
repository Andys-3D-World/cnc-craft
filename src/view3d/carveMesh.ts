/**
 * FRÄSERGEBNIS ALS NETZ aus Rust (src-wasm/carvemesh.rs, carvescene.rs): Eckpunkte aus dem Höhenraster, Dreiecke über
 * eine Nummernliste (spart viel Speicher). Ebene Flächen werden zu großen Rechtecken zusammengefasst, schräge Wände laufen
 * glatt statt als Sägezahn, durchgefräste Stellen bleiben offen. Eine eigene TypeScript-Rechnung gibt es nicht mehr.
 */

import { rustNowBin } from "../wasm/rustNow.ts";

export interface CarveSurface {
  /** je Eckpunkt 8 Werte: x, y, z, Normale x, y, z, Bild u, v */
  data: Float32Array;
  index: Uint32Array;
}

/**
 * Netz aus Rust (WebAssembly, src-wasm/carvemesh.rs). smooth = Rand von Löchern, Taschen und Konturen glätten
 * (wie die Simulation): die Punkte an einer Stufe rücken auf eine glatte Kante, die Wände bekommen eigenes Licht.
 * null = Rust nicht da oder gescheitert.
 */
export function carveSurfaceRust(H: Float32Array, nx: number, ny: number, X0: number, Y0: number, cs: number, T: number, smooth = true,
  cyl?: { r: number; shift: number }): CarveSurface | null {
  // cyl: rundes Teil – Rust wickelt das Netz um die Achse x (y = Bogen auf dem Radius, Oberkante T = Radius)
  const head = new TextEncoder().encode(JSON.stringify({ nx, ny, x0: X0, y0: Y0, cs, t: T, smooth, ...(cyl ? { cyl: cyl.r, shift: cyl.shift } : {}) }));
  const buf = new Uint8Array(4 + head.length + nx * ny * 4);
  new DataView(buf.buffer).setUint32(0, head.length, true);
  buf.set(head, 4);
  // Höhen als f32 (little endian wie WebAssembly)
  const hb = new Uint8Array(H.buffer, H.byteOffset, nx * ny * 4);
  buf.set(hb, 4 + head.length);
  const r = rustNowBin("carve_surface", buf);
  if (!r || !(r.head?.verts >= 0) || !(r.head?.n >= 0) || r.body.byteLength !== (r.head.verts * 8 + r.head.n) * 4) return null;
  return { data: new Float32Array(r.body, 0, r.head.verts * 8), index: new Uint32Array(r.body, r.head.verts * 32, r.head.n) };
}

/** ganzes Fräsergebnis aus Rust (src-wasm/carvescene.rs): Oberfläche + a (flach: Unterseite, rund: Stirnseiten) + b (flach: Seiten);
 * uvmm = Größe der Abwicklung in mm (rund) */
export interface CarveSceneRust extends CarveSurface { a: Float32Array; b: Float32Array; uvmm: [number, number] }

/**
 * Fräsergebnis für die 3D-Ansicht in einem Rust-Aufruf: Mittelwerte bei sehr feinem Raster, beim runden Teil die Tiefe an
 * jeder Stelle der Abwicklung, Oberfläche mit glattem Rand, Unterseite und Seiten bzw. Stirnseiten (Dreiecke, je Ecke x, y, z).
 * part: { t } = ebene Platte mit dieser Dicke, { d } = rundes Teil mit diesem Durchmesser. null = Rust nicht da
 */
export function carveSceneRust(r: { h: Float32Array; nx: number; ny: number; x0: number; y0: number; cell: number },
  part: { t: number } | { d: number }): CarveSceneRust | null {
  const head = new TextEncoder().encode(JSON.stringify({ kind: "d" in part ? "cyl" : "flat", nx: r.nx, ny: r.ny, x0: r.x0, y0: r.y0, cell: r.cell, ...part }));
  const buf = new Uint8Array(4 + head.length + r.nx * r.ny * 4);
  new DataView(buf.buffer).setUint32(0, head.length, true);
  buf.set(head, 4);
  buf.set(new Uint8Array(r.h.buffer, r.h.byteOffset, r.nx * r.ny * 4), 4 + head.length);
  const res = rustNowBin("carve_scene", buf);
  const hd = res?.head;
  if (!res || !(hd?.verts >= 0) || !(hd?.n >= 0) || !(hd?.a >= 0) || !(hd?.b >= 0)
    || res.body.byteLength !== (hd.verts * 8 + hd.n + hd.a + hd.b) * 4) return null;
  let o = 0;
  const f32 = (n: number) => { const v = new Float32Array(res.body, o, n); o += n * 4; return v; };
  const data = f32(hd.verts * 8);
  const index = new Uint32Array(res.body, o, hd.n); o += hd.n * 4;
  return { data, index, a: f32(hd.a), b: f32(hd.b), uvmm: hd.uvmm };
}
