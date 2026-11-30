/**
 * KNOTENGRAPH IN RUST (src-tauri/src/nodegraph.rs)
 *
 * Bei „Aufs Bett“ rechnet Rust den Graphen ein zweites Mal: Reihenfolge, Eingänge, Zahlen-Eingänge statt Einstellungen und
 * die Knoten in RUST_NODES. Was Rust noch nicht rechnet (Text in Umriss-Schriften, Verschachteln, „Vom Bett“ mit „live“),
 * geht als fertiges Ergebnis des Fensters mit. Für die Formen-Bibliothek gehen die Pfad-Daten der gewählten Vorlage mit
 * (`libD`).
 *
 * Rust gibt je Ausgabe-Knoten die fertigen Formen zurück (`placeOutput`, mit den Kennungen, die das Fenster vergeben hat).
 * Aufs Bett kommen Rusts Formen, wenn sie genau dieselben sind wie die des Fensters – sonst die des Fensters (die Konsole
 * sagt es). Bilddaten gehen nicht durch Rust; die setzt das Fenster wieder ein. In der App rechnet Rust über die Tauri-Brücke,
 * in der Vorschau im Browser als WebAssembly.
 *
 * Zusätzlich verglichen (nur Konsole) werden je Knoten: Fehler ja/nein, Hinweis, und je Ausgang die Bahnen der Formen mit
 * Art, Tiefe, Ebene, Werkzeug, Bett-Nummer und Gruppen (nach erstem Auftreten gezählt, die Kennungen sind Zufall); bei
 * Bildern die Ecken und alle Bild-Einstellungen.
 */
import { importDiff, importInApp, readInRust } from "../importers/importRust.ts";
import { nodeDef, nodeInputs, type Graph, type NodeResult } from "./graph.ts";
import { newId, shapeToPaths, translateShape } from "../shapeTransform.ts";
import { fresh } from "./nodeUtil.ts";
import { rustNow, rustNowReady, sameJson } from "../wasm/rustNow.ts";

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

/** Was „Aufs Bett“ von einem Ausgabe-Knoten bekommt: Formen (Bild zuerst) und je Form die Bett-Nummer (0 = dieses Bett) */
export type Placed = { shapes: any[]; beds: number[] };

/** Zwilling von `place_output` in nodegraph.rs: Bild und Formen kopieren (neue Kennungen aus makeId), ngOut setzen, Kacheln
 * um ngShift zurückschieben, Bett-Nummer aus ngBed */
export function placeOutput(out: Record<string, any>, nodeId: string, makeId: () => string = newId): Placed {
  const shapes = fresh([...(out.image ? [out.image] : []), ...(out.shapes || [])], makeId);
  const beds: number[] = [];
  for (const s of shapes) {
    s.ngOut = nodeId;
    beds.push(s.ngBed | 0);
    const sh = s.ngShift;
    delete s.ngBed; delete s.ngShift;
    if (Array.isArray(sh)) translateShape(s, -sh[0], -sh[1]);
  }
  return { shapes, beds };
}

const told = new Set<string>();

/** ohne Bilddaten (so kommen Bilder aus Rust zurück) */
const leanPlaced = (p: Placed) => ({ shapes: p.shapes.map(s => (s?.type === "image" && s.img ? { ...s, img: { ...s.img, src: "" } } : s)), beds: p.beds });

/** erste Stelle, an der a und b verschieden sind (genau, über JSON; "" = gleich) */
export function firstDiff(a: unknown, b: unknown, at = ""): string {
  if (Array.isArray(a) && Array.isArray(b)) {
    if (a.length !== b.length) return `${at}: ${a.length} vs ${b.length} entries`;
    for (let i = 0; i < a.length; i++) { const d = firstDiff(a[i], b[i], `${at}[${i}]`); if (d) return d; }
    return "";
  }
  if (a && b && typeof a === "object" && typeof b === "object" && !Array.isArray(a) && !Array.isArray(b)) {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) {
      const d = firstDiff((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], `${at}.${k}`);
      if (d) return d;
    }
    return "";
  }
  return sameJson(a, b) ? "" : `${at}: ${JSON.stringify(a)} vs ${JSON.stringify(b)}`;
}

/** Rusts Formen, wenn sie genau die des Fensters sind (Bilddaten vom Fenster) – sonst die des Fensters */
export function pickPlaced(win: Placed, rust: unknown, label = "node graph place"): Placed {
  if (rust == null) return win;
  const r = rust as Placed;
  const lean = leanPlaced(win);
  if (!Array.isArray(r.shapes) || !Array.isArray(r.beds) || r.shapes.length !== win.shapes.length || !sameJson(r, lean)) {
    if (!told.has(label)) { told.add(label); console.warn(`${label}: Rust differs from the window, the window's shapes are placed – ${firstDiff(lean, rust)}`); }
    return win;
  }
  r.shapes.forEach((s, k) => { if (s?.type === "image" && s.img) s.img.src = win.shapes[k].img.src; });
  return r;
}

/** Antwort von `node_graph_place` in Rust */
type PlaceAnswer = { summary: unknown; placed: Record<string, Placed | null> };

/**
 * „Aufs Bett“: Formen je Ausgabe-Knoten (ohne Ergebnis oder mit Fehler fehlt er). Das Fenster legt sie an (Kennungen werden
 * gemerkt), Rust rechnet den Graphen mit denselben Kennungen nach; gleiche Formen → Rusts, sonst die des Fensters.
 * Zu große Ergebnisse (über NODE_CHECK_MAX Formen) macht nur das Fenster.
 */
export async function placeOutputs(g: Graph, res: Map<string, NodeResult>, layers: string[]): Promise<Map<string, Placed>> {
  const ids: string[] = [];
  const rec = () => { const v = newId(); ids.push(v); return v; };
  const win = new Map<string, Placed>();
  for (const o of g.nodes) {
    const r = res.get(o.id);
    if (o.type === "output" && r && !r.error) win.set(o.id, placeOutput(r.out || {}, o.id, rec));
  }
  if (!win.size) return win;
  let count = 0;
  for (const r of res.values()) for (const v of Object.values(r.out || {})) if (Array.isArray(v)) count += v.length;
  if (count > NODE_CHECK_MAX || (!importInApp() && !rustNowReady())) return win;
  let answer: PlaceAnswer | null = null;
  try {
    // die Bibliothek wird erst geladen, wenn ein Knoten sie braucht (wie im Knoten selbst)
    const lib = g.nodes.some(n => n.type === "libShape") ? (await import("../editor/shapeLibrary.ts")).SHAPES : [];
    const job = { ...nodeGraphJob(g, res, layers, id => lib.find(x => x.id === id)?.d ?? null), ids };
    const usable = (x: any) => !!x && typeof x === "object" && !!x.placed && typeof x.placed === "object";
    answer = importInApp()
      ? await readInRust<PlaceAnswer | null>("node_graph_place", { job }, () => null, { usable })
      : rustNow<PlaceAnswer>("node_graph_place", { job });
    if (answer && !usable(answer)) answer = null;
  } catch (e) {
    console.warn("node graph: Rust skipped, the window places –", e);
  }
  if (!answer) return win;
  const want = nodeGraphSummary(g, res);
  const d = importDiff(want, answer.summary);
  if (d) console.warn(`node graph: Rust works it out differently – ${d}`);
  const out = new Map<string, Placed>();
  for (const [id, w] of win) out.set(id, pickPlaced(w, answer.placed[id]));
  return out;
}
