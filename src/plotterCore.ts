/**
 * PLOTTER – the plain part without the user interface (testable with `npm test`): settings and their cleaning,
 * the pen of a shape and the job for Rust (src-tauri/src/plotter.rs). plotterJob.ts adds storing, texts and the call.
 */
import { MM_TO_PIXEL, shapeToPaths } from "./shapeTransform.ts";

/** same number as JOB_VERSION in plotter.rs – change both when the job changes */
export const PLOTTER_JOB_VERSION = 1;

export type PlotterKind = "cut" | "pen";
export type PlotterFormat = "hpgl" | "gcode";

export interface PlotterSettings {
  kind: PlotterKind;
  format: PlotterFormat;
  /** mm/s pen/knife down; 0 = the plotter's own setting (HPGL) */
  speed: number;
  /** mm/s pen up in G-code; 0 = G0 */
  travelSpeed: number;
  knifeOffset: number;
  overcut: number;
  swivelAngle: number;
  innerFirst: boolean;
  optimize: boolean;
  join: boolean;
  mirror: boolean;
  swapXy: boolean;
  toOrigin: boolean;
  /** cutting plotter + HPGL (roll cutter): lay the drawing on the foil as on the screen (plotter.rs `turn`) */
  turn: boolean;
  penMode: "z" | "cmd";
  zUp: number;
  zDown: number;
  zFeed: number;
  upCmd: string;
  downCmd: string;
  dwell: number;
}

export const PLOTTER_DEFAULTS: PlotterSettings = {
  kind: "cut", format: "hpgl", speed: 0, travelSpeed: 0,
  // typical for a 45° drag knife; many holders say the value. 0 when the plotter does it itself
  knifeOffset: 0.25, overcut: 1, swivelAngle: 30,
  innerFirst: true, optimize: true, join: true, mirror: false, swapXy: false, toOrigin: true, turn: true,
  penMode: "z", zUp: 5, zDown: 0, zFeed: 300, upCmd: "", downCmd: "", dwell: 0
};

/** numbers: allowed range; anything else falls back to the default */
const RANGES: Partial<Record<keyof PlotterSettings, [number, number]>> = {
  speed: [0, 2000], travelSpeed: [0, 2000], knifeOffset: [0, 5], overcut: [0, 20], swivelAngle: [0, 180],
  zUp: [-200, 200], zDown: [-200, 200], zFeed: [1, 20000], dwell: [0, 10]
};

export function cleanPlotter(raw: unknown): PlotterSettings {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const d = PLOTTER_DEFAULTS;
  const out: PlotterSettings = { ...d };
  for (const k of Object.keys(d) as (keyof PlotterSettings)[]) {
    const v = r[k];
    const def = d[k];
    if (typeof def === "number") {
      const n = typeof v === "number" ? v : typeof v === "string" ? parseFloat(v) : NaN;
      const [lo, hi] = RANGES[k] ?? [-Infinity, Infinity];
      (out as any)[k] = Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : def;
    } else if (typeof def === "boolean") {
      (out as any)[k] = typeof v === "boolean" ? v : def;
    } else if (typeof v === "string") {
      (out as any)[k] = v.slice(0, 200);
    }
  }
  if (out.kind !== "cut" && out.kind !== "pen") out.kind = d.kind;
  if (out.format !== "hpgl" && out.format !== "gcode") out.format = d.format;
  if (out.penMode !== "z" && out.penMode !== "cmd") out.penMode = d.penMode;
  return out;
}

/** pen of a shape (1–8); pen plotters only */
export const MAX_PENS = 8;
export function penOf(s: any): number {
  const n = Math.round(Number(s?.plotPen));
  return Number.isFinite(n) && n >= 1 && n <= MAX_PENS ? n : 1;
}

export interface PlotterJob {
  version: number;
  paths: { pts: number[][]; closed: boolean; pen: number }[];
  settings: PlotterSettings;
  bed: [number, number];
  texts: { header: string; pen: string; end: string };
}

/** The job for Rust. images = how many picture shapes were left out (a plotter only draws lines). */
export function buildPlotterJob(all: any[], bed: { w: number; h: number }, s: PlotterSettings, texts: PlotterJob["texts"]): { job: PlotterJob; images: number } {
  const paths: PlotterJob["paths"] = [];
  let images = 0;
  for (const sh of all) {
    // keep-out zones are never cut; noMill = sketch of a 3D body
    if (!sh || sh.keepOut || sh.noMill) continue;
    if (sh.type === "image") { images++; continue; }
    // fold lines (folding box): a cutting plotter would cut them through – a pen plotter may draw them
    if (sh.foldLine && s.kind === "cut") continue;
    for (const p of shapeToPaths(sh)) {
      if (p.pts.length < 2) continue;
      paths.push({ pts: p.pts.map(q => [q.x / MM_TO_PIXEL, q.y / MM_TO_PIXEL]), closed: p.closed, pen: penOf(sh) });
    }
  }
  return { job: { version: PLOTTER_JOB_VERSION, paths, settings: { ...s }, bed: [bed.w, bed.h], texts }, images };
}

// ---------------------------------------------------------------- sending to a cutting plotter (plotsend.rs)

export type SendFlow = "software" | "hardware" | "none";
export interface SendSettings { port: string; baud: number; flow: SendFlow }
export const SEND_BAUDS = [9600, 19200, 38400, 57600, 115200];

/** port, baud and flow control for sending; XON/XOFF by default (a plotter that never sends XOFF works the same as „none“) */
export function cleanSend(raw: unknown): SendSettings {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const baud = Number(r.baud);
  const flow = r.flow === "hardware" || r.flow === "none" ? r.flow : "software";
  return { port: typeof r.port === "string" ? r.port.slice(0, 300) : "", baud: SEND_BAUDS.includes(baud) ? baud : 9600, flow };
}

/** Why the send button is off (translation key), or null = may send. Only HPGL to a cutting plotter. */
export function sendBlock(o: { inApp: boolean; sending: boolean; format: PlotterFormat; port: string }): string | null {
  if (!o.inApp) return "plt.onlyApp";
  if (o.sending) return "plt.send.busy";
  if (o.format !== "hpgl") return "plt.send.onlyHpgl";
  if (!o.port) return "plt.send.noPort";
  return null;
}
