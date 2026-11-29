/**
 * KNOTENGRAPH GEGEN RUST PRÜFEN (src-tauri/src/nodegraph.rs)
 *
 * Bei „Aufs Bett“ rechnet Rust den Graphen im Hintergrund ein zweites Mal: Reihenfolge, Eingänge, Zahlen-Eingänge statt
 * Einstellungen und die Knoten in RUST_NODES. Was Rust noch nicht rechnet (Text in Umriss-Schriften, Verschachteln, „Vom Bett“ mit
 * „live“), geht als fertiges Ergebnis des Fensters mit. Für die Formen-Bibliothek gehen die Pfad-Daten der gewählten Vorlage
 * mit (`libD`). Das Fenster
 * vergleicht; aufs Bett kommt weiter das Ergebnis des Fensters.
 *
 * Verglichen werden je Knoten: Fehler ja/nein, Hinweis, und je Ausgang die Bahnen der Formen mit Art, Tiefe, Ebene, Werkzeug,
 * Bett-Nummer und Gruppen (nach erstem Auftreten gezählt, die Kennungen sind Zufall); bei Bildern die Ecken und alle
 * Bild-Einstellungen. Bilddaten gehen nicht mit.
 */
import { checkImport, importInApp } from "../importers/importRust.ts";
import { nodeDef, nodeInputs, type Graph, type NodeResult } from "./graph.ts";
import { shapeToPaths } from "../shapeTransform.ts";

/** Knoten, die Rust selbst rechnet (wie RUST_NODES in nodegraph.rs) */
export const RUST_NODES = new Set([
  "rect", "circle", "polygon", "star", "number", "math", "transform", "place", "offset", "fillet", "array", "merge", "layer", "polar", "onPath", "perforate",
  "simplify", "frame", "filter", "measure", "mandala", "puzzle", "vent", "hinge", "boolean", "tiles", "pattern", "output", "source", "bgRemove", "curve", "adjust", "engrave", "imgSize", "mask", "dogbone", "libShape", "gear", "text"
]);
/** die Einzellinien-Schrift (SINGLE_LINE_FONT in editor/fonts.ts) rechnet Rust selbst, Umriss-Schriften malt das Fenster */
const SINGLE_LINE = "Relief SingleLine";

/** Rechnet Rust diesen Knoten? („Vom Bett“ mit „live“ hängt an den Formen auf dem Bett – die kennt nur das Fenster; Text nur
 * in der Einzellinien-Schrift) */
export const rustDoes = (n: { type: string; params: Record<string, any> }) => RUST_NODES.has(n.type) && !(n.type === "source" && n.params?.live)
  && !(n.type === "text" && n.params?.font !== SINGLE_LINE);

/** höchstens so viele Formen in allen Ergebnissen zusammen, sonst kein Vergleich (würde zu lange dauern) */
export const NODE_CHECK_MAX = 5000;

/** Formen für Rust: ohne Bilddaten; Kennungen und Gruppen-Kennungen für den ganzen Auftrag durchgezählt
 * (gleiche bleiben gleich – Teile werden über groupId oder id gebildet) */
function leanShapes(list: any[], groups: Map<string, string>, ids: Map<string, string>): any[] {
  return list.map(s => {
    if (!s || typeof s !== "object") return s;
    const c: any = { ...s };
    const ik = JSON.stringify(s.id ?? null);
    if (!ids.has(ik)) ids.set(ik, "s" + ids.size);
    c.id = ids.get(ik);
    if (c.type === "image" && c.img) c.img = { ...c.img, src: "" };
    if (c.groupId != null) {
      const k = JSON.stringify(c.groupId);
      if (!groups.has(k)) groups.set(k, "g" + groups.size);
      c.groupId = groups.get(k);
    }
    return c;
  });
}

/** Auftrag wie `nodegraph::Job` in Rust; `layers` = Kennungen der Laser-Ebenen, `libD` = Pfad-Daten einer Vorlage der
 * Formen-Bibliothek (null = gibt es nicht) */
