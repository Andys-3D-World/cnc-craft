/**
 * FORMEN KOMBINIEREN / ZERSCHNEIDEN / VERBINDEN / KACHELN – Zusammenfassung für den Rust-Zwilling (src-tauri/src/shapeops.rs)
 *
 * Was combine/splitByLines/weldAndScore/tileShapes (shapeOps.ts) erzeugt, ohne die zufälligen Kennungen der neuen Formen:
 * entfernte Formen, neue Konturen (Punkte, außen/innen, offen/geschlossen, gruppiert, Ritzlinie, übernommene Eigenschaften),
 * bei Kacheln je Kachel die unveränderten Kopien (Kennung der Vorlage, neu gruppiert?) und die zugeschnittenen Teile.
 * Benutzt vom Test (tests/shapeOpsRust.test.ts) und beim Übernehmen (commands.ts): in der App rechnet Rust (shape_ops_check)
 * und aus seiner Zusammenfassung werden die neuen Formen gebaut (opFromSummary); ohne Rust baut sie opSummary des TypeScript.
 */
import type { OpResult, Tile } from "./shapeOps.ts";
import { createPolyline, shapeToPaths } from "../shapeTransform.ts";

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

/** Zusammenfassung wie opSummary (oder Rusts Antwort darauf) */
export interface OpSum {
  remove: string[]; error?: string; scores?: number;
  add: { pts: [number, number][]; mode: string; closed: boolean; grouped: boolean; isScore: boolean; keep: Record<string, unknown> }[];
}

/** passt die Antwort zur Auswahl (jede entfernte Kennung ausgewählt, keine Zahl fehlt)? */
export function opSumUsable(s: OpSum, sel: any[]): boolean {
  if (!s || !Array.isArray(s.remove) || !Array.isArray(s.add)) return false;
  const ids = new Set(sel.map(x => x.id));
  return s.remove.every(id => ids.has(id)) && s.add.every(a => Array.isArray(a.pts) && a.pts.every(p => Number.isFinite(p[0]) && Number.isFinite(p[1])));
}

/**
 * Die neuen Formen aus der Zusammenfassung bauen – wie toShapes/weldAndScore (shapeOps.ts): eine Fläche mit Löchern ist eine
 * Gruppe (Außenkontur zuerst, dann ihre Löcher), Ritzlinien sind offen und ohne Gruppe. Gruppen-Kennungen sind neu.
 */
export function opFromSummary(s: OpSum, sel: any[]): OpResult {
  if (s.error) return { remove: [], add: [], error: s.error };
  const byId = new Map(sel.map(x => [x.id, x]));
  let gid: string | undefined;
  const add = s.add.map(a => {
    if (!a.grouped) gid = undefined;
    else if (!gid || a.mode === "outside") gid = "grp-" + Math.random().toString(36).slice(2, 10);
    const extra: Record<string, unknown> = { ...a.keep };
    if (a.isScore) extra.isScore = true;
    if (gid) extra.groupId = gid;
    return createPolyline(a.pts.map(([x, y]) => ({ x, y })), a.closed, a.mode, extra);
  });
  return { remove: s.remove.map(id => byId.get(id)), add, ...(s.scores !== undefined ? { scores: s.scores } : {}) };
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
