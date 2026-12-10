/**
 * DREHEN: Antworten aus Rust (src-tauri/src/lathe.rs) für das Fenster – planFromRust macht aus Rusts Plan den LathePlan,
 * den das Drehbank-Fenster zeichnet. Den Auftrag (Kontur, Werkzeuge, Winkel der Schneide) baut src-wasm/latheset.rs.
 */
import type { LatheJob, LathePlan, LatheTool } from "./turn.ts";
import { rustOnly } from "../wasm/rustNow.ts";

/** Ein Werkzeug so, wie lathe.rs es liest (Winkel der Schneide und ihre Winkelfunktionen fertig gerechnet) */
export const latheToolForRust = (tool: LatheTool): Record<string, unknown> => rustOnly("lathe_set", { op: "tool", tool }, "lathe tool");

/** Rusts Plan (lathe_plan): Bearbeitung und Werkzeug als Nummer, Zahlenreihen als Listen (null = keine Zahl) */
export interface RustLathePlan {
  runs: { op: number; tool: number; rpm: number; moves: { rapid: boolean; z: number; r: number; feed: number }[]; passes: number; rpms: number[] }[];
  issues: { code: string; op: number; v?: number | null; hard: boolean }[];
  grid: { z0: number; h: number; n: number };
  profile: (number | null)[]; stock: (number | null)[]; left: (number | null)[];
  seconds: number; partLen: number;
}
const f64 = (a: (number | null)[]) => Float64Array.from(a, v => (v === null ? NaN : v));
/** Rusts Plan als LathePlan (Bearbeitung und Werkzeug wieder als Objekt aus job.ops / tools) */
export function planFromRust(r: RustLathePlan, job: LatheJob, tools: LatheTool[]): LathePlan {
  return {
    runs: r.runs.map(x => ({ op: job.ops[x.op], tool: tools[x.tool], rpm: x.rpm, passes: x.passes, rpms: x.rpms, moves: x.moves.map(m => ({ ...m, op: x.op })) })),
    issues: r.issues.map(i => ({ code: i.code, op: i.op, hard: i.hard, ...(i.v === undefined || i.v === null ? {} : { v: i.v }) })),
    grid: r.grid, profile: f64(r.profile), stock: f64(r.stock), left: f64(r.left), seconds: r.seconds, partLen: r.partLen,
  };
}
