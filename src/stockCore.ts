/**
 * MATERIAL-PLATTE – Raster als Lauflängen-Text (encode/decode) und der Fußabdruck einer Form (footprintRust, für die
 * Warnung „liegt auf verbrauchter Fläche“). Fußabdruck, verbrauchte Fläche aus dem G-Code und die nächste freie Stelle
 * rechnet nur Rust (src-tauri/src/stockgrid.rs, stock.ts ruft es).
 */
import { rustNowBin } from "./wasm/rustNow.ts";

/** Raster der Platte: Zellen cols × rows zu je cell mm, linke untere Ecke (x, y) in der Zeichnung */
export interface Grid { cols: number; rows: number; cell: number; x: number; y: number }

export function encode(a: Uint8Array): string {
  const runs: number[] = [];
  let cur = 0, n = 0;
  for (let i = 0; i < a.length; i++) {
    if (a[i] === cur) n++;
    else { runs.push(n); cur = a[i]; n = 1; }
  }
  runs.push(n);
  return runs.join(",");
}

export function decode(s: string, len: number): Uint8Array {
  const a = new Uint8Array(len);
  let i = 0, v = 0;
  for (const part of s.split(",")) {
    const n = parseInt(part, 10) || 0;
    if (v) a.fill(1, i, Math.min(len, i + n));
    i += n; v = 1 - v;
  }
  return a;
}


export interface Footprint { cells: number[]; minC: number; minR: number; maxC: number; maxR: number }

/**
 * Zellen, die eine Form beim Schneiden belegt: geschlossene Konturen samt Innenfläche, plus ein Rand von R mm
 * (2 × Werkzeugradius + Sicherheitsabstand) – gerechnet in Rust (src-tauri/src/stockgrid.rs, footprint_flat; als
 * WebAssembly). Bilder nur mit ihren Maßen (nicht die Bilddaten mitschicken). null = Rust nicht da
 */
export function footprintRust(shape: any, s: Grid, R: number): Footprint | null {
  const plain = shape.type === "image" ? { id: shape.id, type: shape.type, x: shape.x, y: shape.y, w: shape.w, h: shape.h } : shape;
  const res = rustNowBin("stock_footprint", new TextEncoder().encode(JSON.stringify({ shape: plain, grid: { cols: s.cols, rows: s.rows, cell: s.cell, x: s.x, y: s.y }, R })));
  const n = res?.head?.n;
  if (!res || !(n >= 0) || res.body.byteLength !== n * 8) return null;
  const v = new Int32Array(res.body), cells: number[] = new Array(n * 2);
  let minC = Infinity, minR = Infinity, maxC = -Infinity, maxR = -Infinity;
  for (let i = 0; i < n * 2; i += 2) {
    const cc = v[i], rr = v[i + 1];
    cells[i] = cc; cells[i + 1] = rr;
    if (cc < minC) minC = cc; if (cc > maxC) maxC = cc;
    if (rr < minR) minR = rr; if (rr > maxR) maxR = rr;
  }
  return { cells, minC, minR, maxC, maxR };
}
