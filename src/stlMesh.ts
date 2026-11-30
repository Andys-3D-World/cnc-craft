/**
 * STL-LOADER: Liest STL-Dateien (Binär UND ASCII) und schneidet daraus 2D-Konturen.
 * 3MF und STEP werden in importers/meshImport.ts in dieselbe Dreiecksliste umgewandelt.
 *
 * Ablauf:
 *   1. parseStl()        -> Datei lesen (Binär oder Text), alle Dreiecke in mm
 *   2. weldMesh()        -> gleiche Eckpunkte zusammenfassen (einmal pro Datei)
 *   3. sliceMesh()       -> Schnitt auf einer Höhe, Konturen exakt über die
 *                           Dreieckskanten verketten (keine Rate-Toleranz mehr)
 *   4. findBestHeight()  -> optional: Höhe mit dem größten Umriss suchen
 *
 * Diese Datei greift NICHT auf das HTML zu und hat keine Texte (die Meldungen macht stlLoader.ts). Dadurch lässt sie
 * sich auch ohne Oberfläche testen. Zwilling in Rust: src-tauri/src/stlslice.rs (Einlesen, Verschweißen, Schnitt,
 * Höhensuche) – das Fenster lässt Rust beim Einfügen nachrechnen und vergleicht.
 */
import { rustNow, rustNowRaw } from "./wasm/rustNow.ts";

export type StlView = "top" | "bottom" | "front" | "back" | "left" | "right";

export type MeshFormat = "binary" | "ascii" | "3mf" | "step" | "obj";

export interface StlMesh {
  /** 9 Werte pro Dreieck: x1,y1,z1, x2,y2,z2, x3,y3,z3 */
  positions: Float32Array;
  triangleCount: number;
  format: MeshFormat;
  min: [number, number, number];
  max: [number, number, number];
}

export interface WeldedMesh {
  x: Float64Array;
  y: Float64Array;
  z: Float64Array;
  /** 3 Eckpunkt-Nummern pro Dreieck */
  tris: Uint32Array;
  vertexCount: number;
  triangleCount: number;
}

export interface Pt { u: number; v: number; }

export interface SliceLoop {
  points: Pt[];
  closed: boolean;
  isHole: boolean;
  /** Fläche mit Vorzeichen: Außenkontur > 0 (gegen Uhrzeigersinn), Loch < 0 */
  area: number;
}

export interface SliceResult {
  height: number;          // Schnitthöhe in mm (im Ansichts-System)
  loops: SliceLoop[];
  outerCount: number;
  holeCount: number;
  openCount: number;       // nicht geschlossene Linien (Modell undicht)
  minU: number; maxU: number; minV: number; maxV: number;
}

// =====================================================================
// 1. STL EINLESEN (parseStl mit Meldungen: stlLoader.ts)
// =====================================================================

/** STL lesen; Fehler als Kennung („small“ = Datei zu klein, „noTriangles“ = keine Dreiecke) – den Text macht stlLoader.ts */
export function readStl(buffer: ArrayBuffer): StlMesh | { error: "small" | "noTriangles" } {
  if (buffer.byteLength < 15) return { error: "small" };

  const dv = new DataView(buffer);
  let isBinary = false;
  if (buffer.byteLength >= 84) {
    const count = dv.getUint32(80, true);
    const expected = 84 + count * 50;
    // Exakt passende Größe = sicher binär (auch wenn der Kopf mit "solid" beginnt!)
    if (expected === buffer.byteLength) isBinary = true;
    // Manche Programme hängen ein paar Bytes an
    else if (count > 0 && expected < buffer.byteLength && !startsWithSolid(buffer)) isBinary = true;
  }

  const mesh = isBinary ? parseBinary(dv) : parseAscii(buffer);
  if (mesh.triangleCount === 0) return { error: "noTriangles" };
  return mesh;
}

function startsWithSolid(buffer: ArrayBuffer): boolean {
  const head = new Uint8Array(buffer, 0, Math.min(buffer.byteLength, 300));
  const text = new TextDecoder("ascii").decode(head).trimStart().toLowerCase();
  return text.startsWith("solid") && text.includes("facet");
}

