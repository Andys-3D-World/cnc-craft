import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { toolForShape, getTools, getTool, MillingTool, cutDiameter } from "./toolLibrary";
import { shapeBounds } from "./shapeTransform";
import { expandOps } from "./ops";
import { arcFit, fitArcs } from "./arcFit";
import { t, ascii, tMm } from "./i18n/i18n";
import { isLaser, isLathe, isMill, isPlasma, isPlotter } from "./machineMode";
import { latheGcodeFromDesign, latheGen } from "./lathe/latheJob";
import { rotary, rotaryGen, outsideBand, circumference, rotaryCheck, stockShapeWarnings } from "./rotary";
import { minRadius } from "./rotaryStock";
import { stockWarnings, stockOptions, hasUsedArea, shapeOnUsedArea, ownStock } from "./stock";
import { groupBounds } from "./shapeTransform";
import { ThreadInfo } from "./threadMill";
import { applyKeepOuts, isKeepOut } from "./keepOut";
import { zonesFromShapes } from "./keepOutShapes";
import { state as appState } from "./main";
import { twoSidedJob } from "./twoSidedJob";
import type { Side } from "./twoSided";
import { withPost, postedText, postFileName, postExtensions } from "./post/postExport";
import { millJob, jobTools } from "./camJob";
import { askRust, askRustNow, gcodeLog, refusalText, type Asked, type RustWarn } from "./gcodeRust";
import { runPostSync, runPostRust, RustRefused, type PostGen } from "./camPost";
import { laserJob, laserBody } from "./laserJob";
import { plasmaJob } from "./plasmaJob";
import { rustOnly } from "./wasm/rustNow";

const MM_TO_PIXEL = 2;
// FIX: TextEncoder wandelt Strings in das Byte-Format um, das writeFile braucht
const encoder = new TextEncoder();

export let lastGcodeWarnings: string[] = [];
/** Hinweise, die keine Warnung sind (z. B. wie viele Zeilen das Arc Fitting gespart hat) */
export let lastGcodeNotes: string[] = [];
/** Gewinde des letzten G-Codes (für die 3D-Ansicht: Gewindegänge einzeichnen) */
export let lastThreads: ThreadInfo[] = [];

/**
 * Fräser je Abschnitt des letzten G-Codes (ein Abschnitt endet am Werkzeugwechsel). Meist die Werkzeug-Gruppen der
 * Reihe nach; der letzte Gang der Zwiebelhaut kann am Ende noch einmal ein früheres Werkzeug holen.
 */
export let lastSectionTools: (MillingTool | null)[] = [];

/** Formen, die mit demselben Werkzeug gefräst werden */
export interface ToolGroup { tool: MillingTool | null; shapes: any[] }

/**
 * Teilt die Formen nach Werkzeug auf und legt die Reihenfolge fest:
 *  1. Werkzeuge ohne "Außen"-Konturen zuerst (Gravieren, Löcher, Taschen)
 *  2. Werkzeuge, die Teile ausschneiden, zuletzt – sonst liegt das Teil schon lose
 *  3. sonst: kleineres Werkzeug zuerst, dann Reihenfolge in der Bibliothek
 */
export function orderToolGroups(shapes: any[]): ToolGroup[] {
  const map = new Map<string, ToolGroup>();
  // weitere Bearbeitungen je Form (Tasche, Fase, Ausschneiden …) – jede wie eine eigene Form (ops.ts)
  for (const s of expandOps(shapes)) {
    const tool = toolForShape(s);
    const key = tool ? tool.id : "";
    if (!map.has(key)) map.set(key, { tool, shapes: [] });
    map.get(key)!.shapes.push(s);
  }
  const lib = getTools();
  const cutsOut = (g: ToolGroup) => g.shapes.some(s => (s.millingMode || "outside") === "outside") ? 1 : 0;
  // Gewinde immer zum Schluss: das Kern-Loch bzw. der Bolzen muss vorher fertig sein
  const threads = (g: ToolGroup) => g.shapes.some(s => s.millingMode === "thread") ? 1 : 0;
  const sorted = [...map.values()].sort((a, b) =>
    threads(a) - threads(b)
    || cutsOut(a) - cutsOut(b)
    || (a.tool?.diameter ?? 0) - (b.tool?.diameter ?? 0)
    || lib.indexOf(a.tool as MillingTool) - lib.indexOf(b.tool as MillingTool));
  return withRestGroups(sorted);
}

