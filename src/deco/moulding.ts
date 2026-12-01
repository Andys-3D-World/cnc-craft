/**
 * PROFILLEISTE ENTLANG EINER BAHN – gerechnet nur in Rust (deco.rs: Bahnen, G-Code, Vorschau); hier Arten und Einstellungen
 * (Tests: tests/deco.test.ts, tests/decoRust.test.ts)
 *
 * Ein Querschnitt (u = Abstand von der Linie, z ≤ 0) wird an einer Kontur entlanggezogen. Der Fräser fährt viele parallele
 * Bahnen; die Tiefe jeder Bahn ist die tiefste, bei der er den Querschnitt nirgends unterschreitet (Form des Fräsers
 * eingerechnet). Erst schruppen in Ebenen mit Aufmaß, dann schlichten. Genau an geraden Stücken; in engen Innenbögen
 * (Bogenradius kleiner als Profil plus Fräser) fallen Bahnen weg.
 */
export type MouldKind = "chamfer" | "cove" | "round" | "ogee" | "steps" | "double" | "groove" | "bead";
export const MOULD_KINDS: MouldKind[] = ["chamfer", "cove", "round", "ogee", "steps", "double", "groove", "bead"];
/** bei diesen bleibt das Material hinter dem Profil stehen */
export const STANDING: MouldKind[] = ["groove", "bead"];

export interface MouldOpts {
  kind: MouldKind; width: number; height: number;
  /** Fräser: Radius und Form (Höhe der Schneide im Abstand r von der Mitte) */
  R: number; shape: (r: number) => number;
  roughOver: number; finishOver: number; stepDown: number; allowance: number;
}
