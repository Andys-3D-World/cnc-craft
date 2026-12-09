/**
 * KOORDINATENSYSTEME G54–G59 (reine Logik, ohne Oberfläche)
 *
 * GRBL meldet das aktive System nicht im Statusbericht (dort steht nur der Versatz WCO), sondern nur auf $G:
 *   [GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]
 * Wichtig: M2/M30 am Jobende und jeder Reset stellen GRBL still auf G54 zurück.
 * Nullpunkt setzen immer mit P0 (aktives System) – P1 wäre fest G54.
 */
export const WCS_LIST = ["G54", "G55", "G56", "G57", "G58", "G59"] as const;
export type Wcs = typeof WCS_LIST[number];

/** Nullpunkt im AKTIVEN System setzen, z. B. zeroCommand("XY") → "G10 L20 P0 X0 Y0" */
export function zeroCommand(axes: string): string {
  return "G10 L20 P0 " + axes.toUpperCase().split("").map(a => a + "0").join(" ");
}

// Welches System eine $G-Antwort oder eine Handzeile nennt und ob eine Zeile es zurücksetzt (M2/M30), rechnet nur Rust
// (src-tauri/src/rules.rs: parseActiveWcs, wcsInLine, lineResetsWcs – machine.ts und wcsSync.ts fragen es).
