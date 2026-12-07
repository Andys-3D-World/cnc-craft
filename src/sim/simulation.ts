/**
 * SIMULATIONS-REITER – nur noch die Hülle: Reiter, Abspielen, Live-Folgen, G-Code-Liste und Bearbeiten sind in Rust
 * (src-ui/simw.rs, sim_open). Hier bleiben, was an TypeScript hängt: die 3D-Ansichten (SimView, LatheView, LiveCarve),
 * das Einlesen (gcodeParser, parseAsync, Wickeln um die Drehachse), Zeit-Rechnungen des Programms (positionAt, simStops),
 * Fräser aus den Kommentaren (carveTools) und alles, was zur Maschine geht: Überschreibungen (setOverride), Ändern des
 * laufenden Jobs (patchRunningJob, liveEditFloor), Job laden und bauen, Fortsetzen-Fenster – unverändert wie bisher.
 */
import { LatheView, latheScene, xFactor } from "../lathe/latheView";
import { movesFromProgram } from "../lathe/latheSim";
import { latheSettings, latheTools } from "../lathe/latheJob";
import { measured } from "./simMeasure";
import { t, tMm } from "../i18n/i18n";
import { motionLimits } from "./motionLimits";
import { MODE_CHANGED, getMachineMode, isLaser, isLathe, isPlasma } from "../machineMode";
import { zonesFromShapes } from "../keepOutShapes";
import { state as appState } from "../main";
import { SimProgram, MOVE_RAPID, parseGcodeProgram, positionAt, firstMoveOfLine, timeBeforeLine } from "./gcodeParser";
import { parseGcodeAsync, WORKER_MIN_LINES } from "./parseAsync";
import { SimView } from "./simView";
import { loadGcodeFromText, streamState, liveEditFloor, patchRunningJob } from "../machineStream";
import { buildJob, okToBuild } from "../jobFlow";
import { activeSetup } from "../twoSidedJob";
import { skinInfo } from "../skinNotes";
import { machine, setOverride, MACHINE_EVENT } from "../machine";
import { bedSizeMm } from "../editor/editorState";
import { openResumeDialog } from "../ui/resumeDialog";
import type { WrapSimOpts } from "./rotarySim";
import { wrapFromRust } from "./rotarySimRust";
import { importInApp } from "../importers/importRust";
import { rotary } from "../rotary";
import { refRadius } from "../rotaryStock";
import { carveHits } from "./carveToolsCalc";
import { LiveCarve } from "./simCarve";
import { activeLayer, laserSettings } from "../laserLayers";
import { activeCut } from "../plasmaCuts";
import { getStock } from "../stock";
import { getTools, activeTool } from "../toolLibrary";
import { materialView, materialById } from "../materialView";
import { ascii as gcAscii, allBuiltinTexts } from "../i18n/i18n";
import type { ToolGeom } from "../toolGraphics";
import { fmtLen, fmtLenU, fmtLong, unitName } from "../units";
import { lineHtml } from "../gcodeRef";
import { openGcodeRef, refTip } from "../ui/gcodeRefDialog";
import { nextStop, scaledTime, stepLine } from "./simStops";
import { ruleNow } from "../ruleCheckRust";
import { rustNowRaw } from "../wasm/rustNow";
import { EXAMPLES, SNIPPETS } from "./examples";
import { slow } from "../devTiming";
import { rustUiNow } from "../rustUi";

type Source = "design" | "job" | "example" | "none";

/** Rust-Reiter: setProgram(lines, name, src) und isLive() (null = Oberfläche nicht geladen, main.ts meldet das) */
let api: { setProgram(lines: string[], name: string, src: Source): void; isLive(): boolean } | null = null;

