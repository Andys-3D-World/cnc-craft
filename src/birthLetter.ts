/**
 * GEBURTSBUCHSTABE: großer Holz-Buchstabe mit Name, Geburtsdatum und Geburtsdaten (Uhrzeit, Größe, Gewicht …),
 * dazu eigene Bilder und kleine Motive (Fenster: editor/birthLetterGen.ts)
 *
 * Aufteilung im Buchstaben (alles automatisch, danach auf der Zeichenfläche frei verschiebbar):
 *   1. Name: im breitesten waagerechten Streifen, so groß wie möglich (höchstens Namenshöhe), bevorzugt mittig
 *   2. Datum direkt darunter, darunter ein Trenner (Linie – Herz – Linie)
 *   3. eigene Bilder: so groß wie möglich in den freien Flächen
 *   4. Geburtsdaten (Symbol über Text): jeweils dorthin, wo am meisten Abstand zu allem anderen ist
 *   5. kleine Motive (Herzen, Sterne, Blätter …) füllen den restlichen Platz
 * Grundlage ist ein Raster der Buchstabenfläche (Zelle ≈ Höhe/160) mit Summentabelle – damit ist „passt das
 * Rechteck ganz hinein?“ ein schneller Nachschlag. Die Aufteilung rechnet nur Rust (birthletter.rs).
 *
 * Symbole und Motive sind für CNC Craft gezeichnet (einfache Linien, gut zu gravieren).
 * Nur Geometrie (Tests: `npm test`). Alles in mm, Y nach oben.
 */
import type { MultiPolygon } from "polygon-clipping";

export type XY = [number, number];
export interface Box { x: number; y: number; w: number; h: number }
export interface Line { pts: XY[]; closed: boolean }

export type IconKind = "clock" | "ruler" | "scale" | "feet";
export const ICON_KINDS: IconKind[] = ["clock", "ruler", "scale", "feet"];
export type MotifKind = "heart" | "star" | "leaf" | "flower" | "butterfly";
export const MOTIF_KINDS: MotifKind[] = ["heart", "star", "leaf", "flower", "butterfly"];

// ---------------------------------------------------------------------------------------------------
// Aufteilung
// ---------------------------------------------------------------------------------------------------

export interface LayoutInput {
  letter: MultiPolygon;          // Buchstabe in mm (fertige Größe)
  height: number;                // Höhe des Buchstabens (mm)
  margin: number;                // Abstand zum Rand (mm)
  nameRatio: number;             // Name: Breite/Höhe (0 = kein Name)
  nameSize: number;              // höchste Namenshöhe in % der Buchstabenhöhe
  dateRatio: number;             // Datum: Breite/Höhe (0 = kein Datum)
  dateSize: number;              // Datumshöhe in % der Buchstabenhöhe
  infos: { w: number; h: number }[]; // Geburtsdaten-Kästchen (Symbol + Text), fertige Größe in mm
  images: number[];              // eigene Bilder: Seitenverhältnis Höhe/Breite
  imageMax: number;              // größte Bildseite in % der Buchstabenhöhe
  motifs: number;                // so viele kleine Motive wie möglich, höchstens
  motifSize: number;             // Größe der Motive (mm)
}

export interface Layout {
  name: Box | null; date: Box | null; divider: Box | null;
  infos: (Box | null)[]; images: (Box | null)[]; motifs: Box[];
  warnings: string[];
}

const arc = (cx: number, cy: number, rx: number, ry: number, a0: number, a1: number, n = 24): XY[] =>
  Array.from({ length: n + 1 }, (_, i) => { const a = a0 + (a1 - a0) * i / n; return [cx + rx * Math.cos(a), cy + ry * Math.sin(a)] as XY; });
const ring = (cx: number, cy: number, rx: number, ry: number, n = 32): Line => ({ pts: arc(cx, cy, rx, ry, 0, 2 * Math.PI, n), closed: true });
const rot = (pts: XY[], cx: number, cy: number, a: number): XY[] =>
  pts.map(([x, y]) => [cx + (x - cx) * Math.cos(a) - (y - cy) * Math.sin(a), cy + (x - cx) * Math.sin(a) + (y - cy) * Math.cos(a)]);

function heart(): Line[] {
  const pts: XY[] = [];
  for (let i = 0; i < 48; i++) {
    const t = 2 * Math.PI * i / 48;
    pts.push([0.5 + 0.48 * Math.sin(t) ** 3, 0.47 + 0.4 * (13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t)) / 16]);
  }
  pts.push(pts[0]);
  return [{ pts, closed: true }];
}

function star(): Line[] {
  const pts: XY[] = [];
  for (let i = 0; i < 10; i++) { const a = Math.PI / 2 + i * Math.PI / 5, r = i % 2 ? 0.2 : 0.5; pts.push([0.5 + r * Math.cos(a), 0.47 + r * Math.sin(a)]); }
  pts.push(pts[0]);
  return [{ pts, closed: true }];
}

function leaf(): Line[] {
  // Blatt schräg: zwei Bögen, Mittelrippe, drei Adern je Seite
  const a = arc(0.85, 0.5, 0.5, 0.5, Math.PI * 0.75, Math.PI * 1.25, 16), b = arc(0.15, 0.5, 0.5, 0.5, -Math.PI * 0.25, Math.PI * 0.25, 16);
  const body: XY[] = [...a, ...b.slice(1), a[0]];
  const r = (p: XY[]) => rot(p, 0.5, 0.5, -Math.PI / 4);
  const lines: Line[] = [{ pts: r(body), closed: true }, { pts: r([[0.5, 0.15], [0.5, 0.92]]), closed: false }];
  for (const y of [0.35, 0.5, 0.65]) { lines.push({ pts: r([[0.5, y], [0.38, y + 0.1]]), closed: false }, { pts: r([[0.5, y], [0.62, y + 0.1]]), closed: false }); }
  return lines;
}