export function nodeGraphJob(g: Graph, res: Map<string, NodeResult>, layers: string[], libD: (id: string) => string | null = () => null) {
  const defs: Record<string, { inputs: { name: string; type: string }[]; ports: string[] }> = {};
  for (const n of g.nodes) {
    const d = nodeDef(n.type);
    if (d && !defs[n.type]) defs[n.type] = { inputs: nodeInputs(d).map(p => ({ name: p.name, type: p.type })), ports: d.params.filter(p => p.port).map(p => p.key) };
  }
  const groups = new Map<string, string>(), ids = new Map<string, string>();
  const given: Record<string, { error: boolean; out: Record<string, unknown> } | null> = {};
  for (const n of g.nodes) {
    if (rustDoes(n)) continue;
    const r = res.get(n.id);
    if (!r) { given[n.id] = null; continue; }
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(r.out || {})) {
      out[k] = Array.isArray(v) ? leanShapes(v, groups, ids) : typeof v === "number" ? v : v && typeof v === "object" ? leanShapes([v], groups, ids)[0] : null;
    }
    given[n.id] = { error: !!r.error, out };
  }
  return JSON.parse(JSON.stringify({
    nodes: g.nodes.map(n => ({ id: n.id, type: n.type, params: !rustDoes(n) ? {} : n.type === "source"
      ? { ...n.params, shapes: Array.isArray(n.params.shapes) ? leanShapes(n.params.shapes, groups, ids) : n.params.shapes }
      : n.type === "libShape" ? { ...n.params, libD: typeof n.params.shape === "string" ? libD(n.params.shape) : null } : n.params })),
    links: g.links.map(l => ({ from: l.from, out: l.out, to: l.to, inp: l.inp })),
    defs, given, layers
  }));
}

/** Formen zum Vergleichen (wie `summarize` in nodegraph.rs) */
export function shapesSummary(list: any[]) {
  const groups: string[] = [];
  const v = (x: unknown) => (x === undefined ? null : x);
  return list.map(s => {
    let group: number | null = null;
    if (s.groupId != null) {
      const k = JSON.stringify(s.groupId);
      if (!groups.includes(k)) groups.push(k);
      group = groups.indexOf(k);
    }
    return {
      type: v(s.type), mode: v(s.millingMode), layer: v(s.laserLayerId), depth: v(s.millingDepth), tool: v(s.toolId), bed: v(s.ngBed), shift: v(s.ngShift), group,
      paths: shapeToPaths(s).map(q => ({ pts: q.pts.map(p => [p.x, p.y]), closed: q.closed }))
    };
  });
}

/** Bild zum Vergleichen (wie `image_summary` in nodegraph.rs): Art, Ecken, Bild-Einstellungen ohne Bilddaten */
export function imageSummary(v: any) {
  const img = v.img && typeof v.img === "object" && !Array.isArray(v.img) ? { ...v.img, src: undefined } : v.img ?? null;
  return { type: v.type ?? null, paths: shapeToPaths(v).map(q => ({ pts: q.pts.map(p => [p.x, p.y]), closed: q.closed })), img };
}

/** Ergebnis der Knoten, die Rust selbst rechnet: { Knoten-ID: { error, warn, out } } */
export function nodeGraphSummary(g: Graph, res: Map<string, NodeResult>) {
  const out: Record<string, unknown> = {};
  for (const n of g.nodes) {
    const r = res.get(n.id);
    if (!r || !rustDoes(n) || !nodeDef(n.type)) continue;
    const o: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(r.out || {})) {
      if (v !== undefined) o[k] = Array.isArray(v) ? shapesSummary(v) : typeof v === "number" ? v : v && typeof v === "object" ? imageSummary(v) : null;
    }
    out[n.id] = { error: !!r.error, warn: r.warn?.key ?? null, out: o };
  }
  return JSON.parse(JSON.stringify(out));
}

/** Rust denselben Graphen rechnen lassen und vergleichen (wartet nicht); zu große Ergebnisse werden ausgelassen */
export function checkNodeGraph(g: Graph, res: Map<string, NodeResult>, layers: string[]) {
  if (!importInApp() || !g.nodes.some(rustDoes)) return;
  let count = 0;
  for (const r of res.values()) for (const v of Object.values(r.out || {})) if (Array.isArray(v)) count += v.length;
  if (count > NODE_CHECK_MAX) return;
  const want = nodeGraphSummary(g, res);
  void (async () => {
    // die Bibliothek wird erst geladen, wenn ein Knoten sie braucht (wie im Knoten selbst)
    const lib = g.nodes.some(n => n.type === "libShape") ? (await import("../editor/shapeLibrary.ts")).SHAPES : [];
    checkImport("node_graph_check", { job: nodeGraphJob(g, res, layers, id => lib.find(x => x.id === id)?.d ?? null) }, want);
  })().catch(e => console.warn("node graph check skipped:", e));
}
