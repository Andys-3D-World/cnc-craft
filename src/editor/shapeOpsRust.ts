/**
 * FORMEN KOMBINIEREN / ZERSCHNEIDEN – Zusammenfassung für den Rust-Zwilling (src-tauri/src/shapeops.rs)
 *
 * Was combine/splitByLines (shapeOps.ts) erzeugt, ohne die zufälligen Kennungen der neuen Formen: entfernte Formen,
 * neue Konturen (Punkte, außen/innen, gruppiert, übernommene Eigenschaften). Benutzt vom Test (tests/shapeOpsRust.test.ts) und beim
 * Übernehmen (commands.ts), wo Rust dieselbe Auswahl nachrechnet.
 */
import type { OpResult } from "./shapeOps.ts";

const KEEP = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

export function opSummary(r: OpResult): unknown {
  if (r.error) return { error: r.error, remove: [], add: [] };
  return {
    remove: r.remove.map(s => s.id),
    add: r.add.map(s => ({ pts: s.points.map((p: { x: number; y: number }) => [p.x, p.y]), mode: s.millingMode, grouped: !!s.groupId,
      keep: Object.fromEntries(KEEP.filter(k => s[k] !== undefined).map(k => [k, s[k]])) })),
  };
}
