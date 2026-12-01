/**
 * BILDGRAVUR – Einstellungen, Voreinstellungen und Aufrufe. Gerechnet wird nur in Rust (src-tauri/src/imgraster.rs):
 * hier sofort als WebAssembly (imgraster_parts), in der App für die Anzeige über die Brücke (rasterRust.ts). Im TypeScript
 * bleiben Graustufen aus RGBA, die Bildkurve als Tabelle (für ihre Zeichnung), „Automatisch verbessern“ und die Kennzahlen.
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
/** Einstellungen so, wie Rust sie liest (nur die bekannten Felder) */
export const adjustJson = (a: Adjust) => ({ black: a.black, white: a.white, gamma: a.gamma, brightness: a.brightness, contrast: a.contrast,
  sharpen: a.sharpen, denoise: a.denoise, invert: !!a.invert, local: a.local, curve: a.curve });

// ---------------------------------------------------------------------
// Graustufen + Umrechnen aufs Raster
// ---------------------------------------------------------------------

/** RGBA → Grau 0…1 (durchsichtig = weiß, also kein Laser) */
export function toGray(data: Uint8ClampedArray, n: number): Float32Array {
  const g = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const a = data[i * 4 + 3] / 255;
    const y = (0.299 * data[i * 4] + 0.587 * data[i * 4 + 1] + 0.114 * data[i * 4 + 2]) / 255;
    g[i] = y * a + (1 - a);
  }
  return g;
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

/** Ist die Kurve nur die Diagonale (ändert nichts)? */
export function curveIsIdentity(c?: number[][]): boolean {
  return !c || c.length < 2 || c.every(p => Math.abs(p[0] - p[1]) < 1e-4);
}

/**
 * Bildkurve als Tabelle mit 256 Werten: weiche Kurve durch die Punkte, die nie „überschwingt“
 * (monotone kubische Interpolation nach Fritsch–Carlson) – wie die Gradationskurve in Bildprogrammen.
 */
export function curveLut(pts: number[][]): Float32Array {
  const p = pts.map(q => [Math.min(1, Math.max(0, q[0])), Math.min(1, Math.max(0, q[1]))]).sort((a, b) => a[0] - b[0]);
  const lut = new Float32Array(256);
  const n = p.length;
  if (n < 2) { for (let i = 0; i < 256; i++) lut[i] = i / 255; return lut; }
  const d: number[] = [], m: number[] = new Array(n).fill(0);
  for (let i = 0; i < n - 1; i++) d.push((p[i + 1][1] - p[i][1]) / Math.max(1e-6, p[i + 1][0] - p[i][0]));
  m[0] = d[0]; m[n - 1] = d[n - 2];
  for (let i = 1; i < n - 1; i++) m[i] = d[i - 1] * d[i] <= 0 ? 0 : (d[i - 1] + d[i]) / 2;
  for (let i = 0; i < n - 1; i++) {
    if (Math.abs(d[i]) < 1e-9) { m[i] = 0; m[i + 1] = 0; continue; }
    const a = m[i] / d[i], b = m[i + 1] / d[i], r = a * a + b * b;
    if (r > 9) { const k = 3 / Math.sqrt(r); m[i] = k * a * d[i]; m[i + 1] = k * b * d[i]; }
  }
  for (let k = 0; k < 256; k++) {
    const x = k / 255;
    let i = 0;
    while (i < n - 2 && x > p[i + 1][0]) i++;
    let y: number;
    if (x <= p[0][0]) y = p[0][1];
    else if (x >= p[n - 1][0]) y = p[n - 1][1];
    else {
      const h = p[i + 1][0] - p[i][0], t = (x - p[i][0]) / h, t2 = t * t, t3 = t2 * t;
      y = (2 * t3 - 3 * t2 + 1) * p[i][1] + (t3 - 2 * t2 + t) * h * m[i] + (-2 * t3 + 3 * t2) * p[i + 1][1] + (t3 - t2) * h * m[i + 1];
    }
    lut[k] = Math.min(1, Math.max(0, y));
  }
  return lut;
}

