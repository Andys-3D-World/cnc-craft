/**
 * FORMEN KOMBINIEREN / ZERSCHNEIDEN / VERBINDEN / KACHELN – Zusammenfassung für den Rust-Zwilling (src-tauri/src/shapeops.rs)
 *
 * Was combine/splitByLines/weldAndScore/tileShapes (shapeOps.ts) erzeugt, ohne die zufälligen Kennungen der neuen Formen:
 * entfernte Formen, neue Konturen (Punkte, außen/innen, offen/geschlossen, gruppiert, Ritzlinie, übernommene Eigenschaften),
 * bei Kacheln je Kachel die unveränderten Kopien (Kennung der Vorlage, neu gruppiert?) und die zugeschnittenen Teile.
 * Benutzt vom Test (tests/shapeOpsRust.test.ts) und beim Übernehmen (commands.ts): in der App rechnet Rust (shape_ops_check)
 * und aus seiner Zusammenfassung werden die neuen Formen gebaut (opFromSummary); ohne Rust baut sie opSummary des TypeScript.
 */
import type { OpResult, PatternPlan, Tile } from "./shapeOps.ts";
import { cloneShape, convertToPolyline, createPolyline, newId, shapeToPaths, translateShape, updatePolylineBounds } from "../shapeTransform.ts";

const KEEP = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

/** Auswahl für Rust: Bilder nur mit Kennung, Gruppe und Maßen (die Bilddaten braucht Rust nicht) */
export function forRust(sel: any[]): any[] {
  return sel.map((s: any) => s.type === "image" ? { id: s.id, type: s.type, groupId: s.groupId, x: s.x, y: s.y, w: s.w, h: s.h } : structuredClone(s));
}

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
/** eine neue Kontur in der Zusammenfassung (shapeSummary) */
export interface AddSum { pts: [number, number][]; mode: string; closed: boolean; grouped: boolean; isScore: boolean; keep: Record<string, unknown> }
export interface OpSum { remove: string[]; error?: string; scores?: number; add: AddSum[] }

const finitePts = (a: AddSum) => Array.isArray(a.pts) && a.pts.every(p => Number.isFinite(p[0]) && Number.isFinite(p[1]));

/**
 * Neue Formen aus Einträgen bauen – wie toShapes/weldAndScore/tileShapes (shapeOps.ts): eine Fläche mit Löchern ist eine
 * Gruppe (Außenkontur zuerst, dann ihre Löcher), Ritzlinien und offene Stücke sind ohne Gruppe. Gruppen-Kennungen sind neu.
 */
function buildAdds(list: AddSum[]): any[] {
  let gid: string | undefined;
  return list.map(a => {
    if (!a.grouped) gid = undefined;
    else if (!gid || a.mode === "outside") gid = "grp-" + Math.random().toString(36).slice(2, 10);
    const extra: Record<string, unknown> = { ...a.keep };
    if (a.isScore) extra.isScore = true;
    if (gid) extra.groupId = gid;
    return createPolyline(a.pts.map(([x, y]) => ({ x, y })), a.closed, a.mode, extra);
  });
}

/** passt die Antwort zur Auswahl (jede entfernte Kennung ausgewählt, keine Zahl fehlt)? */
export function opSumUsable(s: OpSum, sel: any[]): boolean {
  if (!s || !Array.isArray(s.remove) || !Array.isArray(s.add)) return false;
  const ids = new Set(sel.map(x => x.id));
  return s.remove.every(id => ids.has(id)) && s.add.every(finitePts);
}

/** Die neuen Formen aus der Zusammenfassung (von Rust oder opSummary) bauen */
export function opFromSummary(s: OpSum, sel: any[]): OpResult {
  if (s.error) return { remove: [], add: [], error: s.error };
  const byId = new Map(sel.map(x => [x.id, x]));
  return { remove: s.remove.map(id => byId.get(id)), add: buildAdds(s.add), ...(s.scores !== undefined ? { scores: s.scores } : {}) };
}

type TileEntry = { copy: string; grouped: boolean } | AddSum;
export interface TileSum { error?: string; tiles: { col: number; row: number; x0: number; y0: number; x1: number; y1: number; shapes: TileEntry[] }[] }

export function tileSumUsable(s: TileSum, sel: any[]): boolean {
  if (!s || !Array.isArray(s.tiles)) return false;
  const ids = new Set(sel.map(x => x.id));
  return s.tiles.every(tl => [tl.x0, tl.y0, tl.x1, tl.y1].every(Number.isFinite) && Array.isArray(tl.shapes) &&
    tl.shapes.every(e => "copy" in e ? ids.has(e.copy) : finitePts(e)));
}

/**
 * Kacheln aus der Zusammenfassung bauen – wie tileShapes: ganze Teile als Kopie (gleiche Kennung; ein Teil aus mehreren Formen
 * bekommt eine neue gemeinsame Gruppe), zugeschnittene Flächen und Linien als neue Polylinien.
 */
