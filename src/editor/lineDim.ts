/**
 * LINIE BEMASSEN: Klick auf eine Linie setzt ihr Längenmaß, die Zahl ändert die Länge – gerechnet nur in Rust (editmath.rs).
 *
 * Ein „Stück“ ist eine gerade Strecke; Zwischenpunkte auf derselben Geraden gehören dazu. Das Ende näher am Klick wandert,
 * das andere bleibt fest. Offene Linienzüge: alles hinter dem wandernden Ende rückt starr mit, die Winkel bleiben.
 * Geschlossene Formen: Alle Punkte auf Höhe des wandernden Endes oder dahinter rücken mit (Strecken), so bleibt aus einem
 * Rechteck ein Rechteck. Punkte dazwischen bleiben liegen.
 */
import { editMathOnly } from "./editMathRust.ts";

export interface P { x: number; y: number }

/** von i nach j in Zeichenrichtung; moves = Index des wandernden Endes */
export interface Segment { i: number; j: number; moves: number; length: number }

const pts2 = (pts: P[]) => pts.map(q => ({ x: q.x, y: q.y }));

/** Gerades Stück der Kontur am nächsten zum Punkt; null bei weniger als 2 Punkten oder Länge 0 (rechnet Rust) */
export const pickSegment = (pts: P[], closed: boolean, at: P): Segment | null =>
  editMathOnly<{ seg: Segment | null }>({ op: "lineDimPick", pts: pts2(pts), closed, at: { x: at.x, y: at.y } }).seg;

/** Punkte nach dem Ändern der Länge des Stücks (rechnet Rust) */
export const setSegmentLength = (pts: P[], closed: boolean, seg: { i: number; j: number; moves: number }, length: number): P[] =>
  editMathOnly({ op: "lineDimSet", pts: pts2(pts), closed, i: seg.i, j: seg.j, moves: seg.moves, length });

/** Auf welcher Seite die Maßlinie steht (+1 / −1, rechnet Rust) */
export const dimSide = (pts: P[], closed: boolean): number =>
  editMathOnly<{ side: number }>({ op: "lineDimPick", pts: pts2(pts), closed, at: pts[0] ? { x: pts[0].x, y: pts[0].y } : { x: 0, y: 0 } }).side;
