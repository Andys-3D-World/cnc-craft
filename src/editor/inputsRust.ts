/**
 * EINGABEN UND KLEINE FORMEN GEGEN RUST PRÜFEN (src-tauri/src/inputs.rs)
 *
 * Befehlszeile (nach Enter), Stern/Langloch/Ring/Bogen beim Anlegen, „passt ins Rohteil“, Bildgröße und Wählrad rechnet
 * Rust im Hintergrund ein zweites Mal; das Fenster vergleicht. Was gilt, rechnet weiter das TypeScript.
 * Die Zusammenfassungen hier nutzt auch der Test (tests/inputsRust.test.ts).
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import { calc, typedAngle, typedLen } from "./typedValues.ts";
import { parseCommand, parseConKind, parsePoint, type XY } from "./cmdParse.ts";

const num = (v: number) => (Number.isFinite(v) ? v : null);

/** Was aus einer Zeile der Befehlszeile gelesen wird */
export function cmdLineSummary(text: string, last: XY | null, mouseDir: number | null, inch: boolean) {
  const p = parsePoint(text, last, mouseDir, inch);
  return { command: parseCommand(text), con: parseConKind(text), len: num(typedLen(text, inch)), angle: num(typedAngle(text)), calc: num(calc(text)),
    point: p ? { x: p.x, y: p.y } : null };
}

/** Auftrag wie `inputs::Job` in Rust; `want` = das TypeScript-Ergebnis */
export function checkInputs(job: Record<string, unknown> & { op: string }, want: unknown) {
  if (importInApp()) checkImport("inputs_check", { job }, JSON.parse(JSON.stringify(want ?? null)));
}