/** Werkzeug für das Restmaterial dieser Form (kleiner als das eigene), sonst null */
export function restToolFor(s: any): MillingTool | null {
  const mode = s.millingMode || "outside";
  if (mode !== "pocket" && mode !== "inside") return null;
  const rest = getTool(s.restToolId), own = toolForShape(s);
  return rest && own && rest.id !== own.id && rest.diameter < own.diameter ? rest : null;
}

/**
 * RESTMATERIAL: Formen mit restToolId bekommen nach ihrem Werkzeug einen zweiten Durchgang mit dem kleineren
 * Werkzeug (Eintrag { restOf: Form } in dessen Gruppe). Schneidet eine Gruppe auch Teile aus, wird sie geteilt:
 * erst innen (großes Werkzeug), dann Restmaterial, dann ausschneiden – sonst wäre das Teil schon lose.
 */
function withRestGroups(groups: ToolGroup[]): ToolGroup[] {
  const out: ToolGroup[] = [];
  const push = (g: ToolGroup) => {
    if (!g.shapes.length) return;
    const last = out[out.length - 1];
    if (last && last.tool === g.tool) last.shapes.push(...g.shapes); else out.push(g);
  };
  for (const g of groups) {
    const rests = new Map<MillingTool, any[]>();
    for (const s of g.shapes) { const r = restToolFor(s); if (r) { if (!rests.has(r)) rests.set(r, []); rests.get(r)!.push({ restOf: s, millingMode: s.millingMode, id: s.id + "#rest" }); } }
    if (!rests.size) { push({ tool: g.tool, shapes: [...g.shapes] }); continue; }
    const outer = g.shapes.filter(s => (s.millingMode || "outside") === "outside");
    push({ tool: g.tool, shapes: g.shapes.filter(s => !outer.includes(s)) });
    // größeres Restwerkzeug zuerst
    [...rests.entries()].sort((a, b) => b[0].diameter - a[0].diameter).forEach(([tool, list]) => push({ tool, shapes: list }));
    push({ tool: g.tool, shapes: outer });
  }
  return out;
}

/**
 * Der CAM-Kern: Erzeugt vollständige Fräsbahnen und gibt den G-Code als String zurück.
 * Jede Form wird mit IHREM Werkzeug (shape.toolId, sonst Standard-Werkzeug) und IHRER
 * Frästiefe (shape.millingDepth) gefräst. Zwischen verschiedenen Werkzeugen: Werkzeugwechsel (M0).
 */
/**
 * G-Code erzeugen (Fräse / Laser / Plasma je nach Maschinenart).
 * Zusätzlich: Warnung, wenn Formen auf bereits verbrauchter Fläche der Platte liegen.
 */
/** flat: Drehachse nicht umrechnen (Simulation zeigt die abgewickelte Fläche) */
let flatOnly = false;
/** Zweiseitig: Sperrzonen der Seite, deren Programm gerade entsteht (null = die gezeigte Zeichnung) */
let zoneSource: any[] | null = null;
/** Zweiseitig: wie viel Material an der Stelle einer Form noch unter der Oberseite liegt (für die Zwiebelhaut), je Form-Kennung */
let skinStock: Map<string, number> | null = null;
/**
 * side: nur bei „Zweiseitig fräsen“ (twoSidedJob.ts) – Programm dieser Seite statt der gezeigten.
 * Ohne Zweiseitig ändert sich nichts: derselbe G-Code wie immer.
 */
export const generateGcode = (allShapes: any, opts: { flat?: boolean; side?: Side } = {}): string | null => {
  const run = gcodeRun(allShapes, opts);
  return "done" in run ? run.done : run.finish(run.inner);
};

/** Wo der Fräs-G-Code des letzten generateGcodeChecked() herkam: "rust" = aus Rust, mit cam.ts geprüft; sonst der Grund für cam.ts */
export let lastGcodeSource = "";

/**
 * Wie generateGcode(), aber mit Warten – für G-Code, der an die Maschine oder in eine Datei geht („Zur Maschine“,
 * „G-Code speichern“) und für alle Vorschauen (Simulation, 3D-Ansicht, Kosten, Einrichteblatt, Rahmen abfahren …).
 * IN DER APP („nur Rust“): der G-Code der Formen – Fräse, Laser, Plasma – kommt allein aus Rust (innerInRust,
 * gcodeRust.ts); cam.ts rechnet ihn nicht mit, auch nicht als Ersatz: kann Rust einen Auftrag nicht, gibt es keinen G-Code,
 * sondern eine Meldung (gcw.imageLoading / gcw.notNumber / gcw.rustNo). Die Vorschau im Browser nimmt Rust als WebAssembly.
 * Danach laufen dieselben Schritte wie immer: Bogen-Glättung, Sperrzonen, Drehachse, Kopf für zweiseitiges Fräsen.
 */
