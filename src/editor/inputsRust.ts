/**
 * EINGABEN UND KLEINE FORMEN IN RUST (src-tauri/src/inputs.rs, als WebAssembly)
 *
 * Befehlszeile, Stern/Langloch/Ring/Bogen, „passt ins Rohteil“, Bildgröße und Wählrad rechnet nur Rust (inputsNow).
 */
import { rustOnly } from "../wasm/rustNow.ts";

/** Sofort in Rust (inputs.rs als WebAssembly); ohne brauchbare Antwort ein Fehler – das Fenster rechnet nicht selbst */
export function inputsNow<T>(job: Record<string, unknown> & { op: string }, ok: (r: any) => boolean): T {
  return rustOnly<T>("inputs_check", { job }, "inputs " + job.op, (r: unknown) => r, ok);
}
export const okPts = (v: unknown) => Array.isArray(v) && v.every(q => q && Number.isFinite(q.x) && Number.isFinite(q.y));
