/**
 * G-CODE-PRÜFER GEGEN RUST PRÜFEN (src-tauri/src/gcodelint.rs)
 *
 * Geprüft wird nur in Rust (gcodelint.rs): vor „Zur Maschine“ in der App über die Brücke (lintInRust), sonst und für
 * geladene Dateien sofort als WebAssembly (lintGcode, lintNow – die Warnung soll vor jedem möglichen Start dastehen).
 */
import { importInApp, readInRust } from "./importers/importRust.ts";
import { lintGcode, type LintIssue, type LintOptions } from "./gcodeLint.ts";

/** bis zu so vielen Zeichen G-Code geht er als JSON über die Brücke (nur noch der Ersatzweg; als Rohtext jede Größe) */
export const LINT_CHECK_MAX = 8_000_000;

/** Geladene Datei prüfen, sofort (die Warnung soll vor jedem möglichen Start dastehen) – Rust als WebAssembly */
export const lintNow = (code: string, o: LintOptions): LintIssue[] => lintGcode(code, o);

/** Prüfen: in der App Rust (gcodelint.rs, gcode_lint_check), ohne Rust oder bei sehr großen Programmen das Fenster */
export async function lintInRust(code: string, o: LintOptions): Promise<LintIssue[]> {
  const ts = () => lintGcode(code, o);
  if (!importInApp()) return ts();
  const usable = (r: LintIssue[]) => Array.isArray(r) && r.every(i => typeof i?.rule === "string" && Number.isInteger(i.line) && typeof i.text === "string");
  // der G-Code als Rohtext (gcode_lint_raw), auch große Programme: als JSON-Zeichenkette hielt er das Fenster an, und
  // über LINT_CHECK_MAX prüfte bisher das Fenster selbst – 0,43 s bei 520 000 Zeilen, in denen nichts ging (2.12.2026)
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const r = await invoke<LintIssue[]>("gcode_lint_raw", new TextEncoder().encode(code), { headers: { opts: JSON.stringify({ ...o }) } });
    if (usable(r)) return r;
  } catch { /* ältere App ohne diesen Befehl: wie bisher */ }
  if (code.length > LINT_CHECK_MAX) return ts();
  return readInRust<LintIssue[]>("gcode_lint_check", { job: { code, o: { ...o } } }, ts, { usable });
}
