/**
 * FRÄSERGEBNIS AUS DEM G-CODE (Materialabtrag für die 3D-Ansicht)
 *
 * Das Material ist ein Höhenraster: jede Zelle merkt sich, wie hoch dort noch Material steht (Oberkante Z = 0).
 * Jede Bewegung des G-Codes (Simulations-Leser, Bögen schon in Geraden zerlegt) drückt die Fräserform hinein:
 * an jedem Punkt der Bahn sinkt jede Zelle unter dem Fräser auf die Höhe der Schneide dort.
 *   Schaftfräser/Planfräser: flach · Kugelfräser: Halbkugel · Radiusfräser: flach mit runder Ecke ·
 *   V-Fräser, Fase, Senker, Bohrer: Kegel (mit Spitzen-Durchmesser)
 * Welcher Fräser gerade arbeitet, ergibt sich aus den Werkzeugwechseln (M0/M1/M6) im G-Code.
 * Nur Anzeige – rechnet in Stücken, damit die Oberfläche flüssig bleibt.
 * In der App rechnet das Rust (carveRust.ts, src-tauri/src/carvesim.rs); im Browser, in den Tests und wenn Rust
 * nicht geht, rechnet carveHere() hier. Beide liefern dasselbe (tests/carveSimRust.test.ts).
 */
import { rustNowBin } from "../wasm/rustNow.ts";
import { taperHeight, type ToolGeom } from "../toolGraphics.ts";
import { carveInRust, carveJob, decodeCarve, rustCarveOn } from "./carveRust.ts";

export interface CarveResult {
  nx: number; ny: number;      // Zellen
  x0: number; y0: number;      // linke untere Ecke (mm)
  cell: number;                // Zellgröße (mm)
  h: Float32Array;             // Höhe je Zelle (≤ 0), h[j * nx + i]
  minZ: number;                // tiefste gefräste Stelle
  moves: number;               // Schnittbewegungen
}

const MAX_CELLS = 5_000_000;

export interface Kernel { di: Int32Array; dj: Int32Array; dz: Float32Array; dist: Float32Array; R: number }

/** Höhe der Schneide über der Spitze im Abstand r von der Mitte (Infinity = außerhalb) */
export function profile(tool: ToolGeom | null): (r: number) => number {
  const R = Math.max(0.05, (tool?.diameter ?? 3) / 2);
  const type = tool?.type ?? "endmill";
  if (type === "ball") return r => (r > R ? Infinity : R - Math.sqrt(Math.max(0, R * R - r * r)));
  if (type === "bullnose") {
    const cr = Math.min(R, Math.max(0, tool?.cornerR ?? 0)), flat = R - cr;
    return r => (r > R ? Infinity : r <= flat ? 0 : cr - Math.sqrt(Math.max(0, cr * cr - (r - flat) ** 2)));
  }
  if (type === "vbit" || type === "chamfer" || type === "countersink" || type === "drill" || type === "spotdrill") {
    const half = ((tool?.angle || (type === "drill" ? 118 : 90)) * Math.PI) / 360;
    const tr = Math.min(R, Math.max(0, (tool?.tipDia ?? 0) / 2)), k = 1 / Math.tan(Math.max(0.05, half));
    return r => (r > R ? Infinity : r <= tr ? 0 : (r - tr) * k);
  }
  if (type === "taper" && tool) return r => (r > R ? Infinity : taperHeight(tool, r));
  return r => (r > R ? Infinity : 0);
}

export function kernel(tool: ToolGeom | null, c: number): Kernel {
  const R = Math.max(0.05, (tool?.diameter ?? 3) / 2);
  const f = profile(tool);
  const n = Math.ceil(R / c);
  const list: [number, number, number, number][] = [];
  for (let j = -n; j <= n; j++) for (let i = -n; i <= n; i++) {
    const d = Math.hypot(i, j) * c;
    if (d <= R + c * 0.5) { const z = f(Math.min(d, R)); list.push([i, j, z, d]); }
  }
  list.sort((a, b) => a[3] - b[3]);
  return {
    di: Int32Array.from(list.map(q => q[0])), dj: Int32Array.from(list.map(q => q[1])),
    dz: Float32Array.from(list.map(q => q[2])), dist: Float32Array.from(list.map(q => q[3])), R
  };
}

/**
 * Zellen um den Fräser für den genauen Abdruck: etwas größer als der Fräser, weil seine Mitte nicht auf einer
 * Zellmitte liegen muss. Die Höhe kommt dann aus dem echten Abstand (profile), nicht aus dieser Liste.
 */
export function exactKernel(tool: ToolGeom | null, c: number): Kernel {
  const k = kernel({ ...(tool ?? {}), type: "endmill", diameter: (tool?.diameter ?? 3) + 2 * c } as ToolGeom, c);
  return { ...k, R: Math.max(0.05, (tool?.diameter ?? 3) / 2) };
}

/**
 * @param tools      Fräser je Abschnitt (Abschnitt = zwischen zwei Werkzeugwechseln); fehlt einer: 3-mm-Schaftfräser
 * @param onProgress 0…1; gibt false zurück = abbrechen
 */
export async function carve(lines: string[], tools: (ToolGeom | null)[], onProgress: (f: number) => boolean, maxCells = MAX_CELLS): Promise<CarveResult | null> {
  if (rustCarveOn(tools, maxCells)) {
    try { return await carveInRust(lines, tools, onProgress, maxCells); } catch { /* weiter mit TypeScript */ }
  }
  return carveHere(lines, tools, onProgress, maxCells);
}

/** Dieselbe Rechnung sofort in Rust (carvesim.rs als WebAssembly) – Browser-Vorschau, Tests, Ersatz wenn die Brücke nicht geht */
export async function carveHere(lines: string[], tools: (ToolGeom | null)[], onProgress: (f: number) => boolean, maxCells = MAX_CELLS): Promise<CarveResult | null> {
  const job = carveJob(tools, maxCells);
  if (job === null) throw new Error("carvesim: job");
  const head = new TextEncoder().encode(job), text = new TextEncoder().encode(lines.join("\n"));
  const body = new Uint8Array(4 + head.length + text.length);
  new DataView(body.buffer).setUint32(0, head.length, true);
  body.set(head, 4);
  body.set(text, 4 + head.length);
  const r = rustNowBin("carve_now", body);
  if (!r) throw new Error("carve_now: Rust (WebAssembly) is not available");
  onProgress(1);
  return decodeCarve(r.body);
}
