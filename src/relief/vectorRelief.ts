/**
 * RELIEF AUS VEKTOREN: geschlossene Konturen (Text, Logos) werden erhaben.
 * Innen/Außen nach gerade/ungerade (even-odd): Löcher in Buchstaben bleiben Löcher.
 * Die Höhe hängt am Abstand zur nächsten Kontur (Abstandsfeld auf dem Raster, Abstand zur echten Strecke, nicht zum Pixel).
 * Hintergrund = tiefste Höhe, höchste Stelle = 0 (Material-Oberkante).
 */
import { rustNow } from "../wasm/rustNow.ts";
import { buildRelief } from "./reliefBuild.ts";
import { type HeightField } from "./heightField.ts";

function reliefNow<T>(args: Record<string, unknown> & { op: string }): T {
  const r = rustNow<T>("relief_parts", args);
  if (r === null) throw new Error(`relief_parts ${args.op}: Rust (WebAssembly) is not available`);
  return r;
}
const loopsJson = (loops: VPt[][]) => loops.map(l => l.map(p => ({ x: p.x, y: p.y })));

export interface VPt { x: number; y: number }

export type ReliefProfile = "round" | "slope" | "dome";

export interface VectorReliefOpts {
  /** größte Höhe (mm) */
  height: number;
  /** Kante: runde Kante, schräge Kante, Kuppel */
  profile: ReliefProfile;
  /** Breite der Kante (mm). Kuppel: 0 = bis zur dicksten Stelle */
  width: number;
  /** Fläche rund um die Konturen (mm) */
  pad: number;
  /** Weichzeichnen in mm: glättet Grate auf der Mittellinie, die Außenkontur bleibt */
  smooth: number;
  /** Zellen auf der längsten Seite */
  long: number;
}

export interface VectorField { field: HeightField; x0: number; y0: number; flat: boolean }

/** Rahmen der Konturen – rechnet nur Rust (relief.rs; keine endliche Zahl hin und zurück als Text). Ohne Antwort ein Fehler */
export function loopBounds(loops: VPt[][]): { x0: number; y0: number; x1: number; y1: number } {
  const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);
  const r = reliefNow<Record<"x0" | "y0" | "x1" | "y1", number | string>>({ op: "loopBounds", loops: loops.map(l => l.map(p => ({ x: plain(p.x), y: plain(p.y) }))) });
  return { x0: Number(r.x0), y0: Number(r.y0), x1: Number(r.x1), y1: Number(r.y1) };
}

/** Knoten innerhalb nach gerade/ungerade: Zeile für Zeile die Kreuzungen sortieren */
export const insideMask = (loops: VPt[][], x0: number, y0: number, dx: number, dy: number, nx: number, ny: number): Uint8Array =>
  Uint8Array.from(reliefNow<number[]>({ op: "insideMask", loops: loopsJson(loops), x0, y0, dx, dy, nx, ny }));

/**
 * Abstand jedes Knotens zur nächsten Kontur (mm). Jeder Knoten merkt sich die nächste Strecke und gibt sie an die
 * Nachbarn weiter (zwei Durchläufe in jede Richtung) – geht in linearer Zeit, auch bei vielen Tausend Strecken.
 */
export const contourDistance = (loops: VPt[][], x0: number, y0: number, dx: number, dy: number, nx: number, ny: number): Float32Array =>
  Float32Array.from(reliefNow<number[]>({ op: "contourDistance", loops: loopsJson(loops), x0, y0, dx, dy, nx, ny }));

/** Konturen (mm, Y nach oben) → Höhenfeld. (x0, y0) = linke untere Ecke auf dem Bett */
export function loopsToField(loops: VPt[][], o: VectorReliefOpts): VectorField | null {
  // nur Rust (relief.rs, sofort als WebAssembly)
  const r = buildRelief({ kind: "vector", loops, opts: o });
  return r && { field: r.field, x0: r.x0, y0: r.y0, flat: r.flat };
}
