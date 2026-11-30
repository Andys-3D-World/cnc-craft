/**
 * G-CODE-LESER FÜR DIE SIMULATION
 *
 * Wandelt G-Code in eine Liste von Bewegungen um (gerade Stücke; Bögen werden fein unterteilt).
 * Jede Bewegung weiß, aus welcher Zeile sie stammt und wann sie beginnt (Zeitschätzung).
 *
 * Verstanden wird: G0/G1/G2/G3 (I/J/K- und R-Schreibweise, auch Helix) in allen drei Ebenen (G17/G18/G19), G20/G21,
 * G90/G91, G90.1/G91.1 (Mittelpunkt absolut/relativ), G92 bis G92.3 (Nullpunkt im Job verschieben),
 * F (Vorschub), M3/M4/M5 (Spindel/Laser/Plasma an/aus, S0 = aus), G4 (Warten, zählt zur Zeit),
 * G38.x (Antasten – wird nicht nachgebildet), Kommentare ( ) und ;
 * A (Drehachse, Grad): nur gemerkt (a0/a1) – die Anzeige um den Zylinder macht sim/rotarySim.ts
 * Bohrzyklen G73/G74/G81–G85/G89 (G98/G99, R/Z/Q/P bleiben gültig bis G80) – so, wie cycles.rs sie
 * vor dem Senden in G0/G1 umwandelt
 * Alles andere kommt in „notes“ (simNotes.ts) – die Bahn wird dann nicht stillschweigend falsch gezeigt
 *
 * Bewegungsarten:  0 = Eilgang (G0), 1 = Schnitt (G1-G3 mit Werkzeug an), 2 = Leerfahrt (G1 mit Werkzeug aus)
 * Enthält die Datei gar keine M3/M4/M5-Befehle, gilt jede G1-G3-Bewegung als Schnitt.
 */

import { rustNowBin } from "../wasm/rustNow.ts";
import { decodeProgram, rustParseOpts } from "./parseRust.ts";
import { type MotionLimits } from "./motionPlan.ts";
import { type SimNote } from "./simNotes.ts";

export const MOVE_RAPID = 0;
export const MOVE_CUT = 1;
export const MOVE_TRAVEL = 2;

export interface SimProgram {
  lines: string[];
  n: number;
  x0: Float32Array; y0: Float32Array; z0: Float32Array;
  x1: Float32Array; y1: Float32Array; z1: Float32Array;
  type: Uint8Array;
  line: Uint32Array;          // Zeilennummer (0-basiert) der Bewegung
  t0: Float64Array;           // Startzeit in Sekunden
  dur: Float32Array;          // Dauer in Sekunden
  /** mit Beschleunigung gerechnet: Dauer ohne Rampen (daraus liest die Laser-Vorschau den programmierten Vorschub) */
  durPlain?: Float32Array;
  /** Werte, mit denen die Zeit gerechnet ist (fehlt = ohne Beschleunigung) */
  motion?: MotionLimits;
  totalTime: number;
  cutLength: number;
  rapidLength: number;
  bounds: { minX: number; minY: number; minZ: number; maxX: number; maxY: number; maxZ: number };
  cutMinZ: number;            // tiefste Schnitt-Höhe
  cutMaxZ: number;
  /** was die Simulation nicht nachbildet (fehlt = nichts) */
  notes?: SimNote[];
  /** nur wenn der G-Code eine A-Achse hat: Winkel (Grad) am Anfang/Ende jeder Bewegung */
  a0?: Float32Array; a1?: Float32Array;
  /** um die Drehachse gewickelt (rotarySim.ts): Achse bei y = 0, z = −R; flat = Maße vor dem Wickeln */
  rotary?: {
    R: number; flat: SimProgram["bounds"]; aMin: number; aMax: number; along: "x" | "y";
    stock: import("../rotaryStock").RotaryStock;
    depth: Float32Array;    // Tiefe je Bewegung unter der Oberfläche (für die Farben)
    /** nicht rund: Teil-Winkel je Bewegung (rad) und die Bewegungen im Raster des Materialabtrags (simCarve.ts) */
    theta?: Float32Array;
    raster?: {
      x0: Float32Array; y0: Float32Array; z0: Float32Array;
      x1: Float32Array; y1: Float32Array; z1: Float32Array;
      face: Int16Array | null;   // Eckig: Fläche je Bewegung, −1 = beim Drehen
    };
  };
}

export interface ParseOptions {
  rapidRate?: number;   // mm/min für G0 (Schätzung)
  defaultFeed?: number; // mm/min, falls kein F angegeben
  arcTol?: number;      // mm, Genauigkeit der Bogen-Unterteilung
  motion?: MotionLimits; // Zeit mit Beschleunigung rechnen (motionPlan.ts); ohne: einfache Schätzung Weg/Vorschub
}

export function parseGcodeProgram(lines: string[], opts: ParseOptions = {}): SimProgram {
  // nur Rust (gcodesim.rs, sofort als WebAssembly): Kopf mit den Einstellungen, dann der Text
  const head = new TextEncoder().encode(rustParseOpts(opts)), text = new TextEncoder().encode(lines.join("\n"));
  const body = new Uint8Array(4 + head.length + text.length);
  new DataView(body.buffer).setUint32(0, head.length, true);
  body.set(head, 4);
  body.set(text, 4 + head.length);
  const r = rustNowBin("sim_parse", body);
  if (!r) throw new Error("sim_parse: Rust (WebAssembly) is not available");
  return decodeProgram(r.body, lines, opts);
}

/** Index der Bewegung, die zur Zeit t läuft (binäre Suche) */
export function moveAtTime(p: SimProgram, t: number): number {
  if (p.n === 0) return -1;
  if (t <= 0) return 0;
  if (t >= p.totalTime) return p.n - 1;
  let lo = 0, hi = p.n - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (p.t0[mid] <= t) lo = mid; else hi = mid - 1;
  }
  return lo;
}

/** Erste Bewegung, die aus Zeile >= line stammt (für "springe zu Zeile") */
export function firstMoveOfLine(p: SimProgram, line: number): number {
  let lo = 0, hi = p.n;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (p.line[mid] < line) lo = mid + 1; else hi = mid;
  }
  return lo;
}

/** Werkzeugposition zur Zeit t */
export function positionAt(p: SimProgram, t: number): { i: number; frac: number; x: number; y: number; z: number } {
  const i = moveAtTime(p, t);
  if (i < 0) return { i: -1, frac: 0, x: 0, y: 0, z: 0 };
  const d = p.dur[i];
  const frac = d > 0 ? Math.max(0, Math.min(1, (t - p.t0[i]) / d)) : 1;
  return {
    i, frac,
    x: p.x0[i] + (p.x1[i] - p.x0[i]) * frac,
    y: p.y0[i] + (p.y1[i] - p.y0[i]) * frac,
    z: p.z0[i] + (p.z1[i] - p.z0[i]) * frac
  };
}

/** Zeitpunkt, an dem alle Bewegungen VOR einer Zeile fertig sind (für die Live-Anzeige) */
export function timeBeforeLine(p: SimProgram, line: number): number {
  const i = firstMoveOfLine(p, line);
  if (i >= p.n) return p.totalTime;
  return p.t0[i];
}