export function tilesFromSummary(s: TileSum, sel: any[]): { tiles: Tile[]; error?: string } {
  if (s.error) return { tiles: [], error: s.error };
  const byId = new Map(sel.map(x => [x.id, x]));
  return {
    tiles: s.tiles.map(tl => {
      const shapes: any[] = [];
      const gids = new Map<string, string>();
      let run: AddSum[] = [];
      const flush = () => { shapes.push(...buildAdds(run)); run = []; };
      for (const e of tl.shapes) {
        if (!("copy" in e)) { run.push(e); continue; }
        flush();
        const o = byId.get(e.copy);
        const c = cloneShape(o);
        if (e.grouped) {
          const key = o.groupId || o.id;
          if (!gids.has(key)) gids.set(key, newId());
          c.groupId = gids.get(key);
        }
        delete c.gen;
        shapes.push(c);
      }
      flush();
      return { col: tl.col, row: tl.row, x0: tl.x0, y0: tl.y0, x1: tl.x1, y1: tl.y1, shapes };
    }),
  };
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

/** Rusts Plan der Musterfüllung (shapeops.rs mit plan): Motiv-Kennungen, je ganze Kopie die Verschiebung, Randstücke als Konturen */
export interface PatternPlanSum { error?: string; motif: string[]; add: ({ copy: { dx: number; dy: number } } | AddSum)[] }

/** der Plan in der Form, die Rust schickt (für den Test: aus patternPlan des Fensters) */
export function patternPlanSummary(p: PatternPlan): PatternPlanSum {
  if (p.error) return { error: p.error, motif: [], add: [] };
  return { motif: p.motif.map(m => m.id), add: p.steps.flatMap((st): PatternPlanSum["add"] => "pieces" in st ? st.pieces.map(s => shapeSummary(s) as AddSum) : [{ copy: { dx: st.dx, dy: st.dy } }]) };
}

export function patternPlanUsable(s: PatternPlanSum, sel: any[]): boolean {
  if (!s || s.error) return !!s;
  const ids = new Set(sel.map(x => x.id));
  return Array.isArray(s.motif) && s.motif.length > 0 && s.motif.every(id => ids.has(id)) && Array.isArray(s.add) &&
    s.add.every(e => "copy" in e ? Number.isFinite(e.copy.dx) && Number.isFinite(e.copy.dy) : finitePts(e));
}

/** Musterfüllung aus dem Plan bauen – wie patternFill: ganze Kopien mit neuen Kennungen, je Kopie eine neue Gruppe */
export function patternFromPlan(s: PatternPlanSum, sel: any[]): OpResult {
  if (s.error) return { remove: [], add: [], error: s.error };
  const byId = new Map(sel.map(x => [x.id, x]));
  const motif = s.motif.map(id => byId.get(id));
  const add: any[] = [];
  let run: AddSum[] = [];
  const flush = () => { add.push(...buildAdds(run)); run = []; };
  for (const e of s.add) {
    if (!("copy" in e)) { run.push(e); continue; }
    flush();
    const gid = "pat-" + newId();
    for (const m of motif) { const k = cloneShape(m); k.id = newId(); k.groupId = gid; delete k.gen; translateShape(k, e.copy.dx, e.copy.dy); add.push(k); }
  }
  flush();
  if (!add.length) return { remove: [], add: [], error: "pat.none" };
  return { remove: [], add };
}

/** Nach dem Abrunden: je Form Kennung, Zahl der geänderten Ecken, Punkte, Maße und was dabei gelöscht/umgestellt wird */
export function filletSummary(sel: any[], counts: number[]): unknown {
  return sel.map((s, i) => ({ id: s.id ?? null, n: counts[i], type: s.type ?? null, closed: !!s.closed,
    pts: Array.isArray(s.points) ? s.points.map((p: { x: number; y: number }) => [p.x, p.y]) : null,
    box: [s.x ?? null, s.y ?? null, s.w ?? null, s.h ?? null], bez: s.bez !== undefined, tabPts: s.tabPts !== undefined, tabMode: s.tabMode ?? null }));
}

export interface FilletRow {
  id: string | null; n: number; type: string | null; closed: boolean; pts: [number, number][] | null;
  box: (number | null)[]; bez: boolean; tabPts: boolean; tabMode: string | null;
}

/** passt Rusts Antwort zur Auswahl (gleiche Formen in gleicher Reihenfolge, geänderte mit Punkten)? */
export function filletUsable(rows: FilletRow[], sel: any[]): boolean {
  return Array.isArray(rows) && rows.length === sel.length && rows.every((r, i) => r.id === (sel[i].id ?? null) &&
    (!(r.n > 0 || r.type !== (sel[i].type ?? null)) || (Array.isArray(r.pts) && r.pts.every(p => Number.isFinite(p[0]) && Number.isFinite(p[1])))));
}

/**
 * Das Abrunden aus der Zusammenfassung übernehmen – wie roundCorners (shapeOps.ts): ein Rechteck wird zur Polylinie,
 * geänderte Formen bekommen die neuen Punkte, Kurven-Knoten und selbst gesetzte Stege fallen weg. Gibt je Form die Zahl der Ecken.
 */
export function applyFillet(rows: FilletRow[], sel: any[]): number[] {
  return rows.map((r, i) => {
    const s = sel[i];
    if (s.type === "rect" && r.type === "polyline") convertToPolyline(s);
    if (!(r.n > 0) || !r.pts) return 0;
    s.points = r.pts.map(([x, y]) => ({ x, y }));
    delete s.bez;
    delete s.tabPts;
    if (s.tabMode === "manual") s.tabMode = "auto";
    updatePolylineBounds(s);
    return r.n;
  });
}

/** Musterfüllung: je neue Form Art, Pfade, Fräsart, gruppiert, übernommene Eigenschaften (Kennungen sind zufällig) */
export function patternSummary(r: OpResult): unknown {
  if (r.error) return { error: r.error, add: [] };
  return { add: r.add.map(s => ({ type: s.type, paths: shapeToPaths(s).map(p => ({ pts: p.pts.map(q => [q.x, q.y]), closed: p.closed })),
    mode: s.millingMode ?? null, grouped: !!s.groupId, keep: Object.fromEntries(KEEP.filter(k => s[k] !== undefined).map(k => [k, s[k]])) })) };
}