export async function generateGcodeChecked(allShapes: any, opts: { flat?: boolean; side?: Side } = {}): Promise<string | null> {
  return (await generateGcodeFull(allShapes, opts)).gcode;
}

/**
 * Ergebnis von generateGcodeFull(): der G-Code und alles, was dazugehört. Wer nach einem await erst die Werte
 * lastGcodeWarnings & Co. liest, kann die eines anderen Aufrufs erwischen (zwei Fenster rechnen gleichzeitig) – hier
 * gehören sie fest zusammen. none = Meldung, wenn es keinen G-Code gibt (noGcodeMessage).
 */
export interface GcodeResult {
  gcode: string | null; warnings: string[]; notes: string[]; threads: ThreadInfo[]; sectionTools: (MillingTool | null)[]; none: string;
}

/**
 * Wie generateGcodeChecked(), gibt aber Hinweise, Gewinde und Werkzeuge gleich mit zurück (für alle, die darauf warten).
 * preview: für Vorschauen (Simulation, 3D-Ansicht, Kosten, Einrichteblatt …) – rechnet genauso (nur Rust).
 */
/** G-Code-Rechnungen nacheinander: Rust und die Schritte danach warten zwischendurch, und Hinweise, Gewinde, Werkzeuge
 *  liegen in gemeinsamen Listen (lastGcodeWarnings …) – zwei gleichzeitige Rechnungen dürfen sich die nicht vermischen */
let gcodeQueue: Promise<unknown> = Promise.resolve();
export function generateGcodeFull(allShapes: any, opts: { flat?: boolean; side?: Side; preview?: boolean } = {}): Promise<GcodeResult> {
  const run = gcodeQueue.then(() => generateGcodeFullNow(allShapes, opts));
  gcodeQueue = run.catch(() => {});
  return run;
}

async function generateGcodeFullNow(allShapes: any, opts: { flat?: boolean; side?: Side; preview?: boolean } = {}): Promise<GcodeResult> {
  // PLOTTER: G-code (pen or knife on a G-code machine) from Rust; HPGL is saved in the Plotter section
  if (isPlotter()) return plotterGcode(allShapes);
  const result = (gcode: string | null): GcodeResult => ({
    gcode, warnings: lastGcodeWarnings.slice(), notes: lastGcodeNotes.slice(), threads: lastThreads.slice(),
    sectionTools: lastSectionTools.slice(), none: gcode ? "" : noGcodeMessage()
  });
  // DREHBANK: Bahnen und G-Code aus Rust (lathe.rs); kann Rust nicht, gibt es eine Meldung statt G-Code
  if (isLathe()) {
    let r: { gcode: string | null; warnings: string[]; notes: string[] };
    try { r = await runPostRust(latheGen(allShapes), () => {}, true); } catch (e) {
      if (!(e instanceof RustRefused)) throw e;
      refuse(e.cmd + ": " + e.why);
      return result(null);
    }
    lastGcodeWarnings = r.warnings; lastGcodeNotes = r.notes; lastThreads = []; lastSectionTools = []; allSkipped = false;
    lastGcodeSource = "rust";
    gcodeLog(`gcode: lathe G-code (${r.gcode ? r.gcode.split("\n").length : 0} lines)`);
    return result(r.gcode);
  }
  // Fräse, Laser, Plasma: der G-Code der Formen kommt allein aus Rust (App: über die Brücke, sonst als WebAssembly);
  // kann Rust ihn nicht, gibt es eine Meldung statt G-Code. Die Schritte danach (Bogen-Glättung, Sperrzonen, Drehachse)
  // ebenfalls in Rust; scheitert einer, rechnet ihn das Fenster (dessen Fassung ruft dieselbe Rechnung als WebAssembly)
  const prep = gcodePrep(allShapes, opts);
  if ("done" in prep) return result(prep.done);
  const inner = takeInner(await innerInRust(prep.forInner), prep.forInner);
  if (inner === null) return result(null);
  if (inner === "empty") return result(prep.finish(null));
  const g = await runPostRust(prep.finishGen(inner), (cmd, why) => { console.warn(`${cmd}: Rust could not, the window does –`, why); gcodeLog(`${cmd}: Rust could not (${why}) – the window did this step`); });
  return result(g);
}

