/**
 * FRÄSRICHTUNG je Bearbeitung: Gleichlauf oder Gegenlauf – angewendet wird sie nur in Rust (millgcode.rs, pocket.rs)
 *
 * Bezug: Spindel dreht von oben gesehen im Uhrzeigersinn (M3). „Drehrichtung umkehren“ (spindleDir.ts) gleicht nur eine
 * falsche Verkabelung aus – der Fräser dreht auch dann rechts herum, also ändert sich hier nichts.
 *
 * Gleichlauf: der Fräser „rollt“ am Material entlang wie ein Rad, das Material liegt rechts von der Fahrtrichtung.
 *   außen um das Teil:    im Uhrzeigersinn     (G2)
 *   innen (Loch, Tasche): gegen den Uhrzeigersinn (G3)
 * Gegenlauf: genau umgekehrt.
 *
 * "" (Standard) heißt: wie es bisher war – nichts wird umgedreht. Das ist NICHT überall dasselbe:
 * Linienzüge liefen außen gegen und innen im Uhrzeigersinn (Gegenlauf), Kreise ohne Stege immer G2
 * (außen Gleichlauf, innen Gegenlauf). So bleiben bestehende Projekte und Einstellwerte unverändert.
 */
import { rustOnly } from "./wasm/rustNow.ts";

export type MillDir = "" | "climb" | "conventional";
/** Wo liegt der Fräser? outside = außerhalb des Fertigteils, inside = in Loch oder Tasche */
export type MillSide = "outside" | "inside";

/**
 * Einstellung gesäubert (kann aus einer Projektdatei kommen) – prüft nur Rust (inputs.rs). Ohne Antwort ein Fehler: ein
 * erfundenes "" würde eine gewählte Richtung still verwerfen.
 */
export function cleanMillDir(v: unknown): MillDir {
  return rustOnly<MillDir>("inputs_wrapped", { job: { op: "millDir", v: typeof v === "string" ? v : null } }, "cleanMillDir",
    r => r.r, x => x === "" || x === "climb" || x === "conventional");
}
