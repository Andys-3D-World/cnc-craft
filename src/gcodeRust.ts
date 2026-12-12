/**
 * G-CODE DER FORMEN NUR AUS RUST („nur Rust“, Schritt 3) – Fräse, Laser, Plasma
 *
 * In der App rechnet Rust den G-Code der Formen allein (millgcode.rs, lasergcode.rs, plasmagcode.rs); das Fenster
 * rechnet ihn nicht mehr mit. Dass beide gleich rechnen, zeigen die Zwillings-Tests (millgcode-, lasergcode-,
 * plasmagcode-Fixtures, Zeile für Zeile). Danach laufen in cam.ts dieselben Schritte wie immer (Bogen-Glättung,
 * Sperrzonen, Drehachse, Hinweise), und vor „Zur Maschine“ prüft gcodeLint den fertigen Text.
 *
 * Kann Rust einen Auftrag nicht (Auftrag nicht baubar, Fehler, leere Antwort), sagt askRust den Grund – dann gibt es
 * keinen G-Code, sondern eine Meldung (cam.ts, refused). Vorschau im Browser: dieselben Rust-Dateien als WebAssembly (src-wasm, gleiche Befehle);
 * tests/gcodeWasm.test.ts zeigt, dass sie dieselben Programme geben wie die App.
 */
import { rustNowBin, rustNowIfKnown, rustNowReady } from "./wasm/rustNow.ts";

const IN_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
/** Rust macht den G-Code: in der App über die Brücke, sonst als WebAssembly (wenn geladen) */
export const gcodeInApp = () => IN_TAURI || rustNowReady();

/** Hinweis aus Rust: Übersetzungs-Schlüssel und Werte */
export interface RustWarn { key: string; p: [string, string][] }

export type Asked<T> = { ok: true; r: T; ms: number } | { ok: false; no: string };

/**
 * Rust rechnen lassen. job = Auftrag oder { no: Grund } (der Auftrag ließ sich nicht bauen). good prüft die Antwort
 * (z. B. kein leerer G-Code) – sagt sie nein, rechnet das Fenster.
 */
export async function askRust<T>(cmd: string, job: Record<string, unknown> | { no: string }, args: (job: Record<string, unknown>) => Record<string, unknown> | Uint8Array,
  good: (r: T) => boolean = () => true): Promise<Asked<T>> {
  if ("no" in job) return { ok: false, no: String(job.no) };
  const t0 = performance.now();
  if (!IN_TAURI) return askRustNow(cmd, job, args, good);
  try {
    const { invoke } = await import("@tauri-apps/api/core");
    const r = await invoke<T>(cmd, args(job));
    if (r === null || r === undefined || !good(r)) return { ok: false, no: `${cmd}: answer not usable` };
    return { ok: true, r, ms: performance.now() - t0 };
  } catch (e) {
    return { ok: false, no: `${cmd}: ${String(e)}` };
  }
}

/** wie askRust, aber sofort: dieselben Befehle als WebAssembly (Rohdaten: Antwort im Kopf); ein unbekannter Befehl = keine Antwort */
export function askRustNow<T>(cmd: string, job: Record<string, unknown> | { no: string }, args: (job: Record<string, unknown>) => Record<string, unknown> | Uint8Array,
  good: (r: T) => boolean = () => true): Asked<T> {
  if ("no" in job) return { ok: false, no: String(job.no) };
  const t0 = performance.now();
  let r: T | null = null;
  try {
    const a = args(job);
    r = a instanceof Uint8Array ? (rustNowBin(cmd, a)?.head ?? null) : rustNowIfKnown<T>(cmd, a);
  } catch (e) { return { ok: false, no: `${cmd}: ${String(e)}` }; }
  if (r === null || r === undefined || !good(r)) return { ok: false, no: `${cmd}: no answer from WebAssembly` };
  return { ok: true, r, ms: performance.now() - t0 };
}

/** eigene G-Code-Zeilen für diese Maschinen-Art (gcodelines.rs); null = keine, bad = von Hand verändert und nicht brauchbar */
export interface OwnLines { start: string[]; between: string[]; end: string[]; notes: string[]; bad?: boolean }
export function ownLines(mode: string, notes: string[]): OwnLines | null {
  const raw = typeof localStorage === "undefined" ? null : localStorage.getItem("cnc_craft_gcode_lines");
  return raw ? rustNowIfKnown<OwnLines | null>("own_lines", { raw, mode, notes }) : null;
}
/** Fräse: Umrichter über M8 und Wartezeit nach dem Spindelstart (spindlestart.rs, Fenster src-ui/spindlew.rs); null = nie
 *  eingestellt. tx = Text in der Sprache des G-Codes (Rust macht daraus ASCII-Kommentare) */
export interface MillSpindle { raw: string; on: string; off: string; spinUp: string }
export function millSpindle(tx: (key: string) => string): MillSpindle | null {
  const raw = typeof localStorage === "undefined" ? null : localStorage.getItem("cnc_craft_mill_spindle");
  return raw ? { raw, on: tx("gc.vfdOn"), off: tx("gc.vfdOff"), spinUp: tx("gc.spinUp") } : null;
}
/** … gleich in ein fertiges Programm einsetzen (Drehbank, 3D-Fräsen); spindle nur beim Fräsen */
export function withOwnLines(gcode: string, mode: string, notes: string[], spindle: MillSpindle | null = null): { gcode: string; own: OwnLines | null } {
  const own = ownLines(mode, notes);
  const use = own && !own.bad ? own : null;
  const r = use || spindle ? rustNowIfKnown<{ gcode: string }>("gcode_finish", { gcode, steps: { own: use, spindle } }) : null;
  return { gcode: r?.gcode ?? gcode, own };
}

/** Den Auftrag bauen; geht es nicht, der Grund */
export const buildJob = <J>(make: () => J): J | { no: string } => { try { return make(); } catch (e) { return { no: "job failed: " + String(e) }; } };

/** Meldung, wenn Rust einen Auftrag nicht rechnen kann (ein Bild lädt noch, ein Wert ist keine Zahl, sonst der Grund – gefiltert);
 *  t = die Übersetzung (i18n.ts), hier hereingereicht, damit diese Datei ohne die Sprachdateien läuft (Tests) */
export function refusalText(why: string, t: (key: string, p?: Record<string, string | number>) => string): string {
  if (/image is not loaded/.test(why)) return t("gcw.imageLoading");
  if (/not a number/.test(why)) return t("gcw.notNumber");
  return t("gcw.rustNo", { why: why.replace(/[^\w .:,=\/()+-]/g, "").slice(0, 160) });
}

/** beim Entwickeln eine Zeile im Terminal (woher der G-Code kam) */
export function gcodeLog(text: string) {
  if (!IN_TAURI || !(import.meta as any).env?.DEV) return;
  void import("@tauri-apps/api/core").then(({ invoke }) => invoke("dev_log", { text })).catch(() => {});
}
