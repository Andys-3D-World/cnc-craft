/**
 * ZEICHENFORMEN Stern, Langloch, Ring, Bogen mit Mittelpunkt: Rechnung (Tests in tests/drawShapes.test.ts).
 * Maus und Vorschau liegen in tools.ts und overlay.ts. Alle Maße in Welt-Pixeln, der Ring-Wandwert ebenso.
 */
import { inputsOnly } from "./inputsOnly.ts";
import { type Pt } from "../shapeTransform.ts";

/** Ring: Innenradius aus Außenradius und Wandstärke; null = Wand zu dick, kein Loch möglich */
export const ringInner = (outer: number, wall: number): number | null => inputsOnly({ op: "ring", outer, wall });

export interface CenterArc { start: Pt; end: Pt; mid: Pt; radius: number; sweep: number }

/**
 * Bogen um einen Mittelpunkt: Radius kommt vom Startpunkt, das Ende liegt in Richtung der Maus auf demselben Kreis.
 * ccw = gegen den Uhrzeigersinn vom Start zum Ende. null = Mittelpunkt und Start fallen zusammen oder der Bogen hat keine Länge.
 */
export const centerArc = (c: Pt, start: Pt, mouse: Pt, ccw: boolean, snapRad = 0): CenterArc | null =>
  inputsOnly({ op: "centerArc", c: { x: c.x, y: c.y }, start: { x: start.x, y: start.y }, mouse: { x: mouse.x, y: mouse.y }, ccw, snapRad });
