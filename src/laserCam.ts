/**
 * LASER-G-CODE (wie LightBurn, für GRBL im Laser-Modus $32=1) – der G-Code selbst entsteht nur in Rust (lasergcode.rs,
 * Auftrag aus laserJob.ts). Hier bleiben Helfer (Anfahrbahn, Füll-Linien für die Ansicht) und generateLaserGcode als
 * Aufruf von Rust. So entsteht das Programm:
 *
 * - Ebenen werden in der Reihenfolge der Ebenen-Liste gelasert (oben zuerst).
 * - "Füllen": waagerechte Scanlinien (gedreht um den Ebenen-Winkel) im Abstand "Linienabstand",
 *   abwechselnd hin und zurück. Alle geschlossenen Formen einer Ebene werden zusammen
 *   gefüllt (gerade/ungerade-Regel) -> Löcher in Buchstaben bleiben frei.
 * - "Linie": jede Kontur wird abgefahren, kleine/innere Konturen zuerst (Teile fallen
 *   sonst heraus, bevor ihre Löcher geschnitten sind). Mit "Reihenfolge optimieren" in der
 *   Reihenfolge mit den kürzesten Leerfahrten (Innenleben weiter zuerst, siehe cutOrder.ts).
 *   Wahlweise über Kreuz oder in Ringen (ringFill.ts). Konturen: Überlauf am Ende, Z je Durchgang (zPerPass.ts).
 * - Bilder (Bildgravur): Zeile für Zeile, abwechselnd hin und zurück, vor allen Konturen der Ebene
 *   (siehe raster/imageShape.ts). Gerastert = Laser an/aus, Graustufen = Leistung folgt der Helligkeit.
 * - Leistung: S = Leistung% × S-Max ($30). M4 = dynamische Leistung (empfohlen),
 *   M3 = konstante Leistung. Bei jeder Leerfahrt steht zusätzlich S0 (Sicherheit).
 */
import { Pt } from "./shapeTransform";
import { pointInPoly } from "./polyOffset";
import { cornerIndex, leadPoint } from "./plasmaCam";
import { rustNowBin } from "./wasm/rustNow";
import { laserBody, laserJob } from "./laserJob";
import { finishPlanRecord, startPlanRecord } from "./planRust";
import { t } from "./i18n/i18n";

const MAX_SCANLINES = 40000; // Schutz vor riesigen Dateien
export const AVOID_MARGIN = 3; // mm Abstand der Leerfahrt-Umwege zu ausgeschnittenen Teilen

/**
 * Laser-G-Code der Formen – gerechnet nur in Rust (lasergcode.rs): Auftrag aus laserJob.ts, sofort als WebAssembly
 * (in der App fragt cam.ts dieselbe Rechnung über die Brücke). Kann Rust nicht: Fehler mit dem Grund.
 */
