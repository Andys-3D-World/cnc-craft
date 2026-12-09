/**
 * WEITERE KNOTEN – Bausteine für Funktionen, die nach dem ersten Knotengraph dazugekommen sind:
 * Generatoren (Text, Stern, Formen-Bibliothek, Zahnrad, Mandala, Puzzle, Lüftungsgitter, Biegemuster)
 * und Bearbeitungen (Kopien im Kreis, Kopien auf einem Pfad, Perforieren, Dogbones, Vereinfachen, Rahmen,
 * Filter, Größe messen).
 *
 * Wie in nodeDefs.ts: hier stehen nur Namen, Ein-/Ausgänge und Einstellungen, gerechnet wird in Rust.
 * Kein Knoten hier spricht mit der Maschine.
 */
import { runInRust, type NodeSpec } from "./nodeRust";
import { num, toOrigin } from "./nodeUtil";
import { MANDALA_EDGES, MANDALA_CENTERS, MOTIFS } from "../mandala";
import { PUZZLE_SHAPES } from "../puzzle";
import { VENT_PATTERNS } from "../vent";
import { HINGE_PATTERNS } from "../livingHinge";
import { BUNDLED, FALLBACK_FONT, SINGLE_LINE_FONT } from "../editor/fonts";
import { t } from "../i18n/i18n";

const opts = (list: readonly string[], prefix: string) => () => list.map(v => ({ value: v, label: t(prefix + v) }));

