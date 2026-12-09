/**
 * OFFENE PFADE ZU GESCHLOSSENEN VERBINDEN
 *
 * Ketten aus Pfaden, deren Enden höchstens `tol` auseinander liegen. Nur Ketten, die sich schließen, werden geliefert –
 * was offen bleibt, kommt unverändert zurück (mit der Lücke, die übrig ist). Gerechnet nur in Rust (pathops.rs).
 *
 * keepGaps: jeder Punkt bleibt, wo er ist, die Lücke wird nur mit einem geraden Stück überbrückt (Befehl „Vektoren
 * schließen“). Ohne: Endpunkte werden aufeinander gezogen (Abstand höchstens tol, beim Wählen von Außen/Innen/Tasche).
 */

export interface P { x: number; y: number }
export interface JoinItem<T> { ref: T; pts: P[] }
export interface JoinResult<T> {
  closed: { pts: P[]; from: T[] }[];
  /** offen geblieben: Formen der Kette und Abstand ihrer Enden */
  left: { from: T[]; gap: number }[];
}
