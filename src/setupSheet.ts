/**
 * EINRICHTEBLATT: das Lesen des G-Codes (Schritte, Wechsel, Nullpunkt) rechnet nur Rust (setupsheet.rs). Die Seite samt
 * Bildern schreibt src-tauri/src/sheetpage.rs, das Fenster src-ui/sheeth.rs.
 */
import { rustNow } from "./wasm/rustNow.ts";

export const esc = (s: unknown) => String(s ?? "")
  .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");

export interface SheetOp { label: string; depth: number | null; feed: number | null; line: number }
export interface SheetChange { line: number; code: string; note: string }

/** Arbeitsschritte (Werkzeug/Tiefe/Vorschub) und Werkzeugwechsel aus dem G-Code – liest nur Rust (setupsheet.rs) */
export function summarizeJob(lines: string[]): { ops: SheetOp[]; changes: SheetChange[] } {
  const r = rustNow<{ ops: SheetOp[]; changes: SheetChange[] }>("setup_sheet_check", { job: { op: "summarize", lines } });
  if (!r || !Array.isArray(r.ops)) throw new Error("setup_sheet_check: Rust (WebAssembly) is not available");
  return r;
}

export type ZeroWhere = "bl" | "br" | "tl" | "tr" | "center" | "other";

/** Wo liegt der Nullpunkt am Werkstück (Ecke, Mitte, sonst "other")? – rechnet nur Rust (setupsheet.rs) */
export function zeroPosition(b: { minX: number; minY: number; maxX: number; maxY: number }, tol = 2): ZeroWhere {
  const r = rustNow<ZeroWhere>("setup_sheet_check", { job: { op: "zero", minX: b.minX, minY: b.minY, maxX: b.maxX, maxY: b.maxY, tol } });
  if (typeof r !== "string") throw new Error("setup_sheet_check: Rust (WebAssembly) is not available");
  return r;
}
