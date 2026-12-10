/**
 * FREQUENZUMRICHTER-FENSTER (VFD): Oberfläche und kleine Entscheidungen ohne Fenster – für ui/vfdPanel.ts, damit es
 * auch in Tests läuft. Gerechnet und gebaut wird in Rust (src-wasm/vfdui.rs, Befehle vfd_panel und vfd_ui). Die
 * kleinen Entscheidungen geben ohne Rust die sichere Antwort (Drehzahl 0, kein Register) – kein Knopf wartet auf Rust.
 * Die Verbindung zum Umrichter selbst (Modbus) läuft wie bisher in der App (src-tauri/src/vfd.rs, modbus.rs).
 * tests/vfdUiRust.test.ts
 */
import { rustNowIfKnown, rustOnly } from "../wasm/rustNow.ts";

export type Tr = (key: string) => string;
/** Text-Schlüssel mit Werten – das Fenster setzt sie mit t() ein (Zoll usw.) */
export interface KeyText { k: string; p?: Record<string, string | number> }
export interface VfdStatus { rpm: number | null; hz: number | null; fault: number | null }
/** was showStatus anzeigt; fault fehlt = Störungszeile nicht anfassen */
export interface VfdStatusView { state: KeyText; on: boolean; fault?: KeyText | null; danger?: boolean }

/** fremde Namen in HTML (wie bisher in vfdPanel.ts: auch ' maskiert) */
export function vfdEsc(v: string): string {
  return String(v).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c] as string));
}

// ---------------------------------------------------------------------------------------------------------------------
// Oberfläche

let keys: string[] | null = null;

export function vfdPanelHtml(tr: Tr): string {
  keys ??= rustOnly<string[]>("vfd_panel", { keys: true }, "vfd panel", (r: any) => r?.keys, Array.isArray);
  const tx = Object.fromEntries(keys.map(k => [k, tr(k)]));
  return rustOnly<string>("vfd_panel", { tx }, "vfd panel", (r: any) => r?.html, (x: unknown) => typeof x === "string" && x.includes('id="vfd-stop"'));
}

// ---------------------------------------------------------------------------------------------------------------------
// kleine Entscheidungen – nur in Rust; antwortet Rust nicht, gilt die sichere Antwort (keine Drehzahl, kein Register)

function ui<T>(args: Record<string, unknown>): T | null {
  try { return rustNowIfKnown<T>("vfd_ui", args); } catch { return null; }
}

/** Register-Eingabe "0x2000", "2000h" oder dezimal -> Zahl 0 … 65535 (null = leer/ungültig oder keine Antwort) */
export function vfdReg(v: string): number | null {
  const r = ui<{ n: number | null }>({ op: "reg", v });
  return r && (r.n === null || typeof r.n === "number") ? r.n : null;
}

/** Fehler aus Rust (modbus.rs / vfd.rs) -> Text-Schlüssel (raw = Meldung unverändert zeigen) */
export function vfdErr(m: string): KeyText | { raw: string } {
  const r = ui<KeyText | { raw: string }>({ op: "err", m });
  return r && ("k" in r || "raw" in r) ? r : { raw: m };
}

/** Anzeige von Ist-Drehzahl und Störung (st = null: keine Antwort) */
export function vfdStatusView(st: VfdStatus | null): VfdStatusView {
  const r = ui<VfdStatusView>({ op: "status", st });
  return r && r.state && typeof r.state.k === "string" ? r : { state: { k: "vfd.noAnswer" }, on: false };
}

/** Zahlenfelder des Fensters: Eingabe -> gespeicherter Wert (ungültig/zu klein = Standard, zu groß = Grenze) */
export const VFD_FIELDS: Record<string, [number, number, number]> = {
  "vfd-baud": [1200, 921600, 9600], "vfd-unit": [1, 247, 1], "vfd-max-rpm": [1, 100000, 24000], "vfd-max-hz": [1, 3000, 400],
};
export function vfdField(id: string, v: string, maxRpm: number): number {
  const r = ui<{ v: number }>({ op: "field", id, v, maxRpm });
  return r && typeof r.v === "number" ? r.v : (VFD_FIELDS[id]?.[2] ?? 0);
}

/** Drehzahl für „Setzen“: 0 … maxRpm, Unsinn (oder keine Antwort) = 0 */
export function vfdSetRpm(v: string, maxRpm: number): number {
  const r = ui<{ v: number }>({ op: "setRpm", v, maxRpm });
  return r && typeof r.v === "number" ? r.v : 0;
}
