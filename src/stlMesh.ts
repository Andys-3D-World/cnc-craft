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
import { rustNow, rustNowBin, rustNowRaw } from "./wasm/rustNow.ts";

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

/** verschweißte Netze, die Rust gleich beim Lesen mitgeliefert hat */
const welded = new WeakMap<StlMesh, WeldedMesh>();

/** Antwort von stl_read / stl_weld in Felder zerlegen (Kopf, dann x, y, z als f64, [Dreiecke als f32], Eckennummern als u32) */
function fromRust(r: { head: any; body: ArrayBuffer }, withPositions: boolean): { head: any; w: WeldedMesh; positions: Float32Array | null } {
  const nv = r.head.vertices, nt = r.head.triangles;
  let at = 0;
  const f64 = () => { const a = new Float64Array(r.body, at, nv); at += nv * 8; return a; };
  const x = f64(), y = f64(), z = f64();
  const positions = withPositions ? new Float32Array(r.body, at, nt * 9) : null;
  if (withPositions) at += nt * 36;
  const tris = new Uint32Array(r.body, at, nt * 3);
  return { head: r.head, positions, w: { x, y, z, tris, vertexCount: nv, triangleCount: nt } };
}

/**
 * STL lesen – nur in Rust (stlslice.rs, stl_read als WebAssembly); die Ecken verschweißt Rust dabei gleich mit.
 * Fehler als Kennung („small“ = Datei zu klein, „noTriangles“ = keine Dreiecke) – den Text macht stlLoader.ts
 */
export function readStl(buffer: ArrayBuffer): StlMesh | { error: "small" | "noTriangles" } {
  const r = rustNowBin("stl_read", new Uint8Array(buffer));
  if (!r) throw new Error("stl_read: Rust (WebAssembly) is not available");
  if (r.head.error === "small" || r.head.error === "noTriangles") return { error: r.head.error };
  const { head, w, positions } = fromRust(r, true);
  const mesh: StlMesh = { positions: positions!, triangleCount: head.triangles, format: head.format, min: head.min, max: head.max };
  welded.set(mesh, w);
  return mesh;
}

/** Dreiecksliste in Rust prüfen und messen (meshimport.rs): ok = ganze Dreiecke, alle Zahlen endlich; leere Grenzen = ±Unendlich */
function meshCheck(p: Float32Array): { ok: boolean; min: [number, number, number]; max: [number, number, number] } {
  const h = rustNowBin("mesh_check", new Uint8Array(p.buffer, p.byteOffset, p.length * 4))?.head;
  if (!h) throw new Error("mesh_check: Rust (WebAssembly) is not available");
  const xyz = (v: (number | null)[], none: number) => v.map(x => x ?? none) as [number, number, number];
  return { ok: h.ok, min: xyz(h.min, Infinity), max: xyz(h.max, -Infinity) };
}
/** Größe, die positionsFromRaw gerade mitgemessen hat (nicht zweimal rechnen) */
const measured = new WeakMap<Float32Array, ReturnType<typeof meshCheck>>();

/** Dreiecksliste (9 Werte je Dreieck) -> Modell mit Größe */
export function meshFromPositions(positions: Float32Array, format: MeshFormat): StlMesh {
  const m = measured.get(positions) ?? meshCheck(positions);
  return { positions, triangleCount: positions.length / 9, format, min: m.min, max: m.max };
}

// =====================================================================
// 2. GLEICHE ECKPUNKTE ZUSAMMENFASSEN ("Verschweißen")
// =====================================================================

/** Gleiche Eckpunkte zusammenfassen – nur in Rust (stlslice.rs); bei einer STL schon beim Lesen geschehen */
export function weldMesh(mesh: StlMesh): WeldedMesh {
  const had = welded.get(mesh);
  if (had) return had;
  const p = mesh.positions;
  const r = rustNowBin("stl_weld", new Uint8Array(p.buffer, p.byteOffset, mesh.triangleCount * 36));
  if (!r || r.head.error) throw new Error("stl_weld: Rust (WebAssembly) is not available");
  const w = fromRust(r, false).w;
  welded.set(mesh, w);
  return w;
}

// =====================================================================
// 3. BLICKRICHTUNG: u = rechts, v = oben, w = Höhe (zum Betrachter hin) – rechnet nur Rust (view_coords in stlslice.rs)
// =====================================================================

/** Ansicht und ihre Höhe von–bis in mm (leeres Netz: ±Unendlich) */
export interface ViewCoords { view: StlView; minW: number; maxW: number }

export function viewCoords(mesh: WeldedMesh, view: StlView): ViewCoords {
  const r = stlRun<{ minW: number | null; maxW: number | null }>(mesh, { op: "range", view });
  return { view, minW: r.minW ?? Infinity, maxW: r.maxW ?? -Infinity };
}

// =====================================================================
// 4. SCHNITT AUF EINER HÖHE
// =====================================================================

/** Das Netz, das gerade in der Rust-Sitzung liegt (dasselbe Objekt = nicht noch einmal schicken) */
let openMesh: WeldedMesh | null = null;

/** Auftrag an die STL-Sitzung (stlslice.rs als WebAssembly); öffnet sie mit diesem Netz, wenn nötig */
function openStl(mesh: WeldedMesh) {
  if (openMesh === mesh) return;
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

export function stlRun<T>(mesh: WeldedMesh, job: Record<string, unknown> & { op: string }, retried = false): T {
  openStl(mesh);
  const r = rustNow<T>("stl_run", job);
  if (r !== null) return r;
  // nach einem Absturz lädt die WebAssembly-Datei neu und hat das Netz vergessen: einmal neu schicken (nur einmal –
  // lehnt Rust den Auftrag selbst ab, lief das sonst endlos bis zum Stapelüberlauf)
  if (!retried && openMesh === mesh) { openMesh = null; return stlRun(mesh, job, true); }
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
  const f = new Float32Array(buf.slice(0)), m = meshCheck(f);
  if (!m.ok) return null;
  measured.set(f, m);
  return f;
}

