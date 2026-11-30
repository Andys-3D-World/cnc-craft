/**
 * IMPORT IN RUST
 *
 * Zu einem Leser in src/importers gibt es einen Zwilling in Rust (HPGL/G-Code: plotParse.ts ↔ src-tauri/src/importplt.rs).
 * DXF, PDF/AI, HPGL und G-Code liest in der App nur noch Rust (readInRust). Bei allem anderen wird weiter eingefügt, was
 * das TypeScript gerechnet hat; Rust rechnet danach im Hintergrund dasselbe, und das Ergebnis wird verglichen (checkImport):
 * Anzahlen genau, Punkte auf 1e-9 mm (Bögen gehen über Sinus/Kosinus, deren letzte Stelle abweichen darf). Eine
 * Abweichung steht nur in der Konsole des Fensters und beim Entwickeln im Terminal.
 * Vorschau im Browser und Tests: ohne Rust – dort liest und rechnet das TypeScript, nichts wird geprüft.
 */
import { rustNowIfKnown } from "../wasm/rustNow.ts";

const IN_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const TOL = 1e-9;
/** Gibt es Rust (die App)? Wer für den Vergleich erst etwas sammeln muss, fragt vorher */
export const importInApp = () => IN_TAURI;

/** Erste Stelle, an der a und b verschieden sind ("" = gleich); Zahlen dürfen um TOL abweichen */
export function importDiff(a: unknown, b: unknown, at = ""): string {
  // keine Zahl (NaN) und ±Unendlich kommen aus Rust als null an
  if (typeof a === "number" && !Number.isFinite(a) && b === null) return "";
  if (typeof a === "number" && typeof b === "number") return a === b || Math.abs(a - b) <= TOL ? "" : `${at}: ${a} vs ${b}`;
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return `${at}: ${a.length} vs ${b.length} entries`;
    for (let i = 0; i < a.length; i++) { const d = importDiff(a[i], b[i], `${at}[${i}]`); if (d) return d; }
    return "";
  }
  if (a && b && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const d = importDiff((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], `${at}.${k}`);
      if (d) return d;
    }
    return "";
  }
  return a === b ? "" : `${at}: ${String(a)} vs ${String(b)}`;
}

/** Steht irgendwo null? (So kommt aus Rust eine Zahl an, die keine ist: NaN, ±Unendlich) */
export function hasNull(v: unknown): boolean {
  if (v === null) return true;
  if (Array.isArray(v)) return v.some(hasNull);
  if (v && typeof v === "object") return Object.values(v).some(hasNull);
  return false;
}

/** Antwort { err: "…" } – so melden manche Rust-Befehle, dass die Rechnung gescheitert ist (dort wirft das TypeScript) */
export const isErr = (r: unknown) => !!r && typeof r === "object" && !Array.isArray(r) && Object.keys(r).length === 1 && "err" in r;

/** Befehle, die beim Entwickeln schon „in Rust“ gemeldet haben (je Befehl einmal – Dialoge fragen bei jeder Änderung) */
const told = new Set<string>();

/**
 * NUR RUST: In der App rechnet bzw. liest Rust, und sein Ergebnis wird genommen – das TypeScript rechnet nicht mehr mit
 * (dass beide gleich rechnen, zeigen die Zwillings-Tests: tests/*Rust.test.ts und `cargo test`).
 * Das Fenster rechnet selbst (ts), wenn es Rust nicht gibt (Vorschau im Browser, Tests), Rust einen Fehler meldet
 * (auch als { err }), gar nicht antwortet (null) oder in der Antwort eine Zahl fehlt (null – das TypeScript hat dort NaN
 * oder ±Unendlich, und so soll es weitergehen). usable ersetzt die Suche nach null, wo null gewollt sein kann.
 */
export async function readInRust<T>(cmd: string, args: Record<string, unknown> | Uint8Array, ts: () => T | Promise<T>,
  opts: { headers?: Record<string, string>; usable?: (r: T) => boolean } = {}): Promise<T> {
  // ohne App (Vorschau im Browser): im WebAssembly, wenn es den Befehl kennt (dieselben Rust-Dateien). In der App bleibt es
  // beim Rechnen im Hintergrund über die Brücke – große Aufträge (ganze Programme) sollen das Fenster nicht anhalten
  if (!IN_TAURI && !(args instanceof Uint8Array)) {
    const w = rustNowIfKnown<T>(cmd, args);
    if (w !== null && !isErr(w) && (opts.usable ? opts.usable(w) : !hasNull(w))) return w;
  }
  if (!IN_TAURI) return ts();
  const { invoke } = await import("@tauri-apps/api/core");
  const dev = !!(import.meta as any).env?.DEV;
  const log = (text: string) => { if (dev) void invoke("dev_log", { text: `${cmd}: ${text}` }).catch(() => {}); };
  const t0 = performance.now();
  let rust: T;
  try { rust = await invoke<T>(cmd, args, opts.headers ? { headers: opts.headers } : undefined); }
  catch (e) { console.warn(`${cmd} failed in Rust, the window does it:`, e); log(`failed in Rust (${String(e)}), the TypeScript does it`); return ts(); }
  // gar keine Antwort (null): bei manchen Befehlen gewollt (z. B. Text zu lang für einen QR-Code) – das Fenster sagt, was es heißt
  if (rust === null || isErr(rust)) return ts();
  if (opts.usable ? !opts.usable(rust) : hasNull(rust)) { log("a number is missing in Rust's answer, the TypeScript does it"); return ts(); }
  if (!told.has(cmd)) { told.add(cmd); log(`done in Rust (${Math.round(performance.now() - t0)} ms), the TypeScript did not run`); }
  return rust;
}

/**
 * Datei sofort in Rust lesen (WebAssembly, Befehl …_now): Antwort { ok } oder { error } – der Fehler kommt als Ausnahme
 * mit derselben Meldung wie früher im Fenster. Ohne WebAssembly ebenfalls eine Ausnahme.
 */
export function readNow<T>(cmd: string, args: Record<string, unknown>): T {
  const r = rustNowIfKnown<{ ok?: T; error?: string }>(cmd, args);
  if (r && typeof r === "object" && "ok" in r) return r.ok as T;
  if (r && typeof r === "object" && typeof r.error === "string") throw new Error(r.error);
  throw new Error(`${cmd}: Rust (WebAssembly) is not available`);
}

/** ts für readInRust, wo es nur noch Rust gibt: ohne Rust ein Fehler statt einer Rechnung */
export const noWindowCopy = (cmd: string) => (): never => { throw new Error(`${cmd}: Rust (WebAssembly) is not available`); };

/** Rust denselben Text lesen lassen und mit dem vergleichen, was das TypeScript gelesen hat (wartet nicht) */
export function checkImport(cmd: string, args: Record<string, unknown> | Uint8Array, ts: unknown, headers?: Record<string, string>) {
  if (!IN_TAURI) return;
  void (async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    const dev = !!(import.meta as any).env?.DEV;
    const t0 = performance.now();
    let rust: unknown;
    try { rust = await invoke(cmd, args, headers ? { headers } : undefined); } catch (e) { console.warn(`import ${cmd} failed in Rust:`, e); return; }
    const d = importDiff(ts, rust);
    if (d) console.warn(`import ${cmd}: Rust reads it differently – ${d}`);
    if (dev) void invoke("dev_log", { text: `import ${cmd}: ${d ? `DIFFERENT from the TypeScript – ${d}` : "same as the TypeScript"} (${Math.round(performance.now() - t0)} ms with the comparison)` }).catch(() => {});
  })();
}
