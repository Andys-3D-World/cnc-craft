/**
 * EINGABEN UND KLEINE FORMEN IN RUST (src-tauri/src/inputs.rs, als WebAssembly)
 *
 * Befehlszeile, Stern/Langloch/Ring/Bogen, „passt ins Rohteil“, Bildgröße und Wählrad rechnet nur Rust (inputsNow).
 * Die Zusammenfassungen hier nutzt auch der Test (tests/inputsRust.test.ts).
 */
import { rustOnly } from "../wasm/rustNow.ts";
import { calc, typedAngle, typedLen } from "./typedValues.ts";
import { parseCommand, parseConKind, parsePoint, type XY } from "./cmdParse.ts";

const num = (v: number) => (Number.isFinite(v) ? v : null);

/** Was aus einer Zeile der Befehlszeile gelesen wird */
export function cmdLineSummary(text: string, last: XY | null, mouseDir: number | null, inch: boolean) {
  const p = parsePoint(text, last, mouseDir, inch);
  return { command: parseCommand(text), con: parseConKind(text), len: num(typedLen(text, inch)), angle: num(typedAngle(text)), calc: num(calc(text)),
    point: p ? { x: p.x, y: p.y } : null };
}

/** Sofort in Rust (inputs.rs als WebAssembly); ohne brauchbare Antwort ein Fehler – das Fenster rechnet nicht selbst */
export function inputsNow<T>(job: Record<string, unknown> & { op: string }, ok: (r: any) => boolean): T {
  return rustOnly<T>("inputs_check", { job }, "inputs " + job.op, (r: unknown) => r, ok);
}
export const okPts = (v: unknown) => Array.isArray(v) && v.every(q => q && Number.isFinite(q.x) && Number.isFinite(q.y));
