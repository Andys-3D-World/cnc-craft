/**
 * BILD NACHZEICHNEN – gerechnet nur in Rust (src-tauri/src/imagetrace.rs, sofort als WebAssembly): automatische Schwelle,
 * Weichzeichnen, Umrisse (Marching Squares) und Mittellinien.
 * Das Graustufenbild ist ein Float32Array (wie toGray() es liefert); gerechnet wird wie in JavaScript mit Zahlen
 * doppelter Genauigkeit, gespeichert in Float32Array wird auf einfache Genauigkeit gerundet.
 */
import { rustNowRaw } from "../wasm/rustNow.ts";

export interface TraceOpts { threshold: number; invert: boolean; blur: number; smooth: number; minArea: number; widthMm: number; center: boolean; }
/** Ein Ergebnis: Umriss (geschlossen) oder Mittellinie (meist offen) */
export interface TracePath { pts: { x: number; y: number }[]; closed: boolean }
/** Schwelle nach Otsu (0…255) – rechnet nur Rust (imagetrace.rs, sofort als WebAssembly) */
export function otsu(gray: Float32Array): number {
  const r = rustNowRaw<number>("trace_otsu", new Uint8Array(gray.buffer, gray.byteOffset, gray.length * 4));
  if (typeof r !== "number") throw new Error("trace_otsu: Rust (WebAssembly) is not available");
  return r;
}

/** Umrisse bzw. Mittellinien in Pixeln – rechnet nur Rust (imagetrace.rs, sofort als WebAssembly) */
export function traceAll(gray: Float32Array, W: number, H: number, o: TraceOpts): TracePath[] {
  const r = rustNowRaw<{ otsu: number; paths: TracePath[] }>("trace_now", traceBody(gray, W, H, o));
  if (!r || !Array.isArray(r.paths)) throw new Error("trace_now: Rust (WebAssembly) is not available");
  return r.paths;
}

/** Bild für Rust (trace_open, traceRust.ts): 4 Bytes Länge (little-endian), JSON mit Größe und Einstellungen, dann die Graustufen als f32 */
export function traceBody(gray: Float32Array, W: number, H: number, o: TraceOpts): Uint8Array {
  const head = new TextEncoder().encode(JSON.stringify({ w: W, h: H, threshold: o.threshold, invert: o.invert, blur: o.blur, smooth: o.smooth, minArea: o.minArea, center: o.center }));
  const out = new Uint8Array(4 + head.length + gray.length * 4);
  new DataView(out.buffer).setUint32(0, head.length, true);
  out.set(head, 4);
  const g = new Uint8Array(gray.buffer, gray.byteOffset, gray.length * 4);
  // f32 in der Reihenfolge des Rechners (little-endian auf allen Zielen von CNC Craft)
  out.set(g, 4 + head.length);
  return out;
}
