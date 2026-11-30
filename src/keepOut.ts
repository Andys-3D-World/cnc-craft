/**
 * SPERRZONEN FÜR SPANNPRATZEN (nur Fräse)
 *
 * Eine Sperrzone ist ein Rechteck oder Kreis in der Zeichnung mit `keepOut: { height, margin }` – wird nie gefräst.
 * Höhe = Oberkante der Pratze über Z0, Sicherheitshöhe = Höhe + Luft.
 *
 * Nachbearbeitung des fertigen G-Codes:
 *  - Eilfahrt (G0) durch eine Zone unter der Sicherheitshöhe: vorher Z hoch, danach wieder auf die alte Höhe
 *  - Schnitt in eine Zone unter ihrer Höhe lässt sich nicht umgehen: Warnung mit der Form, der G-Code bleibt, wie er ist
 *  - Lage unbekannt (Anfang, nach Werkzeugwechsel, G53): die Eilfahrt zählt, als ginge sie durch alle Zonen
 * Die Zone wird um den Fräser-Radius vergrößert (der Fräser hat eine Breite).
 * Keine Abhängigkeiten (Tests: `npm test`).
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface Pt2 { x: number; y: number }
export interface KeepZone { pts: Pt2[]; height: number; margin: number }
export interface KeepHit { zone: number; label: string; line: number; kind: "cut" | "rapid" }
export interface KeepResult { gcode: string; raised: number; hits: KeepHit[]; unsure: boolean }

export const KEEP_HEIGHT = 15, KEEP_MARGIN = 5;

export function isKeepOut(s: any): boolean { return !!s?.keepOut; }

/** Werte aus der Datei absichern */
export function keepValues(s: any): { height: number; margin: number } {
  const h = Number(s?.keepOut?.height), m = Number(s?.keepOut?.margin);
  return { height: Number.isFinite(h) ? h : KEEP_HEIGHT, margin: Number.isFinite(m) && m >= 0 ? m : KEEP_MARGIN };
}

/**
 * Sperrzonen (Spanner, Anschläge) über den fertigen G-Code: Eilgänge darüber werden angehoben, Schnitte hinein gemeldet.
 */
export function applyKeepOuts(gcode: string, zonesIn: KeepZone[], opts: { radius: number; note: string }): KeepResult {
  // nur Rust (keepout.rs; App: post_keepouts, sonst sofort als WebAssembly) – ohne Antwort ein Fehler, dann gibt es keinen G-Code
  const r = rustNow<KeepResult>("post_keepouts", { gcode, zones: zonesIn.map(z => ({ pts: z.pts.map(p => ({ x: p.x, y: p.y })), height: z.height, margin: z.margin })), radius: opts.radius, note: opts.note });
  if (!r || typeof r.gcode !== "string") throw new Error("post_keepouts: Rust (WebAssembly) is not available");
  return r;
}

