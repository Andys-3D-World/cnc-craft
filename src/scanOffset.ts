/**
 * VERSATZ BEIM HIN- UND ZURÜCKFAHREN (Laser, Füllen und Bildgravur)
 *
 * Beim Gravieren zündet der Laser immer ein kleines Stück zu spät. Fährt er abwechselnd hin und zurück, liegen die Linien
 * der beiden Richtungen deshalb versetzt: Kanten werden ausgefranst, feine Linien doppelt. Abhilfe: jede Zeile um den halben
 * Versatz entgegen ihrer Fahrtrichtung schieben – so kommen beide Richtungen zusammen und das Bild bleibt an seinem Platz.
 *
 * Die Werte misst die Testkarte auf der eigenen Maschine, je Geschwindigkeit eine Stützstelle. Dazwischen wird gerade
 * gerechnet, außerhalb gilt der Randwert. 0 oder keine Werte = alles wie vorher (es wird dann nichts gerechnet).
 * Geprüft und gelesen wird nur in Rust (layercuts.rs, der Text in tcread.rs).
 */
import { rustOnly } from "./wasm/rustNow.ts";

export interface ScanPoint { speed: number; mm: number }

/** Eingabefeld „Geschwindigkeit:mm, …“ lesen und schreiben */
export function parseScanText(text: string): ScanPoint[] {
  return rustOnly("layer_cuts_check", { job: { op: "scanParse", text } }, "parseScanText", (r: unknown) => r, Array.isArray);
}

export function formatScanText(points: ScanPoint[] | undefined): string {
  return rustOnly("tc_read", { scan: (points || []).map(p => [p.speed, p.mm]) }, "formatScanText", r => r.text, x => typeof x === "string");
}
