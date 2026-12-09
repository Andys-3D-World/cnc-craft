/**
 * BILDGRAVUR – Einstellungen, Voreinstellungen und Aufrufe. Gerechnet wird nur in Rust (src-tauri/src/imgraster.rs):
 * hier sofort als WebAssembly (imgraster_parts), in der App für die Anzeige über die Brücke (rasterRust.ts). Graustufen aus
 * RGBA, die Bildkurve als Tabelle, „Automatisch verbessern“ und die Kennzahlen rechnet src-wasm/imgextra.rs (imgraster_info).
 *
 * Ablauf: Graustufen (0 = schwarz, 1 = weiß) → auf das Gravur-Raster umrechnen (1 Bildpunkt = Linienabstand)
 *         → verbessern (Schwarz-/Weißpunkt, Gamma, Helligkeit, Kontrast, Entrauschen, Schärfen, Umkehren)
 *         → Rasterverfahren → „burn“ je Bildpunkt 0…1 (1 = Laser voll an).
 *
 * Rasterverfahren:
 *   threshold  Schwarz/Weiß an einer Schwelle
 *   floyd, jarvis, stucki, atkinson, sierra   Fehlerverteilung (Dithering), Zeilen abwechselnd (Schlangenlinie)
 *   bayer      geordnetes Raster 8×8
 *   halftone   Punktraster (runde Punkte in Zellen, Größe = Helligkeit, Winkel einstellbar)
 *   lines      Linienraster (Linien, Dicke = Helligkeit, Winkel einstellbar)
 *   gray       Graustufen: keine Punkte, die Leistung folgt der Helligkeit
 * Bildeffekte (Zellgröße/Winkel einstellbar):
 *   stipple    Punkte in einem leicht verwackelten Raster – wirkt wie von Hand getupft
 *   spiral     eine einzige Spirale von der Mitte aus, dicker wo es dunkel ist
 *   waves      Wellenlinien, dicker wo es dunkel ist
 *   crosshatch Kreuzschraffur wie mit dem Stift: je dunkler, desto mehr Lagen (schräg, gegenschräg, waagerecht)
 */

export type RasterMethod = "threshold" | "floyd" | "jarvis" | "stucki" | "atkinson" | "sierra" | "bayer" | "halftone" | "lines" | "gray"
  | "stipple" | "spiral" | "waves" | "crosshatch";
export const RASTER_METHODS: RasterMethod[] = ["jarvis", "floyd", "stucki", "atkinson", "sierra", "bayer", "halftone", "lines", "threshold", "gray",
  "stipple", "spiral", "waves", "crosshatch"];
/** Verfahren mit Zellgröße + Winkel */
export const CELL_METHODS: RasterMethod[] = ["halftone", "lines", "stipple", "spiral", "waves", "crosshatch"];

/** Gravurtypen (wie Voreinstellungen): Verfahren + passende Werte */
export type EngravePreset = "photo" | "graphic" | "bw" | "lines" | "dots" | "newspaper";
export const ENGRAVE_PRESETS: EngravePreset[] = ["photo", "graphic", "bw", "lines", "dots", "newspaper"];

export interface Adjust {
  black: number;      // Schwarzpunkt 0…1 (alles darunter wird schwarz)
  white: number;      // Weißpunkt 0…1
  gamma: number;      // 0.3…3 (über 1 = Mitteltöne heller)
  brightness: number; // -100…100
  contrast: number;   // -100…100
  sharpen: number;    // 0…100
  denoise: number;    // 0…3 (Weichzeichnen vor dem Schärfen)
  invert: boolean;    // für Acryl / dunkles Material
  local?: number;     // 0…100: lokaler Kontrast (Details in Fell, Haaren, Fassaden), mit Schutz vor hellen Kanten
  curve?: number[][]; // Bildkurve: Punkte [ein, aus] 0…1, sortiert, mit Anfang (x = 0) und Ende (x = 1)
}
export const NO_ADJUST: Adjust = { black: 0, white: 1, gamma: 1, brightness: 0, contrast: 0, sharpen: 0, denoise: 0, invert: false };

