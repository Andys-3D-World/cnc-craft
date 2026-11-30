/**
 * RELIEF AUS EINEM BILD: Helligkeit wird Höhe.
 * Nur Rechnen (Bild ist schon in Grauwerte 0…1 gelesen, Zeile 0 = oben). Eingesetzt von ui/reliefDialog.ts.
 */
import { buildRelief } from "./reliefBuild.ts";
import { type HeightField } from "./heightField.ts";
import { rustNowBin } from "../wasm/rustNow.ts";

export interface ImageReliefOpts {
  /** Maße in mm und Raster-Knoten */
  w: number; h: number; nx: number; ny: number;
  /** größte Relief-Tiefe (mm); tiefer als das wird nie gerechnet */
  depth: number;
  /** false: hell = hoch · true: dunkel = hoch */
  invert: boolean;
  /** Weichzeichnen in mm (0 = aus) */
  smooth: number;
  /** Kontrast (1 = neutral): S-Kurve, schwarz und weiß bleiben, wo sie sind */
  contrast: number;
  /** Gamma (1 = neutral): größer hebt die mittleren Töne an */
  gamma: number;
  /** Rand: gleichmäßiger Streifen in mm, dann weicher Übergang in mm */
  border: number;
  fade: number;
  /** Rand läuft zur Oberkante (Relief liegt vertieft im Rahmen) oder zur tiefsten Höhe */
  fadeTo: "top" | "bottom";
}

export const DEFAULT_IMAGE_RELIEF = { depth: 5, invert: false, smooth: 0.3, contrast: 1, gamma: 1, border: 0, fade: 0, fadeTo: "top" as "top" | "bottom" };

/** Grauwerte auf nx × ny Knoten bringen: beim Verkleinern mitteln, sonst weich zwischen den Pixeln. Zeile 0 = oben.
 *  Rechnet nur Rust (relief.rs resample_gray, sofort als WebAssembly). */
export function resampleGray(gray: Float32Array, sw: number, sh: number, nx: number, ny: number): Float32Array {
  const data = new Uint8Array(16 + gray.length * 4);
  const dv = new DataView(data.buffer);
  dv.setUint32(0, sw, true); dv.setUint32(4, sh, true); dv.setUint32(8, nx, true); dv.setUint32(12, ny, true);
  data.set(new Uint8Array(gray.buffer, gray.byteOffset, gray.length * 4), 16);
  const r = rustNowBin("resample_gray", data);
  if (!r) throw new Error("resample_gray: Rust (WebAssembly) is not available");
  return new Float32Array(r.body);
}

/** Grauwerte → Höhenfeld. flat = im Bild gibt es keine Helligkeits-Unterschiede */
export function grayToField(gray: Float32Array, sw: number, sh: number, o: ImageReliefOpts): { field: HeightField; flat: boolean } {
  // nur Rust (relief.rs, sofort als WebAssembly)
  const r = buildRelief({ kind: "image", gray, sw, sh, opts: o });
  if (!r) throw new Error("relief: no field");
  return { field: r.field, flat: r.flat };
}