export function initSimulation(container: HTMLElement | null, appendToConsole: (s: string) => void) {
  watchFrames();
  if (!container) return;
  const ui = rustUiNow();
  if (!ui) return;
  const log = appendToConsole;
  api = ui.sim_open(container, {
    t: (k: string, v?: Record<string, string | number>) => t(k, v), tMm: (k: string) => tMm(k), log,
    examples: EXAMPLES, snippets: SNIPPETS, workerMin: WORKER_MIN_LINES, modeEvent: MODE_CHANGED, machineEvent: MACHINE_EVENT,
    newView: (cv: HTMLCanvasElement) => new SimView(cv),
    newLathe: (cv: HTMLCanvasElement) => new LatheView(cv),
    latheScene: (p: SimProgram) => latheScene(latheSettings, movesFromProgram(p, xFactor(latheSettings), latheTools, MOVE_RAPID)),
    latheStock: () => ({ d: latheSettings.job.stockD, l: latheSettings.job.stickOut }),
    parse: (lines: string[], src: Source) => finishSim(parseGcodeProgram(lines, { motion: motionLimits() }), src),
    parseAsync: (lines: string[]) => parseGcodeAsync(lines, { motion: motionLimits() }),
    finish: (p: SimProgram, src: Source) => finishSim(p, src),
    positionAt, firstMoveOfLine, timeBeforeLine, stepLine, nextStop, scaledTime, haltsOf, measured,
    motionSource: () => motionLimits().source || "default",
    fmtLen, fmtLenU, fmtLong, unitName,
    bed: () => bedSizeMm(),
    zones: () => getMachineMode() === "mill" ? zonesFromShapes(appState.shapes) : [],
    isLathe, isLaser, isPlasma,
    stream: () => streamState, machine: () => machine,
    setOverride: (k: "feed" | "spindle", v: number) => setOverride(k, v),
    liveEditFloor: () => liveEditFloor(),
    patchRunningJob: (lines: string[]) => patchRunningJob(lines),
    loadGcode: (text: string, label: string, check: boolean) => loadGcodeFromText(text, label, log, check),
    toJob: () => { void okToBuild().then(ok => { if (ok) void buildJob(appState.shapes, log); }); },
    resume: (line?: number) => openResumeDialog(log, line),
    gcodeRef: () => openGcodeRef(),
    lineHtml: (s: string) => lineHtml(s, refTip),
    carveTools, stock: () => getStock(), setup: () => activeSetup(), skin: (lines: string[]) => skinInfo(lines),
    layerThick: () => activeLayer?.thickness, cutThick: () => activeCut?.thickness, kerf: () => activeCut?.kerf,
    sMax: () => laserSettings.sMax,
    newCarve: (p: SimProgram, o: any) => LiveCarve.create(p, o),
    rollerDia: (p: SimProgram | null) => p?.rotary && isLaser() && rotary.kind === "roller" ? rotary.rollerDia : null,
    // Aussehen: gewählte Material-Ansicht, sonst Birke (Laser/Fräse) bzw. Stahlblech (Plasma)
    look: () => { const m = materialView(); return isPlasma() ? (m && m.group === "metal" ? m : materialById("steel")!) : m ?? materialById("birch")!; },
    slow: (label: string, fn: () => void) => slow(label, fn),
    devNote,
  });
}

/** Neues Programm zeigen (Zeichnung, geladener Job) */
export function setSimProgram(lines: string[], name: string, src: Source) {
  api?.setProgram(lines, name, src);
}

/** Gelesenes Programm für die Anzeige fertig machen (Drehachse: wickeln) */
function finishSim(p: SimProgram, src: Source): SimProgram {
  const R = refRadius(rotary);
  if (!(R > 0)) return p;
  // Rollen-Drehachse (Laser): A dreht die Rolle, das Teil dreht im Verhältnis der Durchmesser
  const o = { along: rotary.along, reverse: rotary.reverse, stock: rotary };
  if (p.a0) return wrapChecked(p, R, "a", { ...o, aScale: rotary.kind === "roller" && isLaser() && rotary.shape === "round" ? rotary.rollerDia / rotary.diameter : 1 });
  if (src === "design" && rotary.on && !isPlasma() && !isLathe()) return wrapChecked(p, R, "surface", o);
  return p;
}

/**
 * Wickeln: nur noch Rust (rotarysim.rs als WebAssembly); das Fenster baut das Programm aus seinen Listen. Scheitert Rust,
 * wird das Programm flach gezeigt und die Konsole sagt es
 */
