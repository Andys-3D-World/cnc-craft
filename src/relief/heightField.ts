/**
 * RELIEF: HÖHENFELD – gemeinsame Grundlage für Relief aus Bild und aus Vektoren
 *
 * Raster aus Knoten über die Fläche w × h (mm). z[j * nx + i] ist die Höhe in mm: 0 = Oberkante, nach unten negativ,
 * j = 0 ist die untere Kante (Y zeigt nach oben, wie an der Maschine). Daraus wird eine Dreiecksfläche, die durch
 * denselben 3D-Dialog läuft wie ein STL-Modell (cam3dDialog.ts → cam3d.rs).
 * Gerechnet wird nur in Rust (relief.rs, sofort als WebAssembly).
 */
import { rustNow, rustNowBin } from "../wasm/rustNow.ts";

/** Rechnung nur in Rust (relief.rs, sofort als WebAssembly) */
function reliefNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("relief_parts", args);
  if (r === null) throw new Error(`relief_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
/** Rechnung am Höhenfeld: Kopf als JSON, die Höhen als Rohdaten (große Felder: keine Zahlenliste als Text) */
function fieldNow(f: HeightField, args: Record<string, unknown> & { op: string }): { head: any; body: ArrayBuffer } {
  const head = new TextEncoder().encode(JSON.stringify({ ...args, nx: f.nx, ny: f.ny, w: f.w, h: f.h }));
  const z = f.z instanceof Float32Array ? f.z : Float32Array.from(f.z), data = new Uint8Array(4 + head.length + z.byteLength);
  new DataView(data.buffer).setUint32(0, head.length, true);
  data.set(head, 4);
  data.set(new Uint8Array(z.buffer, z.byteOffset, z.byteLength), 4 + head.length);
  const r = rustNowBin("relief_field", data);
  if (!r) throw new Error(`relief_field ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}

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

export const fieldRange = (f: HeightField): number => fieldNow(f, { op: "range" }).head.v;

/** Fläche als Dreiecke (9 Werte je Dreieck), x 0…w, y 0…h, z wie im Feld. Nur die Oberfläche: mehr braucht der Drop-Cutter nicht */
export const fieldToMesh = (f: HeightField): Float32Array => new Float32Array(fieldNow(f, { op: "mesh" }).body);

/** Für die Ansicht: Fläche + Seitenwände hinunter bis `bottom` (mm, negativ) als Dreiecke */
export const fieldPreviewTris = (f: HeightField, bottom: number): Float32Array => new Float32Array(fieldNow(f, { op: "preview", bottom }).body);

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
  fieldNow(f, { op: "loss", sizeX, sizeY, height, ballR }).head.v;
