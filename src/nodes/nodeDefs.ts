/**
 * KNOTEN für den Knotengraph. Was es an Knoten gibt – Name, Ein-/Ausgänge, Einstellungen – steht in Rust
 * (src-wasm/nodedefs.rs), gerechnet wird auch dort (nodeRust.ts → src-tauri/src/nodegraph.rs). Hier nur, was allein das
 * Fenster kann: Verschachteln und Text in Umriss-Schriften (Zeichenfläche), die Formen auf dem Bett (Quelle „live“),
 * die Listen der Laser-Ebenen und Schriften. Alle Knoten arbeiten auf Kopien, die Eingänge bleiben unverändert.
 */
import { registerNode, nodeDef, type GraphNode, type NodeDef, type ParamDef } from "./graph";
import { nestShapes, NestOptions } from "../editor/nest";
import { bundledFonts, FALLBACK_FONT, SINGLE_LINE_FONT } from "../editor/fonts";
import { getLayers } from "../laserLayers";
import { app } from "../editor/editorState";
import { t } from "../i18n/i18n";
import { num, fresh, toOrigin } from "./nodeUtil";
import { runInRust, type NodeSpec } from "./nodeRust";
import { rustOnly } from "../wasm/rustNow";

export { fresh };

/** Quelle „live“: aktuelle Formen auf dem Bett mit den IDs der Kopie (fehlende: die Kopie) */
function liveShapes(p: Record<string, any>): any[] {
  const saved: any[] = Array.isArray(p.shapes) ? p.shapes : [];
  const onBed = new Map<string, any>((app().shapes || []).map((s: any) => [s.id, s]));
  return saved.map(s => onBed.get(s.id) || s);
}

/** Kurzer Stand einer Formen-Liste (Bild-Adresse nur über Länge + Ende, die ist sehr lang) */
function signature(list: any[]): string {
  return JSON.stringify(list.map(s => s.type === "image" ? { ...s, img: { ...s.img, src: s.img?.src?.length + ":" + String(s.img?.src).slice(-32) } } : s));
}

/** Was das Fenster zu einzelnen Knoten beisteuert */
const WINDOW: Record<string, Partial<NodeSpec>> = {
  source: {
    sourceKey: p => p.live ? signature(liveShapes(p)) : "",
    forRust: p => p.live ? { ...p, shapes: liveShapes(p) } : p
  },
  nest: {
    run: (i, p, ctx) => {
      const list = fresh(i.shapes);
      if (!list.length) return { shapes: [] };
      const o: NestOptions = { gapMm: Math.max(0, num(p.gap)), marginMm: Math.max(0, num(p.margin)), rotate: p.rotate, holes: !!p.holes, anchor: "bl", dir: "right", ignoreBed: true };
      const r = nestShapes(o, list);
      if (r.failed) ctx.warn("ng.w.nestFailed", { n: r.failed });
      return { shapes: list };
    }
  },
  text: {
    run: async (i, p, ctx) => {
      const text = String(p.text ?? "");
      if (!text.trim()) { ctx.warn("ng.w.noText"); return { shapes: [] }; }
      if (p.font === SINGLE_LINE_FONT) return runInRust(nodeDef("text")!, i, p, ctx);
      // erst hier laden: das Text-Werkzeug braucht die Oberfläche (Schriften, Zeichenfläche)
      const tt = await import("../editor/textTool");
      const font = bundledFonts().some(b => b.family === p.font) ? p.font : FALLBACK_FONT;
      const params = { ...tt.TEXT_DEFAULTS, text, font, heightMm: Math.max(0.5, num(p.size, 20)), bold: !!p.bold, letterSpacing: num(p.spacing) };
      const r = await tt.traceTextWithFont(params);
      if (r.missing) ctx.warn("text.fontMissingShort");
      return { shapes: toOrigin(tt.textShapes(params, r.traced, 0, 0, null)) };
    }
  },
  output: { run: i => ({ shapes: i.shapes, image: i.image }) }
};

/** mitgelieferte Vorlagen: Name t("ng.tpl.<id>"), Beschreibung t("ng.tpl.<id>.d"); der Graph: recipeGraph(id) */
export let RECIPES: { id: string; icon: string }[] = [];

let done = false;
/** Knoten aus Rust holen (einmal); ohne Antwort ein Fehler */
export function registerAllNodes() {
  if (done) return;
  const r = rustOnly<{ defs: Omit<NodeDef, "run">[]; recipes: typeof RECIPES }>("node_defs", {});
  for (const d of r.defs) {
    const spec: NodeSpec = { ...d, ...WINDOW[d.type] };
    registerNode({ ...spec, run: spec.run ?? ((i, p, ctx) => runInRust(spec, i, p, ctx)) });
  }
  RECIPES = r.recipes;
  done = true;
}

/** Auswahl einer Einstellung, fertig beschriftet */
export function optionList(p: ParamDef): { value: string; label: string }[] {
  const list = (p.options ?? []).map(o => ({ value: o.value, label: t(o.key) }));
  if (p.more === "layers") list.push(...getLayers().map(l => ({ value: l.id, label: l.name })));
  if (p.more === "fonts") list.push(...bundledFonts().map(b => ({ value: b.family, label: b.family })));
  return list;
}

/** Einstellungen eines Knotens, die gerade zu sehen sind */
export function shownParams(n: GraphNode): string[] {
  const params = { ...n.params };
  for (const p of nodeDef(n.type)?.params ?? []) if (p.kind === "data") delete params[p.key];
  return rustOnly("node_defs", { shown: n.type, params });
}

/** Reihenfolge der Gruppen in der Knoten-Liste */
export const NODE_CATS: NodeDef["cat"][] = ["source", "gen", "shape", "image", "number", "output"];
