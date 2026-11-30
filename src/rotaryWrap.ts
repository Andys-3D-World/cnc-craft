/**
 * DREHACHSE – G-Code auf den Zylinder umrechnen (Laser und Fräse, ohne Abhängigkeiten → testbar)
 *
 * Der G-Code ist für die abgewickelte Fläche gerechnet (Y = mm rundherum auf der Oberfläche). Hier wird:
 *   1. Y in die Drehung umgerechnet: A in Grad (eigene A-Achse) oder Y-Weg (Drehachse am Y-Anschluss)
 *   2. jeder Bogen (G2/G3) in kurze Geraden zerlegt – ein Bogen in X/Y ist auf dem Zylinder keiner mehr
 *   3. der Vorschub je Fahrt neu gesetzt: GRBL & Co. rechnen F über alle Achsen zusammen, bei A also in
 *      „Grad pro Minute“. F wird so umgerechnet, dass die Geschwindigkeit auf der Oberfläche stimmt.
 *      Fräse: Die Schneide steht tiefer (Z < 0 = in den Zylinder hinein), dort ist der Weg rundherum kürzer.
 * Was nicht sicher umzurechnen ist (G91 relativ, G20 Zoll, G92/G10, Bögen außerhalb G17), wird abgelehnt.
 *
 * LAGE DER DREHACHSE: Gerechnet wird immer so, als läge die Achse entlang X („intern“). Liegt sie an der Maschine
 * entlang Y, wird vorher und nachher um 90° gedreht (axesToInternal / axesToMachine) – eine Drehung, keine
 * Spiegelung: X_intern = Y, Y_intern = −X. A dreht dann (rechte Hand) um +Y statt um +X.
 * Andersherum drehende Achse („Drehrichtung umkehren“): der Wert für die Drehung bekommt ein Minus.
 *
 * ROHTEIL-FORM (rotaryStock.ts):
 *  - Eckig/Vieleck (wrapPrism): Die Flächen liegen nebeneinander im Band. Jede Fläche wird eben bearbeitet: A dreht
 *    auf die Fläche, dann normaler X/Y/Z-Code (Bögen bleiben Bögen, Vorschub bleibt). Quer = Abstand zur Flächenmitte,
 *    Z 0 = Fläche 1; niedrigere/höhere Flächen werden ausgeglichen. VOR JEDER DREHUNG fährt Z über die Ecke.
 *    Wozu eine Fläche gehört, entscheidet die Mitte der Schnitte zwischen zwei Eilgängen; läuft ein Schnitt weiter als
 *    `overrun` über die Kante, wird abgelehnt.
 *  - Kegel (wrapCone): rundherum zählt die Oberfläche am örtlichen Durchmesser (Winkel = Weg / örtlicher Radius),
 *    Z folgt der Schräge; Stücke höchstens 1 mm, weil der Winkel sich entlang der Achse ändert.
  * Umgerechnet wird nur in Rust (src-tauri/src/rotarywrap.rs; App: post_rotary, sonst sofort als WebAssembly).
 */
import { rustNow } from "./wasm/rustNow.ts";
import { wrapJob } from "./rotaryRust.ts";
import { type RotaryStock } from "./rotaryStock.ts";

export interface WrapOptions {
  axis: "y" | "a";      // eigene A-Achse (Grad) oder Y-Anschluss (Y-Weg)
  driveDia: number;     // Durchmesser, der die Drehung bestimmt (Rolle oder Teil)
  partDia: number;      // Durchmesser des Teils (für den Vorschub an der Schneide)
  mmPerRot: number;     // Y-Weg pro Umdrehung (nur Y-Anschluss)
  depthFeed: boolean;   // Fräse: Vorschub auf den Radius an der Schneide (R + Z) beziehen
  along?: "x" | "y";    // Lage der Drehachse an der Maschine (Standard X)
  reverse?: boolean;    // Drehrichtung umkehren
  /** "internal": G-Code ist schon intern (Achse entlang X, z. B. 3D rundum) – nur am Ende auf die Maschine drehen */
  input?: "machine" | "internal";
  stock?: RotaryStock;  // Form des Rohteils (fehlt = rund)
  overrun?: number;     // Eckig: so weit (mm) darf ein Schnitt über die Kante laufen (Fräser-Überstand, Laser-Auslauf)
  laser?: boolean;      // Laser: vor dem Drehen zusätzlich S0
  faceLabel?: (k: number) => string; // Kommentar an der Drehung (Fläche k)
}

export type WrapError = "relative" | "inch" | "offset" | "plane" | "arc" | "crossing" | "cycle";
export type WrapResult = { ok: true; lines: string[] } | { ok: false; error: WrapError; line: number };

/** Y (mm auf der Oberfläche) → Wert für die Maschine */
export function mapSurfaceY(y: number, o: WrapOptions): number {
  const turns = (o.reverse ? -y : y) / (Math.PI * o.driveDia);
  return o.axis === "a" ? turns * 360 : turns * o.mmPerRot;
}

/** Wörter X/Y/I/J umbenennen (mit Vorzeichen), Kommentare bleiben – eine Drehung um 90° um Z */
function remapAxes(src: string[], map: Record<string, [string, number]>): string[] {
  const n4 = (v: number) => (Math.abs(v) < 5e-5 ? "0" : String(+v.toFixed(4)));
  return src.map(line => /^\s*\$/.test(line) ? line : line.replace(/(\([^)]*\)|;.*$)|(?<![A-Z])([XYIJ])\s*([-+]?(?:\d+\.?\d*|\.\d+))/gi,
    (m, comment, l, v) => {
      if (comment) return m;
      const [nl, sg] = map[l.toUpperCase()];
      return nl + n4(sg * parseFloat(v));
    }));
}
/** Maschine (Achse entlang Y) → intern (Achse entlang X): X_i = Y, Y_i = −X */
export const axesToInternal = (src: string[]) => remapAxes(src, { X: ["Y", -1], Y: ["X", 1], I: ["J", -1], J: ["I", 1] });
/** intern → Maschine (Achse entlang Y): X = −Y_i, Y = X_i */
export const axesToMachine = (src: string[]) => remapAxes(src, { X: ["Y", 1], Y: ["X", -1], I: ["J", 1], J: ["I", -1] });

export function wrapGcode(src: string[], o: WrapOptions): WrapResult {
  // nur Rust (rotarywrap.rs; App: post_rotary, sonst sofort als WebAssembly) – ohne Antwort ein Fehler, dann kein G-Code
  const r = rustNow<WrapResult>("post_rotary", { lines: src, options: wrapJob(o) });
  if (!r || typeof r.ok !== "boolean") throw new Error("post_rotary: Rust (WebAssembly) is not available");
  return r;
}
