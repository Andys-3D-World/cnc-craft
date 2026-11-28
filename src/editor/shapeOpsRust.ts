/**
 * FORMEN KOMBINIEREN / ZERSCHNEIDEN / VERBINDEN / KACHELN – Zusammenfassung für den Rust-Zwilling (src-tauri/src/shapeops.rs)
 *
 * Was combine/splitByLines/weldAndScore/tileShapes (shapeOps.ts) erzeugt, ohne die zufälligen Kennungen der neuen Formen:
 * entfernte Formen, neue Konturen (Punkte, außen/innen, offen/geschlossen, gruppiert, Ritzlinie, übernommene Eigenschaften),
 * bei Kacheln je Kachel die unveränderten Kopien (Kennung der Vorlage, neu gruppiert?) und die zugeschnittenen Teile.
 * Benutzt vom Test (tests/shapeOpsRust.test.ts) und beim Übernehmen (commands.ts), wo Rust dieselbe Auswahl nachrechnet.
 */
import type { OpResult, Tile } from "./shapeOps.ts";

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
