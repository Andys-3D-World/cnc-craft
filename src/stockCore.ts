/**
 * MATERIAL-PLATTE – die Rechnung (ohne Speicher, Werkzeuge und Oberfläche, damit sie auch im Test und im Vergleich mit
 * Rust läuft; alles andere steht in stock.ts). Zwilling in Rust: src-tauri/src/stockgrid.rs.
 *   - Raster als Lauflängen-Text verdichten (encode/decode)
 *   - verbrauchte Fläche aus G-Code: Schnitte stempeln, ganz umschlossene Zellen dazu (markUsed)
 *   - Fußabdruck einer Form (footprintCells) und die nächste freie Stelle für eine Auswahl (freeSpot)
 */
import { MM_TO_PIXEL, shapeToPaths, type Pt } from "./shapeTransform.ts";
import { parseGcodeProgram, MOVE_CUT } from "./sim/gcodeParser.ts";
import type { MachineMode } from "./machineMode";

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

/**
 * Verbrauchte Fläche nach einem Job: alt verbraucht + neu geschnitten, dazu alles, was davon ganz umschlossen ist
 * (herausgefallen). upToLine: nur bis zu dieser Zeile (bei abgebrochenem Job); width: Schnittbreite in mm.
 */
export function markUsed(s: Grid, used: Uint8Array, lines: string[], width: number, upToLine: number, mode: MachineMode): Uint8Array {
  const prog = parseGcodeProgram(lines);
  const cut = new Uint8Array(s.cols * s.rows);
  const r = Math.max(width / 2, s.cell * 0.5);
  const disk = diskOffsets(Math.max(0, Math.round(r / s.cell)));

  for (let i = 0; i < prog.n; i++) {
    if (prog.line[i] >= upToLine) break;
    if (prog.type[i] !== MOVE_CUT) continue;
    // Fräse: nur was unter der Oberfläche (Z < 0) passiert, ist ein Schnitt
    if (mode === "mill" && Math.min(prog.z0[i], prog.z1[i]) >= -0.001) continue;
    stampSegment(s, cut, prog.x0[i] - s.x, prog.y0[i] - s.y, prog.x1[i] - s.x, prog.y1[i] - s.y, disk);
  }

  // Wände = alt verbraucht + neu geschnitten; was davon ganz umschlossen ist, ist herausgefallen
  const walls = new Uint8Array(used.length);
  for (let i = 0; i < walls.length; i++) walls[i] = used[i] | cut[i];
  const enclosed = enclosedCells(s, walls);
  const out = new Uint8Array(used);
  for (let i = 0; i < walls.length; i++) if (walls[i] || enclosed[i]) out[i] = 1;
  return out;
}

export function diskOffsets(rc: number): number[][] {
  const out: number[][] = [];
  for (let dy = -rc; dy <= rc; dy++) for (let dx = -rc; dx <= rc; dx++) if (dx * dx + dy * dy <= rc * rc + rc) out.push([dx, dy]);
  return out;
}

function stampSegment(s: Grid, grid: Uint8Array, x0: number, y0: number, x1: number, y1: number, disk: number[][]) {
  const len = Math.hypot(x1 - x0, y1 - y0);
  const steps = Math.max(1, Math.ceil(len / (s.cell * 0.5)));
  let lastC = -1, lastR = -1;
  for (let k = 0; k <= steps; k++) {
    const x = x0 + ((x1 - x0) * k) / steps, y = y0 + ((y1 - y0) * k) / steps;
    const c = Math.floor(x / s.cell), r = Math.floor(y / s.cell);
    if (c === lastC && r === lastR) continue;
    lastC = c; lastR = r;
    for (const [dx, dy] of disk) {
      const cc = c + dx, rr = r + dy;
      if (cc >= 0 && rr >= 0 && cc < s.cols && rr < s.rows) grid[rr * s.cols + cc] = 1;
    }
  }
}

