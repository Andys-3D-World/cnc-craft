/**
 * G-CODE-PRÜFER GEGEN RUST PRÜFEN (src-tauri/src/gcodelint.rs)
 *
 * Geprüft wird nur in Rust (gcodelint.rs): vor „Zur Maschine“ in der App über die Brücke (lintInRust), sonst und für
 * geladene Dateien sofort als WebAssembly (lintGcode, lintNow – die Warnung soll vor jedem möglichen Start dastehen).
 */
import { checkImport, importInApp, readInRust } from "./importers/importRust.ts";
import { lintGcode, type LintIssue, type LintOptions } from "./gcodeLint.ts";

/** bis zu so vielen Zeichen G-Code wird auch in Rust geprüft */
export const LINT_CHECK_MAX = 8_000_000;

/** bis zu so vielen Zeichen prüft Rust im Fenster sofort (WebAssembly) – darüber wartet das Fenster nicht auf die Übergabe */
export const LINT_NOW_MAX = 2_000_000;

/** Geladene Datei prüfen, sofort (die Warnung soll vor jedem möglichen Start dastehen) – Rust als WebAssembly */
export const lintNow = (code: string, o: LintOptions): LintIssue[] => lintGcode(code, o);

export function checkLint(code: string, o: LintOptions, want: LintIssue[]) {
  if (!importInApp() || code.length > LINT_CHECK_MAX) return;
  checkImport("gcode_lint_check", { job: { code, o: { ...o } } }, want.map(i => ({ rule: i.rule, line: i.line, text: i.text })));
}

/** Prüfen: in der App Rust (gcodelint.rs, gcode_lint_check), ohne Rust oder bei sehr großen Programmen das Fenster */
export async function lintInRust(code: string, o: LintOptions): Promise<LintIssue[]> {
  const ts = () => lintGcode(code, o);
  if (!importInApp() || code.length > LINT_CHECK_MAX) return ts();
  return readInRust<LintIssue[]>("gcode_lint_check", { job: { code, o: { ...o } } }, ts,
    { usable: r => Array.isArray(r) && r.every(i => typeof i?.rule === "string" && Number.isInteger(i.line) && typeof i.text === "string") });
}
