/**
 * Teile und Gewinde für die 3D-Ansicht aus Rust (src-wasm/partsmesh.rs): Schnittkonturen nach Gerade/Ungerade, jede
 * Fläche als Körper (Deckel, Boden, Seiten), Restplatte; Gewindeflanken. null = Rust nicht da (dann zeigt die Ansicht nichts)
 */
import { rustNowBin } from "../wasm/rustNow.ts";

/** ein Körper: Deckel (x, y, z), Bild u, v, Boden, Seiten, Licht der Seiten */
export interface RustBody { top: Float32Array; uv: Float32Array; bottom: Float32Array; side: Float32Array; sideN: Float32Array }

/** Teile aus geschlossenen Konturen (mm); Antwort wie partsScene: Teile, bei sheet Restplatte – oder { error } */
export function partsRust(rings: [number, number][][], b: { x0: number; y0: number; x1: number; y1: number }, t: number, sheet: boolean):
  { parts: number; bodies: RustBody[] } | { error: string } | null {
  const sizes = rings.map(r => r.length);
  const head = new TextEncoder().encode(JSON.stringify({ sizes, b: [b.x0, b.y0, b.x1, b.y1], t, sheet }));
  const n = sizes.reduce((a, v) => a + v, 0);
  const buf = new Uint8Array(4 + head.length + n * 16);
  const dv = new DataView(buf.buffer);
  dv.setUint32(0, head.length, true);
  buf.set(head, 4);
  let o = 4 + head.length;
  for (const r of rings) for (const [x, y] of r) { dv.setFloat64(o, x, true); dv.setFloat64(o + 8, y, true); o += 16; }
  const res = rustNowBin("parts_scene", buf);
  if (!res?.head) return null;
  if (typeof res.head.error === "string") return { error: res.head.error };
  const lens: number[][] = res.head.bodies;
  if (!Array.isArray(lens) || !(res.head.parts >= 0)) return null;
  const total = lens.reduce((a, l) => a + l.reduce((x, y) => x + y, 0), 0);
  if (res.body.byteLength !== total * 4) return null;
  let at = 0;
  const f32 = (k: number) => { const v = new Float32Array(res.body, at, k); at += k * 4; return v; };
  return { parts: res.head.parts, bodies: lens.map(l => ({ top: f32(l[0]), uv: f32(l[1]), bottom: f32(l[2]), side: f32(l[3]), sideN: f32(l[4]) })) };
}

/** Gewindeflanken: je Gewinde Flanken (Punkte, Licht) und Ringe oben/unten (je 72 × 2 Dreiecke, erst oben) */
export function threadsRust(threads: object[], top: number): { wall: Float32Array; wallN: Float32Array; caps: Float32Array }[] | null {
  const res = rustNowBin("thread_meshes", new TextEncoder().encode(JSON.stringify({ top, threads })));
  const m: number[][] | undefined = res?.head?.m;
  if (!res || !Array.isArray(m) || res.body.byteLength !== m.reduce((a, l) => a + l[0] + l[1] + l[2], 0) * 4) return null;
  let at = 0;
  const f32 = (k: number) => { const v = new Float32Array(res.body, at, k); at += k * 4; return v; };
  return m.map(l => ({ wall: f32(l[0]), wallN: f32(l[1]), caps: f32(l[2]) }));
}

/** Antwort mit mehreren Listen (Kopf { n: Anzahl Zahlen je Liste }, dann f32) zerlegen */
function lists(res: { head: any; body: ArrayBuffer } | null, want: number): Float32Array[] | null {
  const n: number[] | undefined = res?.head?.n;
  if (!res || !Array.isArray(n) || n.length !== want || res.body.byteLength !== n.reduce((a, v) => a + v, 0) * 4) return null;
  let at = 0;
  return n.map(k => { const v = new Float32Array(res.body, at, k); at += k * 4; return v; });
}

/** eine Fläche (mehrere Polygone mit Löchern) als Körper von z0 bis z1; b = Bereich des Bildes auf dem Deckel */
export function bodyRust(mp: number[][][][], z0: number, z1: number, b: { x0: number; y0: number; x1: number; y1: number }): RustBody | null {
  const l = lists(rustNowBin("extrude_body", new TextEncoder().encode(JSON.stringify({ mp, z0, z1, b: [b.x0, b.y0, b.x1, b.y1] }))), 5);
  return l && { top: l[0], uv: l[1], bottom: l[2], side: l[3], sideN: l[4] };
}

/** rundes Teil (Achse entlang x): Mantel (Punkte, Licht, Bild u/v) und Stirnseiten (erst links, dann rechts) */
export function cylinderRust(len: number, r: number, shift: number): { pos: Float32Array; nrm: Float32Array; uv: Float32Array; caps: Float32Array } | null {
  const l = lists(rustNowBin("cylinder_body", new TextEncoder().encode(JSON.stringify({ len, r, shift }))), 4);
  return l && { pos: l[0], nrm: l[1], uv: l[2], caps: l[3] };
}

/** Höhenraster um 90° drehen (Drehachse entlang Y der Zeichnung) → ny × nx Zellen */
export function turnGridRust(h: Float32Array, nx: number, ny: number): Float32Array | null {
  const head = new TextEncoder().encode(JSON.stringify({ nx, ny })), n = nx * ny * 4;
  const buf = new Uint8Array(4 + head.length + n);
  new DataView(buf.buffer).setUint32(0, head.length, true);
  buf.set(head, 4);
  buf.set(new Uint8Array(h.buffer, h.byteOffset, n), 4 + head.length);
  const res = rustNowBin("grid_turn", buf);
  return res?.body.byteLength === n ? new Float32Array(res.body) : null;
}
