/**
 * FRÄSERGEBNIS ALS NETZ: Eckpunkte aus dem Höhenraster, Dreiecke über eine Nummernliste (spart viel Speicher).
 * Ebene Flächen werden zu großen Rechtecken zusammengefasst – so bleibt die Grafikkarte auch bei Millionen Zellen entspannt.
 * Scharfe Kanten: jedes Viereck wird an der Diagonale geteilt, deren Ecken ähnlich hoch sind – so läuft eine schräg
 * liegende Wand glatt statt als Sägezahn. Durchgefräst: nur Dreiecke, die ganz im Durchbruch liegen, fehlen.
 * Nur Rechnen, keine Oberfläche (läuft in den Tests).
 */

import { rustNowBin } from "../wasm/rustNow.ts";

export interface CarveSurface {
  /** je Eckpunkt 8 Werte: x, y, z, Normale x, y, z, Bild u, v */
  data: Float32Array;
  index: Uint32Array;
}

/** true = Diagonale von Ecke 00 nach 11, false = von 10 nach 01 */
export function diagonal00to11(h00: number, h10: number, h01: number, h11: number): boolean {
  return Math.abs(h00 - h11) <= Math.abs(h10 - h01);
}

/**
 * @param H  Höhe je Eckpunkt (0 = Oberkante, nie tiefer als −T), H[j * nx + i]
 * @param X0,Y0  Lage des ersten Eckpunkts, cs = Abstand
 * @param T  Materialdicke; Oberkante liegt bei z = T
 */
