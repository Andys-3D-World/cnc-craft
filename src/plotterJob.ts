/**
 * PLOTTER JOB FOR RUST (src-tauri/src/plotter.rs) – pen plotters and cutting (vinyl) plotters
 *
 * The window only collects the shapes as paths in mm (with the pen number of each shape) and the plotter settings.
 * Rust does everything else: order, joining lines, inner shapes first, drag-knife offset, overcut, mirroring,
 * swap X/Y, HPGL or G-code. There is NO TypeScript twin: plotter output exists only in the app. In the browser
 * preview askPlotter() says so (`no`), and the plotter section shows that message.
 *
 * NOT tried on a real plotter yet.
 */
import { t, ascii } from "./i18n/i18n";
import { bedSizeMm } from "./editor/editorState";
import { cleanPlotter, buildPlotterJob, PLOTTER_DEFAULTS, type PlotterSettings, type PlotterJob } from "./plotterCore";

export * from "./plotterCore";

export const PLOTTER_CHANGED = "cnc-plotter-changed";
const KEY = "cnc_craft_plotter";

export let plotterSettings: PlotterSettings = load();

function load(): PlotterSettings {
  try { return cleanPlotter(JSON.parse(localStorage.getItem(KEY) || "null")); } catch { return { ...PLOTTER_DEFAULTS }; }
}

export function setPlotterSettings(p: Partial<PlotterSettings>) {
  plotterSettings = cleanPlotter({ ...plotterSettings, ...p });
  try { localStorage.setItem(KEY, JSON.stringify(plotterSettings)); } catch { /* not saved */ }
  if (typeof window !== "undefined") window.dispatchEvent(new Event(PLOTTER_CHANGED));
}

/** The job for Rust from the shapes, with the G-code comments in the language of the user interface */
export function plotterJob(all: any[], bed: { w: number; h: number } = bedSizeMm(), s: PlotterSettings = plotterSettings): { job: PlotterJob; images: number } {
  return buildPlotterJob(all, bed, s, { header: ascii(t("plt.gc.header")), pen: ascii(t("plt.gc.pen")), end: ascii(t("plt.gc.end")) });
}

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
