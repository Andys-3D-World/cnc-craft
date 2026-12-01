import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { activeTool, toolForShape, getTools, getTool, MillingTool, DEFAULT_PLUNGE, toolNumber, cutDiameter, routerDial, toolSettings } from "./toolLibrary";
import { resolveCut, cleanCutData } from "./millProfiles";
import { toolChangeGcode } from "./toolChange";
import { berechne3PunktBogen } from "./arcEngine";
import { offsetPolygon, polygonArea, pointInPoly, simplifyPolygon, simplifyPolyline, P } from "./polyOffset";
import { pocketPaths, pocketWallPaths, PocketStrategy } from "./pocket";
import { vcarvePaths } from "./vcarve";
import { CONE_TYPES } from "./toolLibrary";
import { tabSettings, tabCenters, cumulative, pointAt, TabSettings } from "./tabs";
import { cloneShape, convertToPolyline, makeEllipsePoints, shapeBounds, shapeToPaths } from "./shapeTransform";
import { expandOps } from "./ops";
import { spindleCode } from "./spindleDir";
import { cleanMillDir, orientLoop, circleCmd, arcNeedsReverse } from "./millDir";
import { arcFit, fitArcs } from "./arcFit";
import { leadOptions, leadAtPoint, planLead, planLeadAtStart, distToPath, LeadMove, LeadOpts, LeadPlan } from "./millLead";
import { t, ascii, tMm } from "./i18n/i18n";
import { isLaser, isLathe, isMill, isPlasma, isPlotter } from "./machineMode";
import { generatePlasmaGcode } from "./plasmaCam";
import { generateLaserGcode } from "./laserCam";
import { latheGcodeFromDesign, latheGen } from "./lathe/latheJob";
import { rotary, rotaryGen, outsideBand, circumference, rotaryCheck, stockShapeWarnings } from "./rotary";
import { minRadius } from "./rotaryStock";
import { stockWarnings, stockOptions, hasUsedArea, shapeOnUsedArea, ownStock } from "./stock";
import { countOutside, deepestZ } from "./stockFit";
import { inputsNow } from "./editor/inputsRust";
import { groupBounds } from "./shapeTransform";
import { adaptFeed, feedAdapt } from "./feedAdapt";
import { threadPath, ThreadInfo } from "./threadMill";
import { facingPath } from "./facing";
import { DRIFT_SLOT, placeDriftPoints } from "./driftPoints";
import { probeSettings } from "./probe";
import { parseGcodeProgram } from "./sim/gcodeParser";
import { applyKeepOuts, isKeepOut } from "./keepOut";
import { zonesFromShapes } from "./keepOutShapes";
import { state as appState } from "./main";
import { optimizeCutOrder, CutItem } from "./cutOrder";
import { applyCut, applyCutClosed, cutStartOf, hasCutSetting, overridesMillDir } from "./cutSetting";
import { twoSidedJob } from "./twoSidedJob";
import type { Side } from "./twoSided";
import { fluteFits, flutePasses, fluteSettings, type FluteOpts } from "./fluting";
import { helixZ, trochoidPlan, troFits, troSettings } from "./trochoid";
import { depthPasses, skinFeed, skinPlan, skinRole, skinSettings, type SkinPlan, type SkinSettings } from "./onionSkin";
import { postCtx } from "./post/postContext";
import { withPost, postedText, postFileName, postExtensions } from "./post/postExport";
import { shadowMill, rustChecked, setChecking, millJob, jobTools } from "./camJob";
import { askRust, gcodeInApp, gcodeLog, type RustWarn } from "./gcodeRust";
import { recordPost, notePost, takePost, checkPost, recordingPost, postInApp, runPostSync, runPostRust, RustRefused, type PostStep, type PostGen } from "./camPost";
import { laserJob, laserBody } from "./laserJob";
import { plasmaJob } from "./plasmaJob";
import { isInch } from "./units";

const MM_TO_PIXEL = 2;
const SAFE_Z = 5.0;       // Sicherheitsabstand über dem Werkstück

// FIX: TextEncoder wandelt Strings in das Byte-Format um, das writeFile braucht
const encoder = new TextEncoder();

/** Hinweise aus der letzten G-Code-Erzeugung (werden in der Konsole angezeigt) */
/**
 * Konturen vor dem Fräsen vereinfachen: Punkte, die weniger als 0,005 mm von der Linie ihrer Nachbarn abweichen,
 * fallen weg (weit unter dem, was eine Fräse fahren kann). Fein aufgelöste Konturen (STL-Schnitt, nachgezeichnete
 * Bilder, DXF aus vielen Stückchen) haben sonst tausende Punkte: Versetzen um den Fräser-Radius dauert dann ~50×
 * länger und der G-Code wird viel länger – die Maschine fährt lauter Mini-Stücke (ruckelig).
 * Ecken bleiben immer erhalten (sie weichen weit ab).
 */
export const CAM_SIMPLIFY_MM = 0.005;
function simplifyMm(pts: P[], closed: boolean): P[] {
  if (pts.length < 8) return pts;
  return closed ? simplifyPolygon(pts, CAM_SIMPLIFY_MM) : simplifyPolyline(pts, CAM_SIMPLIFY_MM);
}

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

/** Name des Fenster-Ereignisses, wenn eine Prüfung im Hintergrund (preview) einen Unterschied findet – main.ts schreibt dann den Hinweis in die Konsole */
export const RUST_DIFF_EVENT = "cnc-rust-diff";

/**
 * Wie generateGcodeChecked(), gibt aber Hinweise, Gewinde und Werkzeuge gleich mit zurück (für alle, die darauf warten).
 * preview: true = für Vorschauen (Simulation, 3D-Ansicht, Kosten, Einrichteblatt …). Die Antwort kommt sofort mit dem
 * G-Code aus dem TypeScript; der Vergleich mit Rust läuft danach im Hintergrund. Findet er einen Unterschied, kommt der
 * Hinweis über das Ereignis RUST_DIFF_EVENT in die Konsole. Was an die Maschine oder in eine Datei geht, wartet weiter.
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
  /** Rust kann den Auftrag nicht: kein G-Code, eine Meldung (ein Bild lädt noch, ein Wert ist keine Zahl, sonst der Grund) */
  const refused = (why: string): GcodeResult => {
    console.warn("G-code: Rust could not make it, no G-code –", why);
    gcodeLog(`gcode: Rust could not make it (${why}) – no G-code`);
    const safe = why.replace(/[^\w .:,=\/()+-]/g, "").slice(0, 160);
    lastGcodeWarnings = [/image is not loaded/.test(why) ? t("gcw.imageLoading") : /not a number/.test(why) ? t("gcw.notNumber") : t("gcw.rustNo", { why: safe })];
    lastGcodeNotes = []; lastThreads = []; lastSectionTools = []; allSkipped = false;
    lastGcodeSource = "refused: " + why;
    return result(null);
  };
  /**
   * Die Schritte nach dem G-Code der Formen (Bogen-Glättung, Sperrzonen, Drehachse): das TypeScript rechnet sie wie
   * immer, Rust rechnet dieselben daneben (camPost.ts). Der Text ist derselbe; weicht Rust ab, kommt ein Hinweis dazu.
   */
  const finished = async (finish: (g: string | null) => string | null, g: string | null): Promise<GcodeResult> => {
    recordPost();
    let res: GcodeResult, steps: PostStep[];
    try { res = result(finish(g)); } finally { steps = [...pre, ...takePost()]; }
    const diff = await checkPost(steps);
    if (diff) { console.warn("post step: Rust differs from the TypeScript, the TypeScript result is used –", diff); res.notes.push(t("gcw.rustDiff")); }
    return res;
  };
  let pre: PostStep[] = [];
  // NUR RUST – Drehbank: Bahnen und G-Code aus Rust (lathe.rs); kann Rust nicht, gibt es eine Meldung statt G-Code
  if (gcodeInApp() && isLathe()) {
    let r: { gcode: string | null; warnings: string[]; notes: string[] };
    try { r = await runPostRust(latheGen(allShapes), () => {}, true); } catch (e) {
      if (!(e instanceof RustRefused)) throw e;
      return refused(e.cmd + ": " + e.why);
    }
    lastGcodeWarnings = r.warnings; lastGcodeNotes = r.notes; lastThreads = []; lastSectionTools = []; allSkipped = false;
    lastGcodeSource = "rust";
    gcodeLog(`gcode: lathe G-code (${r.gcode ? r.gcode.split("\n").length : 0} lines)`);
    return result(r.gcode);
  }
  // NUR RUST (nicht Drehbank): der G-Code der Formen kommt aus Rust; kann Rust ihn nicht, gibt es eine Meldung statt G-Code
  // (kein Ersatz aus dem Fenster mehr – was an die Maschine geht, rechnet allein Rust)
  if (gcodeInApp() && !isLathe()) {
    const prep = gcodePrep(allShapes, opts);
    if (!("done" in prep)) {
      const asked = await innerInRust(prep.forInner);
      if (asked.ok) {
        lastGcodeWarnings = asked.warnings; lastThreads = asked.threads; lastSectionTools = asked.sectionTools; lastGcodeNotes = [];
        lastGcodeSource = "rust";
        gcodeLog(`gcode: ${asked.what} G-code from Rust only (${asked.gcode ? asked.gcode.split("\n").length : 0} lines, ${Math.round(asked.ms)} ms), the window did not make it`);
        // die Schritte danach (Bogen-Glättung, Sperrzonen, Drehachse) ebenfalls in Rust; scheitert einer, rechnet ihn das Fenster
        const g = await runPostRust(prep.finishGen(asked.gcode), (cmd, why) => { console.warn(`${cmd}: Rust could not, the window does –`, why); gcodeLog(`${cmd}: Rust could not (${why}) – the window did this step`); });
        return result(g);
      }
      // nichts zu rechnen: dieselben Hinweise wie bisher (nur Bilder bei Fräse/Plasma, keine Formen)
      if (asked.no === "only images" || asked.no === "no shapes") {
        const images = prep.forInner.filter((s: any) => s.type === "image").length;
        const folds = isPlasma() ? prep.forInner.filter((s: any) => s.type !== "image" && s.foldLine).length : 0;
        lastGcodeWarnings = [...(images ? [t("img.onlyLaser", { n: images })] : []), ...(folds ? [t("fold.plasmaSkipped", { n: folds })] : [])];
        lastThreads = []; lastSectionTools = [];
        lastGcodeSource = "rust";
        return result(prep.finish(null));
      }
      return refused(asked.no);
    }
  }
  setChecking(true);
  // schon der G-Code der Formen kann einen geprüften Schritt haben (Laser): ab hier merken
  recordPost();
  let run: ReturnType<typeof gcodeRun>;
  try { run = gcodeRun(allShapes, opts); } finally { setChecking(false); pre = takePost(); }
  lastGcodeSource = "cam.ts";
  if ("done" in run) {
    // Drehbank: fertig – geprüft wird, was dabei gemerkt wurde (lathe.rs)
    const res = result(run.done);
    if (opts.preview) { void backgroundCheck(null, pre); return res; }
    const diff = await checkPost(pre);
    if (diff) { console.warn("post step: Rust differs from the TypeScript, the TypeScript result is used –", diff); res.notes.push(t("gcw.rustDiff")); }
    return res;
  }
  if (opts.preview) {
    // Vorschau: sofort antworten (derselbe Text, den die Prüfung bestätigt oder verwirft), prüfen im Hintergrund.
    // rustChecked baut seinen Auftrag sofort (vor dem ersten Warten) – also bevor die nächste Rechnung lastInner ändert
    const mill = run.inner && isMill() ? rustChecked(run.inner) : null;
    recordPost();
    let res: GcodeResult, steps: PostStep[];
    try { res = result(run.finish(run.inner)); } finally { steps = [...pre, ...takePost()]; }
    void backgroundCheck(mill, steps);
    return res;
  }
  if (!run.inner || !isMill()) return finished(run.finish, run.inner);
  // was cam.ts beim Fräs-G-Code gemeldet hat (Hinweise, Gewinde, Werkzeuge) – das await unten kann andere Aufrufe dazwischenlassen
  const mine = { warnings: lastGcodeWarnings, threads: lastThreads, tools: lastSectionTools };
  const r = await rustChecked(run.inner);
  lastGcodeNotes = [];
  let inner = run.inner;
  if (r.ok) {
    inner = r.gcode;
    lastGcodeWarnings = r.warnings; lastThreads = r.threads as ThreadInfo[]; lastSectionTools = r.sectionTools;
    lastGcodeSource = "rust";
  } else {
    lastGcodeWarnings = mine.warnings; lastThreads = mine.threads; lastSectionTools = mine.tools;
    lastGcodeSource = "cam.ts: " + r.no;
    if (r.differs) { console.warn("millgcode: Rust differs from cam.ts, cam.ts is used –", r.no); lastGcodeNotes.push(t("gcw.rustDiff")); }
  }
  return finished(run.finish, inner);
}

