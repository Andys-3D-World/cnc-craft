/**
 * KNOTEN für den Knotengraph – was jeder Knoten heißt, welche Ein- und Ausgänge und Einstellungen er hat.
 * Gerechnet wird in Rust (nodeRust.ts → src-tauri/src/nodegraph.rs); eine eigene `run`-Funktion haben nur Knoten, die
 * Rust nicht allein kann: Verschachteln und Text in Umriss-Schriften (Zeichenfläche) und die Ausgabe (reicht nur weiter).
 * Alle Knoten arbeiten auf Kopien, die Eingänge bleiben unverändert.
 * Texte: Name t("ng.n.<typ>"), Ein-/Ausgänge t("ng.port.<name>"), Einstellungen t("ng.p.<key>").
 */
import { registerNode, NodeDef } from "./graph";
import { nestShapes, NestOptions } from "../editor/nest";
import { getLayers } from "../laserLayers";
import { app } from "../editor/editorState";
import { t } from "../i18n/i18n";
import { RASTER_METHODS, CELL_METHODS } from "../raster/dither";
import { num, fresh } from "./nodeUtil";
import { runInRust, type NodeSpec } from "./nodeRust";
import { MORE_NODES } from "./moreNodes";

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

// ---------------------------------------------------------------------
// Quellen
// ---------------------------------------------------------------------

