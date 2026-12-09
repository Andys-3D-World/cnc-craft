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
 * Gerechnet wird nur in Rust (keepout.rs, sofort als WebAssembly). Tests: `npm test`.
 */
import { rustNow, rustOnly } from "./wasm/rustNow.ts";

export interface Pt2 { x: number; y: number }
export interface KeepZone { pts: Pt2[]; height: number; margin: number }
export interface KeepHit { zone: number; label: string; line: number; kind: "cut" | "rapid" }
export interface KeepResult { gcode: string; raised: number; hits: KeepHit[]; unsure: boolean }

export const KEEP_HEIGHT = 15, KEEP_MARGIN = 5;

/** Nur der Haken in den Daten der Form, keine Rechnung. Bleibt hier: eine Pratze darf nie zur Fräsform werden, weil Rust nicht antwortet */
export function isKeepOut(s: any): boolean { return !!s?.keepOut; }

/** für JSON: eine Zahl, die keine endliche ist, als Text – Rust liest sie mit Number() wie das Fenster (null wäre dort 0) */
const plain = (v: unknown) => (typeof v === "number" && !Number.isFinite(v) ? String(v) : v);

/**
 * Werte aus der Datei absichern – nur Rust (keep_values in keepout.rs). Ohne Antwort ein Fehler: mit erfundenen Werten führe
 * eine Eilfahrt vielleicht durch eine hohe Pratze, so gibt es keinen G-Code.
 */
export function keepValues(s: any): { height: number; margin: number } {
  return rustOnly("keep_out_values", { height: plain(s?.keepOut?.height), margin: plain(s?.keepOut?.margin) }, "keepValues",
    r => ({ height: r.height, margin: r.margin }), v => Number.isFinite(v?.height) && Number.isFinite(v?.margin));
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

