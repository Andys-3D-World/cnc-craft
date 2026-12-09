/**
 * KAMERA-MATHEMATIK IN RUST (src-tauri/src/cameramath.rs, als WebAssembly)
 *
 * Was gespeichert und gebrannt wird – die Abbildung beim Speichern der Ausrichtung und der G-Code der Kreuze –, rechnet
 * nur Rust. Ohne brauchbare Antwort gibt es einen Fehler: dann wird nichts gespeichert und nichts gebrannt.
 *
 * Koordinaten:
 *   Bild (u, v)        0…1 von links oben, so wie das Bild angezeigt wird (nach Drehen/Spiegeln)
 *   normiert (nx, ny)  Bildmitte = 0, ny = -1 … +1 (oben … unten), nx = -ar … +ar (ar = Breite/Höhe)
 *   Bett (x, y)        mm, Nullpunkt links unten wie auf der Arbeitsfläche
 * Linse: radiale Verzeichnung mit k1 (verzerrt = unverzerrt · (1 + k1 · r²); k1 < 0 Tonne, k1 > 0 Kissen).
 * Perspektive: Homographie H (3×3), bildet Bett-mm auf unverzerrte normierte Bildpunkte ab (aus 4 Punktpaaren).
 */
import { rustOnly } from "../wasm/rustNow.ts";

/** Homographie: 9 Werte, zeilenweise */
export type Mat3 = number[];

/** Rechnen nur in Rust (cameramath.rs, camera_check als WebAssembly); usable prüft Rusts Antwort, sonst ein Fehler */
export function calcCamera<R>(job: Record<string, unknown> & { op: string }, usable: (r: R) => boolean): R {
  return rustOnly<R>("camera_check", { job: JSON.parse(JSON.stringify(job)) }, "camera " + job.op, (r: unknown) => r, usable);
}
