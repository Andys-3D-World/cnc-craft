/**
 * INLAY (Fräse, V-Stichel): aus der Auswahl Tasche + Stecker machen
 *
 *  - Original  → V-Carve-Tasche mit flachem Boden in Tiefe P
 *  - Kopie     → gespiegelt rechts daneben, „Stecker“: außen herum V-gecarvt, Start-Tiefe S = P − Leimspalt,
 *                Wände bis S + P. Umgedreht in die Tasche leimen, Rest des Stecker-Bretts abschneiden/abhobeln.
 * Bahnen und G-Code: nur Rust (vcarve.rs, millgcode.rs – Arten "vcarve" und "vplug").
 */
import { t } from "../i18n/i18n";
import { isClosedShape, cloneShape, groupBounds, newId, MM_TO_PIXEL, updatePolylineBounds } from "../shapeTransform";
import { ruleSure } from "../ruleCheckRust";
import { loadRustUi } from "../rustUi";

/** Konturen spiegeln (an der senkrechten Achse durch x0) – für den Inlay-Stecker */
const mirrorX = <T extends { x: number }>(pts: T[], x0: number): T[] => pts.map(p => ({ ...p, x: 2 * x0 - p.x })).reverse();

/** Fenster öffnen – ein Rust-Teil (src-ui/fixw.rs); hier nur die Werkzeuge des Fensters */
export function openInlayDialog(state: any, redraw: () => void, log: (s: string) => void) {
  void loadRustUi().then(ui => ui!.inlay_open({ t, log, redraw, state, isClosedShape, cloneShape, newId, ruleSure, inlayParts }));
}

/**
 * Tasche + Stecker aus den gewählten Formen (Rechnung ohne Oberfläche; Zwilling in src-tauri/src/rules.rs).
 * Die Originale werden zur V-Carve-Tasche; zurück kommen die Stecker (gespiegelt rechts daneben). null = keine Größe
 */
export function inlayParts(sel: any[], v: { depth: number; gap: number }, makeId: () => string = newId): any[] | null {
  const start = Math.max(0, v.depth - v.gap);
  const b = groupBounds(sel);
  if (!b) return null;
  // Stecker rechts daneben, an der Mitte des Bereichs gespiegelt, mit 15 mm Abstand
  const mid = (b.minX + b.maxX) / 2, shift = (b.maxX - b.minX) + 15 * MM_TO_PIXEL;
  const plugs = sel.map((s: any) => {
    const c = cloneShape(s);
    c.id = makeId();
    delete c.gen; // Stecker ist kein Generator-Teil

    if (c.type === "circle") c.x = 2 * mid - c.x + shift;
    else { c.points = mirrorX(c.points, mid).map((p: any) => ({ ...p, x: p.x + shift })); updatePolylineBounds(c); }
    c.millingMode = "vplug"; c.vStart = start; c.millingDepth = -(start + v.depth);
    delete c.groupId; delete c.parentChainId; delete c.tabs;
    return c;
  });
  for (const s of sel) { s.millingMode = "vcarve"; s.millingDepth = -v.depth; delete s.vStart; }
  return plugs;
}
