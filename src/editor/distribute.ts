/**
 * GLEICHMÄSSIG VERTEILEN: gleiche Lücken zwischen den Teilen – gerechnet nur in Rust (src-tauri/src/editmath.rs).
 * Das erste und das letzte Teil bleiben stehen, alle dazwischen rücken so, dass jede Lücke gleich groß wird.
 */
import { editMathOnly } from "./editMathRust.ts";

export interface Extent { min: number; max: number }

/** Verschiebung je Teil (in der Reihenfolge der Eingabe) und die Lücke; null = weniger als 3 Teile. Rechnet nur Rust */
export const distributeDeltas = (items: Extent[]): { deltas: number[]; gap: number } | null =>
  editMathOnly({ op: "distribute", items: items.map(e => ({ min: e.min, max: e.max })) });
