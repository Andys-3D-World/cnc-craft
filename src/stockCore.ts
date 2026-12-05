/**
 * MATERIAL-PLATTE – Raster als Lauflängen-Text (encode/decode) und der Fußabdruck einer Form (footprintCells, für die
 * Warnung „liegt auf verbrauchter Fläche“). Die verbrauchte Fläche aus dem G-Code und die nächste freie Stelle rechnet nur
 * Rust (src-tauri/src/stockgrid.rs, stock.ts ruft es).
 */
import { MM_TO_PIXEL, shapeToPaths, type Pt } from "./shapeTransform.ts";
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


export function diskOffsets(rc: number): number[][] {
  const out: number[][] = [];
  for (let dy = -rc; dy <= rc; dy++) for (let dx = -rc; dx <= rc; dx++) if (dx * dx + dy * dy <= rc * rc + rc) out.push([dx, dy]);
  return out;
}



export interface Footprint { cells: number[]; minC: number; minR: number; maxC: number; maxR: number }

export const BIG = 1 << 20;
/**
 * Zellen, die eine Form beim Schneiden belegt: geschlossene Konturen samt Innenfläche, plus ein Rand von R mm
 * (2 × Werkzeugradius + Sicherheitsabstand). Zellen als c + r * BIG.
 */
export function footprintCells(shape: any, s: Grid, R: number): Footprint {
  const set = new Set<number>();
  const cell = s.cell;
  const add = (cc: number, rr: number) => set.add((rr + BIG / 2) * BIG + (cc + BIG / 2));
  const disk = diskOffsets(Math.max(0, Math.ceil(R / cell)));
  for (const path of shapeToPaths(shape)) {
    const pts: Pt[] = path.pts.map(p => ({ x: p.x / MM_TO_PIXEL - s.x, y: p.y / MM_TO_PIXEL - s.y }));
    if (pts.length < 2) continue;
    // Rand
    const segs = path.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < segs; i++) {
      const p = pts[i], q = pts[(i + 1) % pts.length];
      const len = Math.hypot(q.x - p.x, q.y - p.y);
      const steps = Math.max(1, Math.ceil(len / (cell * 0.5)));
      let lc = NaN, lr = NaN;
      for (let k = 0; k <= steps; k++) {
        const cc = Math.floor((p.x + ((q.x - p.x) * k) / steps) / cell), rr = Math.floor((p.y + ((q.y - p.y) * k) / steps) / cell);
        if (cc === lc && rr === lr) continue;
        lc = cc; lr = rr;
        for (const [dx, dy] of disk) add(cc + dx, rr + dy);
      }
    }
    // Innenfläche (gerade/ungerade je Kontur – Löcher sind beim Teil ohnehin dabei)
    if (path.closed && pts.length > 2) {
      let minY = Infinity, maxY = -Infinity;
      for (const p of pts) { minY = Math.min(minY, p.y); maxY = Math.max(maxY, p.y); }
      for (let rr = Math.floor(minY / cell); rr <= Math.floor(maxY / cell); rr++) {
        const y = (rr + 0.5) * cell;
        const xs: number[] = [];
        for (let i = 0; i < pts.length; i++) {
          const a = pts[i], b = pts[(i + 1) % pts.length];
          if ((a.y > y) !== (b.y > y)) xs.push(a.x + ((y - a.y) * (b.x - a.x)) / (b.y - a.y));
        }
        xs.sort((u, v) => u - v);
        for (let i = 0; i + 1 < xs.length; i += 2) {
          for (let cc = Math.floor(xs[i] / cell); cc <= Math.floor(xs[i + 1] / cell); cc++) add(cc, rr);
        }
      }
    }
  }
  const cells = [...set];
  let minC = Infinity, minR = Infinity, maxC = -Infinity, maxR = -Infinity;
  const out: number[] = [];
  for (const k of cells) {
    const rr = Math.floor(k / BIG) - BIG / 2, cc = (k % BIG) - BIG / 2;
    out.push(cc, rr);
    if (cc < minC) minC = cc; if (cc > maxC) maxC = cc;
    if (rr < minR) minR = rr; if (rr > maxR) maxR = rr;
  }
  const fp = { cells: out, minC, minR, maxC, maxR };
  return fp;
}

/**
 * Dasselbe aus Rust (src-tauri/src/stockgrid.rs, footprint_flat; als WebAssembly). Bilder nur mit ihren Maßen (nicht die
 * Bilddaten mitschicken). null = Rust nicht da (dann footprintCells)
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