function parseBinary(dv: DataView): StlMesh {
  const declared = dv.getUint32(80, true);
  const possible = Math.floor((dv.byteLength - 84) / 50);
  const count = Math.min(declared, possible);
  const positions = new Float32Array(count * 9);

  let off = 84;
  for (let i = 0; i < count; i++) {
    // 12 Bytes Normale überspringen, dann 3 Eckpunkte à 3 Floats
    for (let k = 0; k < 9; k++) {
      positions[i * 9 + k] = dv.getFloat32(off + 12 + k * 4, true);
    }
    off += 50;
  }
  return finishMesh(positions, "binary");
}

function parseAscii(buffer: ArrayBuffer): StlMesh {
  const text = new TextDecoder("utf-8").decode(buffer);
  const re = /vertex\s+([-+0-9.eE]+)\s+([-+0-9.eE]+)\s+([-+0-9.eE]+)/g;
  const values: number[] = [];
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    values.push(parseFloat(m[1]), parseFloat(m[2]), parseFloat(m[3]));
  }
  const usable = values.length - (values.length % 9);
  return finishMesh(new Float32Array(values.slice(0, usable)), "ascii");
}

/** Dreiecksliste (9 Werte je Dreieck) -> Modell mit Größe */
export function meshFromPositions(positions: Float32Array, format: MeshFormat): StlMesh {
  return finishMesh(positions, format);
}

function finishMesh(positions: Float32Array, format: MeshFormat): StlMesh {
  // NaN fällt bei den Vergleichen von selbst heraus, ±Unendlich wird ausdrücklich übergangen
  let x0 = Infinity, y0 = Infinity, z0 = Infinity, x1 = -Infinity, y1 = -Infinity, z1 = -Infinity;
  for (let i = 0; i + 2 < positions.length; i += 3) {
    const x = positions[i], y = positions[i + 1], z = positions[i + 2];
    if (x < x0 && x > -Infinity) x0 = x; if (x > x1 && x < Infinity) x1 = x;
    if (y < y0 && y > -Infinity) y0 = y; if (y > y1 && y < Infinity) y1 = y;
    if (z < z0 && z > -Infinity) z0 = z; if (z > z1 && z < Infinity) z1 = z;
  }
  return { positions, triangleCount: positions.length / 9, format, min: [x0, y0, z0], max: [x1, y1, z1] };
}

// =====================================================================
// 2. GLEICHE ECKPUNKTE ZUSAMMENFASSEN ("Verschweißen")
// =====================================================================

export function weldMesh(mesh: StlMesh): WeldedMesh {
  // Schnell: die Float32-Bits direkt als Schlüssel (Hash-Tabelle mit offener Adressierung)
  // statt Text-Schlüssel "x,y,z" in einer Map – bei Millionen Dreiecken ~20× schneller
  const p = mesh.positions;
  const bits = new Uint32Array(p.buffer, p.byteOffset, mesh.triangleCount * 9);
  const corners = mesh.triangleCount * 3;
  const tris = new Uint32Array(corners);
  let cap = 1 << 10;
  while (cap < corners * 0.4) cap <<= 1;                // meist teilen sich ~6 Dreiecke eine Ecke (wächst sonst mit)
  let mask = cap - 1;
  let table = new Int32Array(cap).fill(-1);            // Tabelle -> Eckpunkt-Nummer
  let vb = new Uint32Array(Math.max(16, corners >> 2) * 3); // Bits der Eckpunkte (x,y,z)
  let n = 0;
  // -0 und 0 sind derselbe Punkt
  const norm = (b: number) => (b === 0x80000000 ? 0 : b);
  // Bits gut durchmischen: glatte Maße (z. B. 10.5) haben unten lauter Nullen
  const hash = (x: number, y: number, z: number) => {
    let h = Math.imul(x ^ (x >>> 15), 0x9e3779b1) ^ Math.imul(y ^ (y >>> 15), 0x85ebca77) ^ Math.imul(z ^ (z >>> 15), 0xc2b2ae3d);
    h ^= h >>> 16; h = Math.imul(h, 0x85ebca6b); h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35); h ^= h >>> 16;
    return h >>> 0;
  };
  const grow = () => {
    cap <<= 1; mask = cap - 1;
    table = new Int32Array(cap).fill(-1);
    for (let id = 0; id < n; id++) {
      let h = hash(vb[id * 3], vb[id * 3 + 1], vb[id * 3 + 2]) & mask;
      while (table[h] !== -1) h = (h + 1) & mask;
      table[h] = id;
    }
  };

  for (let i = 0; i < corners; i++) {
    const x = norm(bits[i * 3]), y = norm(bits[i * 3 + 1]), z = norm(bits[i * 3 + 2]);
    let h = hash(x, y, z) & mask;
    let id = table[h];
    while (id !== -1 && (vb[id * 3] !== x || vb[id * 3 + 1] !== y || vb[id * 3 + 2] !== z)) {
      h = (h + 1) & mask;
      id = table[h];
    }
    if (id === -1) {
      id = n++;
      if (n * 3 > vb.length) { const v2 = new Uint32Array(vb.length * 2); v2.set(vb); vb = v2; }
      vb[id * 3] = x; vb[id * 3 + 1] = y; vb[id * 3 + 2] = z;
      table[h] = id;
      if (n * 2 > cap) grow();
    }
    tris[i] = id;
  }

  const f = new Float32Array(vb.buffer, 0, n * 3);
  const xs = new Float64Array(n), ys = new Float64Array(n), zs = new Float64Array(n);
  for (let id = 0; id < n; id++) { xs[id] = f[id * 3]; ys[id] = f[id * 3 + 1]; zs[id] = f[id * 3 + 2]; }
  return { x: xs, y: ys, z: zs, tris, vertexCount: n, triangleCount: mesh.triangleCount };
}

