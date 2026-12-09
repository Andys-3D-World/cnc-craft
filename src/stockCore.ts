/**
 * MATERIAL-PLATTE – Raster als Lauflängen-Text (encode/decode) und der Fußabdruck einer Form (footprintRust, für die
 * Warnung „liegt auf verbrauchter Fläche“). Alles davon, die verbrauchte Fläche aus dem G-Code und die nächste freie
 * Stelle rechnet nur Rust (src-tauri/src/stockgrid.rs, stock.ts ruft es).
 */
import { rustNowBin, rustNowRaw } from "./wasm/rustNow.ts";

/** Raster der Platte: Zellen cols × rows zu je cell mm, linke untere Ecke (x, y) in der Zeichnung */
export interface Grid { cols: number; rows: number; cell: number; x: number; y: number }

/** Raster → Lauflängen-Text (Rust); null = Rust gab keine Antwort */
export function encode(a: Uint8Array): string | null {
  return rustNowRaw<string>("stock_encode", a);
}

/** Lauflängen-Text → Raster mit len Zellen (Rust); null = Rust gab keine Antwort */
export function decode(s: string, len: number): Uint8Array | null {
  const head = new TextEncoder().encode(JSON.stringify({ len })), text = new TextEncoder().encode(s);
  const data = new Uint8Array(4 + head.length + text.length);
  new DataView(data.buffer).setUint32(0, head.length, true);
  data.set(head, 4);
  data.set(text, 4 + head.length);
  const body = rustNowBin("stock_decode", data)?.body;
  return body && body.byteLength === len ? new Uint8Array(body) : null;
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
  const [minC, maxC] = res.head.c, [minR, maxR] = res.head.r;
  return { cells: Array.from(new Int32Array(res.body)), minC: minC ?? Infinity, minR: minR ?? Infinity, maxC: maxC ?? -Infinity, maxR: maxR ?? -Infinity };
}
