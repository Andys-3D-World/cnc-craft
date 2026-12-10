/**
 * PLOTTER JOB FOR RUST (src-tauri/src/plotter.rs) – pen plotters and cutting (vinyl) plotters
 *
 * The window only keeps the plotter settings; the job (paths in mm with the pen of each shape), cleaning the settings
 * and the send rule are in src-wasm/plotset.rs. plotter.rs does everything else: order, joining lines, inner shapes first, drag-knife offset, overcut, mirroring,
 * swap X/Y, HPGL or G-code. There is NO TypeScript twin: plotter output exists only in the app. In the browser
 * preview askPlotter() says so (`no`), and the plotter section shows that message.
 *
 * NOT tried on a real plotter yet.
 */
import { t, ascii } from "./i18n/i18n";
import { bedSizeMm } from "./editor/editorState";
import { rustOnly } from "./wasm/rustNow";

export type PlotterFormat = "hpgl" | "gcode";
/** all settings with their meaning: src-wasm/plotset.rs */
export interface PlotterSettings { kind: "cut" | "pen"; format: PlotterFormat; [k: string]: unknown }
export type PlotterJob = Record<string, unknown>;

const ask = <T>(op: string, args: object): T => rustOnly<T>("plotter_set", { op, ...args }, "plotter " + op);
export const PLOTTER_CHANGED = "cnc-plotter-changed";
const KEY = "cnc_craft_plotter";

/** filled by initPlotter() at start */
export let plotterSettings: PlotterSettings;
/** at start, once Rust is loaded (main.ts) */
export function initPlotter() {
  let raw: unknown = null;
  try { raw = JSON.parse(localStorage.getItem(KEY) || "null"); } catch { /* defaults */ }
  plotterSettings = ask("clean", { raw });
}

export function setPlotterSettings(p: Record<string, unknown>) {
  plotterSettings = ask("clean", { raw: { ...plotterSettings, ...p } });
  try { localStorage.setItem(KEY, JSON.stringify(plotterSettings)); } catch { /* not saved */ }
  window.dispatchEvent(new Event(PLOTTER_CHANGED));
}

/** The job for Rust from the shapes, with the G-code comments in the language of the user interface */
export function plotterJob(all: any[], bed: { w: number; h: number } = bedSizeMm(), s: PlotterSettings = plotterSettings): { job: PlotterJob; images: number } {
  return ask("job", { shapes: all, bed: [bed.w, bed.h], s, texts: { header: ascii(t("plt.gc.header")), pen: ascii(t("plt.gc.pen")), end: ascii(t("plt.gc.end")) } });
}

/** pen of a shape (1–8); pen plotters only */
export const penOf = (shape: any): number => ask("pen", { shape: { plotPen: shape?.plotPen ?? null } });
/** Why the send button is off (translation key), or null = may send. Only HPGL to a cutting plotter. */
export const sendBlock = (o: { inApp: boolean; sending: boolean; format: string; port: string }): string | null => ask<{ why: string | null }>("block", { o }).why;

export interface PlotterWarn { key: string; p: [string, string][] }
export interface PlotterOutput {
  text: string | null;
  ext: "plt" | "gcode";
  warnings: PlotterWarn[];
  stats: { paths: number; pens: number[]; downMm: number; upMm: number; w: number; h: number; minX: number; minY: number };
  preview: { down: number[][][]; up: number[][][] };
}

export const plotterInApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Rust's answer, or `no` with a reason the user can read */
export async function askPlotter(job: PlotterJob): Promise<{ ok: true; r: PlotterOutput } | { ok: false; no: string }> {
  if (!plotterInApp()) return { ok: false, no: t("plt.onlyApp") };
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    return { ok: true, r: await invoke<PlotterOutput>("plotter_generate", { job }) };
  } catch (e) {
    return { ok: false, no: t("plt.failed", { e: String(e) }) };
  }
}

/** Rust's warnings as text of the user interface */
export function plotterWarnTexts(r: PlotterOutput): string[] {
  return r.warnings.map(w => t(w.key, Object.fromEntries(w.p)));
}
