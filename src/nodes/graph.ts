/**
 * KNOTENGRAPH – der lebende Graph (ohne Oberfläche)
 *
 * Ein Graph besteht aus Knoten (Typ + Einstellungen + Platz im Editor) und Verbindungen
 * (Ausgang eines Knotens → Eingang eines anderen). Werte, die durch die Leitungen fließen:
 *   - "shapes": Liste von Formen (wie in app().shapes, Welt-Pixel)
 *   - "image":  eine Bild-Form (type "image" mit img-Einstellungen) oder null
 *   - "number": eine Zahl
 * Jeder Eingang hat höchstens eine Leitung, ein Ausgang beliebig viele. Kreise sind verboten.
 *
 * Die Regeln (Leitungen, Anhängen, Reihenfolge, gespeicherte Graphen prüfen) rechnet Rust (src-wasm/noderules.rs) auf
 * einem mageren Graphen ohne Einstellungen; hier stehen der Graph selbst, „Rückgängig“ und das Rechnen der Reihe nach:
 * Jeder Knoten merkt sich sein Ergebnis zusammen mit einem Schlüssel aus Einstellungen + Eingangs-Schlüsseln – ändert sich
 * nichts davor, wird nicht neu gerechnet. Knoten verändern ihre Eingänge nie (immer erst kopieren).
 */
import { rustNow, rustOnly } from "../wasm/rustNow.ts";

export type PortType = "shapes" | "image" | "number";

/** need = ohne Leitung an diesem Eingang kommt nichts Sinnvolles heraus (Hinweis am Knoten) */
export interface PortDef { name: string; type: PortType; need?: boolean }

/** data = nicht sichtbar (z. B. übernommene Formen), button = Knopf ohne eigenen Wert, text = freier Text */
export type ParamKind = "number" | "select" | "check" | "button" | "data" | "text";

export interface ParamDef {
  key: string;
  kind: ParamKind;
  def: any;
  min?: number; max?: number; step?: number;
  /** Auswahl: Text über t(key); more = Liste, die das Fenster anhängt (nodeDefs.ts, optionList) */
  options?: { value: string; key: string }[];
  more?: "layers" | "fonts";
  /** Zahl lässt sich auch über einen Eingang (Typ number) setzen */
  port?: boolean;
  /** Beschriftung: Schlüssel für t() – fehlt er, gilt "ng.p.<key>" */
  label?: string;
}

export interface RunCtx {
  node: GraphNode;
  /** Hinweis am Knoten (Schlüssel für t()) */
  warn: (key: string, vars?: Record<string, any>) => void;
}

export interface NodeDef {
  type: string;
  cat: "source" | "gen" | "shape" | "image" | "number" | "output";
  icon: string;
  inputs: PortDef[];
  outputs: PortDef[];
  params: ParamDef[];
  /** manche Einstellungen sind nicht immer zu sehen (nodeDefs.ts, shownParams) */
  anyWhen?: boolean;
  /** Quelle, die sich von außen ändern kann (Formen auf dem Bett): Schlüssel aus dem aktuellen Stand */
  sourceKey?: (p: Record<string, any>) => string;
  run: (inp: Record<string, any>, p: Record<string, any>, ctx: RunCtx) => Record<string, any> | Promise<Record<string, any>>;
}

export interface GraphNode { id: string; type: string; x: number; y: number; params: Record<string, any> }
export interface GraphLink { from: string; out: string; to: string; inp: string }
export interface Graph { nodes: GraphNode[]; links: GraphLink[] }

export interface NodeResult { key: string; out: Record<string, any>; warn?: { key: string; vars?: Record<string, any> }; error?: string; ms: number }

const defs = new Map<string, NodeDef>();
export function registerNode(d: NodeDef) { defs.set(d.type, d); }
export function nodeDef(type: string): NodeDef | undefined { return defs.get(type); }
export function allNodeDefs(): NodeDef[] { return [...defs.values()]; }

export function newNodeId(): string { return "n" + Math.random().toString(36).slice(2, 9); }

/** Neuer Knoten mit Standard-Einstellungen */
export function createNode(type: string, x: number, y: number): GraphNode | null {
  const d = defs.get(type);
  if (!d) return null;
  const params: Record<string, any> = {};
  for (const p of d.params) if (p.kind !== "button") params[p.key] = structuredClone(p.def);
  return { id: newNodeId(), type, x, y, params };
}

// ---------------------------------------------------------------------
// Regeln (nur Rust; ohne Antwort ein Fehler – am Graphen ändert sich dann nichts)
// ---------------------------------------------------------------------

const ask = <T>(op: string, args: Record<string, unknown>): T => rustOnly<T>("node_rules", { op, ...args }, "node_rules " + op);
const lean = (n: GraphNode) => ({ id: n.id, type: n.type });
/** der Graph ohne Einstellungen (die können große Bilder enthalten) */
const leanGraph = (g: Graph) => ({ nodes: g.nodes.map(lean), links: g.links });