export const MORE_NODES: NodeSpec[] = [
  // -------------------------------------------------------------------
  // Quellen
  // -------------------------------------------------------------------
  {
    type: "text", cat: "source", icon: "🔤",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "text", kind: "text", def: "CNC Craft" },
      { key: "font", kind: "select", def: FALLBACK_FONT, label: "text.font", options: () => BUNDLED.map(b => ({ value: b.family, label: b.family })) },
      { key: "size", kind: "number", def: 20, min: 0.5, step: 1, port: true, label: "text.height" },
      { key: "bold", kind: "check", def: false, label: "text.bold" },
      { key: "spacing", kind: "number", def: 0, step: 0.1, port: true, label: "text.letterSpacing" }
    ],
    run: async (_i, p, ctx) => {
      const text = String(p.text ?? "");
      if (!text.trim()) { ctx.warn("ng.w.noText"); return { shapes: [] }; }
      if (p.font === SINGLE_LINE_FONT) return runInRust(MORE_NODES[0], _i, p, ctx);
      // erst hier laden: das Text-Werkzeug braucht die Oberfläche (Schriften, Zeichenfläche)
      const tt = await import("../editor/textTool");
      const font = BUNDLED.some(b => b.family === p.font) ? p.font : FALLBACK_FONT;
      const params = { ...tt.TEXT_DEFAULTS, text, font, heightMm: Math.max(0.5, num(p.size, 20)), bold: !!p.bold, letterSpacing: num(p.spacing) };
      const r = await tt.traceTextWithFont(params);
      if (r.missing) ctx.warn("text.fontMissingShort");
      return { shapes: toOrigin(tt.textShapes(params, r.traced, 0, 0, null)) };
    }
  },
  {
    type: "star", cat: "source", icon: "★",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "points", kind: "number", def: 5, min: 3, max: 64, step: 1, port: true },
      { key: "d", kind: "number", def: 60, min: 0.1, step: 1, port: true },
      { key: "inner", kind: "number", def: 45, min: 5, max: 100, step: 5, port: true }
    ]
  },
  {
    type: "libShape", cat: "source", icon: "🔷",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "shape", kind: "select", def: "heart", options: () => libList().map(s => ({ value: s.id, label: t("sl." + s.id) })) },
      { key: "size", kind: "number", def: 50, min: 1, step: 5, port: true, label: "ng.p.libSize" }
    ],
    // Rust bekommt die Pfad-Daten der gewählten Vorlage
    forRust: async p => ({ ...p, libD: (await loadLib()).find(x => x.id === p.shape)?.d ?? null })
  },

  // -------------------------------------------------------------------
  // Generatoren
  // -------------------------------------------------------------------
  {
    type: "gear", cat: "gen", icon: "⚙",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "teeth", kind: "number", def: 20, min: 6, max: 300, step: 1, port: true, label: "gear.teeth" },
      { key: "module", kind: "number", def: 2, min: 0.2, max: 20, step: 0.5, port: true, label: "gear.module" },
      { key: "bore", kind: "number", def: 6, min: 0, step: 1, port: true },
      { key: "holes", kind: "number", def: 0, min: 0, max: 12, step: 1, label: "gear.holes" }
    ]
  },
  {
    type: "mandala", cat: "gen", icon: "❂",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "d", kind: "number", def: 150, min: 20, step: 10, port: true },
      { key: "sym", kind: "number", def: 12, min: 4, max: 36, step: 1, port: true, label: "mand.n" },
      { key: "rings", kind: "number", def: 4, min: 1, max: 8, step: 1, port: true, label: "mand.rings" },
      { key: "web", kind: "number", def: 2, min: 0.3, step: 0.5, label: "mand.web" },
      { key: "motif", kind: "select", def: "mixed", label: "mand.motif", options: opts(["mixed", ...MOTIFS], "mand.motif.") },
      { key: "edge", kind: "select", def: "petals", label: "mand.edge", options: opts(MANDALA_EDGES, "mand.edge.") },
      { key: "center", kind: "select", def: "flower", label: "mand.center", options: opts(MANDALA_CENTERS, "mand.center.") },
      { key: "seed", kind: "number", def: 1, min: 1, step: 1, port: true }
    ]
  },
  {
    type: "puzzle", cat: "gen", icon: "🧩",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "w", kind: "number", def: 200, min: 20, step: 10, port: true },
      { key: "h", kind: "number", def: 150, min: 20, step: 10, port: true },
      { key: "cols", kind: "number", def: 6, min: 1, max: 40, step: 1, port: true },
      { key: "rows", kind: "number", def: 4, min: 1, max: 40, step: 1, port: true },
      { key: "outline", kind: "select", def: "rect", label: "pz.shape", options: opts(PUZZLE_SHAPES, "pz.shape.") },
      { key: "seed", kind: "number", def: 1, min: 1, step: 1, port: true }
    ]
  },
  {
    type: "vent", cat: "gen", icon: "▦",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "w", kind: "number", def: 120, min: 10, step: 5, port: true },
      { key: "h", kind: "number", def: 80, min: 10, step: 5, port: true },
      { key: "holePattern", kind: "select", def: "hex", label: "vent.pattern", options: opts(VENT_PATTERNS, "vent.pattern.") },
      { key: "hole", kind: "number", def: 6, min: 0.5, step: 0.5, port: true },
      { key: "web", kind: "number", def: 1.5, min: 0.3, step: 0.5, label: "mand.web" },
      { key: "margin", kind: "number", def: 6, min: 0, step: 1 },
      { key: "plate", kind: "check", def: true, label: "vent.plate" }
    ]
  },
  {
    type: "hinge", cat: "gen", icon: "〰",
    inputs: [], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "w", kind: "number", def: 200, min: 10, step: 10, port: true },
      { key: "h", kind: "number", def: 100, min: 10, step: 10, port: true },
      { key: "zone", kind: "number", def: 60, min: 5, step: 5, port: true },
      { key: "cuts", kind: "select", def: "lines", label: "hinge.pattern", options: opts(HINGE_PATTERNS, "hinge.pattern.") },
      { key: "thick", kind: "number", def: 3, min: 0.5, step: 0.5, port: true },
      { key: "plate", kind: "check", def: true, label: "hinge.panel" }
    ]
  },

  // -------------------------------------------------------------------
  // Formen bearbeiten
  // -------------------------------------------------------------------
  {
    type: "polar", cat: "shape", icon: "✺",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    // Mittelpunkt des Kreises: `radius` mm unter der Mitte der Formen (0 = die Formen drehen sich um die eigene Mitte)
    params: [
      { key: "count", kind: "number", def: 8, min: 1, max: 360, step: 1, port: true, label: "array.count" },
      { key: "radius", kind: "number", def: 40, min: 0, step: 5, port: true },
      { key: "total", kind: "number", def: 360, min: -360, max: 360, step: 15, port: true, label: "array.total" },
      { key: "turn", kind: "check", def: true, label: "array.rotate" }
    ]
  },
  {
    type: "onPath", cat: "shape", icon: "∿",
    inputs: [{ name: "shapes", type: "shapes", need: true }, { name: "path", type: "shapes", need: true }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "count", kind: "number", def: 8, min: 1, max: 1000, step: 1, port: true, label: "array.count" },
      { key: "turn", kind: "check", def: true, label: "pathcopy.rotate" },
      { key: "keepPath", kind: "check", def: false }
    ]
  },
  {
    type: "perforate", cat: "shape", icon: "┄",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "cut", kind: "number", def: 5, min: 0.1, step: 0.5, port: true, label: "perf.cut" },
      { key: "bridge", kind: "number", def: 1, min: 0.05, step: 0.1, port: true, label: "perf.gap" }
    ]
  },
  {
    type: "dogbone", cat: "shape", icon: "◔",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "tool", kind: "number", def: 3, min: 0.1, step: 0.5, port: true },
      { key: "bone", kind: "select", def: "dogbone", label: "bone.kind", options: opts(["dogbone", "tbone"], "bone.kind.") }
    ]
  },
  {
    type: "simplify", cat: "shape", icon: "⌇",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [{ key: "tolerance", kind: "number", def: 0.1, min: 0.01, max: 5, step: 0.05, port: true, label: "simplify.tol" }]
  },
  {
    type: "frame", cat: "shape", icon: "▢",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    params: [
      { key: "margin", kind: "number", def: 8, step: 1, port: true },
      { key: "frameShape", kind: "select", def: "rect", options: ["rect", "oval"] },
      { key: "r", kind: "number", def: 4, min: 0, step: 0.5, port: true, when: p => p.frameShape !== "oval" },
      { key: "keepIn", kind: "check", def: true }
    ]
  },
  {
    type: "filter", cat: "shape", icon: "⏷",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "shapes", type: "shapes" }],
    // Größe = längere Seite der Form in mm; 0 = keine Grenze
    params: [
      { key: "pick", kind: "select", def: "all", options: ["all", "closed", "open"] },
      { key: "minSize", kind: "number", def: 0, min: 0, step: 1, port: true },
      { key: "maxSize", kind: "number", def: 0, min: 0, step: 1, port: true }
    ]
  },

  // -------------------------------------------------------------------
  // Zahlen
  // -------------------------------------------------------------------
  {
    type: "measure", cat: "number", icon: "📏",
    inputs: [{ name: "shapes", type: "shapes" }], outputs: [{ name: "width", type: "number" }, { name: "height", type: "number" }],
    params: []
  }
];

// ---------------------------------------------------------------------
// Formen-Bibliothek: wird erst beim ersten Gebrauch geladen
// ---------------------------------------------------------------------

let lib: { id: string; d: string }[] | null = null;

async function loadLib(): Promise<{ id: string; d: string }[]> {
  lib ??= (await import("../editor/shapeLibrary")).SHAPES;
  return lib;
}

/** Für die Auswahlliste: bis die Bibliothek geladen ist, nur der eingestellte Standard */
function libList(): { id: string }[] {
  if (!lib) { loadLib().catch(() => {}); return [{ id: "heart" }]; }
  return lib;
}

/** Vor dem Öffnen des Editors laden, damit die Auswahlliste gleich vollständig ist */
export function preloadNodeData(): Promise<unknown> { return loadLib().catch(() => {}); }