/**
 * Antwort von Rust für den G-Code der Formen übernehmen: Hinweise, Gewinde, Werkzeuge je Abschnitt.
 * "empty" = nichts zu rechnen (keine Formen, nur Bilder bei Fräse/Plasma, nur Faltlinien beim Plasma – mit denselben
 * Hinweisen wie früher); null = Rust kann den Auftrag nicht (Meldung in lastGcodeWarnings).
 */
function takeInner(asked: RustInner, forInner: any[]): string | "empty" | null {
  lastGcodeNotes = [];
  if (asked.ok) {
    lastGcodeWarnings = asked.warnings; lastThreads = asked.threads; lastSectionTools = asked.sectionTools;
    lastGcodeSource = "rust";
    gcodeLog(`gcode: ${asked.what} G-code from Rust (${asked.gcode ? asked.gcode.split("\n").length : 0} lines, ${Math.round(asked.ms)} ms)`);
    return asked.gcode ?? "empty";
  }
  if (asked.no === "only images" || asked.no === "no shapes") {
    const images = forInner.filter((s: any) => s.type === "image").length;
    const folds = isPlasma() ? forInner.filter((s: any) => s.type !== "image" && s.foldLine).length : 0;
    lastGcodeWarnings = [...(images ? [t("img.onlyLaser", { n: images })] : []), ...(folds ? [t("fold.plasmaSkipped", { n: folds })] : [])];
    lastThreads = []; lastSectionTools = [];
    lastGcodeSource = "rust";
    return "empty";
  }
  refuse(asked.no);
  return null;
}

/** Rust kann den Auftrag nicht: kein G-Code, eine Meldung (refusalText in gcodeRust.ts) */
function refuse(why: string) {
  console.warn("G-code: Rust could not make it, no G-code –", why);
  gcodeLog(`gcode: Rust could not make it (${why}) – no G-code`);
  lastGcodeWarnings = [refusalText(why, t)];
  lastGcodeNotes = []; lastThreads = []; lastSectionTools = []; allSkipped = false;
  lastGcodeSource = "refused: " + why;
}

/**
 * Die Schritte von generateGcode(), in zwei Hälften: inner = Fräs-/Laser-/Plasma-G-Code der Formen (generateGcodeInner),
 * finish(g) = alles danach (Bogen-Glättung, Sperrzonen, Drehachse, Hinweise zur Platte, Kopf für zweiseitiges Fräsen).
 * { done } = schon fertig (Drehbank).
 */
function gcodeRun(allShapes: any, opts: { flat?: boolean; side?: Side }): { done: string | null } | { inner: string | null; finish: (g: string | null) => string | null } {
  const p = gcodePrep(allShapes, opts);
  return "done" in p ? p : { inner: generateGcodeInner(p.forInner), finish: p.finish };
}

/**
 * Vorbereitung von gcodeRun ohne den G-Code der Formen: forInner = die Formen, aus denen er entsteht (Fenster:
 * generateGcodeInner, App: Rust – innerInRust), finish = alles danach. { done } = Drehbank/Plotter (schon fertig).
 */
