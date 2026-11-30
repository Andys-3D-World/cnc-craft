/**
 * HPGL/PLT- und G-CODE-LESER ohne Texte (für plotImport.ts und den Vergleich mit Rust, src-tauri/src/importplt.rs).
 * n = Anzahl Befehle (HPGL) bzw. Zeilen (G-Code) für den Info-Text.
 */
import { readNow } from "./importRust.ts";
import type { ImportResult } from "./common.ts";

export type PlotParsed = Pick<ImportResult, "paths" | "circles"> & { n: number };

/** HPGL lesen – nur in Rust (src-tauri/src/importplt.rs, sofort als WebAssembly) */
export const hpglParse = (text: string): PlotParsed => readNow("import_plt_now", { kind: "hpgl", text });

/** G-Code lesen – nur in Rust (src-tauri/src/importplt.rs, sofort als WebAssembly) */
export const gcodeParse = (text: string): PlotParsed => readNow("import_plt_now", { kind: "gcode", text });
