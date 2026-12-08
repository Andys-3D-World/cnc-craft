/**
 * WERKZEUG-MARKEN AUF DER ZEICHENFLÄCHE (wie in Estlcam): „T1“, „T2“ … an jedem Teil, sobald mehr als ein Werkzeug
 * benutzt wird. Gezeichnet wird von Rust (src-ui, view2dRust.ts) – Fräserbreite, „Werkzeug zu groß“ und Haltestege
 * rechnet und malt Rust ebenfalls. Ein-/ausschalten: Knopf in der Werkzeugleiste (options.showTools).
 */
import { toolForShape, toolNumber, toolColor, MillingTool } from "./toolLibrary";
import { shapeBounds } from "./shapeTransform";

/**
 * Werkzeug-Marken (T1, T2 …) je Gruppe und Werkzeug: Text, Farbe, linke und obere Kante (Welt-Pixel). Leer bei nur einem
 * Werkzeug. Gezeichnet von Rust (view2dRust.ts)
 */
export function toolBadges(shapes: any[]): { t: string; c: string; x: number; y: number }[] {
  const used = new Set<string>();
  for (const s of shapes) { const tl = toolForShape(s); if (tl) used.add(tl.id); }
  if (used.size < 2) return [];

  // Gruppen bilden: groupId + Werkzeug
  const groups = new Map<string, { tool: MillingTool; minX: number; maxY: number }>();
  for (const s of shapes) {
    const tool = toolForShape(s);
    if (!tool) continue;
    const b = boundsOf(s);
    if (!b) continue;
    const key = (s.groupId ? "g:" + s.groupId : "s:" + s.id) + "|" + tool.id;
    const g = groups.get(key);
    if (g) { g.minX = Math.min(g.minX, b.minX); g.maxY = Math.max(g.maxY, b.maxY); }
    else groups.set(key, { tool, minX: b.minX, maxY: b.maxY });
  }
  return [...groups.values()].map(g => ({ t: "T" + toolNumber(g.tool), c: toolColor(g.tool), x: g.minX, y: g.maxY }));
}

function boundsOf(s: any): { minX: number; maxY: number } | null {
  if (s.type === "polyline" && s.points?.length) {
    let minX = Infinity, maxY = -Infinity;
    for (const p of s.points) { if (p.x < minX) minX = p.x; if (p.y > maxY) maxY = p.y; }
    return { minX, maxY };
  }
  const b = shapeBounds(s);
  return b && Number.isFinite(b.minX) && Number.isFinite(b.maxY) ? b : null;
}