function gcodePrep(allShapes: any, opts: { flat?: boolean; side?: Side }): { done: string | null } | { forInner: any[]; finish: (g: string | null) => string | null; finishGen: (g: string | null) => PostGen<string | null> } {
  // DREHBANK: ganz eigenes Programm (X/Z), nichts von den Fräs-Schritten unten gilt dort
  // PLOTTER: only Rust writes it (plotter.rs) and that needs waiting – generateGcodeFull() asks it, this quick path has none
  if (isPlotter()) {
    lastGcodeWarnings = [t("plt.noQuick")]; lastGcodeNotes = []; lastThreads = []; lastSectionTools = []; allSkipped = false;
    return { done: null };
  }
  if (isLathe()) {
    const res = latheGcodeFromDesign(allShapes);
    lastGcodeWarnings = res.warnings; lastGcodeNotes = res.notes; lastThreads = []; lastSectionTools = []; allSkipped = false;
    return { done: res.gcode };
  }
  flatOnly = !!opts.flat;
  const two = twoSidedJob(allShapes, opts.side);
  if (two) allShapes = two.shapes;
  zoneSource = two ? two.shapes : null;
  skinStock = two ? two.stockUnder : null;
  // Sperrzonen werden nie geschnitten; sie gelten auch, wenn nur ein Teil der Zeichnung erzeugt wird.
  // noMill: Skizze eines 3D-Körpers (bodyDialog.ts) – gefräst werden die daraus erzeugten Formen, nicht die Skizze
  const shapes = allShapes.filter((s: any) => !isKeepOut(s) && !s.noMill);
  // Formen auf verbrauchter Fläche weglassen (Schalter in "Material-Platte")
  // Zweiseitig: die Rückseite liegt genau dort, wo die Vorderseite schon gefräst hat – „verbraucht“ gilt hier nicht
  const skipped = two ? new Set<any>() : usedAreaShapes(shapes);
  allSkipped = skipped.size > 0 && skipped.size === shapes.length;
  const used = skipped.size ? shapes.filter((s: any) => !skipped.has(s)) : shapes;
  lastGcodeNotes = [];
  // Zweiseitig: das Programm der Vorderseite bohrt die Löcher für die Passstifte mit
  const forInner = two && two.pins.length ? [...used, ...two.pins] : used;
  /**
   * Alles nach dem G-Code der Formen, als Schritte (camPost.ts): Bogen-Glättung, Sperrzonen und Drehachse fragen mit
   * `yield` – das Fenster (runPostSync) oder in der App Rust (runPostRust) antwortet.
   */
  function* finishGen(g: string | null): PostGen<string | null> {
  // nach einem await (generateGcodeChecked) können andere Aufrufe diese Werte geändert haben
  flatOnly = !!opts.flat;
  zoneSource = two ? two.shapes : null;
  allSkipped = skipped.size > 0 && skipped.size === shapes.length;
  // Arc Fitting: nach Vorschub-Anpassung und Nachmess-Punkten, nur Fräse, nicht mit Drehachse (arcFit.ts)
  if (g && arcFit.on && isMill() && !rotary.on) {
    const src: string = g, tol = arcFit.tol;
    const r: ReturnType<typeof fitArcs> = yield { cmd: "post_arcfit", args: { gcode: src, tol }, ts: () => fitArcs(src, tol) };
    g = r.gcode;
    if (r.arcs) lastGcodeNotes.push(t("arc.result", { before: r.before, after: r.after, arcs: r.arcs, pct: Math.round((1 - r.after / r.before) * 100) }));
  }
  if (g && isMill()) g = yield* zonesGen(g, used);
  if (g && rotary.on && !flatOnly && !isPlasma() && !isLathe()) g = yield* rotaryGcodeGen(g, used);
  if (skipped.size && !allSkipped) lastGcodeWarnings.push(t("stock.skipped", { n: skipped.size }));
  else if (g && !two) lastGcodeWarnings.push(...stockWarnings(shapes, n => t("stock.gcodeWarn", { n })));
  if (g && !two) lastGcodeWarnings.push(...fitWarnings(g, used));
  if (g && two) { g = two.header + g; lastGcodeWarnings.push(...two.warnings); }
  return g;
  }
  const finish = (g: string | null): string | null => runPostSync(finishGen(g));
  return { forInner, finish, finishGen };
}

type RustInner = { ok: true; gcode: string | null; warnings: string[]; threads: ThreadInfo[]; sectionTools: (MillingTool | null)[]; what: string; ms: number } | { ok: false; no: string };

/**
 * NUR RUST (App): der G-Code der Formen aus Rust – mit denselben Eingaben wie generateGcodeInner (gcodeRust.ts).
 * Der Auftrag entsteht sofort (vor dem ersten Warten): spätere Änderungen an der Zeichnung ändern ihn nicht mehr.
 * { ok: false } = Rust kann es nicht, das Fenster rechnet wie bisher.
 */
type InnerQ = { cmd: string; job: Record<string, unknown> | { no: string }; args: (job: Record<string, unknown>) => Record<string, unknown> | Uint8Array; good: (r: any) => boolean };
const innerQ = <X>(cmd: string, job: Record<string, unknown> | { no: string }, args: InnerQ["args"], good: (r: X) => boolean): InnerQ => ({ cmd, job, args, good });

