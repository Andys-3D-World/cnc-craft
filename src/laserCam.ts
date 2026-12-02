/**
 * LASER-G-CODE (wie LightBurn, für GRBL im Laser-Modus $32=1) – der G-Code selbst entsteht nur in Rust (lasergcode.rs,
 * Auftrag aus laserJob.ts). Hier bleiben Helfer (Anfahrbahn, Füll-Linien für die Ansicht) und generateLaserGcode als
 * Aufruf von Rust. So entsteht das Programm:
 *
 * - Ebenen werden in der Reihenfolge der Ebenen-Liste gelasert (oben zuerst).
 * - "Füllen": waagerechte Scanlinien (gedreht um den Ebenen-Winkel) im Abstand "Linienabstand",
 *   abwechselnd hin und zurück. Alle geschlossenen Formen einer Ebene werden zusammen
 *   gefüllt (gerade/ungerade-Regel) -> Löcher in Buchstaben bleiben frei.
 * - "Linie": jede Kontur wird abgefahren, kleine/innere Konturen zuerst (Teile fallen
 *   sonst heraus, bevor ihre Löcher geschnitten sind). Mit "Reihenfolge optimieren" in der
 *   Reihenfolge mit den kürzesten Leerfahrten (Innenleben weiter zuerst, siehe cutOrder.ts).
 *   Wahlweise über Kreuz oder in Ringen (ringFill.ts). Konturen: Überlauf am Ende, Z je Durchgang (lasergcode.rs, z_depths).
 * - Bilder (Bildgravur): Zeile für Zeile, abwechselnd hin und zurück, vor allen Konturen der Ebene
 *   (siehe raster/imageShape.ts). Gerastert = Laser an/aus, Graustufen = Leistung folgt der Helligkeit.
 * - Leistung: S = Leistung% × S-Max ($30). M4 = dynamische Leistung (empfohlen),
 *   M3 = konstante Leistung. Bei jeder Leerfahrt steht zusätzlich S0 (Sicherheit).
 */
import { rustNowBin } from "./wasm/rustNow";
import { laserBody, laserJob } from "./laserJob";
import { finishPlanRecord, startPlanRecord } from "./planRust";
import { t } from "./i18n/i18n";

export const AVOID_MARGIN = 3; // mm Abstand der Leerfahrt-Umwege zu ausgeschnittenen Teilen

/**
 * Laser-G-Code der Formen – gerechnet nur in Rust (lasergcode.rs): Auftrag aus laserJob.ts, sofort als WebAssembly
 * (in der App fragt cam.ts dieselbe Rechnung über die Brücke). Kann Rust nicht: Fehler mit dem Grund.
 */
export function generateLaserGcode(shapes: any[]): { gcode: string | null; warnings: string[] } {
  if (!shapes.length) return { gcode: null, warnings: [] };
  // die Planung je Form (laserJob.ts) für tests/cutPlanRust.test.ts festhalten (planRust.ts)
  startPlanRecord();
  let job: ReturnType<typeof laserJob>;
  try { job = laserJob(shapes); } finally { finishPlanRecord(); }
  if ("no" in job) throw new Error("laser G-code: " + job.no);
  const r = rustNowBin("laser_generate", laserBody(job));
  if (!r || typeof r.head?.gcode !== "string") throw new Error("laser G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.head.gcode, warnings: (r.head.warnings as { key: string; p: [string, string][] }[]).map(w => t(w.key, Object.fromEntries(w.p))) };
}

