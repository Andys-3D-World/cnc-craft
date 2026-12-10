/**
 * KLEINE ABSCHNITTE DER RECHTEN SEITE (Spindel, Antasten, Laser-Ebenen, Plasma, Drehbank, Plotter, Rohteil, Orte …) und die
 * WERKZEUGLEISTEN (links, oben) als HTML – gebaut nur in Rust (src-wasm/panels.rs, Befehl ui_panel). Hier stehen die Namen
 * und der Aufruf. NUR DAS HTML: alle Knöpfe und Felder binden die einzelnen Module über ihre ids.
 * Der Gruppen-Knopf einer Werkzeug-Gruppe zeigt das zuletzt benutzte Werkzeug (flyout.ts merkt es sich): dafür gibt es je
 * Werkzeug eine Vorlage „flyBtn.<Gruppe>.<Werkzeug>“, die die Leiste als Teil {s:fly.<Gruppe>} bekommt.
 */
import { rustOnly } from "../wasm/rustNow.ts";

export type Tr = (key: string) => string;
type S = Record<string, string>;

/** Antast-Arten (xyProbePanel.ts) */
export type XypKind = "outer" | "inner" | "edge" | "hole" | "part";
export const XYP_KINDS: XypKind[] = ["outer", "inner", "edge", "hole", "part"];

export type FlyItem = [id: string, ico: string, tipKey: string];

/** Werkzeug-Gruppen der linken Leiste (Reihenfolge = Liste beim Aufklappen, erstes = Standard) */
export const FLY_TOOLS: Record<string, FlyItem[]> = {
  shapes: [["line", "line", "tip.tool.line"], ["rect", "rect", "tip.tool.rect"], ["circle", "circle", "tip.tool.circle"], ["ellipse", "ellipse", "tip.tool.ellipse"],
    ["polygon", "polygon", "tip.tool.polygon"], ["star", "star", "tip.tool.star"], ["slot", "slot", "tip.tool.slot"], ["ring", "ring", "tip.tool.ring"],
    ["arc", "arc", "tip.tool.arc"], ["arcCenter", "arcCenter", "tip.tool.arcCenter"]],
  curves: [["pen", "pen", "tip.tool.pen"], ["node", "node", "tip.tool.node"], ["trim", "trim", "tip.tool.trim"], ["extend", "extend", "tip.tool.extend"], ["corner", "corner", "tip.tool.corner"]],
  measure: [["measure", "measure", "tip.tool.measure"], ["dim", "dim", "tip.tool.dim"], ["lineDim", "lineDim", "tip.tool.lineDim"], ["constrain", "constrain", "tip.tool.constrain"]],
};

export const PANEL_NAMES = ["modeSwitch", "laserLayers", "laserSettings", "plasmaCuts", "plasmaSettings", "lathePanel", "latheZero", "plotterPen",
  "plotterSettings", "toolPicker", "toolSummary", "opsPanel", "millProfilePicker", "postRows", "stockSection", "placesSection", "twoSidedSection",
  "rotarySection", "pinLeds", "wcsRow", "macroPanel", "spindlePanel", "probePanel", "xyProbe", "tcSettings", "workshopPanel",
  "leftBar", "editorBar", "placeButton"] as const;
export type PanelName = (typeof PANEL_NAMES)[number] | `flyBtn.${string}`;

const keyCache = new Map<PanelName, string[]>();

/** HTML eines Abschnitts aus Rust; ohne Antwort ein Fehler (main.ts startet die Oberfläche nur mit Rust) */
export function panelHtml(name: PanelName, tr: Tr, s: S = {}): string {
  let keys = keyCache.get(name);
  if (!keys) {
    keys = rustOnly<string[]>("ui_panel", { name, keys: true }, "panel " + name, (r: any) => r?.keys, Array.isArray);
    keyCache.set(name, keys);
  }
  const tx = Object.fromEntries(keys.map(k => [k, tr(k)]));
  return rustOnly<string>("ui_panel", { name, tx, s }, "panel " + name, (r: any) => r?.html, (x: unknown) => typeof x === "string" && x.length > 0);
}
