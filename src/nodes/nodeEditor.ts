/**
 * KNOTEN-EDITOR: Abläufe zusammenstecken statt Schritt für Schritt klicken.
 * Das Fenster selbst – Knoten, Leitungen, Ziehen, Suche, Einstellungen, Tasten – ist ein Rust-Teil (src-ui/ngw.rs).
 * Hier bleibt, was an den Knoten-Beschreibungen in TypeScript hängt: der Graph-Kern (graph.ts), die Vorschaubilder
 * mit der Zeile darunter und das Ablegen des Ergebnisses aufs Bett.
 *
 * Der Graph wird beim Arbeiten gemerkt (localStorage); im Projekt gespeichert wird er später.
 */
import { t } from "../i18n/i18n";
import {
  Graph, GraphNode, GraphHistory, NodeResult, allNodeDefs, attachAfter, attachBefore, cloneNode, connect, createNode,
  downstream, evaluate, fittingInput, makesCycle, missingInputs, nodeDef, removeNode
} from "./graph";
import { registerAllNodes, NODE_CATS, fresh } from "./nodeDefs";
import { preloadNodeData } from "./moreNodes";
import { currentGraph, rememberGraph } from "./graphStore";
import { openRecipePanel, closeRecipePanel } from "./recipePanel";
import { app } from "../editor/editorState";
import { selectedShapes } from "../editor/selection";
import { checkpoint } from "../editor/history";
import { activeBed, addBed, bedCount, bedShapes, moveToBed } from "../editor/beds";
import { MM_TO_PIXEL, groupBounds, shapeToPaths } from "../shapeTransform";
import { drawImageShape, imageSizeMm } from "../raster/imageShape";
import { smallBegin, smallPaint } from "../rustSmallPaint";
import { getLayers, layerForShape } from "../laserLayers";
import { placeOutputs } from "./nodeRust";
import { updateDimensionInputs } from "../uiInputs";
import { fmtLen, unitName } from "../units";
import { loadRustUi } from "../rustUi";

/** Meldungen aus dem Protokoll ohne „[Bereich] “ davor */
const plain = (s: string) => s.replace(/^\[[^\]]*\]\s*/, "");

const cache = new Map<string, NodeResult>();
type Results = Map<string, NodeResult>;

export function openNodeEditor(log: (s: string) => void): Promise<void> {
  registerAllNodes();
  const g = currentGraph();
  const hist = new GraphHistory();
  const byId = (id: string) => g.nodes.find(n => n.id === id);
  /** gewählte Formen auf dem Bett (ohne Ergebnisse des Editors) als eigene Kopien mit ihrer Kennung */
  const selFresh = () => {
    const sel = selectedShapes().filter((s: any) => !s.ngOut);
    return sel.length ? fresh(sel).map((c, i) => ({ ...c, id: sel[i].id })) : [];
  };
  return loadRustUi().then(ui => ui!.ng_open({
    t, log, g,
    cats: NODE_CATS,
    defs: allNodeDefs().map(d => ({
      type: d.type, cat: d.cat, icon: d.icon,
      inputs: d.inputs.map(p => ({ name: p.name, type: p.type })),
      outputs: d.outputs.map(p => ({ name: p.name, type: p.type })),
      params: d.params.map(p => ({ key: p.key, kind: p.kind, min: p.min, max: p.max, step: p.step, port: !!p.port, label: p.label || "" })),
      anyWhen: d.params.some(x => x.when),
    })),
    shownParams: (id: string) => {
      const n = byId(id), d = n && nodeDef(n.type);
      return n && d ? d.params.filter(p => p.kind !== "data" && (!p.when || p.when(n.params))).map(p => p.key) : [];
    },
    options: (id: string, key: string) => {
      const p = nodeDef(byId(id)?.type || "")?.params.find(x => x.key === key);
      if (!p) return [];
      return typeof p.options === "function" ? p.options() : (p.options || []).map(o => ({ value: o, label: t(`ng.p.${p.key}.${o}`) }));
    },
    create: (type: string) => createNode(type, 0, 0),
    clone: (id: string) => { const n = byId(id); return n ? cloneNode(n) : null; },
    remove: (id: string) => removeNode(g, id),
    connect: (from: string, out: string, to: string, inp: string) => connect(g, from, out, to, inp),
    fitting: (from: string, out: string, to: string) => fittingInput(g, from, out, to),
    cycle: (from: string, to: string) => makesCycle(g, from, to),
    attachAfter: (id: string, n: GraphNode) => attachAfter(g, id, n),
    attachBefore: (id: string, n: GraphNode) => attachBefore(g, id, n),
    downstream: (id: string) => [...downstream(g, id)],
    mark: (tag: string) => hist.mark(g, tag),
    undo: () => hist.undo(g),
    redo: () => hist.redo(g),
    canUndo: () => hist.canUndo(),
    canRedo: () => hist.canRedo(),
    remember: () => rememberGraph(),
    evaluate: () => evaluate(g, cache),
    place: (r: Results) => place(g, r, log),
    draw: (cv: HTMLCanvasElement, id: string, r: Results) => {
      const n = byId(id);
      if (!n) return;
      const s = shown(r, n);
      drawPreview(cv, s.shapes, s.image, s.value);
    },
    status: (id: string, r: Results) => { const n = byId(id); return n ? statusText(g, r, n) : { text: "", cls: "" }; },
    selFresh,
    recipe: (box: HTMLElement, onLoad: (ng: Graph, name: string) => void) => openRecipePanel(box, () => g, onLoad, log),
    closeRecipe: () => closeRecipePanel(),
    preload: () => preloadNodeData(),
  }));
}