function wrapChecked(p: SimProgram, R: number, mode: "surface" | "a", o: WrapSimOpts): SimProgram {
  const r = wrapFromRust(p, R, mode, o);
  if (r) return r;
  console.warn("rotary simulation: Rust (WebAssembly) could not wrap the program – shown flat");
  return p;
}

/**
 * Fräser je Abschnitt (zwischen Werkzeugwechseln) aus den Kommentaren: CNC Craft schreibt den Namen aus der
 * Werkzeug-Bibliothek hinein; andere CAM-Programme oft „D=6.35“. Ohne Angabe: der vorige bzw. das Standard-Werkzeug.
 */
function carveTools(lines: string[]): (ToolGeom | null)[] {
  const lib = getTools().map(tl => ({ tl, n: gcAscii(tl.name).toLowerCase().trim() })).filter(x => x.n.length >= 3)
    .sort((a, b) => b.n.length - a.n.length);
  // „Werkzeug: …, Durchmesser 6.0 mm“ (cam.ts) – in jeder eingebauten Sprache
  const tpls = ["gc.tool", "gc.toolChange"].flatMap(k => allBuiltinTexts(k)).map(s => gcAscii(s).toLowerCase());
  const out: (ToolGeom | null | undefined)[] = carveHits(lines, lib.map(x => x.n), tpls).map(h => {
    if (!h) return undefined;
    if ("lib" in h) return lib[h.lib]?.tl;
    const dia = h.d, type = h.type;
    return { type, diameter: dia, shankDia: dia, fluteLen: Math.max(3, dia * 3), length: Math.max(38, dia * 8), flutes: 2, helix: "up", angle: type === "drill" ? 118 : 90, tipDia: 0, cornerR: 0 };
  });
  const count = out.length;
  const def = activeTool || getTools()[0] || null;
  for (let k = 0; k < count; k++) if (out[k] === undefined) out[k] = k > 0 ? out[k - 1] : def;
  return out as (ToolGeom | null)[];
}

/** beim Entwickeln eine Zeile im Terminal (Spuren, wenn das Fenster hängt) */
function devNote(text: string) {
  if (!importInApp() || !(import.meta as any).env?.DEV) return;
  void import("@tauri-apps/api/core").then(({ invoke }) => invoke("dev_log", { text })).catch(() => {});
}

/**
 * Beim Entwickeln: merkt, wenn das Fenster länger als 0,3 s nicht zum Zeichnen kam (es „hängt“), und schreibt ins
 * Terminal, wie lange und ob dabei ein Job lief – Spur für Hänger wie am 30.11. (nur sichtbares Fenster).
 */
function watchFrames() {
  if (!importInApp() || !(import.meta as any).env?.DEV) return;
  let last = performance.now();
  const step = (now: number) => {
    const gap = now - last;
    if (gap > 300 && document.visibilityState === "visible")
      devNote(`window: no frame for ${Math.round(gap)} ms${streamState.isRunning ? " – a job was running" : ""}${api?.isLive() ? ", simulation following it" : ""}`);
    last = now;
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

/** M0/M1-Zeilen des Programms: nur Rust (WebAssembly); nur aufsteigende Zeilennummern im Programm gelten, sonst keine Halte */
function haltsOf(lines: string[]): number[] {
  const n = lines.length;
  const ok = (r: any) => Array.isArray(r) && r.every((x: unknown, i: number) => Number.isInteger(x) && (x as number) >= 0 && (x as number) < n && (i === 0 || (x as number) > r[i - 1]));
  // das Programm als Text nach Rust (rules.rs halt_lines_of) – eine JSON-Liste aller Zeilen kostete bei großen Programmen
  // gut 0,1 s, in denen das Fenster stand. Gleiche Rechnung, gleiche Antwort
  const fast = rustNowRaw<number[]>("halt_lines_now", new TextEncoder().encode(lines.join("\n")));
  if (fast !== null && ok(fast)) return fast;
  return ruleNow<number[]>(["haltLines", lines], [], ok);
}