export function carveSurface(H: Float32Array, nx: number, ny: number, X0: number, Y0: number, cs: number, T: number): CarveSurface {
  const at = (i: number, j: number) => H[(j < 0 ? 0 : j >= ny ? ny - 1 : j) * nx + (i < 0 ? 0 : i >= nx ? nx - 1 : i)];
  // Punkt liegt in der Ebene: alle vier Nachbarn gleich hoch
  const level = new Uint8Array(nx * ny);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const v = H[j * nx + i];
    if (at(i - 1, j) === v && at(i + 1, j) === v && at(i, j - 1) === v && at(i, j + 1) === v) level[j * nx + i] = 1;
  }
  const flatCell = (i: number, j: number) => {
    const a = j * nx + i;
    return level[a] && level[a + 1] && level[a + nx] && level[a + nx + 1] && H[a] === H[a + 1] && H[a] === H[a + nx];
  };
  const gone = -T + 1e-3;
  let index = new Uint32Array(Math.max(1024, nx * 12));
  let n = 0;
  const tri = (a: number, b: number, c: number) => {
    if (H[a] <= gone && H[b] <= gone && H[c] <= gone) return;   // durchgefräst: offen
    if (n + 3 > index.length) { const g = new Uint32Array(index.length * 2); g.set(index); index = g; }
    index[n++] = a; index[n++] = b; index[n++] = c;
  };
  const done = new Uint8Array(nx * ny);
  // Punkte, an denen Dreiecke ansetzen (Ecken unebener Zellen und der Rechtecke)
  const hit = new Uint8Array(nx * ny);
  const rects: number[] = [];
  for (let j = 0; j + 1 < ny; j++) for (let i = 0; i + 1 < nx; i++) {
    if (done[j * nx + i]) continue;
    if (!flatCell(i, j)) {
      const a = j * nx + i, b = a + 1, c = a + nx, d = c + 1;   // a = 00, b = 10, c = 01, d = 11
      hit[a] = hit[b] = hit[c] = hit[d] = 1;
      if (diagonal00to11(H[a], H[b], H[c], H[d])) { tri(a, b, d); tri(a, d, c); }
      else { tri(a, b, c); tri(b, d, c); }
      continue;
    }
    // ebene Fläche: so großes Rechteck wie möglich (zwei Dreiecke statt Tausende)
    const v = H[j * nx + i];
    let w = 1;
    while (i + w + 1 < nx && !done[j * nx + i + w] && flatCell(i + w, j) && H[j * nx + i + w] === v) w++;
    let h = 1;
    for (; j + h + 1 < ny; h++) {
      let ok = true;
      for (let q = 0; q < w; q++) {
        const id = (j + h) * nx + i + q;
        if (done[id] || !flatCell(i + q, j + h) || H[id] !== v) { ok = false; break; }
      }
      if (!ok) break;
    }
    for (let b = 0; b < h; b++) done.fill(1, (j + b) * nx + i, (j + b) * nx + i + w);
    const a = j * nx + i;
    hit[a] = hit[a + w] = hit[a + h * nx] = hit[a + h * nx + w] = 1;
    rects.push(i, j, w, h);
  }
  // Rechtecke erst jetzt: jedes nimmt die Randpunkte mit, an denen ein Nachbar (Zelle, anderes Rechteck) eine Ecke hat.
  // Nur zwei große Dreiecke ließen an diesen „T-Stößen“ haarfeine Spalten (dunkle Linien quer übers Holz)
  const p = (x: number, y: number) => y * nx + x;
  for (let k = 0; k < rects.length; k += 4) {
    const i = rects[k], j = rects[k + 1], w = rects[k + 2], h = rects[k + 3];
    const bottom: number[] = [], top: number[] = [], left: number[] = [], right: number[] = [];
    for (let q = 0; q <= w; q++) { if (hit[p(i + q, j)]) bottom.push(p(i + q, j)); if (hit[p(i + q, j + h)]) top.push(p(i + q, j + h)); }
    for (let r = 0; r <= h; r++) { if (hit[p(i, j + r)]) left.push(p(i, j + r)); if (hit[p(i + w, j + r)]) right.push(p(i + w, j + r)); }
    const a = p(i, j);
    if (bottom.length === 2 && top.length === 2 && left.length === 2 && right.length === 2) {
      tri(a, a + w, a + h * nx + w); tri(a, a + h * nx + w, a + h * nx);
    } else if (w >= 2 && h >= 2) {
      // Fächer um einen Rasterpunkt in der Mitte über alle Randpunkte
      const c = p(i + (w >> 1), j + (h >> 1));
      const ring = [...bottom.slice(0, -1), ...right.slice(0, -1), ...top.slice(1).reverse(), ...left.slice(1).reverse()];
      ring.push(ring[0]);
      for (let e = 0; e + 1 < ring.length; e++) tri(c, ring[e], ring[e + 1]);
    } else if (h === 1) {
      // eine Zelle hoch: Reißverschluss zwischen unterer und oberer Kante
      let s = 0, u = 0;
      while (s + 1 < bottom.length || u + 1 < top.length) {
        if (u + 1 >= top.length || (s + 1 < bottom.length && bottom[s + 1] % nx <= top[u + 1] % nx)) { tri(bottom[s], bottom[s + 1], top[u]); s++; }
        else { tri(bottom[s], top[u + 1], top[u]); u++; }
      }
    } else {
      // eine Zelle breit: Reißverschluss zwischen linker und rechter Kante
      let s = 0, u = 0;
      while (s + 1 < left.length || u + 1 < right.length) {
        if (s + 1 >= left.length || (u + 1 < right.length && Math.floor(right[u + 1] / nx) <= Math.floor(left[s + 1] / nx))) { tri(left[s], right[u], right[u + 1]); u++; }
        else { tri(left[s], right[u], left[s + 1]); s++; }
      }
    }
  }
  // nur benutzte Punkte in die Liste
  const map = new Int32Array(nx * ny).fill(-1);
  let used = 0;
  for (let k = 0; k < n; k++) { const q = index[k]; if (map[q] < 0) map[q] = used++; index[k] = map[q]; }
  const data = new Float32Array(used * 8);
  for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) {
    const m = map[j * nx + i];
    if (m < 0) continue;
    const dx = (at(i + 1, j) - at(i - 1, j)) / (2 * cs), dy = (at(i, j + 1) - at(i, j - 1)) / (2 * cs);
    const l = Math.sqrt(dx * dx + dy * dy + 1);
    let o = m * 8;
    data[o++] = X0 + i * cs; data[o++] = Y0 + j * cs; data[o++] = T + H[j * nx + i];
    data[o++] = -dx / l; data[o++] = -dy / l; data[o++] = 1 / l;
    data[o++] = (i + 0.5) / nx; data[o++] = 1 - (j + 0.5) / ny;
  }
  return { data, index: index.slice(0, n) };
}

/**
 * Dasselbe Netz aus Rust (WebAssembly, src-wasm/carvemesh.rs). smooth = Rand von Löchern, Taschen und Konturen glätten
 * (wie die Simulation): die Punkte an einer Stufe rücken auf eine glatte Kante, die Wände bekommen eigenes Licht.
 * null = Rust nicht da oder gescheitert (dann carveSurface).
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

/** ganzes Fräsergebnis aus Rust (src-wasm/carvescene.rs): Oberfläche + a (flach: Unterseite, rund: Stirnseiten) + b (flach: Seiten) */
export interface CarveSceneRust extends CarveSurface { a: Float32Array; b: Float32Array }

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
  return { data, index, a: f32(hd.a), b: f32(hd.b) };
}