/** Regel, die Leitungen ändert: bei ok gelten die neuen */
function wire(g: Graph, op: string, args: Record<string, unknown>): { ok: boolean; moved?: string | null } {
  const r = ask<{ ok: boolean; moved?: string | null; links: GraphLink[] }>(op, { g: leanGraph(g), ...args });
  if (r.ok) g.links = r.links;
  return r;
}

/** Würde die Leitung from → to einen Kreis schließen? */
export const makesCycle = (g: Graph, from: string, to: string): boolean => ask("cycle", { g: leanGraph(g), from, to });

/** Leitung setzen (ersetzt eine alte am selben Eingang). false = Typ passt nicht oder Kreis */
export const connect = (g: Graph, from: string, out: string, to: string, inp: string): boolean => wire(g, "connect", { from, out, to, inp }).ok;

/** Erster freier Eingang von `to`, der zum Ausgang passt (sonst der erste passende, auch wenn er belegt ist) */
export const fittingInput = (g: Graph, from: string, out: string, to: string): string | null =>
  ask<{ inp: string | null }>("fitting", { g: leanGraph(g), from, out, to }).inp;

/**
 * Neuen Knoten (schon in g.nodes) hinter einen vorhandenen hängen, wenn es geht zwischen ihn und das, was bisher folgte.
 * null = passt nicht, sonst { moved } = Knoten, der jetzt hinter dem neuen hängt (oder null).
 */
export function attachAfter(g: Graph, after: string, node: GraphNode): { moved: string | null } | null {
  const r = wire(g, "after", { id: after, node: lean(node) });
  return r.ok ? { moved: r.moved ?? null } : null;
}

/** Neuen Knoten vor einen vorhandenen hängen (z. B. Rechteck → freier Eingang „Formen“ der Ausgabe) */
export const attachBefore = (g: Graph, before: string, node: GraphNode): boolean => wire(g, "before", { id: before, node: lean(node) }).ok;

/** Alle Knoten, die (über Leitungen) hinter diesem hängen – der Knoten selbst zählt mit */
export const downstream = (g: Graph, id: string): Set<string> => new Set(ask<string[]>("downstream", { g: leanGraph(g), id }));

/** Eingänge, an denen noch eine Leitung fehlt (leer = nichts zu melden) */
export const missingInputs = (g: Graph, n: GraphNode): string[] => ask("missing", { g: leanGraph(g), node: lean(n) });

/** Mitgelieferte Vorlage (src-wasm/nodedefs.rs) als neuer Graph; "start" = Quelle → Ausgabe */
export const recipeGraph = (id: string): Graph => ask("recipe", { id, ids: Array.from({ length: 12 }, newNodeId) });

// ---------------------------------------------------------------------
// Knoten kopieren
// ---------------------------------------------------------------------

/** Kopie eines Knotens (ohne Leitungen), etwas versetzt */
export function cloneNode(n: GraphNode): GraphNode {
  return { ...n, params: paramsCopy(n), id: newNodeId(), x: n.x + 30, y: n.y + 30 };
}

/** Einstellungen kopieren; große übernommene Daten (kind "data") bleiben dieselbe Liste – sie werden nie verändert */
function paramsCopy(n: GraphNode): Record<string, any> {
  const d = defs.get(n.type), out: Record<string, any> = {};
  for (const [k, v] of Object.entries(n.params)) {
    out[k] = d?.params.find(p => p.key === k)?.kind === "data" ? v : v && typeof v === "object" ? structuredClone(v) : v;
  }
  return out;
}

// ---------------------------------------------------------------------
// Rückgängig / Wiederholen
// ---------------------------------------------------------------------

type Snap = { nodes: GraphNode[]; links: GraphLink[] };
const snap = (g: Graph): Snap => ({ nodes: g.nodes.map(n => ({ ...n, params: paramsCopy(n) })), links: g.links.map(l => ({ ...l })) });

/**
 * Merkt sich Stände des Graphen. mark() VOR einer Änderung aufrufen; mit gleichem `tag` kurz hintereinander
 * (z. B. Tippen in einem Feld) zählt nur der erste Aufruf.
 */
export class GraphHistory {
  private undoList: Snap[] = [];
  private redoList: Snap[] = [];
  private lastTag = "";
  private lastAt = 0;
  private max: number;
  constructor(max = 60) { this.max = max; }

  mark(g: Graph, tag = "", now = Date.now()) {
    if (tag && tag === this.lastTag && now - this.lastAt < 1200) { this.lastAt = now; return; }
    this.lastTag = tag; this.lastAt = now;
    this.undoList.push(snap(g));
    if (this.undoList.length > this.max) this.undoList.shift();
    this.redoList = [];
  }
  canUndo() { return this.undoList.length > 0; }
  canRedo() { return this.redoList.length > 0; }
  undo(g: Graph): boolean { return this.swap(g, this.undoList, this.redoList); }
  redo(g: Graph): boolean { return this.swap(g, this.redoList, this.undoList); }