/** Zellen, die von außen (Plattenrand) nicht erreichbar sind */
function enclosedCells(s: Grid, walls: Uint8Array): Uint8Array {
  const { cols, rows } = s;
  const seen = new Uint8Array(cols * rows);
  const queue = new Int32Array(cols * rows);
  let head = 0, tail = 0;
  const push = (i: number) => { if (!walls[i] && !seen[i]) { seen[i] = 1; queue[tail++] = i; } };
  for (let c = 0; c < cols; c++) { push(c); push((rows - 1) * cols + c); }
  for (let r = 0; r < rows; r++) { push(r * cols); push(r * cols + cols - 1); }
  while (head < tail) {
    const i = queue[head++];
    const c = i % cols, r = (i - c) / cols;
    if (c > 0) push(i - 1);
    if (c < cols - 1) push(i + 1);
    if (r > 0) push(i - cols);
    if (r < rows - 1) push(i + cols);
  }
  const out = new Uint8Array(cols * rows);
  for (let i = 0; i < out.length; i++) out[i] = !walls[i] && !seen[i] ? 1 : 0;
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
 * Nächste freie Stelle für die Auswahl (von links unten aus gesucht). Hindernisse: verbrauchte Fläche + die Fußabdrücke
 * der anderen Formen. Rückgabe: Verschiebung in Welt-Pixeln, oder null wenn kein Platz ist.
 */
export function freeSpot(s: Grid, used: Uint8Array, selected: Footprint[], others: Footprint[]): { dx: number; dy: number } | null {
  const { cols, rows } = s;
  const obst = new Uint8Array(used);
  for (const fp of others) {
    for (let i = 0; i < fp.cells.length; i += 2) {
      const cc = fp.cells[i], rr = fp.cells[i + 1];
      if (cc >= 0 && rr >= 0 && cc < cols && rr < rows) obst[rr * cols + cc] = 1;
    }
  }
  // Maske der Auswahl (relativ zur eigenen linken unteren Ecke)
  let minC = Infinity, minR = Infinity, maxC = -Infinity, maxR = -Infinity;
  const fps = selected;
  for (const fp of fps) { minC = Math.min(minC, fp.minC); minR = Math.min(minR, fp.minR); maxC = Math.max(maxC, fp.maxC); maxR = Math.max(maxR, fp.maxR); }
  if (!Number.isFinite(minC)) return null;
  const mw = maxC - minC + 1, mh = maxR - minR + 1;
  if (mw > cols || mh > rows) return null;
  const maskSet = new Set<number>();
  for (const fp of fps) for (let i = 0; i < fp.cells.length; i += 2) maskSet.add((fp.cells[i + 1] - minR) * mw + (fp.cells[i] - minC));
  const mask = [...maskSet].map(k => [k % mw, Math.floor(k / mw)]);

  // Summen-Tabelle für den schnellen "Rechteck ist ganz frei"-Test
  const W = cols + 1;
  const sum = new Int32Array((cols + 1) * (rows + 1));
  for (let r = 0; r < rows; r++) {
    let rowSum = 0;
    for (let c = 0; c < cols; c++) {
      rowSum += obst[r * cols + c];
      sum[(r + 1) * W + c + 1] = sum[r * W + c + 1] + rowSum;
    }
  }
  const rectFree = (c0: number, r0: number) =>
    sum[(r0 + mh) * W + c0 + mw] - sum[r0 * W + c0 + mw] - sum[(r0 + mh) * W + c0] + sum[r0 * W + c0] === 0;

  let budget = 3e7;
  for (let r0 = 0; r0 + mh <= rows; r0++) {
    for (let c0 = 0; c0 + mw <= cols; c0++) {
      if (rectFree(c0, r0)) return shift(c0, r0);
      if (budget <= 0) continue;
      let ok = true;
      for (let i = 0; i < mask.length; i++) {
        if (obst[(r0 + mask[i][1]) * cols + c0 + mask[i][0]]) { ok = false; budget -= i + 1; break; }
      }
      if (ok) return shift(c0, r0);
    }
  }
  return null;

  function shift(c0: number, r0: number) {
    return { dx: (c0 - minC) * s.cell * MM_TO_PIXEL, dy: (r0 - minR) * s.cell * MM_TO_PIXEL };
  }
}