/** Der G-Code der Formen in Rust – App: über die Brücke (warten), sonst und für generateGcode() sofort als WebAssembly */
async function innerInRust(shapes: any[]): Promise<RustInner> {
  const it = innerGen(shapes);
  let r = it.next(undefined as unknown as Asked<any>);
  while (!r.done) { const q = r.value; r = it.next(await askRust(q.cmd, q.job, q.args, q.good)); }
  return r.value;
}
function innerNow(shapes: any[]): RustInner {
  const it = innerGen(shapes);
  let r = it.next(undefined as unknown as Asked<any>);
  while (!r.done) { const q = r.value; r = it.next(askRustNow(q.cmd, q.job, q.args, q.good)); }
  return r.value;
}

/** Auftrag bauen und Rust fragen (yield), Antwort in Hinweise/Gewinde/Werkzeuge übersetzen */
function* innerGen(shapes: any[]): Generator<InnerQ, RustInner, Asked<any>> {
  if (shapes.length === 0) return { ok: false, no: "no shapes" };
  const tr = (ws: RustWarn[]) => ws.map(w => t(w.key, Object.fromEntries(w.p)));
  const build = <J>(make: () => J): J | { no: string } => { try { return make(); } catch (e) { return { no: "job failed: " + String(e) }; } };
  const someText = (g: unknown) => typeof g === "string" && g.trim() !== "";
  if (isLaser()) {
    const job = build(() => laserJob(shapes));
    const a: Asked<{ gcode: string; warnings: RustWarn[] }> = yield innerQ<{ gcode: string; warnings: RustWarn[] }>("laser_generate", job, j => laserBody(j), r => someText(r.gcode) && Array.isArray(r.warnings));
    return a.ok ? { ok: true, gcode: a.r.gcode, warnings: tr(a.r.warnings), threads: [], sectionTools: [], what: "laser", ms: a.ms } : a;
  }
  // Bilder (Bildgravur) gibt es nur beim Laser – nur Bilder: das Fenster sagt es (img.onlyLaser)
  const images = shapes.filter((s: any) => s.type === "image").length;
  const rest = images ? shapes.filter((s: any) => s.type !== "image") : shapes;
  if (!rest.length) return { ok: false, no: "only images" };
  if (isPlasma()) {
    const job = build(() => plasmaJob(rest));
    const a: Asked<{ gcode: string | null; warnings: RustWarn[] }> = yield innerQ<{ gcode: string | null; warnings: RustWarn[] }>("plasma_generate", job, j => ({ job: j }), r => (r.gcode === null || someText(r.gcode)) && Array.isArray(r.warnings));
    if (!a.ok) return a;
    const warnings = tr(a.r.warnings);
    if (images) warnings.unshift(t("img.onlyLaser", { n: images }));
    return { ok: true, gcode: a.r.gcode, warnings, threads: [], sectionTools: [], what: "plasma", ms: a.ms };
  }
  // Fräse: dieselben Eingaben wie generateGcodeInner (Ersatz-Tiefe und Taschen-Art aus den Feldern, Zwiebelhaut-Material)
  const depthInput = document.getElementById("dim-depth") as HTMLInputElement;
  const fallbackDepth = depthInput && Number.isFinite(parseFloat(depthInput.value)) ? parseFloat(depthInput.value) : -2.0;
  const pocketSel = document.getElementById("dim-pocket-strategy") as HTMLSelectElement | null;
  const pocketStrategy = pocketSel?.value === "spiral" || pocketSel?.value === "adaptive" ? pocketSel.value : "linear";
  const job = build(() => millJob(rest, fallbackDepth, pocketStrategy, { images, stockUnder: skinStock }));
  const tools = "no" in job ? [] : jobTools.get(job) || [];
  type Reply = { gcode: string; warnings: RustWarn[]; threads: unknown[]; sectionTools: (number | null)[] };
  const a: Asked<Reply> = yield innerQ<Reply>("millgcode_make", job, j => ({ job: j }), r => someText(r.gcode) && Array.isArray(r.warnings) && Array.isArray(r.sectionTools));
  if (!a.ok) return a;
  return {
    ok: true, gcode: a.r.gcode, warnings: tr(a.r.warnings), threads: a.r.threads as ThreadInfo[], what: "mill", ms: a.ms,
    sectionTools: a.r.sectionTools.map(i => (i === null ? null : tools[i] ?? null))
  };
}

