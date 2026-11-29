/**
 * G-CODE-PRÜFER GEGEN RUST PRÜFEN (src-tauri/src/gcodelint.rs)
 *
 * Den fertigen G-Code (vor „Zur Maschine“) und geladene G-Code-Dateien prüft Rust im Hintergrund ein zweites Mal;
 * das Fenster vergleicht die Meldungen. Gewarnt wird weiter mit dem TypeScript-Ergebnis. Sehr große Programme gehen
 * nicht noch einmal nach Rust (der Text müsste ganz hinüber).
 */
import { checkImport, importInApp } from "./importers/importRust.ts";
import type { LintIssue, LintOptions } from "./gcodeLint.ts";

/** bis zu so vielen Zeichen G-Code wird auch in Rust geprüft */
export const LINT_CHECK_MAX = 8_000_000;

export function checkLint(code: string, o: LintOptions, want: LintIssue[]) {
  if (!importInApp() || code.length > LINT_CHECK_MAX) return;
  checkImport("gcode_lint_check", { job: { code, o: { ...o } } }, want.map(i => ({ rule: i.rule, line: i.line, text: i.text })));
}
