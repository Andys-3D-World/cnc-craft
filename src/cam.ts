import { save, open } from "@tauri-apps/plugin-dialog";
import { join } from "@tauri-apps/api/path";
import { writeFile } from "@tauri-apps/plugin-fs";
import { toolForShape, getTools, activeTool, MillingTool, cutDiameter } from "./toolLibrary";
import { shapeBounds } from "./shapeTransform";
import { arcFit } from "./arcFit";
import { t, ascii, tMm } from "./i18n/i18n";
import { getMachineMode, isLaser, isLathe, isMill, isPlasma, isPlotter } from "./machineMode";
import { latheGcode, latheGcodeFromDesign, type LatheResult } from "./lathe/latheJob";
import { rotary, rotaryStep, rotaryRefusal, outsideBand, circumference, rotaryCheck, stockShapeWarnings } from "./rotary";
import { minRadius } from "./rotaryStock";
import { stockWarnings, stockOptions, hasUsedArea, shapeOnUsedArea, ownStock } from "./stock";
import { groupBounds } from "./shapeTransform";
import { ThreadInfo } from "./threadMill";
import { isKeepOut, type KeepHit } from "./keepOut";
import { zonesFromShapes } from "./keepOutShapes";
import { state as appState } from "./main";
import { twoSidedJob } from "./twoSidedJob";
import type { Side } from "./twoSided";
import { withPost, postedText, postFileName, postExtensions } from "./post/postExport";
import { postSetting } from "./post/postSetting";
import { postCtx } from "./post/postContext";
import { probeSettings } from "./probe";
import { millJob, jobTools, nonFinite } from "./camJob";
import { askRust, askRustNow, buildJob as build, gcodeLog, millSpindle, ownLines, refusalText, type Asked, type RustWarn } from "./gcodeRust";
import { laserJob, laserBody } from "./laserJob";
import { plasmaJob } from "./plasmaJob";
import { rustNow } from "./wasm/rustNow";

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
 * Teilt die Formen nach Werkzeug auf und legt die Reihenfolge fest (Übersicht „Werkzeuge im Auftrag“) – gerechnet in
 * Rust (src-tauri/src/toolgroups.rs, als WebAssembly), dieselbe Ordnung wie im G-Code:
 *  1. Gewinde zum Schluss, 2. Werkzeuge, die Teile ausschneiden, zuletzt, 3. sonst kleineres Werkzeug zuerst, dann
 *  Reihenfolge in der Bibliothek; Restmaterial ({ restOf: Form }) als eigener Durchgang mit dem kleineren Werkzeug
 */