export interface RasterSettings {
  method: RasterMethod;
  threshold: number; // 0…1 (nur „threshold“)
  cell: number;      // Zellgröße in Raster-Punkten (Punkt-/Linienraster)
  angle: number;     // Winkel des Punkt-/Linienrasters in Grad
}

export function presetSettings(p: EngravePreset): { raster: RasterSettings; adjust: Partial<Adjust>; auto: boolean } {
  const r = (method: RasterMethod, cell = 6, angle = 0): RasterSettings => ({ method, threshold: 0.5, cell, angle });
  switch (p) {
    case "photo": return { raster: r("jarvis"), adjust: { sharpen: 35 }, auto: true };
    case "graphic": return { raster: r("atkinson"), adjust: { contrast: 20, sharpen: 20 }, auto: true };
    case "bw": return { raster: r("threshold"), adjust: {}, auto: false };
    case "lines": return { raster: r("lines", 6), adjust: { sharpen: 20 }, auto: true };
    case "dots": return { raster: r("halftone", 5, 0), adjust: {}, auto: true };
    case "newspaper": return { raster: r("halftone", 7, 45), adjust: { contrast: 15 }, auto: true };
  }
}

import { rustNowBin } from "../wasm/rustNow.ts";

/** Ein Schritt in Rust (imgraster.rs): Kopf (op, Maße, Einstellungen) + Graustufen hinein, Ergebnis heraus */
function inRust(head: Record<string, unknown>, g: Float32Array): Float32Array {
  const json = new TextEncoder().encode(JSON.stringify(head));
  const data = new Uint8Array(4 + json.length + g.length * 4);
  new DataView(data.buffer).setUint32(0, json.length, true);
  data.set(json, 4);
  data.set(new Uint8Array(g.buffer, g.byteOffset, g.length * 4), 4 + json.length);
  const r = rustNowBin("imgraster_parts", data);
  if (!r) throw new Error(`image engraving (${String(head.op)}): no answer from Rust (WebAssembly)`);
  return new Float32Array(r.body);
}
/** Rest der Bildgravur in Rust (src-wasm/imgextra.rs): Kopf + Rohdaten hinein; Antwort-Kopf und Zahlen (f32) heraus */
function info(head: Record<string, unknown>, bytes: Uint8Array): { head: any; floats: Float32Array } {
  const json = new TextEncoder().encode(JSON.stringify(head));
  const data = new Uint8Array(4 + json.length + bytes.length);
  new DataView(data.buffer).setUint32(0, json.length, true);
  data.set(json, 4);
  data.set(bytes, 4 + json.length);
  const r = rustNowBin("imgraster_info", data);
  if (!r) throw new Error(`image engraving (${String(head.op)}): no answer from Rust (WebAssembly)`);
  return { head: r.head, floats: new Float32Array(r.body) };
}
/** Einstellungen so, wie Rust sie liest (nur die bekannten Felder) */
export const adjustJson = (a: Adjust) => ({ black: a.black, white: a.white, gamma: a.gamma, brightness: a.brightness, contrast: a.contrast,
  sharpen: a.sharpen, denoise: a.denoise, invert: !!a.invert, local: a.local, curve: a.curve });

// ---------------------------------------------------------------------
// Graustufen + Umrechnen aufs Raster
// ---------------------------------------------------------------------

/** RGBA → Grau 0…1 (durchsichtig = weiß, also kein Laser) */
export function toGray(data: Uint8ClampedArray, n: number): Float32Array {
  return info({ op: "gray" }, new Uint8Array(data.buffer, data.byteOffset, n * 4)).floats;
}

/** Auf gw × gh umrechnen: verkleinern = Mittelwert der Fläche, vergrößern = bilinear (Rust: imgraster.rs) */
export function resample(src: Float32Array, sw: number, sh: number, gw: number, gh: number): Float32Array {
  return inRust({ op: "resample", w: sw, h: sh, gw, gh }, src);
}

/**
 * Hintergrund entfernen: Farbe des Randes (Median aller Randpunkte) gilt als Hintergrund; von allen Rändern aus
 * werden zusammenhängende Punkte, die höchstens „tol“ (0…100) davon abweichen, weiß (= kein Laser).
 * Innen liegende Flächen in derselben Farbe bleiben erhalten, wenn das Motiv sie umschließt. (Rust: imgraster.rs)
 */
