/**
 * FANG-GEOMETRIE: die Bausteine nahe der Maus sammeln – nur Rechnung (mit `npm test` prüfbar). Schnittpunkte, Lotfußpunkte,
 * Tangentenpunkte und Viertelpunkte rechnet Rust daraus (src-tauri/src/snapgeom.rs, als WebAssembly; snap.ts ruft es).
 *
 * Alles wird in „Bausteine“ zerlegt: gerade Stücke (Linien, Polylinien, Rechtecke, geglättete Kurven) und echte
 * Kreise/Bögen (Kreis, Bogen) – die rechnen exakt, nicht über ihre Näherung als Vieleck.
 */
import { arcGeometry, shapeBounds, shapeToPaths, type Pt } from "../shapeTransform.ts";

export interface Seg { k: "seg"; a: Pt; b: Pt; id: string; i: number }
/** a0/sweep nur bei Bögen (Bogenmaß, sweep < 0 = im Uhrzeigersinn) */
export interface Circ { k: "circ"; c: Pt; r: number; a0?: number; sweep?: number; id: string }
export type Prim = Seg | Circ;


/** Abstand Punkt–Strecke */
export function segDist(p: Pt, a: Pt, b: Pt): number {
  const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
  const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

/** Bausteine aller Formen, die der Maus (at) näher als radius kommen. maxPts: zu große Formen auslassen */
export function primsNear(shapes: any[], at: Pt, radius: number, exclude?: Set<string>, maxPts = 4000): Prim[] {
  const out: Prim[] = [];
  for (const s of shapes) {
    if (exclude && exclude.has(s.id)) continue;
    if (s.type === "image" || s.type === "text") continue;
    const b = shapeBounds(s);
    if (!b || at.x < b.minX - radius || at.x > b.maxX + radius || at.y < b.minY - radius || at.y > b.maxY + radius) continue;
    if (s.type === "circle") {
      const r = Math.abs(s.w);
      if (Math.abs(Math.hypot(at.x - s.x, at.y - s.y) - r) <= radius) out.push({ k: "circ", c: { x: s.x, y: s.y }, r, id: s.id });
      continue;
    }
    if (s.type === "arc") {
      const g = arcGeometry(s);
      if (g) {
        if (Math.abs(Math.hypot(at.x - g.cx, at.y - g.cy) - g.r) <= radius) out.push({ k: "circ", c: { x: g.cx, y: g.cy }, r: g.r, a0: g.start, sweep: g.sweep, id: s.id });
        continue;
      }
    }
    let i = 0;
    for (const p of shapeToPaths(s)) {
      const pts = p.pts, n = pts.length;
      if (n > maxPts) { i += n; continue; }
      const m = p.closed ? n : n - 1;
      for (let j = 0; j < m; j++, i++) {
        const a = pts[j], q = pts[(j + 1) % n];
        if (segDist(at, a, q) <= radius) out.push({ k: "seg", a, b: q, id: s.id, i });
      }
      i++;
    }
  }
  return out;
}

/** Baustein nur mit den Zahlen, die die Rechnung braucht (für den Vergleich mit Rust: Punkte der Formen können mehr tragen) */
export function primXY(p: Prim): Prim {
  if (p.k === "seg") return { k: "seg", a: { x: p.a.x, y: p.a.y }, b: { x: p.b.x, y: p.b.y }, id: p.id, i: p.i };
  return { ...p, c: { x: p.c.x, y: p.c.y } };
}

// Schnittpunkte, Lot, Tangente und Viertelpunkte rechnet Rust (snapgeom.rs, im Fenster als WebAssembly: snap.ts) –
// die Fassung in TypeScript ist gelöscht. Hier bleibt, was das Fenster zum Sammeln der Bausteine und für die Ecken braucht.