/** Prüfung einer Vorschau nach der Antwort: Fräs-G-Code (rustChecked) und die geprüften Schritte (camPost.ts) */
async function backgroundCheck(mill: ReturnType<typeof rustChecked> | null, steps: PostStep[]) {
  try {
    const r = mill ? await mill : null;
    let diff = r && !r.ok && r.differs ? "millgcode – " + r.no : null;
    if (!diff) diff = await checkPost(steps);
    if (!diff) return;
    console.warn("Rust differs from the TypeScript (preview, the TypeScript result is shown) –", diff);
    window.dispatchEvent(new CustomEvent(RUST_DIFF_EVENT, { detail: diff }));
  } catch (e) { console.warn("background check failed", e); }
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
async function innerInRust(shapes: any[]): Promise<RustInner> {
  if (shapes.length === 0) return { ok: false, no: "no shapes" };
  const tr = (ws: RustWarn[]) => ws.map(w => t(w.key, Object.fromEntries(w.p)));
  const build = <J>(make: () => J): J | { no: string } => { try { return make(); } catch (e) { return { no: "job failed: " + String(e) }; } };
  const someText = (g: unknown) => typeof g === "string" && g.trim() !== "";
  if (isLaser()) {
    const job = build(() => laserJob(shapes));
    const a = await askRust<{ gcode: string; warnings: RustWarn[] }>("laser_generate", job, j => laserBody(j), r => someText(r.gcode) && Array.isArray(r.warnings));
    return a.ok ? { ok: true, gcode: a.r.gcode, warnings: tr(a.r.warnings), threads: [], sectionTools: [], what: "laser", ms: a.ms } : a;
  }
  // Bilder (Bildgravur) gibt es nur beim Laser – nur Bilder: das Fenster sagt es (img.onlyLaser)
  const images = shapes.filter((s: any) => s.type === "image").length;
  const rest = images ? shapes.filter((s: any) => s.type !== "image") : shapes;
  if (!rest.length) return { ok: false, no: "only images" };
  if (isPlasma()) {
    const job = build(() => plasmaJob(rest));
    const a = await askRust<{ gcode: string | null; warnings: RustWarn[] }>("plasma_generate", job, j => ({ job: j }), r => (r.gcode === null || someText(r.gcode)) && Array.isArray(r.warnings));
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
  const a = await askRust<Reply>("millgcode_make", job, j => ({ job: j }), r => someText(r.gcode) && Array.isArray(r.warnings) && Array.isArray(r.sectionTools));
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
    ? inputsNow({ op: "stockFit", boxes, stock: { x: s.x, y: s.y, w: s.w, h: s.h }, gcode: g }, () => ({ outside: countOutside(boxes, s), deepest: deepestZ(g) }),
      x => Number.isInteger(x?.outside) && Number.isFinite(x.deepest))
    : { outside: countOutside(boxes, s), deepest: deepestZ(g) };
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

const generateGcodeInner = (shapes: any): string | null => {
  lastGcodeWarnings = [];
  lastThreads = [];
  lastSectionTools = [];
  if (shapes.length === 0) return null;

  // LASER: eigener G-Code (Ebenen, Leistung %, Füllen) – siehe laserCam.ts
  if (isLaser()) {
    const res = generateLaserGcode(shapes);
    lastGcodeWarnings = res.warnings;
    // in der App rechnet Rust denselben Laser-G-Code daneben und vergleicht (laserJob.ts, lasergcode.rs, camPost.ts)
    if (recordingPost() && postInApp() && res.gcode) {
      let job: ReturnType<typeof laserJob>;
      try { job = laserJob(shapes); } catch (e) { job = { no: "job failed: " + String(e) }; }
      const mine = res.warnings.slice();
      // Hinweise kommen aus Rust als Schlüssel + Werte: hier in den Text der Oberfläche (bei Zoll rechnet t() um – dann nur der G-Code)
      if (!("no" in job)) notePost("laser_generate", laserBody(job), { gcode: res.gcode, warnings: mine },
        (r: { gcode: string; warnings: { key: string; p: [string, string][] }[] }) => ({ gcode: r.gcode, warnings: isInch() ? mine : r.warnings.map(w => t(w.key, Object.fromEntries(w.p))) }));
    }
    return res.gcode;
  }
  // Bilder (Bildgravur) gibt es nur beim Laser
  const images = shapes.filter((s: any) => s.type === "image").length;
  if (images) {
    shapes = shapes.filter((s: any) => s.type !== "image");
    if (!shapes.length) { lastGcodeWarnings = [t("img.onlyLaser", { n: images })]; return null; }
  }
  const imageNote = () => { if (images) lastGcodeWarnings.unshift(t("img.onlyLaser", { n: images })); };

  // PLASMA: Schnittspalt, Anfahrbahn, Einstechen – siehe plasmaCam.ts
  if (isPlasma()) {
    const res = generatePlasmaGcode(shapes);
    lastGcodeWarnings = res.warnings;
    // in der App rechnet Rust denselben Plasma-G-Code daneben und vergleicht (plasmaJob.ts, plasmagcode.rs, camPost.ts)
    if (recordingPost() && postInApp()) {
      let job: ReturnType<typeof plasmaJob>;
      try { job = plasmaJob(shapes); } catch (e) { job = { no: "job failed: " + String(e) }; }
      const mine = res.warnings.slice();
      if (!("no" in job)) notePost("plasma_generate", { job }, { gcode: res.gcode, warnings: mine },
        (r: { gcode: string | null; warnings: { key: string; p: [string, string][] }[] }) => ({ gcode: r.gcode, warnings: isInch() ? mine : r.warnings.map(w => t(w.key, Object.fromEntries(w.p))) }));
    }
    imageNote();
    return res.gcode;
  }

  // ---- 1. WERKZEUG-PARAMETER (werden pro Werkzeug-Gruppe neu gesetzt) ----
  let curTool: MillingTool | null = activeTool;
  let toolDiameter = 3.0, toolRadius = 1.5, stepZ = 1.5, feedXY = 800, rpm = 12000, PLUNGE_FEED = DEFAULT_PLUNGE;
  /** tan(Eintauchwinkel) – 0 = senkrecht eintauchen (Bohrer, V-Stichel & Co. immer senkrecht) */
  let rampTan = 0;
  const useTool = (tool: MillingTool | null) => {
    curTool = tool;
    toolDiameter = tool ? cutDiameter(tool) : 3.0;
    toolRadius = toolDiameter / 2;
    stepZ = tool ? Math.max(0.05, Math.abs(tool.stepZ)) : 1.5;
    feedXY = tool ? tool.feedrate : 800;
    rpm = tool ? tool.rpm : 12000;
    PLUNGE_FEED = tool?.plungeFeed ?? DEFAULT_PLUNGE;
    const ra = tool && !CONE_TYPES.includes(tool.type) ? tool.rampAngle ?? 0 : 0;
    rampTan = ra > 0 ? Math.tan((Math.min(45, ra) * Math.PI) / 180) : 0;
  };

  // ---- 2. FRÄSPARAMETER ----
  // Frästiefe kommt aus der Form; nur alte Formen ohne Tiefe nehmen den Wert aus dem Eingabefeld
  const depthInput = document.getElementById("dim-depth") as HTMLInputElement;
  const fallbackDepth = depthInput && Number.isFinite(parseFloat(depthInput.value)) ? parseFloat(depthInput.value) : -2.0;
  const pocketSel = document.getElementById("dim-pocket-strategy") as HTMLSelectElement | null;
  const pocketStrategy: PocketStrategy = pocketSel?.value === "spiral" || pocketSel?.value === "adaptive" ? pocketSel.value : "linear";
  /** seitliche Zustellung in der Tasche: 40 % des Fräserdurchmessers */
  const STEPOVER = 0.4;
  /** Planfräsen: 60 % des Fräserdurchmessers (die Zeilen überlappen nur wenig, die Fläche wird nur abgezogen) */
  const FACE_STEPOVER = 0.6;
  /** Werkzeug während langer Jobs nachmessen (Einstellung im Abschnitt Werkzeugwechsel, Standard aus) */
  // nicht in Dateien für andere Steuerungen (Post-Prozessor): das Nachmessen kann nur CNC Craft selbst beim Senden
  const driftOn = probeSettings.drOn === 1 && !postCtx.foreign;

  // Weltkoordinate -> Maschinen-mm.
  // FIX: Y zeigt im Speicher schon nach oben (wie an der Maschine). Vorher wurde hier
  // ein zweites Mal gespiegelt -> der G-Code war gegenüber der Anzeige auf den Kopf gestellt!
  const toMachine = (xPx: number, yPx: number) => ({
    x: xPx / MM_TO_PIXEL,
    y: yPx / MM_TO_PIXEL
  });

  // ---- 3. SORTIERUNG: INNEN VOR AUSSEN (innerhalb eines Werkzeugs) ----
  const priority = (mode: string) =>
    mode === "face" ? -2 : mode === "drill" ? -1 : mode === "inside" ? 0 : mode === "pocket" ? 1 : mode === "vcarve" || mode === "vplug" ? 1.5 : mode === "on-line" ? 2 : mode === "chamfer" ? 2.5 : 3;
  const groups = orderToolGroups(shapes);
  const restIgnored = shapes.filter((s: any) => getTool(s.restToolId) && !restToolFor(s)).length;
  if (restIgnored) lastGcodeWarnings.push(t("gcw.restIgnored", { n: restIgnored }));
  groups.forEach(g => g.shapes.sort((a: any, b: any) => priority(a.millingMode) - priority(b.millingMode)));
  // Kurze Leerfahrten: innerhalb jeder Bearbeitungsart (Bohren, Innen, Tasche …) die Formen so ordnen, dass der Weg
  // zur nächsten Form möglichst kurz ist (wie beim Laser, cutOrder.ts). „Innen vor Außen“ bleibt: es wird nur innerhalb
  // einer Art sortiert, und was in einer geschlossenen Form liegt, kommt vor ihr.
  let orderFrom: P = { x: 0, y: 0 };
  groups.forEach(g => {
    const out: any[] = [];
    for (let i = 0; i < g.shapes.length;) {
      let j = i;
      while (j < g.shapes.length && priority(g.shapes[j].millingMode) === priority(g.shapes[i].millingMode)) j++;
      const run = g.shapes.slice(i, j);
      const items: CutItem[] = run.map((o: any) => {
        const sh = o.restOf ?? o; // Restbearbeitung: Lage der Original-Form
        let b: { minX: number; maxX: number; minY: number; maxY: number } | null = null;
        try { b = sh.type === "circle" ? { minX: sh.x - Math.abs(sh.w), maxX: sh.x + Math.abs(sh.w), minY: sh.y - Math.abs(sh.w), maxY: sh.y + Math.abs(sh.w) } : shapeBounds(sh); } catch { /* ohne Maße */ }
        const ring = sh.type === "circle" ? makeEllipsePoints(sh.x, sh.y, Math.abs(sh.w), Math.abs(sh.w))
          : sh.type === "polyline" && sh.closed && sh.points?.length >= 3 ? sh.points : null;
        const mid = b ? toMachine((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2) : toMachine(sh.x ?? 0, sh.y ?? 0);
        const pts = ring ? ring.map((q: any) => toMachine(q.x, q.y)) : [mid];
        return { entry: mid, exit: mid, pts, closed: !!ring };
      });
      if (run.length > 1) for (const st of optimizeCutOrder(items, orderFrom)) out.push(run[st.index]);
      else out.push(...run);
      orderFrom = items[run.indexOf(out[out.length - 1])].exit;
      i = j;
    }
    g.shapes = out;
  });

  // ---- 4. ZUSTELLUNGEN BERECHNEN (pro Form, weil jede Form ihre eigene Tiefe hat) ----
  let passes: number[] = [];
  const computePasses = (targetDepth: number) => { passes = depthPasses(targetDepth, stepZ); };
  /**
   * ZWIEBELHAUT (onionSkin.ts): Beim Ausschneiden bleibt unten eine dünne Haut stehen, die das Teil hält.
   * passTop   = Z, bei dem der erste Durchgang anfängt: 0 = Oberseite; beim letzten Gang (Haut durchfräsen) die Haut
   * skinDepth = Frästiefe der Form, solange eine Form mit Haut gefräst wird (Haltestege zählen weiter ab dem Boden)
   * Ohne Haut bleiben beide auf 0 / null und der G-Code Zeichen für Zeichen wie bisher.
   */
  let passTop = 0;
  let skinDepth: number | null = null;

  /**
   * EINTAUCHEN von zTop auf z am Anfang der Bahn pts. Mit Eintauchwinkel als Rampe: schräg entlang der Bahn ein
   * Stück vor und wieder zurück (bei Bedarf mehrmals) – endet genau am Anfang, danach geht es normal weiter.
   * maxLen begrenzt die Strecke (Haltestege). Zu kurze Bahnen tauchen senkrecht ein.
   */
  const plungeTo = (pts: P[], closed: boolean, zTop: number, z: number, maxLen = Infinity) => {
    const drop = zTop - z;
    const straight = () => { gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 F${feedXY}\n`; };
    if (!(rampTan > 0) || drop <= 1e-6 || pts.length < 2) return straight();
    const seq = closed ? [...pts, pts[0]] : pts;
    const cum = [0];
    for (let i = 1; i < seq.length; i++) cum.push(cum[i - 1] + Math.hypot(seq[i].x - seq[i - 1].x, seq[i].y - seq[i - 1].y));
    const avail = Math.min(cum[cum.length - 1], maxLen);
    const L = drop / rampTan;
    const k = Math.ceil(L / (2 * Math.max(avail, 1e-9)));
    if (avail < 0.5 || k > 50) return straight();
    const d = L / (2 * k);
    const at = (sd: number): P => {
      let i = 1;
      while (i < cum.length - 1 && cum[i] < sd) i++;
      const f = (sd - cum[i - 1]) / Math.max(1e-12, cum[i] - cum[i - 1]);
      return { x: seq[i - 1].x + (seq[i].x - seq[i - 1].x) * f, y: seq[i - 1].y + (seq[i].y - seq[i - 1].y) * f };
    };
    // Stützpunkte der Strecke 0 → d (Ecken der Bahn dazwischen), zurück dieselben rückwärts
    const fwd: number[] = [...cum.filter(x => x > 1e-9 && x < d - 1e-9), d];
    const back = [...fwd.slice(0, -1).reverse(), 0];
    gcode += `G1 Z${zTop.toFixed(3)} F${PLUNGE_FEED} ${c("gc.ramp")}\n`;
    let travelled = 0, pos = 0, first = true;
    for (let j = 0; j < k; j++) {
      for (const sd of [...fwd, ...back]) {
        travelled += Math.abs(sd - pos); pos = sd;
        const p = at(sd), hz = Math.max(z, zTop - drop * travelled / L);
        gcode += `G1 X${p.x.toFixed(3)} Y${p.y.toFixed(3)} Z${hz.toFixed(3)}${first ? ` F${feedXY}` : ""}\n`;
        first = false;
      }
    }
  };

  /**
   * SCHLICHTGANG: Erst wird mit Aufmaß (shape.finishAllow mm) geschruppt, danach fährt der Fräser die Wand noch
   * einmal in voller Tiefe auf Maß. Er taucht dafür auf der Schrupp-Bahn ein (dort ist schon alles frei) und fährt
   * dann seitlich an – so taucht er nie in den stehen gebliebenen Rest.
   */
  const finishAllow = (s: any): number => { const a = Number(s.finishAllow); return Number.isFinite(a) && a > 0 ? Math.min(a, 5) : 0; };
  /** nächster Punkt auf den Bahnen (Eintauchstelle für den Schlichtgang) */
  const nearestOn = (paths: { pts: P[]; closed: boolean }[], p: P): P | null => {
    let best: P | null = null, bd = Infinity;
    for (const { pts, closed } of paths) {
      const n = pts.length;
      for (let i = 0; i < (closed ? n : n - 1); i++) {
        const a = pts[i], b = pts[(i + 1) % n], dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
        const f = l2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
        const q = { x: a.x + dx * f, y: a.y + dy * f }, d = Math.hypot(q.x - p.x, q.y - p.y);
        if (d < bd) { bd = d; best = q; }
      }
    }
    return best;
  };
  /** Schlichtgang-Hinweis in den G-Code und nur die Endtiefe fräsen */
  const finishStart = () => { gcode += `${c("gc.finish")}\n`; const z = passes[passes.length - 1]; passes = [z]; };

  // ---- 5. G-CODE HEADER ----
  let gcode = "";
  const c = (key: string, p?: Record<string, string | number>) => `(${ascii(tMm(key, p))})`;
  gcode += `G21 ${c("gc.unitMm")}\n`;
  gcode += `G90 ${c("gc.absolute")}\n`;
  gcode += `G0 Z${SAFE_Z.toFixed(2)} ${c("gc.safeZ")}\n`;
  if (groups.length > 1) {
    gcode += `${c("gc.toolList", { n: groups.length })}\n`;
    groups.forEach((g, i) => { gcode += `${c("gc.toolListItem", { i: i + 1, name: g.tool ? g.tool.name : "Standard", d: (g.tool ? g.tool.diameter : 3).toFixed(1) })}\n`; });
  }

  /**
   * AN- UND WEGFAHREN (millLead.ts). Ist es eingeschaltet, fährt jede Zustellung für sich: oben zum Anfang der
   * Anfahrbahn, dort im Abfall eintauchen (auch als Rampe), anfahren, Kontur, wegfahren, nach oben.
   */
  let curLead: LeadOpts | null = null;
  const emitLead = (m: LeadMove) => {
    gcode += m.arc
      ? `${m.arc.cmd} X${m.to.x.toFixed(3)} Y${m.to.y.toFixed(3)} I${m.arc.i.toFixed(3)} J${m.arc.j.toFixed(3)}\n`
      : `G1 X${m.to.x.toFixed(3)} Y${m.to.y.toFixed(3)}\n`;
  };
  const leadPass = (plan: LeadPlan, top: number, z: number, plungeHere: () => void, contour: () => void) => {
    const p0 = plan.in ? plan.in.from : plan.start;
    // letzter Gang der Zwiebelhaut: nur bis über die Oberseite im Eilgang (mit Schlicht-Aufmaß liegt die Anfahrbahn
    // etwas anders als beim Schruppen – dort ist nicht sicher schon alles frei), der Rest im Eintauch-Vorschub
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${p0.x.toFixed(3)} Y${p0.y.toFixed(3)}\nG0 Z${((passTop < 0 ? 0 : top) + 0.5).toFixed(3)}\n`;
    if (plan.in) { plungeTo(plan.in.arc ? plan.in.pts : [plan.in.from, plan.in.to], false, top, z); emitLead(plan.in); }
    else plungeHere();
    contour();
    if (plan.out) emitLead(plan.out);
  };
  /** Andere Formen im Weg? Der Fräser muss mit seinem Radius (und etwas Luft) daran vorbeikommen */
  let leadOthers: { pts: P[]; closed: boolean; owner: any }[] | null = null;
  const leadFree = (shape: any, extra = 0) => (pts: P[]): boolean => {
    if (!leadOthers) {
      leadOthers = [];
      for (const s of shapes) {
        try { for (const p of shapeToPaths(s)) leadOthers.push({ pts: p.pts.map(q => toMachine(q.x, q.y)), closed: p.closed, owner: s }); } catch { /* ohne Bahn */ }
      }
    }
    const base = shape.opOf ?? shape, keep = toolRadius + 0.1 + extra;
    for (const o of leadOthers) {
      if (o.owner === base || (base.parentChainId && o.owner.parentChainId === base.parentChainId)) continue;
      for (const p of pts) if (distToPath(p, o.pts, o.closed) < keep) return false;
    }
    return true;
  };
  const warnNoLead = () => { const w = t("gcw.leadNoRoom", { n: formCounter }); if (!lastGcodeWarnings.includes(w)) lastGcodeWarnings.push(w); };

  /**
   * HALTESTEGE (wie in Estlcam): Beim Ausschneiden bleiben kleine Stege stehen, damit das Teil nicht lose wird.
   * Lage der Stege: automatisch (Anzahl) oder selbst gesetzt – siehe tabs.ts. tabLen = Länge, tabH = Höhe ab Boden.
   * Nur die Durchgänge, die tiefer als die Steg-Oberkante gehen, fahren über dem Steg auf Steg-Höhe.
   */
  /** Geschlossene Kontur mit Haltestegen fräsen; false = ging nicht (dann normal fräsen, Hinweis steht schon da) */
  const millTabbed = (loop: P[], shape: any, tab: TabSettings, lead: P[][] | null = null): boolean => {
    const target = skinDepth ?? passes[passes.length - 1];
    const zTab = target + tab.h;
    if (zTab >= -0.001) { lastGcodeWarnings.push(t("gcw.tabsTooHigh", { n: formCounter, h: tab.h })); return false; }
    const cum = cumulative(loop);
    const L = cum[cum.length - 1];
    // Fräserbahn über dem Steg = Steglänge + Fräserdurchmesser (der Fräser nimmt links und rechts den Radius weg)
    const half = tab.len / 2 + toolRadius;
    const centers = tabCenters(shape, loop, cum, p => toMachine(p.x, p.y), toolRadius * 1.5 + 1).sort((x, y) => x - y);
    if (!centers.length) return false;
    // Anfangen in der Mitte der größten Lücke – so taucht der Fräser nie in einem Steg ein
    let s0 = 0, gap = -1;
    centers.forEach((c, i) => {
      const next = i + 1 < centers.length ? centers[i + 1] : centers[0] + L;
      // gleich große Lücken (gleichmäßig verteilte Stege): immer die erste – sonst entschiede die letzte Rechenstelle,
      // und derselbe Auftrag finge je nach Rechner in einer anderen Lücke an
      if (next - c > gap + 1e-9) { gap = next - c; s0 = (c + next) / 2; }
    });
    // Startpunkt von Hand: die Bahn beginnt schon dort. Liegt er in einem Steg, gewinnt der Steg
    if (cutStartOf(shape) !== null) {
      if (centers.some(c => Math.min(Math.abs(c), Math.abs(c - L)) < half)) lastGcodeWarnings.push(t("cut.startInTab"));
      else s0 = 0;
    }
    const tooMany = shape.tabMode === "manual" ? gap <= 2 * half : L / centers.length < 3 * half;
    if (tooMany) { lastGcodeWarnings.push(t("gcw.tabsTooMany", { n: formCounter, k: centers.length })); return false; }
    const rel = (x: number) => (((x - s0) % L) + L) % L;
    const spans = centers.map(c => [rel(c) - half, rel(c) + half]);
    // Punkte der Bahn ab s0 + Anfang/Ende jedes Stegs, nach Länge sortiert
    const start = pointAt(loop, cum, s0);
    const seq: { p: P; s: number }[] = [
      { p: start, s: 0 },
      ...loop.map((p, i) => ({ p, s: rel(cum[i]) })).filter(q => q.s > 1e-9),
      ...spans.flat().map(m => ({ p: pointAt(loop, cum, s0 + m), s: m })),
      { p: start, s: L }
    ].sort((u, v) => u.s - v.s);
    const inTab = (x: number) => spans.some(([a, b]) => x > a && x < b);
    const entry = lead ? nearestOn(lead.map(l => ({ pts: l, closed: true })), start) : null;
    // An-/Wegfahren an der Startstelle (nicht beim Schlichtgang: der taucht auf der Schrupp-Bahn ein)
    let plan: LeadPlan | null = null;
    if (curLead && !lead) {
      const next = seq.find(q => Math.hypot(q.p.x - start.x, q.p.y - start.y) > 1e-6)?.p;
      const prev = [...seq].reverse().find(q => Math.hypot(q.p.x - start.x, q.p.y - start.y) > 1e-6)?.p;
      if (next && prev) {
        const u = (a: P, b: P) => { const l = Math.hypot(b.x - a.x, b.y - a.y); return { x: (b.x - a.x) / l, y: (b.y - a.y) / l }; };
        const side = shape.millingMode === "inside" ? "inside" as const : "outside" as const;
        plan = leadAtPoint(start, u(start, next), u(prev, start), loop, polygonArea(loop) > 0, side, curLead, leadFree(shape));
      }
      if (!plan) warnNoLead();
    }
    const ramp = (z: number, pi: number) => plungeTo(seq.map(q => q.p), false, pi > 0 ? passes[pi - 1] : passTop, z, Math.max(0, gap / 2 - half - toolRadius)); // Rampe nur bis kurz vor den ersten Steg
    const round = (z: number) => {
      let up = false;
      for (let j = 1; j < seq.length; j++) {
        const want = z < zTab - 1e-6 && inTab((seq[j - 1].s + seq[j].s) / 2);
        if (want && !up) { gcode += `G1 Z${zTab.toFixed(3)} ${c("gc.tab")}\n`; up = true; }
        else if (!want && up) { gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 F${feedXY}\n`; up = false; }
        gcode += `G1 X${seq[j].p.x.toFixed(3)} Y${seq[j].p.y.toFixed(3)}\n`;
      }
    };
    if (plan) {
      const pl = plan;
      passes.forEach((z, pi) => leadPass(pl, pi > 0 ? passes[pi - 1] : passTop, z, () => ramp(z, pi), () => round(z)));
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
      return true;
    }
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${(entry ?? start).x.toFixed(3)} Y${(entry ?? start).y.toFixed(3)}\n`;
    passes.forEach((z, pi) => {
      if (entry && pi === 0) gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 X${start.x.toFixed(3)} Y${start.y.toFixed(3)} F${feedXY}\n`;
      else ramp(z, pi);
      round(z);
    });
    // Schlichtgang: mit „Wegfahren“ zurück auf die freie Schrupp-Bahn, bevor es nach oben geht
    if (entry && curLead?.out) gcode += `G1 X${entry.x.toFixed(3)} Y${entry.y.toFixed(3)}\n`;
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
    return true;
  };

  /**
   * Fräst einen Punktezug in allen Zustellungen.
   * Geschlossene Konturen: unten bleiben, nur tiefer eintauchen (spart Zeit).
   */
  const millPath = (pts: P[], closed: boolean, lead: { pts: P[]; closed: boolean }[] | null = null, plan: LeadPlan | null = null) => {
    if (pts.length < 2) return;
    const start = pts[0];
    if (plan) {
      passes.forEach((z, pi) => {
        const top = pi > 0 ? passes[pi - 1] : passTop;
        leadPass(plan, top, z, () => plungeTo(pts, closed, top, z), () => {
          for (let i = 1; i < pts.length; i++) gcode += `G1 X${pts[i].x.toFixed(3)} Y${pts[i].y.toFixed(3)}\n`;
          if (closed) gcode += `G1 X${start.x.toFixed(3)} Y${start.y.toFixed(3)}\n`;
        });
      });
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
      return;
    }
    const entry = lead ? nearestOn(lead, start) : null;
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
    gcode += `G0 X${(entry ?? start).x.toFixed(3)} Y${(entry ?? start).y.toFixed(3)}\n`;
    passes.forEach((z, passIdx) => {
      if (!closed && passIdx > 0) {
        gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
        gcode += `G0 X${start.x.toFixed(3)} Y${start.y.toFixed(3)}\n`;
      }
      if (entry && passIdx === 0) gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 X${start.x.toFixed(3)} Y${start.y.toFixed(3)} F${feedXY}\n`;
      else plungeTo(pts, closed, passIdx > 0 ? passes[passIdx - 1] : passTop, z);
      for (let i = 1; i < pts.length; i++) {
        gcode += `G1 X${pts[i].x.toFixed(3)} Y${pts[i].y.toFixed(3)}\n`;
      }
      if (closed) gcode += `G1 X${start.x.toFixed(3)} Y${start.y.toFixed(3)}\n`;
    });
    // Schlichtgang: mit „Wegfahren“ zurück auf die freie Schrupp-Bahn, bevor es nach oben geht
    if (entry && curLead?.out) gcode += `G1 X${entry.x.toFixed(3)} Y${entry.y.toFixed(3)}\n`;
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
  };

  /** FLÖTE (fluting.ts): offene Linie mit Tiefe nach Kurve – jeder Durchgang fährt nur das Stück, das tiefer liegt */
  const millFlute = (shape: any, o: FluteOpts) => {
    gcode += `${c("gc.flute")}\n`;
    for (const path of shapeToPaths(shape)) {
      const run = applyCut(path.pts.map(q => toMachine(q.x, q.y)), false, shape);
      for (const p of flutePasses(run, passes, o)) {
        const a = p.pts[0];
        gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${a.x.toFixed(3)} Y${a.y.toFixed(3)}\nG1 Z${a.z.toFixed(3)} F${PLUNGE_FEED}\n`;
        p.pts.slice(1).forEach((q, i) => { gcode += `G1 X${q.x.toFixed(3)} Y${q.y.toFixed(3)} Z${q.z.toFixed(3)}${i === 0 ? ` F${feedXY}` : ""}\n`; });
      }
    }
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
  };

  /**
   * TROCHOIDAL (trochoid.ts): die Nut neben der Kontur in kleinen Kreisen freiräumen, bevor die normale Kontur kommt.
   * Bei Haltestegen nur bis zu deren Oberkante. Ist die ganze Kontur frei, fährt die Kontur danach in einem Zug auf
   * Tiefe (passes wird dafür gekürzt); mit An-/Wegfahren oder in engen Ecken bleibt sie bei den normalen Durchgängen.
   */
  const millTrochoid = (shape: any, poly: P[], side: "outside" | "inside", allow: number, tab: TabSettings | null) => {
    const o = troSettings(shape);
    if (!o || !troFits(shape) || passTop < 0) return;
    const no = (key: string) => { const w = t(key, { n: formCounter }); if (!lastGcodeWarnings.includes(w)) lastGcodeWarnings.push(w); };
    const target = passes[passes.length - 1];
    if (!(target < -1e-6)) return;
    if (curTool && (CONE_TYPES.includes(curTool.type) || curTool.type === "reamer" || curTool.type === "threadmill" || curTool.type === "taper")) return no("gcw.troTool");
    const plan = trochoidPlan(poly, side, toolRadius, allow, o);
    if (!plan) return no("gcw.troNoRoom");
    // andere Formen: der Fräser braucht neben der Mitte den Kreisradius und seinen eigenen Radius Platz
    const free = leadFree(shape, plan.rho);
    const every = Math.max(1, Math.floor(toolRadius / 2 / Math.max(1e-6, 2 * toolRadius * o.step / 100)));
    for (const l of plan.loops) if (!free(l.filter((_, i) => i % every === 0).map(x => x.c))) return no("gcw.troNear");
    const zTab = tab ? (skinDepth ?? target) + tab.h : -Infinity;
    const bottom = zTab < -0.001 ? Math.max(target, zTab) : target;
    const levels = depthPasses(bottom, o.down > 0 ? Math.max(0.05, o.down) : stepZ);
    const flip = cleanMillDir(shape.millDir) === "conventional", cmd = flip ? "G2" : "G3";
    gcode += `${c("gc.trochoid", { w: (2 * (toolRadius + plan.rho)).toFixed(2), s: (2 * toolRadius * o.step / 100).toFixed(2) })}\n`;
    for (const list of plan.loops) {
      const first = list[0];
      const ring = (at: { c: P; start: P }, z?: number) => `${cmd} X${at.start.x.toFixed(3)} Y${at.start.y.toFixed(3)}${z === undefined ? "" : ` Z${z.toFixed(3)}`} I${(at.c.x - at.start.x).toFixed(3)} J${(at.c.y - at.start.y).toFixed(3)}\n`;
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${first.start.x.toFixed(3)} Y${first.start.y.toFixed(3)}\n`;
      levels.forEach((z, li) => {
        const top = li > 0 ? levels[li - 1] : 0;
        // Anfang = Ende des Umlaufs: dort ist bis zur vorigen Ebene alles frei. Eintauchen in einer Schraube
        if (li > 0) gcode += `G1 X${first.start.x.toFixed(3)} Y${first.start.y.toFixed(3)} F${feedXY}\n`;
        gcode += `G1 Z${top.toFixed(3)} F${PLUNGE_FEED}\n`;
        helixZ(top, z, plan.rho, rampTan).forEach((zz, i) => { gcode += i === 0 ? ring(first, zz).replace("\n", ` F${feedXY}\n`) : ring(first, zz); });
        list.forEach((at, i) => {
          if (i > 0) gcode += `G1 X${at.start.x.toFixed(3)} Y${at.start.y.toFixed(3)}\n`;
          gcode += ring(at);
        });
      });
    }
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
    if (plan.full && !curLead) passes = bottom > target + 1e-6 ? [bottom, ...depthPasses(target, stepZ, bottom)] : [target];
  };

  // ---- TASCHE: Kontur in mm (Kreise als Vieleck) und die Inseln darin ----
  // je Form nur einmal umrechnen (die Inselsuche fragt bei jeder Tasche alle anderen Formen ab)
  const closedCache = new Map<any, { pts: P[] | null; area: number; minX: number; minY: number; maxX: number; maxY: number }>();
  const closedInfo = (s: any) => {
    let c = closedCache.get(s);
    if (!c) {
      let pts: P[] | null = null;
      if (s.type === "circle") pts = makeEllipsePoints(s.x, s.y, Math.abs(s.w), Math.abs(s.w)).map(p => toMachine(p.x, p.y));
      else if (s.type === "polyline" && s.closed && s.points?.length >= 3) pts = simplifyMm(s.points.map((p: any) => toMachine(p.x, p.y)), true);
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      if (pts) for (const q of pts) { if (q.x < minX) minX = q.x; if (q.x > maxX) maxX = q.x; if (q.y < minY) minY = q.y; if (q.y > maxY) maxY = q.y; }
      c = { pts, area: pts ? Math.abs(polygonArea(pts)) : 0, minX, minY, maxX, maxY };
      closedCache.set(s, c);
    }
    return c;
  };
  const closedMm = (s: any): P[] | null => closedInfo(s).pts;
  /** Inseln = geschlossene Formen direkt in der Tasche (was in einer Insel liegt, zählt nicht extra) */
  const islandsOf = (shape: any, outer: P[]): P[][] => {
    const area = Math.abs(polygonArea(outer));
    const me = closedInfo(shape);
    const cand: { pts: P[]; area: number }[] = [];
    for (const s of shapes) {
      // noIsland: Umriss eines Stücks aus „Großes Teil teilen“ (seamSplit.ts) – die Tasche reicht dort über das Stück hinaus
      // Stufenbohrung: das Loch in der Mitte ist keine Insel
      if (s === shape || s.noIsland || (shape.cbore && s === shape.opOf)) continue;
      // islandFor: Insel nur für diese Taschen (Fräsformen aus dem 3D-Körper, bodyDialog.ts) – sonst gilt sie für jede Tasche
      if (Array.isArray(s.islandFor) && !s.islandFor.includes(shape.id)) continue;
      const o = closedInfo(s);
      if (!o.pts) continue;
      // Punkt außerhalb des umgebenden Rechtecks -> kann nicht drin liegen
      const q = o.pts[0];
      if (me.pts && (q.x < me.minX || q.x > me.maxX || q.y < me.minY || q.y > me.maxY)) continue;
      if (o.area < area && pointInPoly(q.x, q.y, outer)) cand.push({ pts: o.pts, area: o.area });
    }
    return cand.filter(c => !cand.some(o => o !== c && o.area > c.area && pointInPoly(c.pts[0].x, c.pts[0].y, o.pts))).map(c => c.pts);
  };
  const millPocket = (shape: any, outer: P[]) => {
    const islands = islandsOf(shape, outer), step = Math.max(0.05, toolDiameter * STEPOVER);
    let allow = finishAllow(shape);
    const dir = cleanMillDir(shape.millDir);
    // adaptive Bögen laufen fest im Gleichlauf, Zickzack abwechselnd: die Vorgabe gilt dort nur für die Wand
    if (dir === "conventional" && pocketStrategy === "adaptive") lastGcodeWarnings.push(t("gcw.dirAdaptive", { n: formCounter }));
    let { paths, tooBig } = pocketPaths(outer, islands, toolRadius + allow, step, pocketStrategy, dir);
    if (allow > 0 && (tooBig || !paths.length)) {
      // mit Aufmaß passt der Fräser nicht mehr hinein → ohne Schlichtgang
      lastGcodeWarnings.push(t("gcw.finishSkip", { n: formCounter, a: allow }));
      allow = 0;
      ({ paths, tooBig } = pocketPaths(outer, islands, toolRadius, step, pocketStrategy, dir));
    }
    if (tooBig || !paths.length) {
      gcode += `${c("gc.toolTooBig")}\n`;
      lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter }));
      return;
    }
    // je Tiefe alle Bahnen; zwischen den Bahnen abheben (sonst ginge es quer durchs Material)
    passes.forEach((z, pi) => {
      const prevZ = pi > 0 ? passes[pi - 1] : 0;
      for (const p of paths) {
        const s = p.pts[0];
        if (p.helix) {
          // Adaptiv: schraubenförmig in neues Material (von der letzten Tiefe aus), unten eine volle Runde
          const { x: hx, y: hy, r: hr } = p.helix;
          const perRev = Math.max(0.05, Math.min(stepZ, 2 * Math.PI * hr * Math.tan((3 * Math.PI) / 180)));
          const revs = Math.max(1, Math.ceil((prevZ + 0.5 - z) / perRev));
          const seg = 24;
          gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${(hx + hr).toFixed(3)} Y${hy.toFixed(3)}\n`;
          gcode += `G1 Z${(prevZ + 0.5).toFixed(3)} F${PLUNGE_FEED} ${c("gc.helix")}\nG1 F${Math.max(PLUNGE_FEED, Math.round(feedXY / 2))}\n`;
          for (let k = 1; k <= (revs + 1) * seg; k++) {
            const an = (2 * Math.PI * k) / seg, hz = Math.max(z, prevZ + 0.5 - ((prevZ + 0.5 - z) * k) / (revs * seg));
            gcode += `G1 X${(hx + hr * Math.cos(an)).toFixed(3)} Y${(hy + hr * Math.sin(an)).toFixed(3)} Z${hz.toFixed(3)}\n`;
          }
          gcode += `G1 X${s.x.toFixed(3)} Y${s.y.toFixed(3)} F${feedXY}\n`;
        } else {
          gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${s.x.toFixed(3)} Y${s.y.toFixed(3)}\n`;
          plungeTo(p.pts, p.closed, prevZ, z);
        }
        for (let i = 1; i < p.pts.length; i++) gcode += `G1 X${p.pts[i].x.toFixed(3)} Y${p.pts[i].y.toFixed(3)}\n`;
        if (p.closed) gcode += `G1 X${s.x.toFixed(3)} Y${s.y.toFixed(3)}\n`;
      }
    });
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
    if (allow > 0) {
      finishStart();
      for (const w of pocketWallPaths(outer, islands, toolRadius, dir)) millPath(w.pts, w.closed, paths);
    }
  };

  /**
   * V-CARVE / INLAY-STECKER: alle Formen einer Gruppe mit gleicher Art, Tiefe und Start-Tiefe zusammen –
   * Löcher in Buchstaben und nahe Formen gehören zur selben Fläche (siehe vcarve.ts).
   * Tiefe in Lagen (Zustellung des Werkzeugs): jede Bahn wird in der Lage gefräst, in der sie ihre Tiefe erreicht;
   * tiefere Bahnen fahren in den Lagen davor schon auf Lagen-Tiefe.
   */
  const VSTEP = 0.12, CLEAR = 1.0;
  const millVcarve = (list: any[], mode: string, depth: number, start: number) => {
    const tool = curTool;
    if (!tool || !CONE_TYPES.includes(tool.type) || !(tool.angle > 0)) {
      lastGcodeWarnings.push(t("gcw.vNeedsVbit", { n: formCounter }));
      return;
    }
    const loops = list.map(closedMm).filter((x): x is P[] => !!x);
    if (!loops.length) return;
    const total = Math.abs(depth);
    const { paths, flat } = vcarvePaths(loops, {
      angle: tool.angle, tipDia: tool.tipDia || 0, toolDia: tool.diameter, maxDepth: total, start,
      step: VSTEP, outside: mode === "vplug"
    });
    if (!paths.length) { lastGcodeWarnings.push(t("gcw.vEmpty", { n: formCounter })); return; }
    const deepest = Math.min(...paths.map(p => p.z));
    if (mode === "vcarve" && flat && total > 0) lastGcodeWarnings.push(t("gcw.vFlat", { n: formCounter, d: (-deepest).toFixed(2) }));
    computePasses(deepest);
    let prev = 0;
    for (const lz of passes) {
      const todo = paths.filter(p => p.z < prev - 1e-6);
      for (const p of todo) {
        const z = Math.max(p.z, lz), s0 = p.pts[0];
        gcode += `G0 Z${CLEAR.toFixed(2)}\nG0 X${s0.x.toFixed(3)} Y${s0.y.toFixed(3)}\n`;
        gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 F${feedXY}\n`;
        for (let i = 1; i < p.pts.length; i++) gcode += `G1 X${p.pts[i].x.toFixed(3)} Y${p.pts[i].y.toFixed(3)}\n`;
        if (p.closed) gcode += `G1 X${s0.x.toFixed(3)} Y${s0.y.toFixed(3)}\n`;
      }
      prev = lz;
    }
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
  };

  /**
   * BOHREN (Spänebrechen): senkrecht in der Mitte der Form, je Zustellung des Werkzeugs ein Stück tiefer,
   * dazwischen ganz heraus (Späne raus) und im Eilgang zurück bis kurz über die letzte Tiefe.
   * Ohne G81/G83 – die kennt GRBL nicht.
   */
  const DRILL_CLEAR = 0.5;
  const millDrill = (shape: any) => {
    const b = shape.type === "circle" ? null : shapeBounds(shape);
    const cPx = b ? { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 } : { x: shape.x, y: shape.y };
    const holeDia = (b ? Math.max(b.maxX - b.minX, b.maxY - b.minY) : 2 * Math.abs(shape.w)) / MM_TO_PIXEL;
    // Anbohrer: zentriert nur, sein Ø muss nicht zum Loch passen
    if (curTool?.type !== "spotdrill" && Math.abs(holeDia - toolDiameter) > 0.05) lastGcodeWarnings.push(t("gcw.drillSize", { n: formCounter, h: holeDia.toFixed(2), d: toolDiameter }));
    const p = toMachine(cPx.x, cPx.y);
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${p.x.toFixed(3)} Y${p.y.toFixed(3)}\nG0 Z${DRILL_CLEAR.toFixed(2)}\n`;
    // Reibahle: in einem Zug auf Tiefe und mit Vorschub wieder heraus (Eilgang nach oben macht Riefen)
    if (curTool?.type === "reamer") {
      gcode += `G1 Z${passes[passes.length - 1].toFixed(3)} F${PLUNGE_FEED}\nG1 Z${DRILL_CLEAR.toFixed(2)}\nG0 Z${SAFE_Z.toFixed(2)}\n`;
      return;
    }
    passes.forEach((z, i) => {
      if (i > 0) gcode += `G0 Z${DRILL_CLEAR.toFixed(2)} ${c("gc.peck")}\nG0 Z${(passes[i - 1] + 0.3).toFixed(3)}\n`;
      gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\n`;
    });
    gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
  };

  /**
   * RESTMATERIAL mit dem aktuellen (kleinen) Werkzeug: Bahnen des kleinen Fräsers wie für die ganze Form,
   * aber nur die Stücke, an denen das große Werkzeug nicht hinkam (Ecken, enge Stellen). Ein Punkt gilt als
   * schon frei, wenn der kleine Fräser dort ganz in einen Kreis des großen passt: Abstand zur großen Bahn ≤ R − r.
   */
  const millRest = (shape: any) => {
    const big = toolForShape(shape);
    if (!big) return;
    const R = cutDiameter(big) / 2, r = toolRadius, mode = shape.millingMode, dir = cleanMillDir(shape.millDir);
    let bigPaths: { pts: P[]; closed: boolean }[] = [], small: { pts: P[]; closed: boolean }[] = [];
    if (mode === "pocket") {
      const outer = closedMm(shape);
      if (!outer) return;
      const isl = islandsOf(shape, outer);
      bigPaths = pocketPaths(outer, isl, R, Math.max(0.05, 2 * R * STEPOVER), pocketStrategy).paths;
      small = pocketPaths(outer, isl, r, Math.max(0.05, toolDiameter * STEPOVER), "spiral", dir).paths;
    } else if (shape.type === "polyline" && shape.closed) {
      const pts: P[] = shape.points.map((p: any) => toMachine(p.x, p.y));
      bigPaths = offsetPolygon(pts, -R).map(l => ({ pts: l, closed: true }));
      // Standard wie die Konturen: innen im Uhrzeigersinn (umgedreht); sonst Vorgabe der Form (millDir.ts)
      small = offsetPolygon(pts, -r).map(l => ({ pts: dir ? orientLoop(l, "inside", dir) : [l[0], ...l.slice(1).reverse()], closed: true }));
    } else { gcode += `${c("gc.restNone")}\n`; return; } // Kreis innen: keine Ecken
    if (!small.length) { lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter })); return; }
    // Strecken der großen Bahn in einem Raster (schnelle Abstandsfrage)
    const thr = R - r + 0.005, cell = Math.max(1, thr);
    const grid = new Map<string, [P, P][]>();
    for (const { pts, closed } of bigPaths) {
      for (let i = 0; i < (closed ? pts.length : pts.length - 1); i++) {
        const a = pts[i], b = pts[(i + 1) % pts.length];
        for (let gx = Math.floor(Math.min(a.x, b.x) / cell); gx <= Math.floor(Math.max(a.x, b.x) / cell); gx++)
          for (let gy = Math.floor(Math.min(a.y, b.y) / cell); gy <= Math.floor(Math.max(a.y, b.y) / cell); gy++) {
            const k = gx + "," + gy;
            if (!grid.has(k)) grid.set(k, []);
            grid.get(k)!.push([a, b]);
          }
      }
    }
    const cleared = (p: P) => {
      for (let gx = Math.floor((p.x - thr) / cell); gx <= Math.floor((p.x + thr) / cell); gx++)
        for (let gy = Math.floor((p.y - thr) / cell); gy <= Math.floor((p.y + thr) / cell); gy++)
          for (const [a, b] of grid.get(gx + "," + gy) || []) {
            const dx = b.x - a.x, dy = b.y - a.y, l2 = dx * dx + dy * dy;
            const f = l2 > 1e-12 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
            if (Math.hypot(a.x + dx * f - p.x, a.y + dy * f - p.y) <= thr) return true;
          }
      return false;
    };
    const stepS = Math.max(0.02, Math.min(0.2, r / 4));
    // Abtastpunkte auf geraden Stücken wieder weglassen (kürzerer G-Code)
    const thin = (q: P[]) => q.filter((p, i) => {
      if (i === 0 || i === q.length - 1) return true;
      const a = q[i - 1], b = q[i + 1];
      return Math.abs((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) > 1e-6;
    });
    let pieces = 0;
    for (const { pts, closed } of small) {
      // Bahn fein abtasten
      const seq = closed ? [...pts, pts[0]] : pts;
      const sm: P[] = [seq[0]];
      for (let i = 1; i < seq.length; i++) {
        const a = seq[i - 1], b = seq[i], n = Math.max(1, Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / stepS));
        for (let k = 1; k <= n; k++) sm.push({ x: a.x + (b.x - a.x) * k / n, y: a.y + (b.y - a.y) * k / n });
      }
      const need = sm.map(p => !cleared(p));
      if (!need.some(Boolean)) continue;
      if (need.every(Boolean) && closed) { millPath(pts, true); pieces++; continue; }
      // jedes Stück um den Fräserradius verlängern (sauberer Übergang, Eintauchen im Freien)
      const ext = Math.ceil(r / stepS) + 1, N = sm.length;
      const keep = need.slice();
      need.forEach((v, i) => { if (!v) return; for (let k = -ext; k <= ext; k++) { const j = closed ? ((i + k) % N + N) % N : i + k; if (j >= 0 && j < N) keep[j] = true; } });
      // geschlossene Bahn: am Anfang eines freien Stücks beginnen, damit Stücke nicht über das Ende zerfallen
      let s0 = 0;
      if (closed) { const f = keep.indexOf(false); if (f >= 0) s0 = f; }
      let cur: P[] = [];
      for (let k = 0; k < N; k++) {
        const i = (s0 + k) % N;
        if (keep[i]) cur.push(sm[i]);
        else if (cur.length) { if (cur.length > 1) { millPath(thin(cur), false); pieces++; } cur = []; }
        if (!closed && k === N - 1) break;
      }
      if (cur.length > 1) { millPath(thin(cur), false); pieces++; }
    }
    if (!pieces) gcode += `${c("gc.restNone")}\n`;
  };

  /**
   * Ist die Form ein Kreis? Echte Kreise – und runde Linienzüge (Ellipse mit gleicher Breite/Höhe, DXF/SVG-Kreise
   * als Vieleck): alle Ecken und Kantenmitten höchstens 1,5 % (mind. 0,05 mm) vom Radius entfernt. Ergebnis in Pixeln
   * (Radius = mittlerer Abstand der Ecken – die liegen auf dem Kreis).
   */
  const roundOf = (shape: any): { x: number; y: number; r: number } | null => {
    if (shape.type === "circle") return { x: shape.x, y: shape.y, r: Math.abs(shape.w) };
    const path = shapeToPaths(shape)[0];
    if (!path || !path.closed || path.pts.length < 12) return null;
    const pts = path.pts;
    // Mittelpunkt = Mittelwert der Ecken (Kreise als Vieleck haben gleichmäßig verteilte Ecken)
    const x = pts.reduce((a, p) => a + p.x, 0) / pts.length, y = pts.reduce((a, p) => a + p.y, 0) / pts.length;
    const rs: number[] = [];
    pts.forEach((p, i) => {
      const q = pts[(i + 1) % pts.length];
      rs.push(Math.hypot(p.x - x, p.y - y), Math.hypot((p.x + q.x) / 2 - x, (p.y + q.y) / 2 - y));
    });
    const rMax = Math.max(...rs), rMin = Math.min(...rs);
    if (rMax - rMin > Math.max(0.05 * MM_TO_PIXEL, 0.015 * rMax)) return null;
    return { x, y, r: pts.reduce((a, p) => a + Math.hypot(p.x - x, p.y - y), 0) / pts.length };
  };

  /** GEWINDE FRÄSEN an einem Kreis (threadMill.ts): innen bei Löchern, außen bei Bolzen */
  const millThread = (shape: any) => {
    const tool = curTool;
    const warn = (key: string, p: Record<string, string | number> = {}) => lastGcodeWarnings.push(t(key, { n: formCounter, ...p }));
    if (!tool || tool.type !== "threadmill") { warn("gcw.threadTool"); return; }
    const round = roundOf(shape);
    if (!round) { warn("gcw.threadCircle"); return; }
    const side = Number(shape.chamferSide) || 0;
    if (!side) { warn("gcw.threadSide"); return; }
    const c0 = toMachine(round.x, round.y), holeD = 2 * round.r / MM_TO_PIXEL;
    // Loch nur als Kontur „Innen“ gefräst: ab Loch-Ø > 2 × Fräser-Ø bleibt in der Mitte ein Kern stehen
    const first = shape.opOf, firstTool = first ? toolForShape(first) : null;
    if (side < 0 && first?.millingMode === "inside" && firstTool && holeD > 2 * cutDiameter(firstTool) - 0.01) {
      warn("gcw.threadCore", { h: holeD.toFixed(2), d: firstTool.diameter });
    }
    const r = threadPath({
      cx: c0.x, cy: c0.y, holeD, internal: side < 0,
      D: Number(shape.threadD) || 0, pitch: Number(shape.threadPitch) || 0,
      toolPitch: tool.threadSingle ? 0 : tool.pitch || 1, toolD: cutDiameter(tool),
      length: Math.abs(typeof shape.millingDepth === "number" ? shape.millingDepth : 0),
      left: !!shape.threadLeft, passes: Number(shape.threadPasses) || 1, springPass: !!shape.threadSpring,
      feed: feedXY, plunge: PLUNGE_FEED, safeZ: SAFE_Z,
    });
    if (!r.ok) { warn("gcw.thread." + r.why, { d: tool.diameter }); return; }
    // Einzahn: Hals muss tief genug reichen
    if (tool.threadSingle && tool.fluteLen > 0 && r.info.length > tool.fluteLen + 1e-6) warn("gcw.threadReach", { l: r.info.length, r: tool.fluteLen });
    lastThreads.push(r.info);
    gcode += `\n${c("gc.thread", { n: formCounter, d: r.D, p: r.P, l: r.info.length, side: t(side < 0 ? "gc.threadIn" : "gc.threadOut"), hand: t(shape.threadLeft ? "gc.threadLeft" : "gc.threadRight") })}\n`;
    gcode += r.lines.join("\n") + "\n";
  };

  /**
   * FASE mit Fasen- oder V-Fräser (halber Winkel θ, Spitze d0): Tiefe h = Breite / tan θ, die Spitze läuft d0/2
   * neben der Kante (außen bei Außenkonturen, innen bei Löchern/Taschen) – dann trifft der Kegel die Wand genau an
   * der Kante und die Oberseite in Fasenbreite daneben.
   */
  /**
   * PLANFRÄSEN: das umgebende Rechteck der Form in Zickzack-Zeilen auf Tiefe planen (facing.ts).
   * Die Zeilen laufen über den Rand hinaus, eingetaucht wird neben der Fläche.
   */
  const millFace = (shape: any) => {
    const pts = shapeToPaths(shape).flatMap(p => p.pts).map(p => toMachine(p.x, p.y));
    if (!pts.length) return;
    const xs = pts.map(p => p.x), ys = pts.map(p => p.y);
    const x0 = Math.min(...xs), y0 = Math.min(...ys);
    const res = facingPath({
      x0, y0, w: Math.max(...xs) - x0, h: Math.max(...ys) - y0, depth: Math.abs(computeDepth(shape)), stepZ,
      toolD: toolDiameter, stepOver: FACE_STEPOVER, feed: feedXY, plunge: PLUNGE_FEED, safeZ: SAFE_Z, dir: "x",
    });
    if (!res.lines.length) { lastGcodeWarnings.push(t("gcw.faceEmpty", { n: formCounter })); return; }
    gcode += res.lines.join("\n") + "\n";
  };

  const millChamfer = (shape: any) => {
    const tool = curTool;
    if (!tool || !CONE_TYPES.includes(tool.type) || !(tool.angle > 0) || tool.angle >= 180) {
      lastGcodeWarnings.push(t("gcw.chamferTool", { n: formCounter }));
      return;
    }
    const w = Math.max(0.05, Number(shape.chamferW) || 1), th = (tool.angle / 2) * Math.PI / 180;
    const h = w / Math.tan(th), o = (tool.tipDia || 0) / 2;
    if (o + w > tool.diameter / 2 + 1e-6) { lastGcodeWarnings.push(t("gcw.chamferWide", { n: formCounter, w, d: tool.diameter })); return; }
    computePasses(-h);
    const side = Number(shape.chamferSide) || 0;
    const dir = side ? cleanMillDir(shape.millDir) : "";
    const millSide = side > 0 ? "outside" as const : "inside" as const;
    if (shape.type === "circle") {
      const c0 = toMachine(shape.x, shape.y), r = Math.abs(shape.w) / MM_TO_PIXEL + side * o;
      if (r <= 0.05) { lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter })); return; }
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${c0.x.toFixed(3)} Y${(c0.y + r).toFixed(3)}\n`;
      passes.forEach(z => {
        gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 F${feedXY}\n`;
        gcode += `${circleCmd(millSide, dir)} X${c0.x.toFixed(3)} Y${(c0.y + r).toFixed(3)} I0.000 J${(-r).toFixed(3)}\n`;
      });
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
      return;
    }
    if (shape.type === "polyline" && shape.closed && side !== 0) {
      const pts: P[] = shape.points.map((p: any) => toMachine(p.x, p.y));
      const loops = o > 1e-9 ? offsetPolygon(pts, side * o) : [pts];
      if (!loops.length) { lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter })); return; }
      // Standard wie die Konturen: außen gegen, innen im Uhrzeigersinn; sonst Vorgabe (millDir.ts)
      for (const l of loops) millPath(applyCutClosed(dir ? orientLoop(l, millSide, dir) : (side > 0) !== (polygonArea(l) > 0) ? [l[0], ...l.slice(1).reverse()] : l, shape), true);
      return;
    }
    // offene Linien, Bögen, Gravur-Formen: auf der Linie
    for (const p of shapeToPaths(shape)) if (p.pts.length > 1) millPath(applyCut(p.pts.map(q => toMachine(q.x, q.y)), p.closed, shape), p.closed);
  };

  // ---- 6. FORMEN NACHEINANDER ABFAHREN ----
  let formCounter = 0;
  const computeDepth = (s: any): number => typeof s.millingDepth === "number" && Number.isFinite(s.millingDepth) ? s.millingDepth : fallbackDepth;
  const alreadyChained = new Set<string>();
  /** Vorschub-Anpassung nur bei Fräsern mit Schneide am Umfang – nicht Bohren, V-Carve, Fase, adaptive Tasche */
  const adaptsFeed = (shape: any): boolean => {
    if (curTool && (CONE_TYPES.includes(curTool.type) || curTool.type === "drill" || curTool.type === "reamer" || curTool.type === "threadmill" || curTool.type === "taper")) return false;
    if (shape.restOf) return true;
    // Trochoidal und Flöten: kleine Kreise bzw. Tiefe nach Kurve – der Eingriff ist dort schon geregelt
    if ((troSettings(shape) && troFits(shape)) || (fluteSettings(shape) && fluteFits(shape))) return false;
    const mode = shape.millingMode || "outside";
    if (mode === "drill" || mode === "vcarve" || mode === "vplug" || mode === "chamfer" || mode === "face") return false;
    return !(mode === "pocket" && pocketStrategy === "adaptive");
  };

  /**
   * Zwiebelhaut durchfräsen: der letzte Gang jeder Form mit Haut läuft erst ganz am Ende des Programms (danach ist
   * das Teil lose). Gemerkt wird alles, was die Fräs-Routinen brauchen – so wie es beim Fräsen der Form galt.
   */
  interface SkinJob {
    rank: number; plan: SkinPlan; set: SkinSettings; cut: () => void; gi: number; n: number;
    tool: MillingTool | null; dia: number; stepZ: number; feed: number; rpm: number; plunge: number; rampTan: number; lead: LeadOpts | null;
  }
  const skinJobs: SkinJob[] = [];
  let skinIgnored = 0;

  /** Werkzeug einsetzen (index = Nummer in der Liste oben, change = mit Werkzeugwechsel) und Spindel starten */
  const toolStart = (index: number, change: boolean) => {
    const toolName = curTool ? curTool.name : "Standard";
    // Oberfräse mit Wählrad: Stufe dazuschreiben (nur wenn eingestellt, nicht in Dateien für andere Steuerungen)
    const dial = postCtx.foreign ? null : routerDial(rpm), dialTxt = dial ? tMm("gc.dial", { pos: dial.pos, rpm: dial.rpm }) : "";
    if (change) {
      // ---- WERKZEUGWECHSEL ----
      gcode += `\nG0 Z${SAFE_Z.toFixed(2)}\n`;
      gcode += `M5 ${c("gc.spindleOff")}\n`;
      gcode += `${toolChangeGcode(curTool ? toolNumber(curTool) : 0, c(postCtx.toolTable ? "gc.toolLoad" : "gc.toolChange", { i: index + 1, name: dialTxt ? `${toolName} - ${dialTxt}` : toolName, d: toolDiameter.toFixed(1) }))}\n`;
    } else if (postCtx.toolTable) {
      // Datei für eine Steuerung mit Werkzeugtabelle: auch das erste Werkzeug mit Nummer (der Post-Prozessor setzt es an den Anfang)
      gcode += `${toolChangeGcode(curTool ? toolNumber(curTool) : 0, c("gc.toolLoad", { i: index + 1, name: toolName, d: toolDiameter.toFixed(1) }))}\n`;
    }
    gcode += `\n${c("gc.tool", { name: toolName, d: toolDiameter.toFixed(1) })}\n`;
    if (dialTxt) gcode += `(${ascii(dialTxt)})\n`;
    if (dial?.out) { const w = t("gcw.dial." + dial.out, { name: toolName, rpm, min: dial.rpm }); if (!lastGcodeWarnings.includes(w)) lastGcodeWarnings.push(w); }
    // M3 = rechts – bei „Drehrichtung umkehren“ M4 (Spindel falsch herum verkabelt)
    gcode += `${spindleCode("M3")} S${rpm} ${c("gc.spindleOn", { rpm })}\n`;
    if (change) gcode += `G4 P2 ${c("gc.spinUp")}\n`;
    gcode += `F${feedXY} ${c("gc.feed", { f: feedXY })}\n`;
    lastSectionTools.push(curTool);
  };

  groups.forEach((group, gi) => {
  useTool(group.tool);
  toolStart(gi, gi > 0);

  const vDone = new Set<any>();
  // Schnittwerte der Form (Material-Profil, millProfiles.ts) – ohne Profil bleibt der G-Code Zeichen für Zeichen wie bisher
  const groupTool = curTool as MillingTool | null;
  const toolFeed = feedXY, toolRpm = rpm, toolStep = stepZ, toolPlunge = PLUNGE_FEED;
  const cutKey = (s: any) => { const r = s?.restOf ? null : resolveCut(s?.cutData, groupTool, toolSettings); return r ? `${r.feedrate}|${r.rpm}|${r.stepZ}|${r.plungeFeed}` : ""; };
  let lastCutKey = "";
  const useCut = (shape: any) => {
    const r = shape.restOf ? null : resolveCut(shape.cutData, groupTool, toolSettings);
    // Für ein anderes Werkzeug angewendet (Werkzeug getauscht, Ø geändert): Werkzeug-Werte nehmen und sagen.
    // Weitere Bearbeitungen mit eigenem Werkzeug (shape.opOf) haben bewusst eigene Werte.
    if (!r && !shape.restOf && !shape.opOf) {
      const old = cleanCutData(shape.cutData);
      if (old) { const w = t("gcw.cutDataOff", { name: old.label }); if (!lastGcodeWarnings.includes(w)) lastGcodeWarnings.push(w); }
    }
    const f = r ? r.feedrate : toolFeed, s = r ? r.rpm : toolRpm;
    stepZ = r ? r.stepZ : toolStep;
    PLUNGE_FEED = r ? r.plungeFeed : toolPlunge;
    const key = cutKey(shape);
    if (r && key !== lastCutKey) gcode += `\n${c("gc.cutData", { name: r.label, f, s, z: stepZ })}\n`;
    lastCutKey = key;
    if (s !== rpm) {
      // Drehzahl nur über dem Material ändern, dann kurz hochlaufen lassen
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\n${spindleCode("M3")} S${s} ${c("gc.spindleOn", { rpm: s })}\nG4 P2 ${c("gc.spinUp")}\n`;
      rpm = s;
    }
    if (f !== feedXY) { gcode += `F${f} ${c("gc.feed", { f })}\n`; feedXY = f; }
  };
  /**
   * Form mit Startpunkt/Richtung von Hand (cutSetting.ts): Kreis, Bogen und Linie fahren dann als Polylinie (gleiche Bahn, auf 0,01 mm
   * genau; die Bogen-Glättung macht daraus wieder G2/G3). Taschen, Bohren & Co. bestimmen ihre Bahn selbst: Warnung.
   */
  const cutReady = (s: any): any => {
    if (!hasCutSetting(s)) return s;
    if (!["on-line", "outside", "inside", "chamfer"].includes(s.millingMode || "outside")) { lastGcodeWarnings.push(t("cut.ignored", { n: formCounter + 1 })); return s; }
    if (overridesMillDir(s)) lastGcodeWarnings.push(t("cut.millDir", { n: formCounter + 1 }));
    if (s.type === "polyline") return s;
    const copy = cloneShape(s);
    convertToPolyline(copy);
    return copy;
  };
  /**
   * Zwiebelhaut dieser Form (onionSkin.ts): der Plan, null = wie immer fräsen, "skip" = gar nicht fräsen.
   * warn = Hinweise melden (bei der Restbearbeitung derselben Form nicht noch einmal)
   */
  type Skin = SkinPlan & { set: SkinSettings };
  const skinFor = (shape: any, warn: boolean): Skin | "skip" | null => {
    const use = skinRole(shape);
    if (use === "ignored" && warn) skinIgnored++;
    if (use !== "skin") return null;
    const set = skinSettings(shape)!, depth = Math.abs(computeDepth(shape)), under = skinStock?.get(String(shape.id));
    const r = skinPlan(computeDepth(shape), stepZ, set, under);
    if (warn && r.problem === "tooThick") lastGcodeWarnings.push(t("gcw.skinTooThick", { n: formCounter, h: set.h, d: depth }));
    if (warn && r.problem === "notThrough") lastGcodeWarnings.push(t("gcw.skinNotThrough", { n: formCounter, d: depth, t: +(under ?? 0).toFixed(2) }));
    if (warn && r.problem === "thick") lastGcodeWarnings.push(t("gcw.skinThick", { n: formCounter, h: set.h, z: stepZ }));
    if (r.problem === "tooThick") return "skip";
    return r.plan ? { ...r.plan, set } : null;
  };
  /** Den letzten Gang durch die Haut für das Ende des Programms vormerken (nur wenn „am Ende durchfräsen“ gewählt ist) */
  const skinLater = (skin: Skin, mode: string, cut: () => void) => {
    if (!skin.final.length) return;
    skinJobs.push({ rank: mode === "inside" ? 0 : 1, plan: skin, set: skin.set, cut, gi, n: formCounter,
      tool: curTool, dia: toolDiameter, stepZ, feed: feedXY, rpm, plunge: PLUNGE_FEED, rampTan, lead: curLead });
  };
  const millShape = (input: any) => {
    const shape = cutReady(input);
    skinDepth = null;
    if (vDone.has(shape)) return;
    if (shape.restOf) {
      useCut(shape);
      formCounter++;
      curLead = null;
      computePasses(computeDepth(shape.restOf));
      // Form mit Zwiebelhaut: auch der kleine Fräser hört auf der Haut auf (Hinweise kamen schon bei der Form selbst)
      const rest = shape.restOf, restSkin = skinFor(rest, false);
      if (restSkin === "skip") return;
      if (restSkin) { passes = restSkin.passes; skinDepth = restSkin.through; }
      gcode += `\n${c("gc.rest", { n: formCounter })}\n`;
      millRest(rest);
      if (restSkin) skinLater(restSkin, rest.millingMode, () => millRest(rest));
      return;
    }
    if (shape.parentChainId && alreadyChained.has(shape.parentChainId)) return;
    if (shape.parentChainId) alreadyChained.add(shape.parentChainId);

    useCut(shape);
    formCounter++;
    computePasses(computeDepth(shape));
    const mode = shape.millingMode || "outside";
    // Zwiebelhaut (onionSkin.ts): geschlossene Konturen außen/innen hören über dem Boden auf. Ohne Haut ändert sich nichts
    const skin = skinFor(shape, true);
    // Haut so dick wie die Frästiefe: nichts zu fräsen. Die Form bleibt ganz – sicherer, als sie ohne Haut durchzufräsen
    if (skin === "skip") return;
    if (skin) { passes = skin.passes; skinDepth = skin.through; }
    // Zweiseitig: Loch für einen Passstift (twoSidedJob.ts) – heißt im G-Code und im Einrichteblatt auch so
    const pinMark = shape.pin ? `(--- ${ascii(tMm("two.gc.pin", { n: shape.pin }))} ---)` : "";
    // An-/Wegfahren nur an geschlossenen Konturen mit Seite (Kreis und geschlossener Linienzug)
    curLead = (mode === "outside" || mode === "inside") && (shape.type === "circle" || (shape.type === "polyline" && shape.closed)) ? leadOptions(shape) : null;
    if (shape.cbore) {
      const hole = shape.opOf?.type === "circle" ? 2 * Math.abs(shape.opOf.w) / MM_TO_PIXEL : 0;
      if (mode === "cbore") { lastGcodeWarnings.push(t("gcw.cboreShape", { n: formCounter })); return; }
      if (shape.cboreD <= hole + 0.01) { lastGcodeWarnings.push(t("gcw.cboreSmall", { n: formCounter, d: shape.cboreD, h: hole.toFixed(2) })); return; }
    }
    if (mode === "chamfer") {
      gcode += `\n${c("gc.chamfer", { n: formCounter, w: Number(shape.chamferW) || 1 })}\n`;
      millChamfer(shape);
      return;
    }
    if (mode === "thread") {
      millThread(shape);
      return;
    }
    if (mode === "face") {
      gcode += `\n${c("gc.face", { n: formCounter })}\n`;
      millFace(shape);
      return;
    }
    if (mode === "drill") {
      gcode += `\n${pinMark || c("gc.drill", { n: formCounter })}\n`;
      millDrill(shape);
      return;
    }
    if (mode === "vcarve" || mode === "vplug") {
      const depth = computeDepth(shape), start = mode === "vplug" ? Math.max(0, shape.vStart ?? 0) : 0;
      const same = group.shapes.filter((o: any) => (o.millingMode === mode) && computeDepth(o) === depth
        && cutKey(o) === cutKey(shape)
        && (mode !== "vplug" || Math.max(0, o.vStart ?? 0) === start));
      same.forEach((o: any) => vDone.add(o));
      gcode += `\n${c(mode === "vplug" ? "gc.vplug" : "gc.vcarve", { n: formCounter, k: same.length })}\n`;
      millVcarve(same, mode, depth, start);
      return;
    }
    // V-Stichel, Bohrer und Senker taugen nicht für Konturen mit Fräser-Versatz/Taschen
    if (curTool && mode !== "on-line" && (curTool.type === "vbit" || curTool.type === "drill" || curTool.type === "spotdrill" || curTool.type === "reamer" || curTool.type === "countersink" || curTool.type === "threadmill" || curTool.type === "taper")) {
      const w = t("gcw.toolType", { name: curTool.name, type: t("tl.type." + curTool.type) });
      if (!lastGcodeWarnings.includes(w)) lastGcodeWarnings.push(w);
    }
    let offset = 0;
    if (mode === "outside") offset = toolRadius;
    if (mode === "inside") offset = -toolRadius;

    gcode += `\n${pinMark || c("gc.shape", { n: formCounter, type: shape.type.toUpperCase(), mode })}\n`;
    // die Simulation und das Einrichteblatt lesen aus diesem Hinweis die Materialdicke (onionSkin.ts)
    if (skin) gcode += `${c("gc.skin", { h: skin.skin.toFixed(2), t: skin.stock.toFixed(2) })}\n`;

    const pocketOuter = mode === "pocket" ? closedMm(shape) : null;
    const flute = fluteFits(shape) ? fluteSettings(shape) : null;
    if (pocketOuter) {
      millPocket(shape, pocketOuter);
    }
    else if (flute && passes[passes.length - 1] < 0) {
      millFlute(shape, flute);
    }
    else if (shape.type === "line") {
      const s0 = toMachine(shape.x, shape.y);
      gcode += `G0 X${s0.x.toFixed(3)} Y${s0.y.toFixed(3)}\n`;
      const e0 = toMachine(shape.x + shape.w, shape.y + shape.h);
      passes.forEach((z, pi) => {
        plungeTo([s0, e0], false, pi > 0 ? passes[pi - 1] : 0, z);
        gcode += `G1 X${e0.x.toFixed(3)} Y${e0.y.toFixed(3)}\n`;
        if (z !== passes[passes.length - 1]) gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${s0.x.toFixed(3)} Y${s0.y.toFixed(3)}\n`;
      });
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
    }
    else if (shape.type === "circle") {
      // last = letzter Gang der Zwiebelhaut (am Ende des Programms): nur die Kontur auf Maß, ohne Schlicht-Aufmaß
      const cutCircle = (last: boolean) => {
      const center = toMachine(shape.x, shape.y);
      const radiusPx = Math.abs(shape.w);
      const radiusFinal = radiusPx / MM_TO_PIXEL + offset;
      const allPasses = passes;
      // Schlichtgang: erst mit Aufmaß (außen größer, innen kleiner), danach auf Maß
      let allow = !last && (mode === "outside" || mode === "inside") ? finishAllow(shape) : 0;
      if (allow > 0 && mode === "inside" && radiusFinal - allow <= 0.05) { lastGcodeWarnings.push(t("gcw.finishSkip", { n: formCounter, a: allow })); allow = 0; }
      const radiusMm = radiusFinal + (mode === "outside" ? allow : -allow);
      const tab = mode !== "on-line" ? tabSettings(shape) : null;
      if (!last && (mode === "outside" || mode === "inside")) millTrochoid(shape, makeEllipsePoints(center.x, center.y, radiusPx / MM_TO_PIXEL, radiusPx / MM_TO_PIXEL), mode, allow, tab);
      const circSide = mode === "outside" || mode === "inside" ? mode : null;
      const dir = circSide ? cleanMillDir(shape.millDir) : "";
      const cmd = circleCmd(circSide ?? "outside", dir);
      // mit Haltestegen: Kreis als Vieleck. Standard wie die Konturen: außen gegen, innen im Uhrzeigersinn
      const ringDir = (r: P[]) => dir ? orientLoop(r, circSide!, dir) : mode === "inside" ? [r[0], ...r.slice(1).reverse()] : r;
      let ring = tab && radiusMm > 0.05 ? makeEllipsePoints(center.x, center.y, radiusMm, radiusMm) : null;
      if (ring) ring = ringDir(ring);
      if (ring && millTabbed(ring, shape, tab!)) {
        if (allow > 0) {
          const fin = ringDir(makeEllipsePoints(center.x, center.y, radiusFinal, radiusFinal));
          finishStart();
          millTabbed(fin, shape, tab!, [ring]);
        }
      }
      else if (radiusMm > 0.05) {
        // An-/Wegfahren oben am Kreis; Fahrtrichtung dort: G2 nach +X, G3 nach −X
        let plan: LeadPlan | null = null;
        if (curLead && circSide) {
          const ccw = cmd === "G3", tan = { x: ccw ? -1 : 1, y: 0 };
          plan = leadAtPoint({ x: center.x, y: center.y + radiusMm }, tan, tan, makeEllipsePoints(center.x, center.y, radiusMm, radiusMm), ccw, circSide, curLead, leadFree(shape));
          if (!plan) warnNoLead();
        }
        passes.forEach((z, pi) => {
          const entryX = center.x;
          const entryY = center.y + radiusMm;
          const full = (zz?: number) => `${cmd} X${entryX.toFixed(3)} Y${entryY.toFixed(3)}${zz === undefined ? "" : ` Z${zz.toFixed(3)}`} I0.000 J${(-radiusMm).toFixed(3)}\n`;
          const zTop = pi > 0 ? passes[pi - 1] : passTop, drop = zTop - z;
          if (plan) {
            leadPass(plan, zTop, z, () => { gcode += `G1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 F${feedXY}\n`; }, () => { gcode += full(); });
            return;
          }
          gcode += `G0 X${entryX.toFixed(3)} Y${entryY.toFixed(3)}\n`;
          if (rampTan > 0 && drop > 1e-6) {
            // Rampe als Schraube auf dem Kreis (so viele Runden, dass der Winkel nicht steiler wird)
            const revs = Math.max(1, Math.ceil(drop / rampTan / (2 * Math.PI * radiusMm)));
            gcode += `G1 Z${zTop.toFixed(3)} F${PLUNGE_FEED} ${c("gc.ramp")}\nG1 F${feedXY}\n`;
            for (let k = 1; k <= revs; k++) gcode += full(zTop - (drop * k) / revs);
          } else gcode += `G1 Z${z.toFixed(2)} F${PLUNGE_FEED}\nF${feedXY}\n`;
          gcode += full();
        });
        if (allow > 0) {
          // auf der Schrupp-Bahn eintauchen, seitlich auf Maß, eine Runde, zurück
          const z = passes[passes.length - 1], yF = center.y + radiusFinal;
          // nach An-/Wegfahren steht der Fräser woanders: oben zurück auf die Schrupp-Bahn
          if (plan) gcode += `G0 Z${SAFE_Z.toFixed(2)}\nG0 X${center.x.toFixed(3)} Y${(center.y + radiusMm).toFixed(3)}\n`;
          gcode += `${c("gc.finish")}\nG1 Z${z.toFixed(3)} F${PLUNGE_FEED}\nG1 X${center.x.toFixed(3)} Y${yF.toFixed(3)} F${feedXY}\n`;
          gcode += `${cmd} X${center.x.toFixed(3)} Y${yF.toFixed(3)} I0.000 J${(-radiusFinal).toFixed(3)}\n`;
          gcode += `G1 X${center.x.toFixed(3)} Y${(center.y + radiusMm).toFixed(3)}\n`;
        }
        gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
      } else {
        gcode += `${c("gc.circleTooSmall")}\n`;
        lastGcodeWarnings.push(t("gcw.circleTooSmall", { n: formCounter }));
      }
      passes = allPasses;
      };
      cutCircle(false);
      if (skin) skinLater(skin, mode, () => cutCircle(true));
    }
    else if (shape.type === "arc") {
      const bogen = berechne3PunktBogen(shape.x, shape.y, shape.x + shape.w, shape.y + shape.h, shape.midX, shape.midY);
      // Außen/Innen: Fräser um den Radius weg vom Mittelpunkt bzw. zum Mittelpunkt hin (gleicher Mittelpunkt)
      const centerM = bogen ? toMachine(bogen.cx, bogen.cy) : null;
      const rMm = bogen ? bogen.r / MM_TO_PIXEL : 0;
      const rNew = rMm + (mode === "outside" ? toolRadius : mode === "inside" ? -toolRadius : 0);
      if (bogen && rNew <= 0.05) {
        gcode += `${c("gc.toolTooBig")}\n`;
        lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter }));
      } else if (bogen && centerM) {
        const k = rNew / rMm;
        const radial = (p: { x: number; y: number }) => ({ x: centerM.x + (p.x - centerM.x) * k, y: centerM.y + (p.y - centerM.y) * k });
        let startM = radial(toMachine(shape.x, shape.y));
        let endM = radial(toMachine(shape.x + shape.w, shape.y + shape.h));
        // FIX: Liegt der Mittelpunkt links der Sehne Start->Ende, läuft der Bogen im Uhrzeigersinn (G2).
        // (Vorher war das vertauscht und wurde nur durch die alte Y-Spiegelung "ausgeglichen".)
        const cross = (shape.w * (shape.midY - shape.y)) - (shape.h * (shape.midX - shape.x));
        let clockwise = cross > 0;
        // Fräsrichtung vorgegeben (nur mit Seite außen/innen): Bogen von der anderen Seite fahren
        if ((mode === "outside" || mode === "inside") && arcNeedsReverse(clockwise, mode, cleanMillDir(shape.millDir))) {
          [startM, endM] = [endM, startM];
          clockwise = !clockwise;
        }
        const iVal = centerM.x - startM.x;
        const jVal = centerM.y - startM.y;
        const cmd = clockwise ? "G2" : "G3";

        passes.forEach((z) => {
          gcode += `G0 X${startM.x.toFixed(3)} Y${startM.y.toFixed(3)}\n`;
          gcode += `G1 Z${z.toFixed(2)} F${PLUNGE_FEED}\nF${feedXY}\n`;
          gcode += `${cmd} X${endM.x.toFixed(3)} Y${endM.y.toFixed(3)} I${iVal.toFixed(3)} J${jVal.toFixed(3)}\n`;
        });
        gcode += `G0 Z${SAFE_Z.toFixed(2)}\n`;
      }
    }
    else if (shape.type === "polyline") {
      // KONTUR AUS VIELEN PUNKTEN (z.B. STL-Import) - mit echter Radius-Korrektur
      const pts: P[] = simplifyMm(shape.points.map((p: any) => toMachine(p.x, p.y)), !!shape.closed);

      // (Tasche bei geschlossenen Polylinien: siehe millPocket oben)
      if (!shape.closed || mode === "on-line" || mode === "pocket") {
        millPath(mode === "pocket" ? pts : applyCut(pts, !!shape.closed, shape), !!shape.closed);
      } else {
        // last = letzter Gang der Zwiebelhaut (am Ende des Programms): nur die Kontur auf Maß, ohne Schlicht-Aufmaß
        const cutLoops = (last: boolean) => {
        let allow = last ? 0 : finishAllow(shape);
        let loops = offsetPolygon(pts, offset + Math.sign(offset) * allow);
        if (allow > 0 && loops.length === 0) {
          lastGcodeWarnings.push(t("gcw.finishSkip", { n: formCounter, a: allow }));
          allow = 0;
          loops = offsetPolygon(pts, offset);
        }
        if (loops.length === 0) {
          gcode += `${c("gc.toolTooBig")}\n`;
          lastGcodeWarnings.push(t("gcw.toolTooBig", { n: formCounter, d: toolDiameter }));
        }
        if (loops.length > 1) {
          lastGcodeWarnings.push(t("gcw.split", { n: formCounter, parts: loops.length }));
        }
        // Standard: außen gegen den Uhrzeigersinn, innen im Uhrzeigersinn (bei M3 ist das Gegenlauf, siehe millDir.ts);
        // mit Vorgabe der Form die gewählte Richtung.
        // umdrehen, aber am selben Punkt anfangen (dann liegen die Haltestege wie in der Vorschau)
        const dir = cleanMillDir(shape.millDir);
        // Startpunkt und Richtung von Hand gewinnen über Gleich-/Gegenlauf (cutSetting.ts); ohne Einstellung ändert das nichts
        const orient = (loop: P[]) => applyCutClosed(dir ? orientLoop(loop, mode as "outside" | "inside", dir)
          : ((mode === "outside") !== (polygonArea(loop) > 0) ? [loop[0], ...loop.slice(1).reverse()] : loop), shape);
        const tab = tabSettings(shape);
        const allPasses = passes;
        if (!last && loops.length) millTrochoid(shape, pts, mode as "outside" | "inside", allow, tab);
        const rough = loops.map(orient);
        const side = mode as "outside" | "inside";
        rough.forEach(path => {
          if (tab && millTabbed(path, shape, tab)) return;
          const plan = curLead ? (cutStartOf(shape) !== null ? planLeadAtStart(path, side, curLead, leadFree(shape)) : planLead(path, side, curLead, leadFree(shape))) : null;
          if (curLead && !plan) warnNoLead();
          if (plan) millPath(plan.loop, true, null, plan); else millPath(path, true);
        });
        if (allow > 0) {
          finishStart();
          offsetPolygon(pts, offset).map(orient).forEach(path => {
            if (!tab || !millTabbed(path, shape, tab, rough)) millPath(path, true, rough.map(l => ({ pts: l, closed: true })));
          });
        }
        passes = allPasses;
        };
        cutLoops(false);
        if (skin) skinLater(skin, mode, () => cutLoops(true));
      }
    }
    else if (shape.type === "rect" || shape.type === "path") {
      gcode += `${c("gc.unsupported", { type: shape.type })}\n`;
      lastGcodeWarnings.push(t("gcw.unsupported", { n: formCounter, type: shape.type }));
    }
  };
  group.shapes.forEach((shape: any) => {
    // sichere Stelle (Fräser oben) – hier darf später zum Nachmessen angehalten werden (driftPoints.ts)
    if (driftOn) gcode += DRIFT_SLOT + "\n";
    // Vorschub in engen Kurven und Innenecken senken (feedAdapt.ts): G-Code dieser Form getrennt erzeugen,
    // anpassen und anhängen (den ganzen bisherigen Text je Form zu zerschneiden wurde bei vielen Formen sehr langsam)
    if (feedAdapt.on && adaptsFeed(shape)) {
      const before = gcode;
      gcode = "";
      millShape(shape);
      gcode = before + adaptFeed(gcode, toolRadius, feedAdapt.minPct);
    } else millShape(shape);
  });
  });

  // ---- 6b. ZWIEBELHAUT DURCHFRÄSEN (onionSkin.ts) ----
  // Ganz am Ende, nach allen anderen Formen und Werkzeugen: zuerst der Abfall in den Löchern (innen), dann die
  // Teile selbst (außen). Danach ist jedes Teil lose. Langsamer Vorschub; Stege, Rampe, An-/Wegfahren wie bei der Form.
  if (skinJobs.length) {
    // innerhalb „innen“ und „außen“ zuerst das Werkzeug, das gerade eingesetzt ist (spart Werkzeugwechsel)
    const skinOrder: SkinJob[] = [];
    let inUse = curTool;
    for (const rank of [0, 1]) {
      const rest = skinJobs.filter(j => j.rank === rank);
      while (rest.length) {
        const next = rest.some(j => j.tool === inUse) ? inUse : rest[0].tool;
        skinOrder.push(...rest.filter(j => j.tool === next));
        inUse = next;
        for (let i = rest.length - 1; i >= 0; i--) if (rest[i].tool === next) rest.splice(i, 1);
      }
    }
    if (driftOn) gcode += DRIFT_SLOT + "\n";
    gcode += `\n${c("gc.skinCutAll")}\n`;
    for (const j of skinOrder) {
      // anderes Werkzeug als gerade eingesetzt (z. B. weil danach noch Gewinde gefräst wurden): noch einmal wechseln
      if (j.tool !== curTool) { useTool(j.tool); toolStart(j.gi, true); }
      toolDiameter = j.dia; toolRadius = j.dia / 2; stepZ = j.stepZ; rampTan = j.rampTan;
      if (j.rpm !== rpm) {
        gcode += `G0 Z${SAFE_Z.toFixed(2)}\n${spindleCode("M3")} S${j.rpm} ${c("gc.spindleOn", { rpm: j.rpm })}\nG4 P2 ${c("gc.spinUp")}\n`;
        rpm = j.rpm;
      }
      const f = skinFeed(j.set, j.feed);
      feedXY = f;
      PLUNGE_FEED = Math.min(j.plunge, f);
      gcode += `\n${c("gc.skinCut", { n: j.n })}\n`;
      gcode += `G0 Z${SAFE_Z.toFixed(2)}\nF${f} ${c("gc.feed", { f })}\n`;
      passes = j.plan.final.slice();
      passTop = j.plan.floor;
      skinDepth = j.plan.through;
      curLead = j.lead;
      formCounter = j.n;
      // Hinweise, die schon beim Fräsen der Form kamen (Stege passen nicht, kein Platz zum Anfahren …), nicht doppelt
      const known = lastGcodeWarnings.slice();
      j.cut();
      lastGcodeWarnings = lastGcodeWarnings.filter((w, i) => i < known.length || !known.includes(w));
      passTop = 0;
      skinDepth = null;
    }
  }
  if (skinIgnored) lastGcodeWarnings.push(t("gcw.skinIgnored", { n: skinIgnored }));

  // ---- 7. FOOTER ----
  gcode += `\nG0 Z${SAFE_Z.toFixed(2)}\nM5 ${c("gc.spindleOff")}\nG0 X0 Y0 ${c("gc.park")}\nM30 ${c("gc.end")}\n`;

  // ---- 8. NACHMESSEN (Wärmegang, Einstellung „Werkzeug nachmessen“): Mess-Punkte nach geschätzter Laufzeit ----
  if (driftOn) {
    const lines = gcode.split("\n");
    const prog = parseGcodeProgram(lines);
    const timeAt: number[] = new Array(lines.length);
    let k = 0, tNow = 0;
    for (let i = 0; i < lines.length; i++) {
      while (k < prog.n && prog.line[k] < i) { tNow = prog.t0[k] + prog.dur[k]; k++; }
      timeAt[i] = tNow;
    }
    const res = placeDriftPoints(lines, timeAt, probeSettings.drMin, `M0 ${c("gc.remeasure")}`);
    gcode = res.lines.join("\n");
    if (probeSettings.tcMode !== 1 && !probeSettings.tcPos) lastGcodeWarnings.push(t("gcw.driftNoSpot"));
  }

  // Entwicklungs-Build: Rust rechnet denselben Fräs-G-Code daneben und vergleicht (camJob.ts) – ändert hier nichts
  // (der Hinweis auf weggelassene Bilder gehört dazu – Rust meldet ihn auch)
  imageNote();
  shadowMill(shapes, fallbackDepth, pocketStrategy, gcode, { warnings: lastGcodeWarnings.slice(), threads: lastThreads.slice(), sectionTools: lastSectionTools.slice() }, { images, stockUnder: skinStock });

  return gcode;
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
