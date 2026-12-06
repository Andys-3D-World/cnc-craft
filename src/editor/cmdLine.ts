/**
 * BEFEHLSZEILE (wie in AutoCAD): Enter auf der leeren Zeichenfläche oder der Knopf in der Werkzeugleiste öffnet sie.
 * Die Zeile selbst – Befehle, was gerade gefragt wird, Lesen der Eingabe, Meldungen – ist ein Rust-Teil (src-ui/cmdl.rs).
 * Hier nur, was die Zeichenwerkzeuge (tools.ts) und die Formen der Zeichnung angeht.
 */
import { t } from "../i18n/i18n";
import { isInch, fmtLenU } from "../units";
import { Pt, convertToPolyline, createCircle, makeRectPoints, rotateShape, scaleShape, shapeBounds, translateShape, updatePolylineBounds } from "../shapeTransform";
import { inBox, stretchPoints, type Box } from "./joinExplode";
import { pts as rustPts } from "./pathOpsRust";
import { readInRust } from "../importers/importRust";
import { syncPoints } from "./bezier";
import { app, options, saveOptions, ToolName } from "./editorState";
import { addShapes, cancelCurrent, currentTool, drawingBase, finishLine, live, pick, placePoint, setTool } from "./tools";
import { selectedShapes } from "./selection";
import type { CmdName } from "./cmdParse";
import { commands, makeCopies } from "./commands";
import { rustUiNow } from "../rustUi";

type XY = { x: number; y: number };

export function initCmdLine(redraw: () => void) {
  rustUiNow()?.cmdl_init({
    t, redraw, fmtLenU,
    tool: () => currentTool(),
    base: () => drawingBase() ?? null,
    liveN: () => live.points.length,
    world: () => ({ x: live.world.x, y: live.world.y }),
    linePop: () => { if (live.points.length) live.points.pop(); if (!live.points.length) live.label = ""; },
    setTool: (n: ToolName) => setTool(n),
    cancel: () => cancelCurrent(),
    finishLine: (closed: boolean) => finishLine(closed),
    place: (x: number, y: number) => placePoint({ x, y }),
    pick: (o: { hook?: ((x: number, y: number) => void) | null; from?: XY | null; move?: ((x: number, y: number) => XY[][]) | null; lines?: XY[][] | null }) => {
      if ("hook" in o) { const f = o.hook; pick.hook = f ? (p: Pt) => f(p.x, p.y) : null; }
      if ("from" in o) pick.from = o.from ?? null;
      if ("move" in o) { const f = o.move; pick.move = f ? (q: Pt) => { pick.lines = f(q.x, q.y); } : null; }
      if ("lines" in o) pick.lines = o.lines ?? null;
    },
    selN: () => selectedShapes().length,
    inch: () => isInch(),
    opt: (k: string) => (options as any)[k],
    setOpt: (k: string, v: unknown) => { (options as any)[k] = v; saveOptions(); },
    command: (name: string) => commands[name]?.(),
    circle: (x: number, y: number, r: number) => addShapes([createCircle(x, y, r)]),
    move: (copy: boolean, dx: number, dy: number) => {
      const sel = selectedShapes();
      if (!copy) { sel.forEach(s => translateShape(s, dx, dy)); return; }
      const copies = makeCopies(sel, 0);
      copies.forEach(c => translateShape(c, dx, dy));
      addShapes(copies);
      app().selectedShapeIds = sel.map((s: any) => s.id);
    },
    scale: (x: number, y: number, f: number) => selectedShapes().forEach(s => scaleShape(s, x, y, f, f)),
    rotate: (x: number, y: number, deg: number) => selectedShapes().forEach(s => rotateShape(s, x, y, (deg * Math.PI) / 180)),
    stretch,
  });
}

export function toggleCmdLine() { rustUiNow()?.cmdl_toggle(); }
export function openCmdLine() { rustUiNow()?.cmdl_open(); }
/** Befehl von einem Knopf aus starten (Befehlszeile öffnet sich und fragt nach den Punkten) */
export function runCommand(cmd: CmdName) { rustUiNow()?.cmdl_run(cmd); }

/**
 * Strecken: alle Punkte im Rechteck wandern um (dx, dy); Kreise, Texte, Bilder nur ganz, wenn ihre Mitte drin liegt.
 * Antwort: Anzahl der geänderten Formen – sofort oder (wenn Linienzüge dabei sind, die Rust rechnet) als Promise
 */
function stretch(box: Box, dx: number, dy: number): number | Promise<number> {
  let n = 0;
  const polys: any[] = [];
  for (const s of app().shapes as any[]) {
    if (s.type === "rect") { const c = makeRectPoints(s.x, s.y, s.x + s.w, s.y + s.h); if (c.some(p => inBox(p, box))) convertToPolyline(s); else continue; }
    if (s.type === "polyline" && s.bez?.length) {
      // Kurven: Knoten (mit ihren Griffen) verschieben, dann neu glätten
      let hit = false;
      for (const k of s.bez) if (inBox(k, box)) { hit = true; k.x += dx; k.y += dy; if (k.hi) k.hi = { x: k.hi.x + dx, y: k.hi.y + dy }; if (k.ho) k.ho = { x: k.ho.x + dx, y: k.ho.y + dy }; }
      if (hit) { syncPoints(s); delete s.tabPts; n++; }
      continue;
    }
    if (s.type === "polyline") { polys.push(s); continue; } // die Punkte rechnet unten Rust (oder stretchPoints)
    if (s.type === "line" || s.type === "arc") {
      const a = { x: s.x, y: s.y }, b = { x: s.x + s.w, y: s.y + s.h }, inA = inBox(a, box), inB = inBox(b, box);
      const inM = s.type === "arc" && inBox({ x: s.midX, y: s.midY }, box);
      if (!inA && !inB && !inM) continue;
      if (inA) { s.x += dx; s.y += dy; s.w -= dx; s.h -= dy; }
      if (inB) { s.w += dx; s.h += dy; }
      if (inM) { s.midX += dx; s.midY += dy; }
      n++;
      continue;
    }
    const b = shapeBounds(s);
    if (b && inBox({ x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 }, box)) { translateShape(s, dx, dy); n++; }
  }
  const done = () => { app().shapes = [...app().shapes]; return n; };
  if (!polys.length) return done();
  // Linienzüge: in der App rechnet Rust die neuen Punkte (pathops.rs, op "stretch"; null = nichts im Rechteck)
  return (async () => {
    const list = polys.map(s => rustPts(s.points));
    const res = await readInRust<(Pt[] | null)[]>("path_op_check", { job: { op: "stretch", list, box, dx, dy } },
      () => polys.map(s => { const r = stretchPoints(s.points, box, dx, dy); return r ? rustPts(r) : null; }),
      { usable: r => Array.isArray(r) && r.length === polys.length && r.every(q => q === null || q.every(c => Number.isFinite(c.x) && Number.isFinite(c.y))) });
    polys.forEach((s, k) => { const r = res[k]; if (r) { s.points = r; delete s.tabPts; updatePolylineBounds(s); n++; } });
    return done();
  })();
}