function flower(): Line[] {
  const lines: Line[] = [ring(0.5, 0.5, 0.11, 0.11, 20)];
  for (let k = 0; k < 5; k++) {
    const a = Math.PI / 2 + k * 2 * Math.PI / 5;
    lines.push({ pts: rot(arc(0.5, 0.75, 0.13, 0.2, 0, 2 * Math.PI, 24), 0.5, 0.5, a - Math.PI / 2), closed: true });
  }
  return lines;
}

function butterfly(): Line[] {
  const w = (cx: number, cy: number, rx: number, ry: number, a: number): Line => ({ pts: rot(arc(cx, cy, rx, ry, 0, 2 * Math.PI, 28), cx, cy, a), closed: true });
  return [w(0.3, 0.62, 0.2, 0.15, 0.5), w(0.7, 0.62, 0.2, 0.15, -0.5), w(0.34, 0.33, 0.13, 0.1, -0.5), w(0.66, 0.33, 0.13, 0.1, 0.5),
    { pts: [[0.5, 0.2], [0.5, 0.75]], closed: false }, { pts: [[0.5, 0.75], [0.42, 0.92]], closed: false }, { pts: [[0.5, 0.75], [0.58, 0.92]], closed: false }];
}

function clock(): Line[] {
  return [ring(0.5, 0.45, 0.33, 0.33, 40), { pts: [[0.5, 0.45], [0.5, 0.65]], closed: false }, { pts: [[0.5, 0.45], [0.64, 0.38]], closed: false },
    { pts: arc(0.24, 0.8, 0.13, 0.1, 0, Math.PI, 12).concat([[0.11, 0.8]]), closed: true },
    { pts: arc(0.76, 0.8, 0.13, 0.1, 0, Math.PI, 12).concat([[0.63, 0.8]]), closed: true },
    { pts: [[0.3, 0.17], [0.2, 0.04]], closed: false }, { pts: [[0.7, 0.17], [0.8, 0.04]], closed: false }];
}

function ruler(): Line[] {
  const r = (p: XY[]) => rot(p, 0.5, 0.5, Math.PI / 9);
  const lines: Line[] = [{ pts: r([[0.02, 0.36], [0.98, 0.36], [0.98, 0.64], [0.02, 0.64], [0.02, 0.36]]), closed: true }];
  for (let i = 1; i < 10; i++) { const x = 0.02 + i * 0.096; lines.push({ pts: r([[x, 0.64], [x, i % 5 === 0 ? 0.46 : 0.54]]), closed: false }); }
  return lines;
}

function scale(): Line[] {
  // Gewicht (wie ein Kilo-Gewicht): Trapez mit Griff, kleines Herz in der Mitte
  const body: Line = { pts: [[0.1, 0.06], [0.9, 0.06], [0.74, 0.62], [0.26, 0.62], [0.1, 0.06]], closed: true };
  const handle: Line = { pts: arc(0.5, 0.75, 0.15, 0.15, -0.3, Math.PI + 0.3, 20), closed: false };
  const h = heart()[0].pts.map(([x, y]) => [0.38 + x * 0.24, 0.22 + y * 0.24] as XY);
  return [body, handle, { pts: h, closed: true }];
}

function feet(): Line[] {
  const foot = (dx: number, flip: number): Line[] => {
    const out: Line[] = [{ pts: rot(arc(dx, 0.32, 0.13, 0.27, 0, 2 * Math.PI, 28), dx, 0.32, flip * 0.12), closed: true }];
    const toes: [number, number, number][] = [[-0.09, 0.66, 0.045], [-0.03, 0.71, 0.04], [0.03, 0.72, 0.037], [0.08, 0.7, 0.033], [0.12, 0.65, 0.03]];
    for (const [tx, ty, r] of toes) out.push(ring(dx + flip * tx, ty, r, r, 14));
    return out;
  };
  return [...foot(0.28, -1), ...foot(0.72, 1)];
}

export function iconLines(kind: IconKind | MotifKind): Line[] {
  switch (kind) {
    case "clock": return clock();
    case "ruler": return ruler();
    case "scale": return scale();
    case "feet": return feet();
    case "heart": return heart();
    case "star": return star();
    case "leaf": return leaf();
    case "flower": return flower();
    default: return butterfly();
  }
}

/** Trenner unter dem Datum: Linie – Herz – Linie, im Feld w × h */
export function dividerLines(w: number, h: number): Line[] {
  const hs = h, hx = w / 2 - hs / 2;
  const hrt = heart()[0].pts.map(([x, y]) => [hx + x * hs, y * hs] as XY);
  return [{ pts: [[0, h / 2], [hx - h * 0.4, h / 2]], closed: false }, { pts: hrt, closed: true }, { pts: [[hx + hs + h * 0.4, h / 2], [w, h / 2]], closed: false }];
}

/** Linien ins Rechteck b setzen (Feld 0 … 1 → b) */
export function fitLines(lines: Line[], b: Box): Line[] {
  const s = Math.min(b.w, b.h), ox = b.x + (b.w - s) / 2, oy = b.y + (b.h - s) / 2;
  return lines.map(l => ({ closed: l.closed, pts: l.pts.map(([x, y]) => [ox + x * s, oy + y * s] as XY) }));
}