export function orderToolGroups(shapes: any[]): ToolGroup[] {
  const lib = getTools();
  const at = activeTool ? lib.indexOf(activeTool) : -1;
  const list: MillingTool[] = activeTool && at < 0 ? [...lib, activeTool] : lib;
  type Item = { at: number } | { shape: any } | { restOf: Item; id: string };
  const r = rustNow<{ tool: number | null; shapes: Item[] }[]>("tool_groups",
    { shapes, lib: list, libLen: lib.length, active: activeTool ? (at < 0 ? lib.length : at) : null }, nonFinite);
  if (!r) throw new Error("tool groups: no answer from Rust (WebAssembly)");
  const one = (i: Item): any => {
    if ("at" in i) return shapes[i.at];
    if ("shape" in i) return i.shape;
    const s = one(i.restOf);
    return { restOf: s, millingMode: s.millingMode, id: i.id };
  };
  return r.map(g => ({ tool: g.tool === null ? null : list[g.tool], shapes: g.shapes.map(one) }));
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
/**
 * flat: Drehachse nicht umrechnen (Simulation zeigt die abgewickelte Fläche)
 * side: nur bei „Zweiseitig fräsen“ (twoSidedJob.ts) – Programm dieser Seite statt der gezeigten.
 * Ohne Zweiseitig ändert sich nichts: derselbe G-Code wie immer.
 */
export const generateGcode = (allShapes: any, opts: { flat?: boolean; side?: Side } = {}): string | null => {
  const p = gcodePrep(allShapes, opts);
  if ("done" in p) return p.done;
  const g = generateGcodeInner(p.forInner, p.stockUnder), steps = g ? p.steps() : null;
  return p.finish(g, steps ? finished(askRustNow<Finished>("gcode_finish", { gcode: g, steps }, j => j)) : null);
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
  // What the caller set for this program (withPost: other controller / tool table; long board: no re-measure points)
  // is read now: the run itself starts later in the queue, when the caller has already put the values back.
  const own: RunSettings = { foreign: postCtx.foreign, toolTable: postCtx.toolTable, drOn: probeSettings.drOn };
  const run = gcodeQueue.then(() => withRunSettings(own, () => generateGcodeFullNow(allShapes, opts)));
  gcodeQueue = run.catch(() => {});
  return run;
}

type RunSettings = { foreign: boolean; toolTable: boolean; drOn: number };
/** The caller's settings hold for the whole run (also after its waits); afterwards the values from before come back */
async function withRunSettings<T>(own: RunSettings, fn: () => Promise<T>): Promise<T> {
  const before: RunSettings = { foreign: postCtx.foreign, toolTable: postCtx.toolTable, drOn: probeSettings.drOn };
  postCtx.foreign = own.foreign; postCtx.toolTable = own.toolTable; probeSettings.drOn = own.drOn;
  try { return await fn(); } finally {
    // back to the values from before – only where nobody changed them meanwhile (e.g. the re-measure setting)
    if (postCtx.foreign === own.foreign) postCtx.foreign = before.foreign;
    if (postCtx.toolTable === own.toolTable) postCtx.toolTable = before.toolTable;
    if (probeSettings.drOn === own.drOn) probeSettings.drOn = before.drOn;
  }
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
    const r = await latheGcode(allShapes);
    if (r.refused) { refuse(r.refused); return result(null); }
    latheDone(r);
    lastGcodeSource = "rust";
    gcodeLog(`gcode: lathe G-code (${r.gcode ? r.gcode.split("\n").length : 0} lines)`);
    return result(r.gcode);
  }
  // Fräse, Laser, Plasma: der G-Code der Formen kommt allein aus Rust (App: über die Brücke, sonst als WebAssembly);
  // kann Rust ihn nicht, gibt es eine Meldung statt G-Code. Die Schritte danach (Bogen-Glättung, Sperrzonen, Drehachse)
  // ebenfalls in Rust (gcode_finish); geht es über die Brücke nicht, dieselbe Rechnung als WebAssembly
  const prep = gcodePrep(allShapes, opts);
  if ("done" in prep) return result(prep.done);
  const inner = takeInner(await innerInRust(prep.forInner, prep.stockUnder), prep.forInner);
  if (inner === null) return result(null);
  if (inner === "empty") return result(prep.finish(null, null));
  const steps = prep.steps();
  if (!steps) return result(prep.finish(inner, null));
  const ask = { gcode: inner, steps };
  let a = await askRust<Finished>("gcode_finish", ask, j => j);
  if (!a.ok) { gcodeLog(`gcode_finish: ${a.no} – asking the WebAssembly`); a = askRustNow<Finished>("gcode_finish", ask, j => j); }
  return result(prep.finish(inner, finished(a)));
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

const latheDone = (r: LatheResult) => { lastGcodeWarnings = r.warnings; lastGcodeNotes = r.notes; lastThreads = []; lastSectionTools = []; allSkipped = false; };

/** Antwort von Rust (gcodefinish.rs): der fertige Text und was die Schritte gefunden haben */
interface Finished {
  gcode: string | null; arc?: { before: number; after: number; arcs: number }; keep?: { raised: number; unsure: boolean; hits: KeepHit[] };
  rotary?: boolean; rotaryError?: Parameters<typeof rotaryRefusal>[0]; fit?: { outside: number; deepest: number };
}
/** ohne Antwort kein G-Code: die Schritte (Sperrzonen!) dürfen nicht einfach fehlen */
function finished(a: Asked<Finished>): Finished {
  if (!a.ok) throw new Error(a.no);
  return a.r;
}
interface Prep {
  /** die Formen, aus denen der G-Code entsteht */
  forInner: any[];
  /** Zweiseitig: wie viel Material an der Stelle einer Form noch unter der Oberseite liegt (Zwiebelhaut), je Form-Kennung */
  stockUnder: Map<string, number> | null;
  /** was Rust nach dem G-Code noch rechnen soll (gcodefinish.rs); null = nichts */
  steps: () => Record<string, unknown> | null;
  /** Hinweise dazu; r = Antwort auf steps */
  finish: (g: string | null, r: Finished | null) => string | null;
}

/** eigene G-Code-Zeilen für die gewählte Maschinen-Art (Fenster: src-ui/ownlines.rs) */
const ownNow = () => ownLines(getMachineMode(), [`(${ascii(tMm("gc.own"))})`, `(${ascii(tMm("gc.ownEnd"))})`]);

/** Vorbereitung ohne den G-Code der Formen. { done } = Drehbank/Plotter (schon fertig) */
function gcodePrep(allShapes: any, opts: { flat?: boolean; side?: Side }): { done: string | null } | Prep {
  // DREHBANK: ganz eigenes Programm (X/Z), nichts von den Fräs-Schritten unten gilt dort
  // PLOTTER: only Rust writes it (plotter.rs) and that needs waiting – generateGcodeFull() asks it, this quick path has none
  if (isPlotter()) {
    lastGcodeWarnings = [t("plt.noQuick")]; lastGcodeNotes = []; lastThreads = []; lastSectionTools = []; allSkipped = false;
    return { done: null };
  }
  if (isLathe()) {
    const res = latheGcodeFromDesign(allShapes);
    latheDone(res);
    return { done: res.gcode };
  }
  const two = twoSidedJob(allShapes, opts.side);
  if (two) allShapes = two.shapes;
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
  // Drehachse (Laser und Fräse); fest für diesen Auftrag, auch wenn sie während des Rechnens umgestellt wird
  const wraps = rotary.on && !opts.flat && !isPlasma();
  const own = ownNow();
  // Fräse: Umrichter über M8 und Wartezeit nach dem Spindelstart (spindlestart.rs) – ohne Einstellung derselbe G-Code
  const spindle = isMill() ? millSpindle(k => tMm(k)) : null;
  const steps = (): Record<string, unknown> | null => {
    const zones = isMill() && !rotary.on ? zonesFromShapes(two ? two.shapes : appState.shapes) : [];
    const s = {
      // Arc Fitting: nach Vorschub-Anpassung und Nachmess-Punkten, nur Fräse, nicht mit Drehachse (arcFit.ts)
      arc: arcFit.on && isMill() && !rotary.on ? { tol: arcFit.tol } : null,
      // Sperrzonen (keepOut.ts): Eilfahrten anheben, Schnitte hinein melden
      keep: zones.length ? { zones, radius: widest(used) / 2, note: `(${ascii(tMm("gc.keepOut"))})` } : null,
      // Drehachse (Laser und Fräse): Y auf den Umfang oder in eine A-Achse umrechnen – siehe rotary.ts
      rotary: wraps && !rotaryCheck().block ? rotaryStep() : null,
      fit: two ? null : stockBoxes(used),
      own: own && !own.bad ? own : null,
      spindle,
    };
    return Object.values(s).some(Boolean) ? s : null;
  };
  const finish = (g: string | null, r: Finished | null): string | null => {
    // nach einem await (generateGcodeChecked) können andere Aufrufe diesen Wert geändert haben
    allSkipped = skipped.size > 0 && skipped.size === shapes.length;
    if (g) {
      const { arc, keep } = r ?? {};
      if (arc?.arcs) lastGcodeNotes.push(t("arc.result", { before: arc.before, after: arc.after, arcs: arc.arcs, pct: Math.round((1 - arc.after / arc.before) * 100) }));
      // mit Drehachse gibt es keine feste Fläche → nur Hinweis
      if (isMill() && rotary.on && zonesFromShapes(two ? two.shapes : appState.shapes).length) lastGcodeWarnings.push(t("ko.rotary"));
      if (keep?.raised) lastGcodeNotes.push(t("ko.raised", { n: keep.raised }));
      if (keep?.unsure) lastGcodeWarnings.push(t("ko.unsure"));
      for (const h of keep?.hits ?? []) lastGcodeWarnings.push(t(h.kind === "cut" ? "ko.hitCut" : "ko.hitRapid", { zone: h.zone + 1, form: h.label || "?" }));
      if (wraps) g = rotaryNotes(used, r);
      else if (r) g = r.gcode;
    }
    if (skipped.size && !allSkipped) lastGcodeWarnings.push(t("stock.skipped", { n: skipped.size }));
    else if (g && !two) lastGcodeWarnings.push(...stockWarnings(shapes, n => t("stock.gcodeWarn", { n })));
    if (g && r?.fit) lastGcodeWarnings.push(...fitWarnings(r.fit));
    if (g && own) (own.bad ? lastGcodeWarnings : lastGcodeNotes).push(t(own.bad ? "glines.bad" : "glines.in"));
    if (g && two) { g = two.header + g; lastGcodeWarnings.push(...two.warnings); }
    return g;
  };
  return { forInner, stockUnder: two ? two.stockUnder : null, steps, finish };
}

/** dickster Fräser der Formen (für Sperrzonen) */
const widest = (shapes: any[]) => Math.max(0, ...shapes.map((s: any) => { const tl = toolForShape(s); return tl ? cutDiameter(tl) : 3; }));

type RustInner = { ok: true; gcode: string | null; warnings: string[]; threads: ThreadInfo[]; sectionTools: (MillingTool | null)[]; what: string; ms: number } | { ok: false; no: string };

/**
 * NUR RUST (App): der G-Code der Formen aus Rust – mit denselben Eingaben wie generateGcodeInner (gcodeRust.ts).
 * Der Auftrag entsteht sofort (vor dem ersten Warten): spätere Änderungen an der Zeichnung ändern ihn nicht mehr.
 * { ok: false } = Rust kann es nicht, das Fenster rechnet wie bisher.
 */
type InnerQ = { cmd: string; job: Record<string, unknown> | { no: string }; args: (job: Record<string, unknown>) => Record<string, unknown> | Uint8Array; good: (r: any) => boolean };
const innerQ = <X>(cmd: string, job: Record<string, unknown> | { no: string }, args: InnerQ["args"], good: (r: X) => boolean): InnerQ => ({ cmd, job, args, good });

/** Der G-Code der Formen in Rust – App: über die Brücke (warten), sonst und für generateGcode() sofort als WebAssembly */
async function innerInRust(shapes: any[], stockUnder: Map<string, number> | null): Promise<RustInner> {
  const it = innerGen(shapes, stockUnder);
  let r = it.next(undefined as unknown as Asked<any>);
  while (!r.done) { const q = r.value; r = it.next(await askRust(q.cmd, q.job, q.args, q.good)); }
  return r.value;
}
function innerNow(shapes: any[], stockUnder: Map<string, number> | null): RustInner {
  const it = innerGen(shapes, stockUnder);
  let r = it.next(undefined as unknown as Asked<any>);
  while (!r.done) { const q = r.value; r = it.next(askRustNow(q.cmd, q.job, q.args, q.good)); }
  return r.value;
}

/** Auftrag bauen und Rust fragen (yield), Antwort in Hinweise/Gewinde/Werkzeuge übersetzen */
function* innerGen(shapes: any[], stockUnder: Map<string, number> | null): Generator<InnerQ, RustInner, Asked<any>> {
  if (shapes.length === 0) return { ok: false, no: "no shapes" };
  const tr = (ws: RustWarn[]) => ws.map(w => t(w.key, Object.fromEntries(w.p)));
  const someText = (g: unknown) => typeof g === "string" && g.trim() !== "";
  if (isLaser()) {
    const job = build(() => laserJob(shapes));
    const own = ownNow();
    if (own?.between?.length && !("no" in job)) (job as Record<string, unknown>).between = [own.notes[0], ...own.between, own.notes[1]];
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
  const job = build(() => millJob(rest, fallbackDepth, pocketStrategy, { images, stockUnder }));
  const tools = "no" in job ? [] : jobTools.get(job) || [];
  type Reply = { gcode: string; warnings: RustWarn[]; threads: unknown[]; sectionTools: (number | null)[] };
  const a: Asked<Reply> = yield innerQ<Reply>("millgcode_make", job, j => ({ job: j }), r => someText(r.gcode) && Array.isArray(r.warnings) && Array.isArray(r.sectionTools));
  if (!a.ok) return a;
  return {
    ok: true, gcode: a.r.gcode, warnings: tr(a.r.warnings), threads: a.r.threads as ThreadInfo[], what: "mill", ms: a.ms,
    sectionTools: a.r.sectionTools.map(i => (i === null ? null : tools[i] ?? null))
  };
}

/** Passt der Auftrag ins eingetragene Rohteil? null = keine Maße eingetragen */
function stockBoxes(used: any[]) {
  const s = ownStock();
  if (!s || (rotary.on && !isPlasma())) return null;
  const boxes = used.map((sh: any) => groupBounds([sh])).filter((b): b is NonNullable<typeof b> => !!b)
    .map(b => ({ x0: b.minX / MM_TO_PIXEL, y0: b.minY / MM_TO_PIXEL, x1: b.maxX / MM_TO_PIXEL, y1: b.maxY / MM_TO_PIXEL }));
  return { boxes, stock: { x: s.x, y: s.y, w: s.w, h: s.h } };
}
/** Nur Hinweise */
function fitWarnings(fit: { outside: number; deepest: number }): string[] {
  const s = ownStock(), out: string[] = [], mm = (v: number) => +v.toFixed(2);
  if (!s) return out;
  if (fit.outside) out.push(t("stock.outside", { n: fit.outside, w: mm(s.w), h: mm(s.h) }));
  const deep = -fit.deepest;
  // bis 1 mm in die Opferplatte ist beim Durchfräsen üblich
  if (isMill() && s.thick > 0 && deep > s.thick + 1) out.push(t("stock.tooDeep", { z: mm(deep), t: mm(s.thick), d: mm(deep - s.thick) }));
  return out;
}

/** Drehachse: Hinweise; null = so geht es nicht (Meldung ganz vorne) */
function rotaryNotes(shapes: any[], r: Finished | null): string | null {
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
  if (r?.rotaryError) lastGcodeWarnings.unshift(rotaryRefusal(r.rotaryError));
  // nur ein wirklich umgerechnetes Programm
  return r?.rotary ? r.gcode : null;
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
const generateGcodeInner = (shapes: any, stockUnder: Map<string, number> | null): string | null => {
  lastGcodeWarnings = []; lastThreads = []; lastSectionTools = [];
  const g = takeInner(innerNow(shapes, stockUnder), shapes);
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
  // the post-processor settings are set by withPost while generateGcodeFull is called; generateGcodeFull keeps them for
  // its own run (which starts later in the queue) – withPost puts them back right away
  const made = await withPost(() => generateGcodeFull(shapes)), neutral = made.gcode;
  if (!neutral) { appendToConsole(made.none); return; }
  made.warnings.forEach(w => appendToConsole(`${t("log.warning")} ${w}`));
  made.notes.forEach(n => appendToConsole(n));
  // post setting "one file per tool" and more than one tool: a folder with one complete program per tool
  if (postSetting.split && made.sectionTools.length > 1) return saveToolFiles(neutral, made.sectionTools, postFileName(fileName), appendToConsole);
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

/**
 * One file per tool: Rust splits the neutral program (src-tauri/src/toolsplit.rs, checks every part), each part goes
 * through the post-processor, then all are written into ONE folder picked in the dialog. The dialog allows exactly the
 * files directly in that folder (plugin-dialog scope); the names come from Rust and contain no folders.
 */
async function saveToolFiles(neutral: string, tools: (MillingTool | null)[], fileName: string, log: (t: string) => void) {
  const lib = getTools();
  const r = rustNow<{ ok: boolean; why?: string; parts?: { file: string; gcode: string }[] }>("gcode_split_tools", {
    gcode: neutral, name: fileName, tools: tools.map(tl => ({ num: tl ? lib.indexOf(tl) + 1 : 0, name: tl ? tl.name : "Standard" })),
  });
  if (!r?.ok || !r.parts) {
    const why = String(r?.why ?? "structure").split(":");
    log(t("post.split.failed", { why: why[0] === "part" ? t("post.split.why.part", { n: why[1], why: t("post.split.why." + why[2]) }) : t("post.split.why.structure") }));
    return;
  }
  const parts = r.parts, texts: string[] = [];
  for (const p of parts) { const g = await postedText(p.gcode, log); if (g === null) return; texts.push(g); }
  try {
    const dir = await open({ directory: true, title: t("post.split.pick", { n: parts.length }) });
    if (typeof dir !== "string") return;
    for (let i = 0; i < parts.length; i++) await writeFile(await join(dir, parts[i].file), encoder.encode(texts[i]));
    log(t("post.split.saved", { n: parts.length, p: dir }));
    parts.forEach(p => log(`  ${p.file}`));
  } catch (err) {
    log(t("gcw.saveError", { e: String(err) }));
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