const defs: NodeSpec[] = [
  {
    type: "source", cat: "source", icon: "📥",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }, { name: "image", type: "image" }],
    // shapes = übernommene Formen (Kopien), take = Knopf „Auswahl übernehmen“ (Editor füllt shapes).
    // live: stattdessen die Formen mit denselben IDs, wie sie gerade auf dem Bett liegen (fehlen sie, gilt die Kopie)
    params: [{ key: "take", kind: "button", def: null }, { key: "live", kind: "check", def: false }, { key: "shapes", kind: "data", def: [] }],
    sourceKey: p => p.live ? signature(liveShapes(p)) : "",
    forRust: p => p.live ? { ...p, shapes: liveShapes(p) } : p
  },
  {
    type: "rect", cat: "source", icon: "▭",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "w", kind: "number", def: 80, min: 0.1, step: 1, port: true },
      { key: "h", kind: "number", def: 50, min: 0.1, step: 1, port: true },
      { key: "r", kind: "number", def: 0, min: 0, step: 0.5, port: true }
    ]
  },
  {
    type: "circle", cat: "source", icon: "◯",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [{ key: "d", kind: "number", def: 50, min: 0.1, step: 1, port: true }]
  },
  {
    type: "polygon", cat: "source", icon: "⬡",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "sides", kind: "number", def: 6, min: 3, max: 64, step: 1, port: true },
      { key: "d", kind: "number", def: 50, min: 0.1, step: 1, port: true }
    ]
  },

  // -------------------------------------------------------------------
  // Zahlen
  // -------------------------------------------------------------------
  {
    type: "number", cat: "number", icon: "#",
    inputs: [], outputs: [{ name: "value", type: "number" }],
    params: [{ key: "value", kind: "number", def: 10, step: 1 }]
  },
  {
    type: "math", cat: "number", icon: "±",
    inputs: [], outputs: [{ name: "value", type: "number" }],
    params: [
      { key: "a", kind: "number", def: 10, step: 1, port: true },
      { key: "op", kind: "select", def: "add", options: ["add", "sub", "mul", "div", "min", "max"] },
      { key: "b", kind: "number", def: 2, step: 1, port: true }
    ]
  },

  // -------------------------------------------------------------------
  // Formen bearbeiten
  // -------------------------------------------------------------------
  {
    type: "transform", cat: "shape", icon: "✥",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "dx", kind: "number", def: 0, step: 1, port: true },
      { key: "dy", kind: "number", def: 0, step: 1, port: true },
      { key: "angle", kind: "number", def: 0, step: 15, port: true },
      { key: "scale", kind: "number", def: 100, min: 1, step: 5, port: true },
      { key: "mirror", kind: "select", def: "none", options: ["none", "h", "v"] }
    ]
  },
  {
    type: "place", cat: "shape", icon: "⌖",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    // an eine feste Stelle schieben: Ecke unten links (oder Mitte) auf x/y
    params: [
      { key: "x", kind: "number", def: 10, step: 1, port: true },
      { key: "y", kind: "number", def: 10, step: 1, port: true },
      { key: "anchor", kind: "select", def: "bl", options: ["bl", "c"] }
    ]
  },
  {
    type: "offset", cat: "shape", icon: "⧉",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "dist", kind: "number", def: 2, min: 0.01, step: 0.5, port: true },
      { key: "dir", kind: "select", def: "out", options: ["out", "in", "both"] },
      { key: "keep", kind: "check", def: false }
    ]
  },
  {
    type: "boolean", cat: "shape", icon: "◑",
    inputs: [{ name: "a", type: "shapes" }, { name: "b", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [{ key: "op", kind: "select", def: "union", options: ["union", "subtract", "intersect", "xor"] }]
  },
  {
    type: "fillet", cat: "shape", icon: "◜",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "r", kind: "number", def: 3, min: 0.01, step: 0.5, port: true },
      { key: "chamfer", kind: "check", def: false }
    ]
  },
  {
    type: "array", cat: "shape", icon: "⊞",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "cols", kind: "number", def: 3, min: 1, max: 100, step: 1, port: true },
      { key: "rows", kind: "number", def: 2, min: 1, max: 100, step: 1, port: true },
      { key: "gapX", kind: "number", def: 5, step: 0.5, port: true },
      { key: "gapY", kind: "number", def: 5, step: 0.5, port: true }
    ]
  },
  {
    type: "pattern", cat: "shape", icon: "▦",
    inputs: [{ name: "area", type: "shapes" }, { name: "motif", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "gapX", kind: "number", def: 3, min: 0, step: 0.5, port: true },
      { key: "gapY", kind: "number", def: 3, min: 0, step: 0.5, port: true },
      { key: "brick", kind: "check", def: false },
      { key: "clip", kind: "check", def: false }
    ]
  },
  {
    type: "nest", cat: "shape", icon: "🧩",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "gap", kind: "number", def: 3, min: 0, step: 0.5, port: true },
      { key: "margin", kind: "number", def: 5, min: 0, step: 0.5, port: true },
      { key: "rotate", kind: "select", def: "90", options: ["none", "90", "45", "auto"] },
      { key: "holes", kind: "check", def: true }
    ],
    run: (i, p, ctx) => {
      const list = fresh(i.shapes);
      if (!list.length) return { shapes: [] };
      const o: NestOptions = { gapMm: Math.max(0, num(p.gap)), marginMm: Math.max(0, num(p.margin)), rotate: p.rotate, holes: !!p.holes, anchor: "bl", dir: "right", ignoreBed: true };
      const r = nestShapes(o, list);
      if (r.failed) ctx.warn("ng.w.nestFailed", { n: r.failed });
      return { shapes: list };
    }
  },
  {
    type: "tiles", cat: "shape", icon: "▤",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    // Die Kacheln liegen etwas auseinander (Vorschau). Mit toBeds bekommt jede ngBed = Nummer (0, 1, 2 …) und
    // ngShift = so weit wird sie beim Übernehmen zurückgeschoben (Kachel-Ecke an den Nullpunkt, eigenes Bett)
    params: [
      { key: "w", kind: "number", def: 300, min: 1, step: 10, port: true },
      { key: "h", kind: "number", def: 300, min: 1, step: 10, port: true },
      { key: "toBeds", kind: "check", def: true }
    ]
  },
  {
    type: "layer", cat: "shape", icon: "🎨",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "laser", kind: "select", def: "", options: () => [{ value: "", label: t("ng.keep") }, ...getLayers().map(l => ({ value: l.id, label: l.name }))] },
      { key: "mode", kind: "select", def: "", options: () => [{ value: "", label: t("ng.keep") },
        ...[["outside", "mode.part"], ["inside", "mode.hole"], ["on-line", "mode.engrave"], ["pocket", "mode.pocket"]].map(([v, k]) => ({ value: v, label: t(k) }))] },
      { key: "depth", kind: "number", def: 0, step: 0.5 }
    ]
  },
  {
    type: "merge", cat: "shape", icon: "⊕",
    inputs: [{ name: "a", type: "shapes" }, { name: "b", type: "shapes" }, { name: "c", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: []
  },

  // -------------------------------------------------------------------
  // Bild
  // -------------------------------------------------------------------
  {
    type: "bgRemove", cat: "image", icon: "✂",
    inputs: [{ name: "image", type: "image" }], outputs: [{ name: "image", type: "image" }],
    params: [{ key: "tol", kind: "number", def: 25, min: 0, max: 100, step: 1, port: true }]
  },
  {
    type: "curve", cat: "image", icon: "〜",
    inputs: [{ name: "image", type: "image" }], outputs: [{ name: "image", type: "image" }],
    // Bildkurve aus drei Reglern: Tiefen / Mitten / Lichter verschieben (−50 … 50)
    params: [
      { key: "shadows", kind: "number", def: 0, min: -50, max: 50, step: 5, port: true },
      { key: "mids", kind: "number", def: 0, min: -50, max: 50, step: 5, port: true },
      { key: "lights", kind: "number", def: 0, min: -50, max: 50, step: 5, port: true }
    ]
  },
  {
    type: "adjust", cat: "image", icon: "◐",
    inputs: [{ name: "image", type: "image" }], outputs: [{ name: "image", type: "image" }],
    params: [
      { key: "brightness", kind: "number", def: 0, min: -100, max: 100, step: 5, port: true },
      { key: "contrast", kind: "number", def: 0, min: -100, max: 100, step: 5, port: true },
      { key: "gamma", kind: "number", def: 1, min: 0.3, max: 3, step: 0.1, port: true },
      { key: "sharpen", kind: "number", def: 0, min: 0, max: 100, step: 5, port: true },
      { key: "invert", kind: "check", def: false }
    ]
  },
  {
    type: "engrave", cat: "image", icon: "▒",
    inputs: [{ name: "image", type: "image" }], outputs: [{ name: "image", type: "image" }],
    params: [
      { key: "method", kind: "select", def: "jarvis", options: () => RASTER_METHODS.map(m => ({ value: m, label: t("eng.m." + m) })) },
      { key: "interval", kind: "number", def: 0.1, min: 0.02, max: 2, step: 0.01, port: true },
      { key: "threshold", kind: "number", def: 50, min: 0, max: 100, step: 5, when: p => p.method === "threshold" },
      { key: "cell", kind: "number", def: 6, min: 2, max: 40, step: 1, when: p => CELL_METHODS.includes(p.method) },
      { key: "angle", kind: "number", def: 0, min: -90, max: 90, step: 15, when: p => CELL_METHODS.includes(p.method) }
    ]
  },
  {
    type: "imgSize", cat: "image", icon: "⤢",
    inputs: [{ name: "image", type: "image" }], outputs: [{ name: "image", type: "image" }],
    // Breite in mm (Höhe passt sich an), Ecke unten links auf x/y
    params: [
      { key: "w", kind: "number", def: 100, min: 1, step: 5, port: true },
      { key: "x", kind: "number", def: 10, step: 1, port: true },
      { key: "y", kind: "number", def: 10, step: 1, port: true }
    ]
  },
  {
    type: "mask", cat: "image", icon: "◎",
    inputs: [{ name: "image", type: "image" }, { name: "shapes", type: "shapes" }], outputs: [{ name: "image", type: "image" }],
    params: []
  },

  // -------------------------------------------------------------------
  // Ausgabe
  // -------------------------------------------------------------------
  {
    type: "output", cat: "output", icon: "📤",
    inputs: [{ name: "shapes", type: "shapes" }, { name: "image", type: "image" }], outputs: [],
    // removeSrc: beim Übernehmen die Originale der Quell-Knoten vom Bett nehmen
    params: [{ key: "removeSrc", kind: "check", def: false }],
    run: i => ({ shapes: i.shapes, image: i.image })
  }
];

let done = false;
export function registerAllNodes() {
  if (done) return;
  done = true;
  // Reihenfolge = Reihenfolge in der Knoten-Liste: die Ausgabe bleibt der letzte Knoten
  const out = defs.filter(d => d.cat === "output");
  [...defs.filter(d => d.cat !== "output"), ...MORE_NODES, ...out].forEach(d => registerNode({ ...d, run: d.run ?? ((i, p, ctx) => runInRust(d, i, p, ctx)) }));
}

/** Reihenfolge der Gruppen in der Knoten-Liste */
export const NODE_CATS: NodeDef["cat"][] = ["source", "gen", "shape", "image", "number", "output"];
