/**
 * KNOTENGRAPH SPEICHERN: der aktuelle Graph (gehört zum Projekt), eigene Vorlagen und Vorlagen-Dateien
 *
 *  - Projekt (.cncc): Feld `nodeGraph` – mit den übernommenen Formen der Quell-Knoten
 *  - zwischendurch: localStorage cnc_craft_nodegraph (bleibt bis zum nächsten Öffnen/Neustart)
 *  - Vorlagen (eigene in localStorage cnc_craft_nodegraph_tpl, Dateien *.cncgraph): nur der Ablauf –
 *    übernommene Formen werden weggelassen, damit Vorlagen klein bleiben und zu jedem Motiv passen
 */
import { Graph, recipeGraph, sanitizeGraph } from "./graph";
import { registerAllNodes } from "./nodeDefs";

const KEY = "cnc_craft_nodegraph";
const TPL_KEY = "cnc_craft_nodegraph_tpl";
export const GRAPH_FILE_FORMAT = "cnc-craft-nodegraph";

let graph: Graph | null = null;
/** Graph eines Projekts, den Rust (noch) nicht prüfen konnte: geht beim Speichern unverändert zurück in die Datei */
let unread: any;

/** Startpunkt: Quelle → Ausgabe */
export function defaultGraph(): Graph {
  registerAllNodes();
  return recipeGraph("start");
}

/** gemerkter Graph, noch ungeprüft */
function stored(): any {
  if (unread !== undefined) return unread;
  try { return JSON.parse(localStorage.getItem(KEY) || "null"); } catch { return null; } // beschädigt: neu anfangen
}

export function currentGraph(): Graph {
  if (graph) return graph;
  registerAllNodes();
  const g = sanitizeGraph(stored());
  graph = g.nodes.length ? g : defaultGraph();
  return graph;
}

/** Graph ersetzen (Projekt geöffnet, Vorlage geladen) */
export function setGraph(g: Graph) {
  graph = g;
  unread = undefined;
  rememberGraph();
}

export function rememberGraph() {
  try { localStorage.setItem(KEY, JSON.stringify(graph)); } catch { /* zu groß (Bilder) – bleibt dann nur im Speicher */ }
}

/** Ist das nur der leere Startpunkt (dann nicht ins Projekt schreiben)? */
function isDefault(g: Graph): boolean {
  return g.nodes.length <= 2 && g.nodes.every(n => (n.type === "source" && !(n.params.shapes || []).length) || n.type === "output");
}

/** Fürs Projekt: der Graph oder undefined, wenn nichts gebaut wurde */
export function graphForProject(): Graph | undefined {
  let g: Graph;
  try { g = currentGraph(); } catch (e) { console.warn("node graph:", e); return stored() ?? undefined; } // Speichern muss immer gehen
  return isDefault(g) ? undefined : g;
}

/** Aus dem Projekt: ohne Graph → wieder der leere Startpunkt (der Graph gehört zum Projekt) */
export function loadProjectGraph(x: any) {
  try {
    registerAllNodes();
    const g = sanitizeGraph(x);
    setGraph(g.nodes.length ? g : defaultGraph());
  } catch (e) {
    console.warn("node graph:", e);
    graph = null;
    unread = x ?? null;
  }
}

/** Kopie ohne übernommene Formen (für Vorlagen) */
export function recipeOf(g: Graph): Graph {
  return JSON.parse(JSON.stringify({ ...g, nodes: g.nodes.map(n => n.type === "source" ? { ...n, params: { ...n.params, shapes: [] } } : n) }));
}

// ---------------------------------------------------------------------
// Eigene Vorlagen
// ---------------------------------------------------------------------

export interface Recipe { name: string; graph: Graph }

export function ownRecipes(): Recipe[] {
  let list: any;
  try { list = JSON.parse(localStorage.getItem(TPL_KEY) || "[]"); } catch { return []; }
  if (!Array.isArray(list)) return [];
  registerAllNodes(); // ohne Rust ein Fehler – sonst würde saveRecipe die alten Vorlagen überschreiben
  return list.filter(r => r && typeof r.name === "string").map(r => ({ name: r.name.slice(0, 80), graph: sanitizeGraph(r.graph) }));
}

function writeRecipes(list: Recipe[]): boolean {
  try { localStorage.setItem(TPL_KEY, JSON.stringify(list)); return true; } catch { return false; }
}

/** Gleicher Name ersetzt die alte Vorlage */
export function saveRecipe(name: string, g: Graph): boolean {
  const list = ownRecipes().filter(r => r.name !== name);
  list.push({ name: name.slice(0, 80), graph: recipeOf(g) });
  list.sort((a, b) => a.name.localeCompare(b.name));
  return writeRecipes(list);
}

export function deleteRecipe(name: string) {
  writeRecipes(ownRecipes().filter(r => r.name !== name));
}

// ---------------------------------------------------------------------
// Vorlagen-Datei
// ---------------------------------------------------------------------

export function recipeFileText(name: string, g: Graph): string {
  return JSON.stringify({ format: GRAPH_FILE_FORMAT, version: 1, name: name.slice(0, 80), graph: recipeOf(g) }, null, 1);
}

/** Datei lesen; null = keine (gültige) Vorlagen-Datei */
export function parseRecipeFile(text: string): Recipe | null {
  registerAllNodes();
  let d: any;
  try { d = JSON.parse(text); } catch { return null; }
  if (d?.format !== GRAPH_FILE_FORMAT || !d.graph) return null;
  const g = sanitizeGraph(d.graph);
  if (!g.nodes.length) return null;
  return { name: typeof d.name === "string" ? d.name.slice(0, 80) : "", graph: g };
}
