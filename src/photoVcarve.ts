/**
 * FOTO MIT DEM V-STICHEL – gerechnet in Rust (photovcarve.rs), Tests in tests/millPack.test.ts
 *
 * Das Bild wird mit parallelen Linien im festen Abstand graviert. Je dunkler eine Stelle, desto tiefer – und damit
 * breiter – schneidet der V-Stichel dort: Nutbreite = Abstand × Dunkelheit, Tiefe = (Breite − Spitze) / (2 · tan(halber Winkel)).
 * Helle Stellen (Nut schmaler als die halbe Spitze) werden ausgelassen: der Fräser fährt dort oben.
 * Nie tiefer als maxDepth und nie tiefer als der Kegel hoch ist.
 */
import { rustNowRaw } from "./wasm/rustNow.ts";
export interface PhotoOpts {
  x0: number; y0: number; w: number; h: number; // Lage und Größe auf dem Bett (mm)
  spacing: number;   // Abstand der Linien (mm)
  angle: number;     // Spitzenwinkel des V-Stichels (ganz)
  tipDia: number; toolDia: number;
  maxDepth: number;  // größte Tiefe (mm)
  stepDown: number;  // Zustellung je Durchgang (mm)
  lines: number;     // Winkel der Linien in Grad (0 = waagerecht)
}

export interface PhotoPt { x: number; y: number; d: number } // d = Tiefe (positiv)
export interface PhotoPlan {
  /** je Linie die zusammenhängenden Stücke, abwechselnd hin und zurück */
  segs: PhotoPt[][];
  deepest: number;
  /** Anteil der Fläche, an dem die dunkelste gewünschte Nut breiter wäre, als die größte Tiefe erlaubt */
  clipped: number;
  lines: number;
}

export interface PhotoOut { plan: PhotoPlan; lines: string[]; cut: number; air: number; width: number }

/**
 * Linien und G-Code aus dem Helligkeits-Raster (0 = weiß … 1 = schwarz, Zeile 0 oben, nx × ny Punkte über w × h) –
 * rechnet nur Rust (photovcarve.rs, sofort als WebAssembly)
 */
export function photoRun(g: Float32Array, nx: number, ny: number, o: PhotoOpts, feed: number, plunge: number, safeZ: number): PhotoOut {
  const head = new TextEncoder().encode(JSON.stringify({ opts: o, nx, ny, feed, plunge, safeZ }));
  const b = new Uint8Array(4 + head.length + g.length * 4);
  new DataView(b.buffer).setUint32(0, head.length, true);
  b.set(head, 4);
  b.set(new Uint8Array(g.buffer, g.byteOffset, g.length * 4), 4 + head.length);
  const r = rustNowRaw<PhotoOut>("photo_now", b);
  if (!r || !r.plan) throw new Error("photo_now: Rust (WebAssembly) is not available");
  return r;
}

