/**
 * G-CODE-PRÜFER GEGEN RUST PRÜFEN (src-tauri/src/gcodelint.rs)
 *
 * Den fertigen G-Code vor „Zur Maschine“ prüft in der App Rust (lintInRust); gewarnt wird mit seinem Ergebnis, ohne Rust
 * mit dem des Fensters. Geladene G-Code-Dateien prüft das Fenster sofort (die Warnung soll vor jedem möglichen Start
 * dastehen), Rust vergleicht im Hintergrund (checkLint). Sehr große Programme gehen nicht nach Rust (der Text müsste ganz hinüber).
 */
import { checkImport, importInApp, readInRust } from "./importers/importRust.ts";
import { lintGcode, type LintIssue, type LintOptions } from "./gcodeLint.ts";
import { rustNowReady, sureNow } from "./wasm/rustNow.ts";

/** bis zu so vielen Zeichen G-Code wird auch in Rust geprüft */
export const LINT_CHECK_MAX = 8_000_000;

/** bis zu so vielen Zeichen prüft Rust im Fenster sofort (WebAssembly) – darüber wartet das Fenster nicht auf die Übergabe */
export const LINT_NOW_MAX = 2_000_000;

/**
 * Geladene Datei prüfen, sofort (die Warnung soll vor jedem möglichen Start dastehen): Rust (gcodelint.rs als WebAssembly)
 * und das Fenster prüfen beide; Rusts Liste gilt, wenn sie genau gleich ist – fehlt in einer etwas, gilt die des Fensters.
 * Ohne WebAssembly oder bei großen Dateien das Fenster, Rust in der App vergleicht später.
 */
export function lintNow(code: string, o: LintOptions): LintIssue[] {
  if (code.length > LINT_NOW_MAX || !rustNowReady()) { const all = lintGcode(code, o); checkLint(code, o, all); return all; }
  return sureNow("gcode_lint_check", { job: { code, o: { ...o } } }, () => lintGcode(code, o).map(i => ({ rule: i.rule, line: i.line, text: i.text })), "gcodeLint");
}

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
