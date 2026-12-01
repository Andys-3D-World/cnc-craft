/**
 * ISOLATIONSBAHNEN – gerechnet nur in Rust (src-tauri/src/pcbiso.rs; hier sofort als WebAssembly, in der App über die
 * Brücke). Tests in tests/pcb.test.ts und tests/pcbIsoRust.test.ts.
 *
 * Alle Kupferflächen werden als ABSTANDSFELD auf ein feines Raster gebracht: jeder Rasterpunkt kennt seinen genauen Abstand
 * zum Kupfer (negativ = im Kupfer). Die Mitte des Fräsers fährt auf der Höhenlinie „Abstand = halbe Schnittbreite“.
 * Prüfung: Liegen zwei Netze enger beisammen als die Schnittbreite, passt der Fräser nicht dazwischen – sie blieben
 * verbunden. Das wird gemeldet (Stelle und Abstand), nie still hingenommen.
 */
import type { GObj } from "./gerber.ts";
import type { P } from "../polyOffset.ts";
import { rustNow } from "../wasm/rustNow.ts";

export interface Bridge { x: number; y: number; gap: number }
export interface IsoJob { objs: GObj[]; box: { x0: number; y0: number; x1: number; y1: number }; width: number; passes: number; overlap: number; step?: number }
export interface IsoLine { pts: P[]; closed: boolean; pass: number }
export interface IsoResult { copper: P[][]; lines: IsoLine[]; bridges: Bridge[]; nets: number; h: number; minGap: number }

/** Abstände der Fräser-Mitte je Durchgang */
/** Alles rechnen (Rust). box = Platine (danach wird ab dem 2. Durchgang beschnitten) */
export function isolate(job: IsoJob): IsoResult {
  const r = rustNow<IsoResult & { minGap: number | null }>("pcb_isolate", { job });
  if (!r || !Array.isArray(r.lines)) throw new Error("pcb isolation: no answer from Rust (WebAssembly)");
  // über JSON wird „unendlich“ (keine enge Stelle) zu null
  return { ...r, minGap: r.minGap ?? Infinity };
}

/** Breite der Nut, die ein V-Stichel in dieser Tiefe schneidet (Schaftfräser: sein Ø) */
export function cutWidth(tool: { type: string; diameter: number; angle: number; tipDia: number }, depth: number): number {
  if (tool.type === "vbit" || tool.type === "chamfer" || tool.type === "countersink") return Math.min(tool.diameter, Math.max(0, tool.tipDia) + 2 * Math.abs(depth) * Math.tan(Math.max(1, Math.min(170, tool.angle)) * Math.PI / 360));
  return tool.diameter;
}
