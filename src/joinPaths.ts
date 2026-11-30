/**
 * OFFENE PFADE ZU GESCHLOSSENEN VERBINDEN
 *
 * Ketten aus Pfaden, deren Enden höchstens `tol` auseinander liegen. Nur Ketten, die sich schließen, werden geliefert –
 * was offen bleibt, kommt unverändert zurück (mit der Lücke, die übrig ist). Gerechnet nur in Rust (pathops.rs).
 *
 * keepGaps: jeder Punkt bleibt, wo er ist, die Lücke wird nur mit einem geraden Stück überbrückt (Befehl „Vektoren
 * schließen“). Ohne: Endpunkte werden aufeinander gezogen (Abstand höchstens tol, beim Wählen von Außen/Innen/Tasche).
 */
import { pathOpNow, pts } from "./editor/pathOpsRust.ts";

export interface P { x: number; y: number }
export interface JoinItem<T> { ref: T; pts: P[] }
export interface JoinResult<T> {
  closed: { pts: P[]; from: T[] }[];
  /** offen geblieben: Formen der Kette und Abstand ihrer Enden */
  left: { from: T[]; gap: number }[];
}

/** Verbinden – rechnet nur Rust (src-tauri/src/pathops.rs, sofort als WebAssembly); Formen gehen als Stelle in der Liste hin */
export function joinChains<T>(input: JoinItem<T>[], tol: number, keepGaps = false): JoinResult<T> {
  const r = pathOpNow<{ closed: { pts: P[]; from: number[] }[]; left: { from: number[]; gap: number }[] }>(
    { op: "joinChains", items: input.map(i => pts(i.pts)), tol, keepGaps });
  const ref = (i: number) => input[i].ref;
  return { closed: r.closed.map(c => ({ pts: c.pts, from: c.from.map(ref) })), left: r.left.map(l => ({ from: l.from.map(ref), gap: l.gap })) };
}
