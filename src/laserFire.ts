/**
 * LASER-TESTSCHUSS: Leistung in % → S-Wert und die Befehle zum Feuern im Stillstand (für ui/spindlePanel.ts, ohne
 * Fenster – damit es auch in Tests läuft). Gerechnet wird in Rust (src-wasm/laserfire.rs, Befehl laser_fire);
 * Antwortet Rust nicht, gibt es keine Befehle (s 0, keine Zeilen) – dann feuert nichts.
 * Gefeuert wird nur, solange der Knopf gedrückt ist (startFire/stopFire in spindlePanel.ts). tests/laserFireRust.test.ts
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface LaserFire { s: number; lines: string[] }

export function laserFire(percent: number, sMax: number, grbl: boolean): LaserFire {
  try {
    const r = rustNow<LaserFire>("laser_fire", { percent, sMax, grbl });
    if (r && typeof r.s === "number" && Array.isArray(r.lines)) return r;
  } catch { /* unten: nichts feuern */ }
  console.warn("laser_fire: keine Antwort von Rust – Testschuss ohne Befehle");
  return { s: 0, lines: [] };
}
