/**
 * AUFTRAG HIER STARTEN (Rechnung, Tests in tests/jobOrigin.test.ts)
 *
 * Der G-Code bleibt, wie er ist. Stattdessen sagen wir der Maschine: „Die Stelle, an der der Kopf gerade steht, hat im
 * Auftrag die Koordinate X/Y des gewählten Bezugspunkts.“ So stimmen Rahmen, Simulation, gespeicherte Dateien und der
 * Grenzen-Check weiter, und alle wirken gleich wie beim normalen Nullpunkt (dieselbe Art G10 L20, aktives System).
 */
export type JobAnchor = "tl" | "tc" | "tr" | "ml" | "mc" | "mr" | "bl" | "bc" | "br";

export interface JobBox { x0: number; y0: number; x1: number; y1: number }

// Der Befehl dazu (G10 L20 P0 X… Y…) kommt nur aus Rust (rules.rs, jobHereCommand; jobTools.ts fragt es).
