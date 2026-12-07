/**
 * KURVEN MIT PUNKTEN UND TANGENTEN (Bézier)
 *
 * Eine Polylinie kann zusätzlich „bez“ haben: Knoten { x, y, hi?, ho?, smooth? } in Welt-Pixeln.
 *   hi = Tangente zum vorigen Knoten hin, ho = Tangente zum nächsten Knoten (fehlt = gerade/spitze Ecke)
 *   smooth = beim Ziehen einer Tangente dreht die Gegenseite mit (glatter Übergang)
 * Aus den Knoten wird „points“ berechnet (kubische Bézier-Kurven) – damit arbeiten G-Code, Verschachteln,
 * Versatz usw. wie bisher. Verschieben/Skalieren/Drehen nimmt die Knoten mit (shapeTransform.ts),
 * alles was „points“ direkt ändert, löscht „bez“.
 *
 * Werkzeuge:
 *   Punkte bearbeiten (N)  Kontur anklicken → Knoten zeigen. Knoten ziehen = verschieben, Tangente ziehen = Kurve
 *                          formen (Alt = nur diese Seite), Linie zwischen zwei Knoten ziehen = biegen,
 *                          Doppelklick auf die Linie = Knoten einfügen, Doppelklick auf einen Knoten = Ecke ↔ rund,
 *                          Entf = Knoten löschen
 *   Kurve zeichnen (B)     Klick = Ecke, Klicken und Ziehen = runder Knoten mit Tangenten, Klick auf den ersten
 *                          Knoten = schließen, Doppelklick/Enter = offen fertig, Esc = abbrechen
 *
 * Rechnen, Anfassen und Zeichnen laufen in Rust (src-ui/bezedit.rs). Hier bleibt der gemeinsame Zustand (nodeEdit, pen),
 * den auch die Maus-Logik liest, und die Brücke zu den Modulen des Fensters.
 */
import { app, toScreen, screenDist } from "./editorState";
import { guardLinked } from "./linked";
import { Pt, createPolyline, convertToPolyline, updatePolylineBounds } from "../shapeTransform";
import { type BezNode } from "./bezierCore";
export { flatten, type BezNode } from "./bezierCore";
import { flattenNow } from "./editMathRust";
import { rustUiNow } from "../rustUi";

type Grab = { kind: "node"; i: number } | { kind: "hi" | "ho"; i: number } | { kind: "bend"; i: number; start: BezNode[] };

export const nodeEdit = {
  targetId: null as string | null,
  sel: -1,
  grab: null as Grab | null,
  down: { x: 0, y: 0 }
};
export const pen = { nodes: [] as BezNode[], dragging: false, mouse: { x: 0, y: 0 } as Pt };

// erst beim ersten Aufruf bauen: viele Module laden einander
function host() {
  return { app, toScreen, screenDist, guardLinked, createPolyline, convertToPolyline, updatePolylineBounds, flattenNow, nodeEdit, pen };
}
let told = false;
function ui(): any | null {
  const u = rustUiNow();
  if (u && !told) { told = true; u.bz_host(host()); }
  return u;
}

/** Punkte aus den Knoten neu berechnen */
export function syncPoints(s: any) { ui()?.bz_sync(s); }
/** Form zum Bearbeiten vorbereiten: Kreis → 4 runde Knoten, Rechteck/Linie/Polylinie → Ecken */
export function ensureBez(s: any): boolean { return !!ui()?.bz_ensure(s); }
export function nodeTarget(): any | null { return ui()?.bz_target() ?? null; }
/** Maus gedrückt; hit = Form unter der Maus (aus selection.hitTest) */
export function nodeDown(world: Pt, sx: number, sy: number, hit: any | null): boolean { return !!ui()?.bz_node_down(world, sx, sy, hit); }
export function nodeMove(world: Pt, alt: boolean): boolean { return !!ui()?.bz_node_move(world, alt); }
export function nodeUp() { const u = ui(); if (u) u.bz_node_up(); else nodeEdit.grab = null; }
/** Doppelklick: auf Knoten = Ecke ↔ rund, auf Linie = Knoten einfügen */
export function nodeDblClick(world: Pt, sx: number, sy: number): boolean { return !!ui()?.bz_node_dbl(world, sx, sy); }
/** Entf/Rücktaste: gewählten Knoten löschen */
export function nodeDelete(): boolean { return !!ui()?.bz_node_delete(); }
/** Klick: neuer Knoten oder (am ersten Knoten) schließen → gibt die fertige Form zurück */
export function penDown(world: Pt, sx: number, sy: number): any | null { return ui()?.bz_pen_down(world, sx, sy) ?? null; }
export function penMove(world: Pt) { ui()?.bz_pen_move(world); }
export function penUp() { const u = ui(); if (u) u.bz_pen_up(); else pen.dragging = false; }
/** Fertig: offen (Doppelklick/Enter) oder geschlossen (Klick auf den ersten Knoten) */
export function penFinish(close: boolean): any | null { return ui()?.bz_pen_finish(close) ?? null; }
export function penCancel() { const u = ui(); if (u) u.bz_pen_cancel(); else { pen.nodes = []; pen.dragging = false; } }
export function drawBezierOverlay(ctx: CanvasRenderingContext2D, tool: string) { ui()?.bz_draw(ctx, tool); }
