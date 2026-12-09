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
import type { ToolGeom } from "../toolGraphics.ts";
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
