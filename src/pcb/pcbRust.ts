/**
 * PLATINE IN RUST (src-tauri/src/pcbjob.rs, hier sofort als WebAssembly): ein Aufruf [Name, Argumente …].
 * null = keine Antwort (WebAssembly fehlt oder der Aufruf war unbrauchbar) – der Aufrufer sagt, was dann gilt.
 */
import { rustNow } from "../wasm/rustNow.ts";

export function pcbNow<T>(call: unknown[]): T | null {
  const r = rustNow<unknown[]>("pcb_job_check", { calls: [JSON.parse(JSON.stringify(call))] });
  const x = Array.isArray(r) && r.length === 1 ? r[0] : null;
  if (x === null) console.warn(`pcb ${String(call[0])}: no answer from Rust (WebAssembly)`);
  return x as T | null;
}
