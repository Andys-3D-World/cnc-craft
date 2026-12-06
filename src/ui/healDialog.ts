/**
 * VEKTOREN SCHLIESSEN: offene Pfade der Auswahl (oder des ganzen Projekts) zu geschlossenen verbinden.
 * Geometrie: joinPaths.ts. Punkte bleiben, wo sie sind; nur die Lücke (höchstens die eingestellte Weite) wird überbrückt.
 * Ein Rückgängig-Schritt. Was offen bleibt, wird gemeldet und ausgewählt, damit man es sieht.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { state } from "../main";
import { pts as rustPts } from "../editor/pathOpsRust";
import { replaceWithJoined } from "../offsetModes";
import { isClosedShape, shapeToPaths, MM_TO_PIXEL } from "../shapeTransform";
import { fmtLenU } from "../units";
import { rustOnly } from "../wasm/rustNow";

const KEY = "cnc_craft_heal_tol";
const MIN_TOL = 0.001, MAX_TOL = 5;   // mehr wäre keine Lücke, sondern ein anderer Weg

function savedTol(): number {
  try {
    const v = parseFloat(localStorage.getItem(KEY) || "");
    if (v >= MIN_TOL && v <= MAX_TOL) return v;
  } catch { /* Standard */ }
  return 0.1;
}

/** Kommt in Frage: offen, genau ein Pfad; Bilder und Texte nicht */
function healable(s: any): boolean {
  if (isClosedShape(s) || s.type === "image" || s.type === "text") return false;
  return shapeToPaths(s).length === 1;
}

/** Offene Pfade verbinden (Lücke tol mm, schon geprüft): ersetzt sie, wählt aus, was offen blieb (sonst die neuen),
 *  schreibt ins Protokoll und gibt den Ergebnis-Text zurück – für das Fenster */
function healRun(open: any[], tol: number, log: (s: string) => void, onChange: () => void): string {
  try { localStorage.setItem(KEY, String(tol)); } catch { /* nur Komfort */ }
  const items = open.map((s: any) => ({ ref: s, pts: shapeToPaths(s)[0]?.pts || [] }));
  // nur Rust (pathops.rs, op "joinChains", als WebAssembly) – nennt die Formen mit ihrer Stelle in der Liste
  type Sum = { closed: { pts: { x: number; y: number }[]; from: number[] }[]; left: { from: number[]; gap: number }[] };
  const sum = rustOnly<Sum>("path_op_check", { job: { op: "joinChains", items: items.map((i: any) => rustPts(i.pts)), tol: tol * MM_TO_PIXEL, keepGaps: true } }, "joinChains",
    (x: unknown) => x, (x: any) => !!x && Array.isArray(x.closed) && x.closed.every((c: any) => c.from.every((i: number) => open[i])) && x.left.every((l: any) => l.from.every((i: number) => open[i])));
  const r = { closed: sum.closed.map(c => ({ pts: c.pts, from: c.from.map(i => open[i]) })), left: sum.left.map(l => ({ from: l.from.map(i => open[i]), gap: l.gap })) };
  const made = r.closed.length ? replaceWithJoined(state, r.closed) : [];
  const from = r.closed.reduce((n, c) => n + c.from.length, 0);
  const leftShapes = r.left.flatMap(l => l.from);
  const lines = [t("heal.done", { k: made.length, n: from })];
  if (r.left.length) {
    const gaps = r.left.slice(0, 8).map(l => fmtLenU(l.gap / MM_TO_PIXEL, 2)).join(", ");
    lines.push(t("heal.left", { n: r.left.length, gaps: gaps + (r.left.length > 8 ? " …" : "") }));
  }
  lines.forEach(l => log(l));
  // Offene zeigen; ist nichts offen geblieben, die neuen
  const show = leftShapes.length ? leftShapes : made;
  state.selectedShapeIds = show.map((s: any) => s.id);
  onChange();
  return lines.join("\n");
}

export function openHealDialog(log: (s: string) => void, onChange: () => void) {
  const ids = new Set(state.selectedShapeIds);
  const sel = state.shapes.filter((s: any) => ids.has(s.id));
  const scope = sel.length ? sel : state.shapes;
  const open = scope.filter(healable);

  // das Fenster in Rust (src-ui/heal.rs)
  void loadRustUi().then(ui => {
    document.getElementById("heal-overlay")?.remove();
    const texts = Object.fromEntries(keysWithPrefix("heal.").map(k => [k, t(k)]));
    ui!.open_heal_dialog(JSON.stringify(texts), JSON.stringify({ tol: String(savedTol()), n: open.length, sel: sel.length > 0 }),
      { run: (tol: number) => healRun(open, tol, log, onChange) });
  });
}