// =====================================================================
// 3. BLICKRICHTUNG: u = rechts, v = oben, w = Höhe (zum Betrachter hin)
//    Die Achsen sind so gewählt, dass nichts gespiegelt wird.
// =====================================================================

export function viewCoords(mesh: WeldedMesh, view: StlView) {
  const n = mesh.vertexCount;
  const u = new Float64Array(n), v = new Float64Array(n), w = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const x = mesh.x[i], y = mesh.y[i], z = mesh.z[i];
    switch (view) {
      case "top":    u[i] = x;  v[i] = y; w[i] = z;  break;
      case "bottom": u[i] = -x; v[i] = y; w[i] = -z; break;
      case "front":  u[i] = x;  v[i] = z; w[i] = -y; break;
      case "back":   u[i] = -x; v[i] = z; w[i] = y;  break;
      case "left":   u[i] = -y; v[i] = z; w[i] = -x; break;
      case "right":  u[i] = y;  v[i] = z; w[i] = x;  break;
    }
  }
  let minW = Infinity, maxW = -Infinity;
  for (let i = 0; i < n; i++) { if (w[i] < minW) minW = w[i]; if (w[i] > maxW) maxW = w[i]; }
  return { u, v, w, minW, maxW, view };
}

export type ViewCoords = ReturnType<typeof viewCoords>;

// =====================================================================
// 4. SCHNITT AUF EINER HÖHE
// =====================================================================

/** Das Netz, das gerade in der Rust-Sitzung liegt (dasselbe Objekt = nicht noch einmal schicken) */
let openMesh: WeldedMesh | null = null;

/** Auftrag an die STL-Sitzung (stlslice.rs als WebAssembly); öffnet sie mit diesem Netz, wenn nötig */
export function stlRun<T>(mesh: WeldedMesh, job: Record<string, unknown> & { op: string }): T {
  if (openMesh !== mesh) {
    const nv = mesh.vertexCount, nt = mesh.triangleCount;
    const buf = new ArrayBuffer(8 + nv * 24 + nt * 12), dv = new DataView(buf);
    dv.setUint32(0, nv, true); dv.setUint32(4, nt, true);
    new Float64Array(buf, 8, nv).set(mesh.x.subarray(0, nv));
    new Float64Array(buf, 8 + nv * 8, nv).set(mesh.y.subarray(0, nv));
    new Float64Array(buf, 8 + nv * 16, nv).set(mesh.z.subarray(0, nv));
    new Uint32Array(buf, 8 + nv * 24, nt * 3).set(mesh.tris.subarray(0, nt * 3));
    if (!rustNowRaw<{ ok: boolean }>("stl_open", new Uint8Array(buf))?.ok) throw new Error("stl_open: Rust (WebAssembly) is not available");
    openMesh = mesh;
  }
  const r = rustNow<T>("stl_run", job);
  if (r !== null) return r;
  // nach einem Absturz lädt die WebAssembly-Datei neu und hat das Netz vergessen: einmal neu schicken
  if (openMesh === mesh) { openMesh = null; return stlRun(mesh, job); }
  throw new Error(`stl_run ${job.op}: Rust (WebAssembly) is not available`);
}

