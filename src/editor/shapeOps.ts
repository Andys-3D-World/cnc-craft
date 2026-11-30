/**
 * FORMEN BEARBEITEN: kombinieren (vereinen, abziehen, Schnittmenge), Ecken abrunden/abschrägen, zerschneiden
 *
 * Gerechnet wird nur in Rust (src-tauri/src/shapeops.rs, sofort als WebAssembly); hier bleiben die Helfer units/region/
 * toShapes, die auch andere brauchen. Ein Teil = eine Gruppe (oder eine einzelne Form);
 * seine geschlossenen Konturen bilden zusammen eine Fläche nach der Gerade/Ungerade-Regel – Löcher (z. B. aus
 * einem Import) bleiben so Löcher. Ergebnis: neue Polylinien, Außenkontur „außen“, Löcher „innen“, je Teil eine
 * Gruppe. Werkzeug, Laser-Ebene, Plasma-Schnitt und Tiefe kommen von der Ausgangsform.
 *
 *   vereinen     alle Teile zu einer Fläche
 *   abziehen     vom größten Teil werden alle anderen abgezogen
 *   Schnittmenge nur was in allen Teilen liegt
 *   zerschneiden offene Linien/Bögen in der Auswahl schneiden die geschlossenen Formen (Spalt 0,01 mm),
 *                die Schneidlinien werden danach entfernt
 *   Musterfüllung  die größte ausgewählte geschlossene Form wird mit Kopien der übrigen Auswahl (Motiv) gefüllt
 *   verbinden + anritzen  überlappende Teile (z. B. Schreibschrift) werden zu einer Schnittkontur vereint;
 *                sichtbare Übergänge (Kanten eines oberen Teils über einem unteren) bleiben als Ritzlinien
 */
import polygonClipping, { type MultiPolygon, type Polygon, type Ring } from "polygon-clipping";
import { rustNow } from "../wasm/rustNow.ts";
import { applyFillet, forRust, opFromSummary, patternFromPlan, tilesFromSummary, type FilletRow, type OpSum, type PatternPlanSum, type TileSum } from "./shapeOpsRust.ts";
import { createPolyline, shapeToPaths, type Pt } from "../shapeTransform.ts";

export type BoolOp = "union" | "subtract" | "intersect";

/** diese Eigenschaften übernimmt das Ergebnis von der Ausgangsform */
const KEEP = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

const ring = (pts: Pt[]): Ring => pts.map(p => [p.x, p.y] as [number, number]);
/** Auswahl in Teile aufteilen (Gruppe = ein Teil) */
export function units(shapes: any[]): any[][] {
  const map = new Map<string, any[]>();
  for (const s of shapes) {
    const k = s.groupId || s.id;
    if (!map.has(k)) map.set(k, []);
    map.get(k)!.push(s);
  }
  return [...map.values()];
}

/** Fläche eines Teils: alle geschlossenen Konturen nach Gerade/Ungerade (xor) */
export function region(members: any[]): MultiPolygon | null {
  const rings: Polygon[] = [];
  for (const s of members) for (const p of shapeToPaths(s)) if (p.closed && p.pts.length >= 3) rings.push([ring(p.pts)]);
  if (!rings.length) return null;
  return rings.length === 1 ? [rings[0]] : polygonClipping.xor(rings[0], ...rings.slice(1));
}

/** Ergebnis-Flächen → neue Polylinien (je Fläche eine Gruppe, wenn sie Löcher hat) */
export function toShapes(m: MultiPolygon, like: any): any[] {
  const extra: Record<string, any> = {};
  for (const k of KEEP) if (like?.[k] !== undefined) extra[k] = like[k];
  const out: any[] = [];
  for (const poly of m) {
    const gid = poly.length > 1 ? "grp-" + Math.random().toString(36).slice(2, 10) : undefined;
    poly.forEach((r, i) => {
      const closedTwice = r.length > 1 && r[0][0] === r[r.length - 1][0] && r[0][1] === r[r.length - 1][1];
      const pts = (closedTwice ? r.slice(0, -1) : r).map(([x, y]) => ({ x, y }));
      if (pts.length < 3) return;
      out.push(createPolyline(pts, true, i === 0 ? "outside" : "inside", gid ? { ...extra, groupId: gid } : { ...extra }));
    });
  }
  return out;
}

export interface OpResult { remove: any[]; add: any[]; error?: string; scores?: number }

// ---------------------------------------------------------------------
// Zerschneiden
// ---------------------------------------------------------------------

export interface PatternOptions { gapX: number; gapY: number; brick: boolean; clip: boolean } // Abstände in mm

/**
 * Die größte ausgewählte geschlossene Form (mit ihrer Gruppe) ist die Fläche, der Rest ist das Motiv.
 * Kopien im Raster (Motiv-Größe + Abstand, auf Wunsch jede zweite Reihe um eine halbe Breite versetzt), mittig.
 * clip = false: nur Kopien, die ganz drin liegen; clip = true: geschlossene Motiv-Teile am Rand abschneiden.
 */
/** Plan einer Musterfüllung: das Motiv, je ganze Kopie die Verschiebung, am Rand die zugeschnittenen Stücke (wie shapeops.rs, plan) */
export interface PatternPlan { error?: string; motif: any[]; steps: ({ dx: number; dy: number } | { pieces: any[] })[] }

// ---------------------------------------------------------------------
// Verbinden und Anritzen
// ---------------------------------------------------------------------

export interface Tile { col: number; row: number; x0: number; y0: number; x1: number; y1: number; shapes: any[] }

function opsNow<T>(job: Record<string, unknown>): T {
  const r = rustNow<T>("shape_ops_check", { job });
  if (r === null || (typeof r === "object" && !Array.isArray(r) && Object.keys(r as object).length === 1 && "err" in (r as object)))
    throw new Error(`shape_ops_check ${String(job.op)}: Rust (WebAssembly) is not available`);
  return r;
}

/** vereinen, abziehen, Schnittmenge */
export const combine = (op: BoolOp, sel: any[]): OpResult => opFromSummary(opsNow<OpSum>({ op, shapes: forRust(sel) }), sel);

/** offene Linien in der Auswahl zerschneiden die geschlossenen Formen */
export const splitByLines = (sel: any[]): OpResult => opFromSummary(opsNow<OpSum>({ op: "split", shapes: forRust(sel) }), sel);

/** überlappende Teile zu einer Schnittkontur vereinen, sichtbare Übergänge als Ritzlinien */
export const weldAndScore = (sel: any[], scoreExtra: Record<string, any>): OpResult =>
  opFromSummary(opsNow<OpSum>({ op: "weld", shapes: forRust(sel), scoreExtra }), sel);

/** Auswahl in Kacheln w × h teilen (Bilder teilt danach commands.ts) */
export const tileShapes = (sel: any[], w: number, h: number): { tiles: Tile[]; error?: string } =>
  tilesFromSummary(opsNow<TileSum>({ op: "tiles", shapes: forRust(sel), w, h }), sel);

/** die größte geschlossene Form mit Kopien der übrigen Auswahl füllen (Rust plant, das Fenster legt die Kopien) */
export const patternFill = (sel: any[], o: PatternOptions): OpResult =>
  patternFromPlan(opsNow<PatternPlanSum>({ op: "pattern", shapes: forRust(sel), o, plan: true }), sel);

/** Ecken einer Form abrunden/abschrägen (ändert die Form); Anzahl der Ecken */
export function roundCorners(s: any, r: number, chamfer: boolean): number {
  return applyFillet(opsNow<FilletRow[]>({ op: "fillet", shapes: forRust([s]), r, chamfer }), [s])[0] ?? 0;
}