/** Passt der Auftrag ins eingetragene Rohteil? Nur Hinweise – ohne eingetragene Maße passiert hier nichts */
function fitWarnings(g: string, used: any[]): string[] {
  const s = ownStock();
  if (!s || (rotary.on && !isPlasma())) return [];
  const out: string[] = [], mm = (v: number) => +v.toFixed(2);
  const boxes = used.map((sh: any) => groupBounds([sh])).filter((b): b is NonNullable<typeof b> => !!b)
    .map(b => ({ x0: b.minX / MM_TO_PIXEL, y0: b.minY / MM_TO_PIXEL, x1: b.maxX / MM_TO_PIXEL, y1: b.maxY / MM_TO_PIXEL }));
  // at once in Rust (inputs.rs as WebAssembly) – not for very big programs (the text would have to go over); else the window
  const fit = g.length <= 2_000_000
    ? rustOnly<{ outside: number; deepest: number }>("inputs_check", { job: { op: "stockFit", boxes, stock: { x: s.x, y: s.y, w: s.w, h: s.h }, gcode: g } }, "stockFit",
      (x: unknown) => x, (x: any) => Number.isInteger(x?.outside) && Number.isFinite(x.deepest))
    : rustOnly<{ outside: number; deepest: number }>("inputs_check", { job: { op: "stockFit", boxes, stock: { x: s.x, y: s.y, w: s.w, h: s.h }, gcode: g } }, "stockFit",
      (x: unknown) => x, (x: any) => Number.isInteger(x?.outside) && Number.isFinite(x.deepest));
  const n = fit.outside;
  if (n) out.push(t("stock.outside", { n, w: mm(s.w), h: mm(s.h) }));
  if (isMill() && s.thick > 0) {
    const deep = -fit.deepest;
    // bis 1 mm in die Opferplatte ist beim Durchfräsen üblich
    if (deep > s.thick + 1) out.push(t("stock.tooDeep", { z: mm(deep), t: mm(s.thick), d: mm(deep - s.thick) }));
  }
  return out;
}

/** Sperrzonen (keepOut.ts): Eilfahrten anheben, Schnitte hinein melden. Mit Drehachse gibt es keine feste Fläche → nur Hinweis */
function* zonesGen(g: string, used: any[]): PostGen<string> {
  const zones = zonesFromShapes(zoneSource ?? appState.shapes);
  if (!zones.length) return g;
  if (rotary.on) { lastGcodeWarnings.push(t("ko.rotary")); return g; }
  const dia = Math.max(0, ...used.map((s: any) => { const tl = toolForShape(s); return tl ? cutDiameter(tl) : 3; }));
  const note = `(${ascii(tMm("gc.keepOut"))})`;
  const r: ReturnType<typeof applyKeepOuts> = yield { cmd: "post_keepouts", args: { gcode: g, zones, radius: dia / 2, note }, ts: () => applyKeepOuts(g, zones, { radius: dia / 2, note }) };
  if (r.raised) lastGcodeNotes.push(t("ko.raised", { n: r.raised }));
  if (r.unsure) lastGcodeWarnings.push(t("ko.unsure"));
  for (const h of r.hits) {
    lastGcodeWarnings.push(t(h.kind === "cut" ? "ko.hitCut" : "ko.hitRapid", { zone: h.zone + 1, form: h.label || "?" }));
  }
  return r.gcode;
}

/**
 * Drehachse (Laser und Fräse): Y auf den Umfang umrechnen (Y-Anschluss) oder in eine A-Achse (Grad),
 * Bögen in Geraden, Vorschub auf der Oberfläche – siehe rotary.ts / rotaryWrap.ts
 */
function* rotaryGcodeGen(gcode: string, shapes: any[]): PostGen<string | null> {
  const chk = rotaryCheck();
  if (chk.block) { lastGcodeWarnings.unshift(chk.block); return null; }
  if (chk.warn) lastGcodeWarnings.push(chk.warn);
  const out = outsideBand(shapes, shapeBounds);
  if (out) lastGcodeWarnings.push(t("rot.outside", { n: out, c: circumference().toFixed(1) }));
  lastGcodeWarnings.push(...stockShapeWarnings(shapes, shapeBounds));
  if (!isLaser()) {
    // tiefer als bis zur Mitte geht auf dem Zylinder nicht
    const deep = Math.max(0, ...shapes.map((s: any) => Math.abs(Number(s.millingDepth) || 0)));
    if (deep >= minRadius(rotary)) lastGcodeWarnings.push(t("rot.tooDeep", { d: deep, r: +minRadius(rotary).toFixed(2) }));
  }
  const r: { gcode: string } | { error: string } = yield* rotaryGen(gcode);
  if ("error" in r) { lastGcodeWarnings.unshift(r.error); return null; }
  return r.gcode;
}