  private swap(g: Graph, from: Snap[], to: Snap[]): boolean {
    const s = from.pop();
    if (!s) return false;
    to.push(snap(g));
    g.nodes = s.nodes; g.links = s.links;
    this.lastTag = "";
    return true;
  }
}

export function removeNode(g: Graph, id: string) {
  g.nodes = g.nodes.filter(n => n.id !== id);
  g.links = g.links.filter(l => l.from !== id && l.to !== id);
}

/** Leerer Wert je Typ (offener Eingang) */
function empty(t: PortType): any { return t === "shapes" ? [] : t === "image" ? null : undefined; }

/**
 * Den ganzen Graphen rechnen. cache wird von Aufruf zu Aufruf weitergegeben (Knoten-ID → Ergebnis).
 * Ein Fehler in einem Knoten hält den Rest nicht auf – dahinter kommen dann leere Werte an.
 */
export async function evaluate(g: Graph, cache: Map<string, NodeResult>): Promise<Map<string, NodeResult>> {
  const res = new Map<string, NodeResult>(), nodes = [...g.nodes];
  // Rust: Reihenfolge, je Eingang die Leitung daran, und welche Eingänge eine Einstellung ersetzen
  type Step = { node: number; inputs: { name: string; type: PortType; from?: string; out?: string }[]; ports: string[] };
  for (const step of ask<Step[]>("plan", { g: leanGraph(g) })) {
    const n = nodes[step.node], d = defs.get(n.type);
    if (!d) continue;
    const inp: Record<string, any> = {};
    const keys: string[] = [];
    for (const p of step.inputs) {
      const src = p.from === undefined ? undefined : res.get(p.from);
      inp[p.name] = src && !src.error ? src.out[p.out!] ?? empty(p.type) : empty(p.type);
      keys.push(src ? `${p.from}.${p.out}:${src.key}` : "-");
    }
    // Zahlen-Eingänge ersetzen die Einstellung
    const params = { ...n.params };
    for (const k of step.ports) if (Number.isFinite(inp[k])) params[k] = inp[k];
    const key = hash(JSON.stringify([n.type, params, keys, d.sourceKey ? d.sourceKey(params) : ""]));
    const old = cache.get(n.id);
    if (old && old.key === key) { res.set(n.id, old); continue; }
    let warn: NodeResult["warn"];
    const t0 = performance.now();
    try {
      const out = await d.run(inp, params, { node: n, warn: (k, v) => { warn = { key: k, vars: v }; } });
      res.set(n.id, { key, out, warn, ms: performance.now() - t0 });
    } catch (e: any) {
      res.set(n.id, { key, out: {}, error: String(e?.message || e), ms: performance.now() - t0 });
    }
  }
  cache.clear();
  for (const [k, v] of res) cache.set(k, v);
  return res;
}

/** Kurzer Schlüssel aus einem langen Text (FNV-1a, zwei Varianten für weniger Zufallstreffer) */
function hash(s: string): string {
  let a = 0x811c9dc5, b = 0x01000193 ^ s.length;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    a = Math.imul(a ^ c, 0x01000193);
    b = Math.imul(b ^ c, 0x5bd1e995);
  }
  return (a >>> 0).toString(36) + (b >>> 0).toString(36);
}

/**
 * Gespeicherten Graphen prüfen (unbekannte Knoten und kaputte Leitungen fallen weg). Übernommene Formen (kind "data")
 * gehen nicht durch Rust – sie können große Bilder enthalten; dort steht nur, zu welchem Knoten der Datei sie gehören.
 */
export function sanitizeGraph(x: any): Graph {
  const list: any[] = Array.isArray(x?.nodes) ? x.nodes : [];
  const data = (type: string) => (defs.get(type)?.params ?? []).filter(p => p.kind === "data").map(p => p.key);
  const nodes = list.map((n, from) => {
    const big = data(n?.type).filter(k => typeof n.params?.[k] === "object");
    return big.length ? { ...n, params: { ...n.params, ...Object.fromEntries(big.map(k => [k, { from }])) } } : n;
  });
  // halbe Sonderzeichen (kann JSON, aber nicht Rust) vorher ersetzen
  const g = rustNow<Graph>("node_rules", { op: "sanitize", x: { nodes, links: x?.links } }, (_k, v) => typeof v === "string" ? v.replace(/[\ud800-\udfff]/gu, "\ufffd") : v);
  if (!g) throw new Error("node_rules sanitize: no answer from Rust (WebAssembly)");
  for (const n of g.nodes) for (const k of data(n.type)) {
    if (Number.isInteger(n.params[k]?.from)) n.params[k] = structuredClone(list[n.params[k].from].params[k]);
  }
  return g;
}