export function sliceMesh(mesh: WeldedMesh, vc: ViewCoords, height: number): SliceResult {
  // nur Rust (stlslice.rs, Sitzung in der WebAssembly-Datei: das Netz geht einmal hinüber)
  const r = stlRun<SliceResult & { minU: number | null; maxU: number | null; minV: number | null; maxV: number | null }>(mesh, { op: "slice", view: vc.view, height });
  return { ...r, minU: r.minU ?? Infinity, maxU: r.maxU ?? -Infinity, minV: r.minV ?? Infinity, maxV: r.maxV ?? -Infinity };
}

/**
 * Probiert viele Höhen durch und nimmt die mit der größten Außenfläche.
 * Für die meisten Fräs- und Laserteile ist das genau der Umriss, den man will.
 */
export function findBestHeight(mesh: WeldedMesh, vc: ViewCoords, samples = 40): number {
  // nur Rust (stlslice.rs)
  return stlRun<number>(mesh, { op: "best", view: vc.view, samples });
}

// =====================================================================
// HILFSFUNKTIONEN
// =====================================================================

/**
 * Auftrag für Rust (import_stl): 4 Bytes Länge (little-endian), JSON (Quelle, Ansicht, Schnitthöhe), dann die Daten:
 * die STL-Datei selbst (source "stl") oder die Dreiecksliste als f32 (source "positions", für 3MF/OBJ/STEP).
 */
export function stlBody(source: "stl" | "positions", data: Uint8Array | Float32Array, view: StlView, height: number): Uint8Array {
  const head = new TextEncoder().encode(JSON.stringify({ source, view, height }));
  const bytes = data instanceof Float32Array ? new Uint8Array(data.buffer, data.byteOffset, data.length * 4) : data;
  const out = new Uint8Array(4 + head.length + bytes.length);
  new DataView(out.buffer).setUint32(0, head.length, true);
  out.set(head, 4);
  out.set(bytes, 4 + head.length);
  return out;
}

/** Was Rust nachrechnet: Modell (Dreiecke, Größe, verschweißte Ecken), automatische Höhe der Ansicht, der Schnitt */
export function stlCheck(mesh: StlMesh, view: StlView, height: number) {
  const welded = weldMesh(mesh);
  const vc = viewCoords(welded, view);
  return {
    triangles: mesh.triangleCount, min: mesh.min, max: mesh.max, vertices: welded.vertexCount,
    best: findBestHeight(welded, vc), slice: sliceMesh(welded, vc, height),
  };
}

/** Kurzfassung einer Dreiecksliste für den Vergleich mit Rust (meshimport.rs): Anzahl, Größe, Prüfsumme (FNV-1a über die f32-Bits) */
export function meshSummary(mesh: StlMesh) {
  const p = mesh.positions;
  const bits = new Uint32Array(p.buffer, p.byteOffset, p.length);
  let h = 2166136261;
  for (let i = 0; i < bits.length; i++) h = Math.imul(h ^ bits[i], 16777619) >>> 0;
  return { triangles: mesh.triangleCount, min: mesh.min, max: mesh.max, hash: h };
}

/** Auftrag für Rust (import_mesh): 4 Bytes Länge, JSON mit der Art ("3mf" oder "obj"), dann die Datei */
export function meshBody(kind: "3mf" | "obj", file: Uint8Array): Uint8Array {
  const head = new TextEncoder().encode(JSON.stringify({ kind }));
  const out = new Uint8Array(4 + head.length + file.length);
  new DataView(out.buffer).setUint32(0, head.length, true);
  out.set(head, 4);
  out.set(file, 4 + head.length);
  return out;
}

/** 3MF/OBJ aus Rust (import_mesh_data, importers/meshRust.ts): Rohdaten von Rust → Dreiecke; null = taugt nicht (leer, nicht durch 9 teilbar, NaN/Unendlich) */
export function positionsFromRaw(buf: ArrayBuffer): Float32Array | null {
  if (!(buf instanceof ArrayBuffer) || buf.byteLength % 4) return null;
  const f = new Float32Array(buf.slice(0));
  if (!f.length || f.length % 9) return null;
  for (let i = 0; i < f.length; i++) if (!Number.isFinite(f[i])) return null;
  return f;
}

