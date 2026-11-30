/**
 * RELIEF: HÖHENFELD – gemeinsame Grundlage für Relief aus Bild und aus Vektoren
 *
 * Raster aus Knoten über die Fläche w × h (mm). z[j * nx + i] ist die Höhe in mm: 0 = Oberkante, nach unten negativ,
 * j = 0 ist die untere Kante (Y zeigt nach oben, wie an der Maschine). Daraus wird eine Dreiecksfläche, die durch
 * denselben 3D-Dialog läuft wie ein STL-Modell (cam3dDialog.ts → cam3d.rs).
 * Nur Rechnen, keine Oberfläche: läuft im Worker und in den Tests.
 */
import { rustNow } from "../wasm/rustNow.ts";

/** Rechnung nur in Rust (relief.rs, sofort als WebAssembly) */
function reliefNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("relief_parts", args);
  if (r === null) throw new Error(`relief_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const fieldJson = (f: HeightField) => ({ nx: f.nx, ny: f.ny, w: f.w, h: f.h, z: Array.from(f.z) });

export interface HeightField { nx: number; ny: number; w: number; h: number; z: Float32Array }

/** Höchstens so viele Knoten (entspricht 2,4 Mio. Dreiecken) – mehr bringt keine Fräsgenauigkeit, nur Wartezeit */
export const MAX_NODES = 1_200_000;
/** Rastergröße für w × h mm: längste Seite bekommt `longSide` Zellen, Zellen nie kleiner als 0,05 mm */
export const gridFor = (w: number, h: number, longSide: number): { nx: number; ny: number } => reliefNow({ op: "gridFor", w, h, longSide });

/** Weichzeichnen: drei Durchläufe Kastenfilter (fast wie Gauß). sigmaX/Y in Zellen, wirkt direkt auf das Feld. */
export function blur(a: Float32Array, nx: number, ny: number, sigmaX: number, sigmaY: number) {
  a.set(reliefNow<number[]>({ op: "blur", a: Array.from(a), nx, ny, sx: sigmaX, sy: sigmaY }));
}

/** Oberkante genau auf 0 schieben; true = das Feld ist ganz flach (nichts zu fräsen) */
export function normalizeTop(z: Float32Array): boolean {
  const r = reliefNow<{ ok: boolean; z: number[] }>({ op: "normalizeTop", z: Array.from(z) });
  z.set(r.z);
  return r.ok;
}

export const fieldRange = (f: HeightField): number => reliefNow({ op: "fieldRange", f: fieldJson(f) });

/** Fläche als Dreiecke (9 Werte je Dreieck), x 0…w, y 0…h, z wie im Feld. Nur die Oberfläche: mehr braucht der Drop-Cutter nicht */
export const fieldToMesh = (f: HeightField): Float32Array => Float32Array.from(reliefNow<number[]>({ op: "fieldToMesh", f: fieldJson(f) }));

/** Für die Ansicht: Fläche + Seitenwände hinunter bis `bottom` (mm, negativ) als Dreiecke */
export function fieldPreviewTris(f: HeightField, bottom: number): Float32Array {
  const { nx, ny, z } = f;
  const top = fieldToMesh(f);
  const dx = f.w / (nx - 1), dy = f.h / (ny - 1);
  const out = new Float32Array(top.length + 2 * (nx - 1 + ny - 1) * 18 + 18);
  out.set(top);
  let o = top.length;
  const v = (x: number, y: number, h: number) => { out[o++] = x; out[o++] = y; out[o++] = h; };
  const wall = (x0: number, y0: number, z0: number, x1: number, y1: number, z1: number) => {
    v(x0, y0, z0); v(x1, y1, z1); v(x1, y1, bottom);
    v(x0, y0, z0); v(x1, y1, bottom); v(x0, y0, bottom);
  };
  for (let i = 0; i < nx - 1; i++) {
    wall(i * dx, 0, z[i], (i + 1) * dx, 0, z[i + 1]);
    wall((i + 1) * dx, f.h, z[(ny - 1) * nx + i + 1], i * dx, f.h, z[(ny - 1) * nx + i]);
  }
  for (let j = 0; j < ny - 1; j++) {
    wall(f.w, j * dy, z[j * nx + nx - 1], f.w, (j + 1) * dy, z[(j + 1) * nx + nx - 1]);
    wall(0, (j + 1) * dy, z[(j + 1) * nx], 0, j * dy, z[j * nx]);
  }
  // Boden
  v(0, 0, bottom); v(f.w, f.h, bottom); v(f.w, 0, bottom);
  v(0, 0, bottom); v(0, f.h, bottom); v(f.w, f.h, bottom);
  return out;
}

export interface DetailLoss { share: number; worst: number }

/**
 * Wie viel der Fläche erreicht ein Kugelfräser nicht? (für die Warnung im 3D-Dialog)
 * Rechnet die Fläche, die der Kugelfräser wirklich hinterlässt (Kugel von oben aufsetzen, dann die Hüllfläche
 * der Kugeln), auf einem groben Raster und vergleicht mit dem Ziel. Schräge Flächen zählen nicht, nur echte Details.
 *
 * @param sizeX,sizeY,height  Maße im Dialog (können vom Feld abweichen)
 * @param ballR               Radius des Kugelfräsers (mm)
 * @returns share = Anteil der Fläche mit Rest über `max(0,1 mm; 3 % der Höhe)`, worst = größter Rest (mm)
 */
export const detailLoss = (f: HeightField, sizeX: number, sizeY: number, height: number, ballR: number): DetailLoss =>
  reliefNow({ op: "detailLoss", f: fieldJson(f), sizeX, sizeY, height, ballR });
