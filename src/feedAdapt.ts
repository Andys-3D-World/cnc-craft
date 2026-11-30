/**
 * VORSCHUB IN KURVEN ANPASSEN (Feedrate Adaptive Control) – nur Fräse.
 *
 * Problem: In engen Kurven und Innenecken umschlingt der Fräser mehr Material als auf der Geraden
 * (bei einem durchgehenden Nutschnitt liegt die äußere Wand immer „innen“ um den Fräser herum).
 * Mit gleichem F gibt es dort Rattern oder einen abgebrochenen Fräser.
 *
 * Verfahren (Nachbearbeitung des fertigen G-Codes, deshalb stimmen Simulation und Zeit automatisch):
 *   1. Zusammenhängende Schnitt-Bewegungen in der Ebene (G1/G2/G3 ohne Z-Änderung) bilden eine Kette.
 *   2. Entlang der Kette wird die Richtungsänderung gezählt: Ecken als Sprung, Bögen gleichmäßig (Länge / Radius).
 *      Im Fenster von einem Fräserdurchmesser ergibt das einen „wirksamen Radius“ R = Fenster / Drehung.
 *   3. Faktor = R / (R + Fräserradius) – die bekannte Formel für Innenbögen (Schneide läuft außen schneller).
 *      Ab 90 % bleibt der normale Vorschub, darunter in 10-%-Stufen, nie unter dem Minimum.
 *   4. Kurz vor und nach der Ecke (Fräserradius) wird schon/noch langsam gefahren; lange Geraden und Bögen werden
 *      dafür geteilt. F wird nur geschrieben, wenn es sich ändert.
 * Bei G20 (Zoll), G91 (relativ) oder einer anderen Ebene als G17 bleibt der G-Code unverändert.
 */
import { rustNow } from "./wasm/rustNow.ts";

/** Einstellungen (rechte Seite → Fräsparameter) */
export const feedAdapt = { on: false, minPct: 50 };
const KEY = "cnc_craft_feed_adapt";

export function loadFeedAdapt() {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return;
    const o = JSON.parse(raw);
    if (typeof o.on === "boolean") feedAdapt.on = o.on;
    if (Number.isFinite(+o.minPct)) feedAdapt.minPct = clampPct(+o.minPct);
  } catch { /* Standardwerte */ }
}

export function saveFeedAdapt() {
  try { localStorage.setItem(KEY, JSON.stringify(feedAdapt)); } catch { /* egal */ }
}

export const clampPct = (v: number) => Math.max(10, Math.min(100, Math.round(v)));


/**
 * Vorschub in engen Kurven und Innenecken senken – rechnet nur Rust (feedadapt.rs, sofort als WebAssembly)
 * @param gcode       G-Code (Ausschnitt einer Form) – Position und F vom Anfang sind nicht bekannt, bis sie gesetzt werden
 * @param toolRadius  Fräserradius in mm
 * @param minPct      kleinster Vorschub in % (10 … 100)
 */
export function adaptFeed(gcode: string, toolRadius: number, minPct: number): string {
  const r = rustNow<string>("feed_adapt", { gcode, toolRadius, minPct });
  if (typeof r !== "string") throw new Error("feed_adapt: Rust (WebAssembly) is not available");
  return r;
}