export function generateLaserGcode(shapes: any[]): { gcode: string | null; warnings: string[] } {
  if (!shapes.length) return { gcode: null, warnings: [] };
  // die Planung je Form (laserJob.ts) für tests/cutPlanRust.test.ts festhalten (planRust.ts)
  startPlanRecord();
  let job: ReturnType<typeof laserJob>;
  try { job = laserJob(shapes); } finally { finishPlanRecord(); }
  if ("no" in job) throw new Error("laser G-code: " + job.no);
  const r = rustNowBin("laser_generate", laserBody(job));
  if (!r || typeof r.head?.gcode !== "string") throw new Error("laser G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.head.gcode, warnings: (r.head.warnings as { key: string; p: [string, string][] }[]).map(w => t(w.key, Object.fromEntries(w.p))) };
}

/**
 * Freischnitt (Lead-in) für eine geschlossene Kontur: Start an der schärfsten Ecke, Einstich
 * "len" mm daneben im Abfall. Liegt die Kontur in einer ungeraden Anzahl anderer Konturen, ist sie
 * ein Loch -> Einstich im Loch, sonst außerhalb des Teils.
 */
export function withLeadIn(pts: Pt[], all: Pt[][], len: number, fixedStart = false): { pts: Pt[]; lead: Pt | null } {
  if (!(len > 0) || pts.length < 3) return { pts, lead: null };
  let loop = pts;
  const a = loop[0], z = loop[loop.length - 1];
  if (Math.hypot(a.x - z.x, a.y - z.y) < 1e-6) loop = loop.slice(0, -1);
  if (loop.length < 3) return { pts, lead: null };
  let depth = 0;
  for (const o of all) if (o !== pts && pointInPoly(loop[0].x, loop[0].y, o)) depth++;
  const si = fixedStart ? 0 : cornerIndex(loop); // Startpunkt von Hand: nicht zur schärfsten Ecke wandern
  loop = loop.slice(si).concat(loop.slice(0, si));
  return { pts: loop, lead: leadPoint(loop, depth % 2 === 0, len) };
}

/**
 * Scanlinien-Füllung (gerade/ungerade-Regel) für mehrere geschlossene Konturen.
 * Rückgabe: Strecken [x0, y0, x1, y1] in Fahr-Reihenfolge (abwechselnd hin und zurück).
 */
export function hatch(polys: Pt[][], interval: number, angleDeg: number): { segs: number[][]; clipped: boolean } {
  const a = (angleDeg * Math.PI) / 180;
  const ca = Math.cos(a), sa = Math.sin(a);
  // ins gedrehte System (Scanlinien dort waagerecht)
  const rot = (p: Pt) => ({ x: p.x * ca + p.y * sa, y: -p.x * sa + p.y * ca });
  const back = (x: number, y: number) => [x * ca - y * sa, x * sa + y * ca];

  interface Edge { y0: number; y1: number; x0: number; dxdy: number }
  const edges: Edge[] = [];
  let minY = Infinity, maxY = -Infinity;
  for (const poly of polys) {
    const r = poly.map(rot);
    for (let i = 0; i < r.length; i++) {
      const p = r[i], q = r[(i + 1) % r.length];
      if (p.y === q.y) continue; // waagerecht: trägt nichts bei
      const lo = p.y < q.y ? p : q, hi = p.y < q.y ? q : p;
      edges.push({ y0: lo.y, y1: hi.y, x0: lo.x, dxdy: (hi.x - lo.x) / (hi.y - lo.y) });
      if (lo.y < minY) minY = lo.y;
      if (hi.y > maxY) maxY = hi.y;
    }
  }
  const segs: number[][] = [];
  if (!edges.length || !(interval > 0)) return { segs, clipped: false };
  edges.sort((e, f) => e.y0 - f.y0);

  let lines = Math.floor((maxY - minY) / interval);
  let step = interval;
  let clipped = false;
  if (lines > MAX_SCANLINES) { clipped = true; step = (maxY - minY) / MAX_SCANLINES; lines = MAX_SCANLINES; }

  let next = 0;
  let active: Edge[] = [];
  let row = 0;
  for (let y = minY + step / 2; y < maxY; y += step) {
    while (next < edges.length && edges[next].y0 <= y) active.push(edges[next++]);
    active = active.filter(e => e.y1 > y);
    const xs: number[] = [];
    for (const e of active) if (e.y0 <= y) xs.push(e.x0 + (y - e.y0) * e.dxdy);
    if (xs.length < 2) continue;
    xs.sort((p, q) => p - q);
    const rowSegs: number[][] = [];
    for (let i = 0; i + 1 < xs.length; i += 2) {
      if (xs[i + 1] - xs[i] < 1e-6) continue;
      rowSegs.push([xs[i], xs[i + 1]]);
    }
    if (!rowSegs.length) continue;
    // abwechselnd hin und zurück (spart Leerfahrten)
    const rev = row % 2 === 1;
    if (rev) rowSegs.reverse();
    for (const [x0, x1] of rowSegs) {
      const [ax, ay] = back(rev ? x1 : x0, y);
      const [bx, by] = back(rev ? x0 : x1, y);
      segs.push([ax, ay, bx, by]);
    }
    row++;
  }
  return { segs, clipped };
}
