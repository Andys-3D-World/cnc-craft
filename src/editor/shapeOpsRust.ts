/**
 * FORMEN KOMBINIEREN / ZERSCHNEIDEN / VERBINDEN / KACHELN – Zusammenfassung für den Rust-Zwilling (src-tauri/src/shapeops.rs)
 *
 * Was combine/splitByLines/weldAndScore/tileShapes (shapeOps.ts) erzeugt, ohne die zufälligen Kennungen der neuen Formen:
 * entfernte Formen, neue Konturen (Punkte, außen/innen, offen/geschlossen, gruppiert, Ritzlinie, übernommene Eigenschaften),
 * bei Kacheln je Kachel die unveränderten Kopien (Kennung der Vorlage, neu gruppiert?) und die zugeschnittenen Teile.
 * Benutzt vom Test (tests/shapeOpsRust.test.ts) und beim Übernehmen (commands.ts), wo Rust dieselbe Auswahl nachrechnet.
 */
import type { OpResult, Tile } from "./shapeOps.ts";
import { shapeToPaths } from "../shapeTransform.ts";

const KEEP = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

function shapeSummary(s: any): unknown {
  return {
    pts: s.points.map((p: { x: number; y: number }) => [p.x, p.y]), mode: s.millingMode, closed: !!s.closed, grouped: !!s.groupId,
    isScore: !!s.isScore, keep: Object.fromEntries(KEEP.filter(k => s[k] !== undefined).map(k => [k, s[k]])),
  };
}

export function opSummary(r: OpResult): unknown {
  if (r.error) return { error: r.error, remove: [], add: [] };
  return { remove: r.remove.map(s => s.id), add: r.add.map(shapeSummary), ...(r.scores !== undefined ? { scores: r.scores } : {}) };
}

/** sel: die Auswahl, aus der tileShapes gerechnet hat (Kopien tragen deren Kennung) */
export function tileSummary(r: { tiles: Tile[]; error?: string }, sel: any[]): unknown {
  if (r.error) return { tiles: [], error: r.error };
  const orig = new Map(sel.map(s => [s.id, s]));
  return {
    tiles: r.tiles.map(t => ({
      col: t.col, row: t.row, x0: t.x0, y0: t.y0, x1: t.x1, y1: t.y1,
      shapes: t.shapes.map(s => orig.has(s.id) ? { copy: s.id, grouped: s.groupId !== orig.get(s.id).groupId } : shapeSummary(s)),
    })),
  };
}

/** Nach dem Abrunden: je Form Kennung, Zahl der geänderten Ecken, Punkte, Maße und was dabei gelöscht/umgestellt wird */
export function filletSummary(sel: any[], counts: number[]): unknown {
  return sel.map((s, i) => ({ id: s.id ?? null, n: counts[i], type: s.type ?? null, closed: !!s.closed,
    pts: Array.isArray(s.points) ? s.points.map((p: { x: number; y: number }) => [p.x, p.y]) : null,
    box: [s.x ?? null, s.y ?? null, s.w ?? null, s.h ?? null], bez: s.bez !== undefined, tabPts: s.tabPts !== undefined, tabMode: s.tabMode ?? null }));
}

/** Musterfüllung: je neue Form Art, Pfade, Fräsart, gruppiert, übernommene Eigenschaften (Kennungen sind zufällig) */
export function patternSummary(r: OpResult): unknown {
  if (r.error) return { error: r.error, add: [] };
  return { add: r.add.map(s => ({ type: s.type, paths: shapeToPaths(s).map(p => ({ pts: p.pts.map(q => [q.x, q.y]), closed: p.closed })),
    mode: s.millingMode ?? null, grouped: !!s.groupId, keep: Object.fromEntries(KEEP.filter(k => s[k] !== undefined).map(k => [k, s[k]])) })) };
}
