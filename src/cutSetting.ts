/**
 * STARTPUNKT UND RICHTUNG EINER KONTUR – die Felder an der Form (Tests in tests/cutSetting.test.ts)
 *
 * Felder an der Form, beide freiwillig. Fehlen sie, ändert sich am G-Code nichts:
 *   cutStart  Anteil 0..1 entlang der eigenen Kontur (nur geschlossene Konturen)
 *   cutDir    "cw"/"ccw" für geschlossene Konturen (Richtung im Raum), "forward"/"reverse" für offene (Zeichenrichtung)
 *
 * WAS GEWINNT (gilt für Laser, Plasma und Fräse; steht auch im Werkzeug-Fenster):
 *   - Von Hand gesetzt gewinnt: Richtung vor Gleich-/Gegenlauf und vor der Plasma-Regel (außen im Uhrzeigersinn);
 *     Startpunkt vor der Suche nach der schärfsten Ecke, der Anfahrt-Suche und der Reihenfolge-Optimierung.
 *   - Die Reihenfolge-Optimierung sortiert weiter die Konturen, ändert aber weder gesetzten Start noch gesetzte Richtung.
 *   - Haltestege gewinnen vor dem Start: Niemand soll in einem Steg eintauchen; der Start rückt dann ans Steg-Ende (mit Warnung).
 *   - Taschen, Bohren, V-Carve, Planfräsen und Gewinde bestimmen ihre Bahn selbst: dort wirkt die Einstellung nicht (mit Warnung).
 */
/*
 * Die Rechnung für Ansicht und Werkzeuge (welche Richtung gilt, Pfeil am Start, nächster Anteil, Gleichlauf) ist in Rust:
 * src-ui/cutset.rs (mit `cargo test`). Gefahren wird, wie cutplan.rs im App-Kern entscheidet. Hier bleiben die Leser der
 * Felder für den Auftrag an Rust (camJob.ts, laserJob.ts, planRust.ts).
 */

export type CutDir = "cw" | "ccw" | "forward" | "reverse";
export type MachineKind = "laser" | "plasma" | "mill";

export function cutDirOf(s: any): CutDir | null {
  return s?.cutDir === "cw" || s?.cutDir === "ccw" || s?.cutDir === "forward" || s?.cutDir === "reverse" ? s.cutDir : null;
}

export function cutStartOf(s: any): number | null {
  const v = s?.cutStart;
  return typeof v === "number" && Number.isFinite(v) && v >= 0 && v <= 1 ? v : null;
}

export function hasCutSetting(s: any): boolean {
  return cutDirOf(s) !== null || cutStartOf(s) !== null;
}

/** Gesetzte Richtung (cw/ccw) gegen die Gleich-/Gegenlauf-Vorgabe der Form: widerspricht sie? (Gleichlauf: außen im Uhrzeigersinn, innen gegen) */
export function overridesMillDir(shape: any): boolean {
  const dir = cutDirOf(shape), md = shape.millDir, mode = shape.millingMode;
  if ((dir !== "cw" && dir !== "ccw") || (md !== "climb" && md !== "conventional")) return false;
  if (mode !== "outside" && mode !== "inside") return false;
  return ((dir === "ccw") === (mode === "inside")) !== (md === "climb");
}
