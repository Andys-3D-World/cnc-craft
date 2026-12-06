/**
 * LASER-TESTSCHUSS: Leistung in % → S-Wert und die Befehle zum Feuern im Stillstand (für ui/spindlePanel.ts, ohne
 * Fenster – damit es auch in Tests läuft). Gerechnet wird in Rust (src-wasm/laserfire.rs, Befehl laser_fire);
 * laserFireTs ist die bisherige Rechnung und springt ein, wenn Rust nicht antwortet – der Knopf wartet nie.
 * Gefeuert wird nur, solange der Knopf gedrückt ist (startFire/stopFire in spindlePanel.ts). tests/laserFireRust.test.ts
 */
import { rustNow } from "./wasm/rustNow.ts";

export interface LaserFire { s: number; lines: string[] }

export function laserFire(percent: number, sMax: number, grbl: boolean): LaserFire {
  const r = rustNow<LaserFire>("laser_fire", { percent, sMax, grbl });
  return r && typeof r.s === "number" && Array.isArray(r.lines) ? r : laserFireTs(percent, sMax, grbl);
}

export function laserFireTs(percent: number, sMax: number, grbl: boolean): LaserFire {
  const p = Math.max(0, Math.min(100, percent));
  const s = Math.round(p / 100 * sMax * 10) / 10;
  // GRBL-Lasermodus feuert mit M3 nur im G1-Modus
  return { s, lines: grbl ? ["G1 F100", `M3 S${s}`] : [`M3 S${s}`] };
}