// -------------------------------------------------------------------
// Vorschau
// -------------------------------------------------------------------

function drawPreview(cv: HTMLCanvasElement, shapes: any[], image: any, value: any) {
  const dpr = window.devicePixelRatio || 1;
  const W = cv.clientWidth || cv.width, H = cv.clientHeight || cv.height;
  if (cv.width !== Math.round(W * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  const ctx = cv.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, W, H);
  // Schalter „Rust“: Linien und Zahlen malt Rust (eine gemeinsame Fläche für alle Vorschauen), das Bild bleibt hier
  const r = smallBegin();
  const d = r || ctx;
  if (r) r.setTransform(1, 0, 0, 1, 0, 0);
  const lines = () => { if (r && !smallPaint(cv, dpr)) drawPreview(cv, shapes, image, value); };
  if (typeof value === "string") {
    d.fillStyle = "#69db7c"; d.font = "600 22px system-ui, sans-serif"; d.textAlign = "center"; d.textBaseline = "middle";
    d.fillText(value, W / 2, H / 2);
    lines();
    return;
  }
  const all = [...(image ? [image] : []), ...shapes];
  const b = groupBounds(all);
  if (!b) return;
  const pad = 6, bw = Math.max(1, b.maxX - b.minX), bh = Math.max(1, b.maxY - b.minY);
  const k = Math.min((W - 2 * pad) / bw, (H - 2 * pad) / bh);
  const ox = (W - bw * k) / 2, oy = (H - bh * k) / 2;
  const sx = (x: number) => ox + (x - b.minX) * k, sy = (y: number) => H - oy - (y - b.minY) * k;
  if (image) drawImageShape(ctx, image, sx, sy);
  d.lineWidth = 1;
  for (const s of shapes) {
    d.strokeStyle = layerForShape(s)?.color || "#4dabf7";
    d.beginPath();
    for (const p of shapeToPaths(s)) {
      p.pts.forEach((q, i) => (i ? d.lineTo(sx(q.x), sy(q.y)) : d.moveTo(sx(q.x), sy(q.y))));
      if (p.closed) d.closePath();
    }
    d.stroke();
  }
  lines();
}

/** Was zeigt die Vorschau eines Knotens? Ausgabe: das, was ankommt */
function shown(results: Results, n: GraphNode): { shapes: any[]; image: any; value: any } {
  const r = results.get(n.id);
  const o = r?.out || {};
  const shapes: any[] = Object.values(o).filter(Array.isArray).flat();
  const image = Object.values(o).find((v: any) => v && v.type === "image") || null;
  // Zahlen-Knoten: alle Zahlen nebeneinander (z. B. Breite × Höhe)
  const nums = Object.values(o).filter(v => typeof v === "number") as number[];
  const value = nums.length ? nums.map(v => String(+v.toFixed(3))).join(" × ") : undefined;
  return { shapes, image, value };
}

function statusText(g: Graph, results: Results, n: GraphNode): { text: string; cls: string } {
  const r = results.get(n.id);
  if (!r) return { text: "…", cls: "" };
  if (r.error) return { text: "⚠ " + t("ng.error", { e: r.error }), cls: "err" };
  if (r.warn) return { text: "⚠ " + plain(t(r.warn.key, r.warn.vars)), cls: "warn" };
  const miss = missingInputs(g, n);
  if (miss.length) return { text: "⚠ " + t("ng.ui.connect", { port: miss.map(m => t("ng.port." + m)).join(", ") }), cls: "warn" };
  const s = shown(results, n);
  const bits: string[] = [];
  if (s.image) { const m = imageSizeMm(s.image); bits.push(t("ng.imgInfo", { w: m.w.toFixed(0), h: m.h.toFixed(0) })); }
  if (s.shapes.length || (!s.image && s.value === undefined)) {
    const b = groupBounds(s.shapes);
    bits.push(t("ng.count", { n: s.shapes.length }) + (b ? ` · ${fmtLen((b.maxX - b.minX) / MM_TO_PIXEL, 0)}×${fmtLen((b.maxY - b.minY) / MM_TO_PIXEL, 0)} ${unitName()}` : ""));
  }
  if (r.ms > 50) bits.push(`${Math.round(r.ms)} ms`);
  return { text: bits.join(" · "), cls: "" };
}

// -------------------------------------------------------------------
// Aufs Bett
// -------------------------------------------------------------------

async function place(g: Graph, results: Results, log: (s: string) => void) {
  const outs = g.nodes.filter(n => n.type === "output");
  // Formen je Ausgabe: Rusts, wenn sie genau die des Fensters sind (nodeRust.ts), sonst die des Fensters
  const ready = await placeOutputs(g, results, getLayers().map(l => l.id));
  const st = app();
  let placed = 0;
  for (const o of outs) {
    const p = ready.get(o.id);
    if (!p) continue;
    // vorheriges Ergebnis dieses Ausgabe-Knotens auf allen Betten entfernen
    for (let i = 0; i < bedCount(); i++) {
      if (i === activeBed()) st.shapes = st.shapes.filter((s: any) => s.ngOut !== o.id);
      else { const list = bedShapes(i); for (let k = list.length - 1; k >= 0; k--) if (list[k].ngOut === o.id) list.splice(k, 1); }
    }
    // Quellen „live“: Kopie auf den jetzigen Stand bringen (danach dürfen die Originale weg)
    const onBed = new Map<string, any>(st.shapes.map((s: any) => [s.id, s]));
    for (const n of g.nodes) if (n.type === "source" && n.params.live && Array.isArray(n.params.shapes)) {
      n.params.shapes = n.params.shapes.map((s: any) => onBed.has(s.id) ? { ...fresh([onBed.get(s.id)])[0], id: s.id } : s);
    }
    if (o.params.removeSrc) {
      const ids = new Set(g.nodes.filter(n => n.type === "source").flatMap(n => (n.params.shapes || []).map((s: any) => s.id)));
      st.shapes = st.shapes.filter((s: any) => !ids.has(s.id));
    }
    const add = p.shapes;
    const byBed = new Map<number, any[]>();
    add.forEach((s, i) => {
      const k = p.beds[i];
      if (!byBed.has(k)) byBed.set(k, []);
      byBed.get(k)!.push(s);
    });
    st.shapes = [...st.shapes, ...add];
    const here = activeBed();
    for (const [k, list] of byBed) {
      if (!k) continue;
      const target = here + k < bedCount() ? here + k : addBed();
      moveToBed(list.map(s => s.id), target);
    }
    placed += add.length;
  }
  st.selectedShapeIds = st.shapes.filter((s: any) => s.ngOut && outs.some(o => o.id === s.ngOut)).map((s: any) => s.id);
  log(placed ? t("ng.applied", { n: placed }) : t("ng.nothing"));
  updateDimensionInputs(null);
  window.dispatchEvent(new Event("cnc-redraw"));
  checkpoint();
}