/** Alle Formen auf der verbrauchten Fläche lagen -> nichts zu schneiden */
let allSkipped = false;

/** Meldung, wenn generateGcode() nichts geliefert hat */
export const noGcodeMessage = () => allSkipped ? t("stock.allSkipped") : (lastGcodeWarnings[0] || t("gcw.noObjects"));

/** Formen, die wegen verbrauchter Fläche nicht geschnitten werden (ganze Gruppe, wenn ein Teil davon betroffen ist) */
function usedAreaShapes(shapes: any[]): Set<any> {
  const out = new Set<any>();
  if (!stockOptions.skipUsed || !hasUsedArea()) return out;
  const groups = new Set<string>();
  for (const s of shapes) if (shapeOnUsedArea(s)) { out.add(s); if (s.groupId) groups.add(s.groupId); }
  if (groups.size) for (const s of shapes) if (s.groupId && groups.has(s.groupId)) out.add(s);
  return out;
}

/** Der G-Code der Formen, sofort (generateGcode ohne Warten): Rust als WebAssembly – dieselbe Rechnung wie in der App */
const generateGcodeInner = (shapes: any): string | null => {
  lastGcodeWarnings = []; lastThreads = []; lastSectionTools = [];
  const g = takeInner(innerNow(shapes), shapes);
  return g === "empty" ? null : g;
};


/**
 * G-Code erzeugen und in der Konsole anzeigen.
 */
/**
 * G-Code erzeugen und per Speichern-Dialog als .gcode-Datei ablegen.
 */
export async function exportGcodeToFile(shapes: any, appendToConsole: (t: string) => void, fileName = "cnc-auftrag.gcode") {
  // Post-Prozessor (post/): nur die Datei. GRBL in mm liefert genau den Text von generateGcode()
  // die Einstellungen des Post-Prozessors gelten nur, solange cam.ts rechnet und der Auftrag für Rust entsteht – beides
  // geschieht sofort (vor dem ersten Warten); withPost setzt sie danach gleich zurück, die Antwort kommt später
  const made = await withPost(() => generateGcodeFull(shapes)), neutral = made.gcode;
  if (!neutral) { appendToConsole(made.none); return; }
  made.warnings.forEach(w => appendToConsole(`${t("log.warning")} ${w}`));
  made.notes.forEach(n => appendToConsole(n));
  const gcode = await postedText(neutral, appendToConsole);
  if (gcode === null) return;
  fileName = postFileName(fileName);

  try {
    const filePath = await save({
      title: t("rp.saveGcode"),
      defaultPath: fileName,
      filters: [
        { name: t("stream.dlgFilter"), extensions: postExtensions() }
      ]
    });

    if (filePath) {
      // FIX: writeFile will Bytes sehen - TextEncoder macht aus dem String ein Uint8Array!
      await writeFile(filePath, encoder.encode(gcode));
      appendToConsole(t("gcw.saved", { p: filePath }));
    }
  } catch (err) {
    appendToConsole(t("gcw.saveError", { e: String(err) }));
  }
}

/** Plotter in the G-code path (simulation, „To machine“, „Save G-code“): Rust's G-code when the format is G-code */
async function plotterGcode(allShapes: any): Promise<GcodeResult> {
  const { plotterJob, askPlotter, plotterWarnTexts, plotterSettings } = await import("./plotterJob");
  const none = (msg: string, warnings: string[] = []): GcodeResult => ({ gcode: null, warnings, notes: [], threads: [], sectionTools: [], none: msg });
  if (plotterSettings.format !== "gcode") return none(t("plt.hpglHere"));
  const { job, images } = plotterJob(allShapes);
  const res = await askPlotter(job);
  if (!res.ok) return none(res.no);
  const warnings = plotterWarnTexts(res.r);
  if (images) warnings.unshift(t("plt.w.images", { n: images }));
  if (!res.r.text) return none(warnings[0] || t("gcw.noObjects"), warnings);
  lastGcodeSource = "plotter.rs";
  return { gcode: res.r.text, warnings, notes: [], threads: [], sectionTools: [], none: "" };
}
