/**
 * EINGABEN NUR IN RUST (src-tauri/src/inputs.rs, sofort als WebAssembly): Befehlszeile, getippte Werte, Stern/Langloch/
 * Ring/Bogen, Rohteil-Prüfung, Bild-Raster. Die Antwort kommt verpackt ({ r }), damit eine gewollte null keine fehlende
 * Antwort ist. Ohne Antwort ein Fehler – das Fenster rechnet diese Dinge nicht mehr selbst.
 */
import { rustNow } from "../wasm/rustNow.ts";

export function inputsOnly<T>(job: Record<string, unknown> & { op: string }): T {
  const w = rustNow<{ r: T }>("inputs_wrapped", { job });
  if (!w || typeof w !== "object" || !("r" in w)) throw new Error(`inputs_wrapped ${job.op}: Rust (WebAssembly) is not available`);
  return w.r;
}

type XY = { x: number; y: number };
/** alles, was aus einer Zeile der Befehlszeile gelesen wird (ein Aufruf) */
export const cmdLineNow = (text: string, last: XY | null, mouseDir: number | null, inch: boolean) =>
  inputsOnly<{ command: string | null; con: string | null; len: number | null; angle: number | null; calc: number | null; point: XY | null }>(
    { op: "cmdLine", text, last: last ? { x: last.x, y: last.y } : null, mouseDir, inch });
