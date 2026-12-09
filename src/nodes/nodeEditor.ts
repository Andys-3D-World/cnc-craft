/**
 * KNOTEN-EDITOR: Abläufe zusammenstecken statt Schritt für Schritt klicken.
 * Das Fenster selbst – Knoten, Leitungen, Ziehen, Suche, Einstellungen, Tasten – ist ein Rust-Teil (src-ui/ngw.rs).
 * Vorschaubilder, die Zeile darunter und „Aufs Bett“ sind auch Rust (src-ui/ngview.rs). Hier bleibt, was an den
 * Knoten-Beschreibungen in TypeScript hängt (Graph-Kern graph.ts; jeden Knoten rechnet Rust: nodeRust.ts) und die Funktionen, die Rust dafür bekommt.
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
import { layerForShape } from "../laserLayers";
import { placeOutputs } from "./nodeRust";
import { updateDimensionInputs } from "../uiInputs";
import { fmtLen, unitName } from "../units";
import { loadRustUi } from "../rustUi";

const cache = new Map<string, NodeResult>();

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
    // Vorschau, Zeile darunter und „Aufs Bett“ (src-ui/ngview.rs)
    groupBounds, shapeToPaths, layerForShape, drawImageShape, smallBegin, smallPaint, missingInputs, imageSizeMm, fmtLen, unitName,
    MM_TO_PIXEL, placeOutputs, app, bedCount, activeBed, bedShapes, addBed, moveToBed, fresh, updateDimensionInputs, checkpoint,
    selFresh,
    recipe: (box: HTMLElement, onLoad: (ng: Graph, name: string) => void) => openRecipePanel(box, () => g, onLoad, log),
    closeRecipe: () => closeRecipePanel(),
    preload: () => preloadNodeData(),
  }));
}

