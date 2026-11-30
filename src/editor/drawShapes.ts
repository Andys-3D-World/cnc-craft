/**
 * ZEICHENFORMEN Stern, Langloch, Ring, Bogen mit Mittelpunkt: Rechnung (Tests in tests/drawShapes.test.ts).
 * Maus und Vorschau liegen in tools.ts und overlay.ts. Alle Maße in Welt-Pixeln, der Ring-Wandwert ebenso.
 */
import { inputsOnly } from "./inputsOnly.ts";
import { type Pt } from "../shapeTransform.ts";

/** Stern: n Zacken, erste Spitze in Richtung startAngle; inner = Innenradius als Anteil von r (0..1) */
export const starPoints = (cx: number, cy: number, r: number, n: number, inner: number, startAngle: number): Pt[] =>
  inputsOnly({ op: "star", cx, cy, r, n, inner, a: startAngle });

/** Langloch im gezogenen Rahmen: lange Seiten gerade, kurze Seiten als Halbkreis */
export const slotPoints = (x0: number, y0: number, x1: number, y1: number): Pt[] => inputsOnly({ op: "slot", x0, y0, x1, y1 });

/** Ring: Innenradius aus Außenradius und Wandstärke; null = Wand zu dick, kein Loch möglich */
export const ringInner = (outer: number, wall: number): number | null => inputsOnly({ op: "ring", outer, wall });

export interface CenterArc { start: Pt; end: Pt; mid: Pt; radius: number; sweep: number }

/**
 * Bogen um einen Mittelpunkt: Radius kommt vom Startpunkt, das Ende liegt in Richtung der Maus auf demselben Kreis.
 * ccw = gegen den Uhrzeigersinn vom Start zum Ende. null = Mittelpunkt und Start fallen zusammen oder der Bogen hat keine Länge.
 */
export const centerArc = (c: Pt, start: Pt, mouse: Pt, ccw: boolean, snapRad = 0): CenterArc | null =>
  inputsOnly({ op: "centerArc", c: { x: c.x, y: c.y }, start: { x: start.x, y: start.y }, mouse: { x: mouse.x, y: mouse.y }, ccw, snapRad });
