/**
 * BILD NACHZEICHNEN IN RUST (App) – imagetrace.rs, Befehle trace_open / trace_run / trace_close
 *
 * Der Dialog schickt das Graustufenbild einmal (trace_open) und danach je Änderung nur die Einstellungen (trace_run).
 * Eingefügt wird, was Rust gerechnet hat. Dass Rust gleich rechnet wie traceCalc.ts, zeigen tests/imageTraceRust.test.ts
 * und `cargo test imagetrace`.
 * Ohne die App (Vorschau im Browser, Tests), wenn Rust in der App scheitert oder in der Antwort eine Zahl fehlt, rechnet
 * dieselbe Rust-Datei in der WebAssembly-Datei (traceAll).
 */
import { traceAll, traceBody, type TraceOpts, type TracePath } from "./traceCalc";
import { hasNull, importInApp } from "./importRust";

export interface Tracer {
  /** Umrisse bzw. Mittellinien in Pixeln (wie traceAll) */
  run(o: TraceOpts): Promise<TracePath[]>;
  /** Dialog zu: Rust darf das Bild vergessen */
  close(): void;
}

export function makeTracer(gray: Float32Array, W: number, H: number): Tracer {
  const local = (o: TraceOpts) => traceAll(gray, W, H, o);
  if (!importInApp()) return { run: async o => local(o), close() { /* nichts offen */ } };
  const core = import("@tauri-apps/api/core");
  const dev = !!(import.meta as any).env?.DEV;
  let failed = false, closed = false, told = false;
  const opts = { threshold: 128, invert: false, blur: 0, smooth: 1, minArea: 0, widthMm: 1, center: false };
  // das Bild gleich schicken (die Einstellungen darin zählen nicht)
  const session: Promise<number | null> = core
    .then(({ invoke }) => invoke<number>("trace_open", traceBody(gray, W, H, opts)))
    .catch(e => { console.warn("trace: Rust not available, the window traces", e); failed = true; return null; });
  return {
    async run(o) {
      const id = failed ? null : await session;
      if (id === null || failed || closed) return local(o);
      const { invoke } = await core;
      try {
        const t0 = performance.now();
        const r = await invoke<{ otsu: number; paths: TracePath[] }>("trace_run", {
          id, opts: { w: W, h: H, threshold: o.threshold, invert: o.invert, blur: o.blur, smooth: o.smooth, minArea: o.minArea, center: o.center }
        });
        if (hasNull(r)) { console.warn("trace: a number is missing in Rust's answer, the window traces"); return local(o); }
        // beim Entwickeln einmal im Terminal: ab jetzt rechnet Rust
        if (dev && !told) { told = true; void invoke("dev_log", { text: `trace: image traced in Rust (${W} × ${H} px, ${Math.round(performance.now() - t0)} ms), the TypeScript did not run` }).catch(() => {}); }
        return r.paths;
      } catch (e) {
        console.warn("trace in Rust stopped, the window traces", e);
        failed = true;
        return local(o);
      }
    },
    close() {
      if (closed) return;
      closed = true;
      void session.then(id => id !== null && core.then(({ invoke }) => invoke("trace_close", { id }))).catch(() => {});
    }
  };
}
