/**
 * SIMULATION MIT DREHACHSE IN RUST, MIT DEM TYPESCRIPT GEPRÜFT (rotarysim.rs)
 *
 * Für den Vergleich in der App: das gelesene Programm als Rohdaten (Kopf als JSON, die Bewegungen als f32, die
 * Startzeiten als f64) und eine kurze Zusammenfassung des gewickelten Programms (Anzahl, Maße, Prüfsummen über die
 * Bits jeder Liste). Angezeigt wird weiter das Ergebnis aus dem TypeScript. Nur Rechnen, läuft auch in den Tests.
 */
import type { SimProgram } from "./gcodeParser.ts";
import type { RotaryStock } from "../rotaryStock.ts";
import { rustNowBin } from "../wasm/rustNow.ts";

export interface WrapSimOpts {
  aScale?: number;        // Teil-Drehung je Grad A (Rollen-Drehachse: Rolle Ø / Teil Ø, sonst 1)
  along?: "x" | "y";      // Lage der Drehachse
  reverse?: boolean;      // Drehrichtung umgekehrt
  stock?: RotaryStock;    // Form des Rohteils (fehlt = rund mit Radius R)
}

/** FNV-1a, 32 bit, über die Bytes (little-endian) einer Liste */
function hb(v: ArrayBufferView): number {
  const b = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
  let h = 0x811c9dc5;
  for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 0x01000193) >>> 0;
  return h;
}

export function rotarySimSummary(w: SimProgram) {
  const r = w.rotary!;
  const n = w.n, cut = <T extends Float32Array | Uint8Array | Uint32Array | Float64Array | Int16Array>(a: T) => hb(a.subarray(0, n));
  return {
    n, bounds: w.bounds, cutMinZ: w.cutMinZ, cutMaxZ: w.cutMaxZ,
    x0: cut(w.x0), y0: cut(w.y0), z0: cut(w.z0), x1: cut(w.x1), y1: cut(w.y1), z1: cut(w.z1),
    type: cut(w.type), line: cut(w.line), t0: cut(w.t0), dur: cut(w.dur), ...(w.durPlain ? { durPlain: cut(w.durPlain) } : {}),
    rotary: {
      R: r.R, flat: r.flat, aMin: r.aMin, aMax: r.aMax, along: r.along, depth: hb(r.depth),
      ...(r.theta ? { theta: hb(r.theta) } : {}),
      ...(r.raster ? { raster: { x0: hb(r.raster.x0), y0: hb(r.raster.y0), z0: hb(r.raster.z0), x1: hb(r.raster.x1), y1: hb(r.raster.y1), z1: hb(r.raster.z1), face: r.raster.face ? hb(r.raster.face) : null } } : {})
    }
  };
}

/** Rohdaten für rotary_sim_check; null = zu groß für den Vergleich (Zeilennummern ab 2^24 passen nicht in f32) */
export function rotarySimBody(p: SimProgram, R: number, mode: "surface" | "a", o: WrapSimOpts, maxMoves = Infinity): Uint8Array | null {
  const n = p.n;
  if (n > maxMoves) return null;
  for (let i = 0; i < n; i++) if (p.line[i] >= 1 << 24) return null;
  const hasA = !!(p.a0 && p.a1), hasPlain = !!p.durPlain;
  const head = { r: R, mode, o: { aScale: o.aScale, along: o.along, reverse: o.reverse, stock: o.stock }, n, hasA, hasPlain, bounds: p.bounds, cutMinZ: p.cutMinZ, cutMaxZ: p.cutMaxZ };
  const h = new TextEncoder().encode(JSON.stringify(head));
  const f32 = [p.x0, p.y0, p.z0, p.x1, p.y1, p.z1, ...(hasA ? [p.a0!, p.a1!] : []), p.dur, ...(hasPlain ? [p.durPlain!] : []),
    Float32Array.from(p.type.subarray(0, n)), Float32Array.from(p.line.subarray(0, n))].map(a => a.subarray(0, n));
  const out = new Uint8Array(4 + h.length + n * (f32.length * 4 + 8));
  new DataView(out.buffer).setUint32(0, h.length, true);
  out.set(h, 4);
  let at = 4 + h.length;
  for (const a of f32) { out.set(new Uint8Array(Float32Array.from(a).buffer), at); at += n * 4; }
  out.set(new Uint8Array(Float64Array.from(p.t0.subarray(0, n)).buffer), at);
  return out;
}

const fin = (v: unknown) => typeof v === "number" && Number.isFinite(v);

/**
 * Wickeln in Rust (rotarysim.rs als WebAssembly, „rotary_wrap“) – dasselbe Programm wie wrapSimProgram, gebaut aus Rusts
 * Listen. null = nicht verfügbar, zu groß oder die Antwort passt nicht (dann wickelt das Fenster).
 */
export function wrapFromRust(p: SimProgram, R: number, mode: "surface" | "a", o: WrapSimOpts): SimProgram | null {
  const body = rotarySimBody(p, R, mode, o);
  const r = body && rustNowBin("rotary_wrap", body);
  if (!r) return null;
  const h = r.head, n = h?.n, b = h?.bounds;
  if (!Number.isInteger(n) || n < 0 || !b || ![b.minX, b.minY, b.minZ, b.maxX, b.maxY, b.maxZ].every(fin) || !fin(h.aMin) || !fin(h.aMax)) return null;
  const nf = 7 + (h.plain ? 1 : 0) + 1 + (h.theta ? 1 : 0) + (h.raster ? 6 : 0);
  if (r.body.byteLength !== n * (nf * 4 + 1 + 4 + 8 + (h.face ? 2 : 0))) return null;
  let at = 0;
  const f32 = () => { const a = new Float32Array(r.body.slice(at, at + 4 * n)); at += 4 * n; return a; };
  const [x0, y0, z0, x1, y1, z1, dur] = [f32(), f32(), f32(), f32(), f32(), f32(), f32()];
  const durPlain = h.plain ? f32() : undefined, depth = f32(), theta = h.theta ? f32() : undefined;
  const raster = h.raster ? { x0: f32(), y0: f32(), z0: f32(), x1: f32(), y1: f32(), z1: f32(), face: null as Int16Array | null } : undefined;
  const type = new Uint8Array(r.body.slice(at, at + n)); at += n;
  const line = new Uint32Array(r.body.slice(at, at + 4 * n)); at += 4 * n;
  const t0 = new Float64Array(r.body.slice(at, at + 8 * n)); at += 8 * n;
  if (raster && h.face) { raster.face = new Int16Array(r.body.slice(at, at + 2 * n)); at += 2 * n; }
  const cut = Array.isArray(h.cut) && h.cut.length === 2 && h.cut.every(fin) ? { cutMinZ: h.cut[0], cutMaxZ: h.cut[1] } : {};
  const stock = o.stock ?? { shape: "round" as const, diameter: 2 * R, width: 0, height: 0, sides: 4, flats: 0, d0: 0, d1: 0, coneLen: 1 };
  return {
    ...p, n, x0, y0, z0, x1, y1, z1, type, line, t0, dur, durPlain, a0: undefined, a1: undefined,
    bounds: { minX: b.minX, minY: b.minY, minZ: b.minZ, maxX: b.maxX, maxY: b.maxY, maxZ: b.maxZ }, ...cut,
    rotary: { R, flat: p.bounds, aMin: h.aMin, aMax: h.aMax, along: h.alongY ? "y" : "x", stock, depth, ...(raster ? { theta, raster } : {}) }
  };
}