export function removeBackground(g: Float32Array, w: number, h: number, tol: number): Float32Array {
  return inRust({ op: "removeBg", w, h, tol }, g);
}

// ---------------------------------------------------------------------
// Verbessern
// ---------------------------------------------------------------------

/** Ist die Kurve nur die Diagonale (ändert nichts)? (Rust: imgraster.rs) */
export function curveIsIdentity(c?: number[][]): boolean {
  return info({ op: "identity", pts: c ?? null }, new Uint8Array(0)).head.ok === true;
}

/**
 * Bildkurve als Tabelle mit 256 Werten: weiche Kurve durch die Punkte, die nie „überschwingt“
 * (monotone kubische Interpolation nach Fritsch–Carlson) – wie die Gradationskurve in Bildprogrammen.
 */
export function curveLut(pts: number[][]): Float32Array {
  return info({ op: "lut", pts }, new Uint8Array(0)).floats;
}

/** Bild verbessern (Schwarz-/Weißpunkt, Gamma, Helligkeit, Kontrast, Kurve, lokaler Kontrast, Entrauschen, Schärfen, Umkehren) – Rust */
export function applyAdjust(src: Float32Array, w: number, h: number, a: Adjust): Float32Array {
  return inRust({ op: "adjust", w, h, adjust: adjustJson(a) }, src);
}

/** Profile für „Automatisch verbessern“: behutsam (natürlich) oder kräftig (mehr Kontrast und Details) */
export type AutoProfile = "gentle" | "strong";

/** Werte für „Automatisch verbessern“: Tonwerte spreizen, Mitteltöne ausgleichen, etwas schärfen (Rust: imgextra.rs) */
export function autoAdjust(g: Float32Array, base: Partial<Adjust> = {}, profile: AutoProfile = "gentle"): Adjust {
  const a = info({ op: "auto", strong: profile === "strong" }, new Uint8Array(g.buffer, g.byteOffset, g.length * 4)).head as Pick<Adjust, "black" | "white" | "gamma" | "local" | "contrast" | "sharpen">;
  return { ...NO_ADJUST, ...a, ...base };
}

/**
 * Vorschau-Pixel (RGBA) des gerasterten Bildes: gebrannt = dunkelbraun, frei = helles Holz; mit tint in dieser Farbe, so
 * deckend wie gebrannt. In Stücken, damit ein großes Foto nicht auf einmal ganz in den Speicher von Rust muss
 */
export function burnPixels(burn: Float32Array, tint?: [number, number, number]): Uint8ClampedArray<ArrayBuffer> {
  const px = new Uint8ClampedArray(burn.length * 4), STEP = 1 << 18;
  for (let i = 0; i < burn.length; i += STEP) {
    const part = burn.subarray(i, i + STEP), head = new TextEncoder().encode(JSON.stringify({ op: "pixels", tint: tint ?? null }));
    const data = new Uint8Array(4 + head.length + part.length * 4);
    new DataView(data.buffer).setUint32(0, head.length, true);
    data.set(head, 4);
    data.set(new Uint8Array(part.buffer, part.byteOffset, part.length * 4), 4 + head.length);
    const r = rustNowBin("imgraster_info", data);
    if (!r) break; // der Rest bleibt durchsichtig
    px.set(new Uint8Array(r.body), i * 4);
  }
  return px;
}

/** Kennzahlen für die Bewertung vorher/nachher */
export function stats(g: Float32Array, w: number, h: number): { mean: number; contrast: number; detail: number; clipped: number } {
  return info({ op: "stats", w, h }, new Uint8Array(g.buffer, g.byteOffset, g.length * 4)).head;
}

// ---------------------------------------------------------------------
// Rasterverfahren
// ---------------------------------------------------------------------

/** Rasterverfahren → „burn“ je Bildpunkt 0…1 (1 = Laser voll an) – Rust */
export function rasterize(g: Float32Array, w: number, h: number, s: RasterSettings): Float32Array {
  return inRust({ op: "rasterize", w, h, raster: { method: s.method, threshold: s.threshold, cell: s.cell, angle: s.angle } }, g);
}
