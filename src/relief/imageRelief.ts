/**
 * RELIEF AUS EINEM BILD: Helligkeit wird Höhe.
 * Nur Rechnen (Bild ist schon in Grauwerte 0…1 gelesen, Zeile 0 = oben). Eingesetzt von ui/reliefDialog.ts.
 */
import { buildRelief } from "./reliefBuild.ts";
import { type HeightField } from "./heightField.ts";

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

/** Grauwerte auf nx × ny Knoten bringen: beim Verkleinern mitteln, sonst weich zwischen den Pixeln. Zeile 0 = oben. */
export function resampleGray(gray: Float32Array, sw: number, sh: number, nx: number, ny: number): Float32Array {
  const out = new Float32Array(nx * ny);
  const kx = (sw - 1) / Math.max(1, nx - 1), ky = (sh - 1) / Math.max(1, ny - 1);
  const rx = kx / 2, ry = ky / 2;
  for (let j = 0; j < ny; j++) {
    const v = j * ky;
    for (let i = 0; i < nx; i++) {
      const u = i * kx;
      if (rx >= 1 || ry >= 1) {
        const x0 = Math.max(0, Math.ceil(u - rx)), x1 = Math.min(sw - 1, Math.floor(u + rx));
        const y0 = Math.max(0, Math.ceil(v - ry)), y1 = Math.min(sh - 1, Math.floor(v + ry));
        let s = 0, c = 0;
        for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) { s += gray[y * sw + x]; c++; }
        if (c) { out[j * nx + i] = s / c; continue; }
      }
      const a = Math.min(sw - 1, Math.floor(u)), b = Math.min(sh - 1, Math.floor(v));
      const a1 = Math.min(sw - 1, a + 1), b1 = Math.min(sh - 1, b + 1), fu = u - a, fv = v - b;
      out[j * nx + i] = (gray[b * sw + a] * (1 - fu) + gray[b * sw + a1] * fu) * (1 - fv)
        + (gray[b1 * sw + a] * (1 - fu) + gray[b1 * sw + a1] * fu) * fv;
    }
  }
  return out;
}

/** Grauwerte → Höhenfeld. flat = im Bild gibt es keine Helligkeits-Unterschiede */
export function grayToField(gray: Float32Array, sw: number, sh: number, o: ImageReliefOpts): { field: HeightField; flat: boolean } {
  // nur Rust (relief.rs, sofort als WebAssembly)
  const r = buildRelief({ kind: "image", gray, sw, sh, opts: o });
  if (!r) throw new Error("relief: no field");
  return { field: r.field, flat: r.flat };
}