/** Bild verbessern (Schwarz-/Weißpunkt, Gamma, Helligkeit, Kontrast, Kurve, lokaler Kontrast, Entrauschen, Schärfen, Umkehren) – Rust */
export function applyAdjust(src: Float32Array, w: number, h: number, a: Adjust): Float32Array {
  return inRust({ op: "adjust", w, h, adjust: adjustJson(a) }, src);
}

/** Profile für „Automatisch verbessern“: behutsam (natürlich) oder kräftig (mehr Kontrast und Details) */
export type AutoProfile = "gentle" | "strong";

/** Werte für „Automatisch verbessern“: Tonwerte spreizen, Mitteltöne ausgleichen, etwas schärfen */
export function autoAdjust(g: Float32Array, base: Partial<Adjust> = {}, profile: AutoProfile = "gentle"): Adjust {
  const strong = profile === "strong";
  const hist = new Uint32Array(256);
  for (let i = 0; i < g.length; i++) hist[Math.min(255, Math.max(0, Math.round(g[i] * 255)))]++;
  const pct = (p: number) => { let n = 0; const want = p * g.length; for (let i = 0; i < 256; i++) { n += hist[i]; if (n >= want) return i / 255; } return 1; };
  // kräftig: mehr abschneiden (ganz dunkle/helle Ränder des Histogramms), behutsam: fast nichts
  let black = pct(strong ? 0.012 : 0.005), white = pct(strong ? 0.992 : 0.997);
  if (white - black < 0.1) { black = 0; white = 1; }
  const m = Math.min(0.95, Math.max(0.05, (pct(0.5) - black) / Math.max(0.02, white - black)));
  // Mittelton auf etwa 0,55 bringen (eine Laser-Gravur wirkt sonst schnell zu dunkel)
  const gamma = Math.min(2.2, Math.max(0.5, Math.log(m) / Math.log(0.55)));
  // flache Bilder (wenig Streuung) bekommen mehr lokalen Kontrast
  let s = 0, s2 = 0;
  for (let i = 0; i < g.length; i++) { s += g[i]; s2 += g[i] * g[i]; }
  const sd = Math.sqrt(Math.max(0, s2 / g.length - (s / g.length) ** 2));
  const flat = Math.min(1, Math.max(0, (0.25 - sd) / 0.15));
  const local = Math.round(strong ? 35 + 25 * flat : 15 + 15 * flat);
  return { ...NO_ADJUST, black: +black.toFixed(3), white: +white.toFixed(3), gamma: +gamma.toFixed(2),
    contrast: strong ? 5 : 0, sharpen: strong ? 35 : 20, local, ...base };
}

/** Kennzahlen für die Bewertung vorher/nachher */
export function stats(g: Float32Array, w: number, h: number): { mean: number; contrast: number; detail: number; clipped: number } {
  let s = 0, s2 = 0, clip = 0, grad = 0;
  for (let i = 0; i < g.length; i++) { s += g[i]; s2 += g[i] * g[i]; if (g[i] < 0.02 || g[i] > 0.98) clip++; }
  for (let y = 0; y < h - 1; y++) for (let x = 0; x < w - 1; x++) {
    const i = y * w + x;
    grad += Math.abs(g[i + 1] - g[i]) + Math.abs(g[i + w] - g[i]);
  }
  const mean = s / g.length;
  return { mean, contrast: Math.sqrt(Math.max(0, s2 / g.length - mean * mean)), detail: grad / Math.max(1, (w - 1) * (h - 1)), clipped: clip / g.length };
}

// ---------------------------------------------------------------------
// Rasterverfahren
// ---------------------------------------------------------------------

/** Rasterverfahren → „burn“ je Bildpunkt 0…1 (1 = Laser voll an) – Rust */
export function rasterize(g: Float32Array, w: number, h: number, s: RasterSettings): Float32Array {
  return inRust({ op: "rasterize", w, h, raster: { method: s.method, threshold: s.threshold, cell: s.cell, angle: s.angle } }, g);
}
