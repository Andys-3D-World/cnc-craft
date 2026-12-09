/**
 * KNOTENGRAPH IN RUST (src-tauri/src/nodegraph.rs, sofort im Fenster als WebAssembly)
 *
 * Jeder Knoten ohne eigene `run`-Funktion (nodeDefs.ts, moreNodes.ts) rechnet hier in Rust. „Aufs Bett“ ebenso: Rust macht
 * aus dem Ergebnis eines Ausgabe-Knotens die fertigen Formen mit den Kennungen, die das Fenster vergibt.
 * Bilddaten gehen nicht durch Rust (zu lang); dort steht nur eine Nummer, danach setzt das Fenster sie wieder ein.
 * Ohne Antwort aus Rust: am Knoten steht ein Fehler, aufs Bett kommt nichts.
 */
import type { Graph, NodeDef, NodeResult, RunCtx } from "./graph.ts";
import { getLayers } from "../laserLayers.ts";
import { newId, rotateShape, translateShape } from "../shapeTransform.ts";
import { fresh } from "./nodeUtil.ts";
import { rustNow } from "../wasm/rustNow.ts";

/** Knoten-Beschreibung: ohne `run` rechnet Rust; forRust = was an den Einstellungen dafür noch dazukommt */
export type NodeSpec = Omit<NodeDef, "run"> & { run?: NodeDef["run"]; forRust?: (p: Record<string, any>) => Record<string, any> | Promise<Record<string, any>> };

/** Bilddaten herausnehmen und wieder einsetzen; Zahlen, die JSON nicht kennt (NaN, unendlich), gehen als Text hinein */
function pictures() {
  const src: string[] = [];
  const lean = (v: any): any => Array.isArray(v) ? v.map(lean)
    : v?.type === "image" && v.img?.src ? { ...v, img: { ...v.img, src: "img:" + (src.push(v.img.src) - 1) } }
      : typeof v === "number" && !Number.isFinite(v) ? String(v) : v;
  return {
    lean: (o: Record<string, any>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, lean(v)])),
    restore<T>(v: T): T {
      for (const s of (Array.isArray(v) ? v : [v]) as any[]) if (s?.type === "image" && s.img?.src) s.img.src = src[+String(s.img.src).slice(4)] ?? "";
      return v;
    }
  };
}

/** Kopien-Knoten: wo jede Kopie hinkommt (by = schieben, turn = danach um x, y drehen); path = zuerst der Pfad selbst */
type Copies = { path: boolean; steps: { by: [number, number] | null; turn: [number, number, number] | null }[] };
const copied = (c: Copies, inp: Record<string, any>): any[] => [...(c.path ? fresh(inp.path) : []), ...c.steps.flatMap(st => fresh(inp.shapes).map(s => {
  if (st.by) translateShape(s, ...st.by);
  if (st.turn) rotateShape(s, ...st.turn);
  return s;
}))];

/** Einen Knoten in Rust rechnen (Fehler: kommt an den Knoten) */
export async function runInRust(d: NodeSpec, inp: Record<string, any>, p: Record<string, any>, ctx: RunCtx): Promise<Record<string, any>> {
  const pic = pictures();
  const r = rustNow<{ out?: Record<string, any>; copies?: Copies; warn?: { key: string; vars: Record<string, any> | null } | null; error?: string }>("node_graph_node", {
    kind: d.type, nodeId: ctx.node.id, inputs: pic.lean(inp), shapesIn: d.inputs.filter(q => q.type === "shapes").map(q => q.name),
    params: pic.lean(d.forRust ? await d.forRust(p) : p), layers: getLayers().map(l => l.id)
  });
  if (r?.copies) r.out = { shapes: copied(r.copies, inp) };
  if (!r?.out) throw new Error(r?.error || "Rust (WebAssembly) gave no answer");
  if (r.warn) ctx.warn(r.warn.key, r.warn.vars ?? undefined);
  return Object.fromEntries(d.outputs.map(o => {
    const v = pic.restore(r.out![o.name]);
    return [o.name, o.type === "number" ? Number(v) : v];
  }));
}

/** Was „Aufs Bett“ von einem Ausgabe-Knoten bekommt: Formen (Bild zuerst) und je Form die Bett-Nummer (0 = dieses Bett) */
export type Placed = { shapes: any[]; beds: number[] };

/** „Aufs Bett“: Formen je Ausgabe-Knoten (ohne Ergebnis, mit Fehler oder ohne Antwort aus Rust fehlt er) */
export function placeOutputs(g: Graph, res: Map<string, NodeResult>): Map<string, Placed> {
  const placed = new Map<string, Placed>();
  for (const o of g.nodes) {
    const r = res.get(o.id);
    if (o.type !== "output" || !r || r.error) continue;
    const pic = pictures();
    const n = 1 + (Array.isArray(r.out?.shapes) ? r.out.shapes.length : 0);
    // je Form höchstens zwei Kennungen: eine für sie, eine für ihre Gruppe
    const p = rustNow<Placed>("node_graph_put", { out: pic.lean(r.out || {}), nodeId: o.id, ids: Array.from({ length: 2 * n }, newId) });
    if (Array.isArray(p?.shapes) && Array.isArray(p.beds)) placed.set(o.id, { shapes: pic.restore(p.shapes), beds: p.beds });
    else console.warn("node graph: no answer from Rust, nothing is placed for", o.id);
  }
  return placed;
}
